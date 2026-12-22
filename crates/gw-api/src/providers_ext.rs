//! §4.442：第三方 provider 插件（zcode / copilot / minimax-design 等）的
//! 登录、凭据持久化与配置接口。
//!
//! 路由（全部挂在 `/api` 下）：
//! - `GET  /providers`              视图（目录 + 已安装 + 登录态）
//! - `GET  /providers/status`       运行时状态
//! - `GET  /providers/login/{flow}` 轮询登录流程
//! - `POST /providers/login`        `{key, method, inputs}` 启动 OAuth / 设备码 / 本地登录
//! - `POST /providers/login/cancel` `{flow}` 取消流程
//! - `POST /providers/token`        `{key, method, inputs}` 导入 API key
//! - `POST /providers/toggle`       `{key, enabled}` 启用 / 停用
//! - `POST /providers/options`      `{key, options}` 保存插件选项
//! - `POST /providers/logout`       `{key}` 退出登录（清除凭据）
//! - `POST /providers/usage`        `{key}` 查询额度 / 套餐卡片
//! - `POST /providers/checkin`      `{key}` 每日签到 / 领取赠额

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::app::Ctx;
use crate::relay::{api_error, bearer};

fn need_auth(ctx: &Ctx, headers: &HeaderMap) -> Option<Response> {
    if matches!(
        ctx.authorize_readonly(&bearer(headers)),
        crate::keys::SubKeyAuth::Root
    ) {
        None
    } else {
        Some(api_error(
            StatusCode::UNAUTHORIZED,
            "auth",
            "invalid root api key",
        ))
    }
}

#[derive(Deserialize)]
pub struct ToggleBody {
    key: String,
    enabled: bool,
}

#[derive(Deserialize)]
pub struct OptionsBody {
    key: String,
    options: Value,
}

#[derive(Deserialize)]
pub struct KeyBody {
    key: String,
}

#[derive(Deserialize)]
pub struct FlowBody {
    flow: String,
}

#[derive(Deserialize)]
pub struct LoginBody {
    key: String,
    #[serde(default)]
    method: i64,
    #[serde(default)]
    inputs: Value,
}

/// 把阻塞的 worker 调用挪到 blocking 线程池，避免卡住 axum 工作线程。
async fn blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    match tokio::task::spawn_blocking(f).await {
        Ok(r) => r,
        Err(e) => Err(format!("provider task failed: {e}")),
    }
}

/// `GET /api/providers` —— provider 插件视图。
pub async fn providers_list(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let ph = ctx.provider_host.clone();
    match blocking(move || Ok(ph.view())).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "providers", e),
    }
}

/// `GET /api/providers/status` —— 运行时状态。
pub async fn providers_status(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let ph = ctx.provider_host.clone();
    match blocking(move || Ok(ph.status())).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "providers", e),
    }
}

/// `POST /api/providers/toggle` —— 启用 / 停用某个 provider。
pub async fn providers_toggle(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<ToggleBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let ph = ctx.provider_host.clone();
    let key = body.key.clone();
    let enabled = body.enabled;
    match blocking(move || ph.set_enabled(&key, enabled)).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "providers", e),
    }
}

/// `POST /api/providers/options` —— 保存 provider 插件选项。
pub async fn providers_options(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<OptionsBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    if !body.options.is_object() {
        return api_error(
            StatusCode::BAD_REQUEST,
            "providers",
            "options 必须是 JSON 对象",
        );
    }
    let ph = ctx.provider_host.clone();
    let key = body.key.clone();
    let options = body.options.clone();
    match blocking(move || ph.set_options(&key, options)).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "providers", e),
    }
}

/// `POST /api/providers/login` —— 启动登录流程（浏览器 OAuth / 设备码 / 本地登录态）。
pub async fn providers_login(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<LoginBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let ph = ctx.provider_host.clone();
    let key = body.key.clone();
    let method = body.method;
    let inputs = if body.inputs.is_null() {
        json!({})
    } else {
        body.inputs.clone()
    };
    match blocking(move || ph.login_start(&key, method, inputs)).await {
        Ok(v) => Json(json!({ "ok": true, "flow": v })).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "providers", e),
    }
}

/// `GET /api/providers/login/{flow}` —— 轮询登录流程状态。
pub async fn providers_flow(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(flow): Path<String>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let ph = ctx.provider_host.clone();
    let ph2 = ctx.provider_host.clone();
    match blocking(move || ph.login_poll(&flow)).await {
        Ok(v) => {
            let status = v
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("pending")
                .to_string();
            let mut out = json!({ "ok": true, "status": status, "flow": v });
            if status == "done" {
                out["view"] = ph2.view();
            }
            Json(out).into_response()
        }
        Err(e) => api_error(StatusCode::BAD_REQUEST, "providers", e),
    }
}

/// `POST /api/providers/login/cancel` —— 取消登录流程。
pub async fn providers_login_cancel(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<FlowBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let ph = ctx.provider_host.clone();
    let flow = body.flow.clone();
    match blocking(move || ph.login_cancel(&flow)).await {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "providers", e),
    }
}

/// `POST /api/providers/token` —— 导入 API key（api 类型登录方式）。
pub async fn providers_token(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<LoginBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let ph = ctx.provider_host.clone();
    let key = body.key.clone();
    let method = body.method;
    let inputs = if body.inputs.is_null() {
        json!({})
    } else {
        body.inputs.clone()
    };
    match blocking(move || ph.token_import(&key, method, inputs)).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "providers", e),
    }
}

/// `POST /api/providers/logout` —— 退出登录并清除凭据。
pub async fn providers_logout(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<KeyBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let ph = ctx.provider_host.clone();
    let key = body.key.clone();
    match blocking(move || ph.logout(&key)).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "providers", e),
    }
}

/// `POST /api/providers/usage` —— 查询额度 / 套餐卡片。
pub async fn providers_usage(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<KeyBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let ph = ctx.provider_host.clone();
    let key = body.key.clone();
    match blocking(move || ph.usage(&key)).await {
        Ok(v) => Json(json!({ "ok": true, "card": v })).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "providers", e),
    }
}

/// `POST /api/providers/checkin` —— 每日签到 / 领取赠额。
pub async fn providers_checkin(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<KeyBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let ph = ctx.provider_host.clone();
    let key = body.key.clone();
    match blocking(move || ph.checkin(&key)).await {
        Ok(v) => Json(json!({ "ok": true, "result": v })).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "providers", e),
    }
}
