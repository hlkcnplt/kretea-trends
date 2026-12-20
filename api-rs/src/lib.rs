//! kretea-trends API as an AWS Lambda function backed by DynamoDB.
//!
//! The HTTP contract mirrors the former Spring Boot API (`api/`) so the frontend and the
//! worker keep working unchanged. Handlers only talk to the [`store::Store`] trait; the
//! DynamoDB implementation lives in [`store::dynamo`], an in-memory one in [`store::memory`]
//! is used by the tests.

pub mod app;
pub mod cache;
pub mod config;
pub mod error;
pub mod model;
pub mod ratelimit;
pub mod search;
pub mod store;
pub mod validation;

pub use app::App;
pub use config::Config;
