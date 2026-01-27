//! テレメトリマネージャー

use std::sync::Arc;
use opentelemetry::KeyValue;
use crate::config::TelemetryConfig;
use crate::error::TelemetryError;
use crate::factory::TelemetryFactory;
use crate::providers::{SpanProvider, MetricsProvider};

/// テレメトリマネージャー
pub struct TelemetryManager {
    span_provider: Arc<dyn SpanProvider>,
    metrics_provider: Arc<dyn MetricsProvider>,
    config: TelemetryConfig,
}

impl TelemetryManager {
    /// 新しいマネージャーを作成
    pub fn new(config: TelemetryConfig) -> Self {
        let env = TelemetryFactory::detect_environment();
        
        let span_provider = TelemetryFactory::create_span_provider(env.clone(), &config);
        let metrics_provider = TelemetryFactory::create_metrics_provider(env, &config);

        Self {
            span_provider,
            metrics_provider,
            config,
        }
    }

    /// マネージャーを初期化
    pub async fn init(&self) -> Result<(), TelemetryError> {
        self.span_provider.init().await?;
        self.metrics_provider.init().await?;
        Ok(())
    }

    /// マネージャーをシャットダウン
    pub async fn shutdown(&self) -> Result<(), TelemetryError> {
        // 逆順でシャットダウン
        let _ = self.metrics_provider.shutdown().await;
        let _ = self.span_provider.shutdown().await;
        Ok(())
    }

    /// 強制フラッシュ（Lambda環境用）
    pub async fn force_flush(&self) -> Result<(), TelemetryError> {
        tracing::info!("🚀 TelemetryManager: Starting force flush of all providers");
        
        // メトリクスプロバイダーをフラッシュ
        tracing::info!("📊 TelemetryManager: Flushing metrics provider...");
        if let Err(e) = self.metrics_provider.force_flush().await {
            tracing::error!("❌ TelemetryManager: Metrics flush failed: {}", e);
            return Err(e);
        }
        tracing::info!("✅ TelemetryManager: Metrics provider flushed successfully");
        Ok(())
    }

    /// spanにエラー情報を記録
    pub fn record_error_in_span(&self, error: &dyn std::error::Error) {
        self.span_provider.record_error_in_span(error);
    }

    /// ユーザー・テナント情報を記録
    pub fn record_user_info(&self, user_id: &str, tenant_id: &str) {
        self.span_provider.record_user_info(user_id, tenant_id);
    }

    // メトリクス関連メソッド

    /// HTTPリクエストメトリクスを記録
    pub fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64, error: Option<&dyn std::error::Error>) {
        self.metrics_provider.record_request_metrics(endpoint, method, status_code, duration_ms, error);
    }

    /// カスタムメトリクスを記録
    pub fn record_custom_metric(&self, name: &str, value: f64, attributes: Vec<KeyValue>) {
        self.metrics_provider.record_custom_metric(name, value, attributes);
    }

    /// データベース操作の継続時間メトリクスを記録
    /// 
    /// OpenTelemetry Semantic Conventions v1.33.0に準拠した必須メトリクスです。
    /// 
    /// # 引数
    /// * `duration_secs` - データベース操作の継続時間（秒）
    /// * `attributes` - メトリクス属性
    pub fn record_db_operation_duration(&self, duration_secs: f64, attributes: Vec<KeyValue>) {
        self.metrics_provider.record_db_operation_duration(duration_secs, attributes);
    }

    /// データベース操作で返された行数メトリクスを記録
    /// 
    /// OpenTelemetry Semantic Conventions v1.33.0に準拠した推奨メトリクスです。
    /// 
    /// # 引数
    /// * `rows` - 返された行数
    /// * `attributes` - メトリクス属性
    pub fn record_db_response_returned_rows(&self, rows: u64, attributes: Vec<KeyValue>) {
        self.metrics_provider.record_db_response_returned_rows(rows, attributes);
    }

    /// 設定を取得
    pub fn config(&self) -> &TelemetryConfig {
        &self.config
    }
}