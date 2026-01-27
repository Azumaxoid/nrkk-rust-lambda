use crate::models::{Request, Response};
use crate::services;
use log::info;
use tracing::instrument;

/// 管理者処理 - 高権限処理
#[instrument(
    level = "debug",
    skip_all,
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
    
    // Data processing for admin-related operations
    eprintln!("🎯 [process_admin_logic] About to call data_service::process_data");
    let data_result = services::data_service::DataService::process_data(&request).await
        .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;
    eprintln!("✅ [process_admin_logic] data_service::process_data completed successfully");
    
    // データベースメンテナンス（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(1400)).await;
    
    // 監査ログ記録
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    services::audit_service::AuditService::log_request(&request);
    
    Ok(Response {
        message: format!("Admin processing completed for user {}", request.user_id),
        data: data_result,
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}