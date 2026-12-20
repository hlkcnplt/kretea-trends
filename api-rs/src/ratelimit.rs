//! Per-IP fixed-window limit for GET requests, kept per Lambda instance. It is a best-effort
//! guard (each warm instance counts on its own) that keeps a single client from draining
//! the table's read capacity; the hard cost cap is DynamoDB's provisioned capacity.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct RateLimiter {
    capacity: u32,
    window: Duration,
    max_clients: usize,
    windows: Mutex<HashMap<String, (Instant, u32)>>,
}

impl RateLimiter {
    pub fn new(capacity: u32, window: Duration) -> Self {
        Self {
            capacity,
            window,
            max_clients: 100_000,
            windows: Mutex::new(HashMap::new()),
        }
    }

    pub fn retry_after_secs(&self) -> u64 {
        self.window.as_secs().max(1)
    }

    /// Records a request from `client`; false when it is over the limit.
    pub fn allow(&self, client: &str) -> bool {
        let Ok(mut windows) = self.windows.lock() else {
            return true;
        };
        let now = Instant::now();
        if windows.len() >= self.max_clients {
            let window = self.window;
            windows.retain(|_, (start, _)| now.duration_since(*start) < window);
        }
        let entry = windows.entry(client.to_string()).or_insert((now, 0));
        if now.duration_since(entry.0) >= self.window {
            *entry = (now, 0);
        }
        if entry.1 >= self.capacity {
            return false;
        }
        entry.1 += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_per_client() {
        let l = RateLimiter::new(2, Duration::from_secs(60));
        assert!(l.allow("a"));
        assert!(l.allow("a"));
        assert!(!l.allow("a"));
        assert!(l.allow("b"));
        assert_eq!(l.retry_after_secs(), 60);
        let reset = RateLimiter::new(1, Duration::ZERO);
        assert!(reset.allow("a"));
        assert!(reset.allow("a"));
    }
}
