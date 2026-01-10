// Telemetry Delegator - nrkk-telemetryとnrkk-rust-telemetryの切り替えを1ファイルで管理

use anyhow::Result;
use std::env;
use std::sync::{Arc, OnceLock};

use lambda_runtime::Context;

// Development用のグローバルマネージャー
static GLOBAL_RUST_TELEMETRY_MANAGER: OnceLock<Arc<nrkk_rust_telemetry::TelemetryManager>> = OnceLock::new();

/// nrkk-rust-telemetryのグローバルマネージャーを設定
pub fn set_global_rust_telemetry_manager(manager: Arc<nrkk_rust_telemetry::TelemetryManager>) -> Result<(), Arc<nrkk_rust_telemetry::TelemetryManager>> {
    GLOBAL_RUST_TELEMETRY_MANAGER.set(manager)
}

/// Lambda span guard wrapper
/// 
/// バックエンドに関係なく統一されたLambda span APIを提供します。
pub enum LambdaSpanGuard {
    /// 安定版バックエンド用（nrkk-telemetry）
    Stable {
        start_time: std::time::Instant,
    },
    /// 開発版バックエンド用（nrkk-rust-telemetry）
    Development(nrkk_rust_telemetry::LambdaSpanGuard),
}

impl LambdaSpanGuard {
    /// 安定版用のLambdaSpanGuardを作成
    pub fn new_stable() -> Self {
        Self::Stable {
            start_time: std::time::Instant::now(),
        }
    }

    /// 開発版用のLambdaSpanGuardを作成
    pub fn new_development(guard: nrkk_rust_telemetry::LambdaSpanGuard) -> Self {
        Self::Development(guard)
    }

    /// spanに属性を記録
    pub fn record<T>(&self, field: &str, value: T)
    where
        T: tracing::field::Value,
    {
        match self {
            LambdaSpanGuard::Stable { .. } => {
                // nrkk-telemetryでは現在のspanに記録
                let span = tracing::Span::current();
                span.record(field, value);
            }
            LambdaSpanGuard::Development(guard) => {
                guard.record(field, value);
            }
        }
    }
    
    /// 経過時間を取得（ミリ秒）
    pub fn elapsed_ms(&self) -> f64 {
        match self {
            LambdaSpanGuard::Stable { start_time } => {
                start_time.elapsed().as_millis() as f64
            }
            LambdaSpanGuard::Development(guard) => {
                guard.elapsed_ms()
            }
        }
    }
    
    /// spanへの参照を取得
    pub fn span(&self) -> Option<&tracing::Span> {
        match self {
            LambdaSpanGuard::Stable { .. } => {
                // nrkk-telemetryでは現在のspanを返すことはできない
                None
            }
            LambdaSpanGuard::Development(guard) => {
                Some(guard.span())
            }
        }
    }
    
    /// 手動でフラッシュを実行
    pub async fn flush(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        match self {
            LambdaSpanGuard::Stable { .. } => {
                // nrkk-telemetryのフラッシュを実行
                nrkk_telemetry::shutdown_telemetry().await;
                Ok(())
            }
            LambdaSpanGuard::Development(_guard) => {
                // nrkk-rust-telemetryのフラッシュは外部で管理
                // グローバルマネージャーを使用
                if let Some(manager) = crate::manual_instrumentation::get_global_telemetry_manager() {
                    manager.force_flush().await.map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)
                } else {
                    tracing::warn!("⚠️ Global TelemetryManager not available for flush");
                    Ok(())
                }
            }
        }
    }
}

impl Drop for LambdaSpanGuard {
    fn drop(&mut self) {
        match self {
            LambdaSpanGuard::Stable { start_time } => {
                let duration_ms = start_time.elapsed().as_millis() as f64;
                let span = tracing::Span::current();
                span.record("duration_ms", duration_ms);
                tracing::info!("🚀 Lambda span guard (stable) dropped after {:.2}ms", duration_ms);
            }
            LambdaSpanGuard::Development(_) => {
                // nrkk-rust-telemetryのLambdaSpanGuardが自動的にDropを処理
                tracing::info!("🚀 Lambda span guard (development) dropped");
            }
        }
    }
}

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
                    let _ = manager.shutdown().await;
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
        match self.backend {
            TelemetryBackend::Stable => {
                tracing::info!("🚀 Initializing Lambda instrumentation with stable backend: {}", function_name);
                
                // nrkk-telemetryでは手動でspanを作成
                // 基本的なLambda情報を記録
                let span = tracing::Span::current();
                span.record("aws.requestId", &context.request_id);
                span.record("aws.functionName", &std::env::var("AWS_LAMBDA_FUNCTION_NAME").unwrap_or_else(|_| "unknown".to_string()));
                span.record("aws.functionVersion", &std::env::var("AWS_LAMBDA_FUNCTION_VERSION").unwrap_or_else(|_| "unknown".to_string()));
                span.record("aws.invokedFunctionArn", &context.invoked_function_arn);
                span.record("aws.remainingTimeInMillis", context.deadline);
                span.record("faas.execution", &context.request_id);
                span.record("faas.id", &context.invoked_function_arn);
                
                // HTTP情報を抽出（API Gatewayイベントの場合）
                if let Some(payload) = event_payload {
                    if let Ok(payload_json) = serde_json::to_value(payload) {
                        // HTTP method
                        if let Some(method) = payload_json.get("httpMethod").and_then(|v| v.as_str()) {
                            span.record("http.method", method);
                            span.record("http.request.method", method);
                            
                            // HTTP route/path
                            if let Some(path) = payload_json.get("path").and_then(|v| v.as_str()) {
                                span.record("http.route", path);
                                span.record("http.target", path);
                                
                                // transaction.nameを生成
                                let transaction_name = format!("WebTransaction/server/{} {}", method, path);
                                span.record("transaction.name", &transaction_name);
                            }
                        }
                        
                        // HTTP scheme (通常はhttps)
                        span.record("http.scheme", "https");
                        
                        // Host header
                        if let Some(headers) = payload_json.get("headers").and_then(|v| v.as_object()) {
                            if let Some(host) = headers.get("Host").and_then(|v| v.as_str()) {
                                span.record("http.host", host);
                                span.record("http.request.header.host", host);
                            }
                        }
                        
                        // Client IP from request context
                        if let Some(request_context) = payload_json.get("requestContext").and_then(|v| v.as_object()) {
                            if let Some(identity) = request_context.get("identity").and_then(|v| v.as_object()) {
                                if let Some(source_ip) = identity.get("sourceIp").and_then(|v| v.as_str()) {
                                    span.record("http.client_ip", source_ip);
                                }
                            }
                        }
                    }
                }
                
                Ok(LambdaSpanGuard::new_stable())
            }
            TelemetryBackend::Development => {
                tracing::info!("🚀 Initializing Lambda instrumentation with development backend: {}", function_name);
                if let Some(manager) = GLOBAL_RUST_TELEMETRY_MANAGER.get() {
                    let guard = manager.init_lambda_instrumentation(function_name, event_payload, context)
                        .await
                        .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;
                    Ok(LambdaSpanGuard::new_development(guard))
                } else {
                    tracing::warn!("⚠️ nrkk-rust-telemetry manager not initialized, using stable fallback");
                    Ok(LambdaSpanGuard::new_stable())
                }
            }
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