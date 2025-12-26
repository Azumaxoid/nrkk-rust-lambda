/// HTTP ハンドラー用の自動スパン生成マクロ
/// 
/// 使用例:
/// ```rust
/// #[http_span(route = "/users", method = "POST")]
/// async fn handle_users(request: Request) -> Result<Response, StatusCode> {
///     // 自動的にスパンが作成され、適切な属性が設定される
/// }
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
/// record_http_error!(span, "500", "InternalServerError", "Something went wrong");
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
/// record_http_success!(span, duration_ms);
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
/// record_request_info!(span, request);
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
/// log_trace! {
///     fn my_function() -> Result<(), Error> {
///         // 関数の処理...
///         Ok(())
///     }
/// }
/// ```
#[macro_export]
macro_rules! log_trace {
    (
        $(#[$attr:meta])*
        $vis:vis fn $name:ident($($param:ident: $param_type:ty),*) -> $ret:ty $body:block
    ) => {
        $(#[$attr])*
        $vis fn $name($($param: $param_type),*) -> $ret {
            tracing::info!("🚀 [START] {}", stringify!($name));
            
            // 関数終了時にログを出力するためのDropガード
            struct FunctionTraceGuard {
                func_name: &'static str,
            }
            
            impl Drop for FunctionTraceGuard {
                fn drop(&mut self) {
                    tracing::info!("🏁 [END] {}", self.func_name);
                }
            }
            
            let _guard = FunctionTraceGuard { func_name: stringify!($name) };
            
            // 元の関数の処理を実行
            $body
        }
    };
}