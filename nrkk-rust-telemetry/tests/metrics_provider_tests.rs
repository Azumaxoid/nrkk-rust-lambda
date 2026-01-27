//! メトリクスプロバイダーのテスト

use nrkk_rust_telemetry::{TelemetryConfig, TelemetryFactory, EnvironmentType};
use opentelemetry::KeyValue;

#[tokio::test]
async fn test_standard_metrics_provider_creation() {
    let config = TelemetryConfig::builder()
        .service_name("test-service")
        .build()
        .expect("Failed to create config");

    let provider = TelemetryFactory::create_metrics_provider(EnvironmentType::Standard, &config);
    
    // Test initialization
    let result = provider.init().await;
    assert!(result.is_ok(), "Standard metrics provider should initialize successfully");
    
    // Test metrics recording
    provider.record_request_metrics("/test", "GET", 200, 123.45, None);
    provider.record_custom_metric("test_metric", 42.0, vec![KeyValue::new("key", "value")]);
    provider.record_active_requests("POST", true);
    provider.record_body_size("/test", "POST", 1024, 2048);
    
    // Test shutdown
    let result = provider.shutdown().await;
    assert!(result.is_ok(), "Standard metrics provider should shutdown successfully");
}

#[tokio::test]
async fn test_lambda_metrics_provider_creation() {
    let config = TelemetryConfig::builder()
        .service_name("test-lambda-service")
        .build()
        .expect("Failed to create config");

    let provider = TelemetryFactory::create_metrics_provider(EnvironmentType::Lambda, &config);
    
    // Test initialization
    let result = provider.init().await;
    assert!(result.is_ok(), "Lambda metrics provider should initialize successfully");
    
    // Test metrics recording
    provider.record_request_metrics("/lambda-test", "POST", 201, 67.89, None);
    provider.record_custom_metric("lambda_metric", 100.0, vec![
        KeyValue::new("custom", "value")
    ]);
    provider.record_active_requests("GET", false);
    provider.record_body_size("/lambda-test", "POST", 512, 1024);
    
    // Test force flush (important for Lambda)
    let result = provider.force_flush().await;
    assert!(result.is_ok(), "Lambda metrics provider should force flush successfully");
    
    // Test shutdown
    let result = provider.shutdown().await;
    assert!(result.is_ok(), "Lambda metrics provider should shutdown successfully");
}

#[tokio::test]
async fn test_metrics_provider_error_handling() {
    let config = TelemetryConfig::builder()
        .service_name("test-error-service")
        .build()
        .expect("Failed to create config");

    let provider = TelemetryFactory::create_metrics_provider(EnvironmentType::Standard, &config);
    
    // Test that operations don't panic with edge case values
    provider.record_request_metrics("", "", 0, 0.0, None);
    provider.record_custom_metric("", f64::NAN, vec![]);
    provider.record_active_requests("", true);
    provider.record_active_requests("", false);
    provider.record_body_size("", "", 0, 0);
    
    // Multiple shutdowns should not cause issues
    let _ = provider.shutdown().await;
    let result = provider.shutdown().await;
    assert!(result.is_ok(), "Multiple shutdowns should be handled gracefully");
}

#[tokio::test]
async fn test_comprehensive_metrics_recording() {
    let config = TelemetryConfig::builder()
        .service_name("test-comprehensive-metrics")
        .build()
        .expect("Failed to create config");

    let provider = TelemetryFactory::create_metrics_provider(EnvironmentType::Standard, &config);
    
    // Initialize
    let result = provider.init().await;
    assert!(result.is_ok(), "Provider should initialize successfully");
    
    // Test all metric types
    
    // HTTP request metrics
    provider.record_request_metrics("/api/users", "GET", 200, 150.5, None);
    provider.record_request_metrics("/api/posts", "POST", 201, 89.3, None);
    // Test error case with error information
    let test_error = std::io::Error::new(std::io::ErrorKind::Other, "Test error");
    provider.record_request_metrics("/api/error", "GET", 500, 1200.0, Some(&test_error));
    
    // Custom metrics
    provider.record_custom_metric("business_metric", 42.0, vec![
        KeyValue::new("department", "engineering"),
        KeyValue::new("team", "backend")
    ]);
    provider.record_custom_metric("performance_score", 95.5, vec![]);
    
    // Active requests tracking
    provider.record_active_requests("GET", true);  // increment
    provider.record_active_requests("POST", true); // increment
    provider.record_active_requests("GET", false); // decrement
    
    // Body size metrics
    provider.record_body_size("/api/upload", "POST", 5120, 256);
    provider.record_body_size("/api/download", "GET", 0, 10240);
    
    // Test shutdown
    let result = provider.shutdown().await;
    assert!(result.is_ok(), "Provider should shutdown successfully");
}

#[tokio::test]
async fn test_lambda_specific_metrics() {
    let config = TelemetryConfig::builder()
        .service_name("test-lambda-specific")
        .build()
        .expect("Failed to create config");

    let provider = TelemetryFactory::create_metrics_provider(EnvironmentType::Lambda, &config);
    
    // Initialize
    let result = provider.init().await;
    assert!(result.is_ok(), "Lambda provider should initialize successfully");
    
    // Test Lambda-specific scenarios
    
    // Cold start simulation
    provider.record_request_metrics("/handler", "POST", 200, 2500.0, None); // Cold start - longer duration
    provider.record_custom_metric("cold_start", 1.0, vec![
        KeyValue::new("function_name", "my-lambda"),
        KeyValue::new("runtime", "rust")
    ]);
    
    // Warm invocation
    provider.record_request_metrics("/handler", "POST", 200, 50.0, None); // Warm - faster
    provider.record_custom_metric("warm_invocation", 1.0, vec![
        KeyValue::new("function_name", "my-lambda")
    ]);
    
    // Lambda memory usage
    provider.record_custom_metric("memory_used_mb", 128.5, vec![
        KeyValue::new("memory_limit", "256")
    ]);
    
    // Test immediate flush (critical for Lambda)
    let result = provider.force_flush().await;
    assert!(result.is_ok(), "Lambda provider should force flush successfully");
    
    let result = provider.shutdown().await;
    assert!(result.is_ok(), "Lambda provider should shutdown successfully");
}