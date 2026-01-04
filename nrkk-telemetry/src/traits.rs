use opentelemetry::KeyValue;
use std::future::Future;
use std::pin::Pin;

/// メトリクス処理のトレイト
pub trait MetricsProvider: Send + Sync {
    fn init(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;
    fn shutdown(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
    fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64);
    fn record_custom_metric(&self, name: &str, value: f64, attributes: Vec<KeyValue>);
    
    /// 強制的にメトリクスをフラッシュ（Lambda環境用）
    fn force_flush(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        // デフォルト実装（何もしない）
        Box::pin(async {})
    }
    
    // OpenTelemetry HTTP Semantic Conventions準拠の追加メソッド
    fn record_active_requests(&self, method: &str, increment: bool) {
        // デフォルト実装（何もしない）
        let _ = (method, increment);
    }
    
    fn record_request_body_size(&self, method: &str, endpoint: &str, size_bytes: u64) {
        // デフォルト実装（何もしない）
        let _ = (method, endpoint, size_bytes);
    }
    
    fn record_response_body_size(&self, method: &str, endpoint: &str, status_code: u16, size_bytes: u64) {
        // デフォルト実装（何もしない）
        let _ = (method, endpoint, status_code, size_bytes);
    }
}

/// トレーシング処理のトレイト
pub trait TracingProvider: Send + Sync {
    fn init(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;
    fn shutdown(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
    fn record_error_in_span(&self, error: &dyn std::error::Error);
    fn record_http_request(&self, method: &str, path: &str, status_code: u16);
    fn record_user_info(&self, user_id: &str, tenant_id: &str);
}

/// ログ処理のトレイト
pub trait LoggingProvider: Send + Sync {
    fn init(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;
    fn shutdown(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
    fn log_info(&self, message: &str);
    fn log_error(&self, message: &str);
    fn log_debug(&self, message: &str);
}