use std::sync::{Arc, Mutex};
use async_trait::async_trait;
use opentelemetry::KeyValue;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::metrics::periodic_reader_with_async_runtime::PeriodicReader;
use opentelemetry_sdk::runtime::Tokio;
use opentelemetry_otlp::{MetricExporter, WithExportConfig};

use crate::config::{TelemetryConfig, OtlpProtocol};
use crate::error::TelemetryError;
use crate::providers::span::get_error_type_name;
use super::{MetricsProvider, MetricsStats};

/// 現在のトレースからtransaction.nameを取得するヘルパー関数
/// 
/// 注: 現在は暫定的な実装で、Layerでextensionsに保存されたtransaction.nameを
/// 取得する実装は将来追加予定です。
fn get_transaction_name_from_current_trace() -> Option<String> {
    // 暫定的な実装: Layerでextensionsに保存されたtransaction.nameを取得する実装は
    // tracing_subscriberのregistryが必要なため、将来実装予定
    // 現在はNoneを返すが、Layerでtransaction.nameが伝播される場合は、
    // メトリクス側でも自動的に追加される
    None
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
    
    fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64, error: Option<&dyn std::error::Error>) {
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
        let mut attributes = vec![
            KeyValue::new("http.method", method.to_string()),
            KeyValue::new("http.request.method", method.to_string()),
            KeyValue::new("http.route", endpoint.to_string()),
            KeyValue::new("http.status_code", status_code.to_string()),
            KeyValue::new("transaction.type", "Web"), 
            KeyValue::new("transaction.name", format!("WebTransaction/server/{} {}", method.to_string(), endpoint.to_string())),
        ];

        // エラーの場合、error.type属性を追加
        if status_code >= 400 {
            let error_type = if let Some(err) = error {
                let type_name = get_error_type_name(err);
                // エラークラスが空の場合は500をデフォルトとして使用
                if type_name.is_empty() {
                    "500".to_string()
                } else {
                    type_name
                }
            } else {
                "500".to_string()
            };
            attributes.push(KeyValue::new("error.type", error_type));
        }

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
    
    fn record_db_operation_duration(&self, duration_secs: f64, attributes: Vec<KeyValue>) {
        // 一時的にwarnレベルでログを出力（確認用）
        let operation = attributes.iter().find(|kv| kv.key.as_str() == "db.operation.name")
            .map(|kv| kv.value.to_string())
            .unwrap_or_default();
        tracing::warn!(
            duration_secs = duration_secs,
            operation = %operation,
            provider = "StandardMetricsProvider",
            "⚠️ [PROVIDER] record_db_operation_duration called - recording to OpenTelemetry"
        );
        
        // メトリクス記録の統計を更新
        {
            let mut stats = self.metrics_recorded.lock().unwrap();
            stats.custom_metrics_count += 1;
        }

        // 現在のトレースからtransaction.nameを取得して属性に追加
        let mut attributes_with_tx_name = attributes;
        
        // transaction.nameが既に属性に含まれていない場合、現在のトレースから取得
        let has_tx_name = attributes_with_tx_name.iter()
            .any(|kv| kv.key.as_str() == "transaction.name");
        
        if !has_tx_name {
            if let Some(tx_name) = get_transaction_name_from_current_trace() {
                attributes_with_tx_name.push(KeyValue::new("transaction.name", tx_name));
            }
        }

        // OpenTelemetry instruments に記録（Delta temporality）
        let meter = opentelemetry::global::meter("nrkk-rust-telemetry");
        
        // Histogram with explicit bucket boundaries as per spec
        let duration_histogram = meter
            .f64_histogram("db.client.operation.duration")
            .with_description("Duration of database client operations")
            .with_unit("s")
            .build();
        
        duration_histogram.record(duration_secs, &attributes_with_tx_name);
        
        tracing::warn!(
            duration_secs = duration_secs,
            operation = %operation,
            provider = "StandardMetricsProvider",
            "⚠️ [PROVIDER] db.client.operation.duration metric recorded to OpenTelemetry"
        );
        
        tracing::debug!(
            duration_secs = duration_secs,
            operation = %operation,
            "📊 Recorded db.client.operation.duration metric"
        );
    }
    
    fn record_db_response_returned_rows(&self, rows: u64, attributes: Vec<KeyValue>) {
        // メトリクス記録の統計を更新
        {
            let mut stats = self.metrics_recorded.lock().unwrap();
            stats.custom_metrics_count += 1;
        }

        // OpenTelemetry instruments に記録（Delta temporality）
        let meter = opentelemetry::global::meter("nrkk-rust-telemetry");
        
        let returned_rows_histogram = meter
            .u64_histogram("db.client.response.returned_rows")
            .with_description("Number of rows returned by a database query")
            .with_unit("{row}")
            .build();
        
        returned_rows_histogram.record(rows, &attributes);
        
        tracing::debug!(
            rows = rows,
            "📊 Recorded db.client.response.returned_rows metric"
        );
    }
}
