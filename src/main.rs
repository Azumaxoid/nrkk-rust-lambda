use lambda_runtime::{run, service_fn, Error};
use nrkk_rust_lambda::{function_handler, init_lambda_telemetry};
use log::info;

#[tokio::main]
async fn main() -> Result<(), Error> {
    // デバッグ用の直接出力
    eprintln!("🔍 Starting Lambda main function");
    eprintln!("🔍 About to initialize telemetry");
    
    // Lambda用テレメトリを初期化（spawn_blockingを使用）
    let init_result = tokio::task::spawn_blocking(|| {
        let handle = tokio::runtime::Handle::current();
        handle.block_on(init_lambda_telemetry())
    })
    .await
    .expect("Telemetry initialization task panicked");
    
    if let Err(e) = init_result {
        eprintln!("Failed to initialize Lambda telemetry: {}", e);
        // テレメトリの初期化に失敗してもアプリケーションは継続
        tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .init();
    }
    eprintln!("🔍 Telemetry initialization completed");
    info!("🚀 Lambda function initialized with delegator telemetry!!");

    run(service_fn(function_handler)).await
}