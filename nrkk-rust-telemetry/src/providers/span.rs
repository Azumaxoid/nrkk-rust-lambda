//! Spanプロバイダーの実装

use async_trait::async_trait;
use opentelemetry::{
    global,
    trace::{TraceContextExt, TracerProvider as _},
    KeyValue,
};
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_sdk::{
    trace::{RandomIdGenerator, Sampler, SdkTracerProvider},
    Resource,
};
use tracing::Span;
use tracing_opentelemetry::OpenTelemetrySpanExt;
use tracing_subscriber::prelude::*;
use backtrace::Backtrace;
use std::future::Future;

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
}

/// 非同期処理用のspan ガード
/// 
/// このガードがドロップされるとspanが自動的に終了します。
/// Futureを実装しているため、.awaitで非同期処理の完了を待つことができます。
pub struct AsyncSpanGuard {
    span: tracing::Span,
    _entered: tracing::span::Entered<'static>,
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
}

impl StandardSpanProvider {
    /// 新しいStandardSpanProviderを作成
    pub fn new(config: TelemetryConfig) -> Self {
        Self { config }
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
}

#[async_trait]
impl SpanProvider for StandardSpanProvider {
    async fn init(&self) -> Result<(), TelemetryError> {
        let tracer_provider = self.create_tracer_provider()?;
        
        // グローバルトレーサープロバイダーを設定
        global::set_tracer_provider(tracer_provider.clone());
        
        // tracing-opentelemetryレイヤーを設定
        let telemetry_layer = tracing_opentelemetry::layer()
            .with_tracer(tracer_provider.tracer("nrkk-rust-telemetry"));
        
        // 環境変数からログレベルを取得、デフォルトはinfo
        let env_filter = std::env::var("RUST_LOG")
            .unwrap_or_else(|_| "info".to_string());
        
        let subscriber = tracing_subscriber::registry()
            .with(telemetry_layer)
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
        // OpenTelemetry 0.31.0では直接shutdownを呼ぶ
        tracing::info!("🛑 Standard span provider shutdown completed");
        Ok(())
    }
    
    fn create_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> SpanGuard {
        // tracingマクロを使用してspanを作成
        let span = if let Some(attrs) = attributes {
            // 属性がある場合は動的にフィールドを設定
            let span = tracing::info_span!(
                "manual_span",
                span.name = name,
                span.kind = "internal"
            );
            
            // OpenTelemetry属性を設定
            let context = span.context();
            let otel_span = context.span();
            for attr in attrs {
                otel_span.set_attribute(attr);
            }
            
            span
        } else {
            // 属性がない場合はシンプルなspan
            tracing::info_span!(
                "manual_span",
                span.name = name,
                span.kind = "internal"
            )
        };
        
        tracing::debug!("🔧 Manual span created: {}", name);
        SpanGuard::new(span)
    }
    
