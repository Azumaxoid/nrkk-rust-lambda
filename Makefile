# Rust Lambda CDK デプロイメント用 Makefile

# Node.js警告を無視
export JSII_SILENCE_WARNING_UNTESTED_NODE_VERSION=1

.PHONY: install build test deploy destroy clean synth bootstrap build-lambda otel-up otel-down otel-logs server-otel

# 依存関係のインストール
install:
	npm install

# TypeScriptのビルド
build:
	npm run build

# テストの実行
test:
	cargo test
	npm test

# CDKのブートストラップ（初回のみ）
bootstrap:
	npx cdk bootstrap

# CDKテンプレートの生成
synth:
	npx cdk synth

# Lambda バイナリのビルド
build-lambda:
	./build-lambda.sh

# Lambda バイナリのビルド（手動計装版）
build-lambda-manual:
	./build-lambda.sh manual

# デプロイ
deploy: build build-lambda
	npx cdk deploy --require-approval never

# デプロイ（手動計装版）
deploy-manual: build build-lambda-manual
	npx cdk deploy --require-approval never

# デプロイ
deployTest: deploy
	./test-3-routes.sh

# デプロイテスト（手動計装版）
deployTest-manual: deploy-manual
	./test-3-routes.sh
# 破棄
destroy:
	npx cdk destroy

# クリーンアップ
clean:
	rm -rf node_modules
	rm -rf cdk.out
	rm -rf target
	cargo clean

# ローカルテスト
local-test:
	cargo run --example local_test

# 全体のセットアップ
setup: install bootstrap

# デプロイ前の確認
check: test synth
	@echo "✅ テストとシンセサイズが完了しました"
	@echo "デプロイするには: make deploy"

# OpenTelemetry関連のコマンド

# OpenTelemetry環境の起動
otel-up:
	@echo "🚀 Starting OpenTelemetry stack..."
	docker-compose -f docker-compose.otel.yml up -d
	@echo "✅ OpenTelemetry stack started!"
	@echo "📊 Jaeger UI: http://localhost:16686"
	@echo "📈 Prometheus: http://localhost:9090"
	@echo "📊 Grafana: http://localhost:3001 (admin/admin)"

# OpenTelemetry環境の停止
otel-down:
	@echo "🛑 Stopping OpenTelemetry stack..."
	docker-compose -f docker-compose.otel.yml down
	@echo "✅ OpenTelemetry stack stopped!"

# OpenTelemetryログの確認
otel-logs:
	docker-compose -f docker-compose.otel.yml logs -f

# OpenTelemetry環境でサーバーを起動
server-otel:
	@echo "🚀 Starting server with OpenTelemetry..."
	@echo "📊 Make sure OpenTelemetry stack is running: make otel-up"
	source .env.otel && cargo run --bin server

# OpenTelemetry環境でシンプルサーバーを起動
simple-server-otel:
	@echo "🚀 Starting simple server with OpenTelemetry..."
	@echo "📊 Make sure OpenTelemetry stack is running: make otel-up"
	source .env.otel && cargo run --bin simple_server

# OpenTelemetry環境の完全セットアップ
otel-setup: otel-up
	@echo "⏳ Waiting for services to be ready..."
	sleep 10
	@echo "✅ OpenTelemetry environment is ready!"
	@echo ""
	@echo "🎯 Next steps:"
	@echo "  1. Start your application: make server-otel"
	@echo "  2. Send test requests: make test-requests"
	@echo "  3. View traces: http://localhost:16686"
	@echo "  4. View metrics: http://localhost:9090"

# テストリクエストの送信
test-requests:
	@echo "📨 Sending test requests..."
	curl -X POST http://localhost:3000/ -H "Content-Type: application/json" -d '{"user_id":"test-user","tenant_id":"test-tenant","action":"test-action"}'
	@echo ""
	curl -X POST http://localhost:3000/users -H "Content-Type: application/json" -d '{"user_id":"test-user","tenant_id":"test-tenant","action":"get-profile"}'
	@echo ""
	curl -X POST http://localhost:3000/orders -H "Content-Type: application/json" -d '{"user_id":"test-user","tenant_id":"test-tenant","action":"create-order"}'
	@echo ""
	curl -X GET http://localhost:3000/health
	@echo ""
	@echo "✅ Test requests sent! Check Jaeger UI for traces."

