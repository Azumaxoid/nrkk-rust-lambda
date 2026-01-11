//! テレメトリファクトリー

use std::sync::Arc;
use crate::config::TelemetryConfig;
use crate::providers::{SpanProvider, MetricsProvider, LoggingProvider};

/// 環境タイプ
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EnvironmentType {
    Standard,
    Lambda,
}

/// テレメトリファクトリー
pub struct TelemetryFactory;

impl TelemetryFactory {
    /// 環境を自動検出
    pub fn detect_environment() -> EnvironmentType {
        // AWS Lambda環境の検出
        if std::env::var("AWS_LAMBDA_FUNCTION_NAME").is_ok() {
            tracing::info!("🔍 Environment Detection: Lambda (AWS_LAMBDA_FUNCTION_NAME detected)");
            return EnvironmentType::Lambda;
        }

        // NRKK_LAMBDA_MODE環境変数による強制設定
        if let Ok(mode) = std::env::var("NRKK_LAMBDA_MODE") {
            if mode.to_lowercase() == "true" || mode == "1" {
                tracing::info!("🔍 Environment Detection: Lambda (NRKK_LAMBDA_MODE={})", mode);
                return EnvironmentType::Lambda;
            }
        }

        tracing::info!("🔍 Environment Detection: Standard (no Lambda indicators found)");
        EnvironmentType::Standard
    }

    /// 環境タイプを手動で指定して検出をオーバーライド
    pub fn detect_environment_with_override(override_env: Option<EnvironmentType>) -> EnvironmentType {
        match override_env {
            Some(env) => env,
            None => Self::detect_environment(),
        }
    }

    /// Spanプロバイダーを作成
    pub fn create_span_provider(
        env: EnvironmentType,
        config: &TelemetryConfig,
    ) -> Arc<dyn SpanProvider> {
        match env {
            EnvironmentType::Standard => {
                #[cfg(test)]
                {
                    Arc::new(crate::providers::mock::MockSpanProvider)
                }
                #[cfg(not(test))]
                {
                    Arc::new(crate::providers::StandardSpanProvider::new(config.clone()))
                }
            }
            EnvironmentType::Lambda => {
                #[cfg(test)]
                {
                    Arc::new(crate::providers::mock::MockSpanProvider)
                }
                #[cfg(not(test))]
                {
                    Arc::new(crate::providers::LambdaSpanProvider::new(config.clone()))
                }
            }
        }
    }

    /// メトリクスプロバイダーを作成
    pub fn create_metrics_provider(
        env: EnvironmentType,
        config: &TelemetryConfig,
    ) -> Arc<dyn MetricsProvider> {
        match env {
            EnvironmentType::Standard => {
                tracing::info!("🏭 Creating StandardMetricsProvider for Standard environment");
                #[cfg(test)]
                {
                    Arc::new(crate::providers::mock::MockMetricsProvider)
                }
                #[cfg(not(test))]
                {
                    Arc::new(crate::providers::StandardMetricsProvider::new(config.clone()))
                }
            }
            EnvironmentType::Lambda => {
                tracing::info!("🏭 Creating LambdaMetricsProvider for Lambda environment (immediate flush)");
                #[cfg(test)]
                {
                    Arc::new(crate::providers::mock::MockMetricsProvider)
                }
                #[cfg(not(test))]
                {
                    Arc::new(crate::providers::LambdaMetricsProvider::new(config.clone()))
                }
            }
        }
    }

    /// ログプロバイダーを作成
    pub fn create_logging_provider(
        env: EnvironmentType,
        config: &TelemetryConfig,
    ) -> Arc<dyn LoggingProvider> {
        match env {
            EnvironmentType::Standard => {
                #[cfg(test)]
                {
                    Arc::new(crate::providers::mock::MockLoggingProvider)
                }
                #[cfg(not(test))]
                {
                    Arc::new(crate::providers::StandardLoggingProvider::new(config.clone()))
                }
            }
            EnvironmentType::Lambda => {
                #[cfg(test)]
                {
                    Arc::new(crate::providers::mock::MockLoggingProvider)
                }
                #[cfg(not(test))]
                {
                    tracing::info!("🏭 Creating OpenTelemetryLoggingProvider for Lambda environment");
                    Arc::new(crate::providers::OpenTelemetryLoggingProvider::new(config.clone()))
                }
            }
        }
    }
}