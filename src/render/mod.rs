//! 模板渲染层（A′ 方案）：用户模板优先，框架自带模板兜底。
//!
//! 设计原则（见 使用手册.md）：
//! - 模板文件名 = blockType slug（约定优于配置）
//! - 模板变量名 = content.toml 字段名（数据即字段）
//! - 自带模板即文档；未命中时用 Rust 内置渲染兜底
//! - MiniJinja Strict 模式 + 启动期一致性校验，错误可操作

use std::path::{Path, PathBuf};
use std::sync::Arc;

use minijinja::{Environment, UndefinedBehavior, context, value::Serde};
use serde_json::Value;

#[cfg(test)]
mod tests;

/// 渲染所需的上下文数据。Rust 只负责准备数据，模板负责展示。
#[derive(Debug, Clone, Default)]
pub struct RenderData {
    /// 当前页面文档（全部字段）
    pub page: Value,
    /// 所有 globals，slug -> data
    pub globals: std::collections::HashMap<String, Value>,
    /// 供自定义模板使用的新闻列表数据（默认空，可由项目注入）
    pub news: Vec<Value>,
    /// 查询参数（?lang= 等）
    pub query: std::collections::HashMap<String, String>,
}

/// 模板引擎：持有预编译的 Environment，渲染时不重复解析。
pub struct TemplateEngine {
    env: Environment<'static>,
    /// 用户模板目录（含 blocks/ 子目录）
    template_dir: Option<PathBuf>,
}

impl TemplateEngine {
    /// 创建引擎：加载框架自带模板，再加载用户目录覆盖同名模板。
    pub fn new(template_dir: Option<PathBuf>) -> Result<Self, String> {
        let mut env = Environment::new();
        env.set_undefined_behavior(UndefinedBehavior::Strict);
        env.set_auto_escape_callback(|name| {
            if name.ends_with(".html") || name.ends_with(".htm") || name.ends_with(".xml") {
                minijinja::AutoEscape::Html
            } else {
                minijinja::AutoEscape::None
            }
        });

        Self::register_helpers(&mut env);

        // 内置模板：编译期嵌入，兜底用
        for (name, source) in builtin_templates() {
            env.add_template_owned(name, source)
                .map_err(|error| format!("内置模板编译失败: {error}"))?;
        }

        // 用户模板：从磁盘加载，同名覆盖内置
        if let Some(dir) = &template_dir {
            Self::load_user_templates(&mut env, dir)?;
        }

        Ok(Self { env, template_dir })
    }

