//! 内嵌控制台前端静态资源（构建时把 `desktop/dist` 打进二进制，双击 exe 直接可用，不需要额外目录）。
//!
//! v0.2.540：`is_textual_mime` 判定改为 ASCII 大小写不敏感；`assets/` 下的未知路径不再被当成
//! 无扩展名页面路由回落 `index.html`，而是按资源缺失返回 404（`should_fallback_to_index`）。
//!
//! v0.2.589：`serve` 的路由归一化（剥前导 `/`，空串回落 `index.html`）抽成纯函数
//! `v589_resolve_ui_route`，常规输入逐字节不变。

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
    let path = v589_resolve_ui_route(path);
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
        None if should_fallback_to_index(path) => match Assets::get("index.html") {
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
    if is_textual_mime(&base) {
        format!("{base}; charset=utf-8")
    } else {
        base
    }
}

/// v0.2.573：剥掉单个前导 UTF-8 BOM（`\u{feff}`）；无 BOM 的常规输入逐字节原样返回。
fn strip_ui_bom(s: &str) -> &str {
    s.strip_prefix('\u{feff}').unwrap_or(s)
}

/// v0.2.589：`serve` 的路由归一化 —— 剥掉所有前导 `/`，结果为空时回落 `"index.html"`。
/// 与旧内联 `trim_start_matches('/')` + `is_empty()` 判断逐字节一致；只剥前导斜杠，
/// 中间/尾随斜杠、空白与其余字节均原样保留。
fn v589_resolve_ui_route(path: &str) -> &str {
    let p = path.trim_start_matches('/');
    if p.is_empty() {
        "index.html"
    } else {
        p
    }
}

/// 该 MIME essence 是否属于需要显式声明 UTF-8 的文本类资源。
///
/// v0.2.540：比较前统一转 ASCII 小写，避免任何来源的大小写差异漏判。
fn is_textual_mime(base: &str) -> bool {
    // v0.2.561：先去掉首尾空白再转 ASCII 小写，避免来源带换行/空格的 MIME 漏判文本类。
    // v0.2.573：trim 后仅剥一层前导 BOM 再 trim 一次；常规输入逐字节不变。
    let lower = strip_ui_bom(base.trim()).trim().to_ascii_lowercase();
    lower.starts_with("text/")
        || lower.ends_with("javascript")
        || lower.ends_with("json")
        || lower.ends_with("svg")
        || lower.ends_with("xml")
}

/// 资源缺失时是否走单页应用的 `index.html` 回落。
///
/// v0.2.540：`assets/` 目录下的缺失资源必须 404，不能回落成首页 HTML。
/// v0.2.553：前缀判定改为 ASCII 大小写不敏感并容忍多余前导 `/`（如 `Assets/chunk`
/// 或 `/assets/chunk`），避免大小写/斜杠差异把缺失资源回落成首页 HTML。
fn should_fallback_to_index(path: &str) -> bool {
    // v0.2.564：先去掉首尾空白（以及多余前导 `/`）再判扩展名与 `assets/` 前缀，
    // 避免带空白包裹的 `" assets/chunk "` 或 `" settings.html "` 被误判；常规路径逐字节不变。
    // v0.2.573：trim 后仅剥一层前导 BOM 再 trim，带 BOM 的 `assets/` 路径同样不回落首页。
    let p = strip_ui_bom(path.trim()).trim().trim_start_matches('/');
    let lower = p.to_ascii_lowercase();
    v654_ui_missing_is_page_route(p, &lower)
}

