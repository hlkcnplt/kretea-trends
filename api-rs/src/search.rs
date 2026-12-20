//! Word-prefix tag matching, identical to the Spring repository query: a tag matches when
//! the lower-cased tag, or the part after any space or hyphen in it, starts with the
//! trimmed, lower-cased term. "red" matches "Red", "Dark-Red" and "Red Accent" but not
//! "Bored". The term is matched literally (no wildcards).

/// Java's `String.trim()`: strips chars <= U+0020 from both ends.
pub fn java_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= ' ')
}

/// The normalized search term (what tags are compared against).
pub fn normalize_term(raw: &str) -> String {
    java_trim(raw).to_lowercase()
}

/// Every lower-cased suffix of `tag` that starts a word: the whole tag plus the remainder
/// after each space or hyphen. Empty suffixes are skipped; duplicates removed.
pub fn word_suffixes(tag: &str) -> Vec<String> {
    let lower = tag.to_lowercase();
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: &str| {
        if !s.is_empty() && !out.iter().any(|o| o == s) {
            out.push(s.to_string());
        }
    };
    push(&lower);
    for (i, c) in lower.char_indices() {
        if c == ' ' || c == '-' {
            push(&lower[i + c.len_utf8()..]);
        }
    }
    out
}

/// True when any word-start suffix of `tag` begins with the normalized `term`.
pub fn tag_matches(tag: &str, term: &str) -> bool {
    word_suffixes(tag).iter().any(|s| s.starts_with(term))
}

pub fn trend_matches(tags: &[String], term: &str) -> bool {
    tags.iter().any(|t| tag_matches(t, term))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffixes() {
        assert_eq!(
            word_suffixes("Neo-Brutalism"),
            vec!["neo-brutalism", "brutalism"]
        );
        assert_eq!(
            word_suffixes("Red Accent-X"),
            vec!["red accent-x", "accent-x", "x"]
        );
        assert_eq!(word_suffixes("a-"), vec!["a-"]);
    }

    #[test]
    fn word_prefix_semantics() {
        let t = normalize_term;
        assert!(tag_matches("Dark-Red", &t("red")));
        assert!(tag_matches("Red Accent", &t(" RED ")));
        assert!(tag_matches("Red Accent", &t("red acc")));
        assert!(tag_matches("Dark-Red", &t("dark-red")));
        assert!(!tag_matches("Bored Panda", &t("red")));
        assert!(!tag_matches("Bored Panda", &t("ore")));
        assert!(tag_matches("Neo-Brutalism", &t("brutal")));
        assert!(!tag_matches("Neo-Brutalism", &t("rutal")));
        assert!(tag_matches("100%_Pure", &t("100%_")));
        assert!(!tag_matches("100%_Pure", &t("1_0")));
        assert!(!tag_matches("100%_Pure", &t("%")));
    }
}
