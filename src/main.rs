use std::sync::Arc;

use axum::{Extension, Json, Router, routing::get, routing::post};
use cratel::api::{self, AppState};
use cratel::app_config;
use cratel::auth::{AuthConfig, hash_password};
use cratel::config::Config;
use cratel::migration::MigrationManager;
use cratel::repository::Repository;
use serde_json::json;

async fn seed_admin(repo: &Repository, config: &Config, email: &str) {
    // 没有 auth 集合时登录必然 500，提前给可操作的错误而不是静默种数据。
    if !config.collections.iter().any(|c| c.slug == "users" && c.auth) {
        eprintln!(
            "[配置错误] content.toml 缺少 auth=true 的 users 集合，无法登录。\n\
             请从 content.toml.example 复制 users 集合定义（含 email/password_hash/roles 字段）。"
        );
        return;
    }
    let password = match std::env::var("CMS_ADMIN_PASSWORD") {
        Ok(password) if !password.is_empty() => password,
        _ => {
            let generated = ulid::Ulid::generate().to_string();
            eprintln!("未设置 CMS_ADMIN_PASSWORD，已生成随机初始密码（仅显示一次）：{generated}");
            generated
        }
    };

    match repo.find_by_field("users", "email", email).await {
        Ok(users) if !users.is_empty() => return,
        Err(e) => {
            eprintln!("检查管理员账号失败: {e}");
            return;
        }
        _ => {}
    }

    let hash = match hash_password(&password) {
        Ok(hash) => hash,
        Err(e) => {
            eprintln!("哈希管理员密码失败: {e}");
            return;
        }
    };
    match repo
        .create(
            "users",
            json!({"email": email, "password_hash": hash, "roles": ["admin"]}),
        )
        .await
    {
        Ok(_) => {
            if std::env::var("CMS_ADMIN_PASSWORD").is_err() {
                println!("已创建管理员: {email}（初始密码见上方一次性输出，请立即修改）");
            } else {
                println!("已创建管理员: {email}");
            }
        }
        Err(e) => eprintln!("创建管理员失败: {e}"),
    }
}

async fn run_migrate(args: &[String]) {
    let command = args.get(2).map(String::as_str).unwrap_or("status");
    let mut app_config = match app_config::load_app_config(std::path::Path::new("cms.toml")) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("加载 cms.toml 失败: {error}");
            std::process::exit(1);
        }
    };
    app_config::apply_env_overrides(&mut app_config);
    let db_path = app_config.database.path.clone();
    let db = match libsql::Builder::new_local(&db_path).build().await {
        Ok(db) => db,
        Err(error) => {
            eprintln!("打开数据库失败: {error}");
            std::process::exit(1);
        }
    };
    let conn = match db.connect() {
        Ok(conn) => conn,
        Err(error) => {
            eprintln!("连接数据库失败: {error}");
            std::process::exit(1);
        }
    };
    let manager = MigrationManager::new(&conn);
    let result: Result<serde_json::Value, String> = match command {
        "status" => manager.status().await.map(|status| json!(status)),
        "up" => manager
            .up()
            .await
            .map(|applied| json!({"applied": applied})),
        "rollback" => manager
            .rollback()
            .await
            .map(|version| json!({"rolled_back": version})),
        _ => {
            eprintln!("用法: cratel migrate {{status|up|rollback}}");
            std::process::exit(1);
        }
    };
    match result {
        Ok(value) => println!("{}", serde_json::to_string_pretty(&value).unwrap_or_default()),
        Err(error) => {
            eprintln!("迁移失败: {error}");
            std::process::exit(1);
        }
    }
}

fn print_help() {
    println!(
        "cratel — 单二进制 CMS 框架\n\n\
         用法:\n\
           cratel serve                 启动服务（默认，无参数时同此）\n\
           cratel config check          校验 cms.toml / content.toml / 模板\n\
           cratel migrate status|up|rollback   数据库迁移\n\
           cratel --help                显示本帮助\n\
           cratel --version             显示版本\n\n\
         配置文件（均可缺失，缺失时用默认值）:\n\
           cms.toml      运行参数（端口/DB/上传/限流）\n\
           content.toml  内容模型（collections/globals/blocks）\n\
         密钥请通过环境变量注入: CMS_JWT_SECRET, CMS_ADMIN_PASSWORD"
    );
}

