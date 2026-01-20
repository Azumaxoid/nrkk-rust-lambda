//! データベース操作のOpenTelemetryメトリクス計装
//! 
//! OpenTelemetry Semantic Conventions v1.33.0に準拠したデータベース操作の計装を提供します。
//! https://github.com/open-telemetry/semantic-conventions/blob/v1.33.0/docs/database/database-metrics.md

use nrkk_rust_telemetry::KeyValue;
use std::time::Instant;
use crate::telemetry_delegator;
use crate::transaction_context;

/// データベース操作の計装情報
pub struct DbOperationMetrics {
    pub db_system_name: String,
    pub operation_name: String,
    pub collection_name: Option<String>,
    pub namespace: Option<String>,
    pub server_address: Option<String>,
    pub server_port: Option<i64>,
    pub network_peer_address: Option<String>,
    pub network_peer_port: Option<i64>,
    pub query_summary: Option<String>,
}

impl DbOperationMetrics {
    /// デフォルト値で作成（汎用）
    pub fn new(operation_name: impl Into<String>) -> Self {
        Self {
            db_system_name: "Unknown".to_string(),
            operation_name: operation_name.into(),
            collection_name: None,
            namespace: None,
            server_address: None,
            server_port: None,
            network_peer_address: None,
            network_peer_port: None,
            query_summary: None,
        }
    }

    /// データベースURLから情報を抽出して作成
    pub fn from_database_url(operation_name: impl Into<String>, database_url: &str) -> Self {
        let mut metrics = Self::new(operation_name);
        
        // データベースURLを解析（SQLiteサポートは削除）
        if database_url.starts_with("postgresql://") || database_url.starts_with("postgres://") {
            metrics.db_system_name = "Postgresql".to_string();
            if let Ok(parsed) = url::Url::parse(database_url) {
                metrics.server_address = parsed.host_str().map(|s| s.to_string());
                metrics.server_port = parsed.port().map(|p| p as i64);
                metrics.network_peer_address = parsed.host_str().map(|s| s.to_string());
                metrics.network_peer_port = parsed.port().map(|p| p as i64);
                if let Some(path) = parsed.path_segments() {
                    let segments: Vec<&str> = path.collect();
                    if !segments.is_empty() && !segments[0].is_empty() {
                        metrics.namespace = Some(segments[0].to_string());
                    }
                }
            }
        } else if database_url.starts_with("mysql://") {
            metrics.db_system_name = "Mysql".to_string();
            if let Ok(parsed) = url::Url::parse(database_url) {
                metrics.server_address = parsed.host_str().map(|s| s.to_string());
                metrics.server_port = parsed.port().map(|p| p as i64);
                metrics.network_peer_address = parsed.host_str().map(|s| s.to_string());
                metrics.network_peer_port = parsed.port().map(|p| p as i64);
                if let Some(path) = parsed.path_segments() {
                    let segments: Vec<&str> = path.collect();
                    if !segments.is_empty() && !segments[0].is_empty() {
                        metrics.namespace = Some(segments[0].to_string());
                    }
                }
            }
        }
        
        metrics
    }

    /// コレクション名を設定
    pub fn with_collection(mut self, collection_name: impl Into<String>) -> Self {
        self.collection_name = Some(collection_name.into());
        self
    }

    /// 名前空間を設定
    pub fn with_namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace = Some(namespace.into());
        self
    }

    /// クエリサマリーを設定
    pub fn with_query_summary(mut self, summary: impl Into<String>) -> Self {
        self.query_summary = Some(summary.into());
        self
    }
}

/// db.query.summaryからSQL操作を抽出
/// 
/// SQLキーワードセットに含まれる最初の単語を返す（大文字小文字は区別しない）
/// セット: [alter, call, create, delete, drop, exec, execute, insert, merge, select, set, update]
fn extract_db_operation_from_summary(query_summary: Option<&String>) -> Option<String> {
    let sql_keywords = [
        "alter", "call", "create", "delete", "drop", 
        "exec", "execute", "insert", "merge", "select", "set", "update"
    ];
    
    query_summary.and_then(|summary| {
        let words: Vec<&str> = summary.split_whitespace().collect();
        for word in words {
            let word_lower = word.to_lowercase();
            if sql_keywords.contains(&word_lower.as_str()) {
                return Some(word_lower);
            }
        }
        None
    })
}

