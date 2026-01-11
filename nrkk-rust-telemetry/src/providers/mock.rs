//! テスト用モックプロバイダー

use async_trait::async_trait;
use opentelemetry::KeyValue;
use crate::error::TelemetryError;
use crate::providers::{SpanProvider, MetricsProvider, LoggingProvider};

/// モックSpanプロバイダー
#[derive(Debug)]
pub struct MockSpanProvider;

#[async_trait]
impl SpanProvider for MockSpanProvider {
    async fn init(&self) -> Result<(), TelemetryError> {
        Ok(())
    }
    
    async fn shutdown(&self) -> Result<(), TelemetryError> {
        Ok(())
    }
    
    fn create_span(&self, name: &str, _attributes: Option<Vec<KeyValue>>) -> crate::providers::span::SpanGuard {
        // Create a mock span using tracing
        let span = tracing::info_span!("mock_span", span.name = name);
        crate::providers::span::SpanGuard::new(span)
    }
    
    fn create_async_span(&self, name: &str, _attributes: Option<Vec<KeyValue>>) -> crate::providers::span::AsyncSpanGuard {
        // Create a mock async span using tracing
        let span = tracing::info_span!("mock_async_span", span.name = name);
        crate::providers::span::AsyncSpanGuard::new(span)
    }
    
    fn current_span(&self) -> Option<tracing::Span> {
        let current = tracing::Span::current();
        if current.is_disabled() {
            None
        } else {
            Some(current)
        }
    }
    
    fn record_error_in_span(&self, _error: &dyn std::error::Error) {
        // モック実装
    }
    
    fn record_http_request(&self, _method: &str, _path: &str, _status_code: u16) {
        // モック実装
    }
    
    fn record_user_info(&self, _user_id: &str, _tenant_id: &str) {
        // モック実装
    }
}

/// モックメトリクスプロバイダー
#[derive(Debug)]
pub struct MockMetricsProvider;

#[async_trait]
impl MetricsProvider for MockMetricsProvider {
    async fn init(&self) -> Result<(), TelemetryError> {
        Ok(())
    }
    
    async fn shutdown(&self) -> Result<(), TelemetryError> {
        Ok(())
    }
    
    async fn force_flush(&self) -> Result<(), TelemetryError> {
        Ok(())
    }
    
    fn record_request_metrics(&self, _endpoint: &str, _method: &str, _status_code: u16, _duration_ms: f64) {
        // モック実装
    }
    
    fn record_custom_metric(&self, _name: &str, _value: f64, _attributes: Vec<KeyValue>) {
        // モック実装
    }
    
    fn record_active_requests(&self, _method: &str, _increment: bool) {
        // モック実装
    }
    
    fn record_body_size(&self, _endpoint: &str, _method: &str, _request_size: u64, _response_size: u64) {
        // モック実装
    }
}

/// モックログプロバイダー
#[derive(Debug)]
pub struct MockLoggingProvider;

#[async_trait]
impl LoggingProvider for MockLoggingProvider {
    async fn init(&self) -> Result<(), TelemetryError> {
        Ok(())
    }
    
    async fn shutdown(&self) -> Result<(), TelemetryError> {
        Ok(())
    }
    
    async fn force_flush(&self) -> Result<(), TelemetryError> {
        Ok(())
    }
    
    fn log_info(&self, _message: &str) {
        // モック実装
    }
    
    fn log_error(&self, _message: &str) {
        // モック実装
    }
    
    fn log_debug(&self, _message: &str) {
        // モック実装
    }
}