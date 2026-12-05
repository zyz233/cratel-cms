use std::collections::HashMap;

use serde_json::Value;

use crate::{
    access::{AccessRule, CollectionAccess},
    config::{Field, FieldType, Global},
    plugin::{Plugin, RenderContext},
};

/// 多语言插件：给 pages 追加 translations 字段，按 `?lang=` 覆盖页面数据。
/// 默认不启用，由用户通过 `Config::plugin(i18n::plugin())` 显式引入。
pub fn plugin() -> Plugin {
    Plugin::new("i18n")
        .label("多语言")
        .field(
            "pages",
            Field::new("translations", FieldType::Json).label("多语言翻译"),
        )
        .global(
            Global::new("i18n")
                .label("语言设置")
                .field(Field::new("locales", FieldType::Json).label("语言列表"))
                .field(Field::new("defaultLocale", FieldType::Text).label("默认语言"))
                .access(
                    CollectionAccess::new()
                        .read(AccessRule::Anyone)
                        .update(AccessRule::HasRole(vec!["admin".to_string()])),
                ),
        )
        .head(head)
        .transform(transform)
}

fn transform(
    data: &mut Value,
    globals: &HashMap<String, Value>,
    query: &HashMap<String, String>,
) {
    let Some(lang) = query.get("lang").map(String::as_str).filter(|code| !code.is_empty()) else {
        return;
    };

    if let Some(enabled) = globals
        .get("i18n")
        .and_then(|global| global.get("locales"))
        .and_then(Value::as_array)
        && !enabled.iter().any(|item| item.as_str() == Some(lang))
    {
        return;
    }

    let Some(translation) = data
        .get("translations")
        .and_then(|value| value.get(lang))
        .cloned()
    else {
        return;
    };
    if let Some(title) = translation.get("title") {
        data["title"] = title.clone();
    }
    if let Some(blocks) = translation.get("blocks") {
        data["blocks"] = blocks.clone();
    }
}

fn head(context: &RenderContext<'_>) -> String {
    let Some(locales) = context
        .globals
        .get("i18n")
        .and_then(|global| global.get("locales"))
        .and_then(Value::as_array)
    else {
        return String::new();
    };
    let mut output = String::new();
    for locale in locales {
        if let Some(code) = locale.as_str() {
            output.push_str(&format!(
                "<link rel='alternate' hreflang='{}' href='?lang={}'>",
                escape(code),
                escape(code)
            ));
        }
    }
    output
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
