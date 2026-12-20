//! Maintenance CLI, run locally with AWS credentials:
//!
//! ```text
//! TABLE_NAME=kretea-trends cargo run --bin admin -- delete <sourceUrl>
//! ```
//!
//! `delete` removes a trend with its search index items and decrements the counter.

use kretea_trends_api::store::dynamo::DynamoStore;
use kretea_trends_api::store::Store;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let table = std::env::var("TABLE_NAME").map_err(|_| "TABLE_NAME is not set")?;
    let aws = aws_config::load_defaults(aws_config::BehaviorVersion::latest()).await;
    let store = DynamoStore::new(aws_sdk_dynamodb::Client::new(&aws), table);
    match args.as_slice() {
        [cmd, url] if cmd == "delete" => {
            let deleted = store.delete(url).await?;
            println!("{}", if deleted { "deleted" } else { "not found" });
            Ok(())
        }
        _ => Err("usage: admin delete <sourceUrl>".into()),
    }
}
