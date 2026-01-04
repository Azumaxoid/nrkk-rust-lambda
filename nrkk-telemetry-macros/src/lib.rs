use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, ItemFn, Lit, Meta, Expr, parse::Parse, parse::ParseStream, Token, parenthesized};

// カスタムパーサーを定義
struct MacroArgs {
    args: Vec<MacroArg>,
}

#[derive(Debug)]
enum MacroArg {
    NameValue(Meta),
    Fields(proc_macro2::TokenStream),
    Path(syn::Path),
}

impl Parse for MacroArgs {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut args = Vec::new();
        
        while !input.is_empty() {
            if input.peek(syn::Ident) {
                let ident: syn::Ident = input.parse()?;
                
                if ident == "fields" {
                    // fields(...) の処理 - 内容をそのままトークンストリームとして保持
                    let content;
                    parenthesized!(content in input);
                    
                    let tokens = content.parse::<proc_macro2::TokenStream>()?;
                    args.push(MacroArg::Fields(tokens));
                } else if input.peek(Token![=]) {
                    // name = value の処理
                    input.parse::<Token![=]>()?;
                    let value: syn::Expr = input.parse()?;
                    let meta = Meta::NameValue(syn::MetaNameValue {
                        path: ident.into(),
                        eq_token: syn::Token![=](proc_macro2::Span::call_site()),
                        value,
                    });
                    args.push(MacroArg::NameValue(meta));
                } else {
                    // 単純なパス（skip_allなど）
                    args.push(MacroArg::Path(ident.into()));
                }
            } else {
                // その他のメタデータ
                let meta = input.parse::<Meta>()?;
                args.push(MacroArg::NameValue(meta));
            }
            
            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            }
        }
        
        Ok(MacroArgs { args })
    }
}