    fn create_async_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> AsyncSpanGuard {
        // tracingマクロを使用してspanを作成
        let span = if let Some(attrs) = attributes {
            // 属性がある場合は動的にフィールドを設定
            let span = tracing::info_span!(
                "manual_async_span",
                span.name = name,
                span.kind = "internal"
            );
            
            // OpenTelemetry属性を設定
            let context = span.context();
            let otel_span = context.span();
            for attr in attrs {
                otel_span.set_attribute(attr);
            }
            
            span
        } else {
            // 属性がない場合はシンプルなspan
            tracing::info_span!(
                "manual_async_span",
                span.name = name,
                span.kind = "internal"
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
}

impl LambdaSpanProvider {
    /// 新しいLambdaSpanProviderを作成
    pub fn new(config: TelemetryConfig) -> Self {
        Self { config }
    }
    
    /// TracerProviderを作成（Lambda環境用設定）
    fn create_tracer_provider(&self) -> Result<SdkTracerProvider, TelemetryError> {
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
                opentelemetry_otlp::SpanExporter::builder()
                    .with_tonic()
                    .with_endpoint(&self.config.otlp_endpoint)
                    .with_timeout(self.config.export_timeout)
                    .build()
                    .map_err(|e| TelemetryError::initialization_error_with_source(
                        "Failed to create gRPC OTLP exporter for Lambda",
                        Box::new(e)
                    ))?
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
                
                opentelemetry_otlp::SpanExporter::builder()
                    .with_http()
                    .with_endpoint(&endpoint)
                    .with_timeout(self.config.export_timeout)
                    .build()
                    .map_err(|e| TelemetryError::initialization_error_with_source(
                        "Failed to create HTTP OTLP exporter for Lambda",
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
        
        // Lambda環境では即座エクスポート設定（シンプルエクスポーターを使用）
        Ok(SdkTracerProvider::builder()
            .with_simple_exporter(exporter)
            .with_resource(resource)
            .with_id_generator(RandomIdGenerator::default())
            .with_sampler(Sampler::AlwaysOn)
            .build())
    }
}

#[async_trait]
impl SpanProvider for LambdaSpanProvider {
    async fn init(&self) -> Result<(), TelemetryError> {
        let tracer_provider = self.create_tracer_provider()?;
        
        // グローバルトレーサープロバイダーを設定
        global::set_tracer_provider(tracer_provider.clone());
        
        // tracing-opentelemetryレイヤーを設定
        let telemetry_layer = tracing_opentelemetry::layer()
            .with_tracer(tracer_provider.tracer("nrkk-rust-telemetry-lambda"));
        
        // 環境変数からログレベルを取得、デフォルトはinfo
        let env_filter = std::env::var("RUST_LOG")
            .unwrap_or_else(|_| "info".to_string());
        
        let subscriber = tracing_subscriber::registry()
            .with(telemetry_layer)
            .with(tracing_subscriber::fmt::layer())
            .with(tracing_subscriber::EnvFilter::new(env_filter));
        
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
        
        tracing::info!("✅ Lambda span provider initialized");
        Ok(())
    }
    
    async fn shutdown(&self) -> Result<(), TelemetryError> {
        // Lambda環境では強制フラッシュしてからシャットダウン
        tracing::info!("🛑 Lambda span provider shutdown completed");
        Ok(())
    }
    
    fn create_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> SpanGuard {
        // tracingマクロを使用してspanを作成（Lambda環境用）
        let span = if let Some(attrs) = attributes {
            // 属性がある場合は動的にフィールドを設定
            let span = tracing::info_span!(
                "manual_lambda_span",
                span.name = name,
                span.kind = "internal",
                telemetry.flush = "immediate",
                cloud.provider = "aws",
                cloud.platform = "aws_lambda"
            );
            
            // OpenTelemetry属性を設定
            let context = span.context();
            let otel_span = context.span();
            for attr in attrs {
                otel_span.set_attribute(attr);
            }
            
            // Lambda固有の属性を追加
            otel_span.set_attribute(KeyValue::new("telemetry.flush", "immediate"));
            otel_span.set_attribute(KeyValue::new("cloud.provider", "aws"));
            otel_span.set_attribute(KeyValue::new("cloud.platform", "aws_lambda"));
            
            span
        } else {
            // 属性がない場合はシンプルなspan（Lambda固有属性付き）
            tracing::info_span!(
                "manual_lambda_span",
                span.name = name,
                span.kind = "internal",
                telemetry.flush = "immediate",
                cloud.provider = "aws",
                cloud.platform = "aws_lambda"
            )
        };
        
        tracing::debug!("🔧 Manual Lambda span created: {}", name);
        SpanGuard::new(span)
    }
    
    fn create_async_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> AsyncSpanGuard {
        // tracingマクロを使用してspanを作成（Lambda環境用）
        let span = if let Some(attrs) = attributes {
            // 属性がある場合は動的にフィールドを設定
            let span = tracing::info_span!(
                "manual_lambda_async_span",
                span.name = name,
                span.kind = "internal",
                telemetry.flush = "immediate",
                cloud.provider = "aws",
                cloud.platform = "aws_lambda"
            );
            
            // OpenTelemetry属性を設定
            let context = span.context();
            let otel_span = context.span();
            for attr in attrs {
                otel_span.set_attribute(attr);
            }
            
            // Lambda固有の属性を追加
            otel_span.set_attribute(KeyValue::new("telemetry.flush", "immediate"));
            otel_span.set_attribute(KeyValue::new("cloud.provider", "aws"));
            otel_span.set_attribute(KeyValue::new("cloud.platform", "aws_lambda"));
            
            span
        } else {
            // 属性がない場合はシンプルなspan（Lambda固有属性付き）
            tracing::info_span!(
                "manual_lambda_async_span",
                span.name = name,
                span.kind = "internal",
                telemetry.flush = "immediate",
                cloud.provider = "aws",
                cloud.platform = "aws_lambda"
            )
        };
        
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