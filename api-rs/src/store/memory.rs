//! In-memory [`Store`] for tests and local experiments.

use std::sync::Mutex;

use async_trait::async_trait;

use super::{page_slice, InsertOutcome, Store, StoreError};
use crate::model::Trend;
use crate::search::trend_matches;

#[derive(Default)]
pub struct MemoryStore {
    trends: Mutex<Vec<Trend>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn sorted(&self) -> Result<Vec<Trend>, StoreError> {
        let trends = self
            .trends
            .lock()
            .map_err(|_| StoreError::Backend("poisoned".into()))?;
        let mut all = trends.clone();
        all.sort_by(|a, b| (&b.created_at, b.key()).cmp(&(&a.created_at, a.key())));
        Ok(all)
    }
}

#[async_trait]
impl Store for MemoryStore {
    async fn exists(&self, source_url: &str) -> Result<bool, StoreError> {
        Ok(self.sorted()?.iter().any(|t| t.source_url == source_url))
    }

    async fn insert(&self, trend: &Trend) -> Result<InsertOutcome, StoreError> {
        let mut trends = self
            .trends
            .lock()
            .map_err(|_| StoreError::Backend("poisoned".into()))?;
        if trends.iter().any(|t| t.source_url == trend.source_url) {
            return Ok(InsertOutcome::Duplicate);
        }
        trends.push(trend.clone());
        Ok(InsertOutcome::Created)
    }

    async fn feed_page(&self, page: u32, size: u32) -> Result<(Vec<Trend>, u64), StoreError> {
        let all = self.sorted()?;
        Ok((page_slice(&all, page, size), all.len() as u64))
    }

    async fn search_page(
        &self,
        term: &str,
        page: u32,
        size: u32,
    ) -> Result<(Vec<Trend>, u64), StoreError> {
        let matching: Vec<Trend> = self
            .sorted()?
            .into_iter()
            .filter(|t| trend_matches(&t.style_tags, term))
            .collect();
        Ok((page_slice(&matching, page, size), matching.len() as u64))
    }

    async fn delete(&self, source_url: &str) -> Result<bool, StoreError> {
        let mut trends = self
            .trends
            .lock()
            .map_err(|_| StoreError::Backend("poisoned".into()))?;
        let before = trends.len();
        trends.retain(|t| t.source_url != source_url);
        Ok(trends.len() != before)
    }
}
