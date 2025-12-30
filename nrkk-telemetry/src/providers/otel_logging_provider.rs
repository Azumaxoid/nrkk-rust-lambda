use log::{info, error, debug, Level};
use opentelemetry::{global, KeyValue};
use opentelemetry_sdk::{
    logs::{Config, LoggerProvider},
    Resource,
};
use opentelemetry_semantic_conventions as semcov;
use opentelemetry_appender_log::OpenTelemetryLogBridge;
use crate::traits::LoggingProvider;
use crate::manager::TelemetryConfig;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

/// OpenTelemetryを使用したログ実装
/// log crateのマクロをOTel Collectorに送信する
pub struct OtelLoggingProvider {
    config: TelemetryConfig,
    #[allow(dead_code)]
    logger_provider: Option<LoggerProvider>,
}

impl OtelLoggingProvider {
    pub fn new(config: TelemetryConfig) -> Self {
        Self { 
            config,
            logger_provider: None,
        }
    }

    /// 構造化ログを直接送信するためのヘルパーメソッド
    /// log crateのマクロを使用することを推奨
    pub fn send_structured_log(&self, level: &str, message: &str, target: Option<&str>) {
        let log_target = target.unwrap_or("nrkk-telemetry");
        
        match level {
            "error" => log::error!(target: log_target, "{}", message),
            "warn" => log::warn!(target: log_target, "{}", message),
            "info" => log::info!(target: log_target, "{}", message),
            "debug" => log::debug!(target: log_target, "{}", message),
            _ => log::info!(target: log_target, "{}", message),
        }
    }

    /// 属性付きの構造化ログを送信
    pub fn send_structured_log_with_attributes(&self, level: &str, message: &str, attributes: std::collections::HashMap<String, String>) {
        let target = "nrkk-telemetry";
        
        // 属性を文字列として追加
        let mut formatted_message = message.to_string();
        for (key, value) in attributes {
            formatted_message.push_str(&format!(" {}={}", key, value));
        }
        
        match level {
            "error" => log::error!(target: target, "{}", formatted_message),
            "warn" => log::warn!(target: target, "{}", formatted_message),
            "info" => log::info!(target: target, "{}", formatted_message),
            "debug" => log::debug!(target: target, "{}", formatted_message),
            _ => log::info!(target: target, "{}", formatted_message),
        }
    }
}

impl LoggingProvider for OtelLoggingProvider {
    fn init(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        info!("Initializing OpenTelemetry logging for service: {}", self.config.service_name);

        // Set resource information
        let resource = Resource::new(vec![
            KeyValue::new(semcov::resource::SERVICE_NAME, self.config.service_name.clone()),
            KeyValue::new(semcov::resource::SERVICE_VERSION, self.config.service_version.clone()),
            KeyValue::new("deployment.environment", self.config.environment.clone()),
        ]);

        // LogExporterを作成
        let export_config = opentelemetry_otlp::ExportConfig {
            endpoint: self.config.otel_endpoint.clone(),
            timeout: Duration::from_secs(3),
            ..Default::default()
        };
        let tonic_config = opentelemetry_otlp::TonicConfig::default();
        let log_exporter = opentelemetry_otlp::LogExporter::new_tonic(export_config, tonic_config)?;

        let logger_provider = LoggerProvider::builder()
            .with_config(
                Config::default()
                    .with_resource(resource)
            )
            .with_batch_exporter(log_exporter, opentelemetry_sdk::runtime::Tokio)
            .build();

        // OpenTelemetryLogBridgeを設定してlog crateと連携
        let otel_log_appender = OpenTelemetryLogBridge::new(&logger_provider);
        
        // 既存のloggerがある場合の処理を改善
        match log::set_boxed_logger(Box::new(otel_log_appender)) {
            Ok(_) => {
                log::set_max_level(Level::Info.to_level_filter());
                info!("✅ OpenTelemetry log bridge configured successfully");
            }
            Err(_) => {
                // 既にloggerが設定されている場合は警告を出すが、エラーにはしない
                info!("⚠️ Logger already set, OpenTelemetry log bridge not configured");
                info!("💡 To use OTel logging, initialize logging provider before other loggers");
            }
        }

        // Set global log provider
        global::set_logger_provider(logger_provider.clone());

        info!("✅ OpenTelemetry logging provider initialized successfully");
        info!("📝 Structured logs will be sent to: {}", self.config.otel_endpoint);
        Ok(())
    }

    fn shutdown(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async {
            info!("Shutting down OpenTelemetry logging");
            global::shutdown_logger_provider();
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