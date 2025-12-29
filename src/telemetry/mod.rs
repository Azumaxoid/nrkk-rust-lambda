pub mod init;
pub mod metrics;
pub mod tracing_helpers;
pub mod traits;
pub mod providers;
pub mod processors;
pub mod factory;
pub mod manager;

// 新しいAPIのエクスポート
pub use manager::{TelemetryManager, TelemetryConfig};

// 既存のAPIも維持（後方互換性）
pub use init::{init_telemetry, shutdown_telemetry};
pub use metrics::record_request_metrics;
pub use tracing_helpers::{record_error_in_span, record_http_request, record_user_info, record_custom_metric};
pub use traits::{MetricsProvider, TracingProvider, LoggingProvider};
pub use factory::{TelemetryFactory, TelemetryType};
pub use processors::{TransactionNameLayer, TransactionName};