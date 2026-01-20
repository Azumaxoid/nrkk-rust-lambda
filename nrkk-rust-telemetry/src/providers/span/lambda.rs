use std::sync::{Arc, Mutex};
use async_trait::async_trait;
use opentelemetry::{
    global,
    trace::{TraceContextExt, TracerProvider as _},
    KeyValue,
};
use opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge;
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_sdk::{
    trace::{RandomIdGenerator, Sampler, SdkTracerProvider},
    logs::SdkLoggerProvider,
    Resource,
};
use tracing::Span;
use tracing_opentelemetry::OpenTelemetrySpanExt;
use tracing_subscriber::prelude::*;

use crate::config::{TelemetryConfig, OtlpProtocol};
use crate::error::TelemetryError;
use super::{
    AsyncSpanGuard,
    SpanGuard,
    SpanProvider,
    extract_stacktrace_from_error,
    get_error_type_name,
};

/// Lambda環境用Spanプロバイダー
pub struct LambdaSpanProvider {
    config: TelemetryConfig,
    // TracerProvider（force_flush用）
    tracer_provider: Arc<Mutex<Option<SdkTracerProvider>>>,
}

impl LambdaSpanProvider {
    /// 新しいLambdaSpanProviderを作成
    pub fn new(config: TelemetryConfig) -> Self {
        Self { 
            config,
            tracer_provider: Arc::new(Mutex::new(None)),
        }
    }
    
    /// TracerProviderを作成（Lambda環境用設定）
    fn create_tracer_provider(&self) -> Result<SdkTracerProvider, TelemetryError> {
        tracing::info!("🔧 LambdaSpanProvider: Creating TracerProvider with endpoint: {}", self.config.otlp_endpoint);
        
        let resource = Resource::builder()
            .with_attributes([
                KeyValue::new("service.name", self.config.service_name.clone()),
                KeyValue::new("service.version", self.config.service_version.clone()),
                KeyValue::new("deployment.environment", self.config.environment.clone()),
                KeyValue::new("cloud.provider", "aws"),
                KeyValue::new("cloud.platform", "aws_lambda"),
            ])
            .build();
        
        let exporter = match self.config.otlp_protocol {
            OtlpProtocol::Grpc => {
                tracing::info!("🌐 LambdaSpanProvider: Creating gRPC OTLP exporter for endpoint: {}", self.config.otlp_endpoint);
                opentelemetry_otlp::SpanExporter::builder()
                    .with_tonic()
                    .with_endpoint(&self.config.otlp_endpoint)
                    .with_timeout(self.config.export_timeout)
                    .build()
                    .map_err(|e| {
                        tracing::error!("❌ Failed to create gRPC OTLP exporter: {}", e);
                        TelemetryError::initialization_error_with_source(
                            "Failed to create gRPC OTLP exporter for Lambda",
                            Box::new(e)
                        )
                    })?
            }
            OtlpProtocol::HttpProtobuf => {
                let mut endpoint = self.config.otlp_endpoint.clone();
                
                // Lambda環境の場合、適切なパスを追加
                if std::env::var("AWS_LAMBDA_FUNCTION_NAME").is_ok() && endpoint == "http://localhost:4318" {
                    endpoint = "http://localhost:4318/v1/traces".to_string();
                    tracing::info!("🔧 Lambda environment: Using traces endpoint with path: {}", endpoint);
                } else if !endpoint.ends_with("/v1/traces") && !endpoint.contains("/v1/traces") {
                    if endpoint.ends_with('/') {
                        endpoint.push_str("v1/traces");
                    } else {
                        endpoint.push_str("/v1/traces");
                    }
                }
                
                tracing::info!("🌐 LambdaSpanProvider: Creating HTTP OTLP exporter for endpoint: {}", endpoint);
                tracing::info!("⏱️ LambdaSpanProvider: HTTP timeout set to: {:?}", self.config.export_timeout);
                
                opentelemetry_otlp::SpanExporter::builder()
                    .with_http()
                    .with_endpoint(&endpoint)
                    .with_timeout(self.config.export_timeout)
                    .build()
                    .map_err(|e| {
                        tracing::error!("❌ Failed to create HTTP OTLP exporter for {}: {}", endpoint, e);
                        TelemetryError::initialization_error_with_source(
                            "Failed to create HTTP OTLP exporter for Lambda",
                            Box::new(e)
                        )
                    })?
            }
            OtlpProtocol::HttpJson => {
                return Err(TelemetryError::configuration_error(
                    "otlp_protocol",
                    "HTTP/JSON protocol is not supported for tracing"
                ));
            }
        };
        
        tracing::info!("✅ LambdaSpanProvider: OTLP exporter created successfully");
        
        // Lambda環境では即座エクスポート設定（バッチエクスポーターを使用してforce_flush対応）
        let tracer_provider = SdkTracerProvider::builder()
            .with_simple_exporter(exporter)
            .with_resource(resource)
            .with_id_generator(RandomIdGenerator::default())
            .with_sampler(Sampler::AlwaysOn)
            .build();
            
        tracing::info!("✅ LambdaSpanProvider: TracerProvider created with batch exporter (force_flush compatible)");
        Ok(tracer_provider)
    }

