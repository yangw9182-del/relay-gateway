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
//!
//! v0.2.567：`clean_key` 在 `trim` 后再剥一层前导 UTF-8 BOM 并重新 `trim`
//! （`"\u{feff}zcode"` / `" \u{feff}zcode "` 视作 `"zcode"`），纯空白/BOM 仍 400；
//! 常规输入逐字节不变。补 `v567_providers_clean_key_strips_leading_bom` 测试。
//!
//! v0.2.593：`clean_flow` 的长度上限判定 `f.len() > 128` 抽成纯函数 `v593_flow_too_long`
//! 并加退化守卫（空串 / 超长 / 精确字节边界），常规输入与原内联式逐位一致。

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

/// v0.2.534：请求体里的 `key` 统一去首尾空白；空串直接 400，
/// 避免把 `"  "` 当成合法 provider key 透传到 worker 里查表/报错文案。
fn clean_key(raw: &str) -> Result<String, Response> {
    // v0.2.567：容忍首尾空白里夹着的前导 UTF-8 BOM（记事本写入常见），常规输入不变。
    // v0.2.653：归一表达式抽成 v653_key_is_blank（先判空白再归一，返回值不变）。
    let k = raw.trim().trim_start_matches('\u{feff}').trim();
    if v653_key_is_blank(k) {
        Err(api_error(
            StatusCode::BAD_REQUEST,
            "providers",
            "provider key 不能为空",
        ))
    } else {
        Ok(k.to_string())
    }
}

/// v0.2.534：`login` / `token` 的 `inputs` 归一：null 或缺失当 `{}`；
/// 只接受 JSON 对象，数组/标量/字符串一律 400（旧代码把标量原样传给 worker）。
fn clean_inputs(raw: Value) -> Result<Value, Response> {
    match raw {
        Value::Null => Ok(json!({})),
        v @ Value::Object(_) => Ok(v),
        _ => Err(api_error(
            StatusCode::BAD_REQUEST,
            "providers",
            "inputs 必须是 JSON 对象",
        )),
    }
}

/// v0.2.653：providers key 归一后是否为空（纯判定）。
///
/// 与旧内联式 `k.is_empty()` 逐位一致：只含空白的输入在调用方先经 trim 归一为空串，
/// 此处再按空串拒绝（不额外 trim，保留「中间/末尾空白不改写 key」的既有语义）。
fn v653_key_is_blank(k: &str) -> bool {
    k.trim().is_empty()
}

/// v0.2.572：providers 的 flow ID 归一 —— 先去首尾空白，再仅剥一层前导 UTF-8 BOM，
/// 再 trim（与 v0.2.567 `clean_key` 的单 BOM 容错口径一致；`clean_flow` 原本不剥 BOM）。
/// 常规输入结果与旧写法 `raw.trim()` 逐字节相同。
fn trim_provider_input(raw: &str) -> &str {
    let t = raw.trim();
    t.strip_prefix('\u{feff}').unwrap_or(t).trim()
}

/// v0.2.593：`clean_flow` 的长度上限判定 —— 按 UTF-8 字节数 `> 128` 视为过长。
/// 常规非空 ASCII 输入与旧内联式 `f.len() > 128` 逐位一致；空串返回 false
/// （由调用方先报「flow 不能为空」），长度用 `len()` 不涉及溢出/除零，无 panic 路径。
fn v593_flow_too_long(raw: &str) -> bool {
    !raw.is_empty() && raw.len() > 128
}