/// HTTP handler-specific instrumentation macro
/// 
/// Usage example:
/// ```rust
/// use nrkk_telemetry_macros::instrument_handler;
/// 
/// #[instrument_handler(
///     name = "handle_users",
///     route = "/api/users",
///     method = "POST",
///     level = "info"
/// )]
/// async fn handle_users(Json(request): Json<Request>) -> Json<Value> {
///     // HTTP-related fields and logs are automatically added
///     Json(json!({"status": "success"}))
/// }
/// ```
#[proc_macro_attribute]
pub fn instrument_handler(args: TokenStream, input: TokenStream) -> TokenStream {
    let MacroArgs { args } = parse_macro_input!(args as MacroArgs);
    let input_fn = parse_macro_input!(input as ItemFn);
    
    // デフォルト値
    let mut span_name = None;
    let mut route = None;
    let mut method = None;
    let mut level = "info".to_string();
    let mut skip_all = false;
    let mut skip_fields = Vec::new();
    let mut custom_fields = Vec::new();
    let mut fields_tokens: Option<proc_macro2::TokenStream> = None;
    
    // 引数をパース
    for arg in args {
        match arg {
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("name") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        span_name = Some(lit_str.value());
                    }
                }
            }
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("route") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        route = Some(lit_str.value());
                    }
                }
            }
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("method") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        method = Some(lit_str.value());
                    }
                }
            }
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("level") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        level = lit_str.value();
                    }
                }
            }
            MacroArg::Path(path) if path.is_ident("skip_all") => {
                skip_all = true;
            }
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("skip") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        skip_fields.push(lit_str.value());
                    }
                }
            }
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("field") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        custom_fields.push(lit_str.value());
                    }
                }
            }
            MacroArg::Fields(tokens) => {
                fields_tokens = Some(tokens);
            }
            _ => {}
        }
    }
    
    // methodとrouteが必須
    let method = method.expect("instrument_handler macro requires 'method' parameter");
    let route = route.expect("instrument_handler macro requires 'route' parameter");
    
    let _fn_name = &input_fn.sig.ident;
    let final_span_name = span_name.unwrap_or_else(|| {
        // If name is not specified, auto-generate from method + route (required, so always generated)
        format!("{} {}", method, route)
    });
    
    // レベルをトークンに変換
    let level_token = match level.as_str() {
        "trace" => quote! { tracing::Level::TRACE },
        "debug" => quote! { tracing::Level::DEBUG },
        "info" => quote! { tracing::Level::INFO },
        "warn" => quote! { tracing::Level::WARN },
        "error" => quote! { tracing::Level::ERROR },
        _ => quote! { tracing::Level::INFO },
    };
    
    // Auto-generate transaction.name (required field, so always generated)
    let transaction_name = format!("WebTransaction/server/{} {}", method, route);

    // フィールドを構築
    let fields_clause = if let Some(tokens) = fields_tokens {
        // カスタムフィールドが指定されている場合でも、必須フィールドを追加
        quote! { 
            fields(
                http.route = #route,
                http.request.method = #method,
                //span.kind = "server",
                transaction.name = #transaction_name,
                #tokens
            ) 
        }
    } else {
        // デフォルトのHTTP関連フィールド（必須項目なので必ず設定される）
        let mut fields = Vec::new();
        
        fields.push(quote! { http.route = #route });
        fields.push(quote! { http.request.method = #method });
        //fields.push(quote! { span.kind = "server" });
        
        // transaction.nameフィールドを追加
        fields.push(quote! { transaction.name = #transaction_name });
        
        // 標準フィールド
        fields.extend([
            quote! { user.id = tracing::field::Empty },
            quote! { tenant.id = tracing::field::Empty },
            quote! { action = tracing::field::Empty },
            quote! { http.response.status_code = tracing::field::Empty },
            quote! { duration_ms = tracing::field::Empty },
            quote! { result = tracing::field::Empty },
            quote! { error = tracing::field::Empty },
            quote! { error.message = tracing::field::Empty },
            quote! { error.type = tracing::field::Empty },
        ]);
        
        // カスタムフィールドを追加
        for field in custom_fields {
            let field_ident = syn::Ident::new(&field, proc_macro2::Span::call_site());
            fields.push(quote! { #field_ident = tracing::field::Empty });
        }
        
        quote! { fields(#(#fields),*) }
    };
    
    // skip_allが指定されている場合は引数をスキップ
    let skip_clause = if skip_all {
        quote! { skip_all }
    } else if !skip_fields.is_empty() {
        let skip_idents: Vec<_> = skip_fields.iter()
            .map(|f| syn::Ident::new(f, proc_macro2::Span::call_site()))
            .collect();
        quote! { skip(#(#skip_idents),*) }
    } else {
        quote! {}
    };
    
    let fn_vis = &input_fn.vis;
    let fn_sig = &input_fn.sig;
    let fn_block = &input_fn.block;
    let fn_attrs = &input_fn.attrs;
    
    let expanded = quote! {
        #(#fn_attrs)*
        #[tracing::instrument(
            name = #final_span_name,
            level = #level_token,
            #fields_clause,
            #skip_clause
        )]
        #fn_vis #fn_sig {
            let span = tracing::Span::current();
            let start_time = std::time::Instant::now();
            
            // HTTPメソッドとルートを設定（必須項目なので必ず設定される）
            span.record("http.request.method", #method);
            span.record("http.route", #route);
            
            tracing::info!("🚀 Starting {}", #final_span_name);
            
            let result = async move #fn_block.await;
            
            let duration_ms = start_time.elapsed().as_millis() as f64;
            span.record("duration_ms", duration_ms);
            
            // Inspect Json<Value> contents to determine if it's an error
            let is_error = if let Some(obj) = result.as_object() {
                // Check if "status": "error" exists
                obj.get("status")
                    .and_then(|v| v.as_str())
                    .map(|s| s == "error")
                    .unwrap_or(false)
            } else {
                false
            };
            
            if is_error {
                // In case of error
                span.record("http.response.status_code", 500);
                span.record("result", "error");
                span.record("error", true);
                
                // Extract error message
                if let Some(obj) = result.as_object() {
                    if let Some(error_msg) = obj.get("error").and_then(|v| v.as_str()) {
                        span.record("error.message", error_msg);
                    }
                }
                
                tracing::error!("❌ {} failed after {:.2}ms", #final_span_name, duration_ms);
            } else {
                // 成功の場合
                span.record("http.response.status_code", 200);
                span.record("result", "success");
                tracing::info!("✅ {} completed successfully in {:.2}ms", #final_span_name, duration_ms);
            }
            
            result
        }
    };
    
    TokenStream::from(expanded)
}

/// HTTP error recording procedural macro
/// 
/// Usage example:
/// ```rust
/// use nrkk_telemetry_macros::http_error_span;
/// 
/// #[http_error_span]
/// async fn handle_error() -> Result<Response, (StatusCode, String)> {
///     // If an error occurs, error information is automatically recorded in the span
///     Err((StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong".to_string()))
/// }
/// ```
#[proc_macro_attribute]
pub fn http_error_span(_args: TokenStream, input: TokenStream) -> TokenStream {
    let input_fn = parse_macro_input!(input as ItemFn);
    
    let fn_name = &input_fn.sig.ident;
    let fn_vis = &input_fn.vis;
    let fn_sig = &input_fn.sig;
    let fn_block = &input_fn.block;
    let fn_attrs = &input_fn.attrs;
    
    let expanded = quote! {
        #(#fn_attrs)*
        #fn_vis #fn_sig {
            let span = tracing::Span::current();
            let start_time = std::time::Instant::now();
            
            let result = async move #fn_block.await;
            
            let duration_ms = start_time.elapsed().as_millis() as f64;
            span.record("duration_ms", duration_ms);
            
            match &result {
                Ok(_) => {
                    span.record("result", "success");
                    span.record("http.response.status_code", "200");
                }
                Err(err) => {
                    span.record("result", "error");
                    span.record("error", true);
                    
                    let error_info = format!("{:?}", err);
                    span.record("error.message", error_info.as_str());
                    span.record("error.type", std::any::type_name_of_val(err));
                    
                    if error_info.contains("500") || error_info.contains("INTERNAL_SERVER_ERROR") {
                        span.record("http.response.status_code", "500");
                    } else if error_info.contains("404") || error_info.contains("NOT_FOUND") {
                        span.record("http.response.status_code", "404");
                    } else if error_info.contains("400") || error_info.contains("BAD_REQUEST") {
                        span.record("http.response.status_code", "400");
                    } else {
                        span.record("http.response.status_code", "500");
                    }
                    
                    tracing::error!("🔴 Error in {}: {}", stringify!(#fn_name), error_info);
                }
            }
            
            result
        }
    };
    
    TokenStream::from(expanded)
}

/// AWS Lambda handler instrumentation macro
/// 
/// Automatically extracts AWS Lambda context information and creates appropriate tracing spans.
/// For API Gateway proxy events, also extracts HTTP-related information.
/// 
/// Usage example:
/// ```rust
/// use nrkk_telemetry_macros::instrument_aws_lambda_handler;
/// use lambda_runtime::{Error, LambdaEvent};
/// 
/// #[instrument_aws_lambda_handler(
///     name = "my_lambda_handler",
///     level = "info"
/// )]
/// pub async fn function_handler(event: LambdaEvent<MyRequest>) -> Result<MyResponse, Error> {
///     // AWS Lambda context information is automatically recorded
///     Ok(MyResponse::default())
/// }
/// ```
#[proc_macro_attribute]
pub fn instrument_aws_lambda_handler(args: TokenStream, input: TokenStream) -> TokenStream {
    let MacroArgs { args } = parse_macro_input!(args as MacroArgs);
    let input_fn = parse_macro_input!(input as ItemFn);
    
    // デフォルト値
    let mut span_name = None;
    let mut level = "info".to_string();
    let mut skip_all = false;
    let mut skip_fields = Vec::new();
    let mut custom_fields = Vec::new();
    let mut fields_tokens: Option<proc_macro2::TokenStream> = None;
    let mut extract_http = true; // デフォルトでHTTP情報を抽出
    
    // 引数をパース
    for arg in args {
        match arg {
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("name") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        span_name = Some(lit_str.value());
                    }
                }
            }
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("level") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        level = lit_str.value();
                    }
                }
            }
            MacroArg::Path(path) if path.is_ident("skip_all") => {
                skip_all = true;
            }
            MacroArg::Path(path) if path.is_ident("skip_http") => {
                extract_http = false;
            }
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("skip") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        skip_fields.push(lit_str.value());
                    }
                }
            }
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("field") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        custom_fields.push(lit_str.value());
                    }
                }
            }
            MacroArg::Fields(tokens) => {
                fields_tokens = Some(tokens);
            }
            _ => {}
        }
    }
    
    let fn_name = &input_fn.sig.ident;
    let final_span_name = span_name.unwrap_or_else(|| fn_name.to_string());
    
    // レベルをトークンに変換
    let level_token = match level.as_str() {
        "trace" => quote! { tracing::Level::TRACE },
        "debug" => quote! { tracing::Level::DEBUG },
        "info" => quote! { tracing::Level::INFO },
        "warn" => quote! { tracing::Level::WARN },
        "error" => quote! { tracing::Level::ERROR },
        _ => quote! { tracing::Level::INFO },
    };
    
    // フィールドを構築
    let fields_clause = if let Some(tokens) = fields_tokens {
        // カスタムフィールドが指定されている場合でも、AWS Lambda必須フィールドを追加
        let http_fields = if extract_http {
            quote! {
                http.method = tracing::field::Empty,
                http.route = tracing::field::Empty,
                http.scheme = tracing::field::Empty,
                http.host = tracing::field::Empty,
                http.target = tracing::field::Empty,
                http.user_agent = tracing::field::Empty,
                http.client_ip = tracing::field::Empty,
                http.request.header.host = tracing::field::Empty,
                http.request.method = tracing::field::Empty,
                http.response.status_code = tracing::field::Empty,
                transaction.name = tracing::field::Empty,
            }
        } else {
            quote! {}
        };
        
        quote! { 
            fields(
                aws.requestId = tracing::field::Empty,
                aws.functionName = tracing::field::Empty,
                aws.functionVersion = tracing::field::Empty,
                aws.invokedFunctionArn = tracing::field::Empty,
                aws.remainingTimeInMillis = tracing::field::Empty,
                faas.execution = tracing::field::Empty,
                faas.id = tracing::field::Empty,
                cloud.provider = "aws",
                cloud.platform = "aws_lambda",
                #http_fields
                #tokens
            ) 
        }
    } else {
        // デフォルトのAWS Lambda関連フィールド
        let mut fields = Vec::new();
        
        // AWS Lambda固有フィールド
        fields.extend([
            quote! { aws.requestId = tracing::field::Empty },
            quote! { aws.functionName = tracing::field::Empty },
            quote! { aws.functionVersion = tracing::field::Empty },
            quote! { aws.invokedFunctionArn = tracing::field::Empty },
            quote! { aws.remainingTimeInMillis = tracing::field::Empty },
            quote! { faas.execution = tracing::field::Empty },
            quote! { faas.id = tracing::field::Empty },
            quote! { cloud.provider = "aws" },
            quote! { cloud.platform = "aws_lambda" },
        ]);
        
        // HTTP関連フィールド（extract_httpがtrueの場合）
        if extract_http {
            fields.extend([
                quote! { http.method = tracing::field::Empty },
                quote! { http.route = tracing::field::Empty },
                quote! { http.scheme = tracing::field::Empty },
                quote! { http.host = tracing::field::Empty },
                quote! { http.target = tracing::field::Empty },
                quote! { http.user_agent = tracing::field::Empty },
                quote! { http.client_ip = tracing::field::Empty },
                quote! { http.request.header.host = tracing::field::Empty },
                quote! { http.request.method = tracing::field::Empty },
                quote! { http.response.status_code = tracing::field::Empty },
                quote! { transaction.name = tracing::field::Empty },
            ]);
        }
        
        // 標準フィールド
        fields.extend([
            quote! { user.id = tracing::field::Empty },
            quote! { tenant.id = tracing::field::Empty },
            quote! { action = tracing::field::Empty },
            quote! { duration_ms = tracing::field::Empty },
            quote! { result = tracing::field::Empty },
            quote! { error = tracing::field::Empty },
            quote! { error.message = tracing::field::Empty },
            quote! { error.type = tracing::field::Empty },
        ]);
        
        // カスタムフィールドを追加
        for field in custom_fields {
            let field_ident = syn::Ident::new(&field, proc_macro2::Span::call_site());
            fields.push(quote! { #field_ident = tracing::field::Empty });
        }
        
        quote! { fields(#(#fields),*) }
    };
    
    // skip_allが指定されている場合は引数をスキップ（Lambda macro用）
    let skip_clause = if skip_all {
        quote! { skip_all }
    } else if !skip_fields.is_empty() {
        let skip_idents: Vec<_> = skip_fields.iter()
            .map(|f| syn::Ident::new(f, proc_macro2::Span::call_site()))
            .collect();
        quote! { skip(#(#skip_idents),*) }
    } else {
        // デフォルトでeventをスキップ（payloadの詳細ログを防ぐ）
        quote! { skip(event) }
    };
    
    let fn_vis = &input_fn.vis;
    let fn_sig = &input_fn.sig;
    let fn_block = &input_fn.block;
    let fn_attrs = &input_fn.attrs;
    
    // HTTP情報抽出のコードを生成
    let http_extraction_code = if extract_http {
        quote! {
            // HTTP関連情報を抽出（API Gatewayイベントの場合）
            // payloadを軽量に処理（詳細ログなし）
            let payload_ref = &event.payload;
            
            // 型チェックを行い、API Gatewayイベントの場合のみHTTP情報を抽出
            if let Ok(payload_json) = serde_json::to_value(payload_ref) {
                // HTTP method
                if let Some(method) = payload_json.get("httpMethod").and_then(|v| v.as_str()) {
                    span.record("http.method", method);
                    span.record("http.request.method", method);
                    
                    // HTTP route/path
                    if let Some(path) = payload_json.get("path").and_then(|v| v.as_str()) {
                        span.record("http.route", path);
                        span.record("http.target", path);
                        
                        // transaction.nameを生成
                        let transaction_name = format!("WebTransaction/server/{} {}", method, path);
                        span.record("transaction.name", &transaction_name);
                    }
                }
                
                // HTTP scheme (通常はhttps)
                span.record("http.scheme", "https");
                
                // Host header（エラーハンドリング付き）
                if let Some(headers) = payload_json.get("headers").and_then(|v| v.as_object()) {
                    if let Some(host) = headers.get("Host").and_then(|v| v.as_str()) {
                        span.record("http.host", host);
                        span.record("http.request.header.host", host);
                    }
                }
                
                // Client IP from request context（エラーハンドリング付き）
                if let Some(request_context) = payload_json.get("requestContext").and_then(|v| v.as_object()) {
                    if let Some(identity) = request_context.get("identity").and_then(|v| v.as_object()) {
                        if let Some(source_ip) = identity.get("sourceIp").and_then(|v| v.as_str()) {
                            span.record("http.client_ip", source_ip);
                        }
                    }
                }
            }
        }
    } else {
        quote! {}
    };
    
    let expanded = quote! {
        #(#fn_attrs)*
        #[tracing::instrument(
            name = #final_span_name,
            level = #level_token,
            #fields_clause,
            #skip_clause
        )]
        #fn_vis #fn_sig {
            let span = tracing::Span::current();
            let start_time = std::time::Instant::now();
            
            // Lambda eventからcontextを抽出
            let (payload, context) = event.into_parts();
            let event = lambda_runtime::LambdaEvent::new(payload, context.clone());
            
            // AWS Lambda context情報を自動的に記録
            span.record("aws.requestId", &context.request_id);
            span.record("aws.functionName", &std::env::var("AWS_LAMBDA_FUNCTION_NAME").unwrap_or_else(|_| "unknown".to_string()));
            span.record("aws.functionVersion", &std::env::var("AWS_LAMBDA_FUNCTION_VERSION").unwrap_or_else(|_| "unknown".to_string()));
            span.record("aws.invokedFunctionArn", &context.invoked_function_arn);
            span.record("aws.remainingTimeInMillis", context.deadline);
            span.record("faas.execution", &context.request_id);
            span.record("faas.id", &context.invoked_function_arn);
            
            #http_extraction_code
            
            tracing::info!("🚀 Starting Lambda execution: {}", #final_span_name);
            
            let result = async move {
                #fn_block
            }.await;
            
            let duration_ms = start_time.elapsed().as_millis() as f64;
            span.record("duration_ms", duration_ms);
            
            match &result {
                Ok(_) => {
                    span.record("result", "success");
                    // HTTP情報が抽出されている場合はHTTPステータスコードも記録
                    if #extract_http {
                        span.record("http.response.status_code", 200);
                    }
                    tracing::info!("✅ Lambda execution completed successfully in {:.2}ms", duration_ms);
                }
                Err(err) => {
                    span.record("result", "error");
                    span.record("error", true);
                    
                    let error_msg = format!("{:?}", err);
                    span.record("error.message", error_msg.as_str());
                    span.record("error.type", std::any::type_name_of_val(err));
                    
                    // HTTP情報が抽出されている場合はHTTPエラーステータスコードも記録
                    if #extract_http {
                        // エラーの内容に基づいてHTTPステータスコードを推測
                        if error_msg.contains("400") || error_msg.contains("BAD_REQUEST") {
                            span.record("http.response.status_code", 400);
                        } else if error_msg.contains("404") || error_msg.contains("NOT_FOUND") {
                            span.record("http.response.status_code", 404);
                        } else {
                            span.record("http.response.status_code", 500);
                        }
                    }
                    
                    tracing::error!("❌ Lambda execution failed after {:.2}ms: {}", duration_ms, error_msg);
                }
            }
            
            // Lambda環境では関数終了前に強制的にデータをフラッシュ
            if std::env::var("NRKK_LAMBDA_MODE").is_ok() {
                // エラーの場合は即座にフラッシュ
                if result.is_err() {
                    tracing::warn!("🚀 Immediate flush triggered due to error");
                    
                    // 現在のスパンに即座送信フラグを追加
                    span.record("telemetry.flush", "immediate");
                    span.record("telemetry.priority", "high");
                    
                    // スパンを終了させる
                    drop(span);
                    
                    // 即座送信のための待機時間
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                } else {
                    // 成功の場合は通常のフラッシュ
                    drop(span);
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            }
            
            result
        }
    };
    
    TokenStream::from(expanded)
}

/// Metrics recording procedural macro
/// 
/// Usage example:
/// ```rust
/// use nrkk_telemetry_macros::metrics_instrument;
/// 
/// #[metrics_instrument(
///     counter = "requests_total",
///     histogram = "request_duration"
/// )]
/// async fn handle_request() -> Result<Response, Error> {
///     // Counters and histograms are automatically recorded
///     Ok(Response::default())
/// }
/// ```
#[proc_macro_attribute]
pub fn metrics_instrument(args: TokenStream, input: TokenStream) -> TokenStream {
    let MacroArgs { args } = parse_macro_input!(args as MacroArgs);
    let input_fn = parse_macro_input!(input as ItemFn);
    
    let mut counter_name = None;
    let mut histogram_name = None;
    
    // 引数をパース
    for arg in args {
        match arg {
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("counter") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        counter_name = Some(lit_str.value());
                    }
                }
            }
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("histogram") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        histogram_name = Some(lit_str.value());
                    }
                }
            }
            _ => {}
        }
    }
    
    let fn_vis = &input_fn.vis;
    let fn_sig = &input_fn.sig;
    let fn_block = &input_fn.block;
    let fn_attrs = &input_fn.attrs;
    
    let counter_code = if let Some(counter) = counter_name {
        quote! {
            tracing::info!("📊 Counter {} incremented", #counter);
        }
    } else {
        quote! {}
    };
    
    let histogram_code = if let Some(histogram) = histogram_name {
        quote! {
            tracing::info!("📊 Histogram {} recorded: {}ms", #histogram, duration_ms);
        }
    } else {
        quote! {}
    };
    
    let expanded = quote! {
        #(#fn_attrs)*
        #fn_vis #fn_sig {
            let start_time = std::time::Instant::now();
            
            #counter_code
            
            let result = async move #fn_block.await;
            
            let duration_ms = start_time.elapsed().as_millis() as f64;
            
            #histogram_code
            
            result
        }
    };
    
    TokenStream::from(expanded)
}