/// db.query.summaryからSQLテーブル名を抽出
/// 
/// SQLキーワードセットに含まれない最初の単語を返す（大文字小文字は区別しない）
/// セット: [alter, call, create, delete, drop, exec, execute, insert, merge, select, set, update]
fn extract_db_sql_table_from_summary(query_summary: Option<&String>) -> Option<String> {
    let sql_keywords = [
        "alter", "call", "create", "delete", "drop", 
        "exec", "execute", "insert", "merge", "select", "set", "update"
    ];
    
    query_summary.and_then(|summary| {
        let words: Vec<&str> = summary.split_whitespace().collect();
        for word in words {
            let word_lower = word.to_lowercase();
            if !sql_keywords.contains(&word_lower.as_str()) {
                return Some(word.to_string());
            }
        }
        None
    })
}

/// データベース操作を計装して実行
/// 
/// OpenTelemetry Semantic Conventions v1.33.0に準拠したメトリクスを記録します。
/// 
/// # 引数
/// * `metrics` - データベース操作の計装情報
/// * `operation` - 実行するデータベース操作（クロージャ）
/// 
/// # 戻り値
/// 操作の結果
pub async fn instrument_db_operation<F, R>(
    metrics: DbOperationMetrics,
    operation: F,
) -> Result<R, Box<dyn std::error::Error + Send + Sync>>
where
    F: std::future::Future<Output = Result<R, Box<dyn std::error::Error + Send + Sync>>>,
{
    instrument_db_operation_with_rows(metrics, operation, None).await.map(|(r, _)| r)
}

