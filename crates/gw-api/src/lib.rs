//! 协议层：对外暴露 axum 路由（OpenAI 兼容转发 + 管理 API + 内嵌控制台）。

pub mod admin;
pub mod app;
pub mod bridge;
pub mod history;
pub mod keys;
pub mod mask;
pub mod relay;
pub mod sub_relay;
pub mod tasks;
pub mod ui;
pub mod wiring;

pub use app::{App, AppConfig, Ctx};

use axum::body::Bytes;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{delete, get, post};
use axum::Router;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{Any, CorsLayer};

use crate::relay::{api_error, bearer};

/// 单请求体上限 8MB（与 Python 版 MAX_PAYLOAD 同量级）。
const MAX_PAYLOAD: usize = 8 * 1024 * 1024;

/// 构建路由。
pub fn router(ctx: Ctx) -> Router {
    let api = Router::new()
        .route("/health", get(admin::health))
        .route("/session", get(admin::session))
        .route("/stats", get(admin::stats))
        .route("/stats/matrix", get(admin::stats_matrix))
        .route("/stats/tokentrend", get(admin::stats_tokentrend))
        .route("/series", get(admin::series))
        .route("/test", post(admin::test_chat))
        .route("/models", get(admin::models))
        .route(
            "/models/exposed",
            get(admin::exposed_models).post(admin::set_exposed_models),
        )
        .route("/accounts", get(admin::accounts_list))
        .route("/accounts/batch", post(admin::accounts_batch))
        .route("/groups", get(admin::groups))
        .route(
            "/groups/{gid}",
            get(admin::group_detail).post(admin::patch_group),
        )
        .route("/groups/new", post(admin::create_group))
        .route("/groups/{gid}/account", post(admin::patch_account))
        .route("/groups/{gid}/new-account", post(admin::add_account))
        .route("/groups/{gid}/drop-account", post(admin::drop_account))
        .route("/groups/{gid}/verify-key", post(admin::verify_group_key))
        .route("/settings/pool", post(admin::set_pool))
        .route("/settings/balance", post(admin::set_balance))
        .route("/settings/wildcard", post(admin::set_wildcard))
        .route("/settings/masking", get(admin::get_masking).post(admin::set_masking))
        .route("/keys", get(admin::keys_list))
        .route("/keys/new", post(admin::create_key))
        .route("/keys/{id}/toggle", post(admin::toggle_key))
        .route("/keys/{id}", delete(admin::delete_key))
        .route("/proxy", get(admin::proxy_state))
        .route("/proxy/scope", post(admin::set_scope))
        .route("/proxy/target", get(admin::proxy_target).post(admin::set_proxy_target))
        .route("/proxy/refresh", post(admin::proxy_refresh))
        .route("/proxy/test", post(admin::proxy_test))
        .route("/checkin/status", get(admin::checkin_status))
        .route("/checkin/sites", get(admin::checkin_sites))
        .route("/checkin/manual", get(admin::checkin_manual))
        .route("/checkin/cookie", post(admin::checkin_cookie))
        .route("/checkin/run", post(admin::checkin_run))
        .route("/checkin/capmonster", get(admin::checkin_capmonster).post(admin::set_checkin_capmonster))
        .route("/checkin/rescue/config", get(admin::rescue_config).post(admin::set_rescue_config))
        .route("/checkin/rescue", get(admin::rescue_status).post(admin::run_rescue))
        .route("/checkin/failover", get(admin::failover_status).post(admin::run_failover))
        .route("/caps", get(admin::caps_state))
        .route("/caps/probe", post(admin::caps_probe))
        .route("/proxy/rebind", post(admin::proxy_rebind))
        .route("/proxy/blacklist", post(admin::proxy_blacklist))
        .route("/recheck", post(admin::recheck))
        .route("/reload", post(admin::reload))
        .route("/subs", get(admin::subs_list))
        .route("/subs/{provider}/toggle", post(admin::subs_toggle))
        .route("/subs/{provider}/base", post(admin::subs_set_base))
        .route("/subs/{provider}/login", post(admin::subs_start_login))
        .route("/subs/login/{flow_id}", get(admin::subs_flow_status).post(admin::subs_submit_callback))
        .route("/subs/{provider}/import-local", post(admin::subs_import_local))
        .route("/subs/{provider}/import-token", post(admin::subs_import_token))
        .route("/subs/{provider}/accounts/{id}", delete(admin::subs_delete_account).post(admin::subs_toggle_account))
        .route("/subs/{provider}/accounts/{id}/refresh", post(admin::subs_refresh_account))
        .route("/clients", get(admin::clients_list))
        .route("/clients/{id}/connect", post(admin::client_connect))
        .route("/clients/{id}/disconnect", post(admin::client_disconnect));

    let openai = Router::new()
        .route("/models", get(relay::models))
        .route("/chat/completions", post(global_chat))
        .route("/completions", post(relay::legacy_completions))
        .route("/responses", post(relay::responses))
        .route("/messages", post(relay::messages))
        .route("/messages/count_tokens", post(relay::count_tokens))
        .route("/embeddings", post(relay::embeddings))
        .route("/rerank", post(relay::rerank))
        .route("/images/generations", post(global_chat))
        .fallback(openai_fallback);

    Router::new()
        .route("/", get(ui::index))
        .route("/ui", get(ui::index))
        .route("/ui/{*path}", get(ui::asset))
        .route("/healthz", get(admin::health))
        .route("/messages", post(relay::messages))
        .route("/messages/count_tokens", post(relay::count_tokens))
        .route("/v1beta/models/{*model_action}", post(relay::gemini))
        .nest("/api", api)
        .nest("/v1", openai)
        // 组前缀入口：/sensenova/v1/chat/completions、/sensenova（把 base_url 当聊天地址）
        .fallback(entry_fallback)
        .layer(middleware::from_fn_with_state(ctx.clone(), security_guard))
        .layer(CompressionLayer::new())
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .with_state(ctx)
}

