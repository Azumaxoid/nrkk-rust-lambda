use crate::models::{Request, Response};
use crate::services;
use log::info;
use tracing::instrument;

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
    
    // Data processing for user-related operations
    eprintln!("🎯 [process_users_logic] About to call data_service::process_data");
    let data_result = services::data_service::DataService::process_data(&request).await
        .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;
    eprintln!("✅ [process_users_logic] data_service::process_data completed successfully");
    
    Ok(Response {
        message: format!("Users processing completed for user {}", request.user_id),
        data: data_result,
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}