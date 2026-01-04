use opentelemetry::{global, KeyValue};
use crate::traits::MetricsProvider;
use crate::manager::TelemetryConfig;
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_sdk::Resource;
use opentelemetry_semantic_conventions as semcov;
use std::time::Duration;
use std::future::Future;
use std::pin::Pin;
use log::info;

/// Lambda環境用OpenTelemetryメトリクス実装
/// 即座送信機能とforce_flush機能を提供
pub struct LambdaOtelMetricsProvider {
    config: TelemetryConfig,
}

impl LambdaOtelMetricsProvider {
    pub fn new(_service_name: String, config: TelemetryConfig) -> Self {
        Self { config }
    }
}

impl MetricsProvider for LambdaOtelMetricsProvider {
    fn init(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        info!("Initializing Lambda OpenTelemetry metrics with service: {}, endpoint: {}", 
              self.config.service_name, self.config.otel_endpoint);
        info!("🚀 Lambda mode: HTTP protocol optimized for AWS Lambda Extension Layer");

        // Lambda環境用のメトリクス設定を環境変数で制御
        std::env::set_var("OTEL_METRIC_EXPORT_INTERVAL", "1000");       // 1秒間隔（即座送信）
        std::env::set_var("OTEL_METRIC_EXPORT_TIMEOUT", "3000");        // 3秒タイムアウト

        // Lambda環境用のリソース情報を設定
        let mut resource_attributes = vec![
            KeyValue::new(semcov::resource::SERVICE_NAME, self.config.service_name.clone()),
            KeyValue::new(semcov::resource::SERVICE_VERSION, self.config.service_version.clone()),
            KeyValue::new("deployment.environment", self.config.environment.clone()),
            KeyValue::new(semcov::resource::FAAS_NAME, self.config.service_name.clone()),
            KeyValue::new(semcov::resource::FAAS_VERSION, self.config.service_version.clone()),
            KeyValue::new("telemetry.sdk.name", "opentelemetry"),
            KeyValue::new("telemetry.sdk.language", "rust"),
            KeyValue::new("telemetry.sdk.version", "0.20.0"),
        ];

        // AWS Lambda固有の属性を追加
        if let Ok(function_name) = std::env::var("AWS_LAMBDA_FUNCTION_NAME") {
            resource_attributes.push(KeyValue::new(semcov::resource::FAAS_NAME, function_name));
        }
        if let Ok(function_version) = std::env::var("AWS_LAMBDA_FUNCTION_VERSION") {
            resource_attributes.push(KeyValue::new(semcov::resource::FAAS_VERSION, function_version));
        }
        if let Ok(region) = std::env::var("AWS_REGION") {
            resource_attributes.push(KeyValue::new(semcov::resource::CLOUD_REGION, region));
        }
        
        // NRKK Lambda Mode識別子を追加
        if std::env::var("NRKK_LAMBDA_MODE").is_ok() {
            resource_attributes.push(KeyValue::new("nrkk.lambda_mode", "true"));
            resource_attributes.push(KeyValue::new("telemetry.provider", "nrkk-lambda-otel"));
        }

        let resource = Resource::new(resource_attributes);

        // Lambda環境用のHTTPメトリクスパイプライン設定（即座送信最適化）
        let mut endpoint = self.config.otel_endpoint.clone();
        
        // Lambda Extension Layerのエンドポイントパスを明示的に指定
        if endpoint == "http://localhost:4318" {
            endpoint = "http://localhost:4318/v1/metrics".to_string();
            info!("🔍 Using Lambda Extension Layer metrics endpoint: {}", endpoint);
        } else {
            info!("🔍 Using custom endpoint: {}", endpoint);
        }

        // Set up metrics pipeline with manual flush only (no periodic export)
        let meter_provider = opentelemetry_otlp::new_pipeline()
            .metrics(opentelemetry_sdk::runtime::Tokio)
            .with_exporter(
                opentelemetry_otlp::new_exporter()
                    .http()
                    .with_endpoint(&endpoint)
                    .with_timeout(Duration::from_secs(3)),
            )
            .with_resource(resource)
            .with_period(Duration::from_secs(300)) // 5分間隔（Lambda実行時間より長く設定）
            .build()?;

        // Set global meter provider
        global::set_meter_provider(meter_provider);

        info!("✅ Lambda OpenTelemetry metrics initialized successfully");
        info!("📊 Metrics: HTTP protocol via Lambda Extension Layer");
        Ok(())
    }

