//! Spanプロバイダーの実装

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
use backtrace::Backtrace;
use std::future::Future;
use std::sync::{Arc, Mutex};

use crate::{
    config::{TelemetryConfig, OtlpProtocol},
    error::TelemetryError,
};

/// 手動span作成用のガード
/// 
/// このガードがドロップされるとspanが自動的に終了します。
pub struct SpanGuard {
    span: tracing::Span,
    _entered: tracing::span::Entered<'static>,
    start_time: std::time::Instant,
}

impl SpanGuard {
    /// 新しいSpanGuardを作成
    pub fn new(span: tracing::Span) -> Self {
        // spanをenterして、現在のコンテキストに設定
        let entered = unsafe {
            // SAFETY: SpanGuardの生存期間中はspanが有効
            std::mem::transmute::<tracing::span::Entered<'_>, tracing::span::Entered<'static>>(
                span.enter()
            )
        };
        
        Self {
            span,
            _entered: entered,
            start_time: std::time::Instant::now(),
        }
    }
    
    /// spanへの参照を取得
    pub fn span(&self) -> &tracing::Span {
        &self.span
    }
    
    /// spanに属性を記録
    pub fn record<T>(&self, field: &str, value: T)
    where
        T: tracing::field::Value,
    {
        self.span.record(field, value);
    }
    
    /// 経過時間を取得（ミリ秒）
    pub fn elapsed_ms(&self) -> f64 {
        self.start_time.elapsed().as_millis() as f64
    }
}

/// 非同期処理用のspan ガード
/// 
/// このガードがドロップされるとspanが自動的に終了します。
/// Futureを実装しているため、.awaitで非同期処理の完了を待つことができます。
pub struct AsyncSpanGuard {
    span: tracing::Span,
    _entered: tracing::span::Entered<'static>,
    start_time: std::time::Instant,
}

impl AsyncSpanGuard {
    /// 新しいAsyncSpanGuardを作成
    pub fn new(span: tracing::Span) -> Self {
        // spanをenterして、現在のコンテキストに設定
        let entered = unsafe {
            // SAFETY: AsyncSpanGuardの生存期間中はspanが有効
            std::mem::transmute::<tracing::span::Entered<'_>, tracing::span::Entered<'static>>(
                span.enter()
            )
        };
        
        Self {
            span,
            _entered: entered,
            start_time: std::time::Instant::now(),
        }
    }
    
    /// spanへの参照を取得
    pub fn span(&self) -> &tracing::Span {
        &self.span
    }
    
    /// spanに属性を記録
    pub fn record<T>(&self, field: &str, value: T)
    where
        T: tracing::field::Value,
    {
        self.span.record(field, value);
    }
    
    /// 経過時間を取得（ミリ秒）
    pub fn elapsed_ms(&self) -> f64 {
        self.start_time.elapsed().as_millis() as f64
    }
    
    /// 非同期処理を実行してspanを自動的に管理
    pub async fn in_span<F, T>(self, future: F) -> T
    where
        F: Future<Output = T>,
    {
        let result = future.await;
        // selfがドロップされてspanが終了
        result
    }
}

