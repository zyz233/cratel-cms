use std::path::PathBuf;

use serde_json::json;

use super::{AppConfig, load_app_config, load_content_config};
use crate::config::{Collection, Config, Field, FieldType};

fn temp_file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("cratel_cfg_{}_{}", name, ulid::Ulid::generate()))
}

#[test]
fn missing_file_returns_defaults() {
    let path = temp_file("missing");
    let config = load_app_config(&path).unwrap();
    assert_eq!(config.server.port, 6502);
    assert_eq!(config.database.path, "cms.db");
    assert_eq!(config.limits.max_versions_per_doc, 50);
}

#[test]
fn app_config_parses_toml() {
    let path = temp_file("app");
    std::fs::write(
        &path,
        r#"
[server]
port = 9000
site_url = "https://example.com"

[database]
path = "data/cms.db"
read_conns = 4
pragma_tuning = false
busy_timeout_ms = 8000
cache_size_kib = -32000

[limits]
page_size_max = 200
"#,
    )
    .unwrap();
    let config = load_app_config(&path).unwrap();
    assert_eq!(config.server.port, 9000);
    assert_eq!(config.server.site_url, "https://example.com");
    assert_eq!(config.database.path, "data/cms.db");
    assert_eq!(config.database.read_conns, 4);
    assert!(!config.database.pragma_tuning);
    assert_eq!(config.database.busy_timeout_ms, 8000);
    assert_eq!(config.database.cache_size_kib, -32000);
    assert_eq!(config.limits.page_size_max, 200);
    assert_eq!(config.limits.page_size_default, 10); // 未指定项走默认
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn content_config_parses_collections_and_skips_hooks() {
    let path = temp_file("content");
    std::fs::write(
        &path,
        r#"
[[collections]]
slug = "posts"
label = "文章"
auth = false
use_as_title = "title"

[[collections.fields]]
name = "title"
field_type = "text"
required = true

[[collections.fields]]
name = "views"
field_type = "number"

[[blocks]]
slug = "hero"
label = "英雄区"

[[blocks.fields]]
name = "heading"
field_type = "text"
required = true
"#,
    )
    .unwrap();
    let config = load_content_config(&path).unwrap();
    assert_eq!(config.collections.len(), 1);
    assert_eq!(config.collections[0].slug, "posts");
    assert_eq!(config.collections[0].fields.len(), 2);
    assert_eq!(config.collections[0].fields[0].field_type, FieldType::Text);
    assert!(config.collections[0].fields[0].required);
    assert!(config.collections[0].hooks.before_change.is_empty()); // hooks 不可序列化
    assert_eq!(config.blocks.len(), 1);
    assert_eq!(config.blocks[0].slug, "hero");
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn content_config_missing_returns_empty() {
    let path = temp_file("nocontent");
    let config = load_content_config(&path).unwrap();
    assert!(config.collections.is_empty());
    assert!(config.globals.is_empty());
}

#[test]
fn app_config_roundtrip_via_toml_serde() {
    // 用 Config 的 Serialize 验证字段命名与反序列化一致。
    let config = Config::new().collection(
        Collection::new("posts")
            .field(Field::new("title", FieldType::Text).required())
            .field(Field::new("meta", FieldType::Json)),
    );
    let text = toml::to_string(&config).unwrap();
    let restored: Config = toml::from_str(&text).unwrap();
    assert_eq!(restored, config);
}

#[test]
fn default_app_config_is_sane() {
    let config = AppConfig::default();
    assert!(config.server.port > 0);
    assert!(config.auth.token_ttl > 0);
    assert!(config.security.login_max_failures > 0);
    assert!(config.limits.page_size_default <= config.limits.page_size_max);
    let _ = json!(config.server.port);
}

#[test]
fn shipped_example_files_parse() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let app = load_app_config(&root.join("cms.toml.example")).unwrap();
    assert_eq!(app.server.port, 6502);
    assert_eq!(app.database.read_conns, 0);

    let content = load_content_config(&root.join("content.toml.example")).unwrap();
    assert!(!content.has_plugin("")); // 示例不含插件
    assert_eq!(content.collections.len(), 4);
    assert_eq!(content.collections[0].slug, "users");
    assert!(content.collections[0].auth, "示例必须含 auth 集合才能登录");
    assert_eq!(content.collections[1].slug, "posts");
    assert_eq!(content.collections[2].slug, "media");
    assert_eq!(content.collections[3].slug, "pages", "空框架示例必须含页面集合");
    assert_eq!(content.globals.len(), 3);
    assert_eq!(content.blocks.len(), 6, "示例含 4 个基础区块 + 2 个组合区块示范");
    let slugs: Vec<_> = content.blocks.iter().map(|b| b.slug.as_str()).collect();
    for slug in ["text", "rich-text", "image", "video", "hero", "featureGrid"] {
        assert!(slugs.contains(&slug), "缺少区块 {slug}");
    }
}

#[test]
fn site_short_routes_parse_and_default() {
    let default = AppConfig::default();
    assert!(default.site.short_routes.contains(&"about".to_string()));
    assert!(default.site.nested_short_routes.contains(&"solutions".to_string()));

    let path = temp_file("site");
    std::fs::write(
        &path,
        r#"
[site]
short_routes = ["docs", "blog"]
nested_short_routes = []
"#,
    )
    .unwrap();
    let config = load_app_config(&path).unwrap();
    assert_eq!(config.site.short_routes, vec!["docs", "blog"]);
    assert!(config.site.nested_short_routes.is_empty());
    std::fs::remove_file(&path).unwrap();
}
