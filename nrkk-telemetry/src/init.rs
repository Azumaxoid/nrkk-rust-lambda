use crate::{TelemetryManager, TelemetryConfig};
use std::sync::OnceLock;

static TELEMETRY_MANAGER: OnceLock<TelemetryManager> = OnceLock::new();

/// Initialize OpenTelemetry (using new TelemetryManager)
pub fn init_telemetry() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let service_name = std::env::var("OTEL_SERVICE_NAME")
        .unwrap_or_else(|_| "nrkk-rust-lambda".to_string());
    
    let config = TelemetryConfig::new(&service_name);
    let manager = TelemetryManager::new(config);
    
    manager.init()?;
    
    // グローバルインスタンスとして保存
    TELEMETRY_MANAGER.set(manager)
        .map_err(|_| "Failed to set global telemetry manager")?;
    
    Ok(())
}

/// Shutdown OpenTelemetry
pub async fn shutdown_telemetry() {
    if let Some(manager) = TELEMETRY_MANAGER.get() {
        manager.shutdown().await;
    }
}

/// Get global TelemetryManager instance
pub fn get_telemetry_manager() -> Option<&'static TelemetryManager> {
    TELEMETRY_MANAGER.get()
}