/// データベース操作を計装して実行（返された行数を指定可能）
/// 
/// OpenTelemetry Semantic Conventions v1.33.0に準拠したメトリクスを記録します。
/// 
/// # 引数
/// * `metrics` - データベース操作の計装情報
/// * `operation` - 実行するデータベース操作（クロージャ）
/// * `returned_rows` - 返された行数（オプション）
/// 
/// # 戻り値
/// 操作の結果と、返された行数（利用可能な場合）
pub async fn instrument_db_operation_with_rows<F, R>(
    metrics: DbOperationMetrics,
    operation: F,
    returned_rows: Option<u64>,
) -> Result<(R, Option<u64>), Box<dyn std::error::Error + Send + Sync>>
where
    F: std::future::Future<Output = Result<R, Box<dyn std::error::Error + Send + Sync>>>,
{
    // db.query.summaryから操作とテーブル名を抽出
    let __db_summary_to_operation__ = extract_db_operation_from_summary(metrics.query_summary.as_ref());
    let __db_summary_to_sql_table__ = extract_db_sql_table_from_summary(metrics.query_summary.as_ref());
    
    // db.operationを決定（優先順位: db.operation.name > __db_summary_to_operation__ > "unknown"）
    // 仕様: db.operation = "${db.operation.name:-${__db_summary_to_operation__:-unknown}}"
    // 規約に従い、db.operation.nameを最優先とする
    let db_operation = if !metrics.operation_name.is_empty() && metrics.operation_name != "unknown" {
        metrics.operation_name.to_lowercase()
    } else if let Some(op) = &__db_summary_to_operation__ {
        op.clone()
    } else {
        "unknown".to_string()
    };
    
    // db.sql.tableを決定（優先順位: db.stored_procedure.name > db.collection.name > __db_summary_to_sql_table__）
    // 注: db.stored_procedure.nameは現在サポートしていないため、db.collection.name > __db_summary_to_sql_table__ の順
    let db_sql_table = metrics.collection_name
        .as_ref()
        .map(|s| s.as_str())
        .or_else(|| __db_summary_to_sql_table__.as_ref().map(|s| s.as_str()));
    
    // span nameを決定（規約: db.query.summaryがあればそれを使用、なければ db.operation.name + target）
    // v1.33規約: "The span name SHOULD be set to db.query.summary when available"
    let span_name = if let Some(ref summary) = metrics.query_summary {
        summary.clone()
    } else {
        // db.query.summaryがない場合、db.operation.name + targetの形式
        let target = db_sql_table
            .or_else(|| metrics.collection_name.as_deref())
            .unwrap_or("unknown");
        format!("{} {}", metrics.operation_name, target)
    };
    
    // db.system.nameを持つspanを作成（transaction.nameの伝播のために必要）
    // INFOレベルに変更してフィルタで除外されないようにする
    // 親スパンを明示的に指定して、親子関係を確実にする
    let parent_span = tracing::Span::current();
    
    // transaction.nameとtransaction.typeをtask_localから取得
    let transaction_name = transaction_context::get_transaction_name().unwrap_or_default();
    let transaction_type = transaction_context::get_transaction_type().unwrap_or_default();
    
    // db.query.summaryをOption<&str>に変換（Noneの場合は属性を出力しないため）
    let db_query_summary_str = metrics.query_summary.as_deref();
    
    // parent_spanをコンテキストとして設定してからspanを作成
    // db.namespaceとdb.query.summaryがNoneの場合は属性として出力しない（規約準拠）
    // 注意: tracingマクロはspan nameに定数リテラルを要求するため、
    // 固定名"db_operation"を使用し、実際の名前はotel.name属性で設定
    // OpenTelemetry exporterはotel.name属性を実際のspan nameとして使用する
    // （tracing_wrapper.rsと同じ手法）
    let span = parent_span.in_scope(|| {
        if let Some(collection) = &metrics.collection_name {
        // collection_nameがある場合
        if let Some(sql_table) = db_sql_table {
            // db.sql.tableが決定できた場合
            if let Some(namespace) = &metrics.namespace {
                // db.namespaceがある場合
                if let Some(query_summary) = db_query_summary_str {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.sql.table = %sql_table,
                        db.collection.name = %collection,
                        db.namespace = %namespace,
                        db.query.summary = %query_summary,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                } else {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.sql.table = %sql_table,
                        db.collection.name = %collection,
                        db.namespace = %namespace,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                }
            } else {
                // db.namespaceがない場合（属性を出力しない）
                if let Some(query_summary) = db_query_summary_str {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.sql.table = %sql_table,
                        db.collection.name = %collection,
                        db.query.summary = %query_summary,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                } else {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.sql.table = %sql_table,
                        db.collection.name = %collection,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                }
            }
        } else {
            // db.sql.tableが決定できなかった場合
            if let Some(namespace) = &metrics.namespace {
                // db.namespaceがある場合
                if let Some(query_summary) = db_query_summary_str {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.collection.name = %collection,
                        db.namespace = %namespace,
                        db.query.summary = %query_summary,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                } else {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.collection.name = %collection,
                        db.namespace = %namespace,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                }
            } else {
                // db.namespaceがない場合（属性を出力しない）
                if let Some(query_summary) = db_query_summary_str {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.collection.name = %collection,
                        db.query.summary = %query_summary,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                } else {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.collection.name = %collection,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                }
            }
        }
    } else {
        // collection_nameがない場合
        if let Some(sql_table) = db_sql_table {
            // db.sql.tableが決定できた場合
            if let Some(namespace) = &metrics.namespace {
                // db.namespaceがある場合
                if let Some(query_summary) = db_query_summary_str {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.sql.table = %sql_table,
                        db.namespace = %namespace,
                        db.query.summary = %query_summary,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                } else {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.sql.table = %sql_table,
                        db.namespace = %namespace,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                }
            } else {
                // db.namespaceがない場合（属性を出力しない）
                if let Some(query_summary) = db_query_summary_str {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.sql.table = %sql_table,
                        db.query.summary = %query_summary,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                } else {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.sql.table = %sql_table,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                }
            }
        } else {
            // db.sql.tableが決定できなかった場合
            if let Some(namespace) = &metrics.namespace {
                // db.namespaceがある場合
                if let Some(query_summary) = db_query_summary_str {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.namespace = %namespace,
                        db.query.summary = %query_summary,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                } else {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.namespace = %namespace,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                }
            } else {
                // db.namespaceがない場合（属性を出力しない）
                if let Some(query_summary) = db_query_summary_str {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        db.query.summary = %query_summary,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                } else {
                    tracing::span!(
                        parent: &parent_span,
                        tracing::Level::INFO,
                        "db_operation",
                        otel.name = %span_name,
                        db.system = %metrics.db_system_name,
                        db.system.name = %metrics.db_system_name,
                        db.operation.name = %metrics.operation_name,
                        db.operation = %db_operation,
                        transaction.name = %transaction_name,
                        transaction.type = %transaction_type,
                    )
                }
            }
        }
    }
    });
    // guardを明示的に保持（関数の終了まで有効）
    let _enter = span.enter();
    
    // 一時的にwarnレベルでログを出力（確認用）
    tracing::warn!(
        operation = %metrics.operation_name,
        db_system = %metrics.db_system_name,
        collection = ?metrics.collection_name,
        "⚠️ [DB METRICS] instrument_db_operation_with_rows called"
    );
    
    let start_time = Instant::now();
    let result = operation.await;
    let duration_secs = start_time.elapsed().as_secs_f64();
    let duration_ms = duration_secs * 1000.0;
    
    // メトリクス属性を構築
    // db.operationは規約に従って決定された値を使用（db.operation.nameを優先、なければsummaryから抽出）
    let mut attributes = vec![
        KeyValue::new("db.system", metrics.db_system_name.clone()),
        KeyValue::new("db.system.name", metrics.db_system_name.clone()),
        KeyValue::new("db.operation", db_operation.clone()),
        KeyValue::new("db.operation.name", metrics.operation_name.clone()),
        KeyValue::new("transaction.name", transaction_name.clone()),
        KeyValue::new("transaction.type", transaction_type.clone()),
        KeyValue::new("transactionName", transaction_name.clone()),
        KeyValue::new("transactionType", transaction_type.clone()),
    ];

    // 条件付き必須属性
    // db.sql.tableは規約に従って決定された値を使用（db.collection.name > __db_summary_to_sql_table__）
    if let Some(sql_table) = db_sql_table {
        attributes.push(KeyValue::new("db.sql.table", sql_table.to_string()));
    }

    if let Some(collection) = &metrics.collection_name {
        attributes.push(KeyValue::new("db.collection.name", collection.clone()));
    }

    if let Some(namespace) = &metrics.namespace {
        attributes.push(KeyValue::new("db.namespace", namespace.clone()));
    }

    // 推奨属性
    if let Some(server_address) = &metrics.server_address {
        attributes.push(KeyValue::new("server.address", server_address.clone()));
    }

    if let Some(server_port) = metrics.server_port {
        attributes.push(KeyValue::new("server.port", server_port));
    }

    if let Some(peer_address) = &metrics.network_peer_address {
        attributes.push(KeyValue::new("network.peer.address", peer_address.clone()));
    }

    if let Some(peer_port) = metrics.network_peer_port {
        attributes.push(KeyValue::new("network.peer.port", peer_port));
    }

    if let Some(query_summary) = &metrics.query_summary {
        attributes.push(KeyValue::new("db.query.summary", query_summary.clone()));
    }

    // duration属性を追加
    attributes.push(KeyValue::new("duration", duration_secs));
    attributes.push(KeyValue::new("duration.ms", duration_ms));

    // エラー処理
    let (final_returned_rows, _status_code, _error_type) = match &result {
        Ok(_) => {
            // 成功時はステータスコードを設定
            attributes.push(KeyValue::new("db.response.status_code", "0".to_string()));
            (returned_rows, "0".to_string(), None)
        }
        Err(e) => {
            // エラー時はerror.type属性を追加
            // Box<dyn Error>を&dyn Errorに変換
            let error_ref: &(dyn std::error::Error + Send + Sync) = e.as_ref();
            let error_type_str = get_error_type_name(error_ref);
            attributes.push(KeyValue::new("error.type", error_type_str.clone()));
            // エラーコードをステータスコードとして設定（利用可能な場合）
            let status_code = extract_db_error_code(error_ref).unwrap_or_else(|| "500".to_string());
            attributes.push(KeyValue::new("db.response.status_code", status_code.clone()));
            (None, status_code, Some(error_type_str))
        }
    };

    // db.client.operation.durationメトリクスを記録（必須）
    record_db_operation_duration(duration_secs, &attributes);

    // db.client.response.returned_rowsメトリクスを記録（推奨、利用可能な場合）
    if let Some(rows) = final_returned_rows {
        record_db_response_returned_rows(rows, &attributes);
    }

    result.map(|r| (r, final_returned_rows))
}