# New Relic関連のコマンド

# New Relic設定の確認
newrelic-check:
	@echo "🔍 Checking New Relic configuration..."
	@if [ -z "$$NEW_RELIC_LICENSE_KEY" ]; then \
		echo "❌ NEW_RELIC_LICENSE_KEY is not set"; \
		echo "💡 Please set your New Relic License Key:"; \
		echo "   export NEW_RELIC_LICENSE_KEY=your_license_key_here"; \
		exit 1; \
	else \
		echo "✅ NEW_RELIC_LICENSE_KEY is set"; \
	fi
	@echo "🔗 New Relic OTLP Endpoint: $${NEW_RELIC_OTLP_ENDPOINT:-https://otlp.nr-data.net:4317}"

# New Relic環境でOpenTelemetryスタックを起動
newrelic-up: newrelic-check otel-up
	@echo "🚀 OpenTelemetry stack with New Relic integration started!"
	@echo "📊 Data will be sent to New Relic and local tools"
	@echo "🔗 New Relic One: https://one.newrelic.com/"

# New Relic設定のテスト
newrelic-test: newrelic-check
	@echo "🧪 Testing New Relic connection..."
	@echo "📊 Make sure OpenTelemetry stack is running: make newrelic-up"
	@echo "🚀 Starting server and sending test requests..."
	source .env.otel && cargo run --bin server &
	sleep 5
	make test-requests
	@echo "✅ Test completed! Check New Relic One for data."

# New Relic統合の完全テスト
newrelic-integration-test: newrelic-check
	@echo "🧪 Running comprehensive New Relic integration test..."
	source .env.otel && ./test-newrelic-integration.sh

# カスタムbucket境界でOpenTelemetryスタックを起動
otel-custom-buckets:
	@echo "🚀 Starting OpenTelemetry stack with custom histogram buckets..."
	docker-compose -f docker-compose.otel.yml down || true
	docker run --rm -v $(PWD)/otel-collector-custom-buckets.yaml:/etc/otel-collector-config.yaml:ro \
		-p 4317:4317 -p 4318:4318 -p 8889:8889 \
		--network otel-network \
		--name otel-collector-custom \
		-e NEW_RELIC_LICENSE_KEY=${NEW_RELIC_LICENSE_KEY:-} \
		otel/opentelemetry-collector-contrib:latest \
		--config=/etc/otel-collector-config.yaml &
	@echo "✅ OpenTelemetry Collector with custom buckets started!"
	@echo "📊 Custom bucket boundaries:"
	@echo "  - HTTP duration: 0.005, 0.01, 0.025, 0.05, 0.075, 0.1, 0.25, 0.5, 0.75, 1.0, 2.5, 5.0, 7.5, 10.0 (seconds)"
	@echo "  - Legacy duration: 5, 10, 25, 50, 75, 100, 250, 500, 750, 1000, 2500, 5000, 7500, 10000 (milliseconds)"

# カスタムbucket設定のテスト
test-custom-buckets: otel-custom-buckets
	@echo "🧪 Testing custom histogram buckets..."
	sleep 5
	source .env.otel && cargo run --bin server &
	sleep 3
	make test-requests
	@echo "📊 Check Prometheus metrics for custom buckets:"
	@echo "curl http://localhost:8889/metrics | grep http_server_request_duration_bucket"

# Lambda環境用のコマンド

# Lambda環境変数でローカルテスト
lambda-local-test:
	@echo "🚀 Running local test with Lambda telemetry provider..."
	source .env.lambda && cargo run --example lambda_telemetry_example

