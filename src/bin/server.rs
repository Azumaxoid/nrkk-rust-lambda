use axum::{
    extract::State,
    response::Json,
    routing::{get, post},
    Router,
};
use nrkk_rust_lambda::models::Request;
use nrkk_rust_telemetry::{TelemetryManager, TelemetryConfig};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tower_http::cors::CorsLayer;
use log::{info, error, warn};
use tracing::instrument;
use std::sync::Arc;

#[tokio::main]
async fn main() {
    // nrkk-rust-telemetryを初期化
    let config = TelemetryConfig::builder()
        .service_name("nrkk-rust-lambda-server")
        .service_version("0.1.0")
        .environment("development")
        .otlp_endpoint("http://localhost:4317")
        .build()
        .expect("Failed to build telemetry config");

    let telemetry_manager = Arc::new(TelemetryManager::new(config));
    
    if let Err(e) = telemetry_manager.init().await {
        eprintln!("Failed to initialize nrkk-rust-telemetry: {}", e);
        eprintln!("Falling back to basic logging...");
        
        // フォールバック: 基本的なログ設定（テレメトリ初期化が失敗した場合のみ）
        if std::env::var("RUST_LOG").is_err() {
            std::env::set_var("RUST_LOG", "info");
        }
        
        let _ = tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .try_init();
    } else {
        // テレメトリ初期化が成功した場合、subscriberは既に設定済み
        // フォールバック処理は不要
    }

    info!("🚀 Starting HTTP server with nrkk-rust-telemetry...");

    // ルーターを構築（テレメトリマネージャーを状態として渡す）
    let app = Router::new()
        .route("/", post(handle_request))
        .route("/users", post(handle_users_request))
        .route("/orders", post(handle_orders_request))
        .route("/analytics", post(handle_analytics_request))
        .route("/notifications", post(handle_notifications_request))
        .route("/admin", post(handle_admin_request))
        .route("/health", get(health_check))
        .layer(CorsLayer::permissive())
        .with_state(telemetry_manager.clone());

    // サーバーを起動（ポートが使用中の場合は別のポートを試す）
    let mut port = 3000;
    let listener = loop {
        match TcpListener::bind(format!("0.0.0.0:{}", port)).await {
            Ok(listener) => break listener,
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                warn!("⚠️ Port {} is already in use, trying port {}", port, port + 1);
                port += 1;
                if port > 3010 {
                    error!("❌ Could not find available port between 3000-3010");
                    std::process::exit(1);
                }
            }
            Err(e) => {
                error!("❌ Failed to bind to port {}: {}", port, e);
                std::process::exit(1);
            }
        }
    };
    
    info!("🌐 Server listening on http://0.0.0.0:{}", port);
    info!("📋 Available endpoints:");
    info!("   POST /              - Process general request");
    info!("   POST /users         - Process users request");
    info!("   POST /orders        - Process orders request");
    info!("   POST /analytics     - Process analytics request");
    info!("   POST /notifications - Process notifications request");
    info!("   POST /admin         - Process admin request");
    info!("   GET  /health        - Health check");

    let result = axum::serve(listener, app).await;

    // シャットダウン時にnrkk-rust-telemetryをクリーンアップ
    if let Err(e) = telemetry_manager.shutdown().await {
        error!("Failed to shutdown telemetry: {}", e);
    }

    if let Err(e) = result {
        error!("❌ Server error: {}", e);
        std::process::exit(1);
    }
}

#[instrument(
    skip_all,
    name = "POST /",
    fields(
        http.request.method = "POST",
        http.route = "/",
        user.id = %request.user_id,
        tenant.id = %request.tenant_id,
        action = %request.action,
        http.response.status_code = tracing::field::Empty,
        result = tracing::field::Empty,
        transaction.name = tracing::field::Empty
    )
)]
#[axum::debug_handler]
async fn handle_request(
    State(telemetry_manager): State<Arc<TelemetryManager>>,
    Json(request): Json<Request>
) -> Json<Value> {
    let start_time = std::time::Instant::now();

    info!("📨 Handling general request for user: {}", request.user_id);
    
    // ユーザー・テナント情報を記録
    telemetry_manager.record_user_info(&request.user_id, &request.tenant_id);
    
    match nrkk_rust_lambda::processes::process_root_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            
            // メトリクスを記録
            telemetry_manager.record_request_metrics("/", "POST", 200, duration_ms);
            
            info!("✅ Request completed successfully");
            Json(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            telemetry_manager.record_error_in_span(e.as_ref());
            
            // エラーメトリクスを記録
            telemetry_manager.record_request_metrics("/", "POST", 500, duration_ms);
            
            error!("❌ Request failed: {}", e);
            Json(json!({
                "status": "error",
                "error": e.to_string()
            }))
        }
    }
}

