# AWS Lambda 手動計装 API

AWS Lambdaでの手動計装用APIの使用方法について説明します。

## 概要

`instrument_aws_lambda_handler`マクロが自動で行っている初期化処理を手動で実行できるAPIを提供します。これにより、Lambda関数の処理が終了する直前にspanを手動で終了させることができます。

## 主要なAPI

### `init_lambda_instrumentation`

AWS Lambda用の手動計装を初期化します。

```rust
pub async fn init_lambda_instrumentation<T>(
    &self,
    function_name: &str,
    event_payload: Option<&T>,
    context: &lambda_runtime::Context,
) -> Result<LambdaSpanGuard, TelemetryError>
where
    T: serde::Serialize,
```

### `init_simple_lambda_instrumentation`

HTTP情報の抽出を行わない軽量版です。

```rust
pub async fn init_simple_lambda_instrumentation(
    &self,
    function_name: &str,
    context: &lambda_runtime::Context,
) -> Result<LambdaSpanGuard, TelemetryError>
```

### `record_lambda_result`

Lambda spanの結果を記録します。

```rust
pub fn record_lambda_result<T, E>(
    &self,
    span_guard: &LambdaSpanGuard,
    result: &Result<T, E>,
    duration_ms: f64,
) where
    E: std::error::Error,
```

## 使用例

### 基本的な使用方法

```rust
use lambda_runtime::{Error, LambdaEvent, Context};
use nrkk_rust_telemetry::{TelemetryManager, TelemetryConfig};
use serde_json::Value;

pub async fn function_handler(
    event: LambdaEvent<Value>,
    manager: &TelemetryManager
) -> Result<Value, Error> {
    let (payload, context) = event.into_parts();
    let event = LambdaEvent::new(payload, context.clone());
    
    // 手動計装を初期化（HTTP情報も抽出）
    let lambda_span = manager.init_lambda_instrumentation(
        "my_lambda_handler",
        Some(&event.payload),
        &context
    ).await?;
    
    let start_time = std::time::Instant::now();
    
    // Lambda処理を実行
    let result = my_business_logic(&event.payload).await;
    
    // 結果を記録
    let duration_ms = start_time.elapsed().as_millis() as f64;
    manager.record_lambda_result(&lambda_span, &result, duration_ms);
    
    // 手動でspanを終了（フラッシュが自動実行される）
    drop(lambda_span);
    
    result
}

async fn my_business_logic(payload: &Value) -> Result<Value, Error> {
    // ビジネスロジックの実装
    Ok(serde_json::json!({"status": "success"}))
}
```

### 軽量版の使用方法

```rust
pub async fn simple_function_handler(
    event: LambdaEvent<Value>,
    manager: &TelemetryManager
) -> Result<Value, Error> {
    let (payload, context) = event.into_parts();
    
    // 軽量版の手動計装（HTTP情報抽出なし）
    let lambda_span = manager.init_simple_lambda_instrumentation(
        "simple_lambda_handler",
        &context
    ).await?;
    
    // 処理を実行
    let result = simple_business_logic().await;
    
    // 結果を記録
    let duration_ms = lambda_span.elapsed_ms();
    manager.record_lambda_result(&lambda_span, &result, duration_ms);
    
    // spanが自動的に終了し、フラッシュされる
    result
}
```

### エラーハンドリングの例

```rust
pub async fn error_handling_example(
    event: LambdaEvent<Value>,
    manager: &TelemetryManager
) -> Result<Value, Error> {
    let (payload, context) = event.into_parts();
    let event = LambdaEvent::new(payload, context.clone());
    
    let lambda_span = manager.init_lambda_instrumentation(
        "error_handling_lambda",
        Some(&event.payload),
        &context
    ).await?;
    
    // エラーが発生する可能性のある処理
    let result = risky_business_logic(&event.payload).await;
    
    match &result {
        Ok(_) => {
            lambda_span.record("result", "success");
            tracing::info!("✅ Lambda execution completed successfully");
        }
        Err(err) => {
            // エラー情報をspanに記録
            manager.record_error_in_span(err);
            lambda_span.record("result", "error");
            tracing::error!("❌ Lambda execution failed: {}", err);
        }
    }
    
    // 結果を記録
    let duration_ms = lambda_span.elapsed_ms();
    manager.record_lambda_result(&lambda_span, &result, duration_ms);
    
    result
}

async fn risky_business_logic(payload: &Value) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    // エラーが発生する可能性のある処理
    if payload.get("should_fail").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Err("Intentional failure".into());
    }
    
    Ok(serde_json::json!({"status": "success"}))
}
```

