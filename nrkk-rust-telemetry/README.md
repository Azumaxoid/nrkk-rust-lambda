# nrkk-rust-telemetry

OpenTelemetry 0.21を使用した新しいテレメトリクレートです。

## 概要

このクレートは、既存の`nrkk-telemetry`（OpenTelemetry 0.20）の後継として作成されました。OpenTelemetry 0.21の新しいAPIを使用して、より現代的なテレメトリ機能を提供します。

## 特徴

- OpenTelemetry 0.21対応
- 基本的なトレーシング機能
- 環境変数からの自動設定
- 簡潔なAPI設計

## 現在の実装状況

✅ **完了**
- 基本的なプロジェクト構造
- OpenTelemetry 0.21の依存関係設定
- 基本的なトレーシングプロバイダー
- TelemetryManagerの基本機能
- 環境変数による設定
- コンパイル可能な状態

🚧 **進行中/今後の予定**
- OTLP（OpenTelemetry Protocol）エクスポーター統合
- New Relic直接統合
- メトリクス機能
- ログ機能
- より詳細なエラーハンドリング

## 使用方法

### 基本的な使用例

```rust
use anyhow::Result;
use nrkk_rust_telemetry::TelemetryFactory;
use tracing::info;

#[tokio::main]
async fn main() -> Result<()> {
    // 環境変数から設定を読み込み
    let manager = TelemetryFactory::create_from_env()?;
    
    // テレメトリを初期化
    manager.initialize().await?;

    // スパンを記録
    manager.record_span("my_operation".to_string(), || {
        info!("Doing some work...");
        // 作業を実行
    });

    // シャットダウン
    manager.shutdown().await?;
    Ok(())
}
```

### 環境変数

- `NEW_RELIC_API_KEY`: New Relic APIキー（設定されている場合、New Relicプロバイダーを使用）
- `OTEL_EXPORTER_OTLP_ENDPOINT`: OTLPエンドポイント（デフォルト: `http://localhost:4318`）
- `SERVICE_NAME`: サービス名（デフォルト: `default-service`）
- `SERVICE_VERSION`: サービスバージョン（デフォルト: `1.0.0`）
- `ENVIRONMENT`: 環境名（デフォルト: `development`）

## 実行例

```bash
# 例を実行
cargo run --example nrkk_rust_telemetry_example
```

## 既存のnrkk-telemetryとの違い

- OpenTelemetry 0.21使用（vs 0.20）
- より簡潔なAPI設計
- 環境変数による自動設定
- 段階的な機能実装アプローチ

## 開発状況

現在、基本的なトレーシング機能が実装され、コンパイル可能な状態になっています。OpenTelemetry 0.21のAPI変更により、段階的に機能を追加していく予定です。

次のステップ：
1. OTLP エクスポーターの統合
2. メトリクス機能の追加
3. New Relic統合の完成
4. より詳細なドキュメント作成