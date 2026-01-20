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
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ApiGatewayRequest {
    pub body: Option<String>,
    #[serde(rename = "isBase64Encoded")]
    pub is_base64_encoded: Option<bool>,
    pub headers: Option<std::collections::HashMap<String, String>>,
    #[serde(rename = "httpMethod")]
    pub http_method: String,
    pub path: String,
    #[serde(rename = "queryStringParameters")]
    pub query_string_parameters: Option<std::collections::HashMap<String, String>>,
    #[serde(rename = "pathParameters")]
    pub path_parameters: Option<std::collections::HashMap<String, String>>,
    #[serde(rename = "requestContext")]
    pub request_context: Option<ApiGatewayRequestContext>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ApiGatewayRequestContext {
    #[serde(rename = "requestId")]
    pub request_id: String,
    pub stage: String,
    #[serde(rename = "httpMethod")]
    pub http_method: String,
    #[serde(rename = "resourcePath")]
    pub resource_path: String,
    pub protocol: String,
    #[serde(rename = "domainName")]
    pub domain_name: Option<String>,
    pub identity: Option<ApiGatewayIdentity>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ApiGatewayIdentity {
    #[serde(rename = "sourceIp")]
    pub source_ip: Option<String>,
    #[serde(rename = "userAgent")]
    pub user_agent: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ApiGatewayResponse {
    #[serde(rename = "statusCode")]
    pub status_code: u16,
    pub headers: std::collections::HashMap<String, String>,
    pub body: String,
}