    /// LoggerProviderを作成するヘルパーメソッド（Lambda環境用）
    fn create_logger_provider(&self) -> Result<SdkLoggerProvider, TelemetryError> {
        let resource = Resource::builder()
            .with_attributes([
                KeyValue::new("service.name", self.config.service_name.clone()),
                KeyValue::new("service.version", self.config.service_version.clone()),
                KeyValue::new("deployment.environment", self.config.environment.clone()),
                KeyValue::new("cloud.provider", "aws"),
                KeyValue::new("cloud.platform", "aws_lambda"),
            ])
            .build();

        // エクスポーターのビルド（LogExporter）
        let exporter = match self.config.otlp_protocol {
            OtlpProtocol::Grpc => {
                opentelemetry_otlp::LogExporter::builder()
                    .with_tonic()
                    .with_endpoint(&self.config.otlp_endpoint)
                    .with_timeout(self.config.export_timeout)
                    .build()
                    .map_err(|e| TelemetryError::initialization_error_with_source(
                        "Failed to create gRPC OTLP log exporter for Lambda",
                        Box::new(e)
                    ))?
            }
            OtlpProtocol::HttpProtobuf => {
                let mut endpoint = self.config.otlp_endpoint.clone();
                
                // Lambda環境の場合、適切なパスを追加
                if std::env::var("AWS_LAMBDA_FUNCTION_NAME").is_ok() && endpoint == "http://localhost:4318" {
                    endpoint = "http://localhost:4318/v1/logs".to_string();
                    tracing::info!("🔧 Lambda environment: Using logs endpoint with path: {}", endpoint);
                } else if !endpoint.ends_with("/v1/logs") && !endpoint.contains("/v1/logs") {
                    if endpoint.ends_with('/') {
                        endpoint.push_str("v1/logs");
                    } else {
                        endpoint.push_str("/v1/logs");
                    }
                }
                
                opentelemetry_otlp::LogExporter::builder()
                    .with_http()
                    .with_endpoint(&endpoint)
                    .with_timeout(self.config.export_timeout)
                    .build()
                    .map_err(|e| TelemetryError::initialization_error_with_source(
                        "Failed to create HTTP OTLP log exporter for Lambda",
                        Box::new(e)
                    ))?
            }
            OtlpProtocol::HttpJson => {
                return Err(TelemetryError::configuration_error(
                    "otlp_protocol",
                    "HTTP/JSON protocol is not supported for logging"
                ));
            }
        };

        // Lambda環境では即座エクスポート（バッチではなくシンプルエクスポーター）
        let logger_provider = SdkLoggerProvider::builder()
            .with_resource(resource)
            .with_simple_exporter(exporter)  // バッチではなくシンプルエクスポーター
            .build();

        Ok(logger_provider)
    }
}

