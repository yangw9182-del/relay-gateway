//! WorkBuddy（CN 与海外版 Intl）OAuth 登录、桌面凭证导入与 3-铁律反代引擎（纯 Rust）。
//!
//! 仅在启用 `workbuddy` / `workbuddy_intl` 池或用户主动登录/导入时加载。
//!
//! v0.2.590：SSE 聚合的 `tool_calls[].index` 归一抽成纯函数 `v590_workbuddy_tool_index`：
//! 缺失 / 非无符号整数 / 超出 usize 范围时回落数组下标，常规 `index` 与旧内联写法逐值一致。
//!
//! v0.2.650：授权地址非法字符扫描 `s.chars().any(|c| c.is_whitespace() || c == '\u{fffd}' || c.is_control())`
//! 抽成纯函数 `v650_auth_url_has_bad_char`，常规授权地址逐值不变。
//!
//! v0.2.666：登录/刷新错误结构化（`[fatal]` / `[retryable]` + 业务 code/message，12153 等致命码）、
//! 按上游 `expiresIn` 回传过期秒数（缺省 3600s），OAuth/刷新统一浏览器请求头（聊天 3 铁律头不变）。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const WB_CN_BASE: &str = "https://copilot.tencent.com";
pub const WB_CN_ORIGIN: &str = "https://www.workbuddy.cn";
pub const WB_CN_PLATFORM: &str = "workbuddy";
pub const WB_CN_UA: &str = "CLI/2.63.2 CodeBuddy/2.63.2";

pub const WB_INTL_BASE: &str = "https://www.workbuddy.ai";
pub const WB_INTL_ORIGIN: &str = "https://www.workbuddy.ai";
pub const WB_INTL_PLATFORM: &str = "workbuddy-ai";
pub const WB_INTL_UA: &str = "WorkBuddy/5.8.4 WorkBuddy AI/5.8.4";

pub const WB_REFRESH_URL: &str = "https://www.codebuddy.cn/v2/plugin/auth/token/refresh";
/// v0.2.666：上游未返回 expiresIn 时的保守过期秒数（1800-3600 区间取上限）。
pub const WB_DEFAULT_EXPIRES_IN: u64 = 3600;
/// v0.2.666：OAuth/刷新请求统一使用的桌面浏览器 UA（聊天 3 铁律头仍使用 region.user_agent()）。
pub const WB_AUTH_BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkBuddyRegion {
    Cn,
    Intl,
}

impl WorkBuddyRegion {
    pub fn api_base(self) -> &'static str {
        match self {
            Self::Cn => WB_CN_BASE,
            Self::Intl => WB_INTL_BASE,
        }
    }

    pub fn origin(self) -> &'static str {
        match self {
            Self::Cn => WB_CN_ORIGIN,
            Self::Intl => WB_INTL_ORIGIN,
        }
    }

    pub fn platform(self) -> &'static str {
        match self {
            Self::Cn => WB_CN_PLATFORM,
            Self::Intl => WB_INTL_PLATFORM,
        }
    }

    pub fn user_agent(self) -> &'static str {
        match self {
            Self::Cn => WB_CN_UA,
            Self::Intl => WB_INTL_UA,
        }
    }
}

pub fn workbuddy_builtin_models() -> &'static [&'static str] {
    &[
        "glm-4.7",
        "glm-5.0-turbo-ioa",
        "minimax-m2.5-ioa",
        "deepseek-v3.2",
        "kimi-k2.5-ioa",
        "qwen3.5-plus",
        "claude-sonnet-4",
    ]
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkBuddyDesktopAuth {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub user_id: Option<String>,
    pub enterprise_id: Option<String>,
    pub domain: Option<String>,
    pub label: String,
    /// v0.2.666：上游 token 响应里的 expiresIn/expires_in（秒），缺失为 None。
    #[serde(default)]
    pub expires_in: Option<u64>,
}

fn desktop_info_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(local) = dirs::data_local_dir() {
        out.push(
            local
                .join("CodeBuddyExtension")
                .join("Data")
                .join("Public")
                .join("auth")
                .join("workbuddy-desktop.info"),
        );
        out.push(
            local
                .join("WorkBuddy")
                .join("Data")
                .join("Public")
                .join("auth")
                .join("workbuddy-desktop.info"),
        );
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let p = PathBuf::from(local)
            .join("CodeBuddyExtension")
            .join("Data")
            .join("Public")
            .join("auth")
            .join("workbuddy-desktop.info");
        if !out.contains(&p) {
            out.push(p);
        }
    }
    if let Some(home) = dirs::home_dir() {
        out.push(home.join(".codebuddy").join("auth.json"));
    }
    out
}

pub fn import_local_workbuddy() -> Result<WorkBuddyDesktopAuth, String> {
    import_workbuddy_from_paths(&desktop_info_candidates())
}

pub fn import_workbuddy_from_paths(paths: &[PathBuf]) -> Result<WorkBuddyDesktopAuth, String> {
    for p in paths {
        if !p.is_file() {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(p) else {
            continue;
        };
        // v0.2.550：Windows 记事本/编辑器可能给 .info / auth.json 写入 UTF-8 BOM，
        // 先剥掉再解析；无 BOM 时逐位不变，避免带 BOM 的合法凭证被静默跳过。
        let Ok(v) = serde_json::from_str::<Value>(raw.strip_prefix('\u{feff}').unwrap_or(raw.as_str())) else {
            continue;
        };
        let Some(at) = pick_str(&v, &["accessToken", "access_token", "token"]) else {
            continue;
        };
        let rt = pick_str(&v, &["refreshToken", "refresh_token"]);
        let uid = pick_str(&v, &["uid", "userId", "user_id"]);
        let eid = pick_str(&v, &["enterpriseId", "enterprise_id"]);
        let domain = pick_str(&v, &["domain", "host"]);
        let label = pick_str(&v, &["userName", "nickName", "nickname", "email"])
            .or_else(|| uid.clone())
            .unwrap_or_else(|| "WorkBuddy Desktop".into());
        return Ok(WorkBuddyDesktopAuth {
            access_token: at,
            refresh_token: rt,
            user_id: uid,
            enterprise_id: eid,
            domain,
            label,
            expires_in: v666_parse_expires_in(&v),
        });
    }
    Err("本机未找到已登录的 WorkBuddy / CodeBuddy 桌面凭证".into())
}

fn pick_str(v: &Value, keys: &[&str]) -> Option<String> {
    match v {
        Value::Object(m) => {
            for want in keys {
                if let Some(s) = m.get(*want).and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty()) {
                    return Some(s.to_string());
                }
            }
            for child in m.values() {
                if let Some(s) = pick_str(child, keys) {
                    return Some(s);
                }
            }
            None
        }
        Value::Array(arr) => arr.iter().find_map(|x| pick_str(x, keys)),
        _ => None,
    }
}

/// v0.2.666：从 JSON 中解析 expiresIn / expires_in（兼容驼峰、下划线与数字字符串）。
/// 仅接受 > 0 的秒数；缺失 / 0 / 负数 / 非法值返回 None，由调用方套用保守默认值。
pub fn v666_parse_expires_in(v: &Value) -> Option<u64> {
    const KEYS: [&str; 4] = ["expiresIn", "expires_in", "expiresInSeconds", "expires_in_seconds"];
    for key in KEYS {
        let Some(raw) = v.get(key) else {
            continue;
        };
        let parsed = raw.as_u64().or_else(|| {
            raw.as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|s| s.parse::<u64>().ok())
        });
        if let Some(n) = parsed.filter(|n| *n > 0) {
            return Some(n);
        }
    }
    None
}

/// v0.2.666：OAuth 登录 / 轮询 / 刷新统一的浏览器请求头（贴近官方桌面端）。
/// 不含任何 token；聊天请求的 3 铁律头仍由 `build_wb_chat_headers` 单独构造（绝不带 X-Refresh-Token）。
pub fn v666_wb_auth_headers(region: WorkBuddyRegion) -> Vec<(&'static str, String)> {
    vec![
        ("user-agent", WB_AUTH_BROWSER_UA.to_string()),
        ("accept", "application/json, text/plain, */*".to_string()),
        ("accept-language", "zh-CN,zh;q=0.9,en;q=0.8".to_string()),
        ("origin", region.origin().to_string()),
        ("referer", format!("{}/", region.origin())),
        (
            "sec-ch-ua",
            "\"Chromium\";v=\"147\", \"Not.A/Brand\";v=\"24\", \"Google Chrome\";v=\"147\"".to_string(),
        ),
        ("sec-ch-ua-mobile", "?0".to_string()),
        ("sec-ch-ua-platform", "\"Windows\"".to_string()),
    ]
}

fn v666_wb_code(v: &Value) -> Option<i64> {
    for ptr in ["/code", "/errcode", "/errCode", "/data/code", "/error/code"] {
        let Some(raw) = v.pointer(ptr) else {
            continue;
        };
        if let Some(n) = raw.as_i64() {
            return Some(n);
        }
        if let Some(s) = raw.as_str().map(str::trim).filter(|s| !s.is_empty()) {
            if let Ok(n) = s.parse::<i64>() {
                return Some(n);
            }
        }
    }
    None
}

fn v666_wb_message(v: &Value) -> String {
    for ptr in [
        "/message",
        "/msg",
        "/error_description",
        "/error",
        "/error_msg",
        "/errMsg",
        "/data/message",
        "/data/msg",
    ] {
        if let Some(s) = v
            .pointer(ptr)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return s.to_string();
        }
    }
    String::new()
}

