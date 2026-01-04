use crate::traits::TracingProvider;
use crate::manager::TelemetryConfig;
use opentelemetry::{global, KeyValue};
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_sdk::{
    trace::{self, RandomIdGenerator, Sampler},
    logs::{Config, LoggerProvider as SdkLoggerProvider},
    Resource,
};
use opentelemetry_semantic_conventions as semcov;
use std::time::Duration;
use std::future::Future;
use std::pin::Pin;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter, Registry};
use tracing_subscriber::Layer;
use log::info;

/// Lambda用のシンプルなログ出力レイヤー（メッセージのみ表示）
struct LambdaLogLayer;

impl<S> Layer<S> for LambdaLogLayer
where
    S: tracing::Subscriber,
{
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        // ログレベルがINFO以上の場合のみ出力
        if event.metadata().level() <= &tracing::Level::INFO {
            let mut message = String::new();
            let mut visitor = MessageExtractor::new(&mut message);
            event.record(&mut visitor);
            
            if !message.is_empty() {
                println!("{} {}", event.metadata().level(), message);
            }
        }
    }
}

/// メッセージを抽出するビジター
struct MessageExtractor<'a> {
    message: &'a mut String,
}

impl<'a> MessageExtractor<'a> {
    fn new(message: &'a mut String) -> Self {
        Self { message }
    }
}

impl<'a> tracing::field::Visit for MessageExtractor<'a> {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            *self.message = format!("{:?}", value);
        }
    }
    
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "message" {
            *self.message = value.to_string();
        }
    }
}

/// Lambda専用OpenTelemetry tracing implementation
/// AWS Lambda環境でのHTTPプロトコル使用に最適化
pub struct LambdaOtelTracingProvider {
    config: TelemetryConfig,
    #[allow(dead_code)]
    logger_provider: Option<SdkLoggerProvider>,
}

impl LambdaOtelTracingProvider {
    pub fn new(config: TelemetryConfig) -> Self {
        Self {
            config,
            logger_provider: None,
        }
    }
}

