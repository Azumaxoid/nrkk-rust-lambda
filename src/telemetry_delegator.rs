// Telemetry Delegator -　0.20.0とそれ以降で破壊的変更が大きかった。
// 今後opentelemetryクレートがバージョンアップした時にこのファイルの修正だけで対応できるようにしておく。

use std::sync::{Arc, OnceLock};

// Re-export KeyValue for convenience (allows other modules to avoid direct dependency on nrkk-rust-telemetry)
pub use nrkk_rust_telemetry::KeyValue;

// グローバルマネージャー
static GLOBAL_RUST_TELEMETRY_MANAGER: OnceLock<Arc<nrkk_rust_telemetry::TelemetryManager>> = OnceLock::new();

/// nrkk-rust-telemetryのグローバルマネージャーを設定
pub fn set_global_rust_telemetry_manager(manager: Arc<nrkk_rust_telemetry::TelemetryManager>) -> Result<(), Arc<nrkk_rust_telemetry::TelemetryManager>> {
    GLOBAL_RUST_TELEMETRY_MANAGER.set(manager)
}

/// 統一されたテレメトリAPI
pub struct TelemetryDelegator {
}

impl TelemetryDelegator {
    /// 新しいdelegatorを作成
    pub fn new() -> Self {
        tracing::info!("🔄 Telemetry delegator initialized with nrkk-rust-telemetry");
        Self { }
    }

    /// テレメトリを非同期で初期化
    pub async fn init_telemetry_async(&self, service_name: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        tracing::info!("🚀 Initializing telemetry async (nrkk-rust-telemetry)");
        // nrkk-rust-telemetryを直接使用
        std::env::set_var("OTEL_SERVICE_NAME", service_name);
        
        let config = nrkk_rust_telemetry::TelemetryConfig::from_env()?;
        let manager = nrkk_rust_telemetry::TelemetryManager::new(config);
        manager.init().await?;
        
        // グローバルに保存
        let manager_arc = Arc::new(manager);
        if let Err(_) = GLOBAL_RUST_TELEMETRY_MANAGER.set(manager_arc) {
            tracing::warn!("⚠️ Global rust telemetry manager already set");
        }
        
        Ok(())
    }

    /// テレメトリをシャットダウン
    pub async fn shutdown_telemetry(&self) {
        tracing::info!("🔄 Shutting down telemetry");
        if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
            let _ = manager.shutdown().await;
        } else {
            tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized");
        }
    }

    /// HTTPリクエストメトリクスを記録
    pub fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64, error: Option<&dyn std::error::Error>) {
        if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
            manager.record_request_metrics(endpoint, method, status_code, duration_ms, error);
        } else {
            tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized");
        }
    }

    /// スパンにエラー情報を記録
    pub fn record_error_in_span(&self, error: &dyn std::error::Error) {
        if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
            manager.record_error_in_span(error);
        } else {
            tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized");
        }
    }

    /// ユーザー情報を記録
    pub fn record_user_info(&self, user_id: &str, tenant_id: &str) {
        if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
            manager.record_user_info(user_id, tenant_id);
        } else {
            tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized");
        }
    }

    /// カスタムメトリクスを記録
    pub fn record_custom_metric(&self, name: &str, value: f64) {
        if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
            manager.record_custom_metric(name, value, vec![]);
        } else {
            tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized");
        }
    }

    /// データベース操作の継続時間メトリクスを記録
    pub fn record_db_operation_duration(&self, duration_secs: f64, attributes: Vec<nrkk_rust_telemetry::KeyValue>) {
        if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
            manager.record_db_operation_duration(duration_secs, attributes);
        } else {
            tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized");
        }
    }

    /// データベース操作で返された行数メトリクスを記録
    pub fn record_db_response_returned_rows(&self, rows: u64, attributes: Vec<nrkk_rust_telemetry::KeyValue>) {
        if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
            manager.record_db_response_returned_rows(rows, attributes);
        } else {
            tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized");
        }
    }

    /// テレメトリを強制フラッシュ
    pub async fn force_flush(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        tracing::info!("🚀 Force flushing telemetry data");
        if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
            manager.force_flush().await.map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)
        } else {
            tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized");
            Ok(())
        }
    }

}

impl Default for TelemetryDelegator {
    fn default() -> Self {
        Self::new()
    }
}

// グローバルな便利関数
static GLOBAL_DELEGATOR: OnceLock<TelemetryDelegator> = OnceLock::new();

/// グローバルdelegatorを初期化
pub fn init_global_delegator() -> &'static TelemetryDelegator {
    GLOBAL_DELEGATOR.get_or_init(|| TelemetryDelegator::new())
}

/// グローバルdelegatorを取得
pub fn global_delegator() -> &'static TelemetryDelegator {
    GLOBAL_DELEGATOR.get().unwrap_or_else(|| {
        init_global_delegator()
    })
}

// 便利関数 - グローバルdelegatorを使用
pub async fn init_telemetry_async(service_name: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    global_delegator().init_telemetry_async(service_name).await
}

pub async fn shutdown_telemetry() {
    global_delegator().shutdown_telemetry().await;
}

pub fn record_request_metrics(endpoint: &str, method: &str, status_code: u16, duration_ms: f64, error: Option<&dyn std::error::Error>) {
    global_delegator().record_request_metrics(endpoint, method, status_code, duration_ms, error);
}

pub fn record_error_in_span(error: &dyn std::error::Error) {
    global_delegator().record_error_in_span(error);
}

pub fn record_user_info(user_id: &str, tenant_id: &str) {
    global_delegator().record_user_info(user_id, tenant_id);
}

pub fn record_custom_metric(name: &str, value: f64) {
    global_delegator().record_custom_metric(name, value);
}

/// データベース操作の継続時間メトリクスを記録（グローバル関数）
pub fn record_db_operation_duration(duration_secs: f64, attributes: Vec<nrkk_rust_telemetry::KeyValue>) {
    global_delegator().record_db_operation_duration(duration_secs, attributes);
}

/// データベース操作で返された行数メトリクスを記録（グローバル関数）
pub fn record_db_response_returned_rows(rows: u64, attributes: Vec<nrkk_rust_telemetry::KeyValue>) {
    global_delegator().record_db_response_returned_rows(rows, attributes);
}

/// テレメトリを強制フラッシュ（グローバル関数）
pub async fn force_flush() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    global_delegator().force_flush().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_delegator_creation() {
        let delegator = TelemetryDelegator::new();
        // 常にnrkk-rust-telemetryを使用
        assert!(true);
    }
}