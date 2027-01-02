//! 协议层：对外暴露 axum 路由（OpenAI 兼容转发 + 管理 API + 内嵌控制台）。
//!
//! v0.2.538：`Content-Type` 的 `multipart/` 判定改为大小写不敏感（`Multipart/Form-Data` 不再被误当 JSON）；
//! `Origin` 的 `http://` / `https://` 协议前缀同样大小写不敏感（`HTTPS://evil.example` 不再绕过跨站校验），
//! 并把该判定抽成纯函数便于单测。

pub mod callhist;
pub mod admin;
pub mod app;
pub mod backup_sync;
pub mod bridge;
pub mod ecosystem;
pub mod history;
pub mod https_mitm;
pub mod keys;
pub mod ledger;
pub mod mask;
pub mod ops_ext;
pub mod protocols_ext;
pub mod provider_claim;
pub mod providers_ext;
pub mod relay;
pub mod rescue;
pub mod routing_policy;
pub mod sub_relay;
pub mod switcher;
pub mod sys_utils;
pub mod storage;
pub mod tasks;
pub mod ui;
pub mod vault;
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
        .route("/logs", get(admin::logs_tail))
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
        .route("/groups/{gid}/sync-models", post(admin::group_sync_models))
        .route("/groups/import-bulk", post(admin::groups_import_bulk))
        .route("/settings/pool", post(admin::set_pool))
        .route("/settings/balance", post(admin::set_balance))
        .route("/settings/wildcard", post(admin::set_wildcard))
        .route("/settings/masking", get(admin::get_masking).post(admin::set_masking))
        .route("/settings/routing", get(admin::get_routing_policy).post(admin::set_routing_policy))
        .route("/routing/explain", get(admin::routing_explain))
        .route("/settings/schedule", get(admin::get_schedule).post(admin::set_schedule))
        .route(
            "/settings/automation",
            get(admin::get_automation_settings).post(admin::set_automation_settings),
        )
        .route(
            "/settings/intercept_errors",
            get(admin::get_intercept_errors).post(admin::set_intercept_errors),
        )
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
        .route("/checkin/usage", get(admin::checkin_usage))
        .route("/checkin/sites", get(admin::checkin_sites))
        .route("/checkin/manual", get(admin::checkin_manual))
        .route("/checkin/cookie", post(admin::checkin_cookie))
        .route("/checkin/site/toggle", post(admin::checkin_site_toggle))
        .route("/checkin/run", post(admin::checkin_run))
        .route("/checkin/capmonster", get(admin::checkin_capmonster).post(admin::set_checkin_capmonster))
        .route("/checkin/rescue/config", get(admin::rescue_config).post(admin::set_rescue_config))
        .route("/checkin/rescue", get(admin::rescue_status).post(admin::run_rescue))
        .route("/checkin/failover", get(admin::failover_status).post(admin::run_failover))
        .route("/caps", get(admin::caps_state))
        .route("/caps/probe", post(admin::caps_probe))
        .route("/calls", get(admin::calls_list))
        .route("/calls/clear", post(admin::calls_clear))
        .route("/calls/history", get(admin::calls_history).delete(admin::calls_history_clear))
        .route("/calls/history/config", post(admin::calls_history_config))
        .route("/calls/export", get(admin::calls_export))
        .route("/proxy/rebind", post(admin::proxy_rebind))
        .route("/proxy/blacklist", post(admin::proxy_blacklist))
        .route("/proxy/forward", get(admin::proxy_forward_status).post(admin::proxy_forward_toggle))
        .route("/proxy/launch", post(admin::proxy_launch_app))
        .route("/checkin/random", get(admin::checkin_random_status).post(admin::checkin_random_save_or_run))
        .route("/checkin/plugins", get(admin::checkin_plugins))
        .route("/switcher/ides", get(admin::switcher_ides))
        .route("/switcher/switch", post(admin::switcher_switch))
        .route("/switcher/reset-device", post(admin::switcher_reset_device))
        .route("/switcher/ccswitch", get(admin::switcher_export_ccswitch).post(admin::switcher_parse_ccswitch))
        .route("/rescue/python", post(admin::rescue_python_run))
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
        .route("/subs/{provider}/accounts/{id}/tags", post(admin::subs_set_tags))
        .route("/subs/{provider}/accounts/{id}/refresh", post(admin::subs_refresh_account))
        .route("/subs/{provider}/probe-11128", post(admin::subs_probe_11128))
        .route("/subs/{provider}/checkin", post(admin::subs_run_checkin))
        .route("/subs/export", get(admin::subs_export))
        .route("/subs/import-batch", post(admin::subs_import_batch))
        .route("/subs/decode-jwt", post(admin::subs_decode_jwt))
        .route("/subs/doubao/{action}", post(admin::subs_doubao_action))
        .route("/clients", get(admin::clients_list))
        .route("/clients/{id}/connect", post(admin::client_connect))
        .route("/clients/{id}/disconnect", post(admin::client_disconnect))
        // M1 用量账本 + M3 加密备份云同步 + M4 HTTPS/MITM + C10/B8 系统辅助
        .route("/usage/ledger", get(admin::ledger_analytics).post(admin::ledger_toggle))
        .route("/backup/export", post(admin::backup_export))
        .route("/backup/import", post(admin::backup_import))
        .route("/backup/sync", post(admin::backup_sync))
        .route("/https", get(admin::https_status).post(admin::https_toggle))
        .route("/https/captures", get(admin::https_captures).post(admin::https_set_capture))
        .route("/sys/status", get(admin::sys_status))
        .route("/sys/autostart", post(admin::sys_autostart))
        .route("/sys/awake", post(admin::sys_awake))
        .route("/sys/wsl-sync", post(admin::sys_wsl_sync))
        .route("/sys/upstreams", get(admin::sys_upstreams))
        .route("/sys/check-update", get(admin::sys_check_update))
        .route(
            "/sys/storage",
            get(admin::sys_storage).post(admin::sys_storage_purge),
        )
        // C5-C8 生态 / MCP / Memory / Artifacts / C9 运维会话 / C4 CLI Bridge / C2 Bun JS 宿主
        .route("/ecosystem/library", get(admin::eco_library_list).post(admin::eco_library_upsert))
        .route("/ecosystem/library/{id}", delete(admin::eco_library_delete))
        .route("/ecosystem/library/sync", post(admin::eco_library_sync))
        .route("/ecosystem/memory", get(admin::eco_memory_search).post(admin::eco_memory_add))
        .route("/ecosystem/memory/{id}", delete(admin::eco_memory_delete))
        .route("/ecosystem/memory/tidy", post(admin::eco_memory_tidy))
        .route("/ecosystem/artifacts", get(admin::eco_artifacts_list).post(admin::eco_artifact_create))
        .route("/ops/alerts", get(admin::ops_alerts_get).post(admin::ops_alerts_save))
        .route("/ops/alerts/test", post(admin::ops_alerts_test))
        .route("/ops/sessions", get(admin::ops_sessions))
        .route("/vault", get(admin::vault_status).post(admin::vault_set))
        .route("/vault/lock", post(admin::vault_lock))
        .route("/ops/oidc/exchange", post(admin::ops_oidc_exchange))
        .route("/cli/status", get(admin::cli_status).post(admin::cli_toggle))
        .route("/cli/run", post(admin::cli_run))
        .route("/plugins/bun", get(admin::bun_status).post(admin::bun_save))
        .route("/plugins/bun/test", post(admin::bun_test))
        .route("/plugins/market", get(admin::market_list))
        .route("/plugins/market/install", post(admin::market_install))
        .route("/plugins/market/uninstall", post(admin::market_uninstall))
        .route("/plugins/market/toggle", post(admin::market_toggle))
        .route("/plugins/market/options", post(admin::market_options))
        .route("/plugins/market/test", post(admin::market_test))
        .route("/plugins/market/page", get(admin::market_page))
        .route(
            "/plugins/market/page/options",
            get(admin::market_page_options).post(admin::market_page_options_set),
        )
        .route("/plugins/market/page/usage", get(admin::market_page_usage))
        .route("/plugins/market/bridge.js", get(admin::market_bridge_js))
        .route("/plugins/market/page/{*rest}", get(admin::market_page_asset))
        // §4.442：第三方 provider 插件（zcode 等）登录 / 配置 / 额度
        .route("/providers", get(providers_ext::providers_list))
        .route("/providers/status", get(providers_ext::providers_status))
        .route("/providers/toggle", post(providers_ext::providers_toggle))
        .route("/providers/options", post(providers_ext::providers_options))
        .route("/providers/login", post(providers_ext::providers_login))
        .route("/providers/login/cancel", post(providers_ext::providers_login_cancel))
        .route("/providers/login/{flow}", get(providers_ext::providers_flow))
        .route("/providers/token", post(providers_ext::providers_token))
        .route("/providers/logout", post(providers_ext::providers_logout))
        .route("/providers/usage", post(providers_ext::providers_usage))
        .route("/providers/checkin", post(providers_ext::providers_checkin))
        // v0.2.656：provider 自动领取赠额调度状态（zcode 抢积分）
        .route("/providers/checkin/status", get(provider_claim::claim_status))
        // §4.433：同一 MCP 聚合路由器同时挂在 `/api/mcp`（根路由 `/mcp` 保留）
        .route("/mcp", post(admin::mcp_rpc_endpoint))
        // C3 Ollama 本地兼容协议
        .route("/tags", get(protocols_ext::ollama_tags))
        .route("/chat", post(protocols_ext::ollama_chat_or_generate))
        .route("/generate", post(protocols_ext::ollama_chat_or_generate))
        .route("/show", post(protocols_ext::ollama_show));

    let openai = Router::new()
        .route("/models", get(relay::models))
        .route("/chat/completions", post(global_chat))
        .route("/completions", post(relay::legacy_completions))
        .route("/responses", post(relay::responses).get(protocols_ext::realtime_or_responses_ws))
        .route("/realtime", get(protocols_ext::realtime_or_responses_ws))
        .route("/messages", post(relay::messages))
        .route("/messages/count_tokens", post(relay::count_tokens))
        .route("/embeddings", post(relay::embeddings))
        .route("/rerank", post(relay::rerank))
        .route("/audio/speech", post(protocols_ext::audio_passthrough))
        .route("/audio/transcriptions", post(protocols_ext::audio_passthrough))
        .route("/audio/translations", post(protocols_ext::audio_passthrough))
        .route("/images/generations", post(global_chat))
        .route("/images/edits", post(global_images_edits))
        .fallback(openai_fallback);

    Router::new()
        .route("/", get(ui::index))
        .route("/ui", get(ui::index))
        .route("/ui/{*path}", get(ui::asset))
        .route("/assets/{*path}", get(ui::asset_root))
        .route("/healthz", get(admin::health))
        .route("/messages", post(relay::messages))
        .route("/messages/count_tokens", post(relay::count_tokens))
        .route("/v1beta/models/{*model_action}", post(relay::gemini))
        .route("/bedrock/model/{model_id}/{action}", post(protocols_ext::bedrock_invoke))
        .route("/vertex/{*rest}", post(protocols_ext::vertex_proxy))
        .route("/mcp", post(admin::mcp_rpc_endpoint))
        .route("/artifacts/{id}", get(admin::eco_artifact_preview))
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