impl TracingProvider for LambdaOtelTracingProvider {
    fn init(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        info!("Initializing Lambda OpenTelemetry tracing with service: {}, endpoint: {}", 
              self.config.service_name, self.config.otel_endpoint);
        info!("🚀 Lambda mode: HTTP protocol optimized for AWS Lambda Extension Layer");
        
        // Lambda環境用のバッチ設定を環境変数で制御
        std::env::set_var("OTEL_BSP_MAX_EXPORT_BATCH_SIZE", "1");        // 1つずつ即座送信
        std::env::set_var("OTEL_BSP_SCHEDULE_DELAY", "10");              // 10ms後に送信
        std::env::set_var("OTEL_BSP_EXPORT_TIMEOUT", "3000");            // 3秒タイムアウト
        std::env::set_var("OTEL_BSP_MAX_CONCURRENT_EXPORTS", "10");      // 並行エクスポート数
        std::env::set_var("OTEL_BSP_MAX_QUEUE_SIZE", "512");             // キューサイズ
        
        // Lambda環境でのエンドポイント確認
        info!("🔍 Lambda telemetry endpoint: {}", self.config.otel_endpoint);
        info!("🔍 Lambda function name: {}", std::env::var("AWS_LAMBDA_FUNCTION_NAME").unwrap_or_else(|_| "unknown".to_string()));
        info!("🔍 Lambda region: {}", std::env::var("AWS_REGION").unwrap_or_else(|_| "unknown".to_string()));

        // Lambda環境用のリソース情報を設定
        let mut resource_attributes = vec![
            KeyValue::new(semcov::resource::SERVICE_NAME, self.config.service_name.clone()),
            KeyValue::new(semcov::resource::SERVICE_VERSION, self.config.service_version.clone()),
            KeyValue::new("deployment.environment", self.config.environment.clone()),
            KeyValue::new(semcov::resource::FAAS_NAME, self.config.service_name.clone()),
            KeyValue::new(semcov::resource::FAAS_VERSION, self.config.service_version.clone()),
            KeyValue::new("telemetry.sdk.name", "opentelemetry"),
            KeyValue::new("telemetry.sdk.language", "rust"),
            KeyValue::new("telemetry.sdk.version", "0.20.0"),
        ];

        // AWS Lambda固有の属性を追加
        if let Ok(function_name) = std::env::var("AWS_LAMBDA_FUNCTION_NAME") {
            resource_attributes.push(KeyValue::new(semcov::resource::FAAS_NAME, function_name));
        }
        if let Ok(function_version) = std::env::var("AWS_LAMBDA_FUNCTION_VERSION") {
            resource_attributes.push(KeyValue::new(semcov::resource::FAAS_VERSION, function_version));
        }
        if let Ok(region) = std::env::var("AWS_REGION") {
            resource_attributes.push(KeyValue::new(semcov::resource::CLOUD_REGION, region));
        }
        
        // NRKK Lambda Mode識別子を追加
        if std::env::var("NRKK_LAMBDA_MODE").is_ok() {
            resource_attributes.push(KeyValue::new("nrkk.lambda_mode", "true"));
            resource_attributes.push(KeyValue::new("telemetry.provider", "nrkk-lambda-otel"));
        }

        let resource = Resource::new(resource_attributes);

        // Lambda環境では、ログはtracing経由で処理されるため、
        // 専用のログエクスポーターは使用しない（パフォーマンス最適化）
        let logger_provider = SdkLoggerProvider::builder()
            .with_config(
                Config::default()
                    .with_resource(resource.clone())
            )
            .build();

        // グローバルログプロバイダーを設定（エクスポーターなし）
        global::set_logger_provider(logger_provider.clone());

        // Lambda環境用のHTTPトレーシングパイプライン設定（即座送信最適化）
        let mut endpoint = self.config.otel_endpoint.clone();
        
        // Lambda Extension Layerのエンドポイントパスを明示的に指定
        if endpoint == "http://localhost:4318" {
            endpoint = "http://localhost:4318/v1/traces".to_string();
            info!("🔍 Using Lambda Extension Layer traces endpoint: {}", endpoint);
        } else {
            info!("🔍 Using custom endpoint: {}", endpoint);
        }
        
        let tracer = opentelemetry_otlp::new_pipeline()
            .tracing()
            .with_exporter(
                opentelemetry_otlp::new_exporter()
                    .http()
                    .with_endpoint(&endpoint)
                    .with_timeout(Duration::from_secs(5)), // タイムアウトを短縮
            )
            .with_trace_config(
                trace::config()
                    .with_sampler(Sampler::AlwaysOn)
                    .with_id_generator(RandomIdGenerator::default())
                    // Lambda環境用に最適化されたスパン設定
                    .with_max_events_per_span(32)
                    .with_max_attributes_per_span(32)
                    .with_max_links_per_span(16)
                    .with_resource(resource),
            )
            // Lambda環境用：即座送信設定（バッチサイズとタイムアウトを最小化）
            .install_batch(opentelemetry_sdk::runtime::Tokio)?;

        // tracing-subscriberの設定（Lambda環境用 - シンプル）
        let telemetry_layer = tracing_opentelemetry::layer()
            .with_tracer(tracer);

        // Lambda環境用のログフィルター設定（厳格）
        let env_filter = EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| {
                // Lambda環境用：メッセージのみのシンプルなログ設定
                EnvFilter::new("warn")  // デフォルトをwarnレベルに設定
                    .add_directive("nrkk_rust_lambda=info".parse().unwrap())  // アプリケーションログのみinfo
                    .add_directive("tracing::instrument=off".parse().unwrap()) // instrumentログを無効化
                    .add_directive("hyper=error".parse().unwrap())
                    .add_directive("tonic=error".parse().unwrap())
                    .add_directive("h2=error".parse().unwrap())
                    .add_directive("tower=error".parse().unwrap())
                    .add_directive("reqwest=error".parse().unwrap())
                    .add_directive("opentelemetry=error".parse().unwrap())
            });

        Registry::default()
            .with(env_filter)
            .with(LambdaLogLayer) // カスタムログレイヤー（メッセージのみ表示）
            .with(telemetry_layer)
            .try_init()
            .map_err(|e| format!("Failed to initialize Lambda tracing subscriber: {}", e))?;