    /// 注册模板辅助函数。保持与 site.rs 现有安全函数一致。
    fn register_helpers(env: &mut Environment<'static>) {
        env.add_function("safe_url", |url: String| -> String {
            let trimmed = url.trim();
            if trimmed.starts_with("http://")
                || trimmed.starts_with("https://")
                || trimmed.starts_with('/')
            {
                trimmed.to_string()
            } else {
                String::new()
            }
        });
        env.add_function("css_url", |url: String| -> String {
            // 只允许安全 URL 字符，防 CSS 注入
            url.chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '-' | '_' | ':' | '?'))
                .collect()
        });
        // 把 JSON 字符串字段解析为对象/数组，供组合区块模板遍历。
        // 失败时返回空数组，避免模板因脏数据整体渲染失败。
        env.add_filter("json_parse", |value: minijinja::Value| -> minijinja::Value {
            let raw = value.to_string();
            match serde_json::from_str::<serde_json::Value>(&raw) {
                Ok(parsed) => minijinja::Value::from(Serde(parsed)),
                Err(_) => minijinja::Value::from(Serde(Vec::<serde_json::Value>::new())),
            }
        });
    }

    fn load_user_templates(env: &mut Environment<'static>, dir: &Path) -> Result<(), String> {
        // layout.html：整页外壳（可选）
        let layout_path = dir.join("layout.html");
        if layout_path.exists() {
            let source = std::fs::read_to_string(&layout_path)
                .map_err(|error| format!("读取 {} 失败: {error}", layout_path.display()))?;
            env.add_template_owned("layout.html", source)
                .map_err(|error| {
                    format!("用户模板 {} 编译失败: {error}\n提示: 检查 Jinja 语法与变量名", layout_path.display())
                })?;
        }

        let blocks_dir = dir.join("blocks");
        if !blocks_dir.exists() {
            return Ok(());
        }
        let entries = std::fs::read_dir(&blocks_dir)
            .map_err(|error| format!("读取模板目录 {} 失败: {error}", blocks_dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("读取模板条目失败: {error}"))?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = match path.extension().and_then(|ext| ext.to_str()) {
                Some("html") | Some("htm") => path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or_default()
                    .to_string(),
                _ => continue,
            };
            let source = std::fs::read_to_string(&path)
                .map_err(|error| format!("读取模板 {} 失败: {error}", path.display()))?;
            let template_name = format!("{name}.html");
            env.add_template_owned(template_name.clone(), source)
                .map_err(|error| {
                    format!("用户模板 {} 编译失败: {error}\n提示: 检查 Jinja 语法与变量名", path.display())
                })?;
        }
        Ok(())
    }

    /// 渲染一个区块。优先用户模板 `blocks/{blockType}.html`，
    /// 其次框架自带模板 `builtin/{blockType}.html`，都没有返回 None 让调用方兜底。
    /// `block` 是当前区块的数据（模板里用 `block.<字段>` 访问），`data.page` 是整页数据。
    pub fn render_block(&self, block_type: &str, block: &Value, data: &RenderData) -> Result<Option<String>, String> {
        let user_name = format!("{block_type}.html");
        let builtin_name = format!("builtin/{block_type}.html");
        let name = if self.env.get_template(&user_name).is_ok() {
            user_name
        } else if self.env.get_template(&builtin_name).is_ok() {
            builtin_name
        } else {
            return Ok(None);
        };

        let tpl = self.env.get_template(&name).map_err(|e| e.to_string())?;
        let ctx = context! {
            block => Serde(block),
            page => Serde(&data.page),
            globals => Serde(&data.globals),
            news => Serde(&data.news),
            query => Serde(&data.query),
        };
        let html = tpl.render(ctx).map_err(|error| {
            format!("模板 {name} 渲染失败: {error}\n提示: 检查变量名是否与 content.toml 字段一致")
        })?;
        Ok(Some(html))
    }

    /// 渲染用户自定义整页外壳。返回 None 表示未配置 layout.html，调用方用默认外壳。
    /// header/blocks/footer/style 等片段标记为安全 HTML（由框架生成，非用户输入）。
    #[allow(clippy::too_many_arguments)]
    pub fn render_layout(
        &self,
        title: &str,
        description: &str,
        head_extra: &str,
        style: &str,
        header: &str,
        blocks: &str,
        footer: &str,
    ) -> Result<Option<String>, String> {
        if self.env.get_template("layout.html").is_err() {
            return Ok(None);
        }
        let tpl = self.env.get_template("layout.html").map_err(|e| e.to_string())?;
        let ctx = context! {
            title => title,
            description => description,
            head_extra => minijinja::value::Value::from_safe_string(head_extra.to_string()),
            style => minijinja::value::Value::from_safe_string(style.to_string()),
            header => minijinja::value::Value::from_safe_string(header.to_string()),
            blocks => minijinja::value::Value::from_safe_string(blocks.to_string()),
            footer => minijinja::value::Value::from_safe_string(footer.to_string()),
        };
        let html = tpl.render(ctx).map_err(|error| {
            format!("layout.html 渲染失败: {error}\n提示: 可用变量 title/description/head_extra/style/header/blocks/footer")
        })?;
        Ok(Some(html))
    }

    /// 读取用户自定义样式文件 templates/style.css；不存在返回 None。
    pub fn custom_style(&self) -> Option<String> {
        let dir = self.template_dir.as_ref()?;
        let path = dir.join("style.css");
        std::fs::read_to_string(path).ok()
    }

    /// 校验所有用户模板的变量名是否在对应区块定义中。
    /// 返回错误列表（空表示通过）。这是"启动期强校验"的核心。
    pub fn validate_templates(&self, block_fields: &std::collections::HashMap<String, Vec<String>>) -> Vec<String> {
        let mut errors = Vec::new();
        let dir = match &self.template_dir {
            Some(dir) => dir,
            None => return errors,
        };
        let blocks_dir = dir.join("blocks");
        if !blocks_dir.exists() {
            return errors;
        }
        let Ok(entries) = std::fs::read_dir(&blocks_dir) else {
            return errors;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let block_type = match path.file_stem().and_then(|s| s.to_str()) {
                Some(s) => s.to_string(),
                None => continue,
            };
            let source = match std::fs::read_to_string(&path) {
                Ok(s) => s,
                Err(_) => continue,
            };
            let used_vars = extract_variables(&source);
            let declared = block_fields.get(&block_type);
            for var in used_vars {
                // 忽略上下文内置变量
                if matches!(var.as_str(), "block" | "page" | "globals" | "news" | "query" | "loop") {
                    continue;
                }
                match declared {
                    None => errors.push(format!(
                        "模板 templates/blocks/{block_type}.html 引用变量 '{var}'，但 content.toml 中未定义区块 '{block_type}'\n\
                         提示: 在 content.toml 添加 [[blocks]] slug = \"{block_type}\"，或删除该模板"
                    )),
                    Some(fields) if !fields.contains(&var) => {
                        let hint = nearest_field(&var, fields)
                            .map(|near| format!(" 提示: 是否想写 '{near}'？"))
                            .unwrap_or_default();
                        errors.push(format!(
                            "模板 templates/blocks/{block_type}.html 引用未定义字段 '{var}'；区块 '{block_type}' 可用字段: {}{}",
                            fields.join(", "), hint
                        ))
                    }
                    _ => {}
                }
            }
        }
        errors
    }

    pub fn template_dir(&self) -> Option<&Path> {
        self.template_dir.as_deref()
    }
}