/// v0.2.666：WorkBuddy 业务错误是否属于 refresh_token 不可恢复（fatal）类。
/// 12153 / invalid_grant / revoked / refresh token invalid / expired 判致命；其余（网络/5xx/限流）可重试。
pub fn v666_wb_refresh_is_fatal(code: Option<i64>, message: &str) -> bool {
    if matches!(code, Some(12153)) {
        return true;
    }
    let lower = message.to_ascii_lowercase();
    for needle in [
        "invalid_grant",
        "invalid_token",
        "expired_token",
        "token_expired",
        "refresh_token_expired",
        "invalid token",
        "token invalid",
        "access_denied",
        "invalid refresh token",
        "refresh token invalid",
        "refresh_token invalid",
        "refresh token expired",
        "refresh_token expired",
        "revoked",
        "已失效",
        "已过期",
        "已被撤销",
        // v0.2.671：与 subscriptions.rs 致命词表对齐（401 文案 / 本地缺 refresh_token 提示）。
        "unauthorized",
        "缺少 refresh_token",
        "未携带 refresh_token",
        // v0.2.672：与 subscriptions.rs 的设备凭据致命词对齐。
        "设备凭据",
        "devicecredential",
        "device_credential",
        "device credential",
    ] {
        if lower.contains(needle) {
            return true;
        }
    }
    false
}

/// v0.2.666：解析刷新响应为可判定的结果。
/// - 成功：`Ok((access_token, new_refresh_token, expires_in))`
/// - 失败：`Err("[fatal] ...")`（需重新登录）或 `Err("[retryable] ...")`（网络/5xx/临时错误）
/// 文本包含 `[fatal]` / `[retryable]` 标记、HTTP 状态、业务 code 与 message，供上层
/// `refresh_error_is_fatal` 结构化判定，不再依赖裸子串猜测。
pub fn v666_wb_refresh_result(
    status: u16,
    v: &Value,
) -> Result<(String, Option<String>, Option<u64>), String> {
    let data = v.get("data").unwrap_or(v);
    let code = v666_wb_code(v);
    let msg = v666_wb_message(v);
    let status_ok = (200..300).contains(&status);
    let business_bad = code.is_some_and(|c| c != 0 && c != 200);
    let err_field = v
        .get("error")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("");
    // v0.2.674：2xx 带 token 但显式 error 字段或致命文案时同样不能当成功
    //（与 v0.2.673 轮询判定对齐，避免 200 残留 token 掩盖 access_denied 等失败回包）。
    let fatal_msg = status < 500
        && (v666_wb_refresh_is_fatal(None, &msg) || v666_wb_refresh_is_fatal(None, err_field));
    // v0.2.666：5xx 优先归为可重试（网络/上游临时故障），仅 12153 业务码例外；
    // 其余 2xx/4xx 业务错误按 code/message 判定 fatal。
    let fatal = matches!(code, Some(12153)) || status == 401 || status == 403 || fatal_msg;
    if !status_ok || business_bad || !err_field.is_empty() || fatal_msg {
        let tag = if fatal { "fatal" } else { "retryable" };
        // v0.2.675：错误详情统一裁剪到 240 字符，避免超长上游 message 写进账号状态。
        let detail: String = if !msg.is_empty() {
            msg.chars().take(240).collect()
        } else if !err_field.is_empty() {
            err_field.chars().take(240).collect()
        } else {
            v.to_string().chars().take(200).collect::<String>()
        };
        return Err(format!(
            "WorkBuddy 刷新失败 ({status}, [{tag}], code={}): {detail}",
            code.map(|c| c.to_string()).unwrap_or_else(|| "none".to_string())
        ));
    }
    let Some(at) = pick_str(data, &["accessToken", "access_token", "token"]) else {
        let tag = if v666_wb_refresh_is_fatal(code, &msg) {
            "fatal"
        } else {
            "retryable"
        };
        let detail: String = if msg.is_empty() {
            format!("缺少 accessToken: {}", v.to_string().chars().take(200).collect::<String>())
        } else {
            // v0.2.675：同错误裁剪口径（240 字符）。
            msg.chars().take(240).collect()
        };
        return Err(format!(
            "WorkBuddy 刷新失败 ({status}, [{tag}], code={}): {detail}",
            code.map(|c| c.to_string()).unwrap_or_else(|| "none".to_string())
        ));
    };
    let new_rt = pick_str(data, &["refreshToken", "refresh_token"]);
    let exp = v666_parse_expires_in(data).or_else(|| v666_parse_expires_in(v));
    Ok((at, new_rt, exp))
}

/// v0.2.666：OAuth 轮询响应的显式错误判定（纯函数）。
/// 返回 `Some(错误文本)` 表示网络/5xx 或业务错误（fatal/retryable 已标注）；
/// 返回 `None` 表示仍在等待授权或已拿到 token。常见 pending 文案不误判为失败。
pub fn v666_wb_poll_error(status: u16, v: &Value) -> Option<String> {
    let data = v.get("data").unwrap_or(v);
    let status_ok = (200..300).contains(&status);
    let has_token = pick_str(data, &["accessToken", "access_token", "token"]).is_some();
    let code = v666_wb_code(v);
    let msg = v666_wb_message(v);
    let lower = msg.to_ascii_lowercase();
    let err_field = v
        .get("error")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("");
    let err_lower = err_field.to_ascii_lowercase();
    let code_bad = code.is_some_and(|c| c != 0 && c != 200);
    // v0.2.668：显式致命业务码/错误字段优先于 pending 文案判定，
    // 避免如 `code=12153` 且文案含「未授权」时被当成仍在等待扫码而吞掉错误。
    // v0.2.671：`error` 字段与 message 共用同一张致命关键词表（token_expired / refresh_token_expired /
    // revoked / unauthorized 等），避免 200 回包只在 error 字段带致命词时被当成可重试继续等待；
    // 5xx 仍优先归 retryable（与 v0.2.666 语义一致）。
    let fatal_early = matches!(code, Some(12153))
        || (status < 500
            && (v666_wb_refresh_is_fatal(None, &err_field)
                || v666_wb_refresh_is_fatal(None, &msg)));
    // v0.2.672：仅 2xx 响应里的 token 才算授权成功；非 2xx（401/403/5xx/4xx）
    // 即使响应体残留 token 键也不能短路成 pending/成功，必须交给下面的错误分类。
    // v0.2.673：2xx 带 token 也要求业务码正常、无 error 字段且无致命词，避免 200 残留 token
    // 掩盖 code=12153 / access_denied 等失败回包。
    if has_token && status_ok && !code_bad && err_field.is_empty() && !fatal_early {
        return None;
    }
    let pending_status = (200..300).contains(&status) || status == 404;
    // v0.2.669：标准 OAuth 设备流把 pending 状态放在 `error` 字段（如 `authorization_pending` /
    // `slow_down`）且可能没有 message；旧逻辑只检查 message，导致把仍在等待授权的响应当成
    // retryable 错误并中止登录轮询。致命 error 字段已由 fatal_early 优先拦下。
    const PENDING_WORDS: [&str; 10] = [
        "pending",
        "waiting",
        "not scan",
        "not_scan",
        "slow_down",
        "authorization_pending",
        "未扫码",
        "未授权",
        "等待",
        "授权中",
    ];
    if pending_status
        && !fatal_early
        && (PENDING_WORDS.iter().any(|p| lower.contains(p))
            || PENDING_WORDS.iter().any(|p| err_lower.contains(p)))
    {
        return None;
    }
    let status_bad = !(200..300).contains(&status);
    let explicit = code_bad
        || !err_field.is_empty()
        || !msg.is_empty()
        || status >= 500
        || status == 401
        || status == 403
        || (has_token && !status_ok);
    if !explicit {
        return None;
    }
    let fatal = fatal_early || status == 401 || status == 403;
    let tag = if fatal { "fatal" } else { "retryable" };
    // v0.2.675：错误详情统一裁剪到 240 字符。
    let detail: String = if !msg.is_empty() {
        msg.chars().take(240).collect()
    } else if !err_field.is_empty() {
        err_field.chars().take(240).collect()
    } else if status_bad {
        format!("HTTP {status}")
    } else {
        v.to_string().chars().take(200).collect::<String>()
    };
    Some(format!(
        "WorkBuddy token 轮询失败 ({status}, [{tag}], code={}): {detail}",
        code.map(|c| c.to_string()).unwrap_or_else(|| "none".to_string())
    ))
}

/// 发起 WorkBuddy 浏览器 OAuth 登录：`POST {base}/v2/plugin/auth/state?platform={platform}`。
pub async fn start_workbuddy_oauth(
    http: &reqwest::Client,
    region: WorkBuddyRegion,
) -> Result<(String, String), String> {
    let url = format!("{}/v2/plugin/auth/state?platform={}", region.api_base(), region.platform());
    let mut req = http.post(&url).header("content-type", "application/json");
    for (k, val) in v666_wb_auth_headers(region) {
        req = req.header(k, val);
    }
    let resp = req
        .body("{}")
        .send()
        .await
        .map_err(|e| format!("发起 WorkBuddy 登录失败: {e}"))?;
    let status = resp.status();
    let v: Value = resp
        .json()
        .await
        .map_err(|e| format!("WorkBuddy auth/state 响应解析失败 ({status}): {e}"))?;
    let data = v.get("data").unwrap_or(&v);
    let state = pick_str(data, &["state"]).ok_or_else(|| format!("缺少 state: {v}"))?;
    let fallback = format!("{}/login?state={state}&platform={}", region.origin(), region.platform());
    // v0.2.634：上游 authUrl 做协议/实体校验，异常值（非 http(s)、空、含空白、U+FFFD、`&amp;`）
    // 回退到本地按 state 拼出的默认登录地址，避免把坏链接交给系统浏览器打出乱码页。
    let auth_url = pick_str(data, &["authUrl", "url", "loginUrl"])
        .filter(|u| v634_auth_url_ok(u))
        .unwrap_or(fallback);
    Ok((state, auth_url))
}

