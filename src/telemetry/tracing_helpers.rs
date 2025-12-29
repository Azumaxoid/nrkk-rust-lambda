use opentelemetry::KeyValue;
use crate::telemetry::init::get_telemetry_manager;

/// カスタムメトリクスを記録するためのヘルパー関数
/// TelemetryManagerを使用
pub fn record_custom_metric(name: &str, value: f64, attributes: Vec<KeyValue>) {
    if let Some(manager) = get_telemetry_manager() {
        manager.record_custom_metric(name, value, attributes);
    }
}

/// エラーをスパンに記録するヘルパー関数
/// TelemetryManagerを使用
pub fn record_error_in_span(error: &dyn std::error::Error) {
    if let Some(manager) = get_telemetry_manager() {
        manager.record_error_in_span(error);
    }
}

/// HTTPリクエスト情報をスパンに記録するヘルパー関数
/// TelemetryManagerを使用
pub fn record_http_request(method: &str, path: &str, status_code: u16) {
    if let Some(manager) = get_telemetry_manager() {
        manager.record_http_request(method, path, status_code);
    }
}

/// ユーザー情報をスパンに記録するヘルパー関数
/// TelemetryManagerを使用
pub fn record_user_info(user_id: &str, tenant_id: &str) {
    if let Some(manager) = get_telemetry_manager() {
        manager.record_user_info(user_id, tenant_id);
    }
}