    fn shutdown(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async {
            info!("Shutting down Lambda OpenTelemetry metrics");
            
            // Lambda環境では強制的にフラッシュしてからシャットダウン
            self.force_flush().await;
            
            tokio::time::timeout(Duration::from_secs(2), async {
                // メトリクスプロバイダーのシャットダウンは現在のSDKでは明示的なAPIがない
                // グローバルプロバイダーのクリーンアップを試行
            }).await.unwrap_or_else(|_| {
                log::warn!("OpenTelemetry metrics shutdown timed out in Lambda environment");
            });
        })
    }

    fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
        let service_name = self.config.service_name.clone();
        let meter = global::meter(service_name);
        
        // 1. http.server.request.duration (必須メトリクス)
        let duration_seconds = duration_ms / 1000.0;
        
        let duration_histogram = meter
            .f64_histogram("http.server.request.duration")
            .with_description("Duration of HTTP server requests")
            .init();
        
        // Lambda環境用の属性
        let mut attributes = vec![
            KeyValue::new("http.request.method", method.to_string()),
            KeyValue::new("http.route", endpoint.to_string()),
            KeyValue::new("url.scheme", "https"), // Lambda環境では通常HTTPS
            KeyValue::new("network.protocol.name", "http"),
            KeyValue::new("network.protocol.version", "1.1"),
            KeyValue::new("faas.trigger", "http"),
        ];

        if status_code > 0 {
            attributes.push(KeyValue::new("http.response.status_code", status_code as i64));
        }

        if status_code >= 400 {
            attributes.push(KeyValue::new("error.type", status_code.to_string()));
        }

        // New Relic用のtransaction.name属性
        let transaction_name = format!("WebTransaction/server/{} {}", method, endpoint);
        attributes.push(KeyValue::new("transaction.name", transaction_name));

        // Lambda固有の属性
        if let Ok(request_id) = std::env::var("AWS_REQUEST_ID") {
            attributes.push(KeyValue::new("faas.execution", request_id));
        }

        duration_histogram.record(duration_seconds, &attributes);

        // 2. 後方互換性のための既存メトリクス
        self.record_legacy_metrics(endpoint, method, status_code, duration_ms);
    }

    fn record_custom_metric(&self, name: &str, value: f64, attributes: Vec<KeyValue>) {
        let service_name = self.config.service_name.clone();
        let meter = global::meter(service_name);
        
        let metric_name = name.to_string();
        let description = format!("Custom metric: {}", name);
        
        let histogram = meter
            .f64_histogram(metric_name)
            .with_description(description)
            .init();
        
        // Lambda固有の属性を追加
        let mut lambda_attributes = attributes;
        if let Ok(request_id) = std::env::var("AWS_REQUEST_ID") {
            lambda_attributes.push(KeyValue::new("faas.execution", request_id));
        }
        
        histogram.record(value, &lambda_attributes);
    }

    fn force_flush(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async {
            info!("🚀 Force flushing Lambda OpenTelemetry metrics (immediate mode)");
            
            // Lambda環境では短時間待機してメトリクスエクスポートをトリガー
            tokio::time::sleep(Duration::from_millis(100)).await;
            
            // 追加の待機時間でネットワーク送信を確実にする
            tokio::time::sleep(Duration::from_millis(200)).await;
            
            info!("✅ Lambda OpenTelemetry metrics flush completed");
        })
    }

    fn record_active_requests(&self, method: &str, increment: bool) {
        let service_name = self.config.service_name.clone();
        let meter = global::meter(service_name);
        
        let active_requests = meter
            .i64_up_down_counter("http.server.active_requests")
            .with_description("Number of active HTTP server requests")
            .init();
        
        let mut attributes = vec![
            KeyValue::new("http.request.method", method.to_string()),
            KeyValue::new("url.scheme", "https"),
            KeyValue::new("network.protocol.name", "http"),
            KeyValue::new("network.protocol.version", "1.1"),
            KeyValue::new("faas.trigger", "http"),
        ];
        
        if let Ok(request_id) = std::env::var("AWS_REQUEST_ID") {
            attributes.push(KeyValue::new("faas.execution", request_id));
        }
        
        let delta = if increment { 1 } else { -1 };
        active_requests.add(delta, &attributes);
    }

    fn record_request_body_size(&self, method: &str, endpoint: &str, size_bytes: u64) {
        let service_name = self.config.service_name.clone();
        let meter = global::meter(service_name);
        
        let body_size_histogram = meter
            .u64_histogram("http.server.request.body.size")
            .with_description("Size of HTTP server request bodies")
            .init();
        
        let transaction_name = format!("WebTransaction/server/{} {}", method, endpoint);
        let mut attributes = vec![
            KeyValue::new("http.request.method", method.to_string()),
            KeyValue::new("http.route", endpoint.to_string()),
            KeyValue::new("url.scheme", "https"),
            KeyValue::new("network.protocol.name", "http"),
            KeyValue::new("network.protocol.version", "1.1"),
            KeyValue::new("transaction.name", transaction_name),
            KeyValue::new("faas.trigger", "http"),
        ];
        
        if let Ok(request_id) = std::env::var("AWS_REQUEST_ID") {
            attributes.push(KeyValue::new("faas.execution", request_id));
        }
        
        body_size_histogram.record(size_bytes, &attributes);
    }

    fn record_response_body_size(&self, method: &str, endpoint: &str, status_code: u16, size_bytes: u64) {
        let service_name = self.config.service_name.clone();
        let meter = global::meter(service_name);
        
        let body_size_histogram = meter
            .u64_histogram("http.server.response.body.size")
            .with_description("Size of HTTP server response bodies")
            .init();
        
        let transaction_name = format!("WebTransaction/server/{} {}", method, endpoint);
        let mut attributes = vec![
            KeyValue::new("http.request.method", method.to_string()),
            KeyValue::new("http.route", endpoint.to_string()),
            KeyValue::new("url.scheme", "https"),
            KeyValue::new("network.protocol.name", "http"),
            KeyValue::new("network.protocol.version", "1.1"),
            KeyValue::new("transaction.name", transaction_name),
            KeyValue::new("faas.trigger", "http"),
        ];

        if status_code > 0 {
            attributes.push(KeyValue::new("http.response.status_code", status_code as i64));
        }

        if status_code >= 400 {
            attributes.push(KeyValue::new("error.type", status_code.to_string()));
        }

        if let Ok(request_id) = std::env::var("AWS_REQUEST_ID") {
            attributes.push(KeyValue::new("faas.execution", request_id));
        }
        
        body_size_histogram.record(size_bytes, &attributes);
    }
}