/// 在候选字段中找与输入最接近的（编辑距离 <= 2），用于错误提示。
fn nearest_field<'a>(input: &str, fields: &'a [String]) -> Option<&'a str> {
    fn distance(a: &str, b: &str) -> usize {
        let (a, b) = (a.as_bytes(), b.as_bytes());
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, ca) in a.iter().enumerate() {
            let mut prev = row[0];
            row[0] = i + 1;
            for (j, cb) in b.iter().enumerate() {
                let old = row[j + 1];
                row[j + 1] = (row[j + 1] + 1)
                    .min(row[j] + 1)
                    .min(prev + usize::from(ca != cb));
                prev = old;
            }
        }
        row[b.len()]
    }
    fields
        .iter()
        .filter(|f| distance(input, f) <= 2)
        .min_by_key(|f| distance(input, f))
        .map(String::as_str)
}

/// 从模板源码中提取 `block.<字段>` 形式的字段引用。
///
/// 只校验 `block.xxx`：这是模板访问区块数据的唯一方式，也是唯一需要与
/// `content.toml` 字段一一对应的部分。`{% set %}`、循环变量（如 `item`）、
/// 过滤器（如 `json_parse`）、Jinja 关键字都是模板内部语法，不应报为字段错误。
fn extract_variables(source: &str) -> Vec<String> {
    let mut vars = Vec::new();
    let mut rest = source;
    while let Some(pos) = rest.find("block.") {
        let after = &rest[pos + "block.".len()..];
        let field: String = after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let consumed = after.char_indices().nth(field.chars().count()).map(|(i, _)| i).unwrap_or(after.len());
        if !field.is_empty() {
            vars.push(field);
        }
        rest = &after[consumed..];
    }
    vars.sort();
    vars.dedup();
    vars
}

/// 框架自带模板：只保留 4 个通用原子区块。
/// 组合型区块（hero/features/cta 等）由 AI 按需写模板，不属于框架核心。
fn builtin_templates() -> Vec<(&'static str, &'static str)> {
    vec![
        ("builtin/text.html", include_str!("../../templates/builtin/blocks/text.html")),
        ("builtin/rich-text.html", include_str!("../../templates/builtin/blocks/rich-text.html")),
        ("builtin/image.html", include_str!("../../templates/builtin/blocks/image.html")),
        ("builtin/video.html", include_str!("../../templates/builtin/blocks/video.html")),
    ]
}

/// 全局共享的引擎（启动时初始化一次）。
pub type SharedEngine = Arc<TemplateEngine>;
