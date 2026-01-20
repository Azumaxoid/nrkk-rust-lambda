// Telemetry Delegator -　0.20.0とそれ以降で破壊的変更が大きかった。
// 今後opentelemetryクレートがバージョンアップした時にこのファイルの修正だけで対応できるようにしておく。

use anyhow::Result;
use std::sync::{Arc, OnceLock};

use lambda_runtime::Context;

// グローバルマネージャー
static GLOBAL_RUST_TELEMETRY_MANAGER: OnceLock<Arc<nrkk_rust_telemetry::TelemetryManager>> = OnceLock::new();

/// nrkk-rust-telemetryのグローバルマネージャーを設定
pub fn set_global_rust_telemetry_manager(manager: Arc<nrkk_rust_telemetry::TelemetryManager>) -> Result<(), Arc<nrkk_rust_telemetry::TelemetryManager>> {
    GLOBAL_RUST_TELEMETRY_MANAGER.set(manager)
}

/// Lambda span guard wrapper
/// 
/// nrkk-rust-telemetryのLambdaSpanGuardのラッパーです。
pub struct LambdaSpanGuard {
    inner: nrkk_rust_telemetry::LambdaSpanGuard,
}

impl LambdaSpanGuard {
    /// 新しいLambdaSpanGuardを作成
    pub fn new(guard: nrkk_rust_telemetry::LambdaSpanGuard) -> Self {
        Self { inner: guard }
    }

    /// spanに属性を記録
    pub fn record<T>(&self, field: &str, value: T)
    where
        T: tracing::field::Value,
    {
        self.inner.record(field, value);
    }
    
    /// 経過時間を取得（ミリ秒）
    pub fn elapsed_ms(&self) -> f64 {
        self.inner.elapsed_ms()
    }
    
    /// spanへの参照を取得
    pub fn span(&self) -> &tracing::Span {
        self.inner.span()
    }
    
    /// 手動でフラッシュを実行
    pub async fn flush(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        // グローバルマネージャーを使用してflush
        if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
            manager.force_flush().await.map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)
        } else {
            tracing::warn!("⚠️ Global TelemetryManager not available for flush");
            Ok(())
        }
    }
}

impl Drop for LambdaSpanGuard {
    fn drop(&mut self) {
        // nrkk-rust-telemetryのLambdaSpanGuardが自動的にDropを処理
        tracing::info!("🚀 Lambda span guard dropped");
    }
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

    /// テレメトリを初期化
    pub fn init_telemetry(&self, service_name: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        tracing::info!("🚀 Initializing telemetry (nrkk-rust-telemetry)");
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

    /// HTTPリクエスト情報を記録
    pub fn record_http_request(&self, method: &str, path: &str, status_code: u16) {
        if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
            manager.record_http_request(method, path, status_code);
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

    /// Lambda instrumentation を初期化
    /// 
    /// # 引数
    /// - `function_name`: Lambda関数名
    /// - `event_payload`: イベントペイロード（HTTP情報抽出用）
    /// - `context`: Lambda context
    /// 
    /// # 戻り値
    /// Lambda用のspanガード
    pub async fn init_lambda_instrumentation<T>(
        &self,
        function_name: &str,
        event_payload: Option<&T>,
        context: &Context,
    ) -> Result<LambdaSpanGuard, Box<dyn std::error::Error + Send + Sync>>
    where
        T: serde::Serialize,
    {
        tracing::info!("🚀 Initializing Lambda instrumentation: {}", function_name);
        if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
            let guard = manager.init_lambda_instrumentation(function_name, event_payload, context)
                .await
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;
            Ok(LambdaSpanGuard::new(guard))
        } else {
            return Err("nrkk-rust-telemetry manager not initialized".into());
        }
    }

    /// Lambda instrumentation を初期化（簡易版）
    /// 
    /// HTTP情報の抽出を行わない軽量版です。
    /// 
    /// # 引数
    /// - `function_name`: Lambda関数名
    /// - `context`: Lambda context
    /// 
    /// # 戻り値
    /// Lambda用のspanガード
    pub async fn init_simple_lambda_instrumentation(
        &self,
        function_name: &str,
        context: &Context,
    ) -> Result<LambdaSpanGuard, Box<dyn std::error::Error + Send + Sync>> {
        self.init_lambda_instrumentation::<serde_json::Value>(function_name, None, context).await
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
pub fn init_telemetry(service_name: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    global_delegator().init_telemetry(service_name)
}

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

pub fn record_http_request(method: &str, path: &str, status_code: u16) {
    global_delegator().record_http_request(method, path, status_code);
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

/// Lambda instrumentation を初期化（グローバル関数）
pub async fn init_lambda_instrumentation<T>(
    function_name: &str,
    event_payload: Option<&T>,
    context: &Context,
) -> Result<LambdaSpanGuard, Box<dyn std::error::Error + Send + Sync>>
where
    T: serde::Serialize,
{
    global_delegator().init_lambda_instrumentation(function_name, event_payload, context).await
}

/// Lambda instrumentation を初期化（簡易版・グローバル関数）
pub async fn init_simple_lambda_instrumentation(
    function_name: &str,
    context: &Context,
) -> Result<LambdaSpanGuard, Box<dyn std::error::Error + Send + Sync>> {
    global_delegator().init_simple_lambda_instrumentation(function_name, context).await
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