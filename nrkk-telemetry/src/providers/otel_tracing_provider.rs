use crate::traits::TracingProvider;
use crate::manager::TelemetryConfig;
use crate::extensions::{OtelLogLayer, TraceIdWriter};
use opentelemetry::{global, KeyValue};
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_sdk::{
    trace::{self, RandomIdGenerator, Sampler},
    logs::{Config, LoggerProvider as SdkLoggerProvider},
    Resource,
};
use opentelemetry_semantic_conventions as semcov;
use std::time::Duration;
use std::future::Future;
use std::pin::Pin;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter, Registry};
use tracing_subscriber::fmt::time::UtcTime;
use log::info;

/// OpenTelemetry tracing implementation
pub struct OtelTracingProvider {
    config: TelemetryConfig,
    #[allow(dead_code)]
    logger_provider: Option<SdkLoggerProvider>,
}

impl OtelTracingProvider {
    pub fn new(config: TelemetryConfig) -> Self {
        Self {
            config,
            logger_provider: None,
        }
    }
}

impl TracingProvider for OtelTracingProvider {
    fn init(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        info!("Initializing OpenTelemetry tracing with service: {}, endpoint: {}", 
              self.config.service_name, self.config.otel_endpoint);

        // Set resource information
        let resource = Resource::new(vec![
            KeyValue::new(semcov::resource::SERVICE_NAME, self.config.service_name.clone()),
            KeyValue::new(semcov::resource::SERVICE_VERSION, self.config.service_version.clone()),
            KeyValue::new("deployment.environment", self.config.environment.clone()),
        ]);

        // Log provider configuration (with trace context)
        let export_config = opentelemetry_otlp::ExportConfig {
            endpoint: self.config.otel_endpoint.clone(),
            timeout: Duration::from_secs(3),
            ..Default::default()
        };
        let tonic_config = opentelemetry_otlp::TonicConfig::default();
        let log_exporter = opentelemetry_otlp::LogExporter::new_tonic(export_config, tonic_config)?;

        let logger_provider = SdkLoggerProvider::builder()
            .with_config(
                Config::default()
                    .with_resource(resource.clone())
            )
            .with_batch_exporter(log_exporter, opentelemetry_sdk::runtime::Tokio)
            .build();

        // Set global log provider
        global::set_logger_provider(logger_provider.clone());

        // Set up tracing pipeline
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

        // Configure tracing-subscriber
        let telemetry_layer = tracing_opentelemetry::layer()
            .with_tracer(tracer);

        // Custom OpenTelemetry log layer (properly sets trace context)
        let otel_log_layer = OtelLogLayer::new(&logger_provider);

        let env_filter = EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| {
                EnvFilter::new("info")
                    .add_directive("tracing::instrument=off".parse().unwrap())
            });

        // Custom Writer that adds trace information
        let fmt_layer = tracing_subscriber::fmt::layer()
            .with_target(true)
            .with_thread_ids(true)
            .with_thread_names(true)
            .with_file(true)
            .with_line_number(true)
            .json()
            .with_timer(UtcTime::rfc_3339())
            .with_writer(|| TraceIdWriter::new(std::io::stdout()));

        Registry::default()
            .with(env_filter)
            .with(fmt_layer)
            .with(telemetry_layer)
            .with(otel_log_layer)
            .try_init()
            .map_err(|e| format!("Failed to initialize tracing subscriber: {}", e))?;

        info!("✅ OpenTelemetry tracing initialized successfully");
        Ok(())
    }

    fn shutdown(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async {
            info!("Shutting down OpenTelemetry tracing");
            global::shutdown_tracer_provider();
            global::shutdown_logger_provider();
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