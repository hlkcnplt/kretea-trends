//! HTTP routing and handlers.

use std::sync::Arc;
use std::time::{Duration, Instant};

use lambda_http::http::{header, HeaderValue, Method, StatusCode};
use lambda_http::request::RequestContext;
use lambda_http::{Body, Request, RequestExt, Response};
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::cache::ResponseCache;
use crate::config::Config;
use crate::error::ApiError;
use crate::model::{trend_id, CreatedAt, Page, Trend};
use crate::ratelimit::RateLimiter;
use crate::search::{java_trim, normalize_term};
use crate::store::{InsertOutcome, Store};
use crate::validation::{is_blank, java_len, IngestRequest};

pub const AUTH_HEADER: &str = "x-kretea-auth";
const FEED_CACHE_CONTROL: &str = "max-age=60, public";
const DEFAULT_PAGE_SIZE: u32 = 20;
const MAX_PAGE_SIZE: u32 = 100;
const MAX_TAG_PARAM: usize = 255;
const MAX_SOURCE_URL_PARAM: usize = 1000;

/// Shared, cheap-to-clone application state (created once per Lambda instance).
#[derive(Clone)]
pub struct App {
    inner: Arc<Inner>,
}

struct Inner {
    store: Arc<dyn Store>,
    secret_digest: [u8; 32],
    cache: ResponseCache,
    limiter: RateLimiter,
}

type HandlerResult = Result<Response<Body>, ApiError>;

impl App {
    pub fn new(config: &Config, store: Arc<dyn Store>) -> Self {
        Self {
            inner: Arc::new(Inner {
                store,
                secret_digest: config.auth_secret_digest,
                cache: ResponseCache::new(Duration::from_secs(60), 500),
                limiter: RateLimiter::new(config.rate_limit_capacity, config.rate_limit_window),
            }),
        }
    }

    /// Handles one request; never fails (errors become JSON error responses).
    pub async fn handle(&self, req: Request) -> Response<Body> {
        let started = Instant::now();
        let method = req.method().clone();
        let path = req.uri().path().to_string();
        let mut response = match self.route(req).await {
            Ok(r) => r,
            Err(err) => {
                if let ApiError::Store(e) = &err {
                    tracing::error!(error = %e, "storage failure");
                }
                err.into_response()
            }
        };
        if method == Method::HEAD {
            *response.body_mut() = Body::Empty;
        }
        add_security_headers(response.headers_mut());
        tracing::info!(
            method = %method,
            path = %path,
            status = response.status().as_u16(),
            duration_ms = started.elapsed().as_millis() as u64,
            "request"
        );
        response
    }

    fn authorized(&self, req: &Request) -> bool {
        let Some(given) = req.headers().get(AUTH_HEADER) else {
            return false;
        };
        let digest: [u8; 32] = Sha256::digest(given.as_bytes()).into();
        digest.ct_eq(&self.inner.secret_digest).into()
    }

    /// Counts the request against its client IP's window; 429 when over the limit.
    fn check_rate_limit(&self, req: &Request) -> Result<(), ApiError> {
        if self.inner.limiter.allow(&client_ip(req)) {
            Ok(())
        } else {
            Err(ApiError::TooManyRequests {
                retry_after_secs: self.inner.limiter.retry_after_secs(),
            })
        }
    }

    async fn route(&self, req: Request) -> HandlerResult {
        let path = req.uri().path();
        let method = req.method();
        let protected = matches!(path, "/v1/trends/ingest" | "/v1/trends/exists");
        // As in the Spring SecurityFilter: every method but CORS preflight needs the secret.
        // A request with the valid secret (the worker) skips the per-IP limiter; one with a
        // missing or wrong secret is counted, so the limiter also slows secret guessing.
        let authenticated = protected && method != Method::OPTIONS && self.authorized(&req);
        if protected && method != Method::OPTIONS && !authenticated {
            self.check_rate_limit(&req)?;
            return Err(ApiError::Unauthorized);
        }
        let known = matches!(
            path,
            "/" | "/health"
                | "/v1/trends"
                | "/v1/trends/search"
                | "/v1/trends/exists"
                | "/v1/trends/ingest"
        );
        if !known {
            return Err(ApiError::NotFound);
        }
        if method == Method::OPTIONS {
            // CORS headers are added by the Lambda Function URL configuration.
            return Ok(empty(StatusCode::OK));
        }
        let read = method == Method::GET || method == Method::HEAD;
        if method == Method::GET && path.starts_with("/v1/trends") && !authenticated {
            self.check_rate_limit(&req)?;
        }
        match path {
            "/" if read => json_response(
                StatusCode::OK,
                &json!({"status": "UP", "service": "KRETEA-TRENDS API"}),
            ),
            "/health" if read => json_response(StatusCode::OK, &json!({"status": "UP"})),
            "/v1/trends" if read => self.feed(&req).await,
            "/v1/trends/search" if read => self.search(&req).await,
            "/v1/trends/exists" if read => self.exists(&req).await,
            "/v1/trends/ingest" if method == Method::POST => self.ingest(req).await,
            _ => Err(ApiError::MethodNotAllowed),
        }
    }

