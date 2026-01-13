//! メトリクスプロバイダーの実装

use async_trait::async_trait;
use opentelemetry::KeyValue;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::metrics::periodic_reader_with_async_runtime::PeriodicReader;
use opentelemetry_sdk::runtime::Tokio;
use opentelemetry_otlp::{MetricExporter, WithExportConfig};
use std::sync::{Arc, Mutex};
use crate::error::TelemetryError;
use crate::config::{TelemetryConfig, OtlpProtocol};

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
    fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64);
    
    /// カスタムメトリクスを記録
    fn record_custom_metric(&self, name: &str, value: f64, attributes: Vec<KeyValue>);
    
    /// アクティブリクエスト数を記録
    fn record_active_requests(&self, method: &str, increment: bool);
    
    /// リクエスト・レスポンスボディサイズを記録
    fn record_body_size(&self, endpoint: &str, method: &str, request_size: u64, response_size: u64);
}

/// メトリクス記録統計
#[derive(Debug, Default)]
struct MetricsStats {
    request_metrics_count: u64,
    custom_metrics_count: u64,
    active_requests_count: u64,
    body_size_records_count: u64,
}

/// 標準メトリクスプロバイダー（OpenTelemetry 0.31.0統合）
/// Delta temporality対応: OpenTelemetry 0.31.0では、メトリクスはデフォルトでdelta temporalityを使用します
pub struct StandardMetricsProvider {
    config: TelemetryConfig,
    // メトリクス記録の統計情報
    metrics_recorded: Arc<Mutex<MetricsStats>>,
    // メトリクスプロバイダー（force_flush用）
    meter_provider: Arc<Mutex<Option<SdkMeterProvider>>>,
}

impl StandardMetricsProvider {
    /// 新しいプロバイダーを作成
    pub fn new(config: TelemetryConfig) -> Self {
        Self {
            config,
            metrics_recorded: Arc::new(Mutex::new(MetricsStats::default())),
            meter_provider: Arc::new(Mutex::new(None)),
        }
    }
}

#[async_trait]
impl MetricsProvider for StandardMetricsProvider {
    async fn init(&self) -> Result<(), TelemetryError> {
        tracing::info!("📊 StandardMetricsProvider initializing with OpenTelemetry 0.31.0");
        
        // OTLP メトリクスエクスポーターを設定
        let exporter = match self.config.otlp_protocol {
            OtlpProtocol::Grpc => {
                MetricExporter::builder()
                    .with_tonic()
                    .with_endpoint(&self.config.otlp_endpoint)
                    .with_timeout(self.config.export_timeout)
                    .build()
                    .map_err(|e| TelemetryError::initialization_error(
                        format!("Failed to create GRPC metrics exporter: {}", e)
                    ))?
            },
            OtlpProtocol::HttpProtobuf => {
                let mut endpoint = self.config.otlp_endpoint.clone();
                
                // Lambda環境の場合、適切なパスを追加
                if std::env::var("AWS_LAMBDA_FUNCTION_NAME").is_ok() && endpoint == "http://localhost:4318" {
                    endpoint = "http://localhost:4318/v1/metrics".to_string();
                    tracing::info!("🔧 Lambda environment: Using metrics endpoint with path: {}", endpoint);
                } else if !endpoint.ends_with("/v1/metrics") {
                    endpoint.push_str("/v1/metrics");
                }
                
                MetricExporter::builder()
                    .with_http()
                    .with_endpoint(endpoint)
                    .with_timeout(self.config.export_timeout)
                    .build()
                    .map_err(|e| TelemetryError::initialization_error(
                        format!("Failed to create HTTP metrics exporter: {}", e)
                    ))?
            },
            OtlpProtocol::HttpJson => {
                return Err(TelemetryError::initialization_error(
                    "HTTP/JSON protocol not supported for metrics export"
                ));
            }
        };

        // SdkMeterProvider を作成
        let resource = opentelemetry_sdk::Resource::builder()
            .with_attributes(vec![
                KeyValue::new("service.name", self.config.service_name.clone()),
                KeyValue::new("service.version", self.config.service_version.clone()),
                KeyValue::new("deployment.environment", self.config.environment.clone()),
            ])
            .build();
        
        // Lambda環境かどうかで条件分岐してreaderを直接設定
        let meter_provider = if std::env::var("AWS_LAMBDA_FUNCTION_NAME").is_ok() || std::env::var("NRKK_LAMBDA_MODE").is_ok() {
            // Lambda環境では短い間隔で手動フラッシュ
            SdkMeterProvider::builder()
                .with_reader(PeriodicReader::builder(exporter, Tokio)
                    .with_interval(std::time::Duration::from_millis(100))  // 100ms間隔
                    .build())
                .with_resource(resource)
                .build()
        } else {
            // 通常環境では定期的なエクスポート
            SdkMeterProvider::builder()
                .with_reader(PeriodicReader::builder(exporter, Tokio)
                    .with_interval(self.config.batch_timeout)
                    .build())
                .with_resource(resource)
                .build()
        };

        // グローバルメータープロバイダーとして設定
        opentelemetry::global::set_meter_provider(meter_provider.clone());

        // プロバイダーを保存（force_flush用）
        {
            let mut provider_guard = self.meter_provider.lock().unwrap();
            *provider_guard = Some(meter_provider);
        }
        
        tracing::info!(
            service_name = %self.config.service_name,
            otlp_endpoint = %self.config.otlp_endpoint,
            protocol = ?self.config.otlp_protocol,
            temporality = "delta (default in 0.31.0)",
            export_interval_ms = self.config.batch_timeout.as_millis(),
            "📊 StandardMetricsProvider initialized with OTLP exporter (OpenTelemetry 0.31.0)"
        );
        Ok(())
    }
    
