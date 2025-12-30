/// OpenTelemetry Log Layer Extension
/// 
/// This module provides a custom tracing-subscriber Layer that sends log events
/// to OpenTelemetry with proper trace context (trace.id and span.id).
/// 
/// The layer automatically extracts trace context from the current span and
/// includes it in the OpenTelemetry log records, enabling correlation between
/// logs and traces in observability platforms like New Relic.

use opentelemetry::{trace::TraceContextExt};
use opentelemetry::logs::{Logger, LogRecord, TraceContext, LoggerProvider};
use opentelemetry_sdk::logs::LoggerProvider as SdkLoggerProvider;
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_opentelemetry::OpenTelemetrySpanExt;

/// Custom layer that properly sets trace context in OpenTelemetry logs
pub struct OtelLogLayer {
    logger: Box<dyn Logger + Send + Sync>,
}

impl OtelLogLayer {
    pub fn new(logger_provider: &SdkLoggerProvider) -> Self {
        let logger = logger_provider.logger("tracing");
        Self {
            logger: Box::new(logger),
        }
    }
}

impl<S> Layer<S> for OtelLogLayer
where
    S: Subscriber + for<'lookup> tracing_subscriber::registry::LookupSpan<'lookup>,
{
    fn on_event(&self, event: &Event<'_>, _ctx: tracing_subscriber::layer::Context<'_, S>) {
        // Collect fields from the event
        let mut visitor = LogFieldVisitor::new();
        event.record(&mut visitor);
        
        // Create LogRecord
        let mut log_record = LogRecord::default();
        
        // Set message
        if let Some(message) = visitor.message {
            log_record.body = Some(message.into());
        }
        
        // Set severity
        log_record.severity_number = Some(opentelemetry::logs::Severity::Info);
        log_record.severity_text = Some("INFO".into());
        
        // Set timestamp
        log_record.timestamp = Some(std::time::SystemTime::now());
        
        // Set attributes
        let mut attributes = Vec::new();
        if let Some(target) = visitor.target {
            attributes.push((opentelemetry::Key::new("log.target"), target.into()));
        }
        if let Some(file) = visitor.file {
            attributes.push((opentelemetry::Key::new("log.file"), file.into()));
        }
        if let Some(line) = visitor.line {
            attributes.push((opentelemetry::Key::new("log.line"), line.to_string().into()));
        }
        if let Some(module_path) = visitor.module_path {
            attributes.push((opentelemetry::Key::new("log.module_path"), module_path.into()));
        }
        
        // Get trace information from current span
        let current_span = tracing::Span::current();
        let otel_context = current_span.context();
        let span_ref = otel_context.span();
        let span_context = span_ref.span_context();
        
        if span_context.is_valid() {
            // Set trace context (this is crucial!)
            log_record.trace_context = Some(TraceContext::from(span_context));
            
            // Also add as attributes
            let trace_id = format!("{:032x}", span_context.trace_id());
            let span_id = format!("{:016x}", span_context.span_id());
            attributes.push((opentelemetry::Key::new("trace.id"), trace_id.into()));
            attributes.push((opentelemetry::Key::new("span.id"), span_id.into()));
        }
        
        log_record.attributes = Some(attributes);
        
        // Send log
        self.logger.emit(log_record);
    }
}

/// Visitor to collect log fields
struct LogFieldVisitor {
    message: Option<String>,
    target: Option<String>,
    file: Option<String>,
    line: Option<u32>,
    module_path: Option<String>,
}

impl LogFieldVisitor {
    fn new() -> Self {
        Self {
            message: None,
            target: None,
            file: None,
            line: None,
            module_path: None,
        }
    }
}

impl tracing::field::Visit for LogFieldVisitor {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        match field.name() {
            "message" => self.message = Some(format!("{:?}", value).trim_matches('"').to_string()),
            "log.target" => self.target = Some(format!("{:?}", value).trim_matches('"').to_string()),
            "log.file" => self.file = Some(format!("{:?}", value).trim_matches('"').to_string()),
            "log.line" => {
                let line_str = format!("{:?}", value).trim_matches('"').to_string();
                if let Ok(line_num) = line_str.parse::<u32>() {
                    self.line = Some(line_num);
                }
            },
            "log.module_path" => self.module_path = Some(format!("{:?}", value).trim_matches('"').to_string()),
            _ => {}
        }
    }
}