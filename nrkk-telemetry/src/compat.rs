//! 後方互換性レイヤー
//! 
//! 既存のnrkk-telemetry APIを維持しながら、内部的に新しいnrkk-rust-telemetryを使用

use std::sync::{Arc, OnceLock};
use opentelemetry::KeyValue as OldKeyValue;
use nrkk_rust_telemetry::{
    TelemetryManager as NewTelemetryManager,
    TelemetryConfig as NewTelemetryConfig,
    KeyValue as NewKeyValue,
};

// 既存のAPIとの互換性のため、旧型定義を維持
use crate::manager::TelemetryConfig as OldTelemetryConfig;

/// グローバルテレメトリマネージャーのインスタンス
static GLOBAL_MANAGER: OnceLock<Arc<NewTelemetryManager>> = OnceLock::new();

/// 後方互換性のためのマネージャーラッパー
pub struct CompatTelemetryManager {
    inner: Arc<NewTelemetryManager>,
}

impl CompatTelemetryManager {
    /// 新しいマネージャーから互換性ラッパーを作成
    pub fn new(config: OldTelemetryConfig) -> Self {
        // 旧設定を新設定に変換
        let new_config = convert_config(config);
        let inner = Arc::new(NewTelemetryManager::new(new_config));
        
        Self { inner }
    }

    /// 自動検出を使用してマネージャーを作成
    pub fn new_auto(config: OldTelemetryConfig) -> Self {
        let new_config = convert_config(config);
        let inner = Arc::new(NewTelemetryManager::new(new_config));
        
        Self { inner }
    }

