use lambda_http::{http::StatusCode, Body, Response};
use serde_json::json;

use crate::store::StoreError;

/// Every way a request can fail, mapped to the status codes the Spring API used.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("unauthorized")]
    Unauthorized,
    /// Body failed validation; the message lists the offending fields.
    #[error("Validation failed: {0}")]
    Validation(String),
    /// A query parameter was present but out of range or blank.
    #[error("Invalid request parameters")]
    InvalidParams,
    /// A query parameter was missing or not a number.
    #[error("Invalid or missing request parameter")]
    BadParam,
    #[error("Malformed request body")]
    MalformedBody,
    #[error("Not found")]
    NotFound,
    #[error("Method not allowed")]
    MethodNotAllowed,
    #[error("Unsupported media type")]
    UnsupportedMediaType,
    /// A trend with the same sourceUrl exists already.
    #[error("conflict")]
    Conflict,
    #[error("Too many requests")]
    TooManyRequests { retry_after_secs: u64 },
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl ApiError {
    pub fn status(&self) -> StatusCode {
        match self {
            ApiError::Unauthorized => StatusCode::UNAUTHORIZED,
            ApiError::Validation(_)
            | ApiError::InvalidParams
            | ApiError::BadParam
            | ApiError::MalformedBody => StatusCode::BAD_REQUEST,
            ApiError::NotFound => StatusCode::NOT_FOUND,
            ApiError::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
            ApiError::UnsupportedMediaType => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            ApiError::Conflict => StatusCode::CONFLICT,
            ApiError::TooManyRequests { .. } => StatusCode::TOO_MANY_REQUESTS,
            ApiError::Store(StoreError::Throttled) => StatusCode::SERVICE_UNAVAILABLE,
            ApiError::Store(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    pub fn into_response(self) -> Response<Body> {
        let status = self.status();
        let mut builder = Response::builder().status(status);
        let body = match &self {
            // Like the Spring API: auth failures and duplicates carry no body.
            ApiError::Unauthorized | ApiError::Conflict => Body::Empty,
            ApiError::TooManyRequests { retry_after_secs } => {
                builder = builder
                    .header("Retry-After", retry_after_secs.to_string())
                    .header("Content-Type", "text/plain");
                Body::from("Too many requests")
            }
            ApiError::Store(StoreError::Throttled) => {
                builder = builder
                    .header("Retry-After", "1")
                    .header("Content-Type", "application/json");
                Body::from(json!({"error": "Service busy, retry later"}).to_string())
            }
            ApiError::Store(_) => {
                builder = builder.header("Content-Type", "application/json");
                Body::from(json!({"error": "Internal server error"}).to_string())
            }
            other => {
                builder = builder.header("Content-Type", "application/json");
                Body::from(json!({"error": other.to_string()}).to_string())
            }
        };
        builder.body(body).unwrap_or_else(|_| {
            let mut r = Response::new(Body::Empty);
            *r.status_mut() = status;
            r
        })
    }
}
