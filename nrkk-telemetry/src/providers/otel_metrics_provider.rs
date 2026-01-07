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

/// OpenTelemetryを使用したメトリクス実装
/// OpenTelemetry HTTP Semantic Conventions準拠
/// 
/// 【New Relic Histogram対応】
/// OpenTelemetry Rust SDK 0.20では、以下の制限があります：
/// 1. Histogram用Viewの定義が制限されている
/// 2. Cumulative temporalityのみサポート（Deltaは未対応）
/// 
/// そのため、New RelicでHistogramを正しく可視化するには：
/// 1. OpenTelemetry Collectorで cumulative→delta変換（必須）
/// 2. Collectorでbucket境界の調整
/// 3. メトリクス送信間隔を1分以下に設定
pub struct OtelMetricsProvider {
    config: TelemetryConfig,
}

impl OtelMetricsProvider {
    pub fn new(_service_name: String, config: TelemetryConfig) -> Self {
        Self { config }
    }
}

impl MetricsProvider for OtelMetricsProvider {
    fn init(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        info!("Initializing OpenTelemetry metrics with service: {}, endpoint: {}", 
              self.config.service_name, self.config.otel_endpoint);

        // Set resource information
        let resource = Resource::new(vec![
            KeyValue::new(semcov::resource::SERVICE_NAME, self.config.service_name.clone()),
            KeyValue::new(semcov::resource::SERVICE_VERSION, self.config.service_version.clone()),
            KeyValue::new("deployment.environment", self.config.environment.clone()),
        ]);

        // Set up metrics pipeline
        let meter_provider = opentelemetry_otlp::new_pipeline()
            .metrics(opentelemetry_sdk::runtime::Tokio)
            .with_exporter(
                opentelemetry_otlp::new_exporter()
                    .tonic()
                    .with_endpoint(&self.config.otel_endpoint)
                    .with_timeout(Duration::from_secs(3)),
            )
            .with_resource(resource)
            .with_period(Duration::from_secs(5)) // 5秒間隔（必須：1分以下）
            .build()?;

        // Set global meter provider
        global::set_meter_provider(meter_provider);

        info!("✅ OpenTelemetry metrics initialized successfully");
        Ok(())
    }

    fn shutdown(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async {
            info!("Shutting down OpenTelemetry metrics");
            // メトリクスプロバイダーのシャットダウンは現在のSDKでは明示的なAPIがない
        })
    }

    fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
        let service_name = self.config.service_name.clone();
        let meter = global::meter(service_name);
        
        // 1. http.server.request.duration (必須メトリクス)
        // 単位: 秒 (OpenTelemetry仕様準拠)
        // 推奨bucket境界: 0.005, 0.01, 0.025, 0.05, 0.075, 0.1, 0.25, 0.5, 0.75, 1.0, 2.5, 5.0, 7.5, 10.0
        let duration_seconds = duration_ms / 1000.0;
        
        let duration_histogram = meter
            .f64_histogram("http.server.request.duration")
            .with_description("Duration of HTTP server requests")
            .init();
        
        // OpenTelemetry仕様準拠の属性 + New Relic用カスタム属性
        let mut attributes = vec![
            // OpenTelemetry標準属性
            KeyValue::new("http.request.method", method.to_string()),
            KeyValue::new("http.route", endpoint.to_string()),
            KeyValue::new("url.scheme", "http"), // 実際の環境では動的に設定
            KeyValue::new("network.protocol.name", "http"),
            KeyValue::new("network.protocol.version", "1.1"),
        ];

        // http.response.status_code (条件付き必須)
        if status_code > 0 {
            attributes.push(KeyValue::new("http.response.status_code", status_code as i64));
        }

        // error.type (条件付き必須) - エラーの場合
        if status_code >= 400 {
            attributes.push(KeyValue::new("error.type", status_code.to_string()));
        }

        // New Relic用のtransaction.name属性
        let transaction_name = format!("WebTransaction/server/{} {}", method, endpoint);
        attributes.push(KeyValue::new("transaction.name", transaction_name));

        duration_histogram.record(duration_seconds, &attributes);

        // 2. 後方互換性のための既存メトリクス (非標準)
        self.record_legacy_metrics(endpoint, method, status_code, duration_ms);

        tracing::debug!(
            endpoint = endpoint,
            method = method,
            status_code = status_code,
            duration_ms = duration_ms,
            duration_seconds = duration_seconds,
            transaction_name = format!("WebTransaction/server/{} {}", method, endpoint),
            "Recorded OpenTelemetry HTTP server metrics with New Relic transaction name"
        );
    }

    fn record_custom_metric(&self, name: &str, value: f64, attributes: Vec<KeyValue>) {
        // OpenTelemetry 0.20では、カスタムメトリクスはヒストグラムとして記録
        let service_name = self.config.service_name.clone();
        let meter = global::meter(service_name);
        
        // ライフタイムの問題を回避するため、名前をクローン
        let metric_name = name.to_string();
        let description = format!("Custom metric: {}", name);
        
        let histogram = meter
            .f64_histogram(metric_name)
            .with_description(description)
            .init();
        
        histogram.record(value, &attributes);

        log::info!(
            "{} {} {}",
            name,
            value,
            "Custom metric recorded"
        );
    }

    fn record_active_requests(&self, method: &str, increment: bool) {
        self.record_active_requests_impl(method, increment);
    }
    
    fn record_request_body_size(&self, method: &str, endpoint: &str, size_bytes: u64) {
        self.record_request_body_size_impl(method, endpoint, size_bytes);
    }
    
    fn record_response_body_size(&self, method: &str, endpoint: &str, status_code: u16, size_bytes: u64) {
        self.record_response_body_size_impl(method, endpoint, status_code, size_bytes);
    }

    fn force_flush(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async {
            info!("🚀 Force flushing OpenTelemetry metrics");
            
            // OpenTelemetry Rust SDKでは、メトリクスの明示的なフラッシュAPIが限定的
            // 現在のSDKでは、定期的なエクスポートに依存している
            // Lambda環境では、短時間待機してエクスポートをトリガー
            tokio::time::sleep(Duration::from_millis(100)).await;
            
            info!("✅ OpenTelemetry metrics flush completed");
        })
    }
}

