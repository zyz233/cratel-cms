//! 传统配置文件加载：cms.toml（运行参数）+ content.toml（内容模型）。
//!
//! 设计原则：
//! - 环境变量优先级高于文件，便于容器/密钥注入而不改文件。
//! - 密钥类（CMS_JWT_SECRET / CMS_ADMIN_PASSWORD）不进配置文件。
//! - 内容模型的数据结构本就支持 Deserialize，hooks / 渲染函数是 skip，
//!   因此 TOML 能完整表达字段、权限、上传、区块定义；函数仍留在 Rust builder。
//! - 内容模型由 content.toml 单一来源定义，框架核心不含业务数据。

use std::path::Path;

use serde::Deserialize;

use crate::config::Config;

#[cfg(test)]
mod tests;

/// cms.toml 对应的运行配置。所有字段都有默认值，文件可缺失。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub upload: UploadFileConfig,
    pub auth: AuthFileConfig,
    pub security: SecurityConfig,
    pub limits: LimitsConfig,
    pub site: SiteConfig,
}

/// 官网路由配置。短路由由 `pages.slug` 自动映射，无需改 Rust。
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SiteConfig {
    /// 启用为短路由的页面 slug（如 about/contact）。空数组表示不启用短路由。
    pub short_routes: Vec<String>,
    /// 是否为 short_routes 注册 /{slug}/{child} 二级路由。
    pub nested_short_routes: Vec<String>,
}

impl Default for SiteConfig {
    fn default() -> Self {
        Self {
            // 默认值保持兼容原有内置路由；用户可在 cms.toml 覆盖。
            short_routes: vec![
                "about".to_string(),
                "contact".to_string(),
                "solutions".to_string(),
                "recruitment".to_string(),
                "message".to_string(),
            ],
            nested_short_routes: vec!["solutions".to_string()],
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    pub port: u16,
    pub admin_port: u16,
    pub dual_port: bool,
    pub site_url: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            port: 6502,
            admin_port: 9501,
            dual_port: false,
            site_url: "http://localhost:6502".to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct DatabaseConfig {
    pub path: String,
    /// 只读连接数，0 表示单连接。
    pub read_conns: usize,
    pub pragma_tuning: bool,
    /// busy_timeout 毫秒数。
    pub busy_timeout_ms: u64,
    /// SQLite 页缓存，负数为 KiB。
    pub cache_size_kib: i64,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            path: "cms.db".to_string(),
            read_conns: 0,
            pragma_tuning: true,
            busy_timeout_ms: 5000,
            cache_size_kib: -64000,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct UploadFileConfig {
    pub dir: String,
    pub max_size: usize,
    pub mime_types: Vec<String>,
}

impl Default for UploadFileConfig {
    fn default() -> Self {
        Self {
            dir: "./uploads".to_string(),
            max_size: 100 * 1024 * 1024,
            mime_types: vec!["image/".to_string(), "video/".to_string()],
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct AuthFileConfig {
    pub token_ttl: u64,
    pub admin_email: String,
}

impl Default for AuthFileConfig {
    fn default() -> Self {
        Self {
            token_ttl: 86400,
            admin_email: "admin".to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SecurityConfig {
    pub login_max_failures: u32,
    pub login_lock_seconds: u64,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            login_max_failures: 5,
            login_lock_seconds: 900,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct LimitsConfig {
    pub max_versions_per_doc: usize,
    pub page_size_default: usize,
    pub page_size_max: usize,
    pub news_per_page: usize,
    pub thumbnail_width: u32,
    pub medium_width: u32,
    pub media_cache_max_age: u64,
}

impl Default for LimitsConfig {
    fn default() -> Self {
        Self {
            max_versions_per_doc: 50,
            page_size_default: 10,
            page_size_max: 100,
            news_per_page: 9,
            thumbnail_width: 320,
            medium_width: 800,
            media_cache_max_age: 31536000,
        }
    }
}

/// 读取 cms.toml；文件不存在时返回全默认值。
pub fn load_app_config(path: &Path) -> Result<AppConfig, String> {
    if !path.exists() {
        return Ok(AppConfig::default());
    }
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("读取 {} 失败: {error}", path.display()))?;
    toml::from_str(&text).map_err(|error| format!("解析 {} 失败: {error}", path.display()))
}

/// 读取 content.toml；文件不存在时返回空 Config（框架核心不含任何业务配置）。
pub fn load_content_config(path: &Path) -> Result<Config, String> {
    if !path.exists() {
        return Ok(Config::new());
    }
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("读取 {} 失败: {error}", path.display()))?;
    toml::from_str(&text).map_err(|error| format!("解析 {} 失败: {error}", path.display()))
}

/// 环境变量覆盖。只覆盖敏感项与部署相关项，配置文件负责其余参数。
pub fn apply_env_overrides(config: &mut AppConfig) {
    if let Ok(value) = std::env::var("CMS_PORT")
        && let Ok(port) = value.parse()
    {
        config.server.port = port;
    }
    if let Ok(value) = std::env::var("CMS_ADMIN_PORT")
        && let Ok(port) = value.parse()
    {
        config.server.admin_port = port;
    }
    if std::env::var("CMS_DUAL_PORT").is_ok() {
        config.server.dual_port = true;
    }
    if let Ok(value) = std::env::var("CMS_SITE_URL") {
        config.server.site_url = value;
    }
    if let Ok(value) = std::env::var("CMS_DB") {
        config.database.path = value;
    }
    if let Ok(value) = std::env::var("CMS_DB_READ_CONNS")
        && let Ok(count) = value.parse()
    {
        config.database.read_conns = count;
    }
    if let Ok(value) = std::env::var("CMS_DB_PRAGMA_TUNING") {
        config.database.pragma_tuning = value != "0" && value != "false";
    }
    if let Ok(value) = std::env::var("CMS_UPLOAD_DIR") {
        config.upload.dir = value;
    }
    if let Ok(value) = std::env::var("CMS_ADMIN_EMAIL") {
        config.auth.admin_email = value;
    }
    if let Ok(value) = std::env::var("CMS_JWT_TTL")
        && let Ok(ttl) = value.parse()
    {
        config.auth.token_ttl = ttl;
    }
}

/// 把运行配置里的数据库参数转成 DbConfig。
pub fn to_db_config(config: &AppConfig) -> crate::repository::DbConfig {
    crate::repository::DbConfig {
        read_conns: config.database.read_conns,
        pragma_tuning: config.database.pragma_tuning,
        busy_timeout_ms: config.database.busy_timeout_ms,
        cache_size_kib: config.database.cache_size_kib,
    }
}