async fn global_chat(State(ctx): State<Ctx>, headers: HeaderMap, body: Bytes) -> Response {
    if body.len() > MAX_PAYLOAD {
        return api_error(
            StatusCode::PAYLOAD_TOO_LARGE,
            "invalid_request_error",
            format!("请求体 {} 字节，超过上限 {MAX_PAYLOAD}", body.len()),
        );
    }
    relay::chat_completions(&ctx, None, &headers, body).await
}

/// `/v1/*` 未命中：给出明确 404，别让站点首页 HTML 混进 JSON 客户端。
async fn openai_fallback(uri: Uri) -> Response {
    api_error(
        StatusCode::NOT_FOUND,
        "not_found",
        format!(
            "{} 未实现；本网关支持 /v1/chat/completions、/v1/responses、/v1/messages、/v1/completions、/v1/embeddings、/v1/rerank、/v1/models",
            uri.path()
        ),
    )
}

/// 兜底路由：组前缀入口（组内 GET 管理端点 + POST 转发）。
async fn entry_fallback(State(ctx): State<Ctx>, req: Request) -> Response {
    let path = req.uri().path().to_string();
    let method = req.method().clone();
    let headers = req.headers().clone();

    let snap = ctx.registry.snapshot();
    let Some(group) = snap.resolve_path(&path) else {
        return api_error(
            StatusCode::NOT_FOUND,
            "not_found",
            format!("路径 {path} 不存在。面板在 / ，OpenAI 接口在 /v1/chat/completions"),
        );
    };
    let gid = group.id.clone();
    let prefix = group.path.clone().unwrap_or_default();
    let rest = path
        .strip_prefix(&prefix)
        .unwrap_or("")
        .trim_start_matches('/')
        .to_string();

    if method == Method::GET {
        return match rest.as_str() {
            "" | "stats" | "v1/stats" => admin::stats_for_group(&ctx, &gid).await,
            "health" | "v1/health" => admin::health_for_group(&ctx, &gid).await,
            "models" | "v1/models" => admin::models_for_group(&ctx, &gid).await,
            "daily" | "v1/daily" => admin::daily_for_group(&ctx, &gid).await,
            "checkin/status" => admin::checkin_status_for(&ctx).await,
            _ => api_error(
                StatusCode::NOT_FOUND,
                "not_found",
                format!("组 {gid} 下没有 GET /{rest}"),
            ),
        };
    }
    if method != Method::POST {
        return api_error(
            StatusCode::METHOD_NOT_ALLOWED,
            "invalid_request_error",
            "只支持 POST",
        );
    }

    let body = match axum::body::to_bytes(req.into_body(), MAX_PAYLOAD).await {
        Ok(b) => b,
        Err(e) => {
            return api_error(
                StatusCode::PAYLOAD_TOO_LARGE,
                "invalid_request_error",
                format!("读取请求体失败：{e}"),
            )
        }
    };

    if rest == "responses" || rest.ends_with("/responses") {
        return relay::responses_for_group(&ctx, Some(&gid), &headers, body).await;
    }
    if rest == "messages/count_tokens" || rest.ends_with("/messages/count_tokens") {
        return relay::count_tokens(State(ctx), headers, body).await;
    }
    if rest == "messages" || rest.ends_with("/messages") {
        return relay::relay_any(
            &ctx,
            Some(&gid),
            &headers,
            body,
            gw_protocol::Wire::Anthropic,
            None,
            None,
        )
        .await;
    }
    if let Some(after) = rest
        .strip_prefix("v1beta/models/")
        .or_else(|| rest.strip_prefix("models/"))
    {
        return relay::gemini_for_group(&ctx, Some(&gid), &headers, after, body).await;
    }
    if rest == "completions" || rest == "v1/completions" {
        return relay::relay_any(
            &ctx,
            Some(&gid),
            &headers,
            body,
            gw_protocol::Wire::Completions,
            None,
            None,
        )
        .await;
    }
    if rest == "embeddings" || rest.ends_with("/embeddings") {
        return relay::passthrough_for_group(&ctx, Some(&gid), &headers, body, "embeddings").await;
    }
    if rest == "rerank" || rest.ends_with("/rerank") {
        return relay::passthrough_for_group(&ctx, Some(&gid), &headers, body, "rerank").await;
    }

    // 组根路径 POST = 客户端把 base_url 当聊天地址；/v1/chat/completions 也走这里
    let is_chat = rest.is_empty()
        || rest.ends_with("/chat/completions")
        || rest.ends_with("/images/generations");
    if !is_chat {
        return api_error(
            StatusCode::NOT_FOUND,
            "not_found",
            format!("组 {gid} 下没有 POST /{rest}（组内转发请打 /{rest} 对应的 chat/completions）"),
        );
    }
    relay::chat_completions(&ctx, Some(&gid), &headers, body).await
}

