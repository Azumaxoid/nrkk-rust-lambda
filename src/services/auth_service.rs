use crate::errors::AppError;
use crate::log_trace;
use log::{info, debug, warn};
use tracing::instrument;

pub struct AuthService;

impl AuthService {
    log_trace! {
        /// ユーザー認証を行う
        /// user_id が "error_auth" の場合は認証エラーを発生させる
        #[instrument(
            name = "auth_service.authenticate",
            fields(
                user.id = %user_id,
                tenant.id = %tenant_id,
                auth.result = tracing::field::Empty,
            )
        )]
        pub fn authenticate(user_id: &str, tenant_id: &str) -> Result<(), AppError> {
            info!("🔍 Authenticating user: {} for tenant: {}", user_id, tenant_id);
            
            let current_span = tracing::Span::current();
            debug!("🔧 Current span ID: {:?}", current_span.id());
            debug!("🔧 Current span metadata: {:?}", current_span.metadata());
            
            // 意図的なエラー: 特定のユーザーIDで認証失敗
            if user_id == "error_auth" {
                warn!("❌ Authentication failed for user: {}", user_id);
                current_span.record("auth.result", "failed");
                return Err(AppError::AuthenticationError(user_id.to_string()));
            }
            
            // 空のユーザーIDはエラー
            if user_id.is_empty() {
                warn!("❌ Authentication failed: empty user_id");
                current_span.record("auth.result", "failed");
                return Err(AppError::AuthenticationError("Empty user_id".to_string()));
            }
            
            info!("✅ Authentication successful for user: {}", user_id);
            current_span.record("auth.result", "success");
            Ok(())
        }
    }
}