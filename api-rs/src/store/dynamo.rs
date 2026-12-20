//! DynamoDB [`Store`]: one table, one GSI, provisioned capacity.
//!
//! Items (`pk` / `sk`):
//! * trend:   `T#<key>` / `T`, full trend plus `gsi1pk = "TREND"`, `gsi1sk = <createdAt>#<key>`
//!   (`key` = first 128 bits of SHA-256(sourceUrl), hex). The GSI `gsi1` serves the feed.
//! * counter: `COUNTER` / `TRENDS`, attribute `n` = number of trends (feed `totalElements`).
//! * word:    `W#<first char>` / `<suffix>#<createdAt>#<key>` for every word-start suffix of
//!   every tag (see `search`). Suffixes longer than 100 chars are cut in the key and kept
//!   whole in attribute `w`. Search queries `begins_with(sk, term)` in one partition.
//!
//! All reads are eventually consistent (half the read capacity of strong reads).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Duration;

use async_trait::async_trait;
use aws_sdk_dynamodb::error::{BuildError, DisplayErrorContext, ProvideErrorMetadata, SdkError};
use aws_sdk_dynamodb::operation::transact_write_items::TransactWriteItemsError;
use aws_sdk_dynamodb::types::{
    AttributeValue, Delete, DeleteRequest, KeysAndAttributes, Put, PutRequest, TransactWriteItem,
    Update, WriteRequest,
};
use aws_sdk_dynamodb::Client;

use super::{InsertOutcome, Store, StoreError};
use crate::model::{trend_key, CreatedAt, Trend, CREATED_AT_LEN, TREND_KEY_LEN};
use crate::search::word_suffixes;

pub const GSI1: &str = "gsi1";
const FEED_PK: &str = "TREND";
const TREND_SK: &str = "T";
const COUNTER_PK: &str = "COUNTER";
const COUNTER_SK: &str = "TRENDS";
const MAX_KEY_SUFFIX_CHARS: usize = 100;
/// TransactWriteItems takes at most 100 actions: trend + counter + 98 word items.
const MAX_TX_WORDS: usize = 98;
const BATCH_RETRIES: u32 = 8;

pub struct DynamoStore {
    client: Client,
    table: String,
}

type Item = HashMap<String, AttributeValue>;

fn s(v: impl Into<String>) -> AttributeValue {
    AttributeValue::S(v.into())
}

fn trend_pk(key: &str) -> String {
    format!("T#{key}")
}

fn primary_key(pk: String, sk: &str) -> Item {
    HashMap::from([("pk".to_string(), s(pk)), ("sk".to_string(), s(sk))])
}

fn word_pk(suffix: &str) -> String {
    let first = suffix.chars().next().unwrap_or(' ');
    format!("W#{first}")
}

fn truncate_chars(v: &str, max: usize) -> &str {
    match v.char_indices().nth(max) {
        Some((i, _)) => &v[..i],
        None => v,
    }
}

/// A word item pointing at a trend.
#[derive(Debug, Clone, PartialEq)]
struct WordRef {
    suffix: String,
    created_at: String,
    key: String,
}

impl WordRef {
    fn sk(&self) -> String {
        format!(
            "{}#{}#{}",
            truncate_chars(&self.suffix, MAX_KEY_SUFFIX_CHARS),
            self.created_at,
            self.key
        )
    }

    fn item(&self) -> Item {
        let mut item = primary_key(word_pk(&self.suffix), &self.sk());
        if self.suffix.chars().count() > MAX_KEY_SUFFIX_CHARS {
            item.insert("w".into(), s(self.suffix.clone()));
        }
        item
    }

    /// Parses `<suffix>#<createdAt>#<key>` from the right (the tail is fixed width, so a
    /// `#` inside a tag cannot confuse it). `full` is attribute `w` when present.
    fn parse(sk: &str, full: Option<&str>) -> Option<Self> {
        let n = sk.len();
        let tail = 1 + CREATED_AT_LEN + 1 + TREND_KEY_LEN;
        if n <= tail {
            return None;
        }
        let key = sk.get(n - TREND_KEY_LEN..)?;
        let created_at = sk.get(n - TREND_KEY_LEN - 1 - CREATED_AT_LEN..n - TREND_KEY_LEN - 1)?;
        let suffix = sk.get(..n - tail)?;
        if sk.get(n - TREND_KEY_LEN - 1..n - TREND_KEY_LEN) != Some("#")
            || sk.get(n - tail..n - tail + 1) != Some("#")
        {
            return None;
        }
        Some(Self {
            suffix: full.unwrap_or(suffix).to_string(),
            created_at: created_at.to_string(),
            key: key.to_string(),
        })
    }
}

