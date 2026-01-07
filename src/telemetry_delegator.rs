// Telemetry Delegator - nrkk-telemetryとnrkk-rust-telemetryの切り替えを1ファイルで管理

use anyhow::Result;
use std::env;
use std::sync::{Arc, OnceLock};

// Development用のグローバルマネージャー
static GLOBAL_RUST_TELEMETRY_MANAGER: OnceLock<Arc<nrkk_rust_telemetry::TelemetryManager>> = OnceLock::new();

/// テレメトリバックエンドの選択
#[derive(Debug, Clone, PartialEq)]
pub enum TelemetryBackend {
    /// 安定版 - OpenTelemetry 0.20
    Stable,
    /// 開発版 - OpenTelemetry 0.21
    Development,
}

impl TelemetryBackend {
    /// 環境変数から自動判定
    pub fn from_env() -> Self {
        match env::var("NRKK_TELEMETRY_BACKEND").as_deref() {
            Ok("stable") | Ok("nrkk-telemetry") => Self::Stable,
            Ok("development") | Ok("dev") | Ok("nrkk-rust-telemetry") => Self::Development,
            _ => {
                // デフォルトは安定版
                Self::Stable
            }
        }
    }
}

/// 統一されたテレメトリAPI
pub struct TelemetryDelegator {
    backend: TelemetryBackend,
}

impl TelemetryDelegator {
    /// 新しいdelegatorを作成
    pub fn new() -> Self {
        let backend = TelemetryBackend::from_env();
        tracing::info!("🔄 Telemetry delegator initialized with backend: {:?}", backend);
        Self { backend }
    }

    /// 指定されたバックエンドでdelegatorを作成
    pub fn with_backend(backend: TelemetryBackend) -> Self {
        tracing::info!("🔄 Telemetry delegator initialized with backend: {:?}", backend);
        Self { backend }
    }

    /// テレメトリを初期化
    pub fn init_telemetry(&self, service_name: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        match self.backend {
            TelemetryBackend::Stable => {
                tracing::info!("🚀 Initializing stable telemetry (nrkk-telemetry)");
                // nrkk-telemetryは環境変数OTEL_SERVICE_NAMEを使用するので設定
                std::env::set_var("OTEL_SERVICE_NAME", service_name);
                nrkk_telemetry::init_telemetry()
            }
            TelemetryBackend::Development => {
                tracing::info!("🚀 Initializing development telemetry (nrkk-rust-telemetry)");
                // nrkk-rust-telemetryを直接使用
                std::env::set_var("OTEL_SERVICE_NAME", service_name);
                
                // 同期的に初期化（既存のランタイムハンドルを使用）
                let handle = tokio::runtime::Handle::try_current()
                    .map_err(|_| "No tokio runtime found for nrkk-rust-telemetry initialization")?;
                
                handle.block_on(async {
                    let config = nrkk_rust_telemetry::TelemetryConfig::from_env()?;
                    let manager = nrkk_rust_telemetry::TelemetryManager::new(config);
                    manager.init().await?;
                    
                    // グローバルに保存
                    let manager_arc = Arc::new(manager);
                    if let Err(_) = GLOBAL_RUST_TELEMETRY_MANAGER.set(manager_arc) {
                        tracing::warn!("⚠️ Global rust telemetry manager already set");
                    }
                    
                    Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
                })
            }
        }
    }

    /// テレメトリをシャットダウン
    pub async fn shutdown_telemetry(&self) {
        match self.backend {
            TelemetryBackend::Stable => {
                tracing::info!("🔄 Shutting down stable telemetry");
                nrkk_telemetry::shutdown_telemetry().await;
            }
            TelemetryBackend::Development => {
                tracing::info!("🔄 Shutting down development telemetry");
                if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
                    manager.shutdown().await;
                } else {
                    tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized, falling back to nrkk-telemetry");
                    nrkk_telemetry::shutdown_telemetry().await;
                }
            }
        }
    }

    /// HTTPリクエストメトリクスを記録
    pub fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
        match self.backend {
            TelemetryBackend::Stable => {
                nrkk_telemetry::record_request_metrics(endpoint, method, status_code, duration_ms);
            }
            TelemetryBackend::Development => {
                // nrkk-rust-telemetryを直接使用
                if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
                    manager.record_request_metrics(endpoint, method, status_code, duration_ms);
                } else {
                    tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized, falling back to nrkk-telemetry");
                    nrkk_telemetry::record_request_metrics(endpoint, method, status_code, duration_ms);
                }
            }
        }
    }

    /// スパンにエラー情報を記録
    pub fn record_error_in_span(&self, error: &dyn std::error::Error) {
        match self.backend {
            TelemetryBackend::Stable => {
                nrkk_telemetry::record_error_in_span(error);
            }
            TelemetryBackend::Development => {
                // nrkk-rust-telemetryを直接使用
                if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
                    manager.record_error_in_span(error);
                } else {
                    tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized, falling back to nrkk-telemetry");
                    nrkk_telemetry::record_error_in_span(error);
                }
            }
        }
    }

    /// HTTPリクエスト情報を記録
    pub fn record_http_request(&self, method: &str, path: &str, status_code: u16) {
        match self.backend {
            TelemetryBackend::Stable => {
                nrkk_telemetry::record_http_request(method, path, status_code);
            }
            TelemetryBackend::Development => {
                // nrkk-rust-telemetryを直接使用
                if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
                    manager.record_http_request(method, path, status_code);
                } else {
                    tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized, falling back to nrkk-telemetry");
                    nrkk_telemetry::record_http_request(method, path, status_code);
                }
            }
        }
    }

    /// ユーザー情報を記録
    pub fn record_user_info(&self, user_id: &str, tenant_id: &str) {
        match self.backend {
            TelemetryBackend::Stable => {
                nrkk_telemetry::record_user_info(user_id, tenant_id);
            }
            TelemetryBackend::Development => {
                // nrkk-rust-telemetryを直接使用
                if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
                    manager.record_user_info(user_id, tenant_id);
                } else {
                    tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized, falling back to nrkk-telemetry");
                    nrkk_telemetry::record_user_info(user_id, tenant_id);
                }
            }
        }
    }

    /// カスタムメトリクスを記録
    pub fn record_custom_metric(&self, name: &str, value: f64) {
        match self.backend {
            TelemetryBackend::Stable => {
                // nrkk-telemetryでは属性なしで記録
                nrkk_telemetry::record_custom_metric(name, value, vec![]);
            }
            TelemetryBackend::Development => {
                // nrkk-rust-telemetryを直接使用
                if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
                    manager.record_custom_metric(name, value, vec![]);
                } else {
                    tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized, falling back to nrkk-telemetry");
                    nrkk_telemetry::record_custom_metric(name, value, vec![]);
                }
            }
        }
    }

    /// 現在のバックエンドを取得
    pub fn backend(&self) -> &TelemetryBackend {
        &self.backend
    }

    /// バックエンドが安定版かどうか
    pub fn is_stable(&self) -> bool {
        self.backend == TelemetryBackend::Stable
    }

    /// バックエンドが開発版かどうか
    pub fn is_development(&self) -> bool {
        self.backend == TelemetryBackend::Development
    }
}