    /// 初期化（同期版 - 既存APIとの互換性のため）
    pub fn init(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        // Lambda環境では既存のランタイムを使用
        if std::env::var("AWS_LAMBDA_FUNCTION_NAME").is_ok() {
            tracing::info!("🚀 Lambda environment detected, using nrkk-rust-telemetry with Lambda endpoint fixes");
            // Lambda環境では現在のランタイムハンドルを使用
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                return handle.block_on(async {
                    self.inner.init().await.map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)
                });
            }
        }
        
        // 通常の環境では新しいランタイムを作成
        let rt = tokio::runtime::Runtime::new()?;
        rt.block_on(async {
            self.inner.init().await.map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)
        })
    }

    /// シャットダウン（非同期版）
    pub async fn shutdown(&self) {
        let _ = self.inner.shutdown().await;
    }

    /// 強制フラッシュ（非同期版）
    pub async fn force_flush(&self) {
        let _ = self.inner.force_flush().await;
    }

    // === メトリクス関連のメソッド（既存APIを維持） ===
    
    pub fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
        self.inner.record_request_metrics(endpoint, method, status_code, duration_ms);
    }

    pub fn record_custom_metric(&self, name: &str, value: f64, attributes: Vec<OldKeyValue>) {
        let new_attributes = convert_key_values(attributes);
        self.inner.record_custom_metric(name, value, new_attributes);
    }

    pub fn record_active_requests(&self, method: &str, increment: bool) {
        self.inner.record_active_requests(method, increment);
    }

    pub fn record_request_body_size(&self, method: &str, endpoint: &str, size_bytes: u64) {
        // 新しいAPIにはこのメソッドがないため、カスタムメトリクスとして記録
        let attributes = vec![
            NewKeyValue::new("method", method.to_string()),
            NewKeyValue::new("endpoint", endpoint.to_string()),
        ];
        self.inner.record_custom_metric("http_request_body_size_bytes", size_bytes as f64, attributes);
    }

    pub fn record_response_body_size(&self, method: &str, endpoint: &str, status_code: u16, size_bytes: u64) {
        // 新しいAPIにはこのメソッドがないため、カスタムメトリクスとして記録
        let attributes = vec![
            NewKeyValue::new("method", method.to_string()),
            NewKeyValue::new("endpoint", endpoint.to_string()),
            NewKeyValue::new("status_code", status_code.to_string()),
        ];
        self.inner.record_custom_metric("http_response_body_size_bytes", size_bytes as f64, attributes);
    }

    // === トレーシング関連のメソッド（既存APIを維持） ===
    
    /// 手動でspanを作成
    /// 
    /// # 引数
    /// - `name`: spanの名前
    /// - `attributes`: 初期属性（オプション）
    /// 
    /// # 戻り値
    /// 作成されたspanのガード。ガードがドロップされるとspanが終了する。
    pub fn create_span(&self, name: &str, attributes: Option<Vec<OldKeyValue>>) -> nrkk_rust_telemetry::providers::SpanGuard {
        let new_attributes = attributes.map(convert_key_values);
        self.inner.create_span(name, new_attributes)
    }
    
    /// 手動でspanを作成（非同期処理用）
    /// 
    /// # 引数
    /// - `name`: spanの名前
    /// - `attributes`: 初期属性（オプション）
    /// 
    /// # 戻り値
    /// 作成されたspanのガード。ガードがドロップされるとspanが終了する。
    pub fn create_async_span(&self, name: &str, attributes: Option<Vec<OldKeyValue>>) -> nrkk_rust_telemetry::providers::AsyncSpanGuard {
        let new_attributes = attributes.map(convert_key_values);
        self.inner.create_async_span(name, new_attributes)
    }
    
    /// 現在のspanを取得
    /// 
    /// # 戻り値
    /// 現在アクティブなspanへの参照。spanが存在しない場合はNone。
    pub fn current_span(&self) -> Option<tracing::Span> {
        self.inner.current_span()
    }
    
    pub fn record_error_in_span(&self, error: &dyn std::error::Error) {
        self.inner.record_error_in_span(error);
    }

    pub fn record_http_request(&self, method: &str, path: &str, status_code: u16) {
        self.inner.record_http_request(method, path, status_code);
    }

    pub fn record_user_info(&self, user_id: &str, tenant_id: &str) {
        self.inner.record_user_info(user_id, tenant_id);
    }

    // === ログ関連のメソッド（既存APIを維持） ===
    
    pub fn log_info(&self, message: &str) {
        self.inner.log_info(message);
    }

    pub fn log_error(&self, message: &str) {
        self.inner.log_error(message);
    }

    pub fn log_debug(&self, message: &str) {
        self.inner.log_debug(message);
    }

    // === 設定情報取得メソッド（既存APIを維持） ===
    
    pub fn service_name(&self) -> &str {
        &self.inner.config().service_name
    }

    pub fn service_version(&self) -> &str {
        &self.inner.config().service_version
    }

    pub fn otel_endpoint(&self) -> &str {
        &self.inner.config().otel_endpoint
    }

    pub fn environment(&self) -> &str {
        &self.inner.config().environment
    }
}

/// KeyValueを旧形式から新形式に変換
fn convert_key_values(old_attributes: Vec<OldKeyValue>) -> Vec<NewKeyValue> {
    old_attributes.into_iter().map(|kv| {
        // keyを文字列として変換
        let key_str = kv.key.as_str().to_string();
        
        // valueを基本的な型に変換（NewKeyValue::newが受け入れる型を使用）
        match kv.value {
            opentelemetry_api::Value::Bool(b) => NewKeyValue::new(key_str, b),
            opentelemetry_api::Value::I64(i) => NewKeyValue::new(key_str, i),
            opentelemetry_api::Value::F64(f) => NewKeyValue::new(key_str, f),
            opentelemetry_api::Value::String(s) => NewKeyValue::new(key_str, s.as_str().to_string()),
            opentelemetry_api::Value::Array(_) => {
                // 配列は文字列として変換（簡略化）
                NewKeyValue::new(key_str, "array".to_string())
            }
        }
    }).collect()
}
pub fn convert_config(old_config: OldTelemetryConfig) -> NewTelemetryConfig {
    NewTelemetryConfig {
        service_name: old_config.service_name,
        service_version: old_config.service_version,
        otel_endpoint: old_config.otel_endpoint,
        environment: old_config.environment,
        // 新しい設定項目にはデフォルト値を使用
        ..Default::default()
    }
}

