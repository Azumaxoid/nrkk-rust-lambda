#!/bin/bash

# Lambda用のRustバイナリをビルドするスクリプト

set -e

echo "🚀 Building Rust Lambda function..."

# cargo-lambdaを使用してmuslでビルド（静的リンク）
echo "📦 Building with cargo-lambda for ARM64 (musl)..."
cargo lambda build --release --bin lambda --target aarch64-unknown-linux-musl

# lambda-packageディレクトリを作成
echo "📁 Preparing lambda-package directory..."
mkdir -p lambda-package

# バイナリをbootstrapとしてコピー
echo "📋 Copying binary as bootstrap..."
cp target/lambda/lambda/bootstrap lambda-package/bootstrap

# 実行権限を付与
chmod +x lambda-package/bootstrap

# OpenTelemetry Collector設定ファイルをコピー
echo "⚙️ Copying OpenTelemetry Collector configuration..."
cp otel-collector-lambda-config.yaml lambda-package/

# バイナリのアーキテクチャを確認
echo "🔍 Binary architecture:"
file lambda-package/bootstrap

# パッケージサイズを確認
echo "📊 Package size:"
du -sh lambda-package/

echo "✅ Lambda package built successfully!"
echo "📦 Package location: lambda-package/"
echo "🎯 Ready for deployment!"