/// db.client.operation.durationメトリクスを記録
/// 
/// OpenTelemetry Semantic Conventions v1.33.0に準拠した必須メトリクスです。
fn record_db_operation_duration(duration_secs: f64, attributes: &[KeyValue]) {
    let attributes_vec: Vec<KeyValue> = attributes.to_vec();
    
    // 一時的にwarnレベルでログを出力（確認用）
    let operation = attributes.iter().find(|kv| kv.key.as_str() == "db.operation.name")
        .map(|kv| kv.value.to_string())
        .unwrap_or_default();
    tracing::warn!(
        duration_secs = duration_secs,
        operation = %operation,
        "⚠️ [DB METRICS] record_db_operation_duration called - db.client.operation.duration"
    );
    
    // telemetry_delegator経由でメトリクスを記録
    telemetry_delegator::record_db_operation_duration(duration_secs, attributes_vec);
    
    tracing::debug!(
        duration_secs = duration_secs,
        operation = %operation,
        "📊 Recorded db.client.operation.duration metric"
    );
}

/// db.client.response.returned_rowsメトリクスを記録
/// 
/// OpenTelemetry Semantic Conventions v1.33.0に準拠した推奨メトリクスです。
fn record_db_response_returned_rows(rows: u64, attributes: &[KeyValue]) {
    let attributes_vec: Vec<KeyValue> = attributes.to_vec();
    
    // telemetry_delegator経由でメトリクスを記録
    telemetry_delegator::record_db_response_returned_rows(rows, attributes_vec);
    
    tracing::debug!(
        rows = rows,
        "📊 Recorded db.client.response.returned_rows metric"
    );
}

/// エラーの型名を取得
fn get_error_type_name(error: &(dyn std::error::Error + Send + Sync)) -> String {
    // エラーの型名を取得
    let type_name = std::any::type_name_of_val(error);
    
    // 型名から簡潔な名前を抽出
    if let Some(last_part) = type_name.split("::").last() {
        last_part.to_string()
    } else {
        type_name.to_string()
    }
}

/// データベースエラーコードを抽出
fn extract_db_error_code(error: &(dyn std::error::Error + Send + Sync)) -> Option<String> {
    // エラーコードを抽出（SQLiteサポートは削除）
    let error_string = format!("{}", error);
    
    // その他のエラーコードパターン
    if error_string.contains("ORA-") {
        // Oracleエラーコード
        if let Some(code) = error_string.split("ORA-").nth(1) {
            if let Some(code) = code.split_whitespace().next() {
                return Some(format!("ORA-{}", code));
            }
        }
    }
    
    // PostgreSQLエラーコードパターン
    if error_string.contains("P0001") || error_string.contains("P0002") {
        // PostgreSQLエラーコード
        if let Some(code) = error_string.split("P").nth(1) {
            if let Some(code) = code.split_whitespace().next() {
                return Some(format!("P{}", code));
            }
        }
    }
    
    None
}