fn host_without_port(raw: &str) -> &str {
    let s = raw.trim();
    if let Some(rest) = s.strip_prefix('[') {
        return rest.split(']').next().unwrap_or(rest);
    }
    if s.matches(':').count() == 1 {
        return s.split(':').next().unwrap_or(s);
    }
    s
}

fn is_loopback_host(host: &str) -> bool {
    let h = host_without_port(host).to_ascii_lowercase();
    matches!(
        h.as_str(),
        "127.0.0.1" | "localhost" | "::1" | "tauri.localhost" | "wails.localhost"
    )
}

fn origin_host(origin: &str) -> Option<&str> {
    let o = origin.trim();
    let (_, rest) = o.split_once("://")?;
    let host_port = rest.split('/').next().unwrap_or(rest);
    Some(host_without_port(host_port))
}

/// DNS 重绑定与跨站浏览器请求防护（对齐 Magpie `internal/gateway/cors.go` 安全基线）：
/// - 本地监听（`127.0.0.1` / `localhost` / `[::1]`）拒绝非回环 `Host` 头，阻断 DNS Rebinding。
/// - 非回环网页 `Origin`（或无 `Origin` 但 `Sec-Fetch-Site: cross-site`）在未携带有效非空密钥时返回 403。
async fn security_guard(State(ctx): State<Ctx>, req: Request, next: Next) -> Response {
    if req.method() == Method::OPTIONS {
        return next.run(req).await;
    }

    let listen_host = host_without_port(&ctx.listen);
    if is_loopback_host(listen_host) {
        if let Some(host) = req
            .headers()
            .get(axum::http::header::HOST)
            .and_then(|v| v.to_str().ok())
        {
            if !is_loopback_host(host) {
                return api_error(
                    StatusCode::FORBIDDEN,
                    "security",
                    "DNS rebinding blocked: non-loopback Host header",
                );
            }
        }
    }

    let headers = req.headers();
    let origin = headers
        .get(axum::http::header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim);

    let cross_origin_browser = match origin {
        Some(o) if o.starts_with("http://") || o.starts_with("https://") => {
            !origin_host(o).is_some_and(is_loopback_host)
        }
        None => headers
            .get("sec-fetch-site")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.eq_ignore_ascii_case("cross-site")),
        _ => false,
    };

    if cross_origin_browser {
        let key = bearer(headers);
        if key.is_empty() || !ctx.authorize(&key) {
            return api_error(
                StatusCode::FORBIDDEN,
                "security",
                "cross-site browser request requires explicit gateway api key",
            );
        }
    }

    next.run(req).await
}
