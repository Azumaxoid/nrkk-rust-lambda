use crate::errors::AppError;
use crate::models::Request;
use log::info;
use tracing::instrument;

pub struct DataService;

impl DataService {
    /// Main logic for data processing
    #[instrument(
        name = "data_service.process_data",
        fields(
            user.id = %request.user_id,
            tenant.id = %request.tenant_id,
            action = %request.action,
            data.count = tracing::field::Empty,
        )
    )]
    pub fn process_data(request: &Request) -> Result<String, AppError> {
        info!("Processing data for action: {}", request.action);
        
        // データ数を記録
        if let Some(data) = &request.data {
            tracing::Span::current().record("data.count", data.len());
        }
        
        match request.action.as_str() {
            "get" => Self::get_data(request),
            "create" => Self::create_data(request),
            "update" => Self::update_data(request),
            "delete" => Self::delete_data(request),
            _ => Ok(format!("Processed action: {}", request.action)),
        }
    }
    
    #[instrument(name = "data_service.get_data")]
    fn get_data(request: &Request) -> Result<String, AppError> {
        Ok(format!("Retrieved data for user: {}", request.user_id))
    }
    
    #[instrument(name = "data_service.create_data")]
    fn create_data(request: &Request) -> Result<String, AppError> {
        if let Some(data) = &request.data {
            Ok(format!("Created {} items", data.len()))
        } else {
            Err(AppError::DataProcessingError("No data provided".to_string()))
        }
    }
    
    #[instrument(name = "data_service.update_data")]
    fn update_data(request: &Request) -> Result<String, AppError> {
        Ok(format!("Updated data for user: {}", request.user_id))
    }
    
    #[instrument(name = "data_service.delete_data")]
    fn delete_data(request: &Request) -> Result<String, AppError> {
        Ok(format!("Deleted data for user: {}", request.user_id))
    }
}
