use crate::init::get_compat_manager;

/// メトリクスを記録するためのヘルパー関数
/// 後方互換性レイヤーを使用
pub fn record_request_metrics(endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
    if let Some(manager) = get_compat_manager() {
        manager.record_request_metrics(endpoint, method, status_code, duration_ms);
    }
}