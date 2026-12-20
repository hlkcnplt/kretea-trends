use async_trait::async_trait;

use crate::model::Trend;

pub mod dynamo;
pub mod memory;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// Provisioned capacity exhausted (after the SDK's own retries).
    #[error("storage throttled")]
    Throttled,
    #[error("storage error: {0}")]
    Backend(String),
    #[error("corrupt item: {0}")]
    Corrupt(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertOutcome {
    Created,
    Duplicate,
}

/// Persistence used by the handlers. Pages are newest first.
#[async_trait]
pub trait Store: Send + Sync {
    async fn exists(&self, source_url: &str) -> Result<bool, StoreError>;

    /// Inserts the trend unless one with the same `source_url` exists.
    async fn insert(&self, trend: &Trend) -> Result<InsertOutcome, StoreError>;

    /// One feed page and the total number of trends.
    async fn feed_page(&self, page: u32, size: u32) -> Result<(Vec<Trend>, u64), StoreError>;

    /// One page of trends with a tag matching the normalized `term` (see `search`), and the
    /// total number of matching trends.
    async fn search_page(
        &self,
        term: &str,
        page: u32,
        size: u32,
    ) -> Result<(Vec<Trend>, u64), StoreError>;

    /// Removes a trend and everything derived from it. Used by the admin tool only.
    async fn delete(&self, source_url: &str) -> Result<bool, StoreError>;
}

/// `offset..offset+size` of `items`, empty when out of range.
pub(crate) fn page_slice<T: Clone>(items: &[T], page: u32, size: u32) -> Vec<T> {
    let offset = u64::from(page) * u64::from(size);
    if offset >= items.len() as u64 {
        return Vec::new();
    }
    let start = offset as usize;
    let end = (start + size as usize).min(items.len());
    items[start..end].to_vec()
}