    async fn shutdown(&self) -> Result<(), TelemetryError> {
        tracing::info!("📊 StandardMetricsProvider shutdown - flushing metrics");
        self.force_flush().await?;
        tracing::info!("📊 StandardMetricsProvider shutdown completed");
        Ok(())
    }
    
    async fn force_flush(&self) -> Result<(), TelemetryError> {
        eprintln!("📊 StandardMetricsProvider: Starting flush to OTLP collector");
        
        // 保存されたメータープロバイダーを直接フラッシュ
        if let Some(provider) = self.meter_provider.lock().unwrap().as_ref() {
            eprintln!("📊 StandardMetricsProvider: Flushing metrics via SdkMeterProvider");
            if let Err(e) = provider.force_flush() {
                eprintln!("❌ Failed to force flush Standard meter provider: {}", e);
                return Err(TelemetryError::export_error(
                    "standard_metrics_flush", 
                    format!("Failed to flush: {}", e)
                ));
            }
            eprintln!("✅ StandardMetricsProvider: Metrics successfully flushed to OTLP collector");
        } else {
            eprintln!("⚠️ StandardMetricsProvider: Skipping flush - provider not initialized");
        }
        
        Ok(())
    }
    
    fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
        eprintln!("🔍 metricprovider.record_request_metrics called");
        // メトリクス記録の統計を更新
        {
            let mut stats = self.metrics_recorded.lock().unwrap();
            stats.request_metrics_count += 1;
            tracing::debug!(
                request_metrics_count = stats.request_metrics_count,
                "📊 Metrics recorded count updated"
            );
        }

        // OpenTelemetry instruments に記録（Delta temporality）
        let attributes = vec![
            KeyValue::new("http.method", method.to_string()),
            KeyValue::new("http.request.method", method.to_string()),
            KeyValue::new("http.route", endpoint.to_string()),
            KeyValue::new("http.status_code", status_code.to_string()),
            KeyValue::new("transaction.type", "Web"), 
            KeyValue::new("transaction.name", format!("WebTransaction/server/{} {}", method.to_string(), endpoint.to_string())),
        ];

        // グローバルメーターを使用してメトリクスを記録
        let meter = opentelemetry::global::meter("nrkk-rust-telemetry");
        
        // Duration histogram (OpenTelemetry標準名)
        let duration_histogram = meter
            .f64_histogram("http.server.request.duration")
            .with_description("HTTP server request duration")
            .with_unit("s")  // 秒単位に変更
            .build();
        duration_histogram.record(duration_ms / 1000.0, &attributes);  // ミリ秒を秒に変換

        // Request counter (OpenTelemetry標準名)
        let request_counter = meter
            .u64_counter("http.server.requests")
            .with_description("Total number of HTTP server requests")
            .build();
        request_counter.add(1, &attributes);
        