/// グローバル初期化関数（既存APIとの互換性のため）
pub fn init_telemetry_compat(config: OldTelemetryConfig) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let manager = CompatTelemetryManager::new_auto(config);
    manager.init()?;
    
    // グローバルマネージャーに設定
    GLOBAL_MANAGER.set(manager.inner.clone())
        .map_err(|_| "Failed to set global telemetry manager")?;
    
    Ok(())
}

/// グローバルシャットダウン関数（既存APIとの互換性のため）
pub async fn shutdown_telemetry_compat() {
    if let Some(manager) = GLOBAL_MANAGER.get() {
        let _ = manager.shutdown().await;
    }
}

/// グローバルマネージャーを取得（既存APIとの互換性のため）
pub fn get_global_manager() -> Option<&'static Arc<NewTelemetryManager>> {
    GLOBAL_MANAGER.get()
}

/// 非推奨警告を表示するマクロ
#[macro_export]
macro_rules! deprecation_warning {
    ($old_api:expr, $new_api:expr) => {
        #[cfg(feature = "deprecation-warnings")]
        {
            eprintln!(
                "⚠️  DEPRECATION WARNING: {} is deprecated. Please use {} instead.",
                $old_api, $new_api
            );
        }
    };
}

// 既存の便利関数（非推奨警告付き）

/// リクエストメトリクスを記録（グローバル関数版）
#[deprecated(since = "0.2.0", note = "Use TelemetryManager::record_request_metrics instead")]
pub fn record_request_metrics(endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
    deprecation_warning!("record_request_metrics", "TelemetryManager::record_request_metrics");
    
    if let Some(manager) = get_global_manager() {
        manager.record_request_metrics(endpoint, method, status_code, duration_ms);
    }
}

/// エラーをspanに記録（グローバル関数版）
#[deprecated(since = "0.2.0", note = "Use TelemetryManager::record_error_in_span instead")]
pub fn record_error_in_span(error: &dyn std::error::Error) {
    deprecation_warning!("record_error_in_span", "TelemetryManager::record_error_in_span");
    
    if let Some(manager) = get_global_manager() {
        manager.record_error_in_span(error);
    }
}

/// HTTPリクエスト情報を記録（グローバル関数版）
#[deprecated(since = "0.2.0", note = "Use TelemetryManager::record_http_request instead")]
pub fn record_http_request(method: &str, path: &str, status_code: u16) {
    deprecation_warning!("record_http_request", "TelemetryManager::record_http_request");
    
    if let Some(manager) = get_global_manager() {
        manager.record_http_request(method, path, status_code);
    }
}

/// ユーザー情報を記録（グローバル関数版）
#[deprecated(since = "0.2.0", note = "Use TelemetryManager::record_user_info instead")]
pub fn record_user_info(user_id: &str, tenant_id: &str) {
    deprecation_warning!("record_user_info", "TelemetryManager::record_user_info");
    
    if let Some(manager) = get_global_manager() {
        manager.record_user_info(user_id, tenant_id);
    }
}

/// カスタムメトリクスを記録（グローバル関数版）
#[deprecated(since = "0.2.0", note = "Use TelemetryManager::record_custom_metric instead")]
pub fn record_custom_metric(name: &str, value: f64, attributes: Vec<OldKeyValue>) {
    deprecation_warning!("record_custom_metric", "TelemetryManager::record_custom_metric");
    
    if let Some(manager) = get_global_manager() {
        let new_attributes = convert_key_values(attributes);
        manager.record_custom_metric(name, value, new_attributes);
    }
}