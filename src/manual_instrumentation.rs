//! AWS Lambda手動計装版の実装

use lambda_runtime::{Error, LambdaEvent};
use crate::models::{Request, ApiGatewayRequest, ApiGatewayResponse};
use crate::services::{
    auth_service::AuthService,
    tenant_service::TenantService,
    user_service::UserService,
    data_service::DataService,
    validation_service::ValidationService,
};
use log::{info, debug, error};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

// Global storage for TelemetryManager (Lambda environment only)
static GLOBAL_TELEMETRY_MANAGER: OnceLock<Arc<nrkk_rust_telemetry::TelemetryManager>> = OnceLock::new();

/// 手動計装版のLambda関数ハンドラー
/// 
/// `instrument_aws_lambda_handler`マクロを使用せず、手動でspanを管理します。
/// これにより、Lambda関数の終了直前にspanを終了させることができます。
pub async fn manual_function_handler(event: LambdaEvent<ApiGatewayRequest>) -> Result<ApiGatewayResponse, Error> {
    let (api_request, context) = event.into_parts();
    let event = LambdaEvent::new(api_request, context.clone());
    
    // テレメトリマネージャーを取得
    let manager = GLOBAL_TELEMETRY_MANAGER.get()
        .ok_or_else(|| Error::from("TelemetryManager not initialized"))?;
    
    // 手動計装を初期化
    let lambda_span = manager.init_lambda_instrumentation(
        "manual_function_handler",
        Some(&event.payload),
        &context
    ).await.map_err(|e| Error::from(e.to_string()))?;
    
    let start_time = Instant::now();
    
    // HTTP関連の情報を記録
    lambda_span.record("http.method", &event.payload.http_method);
    lambda_span.record("http.route", &event.payload.path);
    
    // Lambda環境情報をログに記録
    debug!("Lambda function ARN from context: {}", context.invoked_function_arn);
    
    // レスポンスヘッダーを設定
    let mut headers = HashMap::new();
    headers.insert("Content-Type".to_string(), "application/json".to_string());
    headers.insert("Access-Control-Allow-Origin".to_string(), "*".to_string());

    // ボディからRequestを解析
    let request: Request = match event.payload.body {
        Some(body) => {
            match serde_json::from_str::<Request>(&body) {
                Ok(req) => {
                    // ユーザー情報をspanに記録
                    lambda_span.record("user.id", &req.user_id);
                    lambda_span.record("tenant.id", &req.tenant_id);
                    lambda_span.record("action", &req.action);
                    req
                },
                Err(e) => {
                    // エラー情報をspanに記録
                    lambda_span.record("error", true);
                    lambda_span.record("error.message", &e.to_string());
                    lambda_span.record("error.type", "request_body_parse_error");
                    lambda_span.record("http.response.status_code", 400);
                    lambda_span.record("result", "error");
                    
                    // HTTPリクエストメトリクスを記録（400エラー）
                    manager.record_request_metrics(&event.payload.path, &event.payload.http_method, 400, 0.0);
                    
                    error!("Failed to parse request body: {}", e);
                    
                    // 結果を記録
                    let duration_ms = start_time.elapsed().as_millis() as f64;
                    let result: Result<(), Error> = Err(Error::from(e.to_string()));
                    manager.record_lambda_result(&lambda_span, &result, duration_ms);
                    
                    // spanが自動的に終了し、フラッシュされる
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
            // エラー情報をspanに記録
            lambda_span.record("error", true);
            lambda_span.record("error.message", "Missing request body");
            lambda_span.record("error.type", "missing_request_body_error");
            lambda_span.record("http.response.status_code", 400);
            lambda_span.record("result", "error");
            
            // HTTPリクエストメトリクスを記録（400エラー）
            manager.record_request_metrics(&event.payload.path, &event.payload.http_method, 400, 0.0);
            
            error!("Missing request body");
            
            // 結果を記録
            let duration_ms = start_time.elapsed().as_millis() as f64;
            let result: Result<(), Error> = Err(Error::from("Missing request body"));
            manager.record_lambda_result(&lambda_span, &result, duration_ms);
            
            // spanが自動的に終了し、フラッシュされる
            return Ok(ApiGatewayResponse {
                status_code: 400,
                headers,
                body: serde_json::json!({
                    "error": "Missing request body"
                }).to_string(),
            });
        }
    };

    let route = &event.payload.path;
    info!("Processing request for route: {}, user_id: {}, tenant_id: {}", 
          route, request.user_id, request.tenant_id);

    // Select processing by route
    let result = match route.as_str() {
        "/" => process_root_logic_manual(&request, &lambda_span).await,
        "/users" => process_users_logic_manual(&request, &lambda_span).await,
        "/orders" => process_orders_logic_manual(&request, &lambda_span).await,
        "/analytics" => process_analytics_logic_manual(&request, &lambda_span).await,
        "/notifications" => process_notifications_logic_manual(&request, &lambda_span).await,
        "/admin" => process_admin_logic_manual(&request, &lambda_span).await,
        _ => process_business_logic_manual(&request, &lambda_span).await,
    };

    match result {
        Ok(response) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            
            // 成功情報をspanに記録
            lambda_span.record("http.response.status_code", 200);
            lambda_span.record("result", "success");
            
            // HTTPリクエストメトリクスを記録
            manager.record_request_metrics(route, &event.payload.http_method, 200, duration_ms);
            
            info!("Business logic completed successfully for route: {} in {:.2}ms", route, duration_ms);

            // 結果を記録
            let success_result: Result<(), Error> = Ok(());
            manager.record_lambda_result(&lambda_span, &success_result, duration_ms);
            
            // spanが自動的に終了し、フラッシュされる
            Ok(ApiGatewayResponse {
                status_code: 200,
                headers,
                body: serde_json::to_string(&response).unwrap_or_else(|_| "{}".to_string()),
            })
        }
        Err(e) => {
            let duration_ms = start_time.elapsed().as_millis() as f64;
            
            // エラー情報をspanに記録
            manager.record_error_in_span(&*e);
            lambda_span.record("error", true);
            lambda_span.record("error.message", &e.to_string());
            lambda_span.record("error.type", "AppError");
            lambda_span.record("http.response.status_code", 500);
            lambda_span.record("result", "error");
            
            // HTTPリクエストメトリクスを記録（エラーケース）
            manager.record_request_metrics(route, &event.payload.http_method, 500, duration_ms);
            
            error!("❌ Business logic error for route: {} after {:.2}ms: {}", route, duration_ms, e);
            
            // 結果を記録
            let error_result: Result<(), Error> = Err(Error::from(e.to_string()));
            manager.record_lambda_result(&lambda_span, &error_result, duration_ms);
            
            // spanが自動的に終了し、フラッシュされる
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

/// 手動計装版のビジネスロジック処理
async fn process_business_logic_manual(
    request: &Request, 
    lambda_span: &nrkk_rust_telemetry::LambdaSpanGuard
) -> Result<crate::models::Response, Box<dyn std::error::Error + Send + Sync>> {
    // 子spanを作成してビジネスロジックを実行
    let manager = GLOBAL_TELEMETRY_MANAGER.get().unwrap();
    let business_span = manager.create_async_span("business_logic", Some(vec![
        nrkk_rust_telemetry::KeyValue::new("user.id", request.user_id.clone()),
        nrkk_rust_telemetry::KeyValue::new("tenant.id", request.tenant_id.clone()),
        nrkk_rust_telemetry::KeyValue::new("action", request.action.clone()),
    ]));
    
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
    let cache_key = crate::services::cache_service::CacheService::generate_key(&request.tenant_id, &request.user_id, "profile");
    let _cached_data = crate::services::cache_service::CacheService::get(&cache_key);
    
    // 監査ログ記録
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    crate::services::audit_service::AuditService::log_request(&request);
    
    // Notification service
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    crate::services::notification_service::NotificationService::send_success_notification(&request.user_id, &request.tenant_id, &request.action);
    
    // メトリクス記録
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    crate::services::metrics_service::MetricsService::increment_request_count(&request.tenant_id, &request.user_id);
    
    // レート制限チェック
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    crate::services::rate_limit_service::RateLimitService::check_rate_limit(&request.user_id, &request.tenant_id)?;
    
    info!("🎉 All service calls completed successfully");
    
    // 子spanの処理時間を記録
    business_span.record("duration_ms", business_span.elapsed_ms());
    business_span.record("result", "success");
    
    // 親spanにも情報を記録
    lambda_span.record("business_logic.duration_ms", business_span.elapsed_ms());
    lambda_span.record("business_logic.result", "success");
    
    Ok(crate::models::Response {
        message: format!("Success for user {} in tenant {}", request.user_id, request.tenant_id),
        data: result,
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}

/// 手動計装版のルート処理
async fn process_root_logic_manual(
    request: &Request, 
    lambda_span: &nrkk_rust_telemetry::LambdaSpanGuard
) -> Result<crate::models::Response, Box<dyn std::error::Error + Send + Sync>> {
    info!("🏠 Processing root logic for user: {}", request.user_id);
    lambda_span.record("route.type", "root");
    
    process_business_logic_manual(request, lambda_span).await
}

/// 手動計装版のユーザー処理
async fn process_users_logic_manual(
    request: &Request, 
    lambda_span: &nrkk_rust_telemetry::LambdaSpanGuard
) -> Result<crate::models::Response, Box<dyn std::error::Error + Send + Sync>> {
    info!("👤 Processing users logic for user: {}", request.user_id);
    lambda_span.record("route.type", "users");
    
    // ユーザー処理は比較的軽量（0.2〜1秒）
    let delay_ms = 600;
    info!("👤 Users processing delay: {}ms", delay_ms);
    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
    
    // Basic authentication and user validation only
    AuthService::authenticate(&request.user_id, &request.tenant_id)?;
    UserService::validate_user(&request.user_id, &request.tenant_id)?;
    
    lambda_span.record("processing.delay_ms", delay_ms);
    lambda_span.record("processing.type", "lightweight");
    
    Ok(crate::models::Response {
        message: format!("Users processing completed for user {}", request.user_id),
        data: format!("User management action: {}", request.action),
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}

/// 手動計装版の注文処理
async fn process_orders_logic_manual(
    request: &Request, 
    lambda_span: &nrkk_rust_telemetry::LambdaSpanGuard
) -> Result<crate::models::Response, Box<dyn std::error::Error + Send + Sync>> {
    info!("🛒 Processing orders logic for user: {}", request.user_id);
    lambda_span.record("route.type", "orders");
    
    // 注文処理は重い（1〜4秒）
    let delay_ms = 2500;
    info!("🛒 Orders processing delay: {}ms", delay_ms);
    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
    
    // 複数のサービス呼び出し
    AuthService::authenticate(&request.user_id, &request.tenant_id)?;
    
    // 在庫チェック（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(550)).await;
    lambda_span.record("inventory.check_duration_ms", 550);
    
    // 支払い処理（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    lambda_span.record("payment.processing_duration_ms", 700);
    
    // 配送手配（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    lambda_span.record("shipping.arrangement_duration_ms", 400);
    
    lambda_span.record("processing.delay_ms", delay_ms);
    lambda_span.record("processing.type", "heavy");
    
    Ok(crate::models::Response {
        message: format!("Order processing completed for user {}", request.user_id),
        data: format!("Order action: {} - Heavy processing completed", request.action),
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}

/// 手動計装版の分析処理
async fn process_analytics_logic_manual(
    request: &Request, 
    lambda_span: &nrkk_rust_telemetry::LambdaSpanGuard
) -> Result<crate::models::Response, Box<dyn std::error::Error + Send + Sync>> {
    info!("📊 Processing analytics logic for user: {}", request.user_id);
    lambda_span.record("route.type", "analytics");
    
    // 分析処理は中程度（0.8〜2.5秒）
    let delay_ms = 1650;
    info!("📊 Analytics processing delay: {}ms", delay_ms);
    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
    
    // データ収集
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    lambda_span.record("analytics.data_collection_duration_ms", 350);
    
    // データ分析
    tokio::time::sleep(std::time::Duration::from_millis(650)).await;
    lambda_span.record("analytics.analysis_duration_ms", 650);
    
    // レポート生成
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    lambda_span.record("analytics.report_generation_duration_ms", 500);
    
    lambda_span.record("processing.delay_ms", delay_ms);
    lambda_span.record("processing.type", "medium");
    
    Ok(crate::models::Response {
        message: format!("Analytics processing completed for user {}", request.user_id),
        data: format!("Analytics action: {} - Complex calculations completed", request.action),
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}

/// 手動計装版の通知処理
async fn process_notifications_logic_manual(
    request: &Request, 
    lambda_span: &nrkk_rust_telemetry::LambdaSpanGuard
) -> Result<crate::models::Response, Box<dyn std::error::Error + Send + Sync>> {
    info!("🔔 Processing notifications logic for user: {}", request.user_id);
    lambda_span.record("route.type", "notifications");
    
    // 通知処理は軽量だが外部依存（0.3〜1.5秒）
    let delay_ms = 900;
    info!("🔔 Notifications processing delay: {}ms", delay_ms);
    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
    
    // メール送信（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    lambda_span.record("notifications.email_duration_ms", 400);
    
    // SMS送信（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(275)).await;
    lambda_span.record("notifications.sms_duration_ms", 275);
    
    // プッシュ通知（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    lambda_span.record("notifications.push_duration_ms", 200);
    
    lambda_span.record("processing.delay_ms", delay_ms);
    lambda_span.record("processing.type", "external_dependent");
    
    Ok(crate::models::Response {
        message: format!("Notifications processing completed for user {}", request.user_id),
        data: format!("Notification action: {} - External API calls completed", request.action),
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}

/// 手動計装版の管理者処理
async fn process_admin_logic_manual(
    request: &Request, 
    lambda_span: &nrkk_rust_telemetry::LambdaSpanGuard
) -> Result<crate::models::Response, Box<dyn std::error::Error + Send + Sync>> {
    info!("🔐 Processing admin logic for user: {}", request.user_id);
    lambda_span.record("route.type", "admin");
    
    // 管理者処理は重い（1.5〜5秒）
    let delay_ms = 3250;
    info!("🔐 Admin processing delay: {}ms", delay_ms);
    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
    
    // 管理者権限チェック
    AuthService::authenticate(&format!("admin-{}", request.user_id), &request.tenant_id)?;
    lambda_span.record("admin.auth_check", true);
    
    // システム設定変更（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(850)).await;
    lambda_span.record("admin.system_config_duration_ms", 850);
    
    // データベースメンテナンス（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(1400)).await;
    lambda_span.record("admin.db_maintenance_duration_ms", 1400);
    
    // 監査ログ記録
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    crate::services::audit_service::AuditService::log_request(&request);
    lambda_span.record("admin.audit_log_duration_ms", 350);
    
    lambda_span.record("processing.delay_ms", delay_ms);
    lambda_span.record("processing.type", "high_privilege");
    
    Ok(crate::models::Response {
        message: format!("Admin processing completed for user {}", request.user_id),
        data: format!("Admin action: {} - High-privilege operations completed", request.action),
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}

/// グローバルTelemetryManagerを設定
pub fn set_global_telemetry_manager(manager: Arc<nrkk_rust_telemetry::TelemetryManager>) -> Result<(), Arc<nrkk_rust_telemetry::TelemetryManager>> {
    GLOBAL_TELEMETRY_MANAGER.set(manager)
}

/// グローバルTelemetryManagerを取得
pub fn get_global_telemetry_manager() -> Option<&'static Arc<nrkk_rust_telemetry::TelemetryManager>> {
    GLOBAL_TELEMETRY_MANAGER.get()
}