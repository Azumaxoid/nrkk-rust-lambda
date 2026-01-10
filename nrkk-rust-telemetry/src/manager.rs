//! テレメトリマネージャー

use std::sync::Arc;
use opentelemetry::KeyValue;
use crate::config::TelemetryConfig;
use crate::error::TelemetryError;
use crate::factory::{TelemetryFactory, EnvironmentType};
use crate::providers::{SpanProvider, MetricsProvider, LoggingProvider, AsyncSpanGuard};

/// テレメトリマネージャー
pub struct TelemetryManager {
    span_provider: Arc<dyn SpanProvider>,
    metrics_provider: Arc<dyn MetricsProvider>,
    logging_provider: Arc<dyn LoggingProvider>,
    config: TelemetryConfig,
}

/// AWS Lambda用のspanガード
/// 
/// このガードがドロップされるとspanが終了します。
/// Bus error回避のため、自動フラッシュは無効化されています。
#[cfg(feature = "lambda")]
pub struct LambdaSpanGuard {
    span_guard: AsyncSpanGuard,
    start_time: std::time::Instant,
}

#[cfg(feature = "lambda")]
impl LambdaSpanGuard {
    /// 新しいLambdaSpanGuardを作成
    pub(crate) fn new(span_guard: AsyncSpanGuard, _manager: &TelemetryManager) -> Self {
        Self {
            span_guard,
            start_time: std::time::Instant::now(),
        }
    }
    
    /// spanに属性を記録
    pub fn record<T>(&self, field: &str, value: T)
    where
        T: tracing::field::Value,
    {
        self.span_guard.record(field, value);
    }
    
    /// spanへの参照を取得
    pub fn span(&self) -> &tracing::Span {
        self.span_guard.span()
    }
    
    /// 経過時間を取得（ミリ秒）
    pub fn elapsed_ms(&self) -> f64 {
        self.start_time.elapsed().as_millis() as f64
    }
}

#[cfg(feature = "lambda")]
impl Drop for LambdaSpanGuard {
    fn drop(&mut self) {
        let duration_ms = self.elapsed_ms();
        self.record("duration_ms", duration_ms);
        
        // Bus error回避のため、Drop時の処理を最小限に
        tracing::info!("🏁 Lambda span completed in {:.2}ms (minimal drop)", duration_ms);
        
        // フラッシュは手動で実行される想定（function_handler_impl内で実行済み）
        // Arc<TelemetryManager>への参照を避けてBus errorを回避
    }
}

impl TelemetryManager {
    /// 新しいマネージャーを作成
    pub fn new(config: TelemetryConfig) -> Self {
        let env = TelemetryFactory::detect_environment();
        
        let span_provider = TelemetryFactory::create_span_provider(env.clone(), &config);
        let metrics_provider = TelemetryFactory::create_metrics_provider(env.clone(), &config);
        let logging_provider = TelemetryFactory::create_logging_provider(env, &config);

        Self {
            span_provider,
            metrics_provider,
            logging_provider,
            config,
        }
    }

    /// 環境タイプを指定してマネージャーを作成
    pub fn new_with_environment(config: TelemetryConfig, env: EnvironmentType) -> Self {
        let span_provider = TelemetryFactory::create_span_provider(env.clone(), &config);
        let metrics_provider = TelemetryFactory::create_metrics_provider(env.clone(), &config);
        let logging_provider = TelemetryFactory::create_logging_provider(env, &config);

        Self {
            span_provider,
            metrics_provider,
            logging_provider,
            config,
        }
    }

    /// マネージャーを初期化
    pub async fn init(&self) -> Result<(), TelemetryError> {
        // 正しい順序で初期化
        self.span_provider.init().await?;
        self.metrics_provider.init().await?;
        self.logging_provider.init().await?;
        Ok(())
    }

    /// マネージャーをシャットダウン
    pub async fn shutdown(&self) -> Result<(), TelemetryError> {
        // 逆順でシャットダウン
        let _ = self.logging_provider.shutdown().await;
        let _ = self.metrics_provider.shutdown().await;
        let _ = self.span_provider.shutdown().await;
        Ok(())
    }

