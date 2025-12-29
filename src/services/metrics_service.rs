use log::info;
use tracing::instrument;

pub struct MetricsService;

impl MetricsService {
    /// メトリクスを記録
    #[instrument(
        name = "metrics_service.record_metric",
        fields(
            metric.name = %metric_name,
            metric.value = %value,
            tenant.id = %tenant_id,
            span.kind = "server"
        )
    )]
    pub fn record_metric(metric_name: &str, value: f64, tenant_id: &str) {
        info!("METRIC: {} = {} (tenant: {})", metric_name, value, tenant_id);
        // 実際にはCloudWatch Metricsに送信
    }
    
    /// リクエスト数をカウント
    #[instrument(
        name = "metrics_service.increment_request_count",
        fields(
            tenant.id = %tenant_id,
            user.id = %user_id,
            metric.type = "request_count",
            span.kind = "server"
        )
    )]
    pub fn increment_request_count(tenant_id: &str, user_id: &str) {
        Self::record_metric("request_count", 1.0, tenant_id);
        info!("Request count incremented for user: {} in tenant: {}", user_id, tenant_id);
    }
    
    /// エラー数をカウント
    #[instrument(
        name = "metrics_service.increment_error_count",
        fields(
            tenant.id = %tenant_id,
            error.type = %error_type,
            metric.type = "error_count",
            span.kind = "server"
        )
    )]
    pub fn increment_error_count(tenant_id: &str, error_type: &str) {
        Self::record_metric(&format!("error_count_{}", error_type), 1.0, tenant_id);
        info!("Error count incremented for type: {} in tenant: {}", error_type, tenant_id);
    }
    
    /// レスポンスタイムを記録
    #[instrument(
        name = "metrics_service.record_response_time",
        fields(
            tenant.id = %tenant_id,
            duration_ms = %duration_ms,
            metric.type = "response_time",
            span.kind = "server"
        )
    )]
    pub fn record_response_time(tenant_id: &str, duration_ms: f64) {
        Self::record_metric("response_time_ms", duration_ms, tenant_id);
        info!("Response time recorded: {}ms for tenant: {}", duration_ms, tenant_id);
    }
}
