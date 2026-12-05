use axum::{
    extract::Request,
    http::{HeaderMap, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
};

fn env_port(name: &str, default: u16) -> u16 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn request_port(headers: &HeaderMap) -> Option<u16> {
    headers
        .get("x-forwarded-port")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .or_else(|| {
            headers
                .get(header::HOST)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.rsplit(':').next())
                .and_then(|value| value.parse().ok())
        })
}

/// 前后台入口隔离：设置 `CMS_DUAL_PORT=1` 后，站点端口（CMS_PORT）不再提供 Admin，
/// 后台端口（CMS_ADMIN_PORT）不再提供官网页面。API 与媒体文件两个端口都保留，
/// 以便官网留言表单与图片正常调用。
pub async fn guard(headers: HeaderMap, request: Request, next: Next) -> Response {
    if std::env::var("CMS_DUAL_PORT").is_err() {
        return next.run(request).await;
    }
    let Some(port) = request_port(&headers) else {
        return next.run(request).await;
    };
    let site_port = env_port("CMS_PORT", 6502);
    let admin_port = env_port("CMS_ADMIN_PORT", 9501);
    let path = request.uri().path().to_string();

    let is_admin_ui = path == "/" || path.starts_with("/admin");
    let is_public_page = path.starts_with("/site/")
        || path == "/news"
        || path.starts_with("/news/")
        || path == "/sitemap.xml"
        || path == "/robots.txt"
        || matches!(
            path.as_str(),
            "/about" | "/contact" | "/solutions" | "/recruitment" | "/message"
        )
        || path.starts_with("/solutions/");

    if port == site_port && is_admin_ui {
        return Redirect::temporary("/site/home").into_response();
    }
    if port == admin_port && is_public_page {
        return StatusCode::NOT_FOUND.into_response();
    }
    next.run(request).await
}
