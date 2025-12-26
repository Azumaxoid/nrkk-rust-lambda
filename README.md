# Rust AWS Lambda マルチテナント関数

マルチテナント対応のAWS Lambda関数のサンプル実装です。

## 機能

### サービス一覧

1. **AuthService** - ユーザー認証
2. **TenantService** - テナント検証と管理
3. **UserService** - ユーザー検証と情報取得
4. **ValidationService** - リクエスト検証（意図的なエラーを含む）
5. **DataService** - データ処理（CRUD操作）
6. **RateLimitService** - レート制限チェック
7. **AuditService** - 監査ログ記録
8. **CacheService** - キャッシュ管理
9. **MetricsService** - メトリクス記録
10. **NotificationService** - 通知送信

### 意図的なエラーパターン

以下のリクエストで特定のエラーをシミュレートできます：

#### 1. 認証エラー
```json
{
  "user_id": "error_auth",
  "tenant_id": "tenant1",
  "action": "get"
}
```

#### 2. テナント不正エラー
```json
{
  "user_id": "user1",
  "tenant_id": "invalid_tenant",
  "action": "get"
}
```

#### 3. 権限エラー
```json
{
  "user_id": "unauthorized_user",
  "tenant_id": "tenant1",
  "action": "get"
}
```

#### 4. 配列範囲外エラー
```json
{
  "user_id": "user1",
  "tenant_id": "tenant1",
  "action": "index_error",
  "data": ["item1", "item2"],
  "index": 5
}
```

#### 5. Null参照エラー
```json
{
  "user_id": "user1",
  "tenant_id": "tenant1",
  "action": "null_error"
}
```

#### 6. 無効なアクション
```json
{
  "user_id": "user1",
  "tenant_id": "tenant1",
  "action": "invalid_action"
}
```

#### 7. レート制限エラー
```json
{
  "user_id": "rate_limited_user",
  "tenant_id": "tenant1",
  "action": "get"
}
```

### 正常なリクエスト例

```json
{
  "user_id": "user123",
  "tenant_id": "tenant456",
  "action": "get"
}
```

```json
{
  "user_id": "user123",
  "tenant_id": "tenant456",
  "action": "create",
  "data": ["item1", "item2", "item3"]
}
```

## ビルド

```bash
cargo build --release --target x86_64-unknown-linux-musl
```

## デプロイ

AWS SAMまたはTerraformを使用してデプロイできます。

### SAM例（template.yaml）

```yaml
AWSTemplateFormatVersion: '2010-09-09'
Transform: AWS::Serverless-2016-10-31

Resources:
  MultiTenantFunction:
    Type: AWS::Serverless::Function
    Properties:
      CodeUri: ./target/lambda/release/
      Handler: bootstrap
      Runtime: provided.al2
      Architectures:
        - x86_64
      MemorySize: 128
      Timeout: 30
```

## ローカルテスト

### 1. 統合テストの実行

```bash
cargo test
```

### 2. インタラクティブなローカルテスト

```bash
cargo run --example local_test
```

### 3. 個別のテストケース実行

```bash
# 正常なケースのみテスト
cargo test test_successful_request

# エラーケースのみテスト
cargo test test_auth_error
```

### 4. ビルドの確認

```bash
cargo build
```

## アーキテクチャ

```
src/
├── main.rs              # エントリーポイント
├── models.rs            # リクエスト/レスポンスモデル
├── errors.rs            # エラー定義
└── services/            # ビジネスロジック
    ├── auth_service.rs
    ├── tenant_service.rs
    ├── user_service.rs
    ├── validation_service.rs
    ├── data_service.rs
    ├── rate_limit_service.rs
    ├── audit_service.rs
    ├── cache_service.rs
    ├── metrics_service.rs
    └── notification_service.rs
```
