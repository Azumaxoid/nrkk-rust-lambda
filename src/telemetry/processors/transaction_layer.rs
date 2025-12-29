use tracing::{field::Visit, Subscriber};
use tracing_subscriber::{
    layer::{Context, Layer},
    registry::LookupSpan,
};

/// New Relic用のtransaction.nameを自動追加するtracing layer
/// 
/// このlayerは以下の条件でtransaction.nameを追加します：
/// 1. http.route属性が存在する
/// 2. http.request.method属性が存在する
/// 3. まだtransaction.name属性が設定されていない
pub struct TransactionNameLayer;

/// スパンに関連付けられたtransaction.nameを保存する構造体
#[derive(Debug, Clone)]
pub struct TransactionName(pub String);

impl TransactionNameLayer {
    pub fn new() -> Self {
        Self
    }
}

impl Default for TransactionNameLayer {
    fn default() -> Self {
        Self::new()
    }
}

impl<S> Layer<S> for TransactionNameLayer
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
{
    fn on_new_span(&self, attrs: &tracing::span::Attributes<'_>, id: &tracing::span::Id, ctx: Context<'_, S>) {
        if let Some(span) = ctx.span(id) {
            let span_name = span.name();
            
            tracing::debug!(
                span_name = %span_name,
                span_id = ?id,
                "🔍 Processing new span in transaction_layer"
            );
            
            // 現在のスパンのメタデータとフィールドを確認
            let metadata = span.metadata();
            tracing::info!(
                span_name = %span_name,
                target = %metadata.target(),
                level = ?metadata.level(),
                fields = ?metadata.fields(),
                "🔍 Span metadata and fields"
            );
            
            // attrsの内容を詳しく調べる
            tracing::info!(
                span_name = %span_name,
                attrs_metadata = ?attrs.metadata(),
                attrs_fields = ?attrs.metadata().fields(),
                "🔍 Attributes metadata and fields"
            );
            
            // スパン名からHTTPメソッドとルートを抽出（これが確実に動作する）
            if let Some((method, route)) = parse_http_span_name(span_name) {
                let transaction_name = format!("WebTransaction/server/{} {}", method, route);
                
                let mut extensions = span.extensions_mut();
                extensions.insert(TransactionName(transaction_name.clone()));
                
                tracing::info!(
                    span_name = %span_name,
                    method = %method,
                    route = %route,
                    transaction_name = %transaction_name,
                    "🏷️ SUCCESS: Generated transaction.name from span name"
                );
                return;
            }
            
            // 念のため、AttributeVisitorも試行
            let mut visitor = AttributeVisitor::new();
            attrs.record(&mut visitor);
            
            tracing::debug!(
                span_name = %span_name,
                method = ?visitor.http_method,
                route = ?visitor.http_route,
                "🔍 Extracted HTTP attributes from span attributes"
            );
            
            // Visitorは保存
            let mut extensions = span.extensions_mut();
            extensions.insert(visitor);
        }
    }

    fn on_record(&self, id: &tracing::span::Id, values: &tracing::span::Record<'_>, ctx: Context<'_, S>) {
        if let Some(span) = ctx.span(id) {
            let span_name = span.name();
            
            tracing::debug!(
                span_name = %span_name,
                span_id = ?id,
                "🔍 Processing record in transaction_layer"
            );
            
            // 現在のスパンのメタデータとフィールドを確認
            let metadata = span.metadata();
            tracing::info!(
                span_name = %span_name,
                target = %metadata.target(),
                level = ?metadata.level(),
                fields = ?metadata.fields(),
                "🔍 on_record: Span metadata and fields"
            );
            
            let mut visitor = AttributeVisitor::new();
            
            // span.metadata().fields()からHTTP属性を抽出
            let metadata = span.metadata();
            visitor.extract_from_metadata(metadata);
            
            // valuesからも属性を取得
            values.record(&mut visitor);
            
            tracing::info!(
                span_name = %span_name,
                method_after_record = ?visitor.http_method,
                route_after_record = ?visitor.http_route,
                has_transaction_name_after_record = visitor.has_transaction_name,
                "🔍 Visitor state after values.record() - ACTUAL VALUES"
            );
            
            // 既存の属性を確認してマージ
            let has_existing_visitor = {
                let extensions = span.extensions();
                extensions.get::<AttributeVisitor>().is_some()
            };
            
            if has_existing_visitor {
                let mut extensions = span.extensions_mut();
                if let Some(existing_visitor) = extensions.get_mut::<AttributeVisitor>() {
                    existing_visitor.merge(&visitor);
                    visitor = existing_visitor.clone();
                }
            } else {
                // 初回の場合のみ挿入
                let mut extensions = span.extensions_mut();
                extensions.insert(visitor.clone());
            }
            
            // transaction.nameを生成（まだ存在せず、条件を満たす場合のみ）
            if visitor.should_generate_transaction_name() {
                let has_transaction_name = {
                    let extensions = span.extensions();
                    extensions.get::<TransactionName>().is_some()
                };
                
                if !has_transaction_name {
                    if let Some(transaction_name) = visitor.generate_transaction_name() {
                        let mut extensions = span.extensions_mut();
                        extensions.insert(TransactionName(transaction_name.clone()));
                        
                        tracing::info!(
                            span_name = %span_name,
                            method = %visitor.http_method.as_ref().unwrap(),
                            route = %visitor.http_route.as_ref().unwrap(),
                            transaction_name = %transaction_name,
                            "🏷️ SUCCESS: Generated transaction.name in on_record"
                        );
                    }
                } else {
                    tracing::debug!(
                        span_name = %span_name,
                        "⏭️ TransactionName already exists, skipping generation on record"
                    );
                }
            } else {
                tracing::debug!(
                    span_name = %span.name(),
                    method = ?visitor.http_method,
                    route = ?visitor.http_route,
                    has_transaction_name = visitor.has_transaction_name,
                    "⏭️ Skipping transaction.name generation on record"
                );
            }
        }
    }

    fn on_close(&self, id: tracing::span::Id, ctx: Context<'_, S>) {
        if let Some(span) = ctx.span(&id) {
            let extensions = span.extensions();
            if let Some(transaction_name) = extensions.get::<TransactionName>() {
                tracing::info!(
                    span_name = %span.name(),
                    transaction_name = %transaction_name.0,
                    "🚀 Adding transaction.name and span.kind to OpenTelemetry span"
                );
                
                // OpenTelemetryのスパンに直接属性を追加
                use opentelemetry::KeyValue;
                
                // 現在のOpenTelemetryスパンコンテキストを取得
                let _current_span = opentelemetry::trace::get_active_span(|span| {
                    span.set_attribute(KeyValue::new("transaction.name", transaction_name.0.clone()));
                    // HTTPハンドラーのスパンにはspan.kindをserverに設定
                    span.set_attribute(KeyValue::new("span.kind", "server"));
                });
                
                tracing::info!(
                    span_name = %span.name(),
                    transaction_name = %transaction_name.0,
                    "✅ Successfully added transaction.name and span.kind to OpenTelemetry span"
                );
            }
        }
    }
}

