use crate::{TelemetryManager, TelemetryConfig};
use crate::compat::{init_telemetry_compat, shutdown_telemetry_compat, CompatTelemetryManager};
use std::sync::OnceLock;

static TELEMETRY_MANAGER: OnceLock<TelemetryManager> = OnceLock::new();
static COMPAT_MANAGER: OnceLock<CompatTelemetryManager> = OnceLock::new();

/// Initialize OpenTelemetry (using backward compatibility layer)
pub fn init_telemetry() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let service_name = std::env::var("OTEL_SERVICE_NAME")
        .unwrap_or_else(|_| "nrkk-rust-lambda".to_string());
    
    let config = TelemetryConfig::new(&service_name);
    
    // 後方互換性レイヤーを使用
    init_telemetry_compat(config.clone())?;
    
    // 既存のAPIとの互換性のため、旧マネージャーも作成
    let manager = TelemetryManager::new(config.clone());
    manager.init()?;
    
    // 互換性マネージャーも保存
    let compat_manager = CompatTelemetryManager::new(config);
    
    // グローバルインスタンスとして保存
    TELEMETRY_MANAGER.set(manager)
        .map_err(|_| "Failed to set global telemetry manager")?;
    
    COMPAT_MANAGER.set(compat_manager)
        .map_err(|_| "Failed to set global compatibility manager")?;
    
    Ok(())
}

/// Shutdown OpenTelemetry
pub async fn shutdown_telemetry() {
    // 後方互換性レイヤーのシャットダウン
    shutdown_telemetry_compat().await;
    
    // 既存マネージャーのシャットダウン
    if let Some(manager) = TELEMETRY_MANAGER.get() {
        manager.shutdown().await;
    }
}

/// Get global TelemetryManager instance (legacy)
#[deprecated(since = "0.2.0", note = "Use the new nrkk-rust-telemetry API instead")]
pub fn get_telemetry_manager() -> Option<&'static TelemetryManager> {
    TELEMETRY_MANAGER.get()
}

/// Get global compatibility manager instance
pub fn get_compat_manager() -> Option<&'static CompatTelemetryManager> {
    COMPAT_MANAGER.get()
}