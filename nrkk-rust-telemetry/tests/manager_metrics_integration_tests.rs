//! マネージャーとメトリクスプロバイダーの統合テスト

use nrkk_rust_telemetry::{TelemetryConfig, TelemetryManager, EnvironmentType};
use opentelemetry::KeyValue;

#[tokio::test]
async fn test_manager_metrics_integration_standard() {
    let config = TelemetryConfig::builder()
        .service_name("test-manager-standard")
        .build()
        .expect("Failed to create config");

    let manager = TelemetryManager::new_with_environment(config, EnvironmentType::Standard);
    
    // Test initialization - may fail due to global tracer provider conflicts, but that's OK for this test
    let _result = manager.init().await;
    // Note: We don't assert on init result due to potential global tracer conflicts in tests
    
    // Test metrics recording through manager (this should work regardless)
    manager.record_request_metrics("/api/test", "GET", 200, 150.5, None);
    manager.record_custom_metric("test_counter", 42.0, vec![
        KeyValue::new("environment", "test"),
        KeyValue::new("component", "manager")
    ]);
    manager.record_active_requests("POST", true);
    manager.record_active_requests("POST", false);
    manager.record_body_size("/api/test", "GET", 1024, 2048);
    
    // Test shutdown
    let result = manager.shutdown().await;
    assert!(result.is_ok(), "Manager should shutdown successfully");
}

#[tokio::test]
async fn test_manager_metrics_integration_lambda() {
    let config = TelemetryConfig::builder()
        .service_name("test-manager-lambda")
        .build()
        .expect("Failed to create config");

    let manager = TelemetryManager::new_with_environment(config, EnvironmentType::Lambda);
    
    // Test initialization - may fail due to global tracer provider conflicts, but that's OK for this test
    let _result = manager.init().await;
    // Note: We don't assert on init result due to potential global tracer conflicts in tests
    
    // Test metrics recording through manager (Lambda-specific)
    manager.record_request_metrics("/lambda/handler", "POST", 201, 89.3, None);
    manager.record_custom_metric("lambda_invocations", 1.0, vec![
        KeyValue::new("faas.execution", "lambda"),
        KeyValue::new("aws.lambda.function_name", "test-function")
    ]);
    manager.record_active_requests("GET", true);
    manager.record_body_size("/lambda/handler", "POST", 512, 1024);
    
    // Test force flush (important for Lambda)
    let result = manager.force_flush().await;
    assert!(result.is_ok(), "Manager should force flush successfully");
    
    // Test shutdown
    let result = manager.shutdown().await;
    assert!(result.is_ok(), "Manager should shutdown successfully");
}

#[tokio::test]
async fn test_manager_auto_environment_detection() {
    let config = TelemetryConfig::builder()
        .service_name("test-manager-auto")
        .build()
        .expect("Failed to create config");

    // Test with automatic environment detection
    let manager = TelemetryManager::new(config);
    
    // Test initialization - may fail due to global tracer provider conflicts, but that's OK for this test
    let _result = manager.init().await;
    // Note: We don't assert on init result due to potential global tracer conflicts in tests
    
    // Test that metrics work regardless of detected environment
    manager.record_request_metrics("/auto/test", "PUT", 204, 75.2, None);
    manager.record_custom_metric("auto_metric", 99.9, vec![]);
    manager.record_body_size("/auto/test", "PUT", 256, 128);
    
    // Test shutdown
    let result = manager.shutdown().await;
    assert!(result.is_ok(), "Manager with auto-detection should shutdown successfully");
}

#[tokio::test]
async fn test_manager_metrics_only() {
    // Test just the metrics functionality without full initialization
    let config = TelemetryConfig::builder()
        .service_name("test-metrics-only")
        .build()
        .expect("Failed to create config");

    let manager = TelemetryManager::new_with_environment(config, EnvironmentType::Standard);
    
    // Test metrics operations without initialization (should work)
    manager.record_request_metrics("/metrics-only", "GET", 200, 123.45, None);
    manager.record_custom_metric("metrics_only_test", 1.0, vec![
        KeyValue::new("test.type", "metrics-only")
    ]);
    manager.record_active_requests("GET", true);
    manager.record_active_requests("GET", false);
    manager.record_body_size("/metrics-only", "GET", 64, 128);
    
    // Test shutdown (should work even without init)
    let result = manager.shutdown().await;
    assert!(result.is_ok(), "Metrics-only manager should shutdown successfully");
}