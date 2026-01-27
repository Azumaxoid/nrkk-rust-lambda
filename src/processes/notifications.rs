use crate::models::{Request, Response};
use crate::services;
use log::info;
use tracing::instrument;

/// 通知処理 - 外部API呼び出しシミュレート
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
pub async fn process_notifications_logic(request: &Request) -> Result<Response, Box<dyn std::error::Error + Send + Sync>> {
    info!("🔔 Processing notifications logic for user: {}", request.user_id);
    
    // 通知処理は軽量だが外部依存（0.3〜1.5秒）
    let delay_ms = 900;
    info!("🔔 Notifications processing delay: {}ms", delay_ms);
    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
    
    // メール送信（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    
    // Data processing for notification-related operations
    eprintln!("🎯 [process_notifications_logic] About to call data_service::process_data");
    let data_result = services::data_service::DataService::process_data(&request).await
        .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;
    eprintln!("✅ [process_notifications_logic] data_service::process_data completed successfully");
    
    // SMS送信（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(275)).await;
    
    // プッシュ通知（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    
    Ok(Response {
        message: format!("Notifications processing completed for user {}", request.user_id),
        data: data_result,
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}