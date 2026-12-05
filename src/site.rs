use std::sync::Arc;

use axum::{
    Extension,
    extract::{Path, Query},
    http::StatusCode,
    response::{Html, IntoResponse, Response},
};
use serde_json::{Value, json};

use crate::{
    config::Config,
    plugin::RenderContext,
    render::{RenderData, SharedEngine, TemplateEngine},
    repository::Repository,
};

#[derive(Clone)]
pub struct SiteState {
    pub repo: Arc<Repository>,
    pub config: Arc<Config>,
    /// 模板引擎（A′ 方案）。None 时全部走 Rust 内置渲染（兼容旧测试）。
    pub engine: Option<SharedEngine>,
}

impl SiteState {
    /// 创建带模板引擎的 SiteState。
    pub fn with_engine(
        repo: Arc<Repository>,
        config: Config,
        template_dir: Option<std::path::PathBuf>,
    ) -> Result<Self, String> {
        let engine = TemplateEngine::new(template_dir)?;
        Ok(Self { repo, config: Arc::new(config), engine: Some(Arc::new(engine)) })
    }
}

/// GET /site/{slug} — 公开官网页面：按 slug 查询 pages 集合，组合 Globals 与区块渲染 HTML。
pub async fn page(
    Extension(state): Extension<SiteState>,
    axum::extract::Path(slug): axum::extract::Path<String>,
    axum::extract::Query(query): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    match render(&state, &slug, &query).await {
        Ok(html) => Html(html).into_response(),
        Err(status) => status.into_response(),
    }
}

/// 原站风格短路由（`/about`、`/contact` 等）：从请求路径推导页面 slug。
pub async fn short_page(
    Extension(state): Extension<SiteState>,
    axum::extract::OriginalUri(original_uri): axum::extract::OriginalUri,
    axum::extract::Query(query): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let slug = original_uri.path().trim_start_matches('/').to_string();
    match render(&state, &slug, &query).await {
        Ok(html) => Html(html).into_response(),
        Err(status) => status.into_response(),
    }
}

async fn render(
    state: &SiteState,
    slug: &str,
    query: &std::collections::HashMap<String, String>,
) -> Result<String, StatusCode> {
    let pages = state
        .repo
        .find_by_field("pages", "slug", slug)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let doc = pages.first().ok_or(StatusCode::NOT_FOUND)?;

    let config = &state.config;

    let globals = load_all_globals(state).await;
    let empty_global = Value::Object(serde_json::Map::new());
    let settings = globals.get("site-settings").unwrap_or(&empty_global);
    let nav = globals.get("nav").unwrap_or(&empty_global);
    let footer = globals.get("footer").unwrap_or(&empty_global);

    let mut page_data = doc.data.clone();
    for plugin in &config.plugins {
        if let Some(transform) = plugin.transform {
            transform(&mut page_data, &globals, query);
        }
    }
    // SEO 元数据优先：meta.title 覆盖页面标题，meta.description 作为 description。
    let meta = page_data.get("meta");
    let title = text(
        meta.and_then(|value| value.get("title")).filter(|v| !v.as_str().is_none_or(str::is_empty)),
        &text(page_data.get("title"), "Cratel CMS"),
    );
    let description = text(meta.and_then(|value| value.get("description")), "");

    let head_extra: String = config
        .plugins
        .iter()
        .filter_map(|plugin| plugin.head_html)
        .map(|render| {
            render(&RenderContext {
                data: &page_data,
                globals: &globals,
            })
        })
        .collect();
    let og_tags = head_extra;

    let news: Vec<Value> = Vec::new();

    let render_data = RenderData {
        page: page_data.clone(),
        globals: globals.clone(),
        news: news.clone(),
        query: query.clone(),
    };
    let blocks = page_data
        .get("blocks")
        .and_then(Value::as_array)
        .map(|array| {
            array
                .iter()
                .map(|block| {
                    // A′ 方案：有模板（用户定义或框架自带）时走模板，否则 Rust 兜底。
                    let block_type = block.get("blockType").and_then(Value::as_str).unwrap_or("");
                    if let Some(engine) = &state.engine {
                        match engine.render_block(block_type, block, &render_data) {
                            Ok(Some(html)) => return html,
                            Ok(None) => {} // 无模板，走 Rust 兜底
                            Err(error) => {
                                // 模板错误：输出到 HTML 注释便于 AI 定位，同时走兜底
                                eprintln!("[site] 模板渲染失败: {error}");
                            }
                        }
                    }
                    render_block_for(block)
                })
                .collect::<String>()
        })
        .unwrap_or_default();
    let hero = format!("<section class=\"page-hero\"><h1>{}</h1></section>", escape(&title));
    let empty = if blocks.is_empty() {
        "<div class=\"empty-card\"><div class=\"empty-icon\">✦</div><h2>页面还是空的</h2><p>在后台「页面」编辑此页，添加文本 / 富文本 / 图片 / 视频区块即可。</p></div>"
            .to_string()
    } else {
        String::new()
    };

    render_shell(
        state,
        &title,
        &description,
        &og_tags,
        &render_header(settings, nav),
        &format!("{hero}{blocks}{empty}"),
        &render_footer(settings, footer),
    )
}

