use crate::telemetry::traits::TracingProvider;
use crate::telemetry::manager::TelemetryConfig;
use crate::telemetry::processors::TransactionNameLayer;
use opentelemetry::{global, KeyValue};
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_sdk::{
    trace::{self, RandomIdGenerator, Sampler},
    Resource,
};
use opentelemetry_semantic_conventions as semcov;
use std::time::Duration;
use std::future::Future;
use std::pin::Pin;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter, Registry};
use log::info;

/// OpenTelemetryを使用したトレーシング実装
pub struct OtelTracingProvider {
    config: TelemetryConfig,
}

impl OtelTracingProvider {
    pub fn new(config: TelemetryConfig) -> Self {
        Self {
            config,
        }
    }
}

impl TracingProvider for OtelTracingProvider {
    fn init(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        info!("Initializing OpenTelemetry tracing with service: {}, endpoint: {}", 
              self.config.service_name, self.config.otel_endpoint);

        // リソース情報を設定
        let resource = Resource::new(vec![
            KeyValue::new(semcov::resource::SERVICE_NAME, self.config.service_name.clone()),
            KeyValue::new(semcov::resource::SERVICE_VERSION, self.config.service_version.clone()),
            KeyValue::new("deployment.environment", self.config.environment.clone()),
        ]);

        // トレーシングパイプラインを設定
        let tracer = opentelemetry_otlp::new_pipeline()
            .tracing()
            .with_exporter(
                opentelemetry_otlp::new_exporter()
                    .tonic()
                    .with_endpoint(&self.config.otel_endpoint)
                    .with_timeout(Duration::from_secs(3)),
            )
            .with_trace_config(
                trace::config()
                    .with_sampler(Sampler::AlwaysOn)
                    .with_id_generator(RandomIdGenerator::default())
                    .with_max_events_per_span(64)
                    .with_max_attributes_per_span(16)
                    .with_resource(resource),
            )
            .install_batch(opentelemetry_sdk::runtime::Tokio)?;

        // tracing-subscriberを設定
        let telemetry_layer = tracing_opentelemetry::layer()
            .with_tracer(tracer);

        let transaction_layer = TransactionNameLayer::new();

        let env_filter = EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| {
                EnvFilter::new("info")
                    .add_directive("tracing::instrument=off".parse().unwrap())
            });

        Registry::default()
            .with(env_filter)
            .with(
                tracing_subscriber::fmt::layer()
                    .with_target(false)
                    .with_thread_ids(true)
                    .with_thread_names(true)
                    .json()
            )
            .with(transaction_layer)
            .with(telemetry_layer)
            .init();

        info!("✅ OpenTelemetry tracing initialized successfully");
        Ok(())
    }

    fn shutdown(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async {
            info!("Shutting down OpenTelemetry tracing");
            global::shutdown_tracer_provider();
        })
    }

    fn record_error_in_span(&self, error: &dyn std::error::Error) {
        let span = tracing::Span::current();
        span.record("error", true);
        span.record("error.message", &error.to_string());
        span.record("error.type", &format!("{:?}", error));
    }

    fn record_http_request(&self, method: &str, path: &str, status_code: u16) {
        let span = tracing::Span::current();
        span.record("http.method", method);
        span.record("http.route", path);
        span.record("http.response.status_code", status_code);
    }

    fn record_user_info(&self, user_id: &str, tenant_id: &str) {
        let span = tracing::Span::current();
        span.record("user.id", user_id);
        span.record("tenant.id", tenant_id);
    }
}