#[async_trait]
impl SpanProvider for LambdaSpanProvider {
    async fn init(&self) -> Result<(), TelemetryError> {
        tracing::info!("🚀 LambdaSpanProvider: Initializing with debug logging enabled");
        
        let tracer_provider = self.create_tracer_provider()?;
        
        // グローバルトレーサープロバイダーを設定
        global::set_tracer_provider(tracer_provider.clone());
        
        // TracerProviderを保存（force_flush用）
        {
            let mut provider_guard = self.tracer_provider.lock().unwrap();
            *provider_guard = Some(tracer_provider.clone());
        }
        
        // ▼ 1. LoggerProviderを作成（Lambda環境用）
        let logger_provider = self.create_logger_provider()?;
        
        // ▼ 2. ログ用のブリッジを作成 (これが otlp_log_layer の正体です)
        // これにより、tracing::info! 等が OTel Logs に変換されます
        let otlp_log_layer = OpenTelemetryTracingBridge::new(&logger_provider);
        
        // tracing-opentelemetryレイヤーを設定
        let telemetry_layer = tracing_opentelemetry::layer()
            .with_tracer(tracer_provider.tracer("nrkk-rust-telemetry-lambda"));
        
        // 環境変数からログレベルを取得、デフォルトはwarn（Lambda環境）
        let env_filter = std::env::var("RUST_LOG")
            .unwrap_or_else(|_| "warn".to_string());

        // OpenTelemetry用のフィルタ（spanとログを送信）
        let otel_filter = tracing_subscriber::EnvFilter::new(env_filter.clone());

        // stdio用のフィルタ（コンソール出力を制御）
        let console_filter = std::env::var("RUST_LOG_CONSOLE")
            .unwrap_or_else(|_| "warn".to_string()); // デフォルトでwarnレベル以上のみコンソール出力

        let subscriber = tracing_subscriber::registry()
            .with(telemetry_layer.with_filter(otel_filter.clone()))
            .with(otlp_log_layer.with_filter(otel_filter))
            .with(tracing_subscriber::fmt::layer()
            .with_filter(tracing_subscriber::EnvFilter::new(console_filter)));
        
        tracing::subscriber::set_global_default(subscriber)
            .map_err(|e| TelemetryError::initialization_error_with_source(
                "Failed to set global tracing subscriber for Lambda",
                Box::new(e)
            ))?;
        
        // logクレートのログをtracingに転送
        tracing_log::LogTracer::init()
            .map_err(|e| TelemetryError::initialization_error_with_source(
                "Failed to initialize log tracer for Lambda",
                Box::new(e)
            ))?;
        
        tracing::info!("✅ Lambda span provider initialized with logs via simple exporter");
        Ok(())
    }
    
    async fn shutdown(&self) -> Result<(), TelemetryError> {
        // Lambda環境では強制フラッシュしてからシャットダウン
        self.force_flush().await?;
        tracing::info!("🛑 Lambda span provider shutdown completed");
        Ok(())
    }
    
