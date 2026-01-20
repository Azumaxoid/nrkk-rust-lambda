pub mod db_metrics;

pub use db_metrics::{DbOperationMetrics, instrument_db_operation, instrument_db_operation_with_rows};

// Delay processing utility
use log::info;
use tracing::instrument;
use std::time::Duration;

/// Delay processing utility
pub struct DelayUtil;

impl DelayUtil {
    /// 指定された総遅延時間を50ms単位の複数の関数呼び出しに分割して実行
    /// 
    /// # Arguments
    /// * `total_delay_ms` - 総遅延時間（ミリ秒）
    /// * `operation_name` - 操作名（ログ用）
    #[instrument(
        name = "delay_util.simulate_processing",
        fields(
            total_delay_ms = %total_delay_ms,
            operation_name = %operation_name,
            steps_count = tracing::field::Empty,
            span.kind = "server"
        )
    )]
    pub async fn simulate_processing(total_delay_ms: u64, operation_name: &str) {
        const STEP_DURATION_MS: u64 = 50;
        let steps = (total_delay_ms + STEP_DURATION_MS - 1) / STEP_DURATION_MS; // 切り上げ除算
        
        tracing::Span::current().record("steps_count", steps);
        info!("🔄 Starting {} processing simulation: {}ms total, {} steps of {}ms each", 
              operation_name, total_delay_ms, steps, STEP_DURATION_MS);

        for step in 1..=steps {
            let remaining_ms = total_delay_ms.saturating_sub((step - 1) * STEP_DURATION_MS);
            let current_step_ms = std::cmp::min(STEP_DURATION_MS, remaining_ms);
            
            Self::processing_step(step, steps, current_step_ms, operation_name).await;
        }

        info!("✅ Completed {} processing simulation: {}ms total", operation_name, total_delay_ms);
    }

    /// Execute individual processing step (50ms or less)
    #[instrument(
        name = "delay_util.processing_step",
        fields(
            step = %step,
            total_steps = %total_steps,
            step_duration_ms = %step_duration_ms,
            operation_name = %operation_name,
            span.kind = "server"
        )
    )]
    async fn processing_step(step: u64, total_steps: u64, step_duration_ms: u64, operation_name: &str) {
        info!("⚙️  {} processing step {}/{}: {}ms", operation_name, step, total_steps, step_duration_ms);
        
        // Actual delay processing
        tokio::time::sleep(Duration::from_millis(step_duration_ms)).await;
        
        info!("✓ {} step {}/{} completed", operation_name, step, total_steps);
    }

    /// Simulate database operation
    #[instrument(
        name = "delay_util.simulate_database_operation",
        fields(
            operation_type = %operation_type,
            delay_ms = %delay_ms,
            span.kind = "server"
        )
    )]
    pub async fn simulate_database_operation(operation_type: &str, delay_ms: u64) {
        info!("🗄️  Starting database {} operation", operation_type);
        Self::simulate_processing(delay_ms, &format!("database_{}", operation_type)).await;
    }

    /// 外部API呼び出しをシミュレート
    #[instrument(
        name = "delay_util.simulate_external_api_call",
        fields(
            api_name = %api_name,
            delay_ms = %delay_ms,
            span.kind = "server"
        )
    )]
    pub async fn simulate_external_api_call(api_name: &str, delay_ms: u64) {
        info!("🌐 Starting external API call to {}", api_name);
        Self::simulate_processing(delay_ms, &format!("api_{}", api_name)).await;
    }

    /// Simulate computation processing
    #[instrument(
        name = "delay_util.simulate_computation",
        fields(
            computation_type = %computation_type,
            delay_ms = %delay_ms,
            span.kind = "server"
        )
    )]
    pub async fn simulate_computation(computation_type: &str, delay_ms: u64) {
        info!("🧮 Starting {} computation", computation_type);
        Self::simulate_processing(delay_ms, &format!("compute_{}", computation_type)).await;
    }

    /// Simulate file I/O processing
    #[instrument(
        name = "delay_util.simulate_file_io",
        fields(
            io_type = %io_type,
            delay_ms = %delay_ms,
            span.kind = "server"
        )
    )]
    pub async fn simulate_file_io(io_type: &str, delay_ms: u64) {
        info!("📁 Starting file {} operation", io_type);
        Self::simulate_processing(delay_ms, &format!("file_{}", io_type)).await;
    }
}

