use std::convert::Infallible;
use std::net::SocketAddr;
use hyper::service::{make_service_fn, service_fn};
use hyper::{Body, Method, Request, Response, Server, StatusCode};
use serde_json::json;
use tokio;
use tracing::{info, error};

#[tokio::main]
async fn main() {
    // 基本的なtracing初期化
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    info!("🚀 Starting simple HTTP server...");

    let addr = SocketAddr::from(([0, 0, 0, 0], 3000));

    let make_svc = make_service_fn(|_conn| async {
        Ok::<_, Infallible>(service_fn(handle_request))
    });

    let server = Server::bind(&addr).serve(make_svc);

    info!("🌐 Server listening on http://0.0.0.0:3000");
    info!("📋 Available endpoints:");
    info!("   POST /       - Process request");
    info!("   GET  /health - Health check");

    if let Err(e) = server.await {
        error!("Server error: {}", e);
    }
}

async fn handle_request(req: Request<Body>) -> Result<Response<Body>, Infallible> {
    match (req.method(), req.uri().path()) {
        (&Method::GET, "/health") => {
            info!("❤️ Health check requested");
            let response = json!({
                "status": "healthy",
                "service": "nrkk-rust-lambda",
                "timestamp": chrono::Utc::now().to_rfc3339()
            });
            Ok(Response::new(Body::from(response.to_string())))
        }
        (&Method::POST, "/") => {
            info!("📨 Handling POST request");
            
            // リクエストボディを読み取り
            let body_bytes = match hyper::body::to_bytes(req.into_body()).await {
                Ok(bytes) => bytes,
                Err(e) => {
                    error!("Failed to read request body: {}", e);
                    let response = json!({
                        "status": "error",
                        "error": "Failed to read request body"
                    });
                    return Ok(Response::builder()
                        .status(StatusCode::BAD_REQUEST)
                        .body(Body::from(response.to_string()))
                        .unwrap());
                }
            };

            // JSONをパース
            let request: nrkk_rust_lambda::models::Request = match serde_json::from_slice(&body_bytes) {
                Ok(req) => req,
                Err(e) => {
                    error!("Failed to parse JSON: {}", e);
                    let response = json!({
                        "status": "error",
                        "error": "Invalid JSON format"
                    });
                    return Ok(Response::builder()
                        .status(StatusCode::BAD_REQUEST)
                        .body(Body::from(response.to_string()))
                        .unwrap());
                }
            };

            info!("Processing request for user: {}", request.user_id);

            // ビジネスロジックを実行
            match nrkk_rust_lambda::process_business_logic_direct(&request).await {
                Ok(response) => {
                    info!("✅ Request completed successfully");
                    let json_response = json!({
                        "status": "success",
                        "response": response
                    });
                    Ok(Response::new(Body::from(json_response.to_string())))
                }
                Err(e) => {
                    error!("❌ Request failed: {}", e);
                    let json_response = json!({
                        "status": "error",
                        "error": e.to_string()
                    });
                    Ok(Response::builder()
                        .status(StatusCode::INTERNAL_SERVER_ERROR)
                        .body(Body::from(json_response.to_string()))
                        .unwrap())
                }
            }
        }
        _ => {
            let response = json!({
                "status": "error",
                "error": "Not Found",
                "available_endpoints": [
                    "POST /",
                    "GET /health"
                ]
            });
            Ok(Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Body::from(response.to_string()))
                .unwrap())
        }
    }
}