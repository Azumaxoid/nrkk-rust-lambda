use crate::errors::AppError;
use log::info;
use tracing::instrument;

pub struct UserService;

impl UserService {
    /// Validate if user belongs to tenant
    /// Generates an error if user_id is "unauthorized_user"
    #[instrument(
        name = "user_service.validate_user",
        fields(
            user.id = %user_id,
            tenant.id = %tenant_id,
            validation.result = tracing::field::Empty,
            span.kind = "server"
        )
    )]
    pub fn validate_user(user_id: &str, tenant_id: &str) -> Result<(), AppError> {
        info!("Validating user: {} for tenant: {}", user_id, tenant_id);
        
        // Intentional error: unauthorized user
        if user_id == "unauthorized_user" {
            tracing::Span::current().record("validation.result", "unauthorized");
            return Err(AppError::UnauthorizedUser(
                format!("User {} not authorized for tenant {}", user_id, tenant_id)
            ));
        }
        
        tracing::Span::current().record("validation.result", "success");
        Ok(())
    }
    
    /// Get user information (simulation)
    #[instrument(
        name = "user_service.get_user_info",
        fields(
            user.id = %user_id,
            span.kind = "server"
        )
    )]
    pub fn get_user_info(user_id: &str) -> Result<String, AppError> {
        info!("Getting user info for: {}", user_id);
        Ok(format!("User info for: {}", user_id))
    }
}
