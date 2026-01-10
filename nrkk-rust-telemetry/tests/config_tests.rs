//! 設定管理のテスト

use nrkk_rust_telemetry::*;
use std::time::Duration;

#[test]
fn test_default_config() {
    let config = TelemetryConfig::default();
    assert_eq!(config.service_name, "nrkk-rust-telemetry");
    assert_eq!(config.service_version, "0.1.0");
    assert_eq!(config.environment, "development");
    assert_eq!(config.otlp_endpoint, "http://localhost:4317");
}

#[test]
fn test_config_builder() {
    let config = TelemetryConfig::builder()
        .service_name("test-service")
        .service_version("1.0.0")
        .environment("production")
        .otlp_endpoint("https://api.newrelic.com/trace/v1")
        .export_timeout(Duration::from_secs(60))
        .build()
        .unwrap();

    assert_eq!(config.service_name, "test-service");
    assert_eq!(config.service_version, "1.0.0");
    assert_eq!(config.environment, "production");
    assert_eq!(config.otlp_endpoint, "https://api.newrelic.com/trace/v1");
    assert_eq!(config.export_timeout, Duration::from_secs(60));
}

#[test]
fn test_config_validation() {
    // 空のサービス名はエラー
    let result = TelemetryConfig::builder()
        .service_name("")
        .build();
    assert!(result.is_err());

    // 空のエンドポイントはエラー
    let result = TelemetryConfig::builder()
        .service_name("test")
        .otlp_endpoint("")
        .build();
    assert!(result.is_err());

    // ゼロタイムアウトはエラー
    let result = TelemetryConfig::builder()
        .service_name("test")
        .export_timeout(Duration::ZERO)
        .build();
    assert!(result.is_err());

    // ゼロバッチサイズはエラー
    let result = TelemetryConfig::builder()
        .service_name("test")
        .max_export_batch_size(0)
        .build();
    assert!(result.is_err());
}

#[cfg(test)]
mod property_tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        // Feature: otel-031-telemetry-rewrite, Property 10: 設定検証
        fn test_config_validation_property(
            service_name in "[a-zA-Z][a-zA-Z0-9_-]{2,30}",
            service_version in "[0-9]+\\.[0-9]+\\.[0-9]+",
            environment in "[a-zA-Z][a-zA-Z0-9_-]{2,20}",
            timeout_secs in 1u64..3600u64,
            batch_size in 1usize..10000usize
        ) {
            // 有効な設定は受け入れられる
            let config = TelemetryConfig::builder()
                .service_name(service_name)
                .service_version(service_version)
                .environment(environment)
                .export_timeout(Duration::from_secs(timeout_secs))
                .max_export_batch_size(batch_size)
                .build();
            
            prop_assert!(config.is_ok());
            
            let config = config.unwrap();
            prop_assert!(!config.service_name.is_empty());
            prop_assert!(!config.service_version.is_empty());
            prop_assert!(!config.environment.is_empty());
            prop_assert!(config.export_timeout > Duration::ZERO);
            prop_assert!(config.max_export_batch_size > 0);
        }

        #[test]
        // Feature: otel-031-telemetry-rewrite, Property 10: 設定検証 - 無効な設定
        fn test_invalid_config_rejection(
            empty_name in prop::bool::ANY,
            zero_timeout in prop::bool::ANY,
            zero_batch_size in prop::bool::ANY
        ) {
            let mut builder = TelemetryConfig::builder();
            
            if empty_name {
                builder = builder.service_name("");
            } else {
                builder = builder.service_name("valid-service");
            }
            
            if zero_timeout {
                builder = builder.export_timeout(Duration::ZERO);
            }
            
            if zero_batch_size {
                builder = builder.max_export_batch_size(0);
            }
            
            let result = builder.build();
            
            // 無効な設定がある場合はエラーになる
            if empty_name || zero_timeout || zero_batch_size {
                prop_assert!(result.is_err());
            } else {
                prop_assert!(result.is_ok());
            }
        }
    }
}