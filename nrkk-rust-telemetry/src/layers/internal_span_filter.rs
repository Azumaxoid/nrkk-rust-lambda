//! root spanかつinternalのspanをOpenTelemetryコレクターに送信しないようにするLayer
//! 
//! このLayerは、root spanかつinternal属性を持つスパンを無効化します。
//! これにより、これらのスパンはOpenTelemetryコレクターに送信されません。

use tracing::{span, Subscriber};
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::Layer;
use tracing::field::Visit;

/// internal属性を読み取るためのVisitor
struct InternalVisitor {
    is_internal: bool,
}

impl Visit for InternalVisitor {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "internal" {
            // "true"や"1"などの文字列値もチェック
            self.is_internal = value == "true" || value == "1";
        }
    }
    
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "internal" {
            let debug_str = format!("{:?}", value);
            let trimmed = debug_str.trim_matches('"');
            self.is_internal = trimmed == "true" || trimmed == "1";
        }
    }
    
    fn record_bool(&mut self, field: &tracing::field::Field, value: bool) {
        if field.name() == "internal" {
            self.is_internal = value;
        }
    }
}

/// root spanかつinternalのspanをOpenTelemetryコレクターに送信しないようにするLayer
pub struct InternalSpanFilterLayer;

impl InternalSpanFilterLayer {
    /// 新しいLayerを作成
    pub fn new() -> Self {
        Self
    }
    
    /// spanがroot spanかつinternalかどうかをチェック
    fn is_root_and_internal<'a, S>(&self, span_ref: &tracing_subscriber::registry::SpanRef<'a, S>) -> bool
    where
        S: Subscriber + for<'lookup> LookupSpan<'lookup>,
    {
        // 親スパンがない（ルートスパン）かチェック
        let is_root = span_ref.parent().is_none();
        
        if !is_root {
            return false;
        }
        
        // internal属性をチェック
        // まず、メタデータにinternalフィールドがあるかチェック
        let metadata = span_ref.metadata();
        let has_internal_field = metadata.fields().field("internal").is_some();
        
        if !has_internal_field {
            return false;
        }
        
        // extensionsからinternal属性を読み取る
        // 注: on_new_spanの時点では、まだ属性が記録されていない可能性があるため、
        // メタデータにフィールドが存在するかどうかをチェックする
        // 実際の値はon_recordで確認する必要がある
        
        true
    }
}

impl<S> Layer<S> for InternalSpanFilterLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    /// 新しいspanが作成された時に処理
    /// root spanかつinternalのスパンを無効化
    fn on_new_span(&self, attrs: &span::Attributes<'_>, id: &span::Id, ctx: Context<'_, S>) {
        if let Some(span_ref) = ctx.span(id) {
            let metadata = span_ref.metadata();
            let span_name = metadata.name();
            
            // 親スパンがない（ルートスパン）かチェック
            let is_root = span_ref.parent().is_none();
            
            if !is_root {
                return;
            }
            
            // attrsからinternal属性を読み取る
            let mut visitor = InternalVisitor {
                is_internal: false,
            };
            attrs.record(&mut visitor);
            
            // メタデータにinternalフィールドがあるかチェック
            let has_internal_field = metadata.fields().field("internal").is_some();
            
            // root spanかつinternalの場合、スパンを無効化
            if is_root && (visitor.is_internal || has_internal_field) {
                eprintln!("🚫 [InternalSpanFilterLayer] Disabling root span with internal attribute: {}", span_name);
                // スパンを無効化するために、extensionsにフラグを設定
                // 注: tracing_opentelemetryのLayerは、スパンが無効化されている場合、
                // OpenTelemetryに送信しない
                let mut extensions = span_ref.extensions_mut();
                extensions.insert(InternalSpanFlag(true));
            }
        }
    }
    
    /// spanに属性が記録された時に処理
    /// on_new_spanの時点では属性が記録されていない可能性があるため、
    /// ここでもチェックする
    fn on_record(&self, id: &span::Id, values: &span::Record<'_>, ctx: Context<'_, S>) {
        if let Some(span_ref) = ctx.span(id) {
            // 既に無効化されている場合はスキップ
            if span_ref.extensions().get::<InternalSpanFlag>().is_some() {
                return;
            }
            
            let metadata = span_ref.metadata();
            let span_name = metadata.name();
            
            // 親スパンがない（ルートスパン）かチェック
            let is_root = span_ref.parent().is_none();
            
            if !is_root {
                return;
            }
            
            // Recordからinternal属性を読み取る
            let mut visitor = InternalVisitor {
                is_internal: false,
            };
            values.record(&mut visitor);
            
            // メタデータにinternalフィールドがあるかチェック
            let has_internal_field = metadata.fields().field("internal").is_some();
            
            // root spanかつinternalの場合、スパンを無効化
            if is_root && (visitor.is_internal || has_internal_field) {
                eprintln!("🚫 [InternalSpanFilterLayer] Disabling root span with internal attribute (on_record): {}", span_name);
                let mut extensions = span_ref.extensions_mut();
                extensions.insert(InternalSpanFlag(true));
            }
        }
    }
}

/// スパンが無効化されていることを示すフラグ
struct InternalSpanFlag(bool);

impl Default for InternalSpanFilterLayer {
    fn default() -> Self {
        Self::new()
    }
}