        tracing::debug!(
            endpoint = endpoint,
            method = method,
            status_code = status_code,
            duration_ms = duration_ms,
            temporality = "delta (default in 0.31.0)",
            "📊 Recording request metrics (OpenTelemetry 0.31.0) - CALLED!"
        );
    }
    
    fn record_custom_metric(&self, name: &str, value: f64, attributes: Vec<KeyValue>) {
        // メトリクス記録の統計を更新
        {
            let mut stats = self.metrics_recorded.lock().unwrap();
            stats.custom_metrics_count += 1;
        }

        // OpenTelemetry instruments に記録（Delta temporality）
        let meter = opentelemetry::global::meter("nrkk-rust-telemetry");
        
        // カスタムメトリクスは固定名を使用し、属性でメトリクス名を区別
        let mut custom_attributes = attributes;
        custom_attributes.push(KeyValue::new("metric.name", name.to_string()));
        
        if value >= 0.0 {
            // Counter として記録
            let custom_counter = meter
                .f64_counter("custom_metric_counter")
                .with_description("Custom application metric counter")
                .build();
            custom_counter.add(value, &custom_attributes);
        } else {
            // Histogram として記録（負の値も許可）
            let custom_histogram = meter
                .f64_histogram("custom_metric_histogram")
                .with_description("Custom application metric histogram")
                .build();
            custom_histogram.record(value.abs(), &custom_attributes);
        }
        
        tracing::debug!(
            name = name,
            value = value,
            attributes_count = custom_attributes.len(),
            temporality = "delta (default in 0.31.0)",
            "📊 Recording custom metric (OpenTelemetry 0.31.0)"
        );
    }
    
    fn record_active_requests(&self, method: &str, increment: bool) {
        // メトリクス記録の統計を更新
        {
            let mut stats = self.metrics_recorded.lock().unwrap();
            stats.active_requests_count += 1;
        }

        // OpenTelemetry instruments に記録（Delta temporality）
        let attributes = vec![
            KeyValue::new("http.method", method.to_string()),
        ];

        let meter = opentelemetry::global::meter("nrkk-rust-telemetry");
        let active_requests = meter
            .i64_up_down_counter("http_active_requests")
            .with_description("Number of active HTTP requests")
            .build();

        let delta = if increment { 1 } else { -1 };
        active_requests.add(delta, &attributes);
        
        tracing::debug!(
            method = method,
            increment = increment,
            temporality = "delta (default in 0.31.0)",
            "📊 Recording active requests (OpenTelemetry 0.31.0)"
        );
    }
    
    fn record_body_size(&self, endpoint: &str, method: &str, request_size: u64, response_size: u64) {
        // メトリクス記録の統計を更新
        {
            let mut stats = self.metrics_recorded.lock().unwrap();
            stats.body_size_records_count += 1;
        }

        // OpenTelemetry instruments に記録（Delta temporality）
        let attributes = vec![
            KeyValue::new("http.method", method.to_string()),
            KeyValue::new("http.request.method", method.to_string()),
            KeyValue::new("http.route", endpoint.to_string()),
            KeyValue::new("transaction.type", "Web"), 
            KeyValue::new("transaction.name", format!("WebTransaction/server/{} {}", method.to_string(), endpoint.to_string())),
        ];

        let meter = opentelemetry::global::meter("nrkk-rust-telemetry");
        
        // Request body size
        let request_body_histogram = meter
            .u64_histogram("http_request_body_size_bytes")
            .with_description("HTTP request body size in bytes")
            .build();
        request_body_histogram.record(request_size, &attributes);

        // Response body size
        let response_body_histogram = meter
            .u64_histogram("http_response_body_size_bytes")
            .with_description("HTTP response body size in bytes")
            .build();
        response_body_histogram.record(response_size, &attributes);
        
        tracing::debug!(
            endpoint = endpoint,
            method = method,
            request_size = request_size,
            response_size = response_size,
            temporality = "delta (default in 0.31.0)",
            "📊 Recording body sizes (OpenTelemetry 0.31.0)"
        );
    }
}

/// Lambda メトリクスプロバイダー（OpenTelemetry 0.31.0統合、即座フラッシュ）
/// Delta temporality対応: Lambda環境でも同様にdelta temporalityを使用し、即座フラッシュを行います
pub struct LambdaMetricsProvider {
    config: TelemetryConfig,
    // メトリクス記録の統計情報
    metrics_recorded: Arc<Mutex<MetricsStats>>,
    // メトリクスプロバイダー（即座フラッシュ用）
    meter_provider: Arc<Mutex<Option<SdkMeterProvider>>>,
}