fn word_refs(trend: &Trend) -> Vec<WordRef> {
    let key = trend.key();
    let suffixes: BTreeSet<String> = trend
        .style_tags
        .iter()
        .flat_map(|t| word_suffixes(t))
        .collect();
    suffixes
        .into_iter()
        .map(|suffix| WordRef {
            suffix,
            created_at: trend.created_at.as_stored().to_string(),
            key: key.clone(),
        })
        .collect()
}

fn trend_item(trend: &Trend) -> Item {
    let key = trend.key();
    let list = |v: &[String]| AttributeValue::L(v.iter().cloned().map(s).collect());
    let mut item = primary_key(trend_pk(&key), TREND_SK);
    item.insert("id".into(), s(trend.id.clone()));
    item.insert("sourceUrl".into(), s(trend.source_url.clone()));
    item.insert("imageUrl".into(), s(trend.image_url.clone()));
    if let Some(title) = &trend.title {
        item.insert("title".into(), s(title.clone()));
    }
    item.insert("styleTags".into(), list(&trend.style_tags));
    item.insert("primaryColors".into(), list(&trend.primary_colors));
    item.insert("createdAt".into(), s(trend.created_at.as_stored()));
    item.insert("gsi1pk".into(), s(FEED_PK));
    item.insert(
        "gsi1sk".into(),
        s(format!("{}#{key}", trend.created_at.as_stored())),
    );
    item
}

fn get_str(item: &Item, name: &str) -> Result<String, StoreError> {
    match item.get(name) {
        Some(AttributeValue::S(v)) => Ok(v.clone()),
        _ => Err(StoreError::Corrupt(format!("missing {name}"))),
    }
}

fn get_list(item: &Item, name: &str) -> Vec<String> {
    match item.get(name) {
        Some(AttributeValue::L(values)) => values
            .iter()
            .filter_map(|v| v.as_s().ok().cloned())
            .collect(),
        _ => Vec::new(),
    }
}

fn parse_trend(item: &Item) -> Result<Trend, StoreError> {
    let created = get_str(item, "createdAt")?;
    Ok(Trend {
        id: get_str(item, "id")?,
        source_url: get_str(item, "sourceUrl")?,
        image_url: get_str(item, "imageUrl")?,
        title: item.get("title").and_then(|v| v.as_s().ok().cloned()),
        style_tags: get_list(item, "styleTags"),
        primary_colors: get_list(item, "primaryColors"),
        created_at: CreatedAt::parse(&created)
            .ok_or_else(|| StoreError::Corrupt(format!("bad createdAt {created}")))?,
    })
}

fn is_throttle_code(code: &str) -> bool {
    matches!(
        code,
        "ProvisionedThroughputExceededException"
            | "ThrottlingException"
            | "RequestLimitExceeded"
            | "ProvisionedThroughputExceeded"
            | "ThrottlingError"
    )
}

fn map_sdk<E, R>(err: SdkError<E, R>) -> StoreError
where
    E: ProvideErrorMetadata + std::error::Error + Send + Sync + 'static,
    R: std::fmt::Debug,
{
    if err.code().is_some_and(is_throttle_code) {
        StoreError::Throttled
    } else {
        StoreError::Backend(DisplayErrorContext(&err).to_string())
    }
}

impl From<BuildError> for StoreError {
    fn from(e: BuildError) -> Self {
        StoreError::Backend(e.to_string())
    }
}

enum TxOutcome {
    Done,
    ConditionFailed,
}

impl DynamoStore {
    pub fn new(client: Client, table: impl Into<String>) -> Self {
        Self {
            client,
            table: table.into(),
        }
    }

    async fn count(&self) -> Result<u64, StoreError> {
        let out = self
            .client
            .get_item()
            .table_name(&self.table)
            .set_key(Some(primary_key(COUNTER_PK.into(), COUNTER_SK)))
            .send()
            .await
            .map_err(map_sdk)?;
        let n = out
            .item()
            .and_then(|i| i.get("n"))
            .and_then(|v| v.as_n().ok())
            .and_then(|n| n.parse::<i64>().ok())
            .unwrap_or(0);
        Ok(n.max(0) as u64)
    }

