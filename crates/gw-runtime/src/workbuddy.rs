//! WorkBuddy（CN 与海外版 Intl）OAuth 登录、桌面凭证导入与 3-铁律反代引擎（纯 Rust）。
//!
//! 仅在启用 `workbuddy` / `workbuddy_intl` 池或用户主动登录/导入时加载。
//!
//! v0.2.590：SSE 聚合的 `tool_calls[].index` 归一抽成纯函数 `v590_workbuddy_tool_index`：
//! 缺失 / 非无符号整数 / 超出 usize 范围时回落数组下标，常规 `index` 与旧内联写法逐值一致。
//!
//! v0.2.650：授权地址非法字符扫描 `s.chars().any(|c| c.is_whitespace() || c == '\u{fffd}' || c.is_control())`
//! 抽成纯函数 `v650_auth_url_has_bad_char`，常规授权地址逐值不变。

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

/// 发起 WorkBuddy 浏览器 OAuth 登录：`POST {base}/v2/plugin/auth/state?platform={platform}`。
pub async fn start_workbuddy_oauth(
    http: &reqwest::Client,
    region: WorkBuddyRegion,
) -> Result<(String, String), String> {
    let url = format!("{}/v2/plugin/auth/state?platform={}", region.api_base(), region.platform());
    let resp = http
        .post(&url)
        .header("content-type", "application/json")
        .header("user-agent", region.user_agent())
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
    let resp = http
        .get(&tok_url)
        .header("user-agent", region.user_agent())
        .send()
        .await
        .map_err(|e| format!("轮询 WorkBuddy token 失败: {e}"))?;
    if !resp.status().is_success() {
        return Ok(None);
    }
    let v: Value = resp.json().await.map_err(|e| format!("解析 token 失败: {e}"))?;
    let data = v.get("data").unwrap_or(&v);
    let Some(at) = pick_str(data, &["accessToken", "access_token", "token"]) else {
        return Ok(None);
    };
    let rt = pick_str(data, &["refreshToken", "refresh_token"]);
    let uid = pick_str(data, &["uid", "userId", "user_id"]);
    let eid = pick_str(data, &["enterpriseId", "enterprise_id"]);
    let domain = pick_str(data, &["domain"]);
    let mut label = pick_str(data, &["userName", "nickname", "email"])
        .or_else(|| uid.clone())
        .unwrap_or_else(|| "WorkBuddy OAuth".into());

    // 补充查询 account 昵称/企业域
    let acc_url = format!("{}/v2/plugin/login/account?state={state}", region.api_base());
    if let Ok(r) = http
        .get(&acc_url)
        .header("authorization", format!("Bearer {at}"))
        .header("user-agent", region.user_agent())
        .send()
        .await
    {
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
    }))
}

pub async fn refresh_workbuddy_token(
    http: &reqwest::Client,
    region: WorkBuddyRegion,
    refresh_token: &str,
) -> Result<(String, Option<String>), String> {
    let url = match region {
        WorkBuddyRegion::Cn => WB_REFRESH_URL.to_string(),
        WorkBuddyRegion::Intl => format!("{}/v2/plugin/auth/token/refresh", region.api_base()),
    };
    let resp = http
        .post(&url)
        .header("user-agent", region.user_agent())
        .header("x-auth-refresh-source", "workbuddy")
        .header("x-refresh-token", refresh_token)
        .header("content-type", "application/json")
        .body("{}")
        .send()
        .await
        .map_err(|e| format!("WorkBuddy 刷新令牌网络错误: {e}"))?;
    let status = resp.status();
    let v: Value = resp
        .json()
        .await
        .map_err(|e| format!("WorkBuddy 刷新响应解析失败 ({status}): {e}"))?;
    let data = v.get("data").unwrap_or(&v);
    let at = pick_str(data, &["accessToken", "access_token", "token"])
        .ok_or_else(|| format!("WorkBuddy 刷新未返回 accessToken: {v}"))?;
    let new_rt = pick_str(data, &["refreshToken", "refresh_token"]);
    Ok((at, new_rt))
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
        assert!(!v634_auth_url_ok("https://a.co"));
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
}