# Lambda環境変数の確認
lambda-check:
	@echo "🔍 Checking Lambda environment configuration..."
	@if [ -z "$$NRKK_LAMBDA_MODE" ]; then \
		echo "❌ NRKK_LAMBDA_MODE is not set"; \
		echo "💡 Please set Lambda mode:"; \
		echo "   export NRKK_LAMBDA_MODE=true"; \
		echo "   or source .env.lambda"; \
	else \
		echo "✅ NRKK_LAMBDA_MODE is set to: $$NRKK_LAMBDA_MODE"; \
	fi
	@echo "📊 OTEL Endpoint: $${OTEL_EXPORTER_OTLP_ENDPOINT:-http://localhost:4318}"
	@echo "🏷️  Service Name: $${OTEL_SERVICE_NAME:-nrkk-rust-lambda}"

# Lambda環境でのOpenTelemetryテスト
lambda-otel-test: otel-up lambda-check
	@echo "🧪 Testing Lambda telemetry with OpenTelemetry stack..."
	sleep 5
	source .env.lambda && cargo run --example lambda_telemetry_example
	@echo "✅ Lambda telemetry test completed!"
	@echo "📊 Check Jaeger UI: http://localhost:16686"

# Lambda環境設定ファイルの作成
setup-lambda-env:
	@if [ ! -f .env.lambda ]; then \
		echo "📝 .env.lambda file already exists"; \
	else \
		echo "✅ .env.lambda file is ready"; \
	fi
	@echo "💡 Lambda environment variables:"
	@echo "  NRKK_LAMBDA_MODE=true (enables Lambda telemetry provider)"
	@echo "  OTEL_EXPORTER_OTLP_ENDPOINT=http://localhost:4318 (HTTP protocol)"

# Lambda デプロイ前の確認
lambda-deploy-check: lambda-check build-lambda
	@echo "🔍 Pre-deployment checks for Lambda..."
	@echo "✅ Lambda binary built"
	@echo "✅ Lambda environment configured"
	@echo "📦 Ready for deployment: make deploy"
setup-env:
	@if [ ! -f .env ]; then \
		echo "📝 Creating .env file from .env.example..."; \
		cp .env.example .env; \
		echo "✅ .env file created!"; \
		echo "💡 Please edit .env and set your NEW_RELIC_LICENSE_KEY"; \
	else \
		echo "✅ .env file already exists"; \
	fi

# Histogram メトリクス専用テスト
test-histogram:
	@echo "📊 Running Histogram metrics test for New Relic..."
	@echo "⚠️  This test will run for 2 minutes to generate sufficient data"
	source .env.otel && cargo run --bin test_histogram_newrelic

# Histogram バケット境界のテスト
test-histogram-buckets:
	@echo "🧪 Testing histogram bucket boundaries..."
	source .env.otel && ./test-histogram-buckets.sh

# New Relic Histogram 検証の完全テスト
newrelic-histogram-validation: newrelic-check otel-up
	@echo "🎯 Running complete New Relic Histogram validation..."
	@echo "📊 This includes:"
	@echo "  1. View definitions with ExplicitBucketHistogram"
	@echo "  2. Cumulative-to-delta conversion in Collector"
	@echo "  3. 30-second metric intervals"
	@echo "  4. Test data generation"
	sleep 10
	source .env.otel && cargo run --bin test_histogram_newrelic &
	HISTOGRAM_PID=$$!; \
	sleep 120; \
	kill $$HISTOGRAM_PID 2>/dev/null || true; \
	wait $$HISTOGRAM_PID 2>/dev/null || true
	@echo ""
	@echo "✅ Histogram validation completed!"
	@echo "🔍 Check New Relic with these NRQL queries:"
	@echo "  SELECT histogram(test_histogram) FROM Metric WHERE service.name = 'nrkk-rust-lambda' SINCE 10 minutes ago"
	@echo "  SELECT histogram(\`http.server.request.duration\`) FROM Metric WHERE service.name = 'nrkk-rust-lambda' SINCE 10 minutes ago"