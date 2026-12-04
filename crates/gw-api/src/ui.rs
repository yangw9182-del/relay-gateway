//! 内嵌控制台：静态资源编进二进制，双击 exe 就有界面，不需要额外目录。

use axum::extract::Path;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "web/"]
struct Assets;

/// `GET /` — 控制台首页。
pub async fn index() -> Response {
    serve("index.html")
}

/// `GET /ui/<path>` — 静态资源。
pub async fn asset(Path(path): Path<String>) -> Response {
    serve(&path)
}

fn serve(path: &str) -> Response {
    let path = path.trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match Assets::get(path) {
        Some(f) => {
            // 必须显式带 charset：中文 Windows 上 Chrome 对无 charset 的 text/*
            // 会按系统默认页（GBK）解码，静态文案会整片乱码。
            let ct = content_type(path);
            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, ct),
                    (header::CACHE_CONTROL, "no-cache".to_string()),
                ],
                f.data,
            )
                .into_response()
        }
        // 单页应用：未知路径回落首页，避免刷新分组路由时 404
        None if !path.contains('.') => match Assets::get("index.html") {
            Some(f) => (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "text/html; charset=utf-8".to_string())],
                f.data,
            )
                .into_response(),
            None => (StatusCode::NOT_FOUND, "控制台资源缺失").into_response(),
        },
        None => (StatusCode::NOT_FOUND, format!("资源 {path} 不存在")).into_response(),
    }
}

/// 已知文本类资源一律补 `charset=utf-8`，其余交给 mime_guess。
fn content_type(path: &str) -> String {
    let base = mime_guess::from_path(path)
        .first_or_octet_stream()
        .essence_str()
        .to_string();
    let textual = base.starts_with("text/")
        || base.ends_with("javascript")
        || base.ends_with("json")
        || base.ends_with("svg")
        || base.ends_with("xml");
    if textual {
        format!("{base}; charset=utf-8")
    } else {
        base
    }
}
