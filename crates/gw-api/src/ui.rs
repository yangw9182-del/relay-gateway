//! 内嵌控制台前端静态资源（构建时把 `desktop/dist` 打进二进制，双击 exe 直接可用，不需要额外目录）。

use axum::extract::Path;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../desktop/dist/"]
struct Assets;

/// `GET /` → 控制台首页。
pub async fn index() -> Response {
    serve("index.html")
}

/// `GET /ui/<path>` → 静态资源。
pub async fn asset(Path(path): Path<String>) -> Response {
    serve(&path)
}

/// `GET /assets/<path>` → Vite 产物目录（`dist/assets/*`）。
pub async fn asset_root(Path(path): Path<String>) -> Response {
    serve(&format!("assets/{}", path.trim_start_matches('/')))
}

fn serve(path: &str) -> Response {
    let path = path.trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match Assets::get(path) {
        Some(f) => {
            // 显式声明 charset：Windows 上 Chrome 对 text/* 缺省按系统默认页（GBK）解码，会把中文资源弄乱。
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
        // 单页应用：未知路径（无扩展名）回落到首页，支持前端路由刷新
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
