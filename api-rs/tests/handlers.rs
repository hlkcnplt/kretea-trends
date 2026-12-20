//! Handler tests against the in-memory store, ported from the Spring tests
//! (`TrendControllerTest`, `TrendRepositoryTest`).

use std::collections::HashMap;
use std::sync::Arc;

use kretea_trends_api::store::memory::MemoryStore;
use kretea_trends_api::store::Store;
use kretea_trends_api::{App, Config};
use lambda_http::http::{Method, StatusCode};
use lambda_http::{Body, Request, RequestExt, Response};
use serde_json::Value;

const SECRET: &str = "test-secret-0123456789";

const VALID_BODY: &str = r##"{"sourceUrl":"https://example.com/a","imageUrl":"https://example.com/a.png",
 "title":"T","styleTags":["Bento"],"primaryColors":["#fff"]}"##;

fn app() -> App {
    App::new(&Config::new("t", SECRET), Arc::new(MemoryStore::new()))
}

fn app_with_limit(capacity: u32) -> App {
    let mut c = Config::new("t", SECRET);
    c.rate_limit_capacity = capacity;
    App::new(&c, Arc::new(MemoryStore::new()))
}

struct Req {
    method: Method,
    uri: String,
    headers: Vec<(&'static str, String)>,
    body: Option<String>,
}

fn get(uri: &str) -> Req {
    Req {
        method: Method::GET,
        uri: uri.to_string(),
        headers: vec![],
        body: None,
    }
}

fn post(uri: &str, body: &str) -> Req {
    Req {
        method: Method::POST,
        uri: uri.to_string(),
        headers: vec![("content-type", "application/json".into())],
        body: Some(body.to_string()),
    }
}

impl Req {
    fn auth(mut self, secret: &str) -> Self {
        self.headers.push(("x-kretea-auth", secret.to_string()));
        self
    }

    fn method(mut self, m: Method) -> Self {
        self.method = m;
        self
    }

