//! テレメトリマネージャー

use std::sync::Arc;
use opentelemetry::KeyValue;
use crate::config::TelemetryConfig;
use crate::error::TelemetryError;
use crate::factory::{TelemetryFactory, EnvironmentType};
use crate::providers::{SpanProvider, MetricsProvider, LoggingProvider};

/// テレメトリマネージャー
pub struct TelemetryManager {
    span_provider: Arc<dyn SpanProvider>,
    metrics_provider: Arc<dyn MetricsProvider>,
    logging_provider: Arc<dyn LoggingProvider>,
    config: TelemetryConfig,
}

impl TelemetryManager {
    /// 新しいマネージャーを作成
    pub fn new(config: TelemetryConfig) -> Self {
        let env = TelemetryFactory::detect_environment();
        
        let span_provider = TelemetryFactory::create_span_provider(env.clone(), &config);
        let metrics_provider = TelemetryFactory::create_metrics_provider(env.clone(), &config);
        let logging_provider = TelemetryFactory::create_logging_provider(env, &config);

        Self {
            span_provider,
            metrics_provider,
            logging_provider,
            config,
        }
    }

    /// 環境タイプを指定してマネージャーを作成
    pub fn new_with_environment(config: TelemetryConfig, env: EnvironmentType) -> Self {
        let span_provider = TelemetryFactory::create_span_provider(env.clone(), &config);
        let metrics_provider = TelemetryFactory::create_metrics_provider(env.clone(), &config);
        let logging_provider = TelemetryFactory::create_logging_provider(env, &config);

        Self {
            span_provider,
            metrics_provider,
            logging_provider,
            config,
        }
    }

    /// マネージャーを初期化
    pub async fn init(&self) -> Result<(), TelemetryError> {
        // 正しい順序で初期化
        self.span_provider.init().await?;
        self.metrics_provider.init().await?;
        self.logging_provider.init().await?;
        Ok(())
    }

    /// マネージャーをシャットダウン
    pub async fn shutdown(&self) -> Result<(), TelemetryError> {
        // 逆順でシャットダウン
        let _ = self.logging_provider.shutdown().await;
        let _ = self.metrics_provider.shutdown().await;
        let _ = self.span_provider.shutdown().await;
        Ok(())
    }

    /// 強制フラッシュ（Lambda環境用）
    pub async fn force_flush(&self) -> Result<(), TelemetryError> {
        self.metrics_provider.force_flush().await?;
        // TODO: span_providerとlogging_providerにもforce_flushを追加
        Ok(())
    }

    // Span関連メソッド
    
    /// 手動でspanを作成
    /// 
    /// # 引数
    /// - `name`: spanの名前
    /// - `attributes`: 初期属性（オプション）
    /// 
    /// # 戻り値
    /// 作成されたspanのガード。ガードがドロップされるとspanが終了する。
    /// 
    /// # 例
    /// ```rust
    /// let _span_guard = manager.create_span("my_operation", None);
    /// // 何らかの処理
    /// // span_guardがドロップされるとspanが自動的に終了
    /// ```
    pub fn create_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> crate::providers::SpanGuard {
        self.span_provider.create_span(name, attributes)
    }
    
    /// 手動でspanを作成（非同期処理用）
    /// 
    /// # 引数
    /// - `name`: spanの名前
    /// - `attributes`: 初期属性（オプション）
    /// 
    /// # 戻り値
    /// 作成されたspanのガード。ガードがドロップされるとspanが終了する。
    /// 
    /// # 例
    /// ```rust
    /// async fn my_async_function() {
    ///     let _span_guard = manager.create_async_span("async_operation", None);
    ///     // 非同期処理
    ///     some_async_work().await;
    ///     // span_guardがドロップされるとspanが自動的に終了
    /// }
    /// ```
    pub fn create_async_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> crate::providers::AsyncSpanGuard {
        self.span_provider.create_async_span(name, attributes)
    }
    
    /// 現在のspanを取得
    /// 
    /// # 戻り値
    /// 現在アクティブなspanへの参照。spanが存在しない場合はNone。
    pub fn current_span(&self) -> Option<tracing::Span> {
        self.span_provider.current_span()
    }
    
    /// spanにエラー情報を記録
    pub fn record_error_in_span(&self, error: &dyn std::error::Error) {
        self.span_provider.record_error_in_span(error);
    }

    /// HTTPリクエスト情報を記録
    pub fn record_http_request(&self, method: &str, path: &str, status_code: u16) {
        self.span_provider.record_http_request(method, path, status_code);
    }

    /// ユーザー・テナント情報を記録
    pub fn record_user_info(&self, user_id: &str, tenant_id: &str) {
        self.span_provider.record_user_info(user_id, tenant_id);
    }

    // メトリクス関連メソッド

    /// HTTPリクエストメトリクスを記録
    pub fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
        self.metrics_provider.record_request_metrics(endpoint, method, status_code, duration_ms);
    }

    /// カスタムメトリクスを記録
    pub fn record_custom_metric(&self, name: &str, value: f64, attributes: Vec<KeyValue>) {
        self.metrics_provider.record_custom_metric(name, value, attributes);
    }

    /// アクティブリクエスト数を記録
    pub fn record_active_requests(&self, method: &str, increment: bool) {
        self.metrics_provider.record_active_requests(method, increment);
    }

    /// リクエスト・レスポンスボディサイズを記録
    pub fn record_body_size(&self, endpoint: &str, method: &str, request_size: u64, response_size: u64) {
        self.metrics_provider.record_body_size(endpoint, method, request_size, response_size);
    }

    // ログ関連メソッド

    /// 情報ログを記録
    pub fn log_info(&self, message: &str) {
        self.logging_provider.log_info(message);
    }

    /// エラーログを記録
    pub fn log_error(&self, message: &str) {
        self.logging_provider.log_error(message);
    }

    /// デバッグログを記録
    pub fn log_debug(&self, message: &str) {
        self.logging_provider.log_debug(message);
    }

    /// 設定を取得
    pub fn config(&self) -> &TelemetryConfig {
        &self.config
    }
}