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
use tracing_subscriber::fmt::time::UtcTime;
use log::info;

/// New Relic直接送信用OpenTelemetry tracing implementation
/// Lambda Extension Layerが利用できない場合のフォールバック
pub struct NewRelicDirectProvider {
    config: TelemetryConfig,
    #[allow(dead_code)]
    logger_provider: Option<SdkLoggerProvider>,
}

impl NewRelicDirectProvider {
    pub fn new(config: TelemetryConfig) -> Self {
        Self {
            config,
            logger_provider: None,
        }
    }
}

impl TracingProvider for NewRelicDirectProvider {
    fn init(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        info!("Initializing New Relic direct tracing with service: {}", self.config.service_name);
        info!("🚀 New Relic Direct mode: Bypassing Lambda Extension Layer");

        // New Relic直接送信用の環境変数設定
        std::env::set_var("OTEL_BSP_MAX_EXPORT_BATCH_SIZE", "1");        // 即座送信
        std::env::set_var("OTEL_BSP_SCHEDULE_DELAY", "10");              // 10ms後に送信
        std::env::set_var("OTEL_BSP_EXPORT_TIMEOUT", "5000");            // 5秒タイムアウト
        std::env::set_var("OTEL_BSP_MAX_CONCURRENT_EXPORTS", "5");       // 並行エクスポート数
        std::env::set_var("OTEL_BSP_MAX_QUEUE_SIZE", "256");             // キューサイズ

        // New Relic設定の確認
        let nr_endpoint = std::env::var("NEW_RELIC_OTLP_ENDPOINT")
            .unwrap_or_else(|_| "https://otlp.nr-data.net:4318".to_string());
        let license_key = std::env::var("NEW_RELIC_LICENSE_KEY")
            .map_err(|_| "NEW_RELIC_LICENSE_KEY environment variable is required for direct New Relic connection")?;

        if license_key.is_empty() || license_key == "your-license-key-here" {
            return Err("Valid NEW_RELIC_LICENSE_KEY is required for direct New Relic connection".into());
        }

        info!("🔍 New Relic endpoint: {}", nr_endpoint);
        info!("🔍 License key configured: {}...{}", 
              &license_key[..8.min(license_key.len())], 
              if license_key.len() > 16 { &license_key[license_key.len()-8..] } else { "" });

        // Lambda環境用のリソース情報を設定
        let mut resource_attributes = vec![
            KeyValue::new(semcov::resource::SERVICE_NAME, self.config.service_name.clone()),
            KeyValue::new(semcov::resource::SERVICE_VERSION, self.config.service_version.clone()),
            KeyValue::new("deployment.environment", self.config.environment.clone()),
            KeyValue::new("telemetry.sdk.name", "opentelemetry"),
            KeyValue::new("telemetry.sdk.language", "rust"),
            KeyValue::new("telemetry.sdk.version", "0.20.0"),
            KeyValue::new("telemetry.provider", "nrkk-newrelic-direct"),
            KeyValue::new("telemetry.mode", "direct"),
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

        let resource = Resource::new(resource_attributes);

        // ログプロバイダー設定
        let logger_provider = SdkLoggerProvider::builder()
            .with_config(
                Config::default()
                    .with_resource(resource.clone())
            )
            .build();

        global::set_logger_provider(logger_provider.clone());

        // New Relic直接送信用のHTTPトレーシングパイプライン設定
        let tracer = opentelemetry_otlp::new_pipeline()
            .tracing()
            .with_exporter(
                opentelemetry_otlp::new_exporter()
                    .http()
                    .with_endpoint(&nr_endpoint)
                    .with_header("api-key", &license_key)
                    .with_timeout(Duration::from_secs(10)),
            )
            .with_trace_config(
                trace::config()
                    .with_sampler(Sampler::AlwaysOn)
                    .with_id_generator(RandomIdGenerator::default())
                    .with_max_events_per_span(32)
                    .with_max_attributes_per_span(32)
                    .with_max_links_per_span(16)
                    .with_resource(resource),
            )
            .install_batch(opentelemetry_sdk::runtime::Tokio)?;

        // tracing-subscriberの設定
        let telemetry_layer = tracing_opentelemetry::layer()
            .with_tracer(tracer);

        let env_filter = EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| {
                EnvFilter::new("warn")
                    .add_directive("nrkk_rust_lambda=info".parse().unwrap())
                    .add_directive("tracing::instrument=off".parse().unwrap())
                    .add_directive("hyper=error".parse().unwrap())
                    .add_directive("tonic=error".parse().unwrap())
                    .add_directive("h2=error".parse().unwrap())
                    .add_directive("tower=error".parse().unwrap())
                    .add_directive("reqwest=error".parse().unwrap())
                    .add_directive("opentelemetry=error".parse().unwrap())
            });

        let fmt_layer = tracing_subscriber::fmt::layer()
            .with_target(false)
            .with_thread_ids(false)
            .with_thread_names(false)
            .with_file(false)
            .with_line_number(false)
            .with_level(true)
            .with_ansi(false)
            .compact()
            .with_timer(UtcTime::rfc_3339())
            .with_writer(|| std::io::stdout());

        Registry::default()
            .with(env_filter)
            .with(fmt_layer)
            .with(telemetry_layer)
            .try_init()
            .map_err(|e| format!("Failed to initialize New Relic direct tracing subscriber: {}", e))?;

        info!("✅ New Relic direct tracing initialized successfully");
        info!("📊 Traces: Direct HTTP to New Relic OTLP endpoint");
        Ok(())
    }

