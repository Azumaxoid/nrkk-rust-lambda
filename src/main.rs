use lambda_runtime::{run, Error, LambdaEvent};
use nrkk_rust_lambda::{init_lambda_telemetry, flush_telemetry_immediately, record_request_metrics, processes};
use nrkk_rust_lambda::models::{Request, ApiGatewayRequest, ApiGatewayResponse};
use log::{info, debug, error};
use tracing::instrument;
use std::collections::HashMap;

mod tracing_wrapper;
use tracing_wrapper::{TracingWrapper, RawHandler};

// telemetry_delegatorからrecord_error_in_spanをインポート
use nrkk_rust_lambda::telemetry_delegator::record_error_in_span;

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
            .with_env_filter(
                tracing_subscriber::EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| {
                        tracing_subscriber::EnvFilter::new("warn")
                            .add_directive("nrkk_rust_lambda=info".parse().unwrap())
                            .add_directive("opentelemetry_sdk=warn".parse().unwrap())
                            .add_directive("opentelemetry=warn".parse().unwrap())
                    })
            )
            .init();
    }
    eprintln!("🔍 Telemetry initialization completed");
    info!("🚀 Lambda function initialized with delegator telemetry!!");

    run(TracingWrapper::new(RawHandler::new(|req| Box::pin(function_handler(req))))).await
}

pub async fn function_handler(event: LambdaEvent<ApiGatewayRequest>) -> Result<ApiGatewayResponse, Error> {
    let (api_request, context) = event.into_parts();
    let _event = LambdaEvent::new(api_request.clone(), context.clone());
    
    // Lambda環境情報をログに記録
    debug!("Lambda function ARN from context: {}", context.invoked_function_arn);
    
    // レスポンスヘッダーを設定
    let mut headers = HashMap::new();
    headers.insert("Content-Type".to_string(), "application/json".to_string());
    headers.insert("Access-Control-Allow-Origin".to_string(), "*".to_string());

    // ボディからRequestを解析
    let request: Request = match api_request.body {
        Some(body) => {
            match serde_json::from_str::<Request>(&body) {
                Ok(req) => req,
                Err(e) => {
                    // HTTPリクエストメトリクスを記録（400エラー）
                    record_request_metrics(&api_request.path, &api_request.http_method, 400, 0.0);
                    
                    // Lambda関数終了前にメトリクスを強制送信
                    flush_telemetry_immediately().await;
                    
                    error!("Failed to parse request body: {}", e);
                    
                    return Ok(ApiGatewayResponse {
                        status_code: 400,
                        headers,
                        body: serde_json::json!({
                            "error": "Invalid request body",
                            "details": e.to_string()
                        }).to_string(),
                    });
                }
            }
        }
        None => {
            // HTTPリクエストメトリクスを記録（400エラー）
            record_request_metrics(&api_request.path, &api_request.http_method, 400, 0.0);
            
            // Lambda関数終了前にメトリクスを強制送信
            flush_telemetry_immediately().await;
            
            error!("Missing request body");
            
            return Ok(ApiGatewayResponse {
                status_code: 400,
                headers,
                body: serde_json::json!({
                    "error": "Missing request body"
                }).to_string(),
            });
        }
    };

    let route = &api_request.path;
    info!("Processing request for route: {}, user_id: {}, tenant_id: {}", 
          route, request.user_id, request.tenant_id);
    
    // 実行時間測定開始
    let start_time = std::time::Instant::now();

    // Select processing by route using handler functions
    let result = match route.as_str() {
        "/" => handle_root(&request).await,
        "/users" => handle_users(&request).await,
        "/orders" => handle_orders(&request).await,
        "/analytics" => handle_analytics(&request).await,
        "/notifications" => handle_notifications(&request).await,
        "/admin" => handle_admin(&request).await,
        _ => handle_root(&request).await,
    };

    match result {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            
            // HTTPリクエストメトリクスを記録
            record_request_metrics(route, &api_request.http_method, 200, duration_ms);
            flush_telemetry_immediately().await;
            info!("Business logic completed successfully for route: {} in {:.2}ms", route, duration_ms);

            Ok(ApiGatewayResponse {
                status_code: 200,
                headers,
                body: serde_json::to_string(&response).unwrap_or_else(|_| "{}".to_string()),
            })
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            
            // エラー情報をスパンに記録
            record_error_in_span(&*e);
            
            // HTTPリクエストメトリクスを記録（エラーケース）
            record_request_metrics(route, &api_request.http_method, 500, duration_ms);
            
            // Lambda関数終了前にメトリクスを強制送信
            flush_telemetry_immediately().await;
            
            error!("❌ Business logic error for route: {} after {:.2}ms: {}", route, duration_ms, e);
            
            Ok(ApiGatewayResponse {
                status_code: 500,
                headers,
                body: serde_json::json!({
                    "error": "Internal server error",
                    "details": e.to_string()
                }).to_string(),
            })
        }
    }
}

// Handler functions that delegate to process modules
#[instrument(
    level = "debug",
    skip_all,
)]
async fn handle_root(request: &Request) -> Result<nrkk_rust_lambda::models::Response, Box<dyn std::error::Error + Send + Sync>> {
    processes::process_root_logic(request).await
}

#[instrument(
    level = "debug",
    skip_all,
)]
async fn handle_users(request: &Request) -> Result<nrkk_rust_lambda::models::Response, Box<dyn std::error::Error + Send + Sync>> {
    processes::process_users_logic(request).await
}

#[instrument(
    level = "debug",
    skip_all,
)]
async fn handle_orders(request: &Request) -> Result<nrkk_rust_lambda::models::Response, Box<dyn std::error::Error + Send + Sync>> {
    processes::process_orders_logic(request).await
}

#[instrument(
    level = "debug",
    skip_all,
)]
async fn handle_analytics(request: &Request) -> Result<nrkk_rust_lambda::models::Response, Box<dyn std::error::Error + Send + Sync>> {
    processes::process_analytics_logic(request).await
}

#[instrument(
    level = "debug",
    skip_all,
)]
async fn handle_notifications(request: &Request) -> Result<nrkk_rust_lambda::models::Response, Box<dyn std::error::Error + Send + Sync>> {
    processes::process_notifications_logic(request).await
}

#[instrument(
    level = "debug",
    skip_all,
)]
async fn handle_admin(request: &Request) -> Result<nrkk_rust_lambda::models::Response, Box<dyn std::error::Error + Send + Sync>> {
    processes::process_admin_logic(request).await
}