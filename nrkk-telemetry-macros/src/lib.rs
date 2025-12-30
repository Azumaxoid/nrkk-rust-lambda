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