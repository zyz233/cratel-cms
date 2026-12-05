use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{Config, Field, Global};

/// 插件渲染上下文：页面数据与所有已启用的全局配置。
pub struct RenderContext<'a> {
    pub data: &'a Value,
    pub globals: &'a HashMap<String, Value>,
}

/// 官网 <head> 注入钩子。插件只在被显式启用时才会调用。
pub type HeadRenderer = fn(&RenderContext<'_>) -> String;

/// 渲染前的内容变换钩子：可改写页面数据，用于 i18n 等非必需能力。
/// 参数依次为：页面数据、全部全局配置、URL 查询参数。
pub type TransformRenderer =
    fn(&mut Value, &HashMap<String, Value>, &HashMap<String, String>);

/// 可选功能插件：只贡献字段、全局配置和渲染钩子，不改动核心表结构。
#[derive(Clone, Serialize, Deserialize)]
pub struct Plugin {
    pub slug: String,
    #[serde(default)]
    pub label: Option<String>,
    /// 给指定集合追加字段：(集合 slug, 字段)
    #[serde(default)]
    pub fields: Vec<(String, Field)>,
    /// 插件提供的全局配置
    #[serde(default)]
    pub globals: Vec<Global>,
    /// head 注入钩子，不参与序列化
    #[serde(skip)]
    pub head_html: Option<HeadRenderer>,
    /// 渲染前内容变换钩子，不参与序列化
    #[serde(skip)]
    pub transform: Option<TransformRenderer>,
}

impl std::fmt::Debug for Plugin {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Plugin")
            .field("slug", &self.slug)
            .field("label", &self.label)
            .field("fields", &self.fields)
            .field("globals", &self.globals)
            .finish()
    }
}

impl PartialEq for Plugin {
    fn eq(&self, other: &Self) -> bool {
        self.slug == other.slug
            && self.label == other.label
            && self.fields == other.fields
            && self.globals == other.globals
    }
}

impl Plugin {
    pub fn new(slug: impl Into<String>) -> Self {
        Self {
            slug: slug.into(),
            label: None,
            fields: Vec::new(),
            globals: Vec::new(),
            head_html: None,
            transform: None,
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn field(mut self, collection: &str, field: Field) -> Self {
        self.fields.push((collection.to_string(), field));
        self
    }

    pub fn global(mut self, global: Global) -> Self {
        self.globals.push(global);
        self
    }

    pub fn head(mut self, renderer: HeadRenderer) -> Self {
        self.head_html = Some(renderer);
        self
    }

    pub fn transform(mut self, renderer: TransformRenderer) -> Self {
        self.transform = Some(renderer);
        self
    }

    /// 把插件贡献合并进配置。字段追加到目标集合，全局配置按 slug 去重。
    pub fn apply(&self, config: &mut Config) {
        for (collection, field) in &self.fields {
            if let Some(definition) = config
                .collections
                .iter_mut()
                .find(|item| item.slug == *collection)
            {
                definition.fields.push(field.clone());
            }
        }
        for global in &self.globals {
            if !config.globals.iter().any(|item| item.slug == global.slug) {
                config.globals.push(global.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::FieldType;

    #[test]
    fn default_config_has_no_plugins() {
        assert!(Config::new().plugins.is_empty());
    }

    #[test]
    fn plugin_contributes_fields_and_globals_only_when_applied() {
        let mut config = Config::new().collection(crate::config::Collection::new("pages"));
        let plugin = Plugin::new("demo")
            .field("pages", Field::new("meta", FieldType::Group))
            .global(Global::new("demo-global"));
        assert!(config.collections[0].fields.is_empty());
        assert!(config.globals.is_empty());

        plugin.apply(&mut config);
        assert_eq!(config.collections[0].fields.len(), 1);
        assert_eq!(config.globals[0].slug, "demo-global");
    }
}
