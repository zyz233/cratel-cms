use std::collections::HashMap;

use serde_json::{Value, json};

use super::{RenderData, TemplateEngine};

fn engine() -> TemplateEngine {
    TemplateEngine::new(None).expect("engine init")
}

#[test]
fn builtin_core_blocks_render() {
    // 框架只保留 4 个原子区块：text / rich-text / image / video。
    let engine = engine();
    let cases = [
        ("text", json!({"content": "你好"}), "<p>你好</p>"),
        ("rich-text", json!({"content": "正文"}), "正文"),
        ("image", json!({"url": "/a.png", "alt": "图"}), "/a.png"),
        ("video", json!({"url": "/v.mp4"}), "/v.mp4"),
    ];
    for (slug, block, expected) in cases {
        let data = RenderData::default();
        let html = engine
            .render_block(slug, &block, &data)
            .unwrap()
            .unwrap_or_else(|| panic!("缺少内置区块 {slug}"));
        assert!(html.contains(expected), "{slug} 渲染缺少 {expected}: {html}");
    }
}

#[test]
fn block_context_is_current_block_not_page() {
    // 回归测试：模板的 block 必须是当前区块，不能是整页数据（曾导致区块内容为空）。
    let engine = engine();
    let block = json!({"content": "区块正文"});
    let page = json!({"title": "整页标题", "content": "整页不该出现的内容"});
    let html = engine
        .render_block("text", &block, &RenderData { page, ..Default::default() })
        .unwrap()
        .unwrap();
    assert!(html.contains("区块正文"), "{html}");
    assert!(!html.contains("整页不该出现的内容"), "{html}");
}

#[test]
fn composite_blocks_are_not_builtin() {
    // 组合区块（hero/features/cta）由 AI 按需写模板，框架不内置。
    let engine = engine();
    let data = RenderData::default();
    let block = Value::Null;
    for slug in ["hero", "features", "cta"] {
        assert!(engine.render_block(slug, &block, &data).unwrap().is_none(), "{slug} 不应内置");
    }
}

#[test]
fn json_parse_filter_parses_array_field() {
    let dir = std::env::temp_dir().join(format!("rjson_{}", ulid::Ulid::generate()));
    let blocks = dir.join("blocks");
    std::fs::create_dir_all(&blocks).unwrap();
    std::fs::write(
        blocks.join("grid.html"),
        "{% set items = block.itemsJson | json_parse %}{% for i in items %}[{{ i.title }}]{% endfor %}",
    )
    .unwrap();
    let engine = TemplateEngine::new(Some(dir.clone())).unwrap();
    let block = json!({"itemsJson": "[{\"title\":\"甲\"},{\"title\":\"乙\"}]"});
    let html = engine.render_block("grid", &block, &RenderData::default()).unwrap().unwrap();
    assert!(html.contains("[甲][乙]"), "{html}");
    // 脏数据不应让渲染失败
    let bad = json!({"itemsJson": "not json"});
    let html2 = engine.render_block("grid", &bad, &RenderData::default()).unwrap().unwrap();
    assert_eq!(html2, "");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unknown_block_returns_none() {
    let engine = engine();
    let data = RenderData::default();
    assert!(engine.render_block("totallyUnknown", &Value::Null, &data).unwrap().is_none());
}

#[test]
fn user_template_overrides_builtin() {
    let dir = std::env::temp_dir().join(format!("rtpl_{}", ulid::Ulid::generate()));
    let blocks = dir.join("blocks");
    std::fs::create_dir_all(&blocks).unwrap();
    std::fs::write(
        blocks.join("hero.html"),
        "<custom>{{ block.title }}</custom>",
    )
    .unwrap();
    let engine = TemplateEngine::new(Some(dir.clone())).unwrap();
    let block = json!({"title": "自定义"});
    let html = engine.render_block("hero", &block, &RenderData::default()).unwrap().unwrap();
    assert!(html.contains("<custom>自定义</custom>"), "{html}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn strict_mode_reports_undefined_variable() {
    let dir = std::env::temp_dir().join(format!("rbad_{}", ulid::Ulid::generate()));
    let blocks = dir.join("blocks");
    std::fs::create_dir_all(&blocks).unwrap();
    std::fs::write(blocks.join("bad.html"), "{{ block.not_exist }}").unwrap();
    let engine = TemplateEngine::new(Some(dir.clone())).unwrap();
    let err = engine.render_block("bad", &json!({}), &RenderData::default()).unwrap_err();
    assert!(err.contains("undefined") || err.contains("未定义"), "{err}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn validate_templates_detects_field_mismatch() {
    let dir = std::env::temp_dir().join(format!("rval_{}", ulid::Ulid::generate()));
    let blocks = dir.join("blocks");
    std::fs::create_dir_all(&blocks).unwrap();
    std::fs::write(
        blocks.join("hero.html"),
        "{{ block.titel }}{% if subtitle %}x{% endif %}{% set items = block.itemsJson | json_parse %}{% for it in items %}{{ it.name }}{% endfor %}",
    )
    .unwrap();
    let engine = TemplateEngine::new(Some(dir.clone())).unwrap();
    let mut fields = HashMap::new();
    fields.insert("hero".to_string(), vec!["title".to_string(), "itemsJson".to_string()]);
    let errors = engine.validate_templates(&fields);
    // 只报真正的字段拼写错误 titel；循环变量 it/subtitle、过滤器 json_parse 不应误报。
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("titel"), "{errors:?}");
    assert!(errors[0].contains("title, itemsJson"), "{errors:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn custom_layout_and_style_override() {
    let dir = std::env::temp_dir().join(format!("rlayout_{}", ulid::Ulid::generate()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("layout.html"),
        "<body data-layout=\"1\"><style>{{ style }}</style>{{ header }}<main>{{ blocks }}</main>{{ footer }}</body>",
    )
    .unwrap();
    std::fs::write(dir.join("style.css"), "body{background:rgb(1,2,3)}").unwrap();

    let engine = TemplateEngine::new(Some(dir.clone())).unwrap();
    assert_eq!(engine.custom_style().unwrap(), "body{background:rgb(1,2,3)}");
    let html = engine
        .render_layout("标题", "描述", "<meta x=\"1\">", "CSS", "HEADER", "BLOCKS", "FOOTER")
        .unwrap()
        .unwrap();
    assert!(html.contains("data-layout=\"1\""), "{html}");
    assert!(html.contains("CSS"), "{html}");
    assert!(html.contains("HEADER"), "{html}");
    assert!(html.contains("BLOCKS"), "{html}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn no_layout_returns_none() {
    let engine = engine();
    assert!(engine
        .render_layout("t", "d", "", "", "", "", "")
        .unwrap()
        .is_none());
    assert!(engine.custom_style().is_none());
}
