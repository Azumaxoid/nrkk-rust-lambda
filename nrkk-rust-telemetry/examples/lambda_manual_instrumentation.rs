//! AWS Lambda手動計装の使用例

use lambda_runtime::{Error, LambdaEvent};
use nrkk_rust_telemetry::{TelemetryManager, TelemetryConfig, EnvironmentType};
use serde_json::{json, Value};
use std::time::Instant;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // テレメトリ設定を作成
    let config = TelemetryConfig::builder()
        .service_name("lambda-manual-instrumentation-example")
        .service_version("1.0.0")
        .environment("development")
        .otlp_endpoint("http://localhost:4318")
        .build()?;

    // Lambda環境用のテレメトリマネージャーを作成
    let manager = TelemetryManager::new_with_environment(config, EnvironmentType::Lambda);
    
    // テレメトリを初期化
    manager.init().await?;

    println!("🚀 Lambda manual instrumentation example started");

    // 模擬Lambda eventとcontextを作成
    let event_payload = json!({
        "httpMethod": "POST",
        "path": "/api/users",
        "headers": {
            "Host": "api.example.com",
            "User-Agent": "curl/7.68.0"
        },
        "requestContext": {
            "identity": {
                "sourceIp": "192.168.1.100"
            }
        },
        "body": "{\"name\": \"John Doe\", \"email\": \"john@example.com\"}"
    });

    let context = create_mock_context();
    let event = LambdaEvent::new(event_payload, context);

    // Lambda関数を実行
    let result = function_handler(event, &manager).await;
    
    match result {
        Ok(response) => {
            println!("✅ Lambda function completed successfully");
            println!("Response: {}", serde_json::to_string_pretty(&response)?);
        }
        Err(e) => {
            println!("❌ Lambda function failed: {}", e);
        }
    }

    // テレメトリをシャットダウン
    manager.shutdown().await?;
    
    println!("🏁 Example completed");
    Ok(())
}

/// Lambda関数ハンドラー（手動計装版）
async fn function_handler(
    event: LambdaEvent<Value>,
    manager: &TelemetryManager
) -> Result<Value, Error> {
    let (payload, context) = event.into_parts();
    let event = LambdaEvent::new(payload, context.clone());
    
    // 手動計装を初期化（HTTP情報も抽出）
    let lambda_span = manager.init_lambda_instrumentation(
        "manual_lambda_handler",
        Some(&event.payload),
        &context
    ).await.map_err(|e| Error::from(e.to_string()))?;
    
    let start_time = Instant::now();
    
    // カスタム属性を追加
    lambda_span.record("user.id", "user123");
    lambda_span.record("tenant.id", "tenant456");
    lambda_span.record("action", "create_user");
    
    // ビジネスロジックを実行
    let result = process_user_creation(&event.payload).await;
    
    // 結果を記録
    let duration_ms = start_time.elapsed().as_millis() as f64;
    manager.record_lambda_result(&lambda_span, &result, duration_ms);
    
    // 処理結果に応じた追加情報
    if let Ok(ref response) = result {
        if let Some(user_id) = response.get("user_id") {
            lambda_span.record("created_user_id", user_id.as_str().unwrap_or("unknown"));
        }
    }
    
    // spanが自動的に終了し、フラッシュされる
    result
}

/// ユーザー作成処理（模擬）
async fn process_user_creation(payload: &Value) -> Result<Value, Error> {
    // HTTP bodyからユーザー情報を抽出
    let body = payload.get("body")
        .and_then(|b| b.as_str())
        .ok_or_else(|| Error::from("Missing request body"))?;
    
    let user_data: Value = serde_json::from_str(body)
        .map_err(|e| Error::from(format!("Invalid JSON in body: {}", e)))?;
    
    let name = user_data.get("name")
        .and_then(|n| n.as_str())
        .ok_or_else(|| Error::from("Missing name field"))?;
    
    let email = user_data.get("email")
        .and_then(|e| e.as_str())
        .ok_or_else(|| Error::from("Missing email field"))?;
    
    // 模擬的な処理時間
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    
    // バリデーション
    if name.is_empty() {
        return Err(Error::from("Name cannot be empty"));
    }
    
    if !email.contains('@') {
        return Err(Error::from("Invalid email format"));
    }
    
    // 成功レスポンス
    Ok(json!({
        "status": "success",
        "message": "User created successfully",
        "user_id": "user_12345",
        "name": name,
        "email": email,
        "created_at": chrono::Utc::now().to_rfc3339()
    }))
}

/// エラーハンドリングの例
async fn error_handling_example(
    event: LambdaEvent<Value>,
    manager: &TelemetryManager
) -> Result<Value, Error> {
    let (payload, context) = event.into_parts();
    let event = LambdaEvent::new(payload, context.clone());
    
    let lambda_span = manager.init_lambda_instrumentation(
        "error_handling_lambda",
        Some(&event.payload),
        &context
    ).await.map_err(|e| Error::from(e.to_string()))?;
    
    // エラーが発生する可能性のある処理
    let result = risky_business_logic(&event.payload).await;
    
    match &result {
        Ok(_) => {
            lambda_span.record("result", "success");
            println!("✅ Lambda execution completed successfully");
        }
        Err(err) => {
            // エラー情報をspanに記録
            manager.record_error_in_span(err);
            lambda_span.record("result", "error");
            println!("❌ Lambda execution failed: {}", err);
            
            // 重要なエラーの場合、即座にフラッシュ
            lambda_span.flush().await.map_err(|e| Error::from(e.to_string()))?;
        }
    }
    
    // 結果を記録
    let duration_ms = lambda_span.elapsed_ms();
    manager.record_lambda_result(&lambda_span, &result, duration_ms);
    
    result
}

/// リスクのあるビジネスロジック（模擬）
async fn risky_business_logic(payload: &Value) -> Result<Value, Error> {
    // 意図的にエラーを発生させる条件
    if payload.get("should_fail").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Err(Error::from("Intentional failure for testing"));
    }
    
    // 模擬的な処理
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    
    Ok(json!({
        "status": "success",
        "message": "Risky operation completed successfully"
    }))
}

/// 軽量版の使用例
async fn simple_lambda_example(
    event: LambdaEvent<Value>,
    manager: &TelemetryManager
) -> Result<Value, Error> {
    let (payload, context) = event.into_parts();
    
    // 軽量版の手動計装（HTTP情報抽出なし）
    let lambda_span = manager.init_simple_lambda_instrumentation(
        "simple_lambda_handler",
        &context
    ).await.map_err(|e| Error::from(e.to_string()))?;
    
    // シンプルな処理
    let result = simple_business_logic().await;
    
    // 結果を記録
    let duration_ms = lambda_span.elapsed_ms();
    manager.record_lambda_result(&lambda_span, &result, duration_ms);
    
    result
}

/// シンプルなビジネスロジック
async fn simple_business_logic() -> Result<Value, Error> {
    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    
    Ok(json!({
        "status": "success",
        "message": "Simple operation completed",
        "timestamp": chrono::Utc::now().to_rfc3339()
    }))
}

/// 模擬Lambda contextを作成
fn create_mock_context() -> Context {
    Context::new(
        "test-request-id-12345".to_string(),
        "arn:aws:lambda:us-east-1:123456789012:function:test-function".to_string(),
        1000, // deadline (remaining time in millis)
    )
}