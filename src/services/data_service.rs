use crate::errors::AppError;
use crate::models::Request;
use crate::utils::db_metrics::{DbOperationMetrics, instrument_db_operation};
use log::info;
use tracing::instrument;
use serde_json;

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
    pub async fn process_data(request: &Request) -> Result<String, AppError> {
        eprintln!("📦 [process_data] Called with action: {}", request.action);
        info!("Processing data for action: {}", request.action);
        
        // データ数を記録
        if let Some(data) = &request.data {
            tracing::Span::current().record("data.count", data.len());
        }
        
        let result = match request.action.as_str() {
            "get" => {
                eprintln!("🔄 [process_data] Routing to get_data for action: {}", request.action);
                Self::get_data(request).await
            },
            "create" => {
                eprintln!("🔄 [process_data] Routing to create_data for action: {}", request.action);
                Self::create_data(request).await
            },
            "update" => {
                eprintln!("🔄 [process_data] Routing to update_data for action: {}", request.action);
                Self::update_data(request).await
            },
            "delete" => {
                eprintln!("🔄 [process_data] Routing to delete_data for action: {}", request.action);
                Self::delete_data(request).await
            },
            _ => {
                eprintln!("⚠️ [process_data] Unknown action: {}, returning default response", request.action);
                Ok(format!("Processed action: {}", request.action))
            },
        };
        
        eprintln!("✅ [process_data] Completed for action: {} (success: {})", request.action, result.is_ok());
        result
    }
    
    /// データベースURLを取得（SQLite削除によりモック実装）
    fn get_database_url() -> String {
        // SQLiteはLambda環境では使用不可のため、モック実装
        "Unknown://database".to_string()
    }
    
    /// データベース操作の計装情報を作成
    fn create_db_metrics(operation_name: &str, collection_name: Option<&str>) -> DbOperationMetrics {
        let database_url = Self::get_database_url();
        let mut metrics = DbOperationMetrics::from_database_url(operation_name, &database_url);
        
        if let Some(collection) = collection_name {
            metrics = metrics.with_collection(collection);
        }
        
        // クエリサマリーを設定
        let query_summary = match operation_name {
            "SELECT" => format!("SELECT {}", collection_name.unwrap_or("unknown")),
            "INSERT" => format!("INSERT {}", collection_name.unwrap_or("unknown")),
            "UPDATE" => format!("UPDATE {}", collection_name.unwrap_or("unknown")),
            "DELETE" => format!("DELETE {}", collection_name.unwrap_or("unknown")),
            _ => format!("{} operation", operation_name),
        };
        metrics = metrics.with_query_summary(query_summary);
        
        metrics
    }
    
    #[instrument(
        name = "data_service.get_data",
        fields(
            user.id = %request.user_id,
            tenant.id = %request.tenant_id,
        )
    )]
    pub async fn get_data(request: &Request) -> Result<String, AppError> {
        eprintln!("📊 [get_data] Called for user: {} in tenant: {}", request.user_id, request.tenant_id);
        info!("Getting data for user: {} in tenant: {} (mock implementation - SQLite removed)", request.user_id, request.tenant_id);
        
        // クロージャ内で使うために値をコピー
        let user_id = request.user_id.clone();
        let tenant_id = request.tenant_id.clone();
        
        // データベース操作の計装情報を作成
        let metrics = DbOperationMetrics::new("select")
            .with_query("SELECT * FROM data WHERE user_id = $1 AND tenant_id = $2")
            .with_query_summary("SELECT data");
        
        // instrument_db_operationを使ってデータベース操作を計装
        let result = instrument_db_operation(metrics, async move {
            // データベースアクセスを模擬（300ms待機）
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            
            // SQLite削除により、モックデータを返す
            let mock_data = vec![
                serde_json::json!({
                    "id": 1,
                    "user_id": user_id,
                    "tenant_id": tenant_id,
                    "data": {"message": "Mock data - SQLite removed for Lambda compatibility"},
                    "created_at": chrono::Utc::now().to_rfc3339(),
                    "updated_at": chrono::Utc::now().to_rfc3339(),
                })
            ];
            
            // 返された行数をスパンに記録
            tracing::Span::current().record("db.response.returned_rows", mock_data.len() as u64);
            tracing::Span::current().record("data.count", mock_data.len());
            
            let result_json = serde_json::to_string(&mock_data)
                .map_err(|e| AppError::DataProcessingError(format!("Failed to serialize data: {}", e)))?;
            
            Ok(result_json)
        }).await;
        
        // AppErrorに変換
        match result {
            Ok(result_json) => {
                info!("Retrieved mock data for user: {} in tenant: {}", request.user_id, request.tenant_id);
                Ok(result_json)
            }
            Err(e) => {
                // Box<dyn Error>をAppErrorに変換
                Err(AppError::DataProcessingError(format!("Database operation failed: {}", e)))
            }
        }
    }
    
    #[instrument(
        name = "data_service.create_data",
    )]
    async fn create_data(request: &Request) -> Result<String, AppError> {
        // データベース操作の計装情報を作成
        let metrics = DbOperationMetrics::new("insert")
            .with_query("INSERT INTO data (user_id, tenant_id, data) VALUES ($1, $2, $3)")
            .with_query_summary("INSERT data");
        
        // instrument_db_operationを使ってデータベース操作を計装
        let result = instrument_db_operation(metrics, async {
            // データベースアクセスを模擬（300ms待機）
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            
            if let Some(data) = &request.data {
                Ok(format!("Created {} items", data.len()))
            } else {
                Err(AppError::DataProcessingError("No data provided".to_string()).into())
            }
        }).await;
        
        // AppErrorに変換
        match result {
            Ok(result_json) => Ok(result_json),
            Err(e) => Err(AppError::DataProcessingError(format!("Database operation failed: {}", e)))
        }
    }
    
    #[instrument(
        name = "data_service.update_data",
    )]
    async fn update_data(request: &Request) -> Result<String, AppError> {
        // データベース操作の計装情報を作成
        let metrics = DbOperationMetrics::new("update")
            .with_query("UPDATE data SET data = $1, updated_at = NOW() WHERE user_id = $2 AND tenant_id = $3")
            .with_query_summary("UPDATE data");
        
        // instrument_db_operationを使ってデータベース操作を計装
        let result = instrument_db_operation(metrics, async {
            // データベースアクセスを模擬（300ms待機）
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            
            Ok(format!("Updated data for user: {}", request.user_id))
        }).await;
        
        // AppErrorに変換
        match result {
            Ok(result_json) => Ok(result_json),
            Err(e) => Err(AppError::DataProcessingError(format!("Database operation failed: {}", e)))
        }
    }
    
    #[instrument(
        name = "data_service.delete_data",
    )]
    async fn delete_data(request: &Request) -> Result<String, AppError> {
        // データベース操作の計装情報を作成
        let metrics = DbOperationMetrics::new("delete")
            .with_query("DELETE FROM data WHERE user_id = $1 AND tenant_id = $2")
            .with_query_summary("DELETE data");
        
        // instrument_db_operationを使ってデータベース操作を計装
        let result = instrument_db_operation(metrics, async {
            // データベースアクセスを模擬（300ms待機）
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            
            Ok(format!("Deleted data for user: {}", request.user_id))
        }).await;
        
        // AppErrorに変換
        match result {
            Ok(result_json) => Ok(result_json),
            Err(e) => Err(AppError::DataProcessingError(format!("Database operation failed: {}", e)))
        }
    }
}
