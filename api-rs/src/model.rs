use std::sync::atomic::{AtomicI64, Ordering};

use chrono::{DateTime, Utc};
use serde::{Serialize, Serializer};
use sha2::{Digest, Sha256};

/// Creation time with microsecond precision, kept in UTC as a fixed-width,
/// lexicographically sortable string (`2026-12-20T18:17:11.123456`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CreatedAt(String);

/// Length of the stored form.
pub const CREATED_AT_LEN: usize = 26;

static LAST_MICROS: AtomicI64 = AtomicI64::new(0);

impl CreatedAt {
    /// Current time, strictly increasing within this process so the feed order of trends
    /// ingested back to back is stable.
    pub fn now() -> Self {
        let now = Utc::now().timestamp_micros();
        let mut prev = LAST_MICROS.load(Ordering::Relaxed);
        loop {
            let next = now.max(prev + 1);
            match LAST_MICROS.compare_exchange_weak(
                prev,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return Self::from_micros(next),
                Err(actual) => prev = actual,
            }
        }
    }

    pub fn from_micros(micros: i64) -> Self {
        let dt = DateTime::<Utc>::from_timestamp_micros(micros).unwrap_or_default();
        Self(dt.format("%Y-%m-%dT%H:%M:%S%.6f").to_string())
    }

    /// Accepts the stored form only.
    pub fn parse(stored: &str) -> Option<Self> {
        let ok = stored.len() == CREATED_AT_LEN
            && chrono::NaiveDateTime::parse_from_str(stored, "%Y-%m-%dT%H:%M:%S%.6f").is_ok();
        ok.then(|| Self(stored.to_string()))
    }

    pub fn as_stored(&self) -> &str {
        &self.0
    }

    /// The JSON form Jackson produced for `LocalDateTime` in the Spring API: ISO local date
    /// time without zone, fraction trimmed of trailing zeros (omitted when zero).
    pub fn to_json_form(&self) -> String {
        let (base, fraction) = self.0.split_at(19);
        let digits = fraction.trim_start_matches('.').trim_end_matches('0');
        if digits.is_empty() {
            base.to_string()
        } else {
            format!("{base}.{digits}")
        }
    }
}

impl Serialize for CreatedAt {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_json_form())
    }
}

/// A stored design trend. Field names and order match the Spring `Trend` entity's JSON.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trend {
    pub id: String,
    pub source_url: String,
    pub image_url: String,
    pub title: Option<String>,
    pub style_tags: Vec<String>,
    pub primary_colors: Vec<String>,
    pub created_at: CreatedAt,
}

impl Trend {
    /// Storage key of this trend (derived from `sourceUrl`).
    pub fn key(&self) -> String {
        trend_key(&self.source_url)
    }
}

/// Stable storage key for a sourceUrl: first 128 bits of its SHA-256, as 32 hex chars.
/// The duplicate check and `/exists` become a single key lookup.
pub fn trend_key(source_url: &str) -> String {
    let digest = Sha256::digest(source_url.as_bytes());
    hex::encode(&digest[..16])
}

/// Length of [`trend_key`] output.
pub const TREND_KEY_LEN: usize = 32;

