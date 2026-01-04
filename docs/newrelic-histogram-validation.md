# New Relic Histogram メトリクス検証ガイド

## 概要

Rust OpenTelemetry v0.20でHistogramメトリクスがNew Relicで正しく可視化されることを検証するためのガイドです。

## 必須対応の確認

### ✅ 1. Histogram用View定義
- `src/telemetry/providers/otel_init_provider.rs`でView定義済み
- `InstrumentKind::Histogram`
- `ExplicitBucketHistogram`
- `record_min_max = true`
- 明示的なboundaries設定

### ✅ 2. メトリクス送信間隔
- 30秒間隔（1分以下）
- `PeriodicReader`で設定済み

### ✅ 3. OpenTelemetry Collector設定
- `cumulativetodelta`プロセッサー追加
- cumulative → delta変換が有効

## 検証手順

### 1. テスト実行

```bash
# OpenTelemetry Collectorを起動
docker-compose -f docker-compose.otel.yml up -d

# テスト実行
cargo run --bin test_histogram_newrelic
```

### 2. New Relicでの確認

#### 基本的なHistogram確認
```nrql
SELECT histogram(test_histogram) 
FROM Metric 
WHERE service.name = 'nrkk-rust-lambda' 
SINCE 10 minutes ago
```

#### HTTPリクエスト処理時間の確認
```nrql
SELECT histogram(`http.server.request.duration`) 
FROM Metric 
WHERE service.name = 'nrkk-rust-lambda' 
SINCE 10 minutes ago
```

#### パフォーマンスメトリクスの確認
```nrql
SELECT histogram(performance_metric) 
FROM Metric 
WHERE service.name = 'nrkk-rust-lambda' 
SINCE 10 minutes ago
```

### 3. 正常性の判定基準

#### ✅ 正常な場合
- Histogramバケットに値が分散している
- `histogram.count` > 0
- `histogram.sum` > 0
- 各バケット（`histogram.bucket.*`）に適切な値

#### ❌ 異常な場合（0になる問題）
- すべてのバケットが0
- `histogram.count` = 0
- `histogram.sum` = 0

## トラブルシューティング

### 問題1: Histogramが0になる

**原因と対策:**

1. **View未定義**
   - 確認: `src/telemetry/providers/otel_init_provider.rs`
   - 対策: `View::new().with_aggregation(ExplicitBucketHistogram)`

2. **cumulative→delta変換なし**
   - 確認: `otel-collector-config.yaml`
   - 対策: `cumulativetodelta`プロセッサー追加

3. **送信間隔が長すぎる**
   - 確認: `PeriodicReader`の`interval`
   - 対策: 60秒以下に設定

### 問題2: メトリクスが送信されない

**確認項目:**
```bash
# Collectorログ確認
docker-compose -f docker-compose.otel.yml logs otel-collector

# New Relic License Key確認
echo $NEW_RELIC_LICENSE_KEY
```

### 問題3: バケット境界が適切でない

**NRQL確認:**
```nrql
SELECT histogram(`http.server.request.duration`, 100, 10) 
FROM Metric 
WHERE service.name = 'nrkk-rust-lambda' 
SINCE 10 minutes ago
```

## 推奨NRQL クエリ集

### Histogram分析
```nrql
-- P50, P95, P99パーセンタイル
SELECT percentile(`http.server.request.duration`, 50, 95, 99) 
FROM Metric 
WHERE service.name = 'nrkk-rust-lambda' 
SINCE 1 hour ago 
TIMESERIES

-- バケット分布確認
SELECT histogram(`http.server.request.duration`) 
FROM Metric 
WHERE service.name = 'nrkk-rust-lambda' 
SINCE 1 hour ago 
FACET `http.request.method`

-- エラー率との相関
SELECT 
  histogram(`http.server.request.duration`) as 'Duration',
  count(*) as 'Requests'
FROM Metric 
WHERE service.name = 'nrkk-rust-lambda' 
SINCE 1 hour ago 
FACET `http.response.status_code`
```

### 注意事項

1. **average()だけで判定しない**
   ```nrql
   -- ❌ 悪い例
   SELECT average(`http.server.request.duration`) FROM Metric
   
   -- ✅ 良い例
   SELECT histogram(`http.server.request.duration`) FROM Metric
   ```

2. **適切な時間範囲を指定**
   - `SINCE 10 minutes ago` 推奨
   - 長すぎる範囲は集約で詳細が失われる

3. **属性でのフィルタリング**
   ```nrql
   SELECT histogram(`http.server.request.duration`) 
   FROM Metric 
   WHERE service.name = 'nrkk-rust-lambda' 
   AND `http.request.method` = 'GET'
   SINCE 10 minutes ago
   ```

## 成功確認

以下がすべて確認できれば成功です：

1. ✅ Histogramバケットに非ゼロ値
2. ✅ パーセンタイル計算が正常
3. ✅ 時系列グラフで連続データ
4. ✅ 属性による分析が可能