/// 统一页面外壳：用户 layout.html 优先，否则内置格式。
/// 样式：templates/style.css 存在则覆盖内置 STYLE。
fn render_shell(
    state: &SiteState,
    title: &str,
    description: &str,
    head_extra: &str,
    header: &str,
    blocks: &str,
    footer: &str,
) -> Result<String, StatusCode> {
    let style = state
        .engine
        .as_ref()
        .and_then(|engine| engine.custom_style())
        .unwrap_or_else(|| STYLE.to_string());

    if let Some(engine) = &state.engine {
        match engine.render_layout(title, description, head_extra, &style, header, blocks, footer) {
            Ok(Some(html)) => return Ok(html),
            Ok(None) => {}
            Err(error) => eprintln!("[site] layout.html 渲染失败，使用默认外壳: {error}"),
        }
    }

    Ok(format!(
        "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"UTF-8\">\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\
<meta name=\"description\" content=\"{}\">\
{}\
<title>{}</title><style>{}</style></head><body>\
{}<main class=\"site-main\">{}</main>{}</body></html>",
        escape(description),
        head_extra,
        escape(title),
        style,
        header,
        blocks,
        footer,
    ))
}

/// GET /news — 新闻列表：栏目筛选 + 每页 9 条分页。
pub async fn news_list(
    Extension(state): Extension<SiteState>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Response {
    let mut docs = published_news(&state).await;
    let category = params.get("category").map(String::as_str).unwrap_or_default();
    if !category.is_empty() {
        docs.retain(|item| text(item.get("category"), "") == category);
    }
    let page = params
        .get("page")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(1)
        .max(1);
    let per_page = 9usize;
    let total_pages = docs.len().div_ceil(per_page);
    let start = (page - 1) * per_page;
    let shown: Vec<Value> = docs.iter().skip(start).take(per_page).cloned().collect();

    // 新闻栏目从 site-settings.newsCategories 读取，未配置时用通用默认。
    let globals = load_all_globals(&state).await;
    let settings = globals.get("site-settings");
    let categories: Vec<String> = settings
        .and_then(|s| s.get("newsCategories"))
        .and_then(Value::as_array)
        .map(|array| {
            array
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or_else(|| {
            vec!["新闻".to_string()]
        });
    let filters = categories
        .iter()
        .map(|item| {
            let active = if *item == category { " active" } else { "" };
            let href = format!("/news?category={item}");
            format!(
                "<a class=\"news-filter{}\" href=\"{}\">{}</a>",
                active,
                escape(&href),
                escape(item)
            )
        })
        .collect::<String>();
    let cards = shown.iter().map(news_card).collect::<String>();
    let pager = format!(
        "<div class=\"pagination\">{}</div>",
        (1..=total_pages.max(1))
            .map(|number| {
                let suffix = if category.is_empty() {
                    String::new()
                } else {
                    format!("&category={category}")
                };
                let href = format!("/news?page={number}{suffix}");
                let active = if number == page { " active" } else { "" };
                format!(
                    "<a class=\"page-link{}\" href=\"{}\">{}</a>",
                    active,
                    escape(&href),
                    number
                )
            })
            .collect::<String>()
    );
    let body = format!(
        "<section class=\"section\"><div class=\"section-head\"><span class=\"eyebrow\">NEWS</span>\
<h1>新闻资讯</h1></div><div class=\"news-filters\"><a class=\"news-filter{}\" href=\"/news\">全部</a>{}</div>\
<div class=\"news-grid\">{}</div>{}</section>",
        if category.is_empty() { " active" } else { "" },
        filters,
        cards,
        pager,
    );
    // 描述从 site-settings.siteName 拼出，避免写死品牌名；无配置时用通用"新闻资讯"。
    let site_name = settings
        .and_then(|s| s.get("siteName"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let news_description = if site_name.is_empty() {
        "新闻资讯".to_string()
    } else {
        format!("{site_name}新闻资讯")
    };
    let head_data = json!({"title": "新闻资讯", "meta": {"description": news_description}});
    let html = news_shell(&state, "新闻资讯", &head_data, &body, "").await;
    Html(html).into_response()
}

/// GET /news/{slug} — 新闻详情：正文、上下篇、相关新闻与 JSON-LD。
pub async fn news_detail(
    Extension(state): Extension<SiteState>,
    Path(slug): Path<String>,
) -> Response {
    let docs = published_news(&state).await;
    let Some(index) = docs
        .iter()
        .position(|item| text(item.get("slug"), "") == slug)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let item = &docs[index];
    let title = text(item.get("title"), "新闻详情");
    let category = text(item.get("category"), "");
    let date = text(item.get("date"), "");
    let meta = item.get("meta").cloned().unwrap_or_else(|| json!({}));

    let newer = index.checked_sub(1).map(|position| &docs[position]);
    let older = docs.get(index + 1);
    let nav_html = format!(
        "<div class=\"news-adjacent\">{}{}</div>",
        newer
            .map(|doc| format!(
                "<a href=\"/news/{}\">← {}</a>",
                escape(&text(doc.get("slug"), "")),
                escape(&text(doc.get("title"), ""))
            ))
            .unwrap_or_default(),
        older
            .map(|doc| format!(
                "<a href=\"/news/{}\">{} →</a>",
                escape(&text(doc.get("slug"), "")),
                escape(&text(doc.get("title"), ""))
            ))
            .unwrap_or_default(),
    );
    let related: Vec<&Value> = docs
        .iter()
        .filter(|doc| {
            text(doc.get("category"), "") == category
                && text(doc.get("slug"), "") != slug
        })
        .take(3)
        .collect();
    let related_html = if related.is_empty() {
        String::new()
    } else {
        format!(
            "<div class=\"news-related\"><h3>相关新闻</h3><div class=\"news-grid\">{}</div></div>",
            related.iter().map(|doc| news_card(doc)).collect::<String>()
        )
    };
    let body = format!(
        "<article class=\"news-detail\"><div class=\"section-head\"><span class=\"eyebrow\">NEWS</span>\
<h1>{}</h1><p class=\"news-meta\">{} · {}</p></div>\
{}<div class=\"news-nav\">{}{}</div></article>",
        escape(&title),
        escape(&category),
        escape(&date),
        news_body_html(item.get("body")),
        nav_html,
        related_html,
    );
    let jsonld = json!({
        "@context": "https://schema.org",
        "@type": "Article",
        "headline": title,
        "datePublished": date,
        "description": text(meta.get("description"), ""),
    })
    .to_string()
    .replace('<', "\\u003c");
    let head = format!("<script type=\"application/ld+json\">{jsonld}</script>");
    let html = news_shell(&state, &title, item, &body, &head).await;
    Html(html).into_response()
}

async fn published_news(state: &SiteState) -> Vec<Value> {
    let mut docs: Vec<Value> = match state.repo.list("news").await {
        Ok(rows) => rows.into_iter().map(|doc| doc.data).collect(),
        Err(error) => {
            eprintln!("[site] 加载新闻列表失败: {error}");
            Vec::new()
        }
    };
    docs.retain(|item| text(item.get("status"), "published") == "published");
    docs.sort_by_key(|item| std::cmp::Reverse(text(item.get("date"), "")));
    docs
}

async fn news_shell(
    state: &SiteState,
    title: &str,
    data: &Value,
    body: &str,
    extra_head: &str,
) -> String {
    let globals = load_all_globals(state).await;
    let empty = Value::Object(serde_json::Map::new());
    let settings = globals.get("site-settings").unwrap_or(&empty);
    let nav = globals.get("nav").unwrap_or(&empty);
    let footer = globals.get("footer").unwrap_or(&empty);

    let head_extra: String = state
        .config
        .plugins
        .iter()
        .filter_map(|plugin| plugin.head_html)
        .map(|render| {
            render(&RenderContext {
                data,
                globals: &globals,
            })
        })
        .collect();
    let meta = data.get("meta");
    let seo_title = text(meta.and_then(|value| value.get("title")), "");
    let page_title = if seo_title.is_empty() { title } else { &seo_title };
    let description = text(meta.and_then(|value| value.get("description")), "");
    let combined_head = format!("{head_extra}{extra_head}");
    render_shell(
        state,
        page_title,
        &description,
        &combined_head,
        &render_header(settings, nav),
        body,
        &render_footer(settings, footer),
    )
    .unwrap_or_else(|status| format!("<html><body>{}</body></html>", status.as_u16()))
}

fn news_card(item: &Value) -> String {
    let slug = text(item.get("slug"), "");
    let cover = item.get("cover").and_then(Value::as_str).unwrap_or("");
    let cover_html = if cover.is_empty() {
        "<div class=\"news-cover\"></div>".to_string()
    } else {
        format!("<div class=\"news-cover\"><img src=\"{}\" alt=\"\"></div>", safe_url(cover))
    };
    format!(
        "<a class=\"news-card\" href=\"/news/{}\">{}<h3>{}</h3><p>{}</p><time>{}</time></a>",
        escape(&slug),
        cover_html,
        escape(&text(item.get("title"), "")),
        escape(&text(item.get("excerpt"), "")),
        escape(&text(item.get("date"), "")),
    )
}

fn news_body_html(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .map(|block| match text(block.get("blockType"), "").as_str() {
                    "heading" => format!("<h2>{}</h2>", escape(&text(block.get("text"), ""))),
                    "paragraph" => format!("<p>{}</p>", markdown_html(&rich_text(block.get("text")))),
                    "image" => {
                        let url = block
                            .get("image")
                            .and_then(Value::as_str)
                            .or_else(|| block.get("url").and_then(Value::as_str))
                            .unwrap_or("");
                        if url.is_empty() {
                            String::new()
                        } else {
                            format!(
                                "<figure class=\"news-figure\"><img src=\"{}\" alt=\"\"><figcaption>{}</figcaption></figure>",
                                safe_url(url),
                                escape(&text(block.get("caption"), "")),
                            )
                        }
                    }
                    "video" => {
                        let url = block.get("url").and_then(Value::as_str).unwrap_or("");
                        if url.is_empty() {
                            String::new()
                        } else {
                            format!("<video class=\"news-video\" src=\"{}\" controls></video>", safe_url(url))
                        }
                    }
                    _ => String::new(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// GET /sitemap.xml — 已发布页面与新闻的站点地图。
pub async fn sitemap(Extension(state): Extension<SiteState>) -> Response {
    let base = std::env::var("CMS_SITE_URL")
        .unwrap_or_else(|_| "http://localhost:6502".to_string());
    let mut paths: Vec<String> = Vec::new();
    let pages = match state.repo.list("pages").await {
        Ok(docs) => docs,
        Err(error) => {
            eprintln!("[sitemap] 加载页面失败: {error}");
            Vec::new()
        }
    };
    for doc in pages {
        if text(doc.data.get("status"), "published") != "published" {
            continue;
        }
        let slug = text(doc.data.get("slug"), "");
        if slug.is_empty() {
            continue;
        }
        paths.push(if slug == "home" {
            "/".to_string()
        } else {
            format!("/site/{slug}")
        });
    }
    let news = match state.repo.list("news").await {
        Ok(docs) => docs,
        Err(error) => {
            eprintln!("[sitemap] 加载新闻失败: {error}");
            Vec::new()
        }
    };
    for doc in news {
        if text(doc.data.get("status"), "published") != "published" {
            continue;
        }
        let slug = text(doc.data.get("slug"), "");
        if !slug.is_empty() {
            paths.push(format!("/news/{slug}"));
        }
    }
    let urls = paths
        .iter()
        .map(|path| format!("<url><loc>{}{}</loc></url>", escape(&base), escape(path)))
        .collect::<String>();
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">{urls}</urlset>"
    );
    (
        [(axum::http::header::CONTENT_TYPE, "application/xml; charset=utf-8")],
        xml,
    )
        .into_response()
}

/// GET /robots.txt
pub async fn robots() -> Response {
    let base = std::env::var("CMS_SITE_URL")
        .unwrap_or_else(|_| "http://localhost:6502".to_string());
    let body = format!("User-agent: *\nAllow: /\nSitemap: {base}/sitemap.xml\n");
    (
        [(axum::http::header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        body,
    )
        .into_response()
}

async fn load_all_globals(state: &SiteState) -> std::collections::HashMap<String, Value> {
    match state.repo.list_globals().await {
        Ok(map) => map,
        Err(error) => {
            eprintln!("[site] 加载全局配置失败: {error}");
            std::collections::HashMap::new()
        }
    }
}

fn render_header(settings: &Value, nav: &Value) -> String {
    let site_name = escape(&text(settings.get("siteName"), "Cratel CMS"));
    let items = nav
        .get("items")
        .and_then(Value::as_array)
        .map(|array| {
            array
                .iter()
                .filter_map(|item| {
                    let label = text(item.get("label"), "");
                    if label.is_empty() {
                        return None;
                    }
                    Some(format!(
                        "<a href=\"{}\">{}</a>",
                        safe_url(&site_href(&text(item.get("href"), ""))),
                        escape(&label)
                    ))
                })
                .collect::<String>()
        })
        .unwrap_or_default();
    let cta = cta_html(settings.get("headerCtaLabel"), settings.get("headerCtaHref"));
    format!(
        "<header class=\"site-header\"><div class=\"header-inner\">\
<div class=\"brand\"><span class=\"brand-mark\"></span>{}</div><nav class=\"nav\">{}</nav>{}</div></header>",
        site_name, items, cta
    )
}

fn render_footer(settings: &Value, footer: &Value) -> String {
    let site_name = escape(&text(settings.get("siteName"), "Cratel CMS"));
    let description = escape(&text(footer.get("description"), ""));
    let quick_links = links_html(footer.get("quickLinks"));
    let contact_items = footer
        .get("contactItems")
        .and_then(Value::as_array)
        .map(|array| {
            array
                .iter()
                .map(|item| format!("<li>{}</li>", escape(&text(item.get("text"), ""))))
                .collect::<String>()
        })
        .unwrap_or_default();
    let copyright = escape(&text(footer.get("copyright"), ""));
    let icp = escape(&text(footer.get("icp"), ""));

    // 没有配置任何页脚数据时，只渲染一行极简版权，避免出现三列空壳。
    if description.is_empty() && quick_links.is_empty() && contact_items.is_empty() && icp.is_empty() {
        return format!(
            "<footer class=\"site-footer site-footer--simple\"><div class=\"footer-bottom\">\
<span>{}</span><span>Powered by Cratel CMS</span></div></footer>",
            if copyright.is_empty() { site_name } else { copyright }
        );
    }

    let quick_title = escape(&text(footer.get("quickLinksTitle"), "快速链接"));
    let contact_title = escape(&text(footer.get("contactTitle"), "联系我们"));
    format!(
        "<footer class=\"site-footer\"><div class=\"footer-grid\">\
<div><div class=\"footer-logo\">{}</div><p>{}</p></div>\
<div><h4>{}</h4><ul class=\"footer-links\">{}</ul></div>\
<div><h4>{}</h4><ul class=\"footer-contact\">{}</ul></div>\
</div><div class=\"footer-bottom\"><span>{}</span><span>{}</span></div></footer>",
        site_name, description, quick_title, quick_links, contact_title, contact_items, copyright, icp
    )
}

fn links_html(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_array)
        .map(|array| {
            array
                .iter()
                .filter_map(|item| {
                    let label = text(item.get("label"), "");
                    if label.is_empty() {
                        return None;
                    }
                    Some(format!(
                        "<li><a href=\"{}\">{}</a></li>",
                        safe_url(&site_href(&text(item.get("href"), ""))),
                        escape(&label)
                    ))
                })
                .collect::<String>()
        })
        .unwrap_or_default()
}

/// 官网内部链接：数据沿用 Payload 项目里的 `/`，这里映射到 /site/home。
fn site_href(href: &str) -> String {
    if href == "/" {
        "/site/home".to_string()
    } else {
        href.to_string()
    }
}

fn cta_html(label: Option<&Value>, href: Option<&Value>) -> String {
    let label = text(label, "");
    if label.is_empty() {
        return String::new();
    }
    format!(
        "<a class=\"cta-btn\" href=\"{}\">{}</a>",
        safe_url(&site_href(&text(href, ""))),
        escape(&label)
    )
}



fn render_block_for(block: &Value) -> String {
    let block_type = block
        .get("blockType")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let field = |name: &str| block.get(name);

    match block_type {
        // 4 个通用原子区块的 Rust 兜底（内置模板通常已命中，此处兜底无模板的场景）。
        "text" => format!(
            "<section class=\"block-text\"><p>{}</p></section>",
            escape(&text(field("content"), "")).replace('\n', "<br>")
        ),
        "rich-text" => format!(
            "<section class=\"section rich\"><p>{}</p></section>",
            escape(&text(field("content"), "")).replace('\n', "<br>")
        ),
        "image" => {
            let url = safe_url(&text(field("url"), ""));
            format!(
                "<figure class=\"image-block\"><img src=\"{}\" alt=\"{}\"><figcaption>{}</figcaption></figure>",
                url,
                escape(&text(field("alt"), "")),
                escape(&text(field("caption"), ""))
            )
        }
        "video" => {
            let url = safe_url(&text(field("url"), ""));
            format!(
                "<section class=\"block-video\"><video src=\"{}\" controls preload=\"metadata\"></video></section>",
                url
            )
        }
        _ => String::new(),
    }
}



/// 兼容纯字符串与 Payload Lexical JSON（root.children[].children[].text）。
fn rich_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.starts_with('{')
                && trimmed.contains("\"root\"")
                && let Ok(parsed) = serde_json::from_str::<Value>(trimmed)
            {
                return rich_text(Some(&parsed));
            }
            text.clone()
        }
        Some(Value::Object(object)) => {
            let mut output = String::new();
            if let Some(children) = object
                .get("root")
                .and_then(|root| root.get("children"))
                .and_then(Value::as_array)
            {
                for child in children {
                    if let Some(leaves) = child.get("children").and_then(Value::as_array) {
                        for leaf in leaves {
                            if let Some(piece) = leaf.get("text").and_then(Value::as_str) {
                                output.push_str(piece);
                            }
                        }
                    }
                    output.push('\n');
                }
            }
            output.trim_end().to_string()
        }
        _ => String::new(),
    }
}

/// 轻量 Markdown → HTML：支持 #/## 标题、-/* 列表、**粗体**、*斜体*、[链接](url)。
/// 所有文本均经 HTML 转义，URL 只接受 /、http://、https://。
fn markdown_html(source: &str) -> String {
    let mut output = String::new();
    let mut in_list = false;
    for line in source.lines() {
        let line = line.trim();
        if line.is_empty() {
            if in_list {
                output.push_str("</ul>");
                in_list = false;
            }
            continue;
        }
        if let Some(heading) = line.strip_prefix("## ").or_else(|| line.strip_prefix("# ")) {
            if in_list {
                output.push_str("</ul>");
                in_list = false;
            }
            output.push_str(&format!("<h3>{}</h3>", markdown_inline(heading)));
            continue;
        }
        if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            if !in_list {
                output.push_str("<ul>");
                in_list = true;
            }
            output.push_str(&format!("<li>{}</li>", markdown_inline(item)));
            continue;
        }
        if in_list {
            output.push_str("</ul>");
            in_list = false;
        }
        output.push_str(&format!("<p>{}</p>", markdown_inline(line)));
    }
    if in_list {
        output.push_str("</ul>");
    }
    output
}

fn markdown_inline(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut output = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '['
            && let Some(close) = chars[index + 1..]
                .iter()
                .position(|item| *item == ']')
                .map(|offset| index + 1 + offset)
            && close + 1 < chars.len()
            && chars[close + 1] == '('
            && let Some(end) = chars[close + 2..]
                .iter()
                .position(|item| *item == ')')
                .map(|offset| close + 2 + offset)
        {
            let label: String = chars[index + 1..close].iter().collect();
            let url: String = chars[close + 2..end].iter().collect();
            let href = safe_url(&url);
            if href.is_empty() {
                output.push_str(&escape(&label));
            } else {
                output.push_str(&format!("<a href=\"{}\">{}</a>", href, escape(&label)));
            }
            index = end + 1;
            continue;
        }
        if chars[index] == '*'
            && index + 1 < chars.len()
            && chars[index + 1] == '*'
            && let Some(end) = find_marker(&chars, index + 2, "**")
        {
            let inner: String = chars[index + 2..end].iter().collect();
            output.push_str(&format!("<strong>{}</strong>", escape(&inner)));
            index = end + 2;
            continue;
        }
        if chars[index] == '*'
            && let Some(end) = chars[index + 1..]
                .iter()
                .position(|item| *item == '*')
                .map(|offset| index + 1 + offset)
            && end > index + 1
        {
            let inner: String = chars[index + 1..end].iter().collect();
            output.push_str(&format!("<em>{}</em>", escape(&inner)));
            index = end + 1;
            continue;
        }
        output.push_str(&escape(&chars[index].to_string()));
        index += 1;
    }
    output
}

fn find_marker(chars: &[char], from: usize, marker: &str) -> Option<usize> {
    let needle: Vec<char> = marker.chars().collect();
    if from + needle.len() > chars.len() {
        return None;
    }
    (from..=chars.len() - needle.len())
        .find(|&index| chars[index..index + needle.len()] == needle[..])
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
    if value.starts_with('/') || value.starts_with("https://") || value.starts_with("http://") {
        escape(value)
    } else {
        String::new()
    }
}

/// CSS url() 上下文专用：先校验 URL 协议，再转义 CSS 特殊字符。
/// HTML 实体在 CSS 解析时会被还原，不能直接用 safe_url 的结果。
const STYLE: &str = "
:root{--brand:#4f46e5;--brand2:#7c3aed;--ink:#0f172a;--muted:#64748b;--line:#e2e8f0;--bg:#f8fafc;--radius:14px}
*{box-sizing:border-box}
html{scroll-behavior:smooth}
body{margin:0;display:flex;flex-direction:column;min-height:100vh;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI','PingFang SC','Microsoft YaHei',sans-serif;color:var(--ink);background:var(--bg);line-height:1.7}
a{color:inherit;text-decoration:none}
img{max-width:100%;height:auto}
.site-header{position:sticky;top:0;z-index:50;background:rgba(255,255,255,.92);backdrop-filter:blur(12px);border-bottom:1px solid var(--line)}
.header-inner{max-width:1120px;margin:0 auto;display:flex;align-items:center;gap:28px;padding:0 24px;height:70px}
.brand{display:flex;align-items:center;gap:10px;font-size:18px;font-weight:800;letter-spacing:.2px;white-space:nowrap;color:var(--ink)}
.brand-mark{width:30px;height:30px;border-radius:9px;background:linear-gradient(135deg,var(--brand),var(--brand2));box-shadow:0 4px 12px rgba(79,70,229,.28)}
.nav{display:flex;gap:6px;flex:1;align-items:center}
.nav:empty{display:none}
.nav a{font-size:14px;color:var(--muted);padding:8px 14px;border-radius:8px}
.nav a:hover{color:var(--brand);background:#eef2ff}
.cta-btn{display:inline-block;background:linear-gradient(135deg,var(--brand),var(--brand2));color:#fff!important;padding:10px 22px;border-radius:10px;font-size:14px;font-weight:700;box-shadow:0 4px 14px rgba(79,70,229,.25)}
.site-main{flex:1 0 auto}
.page-hero{max-width:1120px;margin:0 auto;padding:56px 24px 8px}
.page-hero h1{font-size:40px;line-height:1.3;margin:0;letter-spacing:-.6px;font-weight:800}
.page-hero::after{content:'';display:block;width:52px;height:4px;border-radius:4px;background:linear-gradient(90deg,var(--brand),var(--brand2));margin-top:18px}
.block-text,.rich{max-width:1120px;margin:0 auto;padding:0 24px}
.block-text{margin-top:24px}
.block-inner{background:#fff;border:1px solid var(--line);border-radius:var(--radius);padding:28px 32px;box-shadow:0 4px 20px rgba(15,23,42,.05);position:relative;overflow:hidden}
.block-inner::before{content:'';position:absolute;left:0;top:0;bottom:0;width:4px;background:linear-gradient(180deg,var(--brand),var(--brand2))}
.block-text p,.rich p{color:#334155;font-size:16px;line-height:1.95;margin:0;white-space:normal}
.block-text p:empty,.rich p:empty{display:none}
.image-block{margin:32px auto;max-width:960px;text-align:center;padding:0 24px}
.media-frame{display:inline-block;max-width:100%;padding:8px;background:#fff;border:1px solid var(--line);border-radius:calc(var(--radius) + 6px);box-shadow:0 12px 40px rgba(15,23,42,.1)}
.image-block img,.block-video video{display:block;max-width:100%;border-radius:var(--radius);height:auto}
.image-block figcaption,.block-video-caption{color:var(--muted);font-size:13px;margin-top:14px;font-style:italic}
.block-video{margin:32px auto;text-align:center;max-width:960px;padding:0 24px}
.section{padding:56px 24px;max-width:1120px;margin:0 auto}
.section-head{text-align:center;margin-bottom:32px}
.eyebrow{display:block;font-size:12px;letter-spacing:3px;color:var(--brand);font-weight:800;margin-bottom:10px;text-transform:uppercase}
.section-head h2{font-size:32px;margin:0;color:var(--ink)}
.empty-card{max-width:680px;margin:48px auto;padding:48px 32px;background:#fff;border:1px dashed var(--line);border-radius:var(--radius);text-align:center}
.empty-icon{font-size:36px;color:var(--brand);margin-bottom:12px}
.empty-card h2{margin:0 0 8px;font-size:22px}
.empty-card p{margin:0;color:var(--muted);font-size:14px}
.cta{text-align:center;padding:48px 24px}
.hero{position:relative;overflow:hidden;padding:100px 24px;text-align:center;color:#fff;background:linear-gradient(135deg,var(--brand),var(--brand2));min-height:420px;display:flex;align-items:center;justify-content:center}
.hero-bg{position:absolute;inset:0;width:100%;height:100%;object-fit:cover}
.hero-inner{position:relative;z-index:1;max-width:760px}
.hero h1{font-size:46px;margin:0 0 18px;letter-spacing:1px}
.hero p{font-size:18px;opacity:.92;margin:0 0 28px}
.site-footer{background:var(--ink);color:#cbd5e1;padding:40px 24px 24px;margin-top:auto;flex-shrink:0}
.site-footer--simple{padding:24px}
.footer-grid{max-width:1120px;margin:0 auto;display:grid;grid-template-columns:2fr 1fr 1.2fr;gap:48px}
.footer-logo{font-size:22px;font-weight:800;color:#fff;margin-bottom:14px}
.footer-grid p{font-size:13px;line-height:1.9;color:#94a3b8}
.footer-grid h4{color:#fff;font-size:14px;margin:0 0 14px}
.footer-grid ul{list-style:none;padding:0;margin:0;font-size:13px;line-height:2.2}
.footer-grid a:hover{color:#a5b4fc}
.footer-bottom{max-width:1120px;margin:0 auto;padding-top:18px;border-top:1px solid rgba(255,255,255,.1);display:flex;justify-content:space-between;font-size:12px;color:#64748b}
.site-footer--simple .footer-bottom{border-top:0;padding-top:0}
.news-section{background:#eef2ff;max-width:none}
.news-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(250px,1fr));gap:24px;max-width:1120px;margin:0 auto}
.news-card{background:#fff;border-radius:var(--radius);overflow:hidden;box-shadow:0 2px 12px rgba(15,23,42,.06)}
.news-cover{height:150px;background:linear-gradient(135deg,#c7d2fe,#a5b4fc)}
.news-cover img{width:100%;height:100%;object-fit:cover}
.news-cover-placeholder{height:100%;background:linear-gradient(135deg,#c7d2fe,#a5b4fc)}
.news-card h3{font-size:16px;margin:12px 16px 8px;line-height:1.5}
.news-card p{font-size:13px;color:var(--muted);margin:0 16px 16px;display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
.news-meta{display:flex;gap:12px;padding:12px 16px 0;font-size:12px;color:#94a3b8}
.news-filters{display:flex;gap:10px;flex-wrap:wrap;justify-content:center;margin:20px 0 30px}
.news-filter{padding:8px 16px;border:1px solid var(--line);border-radius:999px;color:#475569;font-size:13px;background:#fff}
.news-filter.active{background:var(--brand);color:#fff;border-color:var(--brand)}
.page-link{padding:6px 12px;border:1px solid var(--line);border-radius:8px;color:#475569;background:#fff}
.page-link.active{background:var(--ink);color:#fff}
.pagination{text-align:center;margin:32px 0;display:flex;gap:8px;justify-content:center;flex-wrap:wrap}
.news-detail{max-width:860px;margin:0 auto;padding:20px}
.news-detail .news-meta{color:#94a3b8;font-size:13px;margin:10px 0 28px}
.news-figure{margin:24px 0}
.news-figure img,.news-video{max-width:100%;border-radius:10px}
.news-adjacent{display:flex;justify-content:space-between;gap:16px;margin-top:36px;padding-top:20px;border-top:1px solid var(--line)}
.news-related{margin-top:40px}
.news-nav{display:flex;justify-content:space-between;gap:16px;margin-top:24px}
@media(max-width:800px){.header-inner{gap:16px;height:auto;flex-wrap:wrap;padding:14px 20px}.nav{gap:10px;flex-wrap:wrap}.page-hero{padding:36px 20px 8px}.page-hero h1{font-size:30px}.footer-grid{grid-template-columns:1fr;gap:28px}.hero h1{font-size:32px}}
";

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn escape_prevents_html_injection() {
        assert_eq!(escape("<script>"), "&lt;script&gt;");
        assert_eq!(escape("a&b\"c"), "a&amp;b&quot;c");
    }

    #[test]
    fn safe_url_rejects_javascript_scheme() {
        assert_eq!(safe_url("javascript:alert(1)"), "");
        assert_eq!(safe_url("/media/abc"), "/media/abc");
    }

    #[test]
    fn render_basic_blocks() {
        let text = json!({"blockType": "text", "content": "第一段\n第二段"});
        let html = render_block_for(&text);
        assert!(html.contains("第一段"));
        assert!(html.contains("<br>"));

        let image = json!({"blockType": "image", "url": "https://example.com/a.png", "alt": "示例", "caption": "图注"});
        let html = render_block_for(&image);
        assert!(html.contains("https://example.com/a.png"));
        assert!(html.contains("图注"));
    }

    #[test]
    fn rich_text_extracts_lexical_json() {
        let value = json!({
            "root": {"children": [
                {"children": [{"text": "第一段"}]},
                {"children": [{"text": "第二段"}]}
            ]}
        });
        assert_eq!(rich_text(Some(&value)), "第一段\n第二段");
    }

    #[test]
    fn rich_text_parses_lexical_json_string() {
        let value = json!(r#"{"root":{"children":[{"children":[{"text":"中文段落"}]}]}}"#);
        assert_eq!(rich_text(Some(&value)), "中文段落");
    }

    #[test]
    fn markdown_renders_blocks_and_inline() {
        let html = markdown_html(
            "# 标题\n**粗体**和*斜体*\n- 列表项\n[链接](https://example.com)",
        );
        assert!(html.contains("<h3>标题</h3>"));
        assert!(html.contains("<strong>粗体</strong>"));
        assert!(html.contains("<em>斜体</em>"));
        assert!(html.contains("<li>列表项</li>"));
        assert!(html.contains("<a href=\"https://example.com\">链接</a>"));
    }

    #[test]
    fn markdown_escapes_html_and_rejects_javascript_url() {
        let html = markdown_html("<script>alert(1)</script>\n[x](javascript:alert(1))");
        assert!(html.contains("&lt;script&gt;"));
        assert!(!html.contains("javascript:"));
        assert!(html.contains('x'));
    }
}
