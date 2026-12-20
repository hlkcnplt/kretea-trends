//! Ingest body validation with the same rules (and messages) as the Spring DTO
//! `TrendIngestRequest` with Jakarta Bean Validation.

use serde::Deserialize;

/// Raw ingest body. Everything is optional here so that missing fields become validation
/// errors (400 with field messages), not parse errors. Unknown fields are ignored.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestRequest {
    pub source_url: Option<String>,
    pub image_url: Option<String>,
    pub title: Option<String>,
    pub style_tags: Option<Vec<Option<String>>>,
    pub primary_colors: Option<Vec<Option<String>>>,
}

/// A validated ingest request.
#[derive(Debug, Clone, PartialEq)]
pub struct NewTrend {
    pub source_url: String,
    pub image_url: String,
    pub title: Option<String>,
    pub style_tags: Vec<String>,
    pub primary_colors: Vec<String>,
}

pub const MAX_URL: usize = 1000;
pub const MAX_TITLE: usize = 500;
pub const MAX_TAG: usize = 255;
pub const MAX_ITEMS: usize = 20;

const BLANK: &str = "must not be blank";
const NOT_URL: &str = "must be an http(s) URL";
const NOT_HEX: &str = "must be a hex color like #1a2b3c";

/// Java string length (UTF-16 code units), which is what `@Size` counts.
pub fn java_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `@NotBlank`: not null and not only whitespace.
pub fn is_blank(s: &str) -> bool {
    s.chars().all(char::is_whitespace)
}

fn java_ascii_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r')
}

/// `(?i)^https?://\S+$`, matched against the whole string.
pub fn is_http_url(s: &str) -> bool {
    let lower_prefix = |p: &str| s.get(..p.len()).is_some_and(|h| h.eq_ignore_ascii_case(p));
    let rest = if lower_prefix("https://") {
        &s[8..]
    } else if lower_prefix("http://") {
        &s[7..]
    } else {
        return false;
    };
    !rest.is_empty() && !rest.chars().any(java_ascii_space)
}

/// `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`.
pub fn is_hex_color(s: &str) -> bool {
    match s.strip_prefix('#') {
        Some(h) => matches!(h.len(), 3 | 4 | 6 | 8) && h.chars().all(|c| c.is_ascii_hexdigit()),
        None => false,
    }
}

fn size_msg(max: usize) -> String {
    format!("size must be between 0 and {max}")
}

fn check_url(field: &str, value: Option<&str>, errors: &mut Vec<String>) {
    match value {
        None => errors.push(format!("{field} {BLANK}")),
        Some(v) => {
            if is_blank(v) {
                errors.push(format!("{field} {BLANK}"));
            }
            if java_len(v) > MAX_URL {
                errors.push(format!("{field} {}", size_msg(MAX_URL)));
            }
            if !is_http_url(v) {
                errors.push(format!("{field} {NOT_URL}"));
            }
        }
    }
}

fn check_list(
    field: &str,
    list: Option<&[Option<String>]>,
    errors: &mut Vec<String>,
    check_item: impl Fn(&str) -> Option<String>,
) -> Vec<String> {
    let Some(list) = list else {
        return Vec::new();
    };
    if list.len() > MAX_ITEMS {
        errors.push(format!("{field} {}", size_msg(MAX_ITEMS)));
    }
    let mut out = Vec::with_capacity(list.len());
    for (i, item) in list.iter().enumerate() {
        match item {
            Some(v) if !is_blank(v) => {
                if let Some(msg) = check_item(v) {
                    errors.push(format!("{field}[{i}] {msg}"));
                }
                out.push(v.clone());
            }
            Some(v) => {
                errors.push(format!("{field}[{i}] {BLANK}"));
                // A blank color also fails the pattern, as in Bean Validation.
                if let Some(msg) = check_item(v) {
                    errors.push(format!("{field}[{i}] {msg}"));
                }
            }
            None => errors.push(format!("{field}[{i}] {BLANK}")),
        }
    }
    out
}

