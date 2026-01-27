use axum::{
    extract::Json,
    response::Json as ResponseJson,
    routing::{get, post},
    Router,
};
use nrkk_rust_lambda::models::Request;
use nrkk_rust_lambda::telemetry_delegator::{init_telemetry_async, global_delegator};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tower_http::cors::CorsLayer;
use log::{info, error, warn};
use tracing::instrument;

#[tokio::main]
async fn main() {
    // デバッグ用の初期ログ
    eprintln!("🔍 Starting server initialization with TelemetryDelegator...");
    
    // TelemetryDelegatorを使用してテレメトリを非同期で初期化
    if let Err(e) = init_telemetry_async("nrkk-rust-lambda-server").await {
        eprintln!("Failed to initialize telemetry via delegator: {}", e);
        eprintln!("Falling back to basic logging...");
        
        // フォールバック: 基本的なログ設定
        if std::env::var("RUST_LOG").is_err() {
            std::env::set_var("RUST_LOG", "info");
        }
        
        let _ = tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .try_init();
    } else {
        eprintln!("✅ TelemetryDelegator initialized successfully");
    }
    
    eprintln!("🚀 Starting HTTP server with TelemetryDelegator...");
    info!("🚀 Starting HTTP server with TelemetryDelegator...");

    // ルーターを構築（TelemetryDelegatorは状態として渡す必要なし）
    let app = Router::new()
        .route("/", post(handle_request))
        .route("/users", post(handle_users_request))
        .route("/orders", post(handle_orders_request))
        .route("/analytics", post(handle_analytics_request))
        .route("/notifications", post(handle_notifications_request))
        .route("/admin", post(handle_admin_request))
        .route("/health", get(health_check))
        .layer(CorsLayer::permissive());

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

    // サーバー初期化完了メトリクスを送信
    eprintln!("📊 Sending server initialization metrics to OTLP collector...");
    global_delegator().record_custom_metric("server.initialization.completed", 1.0);
    global_delegator().record_custom_metric("server.endpoints.count", 7.0);
    global_delegator().record_custom_metric("server.port", port as f64);
    
    // 各エンドポイントの初期化メトリクス
    let endpoints = vec![
        ("/", "POST"),
        ("/users", "POST"),
        ("/orders", "POST"),
        ("/analytics", "POST"),
        ("/notifications", "POST"),
        ("/admin", "POST"),
        ("/health", "GET"),
    ];
    
    for (path, method) in endpoints {
        global_delegator().record_request_metrics(path, method, 0, 0.0, None); // 初期化メトリクス
    }
    
    eprintln!("✅ Server initialization metrics sent successfully");
    info!("🚀 Server is ready to accept requests!");

    let result = axum::serve(listener, app).await;

    // シャットダウン時にTelemetryDelegatorをクリーンアップ
    global_delegator().shutdown_telemetry().await;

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
        otel.kind = "server",
        user.id = %request.user_id,
        tenant.id = %request.tenant_id,
        action = %request.action,
        http.response.status_code = tracing::field::Empty,
        result = tracing::field::Empty,
    )
)]
#[axum::debug_handler]
async fn handle_request(
    Json(request): Json<Request>
) -> ResponseJson<Value> {
    let start_time = std::time::Instant::now();

    info!("📨 Handling general request for user: {}", request.user_id);
    
    // ユーザー・テナント情報を記録
    global_delegator().record_user_info(&request.user_id, &request.tenant_id);
    
    match nrkk_rust_lambda::processes::process_root_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            
            // メトリクスを記録
            global_delegator().record_request_metrics("/", "POST", 200, duration_ms, None);
            
            info!("✅ Request completed successfully");
            ResponseJson(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            global_delegator().record_error_in_span(e.as_ref());
            
            // エラーメトリクスを記録
            global_delegator().record_request_metrics("/", "POST", 500, duration_ms, Some(e.as_ref()));
            
            error!("❌ Request failed: {}", e);
            ResponseJson(json!({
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
        otel.kind = "server",
        user.id = %request.user_id,
        tenant.id = %request.tenant_id,
        action = %request.action,
        http.response.status_code = tracing::field::Empty,
        result = tracing::field::Empty,
    )
)]
#[axum::debug_handler]
async fn handle_users_request(
    Json(request): Json<Request>
) -> ResponseJson<Value> {
    let start_time = std::time::Instant::now();
    
    info!("👤 Handling users request for user: {}", request.user_id);
    
    // ユーザー・テナント情報を記録
    global_delegator().record_user_info(&request.user_id, &request.tenant_id);
    
    match nrkk_rust_lambda::processes::process_users_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            
            // メトリクスを記録
            global_delegator().record_request_metrics("/users", "POST", 200, duration_ms, None);
            
            info!("✅ Users request completed successfully");
            ResponseJson(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            global_delegator().record_error_in_span(e.as_ref());
            
            // エラーメトリクスを記録
            global_delegator().record_request_metrics("/users", "POST", 500, duration_ms, Some(e.as_ref()));
            
            error!("❌ Users request failed: {}", e);
            ResponseJson(json!({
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
        otel.kind = "server"
    )
)]
#[axum::debug_handler]
async fn handle_orders_request(
    Json(request): Json<Request>
) -> ResponseJson<Value> {
    let start_time = std::time::Instant::now();
    
    info!("🛒 Handling orders request for user: {}", request.user_id);
    
    // ユーザー・テナント情報を記録
    global_delegator().record_user_info(&request.user_id, &request.tenant_id);
    
    match nrkk_rust_lambda::processes::process_orders_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            
            // メトリクスを記録
            global_delegator().record_request_metrics("/orders", "POST", 200, duration_ms, None);
            
            info!("✅ Orders request completed successfully");
            ResponseJson(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            global_delegator().record_error_in_span(e.as_ref());
            
            // エラーメトリクスを記録
            global_delegator().record_request_metrics("/orders", "POST", 500, duration_ms, Some(e.as_ref()));
            
            error!("❌ Orders request failed: {}", e);
            ResponseJson(json!({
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
        transaction.name = "POST /analytics",
        transaction.type = "web",
        otel.kind = "server"
    )
)]
#[axum::debug_handler]
async fn handle_analytics_request(
    Json(request): Json<Request>
) -> ResponseJson<Value> {
    let start_time = std::time::Instant::now();
    
    info!("📊 Handling analytics request for user: {}", request.user_id);
    
    // ユーザー・テナント情報を記録
    global_delegator().record_user_info(&request.user_id, &request.tenant_id);
    
    match nrkk_rust_lambda::processes::process_analytics_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 200);
            tracing::Span::current().record("result", "success");
            
            // メトリクスを記録
            global_delegator().record_request_metrics("/analytics", "POST", 200, duration_ms, None);
            
            info!("✅ Analytics request completed successfully");
            ResponseJson(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 500);
            tracing::Span::current().record("result", "error");
            global_delegator().record_error_in_span(e.as_ref());
            
            // エラーメトリクスを記録
            global_delegator().record_request_metrics("/analytics", "POST", 500, duration_ms, Some(e.as_ref()));
            
            error!("❌ Analytics request failed: {}", e);
            ResponseJson(json!({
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
        transaction.name = "POST /notifications",
        transaction.type = "web",
        otel.kind = "server"
    )
)]
#[axum::debug_handler]
async fn handle_notifications_request(
    Json(request): Json<Request>
) -> ResponseJson<Value> {
    let start_time = std::time::Instant::now();
    
    info!("🔔 Handling notifications request for user: {}", request.user_id);
    
    // ユーザー・テナント情報を記録
    global_delegator().record_user_info(&request.user_id, &request.tenant_id);
    
    match nrkk_rust_lambda::processes::process_notifications_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 200);
            tracing::Span::current().record("result", "success");
            
            // メトリクスを記録
            global_delegator().record_request_metrics("/notifications", "POST", 200, duration_ms, None);
            
            info!("✅ Notifications request completed successfully");
            ResponseJson(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 500);
            tracing::Span::current().record("result", "error");
            global_delegator().record_error_in_span(e.as_ref());
            
            // エラーメトリクスを記録
            global_delegator().record_request_metrics("/notifications", "POST", 500, duration_ms, Some(e.as_ref()));
            
            error!("❌ Notifications request failed: {}", e);
            ResponseJson(json!({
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
        transaction.name = "POST /admin",
        transaction.type = "web",
        otel.kind = "server"
    )
)]
#[axum::debug_handler]
async fn handle_admin_request(
    Json(request): Json<Request>
) -> ResponseJson<Value> {
    let start_time = std::time::Instant::now();

    info!("🔐 Handling admin request for user: {}", request.user_id);
    
    // ユーザー・テナント情報を記録
    global_delegator().record_user_info(&request.user_id, &request.tenant_id);
    
    match nrkk_rust_lambda::processes::process_admin_logic(&request).await {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 200);
            tracing::Span::current().record("result", "success");
            
            // メトリクスを記録
            global_delegator().record_request_metrics("/admin", "POST", 200, duration_ms, None);
            
            info!("✅ Admin request completed successfully");
            ResponseJson(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            tracing::Span::current().record("http.response.status_code", 500);
            tracing::Span::current().record("result", "error");
            global_delegator().record_error_in_span(e.as_ref());
            
            // エラーメトリクスを記録
            global_delegator().record_request_metrics("/admin", "POST", 500, duration_ms, Some(e.as_ref()));
            
            error!("❌ Admin request failed: {}", e);
            ResponseJson(json!({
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
        http.request.method = "GET",
        http.route = "/health",
        http.response.status_code = 200,
        result = "success",
        transaction.name = "GET /health",
        transaction.type = "web",
        otel.kind = "server"
    )
)]
async fn health_check() -> ResponseJson<Value> {
    eprintln!("🔍 Health check called");
    info!("❤️ Health check requested");
    
    // 軽量なヘルスチェック - テレメトリ処理を最小限に
    let response = ResponseJson(json!({
        "status": "healthy",
        "service": "nrkk-rust-lambda"
    }));
    
    info!("✅ Health check completed");
    eprintln!("🔍 Health check response created");
    response
}