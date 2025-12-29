/// HTTP ハンドラー用の自動スパン生成マクロ
/// 
/// 使用例:
/// ```rust
/// use nrkk_rust_lambda::models::{Request, Response};
/// use axum::http::StatusCode;
/// 
/// // マクロの使用例（実際のコードでは#[instrument]アトリビュートとして使用）
/// // #[http_span(route = "/users", method = "POST")]
/// // async fn handle_users(request: Request) -> Result<Response, StatusCode> {
/// //     // 自動的にスパンが作成され、適切な属性が設定される
/// //     Ok(Response::default())
/// // }
/// ```
#[macro_export]
macro_rules! http_span {
    (
        route = $route:expr,
        method = $method:expr,
        name = $name:expr
    ) => {
        tracing::instrument(
            name = $name,
            fields(
                http.method = $method,
                http.route = $route,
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
        )
    };
}

/// エラー記録用のヘルパーマクロ
/// 
/// 使用例:
/// ```rust
/// use tracing::Span;
/// 
/// let span = Span::current();
/// nrkk_rust_lambda::record_http_error!(span, 500, "InternalServerError", "Something went wrong");
/// ```
#[macro_export]
macro_rules! record_http_error {
    ($span:expr, $status_code:expr, $error_type:expr, $error_message:expr) => {
        $span.record("http.response.status_code", $status_code);
        $span.record("error", true);
        $span.record("error.message", $error_message);
        $span.record("error.type", $error_type);
        $span.record("result", "error");
        
        tracing::error!("🔴 Error recorded: {} ({})", $error_message, $error_type);
    };
}

/// 成功記録用のヘルパーマクロ
/// 
/// 使用例:
/// ```rust
/// use tracing::Span;
/// 
/// let span = Span::current();
/// let duration_ms = 100.0;
/// nrkk_rust_lambda::record_http_success!(span, duration_ms);
/// ```
#[macro_export]
macro_rules! record_http_success {
    ($span:expr, $duration_ms:expr) => {
        $span.record("http.response.status_code", "200");
        $span.record("duration_ms", $duration_ms as f64);
        $span.record("result", "success");
    };
}

/// リクエスト情報を記録するヘルパーマクロ
/// 
/// 使用例:
/// ```rust
/// use tracing::Span;
/// use nrkk_rust_lambda::models::Request;
/// 
/// let span = Span::current();
/// let request = Request {
///     user_id: "test-user".to_string(),
///     tenant_id: "test-tenant".to_string(),
///     action: "test-action".to_string(),
///     data: None,
///     index: None,
/// };
/// nrkk_rust_lambda::record_request_info!(span, request);
/// ```
#[macro_export]
macro_rules! record_request_info {
    ($span:expr, $request:expr) => {
        $span.record("user.id", $request.user_id.as_str());
        $span.record("tenant.id", $request.tenant_id.as_str());
        $span.record("action", $request.action.as_str());
    };
}

/// 関数の開始と終了をログ出力するマクロ（アノテーション風）
/// 
/// 使用例:
/// ```rust
/// // マクロの使用例（実際のコードでは以下のように使用）
/// // nrkk_rust_lambda::log_trace! {
/// //     fn my_function() -> Result<(), Box<dyn std::error::Error>> {
/// //         // 関数の処理...
/// //         Ok(())
/// //     }
/// // }
/// ```
#[macro_export]
macro_rules! log_trace {
    (
        $(#[$attr:meta])*
        $vis:vis fn $name:ident($($param:ident: $param_type:ty),*) -> $ret:ty $body:block
    ) => {
        $(#[$attr])*
        $vis fn $name($($param: $param_type),*) -> $ret {
            log::info!("🚀 [START] {}", stringify!($name));
            
            // 関数終了時にログを出力するためのDropガード
            struct FunctionTraceGuard {
                func_name: &'static str,
            }
            
            impl Drop for FunctionTraceGuard {
                fn drop(&mut self) {
                    log::info!("🏁 [END] {}", self.func_name);
                }
            }
            
            let _guard = FunctionTraceGuard { func_name: stringify!($name) };
            
            // 元の関数の処理を実行
            $body
        }
    };
}

/// tracing::instrumentを拡張した宣言的マクロ
/// 
/// 使用例:
/// ```rust
/// use nrkk_rust_lambda::enhanced_instrument;
/// 
/// enhanced_instrument! {
///     name = "handle_request",
///     route = "/api/users", 
///     method = "POST",
///     level = "info",
///     async fn handle_users(request: Request) -> Result<Response, StatusCode> {
///         // 自動的にHTTP関連のフィールドを持つスパンが作成される
///         Ok(Response::default())
///     }
/// }
/// ```
#[macro_export]
macro_rules! enhanced_instrument {
    (
        name = $name:expr,
        route = $route:expr,
        method = $method:expr,
        level = $level:expr,
        $(#[$attr:meta])*
        $vis:vis async fn $fn_name:ident($($param:ident: $param_type:ty),*) -> $ret:ty $body:block
    ) => {
        $(#[$attr])*
        #[tracing::instrument(
            name = $name,
            level = $level,
            fields(
                http.method = $method,
                http.route = $route,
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
        $vis async fn $fn_name($($param: $param_type),*) -> $ret $body
    };
    
    // skip_allオプション付きバージョン
    (
        name = $name:expr,
        route = $route:expr,
        method = $method:expr,
        level = $level:expr,
        skip_all,
        $(#[$attr:meta])*
        $vis:vis async fn $fn_name:ident($($param:ident: $param_type:ty),*) -> $ret:ty $body:block
    ) => {
        $(#[$attr])*
        #[tracing::instrument(
            name = $name,
            level = $level,
            skip_all,
            fields(
                http.method = $method,
                http.route = $route,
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
        $vis async fn $fn_name($($param: $param_type),*) -> $ret $body
    };
    
    // デフォルト値を使用するシンプルバージョン
    (
        route = $route:expr,
        method = $method:expr,
        $(#[$attr:meta])*
        $vis:vis async fn $fn_name:ident($($param:ident: $param_type:ty),*) -> $ret:ty $body:block
    ) => {
        $(#[$attr])*
        #[tracing::instrument(
            name = stringify!($fn_name),
            level = "info",
            fields(
                http.method = $method,
                http.route = $route,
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
        $vis async fn $fn_name($($param: $param_type),*) -> $ret $body
    };
}

/// HTTP エラー記録とメトリクス記録を組み合わせたマクロ
/// 
/// 使用例:
/// ```rust
/// use nrkk_rust_lambda::http_handler_with_metrics;
/// 
/// http_handler_with_metrics! {
///     name = "handle_request",
///     route = "/api/users",
///     method = "POST",
///     counter = "requests_total",
///     histogram = "request_duration",
///     async fn handle_users(request: Request) -> Result<Response, StatusCode> {
///         // 自動的にメトリクスとエラー処理が追加される
///         Ok(Response::default())
///     }
/// }
/// ```
#[macro_export]
macro_rules! http_handler_with_metrics {
    (
        name = $name:expr,
        route = $route:expr,
        method = $method:expr,
        counter = $counter:expr,
        histogram = $histogram:expr,
        $(#[$attr:meta])*
        $vis:vis async fn $fn_name:ident($($param:ident: $param_type:ty),*) -> $ret:ty $body:block
    ) => {
        $(#[$attr])*
        #[tracing::instrument(
            name = $name,
            level = "info",
            fields(
                http.method = $method,
                http.route = $route,
                user.id = tracing::field::Empty,
                tenant.id = tracing::field::Empty,
                action = tracing::field::Empty,
                http.response.status_code = tracing::field::Empty,
                duration_ms = tracing::field::Empty,
                result = tracing::field::Empty,
                error = tracing::field::Empty,
                error.message = tracing::field::Empty,
                error.type = tracing::field::Empty,
                counter = $counter,
                histogram = $histogram
            )
        )]
        $vis async fn $fn_name($($param: $param_type),*) -> $ret {
            let span = tracing::Span::current();
            let start_time = std::time::Instant::now();
            
            // カウンターを増加（実際の実装では適切なメトリクスライブラリを使用）
            tracing::info!("📊 Counter {} incremented", $counter);
            
            let result: $ret = async move $body.await;
            
            let duration_ms = start_time.elapsed().as_millis() as f64;
            span.record("duration_ms", duration_ms);
            
            // ヒストグラムに記録
            tracing::info!("📊 Histogram {} recorded: {}ms", $histogram, duration_ms);
            
            match &result {
                Ok(_) => {
                    span.record("result", "success");
                    span.record("http.response.status_code", "200");
                }
                Err(_) => {
                    span.record("result", "error");
                    span.record("error", true);
                    span.record("http.response.status_code", "500");
                    tracing::error!("🔴 Error in {}", $name);
                }
            }
            
            result
        }
    };
}

/// 自動エラーハンドリング付きのHTTPハンドラーマクロ
/// 
/// 使用例:
/// ```rust
/// use nrkk_rust_lambda::auto_error_handler;
/// 
/// auto_error_handler! {
///     route = "/api/users",
///     method = "POST",
///     async fn handle_users(request: Request) -> Result<Response, Box<dyn std::error::Error + Send + Sync>> {
///         // エラーが発生した場合、自動的にスパンに記録される
///         Ok(Response::default())
///     }
/// }
/// ```
#[macro_export]
macro_rules! auto_error_handler {
    (
        route = $route:expr,
        method = $method:expr,
        $(#[$attr:meta])*
        $vis:vis async fn $fn_name:ident($($param:ident: $param_type:ty),*) -> Result<$ok_type:ty, $err_type:ty> $body:block
    ) => {
        $(#[$attr])*
        #[tracing::instrument(
            name = stringify!($fn_name),
            level = "info",
            fields(
                http.method = $method,
                http.route = $route,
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
        $vis async fn $fn_name($($param: $param_type),*) -> Result<$ok_type, $err_type> {
            let span = tracing::Span::current();
            let start_time = std::time::Instant::now();
            
            let result: Result<$ok_type, $err_type> = async move $body.await;
            
            let duration_ms = start_time.elapsed().as_millis() as f64;
            span.record("duration_ms", duration_ms);
            
            match &result {
                Ok(_) => {
                    span.record("result", "success");
                    span.record("http.response.status_code", "200");
                    tracing::info!("✅ {} completed successfully in {:.2}ms", stringify!($fn_name), duration_ms);
                }
                Err(err) => {
                    span.record("result", "error");
                    span.record("error", true);
                    
                    let error_msg = format!("{:?}", err);
                    span.record("error.message", error_msg.as_str());
                    span.record("error.type", std::any::type_name::<$err_type>());
                    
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
                    
                    tracing::error!("🔴 Error in {} after {:.2}ms: {}", stringify!($fn_name), duration_ms, error_msg);
                }
            }
            
            result
        }
    };
}

/// カスタムフィールド付きのinstrumentマクロ
/// 
/// 使用例:
/// ```rust
/// use nrkk_rust_lambda::custom_instrument;
/// 
/// custom_instrument! {
///     name = "process_order",
///     fields = {
///         order.id = tracing::field::Empty,
///         payment.method = tracing::field::Empty,
///         customer.tier = tracing::field::Empty
///     },
///     async fn process_order(order_id: String) -> Result<String, String> {
///         let span = tracing::Span::current();
///         span.record("order.id", &order_id);
///         span.record("payment.method", "credit_card");
///         span.record("customer.tier", "premium");
///         Ok("processed".to_string())
///     }
/// }
/// ```
#[macro_export]
macro_rules! custom_instrument {
    (
        name = $name:expr,
        fields = { $($field_name:ident.$field_sub:ident = $field_value:expr),* },
        $(#[$attr:meta])*
        $vis:vis async fn $fn_name:ident($($param:ident: $param_type:ty),*) -> $ret:ty $body:block
    ) => {
        $(#[$attr])*
        #[tracing::instrument(
            name = $name,
            level = "info",
            fields(
                $($field_name.$field_sub = $field_value),*
            )
        )]
        $vis async fn $fn_name($($param: $param_type),*) -> $ret $body
    };
}