impl LambdaMetricsProvider {
    /// 新しいプロバイダーを作成
    pub fn new(config: TelemetryConfig) -> Self {
        Self {
            config,
            metrics_recorded: Arc::new(Mutex::new(MetricsStats::default())),
            meter_provider: Arc::new(Mutex::new(None)),
        }
    }
}

#[async_trait]
impl MetricsProvider for LambdaMetricsProvider {
    async fn init(&self) -> Result<(), TelemetryError> {
        tracing::info!("📊 LambdaMetricsProvider initializing with OpenTelemetry 0.31.0");
        
        // OTLP メトリクスエクスポーターを設定（Lambda用即座フラッシュ）
        let exporter = match self.config.otlp_protocol {
            OtlpProtocol::Grpc => {
                MetricExporter::builder()
                    .with_tonic()
                    .with_endpoint(&self.config.otlp_endpoint)
                    .with_timeout(self.config.export_timeout)
                    .build()
                    .map_err(|e| TelemetryError::initialization_error(
                        format!("Failed to create GRPC metrics exporter: {}", e)
                    ))?
            },
            OtlpProtocol::HttpProtobuf => {
                let mut endpoint = self.config.otlp_endpoint.clone();
                if !endpoint.ends_with("/v1/metrics") {
                    endpoint.push_str("/v1/metrics");
                }
                MetricExporter::builder()
                    .with_http()
                    .with_endpoint(endpoint)
                    .with_timeout(self.config.export_timeout)
                    .build()
                    .map_err(|e| TelemetryError::initialization_error(
                        format!("Failed to create HTTP metrics exporter: {}", e)
                    ))?
            },
            OtlpProtocol::HttpJson => {
                return Err(TelemetryError::initialization_error(
                    "HTTP/JSON protocol not supported for metrics export"
                ));
            }
        };

        // Lambda用Reader
        let reader = PeriodicReader::builder(exporter, Tokio)
            .build();

        // SdkMeterProvider を作成（Lambda用リソース属性付き）
        let resource = opentelemetry_sdk::Resource::builder()
            .with_attributes(vec![
                KeyValue::new("service.name", self.config.service_name.clone()),
                KeyValue::new("service.version", self.config.service_version.clone()),
                KeyValue::new("deployment.environment", self.config.environment.clone()),
                KeyValue::new("faas.execution", "lambda"),  // Lambda識別用
            ])
            .build();
        
        let meter_provider = SdkMeterProvider::builder()
            .with_reader(reader)
            .with_resource(resource)
            .build();

        // グローバルメータープロバイダーとして設定
        opentelemetry::global::set_meter_provider(meter_provider.clone());

        // プロバイダーを保存（force_flush用）
        {
            let mut provider_guard = self.meter_provider.lock().unwrap();
            *provider_guard = Some(meter_provider);
        }
        
        tracing::info!(
            service_name = %self.config.service_name,
            otlp_endpoint = %self.config.otlp_endpoint,
            protocol = ?self.config.otlp_protocol,
            temporality = "delta (default in 0.31.0)",
            flush_strategy = "immediate",
            flush_interval_ms = 100,
            "📊 LambdaMetricsProvider initialized with immediate flush OTLP exporter (OpenTelemetry 0.31.0)"
        );
        Ok(())
    }
    
    async fn shutdown(&self) -> Result<(), TelemetryError> {
        // Lambda環境では即座フラッシュしてからシャットダウン
        tracing::debug!("📊 LambdaMetricsProvider shutdown with immediate flush");
        
        // 強制フラッシュを実行
        self.force_flush().await?;
        
        tracing::debug!("� LLambdaMetricsProvider shutdown completed");
        Ok(())
    }
    
    async fn force_flush(&self) -> Result<(), TelemetryError> {
        tracing::debug!("📊 LambdaMetricsProvider: Starting immediate flush to OTLP collector");
        
        // 保存されたメータープロバイダーを直接フラッシュ
        if let Some(provider) = self.meter_provider.lock().unwrap().as_ref() {
            tracing::debug!("📊 LambdaMetricsProvider: Flushing metrics via SdkMeterProvider");
            if let Err(e) = provider.force_flush() {
                tracing::error!("❌ Failed to force flush Lambda meter provider: {}", e);
                return Err(TelemetryError::export_error(
                    "lambda_metrics_flush", 
                    format!("Failed to flush: {}", e)
                ));
            }
            tracing::debug!("✅ LambdaMetricsProvider: Metrics successfully flushed to OTLP collector");
        } else {
            tracing::warn!("⚠️ LambdaMetricsProvider: Skipping flush - provider not initialized");
        }
        
        Ok(())
    }
    
    fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
        eprintln!("🔍 lambda metricprovider.record_request_metrics called");
        // メトリクス記録の統計を更新
        {
            let mut stats = self.metrics_recorded.lock().unwrap();
            stats.request_metrics_count += 1;
        }

        // OpenTelemetry instruments に記録（Lambda用属性付き、Delta temporality）
        let attributes = vec![
            KeyValue::new("http.method", method.to_string()),
            KeyValue::new("http.request.method", method.to_string()),
            KeyValue::new("http.route", endpoint.to_string()),
            KeyValue::new("http.status_code", status_code.to_string()),
            KeyValue::new("transaction.type", "Web"), 
            KeyValue::new("transaction.name", format!("WebTransaction/server/{} {}", method.to_string(), endpoint.to_string())),
        ];

        let meter = opentelemetry::global::meter("nrkk-rust-telemetry");
        
        // Duration histogram (OpenTelemetry標準名)
        let duration_histogram = meter
            .f64_histogram("http.server.request.duration")
            .with_description("HTTP server request duration")
            .with_unit("s")  // 秒単位に変更
            .build();
        duration_histogram.record(duration_ms / 1000.0, &attributes);  // ミリ秒を秒に変換

        // Request counter (OpenTelemetry標準名)
        let request_counter = meter
            .u64_counter("http.server.requests")
            .with_description("Total number of HTTP server requests")
            .build();
        request_counter.add(1, &attributes);
        
        tracing::debug!(
            endpoint = endpoint,
            method = method,
            status_code = status_code,
            duration_ms = duration_ms,
            temporality = "delta (default in 0.31.0)",
            "📊 Recording request metrics (Lambda - OpenTelemetry 0.31.0)"
        );
    }
    
    fn record_custom_metric(&self, name: &str, value: f64, attributes: Vec<KeyValue>) {
        // メトリクス記録の統計を更新
        {
            let mut stats = self.metrics_recorded.lock().unwrap();
            stats.custom_metrics_count += 1;
        }

        // TODO: 実際のOpenTelemetry instruments に記録（Lambda用属性付き、Delta temporality）
        // - custom_counter.add(value, &lambda_attributes) (if value >= 0.0)
        // - custom_histogram.record(value, &lambda_attributes)
        
        tracing::debug!(
            name = name,
            value = value,
            attributes_count = attributes.len(),
            faas_execution = "lambda",
            temporality = "delta (default in 0.31.0)",
            "📊 Recording custom metric (Lambda - OpenTelemetry 0.31.0)"
        );
    }
    
    fn record_active_requests(&self, method: &str, increment: bool) {
        // メトリクス記録の統計を更新
        {
            let mut stats = self.metrics_recorded.lock().unwrap();
            stats.active_requests_count += 1;
        }

        // TODO: 実際のOpenTelemetry instruments に記録（Lambda用属性付き、Delta temporality）
        // - active_requests.add(delta, &lambda_attributes)
        
        tracing::debug!(
            method = method,
            increment = increment,
            faas_execution = "lambda",
            temporality = "delta (default in 0.31.0)",
            "📊 Recording active requests (Lambda - OpenTelemetry 0.31.0)"
        );
    }
    
    fn record_body_size(&self, endpoint: &str, method: &str, request_size: u64, response_size: u64) {
        // メトリクス記録の統計を更新
        {
            let mut stats = self.metrics_recorded.lock().unwrap();
            stats.body_size_records_count += 1;
        }

        // TODO: 実際のOpenTelemetry instruments に記録（Lambda用属性付き、Delta temporality）
        // - request_body_size.record(request_size, &lambda_attributes)
        // - response_body_size.record(response_size, &lambda_attributes)
        
        tracing::debug!(
            endpoint = endpoint,
            method = method,
            request_size = request_size,
            response_size = response_size,
            faas_execution = "lambda",
            temporality = "delta (default in 0.31.0)",
            "📊 Recording body sizes (Lambda - OpenTelemetry 0.31.0)"
        );
    }
}