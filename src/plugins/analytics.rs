use crate::{
    access::{AccessRule, CollectionAccess},
    config::{Field, FieldType, Global},
    plugin::{Plugin, RenderContext},
};

/// 统计代码插件：提供一个全局配置存 head 注入代码，默认不启用。
pub fn plugin() -> Plugin {
    Plugin::new("analytics")
        .label("统计代码")
        .global(
            Global::new("analytics")
                .label("统计代码")
                .field(
                    Field::new("trackingCode", FieldType::Textarea).label("Head 注入代码"),
                )
                .access(
                    CollectionAccess::new()
                        .read(AccessRule::Anyone)
                        .update(AccessRule::HasRole(vec!["admin".to_string()])),
                ),
        )
        .head(head)
}

fn head(context: &RenderContext<'_>) -> String {
    let Some(global) = context.globals.get("analytics") else {
        return String::new();
    };
    let code = global
        .get("trackingCode")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim();
    // 管理员在后台配置的受信任代码片段；仍做基础净化避免闭合标签逃逸。
    code.replace("</script>", "<\\/script>")
}
