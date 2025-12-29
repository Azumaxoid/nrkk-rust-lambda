use crate::telemetry::init::get_telemetry_manager;

/// メトリクスを記録するためのヘルパー関数
/// TelemetryManagerを使用
pub fn record_request_metrics(endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
    if let Some(manager) = get_telemetry_manager() {
        manager.record_request_metrics(endpoint, method, status_code, duration_ms);
    }
}