    async fn feed(&self, req: &Request) -> HandlerResult {
        let (page, size) = paging(req)?;
        let cache_key = format!("feed:{page}:{size}");
        if let Some(body) = self.inner.cache.get(&cache_key) {
            return Ok(feed_response(body));
        }
        let (content, total) = self.inner.store.feed_page(page, size).await?;
        let body = to_json(&Page::new(content, page, size, total))?;
        self.inner.cache.put(cache_key, body.clone());
        Ok(feed_response(body))
    }

    async fn search(&self, req: &Request) -> HandlerResult {
        let tag = query_param(req, "tag").ok_or(ApiError::BadParam)?;
        let (page, size) = paging(req)?;
        if is_blank(&tag) || java_len(&tag) > MAX_TAG_PARAM {
            return Err(ApiError::InvalidParams);
        }
        let term = normalize_term(&tag);
        if term.is_empty() {
            return Err(ApiError::InvalidParams);
        }
        let cache_key = format!("search:{term}:{page}:{size}");
        if let Some(body) = self.inner.cache.get(&cache_key) {
            return Ok(feed_response(body));
        }
        let (content, total) = self.inner.store.search_page(&term, page, size).await?;
        let body = to_json(&Page::new(content, page, size, total))?;
        self.inner.cache.put(cache_key, body.clone());
        Ok(feed_response(body))
    }

    async fn exists(&self, req: &Request) -> HandlerResult {
        let url = query_param(req, "sourceUrl").ok_or(ApiError::BadParam)?;
        if is_blank(&url) || java_len(&url) > MAX_SOURCE_URL_PARAM {
            return Err(ApiError::InvalidParams);
        }
        let exists = self.inner.store.exists(&url).await?;
        json_response(StatusCode::OK, &json!({ "exists": exists }))
    }

    async fn ingest(&self, req: Request) -> HandlerResult {
        let is_json = req
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .map(|m| {
                let m = m.trim().to_ascii_lowercase();
                m == "application/json" || (m.starts_with("application/") && m.ends_with("+json"))
            })
            .unwrap_or(false);
        if !is_json {
            return Err(ApiError::UnsupportedMediaType);
        }
        let body: &[u8] = req.body().as_ref();
        let request: IngestRequest =
            serde_json::from_slice(body).map_err(|_| ApiError::MalformedBody)?;
        let valid = request.validate().map_err(ApiError::Validation)?;
        let trend = Trend {
            id: trend_id(&valid.source_url),
            source_url: valid.source_url,
            image_url: valid.image_url,
            title: valid.title,
            style_tags: valid.style_tags,
            primary_colors: valid.primary_colors,
            created_at: CreatedAt::now(),
        };
        match self.inner.store.insert(&trend).await? {
            InsertOutcome::Duplicate => Err(ApiError::Conflict),
            InsertOutcome::Created => {
                self.inner.cache.clear();
                json_response(StatusCode::CREATED, &trend)
            }
        }
    }
}

fn empty(status: StatusCode) -> Response<Body> {
    let mut r = Response::new(Body::Empty);
    *r.status_mut() = status;
    r
}

fn to_json<T: Serialize>(value: &T) -> Result<String, ApiError> {
    serde_json::to_string(value)
        .map_err(|e| ApiError::Store(crate::store::StoreError::Corrupt(e.to_string())))
}

fn json_response<T: Serialize>(status: StatusCode, value: &T) -> HandlerResult {
    let mut r = Response::new(Body::from(to_json(value)?));
    *r.status_mut() = status;
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    Ok(r)
}

fn feed_response(body: String) -> Response<Body> {
    let mut r = Response::new(Body::from(body));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(FEED_CACHE_CONTROL),
    );
    r
}

/// The headers Caddy added in front of the Spring API.
fn add_security_headers(h: &mut lambda_http::http::HeaderMap) {
    let pairs = [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "no-referrer"),
        (
            "content-security-policy",
            "default-src 'none'; frame-ancestors 'none'",
        ),
        ("strict-transport-security", "max-age=31536000"),
    ];
    for (k, v) in pairs {
        h.insert(k, HeaderValue::from_static(v));
    }
}

fn query_param(req: &Request, name: &str) -> Option<String> {
    req.query_string_parameters_ref()
        .and_then(|q| q.first(name))
        .map(str::to_string)
}

/// `page` (>= 0, default 0) and `size` (1..=100, default 20). A non-number is a 400
/// "missing/invalid parameter", an out-of-range number a 400 "invalid parameters";
/// an empty value means the default, as with Spring's `defaultValue`.
fn paging(req: &Request) -> Result<(u32, u32), ApiError> {
    let parse = |name: &str| -> Result<Option<i64>, ApiError> {
        match query_param(req, name) {
            None => Ok(None),
            Some(v) if java_trim(&v).is_empty() => Ok(None),
            Some(v) => v
                .parse::<i32>()
                .map(|n| Some(i64::from(n)))
                .map_err(|_| ApiError::BadParam),
        }
    };
    let page = parse("page")?.unwrap_or(0);
    let size = parse("size")?.unwrap_or(i64::from(DEFAULT_PAGE_SIZE));
    if page < 0 || !(1..=i64::from(MAX_PAGE_SIZE)).contains(&size) {
        return Err(ApiError::InvalidParams);
    }
    Ok((page as u32, size as u32))
}

fn client_ip(req: &Request) -> String {
    match req.request_context_ref() {
        Some(RequestContext::ApiGatewayV2(ctx)) => ctx.http.source_ip.clone(),
        _ => None,
    }
    .unwrap_or_else(|| "unknown".to_string())
}