/// スタックトレースを取得するヘルパー関数
fn capture_stacktrace() -> String {
    // まず標準ライブラリのBacktraceを試す
    let original_backtrace = std::env::var("RUST_BACKTRACE").ok();
    std::env::set_var("RUST_BACKTRACE", "full");
    
    let std_backtrace = std::backtrace::Backtrace::capture();
    
    // 元の環境変数を復元
    match original_backtrace {
        Some(value) => std::env::set_var("RUST_BACKTRACE", value),
        None => std::env::remove_var("RUST_BACKTRACE"),
    }
    
    match std_backtrace.status() {
        std::backtrace::BacktraceStatus::Captured => {
            let trace_str = std_backtrace.to_string();
            if !trace_str.trim().is_empty() && !trace_str.contains("disabled") {
                return trace_str;
            }
        },
        _ => {}
    }
    
    // 標準ライブラリで取得できない場合、backtraceクレートを使用
    let bt = Backtrace::new();
    let frames: Vec<String> = bt.frames()
        .iter()
        .enumerate()
        .filter_map(|(i, frame)| {
            let symbols = frame.symbols();
            if symbols.is_empty() {
                Some(format!("  {}: <unknown>", i))
            } else {
                symbols.first().map(|symbol| {
                    let name = symbol.name()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "<unknown>".to_string());
                    let filename = symbol.filename()
                        .and_then(|f| f.to_str())
                        .unwrap_or("<unknown>");
                    let lineno = symbol.lineno().unwrap_or(0);
                    format!("  {} at {}:{}", name, filename, lineno)
                })
            }
        })
        .take(20) // 最大20フレームまで
        .collect();
    
    if frames.is_empty() {
        // それでも取得できない場合、呼び出し元の情報を記録
        let caller = std::panic::Location::caller();
        format!("Stack trace unavailable. Called from: {}:{}:{}", 
            caller.file(), caller.line(), caller.column())
    } else {
        format!("Stack trace:\n{}", frames.join("\n"))
    }
}

/// エラーからスタックトレースを取得するヘルパー関数
fn extract_stacktrace_from_error(error: &dyn std::error::Error) -> String {
    // エラーの詳細情報を含むデバッグ表現を取得
    let debug_repr = format!("{:?}", error);
    
    // anyhow::Errorの場合、デバッグ表現にスタックトレースが含まれることがある
    if debug_repr.contains("Stack backtrace:") || debug_repr.contains("Caused by:") {
        return debug_repr;
    }
    
    // 標準的なスタックトレースを取得
    capture_stacktrace()
}

/// エラーの型名を取得するヘルパー関数
fn get_error_type_name(error: &dyn std::error::Error) -> String {
    // エラーの具体的な型名を取得
    let type_name = std::any::type_name_of_val(error);
    
    // 型名を簡略化（モジュールパスを除去）
    if let Some(last_part) = type_name.split("::").last() {
        last_part.to_string()
    } else {
        type_name.to_string()
    }
}

/// Spanプロバイダートレイト
#[async_trait]
pub trait SpanProvider: Send + Sync {
    /// プロバイダーを初期化
    async fn init(&self) -> Result<(), TelemetryError>;
    
    /// プロバイダーをシャットダウン
    async fn shutdown(&self) -> Result<(), TelemetryError>;
    
    /// 強制フラッシュ
    async fn force_flush(&self) -> Result<(), TelemetryError>;
    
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
    /// let _span_guard = span_provider.create_span("my_operation", None);
    /// // 何らかの処理
    /// // span_guardがドロップされるとspanが自動的に終了
    /// ```
    fn create_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> SpanGuard;
    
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
    ///     let _span_guard = span_provider.create_async_span("async_operation", None);
    ///     // 非同期処理
    ///     some_async_work().await;
    ///     // span_guardがドロップされるとspanが自動的に終了
    /// }
    /// ```
    fn create_async_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> AsyncSpanGuard;
    
    /// 現在のspanを取得
    /// 
    /// # 戻り値
    /// 現在アクティブなspanへの参照。spanが存在しない場合はNone。
    fn current_span(&self) -> Option<tracing::Span>;
    
    /// spanにエラー情報を記録
    /// 
    /// OpenTelemetry semantic conventions for exceptions に準拠したエラー記録を行います:
    /// - `exception.type`: エラーの型名（簡略化された形式）
    /// - `exception.message`: エラーメッセージ
    /// - `exception.stacktrace`: スタックトレース
    /// 
    /// また、後方互換性のために従来の `error.*` フィールドも記録します。
    /// 
    /// # 例
    /// ```rust
    /// use std::io;
    /// 
    /// let error = io::Error::new(io::ErrorKind::NotFound, "File not found");
    /// span_provider.record_error_in_span(&error);
    /// ```
    fn record_error_in_span(&self, error: &dyn std::error::Error);
    