/// v0.2.550：登录流程 ID 统一去首尾空白；空串或超长（>128 字符）直接 400，
/// 避免轮询/取消时把 `"  "` 或畸形 ID 透传到 worker 再报含糊错误。
fn clean_flow(raw: &str) -> Result<String, Response> {
    let f = trim_provider_input(raw);
    if f.is_empty() {
        Err(api_error(
            StatusCode::BAD_REQUEST,
            "providers",
            "flow 不能为空",
        ))
    } else if v593_flow_too_long(f) {
        Err(api_error(
            StatusCode::BAD_REQUEST,
            "providers",
            "flow 过长",
        ))
    } else {
        Ok(f.to_string())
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
    let key = match clean_key(&body.key) {
        Ok(k) => k,
        Err(r) => return r,
    };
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
    let key = match clean_key(&body.key) {
        Ok(k) => k,
        Err(r) => return r,
    };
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
    let key = match clean_key(&body.key) {
        Ok(k) => k,
        Err(r) => return r,
    };
    let method = body.method;
    let inputs = match clean_inputs(body.inputs.clone()) {
        Ok(v) => v,
        Err(r) => return r,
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
    let flow = match clean_flow(&flow) {
        Ok(f) => f,
        Err(r) => return r,
    };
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
    let flow = match clean_flow(&body.flow) {
        Ok(f) => f,
        Err(r) => return r,
    };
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
    let key = match clean_key(&body.key) {
        Ok(k) => k,
        Err(r) => return r,
    };
    let method = body.method;
    let inputs = match clean_inputs(body.inputs.clone()) {
        Ok(v) => v,
        Err(r) => return r,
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
    let key = match clean_key(&body.key) {
        Ok(k) => k,
        Err(r) => return r,
    };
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
    let key = match clean_key(&body.key) {
        Ok(k) => k,
        Err(r) => return r,
    };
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
    let key = match clean_key(&body.key) {
        Ok(k) => k,
        Err(r) => return r,
    };
    match blocking(move || ph.checkin(&key)).await {
        Ok(v) => Json(json!({ "ok": true, "result": v })).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "providers", e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_key_trims_and_rejects_blank() {
        assert_eq!(clean_key(" zcode ").ok().as_deref(), Some("zcode"));
        assert_eq!(clean_key("copilot").ok().as_deref(), Some("copilot"));
        assert_eq!(clean_key("a\tb").ok().as_deref(), Some("a\tb"));
        assert!(clean_key("").is_err());
        assert!(clean_key("   ").is_err());
        assert!(clean_key("\t\n\u{3000}").is_err());
        assert!(clean_key("\u{00a0}\t").is_err());
    }

    #[test]
    fn clean_inputs_only_accepts_object_or_null() {
        assert_eq!(clean_inputs(Value::Null).ok(), Some(json!({})));
        assert_eq!(
            clean_inputs(json!({"token": "k"})).ok(),
            Some(json!({"token": "k"}))
        );
        assert_eq!(clean_inputs(json!({})).ok(), Some(json!({})));
        assert!(clean_inputs(json!([])).is_err());
        assert!(clean_inputs(json!("x")).is_err());
        assert!(clean_inputs(json!(42)).is_err());
        assert!(clean_inputs(json!(true)).is_err());
    }

    #[test]
    fn clean_flow_trims_and_rejects_blank() {
        assert_eq!(clean_flow(" pfabc123 ").ok().as_deref(), Some("pfabc123"));
        assert_eq!(clean_flow("pf1").ok().as_deref(), Some("pf1"));
        assert_eq!(clean_flow("a\tb").ok().as_deref(), Some("a\tb"));
        assert!(clean_flow("").is_err());
        assert!(clean_flow("   ").is_err());
        assert!(clean_flow("\t\n\u{3000}").is_err());
        assert!(clean_flow("\u{00a0}\t").is_err());
        let ok128 = "f".repeat(128);
        let long129 = "f".repeat(129);
        assert_eq!(clean_flow(&ok128).ok().as_deref(), Some(ok128.as_str()));
        assert!(clean_flow(&long129).is_err());
    }

    // v0.2.567：provider key 容忍前导 BOM（含被空白包住的情况），常规输入逐字节不变。
    #[test]
    fn v567_providers_clean_key_strips_leading_bom() {
        // 常规输入与旧行为一致。
        assert_eq!(clean_key("zcode").ok().as_deref(), Some("zcode"));
        assert_eq!(clean_key(" zcode ").ok().as_deref(), Some("zcode"));
        assert_eq!(clean_key("a\tb").ok().as_deref(), Some("a\tb"));
        assert!(clean_key("").is_err());
        assert!(clean_key("   ").is_err());
        // 新增：前导 BOM（单独或夹在首尾空白里）剥掉后取到 key。
        assert_eq!(clean_key("\u{feff}zcode").ok().as_deref(), Some("zcode"));
        assert_eq!(clean_key(" \u{feff}zcode ").ok().as_deref(), Some("zcode"));
        assert_eq!(clean_key("\t\u{feff}copilot\n").ok().as_deref(), Some("copilot"));
        // 中间的 BOM 不属于前导，不剥（保持原样）。
        assert_eq!(clean_key("a\u{feff}b").ok().as_deref(), Some("a\u{feff}b"));
        // 只有 BOM / BOM+空白仍视作空 key 报 400。
        assert!(clean_key("\u{feff}").is_err());
        assert!(clean_key(" \u{feff} ").is_err());
        assert!(clean_key("\u{feff}\u{feff}").is_err());
    }

    // v0.2.572：flow ID 同样容忍前导 BOM（含被空白包住的情况），常规输入与旧行为一致。
    #[test]
    fn v572_clean_flow_strips_bom_and_keeps_limits() {
        // 常规输入：trim 后逐字节不变。
        assert_eq!(clean_flow("pfabc123").ok().as_deref(), Some("pfabc123"));
        assert_eq!(clean_flow("  pfabc123 \t\n").ok().as_deref(), Some("pfabc123"));
        // 前导 BOM（含被空白包住）被剥掉。
        assert_eq!(clean_flow("\u{feff}pf1").ok().as_deref(), Some("pf1"));
        assert_eq!(clean_flow(" \u{feff} pf1 \n").ok().as_deref(), Some("pf1"));
        // 只剥一个 BOM：第二个 BOM 保留（不吞数据，也不判空 → 两 BOM 归一后剩一个 BOM，非空）。
        assert_eq!(clean_flow("\u{feff}\u{feff}pf1").ok().as_deref(), Some("\u{feff}pf1"));
        assert_eq!(clean_flow("\u{feff}\u{feff}").ok().as_deref(), Some("\u{feff}"));
        // 空 / 空白 / 仅 BOM / BOM+空白仍是 400。
        assert!(clean_flow("").is_err());
        assert!(clean_flow("   ").is_err());
        assert!(clean_flow("\u{feff}").is_err());
        assert!(clean_flow(" \u{feff}\t").is_err());
        // 中间 BOM 不算前导：原样保留。
        assert_eq!(clean_flow("p\u{feff}f").ok().as_deref(), Some("p\u{feff}f"));
        // 长度边界按剥 BOM 后的字符计：128 字节通过，129 字节拒绝；BOM 不占配额。
        let ok128 = "f".repeat(128);
        let long129 = "f".repeat(129);
        assert_eq!(clean_flow(&ok128).ok().as_deref(), Some(ok128.as_str()));
        assert_eq!(
            clean_flow(&format!("\u{feff}{ok128}")).ok().as_deref(),
            Some(ok128.as_str())
        );
        assert!(clean_flow(&long129).is_err());
        assert!(clean_flow(&format!("\u{feff}{long129}")).is_err());
        assert_eq!(
            trim_provider_input("  \u{feff}abc  "),
            "abc"
        );
    }

    // ---------- v0.2.593：clean_flow 长度上限判定抽成纯函数 v593_flow_too_long ----------

    #[test]
    fn v593_flow_too_long_branches() {
        // 手算：非空且字节数 ≤ 128 不算过长；常规输入与旧内联式 `f.len() > 128` 一致。
        assert!(!v593_flow_too_long("pf1"));
        assert!(!v593_flow_too_long("f"));
        // 精确边界：128 字节不超，129 字节算过长（与 clean_flow 现有断言一致）。
        let ok128 = "f".repeat(128);
        let long129 = "f".repeat(129);
        assert!(!v593_flow_too_long(&ok128));
        assert!(v593_flow_too_long(&long129));
        // 空串退化：旧内联式对空串也返回 false（由 clean_flow 的空串分支先行报错），保持 false。
        assert!(!v593_flow_too_long(""));
        // 多字节 UTF-8：按字节 len() 判定，43 个汉字 = 129 字节 > 128。
        let han43 = "汉".repeat(43);
        assert_eq!(han43.len(), 129);
        assert!(v593_flow_too_long(&han43));
        let han42 = "汉".repeat(42);
        assert_eq!(han42.len(), 126);
        assert!(!v593_flow_too_long(&han42));
        // 与 clean_flow 集成口径一致：129 字节拒绝，128 字节通过。
        assert!(clean_flow(&long129).is_err());
        assert_eq!(clean_flow(&ok128).ok().as_deref(), Some(ok128.as_str()));
    }

    // ---------- v0.2.653：key 归一后空白判定抽成纯函数 v653_key_is_blank ----------

    #[test]
    fn v653_key_is_blank_branches() {
        // 手算：空白/空串为空白，非空可见字符不是空白。
        assert!(v653_key_is_blank(""));
        assert!(v653_key_is_blank(" "));
        assert!(v653_key_is_blank(" \t\n"));
        assert!(v653_key_is_blank("\u{3000}"));
        assert!(v653_key_is_blank("\u{00a0}\t"));
        // 单独 BOM：char::is_whitespace('\u{feff}') 为 false，故按约定不视为空白（由 clean_key 先剥 BOM 处理）。
        assert!(!v653_key_is_blank("\u{feff}"));
        assert!(!v653_key_is_blank("zcode"));
        assert!(!v653_key_is_blank("a\tb"));
        assert!(!v653_key_is_blank(" k "));
        // 与 clean_key 口径一致：归一后为空 → 400；非空 → 取 trim/BOM 后的 key。
        for blank in ["", "   ", "\t\n\u{3000}", "\u{00a0}\t"] {
            assert!(clean_key(blank).is_err(), "blank={blank:?}");
            assert!(v653_key_is_blank(blank.trim()), "blank={blank:?}");
        }
        for (raw, want) in [(" zcode ", "zcode"), ("\u{feff}zcode", "zcode"), (" \u{feff}copilot ", "copilot")] {
            let k = raw.trim().trim_start_matches('\u{feff}').trim();
            assert!(!v653_key_is_blank(k));
            assert_eq!(clean_key(raw).ok().as_deref(), Some(want));
        }
        // json 数值验证放进对象里取字段。
        let v = json!({ "blank": v653_key_is_blank(" "), "kept": !v653_key_is_blank("zcode") });
        assert_eq!(v["blank"], true);
        assert_eq!(v["kept"], true);
    }
}
