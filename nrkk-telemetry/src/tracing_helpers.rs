use opentelemetry::KeyValue;
use crate::init::get_compat_manager;

/// 手動でspanを作成するヘルパー関数
/// 後方互換性レイヤーを使用
pub fn create_span(name: &str, attributes: Option<Vec<KeyValue>>) -> Option<nrkk_rust_telemetry::providers::SpanGuard> {
    if let Some(manager) = get_compat_manager() {
        Some(manager.create_span(name, attributes))
    } else {
        None
    }
}

/// 手動でspanを作成するヘルパー関数（非同期処理用）
/// 後方互換性レイヤーを使用
pub fn create_async_span(name: &str, attributes: Option<Vec<KeyValue>>) -> Option<nrkk_rust_telemetry::providers::AsyncSpanGuard> {
    if let Some(manager) = get_compat_manager() {
        Some(manager.create_async_span(name, attributes))
    } else {
        None
    }
}

/// 現在のspanを取得するヘルパー関数
/// 後方互換性レイヤーを使用
pub fn current_span() -> Option<tracing::Span> {
    if let Some(manager) = get_compat_manager() {
        manager.current_span()
    } else {
        None
    }
}

/// カスタムメトリクスを記録するためのヘルパー関数
/// 後方互換性レイヤーを使用
pub fn record_custom_metric(name: &str, value: f64, attributes: Vec<KeyValue>) {
    if let Some(manager) = get_compat_manager() {
        manager.record_custom_metric(name, value, attributes);
    }
}

/// エラーをスパンに記録するヘルパー関数
/// 後方互換性レイヤーを使用
pub fn record_error_in_span(error: &dyn std::error::Error) {
    if let Some(manager) = get_compat_manager() {
        manager.record_error_in_span(error);
    }
}

/// HTTPリクエスト情報をスパンに記録するヘルパー関数
/// 後方互換性レイヤーを使用
pub fn record_http_request(method: &str, path: &str, status_code: u16) {
    if let Some(manager) = get_compat_manager() {
        manager.record_http_request(method, path, status_code);
    }
}

/// ユーザー情報をスパンに記録するヘルパー関数
/// 後方互換性レイヤーを使用
pub fn record_user_info(user_id: &str, tenant_id: &str) {
    if let Some(manager) = get_compat_manager() {
        manager.record_user_info(user_id, tenant_id);
    }
}