/// HTTP handler macro with automatic error handling
/// 
/// Usage example:
/// ```rust
/// use nrkk_telemetry_macros::auto_error_handler;
/// 
/// #[auto_error_handler(
///     route = "/api/users",
///     method = "POST"
/// )]
/// async fn handle_users(request: Request) -> Result<Response, Box<dyn std::error::Error + Send + Sync>> {
///     // If an error occurs, it's automatically recorded in the span
///     Ok(Response::default())
/// }
/// ```
#[proc_macro_attribute]
pub fn auto_error_handler(args: TokenStream, input: TokenStream) -> TokenStream {
    let MacroArgs { args } = parse_macro_input!(args as MacroArgs);
    let input_fn = parse_macro_input!(input as ItemFn);
    
    let mut route = None;
    let mut method = None;
    
    // 引数をパース
    for arg in args {
        match arg {
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("route") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        route = Some(lit_str.value());
                    }
                }
            }
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("method") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        method = Some(lit_str.value());
                    }
                }
            }
            _ => {}
        }
    }
    
    let fn_name = &input_fn.sig.ident;
    let fn_vis = &input_fn.vis;
    let fn_sig = &input_fn.sig;
    let fn_block = &input_fn.block;
    let fn_attrs = &input_fn.attrs;
    
    let route_val = route.unwrap_or_else(|| "unknown".to_string());
    let method_val = method.unwrap_or_else(|| "UNKNOWN".to_string());
    
    let fn_name_str = fn_name.to_string();
    
    let expanded = quote! {
        #(#fn_attrs)*
        #[tracing::instrument(
            name = #fn_name_str,
            level = "info",
            fields(
                http.request.method = #method_val,
                http.route = #route_val,
                user.id = tracing::field::Empty,
                tenant.id = tracing::field::Empty,
                action = tracing::field::Empty,
                http.response.status_code = tracing::field::Empty,
                duration_ms = tracing::field::Empty,
                result = tracing::field::Empty,
                error = tracing::field::Empty,
                error.message = tracing::field::Empty,
                error.type = tracing::field::Empty
            )
        )]
        #fn_vis #fn_sig {
            let span = tracing::Span::current();
            let start_time = std::time::Instant::now();
            
            let result = async move #fn_block.await;
            
            let duration_ms = start_time.elapsed().as_millis() as f64;
            span.record("duration_ms", duration_ms);
            
            match &result {
                Ok(_) => {
                    span.record("result", "success");
                    span.record("http.response.status_code", "200");
                    tracing::info!("✅ {} completed successfully in {:.2}ms", #fn_name_str, duration_ms);
                }
                Err(err) => {
                    span.record("result", "error");
                    span.record("error", true);
                    
                    let error_msg = format!("{:?}", err);
                    span.record("error.message", error_msg.as_str());
                    span.record("error.type", std::any::type_name_of_val(err));
                    
                    // HTTPステータスコードを推測
                    if error_msg.contains("500") || error_msg.contains("INTERNAL_SERVER_ERROR") {
                        span.record("http.response.status_code", "500");
                    } else if error_msg.contains("404") || error_msg.contains("NOT_FOUND") {
                        span.record("http.response.status_code", "404");
                    } else if error_msg.contains("400") || error_msg.contains("BAD_REQUEST") {
                        span.record("http.response.status_code", "400");
                    } else {
                        span.record("http.response.status_code", "500");
                    }
                    
                    tracing::error!("🔴 Error in {} after {:.2}ms: {}", #fn_name_str, duration_ms, error_msg);
                }
            }
            
            result
        }
    };
    
    TokenStream::from(expanded)
}

