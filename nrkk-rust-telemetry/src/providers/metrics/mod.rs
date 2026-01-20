//! メトリクスプロバイダーの実装

use async_trait::async_trait;
use opentelemetry::KeyValue;
use crate::error::TelemetryError;

mod standard;
mod lambda;

pub use lambda::LambdaMetricsProvider;
pub use standard::StandardMetricsProvider;

/// メトリクスプロバイダートレイト
#[async_trait]
pub trait MetricsProvider: Send + Sync {
    /// プロバイダーを初期化
    async fn init(&self) -> Result<(), TelemetryError>;
    
    /// プロバイダーをシャットダウン
    async fn shutdown(&self) -> Result<(), TelemetryError>;
    
    /// 強制フラッシュ
    async fn force_flush(&self) -> Result<(), TelemetryError>;
    
    /// HTTPリクエストメトリクスを記録
    /// 
    /// # 引数
    /// * `endpoint` - エンドポイントパス
    /// * `method` - HTTPメソッド
    /// * `status_code` - HTTPステータスコード
    /// * `duration_ms` - リクエスト処理時間（ミリ秒）
    /// * `error` - エラー情報（オプショナル）。エラーの場合、error.type属性が追加される
    fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64, error: Option<&dyn std::error::Error>);
    
    /// カスタムメトリクスを記録
    fn record_custom_metric(&self, name: &str, value: f64, attributes: Vec<KeyValue>);
    
    /// アクティブリクエスト数を記録
    fn record_active_requests(&self, method: &str, increment: bool);
    
    /// リクエスト・レスポンスボディサイズを記録
    fn record_body_size(&self, endpoint: &str, method: &str, request_size: u64, response_size: u64);
    
    /// データベース操作の継続時間メトリクスを記録
    /// 
    /// OpenTelemetry Semantic Conventions v1.33.0に準拠した必須メトリクスです。
    /// 
    /// # 引数
    /// * `duration_secs` - データベース操作の継続時間（秒）
    /// * `attributes` - メトリクス属性
    fn record_db_operation_duration(&self, duration_secs: f64, attributes: Vec<KeyValue>);
    
    /// データベース操作で返された行数メトリクスを記録
    /// 
    /// OpenTelemetry Semantic Conventions v1.33.0に準拠した推奨メトリクスです。
    /// 
    /// # 引数
    /// * `rows` - 返された行数
    /// * `attributes` - メトリクス属性
    fn record_db_response_returned_rows(&self, rows: u64, attributes: Vec<KeyValue>);
}

/// メトリクス記録統計（標準・Lambdaで共有）
#[derive(Debug, Default)]
pub(crate) struct MetricsStats {
    pub(crate) request_metrics_count: u64,
    pub(crate) custom_metrics_count: u64,
    pub(crate) active_requests_count: u64,
    pub(crate) body_size_records_count: u64,
}

