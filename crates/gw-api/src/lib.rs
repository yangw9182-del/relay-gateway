//! 协议层：对外暴露 axum 路由（OpenAI 兼容转发 + 管理 API + 内嵌控制台）。

pub mod admin;
pub mod app;
pub mod history;
pub mod relay;
pub mod tasks;
pub mod ui;

pub use app::{App, AppConfig, Ctx};

use axum::body::Bytes;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{Any, CorsLayer};

use crate::relay::api_error;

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
        .route("/proxy", get(admin::proxy_state))
        .route("/proxy/scope", post(admin::set_scope))
        .route("/proxy/target", get(admin::proxy_target).post(admin::set_proxy_target))
        .route("/proxy/refresh", post(admin::proxy_refresh))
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
        .route("/reload", post(admin::reload));

    let openai = Router::new()
        .route("/models", get(relay::models))
        .route("/chat/completions", post(global_chat))
        .route("/responses", post(relay::responses))
        .route("/images/generations", post(global_chat))
        .fallback(openai_fallback);

    Router::new()
        .route("/", get(ui::index))
        .route("/ui", get(ui::index))
        .route("/ui/{*path}", get(ui::asset))
        .route("/healthz", get(admin::health))
        .nest("/api", api)
        .nest("/v1", openai)
        // 组前缀入口：/sensenova/v1/chat/completions、/sensenova（把 base_url 当聊天地址）
        .fallback(entry_fallback)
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
            "{} 未实现；本网关支持 /v1/chat/completions、/v1/responses、/v1/models",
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

    // 组根路径 POST = 客户端把 base_url 当聊天地址；/v1/chat/completions 也走这里
    let is_chat = rest.is_empty()
        || rest.ends_with("/chat/completions")
        || rest.ends_with("/completions")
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