    async fn force_flush(&self) -> Result<(), TelemetryError> {
        tracing::info!("� LambbdaSpanProvider: Starting immediate flush to OTLP collector");
        tracing::info!("📊 LambdaSpanProvider: OTLP endpoint: {}", self.config.otlp_endpoint);
        tracing::info!("📊 LambdaSpanProvider: OTLP protocol: {:?}", self.config.otlp_protocol);
        tracing::info!("📊 LambdaSpanProvider: Export timeout: {:?}", self.config.export_timeout);
        
        // 保存されたTracerProviderを直接フラッシュ
        if let Some(provider) = self.tracer_provider.lock().unwrap().as_ref() {
            tracing::info!("📊 LambdaSpanProvider: TracerProvider found, attempting immediate flush...");
            
            let flush_start = std::time::Instant::now();
            match provider.force_flush() {
                Ok(_) => {
                    let flush_duration = flush_start.elapsed();
                    tracing::info!("✅ LambdaSpanProvider: Spans successfully flushed to OTLP collector in {:?}", flush_duration);
                    tracing::info!("📡 LambdaSpanProvider: Network request to {} should have been sent", self.config.otlp_endpoint);
                }
                Err(e) => {
                    let flush_duration = flush_start.elapsed();
                    tracing::error!("❌ Failed to force flush Lambda tracer provider after {:?}: {}", flush_duration, e);
                    tracing::error!("❌ Flush error details: {:?}", e);
                    tracing::error!("🔍 Check network connectivity to: {}", self.config.otlp_endpoint);
                    return Err(TelemetryError::export_error(
                        "lambda_spans_flush", 
                        format!("Failed to flush: {}", e)
                    ));
                }
            }
        } else {
            tracing::warn!("⚠️ LambdaSpanProvider: Skipping flush - provider not initialized");
        }
        
        tracing::info!("🏁 LambdaSpanProvider: Force flush completed");
        Ok(())
    }
    
    fn create_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> SpanGuard {
        tracing::info!("🔧 LambdaSpanProvider: Creating manual span: {}", name);
        
        // attributesからspan.kindを確認、デフォルトはserver
        let span_kind = if let Some(ref attrs) = attributes {
            attrs.iter()
                .find(|attr| attr.key.as_str() == "otel.kind")
                .and_then(|attr| {
                    if let opentelemetry::Value::String(ref s) = attr.value {
                        Some(s.as_str())
                    } else {
                        None
                    }
                })
                .unwrap_or("server")
        } else {
            "server"
        };
        
        // tracingマクロを使用してspanを作成（Lambda環境用）
        let span = if attributes.is_some() {
            tracing::info!("🔧 LambdaSpanProvider: Adding attributes to span");
            // 属性がある場合は動的にフィールドを設定
            let span = tracing::info_span!(
                "manual_lambda_span",
                span.name = name,
                span.kind = span_kind,
                telemetry.flush = "immediate",
                cloud.provider = "aws",
                cloud.platform = "aws_lambda"
            );
            
            // OpenTelemetry属性を設定
            if let Some(attrs) = attributes {
                let context = span.context();
                let otel_span = context.span();
                for attr in attrs {
                    otel_span.set_attribute(attr);
                }
            }
            
            // Lambda固有の属性を追加
            let context = span.context();
            let otel_span = context.span();
            otel_span.set_attribute(KeyValue::new("telemetry.flush", "immediate"));
            otel_span.set_attribute(KeyValue::new("cloud.provider", "aws"));
            otel_span.set_attribute(KeyValue::new("cloud.platform", "aws_lambda"));
            
            span
        } else {
            // 属性がない場合はシンプルなspan（Lambda固有属性付き）
            tracing::info_span!(
                "manual_lambda_span",
                span.name = name,
                span.kind = span_kind,
                telemetry.flush = "immediate",
                cloud.provider = "aws",
                cloud.platform = "aws_lambda"
            )
        };
        
        tracing::info!("✅ LambdaSpanProvider: Manual span created successfully: {}", name);
        SpanGuard::new(span)
    }
    
    fn create_async_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> AsyncSpanGuard {
        tracing::info!("🔧 LambdaSpanProvider: Creating async span: {}", name);
        
        // tracingマクロを使用してspanを作成（Lambda環境用）
        let span = tracing::info_span!(
            "manual_lambda_async_span",
            span.name = name,
            span.kind = "server",
            telemetry.flush = "immediate",
            cloud.provider = "aws",
            cloud.platform = "aws_lambda"
        );
        
        // OpenTelemetry属性を安全に設定
        if let Some(attrs) = attributes {
            tracing::info!("🔧 LambdaSpanProvider: Setting {} attributes", attrs.len());
            let context = span.context();
            let otel_span = context.span();
            
            for attr in attrs {
                otel_span.set_attribute(attr);
            }
        }
        
        tracing::debug!("🔧 Manual Lambda async span created: {}", name);
        AsyncSpanGuard::new(span)
    }
    
