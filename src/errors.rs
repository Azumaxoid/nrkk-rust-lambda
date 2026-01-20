use thiserror::Error;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("Authentication failed for user: {0}")]
    AuthenticationError(String),
    
    #[error("Tenant not found: {0}")]
    TenantNotFound(String),
    
    #[error("User not authorized for tenant: {0}")]
    UnauthorizedUser(String),
    
    #[error("Invalid request: {0}")]
    ValidationError(String),
    
    #[error("Index out of bounds: index {index}, length {length}")]
    IndexOutOfBounds { index: usize, length: usize },
    
    #[error("Null reference error: {0}")]
    NullReferenceError(String),
    
    #[error("Data processing error: {0}")]
    DataProcessingError(String),
    
    #[error("Database error: {0}")]
    DatabaseError(String),
    
    #[error("User not found: {0}")]
    UserNotFound(String),
}

// lambda_runtime::Error は Box<dyn std::error::Error + Send + Sync> のエイリアス
// thiserror が自動的に std::error::Error を実装するため、
// Box::new(err) で直接変換可能
