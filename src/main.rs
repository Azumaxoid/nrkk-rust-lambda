use lambda_runtime::{run, service_fn, Error};
use nrkk_rust_lambda::function_handler;
use nrkk_telemetry as telemetry;
use log::info;

#[tokio::main]
async fn main() -> Result<(), Error> {
    // OpenTelemetryを初期化
    if let Err(e) = telemetry::init_telemetry() {
        eprintln!("Failed to initialize OpenTelemetry: {}", e);
        // OpenTelemetryの初期化に失敗してもアプリケーションは継続
        tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .init();
    }

    info!("Lambda function initialized successfully with OpenTelemetry");

    let result = run(service_fn(function_handler)).await;

    // シャットダウン時にOpenTelemetryをクリーンアップ
    telemetry::shutdown_telemetry().await;

    result
}