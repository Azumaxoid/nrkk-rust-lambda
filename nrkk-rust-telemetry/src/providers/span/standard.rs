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

/// 標準環境用Spanプロバイダー
pub struct StandardSpanProvider {
    config: TelemetryConfig,
    // TracerProvider（force_flush用）
    tracer_provider: Arc<Mutex<Option<SdkTracerProvider>>>,
}

impl StandardSpanProvider {
    /// 新しいStandardSpanProviderを作成
    pub fn new(config: TelemetryConfig) -> Self {
        Self { 
            config,
            tracer_provider: Arc::new(Mutex::new(None)),
        }
    }
    
    /// TracerProviderを作成
    fn create_tracer_provider(&self) -> Result<SdkTracerProvider, TelemetryError> {
        let resource = Resource::builder()
            .with_attributes([
                KeyValue::new("service.name", self.config.service_name.clone()),
                KeyValue::new("service.version", self.config.service_version.clone()),
                KeyValue::new("deployment.environment", self.config.environment.clone()),
            ])
            .build();
        
        let exporter = match self.config.otlp_protocol {
            OtlpProtocol::Grpc => {
                opentelemetry_otlp::SpanExporter::builder()
                    .with_tonic()
                    .with_endpoint(&self.config.otlp_endpoint)
                    .with_timeout(self.config.export_timeout)
                    .build()
                    .map_err(|e| TelemetryError::initialization_error_with_source(
                        "Failed to create gRPC OTLP exporter",
                        Box::new(e)
                    ))?
            }
            OtlpProtocol::HttpProtobuf => {
                opentelemetry_otlp::SpanExporter::builder()
                    .with_http()
                    .with_endpoint(&self.config.otlp_endpoint)
                    .with_timeout(self.config.export_timeout)
                    .build()
                    .map_err(|e| TelemetryError::initialization_error_with_source(
                        "Failed to create HTTP OTLP exporter",
                        Box::new(e)
                    ))?
            }
            OtlpProtocol::HttpJson => {
                return Err(TelemetryError::configuration_error(
                    "otlp_protocol",
                    "HTTP/JSON protocol is not supported for tracing"
                ));
            }
        };
        
        // 即座エクスポート設定（ブロッキングを回避）
        Ok(SdkTracerProvider::builder()
            .with_batch_exporter(exporter)
            .with_resource(resource)
            .with_id_generator(RandomIdGenerator::default())
            .with_sampler(Sampler::AlwaysOn)
            .build())
    }