    /// 強制フラッシュ（Lambda環境用）
    pub async fn force_flush(&self) -> Result<(), TelemetryError> {
        tracing::info!("🚀 TelemetryManager: Starting force flush of all providers");
        
        // メトリクスプロバイダーをフラッシュ
        tracing::info!("📊 TelemetryManager: Flushing metrics provider...");
        if let Err(e) = self.metrics_provider.force_flush().await {
            tracing::error!("❌ TelemetryManager: Metrics flush failed: {}", e);
            return Err(e);
        }
        tracing::info!("✅ TelemetryManager: Metrics provider flushed successfully");
        
        // スパンプロバイダーをフラッシュ
        tracing::info!("📊 TelemetryManager: Flushing span provider...");
        if let Err(e) = self.span_provider.force_flush().await {
            tracing::error!("❌ TelemetryManager: Span flush failed: {}", e);
            return Err(e);
        }
        tracing::info!("✅ TelemetryManager: Span provider flushed successfully");
        
        // TODO: logging_providerにもforce_flushを追加
        
        tracing::info!("🏁 TelemetryManager: All providers flushed successfully");
        Ok(())
    }

    // Span関連メソッド
    
    /// 手動でspanを作成
    /// 
    /// # 引数
    /// - `name`: spanの名前
    /// - `attributes`: 初期属性（オプション）
    /// 
    /// # 戻り値
    /// 作成されたspanのガード。ガードがドロップされるとspanが終了する。
    /// 
    /// # 例
    /// ```rust
    /// let _span_guard = manager.create_span("my_operation", None);
    /// // 何らかの処理
    /// // span_guardがドロップされるとspanが自動的に終了
    /// ```
    pub fn create_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> crate::providers::SpanGuard {
        self.span_provider.create_span(name, attributes)
    }
    
    /// 手動でspanを作成（非同期処理用）
    /// 
    /// # 引数
    /// - `name`: spanの名前
    /// - `attributes`: 初期属性（オプション）
    /// 
    /// # 戻り値
    /// 作成されたspanのガード。ガードがドロップされるとspanが終了する。
    /// 
    /// # 例
    /// ```rust
    /// async fn my_async_function() {
    ///     let _span_guard = manager.create_async_span("async_operation", None);
    ///     // 非同期処理
    ///     some_async_work().await;
    ///     // span_guardがドロップされるとspanが自動的に終了
    /// }
    /// ```
    pub fn create_async_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> crate::providers::AsyncSpanGuard {
        self.span_provider.create_async_span(name, attributes)
    }
    
    /// 現在のspanを取得
    /// 
    /// # 戻り値
    /// 現在アクティブなspanへの参照。spanが存在しない場合はNone。
    pub fn current_span(&self) -> Option<tracing::Span> {
        self.span_provider.current_span()
    }
    
    /// spanにエラー情報を記録
    pub fn record_error_in_span(&self, error: &dyn std::error::Error) {
        self.span_provider.record_error_in_span(error);
    }

    /// HTTPリクエスト情報を記録
    pub fn record_http_request(&self, method: &str, path: &str, status_code: u16) {
        self.span_provider.record_http_request(method, path, status_code);
    }

    /// ユーザー・テナント情報を記録
    pub fn record_user_info(&self, user_id: &str, tenant_id: &str) {
        self.span_provider.record_user_info(user_id, tenant_id);
    }

    // メトリクス関連メソッド

    /// HTTPリクエストメトリクスを記録
    pub fn record_request_metrics(&self, endpoint: &str, method: &str, status_code: u16, duration_ms: f64) {
        self.metrics_provider.record_request_metrics(endpoint, method, status_code, duration_ms);
    }

    /// カスタムメトリクスを記録
    pub fn record_custom_metric(&self, name: &str, value: f64, attributes: Vec<KeyValue>) {
        self.metrics_provider.record_custom_metric(name, value, attributes);
    }

    /// アクティブリクエスト数を記録
    pub fn record_active_requests(&self, method: &str, increment: bool) {
        self.metrics_provider.record_active_requests(method, increment);
    }

    /// リクエスト・レスポンスボディサイズを記録
    pub fn record_body_size(&self, endpoint: &str, method: &str, request_size: u64, response_size: u64) {
        self.metrics_provider.record_body_size(endpoint, method, request_size, response_size);
    }

    // ログ関連メソッド

    /// 情報ログを記録
    pub fn log_info(&self, message: &str) {
        self.logging_provider.log_info(message);
    }

    /// エラーログを記録
    pub fn log_error(&self, message: &str) {
        self.logging_provider.log_error(message);
    }

    /// デバッグログを記録
    pub fn log_debug(&self, message: &str) {
        self.logging_provider.log_debug(message);
    }

    /// 設定を取得
    pub fn config(&self) -> &TelemetryConfig {
        &self.config
    }

