/// Trace ID Writer Extension
/// 
/// This module provides a custom io::Write wrapper that automatically adds
/// trace.id and span.id to JSON log output written to stdout/stderr.
/// 
/// The writer intercepts JSON log lines, parses them, adds trace context
/// from the current OpenTelemetry span, and outputs the enhanced JSON.
/// This ensures that console logs include trace correlation information.

use opentelemetry::trace::TraceContextExt;
use tracing_opentelemetry::OpenTelemetrySpanExt;
use std::io;

/// Custom Writer that adds trace information
pub struct TraceIdWriter<W> {
    inner: W,
}

impl<W> TraceIdWriter<W> {
    pub fn new(inner: W) -> Self {
        Self { inner }
    }
}

impl<W: io::Write> io::Write for TraceIdWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // Parse JSON logs and add trace information
        if let Ok(log_str) = std::str::from_utf8(buf) {
            let trimmed = log_str.trim();
            if trimmed.starts_with('{') && trimmed.ends_with('}') {
                // Get trace information from current span
                let current_span = tracing::Span::current();
                let otel_context = current_span.context();
                let span_ref = otel_context.span();
                let span_context = span_ref.span_context();
                
                if span_context.is_valid() {
                    let trace_id = format!("{:032x}", span_context.trace_id());
                    let span_id = format!("{:016x}", span_context.span_id());
                    
                    // Safely parse and modify JSON
                    if let Ok(mut json_value) = serde_json::from_str::<serde_json::Value>(trimmed) {
                        if let Some(obj) = json_value.as_object_mut() {
                            obj.insert("trace.id".to_string(), serde_json::Value::String(trace_id));
                            obj.insert("span.id".to_string(), serde_json::Value::String(span_id));
                            
                            if let Ok(modified_json) = serde_json::to_string(&json_value) {
                                let mut output = modified_json;
                                output.push('\n');
                                self.inner.write_all(output.as_bytes())?;
                                // Return original buffer size (important: prevents panic)
                                return Ok(buf.len());
                            }
                        }
                    }
                }
            }
        }
        
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}