use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Request {
    pub user_id: String,
    pub tenant_id: String,
    pub action: String,
    pub data: Option<Vec<String>>,
    pub index: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct Response {
    pub message: String,
    pub data: String,
    pub user_id: String,
    pub tenant_id: String,
}

// API Gateway用の構造体
#[derive(Debug, Deserialize)]
pub struct ApiGatewayRequest {
    pub body: Option<String>,
    pub headers: Option<std::collections::HashMap<String, String>>,
    #[serde(rename = "httpMethod")]
    pub http_method: String,
    pub path: String,
}

#[derive(Debug, Serialize)]
pub struct ApiGatewayResponse {
    #[serde(rename = "statusCode")]
    pub status_code: u16,
    pub headers: std::collections::HashMap<String, String>,
    pub body: String,
}
