use std::sync::Arc;
use crate::traits::{MetricsProvider, TracingProvider, LoggingProvider};
use crate::providers::{
    OtelMetricsProvider, OtelTracingProvider, OtelLoggingProvider, 
    LambdaOtelTracingProvider, LambdaOtelMetricsProvider
};
use crate::manager::TelemetryConfig;

/// Telemetry provider types
#[derive(Debug, Clone)]
pub enum TelemetryType {
    OpenTelemetry,
    LambdaOpenTelemetry,  // Lambda専用プロバイダー
    // 将来的に他の実装を追加可能
    // Jaeger,
    // Prometheus,
    // Console,
}

/// Telemetry factory
pub struct TelemetryFactory;

impl TelemetryFactory {
    /// 環境を自動検出してTelemetryTypeを決定
    pub fn detect_environment() -> TelemetryType {
        // NRKK_LAMBDA_MODE環境変数でLambda環境を明示的に指定
        if std::env::var("NRKK_LAMBDA_MODE").is_ok() {
            TelemetryType::LambdaOpenTelemetry
        } else if std::env::var("AWS_LAMBDA_FUNCTION_NAME").is_ok() {
            // フォールバック: AWS標準の環境変数もチェック
            TelemetryType::LambdaOpenTelemetry
        } else {
            TelemetryType::OpenTelemetry
        }
    }

    /// Create metrics provider
    pub fn create_metrics_provider(
        telemetry_type: TelemetryType,
        service_name: String,
        config: TelemetryConfig,
    ) -> Arc<dyn MetricsProvider> {
        match telemetry_type {
            TelemetryType::OpenTelemetry => {
                Arc::new(OtelMetricsProvider::new(service_name, config))
            }
            TelemetryType::LambdaOpenTelemetry => {
                Arc::new(LambdaOtelMetricsProvider::new(service_name, config))
            }
        }
    }

    /// Create tracing provider
    pub fn create_tracing_provider(
        telemetry_type: TelemetryType,
        config: TelemetryConfig,
    ) -> Arc<dyn TracingProvider> {
        match telemetry_type {
            TelemetryType::OpenTelemetry => {
                Arc::new(OtelTracingProvider::new(config))
            }
            TelemetryType::LambdaOpenTelemetry => {
                Arc::new(LambdaOtelTracingProvider::new(config))
            }
        }
    }

    /// Create logging provider
    pub fn create_logging_provider(
        telemetry_type: TelemetryType,
        config: TelemetryConfig,
    ) -> Arc<dyn LoggingProvider> {
        match telemetry_type {
            TelemetryType::OpenTelemetry | TelemetryType::LambdaOpenTelemetry => {
                Arc::new(OtelLoggingProvider::new(config))
            }
        }
    }

    /// 自動検出を使用してプロバイダーを作成（便利メソッド）
    pub fn create_auto_tracing_provider(config: TelemetryConfig) -> Arc<dyn TracingProvider> {
        let telemetry_type = Self::detect_environment();
        Self::create_tracing_provider(telemetry_type, config)
    }

    /// 自動検出を使用してメトリクスプロバイダーを作成（便利メソッド）
    pub fn create_auto_metrics_provider(
        service_name: String,
        config: TelemetryConfig,
    ) -> Arc<dyn MetricsProvider> {
        let telemetry_type = Self::detect_environment();
        Self::create_metrics_provider(telemetry_type, service_name, config)
    }

    /// 自動検出を使用してロギングプロバイダーを作成（便利メソッド）
    pub fn create_auto_logging_provider(config: TelemetryConfig) -> Arc<dyn LoggingProvider> {
        let telemetry_type = Self::detect_environment();
        Self::create_logging_provider(telemetry_type, config)
    }
}