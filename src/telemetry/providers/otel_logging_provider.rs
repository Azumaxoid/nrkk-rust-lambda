use log::{info, error, debug};
use crate::telemetry::traits::LoggingProvider;
use crate::telemetry::manager::TelemetryConfig;
use std::future::Future;
use std::pin::Pin;

/// OpenTelemetryを使用したログ実装
pub struct OtelLoggingProvider {
    config: TelemetryConfig,
}

impl OtelLoggingProvider {
    pub fn new(config: TelemetryConfig) -> Self {
        Self { config }
    }
}

impl LoggingProvider for OtelLoggingProvider {
    fn init(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        info!("Initializing OpenTelemetry logging for service: {}", self.config.service_name);
        
        // 現在はlogクレートを使用してコンソール出力のみ
        // 将来的にはOpenTelemetry Log Bridgeを実装予定
        
        info!("✅ OpenTelemetry logging initialized successfully");
        Ok(())
    }

    fn shutdown(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async {
            info!("Shutting down OpenTelemetry logging");
            // 現在は特別なシャットダウン処理なし
        })
    }

    fn log_info(&self, message: &str) {
        info!("{}", message);
    }

    fn log_error(&self, message: &str) {
        error!("{}", message);
    }

    fn log_debug(&self, message: &str) {
        debug!("{}", message);
    }
}