//! ファクトリーのテスト

use nrkk_rust_telemetry::*;
use std::env;

#[test]
fn test_environment_detection_standard() {
    // 環境変数をクリア
    env::remove_var("AWS_LAMBDA_FUNCTION_NAME");
    env::remove_var("NRKK_LAMBDA_MODE");
    
    let env_type = TelemetryFactory::detect_environment();
    assert_eq!(env_type, EnvironmentType::Standard);
}

#[test]
fn test_environment_detection_lambda_aws() {
    // AWS Lambda環境変数を設定
    env::set_var("AWS_LAMBDA_FUNCTION_NAME", "test-function");
    
    let env_type = TelemetryFactory::detect_environment();
    assert_eq!(env_type, EnvironmentType::Lambda);
    
    // クリーンアップ
    env::remove_var("AWS_LAMBDA_FUNCTION_NAME");
}

#[test]
fn test_environment_detection_lambda_nrkk() {
    // 環境変数をクリア
    env::remove_var("AWS_LAMBDA_FUNCTION_NAME");
    env::remove_var("NRKK_LAMBDA_MODE");
    
    // NRKK_LAMBDA_MODE環境変数を設定
    env::set_var("NRKK_LAMBDA_MODE", "true");
    
    let env_type = TelemetryFactory::detect_environment();
    assert_eq!(env_type, EnvironmentType::Lambda);
    
    // "1"でもLambdaとして検出
    env::set_var("NRKK_LAMBDA_MODE", "1");
    let env_type = TelemetryFactory::detect_environment();
    assert_eq!(env_type, EnvironmentType::Lambda);
    
    // "false"では標準環境
    env::set_var("NRKK_LAMBDA_MODE", "false");
    let env_type = TelemetryFactory::detect_environment();
    assert_eq!(env_type, EnvironmentType::Standard);
    
    // クリーンアップ
    env::remove_var("NRKK_LAMBDA_MODE");
}

#[test]
fn test_environment_override() {
    // 環境変数でLambdaが検出される状況
    env::set_var("AWS_LAMBDA_FUNCTION_NAME", "test-function");
    
    // オーバーライドなしではLambda
    let env_type = TelemetryFactory::detect_environment_with_override(None);
    assert_eq!(env_type, EnvironmentType::Lambda);
    
    // 標準環境にオーバーライド
    let env_type = TelemetryFactory::detect_environment_with_override(
        Some(EnvironmentType::Standard)
    );
    assert_eq!(env_type, EnvironmentType::Standard);
    
    // Lambdaにオーバーライド
    let env_type = TelemetryFactory::detect_environment_with_override(
        Some(EnvironmentType::Lambda)
    );
    assert_eq!(env_type, EnvironmentType::Lambda);
    
    // クリーンアップ
    env::remove_var("AWS_LAMBDA_FUNCTION_NAME");
}

#[cfg(test)]
mod property_tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        // Feature: otel-031-telemetry-rewrite, Property 8: 環境自動検出
        fn test_environment_detection_property(
            has_lambda_function_name in prop::bool::ANY,
            nrkk_lambda_mode in prop::option::of("[a-zA-Z0-9]+"),
            override_env in prop::option::of(prop::bool::ANY)
        ) {
            // 環境変数をクリア
            env::remove_var("AWS_LAMBDA_FUNCTION_NAME");
            env::remove_var("NRKK_LAMBDA_MODE");
            
            // テスト用環境変数を設定
            if has_lambda_function_name {
                env::set_var("AWS_LAMBDA_FUNCTION_NAME", "test-function");
            }
            
            if let Some(mode) = &nrkk_lambda_mode {
                env::set_var("NRKK_LAMBDA_MODE", mode);
            }
            
            // 環境検出
            let detected_env = TelemetryFactory::detect_environment();
            
            // オーバーライドテスト
            let override_type = override_env.map(|is_lambda| {
                if is_lambda {
                    EnvironmentType::Lambda
                } else {
                    EnvironmentType::Standard
                }
            });
            
            let final_env = TelemetryFactory::detect_environment_with_override(override_type.clone());
            
            // 検証
            if let Some(override_type) = override_type {
                // オーバーライドが指定されている場合、それが使用される
                prop_assert_eq!(final_env, override_type);
            } else {
                // オーバーライドがない場合、検出結果が使用される
                prop_assert_eq!(final_env, detected_env);
                
                // 検出ロジックの検証
                let should_be_lambda = has_lambda_function_name || 
                    nrkk_lambda_mode.as_ref().map_or(false, |mode| {
                        mode.to_lowercase() == "true" || mode == "1"
                    });
                
                if should_be_lambda {
                    prop_assert_eq!(detected_env, EnvironmentType::Lambda);
                } else {
                    prop_assert_eq!(detected_env, EnvironmentType::Standard);
                }
            }
            
            // クリーンアップ
            env::remove_var("AWS_LAMBDA_FUNCTION_NAME");
            env::remove_var("NRKK_LAMBDA_MODE");
        }
    }
}