//! WorkBuddy（CN 与海外版 Intl）OAuth 登录、桌面凭证导入与 3-铁律反代引擎（纯 Rust）。
//!
//! 仅在启用 `workbuddy` / `workbuddy_intl` 池或用户主动登录/导入时加载。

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
        let Ok(v) = serde_json::from_str::<Value>(&raw) else {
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
    let auth_url = pick_str(data, &["authUrl", "url", "loginUrl"])
        .unwrap_or_else(|| format!("{}/login?state={state}&platform={}", region.origin(), region.platform()));
    Ok((state, auth_url))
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
    let resp = http
        .post(WB_REFRESH_URL)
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
    if !(s.contains("Claude Code")
        || s.contains("Claude Agent SDK")
        || s.contains("OpenCode")
        || s.contains("Codex")
        || s.contains("Hermes Agent")
        || s.contains("Anthropic"))
    {
        return s.to_string();
    }
    let mut out = s.to_string();
    for (pat, rep) in [
        ("built on Anthropic's Claude Agent SDK", "built on an agent SDK framework"),
        ("Claude Code", "Local Coding Assistant"),
        ("OpenCode", "Local Dev Agent"),
        ("You are Codex, an agent based on GPT-5", "You are a coding assistant built on GPT-5"),
        ("You are Codex, a coding agent based on GPT-5", "You are a coding assistant built on GPT-5"),
        ("You are a coding agent running in the Codex CLI", "You're a coding assistant running in a terminal"),
        ("You are Hermes Agent", "You're a coding assistant"),
    ] {
        if out.contains(pat) {
            out = out.replace(pat, rep);
        }
    }
    out
}

/// 构造 WorkBuddy 上游请求体：强制 `stream: true`、字符串化对象态 `tool_choice`、清洗客户端指纹。
pub fn prepare_wb_chat_body(openai_body: &Value) -> Value {
    let mut out = openai_body.clone();
    if let Some(obj) = out.as_object_mut() {
        if let Some(m) = obj.get("model").and_then(|v| v.as_str()).map(str::to_string) {
            let clean = m
                .trim()
                .strip_prefix("wb-intl/")
                .or_else(|| m.trim().strip_prefix("wb/"))
                .unwrap_or(m.trim());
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
        if let Some(Value::Array(msgs)) = obj.get_mut("messages") {
            for m in msgs.iter_mut() {
                if let Some(Value::String(s)) = m.get_mut("content") {
                    *s = sanitize_harness_text(s);
                } else if let Some(Value::Array(blocks)) = m.get_mut("content") {
                    for b in blocks.iter_mut() {
                        if let Some(Value::String(t)) = b.get_mut("text") {
                            *t = sanitize_harness_text(t);
                        }
                    }
                }
            }
        }
    }
    out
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
                let idx = tc.get("index").and_then(|x| x.as_u64()).unwrap_or(fallback_i as u64) as usize;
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
}