#[instrument(
    skip_all,
    name = "POST /users",
    fields(
        http.request.method = "POST",
        http.route = "/users",
        user.id = %request.user_id,
        tenant.id = %request.tenant_id,
        action = %request.action,
        http.response.status_code = tracing::field::Empty,
        result = tracing::field::Empty
    )
)]
#[axum::debug_handler]
async fn handle_users_request(
    State(telemetry_manager): State<Arc<TelemetryManager>>,
    Json(request): Json<Request>
) -> Json<Value> {
    let start_time = std::time::Instant::now();
    
    info!("👤 Handling users request for user: {}", request.user_id);
    
    // ユーザー・テナント情報を記録
    telemetry_manager.record_user_info(&request.user_id, &request.tenant_id);
    
    match nrkk_rust_lambda::processes::process_users_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            
            // メトリクスを記録
            telemetry_manager.record_request_metrics("/users", "POST", 200, duration_ms);
            
            info!("✅ Users request completed successfully");
            Json(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            telemetry_manager.record_error_in_span(e.as_ref());
            
            // エラーメトリクスを記録
            telemetry_manager.record_request_metrics("/users", "POST", 500, duration_ms);
            
            error!("❌ Users request failed: {}", e);
            Json(json!({
                "status": "error",
                "error": e.to_string()
            }))
        }
    }
}

#[instrument(
    skip_all,
    name = "POST /orders",
    fields(
        http.request.method = "POST",
        http.route = "/orders",
        user.id = %request.user_id,
        tenant.id = %request.tenant_id,
        action = %request.action,
        http.response.status_code = tracing::field::Empty,
        result = tracing::field::Empty,
        transaction.name = tracing::field::Empty
    )
)]
#[axum::debug_handler]
async fn handle_orders_request(
    State(telemetry_manager): State<Arc<TelemetryManager>>,
    Json(request): Json<Request>
) -> Json<Value> {
    let start_time = std::time::Instant::now();
    
    info!("🛒 Handling orders request for user: {}", request.user_id);
    
    // ユーザー・テナント情報を記録
    telemetry_manager.record_user_info(&request.user_id, &request.tenant_id);
    
    match nrkk_rust_lambda::processes::process_orders_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            
            // メトリクスを記録
            telemetry_manager.record_request_metrics("/orders", "POST", 200, duration_ms);
            
            info!("✅ Orders request completed successfully");
            Json(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            telemetry_manager.record_error_in_span(e.as_ref());
            
            // エラーメトリクスを記録
            telemetry_manager.record_request_metrics("/orders", "POST", 500, duration_ms);
            
            error!("❌ Orders request failed: {}", e);
            Json(json!({
                "status": "error",
                "error": e.to_string()
            }))
        }
    }
}

#[instrument(
    skip_all,
    name = "POST /analytics",
    fields(
        http.request.method = "POST",
        http.route = "/analytics",
        user.id = %request.user_id,
        tenant.id = %request.tenant_id,
        action = %request.action,
        http.response.status_code = tracing::field::Empty,
        result = tracing::field::Empty,
        transaction.name = tracing::field::Empty
    )
)]
#[axum::debug_handler]
async fn handle_analytics_request(
    State(telemetry_manager): State<Arc<TelemetryManager>>,
    Json(request): Json<Request>
) -> Json<Value> {
    let start_time = std::time::Instant::now();
    
    info!("📊 Handling analytics request for user: {}", request.user_id);
    
    // ユーザー・テナント情報を記録
    telemetry_manager.record_user_info(&request.user_id, &request.tenant_id);
    
    match nrkk_rust_lambda::processes::process_analytics_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 200);
            tracing::Span::current().record("result", "success");
            
            // メトリクスを記録
            telemetry_manager.record_request_metrics("/analytics", "POST", 200, duration_ms);
            
            info!("✅ Analytics request completed successfully");
            Json(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 500);
            tracing::Span::current().record("result", "error");
            telemetry_manager.record_error_in_span(e.as_ref());
            
            // エラーメトリクスを記録
            telemetry_manager.record_request_metrics("/analytics", "POST", 500, duration_ms);
            
            error!("❌ Analytics request failed: {}", e);
            Json(json!({
                "status": "error",
                "error": e.to_string()
            }))
        }
    }
}