/// Lambda handler with immediate flush capability
/// 
/// This macro provides immediate telemetry data transmission for critical Lambda functions.
/// Use this for functions that require real-time monitoring or error reporting.
/// 
/// Usage example:
/// ```rust
/// use nrkk_telemetry_macros::instrument_lambda_immediate;
/// use lambda_runtime::{Error, LambdaEvent};
/// 
/// #[instrument_lambda_immediate(
///     name = "critical_lambda_handler",
///     level = "info",
///     flush_on_success = true  // Optional: flush even on success
/// )]
/// pub async fn critical_handler(event: LambdaEvent<MyRequest>) -> Result<MyResponse, Error> {
///     // Telemetry data is sent immediately after function completion
///     Ok(MyResponse::default())
/// }
/// ```
#[proc_macro_attribute]
pub fn instrument_lambda_immediate(args: TokenStream, input: TokenStream) -> TokenStream {
    let MacroArgs { args } = parse_macro_input!(args as MacroArgs);
    let input_fn = parse_macro_input!(input as ItemFn);
    
    // デフォルト値
    let mut span_name = None;
    let mut level = "info".to_string();
    let mut flush_on_success = false;
    let mut flush_timeout_ms = 200u64;
    let mut skip_all = false;
    let mut skip_fields = Vec::new();
    let mut custom_fields = Vec::new();
    let mut fields_tokens: Option<proc_macro2::TokenStream> = None;
    
    // 引数をパース
    for arg in args {
        match arg {
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("name") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        span_name = Some(lit_str.value());
                    }
                }
            }
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("level") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        level = lit_str.value();
                    }
                }
            }
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("flush_timeout_ms") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Int(lit_int) = expr_lit.lit {
                        if let Ok(val) = lit_int.base10_parse::<u64>() {
                            flush_timeout_ms = val;
                        }
                    }
                }
            }
            MacroArg::Path(path) if path.is_ident("flush_on_success") => {
                flush_on_success = true;
            }
            MacroArg::Path(path) if path.is_ident("skip_all") => {
                skip_all = true;
            }
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("skip") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        skip_fields.push(lit_str.value());
                    }
                }
            }
            MacroArg::NameValue(Meta::NameValue(nv)) if nv.path.is_ident("field") => {
                if let Expr::Lit(expr_lit) = nv.value {
                    if let Lit::Str(lit_str) = expr_lit.lit {
                        custom_fields.push(lit_str.value());
                    }
                }
            }
            MacroArg::Fields(tokens) => {
                fields_tokens = Some(tokens);
            }
            _ => {}
        }
    }
    
    let fn_name = &input_fn.sig.ident;
    let final_span_name = span_name.unwrap_or_else(|| format!("{}_immediate", fn_name));
    
    // レベルをトークンに変換
    let level_token = match level.as_str() {
        "trace" => quote! { tracing::Level::TRACE },
        "debug" => quote! { tracing::Level::DEBUG },
        "info" => quote! { tracing::Level::INFO },
        "warn" => quote! { tracing::Level::WARN },
        "error" => quote! { tracing::Level::ERROR },
        _ => quote! { tracing::Level::INFO },
    };
    
    // フィールドを構築（即座送信用の追加フィールド付き）
    let fields_clause = if let Some(tokens) = fields_tokens {
        quote! { 
            fields(
                aws.requestId = tracing::field::Empty,
                aws.functionName = tracing::field::Empty,
                faas.execution = tracing::field::Empty,
                telemetry.flush = "immediate",
                telemetry.priority = "high",
                telemetry.mode = "lambda_immediate",
                #tokens
            ) 
        }
    } else {
        let mut fields = Vec::new();
        
        // 即座送信用の特別なフィールド
        fields.extend([
            quote! { telemetry.flush = "immediate" },
            quote! { telemetry.priority = "high" },
            quote! { telemetry.mode = "lambda_immediate" },
        ]);
        
        // AWS Lambda固有フィールド
        fields.extend([
            quote! { aws.requestId = tracing::field::Empty },
            quote! { aws.functionName = tracing::field::Empty },
            quote! { aws.functionVersion = tracing::field::Empty },
            quote! { faas.execution = tracing::field::Empty },
            quote! { cloud.provider = "aws" },
            quote! { cloud.platform = "aws_lambda" },
        ]);
        
        // 標準フィールド
        fields.extend([
            quote! { duration_ms = tracing::field::Empty },
            quote! { result = tracing::field::Empty },
            quote! { error = tracing::field::Empty },
            quote! { error.message = tracing::field::Empty },
            quote! { error.type = tracing::field::Empty },
        ]);
        
        // カスタムフィールドを追加
        for field in custom_fields {
            let field_ident = syn::Ident::new(&field, proc_macro2::Span::call_site());
            fields.push(quote! { #field_ident = tracing::field::Empty });
        }
        
        quote! { fields(#(#fields),*) }
    };
    
    // skip設定
    let skip_clause = if skip_all {
        quote! { skip_all }
    } else if !skip_fields.is_empty() {
        let skip_idents: Vec<_> = skip_fields.iter()
            .map(|f| syn::Ident::new(f, proc_macro2::Span::call_site()))
            .collect();
        quote! { skip(#(#skip_idents),*) }
    } else {
        quote! { skip(event) }
    };
    
    let fn_vis = &input_fn.vis;
    let fn_sig = &input_fn.sig;
    let fn_block = &input_fn.block;
    let fn_attrs = &input_fn.attrs;
    
    let expanded = quote! {
        #(#fn_attrs)*
        #[tracing::instrument(
            name = #final_span_name,
            level = #level_token,
            #fields_clause,
            #skip_clause
        )]
        #fn_vis #fn_sig {
            let span = tracing::Span::current();
            let start_time = std::time::Instant::now();
            
            // Lambda eventからcontextを抽出
            let (payload, context) = event.into_parts();
            let event = lambda_runtime::LambdaEvent::new(payload, context.clone());
            
            // AWS Lambda context情報を記録
            span.record("aws.requestId", &context.request_id);
            span.record("aws.functionName", &std::env::var("AWS_LAMBDA_FUNCTION_NAME").unwrap_or_else(|_| "unknown".to_string()));
            span.record("faas.execution", &context.request_id);
            
            tracing::info!("🚀 Starting immediate Lambda execution: {}", #final_span_name);
            
            let result = async move {
                #fn_block
            }.await;
            
            let duration_ms = start_time.elapsed().as_millis() as f64;
            span.record("duration_ms", duration_ms);
            
            let should_flush_immediately = match &result {
                Ok(_) => {
                    span.record("result", "success");
                    tracing::info!("✅ Immediate Lambda execution completed successfully in {:.2}ms", duration_ms);
                    #flush_on_success
                }
                Err(err) => {
                    span.record("result", "error");
                    span.record("error", true);
                    
                    let error_msg = format!("{:?}", err);
                    span.record("error.message", error_msg.as_str());
                    span.record("error.type", std::any::type_name_of_val(err));
                    
                    tracing::error!("❌ Immediate Lambda execution failed after {:.2}ms: {}", duration_ms, error_msg);
                    true // Always flush on error
                }
            };
            
            // 即座送信の実行
            if should_flush_immediately {
                tracing::warn!("🚀 Executing immediate telemetry flush");
                
                // スパンを終了させて即座に送信をトリガー
                drop(span);
                
                // 即座送信のための待機時間
                tokio::time::sleep(std::time::Duration::from_millis(#flush_timeout_ms)).await;
                
                tracing::info!("✅ Immediate telemetry flush completed");
            } else {
                // 通常のフラッシュ
                drop(span);
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            
            result
        }
    };
    
    TokenStream::from(expanded)
}