    fn build(self) -> Request {
        let mut b = lambda_http::http::Request::builder()
            .method(self.method)
            .uri(&self.uri);
        for (k, v) in &self.headers {
            b = b.header(*k, v);
        }
        let body = self.body.map(Body::from).unwrap_or(Body::Empty);
        let req = b.body(body).expect("request");
        // Function URLs deliver parsed query parameters; mimic that.
        let mut params: HashMap<String, Vec<String>> = HashMap::new();
        if let Some(q) = self.uri.split_once('?').map(|(_, q)| q) {
            for pair in q.split('&').filter(|p| !p.is_empty()) {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                params.entry(decode(k)).or_default().push(decode(v));
            }
        }
        req.with_query_string_parameters(params)
    }
}

fn decode(s: &str) -> String {
    let bytes = s.replace('+', " ").into_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 3 <= bytes.len() {
            if let Ok(b) = u8::from_str_radix(&String::from_utf8_lossy(&bytes[i + 1..i + 3]), 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

async fn call(app: &App, r: Req) -> Response<Body> {
    app.handle(r.build()).await
}

fn json(resp: &Response<Body>) -> Value {
    serde_json::from_slice(resp.body().as_ref()).expect("json body")
}

async fn ingest(app: &App, url: &str, tags: &[&str]) {
    let tags: Vec<String> = tags.iter().map(|t| format!("\"{t}\"")).collect();
    let body = format!(
        r#"{{"sourceUrl":"{url}","imageUrl":"{url}.png","styleTags":[{}]}}"#,
        tags.join(",")
    );
    let resp = call(app, post("/v1/trends/ingest", &body).auth(SECRET)).await;
    assert_eq!(resp.status(), StatusCode::CREATED, "ingest {url}");
}

async fn search(app: &App, tag: &str, size: u32) -> Value {
    let uri = format!(
        "/v1/trends/search?tag={}&size={size}",
        tag.replace('%', "%25").replace(' ', "%20")
    );
    let resp = call(app, get(&uri)).await;
    assert_eq!(resp.status(), StatusCode::OK, "search {tag}");
    json(&resp)
}

fn urls(page: &Value) -> Vec<String> {
    page["content"]
        .as_array()
        .expect("content")
        .iter()
        .map(|t| t["sourceUrl"].as_str().expect("url").to_string())
        .collect()
}

// ---- auth ----

#[tokio::test]
async fn ingest_without_or_with_wrong_auth_is_401() {
    let app = app();
    let r = call(&app, post("/v1/trends/ingest", VALID_BODY)).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    assert!(r.body().is_empty());
    let r = call(&app, post("/v1/trends/ingest", VALID_BODY).auth("nope")).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let r = call(
        &app,
        post("/v1/trends/ingest", VALID_BODY).auth(&format!("{SECRET}x")),
    )
    .await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let feed = json(&call(&app, get("/v1/trends")).await);
    assert_eq!(feed["totalElements"], 0);
}

#[tokio::test]
async fn path_variants_cannot_bypass_auth() {
    let app = app();
    for uri in [
        "/v1/trends/%69ngest",
        "/v1;x=1/trends/ingest",
        "/v1/trends;x/ingest",
        "/v1/trends/ingest;x=1",
        "/v1/%74rends/ingest",
        "/V1/trends/INGEST",
        "/v1//trends/ingest",
        "/v1/trends/ingest/",
    ] {
        let r = call(&app, post(uri, VALID_BODY)).await;
        assert!(r.status().is_client_error(), "{uri}: {}", r.status());
    }
    let feed = json(&call(&app, get("/v1/trends")).await);
    assert_eq!(feed["totalElements"], 0);
}

#[tokio::test]
async fn exists_requires_auth_and_returns_flag() {
    let app = app();
    let r = call(
        &app,
        get("/v1/trends/exists?sourceUrl=https://example.com/a"),
    )
    .await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let r = call(
        &app,
        get("/v1/trends/exists?sourceUrl=https://example.com/a").auth(SECRET),
    )
    .await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(json(&r), serde_json::json!({"exists": false}));
    call(&app, post("/v1/trends/ingest", VALID_BODY).auth(SECRET)).await;
    let r = call(
        &app,
        get("/v1/trends/exists?sourceUrl=https://example.com/a").auth(SECRET),
    )
    .await;
    assert_eq!(json(&r), serde_json::json!({"exists": true}));
}

#[tokio::test]
async fn exists_validates_param() {
    let app = app();
    let r = call(&app, get("/v1/trends/exists").auth(SECRET)).await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json(&r)["error"], "Invalid or missing request parameter");
    let r = call(&app, get("/v1/trends/exists?sourceUrl=%20").auth(SECRET)).await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json(&r)["error"], "Invalid request parameters");
    let long = format!("/v1/trends/exists?sourceUrl={}", "x".repeat(1001));
    assert_eq!(
        call(&app, get(&long).auth(SECRET)).await.status(),
        StatusCode::BAD_REQUEST
    );
}

// ---- ingest ----

#[tokio::test]
async fn ingest_valid_creates_and_returns_trend() {
    let app = app();
    let r = call(&app, post("/v1/trends/ingest", VALID_BODY).auth(SECRET)).await;
    assert_eq!(r.status(), StatusCode::CREATED);
    let t = json(&r);
    assert_eq!(t["sourceUrl"], "https://example.com/a");
    assert_eq!(t["imageUrl"], "https://example.com/a.png");
    assert_eq!(t["title"], "T");
    assert_eq!(t["styleTags"], serde_json::json!(["Bento"]));
    assert_eq!(t["primaryColors"], serde_json::json!(["#fff"]));
    assert_eq!(t["id"].as_str().map(str::len), Some(36));
    assert!(t["createdAt"]
        .as_str()
        .is_some_and(|s| s.starts_with("20") && !s.ends_with('Z')));
    let keys: Vec<&String> = t.as_object().expect("object").keys().collect();
    assert_eq!(keys.len(), 7);
}

#[tokio::test]
async fn ingest_duplicate_is_409_without_body() {
    let app = app();
    call(&app, post("/v1/trends/ingest", VALID_BODY).auth(SECRET)).await;
    let r = call(&app, post("/v1/trends/ingest", VALID_BODY).auth(SECRET)).await;
    assert_eq!(r.status(), StatusCode::CONFLICT);
    assert!(r.body().is_empty());
    assert_eq!(
        json(&call(&app, get("/v1/trends")).await)["totalElements"],
        1
    );
}

#[tokio::test]
async fn ingest_invalid_body_is_400_with_error() {
    let app = app();
    let bad = r#"{"sourceUrl":"ftp://x","imageUrl":"","styleTags":["ok",""]}"#;
    let r = call(&app, post("/v1/trends/ingest", bad).auth(SECRET)).await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    assert!(json(&r)["error"]
        .as_str()
        .is_some_and(|e| e.starts_with("Validation failed: ")));
}

#[tokio::test]
async fn ingest_malformed_json_is_400_without_leak() {
    let app = app();
    let r = call(&app, post("/v1/trends/ingest", "{not json").auth(SECRET)).await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json(&r)["error"], "Malformed request body");
    let r = call(&app, post("/v1/trends/ingest", "").auth(SECRET)).await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn ingest_requires_json_content_type() {
    let app = app();
    let mut req = post("/v1/trends/ingest", VALID_BODY).auth(SECRET);
    req.headers.retain(|(k, _)| *k != "content-type");
    assert_eq!(
        call(&app, req).await.status(),
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );
    let mut req = post("/v1/trends/ingest", VALID_BODY).auth(SECRET);
    req.headers[0].1 = "application/json; charset=UTF-8".into();
    assert_eq!(call(&app, req).await.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn ingest_validates_colors_and_tag_count() {
    let app = app();
    let ok = r##"{"sourceUrl":"https://e.com/c","imageUrl":"https://e.com/c.png","primaryColors":["#fff","#1A2b3C","#11223344"]}"##;
    assert_eq!(
        call(&app, post("/v1/trends/ingest", ok).auth(SECRET))
            .await
            .status(),
        StatusCode::CREATED
    );
    for color in ["red", "#12", "#12345", "123456", "#ggg", "#1234567"] {
        let body = format!(
            r#"{{"sourceUrl":"https://e.com/d","imageUrl":"https://e.com/d.png","primaryColors":["{color}"]}}"#
        );
        let r = call(&app, post("/v1/trends/ingest", &body).auth(SECRET)).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST, "{color}");
    }
    let tags = vec!["\"t\""; 21].join(",");
    let body = format!(
        r#"{{"sourceUrl":"https://e.com/d","imageUrl":"https://e.com/d.png","styleTags":[{tags}]}}"#
    );
    assert_eq!(
        call(&app, post("/v1/trends/ingest", &body).auth(SECRET))
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    let body = format!(
        r#"{{"sourceUrl":"https://e.com/d","imageUrl":"https://e.com/d.png","styleTags":["{}"]}}"#,
        "x".repeat(256)
    );
    assert_eq!(
        call(&app, post("/v1/trends/ingest", &body).auth(SECRET))
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
}

// ---- feed ----

#[tokio::test]
async fn list_paging_limits() {
    let app = app_with_limit(1000);
    for (uri, status) in [
        ("/v1/trends", StatusCode::OK),
        ("/v1/trends?size=100", StatusCode::OK),
        ("/v1/trends?size=&page=", StatusCode::OK),
        ("/v1/trends?size=101", StatusCode::BAD_REQUEST),
        ("/v1/trends?size=0", StatusCode::BAD_REQUEST),
        ("/v1/trends?page=-1", StatusCode::BAD_REQUEST),
        ("/v1/trends?page=abc", StatusCode::BAD_REQUEST),
        ("/v1/trends?page=99999999999", StatusCode::BAD_REQUEST),
    ] {
        assert_eq!(call(&app, get(uri)).await.status(), status, "{uri}");
    }
}

#[tokio::test]
async fn feed_is_newest_first_and_paginates() {
    let app = app();
    for i in 0..5 {
        ingest(&app, &format!("https://e.com/{i}"), &["x"]).await;
    }
    let p = json(&call(&app, get("/v1/trends?page=0&size=2")).await);
    assert_eq!(urls(&p), vec!["https://e.com/4", "https://e.com/3"]);
    assert_eq!(p["totalElements"], 5);
    assert_eq!(p["totalPages"], 3);
    assert_eq!(p["first"], true);
    assert_eq!(p["last"], false);
    assert_eq!(p["numberOfElements"], 2);
    let p = json(&call(&app, get("/v1/trends?page=2&size=2")).await);
    assert_eq!(urls(&p), vec!["https://e.com/0"]);
    assert_eq!(p["last"], true);
    assert_eq!(p["number"], 2);
    let p = json(&call(&app, get("/v1/trends?page=9&size=2")).await);
    assert_eq!(p["empty"], true);
    assert_eq!(p["totalElements"], 5);
}

#[tokio::test]
async fn list_keeps_frontend_fields() {
    let app = app();
    let p = json(&call(&app, get("/v1/trends")).await);
    assert!(p["content"].is_array());
    assert_eq!(p["number"], 0);
    assert_eq!(p["size"], 20);
    for f in [
        "totalPages",
        "totalElements",
        "numberOfElements",
        "first",
        "last",
        "empty",
        "pageable",
        "sort",
    ] {
        assert!(p.get(f).is_some(), "{f}");
    }
}

#[tokio::test]
async fn feed_and_search_are_cacheable_and_cache_is_cleared_on_ingest() {
    let app = app();
    for uri in ["/v1/trends", "/v1/trends/search?tag=red", "/v1/trends"] {
        let r = call(&app, get(uri)).await;
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(
            r.headers()
                .get("cache-control")
                .and_then(|v| v.to_str().ok()),
            Some("max-age=60, public")
        );
    }
    ingest(&app, "https://e.com/new", &["Red"]).await;
    assert_eq!(
        json(&call(&app, get("/v1/trends")).await)["totalElements"],
        1
    );
    assert_eq!(
        json(&call(&app, get("/v1/trends/search?tag=red")).await)["totalElements"],
        1
    );
}

// ---- search (parity with TrendRepositoryTest) ----

async fn seeded() -> App {
    let app = app_with_limit(1000);
    ingest(
        &app,
        "https://a.com",
        &["Neo-Brutalism", "Brutalist", "Bold"],
    )
    .await;
    ingest(&app, "https://b.com", &["Minimal"]).await;
    ingest(&app, "https://c.com", &["100%_Pure"]).await;
    ingest(
        &app,
        "https://e.com",
        &["Bored Panda", "Dark-Red", "Red Accent"],
    )
    .await;
    app
}

#[tokio::test]
async fn case_insensitive_word_prefix_match() {
    let app = seeded().await;
    assert_eq!(
        urls(&search(&app, "brutal", 10).await),
        vec!["https://a.com"]
    );
    assert_eq!(search(&app, "MINI", 10).await["totalElements"], 1);
}

#[tokio::test]
async fn multiple_matching_tags_do_not_duplicate() {
    let app = seeded().await;
    let p = search(&app, "brutal", 10).await;
    assert_eq!(p["content"].as_array().map(Vec::len), Some(1));
    assert_eq!(p["totalElements"], 1);
}

#[tokio::test]
async fn like_wildcards_are_literal() {
    let app = seeded().await;
    assert_eq!(urls(&search(&app, "100%", 10).await), vec!["https://c.com"]);
    assert_eq!(search(&app, "100%_", 10).await["totalElements"], 1);
    for t in ["%", "_", "1_0", "zzz"] {
        assert_eq!(search(&app, t, 10).await["totalElements"], 0, "{t}");
    }
}

#[tokio::test]
async fn matches_word_starts_only_not_substrings() {
    let app = seeded().await;
    assert_eq!(urls(&search(&app, "red", 10).await), vec!["https://e.com"]);
    assert_eq!(search(&app, "accent", 10).await["totalElements"], 1);
    assert_eq!(search(&app, "ore", 10).await["totalElements"], 0);
    assert_eq!(search(&app, "brutalism", 10).await["totalElements"], 1);
    assert_eq!(search(&app, "rutal", 10).await["totalElements"], 0);
    assert_eq!(search(&app, "red acc", 10).await["totalElements"], 1);
    assert_eq!(search(&app, " Dark-Red ", 10).await["totalElements"], 1);
}

#[tokio::test]
async fn count_and_pagination_are_consistent() {
    let app = seeded().await;
    ingest(&app, "https://d.com", &["Brutal", "Brutalist"]).await;
    let p = search(&app, "brutal", 1).await;
    assert_eq!(p["totalElements"], 2);
    assert_eq!(p["totalPages"], 2);
    assert_eq!(urls(&p), vec!["https://d.com"]);
}

#[tokio::test]
async fn search_validation() {
    let app = app();
    for uri in [
        "/v1/trends/search",
        "/v1/trends/search?tag=%20%20",
        "/v1/trends/search?tag=a&size=500",
        "/v1/trends/search?tag=a&page=-1",
    ] {
        assert_eq!(
            call(&app, get(uri)).await.status(),
            StatusCode::BAD_REQUEST,
            "{uri}"
        );
    }
    let long = format!("/v1/trends/search?tag={}", "a".repeat(256));
    assert_eq!(
        call(&app, get(&long)).await.status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(&app, get("/v1/trends/search?tag=a")).await.status(),
        StatusCode::OK
    );
}

// ---- misc ----

#[tokio::test]
async fn health_and_root() {
    let app = app();
    let r = call(&app, get("/health")).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(json(&r), serde_json::json!({"status": "UP"}));
    let r = call(&app, get("/")).await;
    assert_eq!(
        json(&r),
        serde_json::json!({"status": "UP", "service": "KRETEA-TRENDS API"})
    );
    assert_eq!(
        r.headers()
            .get("x-content-type-options")
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
}

#[tokio::test]
async fn unknown_path_is_404_and_wrong_method_is_405() {
    let app = app();
    let r = call(&app, get("/v1/nothing")).await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    assert_eq!(json(&r)["error"], "Not found");
    let r = call(&app, post("/v1/trends", "{}")).await;
    assert_eq!(r.status(), StatusCode::METHOD_NOT_ALLOWED);
    let r = call(&app, get("/v1/trends/ingest").auth(SECRET)).await;
    assert_eq!(r.status(), StatusCode::METHOD_NOT_ALLOWED);
    let r = call(&app, get("/v1/trends/ingest")).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn head_and_options() {
    let app = app();
    let r = call(&app, get("/v1/trends").method(Method::HEAD)).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert!(r.body().is_empty());
    let r = call(&app, get("/v1/trends").method(Method::OPTIONS)).await;
    assert_eq!(r.status(), StatusCode::OK);
    let r = call(&app, get("/v1/trends/ingest").method(Method::OPTIONS)).await;
    assert_eq!(r.status(), StatusCode::OK);
}

#[tokio::test]
async fn get_requests_are_rate_limited() {
    let app = app_with_limit(2);
    assert_eq!(call(&app, get("/v1/trends")).await.status(), StatusCode::OK);
    assert_eq!(call(&app, get("/v1/trends")).await.status(), StatusCode::OK);
    let r = call(&app, get("/v1/trends")).await;
    assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        r.headers().get("retry-after").and_then(|v| v.to_str().ok()),
        Some("60")
    );
    // Health and ingest are not limited.
    assert_eq!(call(&app, get("/health")).await.status(), StatusCode::OK);
    let r = call(&app, post("/v1/trends/ingest", VALID_BODY).auth(SECRET)).await;
    assert_eq!(r.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn valid_secret_skips_rate_limit() {
    let app = app_with_limit(2);
    for _ in 0..5 {
        let r = call(
            &app,
            get("/v1/trends/exists?sourceUrl=https://x.io/a").auth(SECRET),
        )
        .await;
        assert_eq!(r.status(), StatusCode::OK);
    }
    // Authenticated calls did not use up the public budget.
    assert_eq!(call(&app, get("/v1/trends")).await.status(), StatusCode::OK);
    assert_eq!(call(&app, get("/v1/trends")).await.status(), StatusCode::OK);
    let r = call(&app, get("/v1/trends")).await;
    assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
    // Still fine with the secret once the public budget is gone.
    let r = call(
        &app,
        get("/v1/trends/exists?sourceUrl=https://x.io/a").auth(SECRET),
    )
    .await;
    assert_eq!(r.status(), StatusCode::OK);
    let r = call(&app, post("/v1/trends/ingest", VALID_BODY).auth(SECRET)).await;
    assert_eq!(r.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn wrong_or_missing_secret_is_rate_limited() {
    let app = app_with_limit(2);
    let exists = "/v1/trends/exists?sourceUrl=https://x.io/a";
    let r = call(&app, get(exists).auth("wrong-secret")).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let r = call(&app, post("/v1/trends/ingest", VALID_BODY)).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    // Budget used up: further guesses (any method) get 429, not 401.
    let r = call(&app, get(exists).auth("another-guess")).await;
    assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
    let r = call(&app, post("/v1/trends/ingest", VALID_BODY).auth("guess")).await;
    assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
    // ...and so do public reads from the same client.
    assert_eq!(
        call(&app, get("/v1/trends")).await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
    // The real secret still works.
    let r = call(&app, get(exists).auth(SECRET)).await;
    assert_eq!(r.status(), StatusCode::OK);
}

#[tokio::test]
async fn memory_store_delete() {
    let store = Arc::new(MemoryStore::new());
    let app = App::new(&Config::new("t", SECRET), store.clone());
    ingest(&app, "https://x.com", &["Red"]).await;
    assert!(store.delete("https://x.com").await.expect("delete"));
    assert!(!store.delete("https://x.com").await.expect("delete"));
    assert!(!store.exists("https://x.com").await.expect("exists"));
}
