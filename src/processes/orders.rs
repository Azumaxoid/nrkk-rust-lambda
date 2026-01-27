use crate::models::{Request, Response};
use crate::services;
use log::info;
use tracing::instrument;

/// 注文処理 - 重い処理をシミュレート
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
        error.type = tracing::field::Empty,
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
    
    // Data processing for order-related operations
    eprintln!("🎯 [process_orders_logic] About to call data_service::process_data");
    let data_result = services::data_service::DataService::process_data(&request).await
        .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;
    eprintln!("✅ [process_orders_logic] data_service::process_data completed successfully");
    
    // 配送手配（シミュレート）
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    
    Ok(Response {
        message: format!("Order processing completed for user {}", request.user_id),
        data: data_result,
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}