/// `POST /v1/images/edits`：带图片文件的编辑端点。
/// 客户端几乎都用 `multipart/form-data`，此时按原始字节透传（不重编码图片）；
/// 少数客户端用 JSON（图片为 URL）时退回普通 JSON 转发。
async fn global_images_edits(State(ctx): State<Ctx>, headers: HeaderMap, body: Bytes) -> Response {
    if body.len() > MAX_PAYLOAD {
        return api_error(
            StatusCode::PAYLOAD_TOO_LARGE,
            "invalid_request_error",
            format!("请求体 {} 字节，超过上限 {MAX_PAYLOAD}", body.len()),
        );
    }
    if is_multipart_content_type(&headers) {
        relay::relay_multipart_passthrough(&ctx, None, &headers, body, "images/edits").await
    } else {
        relay::chat_completions(&ctx, None, &headers, body).await
    }
}

/// v0.2.538：`Content-Type` 媒体类型按 RFC 9110 大小写不敏感；`Multipart/Form-Data`
/// 或带前导空白的值同样识别为 multipart。只按字节前缀比较，非 ASCII 不会越界/切坏。
fn is_multipart_content_type(headers: &HeaderMap) -> bool {
    headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| {
            let ct = ct.trim_start();
            ct.len() >= 10 && ct.as_bytes()[..10].eq_ignore_ascii_case(b"multipart/")
        })
}

