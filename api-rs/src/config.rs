use std::time::Duration;

use sha2::{Digest, Sha256};

/// Runtime configuration, read once at cold start.
#[derive(Clone)]
pub struct Config {
    pub table_name: String,
    /// SHA-256 of the shared secret. Comparing digests in constant time hides both the
    /// content and the length of the expected secret.
    pub auth_secret_digest: [u8; 32],
    pub rate_limit_capacity: u32,
    pub rate_limit_window: Duration,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("missing environment variable {0}")]
    Missing(&'static str),
    #[error("invalid value for {0}")]
    Invalid(&'static str),
}

/// Secrets shorter than this are rejected at startup (the production secret is 44 chars).
const MIN_SECRET_LEN: usize = 16;

impl Config {
    pub fn new(table_name: impl Into<String>, secret: &str) -> Self {
        Self {
            table_name: table_name.into(),
            auth_secret_digest: Sha256::digest(secret.as_bytes()).into(),
            rate_limit_capacity: 100,
            rate_limit_window: Duration::from_secs(60),
        }
    }

    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let table = get("TABLE_NAME")
            .filter(|v| !v.is_empty())
            .ok_or(ConfigError::Missing("TABLE_NAME"))?;
        let secret = get("KRETEA_AUTH_SECRET").ok_or(ConfigError::Missing("KRETEA_AUTH_SECRET"))?;
        if secret.len() < MIN_SECRET_LEN {
            return Err(ConfigError::Invalid("KRETEA_AUTH_SECRET"));
        }
        let mut config = Self::new(table, &secret);
        if let Some(v) = get("RATE_LIMIT_CAPACITY") {
            config.rate_limit_capacity = v
                .parse()
                .ok()
                .filter(|n| *n > 0)
                .ok_or(ConfigError::Invalid("RATE_LIMIT_CAPACITY"))?;
        }
        if let Some(v) = get("RATE_LIMIT_MINUTES") {
            let minutes: u64 = v
                .parse()
                .ok()
                .filter(|n| *n > 0)
                .ok_or(ConfigError::Invalid("RATE_LIMIT_MINUTES"))?;
            config.rate_limit_window = Duration::from_secs(minutes * 60);
        }
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k| map.get(k).cloned()
    }

    #[test]
    fn requires_table_and_strong_secret() {
        assert!(Config::from_lookup(lookup(&[])).is_err());
        assert!(Config::from_lookup(lookup(&[("TABLE_NAME", "t")])).is_err());
        assert!(Config::from_lookup(lookup(&[
            ("TABLE_NAME", "t"),
            ("KRETEA_AUTH_SECRET", "short")
        ]))
        .is_err());
        let c = Config::from_lookup(lookup(&[
            ("TABLE_NAME", "t"),
            ("KRETEA_AUTH_SECRET", "0123456789abcdef"),
        ]))
        .expect("valid config");
        assert_eq!(c.table_name, "t");
        assert_eq!(c.rate_limit_capacity, 100);
        assert_eq!(c.rate_limit_window, Duration::from_secs(60));
    }

    #[test]
    fn rate_limit_overrides() {
        let base = [
            ("TABLE_NAME", "t"),
            ("KRETEA_AUTH_SECRET", "0123456789abcdef"),
        ];
        let mut with = base.to_vec();
        with.extend([("RATE_LIMIT_CAPACITY", "5"), ("RATE_LIMIT_MINUTES", "2")]);
        let c = Config::from_lookup(lookup(&with)).expect("valid config");
        assert_eq!(c.rate_limit_capacity, 5);
        assert_eq!(c.rate_limit_window, Duration::from_secs(120));
        let mut bad = base.to_vec();
        bad.push(("RATE_LIMIT_CAPACITY", "0"));
        assert!(Config::from_lookup(lookup(&bad)).is_err());
    }
}
