import * as cdk from 'aws-cdk-lib';
import * as lambda from 'aws-cdk-lib/aws-lambda';
import * as apigateway from 'aws-cdk-lib/aws-apigateway';
import * as logs from 'aws-cdk-lib/aws-logs';
import { Construct } from 'constructs';

export class NrkkRustLambdaStack extends cdk.Stack {
  constructor(scope: Construct, id: string, props?: cdk.StackProps) {
    super(scope, id, props);

    // Lambda関数の作成（ARM64アーキテクチャ）
    const rustLambda = new lambda.Function(this, 'NrkkRustLambda', {
      runtime: lambda.Runtime.PROVIDED_AL2,
      handler: 'bootstrap',
      architecture: lambda.Architecture.ARM_64,
      code: lambda.Code.fromAsset('lambda-package'),
      timeout: cdk.Duration.seconds(30),
      memorySize: 512,
      layers: [
        // OpenTelemetry Collector Lambda Extension Layer (最新版)
        lambda.LayerVersion.fromLayerVersionArn(
          this,
          'OtelCollectorLayer',
          `arn:aws:lambda:${this.region}:184161586896:layer:opentelemetry-collector-arm64-0_19_0:1`
        ),
      ],
      environment: {
        // 基本設定
        RUST_LOG: 'warn,nrkk_rust_lambda=info',  // Lambda環境用：メッセージのみのシンプルログ
        NO_COLOR: '1',
        
        // NRKK Lambda Mode（Lambda専用テレメトリーを有効化）
        NRKK_LAMBDA_MODE: 'true',
        // OpenTelemetry設定
        // OTEL_SERVICE_NAME: Lambda関数名を動的に使用するため削除
        OTEL_SERVICE_VERSION: '1.0.0',
        ENVIRONMENT: 'production',
        
        // AWS情報（ARN構築用）
        AWS_ACCOUNT_ID: this.account,
        
        // OpenTelemetry Collector Layer設定
        OPENTELEMETRY_COLLECTOR_CONFIG_URI: '/var/task/otel-collector-lambda-config.yaml',
        OTEL_EXPORTER_OTLP_ENDPOINT: 'http://localhost:4318',
        OTEL_EXPORTER_OTLP_PROTOCOL: 'http/protobuf',
        
        // メトリクス設定（問題のあるランタイムメトリクスを無効化）
        OTEL_METRICS_EXPORTER: 'otlp',
        OTEL_EXPORTER_OTLP_METRICS_TEMPORALITY_PREFERENCE: 'delta', // New Relic推奨のデルタ時間性
        OTEL_RESOURCE_ATTRIBUTES_POD_NAME: '',  // 不要な属性を無効化
        OTEL_RESOURCE_ATTRIBUTES_NODE_NAME: '', // 不要な属性を無効化
        
        // New Relic認証はCollector設定ファイルで管理（環境変数では設定しない）
        // NEW_RELIC_LICENSE_KEY: 'b0f67e771dc5cc216948ab4d0ddd2c8dFFFFNRAL',
        
        // パフォーマンス最適化
        OTEL_TRACES_SAMPLER: 'always_on', // 100%サンプリング（テスト用）
        // OTEL_TRACES_SAMPLER_ARG: '1.0',
        OTEL_BSP_MAX_EXPORT_BATCH_SIZE: '256',
        OTEL_BSP_EXPORT_TIMEOUT: '1000',
      },
      logRetention: logs.RetentionDays.ONE_WEEK,
    });

    // API Gateway の作成
    const api = new apigateway.RestApi(this, 'NrkkRustApi', {
      restApiName: 'NRKK Rust Lambda API',
      description: 'API Gateway for NRKK Rust Lambda function',
      defaultCorsPreflightOptions: {
        allowOrigins: apigateway.Cors.ALL_ORIGINS,
        allowMethods: apigateway.Cors.ALL_METHODS,
        allowHeaders: ['Content-Type', 'X-Amz-Date', 'Authorization', 'X-Api-Key'],
      },
    });

    // Lambda統合の作成（プロキシ統合）
    const lambdaIntegration = new apigateway.LambdaIntegration(rustLambda, {
      proxy: true,
      requestTemplates: { 'application/json': '{ "statusCode": "200" }' },
    });

    // プロキシリソースの作成（全てのパスをLambda関数に転送）
    const proxyResource = api.root.addProxy({
      defaultIntegration: lambdaIntegration,
      anyMethod: true,
    });

    // ルートパスにもPOSTメソッドを追加
    api.root.addMethod('POST', lambdaIntegration);

    // 出力
    new cdk.CfnOutput(this, 'ApiUrl', {
      value: api.url,
      description: 'API Gateway URL',
    });

    new cdk.CfnOutput(this, 'LambdaFunctionName', {
      value: rustLambda.functionName,
      description: 'Lambda Function Name',
    });
  }
}