/// v0.2.650：授权地址是否含非法字符（空白 / U+FFFD 替换符 / 控制字符）—— 抽成纯函数。
/// 与旧内联闭包 `s.chars().any(|c| c.is_whitespace() || c == '\u{fffd}' || c.is_control())`
/// 对任意字符串逐字符一致；空串无字符返回 false。
pub fn v650_auth_url_has_bad_char(s: &str) -> bool {
    s.chars().any(|c| c.is_whitespace() || c == '\u{fffd}' || c.is_control())
}

/// v0.2.634：WorkBuddy 服务端返回的授权地址是否可直接交给系统浏览器打开。
fn v634_auth_url_ok(u: &str) -> bool {
    let s = u.trim();
    if !(s.starts_with("http://") || s.starts_with("https://")) {
        return false;
    }
    if s.len() < 12 || v650_auth_url_has_bad_char(s) {
        return false;
    }
    !s.contains("&amp;")
}

/// 轮询一次 WorkBuddy 登录状态；`Ok(None)` 表示用户尚未在浏览器完成授权。
pub async fn poll_workbuddy_oauth_once(
    http: &reqwest::Client,
    region: WorkBuddyRegion,
    state: &str,
) -> Result<Option<WorkBuddyDesktopAuth>, String> {
    let tok_url = format!("{}/v2/plugin/auth/token?state={state}", region.api_base());
    let mut req = http.get(&tok_url);
    for (k, val) in v666_wb_auth_headers(region) {
        req = req.header(k, val);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("[retryable] 轮询 WorkBuddy token 失败: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("[retryable] 读取 WorkBuddy token 响应失败 ({status}): {e}"))?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|e| format!("[retryable] 解析 token 失败 ({status}): {e}"))?;
    if let Some(err) = v666_wb_poll_error(status, &v) {
        return Err(err);
    }
    let data = v.get("data").unwrap_or(&v);
    let Some(at) = pick_str(data, &["accessToken", "access_token", "token"]) else {
        return Ok(None);
    };
    let rt = pick_str(data, &["refreshToken", "refresh_token"]);
    let uid = pick_str(data, &["uid", "userId", "user_id"]);
    let eid = pick_str(data, &["enterpriseId", "enterprise_id"]);
    let domain = pick_str(data, &["domain"]);
    let expires_in = v666_parse_expires_in(data).or_else(|| v666_parse_expires_in(&v));
    let mut label = pick_str(data, &["userName", "nickname", "email"])
        .or_else(|| uid.clone())
        .unwrap_or_else(|| "WorkBuddy OAuth".into());

    // 补充查询 account 昵称/企业域
    let acc_url = format!("{}/v2/plugin/login/account?state={state}", region.api_base());
    let mut acc_req = http
        .get(&acc_url)
        .header("authorization", format!("Bearer {at}"));
    for (k, val) in v666_wb_auth_headers(region) {
        acc_req = acc_req.header(k, val);
    }
    if let Ok(r) = acc_req.send().await {
        if let Ok(av) = r.json::<Value>().await {
            if let Some(nick) = pick_str(&av, &["nickname", "userName", "email"]) {
                label = nick;
            }
        }
    }

    Ok(Some(WorkBuddyDesktopAuth {
        access_token: at,
        refresh_token: rt,
        user_id: uid,
        enterprise_id: eid,
        domain,
        label,
        expires_in,
    }))
}

/// v0.2.666：刷新 WorkBuddy token，返回 `(access_token, new_refresh_token, expires_in)`。
/// 失败文本始终带 `[fatal]` / `[retryable]` 结构化标记（见 `v666_wb_refresh_result`）。
pub async fn refresh_workbuddy_token(
    http: &reqwest::Client,
    region: WorkBuddyRegion,
    refresh_token: &str,
) -> Result<(String, Option<String>, Option<u64>), String> {
    let url = match region {
        WorkBuddyRegion::Cn => WB_REFRESH_URL.to_string(),
        WorkBuddyRegion::Intl => format!("{}/v2/plugin/auth/token/refresh", region.api_base()),
    };
    let mut req = http
        .post(&url)
        .header("content-type", "application/json")
        .header("x-auth-refresh-source", "workbuddy")
        .header("x-refresh-token", refresh_token);
    for (k, val) in v666_wb_auth_headers(region) {
        req = req.header(k, val);
    }
    let resp = req
        .body("{}")
        .send()
        .await
        .map_err(|e| format!("[retryable] WorkBuddy 刷新令牌网络错误: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("[retryable] 读取 WorkBuddy 刷新响应失败 ({status}): {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| {
        let tag = if status == 401 || status == 403 { "fatal" } else { "retryable" };
        format!(
            "WorkBuddy 刷新响应解析失败 ({status}, [{tag}]): {e}; body={}",
            text.chars().take(200).collect::<String>()
        )
    })?;
    v666_wb_refresh_result(status, &v)
}

/// 构造 WorkBuddy 上游 3 铁律请求头（绝不携带 `X-Refresh-Token`）。
pub fn build_wb_chat_headers(
    region: WorkBuddyRegion,
    access_token: &str,
    user_id: Option<&str>,
    enterprise_id: Option<&str>,
    domain: Option<&str>,
) -> Vec<(&'static str, String)> {
    let mut h = vec![
        ("content-type", "application/json".to_string()),
        ("authorization", format!("Bearer {access_token}")),
        ("user-agent", region.user_agent().to_string()),
        ("origin", region.origin().to_string()),
        ("referer", format!("{}/", region.origin())),
    ];
    match user_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(u) => h.push(("x-user-id", u.to_string())),
        None => h.push(("x-no-user-id", "1".to_string())),
    }
    match enterprise_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(e) => h.push(("x-enterprise-id", e.to_string())),
        None => h.push(("x-no-enterprise-id", "1".to_string())),
    }
    match domain.map(str::trim).filter(|s| !s.is_empty()) {
        Some(d) => h.push(("x-domain", d.to_string())),
        None => h.push(("x-no-department-info", "1".to_string())),
    }
    h
}

/// 客户端 harness 指纹脱敏（用于 WorkBuddy / Trae / Antigravity），防止上游拒收第三方客户端身份特征。
pub fn sanitize_harness_text(s: &str) -> String {
    crate::harness_sanitize::sanitize_text_seeded(s, 0, false)
}

/// v0.2.547：剥掉 WorkBuddy 显式前缀 `wb-intl/` / `wb/`（先去首尾空白；ASCII 大小写
/// 不敏感，与 `subscriptions::EXPLICIT_SUB_PREFIXES` 同口径）。无前缀原样（仅 trim）返回。
/// 切片偏移落在纯 ASCII 前缀字节上，不会切开多字节字符。
pub(crate) fn strip_wb_model_prefix(m: &str) -> &str {
    let t = m.trim();
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("wb-intl/") {
        &t["wb-intl/".len()..]
    } else if lower.starts_with("wb/") {
        &t["wb/".len()..]
    } else {
        t
    }
}

/// 构造 WorkBuddy 上游请求体（带防风控全量清洗、工具别名与上下文裁剪）。
pub fn prepare_wb_chat_body_ext(
    openai_body: &Value,
    account_seed: u64,
    aggressive: bool,
    rename_tools: bool,
) -> (Value, crate::harness_sanitize::ToolAliasReverse) {
    let mut out = openai_body.clone();
    let rev = crate::harness_sanitize::sanitize_openai_payload(&mut out, account_seed, aggressive, rename_tools);
    let is_max = out
        .get("model")
        .and_then(Value::as_str)
        .is_some_and(|m| m.trim().ends_with("-max"));
    if !is_max {
        crate::harness_sanitize::trim_context_window(&mut out, 480_000);
    }
    if let Some(obj) = out.as_object_mut() {
        if let Some(m) = obj.get("model").and_then(|v| v.as_str()).map(str::to_string) {
            let clean = strip_wb_model_prefix(&m);
            obj.insert("model".into(), json!(clean));
        }
        obj.insert("stream".into(), json!(true));
        if let Some(tc) = obj.get("tool_choice").cloned() {
            if let Value::Object(m) = tc {
                let name = m
                    .get("function")
                    .and_then(|f| f.get("name"))
                    .or_else(|| m.get("name"))
                    .or_else(|| m.get("type"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("auto");
                obj.insert("tool_choice".into(), json!(name));
            }
        }
    }
    (out, rev)
}

/// 构造 WorkBuddy 上游请求体：强制 `stream: true`、字符串化对象态 `tool_choice`、清洗客户端指纹。
pub fn prepare_wb_chat_body(openai_body: &Value) -> Value {
    prepare_wb_chat_body_ext(openai_body, 0, false, false).0
}

/// v0.2.590：工具调用槽位下标归一 —— `index` 为可用无符号整数时取之，否则回落数组下标。
/// 常规 `Some(0)` / `Some(2)` 与旧写法 `.and_then(as_u64).and_then(usize::try_from).unwrap_or(fallback_i)` 逐值一致；
/// 负数 / 小数 / 字符串 / 极大值（u64::MAX）走回落分支，不截断、不重复占槽。
fn v590_workbuddy_tool_index(raw: Option<u64>, fallback_i: usize) -> usize {
    match raw {
        Some(v) => usize::try_from(v).unwrap_or(fallback_i),
        None => fallback_i,
    }
}

/// 将标准 OpenAI SSE 响应聚合为单个非流式 `chat.completion` JSON（供 WorkBuddy/Copilot 等强制 SSE 上游服务非流式客户端）。
pub fn aggregate_openai_sse(raw_sse: &str, model_hint: &str) -> Value {
    let mut id = String::from("chatcmpl-wb");
    let mut model = model_hint.to_string();
    let mut content = String::new();
    let mut reasoning = String::new();
    let mut finish_reason = String::from("stop");
    let mut usage: Option<Value> = None;
    let mut tool_calls: std::collections::BTreeMap<usize, Value> = std::collections::BTreeMap::new();

    for line in raw_sse.lines() {
        let l = line.trim();
        let Some(data) = l.strip_prefix("data:").map(str::trim) else {
            continue;
        };
        if data.is_empty() || data == "[DONE]" {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if let Some(s) = v.get("id").and_then(|x| x.as_str()).filter(|s| !s.is_empty()) {
            id = s.to_string();
        }
        if let Some(s) = v.get("model").and_then(|x| x.as_str()).filter(|s| !s.is_empty()) {
            model = s.to_string();
        }
        if let Some(u) = v.get("usage").filter(|u| !u.is_null()) {
            usage = Some(u.clone());
        }
        let Some(choice) = v.pointer("/choices/0") else {
            continue;
        };
        if let Some(fr) = choice.get("finish_reason").and_then(|x| x.as_str()).filter(|s| !s.is_empty()) {
            finish_reason = fr.to_string();
        }
        let delta = choice.get("delta").unwrap_or(&Value::Null);
        if let Some(c) = delta.get("content").and_then(|x| x.as_str()) {
            content.push_str(c);
        }
        if let Some(r) = delta.get("reasoning_content").and_then(|x| x.as_str()) {
            reasoning.push_str(r);
        }
        if let Some(Value::Array(tcs)) = delta.get("tool_calls") {
            for (fallback_i, tc) in tcs.iter().enumerate() {
                // v0.2.533：`index` 缺失或类型不对时回落到本条数组下标；`index` 超过 usize
                // 可表示范围时同样回落，避免 32 位目标截断成重复的 tool_call 槽位。
                // v0.2.590：下标归一改走纯函数 v590_workbuddy_tool_index。
                let idx = v590_workbuddy_tool_index(
                    tc.get("index").and_then(|x| x.as_u64()),
                    fallback_i,
                );
                let entry = tool_calls.entry(idx).or_insert_with(|| {
                    json!({
                        "id": "",
                        "type": "function",
                        "function": {"name": "", "arguments": ""}
                    })
                });
                if let Some(tid) = tc.get("id").and_then(|x| x.as_str()).filter(|s| !s.is_empty()) {
                    entry["id"] = json!(tid);
                }
                if let Some(name) = tc.pointer("/function/name").and_then(|x| x.as_str()).filter(|s| !s.is_empty()) {
                    entry["function"]["name"] = json!(name);
                }
                if let Some(args) = tc.pointer("/function/arguments").and_then(|x| x.as_str()) {
                    let prev = entry["function"]["arguments"].as_str().unwrap_or("");
                    entry["function"]["arguments"] = json!(format!("{prev}{args}"));
                }
            }
        }
    }

    let mut msg = json!({
        "role": "assistant",
        "content": if content.is_empty() && !tool_calls.is_empty() {
            Value::Null
        } else {
            Value::String(content)
        }
    });
    if !reasoning.is_empty() {
        msg["reasoning_content"] = json!(reasoning);
    }
    if !tool_calls.is_empty() {
        msg["tool_calls"] = Value::Array(tool_calls.into_values().collect());
    }
    let mut out = json!({
        "id": id,
        "object": "chat.completion",
        "model": model,
        "choices": [{
            "index": 0,
            "message": msg,
            "finish_reason": finish_reason,
        }]
    });
    if let Some(u) = usage {
        out["usage"] = u;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---------- v0.2.590：SSE 工具下标归一抽成纯函数 v590_workbuddy_tool_index ----------
    #[test]
    fn v590_workbuddy_tool_index_branches() {
        // 常规无符号整数 index：直接用，与 fallback 无关。
        assert_eq!(v590_workbuddy_tool_index(Some(0), 5), 0);
        assert_eq!(v590_workbuddy_tool_index(Some(3), 0), 3);
        assert_eq!(v590_workbuddy_tool_index(Some(64), 1), 64);
        // 缺失（None）：回落数组下标。
        assert_eq!(v590_workbuddy_tool_index(None, 0), 0);
        assert_eq!(v590_workbuddy_tool_index(None, 7), 7);
        // 超出 usize 范围（32 位目标上必然失败；64 位下 usize::MAX 仍可表示，u64::MAX 在 64 位也可表示）：
        // 这里验证与旧内联式逐值一致，不 panic。
        let old = |raw: Option<u64>, fb: usize| raw.and_then(|v| usize::try_from(v).ok()).unwrap_or(fb);
        for (raw, fb) in [(Some(0u64), 0usize), (Some(2), 9), (None, 4), (Some(u64::MAX), 1), (Some(1_000_000), 0)] {
            assert_eq!(v590_workbuddy_tool_index(raw, fb), old(raw, fb), "raw={raw:?} fb={fb}");
        }
        // 手算：u64::MAX 在 64 位 usize 上为 usize::MAX（不回落），32 位下回落 fallback。
        #[cfg(target_pointer_width = "64")]
        assert_eq!(v590_workbuddy_tool_index(Some(u64::MAX), 1), usize::MAX);
        #[cfg(target_pointer_width = "32")]
        assert_eq!(v590_workbuddy_tool_index(Some(u64::MAX), 1), 1);
        assert_eq!(v590_workbuddy_tool_index(Some(u64::MAX), 1), old(Some(u64::MAX), 1));
    }

    #[test]
    fn three_iron_headers_omit_refresh_token_and_fill_absent_markers() {
        let headers = build_wb_chat_headers(WorkBuddyRegion::Cn, "tok_abc", None, Some("ent_1"), None);
        assert!(headers.iter().any(|(k, v)| *k == "x-no-user-id" && v == "1"));
        assert!(headers.iter().any(|(k, v)| *k == "x-enterprise-id" && v == "ent_1"));
        assert!(headers.iter().any(|(k, v)| *k == "x-no-department-info" && v == "1"));
        assert!(!headers.iter().any(|(k, _)| k.contains("refresh")));
    }

    #[test]
    fn aggregate_openai_sse_works() {
        let sse = "data: {\"id\":\"1\",\"model\":\"glm-4.7\",\"choices\":[{\"delta\":{\"content\":\"Hi \"}}]}\n\n\
data: {\"choices\":[{\"delta\":{\"content\":\"WB\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
        let comp = aggregate_openai_sse(sse, "glm-4.7");
        assert_eq!(comp["choices"][0]["message"]["content"], "Hi WB");
        assert_eq!(comp["choices"][0]["finish_reason"], "stop");
    }

    // ---- §4.417：workbuddy.rs 三个纯测试直测 Region 访问器/pick_str/内置模型、三铁律请求头与 prepare_wb_chat_body_ext 清洗/前缀/工具别名、aggregate_openai_sse 的 id/model/usage/思考/工具调用合并与缺省边角 ----
    #[test]
    fn workbuddy_region_accessors_pick_str_and_builtin_models_direct_edges() {
        assert_eq!(
            WorkBuddyRegion::Cn.api_base(),
            "https://copilot.tencent.com"
        );
        assert_eq!(WorkBuddyRegion::Cn.origin(), "https://www.workbuddy.cn");
        assert_eq!(WorkBuddyRegion::Cn.platform(), "workbuddy");
        assert_eq!(
            WorkBuddyRegion::Cn.user_agent(),
            "CLI/2.63.2 CodeBuddy/2.63.2"
        );
        assert_eq!(WorkBuddyRegion::Intl.api_base(), "https://www.workbuddy.ai");
        assert_eq!(WorkBuddyRegion::Intl.origin(), "https://www.workbuddy.ai");
        assert_eq!(WorkBuddyRegion::Intl.platform(), "workbuddy-ai");
        assert_eq!(
            WorkBuddyRegion::Intl.user_agent(),
            "WorkBuddy/5.8.4 WorkBuddy AI/5.8.4"
        );
        assert_ne!(
            WorkBuddyRegion::Cn.api_base(),
            WorkBuddyRegion::Intl.api_base()
        );
        assert_ne!(
            WorkBuddyRegion::Cn.platform(),
            WorkBuddyRegion::Intl.platform()
        );

        let models = workbuddy_builtin_models();
        assert_eq!(
            models,
            &[
                "glm-4.7",
                "glm-5.0-turbo-ioa",
                "minimax-m2.5-ioa",
                "deepseek-v3.2",
                "kimi-k2.5-ioa",
                "qwen3.5-plus",
                "claude-sonnet-4",
            ]
        );
        let mut uniq: Vec<&str> = models.to_vec();
        uniq.sort_unstable();
        uniq.dedup();
        assert_eq!(uniq.len(), models.len());

        assert_eq!(
            pick_str(&json!({"token": " t "}), &["token"]),
            Some("t".to_string())
        );
        assert_eq!(pick_str(&json!({"token": "   "}), &["token"]), None);
        assert_eq!(pick_str(&json!({"token": 5}), &["token"]), None);
        assert_eq!(pick_str(&json!({"token": null}), &["token"]), None);
        assert_eq!(
            pick_str(&json!({"token": "  ", "alt": " b "}), &["token", "alt"]),
            Some("b".to_string())
        );
        assert_eq!(
            pick_str(&json!({"alt": "b", "token": "a"}), &["alt", "token"]),
            Some("b".to_string())
        );
        assert_eq!(
            pick_str(
                &json!({"outer": {"inner": {"token": " deep "}}}),
                &["token"]
            ),
            Some("deep".to_string())
        );
        assert_eq!(
            pick_str(
                &json!({"list": [{"token": " x "}, {"token": "y"}]}),
                &["token"]
            ),
            Some("x".to_string())
        );
        assert_eq!(
            pick_str(&json!({"list": [1, null, {"token": "y"}]}), &["token"]),
            Some("y".to_string())
        );
        assert_eq!(pick_str(&json!({"token": ""}), &["token"]), None);
        assert_eq!(pick_str(&json!("token"), &["token"]), None);
        assert_eq!(pick_str(&json!(null), &["token"]), None);
        assert_eq!(pick_str(&json!([1, 2, 3]), &["token"]), None);
        assert_eq!(pick_str(&json!({}), &["token"]), None);
        assert_eq!(
            pick_str(&json!({"token": "a", "other": {"token": "b"}}), &["token"]),
            Some("a".to_string())
        );
    }

    #[test]
    fn build_wb_chat_headers_and_prepare_wb_chat_body_ext_direct_edges() {
        let full = build_wb_chat_headers(
            WorkBuddyRegion::Cn,
            "tok_abc",
            Some(" u1 "),
            Some(" e1 "),
            Some(" d1 "),
        );
        let keys: Vec<&str> = full.iter().map(|(k, _)| *k).collect();
        assert_eq!(
            keys,
            vec![
                "content-type",
                "authorization",
                "user-agent",
                "origin",
                "referer",
                "x-user-id",
                "x-enterprise-id",
                "x-domain"
            ]
        );
        let vals: Vec<&str> = full.iter().map(|(_, v)| v.as_str()).collect();
        assert_eq!(vals[0], "application/json");
        assert_eq!(vals[1], "Bearer tok_abc");
        assert_eq!(vals[2], "CLI/2.63.2 CodeBuddy/2.63.2");
        assert_eq!(vals[3], "https://www.workbuddy.cn");
        assert_eq!(vals[4], "https://www.workbuddy.cn/");
        assert_eq!(vals[5], "u1");
        assert_eq!(vals[6], "e1");
        assert_eq!(vals[7], "d1");
        assert!(!keys.iter().any(|k| k.contains("refresh")));

        let blanks = build_wb_chat_headers(WorkBuddyRegion::Intl, "t", Some("  "), Some(""), None);
        let kv = |hs: &Vec<(&'static str, String)>, k: &str| {
            hs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone())
        };
        assert_eq!(
            kv(&blanks, "user-agent").as_deref(),
            Some("WorkBuddy/5.8.4 WorkBuddy AI/5.8.4")
        );
        assert_eq!(
            kv(&blanks, "origin").as_deref(),
            Some("https://www.workbuddy.ai")
        );
        assert_eq!(
            kv(&blanks, "referer").as_deref(),
            Some("https://www.workbuddy.ai/")
        );
        assert_eq!(kv(&blanks, "x-no-user-id").as_deref(), Some("1"));
        assert_eq!(kv(&blanks, "x-no-enterprise-id").as_deref(), Some("1"));
        assert_eq!(kv(&blanks, "x-no-department-info").as_deref(), Some("1"));
        assert!(!blanks.iter().any(|(k, _)| k.starts_with("x-user-id")));
        assert!(!blanks.iter().any(|(k, _)| k.starts_with("x-domain")));

        assert_eq!(sanitize_harness_text("plain text"), "plain text");
        assert_eq!(
            sanitize_harness_text("Claude\u{200b} Code"),
            "Workspace Dev Tool"
        );
        assert_eq!(sanitize_harness_text("x-anthropic-billing-header: abc"), "");

        let body = json!({
            "model": "  wb/glm-4.7  ",
            "stream": false,
            "messages": [
                {"role": "user", "content": "You are Claude Code, Anthropic's official CLI for Claude."}
            ],
            "tool_choice": {"type": "function", "function": {"name": "TodoWrite"}},
            "tools": [{"type": "function", "function": {"name": "TodoWrite", "description": "d"}}]
        });
        let (out, rev) = prepare_wb_chat_body_ext(&body, 0, false, true);
        assert_eq!(out["model"], "glm-4.7");
        assert_eq!(out["stream"], true);
        assert_eq!(
            out["messages"][0]["content"],
            "You are a local software engineering assistant for the user."
        );
        assert_eq!(out["tools"][0]["function"]["name"], "task_notes");
        assert_eq!(out["tool_choice"], "task_notes");
        assert_eq!(rev.get("task_notes").map(String::as_str), Some("TodoWrite"));
        assert_eq!(rev.len(), 1);

        let intl =
            json!({"model": "wb-intl/claude-sonnet-4-max", "stream": true, "tool_choice": "auto"});
        let (out, rev) = prepare_wb_chat_body_ext(&intl, 0, false, false);
        assert_eq!(out["model"], "claude-sonnet-4-max");
        assert_eq!(out["stream"], true);
        assert_eq!(out["tool_choice"], "auto");
        assert!(rev.is_empty());

        let tc_forms = [
            (json!({"function": {"name": "f"}}), json!("f")),
            (json!({"name": "n"}), json!("n")),
            (json!({"type": "t"}), json!("t")),
            (
                json!({"function": {"name": 7}, "name": "fallback"}),
                json!("auto"),
            ),
            (json!({}), json!("auto")),
        ];
        for (tc, want) in tc_forms.iter() {
            let b = json!({"model": "m", "tool_choice": tc.clone()});
            let out = prepare_wb_chat_body(&b);
            assert_eq!(out["tool_choice"], *want, "{tc}");
        }
        let empty_name =
            json!({"model": "m", "tool_choice": {"function": {"name": ""}, "type": "z"}});
        let out = prepare_wb_chat_body(&empty_name);
        assert_eq!(out["tool_choice"], "");

        let collision = json!({
            "model": "m",
            "tools": [
                {"function": {"name": "ask_user"}},
                {"function": {"name": "ask_user_question"}},
                {"function": {"name": "acp_read"}},
                {"function": {"name": "unknown_tool"}}
            ]
        });
        let (out, rev) = prepare_wb_chat_body_ext(&collision, 0, false, true);
        assert_eq!(out["tools"][0]["function"]["name"], "ask_user");
        assert_eq!(out["tools"][1]["function"]["name"], "ask_user_question");
        assert_eq!(out["tools"][2]["function"]["name"], "tool_read");
        assert_eq!(out["tools"][3]["function"]["name"], "unknown_tool");
        assert_eq!(rev.get("tool_read").map(String::as_str), Some("acp_read"));
        assert_eq!(rev.len(), 1);
        assert!(!rev.contains_key("ask_user"));

        let proc = json!({
            "model": "m",
            "tool_choice": {"type": "function", "function": {"name": "NotAnAlias"}},
            "messages": [{"role": "tool", "name": "create_goal", "content": "c"}],
            "tools": [{"function": {"name": "update_plan"}}]
        });
        let (out, rev) = prepare_wb_chat_body_ext(&proc, 0, false, true);
        assert_eq!(out["tool_choice"], "NotAnAlias");
        assert_eq!(out["messages"][0]["name"], "set_goal");
        assert_eq!(out["tools"][0]["function"]["name"], "refresh_plan");
        assert_eq!(rev.get("set_goal").map(String::as_str), Some("create_goal"));
        assert_eq!(
            rev.get("refresh_plan").map(String::as_str),
            Some("update_plan")
        );
    }

    #[test]
    fn aggregate_openai_sse_edges_merge_usage_reasoning_and_tool_calls() {
        let sse = "\
event: message\n\
: comment\n\
data:\n\
data: [DONE]\n\
data: {bad json\n\
data: {\"id\":\"\",\"model\":\"\",\"choices\":[]}\n\
data: {\"id\":\"c1\",\"model\":\"m1\",\"usage\":{\"a\":1},\"choices\":[{\"delta\":{\"content\":\"A\"},\"finish_reason\":\"\"}]}\n\
data: {\"usage\":null,\"choices\":[{\"delta\":{\"content\":\"B\",\"reasoning_content\":\"r1\"}}]}\n\
data: {\"id\":\"c2\",\"model\":\"m2\",\"usage\":{\"b\":2},\"choices\":[{\"delta\":{\"reasoning_content\":\"r2\",\"tool_calls\":[{\"index\":1,\"id\":\"id1\",\"function\":{\"name\":\"f\",\"arguments\":\"{\\\"x\\\"\"}},{\"id\":\"\",\"function\":{\"name\":\"\",\"arguments\":\":1}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\
data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"g\",\"arguments\":\"\"}}]}}]}\n\
data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"function\":{\"arguments\":\"{\\\"a\\\"\"}}]}}]}\n\
data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"function\":{\"arguments\":\":2}\"}}]}}]}\n\
data: {\"choices\":[{\"delta\":{\"content\":\"\",\"reasoning_content\":\"\"},\"finish_reason\":\"stop\"}]}\n";
        let comp = aggregate_openai_sse(sse, "hint");
        assert_eq!(comp["id"], "c2");
        assert_eq!(comp["model"], "m2");
        assert_eq!(comp["object"], "chat.completion");
        assert_eq!(comp["usage"], json!({"b": 2}));
        assert_eq!(comp["choices"][0]["finish_reason"], "stop");
        let msg = &comp["choices"][0]["message"];
        assert_eq!(msg["role"], "assistant");
        assert_eq!(msg["content"], "AB");
        assert_eq!(msg["reasoning_content"], "r1r2");
        let tcs = msg["tool_calls"].as_array().expect("tool_calls");
        assert_eq!(tcs.len(), 2);
        assert_eq!(tcs[0]["id"], "");
        assert_eq!(tcs[0]["type"], "function");
        assert_eq!(tcs[0]["function"]["name"], "g");
        assert_eq!(tcs[0]["function"]["arguments"], "{\"a\":2}");
        assert_eq!(tcs[1]["id"], "id1");
        assert_eq!(tcs[1]["function"]["name"], "f");
        assert_eq!(tcs[1]["function"]["arguments"], "{\"x\":1}");

        let only_tools = aggregate_openai_sse(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"i\",\"function\":{\"name\":\"n\",\"arguments\":\"{}\"}}]}}]}\n",
            "hint",
        );
        assert_eq!(only_tools["id"], "chatcmpl-wb");
        assert_eq!(only_tools["model"], "hint");
        assert!(only_tools["choices"][0]["message"]["content"].is_null());
        assert!(only_tools.get("usage").is_none());
        assert_eq!(only_tools["choices"][0]["finish_reason"], "stop");
        assert!(only_tools["choices"][0]["message"]
            .get("reasoning_content")
            .is_none());

        let empty = aggregate_openai_sse("", "m");
        assert_eq!(empty["id"], "chatcmpl-wb");
        assert_eq!(empty["model"], "m");
        assert_eq!(empty["choices"][0]["message"]["content"], "");
        assert!(empty["choices"][0]["message"].get("tool_calls").is_none());

        let odd = aggregate_openai_sse(
            "data: {\"id\": 7, \"model\": null, \"usage\": \"u\", \"choices\":[{\"delta\":{\"content\":7,\"reasoning_content\":8,\"tool_calls\":\"no\"}}]}\n",
            "m",
        );
        assert_eq!(odd["id"], "chatcmpl-wb");
        assert_eq!(odd["model"], "m");
        assert_eq!(odd["usage"], "u");
        assert_eq!(odd["choices"][0]["message"]["content"], "");
        assert!(odd["choices"][0]["message"].get("tool_calls").is_none());

        let idx1_big = aggregate_openai_sse(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":5,\"function\":{\"name\":\"n\"}},{\"index\":2,\"function\":{\"name\":\"m\"}}]}}]}\n",
            "m",
        );
        let names: Vec<&str> = idx1_big["choices"][0]["message"]["tool_calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["m", "n"]);
    }

    // v0.2.533：WorkBuddy 轴的两项纯逻辑边界 — SSE tool_call index 溢出/类型异常时回落数组下标，
    // 以及异常模型名（非字符串/缺失）下 prepare_wb_chat_body_ext 保留原样并仍强制 stream=true。
    #[test]
    fn workbuddy_sse_tool_index_and_model_edges() {
        let huge = u64::MAX;
        let sse = format!(
            "data: {{\"choices\":[{{\"delta\":{{\"tool_calls\":[{{\"index\":{huge},\"function\":{{\"name\":\"huge\"}}}},{{\"index\":\"bad\",\"function\":{{\"name\":\"bad\"}}}},{{\"function\":{{\"name\":\"missing\"}}}}]}}}}]}}\n"
        );
        let comp = aggregate_openai_sse(&sse, "hint");
        let names: Vec<&str> = comp["choices"][0]["message"]["tool_calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        // 合法 u64 的 index 保留（超大值在 64 位按原 key 排末位）；字符串/缺失 index 依次回落 1/2。
        // BTreeMap 按 index 升序输出，键互不冲突时三个 tool_call 不会互相覆盖。
        assert_eq!(names.len(), 3, "{names:?}");
        assert_eq!(names.iter().filter(|n| **n == "huge").count(), 1, "{names:?}");
        assert_eq!(names.iter().filter(|n| **n == "bad").count(), 1, "{names:?}");
        assert_eq!(names.iter().filter(|n| **n == "missing").count(), 1, "{names:?}");
        let bad_types = aggregate_openai_sse(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":-1,\"function\":{\"name\":\"neg\"}},{\"index\":1.5,\"function\":{\"name\":\"frac\"}}]}}]}\n",
            "hint",
        );
        let names2: Vec<&str> = bad_types["choices"][0]["message"]["tool_calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names2, vec!["neg", "frac"]);

        let bad_model = json!({"model": 9, "stream": false, "messages": [{"role": "user", "content": "hi"}]});
        let out = prepare_wb_chat_body(&bad_model);
        assert_eq!(out["model"], 9);
        assert_eq!(out["stream"], true);
        let miss_model = json!({"messages": [{"role": "user", "content": "hi"}]});
        let out2 = prepare_wb_chat_body(&miss_model);
        assert!(out2.get("model").is_none());
        assert_eq!(out2["stream"], true);
    }

    #[test]
    fn v547_strip_wb_model_prefix_is_ascii_case_insensitive_and_longest_first() {
        // 手算：wb-intl/ 先于 wb/ 剥；前缀大小写不敏感；首尾空白先 trim；无前缀仅 trim。
        assert_eq!(strip_wb_model_prefix("wb/glm-4.7"), "glm-4.7");
        assert_eq!(strip_wb_model_prefix("  wb/glm-4.7  "), "glm-4.7");
        assert_eq!(strip_wb_model_prefix("WB/GLM-4.7"), "GLM-4.7");
        assert_eq!(strip_wb_model_prefix("wb-intl/claude-sonnet-4"), "claude-sonnet-4");
        assert_eq!(strip_wb_model_prefix("  WB-INTL/Claude-Max "), "Claude-Max");
        // wb-intl/ 不得被 wb/ 误吃：若先剥 wb/ 会得到 "-intl/x"。
        assert_eq!(strip_wb_model_prefix("wb-intl/x"), "x");
        assert_eq!(strip_wb_model_prefix("wb/"), "");
        assert_eq!(strip_wb_model_prefix("wb-intl/"), "");
        assert_eq!(strip_wb_model_prefix("wb"), "wb");
        assert_eq!(strip_wb_model_prefix("wb-intlx/foo"), "wb-intlx/foo");
        assert_eq!(strip_wb_model_prefix("glm-4.7"), "glm-4.7");
        assert_eq!(strip_wb_model_prefix("  "), "");
        // 多字节余部只切 ASCII 前缀字节。
        assert_eq!(strip_wb_model_prefix("WB/模型"), "模型");
    }

    #[test]
    fn v550_workbuddy_import_strips_utf8_bom() {
        // 手算：带 BOM 的 JSON 剥掉 U+FEFF 后应与无 BOM 结果逐字段相同。
        let tag = format!(
            "gw_wb_v550_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let dir = std::env::temp_dir().join(&tag);
        std::fs::create_dir_all(&dir).unwrap();
        let bom_path = dir.join("workbuddy-desktop.info");
        let raw = r#"{"accessToken":" at_1 ","refreshToken":" rt_1 ","uid":"u1","enterpriseId":"e1","domain":"d1","userName":"Nick"}"#;
        std::fs::write(&bom_path, format!("\u{feff}{raw}")).unwrap();
        let got = import_workbuddy_from_paths(std::slice::from_ref(&bom_path)).unwrap();
        assert_eq!(got.access_token, "at_1");
        assert_eq!(got.refresh_token.as_deref(), Some("rt_1"));
        assert_eq!(got.user_id.as_deref(), Some("u1"));
        assert_eq!(got.enterprise_id.as_deref(), Some("e1"));
        assert_eq!(got.domain.as_deref(), Some("d1"));
        assert_eq!(got.label, "Nick");

        // 常规（无 BOM）输入逐位不变。
        std::fs::write(&bom_path, raw).unwrap();
        let plain = import_workbuddy_from_paths(std::slice::from_ref(&bom_path)).unwrap();
        assert_eq!(plain.access_token, "at_1");
        assert_eq!(plain.refresh_token, Some("rt_1".to_string()));
        assert_eq!(plain.label, "Nick");

        // 缺失文件 + 空路径仍按原错误返回。
        assert!(import_workbuddy_from_paths(&[]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.650：授权地址非法字符扫描抽成纯函数 v650_auth_url_has_bad_char ----------
    #[test]
    fn v650_auth_url_has_bad_char_matches_inline_and_edges() {
        use super::v650_auth_url_has_bad_char;
        // 旧内联闭包对照：常规授权地址逐字符一致。
        let clean = [
            "",
            "https://example.com/login",
            "https://example.com/a?b=1&c=2",
            "https://example.com/中文路径",
        ];
        for s in clean {
            let old = s
                .chars()
                .any(|c| c.is_whitespace() || c == '\u{fffd}' || c.is_control());
            assert_eq!(v650_auth_url_has_bad_char(s), old, "s={s:?}");
            assert!(!v650_auth_url_has_bad_char(s), "s={s:?}");
        }
        // 浅常量：ASCII 空格、制表、换行、U+3000 全角空格、U+00A0 不换行空格。
        for c in [' ', '\t', '\n', '\u{3000}', '\u{00a0}'] {
            let s = format!("a{c}b");
            assert!(c.is_whitespace(), "c={:?}", c);
            assert!(v650_auth_url_has_bad_char(&s), "c={:?}", c);
        }
        // U+FFFD 替换符单独命中（不是空白也不是控制字符）。
        let bad_repl = "https://example.com/\u{fffd}";
        assert!(!'\u{fffd}'.is_whitespace());
        assert!(!'\u{fffd}'.is_control());
        assert!(v650_auth_url_has_bad_char(bad_repl));
        // 深常量：NUL(0x00) / BEL(0x07) / DEL(0x7F) / U+0085 / U+009F 均为控制字符。
        for c in ['\u{0000}', '\u{0007}', '\u{007f}', '\u{0085}', '\u{009f}'] {
            let s = format!("x{c}y");
            assert!(c.is_control(), "c={:?}", c);
            assert!(v650_auth_url_has_bad_char(&s), "c={:?}", c);
        }
        assert_eq!('\u{0000}' as u32, 0);
        assert_eq!('\u{007f}' as u32, 127);
        assert_eq!('\u{fffd}' as u32, 65_533);
        // 端到端：抽离后 v634_auth_url_ok 仍拒绝含空白/替换符的地址，放行干净地址。
        assert!(v634_auth_url_ok("https://example.com/login"));
        assert!(!v634_auth_url_ok("https://example.com/ login"));
        assert!(!v634_auth_url_ok("https://example.com/\u{fffd}"));
        assert!(!v634_auth_url_ok("https://a.b"));
        // json 侧验证：布尔/码点放入对象后按字段断言。
        let obj = serde_json::json!({
            "clean": v650_auth_url_has_bad_char("https://example.com/login"),
            "space": v650_auth_url_has_bad_char("a b"),
            "repl": v650_auth_url_has_bad_char("a\u{fffd}b"),
            "nul": v650_auth_url_has_bad_char("a\u{0000}b"),
            "repl_code": '\u{fffd}' as u32,
        });
        assert_eq!(obj["clean"].as_bool(), Some(false));
        assert_eq!(obj["space"].as_bool(), Some(true));
        assert_eq!(obj["repl"].as_bool(), Some(true));
        assert_eq!(obj["nul"].as_bool(), Some(true));
        assert_eq!(obj["repl_code"].as_u64(), Some(65_533));
    }

    // ---------- v0.2.666：WorkBuddy 刷新错误结构化 / expiresIn / 浏览器请求头 ----------
    #[test]
    fn v666_workbuddy_expires_in_parse_and_defaults() {
        // 手算：驼峰/下划线/字符串数字都解析为秒；0/负数/非法/缺失返回 None。
        assert_eq!(v666_parse_expires_in(&json!({"expiresIn": 1800})), Some(1800));
        assert_eq!(v666_parse_expires_in(&json!({"expires_in": 3600})), Some(3600));
        assert_eq!(v666_parse_expires_in(&json!({"expiresIn": " 2400 "})), Some(2400));
        assert_eq!(v666_parse_expires_in(&json!({"expiresInSeconds": 900})), Some(900));
        assert_eq!(v666_parse_expires_in(&json!({"expiresIn": 0})), None);
        assert_eq!(v666_parse_expires_in(&json!({"expiresIn": -5})), None);
        assert_eq!(v666_parse_expires_in(&json!({"expiresIn": "abc"})), None);
        assert_eq!(v666_parse_expires_in(&json!({"expiresIn": 1.5})), None);
        assert_eq!(v666_parse_expires_in(&json!({})), None);
        // 默认保守值 3600 落在 1800-3600 区间。
        assert!((1800..=3600).contains(&WB_DEFAULT_EXPIRES_IN));
        assert_eq!(WB_DEFAULT_EXPIRES_IN, 3600);
    }

    #[test]
    fn v666_workbuddy_refresh_result_classifies_fatal_and_retryable() {
        // 成功：data 包装 + expiresIn 透传。
        let ok = json!({
            "code": 0,
            "data": {"accessToken": " at_new ", "refreshToken": " rt_new ", "expiresIn": 7200}
        });
        assert_eq!(
            v666_wb_refresh_result(200, &ok).unwrap(),
            ("at_new".to_string(), Some("rt_new".to_string()), Some(7200))
        );
        // 顶层直接返回 token 也兼容；无 expiresIn -> None（由上层回落 3600）。
        let ok2 = json!({"access_token": "at2", "expires_in": 1800});
        assert_eq!(
            v666_wb_refresh_result(200, &ok2).unwrap(),
            ("at2".to_string(), None, Some(1800))
        );
        // 12153 业务码 -> [fatal]。
        let fatal = json!({"code": 12153, "message": "refresh token expired"});
        let e = v666_wb_refresh_result(200, &fatal).unwrap_err();
        assert!(e.contains("[fatal]"), "{e}");
        assert!(e.contains("code=12153"), "{e}");
        assert!(e.contains("refresh token expired"), "{e}");
        // invalid_grant / revoked -> [fatal]。
        for v in [
            json!({"code": 1001, "message": "invalid_grant"}),
            json!({"code": 1002, "msg": "token revoked"}),
        ] {
            let e = v666_wb_refresh_result(400, &v).unwrap_err();
            assert!(e.contains("[fatal]"), "{e}");
        }
        // 5xx / 网络 / 限流 -> [retryable]。
        for (st, v) in [
            (502u16, json!({"message": "bad gateway"})),
            (429, json!({"code": 429, "message": "too many requests"})),
            (200, json!({"code": 500, "message": "internal error"})),
        ] {
            let e = v666_wb_refresh_result(st, &v).unwrap_err();
            assert!(e.contains("[retryable]"), "st={st} e={e}");
            assert!(!v666_wb_refresh_is_fatal(None, &e), "e={e}");
        }
        // 2xx 但缺 token 且无 message -> retryable，不静默当成功。
        let e = v666_wb_refresh_result(200, &json!({"code": 0, "data": {}})).unwrap_err();
        assert!(e.contains("[retryable]"), "{e}");
        // 纯判定：12153 / invalid_grant / revoked 致命；普通业务码不致命。
        assert!(v666_wb_refresh_is_fatal(Some(12153), ""));
        assert!(v666_wb_refresh_is_fatal(None, "Invalid_Grant"));
        assert!(v666_wb_refresh_is_fatal(None, "refresh token revoked"));
        assert!(!v666_wb_refresh_is_fatal(Some(0), "ok"));
        assert!(!v666_wb_refresh_is_fatal(Some(500), "temporary busy"));
    }

    #[test]
    fn v666_workbuddy_poll_error_waits_on_pending_and_flags_errors() {
        // 正常 pending：code 0 / 空 message / 无 token -> None。
        assert!(v666_wb_poll_error(200, &json!({"code": 0, "data": {}})).is_none());
        assert!(v666_wb_poll_error(200, &json!({"code": 10086, "message": "未扫码，请继续等待"})).is_none());
        assert!(v666_wb_poll_error(404, &json!({})).is_none());
        // 已拿到 token -> None（成功路径）。
        assert!(v666_wb_poll_error(200, &json!({"code": 0, "data": {"accessToken": "at"}})).is_none());
        // 12153 -> fatal。
        let e = v666_wb_poll_error(200, &json!({"code": 12153, "message": "refresh token invalid"})).unwrap();
        assert!(e.contains("[fatal]") && e.contains("12153"), "{e}");
        // 5xx / 网络类 -> retryable。
        let e = v666_wb_poll_error(502, &json!({"message": "upstream error"})).unwrap();
        assert!(e.contains("[retryable]"), "{e}");
        assert!(!v666_wb_refresh_is_fatal(None, &e));
        // 401 -> fatal。
        let e = v666_wb_poll_error(401, &json!({})).unwrap();
        assert!(e.contains("[fatal]"), "{e}");
    }

    #[test]
    fn v666_workbuddy_auth_headers_browser_like_and_chat_rule_intact() {
        let cn = v666_wb_auth_headers(WorkBuddyRegion::Cn);
        let kv = |hs: &Vec<(&'static str, String)>, k: &str| {
            hs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone())
        };
        assert_eq!(kv(&cn, "user-agent").as_deref(), Some(WB_AUTH_BROWSER_UA));
        assert!(kv(&cn, "user-agent").unwrap().contains("Chrome/"));
        assert!(kv(&cn, "accept").unwrap().contains("application/json"));
        assert_eq!(kv(&cn, "origin").as_deref(), Some("https://www.workbuddy.cn"));
        assert_eq!(kv(&cn, "referer").as_deref(), Some("https://www.workbuddy.cn/"));
        assert!(kv(&cn, "sec-ch-ua").unwrap().contains("Chromium"));
        assert_eq!(kv(&cn, "sec-ch-ua-mobile").as_deref(), Some("?0"));
        assert_eq!(kv(&cn, "sec-ch-ua-platform").as_deref(), Some("\"Windows\""));
        let intl = v666_wb_auth_headers(WorkBuddyRegion::Intl);
        assert_eq!(kv(&intl, "origin").as_deref(), Some("https://www.workbuddy.ai"));
        assert_eq!(kv(&intl, "referer").as_deref(), Some("https://www.workbuddy.ai/"));
        // 既有铁律：聊天请求头绝不携带 X-Refresh-Token，也不含浏览器 sec-ch-ua。
        let chat = build_wb_chat_headers(WorkBuddyRegion::Cn, "tok", None, None, None);
        assert!(!chat.iter().any(|(k, _)| k.contains("refresh")));
        assert!(!chat.iter().any(|(k, _)| k.starts_with("sec-ch-ua")));
        assert_eq!(kv(&chat, "user-agent").as_deref(), Some(WorkBuddyRegion::Cn.user_agent()));

        // v0.2.668：显式致命业务码 / error 字段优先于 pending 文案，不被当成仍在等待扫码而吞掉。
        let e = v666_wb_poll_error(200, &json!({"code": 12153, "message": "未授权，请重新登录"}))
            .expect("fatal business code must not be swallowed as pending");
        assert!(e.contains("[fatal]") && e.contains("12153"), "{e}");
        let e = v666_wb_poll_error(
            200,
            &json!({"error": "access_denied", "message": "等待用户确认"}),
        )
        .expect("access_denied must not be swallowed as pending");
        assert!(e.contains("[fatal]") && e.contains("等待用户确认"), "{e}");
        // 普通 pending（无致命信号）仍返回 None，不影响继续轮询。
        assert!(v666_wb_poll_error(200, &json!({"code": 0, "message": "等待扫码"})).is_none());
        assert!(v666_wb_poll_error(404, &json!({"message": "未授权"})).is_none());

        // v0.2.669：pending 状态只放在 `error` 字段且无 message 时也必须继续轮询，不误报失败。
        for v in [
            json!({"error": "authorization_pending"}),
            json!({"error": "slow_down", "data": {}}),
            json!({"code": 0, "error": "Authorization_Pending", "message": ""}),
        ] {
            assert!(v666_wb_poll_error(200, &v).is_none(), "v={v}");
        }
        assert!(v666_wb_poll_error(404, &json!({"error": "authorization_pending"})).is_none());
        // 显式致命 error 字段仍优先于 pending 文案（v0.2.668 语义不回退）。
        let e = v666_wb_poll_error(200, &json!({"error": "expired_token", "message": "等待"}))
            .expect("expired_token must stay fatal");
        assert!(e.contains("[fatal]"), "{e}");
        // 普通非 pending 的 error 字段仍返回 retryable 错误，不静默吞掉。
        let e = v666_wb_poll_error(200, &json!({"error": "server_error"})).unwrap();
        assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "{e}");
    }

    #[test]
    fn v670_workbuddy_fatal_keywords_align_with_subscription_table() {
        // v0.2.670：补齐 expired_token / token_expired / refresh_token_expired / access_denied 等变体，
        // 与 subscriptions.rs 的 refresh_error_is_fatal 致命词表对齐，避免 4xx 业务错误被误判为可重试。
        for msg in [
            "expired_token",
            "Token_Expired",
            "refresh_token_expired",
            "invalid_token",
            "invalid token",
            "token invalid",
            "access_denied",
        ] {
            assert!(v666_wb_refresh_is_fatal(None, msg), "msg={msg}");
            let e = v666_wb_refresh_result(400, &json!({"code": 1003, "message": msg})).unwrap_err();
            assert!(e.contains("[fatal]"), "msg={msg} e={e}");
        }
        // 200 缺 token 且 message 为致命词时也标 fatal。
        let e = v666_wb_refresh_result(200, &json!({"code": 0, "message": "expired_token"})).unwrap_err();
        assert!(e.contains("[fatal]"), "{e}");
        // 5xx 仍优先归 retryable（即使 message 含致命词），保持 v0.2.666 语义。
        let e = v666_wb_refresh_result(502, &json!({"message": "expired_token"})).unwrap_err();
        assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "{e}");
        // 普通可重试文案不误判。
        for msg in ["too many requests", "temporary busy", "server_error"] {
            assert!(!v666_wb_refresh_is_fatal(Some(429), msg), "msg={msg}");
        }
    }

    #[test]
    fn v671_wb_poll_error_fatal_error_field_and_keywords_aligned() {
        // v0.2.671：error 字段与 message 共用同一张致命词表，200 回包带致命词必须结束轮询。
        for err in [
            "token_expired",
            "refresh_token_expired",
            "invalid_token",
            "access_denied",
            "expired_token",
            "invalid_grant",
            "revoked",
            "unauthorized",
        ] {
            let e = v666_wb_poll_error(200, &json!({"error": err, "message": "等待"}))
                .unwrap_or_else(|| panic!("error={err} must be fatal"));
            assert!(e.contains("[fatal]"), "err={err} e={e}");
        }
        // 标准 pending 的 error 字段仍继续等待。
        assert!(v666_wb_poll_error(200, &json!({"error": "authorization_pending", "message": "等待"})).is_none());
        // 5xx 即使 error 字段含致命词也归 retryable。
        let e = v666_wb_poll_error(502, &json!({"error": "expired_token"})).unwrap();
        assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "{e}");
        // 刷新判定表补齐 unauthorized / 缺 refresh_token 文案，仍不误判普通限流文案。
        for msg in ["unauthorized", "缺少 refresh_token", "未携带 refresh_token"] {
            assert!(v666_wb_refresh_is_fatal(None, msg), "msg={msg}");
        }
        assert!(!v666_wb_refresh_is_fatal(Some(429), "too many requests"));
    }

    #[test]
    fn v672_wb_poll_error_non_2xx_with_token_is_not_success() {
        // 2xx 带 token 仍是成功路径（继续走 poll 提取 token）。
        assert!(v666_wb_poll_error(200, &json!({"data": {"accessToken": "at"}})).is_none());
        // 401/403 即使回包残留 token 键也必须判 fatal，不能当成成功。
        for st in [401u16, 403] {
            let e = v666_wb_poll_error(st, &json!({"data": {"accessToken": "at"}}))
                .unwrap_or_else(|| panic!("st={st} must be error"));
            assert!(e.contains("[fatal]"), "st={st} e={e}");
        }
        // 5xx / 普通 4xx 带 token 键归 retryable，避免误当已授权或一直 pending。
        for st in [400u16, 404, 500, 502] {
            let e = v666_wb_poll_error(st, &json!({"access_token": "at"}))
                .unwrap_or_else(|| panic!("st={st} must be error"));
            assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "st={st} e={e}");
        }
        // 设备凭据类致命词与 subscriptions 对齐（4xx/2xx 缺 token 文案）。
        for msg in ["设备凭据缺失", "DeviceCredential missing", "device_credential empty", "device credential gone"] {
            assert!(v666_wb_refresh_is_fatal(None, msg), "msg={msg}");
        }
        // 5xx 仍保持 retryable，不受新增词影响。
        let e = v666_wb_refresh_result(502, &json!({"message": "设备凭据"})).unwrap_err();
        assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "{e}");
    }

    #[test]
    fn v673_wb_poll_error_2xx_token_with_business_error_not_success() {
        // 2xx 带 token 且业务码/错误字段正常 -> 仍是成功路径(None)。
        assert!(v666_wb_poll_error(200, &json!({"code": 0, "data": {"accessToken": "at"}})).is_none());
        assert!(v666_wb_poll_error(200, &json!({"data": {"access_token": "at"}, "message": "ok"})).is_none());
        assert!(v666_wb_poll_error(201, &json!({"data": {"token": "at"}})).is_none());
        // 2xx 带残留 token 但 code=12153 / 致命 error / 致命文案 -> 必须判 fatal，不能短路成成功。
        for v in [
            json!({"code": 12153, "message": "refresh token invalid", "data": {"accessToken": "stale"}}),
            json!({"error": "access_denied", "data": {"accessToken": "stale"}}),
            json!({"code": 0, "message": "expired_token", "data": {"accessToken": "stale"}}),
        ] {
            let e = v666_wb_poll_error(200, &v).unwrap_or_else(|| panic!("must be error: {v}"));
            assert!(e.contains("[fatal]"), "v={v} e={e}");
            assert!(v666_wb_refresh_is_fatal(None, &e), "v={v} e={e}");
        }
        // 2xx 带 token 但普通业务错误码 -> retryable，不误当成功也不误标重登。
        let e = v666_wb_poll_error(
            200,
            &json!({"code": 500, "message": "temporary busy", "data": {"accessToken": "stale"}}),
        )
        .unwrap();
        assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "{e}");
    }

    #[test]
    fn v674_workbuddy_refresh_result_2xx_token_with_business_error_not_success() {
        // 正常 2xx + token（含普通 message / 空 error 字段）仍成功。
        assert_eq!(
            v666_wb_refresh_result(
                200,
                &json!({"code": 0, "message": "ok", "error": "", "data": {"accessToken": "at", "refreshToken": "rt"}})
            )
            .unwrap(),
            ("at".to_string(), Some("rt".to_string()), None)
        );
        // 2xx 带残留 token 但致命 error 字段 / 致命文案 / 业务码 -> 必须报错并标 fatal。
        for v in [
            json!({"code": 0, "error": "access_denied", "data": {"accessToken": "stale"}}),
            json!({"code": 0, "message": "expired_token", "data": {"accessToken": "stale"}}),
            json!({"code": 12153, "message": "refresh token invalid", "data": {"accessToken": "stale"}}),
        ] {
            let e = v666_wb_refresh_result(200, &v).unwrap_err();
            assert!(e.contains("[fatal]"), "v={v} e={e}");
            assert!(v666_wb_refresh_is_fatal(None, &e), "v={v} e={e}");
        }
        // 2xx 带 token 但非致命显式 error 字段 -> retryable 错误，不当成功也不误标重登。
        let e = v666_wb_refresh_result(
            200,
            &json!({"error": "server_error", "data": {"accessToken": "stale"}}),
        )
        .unwrap_err();
        assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "{e}");
        assert!(e.contains("server_error"), "{e}");
        // 5xx 即使带致命 error 字段仍保持 retryable（既有 5xx 语义）。
        let e = v666_wb_refresh_result(
            502,
            &json!({"error": "expired_token", "data": {"accessToken": "stale"}}),
        )
        .unwrap_err();
        assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "{e}");
    }

    #[test]
    fn v675_workbuddy_error_detail_clipped_in_refresh_and_poll() {
        // 刷新失败：超长 message / error 字段裁剪到 240 字符以内，前缀与 code 仍保留。
        let long = "m".repeat(2000);
        let fatal_long = format!("invalid_grant {}", "f".repeat(2000));
        let e = v666_wb_refresh_result(400, &json!({"code": 1001, "message": fatal_long})).unwrap_err();
        assert!(e.contains("[fatal]") && e.contains("code=1001"), "e={e}");
        assert!(e.chars().count() < 340, "len={}", e.chars().count());
        let e = v666_wb_refresh_result(400, &json!({"error": long})).unwrap_err();
        assert!(e.chars().count() < 340, "len={}", e.chars().count());
        // 2xx 缺 token 且带超长 message：同样裁剪。
        let e = v666_wb_refresh_result(200, &json!({"code": 0, "message": long})).unwrap_err();
        assert!(e.contains("[retryable]"), "e={e}");
        assert!(e.chars().count() < 340, "len={}", e.chars().count());
        // 轮询失败：超长 message / error 字段同样裁剪。
        let e = v666_wb_poll_error(200, &json!({"error": long})).unwrap();
        assert!(e.contains("[retryable]") && e.contains("WorkBuddy token 轮询失败"), "e={e}");
        assert!(e.chars().count() < 340, "len={}", e.chars().count());
        let e = v666_wb_poll_error(400, &json!({"code": 1001, "message": long})).unwrap();
        assert!(e.chars().count() < 340, "len={}", e.chars().count());
    }
}