/// v0.2.654：缺失资源是否按单页应用页面路由回落首页的路径判定。
///
/// 与原内联 `!p.contains('.') && !lower.starts_with("assets/")` 逐字节等价：
/// `p` 为已归一（trim → 剥一层 BOM → trim → 去前导 `/`）的原始路径，`lower` 为 `p` 的 ASCII 小写。
/// - `p == ""` → `true`（空路由回落首页）；`p == "."` 等含 `.` → `false`；
/// - `lower` 以 `"assets/"` 开头 → `false`（assets 下缺失资源必须 404）；
/// - 其余不含 `.` 且不带 `assets/` 前缀的路径 → `true`。
pub fn v654_ui_missing_is_page_route(p: &str, lower: &str) -> bool {
    !p.contains('.') && !lower.starts_with("assets/")
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- v0.2.540：MIME 文本类判定的大小写边界、content_type 常见产物、assets/ 路径回落规则 ----
    #[test]
    fn v540_is_textual_mime_ascii_case_insensitive() {
        assert!(is_textual_mime("text/html"));
        assert!(is_textual_mime("TEXT/HTML"));
        assert!(is_textual_mime("Text/Plain"));
        assert!(is_textual_mime("application/javascript"));
        assert!(is_textual_mime("application/JSON"));
        assert!(is_textual_mime("image/svg+xml"));
        assert!(is_textual_mime("IMAGE/SVG+XML"));
        assert!(is_textual_mime("application/xml"));
        assert!(is_textual_mime("application/xhtml+xml"));
        assert!(!is_textual_mime("application/octet-stream"));
        assert!(!is_textual_mime("font/woff2"));
        assert!(!is_textual_mime("image/png"));
        assert!(!is_textual_mime(""));
        assert!(!is_textual_mime("application/jsonx"));
    }

    #[test]
    fn v540_content_type_known_and_unknown_paths() {
        assert_eq!(content_type("index.html"), "text/html; charset=utf-8");
        let js = content_type("assets/app.js");
        assert!(js.ends_with("javascript; charset=utf-8"), "{js}");
        assert_eq!(content_type("assets/app.css"), "text/css; charset=utf-8");
        assert_eq!(content_type("data.json"), "application/json; charset=utf-8");
        assert_eq!(content_type("logo.svg"), "image/svg+xml; charset=utf-8");
        assert_eq!(content_type("pixel.png"), "image/png");
        assert_eq!(content_type("blob.zzz-unknown"), "application/octet-stream");
        assert_eq!(content_type(""), "application/octet-stream");
    }

    #[test]
    fn v540_assets_paths_do_not_fall_back_to_index() {
        assert!(should_fallback_to_index("settings"));
        assert!(should_fallback_to_index("nested/route"));
        assert!(!should_fallback_to_index("settings.html"));
        assert!(!should_fallback_to_index("a.b/c"));
        assert!(!should_fallback_to_index("assets/"));
        assert!(!should_fallback_to_index("assets/chunk"));
        assert!(!should_fallback_to_index("assets/app.js"));
        assert!(!should_fallback_to_index(".."));
    }

    // ---- v0.2.553：assets 前缀大小写无关 + 多余前导斜杠归一 ----
    #[test]
    fn v553_assets_prefix_check_is_case_insensitive_and_ignores_leading_slash() {
        assert!(!should_fallback_to_index("Assets/chunk"));
        assert!(!should_fallback_to_index("ASSETS/chunk"));
        assert!(!should_fallback_to_index("/assets/chunk"));
        assert!(!should_fallback_to_index("/Assets/chunk"));
        // 无斜杠的 "assets" 本身不是 `assets/` 目录下资源，仍按页面路由回落（旧行为不变）。
        assert!(should_fallback_to_index("assets"));
        // 正常页面路由与带扩展名路径结果不变。
        assert!(should_fallback_to_index("settings"));
        assert!(should_fallback_to_index("/settings"));
        assert!(!should_fallback_to_index("settings.html"));
        assert!(!should_fallback_to_index("assets/app.js"));
    }

    #[test]
    fn v561_is_textual_mime_trims_surrounding_whitespace() {
        // 手算：trim 后转 ASCII 小写，text/ 前缀或 javascript/json/svg/xml 结尾为 true。
        assert!(is_textual_mime(" text/html "));
        assert!(is_textual_mime("\tApplication/JSON\n"));
        assert!(is_textual_mime("  image/svg+xml  "));
        assert!(!is_textual_mime("  application/octet-stream  "));
        assert!(!is_textual_mime("   "));
        assert!(!is_textual_mime(""));
        // 仅裁首尾空白，中间大小写与后缀判定与常规输入一致。
        assert!(is_textual_mime("TEXT/PLAIN"));
        assert!(!is_textual_mime("application/jsonx"));
    }

    // ---- v0.2.564：should_fallback_to_index 先 trim 首尾空白再判扩展名与 assets/ 前缀 ----
    #[test]
    fn v564_should_fallback_to_index_trims_surrounding_whitespace() {
        // 手算：p = trim 后再剥前导 '/'；含 '.' 或小写以 "assets/" 开头 → false，否则 true。
        assert!(should_fallback_to_index("  settings  "));
        assert!(should_fallback_to_index("\t/settings\n"));
        assert!(should_fallback_to_index("   "));
        assert!(!should_fallback_to_index("  settings.html  "));
        assert!(!should_fallback_to_index("  assets/chunk  "));
        assert!(!should_fallback_to_index("\t/Assets/chunk\n"));
        assert!(!should_fallback_to_index("  a.b/c  "));
        // 常规无空白输入结果不变。
        assert!(should_fallback_to_index("settings"));
        assert!(should_fallback_to_index("assets"));
        assert!(!should_fallback_to_index("assets/app.js"));
    }

    // ---- v0.2.573：strip_ui_bom 只剥单个前导 BOM；MIME 与回落判定容忍前导 BOM ----

    #[test]
    fn v573_strip_ui_bom_only_removes_one_leading_bom() {
        // 算式：strip_prefix('\u{feff}')，仅剥一层。
        assert_eq!(strip_ui_bom("text/html"), "text/html");
        assert_eq!(strip_ui_bom(""), "");
        assert_eq!(strip_ui_bom("\u{feff}text/html"), "text/html");
        // 只剥一层：双 BOM 剩一个 BOM。
        assert_eq!(strip_ui_bom("\u{feff}\u{feff}text/html"), "\u{feff}text/html");
        // 前导空白不在本函数处理范围（调用方先 trim）；中间 BOM 不动。
        assert_eq!(strip_ui_bom(" \u{feff}x"), " \u{feff}x");
        assert_eq!(strip_ui_bom("a\u{feff}b"), "a\u{feff}b");
    }

    #[test]
    fn v573_mime_and_fallback_tolerate_single_leading_bom() {
        // is_textual_mime：trim → 剥一层 BOM → trim → ASCII 小写，再按旧规则判定。
        assert!(is_textual_mime("\u{feff}text/html"));
        assert!(is_textual_mime(" \u{feff}Application/JSON \n"));
        assert!(is_textual_mime("\u{feff}\timage/svg+xml"));
        // 双 BOM：第二层 BOM 留在串首 → 不再以 text/ 开头 → false；
        // 但后缀匹配不受串首 BOM 影响，`application/json` 仍以 json 结尾 → true。
        assert!(!is_textual_mime("\u{feff}\u{feff}text/html"));
        assert!(is_textual_mime("\u{feff}\u{feff}application/json"));
        // 仅 BOM / BOM+空白 → 空串 → false。
        assert!(!is_textual_mime("\u{feff}"));
        assert!(!is_textual_mime(" \u{feff} "));
        // 非文本 MIME 即使带 BOM 仍为 false；常规输入不变。
        assert!(!is_textual_mime("\u{feff}image/png"));
        assert!(is_textual_mime("text/css"));
        assert!(!is_textual_mime("application/octet-stream"));

        // should_fallback_to_index：BOM 不算扩展名里的 '.'，也不阻断 assets/ 前缀判定。
        assert!(should_fallback_to_index("\u{feff}settings"));
        assert!(should_fallback_to_index(" \u{feff} settings "));
        assert!(!should_fallback_to_index("\u{feff}assets/chunk"));
        assert!(!should_fallback_to_index("\u{feff} /Assets/chunk"));
        assert!(!should_fallback_to_index("\u{feff}settings.html"));
        // 双 BOM 时第二层 BOM 留在路径里：不含 '.'，也不以小写 "assets/" 开头
        // （首字符是 U+FEFF 而不是 'a'）→ 按旧口径回落 true；带 '.' 的仍 false。
        // 单 BOM 的 `assets/` 路径已在上面断言为 false（不回落），此处对照双 BOM 不吞第二层。
        assert!(should_fallback_to_index("\u{feff}\u{feff}settings"));
        assert!(should_fallback_to_index("\u{feff}\u{feff}assets/chunk"));
        assert!(!should_fallback_to_index("\u{feff}\u{feff}assets/chunk.js"));
        // 仅 BOM / BOM+空白：p 为空串 → 回落 true（与 "   " 旧口径一致）。
        assert!(should_fallback_to_index("\u{feff}"));
        assert!(should_fallback_to_index("  \u{feff}  "));
        // 常规路径逐字节不变。
        assert!(should_fallback_to_index("settings"));
        assert!(!should_fallback_to_index("assets/app.js"));
    }

    // ---- v0.2.589：serve 路由归一化纯函数 v589_resolve_ui_route ----

    #[test]
    fn v589_resolve_ui_route_strips_leading_slashes_and_falls_back_to_index() {
        // 手算：p = trim_start_matches('/')；p 为空 → "index.html"，否则 p。
        assert_eq!(v589_resolve_ui_route("index.html"), "index.html");
        assert_eq!(v589_resolve_ui_route("assets/app.js"), "assets/app.js");
        assert_eq!(v589_resolve_ui_route("/assets/app.js"), "assets/app.js");
        assert_eq!(v589_resolve_ui_route("///assets/app.js"), "assets/app.js");
        assert_eq!(v589_resolve_ui_route("/"), "index.html");
        assert_eq!(v589_resolve_ui_route("////"), "index.html");
        assert_eq!(v589_resolve_ui_route(""), "index.html");
        // 只剥前导 '/'：中间/尾随斜杠与空白原样保留。
        assert_eq!(v589_resolve_ui_route("assets//app.js"), "assets//app.js");
        assert_eq!(v589_resolve_ui_route("/assets/app.js/"), "assets/app.js/");
        assert_eq!(v589_resolve_ui_route(" /x"), " /x");
        assert_eq!(v589_resolve_ui_route(" "), " ");
        // 含 '.' 的隐藏文件名与点路径不被改写。
        assert_eq!(v589_resolve_ui_route("/.env"), ".env");
        assert_eq!(v589_resolve_ui_route(".."), "..");
    }

    // ---- v0.2.654：缺失资源页面回落判定抽成纯函数 v654_ui_missing_is_page_route ----

    #[test]
    fn v654_ui_missing_is_page_route_matches_inline_and_edges() {
        // 旧内联：!p.contains('.') && !lower.starts_with("assets/")；lower 为 p 的 ASCII 小写。
        let old = |p: &str, lower: &str| -> bool { !p.contains('.') && !lower.starts_with("assets/") };
        let cases: [(&str, &str); 14] = [
            ("", ""),
            ("settings", "settings"),
            ("s", "s"),
            (".", "."),
            ("...", "..."),
            ("settings.html", "settings.html"),
            ("a.b/c", "a.b/c"),
            ("assets", "assets"),
            ("assets/", "assets/"),
            ("assets/chunk", "assets/chunk"),
            ("ASSETS/chunk", "assets/chunk"),
            ("nested/route", "nested/route"),
            ("/", "/"),
            ("..", ".."),
        ];
        let mut trues = 0usize;
        for (p, lower) in cases {
            let want = old(p, lower);
            assert_eq!(v654_ui_missing_is_page_route(p, lower), want, "p={p:?}");
            if want {
                trues += 1;
            }
        }
        // Python 实算：14 组中 6 组 true、8 组 false。
        assert_eq!(trues, 6);
        assert_eq!(cases.len() - trues, 8);
        // 边界锚点：空串回落首页；单点/扩展名/大写 ASSETS/前缀目录均不回落。
        assert!(v654_ui_missing_is_page_route("", ""));
        assert!(v654_ui_missing_is_page_route("settings", "settings"));
        assert!(!v654_ui_missing_is_page_route(".", "."));
        assert!(!v654_ui_missing_is_page_route("settings.html", "settings.html"));
        assert!(!v654_ui_missing_is_page_route("ASSETS/chunk", "assets/chunk"));
        assert!(v654_ui_missing_is_page_route("assets", "assets"));
        // 与 should_fallback_to_index 的归一后口径一致（带空白/前导斜杠/BOM 均先归一）。
        for raw in ["  settings  ", " /settings ", "\u{feff}settings", "  settings.html ", " /Assets/chunk "] {
            let p = strip_ui_bom(raw.trim()).trim().trim_start_matches('/');
            let lower = p.to_ascii_lowercase();
            assert_eq!(
                should_fallback_to_index(raw),
                v654_ui_missing_is_page_route(p, &lower),
                "raw={raw:?}"
            );
        }
    }
}