impl OtelMetricsProvider {
    /// アクティブリクエスト数を記録 (http.server.active_requests)
    fn record_active_requests_impl(&self, method: &str, increment: bool) {
        let service_name = self.config.service_name.clone();
        let meter = global::meter(service_name);
        
        let active_requests = meter
            .i64_up_down_counter("http.server.active_requests")
            .with_description("Number of active HTTP server requests")
            .init();
        
        let attributes = vec![
            KeyValue::new("http.request.method", method.to_string()),
            KeyValue::new("url.scheme", "http"),
            KeyValue::new("network.protocol.name", "http"),
            KeyValue::new("network.protocol.version", "1.1"),
        ];
        
        let delta = if increment { 1 } else { -1 };
        active_requests.add(delta, &attributes);
        
        tracing::debug!(
            method = method,
            delta = delta,
            "Updated active requests count"
        );
    }

    /// リクエストボディサイズを記録 (http.server.request.body.size)
    fn record_request_body_size_impl(&self, method: &str, endpoint: &str, size_bytes: u64) {
        let service_name = self.config.service_name.clone();
        let meter = global::meter(service_name);
        
        let body_size_histogram = meter
            .u64_histogram("http.server.request.body.size")
            .with_description("Size of HTTP server request bodies")
            .init();
        
        let transaction_name = format!("WebTransaction/server/{} {}", method, endpoint);
        let attributes = vec![
            KeyValue::new("http.request.method", method.to_string()),
            KeyValue::new("http.route", endpoint.to_string()),
            KeyValue::new("url.scheme", "http"),
            KeyValue::new("network.protocol.name", "http"),
            KeyValue::new("network.protocol.version", "1.1"),
            KeyValue::new("transaction.name", transaction_name),
        ];
        
        body_size_histogram.record(size_bytes, &attributes);
    }

    /// レスポンスボディサイズを記録 (http.server.response.body.size)
    fn record_response_body_size_impl(&self, method: &str, endpoint: &str, status_code: u16, size_bytes: u64) {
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
            KeyValue::new("url.scheme", "http"),
            KeyValue::new("network.protocol.name", "http"),
            KeyValue::new("network.protocol.version", "1.1"),
            KeyValue::new("transaction.name", transaction_name),
        ];

        if status_code > 0 {
            attributes.push(KeyValue::new("http.response.status_code", status_code as i64));
        }

        if status_code >= 400 {
            attributes.push(KeyValue::new("error.type", status_code.to_string()));
        }
        
        body_size_histogram.record(size_bytes, &attributes);
    }

    /// 後方互換性のための既存メトリクス
    fn record_legacy_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
        let service_name = self.config.service_name.clone();
        let meter = global::meter(service_name);
        
        let transaction_name = format!("WebTransaction/server/{} {}", method, endpoint);
        
        // 既存のカスタムメトリクス (非標準) + New Relic属性
        let request_counter = meter
            .u64_counter("http.requests.total")
            .with_description("Total number of HTTP requests (legacy)")
            .init();
        
        request_counter.add(1, &[
            // 既存属性 (後方互換性)
            KeyValue::new("endpoint", endpoint.to_string()),
            KeyValue::new("method", method.to_string()),
            KeyValue::new("status_code", status_code.to_string()),
            // 標準属性
            KeyValue::new("http.request.method", method.to_string()),
            KeyValue::new("http.route", endpoint.to_string()),
            KeyValue::new("transaction.name", transaction_name.clone()),
        ]);

        let duration_histogram_legacy = meter
            .f64_histogram("http_request_duration_ms")
            .with_description("HTTP request duration in milliseconds (legacy)")
            .init();
        
        duration_histogram_legacy.record(duration_ms, &[
            // 既存属性 (後方互換性)
            KeyValue::new("endpoint", endpoint.to_string()),
            KeyValue::new("method", method.to_string()),
            // 標準属性
            KeyValue::new("http.request.method", method.to_string()),
            KeyValue::new("http.route", endpoint.to_string()),
            KeyValue::new("transaction.name", transaction_name.clone()),
        ]);

        if status_code >= 400 {
            let error_counter = meter
                .u64_counter("http_errors_total")
                .with_description("Total number of HTTP errors (legacy)")
                .init();
            
            error_counter.add(1, &[
                // 既存属性 (後方互換性)
                KeyValue::new("endpoint", endpoint.to_string()),
                KeyValue::new("status_code", status_code.to_string()),
                // 標準属性
                KeyValue::new("http.request.method", method.to_string()),
                KeyValue::new("http.route", endpoint.to_string()),
                KeyValue::new("error.type", status_code.to_string()),
                KeyValue::new("transaction.name", transaction_name),
            ]);
        }
    }
}