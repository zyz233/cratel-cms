use axum::{
    body::Body,
    extract::Path,
    http::{StatusCode, Uri, header},
    response::Response,
};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "admin/dist"]
struct Assets;

fn content_type(path: &str) -> &'static str {
    if path.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if path.ends_with(".js") {
        "text/javascript; charset=utf-8"
    } else if path.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if path.ends_with(".svg") {
        "image/svg+xml"
    } else if path.ends_with(".png") {
        "image/png"
    } else if path.ends_with(".ico") {
        "image/x-icon"
    } else if path.ends_with(".webp") {
        "image/webp"
    } else if path.ends_with(".jpg") || path.ends_with(".jpeg") {
        "image/jpeg"
    } else if path.ends_with(".gif") {
        "image/gif"
    } else if path.ends_with(".mp4") {
        "video/mp4"
    } else {
        "application/octet-stream"
    }
}

/// 从项目 static/ 目录提供官网装饰图（原站 public/ 的副本）。
pub async fn serve_asset(Path(path): Path<String>) -> Response {
    if path.contains("..") || path.starts_with('/') || path.contains('\0') {
        return response(
            StatusCode::NOT_FOUND,
            "text/plain; charset=utf-8",
            b"not found".to_vec(),
        );
    }
    let embedded_key = format!("assets/{path}");
    if let Some(asset) = Assets::get(&embedded_key) {
        return response(StatusCode::OK, content_type(&path), asset.data.into_owned());
    }
    let full = std::path::Path::new("static").join(&path);
    match tokio::fs::read(&full).await {
        Ok(bytes) => response(StatusCode::OK, content_type(&path), bytes),
        Err(_) => response(
            StatusCode::NOT_FOUND,
            "text/plain; charset=utf-8",
            b"not found".to_vec(),
        ),
    }
}

fn response(status: StatusCode, content_type: &'static str, body: Vec<u8>) -> Response {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .body(Body::from(body))
        .expect("构造静态资源响应失败")
}

/// 未匹配到 API 路由时，返回嵌入的 SPA；API 路径仍返回 JSON 404。
pub async fn serve_spa(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") {
        return response(
            StatusCode::NOT_FOUND,
            "application/json; charset=utf-8",
            r#"{"error":"NOT_FOUND","message":"api not found"}"#.as_bytes().to_vec(),
        );
    }

    if !path.is_empty()
        && let Some(asset) = Assets::get(path)
    {
        return response(StatusCode::OK, content_type(path), asset.data.into_owned());
    }

    match Assets::get("index.html") {
        Some(index) => response(StatusCode::OK, content_type("index.html"), index.data.into_owned()),
        None => response(
            StatusCode::NOT_FOUND,
            "text/plain; charset=utf-8",
            "Admin UI not built; run npm run build in admin/".as_bytes().to_vec(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_mapping_covers_spa_assets() {
        assert!(content_type("index.html").starts_with("text/html"));
        assert!(content_type("assets/app.js").starts_with("text/javascript"));
        assert!(content_type("assets/app.css").starts_with("text/css"));
        assert_eq!(content_type("unknown.bin"), "application/octet-stream");
    }
}
