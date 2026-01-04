use std::sync::Arc;
use opentelemetry::KeyValue;
use crate::traits::{MetricsProvider, TracingProvider, LoggingProvider};
use crate::factory::{TelemetryFactory, TelemetryType};

/// Telemetry configuration
#[derive(Debug, Clone)]
pub struct TelemetryConfig {
    pub service_name: String,
    pub service_version: String,
    pub otel_endpoint: String,
    pub environment: String,
    pub telemetry_type: TelemetryType,
}

impl TelemetryConfig {
    pub fn new(service_name: &str) -> Self {
        Self {
            service_name: service_name.to_string(),
            service_version: std::env::var("OTEL_SERVICE_VERSION")
                .unwrap_or_else(|_| "0.1.0".to_string()),
            otel_endpoint: std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT")
                .unwrap_or_else(|_| "http://localhost:4317".to_string()),
            environment: std::env::var("ENVIRONMENT")
                .unwrap_or_else(|_| "development".to_string()),
            telemetry_type: TelemetryFactory::detect_environment(),  // 自動検出を使用
        }
    }

    pub fn with_endpoint(mut self, endpoint: &str) -> Self {
        self.otel_endpoint = endpoint.to_string();
        self
    }

    pub fn with_version(mut self, version: &str) -> Self {
        self.service_version = version.to_string();
        self
    }

    pub fn with_environment(mut self, environment: &str) -> Self {
        self.environment = environment.to_string();
        self
    }
}

/// Telemetry manager
/// Manages initialization and lifecycle of each provider
pub struct TelemetryManager {
    metrics_provider: Arc<dyn MetricsProvider>,
    tracing_provider: Arc<dyn TracingProvider>,
    logging_provider: Arc<dyn LoggingProvider>,
    config: TelemetryConfig,
}

impl TelemetryManager {
    /// 自動検出を使用してTelemetryManagerを作成
    pub fn new_auto(config: TelemetryConfig) -> Self {
        let metrics_provider = TelemetryFactory::create_auto_metrics_provider(
            config.service_name.clone(),
            config.clone(),
        );
        
        let tracing_provider = TelemetryFactory::create_auto_tracing_provider(
            config.clone(),
        );
        
        let logging_provider = TelemetryFactory::create_auto_logging_provider(
            config.clone(),
        );

        Self {
            metrics_provider,
            tracing_provider,
            logging_provider,
            config,
        }
    }

    /// 新しいTelemetryManagerを作成（従来の方法）
    pub fn new(config: TelemetryConfig) -> Self {
        let metrics_provider = TelemetryFactory::create_metrics_provider(
            config.telemetry_type.clone(),
            config.service_name.clone(),
            config.clone(),
        );
        
        let tracing_provider = TelemetryFactory::create_tracing_provider(
            config.telemetry_type.clone(),
            config.clone(),
        );
        
        let logging_provider = TelemetryFactory::create_logging_provider(
            config.telemetry_type.clone(),
            config.clone(),
        );

        Self {
            metrics_provider,
            tracing_provider,
            logging_provider,
            config,
        }
    }

    /// Initialize all providers
    pub fn init(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        println!("Initializing telemetry for service: {}", self.config.service_name);
        
        // Initialize tracing first (set up subscriber and logger)
        self.tracing_provider.init()?;
        println!("✅ Tracing provider initialized");
        
        // logging providerはスキップ（tracingがログを処理）
        println!("⏭️ Logging provider skipped (handled by tracing)");
        
        self.metrics_provider.init()?;
        println!("✅ Metrics provider initialized");
        
        println!("🚀 Telemetry initialization completed");
        println!("📊 Metrics endpoint: {}", self.config.otel_endpoint);
        println!("🔍 Tracing endpoint: {}", self.config.otel_endpoint);
        println!("🌍 Environment: {}", self.config.environment);
        
        Ok(())
    }

    /// Shutdown all providers
    pub async fn shutdown(&self) {
        log::info!("Shutting down telemetry...");
        
        // Shutdown in reverse order: metrics -> tracing -> logging
        self.metrics_provider.shutdown().await;
        self.tracing_provider.shutdown().await;
        self.logging_provider.shutdown().await;
        log::info!("🛑 Telemetry shutdown completed");
    }

    // === メトリクス関連のメソッド ===
    pub fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
        self.metrics_provider.record_request_metrics(endpoint, method, status_code, duration_ms);
    }

    pub fn record_custom_metric(&self, name: &str, value: f64, attributes: Vec<KeyValue>) {
        self.metrics_provider.record_custom_metric(name, value, attributes);
    }

    pub fn record_active_requests(&self, method: &str, increment: bool) {
        self.metrics_provider.record_active_requests(method, increment);
    }

    pub fn record_request_body_size(&self, method: &str, endpoint: &str, size_bytes: u64) {
        self.metrics_provider.record_request_body_size(method, endpoint, size_bytes);
    }

    pub fn record_response_body_size(&self, method: &str, endpoint: &str, status_code: u16, size_bytes: u64) {
        self.metrics_provider.record_response_body_size(method, endpoint, status_code, size_bytes);
    }

    // === トレーシング関連のメソッド ===
    pub fn record_error_in_span(&self, error: &dyn std::error::Error) {
        self.tracing_provider.record_error_in_span(error);
    }

    pub fn record_http_request(&self, method: &str, path: &str, status_code: u16) {
        self.tracing_provider.record_http_request(method, path, status_code);
    }

    pub fn record_user_info(&self, user_id: &str, tenant_id: &str) {
        self.tracing_provider.record_user_info(user_id, tenant_id);
    }

    // === ログ関連のメソッド ===
    pub fn log_info(&self, message: &str) {
        self.logging_provider.log_info(message);
    }

    pub fn log_error(&self, message: &str) {
        self.logging_provider.log_error(message);
    }

    pub fn log_debug(&self, message: &str) {
        self.logging_provider.log_debug(message);
    }

    // === Configuration information getters ===
    pub fn service_name(&self) -> &str {
        &self.config.service_name
    }

    pub fn service_version(&self) -> &str {
        &self.config.service_version
    }

    pub fn otel_endpoint(&self) -> &str {
        &self.config.otel_endpoint
    }

    pub fn environment(&self) -> &str {
        &self.config.environment
    }

    /// 強制的に全てのテレメトリデータをフラッシュ（Lambda環境用）
    pub async fn force_flush(&self) {
        log::info!("🚀 Force flushing all telemetry data");
        
        // メトリクスとトレーシングを並行してフラッシュ
        let metrics_flush = self.metrics_provider.force_flush();
        let tracing_flush = self.tracing_provider.shutdown();
        
        tokio::join!(metrics_flush, tracing_flush);
        
        log::info!("✅ All telemetry data flush completed");
    }
}

// スレッドセーフティのためのSend + Syncの実装
unsafe impl Send for TelemetryManager {}
unsafe impl Sync for TelemetryManager {}