    fn counter_update(&self, delta: i64) -> Result<TransactWriteItem, StoreError> {
        Ok(TransactWriteItem::builder()
            .update(
                Update::builder()
                    .table_name(&self.table)
                    .set_key(Some(primary_key(COUNTER_PK.into(), COUNTER_SK)))
                    .update_expression("ADD n :d")
                    .expression_attribute_values(":d", AttributeValue::N(delta.to_string()))
                    .build()?,
            )
            .build())
    }

    async fn transact(&self, items: Vec<TransactWriteItem>) -> Result<TxOutcome, StoreError> {
        match self
            .client
            .transact_write_items()
            .set_transact_items(Some(items))
            .send()
            .await
        {
            Ok(_) => Ok(TxOutcome::Done),
            Err(err) => {
                if let SdkError::ServiceError(ctx) = &err {
                    if let TransactWriteItemsError::TransactionCanceledException(tce) = ctx.err() {
                        let codes: Vec<&str> = tce
                            .cancellation_reasons()
                            .iter()
                            .filter_map(|r| r.code())
                            .collect();
                        if codes.first() == Some(&"ConditionalCheckFailed") {
                            return Ok(TxOutcome::ConditionFailed);
                        }
                        if codes.iter().any(|c| is_throttle_code(c)) {
                            return Err(StoreError::Throttled);
                        }
                    }
                }
                Err(map_sdk(err))
            }
        }
    }

    /// Writes (or deletes) items beyond the transaction limit with BatchWriteItem.
    async fn batch_write(&self, mut requests: Vec<WriteRequest>) -> Result<(), StoreError> {
        while !requests.is_empty() {
            let rest = requests.split_off(requests.len().min(25));
            let mut pending = requests;
            requests = rest;
            let mut attempt = 0;
            while !pending.is_empty() {
                let out = self
                    .client
                    .batch_write_item()
                    .request_items(&self.table, pending)
                    .send()
                    .await
                    .map_err(map_sdk)?;
                pending = out
                    .unprocessed_items()
                    .and_then(|m| m.get(&self.table))
                    .cloned()
                    .unwrap_or_default();
                if !pending.is_empty() {
                    attempt += 1;
                    if attempt > BATCH_RETRIES {
                        return Err(StoreError::Throttled);
                    }
                    tokio::time::sleep(backoff(attempt)).await;
                }
            }
        }
        Ok(())
    }

    /// Fetches trends by key, in the order given (missing ones are skipped).
    async fn batch_get(&self, keys: &[String]) -> Result<Vec<Trend>, StoreError> {
        let mut found: HashMap<String, Trend> = HashMap::new();
        for chunk in keys.chunks(100) {
            let mut pending: Vec<Item> = chunk
                .iter()
                .map(|k| primary_key(trend_pk(k), TREND_SK))
                .collect();
            let mut attempt = 0;
            while !pending.is_empty() {
                let out = self
                    .client
                    .batch_get_item()
                    .request_items(
                        &self.table,
                        KeysAndAttributes::builder()
                            .set_keys(Some(pending))
                            .build()?,
                    )
                    .send()
                    .await
                    .map_err(map_sdk)?;
                for item in out
                    .responses()
                    .and_then(|r| r.get(&self.table))
                    .into_iter()
                    .flatten()
                {
                    let trend = parse_trend(item)?;
                    found.insert(trend.key(), trend);
                }
                pending = out
                    .unprocessed_keys()
                    .and_then(|m| m.get(&self.table))
                    .map(|k| k.keys().to_vec())
                    .unwrap_or_default();
                if !pending.is_empty() {
                    attempt += 1;
                    if attempt > BATCH_RETRIES {
                        return Err(StoreError::Throttled);
                    }
                    tokio::time::sleep(backoff(attempt)).await;
                }
            }
        }
        Ok(keys.iter().filter_map(|k| found.remove(k)).collect())
    }