### カスタム属性の追加

```rust
pub async fn custom_attributes_example(
    event: LambdaEvent<Value>,
    manager: &TelemetryManager
) -> Result<Value, Error> {
    let (payload, context) = event.into_parts();
    let event = LambdaEvent::new(payload, context.clone());
    
    let lambda_span = manager.init_lambda_instrumentation(
        "custom_attributes_lambda",
        Some(&event.payload),
        &context
    ).await?;
    
    // カスタム属性を追加
    lambda_span.record("user.id", "user123");
    lambda_span.record("tenant.id", "tenant456");
    lambda_span.record("action", "process_data");
    
    let result = process_data_with_context(&event.payload).await;
    
    // 処理結果に応じた追加情報
    if let Ok(ref response) = result {
        if let Some(processed_count) = response.get("processed_count") {
            lambda_span.record("processed_count", processed_count.as_u64().unwrap_or(0));
        }
    }
    
    let duration_ms = lambda_span.elapsed_ms();
    manager.record_lambda_result(&lambda_span, &result, duration_ms);
    
    result
}
```

### 手動フラッシュの例

```rust
pub async fn manual_flush_example(
    event: LambdaEvent<Value>,
    manager: &TelemetryManager
) -> Result<Value, Error> {
    let (payload, context) = event.into_parts();
    let event = LambdaEvent::new(payload, context.clone());
    
    let lambda_span = manager.init_lambda_instrumentation(
        "manual_flush_lambda",
        Some(&event.payload),
        &context
    ).await?;
    
    let result = critical_business_logic(&event.payload).await;
    
    // 重要な処理の場合、即座にフラッシュ
    if result.is_err() {
        lambda_span.record("critical_error", true);
        lambda_span.flush().await?;
    }
    
    let duration_ms = lambda_span.elapsed_ms();
    manager.record_lambda_result(&lambda_span, &result, duration_ms);
    
    result
}
```

## LambdaSpanGuardの特徴

### 自動フラッシュ

`LambdaSpanGuard`がドロップされると、Lambda環境では自動的にテレメトリデータがフラッシュされます。

### 経過時間の取得

```rust
let duration_ms = lambda_span.elapsed_ms();
```

### 手動フラッシュ

```rust
lambda_span.flush().await?;
```

### 属性の記録

```rust
lambda_span.record("custom_field", "custom_value");
```

## 環境変数

Lambda環境の検出には以下の環境変数を使用します：

- `AWS_LAMBDA_FUNCTION_NAME`: Lambda関数名
- `NRKK_LAMBDA_MODE`: Lambda モードの明示的な指定

## 注意事項

1. **spanの終了タイミング**: Lambda関数の処理が完了する直前に`LambdaSpanGuard`をドロップしてください。
2. **フラッシュの待機時間**: 自動フラッシュには50ms程度の待機時間があります。
3. **エラー時の即座フラッシュ**: エラーが発生した場合は即座にフラッシュが実行されます。
4. **メモリ使用量**: 手動計装はマクロ版よりもわずかにメモリ使用量が多くなる可能性があります。

## マクロ版との比較

| 項目 | マクロ版 | 手動計装版 |
|------|----------|------------|
| 使いやすさ | ◎ | ○ |
| 柔軟性 | ○ | ◎ |
| spanの制御 | 自動 | 手動 |
| フラッシュタイミング | 自動 | 制御可能 |
| カスタム属性 | 制限あり | 自由 |
| エラーハンドリング | 自動 | 手動 |

手動計装版は、より細かい制御が必要な場合や、複雑なエラーハンドリングが必要な場合に適しています。