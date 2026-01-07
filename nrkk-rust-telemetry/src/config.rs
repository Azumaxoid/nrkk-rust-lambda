//! テレメトリ設定

use std::collections::HashMap;
use std::time::Duration;
use crate::error::TelemetryError;

/// OTLPプロトコル
#[derive(Debug, Clone)]
pub enum OtlpProtocol {
    Grpc,
    HttpProtobuf,
    HttpJson,
}

impl Default for OtlpProtocol {
    fn default() -> Self {
        Self::Grpc
    }
}

/// テレメトリ設定
#[derive(Debug, Clone)]
pub struct TelemetryConfig {
    pub service_name: String,
    pub service_version: String,
    pub environment: String,
    pub otlp_endpoint: String,
    pub otel_endpoint: String, // 後方互換性のため
    pub otlp_protocol: OtlpProtocol,
    pub export_timeout: Duration,
    pub batch_timeout: Duration,
    pub max_export_batch_size: usize,
    pub headers: HashMap<String, String>,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        // Lambda環境では適切なデフォルト設定を使用
        let (endpoint, protocol) = if std::env::var("AWS_LAMBDA_FUNCTION_NAME").is_ok() {
            // Lambda環境ではHTTPプロトコルを使用
            ("http://localhost:4318".to_string(), OtlpProtocol::HttpProtobuf)
        } else {
            // 通常環境ではgRPCを使用
            ("http://localhost:4317".to_string(), OtlpProtocol::Grpc)
        };
        
        Self {
            service_name: "nrkk-rust-telemetry".to_string(),
            service_version: "0.1.0".to_string(),
            environment: "development".to_string(),
            otlp_endpoint: endpoint.clone(),
            otel_endpoint: endpoint, // 後方互換性のため
            otlp_protocol: protocol,
            export_timeout: Duration::from_secs(30),
            batch_timeout: Duration::from_secs(5),
            max_export_batch_size: 512,
            headers: HashMap::new(),
        }
    }
}

/// テレメトリ設定ビルダー
pub struct TelemetryConfigBuilder {
    config: TelemetryConfig,
}

impl TelemetryConfig {
    /// 新しいビルダーを作成
    pub fn builder() -> TelemetryConfigBuilder {
        TelemetryConfigBuilder {
            config: Self::default(),
        }
    }

    /// 環境変数から設定を読み込み
    pub fn from_env() -> Result<Self, TelemetryError> {
        let mut config = Self::default();

        if let Ok(service_name) = std::env::var("OTEL_SERVICE_NAME") {
            config.service_name = service_name;
        }

        if let Ok(service_version) = std::env::var("OTEL_SERVICE_VERSION") {
            config.service_version = service_version;
        }

        if let Ok(environment) = std::env::var("OTEL_ENVIRONMENT") {
            config.environment = environment;
        }

        if let Ok(endpoint) = std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT") {
            // Lambda環境では適切なパスを自動追加
            if std::env::var("AWS_LAMBDA_FUNCTION_NAME").is_ok() && endpoint == "http://localhost:4318" {
                // Lambda Extension Layerの場合、パスは自動的にSDKが追加するため、ベースURLのみ設定
                config.otlp_endpoint = endpoint.clone();
                config.otel_endpoint = endpoint; // 後方互換性のため
                tracing::info!("🔧 Lambda environment detected, using endpoint: {}", config.otlp_endpoint);
            } else {
                config.otlp_endpoint = endpoint.clone();
                config.otel_endpoint = endpoint; // 後方互換性のため
            }
        }

        if let Ok(protocol) = std::env::var("OTEL_EXPORTER_OTLP_PROTOCOL") {
            config.otlp_protocol = match protocol.as_str() {
                "grpc" => OtlpProtocol::Grpc,
                "http/protobuf" => OtlpProtocol::HttpProtobuf,
                "http/json" => OtlpProtocol::HttpJson,
                _ => return Err(TelemetryError::configuration_error(
                    "OTEL_EXPORTER_OTLP_PROTOCOL",
                    format!("Unsupported protocol: {}", protocol),
                )),
            };
        }

        if let Ok(timeout) = std::env::var("OTEL_EXPORTER_OTLP_TIMEOUT") {
            match timeout.parse::<u64>() {
                Ok(seconds) => config.export_timeout = Duration::from_secs(seconds),
                Err(_) => return Err(TelemetryError::configuration_error(
                    "OTEL_EXPORTER_OTLP_TIMEOUT",
                    "Invalid timeout value",
                )),
            }
        }

        Ok(config)
    }

    /// 設定を検証
    pub fn validate(&self) -> Result<(), TelemetryError> {
        if self.service_name.is_empty() {
            return Err(TelemetryError::configuration_error(
                "service_name",
                "Service name cannot be empty",
            ));
        }

        if self.otlp_endpoint.is_empty() {
            return Err(TelemetryError::configuration_error(
                "otlp_endpoint",
                "OTLP endpoint cannot be empty",
            ));
        }

        if self.export_timeout.is_zero() {
            return Err(TelemetryError::configuration_error(
                "export_timeout",
                "Export timeout must be greater than zero",
            ));
        }

        if self.max_export_batch_size == 0 {
            return Err(TelemetryError::configuration_error(
                "max_export_batch_size",
                "Max export batch size must be greater than zero",
            ));
        }

        Ok(())
    }
}

impl TelemetryConfigBuilder {
    /// サービス名を設定
    pub fn service_name(mut self, name: impl Into<String>) -> Self {
        self.config.service_name = name.into();
        self
    }

    /// サービスバージョンを設定
    pub fn service_version(mut self, version: impl Into<String>) -> Self {
        self.config.service_version = version.into();
        self
    }

    /// 環境を設定
    pub fn environment(mut self, env: impl Into<String>) -> Self {
        self.config.environment = env.into();
        self
    }

    /// OTLPエンドポイントを設定
    pub fn otlp_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        let endpoint = endpoint.into();
        self.config.otlp_endpoint = endpoint.clone();
        self.config.otel_endpoint = endpoint; // 後方互換性のため
        self
    }

    /// OTLPプロトコルを設定
    pub fn otlp_protocol(mut self, protocol: OtlpProtocol) -> Self {
        self.config.otlp_protocol = protocol;
        self
    }

    /// エクスポートタイムアウトを設定
    pub fn export_timeout(mut self, timeout: Duration) -> Self {
        self.config.export_timeout = timeout;
        self
    }

    /// バッチタイムアウトを設定
    pub fn batch_timeout(mut self, timeout: Duration) -> Self {
        self.config.batch_timeout = timeout;
        self
    }

    /// 最大エクスポートバッチサイズを設定
    pub fn max_export_batch_size(mut self, size: usize) -> Self {
        self.config.max_export_batch_size = size;
        self
    }

    /// ヘッダーを追加
    pub fn header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.config.headers.insert(key.into(), value.into());
        self
    }

    /// 設定をビルド
    pub fn build(self) -> Result<TelemetryConfig, TelemetryError> {
        self.config.validate()?;
        Ok(self.config)
    }
}