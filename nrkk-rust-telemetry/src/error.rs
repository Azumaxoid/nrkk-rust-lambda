//! エラー型の定義

use std::time::Duration;

/// テレメトリ操作のエラー型
#[derive(Debug, thiserror::Error)]
pub enum TelemetryError {
    #[error("初期化エラー: {message}")]
    InitializationError { 
        message: String, 
        #[source] 
        source: Option<Box<dyn std::error::Error + Send + Sync>> 
    },
    
    #[error("設定エラー: {field} - {message}")]
    ConfigurationError { 
        field: String, 
        message: String 
    },
    
    #[error("エクスポートエラー: {provider} - {message}")]
    ExportError { 
        provider: String, 
        message: String 
    },
    
    #[error("プロバイダーエラー: {provider} - {message}")]
    ProviderError { 
        provider: String, 
        message: String 
    },
    
    #[error("OpenTelemetryエラー: {0}")]
    OpenTelemetryError(String),
    
    #[error("タイムアウトエラー: {operation}")]
    TimeoutError { 
        operation: String 
    },
    
    #[error("その他のエラー: {0}")]
    Other(String),
}

impl TelemetryError {
    /// 初期化エラーを作成
    pub fn initialization_error(message: impl Into<String>) -> Self {
        Self::InitializationError {
            message: message.into(),
            source: None,
        }
    }

    /// ソース付き初期化エラーを作成
    pub fn initialization_error_with_source(
        message: impl Into<String>,
        source: Box<dyn std::error::Error + Send + Sync>,
    ) -> Self {
        Self::InitializationError {
            message: message.into(),
            source: Some(source),
        }
    }

    /// 設定エラーを作成
    pub fn configuration_error(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::ConfigurationError {
            field: field.into(),
            message: message.into(),
        }
    }

    /// エクスポートエラーを作成
    pub fn export_error(provider: impl Into<String>, message: impl Into<String>) -> Self {
        Self::ExportError {
            provider: provider.into(),
            message: message.into(),
        }
    }

    /// プロバイダーエラーを作成
    pub fn provider_error(provider: impl Into<String>, message: impl Into<String>) -> Self {
        Self::ProviderError {
            provider: provider.into(),
            message: message.into(),
        }
    }

    /// タイムアウトエラーを作成
    pub fn timeout_error(operation: impl Into<String>) -> Self {
        Self::TimeoutError {
            operation: operation.into(),
        }
    }

    /// シャットダウンエラーを作成
    pub fn shutdown_error(provider: impl Into<String>, message: impl Into<String>) -> Self {
        Self::ProviderError {
            provider: provider.into(),
            message: message.into(),
        }
    }
}

/// リトライ設定
#[derive(Debug, Clone)]
pub struct RetryConfig {
    pub max_attempts: u32,
    pub initial_delay: Duration,
    pub max_delay: Duration,
    pub backoff_multiplier: f64,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            initial_delay: Duration::from_millis(100),
            max_delay: Duration::from_secs(30),
            backoff_multiplier: 2.0,
        }
    }
}