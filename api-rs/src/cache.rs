//! Small per-instance response cache for feed/search pages (the Spring API cached these in
//! Caffeine). A warm Lambda instance answers repeated page requests without touching
//! DynamoDB, which keeps read capacity free. Cleared on a successful ingest in the same
//! instance; other instances serve at most `ttl` old data, the same as `Cache-Control`.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct ResponseCache {
    ttl: Duration,
    max_entries: usize,
    entries: Mutex<HashMap<String, (Instant, String)>>,
}

impl ResponseCache {
    pub fn new(ttl: Duration, max_entries: usize) -> Self {
        Self {
            ttl,
            max_entries,
            entries: Mutex::new(HashMap::new()),
        }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        let entries = self.entries.lock().ok()?;
        entries
            .get(key)
            .filter(|(at, _)| at.elapsed() < self.ttl)
            .map(|(_, body)| body.clone())
    }

    pub fn put(&self, key: String, body: String) {
        if let Ok(mut entries) = self.entries.lock() {
            if entries.len() >= self.max_entries {
                let ttl = self.ttl;
                entries.retain(|_, (at, _)| at.elapsed() < ttl);
                if entries.len() >= self.max_entries {
                    entries.clear();
                }
            }
            entries.insert(key, (Instant::now(), body));
        }
    }

    pub fn clear(&self) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expires_and_bounds() {
        let c = ResponseCache::new(Duration::from_secs(60), 2);
        c.put("a".into(), "1".into());
        assert_eq!(c.get("a").as_deref(), Some("1"));
        c.put("b".into(), "2".into());
        c.put("c".into(), "3".into());
        assert_eq!(c.get("c").as_deref(), Some("3"));
        c.clear();
        assert!(c.get("c").is_none());
        let short = ResponseCache::new(Duration::ZERO, 2);
        short.put("a".into(), "1".into());
        assert!(short.get("a").is_none());
    }
}