/// Public id for a new trend: the same 128 bits formatted as an RFC 9562 version 8 UUID,
/// so ids keep the UUID shape the Spring API used.
pub fn trend_id(source_url: &str) -> String {
    let digest = Sha256::digest(source_url.as_bytes());
    let mut b = [0u8; 16];
    b.copy_from_slice(&digest[..16]);
    b[6] = (b[6] & 0x0f) | 0x80; // version 8
    b[8] = (b[8] & 0x3f) | 0x80; // RFC 4122 variant
    let h = hex::encode(b);
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SortInfo {
    pub sorted: bool,
    pub empty: bool,
    pub unsorted: bool,
}

const SORT_BY_CREATED_AT: SortInfo = SortInfo {
    sorted: true,
    empty: false,
    unsorted: false,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pageable {
    pub page_number: u32,
    pub page_size: u32,
    pub sort: SortInfo,
    pub offset: u64,
    pub paged: bool,
    pub unpaged: bool,
}

/// Same JSON shape (and field order) Spring Data's `PageImpl` serialized to.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub content: Vec<T>,
    pub pageable: Pageable,
    pub last: bool,
    pub total_pages: u64,
    pub total_elements: u64,
    pub first: bool,
    pub size: u32,
    pub number: u32,
    pub sort: SortInfo,
    pub number_of_elements: usize,
    pub empty: bool,
}

impl<T> Page<T> {
    pub fn new(content: Vec<T>, page: u32, size: u32, total: u64) -> Self {
        let offset = u64::from(page) * u64::from(size);
        // PageImpl corrects the total when the last page is shorter than the stored count says.
        let total = if !content.is_empty() && offset + u64::from(size) > total {
            offset + content.len() as u64
        } else {
            total
        };
        let total_pages = total.div_ceil(u64::from(size.max(1)));
        let number_of_elements = content.len();
        Self {
            empty: content.is_empty(),
            content,
            pageable: Pageable {
                page_number: page,
                page_size: size,
                sort: SORT_BY_CREATED_AT,
                offset,
                paged: true,
                unpaged: false,
            },
            last: u64::from(page) + 1 >= total_pages,
            total_pages,
            total_elements: total,
            first: page == 0,
            size,
            number: page,
            sort: SORT_BY_CREATED_AT,
            number_of_elements,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn created_at_json_form_matches_jackson() {
        let c = CreatedAt::parse("2026-12-20T18:17:11.123400").expect("valid");
        assert_eq!(c.to_json_form(), "2026-12-20T18:17:11.1234");
        let c = CreatedAt::parse("2026-12-20T18:17:11.000000").expect("valid");
        assert_eq!(c.to_json_form(), "2026-12-20T18:17:11");
        assert!(CreatedAt::parse("2026-12-20T18:17:11").is_none());
        assert!(CreatedAt::parse("garbage-garbage-garbage-ga").is_none());
    }

    #[test]
    fn created_at_is_strictly_increasing_and_fixed_width() {
        let a = CreatedAt::now();
        let b = CreatedAt::now();
        assert!(b > a);
        assert_eq!(a.as_stored().len(), CREATED_AT_LEN);
    }

    #[test]
    fn key_and_id_are_stable() {
        let k = trend_key("https://example.com/a");
        assert_eq!(k.len(), TREND_KEY_LEN);
        assert_eq!(k, trend_key("https://example.com/a"));
        assert_ne!(k, trend_key("https://example.com/b"));
        let id = trend_id("https://example.com/a");
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "8");
        assert!(matches!(&id[19..20], "8" | "9" | "a" | "b"));
    }

    #[test]
    fn page_math() {
        let p: Page<u8> = Page::new(vec![1, 2], 0, 2, 5);
        assert_eq!(p.total_pages, 3);
        assert!(p.first && !p.last && !p.empty);
        let p: Page<u8> = Page::new(vec![5], 2, 2, 5);
        assert!(p.last && !p.first);
        assert_eq!(p.pageable.offset, 4);
        let p: Page<u8> = Page::new(vec![], 0, 20, 0);
        assert_eq!(p.total_pages, 0);
        assert!(p.first && p.last && p.empty);
    }

    #[test]
    fn page_json_has_spring_fields() {
        let v = serde_json::to_value(Page::<u8>::new(vec![], 0, 2, 0)).expect("serializes");
        let expected = serde_json::json!({"content":[],"pageable":{"pageNumber":0,"pageSize":2,
            "sort":{"sorted":true,"empty":false,"unsorted":false},"offset":0,"paged":true,"unpaged":false},
            "last":true,"totalPages":0,"totalElements":0,"first":true,"size":2,"number":0,
            "sort":{"sorted":true,"empty":false,"unsorted":false},"numberOfElements":0,"empty":true});
        assert_eq!(v, expected);
    }
}