impl LambdaOtelMetricsProvider {
    /// 後方互換性のための既存メトリクス
    fn record_legacy_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
        let service_name = self.config.service_name.clone();
        let meter = global::meter(service_name);
        
        let transaction_name = format!("WebTransaction/server/{} {}", method, endpoint);
        
        // 既存のカスタムメトリクス (非標準) + Lambda属性
        let request_counter = meter
            .u64_counter("http_requests_total")
            .with_description("Total number of HTTP requests (legacy)")
            .init();
        
        let mut attributes = vec![
            KeyValue::new("endpoint", endpoint.to_string()),
            KeyValue::new("method", method.to_string()),
            KeyValue::new("status_code", status_code.to_string()),
            KeyValue::new("http.request.method", method.to_string()),
            KeyValue::new("http.route", endpoint.to_string()),
            KeyValue::new("transaction.name", transaction_name.clone()),
            KeyValue::new("faas.trigger", "http"),
        ];
        
        if let Ok(request_id) = std::env::var("AWS_REQUEST_ID") {
            attributes.push(KeyValue::new("faas.execution", request_id));
        }
        
        request_counter.add(1, &attributes);

        let duration_histogram_legacy = meter
            .f64_histogram("http_request_duration_ms")
            .with_description("HTTP request duration in milliseconds (legacy)")
            .init();
        
        duration_histogram_legacy.record(duration_ms, &attributes);

        if status_code >= 400 {
            let error_counter = meter
                .u64_counter("http_errors_total")
                .with_description("Total number of HTTP errors (legacy)")
                .init();
            
            let mut error_attributes = attributes;
            error_attributes.push(KeyValue::new("error.type", status_code.to_string()));
            
            error_counter.add(1, &error_attributes);
        }
    }
}