use std::sync::Arc;
use crate::telemetry::traits::{MetricsProvider, TracingProvider, LoggingProvider};
use crate::telemetry::providers::{
    OtelMetricsProvider, OtelTracingProvider, OtelLoggingProvider
};
use crate::telemetry::manager::TelemetryConfig;

/// テレメトリープロバイダーの種類
#[derive(Debug, Clone)]
pub enum TelemetryType {
    OpenTelemetry,
    // 将来的に他の実装を追加可能
    // Jaeger,
    // Prometheus,
    // Console,
}

/// テレメトリーファクトリー
pub struct TelemetryFactory;

impl TelemetryFactory {
    /// メトリクスプロバイダーを作成
    pub fn create_metrics_provider(
        telemetry_type: TelemetryType,
        service_name: String,
        config: TelemetryConfig,
    ) -> Arc<dyn MetricsProvider> {
        match telemetry_type {
            TelemetryType::OpenTelemetry => {
                Arc::new(OtelMetricsProvider::new(service_name, config))
            }
        }
    }

    /// トレーシングプロバイダーを作成
    pub fn create_tracing_provider(
        telemetry_type: TelemetryType,
        config: TelemetryConfig,
    ) -> Arc<dyn TracingProvider> {
        match telemetry_type {
            TelemetryType::OpenTelemetry => {
                Arc::new(OtelTracingProvider::new(config))
            }
        }
    }

    /// ログプロバイダーを作成
    pub fn create_logging_provider(
        telemetry_type: TelemetryType,
        config: TelemetryConfig,
    ) -> Arc<dyn LoggingProvider> {
        match telemetry_type {
            TelemetryType::OpenTelemetry => {
                Arc::new(OtelLoggingProvider::new(config))
            }
        }
    }
}