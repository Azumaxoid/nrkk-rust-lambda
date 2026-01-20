pub mod models;
pub mod services;
pub mod errors;
pub mod utils;
pub mod telemetry_delegator;
pub mod processes;
pub mod transaction_context;

use models::{Request, Response};
use log::{debug, error};
use std::sync::{Arc, OnceLock};

// Global storage for TelemetryManager (Lambda environment only)
static GLOBAL_TELEMETRY_MANAGER: OnceLock<Arc<nrkk_rust_telemetry::TelemetryManager>> = OnceLock::new();

/// Lambda用のテレメトリ初期化関数
/// 
/// 即座送信に最適化されたLambda環境用のテレメトリを初期化します。
/// 環境変数NRKK_TELEMETRY_BACKENDで使用するバックエンドを選択できます：
/// - "stable" または "nrkk-telemetry": OpenTelemetry 0.20 (安定版)
/// - "development" または "nrkk-rust-telemetry": OpenTelemetry 0.21 (開発版)
/// 
/// # 使用例
/// ```rust
/// #[tokio::main]
/// async fn main() -> Result<(), lambda_runtime::Error> {
///     // 環境変数でバックエンドを指定
///     std::env::set_var("NRKK_TELEMETRY_BACKEND", "development");
///     
///     // テレメトリの初期化
///     nrkk_rust_lambda::init_lambda_telemetry().await?;
///     
///     // Lambda関数の実行
///     lambda_runtime::run(service_fn(function_handler)).await
/// }
/// ```
pub async fn init_lambda_telemetry() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // デバッグ用の直接出力
    eprintln!("🔍 init_lambda_telemetry() called");
    
    // バックエンド選択のデバッグ
    let backend_env = std::env::var("NRKK_TELEMETRY_BACKEND").unwrap_or_else(|_| "not_set".to_string());
    eprintln!("🔍 NRKK_TELEMETRY_BACKEND: {}", backend_env);
    
    // NRKK_LAMBDA_MODEを設定してLambda環境を明示
    std::env::set_var("NRKK_LAMBDA_MODE", "true");
    
    let service_name = std::env::var("AWS_LAMBDA_FUNCTION_NAME")
        .unwrap_or_else(|_| "nrkk-rust-lambda".to_string());
    
    // Lambda環境変数の確認（eprintln!を使用）
    eprintln!("� Checkingn Lambda environment variables:");
    eprintln!("🔍 AWS_LAMBDA_FUNCTION_NAME: {:?}", std::env::var("AWS_LAMBDA_FUNCTION_NAME"));
    
    // 明示的にdevelopmentバックエンドを設定
    std::env::set_var("NRKK_TELEMETRY_BACKEND", "development");
    eprintln!("🔧 Set NRKK_TELEMETRY_BACKEND to: development");
    
    // Lambda環境では直接nrkk-rust-telemetryを使用（エンドポイント修正済み）
    eprintln!("🚀 Lambda environment detected, using nrkk-rust-telemetry with Lambda endpoint fixes");
    
    // 環境変数を設定してから設定を読み込み
    std::env::set_var("OTEL_SERVICE_NAME", &service_name);
    std::env::set_var("OTEL_ENVIRONMENT", "production");
    
    // Lambda環境でのOTELエンドポイント設定をデバッグ
    let otlp_endpoint = std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT")
        .unwrap_or_else(|_| "http://localhost:4318".to_string());
    let otlp_protocol = std::env::var("OTEL_EXPORTER_OTLP_PROTOCOL")
        .unwrap_or_else(|_| "http/protobuf".to_string());
    
    eprintln!("🔧 OTLP Endpoint: {}", otlp_endpoint);
    eprintln!("🔧 OTLP Protocol: {}", otlp_protocol);
    
    // nrkk-rust-telemetryを使用（Lambda環境用エンドポイント修正済み）
    let config = nrkk_rust_telemetry::TelemetryConfig::from_env()?;
    
    eprintln!("🔧 Telemetry Config - Service: {}, Endpoint: {}, Protocol: {:?}", 
          config.service_name, config.otlp_endpoint, config.otlp_protocol);
    
    let manager = nrkk_rust_telemetry::TelemetryManager::new(config);
    manager.init().await?;
    
    // Store the manager globally for force_flush access
    let manager_arc = Arc::new(manager);
    if let Err(_) = GLOBAL_TELEMETRY_MANAGER.set(manager_arc.clone()) {
        tracing::warn!("⚠️ Global TelemetryManager already set, continuing with existing instance");
    }
        
    // 手動計装用のグローバルマネージャーも設定
    //if let Err(_) = crate::manual_instrumentation::set_global_telemetry_manager(manager_arc.clone()) {
    //    tracing::warn!("⚠️ Manual instrumentation global TelemetryManager already set");
    //}
    
    // telemetry_delegatorのグローバルマネージャーも設定
    if let Err(_) = crate::telemetry_delegator::set_global_rust_telemetry_manager(manager_arc.clone()) {
        tracing::warn!("⚠️ Telemetry delegator global TelemetryManager already set");
    } else {
        eprintln!("✅ Successfully set global TelemetryManager for delegator");
    }
    
    eprintln!("🚀 Lambda telemetry initialized with nrkk-rust-telemetry (Lambda endpoint fixes applied)");
    Ok(())
}

