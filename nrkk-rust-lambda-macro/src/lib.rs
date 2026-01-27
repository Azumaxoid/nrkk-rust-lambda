//! Lambda関数用のプロシージャルマクロ
//! 
//! `#[lambda_handler]`アノテーションを関数に付けることで、
//! 自動的にルートスパンを作成し、テレメトリを記録します。

use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, ItemFn};

/// Lambdaハンドラー関数にルートスパンを作成するマクロ
/// 
/// このマクロは、Lambdaイベントハンドラー関数をラップして、
/// 自動的にルートスパンを作成し、テレメトリを記録します。
/// 
/// # 使用例
/// 
/// ```ignore
/// #[lambda_handler]
/// pub async fn function_handler(event: LambdaEvent<ApiGatewayRequest>) -> Result<ApiGatewayResponse, Error> {
///     // ハンドラー実装
/// }
/// ```
#[proc_macro_attribute]
pub fn lambda_handler(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as ItemFn);
    
    // 関数の属性、可視性、シグネチャを取得
    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let block = &input.block;
    
    // 関数名を取得
    let fn_name = &sig.ident;
    
    // 内部関数名を生成（元の関数名に_suffixを付ける）
    let internal_fn_name = syn::Ident::new(&format!("{}_internal", fn_name), fn_name.span());
    
    // 元の関数のシグネチャからasyncキーワードを除いたシグネチャを作成（内部関数用）
    let mut internal_sig = sig.clone();
    // asyncキーワードを削除（内部関数では既にasync fnとして定義されるため）
    if internal_sig.asyncness.is_some() {
        internal_sig.asyncness = None;
    }
    
    // 元の関数のシグネチャから必要な要素を取得
    let inputs = &sig.inputs;
    let output = &sig.output;
    let generics = &sig.generics;
    let where_clause = &sig.generics.where_clause;
    
    // 元の関数を内部関数として定義
    let original_fn = quote! {
        #(#attrs)*
        async fn #internal_fn_name #generics(#inputs) #output #where_clause {
            #block
        }
    };
    
    // ラップされた関数を生成（元のシグネチャを使用）
    let expanded = quote! {
        #original_fn
        
        #vis async fn #fn_name #generics(#inputs) #output #where_clause {
            use tracing::Instrument;
            // 現在のスパンをクリア（lambda_runtimeが自動生成するスパンを無効化）
            let _clear_context = tracing::Span::none();
            
            // HTTPリクエスト情報からスパン名とトランザクション名を生成
            let span_name = format!("{} {}", event.payload.http_method, event.payload.path);
            let transaction_name = format!("WebTransaction/server/{} {}", event.payload.http_method, event.payload.path);
            let service_name = std::env::var("AWS_LAMBDA_FUNCTION_NAME")
                .unwrap_or_else(|_| "nrkk-rust-lambda".to_string());
            
            // 現在のスパンコンテキストを無効化して新しいルートスパンを作成
            let root_span = tracing::span!(
                parent: tracing::Span::none(),  // 親スパンを明示的にnoneに設定
                tracing::Level::INFO,
                "lambda_invocation",
                otel.kind = "server",
                otel.name = %span_name,
                http.method = %event.payload.http_method,
                http.route = %event.payload.path,
                cloud.account.id = %event.context.invoked_function_arn.split(':').nth(4).unwrap_or("unknown"),
                cloud.region = %std::env::var("AWS_REGION").unwrap_or_else(|_| "unknown".to_string()),
                service.name = %service_name,
                service.version = env!("CARGO_PKG_VERSION"),
            );
            
            async move {
                log::info!("🎯 Custom ROOT span created for Lambda invocation (no parent)");
                log::info!("📊 Span attributes: {} | {}", span_name, transaction_name);
                
                // 元のハンドラー関数を呼び出し
                let result = #internal_fn_name(event).await;
                
                // root_spanを強制flush（telemetry_delegatorを使用）
                log::info!("🚀 Force flushing root span before Lambda completion");
                
                if let Err(e) = nrkk_rust_lambda::telemetry_delegator::force_flush().await {
                    log::warn!("⚠️ Failed to force flush telemetry: {}", e);
                } else {
                    log::info!("✅ Successfully force flushed telemetry");
                }
                
                log::info!("🏁 Root span flush completed");
                result
            }
            .instrument(root_span)
            .await
        }
    };
    
    TokenStream::from(expanded)
}

