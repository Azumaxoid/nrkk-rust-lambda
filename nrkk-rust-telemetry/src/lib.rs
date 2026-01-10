//! nrkk-rust-telemetry
//! 
//! OpenTelemetry 0.31.0ベースのテレメトリライブラリ

pub mod config;
pub mod error;
pub mod factory;
pub mod manager;
pub mod providers;

// Re-export main types
pub use config::TelemetryConfig;
pub use error::TelemetryError;
pub use factory::{TelemetryFactory, EnvironmentType};
pub use manager::TelemetryManager;
pub use providers::{SpanProvider, StandardSpanProvider, LambdaSpanProvider, MetricsProvider, LoggingProvider, SpanGuard, AsyncSpanGuard};

#[cfg(feature = "lambda")]
pub use manager::LambdaSpanGuard;

// Re-export OpenTelemetry types for convenience
pub use opentelemetry::KeyValue;
pub use opentelemetry::trace::{Span, Tracer, TracerProvider};
pub use opentelemetry::metrics::{Counter, Histogram, Meter, MeterProvider};

/// Result type for telemetry operations
pub type Result<T> = std::result::Result<T, TelemetryError>;