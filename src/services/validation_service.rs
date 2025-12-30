use crate::errors::AppError;
use crate::models::Request;
use log::info;
use tracing::instrument;

pub struct ValidationService;

impl ValidationService {
    /// Request validation
    /// Includes intentional errors: array out-of-bounds access, null reference, etc.
    #[instrument(
        name = "validation_service.validate_request",
        fields(
            user.id = %request.user_id,
            tenant.id = %request.tenant_id,
            action = %request.action,
            validation.result = tracing::field::Empty,
            validation.error_type = tracing::field::Empty,
            span.kind = "server"
        )
    )]
    pub fn validate_request(request: &Request) -> Result<(), AppError> {
        info!("Validating request for action: {}", request.action);
        
        // 意図的なエラー1: 配列の範囲外アクセス
        if request.action == "index_error" {
            if let Some(data) = &request.data {
                if let Some(index) = request.index {
                    if index >= data.len() {
                        tracing::Span::current().record("validation.result", "failed");
                        tracing::Span::current().record("validation.error_type", "index_out_of_bounds");
                        return Err(AppError::IndexOutOfBounds {
                            index,
                            length: data.len(),
                        });
                    }
                }
            }
        }
        
        // 意図的なエラー2: Null/None参照エラー（Rustの場合はOption::None）
        if request.action == "null_error" {
            if request.data.is_none() {
                tracing::Span::current().record("validation.result", "failed");
                tracing::Span::current().record("validation.error_type", "null_reference");
                return Err(AppError::NullReferenceError(
                    "Required data field is None".to_string()
                ));
            }
        }
        
        // 意図的なエラー3: 無効なアクション
        if request.action == "invalid_action" {
            tracing::Span::current().record("validation.result", "failed");
            tracing::Span::current().record("validation.error_type", "invalid_action");
            return Err(AppError::ValidationError(
                format!("Invalid action: {}", request.action)
            ));
        }
        
        // 意図的なエラー4: 500エラーテスト用
        if request.action == "error" || request.action == "500" || request.action == "test_error" {
            tracing::Span::current().record("validation.result", "failed");
            tracing::Span::current().record("validation.error_type", "intentional_error");
            return Err(AppError::ValidationError(
                "Intentional 500 error for testing".to_string()
            ));
        }
        
        // 意図的なエラー5: user_idが"error"で始まる場合
        if request.user_id.starts_with("error") {
            tracing::Span::current().record("validation.result", "failed");
            tracing::Span::current().record("validation.error_type", "error_user");
            return Err(AppError::ValidationError(
                format!("Error user detected: {}", request.user_id)
            ));
        }
        
        tracing::Span::current().record("validation.result", "success");
        Ok(())
    }
}