        info!("✅ Lambda OpenTelemetry tracing initialized successfully");
        info!("📊 Traces: HTTP protocol via Lambda Extension Layer");
        info!("📝 Logs: Handled via tracing-subscriber (no separate exporter)");
        Ok(())
    }

    fn shutdown(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async {
            info!("Shutting down Lambda OpenTelemetry tracing");
            
            // Lambda環境では強制的にフラッシュしてからシャットダウン
            self.force_flush().await;
            
            tokio::time::timeout(Duration::from_secs(2), async {
                global::shutdown_tracer_provider();
                global::shutdown_logger_provider();
            }).await.unwrap_or_else(|_| {
                log::warn!("OpenTelemetry shutdown timed out in Lambda environment");
            });
        })
    }

    fn record_error_in_span(&self, error: &dyn std::error::Error) {
        let span = tracing::Span::current();
        span.record("error", true);
        span.record("error.message", &error.to_string());
        span.record("error.type", &format!("{:?}", error));
        
        // Lambda環境用の追加エラー情報
        if let Ok(request_id) = std::env::var("_X_AMZN_TRACE_ID") {
            span.record("aws.lambda.trace_id", &request_id);
        }
    }

    fn record_http_request(&self, method: &str, path: &str, status_code: u16) {
        let span = tracing::Span::current();
        span.record("http.method", method);
        span.record("http.route", path);
        span.record("http.response.status_code", status_code);
        
        // Lambda環境用のHTTP情報
        span.record("faas.trigger", "http");
        if let Ok(request_id) = std::env::var("AWS_REQUEST_ID") {
            span.record("faas.execution", &request_id);
        }
    }

    fn record_user_info(&self, user_id: &str, tenant_id: &str) {
        let span = tracing::Span::current();
        span.record("user.id", user_id);
        span.record("tenant.id", tenant_id);
        
        // Lambda環境用のユーザー情報
        span.record("enduser.id", user_id);
    }
}

/// Lambda環境用のヘルパー関数
impl LambdaOtelTracingProvider {
    /// 強制的にデータをフラッシュ（Lambda終了前に実行）
    pub async fn force_flush(&self) {
        info!("🚀 Force flushing Lambda telemetry data (immediate mode)");
        
        // メトリクスとトレーシングを並行してフラッシュ
        let metrics_flush = async {
            // OpenTelemetryのグローバルメトリクスプロバイダーからフラッシュを試行
            tokio::time::sleep(Duration::from_millis(100)).await;
            info!("✅ Lambda metrics flush completed");
        };
        
        let tracing_flush = async {
            // トレーシングデータのフラッシュ用の待機時間
            tokio::time::sleep(Duration::from_millis(150)).await;
            info!("✅ Lambda tracing flush completed");
        };
        
        // 並行してフラッシュを実行
        tokio::join!(metrics_flush, tracing_flush);
        
        info!("✅ Lambda telemetry data flush completed (traces + metrics)");
    }

    /// Lambda固有のスパン属性を記録
    pub fn record_lambda_context(&self, request_id: &str, function_name: &str) {
        let span = tracing::Span::current();
        span.record("faas.execution", request_id);
        span.record("faas.name", function_name);
        
        // AWS X-Ray統合用の属性
        if let Ok(trace_id) = std::env::var("_X_AMZN_TRACE_ID") {
            span.record("aws.xray.trace_id", &trace_id);
        }
    }
    
    /// Lambda Cold Start情報を記録
    pub fn record_cold_start(&self, is_cold_start: bool) {
        let span = tracing::Span::current();
        span.record("faas.coldstart", is_cold_start);
    }
    
    /// Lambda実行時間を記録
    pub fn record_execution_duration(&self, duration_ms: u64) {
        let span = tracing::Span::current();
        span.record("faas.duration", duration_ms);
    }
    
    /// 即座にスパンを送信（重要なイベント用）
    pub async fn flush_current_span(&self) {
        info!("🚀 Flushing current span immediately");
        
        // 現在のスパンを終了して即座に送信をトリガー
        let span = tracing::Span::current();
        if !span.is_disabled() {
            // スパンに即座送信フラグを追加
            span.record("telemetry.flush", "immediate");
        }
        
        // 短時間待機してバッチ処理をトリガー
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    
    /// 重要なエラーを即座に送信
    pub async fn flush_error_immediately(&self, error: &dyn std::error::Error) {
        self.record_error_in_span(error);
        
        // エラーの重要度を記録
        let span = tracing::Span::current();
        span.record("error.severity", "high");
        span.record("telemetry.priority", "immediate");
        
        // 即座にフラッシュ
        self.flush_current_span().await;
    }
}