    /// All word items in the term's partition whose suffix starts with `term`, deduplicated
    /// per trend, newest first.
    async fn matching_refs(&self, term: &str) -> Result<Vec<WordRef>, StoreError> {
        let prefix = truncate_chars(term, MAX_KEY_SUFFIX_CHARS);
        let mut refs: Vec<WordRef> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut start: Option<Item> = None;
        loop {
            let out = self
                .client
                .query()
                .table_name(&self.table)
                .key_condition_expression("#pk = :pk AND begins_with(#sk, :t)")
                .expression_attribute_names("#pk", "pk")
                .expression_attribute_names("#sk", "sk")
                .expression_attribute_names("#w", "w")
                .expression_attribute_values(":pk", s(word_pk(term)))
                .expression_attribute_values(":t", s(prefix))
                .projection_expression("#sk, #w")
                .set_exclusive_start_key(start)
                .send()
                .await
                .map_err(map_sdk)?;
            for item in out.items() {
                let Some(sk) = item.get("sk").and_then(|v| v.as_s().ok()) else {
                    continue;
                };
                let full = item
                    .get("w")
                    .and_then(|v| v.as_s().ok())
                    .map(String::as_str);
                if let Some(r) = WordRef::parse(sk, full) {
                    if r.suffix.starts_with(term) && seen.insert(r.key.clone()) {
                        refs.push(r);
                    }
                }
            }
            start = out.last_evaluated_key().cloned();
            if start.is_none() {
                break;
            }
        }
        refs.sort_by(|a, b| (&b.created_at, &b.key).cmp(&(&a.created_at, &a.key)));
        Ok(refs)
    }
}

fn backoff(attempt: u32) -> Duration {
    Duration::from_millis(50u64 << attempt.min(5))
}

#[async_trait]
impl Store for DynamoStore {
    async fn exists(&self, source_url: &str) -> Result<bool, StoreError> {
        let out = self
            .client
            .get_item()
            .table_name(&self.table)
            .set_key(Some(primary_key(
                trend_pk(&trend_key(source_url)),
                TREND_SK,
            )))
            .projection_expression("#pk")
            .expression_attribute_names("#pk", "pk")
            .send()
            .await
            .map_err(map_sdk)?;
        Ok(out.item().is_some())
    }

    async fn insert(&self, trend: &Trend) -> Result<InsertOutcome, StoreError> {
        let mut words: Vec<WriteRequest> = Vec::new();
        let mut tx = vec![
            TransactWriteItem::builder()
                .put(
                    Put::builder()
                        .table_name(&self.table)
                        .set_item(Some(trend_item(trend)))
                        .condition_expression("attribute_not_exists(pk)")
                        .build()?,
                )
                .build(),
            self.counter_update(1)?,
        ];
        for (i, r) in word_refs(trend).into_iter().enumerate() {
            if i < MAX_TX_WORDS {
                tx.push(
                    TransactWriteItem::builder()
                        .put(
                            Put::builder()
                                .table_name(&self.table)
                                .set_item(Some(r.item()))
                                .build()?,
                        )
                        .build(),
                );
            } else {
                words.push(
                    WriteRequest::builder()
                        .put_request(PutRequest::builder().set_item(Some(r.item())).build()?)
                        .build(),
                );
            }
        }
        match self.transact(tx).await? {
            TxOutcome::ConditionFailed => Ok(InsertOutcome::Duplicate),
            TxOutcome::Done => {
                self.batch_write(words).await?;
                Ok(InsertOutcome::Created)
            }
        }
    }

    async fn feed_page(&self, page: u32, size: u32) -> Result<(Vec<Trend>, u64), StoreError> {
        let total = self.count().await?;
        let offset = u64::from(page) * u64::from(size);
        // Never walk the index past the end (keeps deep page numbers cheap).
        if offset >= total || size == 0 {
            return Ok((Vec::new(), total));
        }
        let need = (offset + u64::from(size)) as usize;
        let mut items: Vec<Item> = Vec::with_capacity(need);
        let mut start: Option<Item> = None;
        loop {
            let limit = (need - items.len()).min(1000) as i32;
            let out = self
                .client
                .query()
                .table_name(&self.table)
                .index_name(GSI1)
                .key_condition_expression("gsi1pk = :p")
                .expression_attribute_values(":p", s(FEED_PK))
                .scan_index_forward(false)
                .limit(limit)
                .set_exclusive_start_key(start)
                .send()
                .await
                .map_err(map_sdk)?;
            items.extend(out.items().iter().cloned());
            start = out.last_evaluated_key().cloned();
            if items.len() >= need || start.is_none() {
                break;
            }
        }
        let content = items
            .iter()
            .skip(offset as usize)
            .take(size as usize)
            .map(parse_trend)
            .collect::<Result<Vec<_>, _>>()?;
        Ok((content, total))
    }