    /// HTTPリクエスト情報を記録
    fn record_http_request(&self, method: &str, path: &str, status_code: u16);
    
    /// ユーザー・テナント情報を記録
    fn record_user_info(&self, user_id: &str, tenant_id: &str);
}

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
            .with_simple_exporter(exporter)  // バッチではなくシンプルエクスポーター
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
            .unwrap_or_else(|_| "error,nrkk_rust_lambda=info,opentelemetry_sdk=error,opentelemetry=error,opentelemetry_otlp=error".to_string());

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
        tracing::info!("� StandarrdSpanProvider: Starting force flush to OTLP collector");
        tracing::info!("📊 StandardSpanProvider: OTLP endpoint: {}", self.config.otlp_endpoint);
        tracing::info!("📊 StandardSpanProvider: OTLP protocol: {:?}", self.config.otlp_protocol);
        
        // 保存されたTracerProviderを直接フラッシュ
        if let Some(provider) = self.tracer_provider.lock().unwrap().as_ref() {
            tracing::info!("📊 StandardSpanProvider: TracerProvider found, attempting flush...");
            
            let flush_start = std::time::Instant::now();
            match provider.force_flush() {
                Ok(_) => {
                    let flush_duration = flush_start.elapsed();
                    tracing::info!("✅ StandardSpanProvider: Spans successfully flushed to OTLP collector in {:?}", flush_duration);
                }
                Err(e) => {
                    let flush_duration = flush_start.elapsed();
                    tracing::error!("❌ Failed to force flush Standard tracer provider after {:?}: {}", flush_duration, e);
                    tracing::error!("❌ Flush error details: {:?}", e);
                    return Err(TelemetryError::export_error(
                        "standard_spans_flush", 
                        format!("Failed to flush: {}", e)
                    ));
                }
            }
        } else {
            tracing::warn!("⚠️ StandardSpanProvider: Skipping flush - provider not initialized");
        }
        
        tracing::info!("🏁 StandardSpanProvider: Force flush completed");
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
        let current = tracing::Span::current();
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
        
        // tracingフィールドにも記録（後方互換性のため）
        span.record("error", true);
        span.record("error.message", error_message.as_str());
        span.record("error.type", error_type.as_str());
        
        // 追加のtracing フィールド
        span.record("exception.type", error_type.as_str());
        span.record("exception.message", error_message.as_str());
        span.record("exception.stacktrace", stacktrace.as_str());
        
        tracing::error!(
            exception.type = %error_type,
            exception.message = %error_message,
            exception.stacktrace = %stacktrace,
            "🔴 Error recorded in span: {}", error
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
                KeyValue::new("faas.name", 
                    std::env::var("AWS_LAMBDA_FUNCTION_NAME")
                        .unwrap_or_else(|_| "unknown".to_string())
                ),
                KeyValue::new("faas.version", 
                    std::env::var("AWS_LAMBDA_FUNCTION_VERSION")
                        .unwrap_or_else(|_| "$LATEST".to_string())
                ),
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
                    if endpoint.ends_with("/") {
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
                KeyValue::new("faas.name", 
                    std::env::var("AWS_LAMBDA_FUNCTION_NAME")
                        .unwrap_or_else(|_| "unknown".to_string())
                ),
                KeyValue::new("faas.version", 
                    std::env::var("AWS_LAMBDA_FUNCTION_VERSION")
                        .unwrap_or_else(|_| "$LATEST".to_string())
                ),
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
                    if endpoint.ends_with("/") {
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
        // OpenTelemetryの詳細ログを有効化
        // std::env::set_var("OTEL_LOG_LEVEL", "debug");
        // std::env::set_var("RUST_LOG", "debug,opentelemetry_otlp=debug,opentelemetry=debug,tonic=debug,hyper=debug");
        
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
        let current = tracing::Span::current();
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
        
        tracing::error!(
            exception.type = %error_type,
            exception.message = %error_message,
            exception.stacktrace = %stacktrace,
            "🔴 Error recorded in Lambda span: {}", error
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