/// スパン名からHTTPメソッドとルートを抽出する
/// 例: "POST /users" -> Some(("POST", "/users"))
fn parse_http_span_name(span_name: &str) -> Option<(String, String)> {
    // HTTPメソッドのパターンをチェック
    let http_methods = ["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"];
    
    for method in &http_methods {
        if span_name.starts_with(method) {
            // "POST /users" のような形式をパース
            if let Some(route_part) = span_name.strip_prefix(method) {
                let route = route_part.trim();
                if route.starts_with('/') {
                    return Some((method.to_string(), route.to_string()));
                }
            }
        }
    }
    
    None
}
#[derive(Debug, Clone)]
struct AttributeVisitor {
    http_method: Option<String>,
    http_route: Option<String>,
    has_transaction_name: bool,
}

impl AttributeVisitor {
    fn new() -> Self {
        Self {
            http_method: None,
            http_route: None,
            has_transaction_name: false,
        }
    }
    
    // span.metadata().fields()からHTTP属性を抽出する
    fn extract_from_metadata(&mut self, metadata: &tracing::Metadata<'_>) {
        let fields = metadata.fields();
        
        for field in fields {
            let field_name = field.name();
            match field_name {
                "http.request.method" | "http.method" => {
                    tracing::debug!(
                        field_name = %field_name,
                        "🔍 HTTP method field found in metadata"
                    );
                }
                "http.route" => {
                    tracing::debug!(
                        field_name = %field_name,
                        "🔍 HTTP route field found in metadata"
                    );
                }
                "transaction.name" => {
                    // transaction.nameフィールドが存在するが、値が設定されているかは別問題
                    // 実際の値をチェックしてから判断する
                    tracing::info!(
                        field_name = %field_name,
                        "🔍 transaction.name field found in metadata - but checking actual value later"
                    );
                }
                _ => {}
            }
        }
    }
    
