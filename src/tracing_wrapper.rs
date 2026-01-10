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
        let fut = self.inner.call(req.clone());
        
        Box::pin(async move {
            // HTTPリクエスト情報からスパン名とトランザクション名を生成
            let span_name = format!("{} {}", req.payload.http_method, req.payload.path);
            let transaction_name = format!("WebTransaction/server/{} {}", req.payload.http_method, req.payload.path);
            
            // 現在のスパンコンテキストを無効化して新しいルートスパンを作成
            // 大きなオブジェクト（req全体）はスキップし、必要な値のみを記録
            let root_span = tracing::info_span!(
                parent: Span::none(),  // 親スパンを明示的にnoneに設定
                "lambda_invocation",
                otel.kind = "server",
                otel.name = %span_name,
                http.method = %req.payload.http_method,
                http.route = %req.payload.path,
                transaction.name = %transaction_name,
                faas.execution = %req.context.request_id,
                faas.id = %req.context.invoked_function_arn,
                cloud.account.id = %req.context.invoked_function_arn.split(':').nth(4).unwrap_or("unknown"),
                cloud.region = %std::env::var("AWS_REGION").unwrap_or_else(|_| "unknown".to_string()),
                service.name = "nrkk-rust-lambda",
                service.version = env!("CARGO_PKG_VERSION"),
                // 注意: req オブジェクト全体は意図的にスキップ（ログに出力されない）
            );
            
            async move {
                info!("🎯 Custom ROOT span created for Lambda invocation (no parent)");
                info!("📊 Span attributes: {} | {}", span_name, transaction_name);
                fut.await
            }
            .instrument(root_span)
            .await
        })
    }
}