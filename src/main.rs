use lambda_runtime::{run, service_fn, Error};
use nrkk_rust_lambda::function_handler;
use tracing::info;

#[tokio::main]
async fn main() -> Result<(), Error> {
    // 基本的なtracing初期化
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    info!("Lambda function initialized successfully");

    run(service_fn(function_handler)).await
}