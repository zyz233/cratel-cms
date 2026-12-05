use std::collections::HashMap;

use axum::{Extension, Json, extract::Query, response::{IntoResponse, Response}};
use serde_json::{Value, json};

use crate::{access::AccessRule, api::AppState, plugin::Plugin};

/// 跨集合搜索插件：提供 `GET /api/_search?q=&collections=&limit=`。
/// 只搜索公开可读集合，并在返回前剔除 private 字段。
pub fn plugin() -> Plugin {
    Plugin::new("search").label("跨集合搜索")
}

pub async fn handler(
    Extension(state): Extension<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let needle = params
        .get("q")
        .map(|value| value.trim().to_lowercase())
        .unwrap_or_default();
    if needle.is_empty() {
        return Json(json!({ "results": [] })).into_response();
    }
    let limit = params
        .get("limit")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(20)
        .min(100);
    let targets: Vec<String> = match params.get("collections") {
        Some(value) => value
            .split(',')
            .filter(|slug| !slug.is_empty())
            .map(str::to_string)
            .collect(),
        None => state
            .config
            .collections
            .iter()
            .map(|collection| collection.slug.clone())
            .collect(),
    };

    let mut results = Vec::new();
    for slug in targets {
        let Some(definition) = state.config.collections.iter().find(|item| item.slug == slug)
        else {
            continue;
        };
        if definition.access.read != AccessRule::Anyone {
            continue;
        }
        let documents = match state.repo.list(&slug).await {
            Ok(docs) => docs,
            Err(error) => {
                eprintln!("[search] 加载 {slug} 失败: {error}");
                continue;
            }
        };
        for document in documents {
            let mut safe = document.data.clone();
            if let Some(object) = safe.as_object_mut() {
                for field in &definition.fields {
                    if field.private {
                        object.remove(&field.name);
                    }
                }
            }
            if contains(&safe, &needle) {
                results.push(json!({
                    "collection": slug,
                    "id": document.doc_id,
                    "data": safe,
                }));
                if results.len() >= limit {
                    break;
                }
            }
        }
        if results.len() >= limit {
            break;
        }
    }
    Json(json!({ "results": results })).into_response()
}

fn contains(value: &Value, needle: &str) -> bool {
    match value {
        Value::String(text) => text.to_lowercase().contains(needle),
        Value::Number(number) => number.to_string().contains(needle),
        Value::Bool(flag) => flag.to_string().contains(needle),
        Value::Array(items) => items.iter().any(|item| contains(item, needle)),
        Value::Object(map) => map.values().any(|item| contains(item, needle)),
        Value::Null => false,
    }
}