/// Lambda用の即座フラッシュ関数
/// 
/// 重要なイベント後に即座にテレメトリデータを送信します。
/// 
/// # 使用例
/// ```rust
/// // エラー発生時に即座にフラッシュ
/// if let Err(e) = critical_operation().await {
///     nrkk_rust_lambda::flush_telemetry_immediately().await;
///     return Err(e);
/// }
/// ```
pub async fn flush_telemetry_immediately() {
    debug!("🚀 Executing immediate telemetry flush");
    
    // 現在のスパンに即座送信フラグを追加
    let span = tracing::Span::current();
    span.record("telemetry.flush", "immediate");
    span.record("telemetry.priority", "high");
    
    // Lambda環境でグローバルTelemetryManagerが利用可能な場合、実際のforce_flushを実行
    if let Some(manager) = GLOBAL_TELEMETRY_MANAGER.get() {
        debug!("📊 Calling force_flush on TelemetryManager");
        match manager.force_flush().await {
            Ok(()) => {
                debug!("✅ TelemetryManager force_flush completed successfully");
            }
            Err(e) => {
                error!("❌ TelemetryManager force_flush failed: {}", e);
            }
        }
    } else {
        // フォールバック: 従来の待機方式（非Lambda環境または初期化前）
        debug!("⚠️ Global TelemetryManager not available, using fallback flush method");
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
    
    debug!("✅ Immediate telemetry flush completed");
}

/// HTTPリクエストメトリクスを記録するヘルパー関数
/// 
/// Delegatorを使用して選択されたバックエンドでHTTPメトリクスを記録します。
/// 
/// # 引数
/// * `endpoint` - エンドポイントパス（例: "/users", "/orders"）
/// * `method` - HTTPメソッド（例: "GET", "POST"）
/// * `status_code` - HTTPステータスコード（例: 200, 500）
/// * `duration_ms` - リクエスト処理時間（ミリ秒）
/// * `error` - エラー情報（オプショナル）。エラーの場合、error.type属性が追加される
pub fn record_request_metrics(endpoint: &str, method: &str, status_code: u16, duration_ms: f64, error: Option<&dyn std::error::Error>) {
    // Lambda環境でグローバルTelemetryManagerが利用可能な場合、直接使用
    if let Some(manager) = GLOBAL_TELEMETRY_MANAGER.get() {
        manager.record_request_metrics(endpoint, method, status_code, duration_ms, error);
    } else {
        // フォールバック: delegatorを使用
        telemetry_delegator::record_request_metrics(endpoint, method, status_code, duration_ms, error);
    }
}

// Direct business logic processing function for HTTP server
pub async fn process_business_logic_direct(request: &Request) -> Result<Response, Box<dyn std::error::Error + Send + Sync>> {
    processes::process_root_logic(request).await
}