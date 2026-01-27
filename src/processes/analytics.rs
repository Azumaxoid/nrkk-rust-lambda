use crate::models::{Request, Response};
use crate::services;
use log::info;
use tracing::instrument;

/// 分析処理 - 複雑な計算処理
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
pub async fn process_analytics_logic(request: &Request) -> Result<Response, Box<dyn std::error::Error + Send + Sync>> {
    info!("📊 Processing analytics logic for user: {}", request.user_id);
    
    // 分析処理は中程度（0.8〜2.5秒）
    let delay_ms = 1650;
    info!("📊 Analytics processing delay: {}ms", delay_ms);
    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
    
    // データ収集
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    
    // Data processing for analytics operations
    eprintln!("🎯 [process_analytics_logic] About to call data_service::process_data");
    let data_result = services::data_service::DataService::process_data(&request).await
        .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;
    eprintln!("✅ [process_analytics_logic] data_service::process_data completed successfully");
    
    // データ分析
    tokio::time::sleep(std::time::Duration::from_millis(650)).await;
    
    // レポート生成
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    
    Ok(Response {
        message: format!("Analytics processing completed for user {}", request.user_id),
        data: data_result,
        user_id: request.user_id.clone(),
        tenant_id: request.tenant_id.clone(),
    })
}