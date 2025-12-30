pub mod models;
pub mod services;
pub mod errors;
pub mod utils;

use lambda_runtime::{Error, LambdaEvent};
use models::{Request, Response, ApiGatewayRequest, ApiGatewayResponse};
use services::{
    auth_service::AuthService,
    tenant_service::TenantService,
    user_service::UserService,
    data_service::DataService,
    validation_service::ValidationService,
};
use log::{info, error};
use tracing::instrument;
use std::collections::HashMap;


#[instrument(
    skip_all,
    name = "function_handler",
    fields(
        aws.requestId = %event.context.request_id,
        http.method = tracing::field::Empty,
        http.route = tracing::field::Empty,
        user.id = tracing::field::Empty,
        tenant.id = tracing::field::Empty,
        action = tracing::field::Empty,
        http.response.status_code = tracing::field::Empty,
        duration_ms = tracing::field::Empty,
        result = tracing::field::Empty,
        error = tracing::field::Empty,
        error.message = tracing::field::Empty,
        error.type = tracing::field::Empty,
        request.id = tracing::field::Empty
    )
)]
pub async fn function_handler(event: LambdaEvent<ApiGatewayRequest>) -> Result<ApiGatewayResponse, Error> {
    let (api_request, context) = event.into_parts();
    
    // 現在のスパンを取得
    let current_span = tracing::Span::current();

    // 現在のスパンを取得してフィールドを設定
    current_span.record("http.method", &api_request.http_method);
    current_span.record("http.route", &api_request.path);
    
    // Lambda環境情報をログに記録
    info!("Lambda function ARN from context: {}", context.invoked_function_arn);
    
    // レスポンスヘッダーを設定
    let mut headers = HashMap::new();
    headers.insert("Content-Type".to_string(), "application/json".to_string());
    headers.insert("Access-Control-Allow-Origin".to_string(), "*".to_string());

    // ボディからRequestを解析
    let request: Request = match api_request.body {
        Some(body) => {
            match serde_json::from_str::<Request>(&body) {
                Ok(req) => {
                    // Add user information to span
                    current_span.record("user.id", &req.user_id);
                    current_span.record("tenant.id", &req.tenant_id);
                    current_span.record("action", &req.action);
                    req
                },
                Err(e) => {
                    // エラー情報をメインスパンに記録
                    current_span.record("error", true);
                    current_span.record("error.message", &e.to_string());
                    current_span.record("error.type", "request_body_parse_error");
                    current_span.record("http.response.status_code", 400);
                    current_span.record("result", "error");
                    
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
            // エラー情報をメインスパンに記録
            current_span.record("error", true);
            current_span.record("error.message", "Missing request body");
            current_span.record("error.type", "missing_request_body_error");
            current_span.record("http.response.status_code", 400);
            current_span.record("result", "error");
            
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

    // Business logic processing (by route)
    info!("Starting business logic processing for route: {}, user: {}", route, request.user_id);
    
    // 実行時間測定開始
    let start_time = std::time::Instant::now();

    // Select processing by route
    let result = match route.as_str() {
        "/" => process_root_logic(&request).await,
        "/users" => process_users_logic(&request).await,
        "/orders" => process_orders_logic(&request).await,
        "/analytics" => process_analytics_logic(&request).await,
        "/notifications" => process_notifications_logic(&request).await,
        "/admin" => process_admin_logic(&request).await,
        _ => process_business_logic(&request).await,
    };

    match result {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            
            // 現在のスパンに成功情報を記録
            current_span.record("http.response.status_code", 200);
            current_span.record("duration_ms", duration_ms);
            current_span.record("result", "success");
            
            info!("Business logic completed successfully for route: {} in {:.2}ms", route, duration_ms);

            Ok(ApiGatewayResponse {
                status_code: 200,
                headers,
                body: serde_json::to_string(&response).unwrap_or_else(|_| "{}".to_string()),
            })
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            
            // 現在のスパンにエラー情報を記録
            current_span.record("error", true);
            current_span.record("error.message", &e.to_string());
            current_span.record("error.type", "AppError");
            current_span.record("http.response.status_code", 500);
            current_span.record("duration_ms", duration_ms);
            current_span.record("result", "error");
            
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

#[instrument(
    level = "debug",
    skip_all,
    name = "process_business_logic",
    fields(
        user_id = %request.user_id,
        tenant_id = %request.tenant_id,
    )
)]
async fn process_business_logic(request: &Request) -> Result<Response, Box<dyn std::error::Error + Send + Sync>> {
    // ランダム遅延を追加（0.5秒〜3秒）
    let delay_ms = 1000; // 固定値に変更
    info!("🐌 Simulating slow API response: {}ms delay", delay_ms);
    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
    
    // Authentication service
    info!("1️⃣ Testing authentication...");
    AuthService::authenticate(&request.user_id, &request.tenant_id)?;
        
    // 権限チェック
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    AuthService::authenticate(&format!("{}-permission", request.user_id), &request.tenant_id)?;
    
    // Session validation
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    AuthService::authenticate(&format!("{}-session", request.user_id), &request.tenant_id)?;
    
    // Tenant validation
    TenantService::validate_tenant(&request.tenant_id)?;
    
    // テナント設定読み込み
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    TenantService::validate_tenant(&format!("{}-config", request.tenant_id))?;
    
    // テナント制限チェック
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    TenantService::validate_tenant(&format!("{}-limits", request.tenant_id))?;
    
    // User validation
    UserService::validate_user(&request.user_id, &request.tenant_id)?;
    
    // ユーザープロファイル
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    UserService::validate_user(&format!("{}-profile", request.user_id), &request.tenant_id)?;
    
    // ユーザー設定
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    UserService::validate_user(&format!("{}-settings", request.user_id), &request.tenant_id)?;
    
    // Request validation
    ValidationService::validate_request(&request)?;
    
    // Data processing
    let result = DataService::process_data(&request)?;
    
    // Cache service call
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    let cache_key = services::cache_service::CacheService::generate_key(&request.tenant_id, &request.user_id, "profile");
    let _cached_data = services::cache_service::CacheService::get(&cache_key);
    
    // 監査ログ記録
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    services::audit_service::AuditService::log_request(&request);
    
    // Notification service
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    services::notification_service::NotificationService::send_success_notification(&request.user_id, &request.tenant_id, &request.action);
    
    // メトリクス記録
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    services::metrics_service::MetricsService::increment_request_count(&request.tenant_id, &request.user_id);
    
    // レート制限チェック
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    services::rate_limit_service::RateLimitService::check_rate_limit(&request.user_id, &request.tenant_id)?;
    
    info!("🎉 All service calls completed successfully");
    
    Ok(Response {
        message: format!("Success for user {} in tenant {}", request.user_id, request.tenant_id),
        data: result,
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}

// Direct business logic processing function for HTTP server
pub async fn process_business_logic_direct(request: &Request) -> Result<Response, Box<dyn std::error::Error + Send + Sync>> {
    process_business_logic(request).await
}

// Route-specific business logic processing functions

/// Route processing - General processing
#[instrument(
    level = "debug",
    skip_all,
    name = "process_root_logic",
    fields(
        user.id = %request.user_id,
        tenant.id = %request.tenant_id,
        action = %request.action,
        http.response.status_code = tracing::field::Empty,
        duration_ms = tracing::field::Empty,
        result = tracing::field::Empty,
        error = tracing::field::Empty,
        error.message = tracing::field::Empty,
        error.type = tracing::field::Empty
    )
)]
pub async fn process_root_logic(request: &Request) -> Result<Response, Box<dyn std::error::Error + Send + Sync>> {
    info!("🏠 Processing root logic for user: {}", request.user_id);
    
    let result = process_business_logic(request).await;
    
    result
}

/// User management processing - Lightweight user-related processing
#[instrument(
    level = "debug",
    skip_all,
    name = "process_users_logic",
    fields(
        user.id = %request.user_id,
        tenant.id = %request.tenant_id,
        action = %request.action,
        http.response.status_code = tracing::field::Empty,
        duration_ms = tracing::field::Empty,
        result = tracing::field::Empty,
        error = tracing::field::Empty,
        error.message = tracing::field::Empty,
        error.type = tracing::field::Empty
    )
)]
pub async fn process_users_logic(request: &Request) -> Result<Response, Box<dyn std::error::Error + Send + Sync>> {
    info!("👤 Processing users logic for user: {}", request.user_id);
    
    let _start_time = std::time::Instant::now();
    
    // ユーザー処理は比較的軽量（0.2〜1秒）
    let delay_ms = 600;
    info!("👤 Users processing delay: {}ms", delay_ms);
    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
    
    // Basic authentication and user validation only
    services::auth_service::AuthService::authenticate(&request.user_id, &request.tenant_id)?;
    services::user_service::UserService::validate_user(&request.user_id, &request.tenant_id)?;
    
    Ok(Response {
        message: format!("Users processing completed for user {}", request.user_id),
        data: format!("User management action: {}", request.action),
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}

/// 注文処理 - 重い処理をシミュレート
#[instrument(
    level = "debug",
    skip_all,
    name = "process_orders_logic",
    fields(
        user.id = %request.user_id,
        tenant.id = %request.tenant_id,
        action = %request.action,
        http.response.status_code = tracing::field::Empty,
        duration_ms = tracing::field::Empty,
        result = tracing::field::Empty,
        error = tracing::field::Empty,
        error.message = tracing::field::Empty,
        error.type = tracing::field::Empty
    )
)]
pub async fn process_orders_logic(request: &Request) -> Result<Response, Box<dyn std::error::Error + Send + Sync>> {
    info!("🛒 Processing orders logic for user: {}", request.user_id);
        
    // 注文処理は重い（1〜4秒）
    let delay_ms = 2500;
    info!("🛒 Orders processing delay: {}ms", delay_ms);
    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
    
    // 複数のサービス呼び出し
    services::auth_service::AuthService::authenticate(&request.user_id, &request.tenant_id)?;
    
    // 在庫チェック（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(550)).await;
    
    // 支払い処理（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    
    // 配送手配（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    
    Ok(Response {
        message: format!("Order processing completed for user {}", request.user_id),
        data: format!("Order action: {} - Heavy processing completed", request.action),
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}

/// 分析処理 - 複雑な計算処理
#[instrument(
    level = "debug",
    skip_all,
    name = "process_analytics_logic",
    fields(
        user.id = %request.user_id,
        tenant.id = %request.tenant_id,
        action = %request.action,
        http.response.status_code = tracing::field::Empty,
        duration_ms = tracing::field::Empty,
        result = tracing::field::Empty,
        error = tracing::field::Empty,
        error.message = tracing::field::Empty,
        error.type = tracing::field::Empty
    )
)]
pub async fn process_analytics_logic(request: &Request) -> Result<Response, Box<dyn std::error::Error + Send + Sync>> {
    info!("📊 Processing analytics logic for user: {}", request.user_id);
    
    // 分析処理は中程度（0.8〜2.5秒）
    let delay_ms = 1650;
    info!("📊 Analytics processing delay: {}ms", delay_ms);
    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
    
    // データ収集
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    
    // データ分析
    tokio::time::sleep(std::time::Duration::from_millis(650)).await;
    
    // レポート生成
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    
    Ok(Response {
        message: format!("Analytics processing completed for user {}", request.user_id),
        data: format!("Analytics action: {} - Complex calculations completed", request.action),
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}

/// 通知処理 - 外部API呼び出しシミュレート
#[instrument(
    level = "debug",
    skip_all,
    name = "process_notifications_logic",
    fields(
        user.id = %request.user_id,
        tenant.id = %request.tenant_id,
        action = %request.action,
        http.response.status_code = tracing::field::Empty,
        duration_ms = tracing::field::Empty,
        result = tracing::field::Empty,
        error = tracing::field::Empty,
        error.message = tracing::field::Empty,
        error.type = tracing::field::Empty
    )
)]
pub async fn process_notifications_logic(request: &Request) -> Result<Response, Box<dyn std::error::Error + Send + Sync>> {
    info!("🔔 Processing notifications logic for user: {}", request.user_id);
    
    // 通知処理は軽量だが外部依存（0.3〜1.5秒）
    let delay_ms = 900;
    info!("🔔 Notifications processing delay: {}ms", delay_ms);
    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
    
    // メール送信（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    
    // SMS送信（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(275)).await;
    
    // プッシュ通知（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    
    Ok(Response {
        message: format!("Notifications processing completed for user {}", request.user_id),
        data: format!("Notification action: {} - External API calls completed", request.action),
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}

/// 管理者処理 - 高権限処理
#[instrument(
    level = "debug",
    skip_all,
    name = "process_admin_logic",
    fields(
        user.id = %request.user_id,
        tenant.id = %request.tenant_id,
        action = %request.action,
        http.response.status_code = tracing::field::Empty,
        duration_ms = tracing::field::Empty,
        result = tracing::field::Empty,
        error = tracing::field::Empty,
        error.message = tracing::field::Empty,
        error.type = tracing::field::Empty
    )
)]
pub async fn process_admin_logic(request: &Request) -> Result<Response, Box<dyn std::error::Error + Send + Sync>> {
    info!("🔐 Processing admin logic for user: {}", request.user_id);
    
    // 管理者処理は重い（1.5〜5秒）
    let delay_ms = 3250;
    info!("🔐 Admin processing delay: {}ms", delay_ms);
    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
    
    // 管理者権限チェック
    services::auth_service::AuthService::authenticate(&format!("admin-{}", request.user_id), &request.tenant_id)?;
    
    // システム設定変更（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(850)).await;
    
    // データベースメンテナンス（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(1400)).await;
    
    // 監査ログ記録
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    services::audit_service::AuditService::log_request(&request);
    
    Ok(Response {
        message: format!("Admin processing completed for user {}", request.user_id),
        data: format!("Admin action: {} - High-privilege operations completed", request.action),
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}