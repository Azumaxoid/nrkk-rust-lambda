use axum::{
    http::StatusCode,
    response::Json,
    routing::{get, post},
    Router,
};
use nrkk_rust_lambda::{
    models::Request,
    process_business_logic_direct,
};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tower_http::cors::CorsLayer;
use tracing::{info, error};

#[tokio::main]
async fn main() {
    // 基本的なtracing初期化
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    info!("🚀 Starting HTTP server...");

    // ルーターを構築
    let app = Router::new()
        .route("/", post(handle_request))
        .route("/health", get(health_check))
        .layer(CorsLayer::permissive());

    // サーバーを起動
    let listener = TcpListener::bind("0.0.0.0:3000").await.unwrap();
    info!("🌐 Server listening on http://0.0.0.0:3000");
    info!("📋 Available endpoints:");
    info!("   POST /       - Process request");
    info!("   GET  /health - Health check");

    axum::serve(listener, app).await.unwrap();
}

#[axum::debug_handler]
async fn handle_request(Json(request): Json<Request>) -> Json<Value> {
    info!("📨 Handling request for user: {}", request.user_id);
    
    match process_business_logic_direct(&request).await {
        Ok(response) => {
            info!("✅ Request completed successfully");
            Json(json!({
                "status": "success",
                "response": response
            }))
        }
        Err(e) => {
            error!("❌ Request failed: {}", e);
            Json(json!({
                "status": "error",
                "error": e.to_string()
            }))
        }
    }
}

async fn health_check() -> Json<Value> {
    info!("❤️ Health check requested");
    Json(json!({
        "status": "healthy",
        "service": "nrkk-rust-lambda",
        "timestamp": chrono::Utc::now().to_rfc3339()
    }))
}