/// `/v1/*` 未命中：给出明确 404，别让站点首页 HTML 混进 JSON 客户端。
async fn openai_fallback(uri: Uri) -> Response {
    api_error(
        StatusCode::NOT_FOUND,
        "not_found",
        format!(
            "{} 未实现；本网关支持 /v1/chat/completions、/v1/responses、/v1/messages、/v1/completions、/v1/embeddings、/v1/rerank、/v1/models、/v1/images/generations、/v1/images/edits",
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
    if rest == "images/edits" || rest.ends_with("/images/edits") {
        let is_multipart = is_multipart_content_type(&headers);
        if is_multipart {
            return relay::relay_multipart_passthrough(&ctx, Some(&gid), &headers, body, "images/edits")
                .await;
        }
        return relay::chat_completions(&ctx, Some(&gid), &headers, body).await;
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

/// v0.2.538：判断请求是否属于「跨站浏览器请求」（`security_guard` 的纯函数内核）。
///
/// - 带 `Origin`：仅 `http://` / `https://`（协议前缀大小写不敏感）且主机非回环时算跨站；
///   其它 scheme（`tauri://localhost`、`file://`、`null` 等）维持旧口径不算跨站；
/// - 无 `Origin`：回退看 `Sec-Fetch-Site: cross-site`（大小写不敏感）。
fn origin_is_cross_origin(origin: Option<&str>, sec_fetch_site: Option<&str>) -> bool {
    match origin {
        Some(o) => {
            // v0.2.556：先 trim 再判 scheme（与 origin_host 内部 trim 对齐），
            // 避免 `" https://evil.example"` 这类带首尾空白的 Origin 漏判为不跨站。
            let lower = o.trim().to_ascii_lowercase();
            if lower.starts_with("http://") || lower.starts_with("https://") {
                !origin_host(o).is_some_and(is_loopback_host)
            } else {
                false
            }
        }
        None => sec_fetch_site.is_some_and(|v| v.trim().eq_ignore_ascii_case("cross-site")),
    }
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

    let sec_fetch_site = headers.get("sec-fetch-site").and_then(|v| v.to_str().ok());
    let cross_origin_browser = origin_is_cross_origin(origin, sec_fetch_site);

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

#[cfg(test)]
mod tests {
    use super::*;

    // ---------- v0.2.538：Origin / Sec-Fetch-Site / multipart Content-Type 大小写无关判定 ----------

    #[test]
    fn v538_origin_loopback_multipart_and_host_edges() {
        // 回环与端口剥离。
        assert_eq!(host_without_port("127.0.0.1:8787"), "127.0.0.1");
        assert_eq!(host_without_port("[::1]:8787"), "::1");
        assert_eq!(host_without_port("  LocalHost:80  "), "LocalHost");
        assert_eq!(host_without_port("a:b:80"), "a:b:80");
        assert!(is_loopback_host("127.0.0.1:8787"));
        assert!(is_loopback_host("[::1]:8787"));
        assert!(is_loopback_host("LOCALHOST"));
        assert!(is_loopback_host("tauri.localhost"));
        assert!(!is_loopback_host("evil.example:80"));
        assert!(!is_loopback_host("127.0.0.1.evil.example"));

        // Origin：协议前缀大小写不敏感，HTTP(S) 跨站必须被识别出来（旧实现会漏掉大写协议）。
        assert!(origin_is_cross_origin(Some("https://evil.example"), None));
        assert!(origin_is_cross_origin(Some("HTTPS://evil.example"), None));
        assert!(origin_is_cross_origin(Some("Http://Evil.Example:8080"), None));
        assert!(origin_is_cross_origin(Some("HTTP://127.0.0.1.evil.example"), None));
        assert!(!origin_is_cross_origin(Some("http://127.0.0.1:8787"), None));
        assert!(!origin_is_cross_origin(Some("HTTPS://LOCALHOST:8443"), None));
        assert!(!origin_is_cross_origin(Some("http://[::1]:8787"), None));
        // 非 HTTP(S) scheme 维持旧口径不算跨站。
        assert!(!origin_is_cross_origin(Some("tauri://localhost"), None));
        assert!(!origin_is_cross_origin(Some("file://"), None));
        assert!(!origin_is_cross_origin(Some("null"), None));
        assert!(!origin_is_cross_origin(Some(""), None));
        assert!(!origin_is_cross_origin(Some("not a url"), Some("cross-site")));
        // 无 Origin 时只看 Sec-Fetch-Site。
        assert!(origin_is_cross_origin(None, Some("cross-site")));
        assert!(origin_is_cross_origin(None, Some(" Cross-Site ")));
        assert!(!origin_is_cross_origin(None, Some("same-origin")));
        assert!(!origin_is_cross_origin(None, None));

        // multipart Content-Type：大小写、前导空白、非 ASCII、短串都不 panic。
        let mk = |ct: &str| {
            let mut h = HeaderMap::new();
            h.insert(
                axum::http::header::CONTENT_TYPE,
                axum::http::HeaderValue::from_str(ct).unwrap(),
            );
            h
        };
        assert!(is_multipart_content_type(&mk("multipart/form-data; boundary=x")));
        assert!(is_multipart_content_type(&mk("Multipart/Form-Data; boundary=x")));
        assert!(is_multipart_content_type(&mk("  MULTIPART/mixed")));
        assert!(!is_multipart_content_type(&mk("multipart")));
        assert!(!is_multipart_content_type(&mk("multipartx/form-data")));
        assert!(!is_multipart_content_type(&mk("application/json")));
        assert!(!is_multipart_content_type(&mk("")));
        assert!(!is_multipart_content_type(&HeaderMap::new()));
        // 非可见 ASCII 头值：from_bytes 若接受，则 to_str() 为 None，判定必须安全回退 false。
        if let Ok(v) = axum::http::HeaderValue::from_bytes(b"multipart/\xff") {
            let mut bad = HeaderMap::new();
            bad.insert(axum::http::header::CONTENT_TYPE, v);
            assert!(!is_multipart_content_type(&bad));
        }
    }

    #[test]
    fn v556_origin_is_cross_origin_trims_origin_whitespace() {
        // 手算：trim 后 lower 以 http(s):// 开头，origin_host 也 trim，
        // 非回环主机 → true；回环主机 → false。
        assert!(origin_is_cross_origin(Some(" https://evil.example "), None));
        assert!(origin_is_cross_origin(Some("\thttps://evil.example\n"), None));
        assert!(origin_is_cross_origin(Some(" HTTP://Evil.Example:8080 "), None));
        assert!(!origin_is_cross_origin(Some("  http://127.0.0.1:8787  "), None));
        assert!(!origin_is_cross_origin(Some("  HTTPS://LOCALHOST:8443 "), None));
        // 非 http(s) scheme 仍返回 false（trim 不改变 scheme 判定）。
        assert!(!origin_is_cross_origin(Some("  tauri://localhost  "), None));
        assert!(!origin_is_cross_origin(Some(" "), Some("cross-site")));
        // 正常输入逐位不变。
        assert!(origin_is_cross_origin(Some("https://evil.example"), None));
        assert!(!origin_is_cross_origin(Some("http://localhost:8787"), None));
    }
}