fn run_config_check() {
    let mut problems: Vec<String> = Vec::new();
    let app = match app_config::load_app_config(std::path::Path::new("cms.toml")) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("[错误] cms.toml: {error}");
            std::process::exit(1);
        }
    };
    let content_path = std::env::var("CMS_CONTENT")
        .unwrap_or_else(|_| "content.toml".to_string());
    let config = match app_config::load_content_config(std::path::Path::new(&content_path)) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("[错误] {content_path}: {error}");
            std::process::exit(1);
        }
    };

    for error in cratel::schema::validate(&config) {
        problems.push(format!("[schema] {error:?}"));
    }
    if !config.collections.iter().any(|c| c.slug == "users" && c.auth) {
        problems.push("[auth] 缺少 auth=true 的 users 集合，无法登录（从 content.toml.example 复制）".to_string());
    }

    let mut block_fields = std::collections::HashMap::new();
    for block in &config.blocks {
        block_fields.insert(
            block.slug.clone(),
            block.fields.iter().map(|f| f.name.clone()).collect(),
        );
    }
    if let Ok(engine) = cratel::render::TemplateEngine::new(Some(std::path::PathBuf::from("templates"))) {
        for error in engine.validate_templates(&block_fields) {
            problems.push(format!("[模板] {error}"));
        }
    }

    let result = json!({
        "ok": problems.is_empty(),
        "cms_config": {
            "port": app.server.port,
            "database": app.database.path,
            "read_conns": app.database.read_conns,
            "upload_dir": app.upload.dir,
        },
        "content": {
            "path": content_path,
            "collections": config.collections.len(),
            "globals": config.globals.len(),
            "blocks": config.blocks.len(),
        },
        "problems": problems,
    });
    println!("{}", serde_json::to_string_pretty(&result).unwrap());
    if !problems.is_empty() {
        std::process::exit(1);
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--help") | Some("-h") | Some("help") => {
            print_help();
            return;
        }
        Some("--version") | Some("-V") => {
            println!("cratel {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("migrate") => {
            run_migrate(&args).await;
            return;
        }
        Some("config") if args.get(2).map(String::as_str) == Some("check") => {
            run_config_check();
            return;
        }
        Some("serve") | None => {}
        Some(other) => {
            eprintln!("[错误] 未知命令 '{other}'。运行 `cratel --help` 查看用法。");
            std::process::exit(1);
        }
    }

    let mut app_config = match app_config::load_app_config(std::path::Path::new("cms.toml")) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("加载 cms.toml 失败: {error}");
            std::process::exit(1);
        }
    };
    app_config::apply_env_overrides(&mut app_config);

    let db_config = app_config::to_db_config(&app_config);
    let repo = Repository::open_with_config(&app_config.database.path, &db_config)
        .await
        .expect("failed to open database");

    // 内容模型：只读 content.toml（框架核心零业务配置）。
    let content_path = std::env::var("CMS_CONTENT")
        .unwrap_or_else(|_| "content.toml".to_string());
    let mut config = app_config::load_content_config(std::path::Path::new(&content_path))
        .unwrap_or_else(|error| {
            eprintln!("加载 {content_path} 失败: {error}");
            std::process::exit(1);
        });
    config.apply_plugins();
    // cms.toml [upload].dir / CMS_UPLOAD_DIR 非默认时全局覆盖上传目录。
    if app_config.upload.dir != "./uploads" {
        config.override_upload_dir(&app_config.upload.dir);
    }

    let errors = cratel::schema::validate(&config);
    if !errors.is_empty() {
        eprintln!("配置校验失败: {:?}", errors);
        std::process::exit(1);
    }

    seed_admin(&repo, &config, &app_config.auth.admin_email).await;

    // JWT 密钥必须来自 env；TTL 未设 env 时取 cms.toml。
    // 以下 set_var 全部发生在启动阶段、任何 tokio::spawn 之前，无并发读写风险。
    if std::env::var("CMS_JWT_TTL").is_err() {
        unsafe { std::env::set_var("CMS_JWT_TTL", app_config.auth.token_ttl.to_string()) };
    }
    let auth = match AuthConfig::from_env() {
        Ok(config) => config,
        Err(error) => {
            if cfg!(debug_assertions) {
                eprintln!("警告：{error}，开发模式下使用临时 JWT 密钥");
                AuthConfig::development()
            } else {
                eprintln!("启动失败：{error}");
                std::process::exit(1);
            }
        }
    };

    let repo = Arc::new(repo);
    let config = Arc::new(config);
    let state = AppState {
        repo: repo.clone(),
        config: config.clone(),
        auth: Arc::new(auth),
        login_attempts: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        write_lock: Arc::new(tokio::sync::Mutex::new(())),
        login_max_failures: app_config.security.login_max_failures,
        login_lock_seconds: app_config.security.login_lock_seconds,
    };
    // A′ 模板引擎：项目 templates/ 目录存在则加载（用户模板覆盖内置）；
    // 不存在时用内置模板 + Rust 兜底。
    let template_dir = std::path::PathBuf::from("templates");
    let site_state = cratel::site::SiteState::with_engine(
        repo,
        (*config).clone(),
        if template_dir.exists() { Some(template_dir) } else { None },
    )
    .expect("初始化模板引擎失败");

    let mut app = Router::new()
        .route("/healthz", get(|| async { axum::Json(json!({"status": "ok"})) }))
        .route("/api/_schema", get(schema))
        .route(
            "/api/globals/{slug}",
            get(api::get_global).patch(api::update_global),
        )
        .route("/api/auth/login", post(api::login))
        .route("/api/auth/me", get(api::me))
        .route("/api/auth/change-password", post(api::change_password))
        .route("/api/auth/logout", post(api::logout))
        .route("/api/{collection}", get(api::list).post(api::create))
        .route("/api/{collection}/upload", post(api::upload))
        .route(
            "/api/{collection}/{id}",
            get(api::get_one).patch(api::update).delete(api::delete),
        )
        .route(
            "/api/{collection}/{id}/versions",
            get(api::list_versions),
        )
        .route(
            "/api/{collection}/{id}/versions/{version_id}",
            get(api::get_version),
        )
        .route(
            "/api/{collection}/{id}/versions/{version_id}/publish",
            post(api::publish_version),
        )
        .route("/assets/{path}", get(cratel::static_files::serve_asset))
        .route("/media/{doc_id}", get(api::media_file))
        .route("/site/{slug}", get(cratel::site::page))
        .route("/news", get(cratel::site::news_list))
        .route("/news/{slug}", get(cratel::site::news_detail))
        .route("/sitemap.xml", get(cratel::site::sitemap))
        .route("/robots.txt", get(cratel::site::robots));

    // 短路由配置化：/{slug} 与 /{slug}/{child} 均从 cms.toml [site] 读取。
    for slug in &app_config.site.short_routes {
        if slug.is_empty() || slug.contains('/') {
            eprintln!("[警告] 忽略非法短路由 slug: {slug}");
            continue;
        }
        let path = format!("/{slug}");
        app = app.route(path.as_str(), get(cratel::site::short_page));
    }
    for slug in &app_config.site.nested_short_routes {
        if slug.is_empty() || slug.contains('/') {
            continue;
        }
        let path = format!("/{slug}/{{slug}}");
        app = app.route(path.as_str(), get(cratel::site::page));
    }

    if config.has_plugin("search") {
        app = app.route("/api/_search", get(cratel::plugins::search::handler));
    }

    let app = app
        .fallback(cratel::static_files::serve_spa)
        .layer(Extension(state))
        .layer(Extension(site_state))
        .layer(axum::middleware::from_fn(cratel::isolation::guard));

    // 部分模块（isolation / site）仍从 env 读取，把文件内容同步回去保持一致。
    let port = app_config.server.port;
    unsafe {
        std::env::set_var("CMS_PORT", port.to_string());
        std::env::set_var("CMS_ADMIN_PORT", app_config.server.admin_port.to_string());
        if app_config.server.dual_port {
            std::env::set_var("CMS_DUAL_PORT", "1");
        }
        if std::env::var("CMS_SITE_URL").is_err() {
            std::env::set_var("CMS_SITE_URL", &app_config.server.site_url);
        }
    }

    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}"))
        .await
        .unwrap_or_else(|error| panic!("failed to bind {port}: {error}"));

    // 启动摘要：让 AI 一眼确认"框架实际用了什么值"，而非猜配置是否生效。
    println!("cratel {} running at http://localhost:{port}", env!("CARGO_PKG_VERSION"));
    println!(
        "  配置: cms.toml={} content={}",
        if std::path::Path::new("cms.toml").exists() { "已加载" } else { "缺失(默认)" },
        std::env::var("CMS_CONTENT").unwrap_or_else(|_| "content.toml".to_string()),
    );
    println!(
        "  数据库: {}  读连接: {}  PRAGMA调优: {}",
        app_config.database.path,
        app_config.database.read_conns,
        if app_config.database.pragma_tuning { "开" } else { "关" }
    );
    println!(
        "  内容模型: {} 集合 / {} 全局 / {} 区块  上传目录: {}",
        config.collections.len(), config.globals.len(), config.blocks.len(),
        app_config.upload.dir
    );
    if app_config.server.dual_port {
        let admin_port = app_config.server.admin_port;
        let admin_listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{admin_port}"))
            .await
            .unwrap_or_else(|error| panic!("failed to bind admin {admin_port}: {error}"));
        println!("后台入口 http://localhost:{admin_port}（官网端口不再提供 Admin）");
        let admin_app = app.clone();
        tokio::spawn(async move {
            if let Err(error) = axum::serve(admin_listener, admin_app).await {
                eprintln!("后台服务失败：{error}");
            }
        });
    }
    if cfg!(debug_assertions) || cfg!(feature = "admin_dev") {
        println!("静态资源：开发模式（读取 admin/dist）");
    } else {
        println!("静态资源：嵌入模式（编译期写入二进制）");
    }
    axum::serve(listener, app).await.expect("server failed");
}

async fn schema(Extension(state): Extension<cratel::api::AppState>) -> Json<serde_json::Value> {
    Json(json!({
        "collections": state.config.collections,
        "globals": state.config.globals,
        "blocks": state.config.blocks,
        "plugins": state.config.plugins.iter().map(|plugin| json!({
            "slug": plugin.slug,
            "label": plugin.label,
        })).collect::<Vec<_>>(),
    }))
}
