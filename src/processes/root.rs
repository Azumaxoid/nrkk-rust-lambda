use crate::models::{Request, Response};
use crate::services;
use log::info;
use tracing::instrument;

/// Root processing - General processing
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
    services::auth_service::AuthService::authenticate(&request.user_id, &request.tenant_id)?;
        
    // 権限チェック
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    services::auth_service::AuthService::authenticate(&format!("{}-permission", request.user_id), &request.tenant_id)?;
    
    // Session validation
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    services::auth_service::AuthService::authenticate(&format!("{}-session", request.user_id), &request.tenant_id)?;
    
    // Tenant validation
    services::tenant_service::TenantService::validate_tenant(&request.tenant_id)?;
    
    // テナント設定読み込み
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    services::tenant_service::TenantService::validate_tenant(&format!("{}-config", request.tenant_id))?;
    
    // テナント制限チェック
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    services::tenant_service::TenantService::validate_tenant(&format!("{}-limits", request.tenant_id))?;
    
    // User validation
    services::user_service::UserService::validate_user(&request.user_id, &request.tenant_id)?;
    
    // ユーザープロファイル
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    services::user_service::UserService::validate_user(&format!("{}-profile", request.user_id), &request.tenant_id)?;
    
    // ユーザー設定
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    services::user_service::UserService::validate_user(&format!("{}-settings", request.user_id), &request.tenant_id)?;
    
    // Request validation
    services::validation_service::ValidationService::validate_request(&request)?;
    
    // Data processing
    eprintln!("🎯 [process_business_logic] About to call data_service::process_data");
    let result = services::data_service::DataService::process_data(&request).await
        .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;
    eprintln!("✅ [process_business_logic] data_service::process_data completed successfully");
    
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