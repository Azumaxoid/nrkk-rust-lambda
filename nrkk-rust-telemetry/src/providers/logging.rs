//! ログプロバイダーの実装

use async_trait::async_trait;
use crate::error::TelemetryError;
use crate::config::TelemetryConfig;

/// ログプロバイダートレイト
#[async_trait]
pub trait LoggingProvider: Send + Sync {
    /// プロバイダーを初期化
    async fn init(&self) -> Result<(), TelemetryError>;
    
    /// プロバイダーをシャットダウン
    async fn shutdown(&self) -> Result<(), TelemetryError>;
    
    /// 情報ログを記録
    fn log_info(&self, message: &str);
    
    /// エラーログを記録
    fn log_error(&self, message: &str);
    
    /// デバッグログを記録
    fn log_debug(&self, message: &str);
}

/// 標準ログプロバイダー（基本実装）
pub struct StandardLoggingProvider {
    _config: TelemetryConfig,
}

impl StandardLoggingProvider {
    /// 新しいプロバイダーを作成
    pub fn new(config: TelemetryConfig) -> Self {
        Self {
            _config: config,
        }
    }
}

#[async_trait]
impl LoggingProvider for StandardLoggingProvider {
    async fn init(&self) -> Result<(), TelemetryError> {
        tracing::info!("📝 StandardLoggingProvider initialized (basic implementation)");
        Ok(())
    }
    
    async fn shutdown(&self) -> Result<(), TelemetryError> {
        tracing::info!("📝 StandardLoggingProvider shutdown");
        Ok(())
    }
    
    fn log_info(&self, message: &str) {
        tracing::info!("{}", message);
    }
    
    fn log_error(&self, message: &str) {
        tracing::error!("{}", message);
    }
    
    fn log_debug(&self, message: &str) {
        tracing::debug!("{}", message);
    }
}

/// Lambda ログプロバイダー（基本実装）
pub struct LambdaLoggingProvider {
    _config: TelemetryConfig,
}

impl LambdaLoggingProvider {
    /// 新しいプロバイダーを作成
    pub fn new(config: TelemetryConfig) -> Self {
        Self {
            _config: config,
        }
    }
}

#[async_trait]
impl LoggingProvider for LambdaLoggingProvider {
    async fn init(&self) -> Result<(), TelemetryError> {
        tracing::info!("📝 LambdaLoggingProvider initialized (basic implementation)");
        Ok(())
    }
    
    async fn shutdown(&self) -> Result<(), TelemetryError> {
        tracing::info!("📝 LambdaLoggingProvider shutdown");
        Ok(())
    }
    
    fn log_info(&self, message: &str) {
        tracing::info!("{}", message);
    }
    
    fn log_error(&self, message: &str) {
        tracing::error!("{}", message);
    }
    
    fn log_debug(&self, message: &str) {
        tracing::debug!("{}", message);
    }
}