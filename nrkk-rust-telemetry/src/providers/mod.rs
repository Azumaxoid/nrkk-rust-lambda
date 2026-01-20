//! テレメトリプロバイダーのトレイト定義

pub mod span;
pub mod metrics;

#[cfg(test)]
pub mod mock;

// Re-export traits
pub use span::{SpanProvider, StandardSpanProvider, LambdaSpanProvider, SpanGuard, AsyncSpanGuard};
pub use metrics::{MetricsProvider, StandardMetricsProvider, LambdaMetricsProvider};