impl Default for TelemetryDelegator {
    fn default() -> Self {
        Self::new()
    }
}

// グローバルな便利関数
static mut GLOBAL_DELEGATOR: Option<TelemetryDelegator> = None;
static INIT: std::sync::Once = std::sync::Once::new();

/// グローバルdelegatorを初期化
pub fn init_global_delegator() -> &'static TelemetryDelegator {
    unsafe {
        INIT.call_once(|| {
            GLOBAL_DELEGATOR = Some(TelemetryDelegator::new());
        });
        GLOBAL_DELEGATOR.as_ref().unwrap()
    }
}

/// グローバルdelegatorを取得
pub fn global_delegator() -> &'static TelemetryDelegator {
    unsafe {
        GLOBAL_DELEGATOR.as_ref().unwrap_or_else(|| {
            init_global_delegator()
        })
    }
}

// 便利関数 - グローバルdelegatorを使用
pub fn init_telemetry(service_name: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    global_delegator().init_telemetry(service_name)
}

pub async fn shutdown_telemetry() {
    global_delegator().shutdown_telemetry().await;
}

pub fn record_request_metrics(endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
    global_delegator().record_request_metrics(endpoint, method, status_code, duration_ms);
}

pub fn record_error_in_span(error: &dyn std::error::Error) {
    global_delegator().record_error_in_span(error);
}

pub fn record_http_request(method: &str, path: &str, status_code: u16) {
    global_delegator().record_http_request(method, path, status_code);
}

pub fn record_user_info(user_id: &str, tenant_id: &str) {
    global_delegator().record_user_info(user_id, tenant_id);
}

pub fn record_custom_metric(name: &str, value: f64) {
    global_delegator().record_custom_metric(name, value);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_backend_from_env() {
        // デフォルトは安定版
        std::env::remove_var("NRKK_TELEMETRY_BACKEND");
        assert_eq!(TelemetryBackend::from_env(), TelemetryBackend::Stable);

        // 安定版の指定
        std::env::set_var("NRKK_TELEMETRY_BACKEND", "stable");
        assert_eq!(TelemetryBackend::from_env(), TelemetryBackend::Stable);

        std::env::set_var("NRKK_TELEMETRY_BACKEND", "nrkk-telemetry");
        assert_eq!(TelemetryBackend::from_env(), TelemetryBackend::Stable);

        // 開発版の指定
        std::env::set_var("NRKK_TELEMETRY_BACKEND", "development");
        assert_eq!(TelemetryBackend::from_env(), TelemetryBackend::Development);

        std::env::set_var("NRKK_TELEMETRY_BACKEND", "dev");
        assert_eq!(TelemetryBackend::from_env(), TelemetryBackend::Development);

        std::env::set_var("NRKK_TELEMETRY_BACKEND", "nrkk-rust-telemetry");
        assert_eq!(TelemetryBackend::from_env(), TelemetryBackend::Development);
    }

    #[test]
    fn test_delegator_creation() {
        let delegator = TelemetryDelegator::new();
        assert!(matches!(delegator.backend(), TelemetryBackend::Stable | TelemetryBackend::Development));

        let stable_delegator = TelemetryDelegator::with_backend(TelemetryBackend::Stable);
        assert!(stable_delegator.is_stable());
        assert!(!stable_delegator.is_development());

        let dev_delegator = TelemetryDelegator::with_backend(TelemetryBackend::Development);
        assert!(!dev_delegator.is_stable());
        assert!(dev_delegator.is_development());
    }
}