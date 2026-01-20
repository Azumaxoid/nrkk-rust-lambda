//! Spanプロバイダーの定義と共通機能

use async_trait::async_trait;
use opentelemetry::KeyValue;
use std::future::Future;
use backtrace::Backtrace;

use crate::error::TelemetryError;

mod standard;
mod lambda;

pub use lambda::LambdaSpanProvider;
pub use standard::StandardSpanProvider;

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
pub(crate) fn capture_stacktrace() -> String {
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
pub(crate) fn extract_stacktrace_from_error(error: &dyn std::error::Error) -> String {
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
pub fn get_error_type_name(error: &dyn std::error::Error) -> String {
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
    fn create_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> SpanGuard;
    
    /// 手動でspanを作成（非同期処理用）
    fn create_async_span(&self, name: &str, attributes: Option<Vec<KeyValue>>) -> AsyncSpanGuard;
    
    /// 現在のspanを取得
    fn current_span(&self) -> Option<tracing::Span>;
    
    /// spanにエラー情報を記録
    fn record_error_in_span(&self, error: &dyn std::error::Error);
    
    /// HTTPリクエスト情報を記録
    fn record_http_request(&self, method: &str, path: &str, status_code: u16);
    
    /// ユーザー・テナント情報を記録
    fn record_user_info(&self, user_id: &str, tenant_id: &str);
}