    async fn search_page(
        &self,
        term: &str,
        page: u32,
        size: u32,
    ) -> Result<(Vec<Trend>, u64), StoreError> {
        if term.is_empty() {
            return Ok((Vec::new(), 0));
        }
        let refs = self.matching_refs(term).await?;
        let keys: Vec<String> = super::page_slice(&refs, page, size)
            .into_iter()
            .map(|r| r.key)
            .collect();
        let content = if keys.is_empty() {
            Vec::new()
        } else {
            self.batch_get(&keys).await?
        };
        Ok((content, refs.len() as u64))
    }

    async fn delete(&self, source_url: &str) -> Result<bool, StoreError> {
        let key = trend_key(source_url);
        let out = self
            .client
            .get_item()
            .table_name(&self.table)
            .set_key(Some(primary_key(trend_pk(&key), TREND_SK)))
            .consistent_read(true)
            .send()
            .await
            .map_err(map_sdk)?;
        let Some(item) = out.item() else {
            return Ok(false);
        };
        let trend = parse_trend(item)?;
        let mut rest: Vec<WriteRequest> = Vec::new();
        let mut tx = vec![
            TransactWriteItem::builder()
                .delete(
                    Delete::builder()
                        .table_name(&self.table)
                        .set_key(Some(primary_key(trend_pk(&key), TREND_SK)))
                        .condition_expression("attribute_exists(pk)")
                        .build()?,
                )
                .build(),
            self.counter_update(-1)?,
        ];
        for (i, r) in word_refs(&trend).into_iter().enumerate() {
            let k = primary_key(word_pk(&r.suffix), &r.sk());
            if i < MAX_TX_WORDS {
                tx.push(
                    TransactWriteItem::builder()
                        .delete(
                            Delete::builder()
                                .table_name(&self.table)
                                .set_key(Some(k))
                                .build()?,
                        )
                        .build(),
                );
            } else {
                rest.push(
                    WriteRequest::builder()
                        .delete_request(DeleteRequest::builder().set_key(Some(k)).build()?)
                        .build(),
                );
            }
        }
        match self.transact(tx).await? {
            TxOutcome::ConditionFailed => Ok(false),
            TxOutcome::Done => {
                self.batch_write(rest).await?;
                Ok(true)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trend(tags: &[&str]) -> Trend {
        Trend {
            id: "id".into(),
            source_url: "https://e.com/a".into(),
            image_url: "https://e.com/a.png".into(),
            title: None,
            style_tags: tags.iter().map(|t| t.to_string()).collect(),
            primary_colors: vec![],
            created_at: CreatedAt::parse("2026-12-20T18:17:11.123456").expect("valid"),
        }
    }

    #[test]
    fn word_items_round_trip() {
        let t = trend(&["Neo-Brutalism", "Brutalism", "C#-Sharp"]);
        let refs = word_refs(&t);
        let suffixes: Vec<&str> = refs.iter().map(|r| r.suffix.as_str()).collect();
        assert_eq!(
            suffixes,
            vec!["brutalism", "c#-sharp", "neo-brutalism", "sharp"]
        );
        for r in &refs {
            let item = r.item();
            let sk = item["sk"].as_s().expect("sk");
            assert_eq!(WordRef::parse(sk, None).as_ref(), Some(r));
            assert_eq!(item["pk"].as_s().expect("pk"), &word_pk(&r.suffix));
            assert!(!item.contains_key("w"));
        }
    }

    #[test]
    fn long_suffix_is_cut_in_key_and_kept_in_attribute() {
        let long = "x".repeat(150);
        let t = trend(&[long.as_str()]);
        let r = &word_refs(&t)[0];
        let item = r.item();
        let sk = item["sk"].as_s().expect("sk");
        assert!(sk.starts_with(&"x".repeat(100)) && !sk.starts_with(&"x".repeat(101)));
        let full = item["w"].as_s().expect("w");
        assert_eq!(WordRef::parse(sk, Some(full)).as_ref(), Some(r));
    }

    #[test]
    fn trend_item_round_trip() {
        let mut t = trend(&["Bento"]);
        t.title = Some("T".into());
        t.primary_colors = vec!["#fff".into()];
        let item = trend_item(&t);
        assert_eq!(parse_trend(&item).expect("parses"), t);
        assert_eq!(item["gsi1pk"].as_s().expect("gsi1pk"), FEED_PK);
    }

    #[test]
    fn parse_rejects_garbage() {
        assert!(WordRef::parse("short", None).is_none());
        let bad = format!("abc-{}-{}", "2026-12-20T18:17:11.123456", "0".repeat(32));
        assert!(WordRef::parse(&bad, None).is_none());
    }
}
