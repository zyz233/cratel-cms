use serde_json::Value;

use crate::{
    config::{Field, FieldType},
    plugin::{Plugin, RenderContext},
};

/// SEO 插件：给 `pages` 追加 `meta` Group 字段，并在官网 head 输出 og 标签。
/// 默认不启用，由用户通过 `Config::plugin(seo::plugin())` 显式引入。
pub fn plugin() -> Plugin {
    Plugin::new("seo")
        .label("SEO 元信息")
        .field("pages", meta_field())
        .field("news", meta_field())
        .head(head)
}

fn meta_field() -> Field {
    Field::new("meta", FieldType::Group)
        .label("SEO 元信息")
        .sub_fields(vec![
            Field::new("title", FieldType::Text).label("页面标题"),
            Field::new("description", FieldType::Textarea).label("页面描述"),
            Field::new("ogImage", FieldType::Upload)
                .relation("media")
                .label("分享图"),
        ])
}

fn head(context: &RenderContext<'_>) -> String {
    let meta = context.data.get("meta");
    let title = text(meta.and_then(|value| value.get("title")), "");
    let description = text(meta.and_then(|value| value.get("description")), "");
    let image = meta
        .and_then(|value| value.get("ogImage"))
        .and_then(Value::as_str)
        .unwrap_or("");

    let mut output = String::new();
    // description 由页面 shell 统一输出，避免重复；这里只输出 og 标签。
    if !title.is_empty() {
        output.push_str(&format!(
            "<meta property='og:title' content='{}'>",
            escape(&title)
        ));
    }
    if !description.is_empty() {
        output.push_str(&format!(
            "<meta property='og:description' content='{}'>",
            escape(&description)
        ));
    }
    if !image.is_empty() {
        output.push_str(&format!(
            "<meta property='og:image' content='{}'>",
            safe_url(image)
        ));
    }
    output
}

fn text(value: Option<&Value>, fallback: &str) -> String {
    value
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn safe_url(value: &str) -> String {
    if value.starts_with('/') || value.starts_with("http://") || value.starts_with("https://") {
        escape(value)
    } else {
        String::new()
    }
}