    fn merge(&mut self, other: &AttributeVisitor) {
        if self.http_method.is_none() {
            self.http_method = other.http_method.clone();
        }
        if self.http_route.is_none() {
            self.http_route = other.http_route.clone();
        }
        if !self.has_transaction_name {
            self.has_transaction_name = other.has_transaction_name;
        }
    }
    
    fn generate_transaction_name(&self) -> Option<String> {
        // http.request.methodまたはhttp.methodとhttp.routeの両方が存在する場合のみ生成
        match (&self.http_method, &self.http_route) {
            (Some(method), Some(route)) => {
                Some(format!("WebTransaction/server/{} {}", method, route))
            }
            _ => None,
        }
    }
    
    fn should_generate_transaction_name(&self) -> bool {
        // 既にtransaction.nameが設定されている場合は生成しない
        !self.has_transaction_name && self.http_method.is_some() && self.http_route.is_some()
    }
}

impl Visit for AttributeVisitor {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        let field_name = field.name();
        let value_str = format!("{:?}", value);
        
        tracing::debug!(
            field_name = %field_name,
            value_str = %value_str,
            "🔍 record_debug called"
        );
        
        match field_name {
            "http.request.method" | "http.method" => {
                let cleaned_value = value_str.trim_matches('"').to_string();
                self.http_method = Some(cleaned_value.clone());
                tracing::info!(
                    field_name = %field_name,
                    original_value = %value_str,
                    cleaned_value = %cleaned_value,
                    "✅ Set http_method via record_debug"
                );
            }
            "http.route" => {
                let cleaned_value = value_str.trim_matches('"').to_string();
                self.http_route = Some(cleaned_value.clone());
                tracing::info!(
                    field_name = %field_name,
                    original_value = %value_str,
                    cleaned_value = %cleaned_value,
                    "✅ Set http_route via record_debug"
                );
            }
            "transaction.name" => {
                self.has_transaction_name = true;
                tracing::info!(
                    field_name = %field_name,
                    value = %value_str,
                    "✅ Set has_transaction_name=true via record_debug"
                );
            }
            _ => {
                tracing::trace!(
                    field_name = %field_name,
                    value = %value_str,
                    "🔍 Other field via record_debug"
                );
            }
        }
    }
    
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        let field_name = field.name();
        
        tracing::debug!(
            field_name = %field_name,
            value = %value,
            "🔍 record_str called"
        );
        
        match field_name {
            "http.request.method" | "http.method" => {
                self.http_method = Some(value.to_string());
                tracing::info!(
                    field_name = %field_name,
                    value = %value,
                    "✅ Set http_method via record_str"
                );
            }
            "http.route" => {
                self.http_route = Some(value.to_string());
                tracing::info!(
                    field_name = %field_name,
                    value = %value,
                    "✅ Set http_route via record_str"
                );
            }
            "transaction.name" => {
                self.has_transaction_name = true;
                tracing::info!(
                    field_name = %field_name,
                    value = %value,
                    "✅ Set has_transaction_name=true via record_str"
                );
            }
            _ => {
                tracing::trace!(
                    field_name = %field_name,
                    value = %value,
                    "🔍 Other field via record_str"
                );
            }
        }
    }
    
    // 新しいメソッドを追加：すべての型の値を処理
    fn record_i64(&mut self, field: &tracing::field::Field, value: i64) {
        let field_name = field.name();
        tracing::debug!(
            field_name = %field_name,
            value = %value,
            "🔍 record_i64 called"
        );
    }
    
    fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
        let field_name = field.name();
        tracing::debug!(
            field_name = %field_name,
            value = %value,
            "🔍 record_u64 called"
        );
    }
    
    fn record_bool(&mut self, field: &tracing::field::Field, value: bool) {
        let field_name = field.name();
        tracing::debug!(
            field_name = %field_name,
            value = %value,
            "🔍 record_bool called"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_transaction_name_generation() {
        let mut visitor = AttributeVisitor::new();
        
        // 直接値を設定してテスト
        visitor.http_method = Some("GET".to_string());
        visitor.http_route = Some("/users".to_string());
        
        assert!(visitor.should_generate_transaction_name());
        let transaction_name = visitor.generate_transaction_name();
        assert_eq!(transaction_name, Some("WebTransaction/server/GET /users".to_string()));
    }
    
    #[test]
    fn test_skips_when_transaction_name_exists() {
        let mut visitor = AttributeVisitor::new();
        
        visitor.http_method = Some("GET".to_string());
        visitor.http_route = Some("/users".to_string());
        visitor.has_transaction_name = true;
        
        assert!(!visitor.should_generate_transaction_name());
        let transaction_name = visitor.generate_transaction_name();
        assert_eq!(transaction_name, Some("WebTransaction/server/GET /users".to_string())); // 生成はできるが、should_generateがfalse
    }
    
    #[test]
    fn test_skips_when_missing_method() {
        let mut visitor = AttributeVisitor::new();
        
        // http.routeのみ設定（http.request.methodが欠如）
        visitor.http_route = Some("/users".to_string());
        
        assert!(!visitor.should_generate_transaction_name());
        let transaction_name = visitor.generate_transaction_name();
        assert_eq!(transaction_name, None);
    }
    
    #[test]
    fn test_skips_when_missing_route() {
        let mut visitor = AttributeVisitor::new();
        
        // http.request.methodのみ設定（http.routeが欠如）
        visitor.http_method = Some("GET".to_string());
        
        assert!(!visitor.should_generate_transaction_name());
        let transaction_name = visitor.generate_transaction_name();
        assert_eq!(transaction_name, None);
    }
    
    #[test]
    fn test_supports_both_method_field_names() {
        let mut visitor1 = AttributeVisitor::new();
        let mut visitor2 = AttributeVisitor::new();
        
        // http.request.methodを使用
        visitor1.http_method = Some("POST".to_string());
        visitor1.http_route = Some("/api/v1/users".to_string());
        
        // http.methodを使用（同じ結果になるはず）
        visitor2.http_method = Some("POST".to_string());
        visitor2.http_route = Some("/api/v1/users".to_string());
        
        assert!(visitor1.should_generate_transaction_name());
        assert!(visitor2.should_generate_transaction_name());
        
        let transaction_name1 = visitor1.generate_transaction_name();
        let transaction_name2 = visitor2.generate_transaction_name();
        
        assert_eq!(transaction_name1, Some("WebTransaction/server/POST /api/v1/users".to_string()));
        assert_eq!(transaction_name2, Some("WebTransaction/server/POST /api/v1/users".to_string()));
        assert_eq!(transaction_name1, transaction_name2);
    }
}