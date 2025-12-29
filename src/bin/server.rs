use axum::{
    response::Json,
    routing::{get, post},
    Router,
};
use nrkk_rust_lambda::{
    models::Request,
    telemetry,
};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tower_http::cors::CorsLayer;
use log::{info, error};
use tracing::instrument;

#[tokio::main]
async fn main() {
    // OpenTelemetryを初期化
    if let Err(e) = telemetry::init_telemetry() {
        eprintln!("Failed to initialize OpenTelemetry: {}", e);
        // OpenTelemetryの初期化に失敗してもアプリケーションは継続
        tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .init();
    }

    info!("🚀 Starting HTTP server with OpenTelemetry...");

    // ルーターを構築
    let app = Router::new()
        .route("/", post(handle_request))
        .route("/users", post(handle_users_request))
        .route("/orders", post(handle_orders_request))
        .route("/analytics", post(handle_analytics_request))
        .route("/notifications", post(handle_notifications_request))
        .route("/admin", post(handle_admin_request))
        .route("/health", get(health_check))
        .layer(CorsLayer::permissive());

    // サーバーを起動
    let listener = TcpListener::bind("0.0.0.0:3000").await.unwrap();
    info!("🌐 Server listening on http://0.0.0.0:3000");
    info!("📋 Available endpoints:");
    info!("   POST /              - Process general request");
    info!("   POST /users         - Process users request");
    info!("   POST /orders        - Process orders request");
    info!("   POST /analytics     - Process analytics request");
    info!("   POST /notifications - Process notifications request");
    info!("   POST /admin         - Process admin request");
    info!("   GET  /health        - Health check");

    let result = axum::serve(listener, app).await;

    // シャットダウン時にOpenTelemetryをクリーンアップ
    telemetry::shutdown_telemetry().await;

    result.unwrap();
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
async fn handle_request(Json(request): Json<Request>) -> Json<Value> {
    let start_time = std::time::Instant::now();
    
    // transaction.nameを設定
    tracing::Span::current().record("transaction.name", "WebTransaction/server/POST /");

    info!("📨 Handling general request for user: {}", request.user_id);
    
    match nrkk_rust_lambda::process_root_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 200);
            tracing::Span::current().record("result", "success");
            
            // メトリクスを記録
            telemetry::record_request_metrics("/", "POST", 200, duration_ms);
            
            info!("✅ Request completed successfully");
            Json(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 500);
            tracing::Span::current().record("result", "error");
            telemetry::record_error_in_span(e.as_ref());
            
            // エラーメトリクスを記録
            telemetry::record_request_metrics("/", "POST", 500, duration_ms);
            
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
        result = tracing::field::Empty,
        transaction.name = tracing::field::Empty
    )
)]
#[axum::debug_handler]
async fn handle_users_request(Json(request): Json<Request>) -> Json<Value> {
    let start_time = std::time::Instant::now();
    
    // transaction.nameを設定
    tracing::Span::current().record("transaction.name", "WebTransaction/server/POST /users");
    
    info!("👤 Handling users request for user: {}", request.user_id);
    
    match nrkk_rust_lambda::process_users_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 200);
            tracing::Span::current().record("result", "success");
            
            telemetry::record_request_metrics("/users", "POST", 200, duration_ms);
            
            info!("✅ Users request completed successfully");
            Json(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 500);
            tracing::Span::current().record("result", "error");
            telemetry::record_error_in_span(e.as_ref());
            
            telemetry::record_request_metrics("/users", "POST", 500, duration_ms);
            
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
async fn handle_orders_request(Json(request): Json<Request>) -> Json<Value> {
    let start_time = std::time::Instant::now();
    
    // transaction.nameを設定
    tracing::Span::current().record("transaction.name", "WebTransaction/server/POST /orders");
    
    info!("🛒 Handling orders request for user: {}", request.user_id);
    
    match nrkk_rust_lambda::process_orders_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 200);
            tracing::Span::current().record("result", "success");
            
            telemetry::record_request_metrics("/orders", "POST", 200, duration_ms);
            
            info!("✅ Orders request completed successfully");
            Json(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 500);
            tracing::Span::current().record("result", "error");
            telemetry::record_error_in_span(e.as_ref());
            
            telemetry::record_request_metrics("/orders", "POST", 500, duration_ms);
            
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
async fn handle_analytics_request(Json(request): Json<Request>) -> Json<Value> {
    let start_time = std::time::Instant::now();
    
    // transaction.nameを設定
    tracing::Span::current().record("transaction.name", "WebTransaction/server/POST /analytics");
    
    info!("📊 Handling analytics request for user: {}", request.user_id);
    
    match nrkk_rust_lambda::process_analytics_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 200);
            tracing::Span::current().record("result", "success");
            
            telemetry::record_request_metrics("/analytics", "POST", 200, duration_ms);
            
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
            telemetry::record_error_in_span(e.as_ref());
            
            telemetry::record_request_metrics("/analytics", "POST", 500, duration_ms);
            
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
async fn handle_notifications_request(Json(request): Json<Request>) -> Json<Value> {
    let start_time = std::time::Instant::now();
    
    // transaction.nameを設定
    tracing::Span::current().record("transaction.name", "WebTransaction/server/POST /notifications");
    
    info!("🔔 Handling notifications request for user: {}", request.user_id);
    
    match nrkk_rust_lambda::process_notifications_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 200);
            tracing::Span::current().record("result", "success");
            
            telemetry::record_request_metrics("/notifications", "POST", 200, duration_ms);
            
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
            telemetry::record_error_in_span(e.as_ref());
            
            telemetry::record_request_metrics("/notifications", "POST", 500, duration_ms);
            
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
async fn handle_admin_request(Json(request): Json<Request>) -> Json<Value> {
    let start_time = std::time::Instant::now();
    
    // transaction.nameを設定
    tracing::Span::current().record("transaction.name", "WebTransaction/server/POST /admin");

    info!("🔐 Handling admin request for user: {}", request.user_id);
    
    match nrkk_rust_lambda::process_admin_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 200);
            tracing::Span::current().record("result", "success");
            
            telemetry::record_request_metrics("/admin", "POST", 200, duration_ms);
            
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
            telemetry::record_error_in_span(e.as_ref());
            
            telemetry::record_request_metrics("/admin", "POST", 500, duration_ms);
            
            error!("❌ Admin request failed: {}", e);
            Json(json!({
                "status": "error",
                "error": e.to_string()
            }))
        }
    }
}

#[instrument(
    name = "GET /health",
    fields(
        span.kind = "server",
        http.request.method = "GET",
        http.route = "/health",
        http.response.status_code = 200,
        result = "success"
    )
)]
async fn health_check() -> Json<Value> {
    let start_time = std::time::Instant::now();
    info!("❤️ Health check requested");
    
    let response = json!({
        "status": "healthy",
        "service": "nrkk-rust-lambda",
        "timestamp": chrono::Utc::now().to_rfc3339()
    });
    
    let duration_ms = start_time.elapsed().as_millis() as f64;
    telemetry::record_request_metrics("/health", "GET", 200, duration_ms);
    
    Json(response)
}