// Export telemetry modules
pub mod init;
pub mod metrics;
pub mod tracing_helpers;
pub mod factory;
pub mod manager;
pub mod traits;
pub mod providers;
pub mod extensions;
pub mod compat; // 後方互換性レイヤーを追加

#[cfg(test)]
mod compat_tests;

// Re-export main components
pub use manager::{TelemetryManager, TelemetryConfig};
pub use factory::{TelemetryFactory, TelemetryType};
pub use traits::{MetricsProvider, TracingProvider, LoggingProvider};

// Re-export backward compatibility layer
pub use compat::CompatTelemetryManager;

// Maintain existing API (backward compatibility)
pub use init::{init_telemetry, shutdown_telemetry};
pub use metrics::record_request_metrics;
pub use tracing_helpers::{record_error_in_span, record_http_request, record_user_info, record_custom_metric};

// Re-export procedural macros
pub use nrkk_telemetry_macros::{instrument_handler, http_error_span, metrics_instrument, auto_error_handler};

// Re-export OpenTelemetry components for external use
pub use opentelemetry::{global, KeyValue};
pub use opentelemetry_api;
pub use opentelemetry_sdk;

/// Automatic span generation macro for HTTP handlers
#[macro_export]
macro_rules! http_span {
    (
        route = $route:expr,
        method = $method:expr,
        name = $name:expr
    ) => {
        tracing::instrument(
            name = $name,
            fields(
                http.method = $method,
                http.route = $route,
                user.id = tracing::field::Empty,
                tenant.id = tracing::field::Empty,
                action = tracing::field::Empty,
                http.response.status_code = tracing::field::Empty,
                duration_ms = tracing::field::Empty,
                result = tracing::field::Empty,
                error = tracing::field::Empty,
                error.message = tracing::field::Empty,
                error.type = tracing::field::Empty
            )
        )
    };
}

/// Helper macro for recording errors
#[macro_export]
macro_rules! record_http_error {
    ($span:expr, $status_code:expr, $error_type:expr, $error_message:expr) => {
        $span.record("http.response.status_code", $status_code);
        $span.record("error", true);
        $span.record("error.message", $error_message);
        $span.record("error.type", $error_type);
        $span.record("result", "error");
        
        tracing::error!("🔴 Error recorded: {} ({})", $error_message, $error_type);
    };
}

/// Helper macro for recording success
#[macro_export]
macro_rules! record_http_success {
    ($span:expr, $duration_ms:expr) => {
        $span.record("http.response.status_code", "200");
        $span.record("duration_ms", $duration_ms as f64);
        $span.record("result", "success");
    };
}

/// Helper macro for recording request information
#[macro_export]
macro_rules! record_request_info {
    ($span:expr, $request:expr) => {
        $span.record("user.id", $request.user_id.as_str());
        $span.record("tenant.id", $request.tenant_id.as_str());
        $span.record("action", $request.action.as_str());
    };
}

/// Macro for logging function start and end
#[macro_export]
macro_rules! log_trace {
    (
        $(#[$attr:meta])*
        $vis:vis fn $name:ident($($param:ident: $param_type:ty),*) -> $ret:ty $body:block
    ) => {
        $(#[$attr])*
        $vis fn $name($($param: $param_type),*) -> $ret {
            log::info!("🚀 [START] {}", stringify!($name));
            
            struct FunctionTraceGuard {
                func_name: &'static str,
            }
            
            impl Drop for FunctionTraceGuard {
                fn drop(&mut self) {
                    log::info!("🏁 [END] {}", self.func_name);
                }
            }
            
            let _guard = FunctionTraceGuard { func_name: stringify!($name) };
            $body
        }
    };
}