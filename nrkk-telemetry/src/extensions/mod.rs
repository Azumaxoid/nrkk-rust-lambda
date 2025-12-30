/// Telemetry extensions for tracing and logging
/// 
/// This module contains custom extensions that enhance the telemetry functionality:
/// - `OtelLogLayer`: A tracing-subscriber Layer that sends logs to OpenTelemetry with trace context
/// - `TraceIdWriter`: A custom io::Write wrapper that adds trace.id and span.id to JSON logs

pub mod otel_log_layer;
pub mod trace_id_writer;

pub use otel_log_layer::OtelLogLayer;
pub use trace_id_writer::TraceIdWriter;