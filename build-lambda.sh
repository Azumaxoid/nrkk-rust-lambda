#!/bin/bash

# Lambda用のRustバイナリをビルドするスクリプト

set -e

# デフォルトは通常版、引数で手動計装版を指定可能
BINARY_TYPE=${1:-"lambda"}
BINARY_NAME="lambda"

if [ "$BINARY_TYPE" = "manual" ]; then
    BINARY_NAME="lambda-manual"
    echo "🚀 Building Rust Lambda function (MANUAL INSTRUMENTATION VERSION)..."
else
    echo "🚀 Building Rust Lambda function (MACRO VERSION)..."
fi

# cargo-lambdaを使用してmuslでビルド（静的リンク）
echo "📦 Building with cargo-lambda for ARM64 (musl)..."
cargo lambda build --release --bin $BINARY_NAME --target aarch64-unknown-linux-musl

# lambda-packageディレクトリを作成
echo "📁 Preparing lambda-package directory..."
mkdir -p lambda-package

# バイナリをbootstrapとしてコピー
echo "📋 Copying binary as bootstrap..."
cp target/lambda/$BINARY_NAME/bootstrap lambda-package/bootstrap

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

if [ "$BINARY_TYPE" = "manual" ]; then
    echo "✅ Lambda package built successfully (MANUAL INSTRUMENTATION)!"
else
    echo "✅ Lambda package built successfully (MACRO VERSION)!"
fi
echo "📦 Package location: lambda-package/"
echo "🎯 Ready for deployment!"