    fn current_span(&self) -> Option<tracing::Span> {
        let current = Span::current();
        if current.is_disabled() {
            None
        } else {
            Some(current)
        }
    }
    
    fn record_error_in_span(&self, error: &dyn std::error::Error) {
        let span = Span::current();
        let context = span.context();
        let otel_span = context.span();
        
        // OpenTelemetryの標準的なエラー記録
        otel_span.record_error(error);
        otel_span.set_status(opentelemetry::trace::Status::Error {
            description: error.to_string().into(),
        });
        
        // OpenTelemetry semantic conventions for exceptions
        let error_type = get_error_type_name(error);
        let error_message = error.to_string();
        let stacktrace = extract_stacktrace_from_error(error);
        
        // Exception attributes (OpenTelemetry semantic conventions)
        otel_span.set_attribute(KeyValue::new("exception.type", error_type.clone()));
        otel_span.set_attribute(KeyValue::new("exception.message", error_message.clone()));
        otel_span.set_attribute(KeyValue::new("exception.stacktrace", stacktrace.clone()));
        otel_span.set_attribute(KeyValue::new("stackTrace", stacktrace.clone()));
        
        // Lambda環境では即座フラッシュフラグを設定
        otel_span.set_attribute(KeyValue::new("telemetry.flush", "immediate"));
        otel_span.set_attribute(KeyValue::new("telemetry.priority", "high"));
        
        // tracingフィールドにも記録（後方互換性のため）
        span.record("error", true);
        span.record("error.message", error_message.as_str());
        span.record("error.type", error_type.as_str());
        span.record("telemetry.flush", "immediate");
        
        // 追加のtracing フィールド
        span.record("exception.type", error_type.as_str());
        span.record("exception.message", error_message.as_str());
        span.record("exception.stacktrace", stacktrace.as_str());
        span.record("stackTrace", stacktrace.as_str());
        
        tracing::error!(
            exception.type = %error_type,
            exception.message = %error_message,
            exception.stacktrace = %stacktrace,
            "🔴 Error recorded in Lambda span: {}",
            error
        );
    }
    
    fn record_http_request(&self, method: &str, path: &str, status_code: u16) {
        let span = Span::current();
        
        span.record("http.method", method);
        span.record("http.route", path);
        span.record("http.response.status_code", status_code);
        
        // OpenTelemetry semantic conventions
        let context = span.context();
        let otel_span = context.span();
        otel_span.set_attribute(KeyValue::new("http.method", method.to_string()));
        otel_span.set_attribute(KeyValue::new("http.route", path.to_string()));
        otel_span.set_attribute(KeyValue::new("http.response.status_code", status_code as i64));
        
        // Lambda環境では追加のメタデータ
        if let Ok(request_id) = std::env::var("AWS_REQUEST_ID") {
            otel_span.set_attribute(KeyValue::new("aws.request_id", request_id));
        }
        
        tracing::debug!("📝 HTTP request recorded in Lambda: {} {} -> {}", method, path, status_code);
    }
    
    fn record_user_info(&self, user_id: &str, tenant_id: &str) {
        let span = Span::current();
        
        span.record("user.id", user_id);
        span.record("tenant.id", tenant_id);
        
        // OpenTelemetry attributes
        let context = span.context();
        let otel_span = context.span();
        otel_span.set_attribute(KeyValue::new("user.id", user_id.to_string()));
        otel_span.set_attribute(KeyValue::new("tenant.id", tenant_id.to_string()));
        
        tracing::debug!("👤 User info recorded in Lambda: user={}, tenant={}", user_id, tenant_id);
    }
}