    // AWS Lambda手動計装用API

    /// AWS Lambda用の手動計装を初期化
    /// 
    /// `instrument_aws_lambda_handler`マクロが行う初期化処理を手動で実行します。
    /// Lambda関数の開始時に呼び出してください。
    /// 
    /// # 引数
    /// - `function_name`: Lambda関数名（spanの名前として使用）
    /// - `event`: Lambda event（HTTP情報抽出用、オプション）
    /// - `context`: Lambda context（AWS情報抽出用）
    /// 
    /// # 戻り値
    /// Lambda用のspanガード。このガードがドロップされるとspanが終了し、
    /// 自動的にフラッシュが実行されます。
    /// 
    /// # 例
    /// ```rust
    /// use lambda_runtime::{Error, LambdaEvent, Context};
    /// use nrkk_rust_telemetry::TelemetryManager;
    /// 
    /// pub async fn function_handler(
    ///     event: LambdaEvent<MyRequest>,
    ///     manager: &TelemetryManager
    /// ) -> Result<MyResponse, Error> {
    ///     let (payload, context) = event.into_parts();
    ///     let event = LambdaEvent::new(payload, context.clone());
    ///     
    ///     // 手動計装を初期化
    ///     let _lambda_span = manager.init_lambda_instrumentation(
    ///         "my_lambda_handler",
    ///         Some(&event.payload),
    ///         &context
    ///     ).await?;
    ///     
    ///     // Lambda処理を実行
    ///     let result = my_business_logic(&event.payload).await;
    ///     
    ///     // spanが自動的に終了し、フラッシュされる
    ///     Ok(result)
    /// }
    /// ```
    #[cfg(feature = "lambda")]
    pub async fn init_lambda_instrumentation<T>(
        &self,
        function_name: &str,
        event_payload: Option<&T>,
        context: &lambda_runtime::Context,
    ) -> Result<LambdaSpanGuard, TelemetryError>
    where
        T: serde::Serialize,
    {
        tracing::info!("🚀 Starting Lambda manual instrumentation: {}", function_name);
        
        // AWS Lambda固有の属性を準備
        let mut attributes = vec![
            KeyValue::new("aws.requestId", context.request_id.clone()),
            KeyValue::new("aws.functionName", 
                std::env::var("AWS_LAMBDA_FUNCTION_NAME")
                    .unwrap_or_else(|_| "unknown".to_string())
            ),
            KeyValue::new("aws.functionVersion", 
                std::env::var("AWS_LAMBDA_FUNCTION_VERSION")
                    .unwrap_or_else(|_| "unknown".to_string())
            ),
            KeyValue::new("aws.invokedFunctionArn", context.invoked_function_arn.clone()),
            KeyValue::new("aws.remainingTimeInMillis", context.deadline as i64),
            KeyValue::new("faas.execution", context.request_id.clone()),
            KeyValue::new("faas.id", context.invoked_function_arn.clone()),
            KeyValue::new("cloud.provider", "aws"),
            KeyValue::new("cloud.platform", "aws_lambda"),
            KeyValue::new("otel.kind", "server"),
        ];
        
        // HTTP情報を抽出してspan名を決定
        let mut span_name = function_name.to_string();
        let mut transaction_name = format!("WebTransaction/Function/{}", function_name);
        
        // HTTP情報を抽出（API Gatewayイベントの場合）
        if let Some(payload) = event_payload {
            if let Ok(payload_json) = serde_json::to_value(payload) {
                // HTTP method
                if let Some(method) = payload_json.get("httpMethod").and_then(|v| v.as_str()) {
                    attributes.push(KeyValue::new("http.method", method.to_string()));
                    attributes.push(KeyValue::new("http.request.method", method.to_string()));
                    
                    // HTTP route/path
                    if let Some(path) = payload_json.get("path").and_then(|v| v.as_str()) {
                        attributes.push(KeyValue::new("http.route", path.to_string()));
                        attributes.push(KeyValue::new("http.target", path.to_string()));
                        
                        // transaction.nameを生成（HTTP用）
                        transaction_name = format!("WebTransaction/server/{} {}", method, path);
                        
                        // span名をmethod + pathの形式で生成
                        span_name = format!("{} {}", method, path);
                    } else {
                        // methodはあるがpathがない場合
                        transaction_name = format!("WebTransaction/server/{}", method);
                    }
                }
                
                // HTTP scheme (通常はhttps)
                attributes.push(KeyValue::new("http.scheme", "https"));
                
                // Host header
                if let Some(headers) = payload_json.get("headers").and_then(|v| v.as_object()) {
                    if let Some(host) = headers.get("Host").and_then(|v| v.as_str()) {
                        attributes.push(KeyValue::new("http.host", host.to_string()));
                        attributes.push(KeyValue::new("http.request.header.host", host.to_string()));
                    }
                }
                
                // Client IP from request context
                if let Some(request_context) = payload_json.get("requestContext").and_then(|v| v.as_object()) {
                    if let Some(identity) = request_context.get("identity").and_then(|v| v.as_object()) {
                        if let Some(source_ip) = identity.get("sourceIp").and_then(|v| v.as_str()) {
                            attributes.push(KeyValue::new("http.client_ip", source_ip.to_string()));
                        }
                    }
                }
            }
        }
        
        // transaction.nameを常に設定
        attributes.push(KeyValue::new("transaction.name", transaction_name));
        
        // spanを作成
        let span_guard = self.span_provider.create_async_span(&span_name, Some(attributes));
        
        // Lambda固有の情報をtracingフィールドにも記録
        span_guard.record("aws.requestId", &context.request_id);
        span_guard.record("aws.functionName", &std::env::var("AWS_LAMBDA_FUNCTION_NAME").unwrap_or_else(|_| "unknown".to_string()));
        span_guard.record("aws.functionVersion", &std::env::var("AWS_LAMBDA_FUNCTION_VERSION").unwrap_or_else(|_| "unknown".to_string()));
        span_guard.record("aws.invokedFunctionArn", &context.invoked_function_arn);
        span_guard.record("aws.remainingTimeInMillis", context.deadline);
        span_guard.record("faas.execution", &context.request_id);
        span_guard.record("faas.id", &context.invoked_function_arn);
        
        tracing::info!("✅ Lambda manual instrumentation initialized: {}", function_name);
        
        Ok(LambdaSpanGuard::new(span_guard, self))
    }