impl IngestRequest {
    /// Validates the request. On failure returns the message for the 400 response:
    /// field errors sorted and joined with "; " (as the Spring exception handler did).
    pub fn validate(self) -> Result<NewTrend, String> {
        let mut errors = Vec::new();
        check_url("sourceUrl", self.source_url.as_deref(), &mut errors);
        check_url("imageUrl", self.image_url.as_deref(), &mut errors);
        if let Some(t) = &self.title {
            if java_len(t) > MAX_TITLE {
                errors.push(format!("title {}", size_msg(MAX_TITLE)));
            }
        }
        let style_tags = check_list("styleTags", self.style_tags.as_deref(), &mut errors, |v| {
            (java_len(v) > MAX_TAG).then(|| size_msg(MAX_TAG))
        });
        let primary_colors = check_list(
            "primaryColors",
            self.primary_colors.as_deref(),
            &mut errors,
            |v| (!is_hex_color(v)).then(|| NOT_HEX.to_string()),
        );
        if !errors.is_empty() {
            errors.sort();
            return Err(errors.join("; "));
        }
        Ok(NewTrend {
            source_url: self.source_url.unwrap_or_default(),
            image_url: self.image_url.unwrap_or_default(),
            title: self.title,
            style_tags,
            primary_colors,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(json: &str) -> IngestRequest {
        serde_json::from_str(json).expect("valid json")
    }

    #[test]
    fn urls() {
        assert!(is_http_url("https://example.com/a"));
        assert!(is_http_url("HTTP://x"));
        assert!(!is_http_url("ftp://x"));
        assert!(!is_http_url("https://"));
        assert!(!is_http_url("https://a b"));
        assert!(!is_http_url("https://a\n"));
        assert!(!is_http_url(""));
    }

    #[test]
    fn colors() {
        for ok in ["#fff", "#ffff", "#1A2b3C", "#11223344"] {
            assert!(is_hex_color(ok), "{ok}");
        }
        for bad in ["red", "#12", "#12345", "123456", "#ggg", "#1234567", "#"] {
            assert!(!is_hex_color(bad), "{bad}");
        }
    }

    #[test]
    fn valid_body() {
        let t = req(
            r##"{"sourceUrl":"https://example.com/a","imageUrl":"https://example.com/a.png",
            "title":"T","styleTags":["Bento"],"primaryColors":["#fff"],"extra":1}"##,
        )
        .validate()
        .expect("valid");
        assert_eq!(t.style_tags, vec!["Bento"]);
        assert_eq!(t.title.as_deref(), Some("T"));
    }

    #[test]
    fn missing_lists_default_to_empty() {
        let t = req(
            r#"{"sourceUrl":"https://e.com/a","imageUrl":"https://e.com/a.png","styleTags":null}"#,
        )
        .validate()
        .expect("valid");
        assert!(t.style_tags.is_empty() && t.primary_colors.is_empty() && t.title.is_none());
    }

    #[test]
    fn invalid_body_lists_sorted_errors() {
        let err = req(r#"{"sourceUrl":"ftp://x","imageUrl":"","styleTags":["ok",""]}"#)
            .validate()
            .expect_err("invalid");
        assert_eq!(
            err,
            "imageUrl must be an http(s) URL; imageUrl must not be blank; \
             sourceUrl must be an http(s) URL; styleTags[1] must not be blank"
        );
    }

    #[test]
    fn limits() {
        let long_tag = format!(
            r#"{{"sourceUrl":"https://e.com/a","imageUrl":"https://e.com/a.png","styleTags":["{}"]}}"#,
            "x".repeat(256)
        );
        assert!(req(&long_tag).validate().is_err());
        let tags = vec!["\"t\""; 21].join(",");
        let many = format!(
            r#"{{"sourceUrl":"https://e.com/a","imageUrl":"https://e.com/a.png","styleTags":[{tags}]}}"#
        );
        assert_eq!(
            req(&many).validate().expect_err("too many"),
            "styleTags size must be between 0 and 20"
        );
        let long_title = format!(
            r#"{{"sourceUrl":"https://e.com/a","imageUrl":"https://e.com/a.png","title":"{}"}}"#,
            "x".repeat(501)
        );
        assert!(req(&long_title).validate().is_err());
        let long_url = format!(
            r#"{{"sourceUrl":"https://e.com/{}","imageUrl":"https://e.com/a.png"}}"#,
            "x".repeat(1000)
        );
        assert!(req(&long_url).validate().is_err());
        let null_item = r#"{"sourceUrl":"https://e.com/a","imageUrl":"https://e.com/a.png","primaryColors":[null]}"#;
        assert_eq!(
            req(null_item).validate().expect_err("null color"),
            "primaryColors[0] must not be blank"
        );
    }
}