    /// LoggerProviderを作成するヘルパーメソッド
    fn create_logger_provider(&self) -> Result<SdkLoggerProvider, TelemetryError> {
        let resource = Resource::builder()
            .with_attributes([
                KeyValue::new("service.name", self.config.service_name.clone()),
                KeyValue::new("service.version", self.config.service_version.clone()),
                KeyValue::new("deployment.environment", self.config.environment.clone()),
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
                        "Failed to create gRPC OTLP log exporter",
                        Box::new(e)
                    ))?
            }
            OtlpProtocol::HttpProtobuf => {
                opentelemetry_otlp::LogExporter::builder()
                    .with_http()
                    .with_endpoint(&self.config.otlp_endpoint) // 必要に応じて /v1/logs を付与
                    .with_timeout(self.config.export_timeout)
                    .build()
                    .map_err(|e| TelemetryError::initialization_error_with_source(
                        "Failed to create HTTP OTLP log exporter",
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

        let logger_provider = SdkLoggerProvider::builder()
            .with_resource(resource)
            .with_batch_exporter(exporter)
            .build();

        Ok(logger_provider)
    }
}

#[async_trait]
impl SpanProvider for StandardSpanProvider {
    async fn init(&self) -> Result<(), TelemetryError> {
        let tracer_provider = self.create_tracer_provider()?;
        
        // グローバルトレーサープロバイダーを設定
        global::set_tracer_provider(tracer_provider.clone());
        
        // TracerProviderを保存（force_flush用）
        {
            let mut provider_guard = self.tracer_provider.lock().unwrap();
            *provider_guard = Some(tracer_provider.clone());
        }

        // ▼ 1. LoggerProviderを作成
        let logger_provider = self.create_logger_provider()?;
        
        // グローバルトレーサープロバイダーを設定
        global::set_tracer_provider(tracer_provider.clone());
        
        // ▼ 2. ログ用のブリッジを作成 (これが otlp_log_layer の正体です)
        // これにより、tracing::info! 等が OTel Logs に変換されます
        let otlp_log_layer = OpenTelemetryTracingBridge::new(&logger_provider);

        // tracing-opentelemetryレイヤーを設定
        let telemetry_layer = tracing_opentelemetry::layer()
            .with_tracer(tracer_provider.tracer("nrkk-rust-telemetry"));
        
        // 環境変数からログレベルを取得、デフォルトはwarn（OpenTelemetry SDKのDEBUGログを抑制）
        let env_filter = std::env::var("RUST_LOG")
            .unwrap_or_else(|_| "info".to_string());

        let subscriber = tracing_subscriber::registry()
            .with(telemetry_layer)
            .with(otlp_log_layer)
            .with(tracing_subscriber::fmt::layer())
            .with(tracing_subscriber::EnvFilter::new(env_filter));
        
        tracing::subscriber::set_global_default(subscriber)
            .map_err(|e| TelemetryError::initialization_error_with_source(
                "Failed to set global tracing subscriber",
                Box::new(e)
            ))?;
        
        // logクレートのログをtracingに転送
        tracing_log::LogTracer::init()
            .map_err(|e| TelemetryError::initialization_error_with_source(
                "Failed to initialize log tracer",
                Box::new(e)
            ))?;
        
        tracing::info!("✅ Standard span provider initialized");
        Ok(())
    }

    async fn shutdown(&self) -> Result<(), TelemetryError> {
        // 強制フラッシュしてからシャットダウン
        self.force_flush().await?;
        tracing::info!("🛑 Standard span provider shutdown completed");
        Ok(())
    }
    
    async fn force_flush(&self) -> Result<(), TelemetryError> {
        eprintln!("📊 StandardSpanProvider: Starting force flush to OTLP collector");
        eprintln!("📊 StandardSpanProvider: OTLP endpoint: {}", self.config.otlp_endpoint);
        eprintln!("📊 StandardSpanProvider: OTLP protocol: {:?}", self.config.otlp_protocol);
        
        // 保存されたTracerProviderを直接フラッシュ
        if let Some(provider) = self.tracer_provider.lock().unwrap().as_ref() {
            eprintln!("📊 StandardSpanProvider: TracerProvider found, attempting flush...");
            
            let flush_start = std::time::Instant::now();
            match provider.force_flush() {
                Ok(_) => {
                    let flush_duration = flush_start.elapsed();
                    eprintln!("✅ StandardSpanProvider: Spans successfully flushed to OTLP collector in {:?}", flush_duration);
                }
                Err(e) => {
                    let flush_duration = flush_start.elapsed();
                    eprintln!("❌ Failed to force flush Standard tracer provider after {:?}: {}", flush_duration, e);
                    eprintln!("❌ Flush error details: {:?}", e);
                    return Err(TelemetryError::export_error(
                        "standard_spans_flush", 
                        format!("Failed to flush: {}", e)
                    ));
                }
            }
        } else {
            eprintln!("⚠️ StandardSpanProvider: Skipping flush - provider not initialized");
        }
        
        eprintln!("🏁 StandardSpanProvider: Force flush completed");
        Ok(())
    }
    
    fn create_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> SpanGuard {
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
        
        // tracingマクロを使用してspanを作成
        let span = if attributes.is_some() {
            // 属性がある場合は動的にフィールドを設定
            let span = tracing::info_span!(
                "manual_span",
                span.name = name,
                span.kind = span_kind
            );
            
            // OpenTelemetry属性を設定
            if let Some(attrs) = attributes {
                let context = span.context();
                let otel_span = context.span();
                for attr in attrs {
                    otel_span.set_attribute(attr);
                }
            }
            
            span
        } else {
            // 属性がない場合はシンプルなspan
            tracing::info_span!(
                "manual_span",
                span.name = name,
                span.kind = span_kind
            )
        };
        
        tracing::debug!("🔧 Manual span created: {}", name);
        SpanGuard::new(span)
    }
    
    fn create_async_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> AsyncSpanGuard {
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
        
        // tracingマクロを使用してspanを作成
        let span = if attributes.is_some() {
            // 属性がある場合は動的にフィールドを設定
            let span = tracing::info_span!(
                "manual_async_span",
                span.name = name,
                span.kind = span_kind
            );
            
            // OpenTelemetry属性を設定
            if let Some(attrs) = attributes {
                let context = span.context();
                let otel_span = context.span();
                for attr in attrs {
                    otel_span.set_attribute(attr);
                }
            }
            
            span
        } else {
            // 属性がない場合はシンプルなspan
            tracing::info_span!(
                "manual_async_span",
                span.name = name,
                span.kind = span_kind
            )
        };
        
        tracing::debug!("🔧 Manual async span created: {}", name);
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
        
        // tracingフィールドにも記録（後方互換性のため）
        span.record("error", true);
        span.record("error.message", error_message.as_str());
        span.record("error.type", error_type.as_str());
        
        // 追加のtracing フィールド
        span.record("exception.type", error_type.as_str());
        span.record("exception.message", error_message.as_str());
        span.record("exception.stacktrace", stacktrace.as_str());
        span.record("stackTrace", stacktrace.as_str());
        
        tracing::error!(
            exception.type = %error_type,
            exception.message = %error_message,
            exception.stacktrace = %stacktrace,
            "🔴 Error recorded in span: {}",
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
        
        tracing::debug!("📝 HTTP request recorded: {} {} -> {}", method, path, status_code);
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
        
        tracing::debug!("👤 User info recorded: user={}, tenant={}", user_id, tenant_id);
    }
}