#[instrument(
    skip_all,
    name = "POST /notifications",
    fields(
        http.request.method = "POST",
        http.route = "/notifications",
        user.id = %request.user_id,
        tenant.id = %request.tenant_id,
        action = %request.action,
        http.response.status_code = tracing::field::Empty,
        result = tracing::field::Empty,
        transaction.name = tracing::field::Empty
    )
)]
#[axum::debug_handler]
async fn handle_notifications_request(
    State(telemetry_manager): State<Arc<TelemetryManager>>,
    Json(request): Json<Request>
) -> Json<Value> {
    let start_time = std::time::Instant::now();
    
    info!("🔔 Handling notifications request for user: {}", request.user_id);
    
    // ユーザー・テナント情報を記録
    telemetry_manager.record_user_info(&request.user_id, &request.tenant_id);
    
    match nrkk_rust_lambda::processes::process_notifications_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 200);
            tracing::Span::current().record("result", "success");
            
            // メトリクスを記録
            telemetry_manager.record_request_metrics("/notifications", "POST", 200, duration_ms);
            
            info!("✅ Notifications request completed successfully");
            Json(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 500);
            tracing::Span::current().record("result", "error");
            telemetry_manager.record_error_in_span(e.as_ref());
            
            // エラーメトリクスを記録
            telemetry_manager.record_request_metrics("/notifications", "POST", 500, duration_ms);
            
            error!("❌ Notifications request failed: {}", e);
            Json(json!({
                "status": "error",
                "error": e.to_string()
            }))
        }
    }
}

#[instrument(
    skip_all,
    name = "POST /admin",
    fields(
        http.request.method = "POST",
        http.route = "/admin",
        user.id = %request.user_id,
        tenant.id = %request.tenant_id,
        action = %request.action,
        http.response.status_code = tracing::field::Empty,
        result = tracing::field::Empty,
        transaction.name = tracing::field::Empty
    )
)]
#[axum::debug_handler]
async fn handle_admin_request(
    State(telemetry_manager): State<Arc<TelemetryManager>>,
    Json(request): Json<Request>
) -> Json<Value> {
    let start_time = std::time::Instant::now();
    
    // transaction.nameを設定
    tracing::Span::current().record("transaction.name", "WebTransaction/server/POST /admin");

    info!("🔐 Handling admin request for user: {}", request.user_id);
    
    // ユーザー・テナント情報を記録
    telemetry_manager.record_user_info(&request.user_id, &request.tenant_id);
    
    match nrkk_rust_lambda::processes::process_admin_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 200);
            tracing::Span::current().record("result", "success");
            
            // メトリクスを記録
            telemetry_manager.record_request_metrics("/admin", "POST", 200, duration_ms);
            
            info!("✅ Admin request completed successfully");
            Json(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 500);
            tracing::Span::current().record("result", "error");
            telemetry_manager.record_error_in_span(e.as_ref());
            
            // エラーメトリクスを記録
            telemetry_manager.record_request_metrics("/admin", "POST", 500, duration_ms);
            
            error!("❌ Admin request failed: {}", e);
            Json(json!({
                "status": "error",
                "error": e.to_string()
            }))
        }
    }
}

#[instrument(
    skip_all,
    name = "GET /health",
    fields(
        span.kind = "server",
        http.request.method = "GET",
        http.route = "/health",
        http.response.status_code = 200,
        result = "success"
    )
)]
async fn health_check(
    State(telemetry_manager): State<Arc<TelemetryManager>>,
) -> Json<Value> {
    let start_time = std::time::Instant::now();
    info!("❤️ Health check requested");
    
    let response = json!({
        "status": "healthy",
        "service": "nrkk-rust-lambda",
        "timestamp": chrono::Utc::now().to_rfc3339()
    });
    
    let duration_ms = start_time.elapsed().as_millis() as f64;
    telemetry_manager.record_request_metrics("/health", "GET", 200, duration_ms);
    
    Json(response)
}