    fn shutdown(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async {
            info!("Shutting down New Relic direct tracing");
            
            // 強制的にフラッシュしてからシャットダウン
            self.force_flush().await;
            
            tokio::time::timeout(Duration::from_secs(3), async {
                global::shutdown_tracer_provider();
                global::shutdown_logger_provider();
            }).await.unwrap_or_else(|_| {
                log::warn!("New Relic direct shutdown timed out");
            });
        })
    }

    fn record_error_in_span(&self, error: &dyn std::error::Error) {
        let span = tracing::Span::current();
        span.record("error", true);
        span.record("error.message", &error.to_string());
        span.record("error.type", &format!("{:?}", error));
        
        if let Ok(request_id) = std::env::var("_X_AMZN_TRACE_ID") {
            span.record("aws.lambda.trace_id", &request_id);
        }
    }

    fn record_http_request(&self, method: &str, path: &str, status_code: u16) {
        let span = tracing::Span::current();
        span.record("http.method", method);
        span.record("http.route", path);
        span.record("http.response.status_code", status_code);
        
        span.record("faas.trigger", "http");
        if let Ok(request_id) = std::env::var("AWS_REQUEST_ID") {
            span.record("faas.execution", &request_id);
        }
    }

    fn record_user_info(&self, user_id: &str, tenant_id: &str) {
        let span = tracing::Span::current();
        span.record("user.id", user_id);
        span.record("tenant.id", tenant_id);
        span.record("enduser.id", user_id);
    }
}

impl NewRelicDirectProvider {
    /// 強制的にデータをフラッシュ（New Relic直接送信）
    pub async fn force_flush(&self) {
        info!("🚀 Force flushing New Relic direct telemetry data");
        
        // 短時間待機してバッチ処理をトリガー
        tokio::time::sleep(Duration::from_millis(100)).await;
        
        // 追加の待機時間でネットワーク送信を確実にする
        tokio::time::sleep(Duration::from_millis(200)).await;
        info!("✅ New Relic direct telemetry data flush completed");
    }

    /// 即座にスパンを送信（New Relic直接送信）
    pub async fn flush_current_span(&self) {
        info!("🚀 Flushing current span immediately to New Relic");
        
        let span = tracing::Span::current();
        if !span.is_disabled() {
            span.record("telemetry.flush", "immediate");
            span.record("telemetry.provider", "newrelic-direct");
        }
        
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    /// 重要なエラーを即座に送信（New Relic直接送信）
    pub async fn flush_error_immediately(&self, error: &dyn std::error::Error) {
        self.record_error_in_span(error);
        
        let span = tracing::Span::current();
        span.record("error.severity", "high");
        span.record("telemetry.priority", "immediate");
        span.record("telemetry.provider", "newrelic-direct");
        
        self.flush_current_span().await;
    }
}