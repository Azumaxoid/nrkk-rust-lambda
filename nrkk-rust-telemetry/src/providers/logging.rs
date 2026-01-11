//! ログプロバイダーの実装
//! 
//! tracing::info!などのマクロで記録したログは、tracing-opentelemetryレイヤーを通じて
//! spanのイベントとしてOTel Collectorに自動的に送信されます。
//! 
//! 特別なログプロバイダーは不要で、既存のtracingマクロをそのまま使用できます。

use async_trait::async_trait;
use crate::error::TelemetryError;
use crate::config::TelemetryConfig;

/// ログプロバイダートレイト（互換性のため保持）
#[async_trait]
pub trait LoggingProvider: Send + Sync {
    /// プロバイダーを初期化
    async fn init(&self) -> Result<(), TelemetryError>;
    
    /// プロバイダーをシャットダウン
    async fn shutdown(&self) -> Result<(), TelemetryError>;
    
    /// 強制フラッシュ
    async fn force_flush(&self) -> Result<(), TelemetryError>;
}

/// OpenTelemetryログプロバイダー
/// 
/// tracing::info!などのマクロで記録したログは、tracing-opentelemetryレイヤーを通じて
/// spanのイベントとしてOTel Collectorに自動的に送信されます。
pub struct OpenTelemetryLoggingProvider {
    _config: TelemetryConfig,
}

impl OpenTelemetryLoggingProvider {
    /// 新しいプロバイダーを作成
    pub fn new(config: TelemetryConfig) -> Self {
        Self { _config: config }
    }
}

#[async_trait]
impl LoggingProvider for OpenTelemetryLoggingProvider {
    async fn init(&self) -> Result<(), TelemetryError> {
        tracing::info!("📝 OpenTelemetryLoggingProvider initialized");
        tracing::info!("💡 Use tracing::info!(), tracing::error!(), etc. - logs are sent as span events to OTel Collector");
        Ok(())
    }
    
    async fn shutdown(&self) -> Result<(), TelemetryError> {
        tracing::info!("📝 OpenTelemetryLoggingProvider shutdown completed");
        Ok(())
    }
    
    async fn force_flush(&self) -> Result<(), TelemetryError> {
        // ログはspanのイベントとして送信されるため、spanのフラッシュで処理される
        Ok(())
    }
}

/// 標準ログプロバイダー（基本実装）
pub struct StandardLoggingProvider {
    _config: TelemetryConfig,
}

impl StandardLoggingProvider {
    /// 新しいプロバイダーを作成
    pub fn new(config: TelemetryConfig) -> Self {
        Self { _config: config }
    }
}

#[async_trait]
impl LoggingProvider for StandardLoggingProvider {
    async fn init(&self) -> Result<(), TelemetryError> {
        tracing::info!("📝 StandardLoggingProvider initialized");
        Ok(())
    }
    
    async fn shutdown(&self) -> Result<(), TelemetryError> {
        tracing::info!("📝 StandardLoggingProvider shutdown");
        Ok(())
    }
    
    async fn force_flush(&self) -> Result<(), TelemetryError> {
        Ok(())
    }
}