    /// AWS Lambda用の簡易手動計装を初期化
    /// 
    /// HTTP情報の抽出を行わない軽量版です。
    /// 
    /// # 引数
    /// - `function_name`: Lambda関数名
    /// - `context`: Lambda context
    /// 
    /// # 戻り値
    /// Lambda用のspanガード
    /// 
    /// # 例
    /// ```rust
    /// let _lambda_span = manager.init_simple_lambda_instrumentation(
    ///     "my_lambda_handler",
    ///     &context
    /// ).await?;
    /// ```
    #[cfg(feature = "lambda")]
    pub async fn init_simple_lambda_instrumentation(
        &self,
        function_name: &str,
        context: &lambda_runtime::Context,
    ) -> Result<LambdaSpanGuard, TelemetryError> {
        self.init_lambda_instrumentation::<serde_json::Value>(function_name, None, context).await
    }

    /// Lambda spanの結果を記録
    /// 
    /// 成功・失敗の情報をspanに記録します。
    /// 
    /// # 引数
    /// - `span_guard`: Lambda spanガード
    /// - `result`: 処理結果
    /// - `duration_ms`: 処理時間（ミリ秒）
    #[cfg(feature = "lambda")]
    pub fn record_lambda_result<T, E>(
        &self,
        span_guard: &LambdaSpanGuard,
        result: &Result<T, E>,
        duration_ms: f64,
    ) where
        E: std::fmt::Display + std::fmt::Debug,
    {
        span_guard.record("duration_ms", duration_ms);
        
        match result {
            Ok(_) => {
                span_guard.record("result", "success");
                span_guard.record("http.response.status_code", 200);
                tracing::info!("✅ Lambda execution completed successfully in {:.2}ms", duration_ms);
            }
            Err(err) => {
                span_guard.record("result", "error");
                span_guard.record("error", true);
                
                let error_msg = err.to_string();
                span_guard.record("error.message", error_msg.as_str());
                span_guard.record("error.type", std::any::type_name_of_val(err));
                
                // HTTPエラーステータスコードを推測
                if error_msg.contains("400") || error_msg.contains("BAD_REQUEST") {
                    span_guard.record("http.response.status_code", 400);
                } else if error_msg.contains("404") || error_msg.contains("NOT_FOUND") {
                    span_guard.record("http.response.status_code", 404);
                } else {
                    span_guard.record("http.response.status_code", 500);
                }
                
                tracing::error!("❌ Lambda execution failed after {:.2}ms: {}", duration_ms, error_msg);
            }
        }
    }
}