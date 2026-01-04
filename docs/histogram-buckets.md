# OpenTelemetry Histogram Bucket設定ガイド

OpenTelemetryでhistogramのbucket境界をカスタマイズする方法について説明します。

## 🎯 概要

OpenTelemetry Rust SDK 0.20では、histogramのbucket境界を設定する方法がいくつかあります：

1. **SDK初期化時の設定** (推奨)
2. **環境変数による設定**
3. **OpenTelemetry Collectorでの後処理**

## 🔧 方法1: SDK初期化時の設定 (推奨)

### 実装方法

`src/telemetry/providers/otel_init_provider.rs`でSDK初期化時にbucket境界を設定：

```rust
use opentelemetry_sdk::metrics::{
    MeterProviderBuilder, 
    PeriodicReader, 
    SdkMeterProvider,
    Aggregation,
    Instrument,
    Stream,
};

impl InitProvider for OtelInitProvider {
    fn init(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        // カスタムbucket境界を定義
        let http_duration_boundaries = vec![
            0.001, 0.005, 0.01, 0.025, 0.05, 0.075, 0.1, 0.25, 0.5, 0.75,
            1.0, 2.5, 5.0, 7.5, 10.0, 30.0
        ];
        
        let body_size_boundaries = vec![
            1024.0, 5120.0, 10240.0, 51200.0, 102400.0, 512000.0, 
            1048576.0, 5242880.0, 10485760.0, 52428800.0, 104857600.0
        ];

        // メトリクスプロバイダーをカスタム設定で初期化
        let meter_provider = MeterProviderBuilder::default()
            .with_reader(
                PeriodicReader::builder(
                    opentelemetry_otlp::new_exporter()
                        .tonic()
                        .with_endpoint(&self.otel_endpoint),
                    opentelemetry_sdk::runtime::Tokio,
                )
                .with_interval(std::time::Duration::from_secs(5))
                .build(),
            )
            .with_view(
                // http.server.request.duration用のカスタムbucket
                opentelemetry_sdk::metrics::new_view(
                    Instrument::new().name("http.server.request.duration"),
                    Stream::new().aggregation(Aggregation::ExplicitBucketHistogram {
                        boundaries: http_duration_boundaries.clone(),
                        record_min_max: true,
                    }),
                )
                .unwrap(),
            )
            .with_view(
                // http.server.request.body.size用のカスタムbucket
                opentelemetry_sdk::metrics::new_view(
                    Instrument::new().name("http.server.request.body.size"),
                    Stream::new().aggregation(Aggregation::ExplicitBucketHistogram {
                        boundaries: body_size_boundaries.clone(),
                        record_min_max: true,
                    }),
                )
                .unwrap(),
            )
            .build();

        opentelemetry::global::set_meter_provider(meter_provider);
        
        // ... 残りの初期化処理
    }
}
```

### メリット
- アプリケーションレベルで完全制御
- 各メトリクスに最適化されたbucket設定
- パフォーマンスが良い

### デメリット
- 初期化コードが複雑になる
- メトリクス追加時に設定更新が必要

## 🌍 方法2: 環境変数による設定

### 設定方法

`.env.otel`ファイルに環境変数を追加：

```bash
# Histogram bucket境界の設定
OTEL_EXPORTER_OTLP_METRICS_DEFAULT_HISTOGRAM_AGGREGATION=explicit_bucket_histogram
OTEL_EXPORTER_OTLP_METRICS_HISTOGRAM_BOUNDARIES=0.001,0.005,0.01,0.025,0.05,0.075,0.1,0.25,0.5,0.75,1.0,2.5,5.0,7.5,10.0,30.0

# メトリクス固有の設定
OTEL_METRICS_EXEMPLAR_FILTER=trace_based
OTEL_METRIC_EXPORT_INTERVAL=5000
```

### メリット
- 設定が簡単
- デプロイ時に調整可能
- コード変更不要

### デメリット
- 全histogramに同じbucket適用
- 細かい制御ができない

## 🔄 方法3: OpenTelemetry Collectorでの後処理

### Collector設定

`otel-collector-config.yaml`でプロセッサーを追加：

```yaml
processors:
  # Histogram再集計プロセッサー
  cumulativetodelta:
    metrics:
      - http.server.request.duration
      - http_request_duration_ms

  # メトリクス変換プロセッサー  
  metricstransform:
    transforms:
      - include: http.server.request.duration
        match_type: strict
        action: update
        operations:
          - action: aggregate_labels
            aggregation_type: sum
            label_set: [http.request.method, http.route]
          - action: add_label
            new_label: bucket_type
            new_value: custom_duration

service:
  pipelines:
    metrics:
      receivers: [otlp]
      processors: [resource, cumulativetodelta, metricstransform, batch]
      exporters: [debug, prometheus, otlp/newrelic]
```

### メリット
- アプリケーション変更不要
- 複数サービスに適用可能
- 柔軟な後処理

### デメリット
- Collector設定が複雑
- 処理オーバーヘッド
- リアルタイム性が劣る

## 📊 推奨bucket境界

### HTTPリクエスト処理時間 (秒)
```
0.001, 0.005, 0.01, 0.025, 0.05, 0.075, 0.1, 0.25, 0.5, 0.75, 1.0, 2.5, 5.0, 7.5, 10.0, 30.0
```

### HTTPボディサイズ (バイト)
```
1024, 5120, 10240, 51200, 102400, 512000, 1048576, 5242880, 10485760, 52428800, 104857600
```

### データベースクエリ時間 (ミリ秒)
```
1, 5, 10, 25, 50, 100, 250, 500, 1000, 2500, 5000, 10000, 30000
```

## 🎯 実装の選択指針

| 要件 | 推奨方法 |
|------|----------|
| 高精度な制御が必要 | 方法1: SDK初期化時設定 |
| 簡単な設定で十分 | 方法2: 環境変数設定 |
| 既存システムへの追加 | 方法3: Collector後処理 |
| マイクロサービス環境 | 方法2 + 方法3の組み合わせ |

## 🔍 確認方法

### Prometheusでの確認
```bash
# Prometheusメトリクスエンドポイントでbucket確認
curl http://localhost:8889/metrics | grep http_server_request_duration_bucket

# 期待される出力例
http_server_request_duration_bucket{le="0.001"} 0
http_server_request_duration_bucket{le="0.005"} 0
http_server_request_duration_bucket{le="0.01"} 0
# ...
```

### Collectorログでの確認
```bash
# Collectorのデバッグログでbucket境界を確認
docker-compose -f docker-compose.otel.yml logs otel-collector | grep ExplicitBounds
```

## 📚 参考資料

- [OpenTelemetry Metrics API](https://opentelemetry.io/docs/specs/otel/metrics/api/)
- [OpenTelemetry Rust SDK Documentation](https://docs.rs/opentelemetry_sdk/)
- [Prometheus Histogram Best Practices](https://prometheus.io/docs/practices/histograms/)
- [New Relic OpenTelemetry Metrics](https://docs.newrelic.com/docs/more-integrations/open-source-telemetry-integrations/opentelemetry/best-practices/opentelemetry-best-practices-metrics/)