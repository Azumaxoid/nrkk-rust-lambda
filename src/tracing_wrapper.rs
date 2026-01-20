//! Lambda関数のトレーシングラッパー
//! 
//! service_fnが自動生成するスパンを回避して、独自の親スパンを作成します。

use lambda_runtime::{Error, LambdaEvent};
use nrkk_rust_lambda::models::{ApiGatewayRequest, ApiGatewayResponse};
use log::info;
use tracing::{Instrument, Span};
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use tower::Service;
use nrkk_rust_lambda::telemetry_delegator;
use nrkk_rust_lambda::transaction_context;

/// ハンドラー関数の型定義
pub type HandlerFn = fn(LambdaEvent<ApiGatewayRequest>) -> Pin<Box<dyn Future<Output = Result<ApiGatewayResponse, Error>> + Send>>;

/// function_handlerを引数として受け取る生のハンドラー
pub struct RawHandler {
    handler_fn: HandlerFn,
}

impl RawHandler {
    pub fn new(handler_fn: HandlerFn) -> Self {
        Self { handler_fn }
    }
}

impl Service<LambdaEvent<ApiGatewayRequest>> for RawHandler {
    type Response = ApiGatewayResponse;
    type Error = Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: LambdaEvent<ApiGatewayRequest>) -> Self::Future {
        (self.handler_fn)(req)
    }
}

/// Service wrapperで親スパンを作成
pub struct TracingWrapper<S> {
    inner: S,
}

impl<S> TracingWrapper<S> {
    pub fn new(inner: S) -> Self {
        Self { inner }
    }
}

impl<S> Service<LambdaEvent<ApiGatewayRequest>> for TracingWrapper<S>
where
    S: Service<LambdaEvent<ApiGatewayRequest>, Response = ApiGatewayResponse, Error = Error>,
    S::Future: Send + 'static,
{
    type Response = ApiGatewayResponse;
    type Error = Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: LambdaEvent<ApiGatewayRequest>) -> Self::Future {
        // 現在のスパンをクリア（lambda_runtimeが自動生成するスパンを無効化）
        // Span::none()を使って新しいコンテキストを作成し、既存のスパンを無視
        // これにより、lambda_runtimeが自動生成するスパンが親スパンとして使われないようにする
        let _clear_context = Span::none();
        
        let fut = self.inner.call(req.clone());
        
        Box::pin(async move {
            // HTTPリクエスト情報からスパン名とトランザクション名を生成
            let span_name = format!("{} {}", req.payload.http_method, req.payload.path);
            let transaction_name = format!("WebTransaction/server/{} {}", req.payload.http_method, req.payload.path);
            let service_name = std::env::var("AWS_LAMBDA_FUNCTION_NAME")
        .unwrap_or_else(|_| "nrkk-rust-lambda".to_string());

            // 現在のスパンコンテキストを無効化して新しいルートスパンを作成
            // 大きなオブジェクト（req全体）はスキップし、必要な値のみを記録
            let root_span = tracing::span!(
                parent: Span::none(),  // 親スパンを明示的にnoneに設定
                tracing::Level::INFO,  // DEBUGレベルに変更してログ出力を抑制
                "lambda_invocation",
                otel.kind = "server",
                otel.name = %span_name,
                http.method = %req.payload.http_method,
                http.route = %req.payload.path,
                transaction.name = %transaction_name,
                transactionName = %transaction_name,
                transaction.type = "Web",
                transactionType = "Web",
                cloud.account.id = %req.context.invoked_function_arn.split(':').nth(4).unwrap_or("unknown"),
                cloud.region = %std::env::var("AWS_REGION").unwrap_or_else(|_| "unknown".to_string()),
                service.name = %service_name,
                service.version = env!("CARGO_PKG_VERSION"),
                // 注意: req オブジェクト全体は意図的にスキップ（ログに出力されない）
            );
            
            async move {
                // transaction.nameとtransaction.typeをtask_localに保存
                transaction_context::set_transaction_name(transaction_name.clone());
                transaction_context::set_transaction_type("Web".to_string());
                
                info!("🎯 Custom ROOT span created for Lambda invocation (no parent)");
                info!("📊 Span attributes: {} | {}", span_name, transaction_name);
                
                // ハンドラーを実行
                let result = fut.await;
                
                // root_spanを強制flush（telemetry_delegatorを使用）
                info!("🚀 Force flushing root span before Lambda completion");
                
                if let Err(e) = telemetry_delegator::force_flush().await {
                    log::warn!("⚠️ Failed to force flush telemetry: {}", e);
                } else {
                    info!("✅ Successfully force flushed telemetry");
                }
                
                info!("🏁 Root span flush completed");
                result
            }
            .instrument(root_span)
            .await
        })
    }
}