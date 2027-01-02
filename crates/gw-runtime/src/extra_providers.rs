//! Qoder（COSY + 三段体置换）、CodeArts（华为云码道 SDK-HMAC-SHA256 + DPoP OAuth）、
//! 豆包（Chromium Cookies/LevelDB 本地状态检测 + 额度查询 + 签到）与 JWT 解析工具。
//!
//! 本模块保持按需执行、零后台常驻开销。

use std::path::{Path, PathBuf};

use aes::cipher::{block_padding::Pkcs7, BlockEncryptMut, KeyIvInit};
use aes_gcm::aead::Aead;
use aes_gcm::Aes256Gcm;
use base64::Engine as _;
use chrono::Utc;
use hmac::{Hmac, Mac};
use md5::Md5;
use num_bigint::BigUint;
use p256::ecdsa::signature::Signer as _;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::harness_sanitize::{sanitize_openai_payload, trim_context_window, ToolAliasReverse};

// ════════════════════════════════════════════════════════════════════════════
// ① Qoder（COSY 签名 + Encode=1 三段置换 + SSE 信封拆包 + PKCE 设备流）
// ════════════════════════════════════════════════════════════════════════════

pub const QODER_CN_BASE: &str = "https://gateway.qoder.com.cn";
pub const QODER_GLOBAL_BASE: &str = "https://api3.qoder.sh";
pub const QODER_OPENAPI_BASE: &str = "https://openapi.qoder.com.cn";
pub const QODER_WEB_BASE: &str = "https://qoder.cn";
pub const QODER_CHAT_PATH: &str = "/algo/api/v2/service/pro/sse/agent_chat_generation?FetchKeys=llm_model_result&AgentId=agent_common&Encode=1";
pub const QODER_COSY_VERSION: &str = "1.1.38";
pub const QODER_CLIENT_COSY_VERSION: &str = "0.4.3";
pub const QODER_CLIENT_TYPE_GW: &str = "5";
pub const QODER_CLIENT_TYPE_API: &str = "10";
pub const QODER_DEVICE_AUTH_CLIENT_ID: &str = "732aef47-9cf2-46a2-95fe-4cebb5d0d1fa";
pub const QODER_MAX_OUTPUT_TOKENS: i64 = 32_768;

const QODER_RSA_MODULUS_HEX: &str = "c0f22307e5cd362e296bb04470f6de8fbf935ce24e8fcf511a0e2701329769c4a76e499bb938036a52af1eaf818cf79a2600620e3ce87e371d2ca6d85803606a1b3fa5e874643c9ed2db7e85673ef7227fca56e2e7c08f0927609bb896a9f24be1782099a66016a5bfdc3f1ff756bfc9e88d7b5dc5be30bf45a0223a00ebcecf";
const QODER_RSA_EXPONENT: u32 = 65537;
const QODER_CUSTOM_ALPHABET: &[u8] = b"_doRTgHZBKcGVjlvpC,@aFSx#DPuNJme&i*MzLOEn)sUrthbf%Y^w.(kIQyXqWA!";
const QODER_STD_ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub const QODER_BUILTIN_MODELS: &[&str] = &[
    "Qwen4-Max",
    "Qwen3.8-Max",
    "Qwen3.8-Flash",
    "DeepSeek-V4-Pro",
    "DeepSeek-Flash",
    "Kimi-K3.1-Pro",
    "GLM-5.4",
    "Step-5-Preview",
    "MiniMax-M3.1-Flash",
    "HungerG",
];

/// v0.2.550：剥掉本地 JSON 凭证文件可能带的前导 UTF-8 BOM（Windows 记事本常见）；
/// 无 BOM 时原样返回（逐位不变）。
fn strip_utf8_bom(raw: &str) -> &str {
    raw.strip_prefix('\u{feff}').unwrap_or(raw)
}

/// v0.2.666：Qoder / CodeArts OAuth 轮询与刷新统一浏览器 UA。
pub const V666_OAUTH_BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36";

/// v0.2.666：OAuth 轮询/刷新通用浏览器请求头（UA / Accept / Origin / Referer / Client-Hints）。
pub fn v666_oauth_browser_headers(origin: &str, referer: &str) -> Vec<(&'static str, String)> {
    vec![
        ("user-agent", V666_OAUTH_BROWSER_UA.to_string()),
        ("accept", "application/json, text/plain, */*".to_string()),
        ("accept-language", "zh-CN,zh;q=0.9,en;q=0.8".to_string()),
        ("origin", origin.to_string()),
        ("referer", referer.to_string()),
        (
            "sec-ch-ua",
            "\"Chromium\";v=\"147\", \"Not.A/Brand\";v=\"24\", \"Google Chrome\";v=\"147\"".to_string(),
        ),
        ("sec-ch-ua-mobile", "?0".to_string()),
        ("sec-ch-ua-platform", "\"Windows\"".to_string()),
    ]
}

pub fn resolve_qoder_model_key(model: &str) -> (String, String, bool) {
    let norm: String = model
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_ascii_lowercase();
    match norm.as_str() {
        "qwen4max" | "qmodellatest" => ("Qwen4-Max".into(), "qmodel_latest".into(), true),
        "qwen3.8max" | "qmodel38max" => ("Qwen3.8-Max".into(), "qmodel_38max".into(), true),
        "qwen3.8flash" | "qfmodel" => ("Qwen3.8-Flash".into(), "qfmodel".into(), true),
        "deepseekv4pro" | "dmodel" => ("DeepSeek-V4-Pro".into(), "dmodel".into(), true),
        "deepseekflash" | "deepseek4.1flash" | "dfmodel" => ("DeepSeek-Flash".into(), "dfmodel".into(), false),
        "kimik3.1pro" | "kimik3" | "kmodellate" | "kmodelfull" | "kmodelflash" | "kmodellatest" => {
            ("Kimi-K3.1-Pro".into(), "kmodel_latest".into(), false)
        }
        "glm5.4" | "glm5.3" | "gmodellatest" | "gmodel" => ("GLM-5.4".into(), "gmodel_latest".into(), true),
        "step5preview" | "jmodel" => ("Step-5-Preview".into(), "jmodel".into(), true),
        "minimaxm3.1flash" | "minimaxm2.7" | "mmodel" => ("MiniMax-M3.1-Flash".into(), "mmodel".into(), true),
        "hungerg" | "hmodel" => ("HungerG".into(), "hmodel".into(), true),
        _ => (model.to_string(), model.to_string(), false),
    }
}

/// 三段轮转 + 自定义字母替换（`Encode=1` 请求体编码）。
pub fn encode_qoder_body(payload: &[u8]) -> Vec<u8> {
    let standard = base64::engine::general_purpose::STANDARD.encode(payload);
    let bytes = standard.as_bytes();
    let length = bytes.len();
    if length == 0 {
        return Vec::new();
    }
    let third = length / 3;
    let mut table = [0u8; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        *slot = i as u8;
    }
    for (i, ch) in QODER_STD_ALPHABET.iter().enumerate() {
        table[*ch as usize] = QODER_CUSTOM_ALPHABET[i];
    }
    table[b'=' as usize] = b'$';

    let mut out = Vec::with_capacity(length);
    for i in (length - third)..length {
        out.push(table[bytes[i] as usize]);
    }
    for i in third..(length - third) {
        out.push(table[bytes[i] as usize]);
    }
    for i in 0..third {
        out.push(table[bytes[i] as usize]);
    }
    out
}

pub fn qoder_signature_path(request_url: &str) -> Result<String, String> {
    let parsed = url::Url::parse(request_url).map_err(|_| "Qoder 请求地址无效".to_string())?;
    let path = parsed.path();
    Ok(path
        .strip_prefix("/algo")
        .map(str::to_string)
        .unwrap_or_else(|| path.to_string()))
}

fn qoder_machine_os() -> String {
    let arch = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x86_64" };
    let platform = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    };
    format!("{arch}_{platform}")
}

fn random_hex(bytes_len: usize) -> String {
    let mut out = String::with_capacity(bytes_len * 2);
    while out.len() < bytes_len * 2 {
        out.push_str(&uuid_v4_simple());
    }
    out.truncate(bytes_len * 2);
    out
}

fn uuid_v4_simple() -> String {
    let a: u64 = rand::random();
    let b: u64 = rand::random();
    let b1 = ((a & 0xFFFF_FFFF_FFFF_0FFF) | 0x0000_0000_0000_4000).to_be_bytes();
    let b2 = ((b & 0x3FFF_FFFF_FFFF_FFFF) | 0x8000_0000_0000_0000).to_be_bytes();
    let mut all = [0u8; 16];
    all[..8].copy_from_slice(&b1);
    all[8..].copy_from_slice(&b2);
    all.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn uuid_v4_hyphenated() -> String {
    let s = uuid_v4_simple();
    format!("{}-{}-{}-{}-{}", &s[0..8], &s[8..12], &s[12..16], &s[16..20], &s[20..32])
}

fn aes128_cbc_base64(key16: &str, plaintext: &[u8]) -> Result<String, String> {
    if key16.len() != 16 {
        return Err("Qoder AES 密钥长度必须为 16 字节".into());
    }
    let key = key16.as_bytes();
    let ciphertext = cbc::Encryptor::<aes::Aes128>::new_from_slices(key, key)
        .map_err(|e| format!("AES 初始化失败: {e}"))?
        .encrypt_padded_vec_mut::<Pkcs7>(plaintext);
    Ok(base64::engine::general_purpose::STANDARD.encode(&ciphertext))
}

/// v0.2.648：RSA 密文左侧补零偏移量（纯函数，`rsa_encrypt_base64` 内联
/// `key_len.saturating_sub(raw.len())` 抽离）。
///
/// 全 `usize` 域与旧内联式逐位一致：
/// - `raw_len <= key_len`（含恰好等长 `raw_len == key_len`）→ `key_len - raw_len`（左补零个数）；
/// - `raw_len > key_len`（极端输入）→ 饱和为 0（不 panic、不回绕）。
pub fn v648_rsa_left_pad_offset(key_len: usize, raw_len: usize) -> usize {
    key_len.saturating_sub(raw_len)
}

fn rsa_encrypt_base64(plaintext: &str) -> Result<String, String> {
    let modulus = BigUint::parse_bytes(QODER_RSA_MODULUS_HEX.as_bytes(), 16)
        .ok_or_else(|| "Qoder RSA 公钥解析失败".to_string())?;
    let key_len = modulus.bits().div_ceil(8) as usize;
    let message = plaintext.as_bytes();
    if message.len() + 11 > key_len {
        return Err("Qoder RSA 明文超长".into());
    }
    let ps_len = key_len - 3 - message.len();
    let mut ps = vec![0u8; ps_len];
    for b in ps.iter_mut() {
        let mut r: u8 = rand::random();
        if r == 0 {
            r = 1;
        }
        *b = r;
    }
    let mut encoded = Vec::with_capacity(key_len);
    encoded.push(0x00);
    encoded.push(0x02);
    encoded.extend_from_slice(&ps);
    encoded.push(0x00);
    encoded.extend_from_slice(message);

    let cipher = BigUint::from_bytes_be(&encoded).modpow(&BigUint::from(QODER_RSA_EXPONENT), &modulus);
    let raw = cipher.to_bytes_be();
    let mut out = vec![0u8; key_len];
    let offset = v648_rsa_left_pad_offset(key_len, raw.len());
    let take = raw.len().min(key_len);
    out[offset..].copy_from_slice(&raw[raw.len() - take..]);
    Ok(base64::engine::general_purpose::STANDARD.encode(&out))
}

/// 构造 Qoder 推理网关 19 条 COSY 签名头。
pub fn build_qoder_cosy_headers(
    encoded_body: Option<&[u8]>,
    request_url: &str,
    uid: &str,
    auth_token: &str,
    machine_id: &str,
    name: &str,
    email: &str,
) -> Result<Vec<(String, String)>, String> {
    if auth_token.trim().is_empty() {
        return Err("Qoder 账号缺少访问令牌".into());
    }
    let eff_uid = if uid.trim().is_empty() { "0" } else { uid.trim() };
    let eff_mid = if machine_id.trim().is_empty() {
        "00000000-0000-4000-8000-000000000000"
    } else {
        machine_id.trim()
    };
    let aes_key = random_hex(8); // 16 ASCII hex chars
    let j = |s: &str| serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into());
    let user_info = format!(
        "{{\"uid\":{},\"security_oauth_token\":{},\"name\":{},\"aid\":\"\",\"email\":{}}}",
        j(eff_uid),
        j(auth_token.trim()),
        j(name),
        j(email),
    );
    let info = aes128_cbc_base64(&aes_key, user_info.as_bytes())?;
    let cosy_key = rsa_encrypt_base64(&aes_key)?;
    let request_id = uuid_v4_hyphenated();
    let ts = Utc::now().timestamp().to_string();
    let payload_src = format!(
        "{{\"version\":\"v1\",\"requestId\":\"{request_id}\",\"info\":\"{info}\",\"cosyVersion\":\"{QODER_COSY_VERSION}\",\"ideVersion\":\"\"}}"
    );
    let payload = base64::engine::general_purpose::STANDARD.encode(payload_src.as_bytes());
    let sig_path = qoder_signature_path(request_url)?;
    let body_bytes = encoded_body.unwrap_or(&[]);

    let mut md5 = Md5::new();
    md5.update(payload.as_bytes());
    md5.update(b"\n");
    md5.update(cosy_key.as_bytes());
    md5.update(b"\n");
    md5.update(ts.as_bytes());
    md5.update(b"\n");
    md5.update(body_bytes);
    md5.update(b"\n");
    md5.update(sig_path.as_bytes());
    let sig = format!("{:x}", md5.finalize());

    let mut b_md5 = Md5::new();
    b_md5.update(body_bytes);
    let body_hash = format!("{:x}", b_md5.finalize());

    Ok(vec![
        ("Authorization".into(), format!("Bearer COSY.{payload}.{sig}")),
        ("Cosy-Key".into(), cosy_key),
        ("Cosy-User".into(), eff_uid.into()),
        ("Cosy-Date".into(), ts),
        ("Cosy-Version".into(), QODER_COSY_VERSION.into()),
        ("Cosy-Machineid".into(), eff_mid.into()),
        ("Cosy-Machinetoken".into(), eff_mid.into()),
        ("Cosy-Machinetype".into(), QODER_CLIENT_TYPE_GW.into()),
        ("Cosy-Machineos".into(), qoder_machine_os()),
        ("Cosy-Clienttype".into(), QODER_CLIENT_TYPE_GW.into()),
        ("Cosy-Clientip".into(), "127.0.0.1".into()),
        ("Cosy-Bodyhash".into(), body_hash),
        ("Cosy-Bodylength".into(), body_bytes.len().to_string()),
        ("Cosy-Sigpath".into(), sig_path),
        ("Cosy-Data-Policy".into(), "disagree".into()),
        ("Cosy-Organization-Id".into(), String::new()),
        ("Cosy-Organization-Tags".into(), String::new()),
        ("Login-Version".into(), "v2".into()),
        ("X-Request-Id".into(), request_id),
    ])
}

/// 组装 Qoder 对话请求体并做防风控清洗 + `Encode=1` 编码。
pub fn prepare_qoder_chat_body(
    openai_body: &Value,
    model: &str,
    user_id: &str,
    seed: u64,
    aggressive: bool,
) -> (Vec<u8>, ToolAliasReverse) {
    let mut clean = openai_body.clone();
    let rev = sanitize_openai_payload(&mut clean, seed, aggressive, true);
    let _ = trim_context_window(&mut clean, 128_000);

    let (_disp, upstream_key, is_reasoning) = resolve_qoder_model_key(model);
    let messages = clean
        .get("messages")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let tools = clean.get("tools").and_then(Value::as_array).cloned().unwrap_or_default();
    let max_tokens = clean
        .get("max_tokens")
        .or_else(|| clean.get("max_completion_tokens"))
        .and_then(Value::as_i64)
        .filter(|v| *v > 0)
        .map(v658_qoder_max_tokens_cap)
        .unwrap_or(QODER_MAX_OUTPUT_TOKENS);

    let text_of_content = |c: &Value| -> String {
        match c {
            Value::String(s) => s.clone(),
            Value::Array(arr) => arr
                .iter()
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        }
    };
    let first_user_text = messages
        .iter()
        .find(|m| m.get("role").and_then(Value::as_str) == Some("user"))
        .and_then(|m| m.get("content"))
        .map(text_of_content)
        .unwrap_or_default();
    let last_user_text = messages
        .iter()
        .rev()
        .find(|m| m.get("role").and_then(Value::as_str) == Some("user"))
        .and_then(|m| m.get("content"))
        .map(text_of_content)
        .unwrap_or_default();

    let mut params = serde_json::Map::new();
    params.insert("max_tokens".into(), json!(max_tokens));
    if let Some(effort) = clean
        .get("reasoning_effort")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        params.insert("enable_thinking".into(), json!(true));
        params.insert("reasoning_effort".into(), json!(effort));
    }

    let mut rec_h = Sha256::new();
    rec_h.update(upstream_key.as_bytes());
    rec_h.update(last_user_text.as_bytes());
    let rec_id: String = format!("{:x}", rec_h.finalize()).chars().take(16).collect();
    let sess_seed = clean
        .get("session_id")
        .or_else(|| clean.get("user"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| first_user_text.clone());
    let mut sess_h = Sha256::new();
    sess_h.update(user_id.as_bytes());
    sess_h.update(b":");
    sess_h.update(upstream_key.as_bytes());
    sess_h.update(b":");
    sess_h.update(sess_seed.as_bytes());
    let sess_hex: String = format!("{:x}", sess_h.finalize());
    let sess_id = format!("{}-{}-{}-{}-{}", &sess_hex[0..8], &sess_hex[8..12], &sess_hex[12..16], &sess_hex[16..20], &sess_hex[20..32]);

    let raw_env = json!({
        "request_id": uuid_v4_hyphenated(),
        "request_set_id": rec_id,
        "chat_record_id": rec_id,
        "session_id": sess_id,
        "stream": true,
        "chat_task": "common",
        "is_reply": true,
        "is_retry": false,
        "source": 1,
        "version": "3",
        "session_type": "common",
        "agent_id": "agent_common",
        "task_id": "common",
        "code_language": "",
        "chat_prompt": "",
        "image_urls": Value::Null,
        "aliyun_user_type": "",
        "system": "",
        "messages": messages,
        "tools": tools,
        "parameters": params,
        "chat_context": {
            "chatPrompt": "",
            "imageUrls": Value::Null,
            "extra": {
                "context": [],
                "modelConfig": { "key": upstream_key, "is_reasoning": is_reasoning },
                "originalContent": last_user_text,
            },
            "features": [],
            "text": last_user_text,
        },
        "model_config": {
            "key": upstream_key,
            "is_reasoning": is_reasoning,
            "is_vl": true,
            "source": "system",
            "format": "openai"
        },
        "business": {
            "product": "cli",
            "version": "1.0.0",
            "type": "agent",
            "stage": "start",
            "id": uuid_v4_hyphenated(),
            "name": last_user_text.chars().take(30).collect::<String>(),
            "begin_at": Utc::now().timestamp_millis(),
        },
        "uid": user_id,
    });
    let raw_bytes = serde_json::to_vec(&raw_env).unwrap_or_default();
    (encode_qoder_body(&raw_bytes), rev)
}

pub enum QoderSseUnwrapped {
    Skip,
    Done,
    Chunk(Value),
    Err(u16, String),
}

/// 解析 Qoder 上游顶层错误 `{"error":{"code":403,"message":"<嵌套 JSON 字符串>"}}`。
/// 上游把 10605 RESOURCE_LIMIT / 排队信息包在三层嵌套的 JSON 字符串里，这里逐层拆开，
/// 返回 (建议 HTTP 状态码, 可读消息)。403/10605 排队 → 429（可切换账号重试）；其他 → 502。
pub fn qoder_parse_upstream_error(msg: &str) -> (u16, String) {
    let mut cur = msg.trim().to_string();
    let mut top_code: Option<String> = None;
    let mut inner_code: Option<String> = None;
    let mut fields: Option<serde_json::Value> = None;
    for _ in 0..4 {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&cur) else { break };
        let Some(obj) = v.as_object() else { break };
        // `{"error":{code,message}}` 外层：直接钻进 error 对象
        if let Some(err) = obj.get("error") {
            let nxt = match err {
                Value::String(s) => s.trim().to_string(),
                other => other
                    .get("message")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| other.to_string()),
            };
            if !nxt.is_empty() && nxt != cur {
                cur = nxt;
                continue;
            }
        }
        if let Some(c) = obj.get("code").or_else(|| obj.get("errorCode")) {
            let cs = c.as_str().map(str::to_string).unwrap_or_else(|| c.to_string());
            if !cs.is_empty() {
                if top_code.is_none() {
                    top_code = Some(cs);
                } else if inner_code.is_none() && top_code.as_deref() != Some(cs.as_str()) {
                    inner_code = Some(cs);
                }
            }
        }
        if obj.contains_key("isQueued") || obj.contains_key("subCode") || obj.contains_key("retryAfterSeconds") {
            fields = Some(v.clone());
            break;
        }
        let Some(next) = obj.get("message").and_then(|m| m.as_str()) else { break };
        let nt = next.trim();
        if nt.is_empty() || nt == cur { break; }
        cur = nt.to_string();
    }
    let sub_code = fields
        .as_ref()
        .and_then(|v| v.get("subCode"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let queued = fields
        .as_ref()
        .and_then(|v| v.get("isQueued"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let retry = fields
        .as_ref()
        .and_then(|v| v.get("retryAfterSeconds").or_else(|| v.get("waitTime")))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let codes = [top_code.clone().unwrap_or_default(), inner_code.clone().unwrap_or_default()];
    let is_resource = codes.iter().any(|c| c == "10605") || sub_code == "RESOURCE_LIMIT" || queued;
    if is_resource {
        let mut parts: Vec<String> = Vec::new();
        if sub_code == "RESOURCE_LIMIT" {
            parts.push("RESOURCE_LIMIT".into());
        }
        if codes.iter().any(|c| c == "10605") {
            parts.push("code 10605".into());
        }
        if queued {
            parts.push("排队中".into());
        }
        let mut detail = format!("Qoder 上游资源排队/限流 ({})", parts.join(" / "));
        if retry > 0 {
            detail.push_str(&format!("，约 {retry} 秒后可重试"));
        }
        return (429, detail);
    }
    let mut detail = String::from("Qoder 上游错误");
    if let Some(c) = top_code {
        detail.push_str(&format!(" (code {c})"));
    }
    let shown = cur.chars().take(240).collect::<String>();
    if !shown.is_empty() {
        detail.push_str(": ");
        detail.push_str(&shown);
    }
    (502, detail)
}

/// 拆解 Qoder `{statusCodeValue, body}` 外层信封。顶层 `{error:{code,message}}` 归为 `Err`
/// （修复 10605 RESOURCE_LIMIT 排队帧被跳过导致空内容 200 的问题）。
pub fn qoder_unwrap_sse_data(data: &str) -> QoderSseUnwrapped {
    let trimmed = data.trim();
    if trimmed.is_empty() {
        return QoderSseUnwrapped::Skip;
    }
    if trimmed == "[DONE]" {
        return QoderSseUnwrapped::Done;
    }
    let Ok(env) = serde_json::from_str::<Value>(trimmed) else {
        return QoderSseUnwrapped::Skip;
    };
    if let Some(err) = env.get("error") {
        return qoder_err_from_value(err);
    }
    if let Some(st) = env.get("statusCodeValue").and_then(Value::as_i64) {
        if st != 200 {
            let msg = env
                .get("body")
                .map(|b| b.as_str().map(str::to_string).unwrap_or_else(|| b.to_string()))
                .unwrap_or_default();
            let code = if (100..=599).contains(&st) { st as u16 } else { 502 };
            // 外层状态码可能是 403/500，但内层是 10605 RESOURCE_LIMIT 排队 → 统一按 429 暴露；
            // 其余保持原有行为：状态码取外层，消息取 body 原文（既有单测依赖）。
            let (pcode, detail) = qoder_parse_upstream_error(&msg);
            if pcode == 429 {
                return QoderSseUnwrapped::Err(429, detail);
            }
            return QoderSseUnwrapped::Err(code, msg);
        }
    }
    let Some(inner) = env.get("body") else {
        return QoderSseUnwrapped::Skip;
    };
    if inner.as_str() == Some("[DONE]") {
        return QoderSseUnwrapped::Done;
    }
    if inner.is_null() {
        return QoderSseUnwrapped::Skip;
    }
    match inner {
        Value::String(s) => match serde_json::from_str::<Value>(s) {
            // 信封 body 本身也可能是 `{"error":{...}}`（10605 RESOURCE_LIMIT 实际就走这层）
            Ok(v) => qoder_finalize_chunk(v),
            Err(_) => QoderSseUnwrapped::Skip,
        },
        other => qoder_finalize_chunk(other.clone()),
    }
}

/// 把 `error` 字段（字符串或 `{code,message}` 对象）归一为 `QoderSseUnwrapped::Err`。
fn qoder_err_from_value(err: &Value) -> QoderSseUnwrapped {
    let msg = match err {
        Value::String(s) => s.clone(),
        other => other
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| other.to_string()),
    };
    let (code, detail) = qoder_parse_upstream_error(&msg);
    QoderSseUnwrapped::Err(code, detail)
}

/// 解包后的 chunk 若自带 `error` 字段（如 `{statusCodeValue:200, body:"{\"error\":...}"}`），
/// 同样转为错误而不是作为普通 chunk 下发。
fn qoder_finalize_chunk(v: Value) -> QoderSseUnwrapped {
    if let Some(err) = v.get("error") {
        return qoder_err_from_value(err);
    }
    // 有些错误帧没有 `error` 外壳，直接是嵌套的 `{code:"403",message:"{...10605...}"}`
    if v.get("code").is_some() && v.get("message").is_some() {
        let (code, detail) = qoder_parse_upstream_error(&v.to_string());
        if code == 429 {
            return QoderSseUnwrapped::Err(code, detail);
        }
    }
    QoderSseUnwrapped::Chunk(v)
}

pub struct QoderDeviceFlowInfo {
    pub nonce: String,
    pub verifier: String,
    pub machine_id: String,
    pub auth_url: String,
}

pub fn qoder_start_device_flow() -> QoderDeviceFlowInfo {
    let verifier = random_hex(32);
    let nonce = uuid_v4_hyphenated();
    let machine_id = uuid_v4_hyphenated();
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(Sha256::digest(verifier.as_bytes()));
    let device_url = format!(
        "{QODER_WEB_BASE}/device/selectAccounts?challenge={challenge}&challenge_method=S256&nonce={nonce}&machine_id={machine_id}&directLogin=true&client_id={QODER_DEVICE_AUTH_CLIENT_ID}"
    );
    let cb_enc = crate::trae_auth::url_encode(&device_url);
    let auth_url = format!("{QODER_WEB_BASE}/sso/login/aliyun?oauth_callback={cb_enc}");
    QoderDeviceFlowInfo {
        nonce,
        verifier,
        machine_id,
        auth_url,
    }
}

pub async fn qoder_poll_device_flow(
    client: &Client,
    nonce: &str,
    verifier: &str,
    machine_id: &str,
) -> Result<Option<(String, Option<String>, Option<u64>, Option<String>, String)>, String> {
    let url = format!(
        "{QODER_OPENAPI_BASE}/api/v1/deviceToken/poll?nonce={}&verifier={}&challenge_method=S256",
        crate::trae_auth::url_encode(nonce),
        crate::trae_auth::url_encode(verifier)
    );
    let mut req = client
        .get(&url)
        .header("Cosy-ClientType", QODER_CLIENT_TYPE_API)
        .header("Cosy-Version", QODER_CLIENT_COSY_VERSION)
        .header("Cosy-MachineId", machine_id);
    for (k, val) in v666_oauth_browser_headers(QODER_WEB_BASE, &format!("{QODER_WEB_BASE}/")) {
        req = req.header(k, val);
    }
    // v0.2.670：轮询错误统一走结构化 fatal/retryable 分类，供上层区分致命错误与可重试抖动。
    let resp = req
        .send()
        .await
        .map_err(|e| v668_qoder_refresh_error(0, "轮询", &e.to_string()))?;
    let status = resp.status().as_u16();
    if status == 404 {
        return Ok(None);
    }
    if !(200..300).contains(&status) {
        let t = resp.text().await.unwrap_or_default();
        return Err(v668_qoder_refresh_error(status, "轮询", &t));
    }
    let v: Value = resp
        .json()
        .await
        .map_err(|e| v668_qoder_refresh_error(status, "轮询解析", &e.to_string()))?;
    let tok = v
        .get("token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| v668_qoder_refresh_error(status, "轮询", &format!("响应缺少 token: {v}")))?
        .to_string();
    // v0.2.673：空白 refresh_token 视为缺失，不写入账号。
    let rt = v673_qoder_rotated_rt(&v);
    // v0.2.666：统一解析 expires_at / expires_in（原仅 expires_in），上层缺失时回落 3600s。
    // v0.2.671：已过期 / 0 的绝对时间视为无效，交上层回落 3600s，避免登录完成即临期。
    let exp = qoder_exp_valid(&v, qoder_now_unix());
    let uid = v.get("user_id").and_then(Value::as_str).map(str::to_string);
    let label = v
        .get("name")
        .or_else(|| v.get("email"))
        .and_then(Value::as_str)
        .unwrap_or("Qoder Account")
        .to_string();
    Ok(Some((tok, rt, exp, uid, label)))
}

/// v0.2.668：Qoder 刷新 / PAT 换票失败结构化分类。
/// - `status == 0`（网络/响应解析等无明确 HTTP 状态）与 429/5xx 一律 `[retryable]`，
///   即使响应体回显 `invalid_grant` 也不误标需重新登录；
/// - 401/403 或 4xx（非 429）且响应体含 refresh token 失效关键词时 `[fatal]`；
/// - 其余 4xx `[retryable]`。文本裁剪到 240 字符，避免把整段异常回包写进账号状态。
pub(crate) fn v668_qoder_refresh_error(status: u16, op: &str, detail: &str) -> String {
    let lower = detail.to_ascii_lowercase();
    let body_fatal = [
        "invalid_grant",
        "invalid_token",
        "expired_token",
        "token_expired",
        "refresh_token_expired",
        "invalid token",
        "token invalid",
        "invalid refresh token",
        "refresh token invalid",
        "refresh_token invalid",
        "refresh token expired",
        "refresh_token expired",
        "revoked",
        "access_denied",
        "unauthorized",
        "已失效",
        "已过期",
        "已被撤销",
        // v0.2.672：与 subscriptions.rs 设备凭据 / 缺 refresh_token 致命词对齐。
        "设备凭据",
        "devicecredential",
        "device_credential",
        "device credential",
        "缺少 refresh_token",
        "未携带 refresh_token",
    ]
    .iter()
    .any(|p| lower.contains(p));
    let transient_status = status == 0 || status == 429 || (500..600).contains(&status);
    let fatal = !transient_status && (status == 401 || status == 403 || body_fatal);
    let tag = if fatal { "fatal" } else { "retryable" };
    let clipped: String = detail.trim().chars().take(240).collect();
    format!("Qoder {op} 失败 (status={status}, [{tag}]): {clipped}")
}

/// v0.2.674：2xx 响应中的显式业务错误判定（纯函数）。
/// `error` / `errMsg` 等字段非空，或 `code` / `errcode` / `errorCode` 存在且不是成功值
/// （0 / 200 / "0" / "200" / "ok" / "success"）时视为业务失败，
/// 避免 2xx + 残留 token 被当成刷新/换票成功。
fn v674_qoder_business_error(v: &Value) -> bool {
    for key in ["error", "errMsg", "errmsg", "error_description"] {
        let Some(raw) = v.get(key) else {
            continue;
        };
        let present = match raw {
            Value::Null => false,
            Value::String(s) => !s.trim().is_empty(),
            Value::Object(m) => !m.is_empty(),
            Value::Array(a) => !a.is_empty(),
            _ => false,
        };
        if present {
            return true;
        }
    }
    for key in ["code", "errcode", "errCode", "errorCode", "error_code"] {
        let Some(raw) = v.get(key) else {
            continue;
        };
        if raw.is_null() {
            continue;
        }
        let ok = match raw {
            Value::Number(n) => n.as_i64().is_some_and(|c| c == 0 || c == 200),
            Value::String(s) => matches!(
                s.trim().to_ascii_lowercase().as_str(),
                "0" | "200" | "ok" | "success"
            ),
            _ => false,
        };
        if !ok {
            return true;
        }
    }
    false
}

/// v0.2.669：从 Qoder 换票/刷新响应中校验 HTTP 状态并提取非空 token。
/// 旧逻辑不检查状态码且接受空字符串：错误响应里若恰好带 `token` 键，或 200 返回
/// `{"token":""}`，都会被当成刷新成功，写入空 access_token 并清掉错误态。
/// v0.2.674：2xx 响应带显式业务错误码/error 字段时同样判失败，不因残留 token 短路成成功。
pub(crate) fn v669_qoder_token_from_response(status: u16, op: &str, v: &Value) -> Result<String, String> {
    if !(200..300).contains(&status) || v674_qoder_business_error(v) {
        return Err(v668_qoder_refresh_error(status, op, &v.to_string()));
    }
    ["token", "access_token", "device_token"]
        .iter()
        .find_map(|k| v.get(*k).and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| v668_qoder_refresh_error(status, op, &v.to_string()))
}

pub async fn qoder_refresh_with_rt(
    client: &Client,
    refresh_or_pat: &str,
    machine_id: &str,
) -> Result<(String, Option<String>, Option<u64>), String> {
    if refresh_or_pat.trim().starts_with("pt-") {
        let url = format!("{QODER_OPENAPI_BASE}/api/v1/deviceToken/exchange");
        let mut req = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", refresh_or_pat.trim()))
            .header("Cosy-ClientType", QODER_CLIENT_TYPE_API)
            .header("Cosy-MachineId", machine_id);
        for (k, val) in v666_oauth_browser_headers(QODER_WEB_BASE, &format!("{QODER_WEB_BASE}/")) {
            req = req.header(k, val);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| v668_qoder_refresh_error(0, "PAT 换取令牌", &e.to_string()))?;
        let st = resp.status();
        let v: Value = resp
            .json()
            .await
            .map_err(|e| v668_qoder_refresh_error(st.as_u16(), "PAT 解析", &e.to_string()))?;
        let tok = v669_qoder_token_from_response(st.as_u16(), "PAT 换票", &v)?;
        // v0.2.666：上游未给过期时间时保守回落 3600s（旧值 86_000s 过长）。
        // v0.2.671：已过期 / 0 的绝对时间同样回落 3600s。
        let now = qoder_now_unix();
        let exp = qoder_exp_valid(&v, now).unwrap_or_else(|| now.saturating_add(3600));
        return Ok((tok, Some(refresh_or_pat.to_string()), Some(exp)));
    }
    let url = format!("{QODER_OPENAPI_BASE}/api/v1/deviceToken/refresh");
    let mut req = client
        .post(&url)
        .header("Cosy-ClientType", QODER_CLIENT_TYPE_API)
        .header("Cosy-MachineId", machine_id);
    for (k, val) in v666_oauth_browser_headers(QODER_WEB_BASE, &format!("{QODER_WEB_BASE}/")) {
        req = req.header(k, val);
    }
    let resp = req
        .json(&json!({ "refresh_token": refresh_or_pat }))
        .send()
        .await
        .map_err(|e| v668_qoder_refresh_error(0, "刷新", &e.to_string()))?;
    let st = resp.status();
    let v: Value = resp
        .json()
        .await
        .map_err(|e| v668_qoder_refresh_error(st.as_u16(), "刷新解析", &e.to_string()))?;
    // 真实响应：{device_token, refresh_token, token_type, expires_at(RFC3339), ...}
    let tok = v669_qoder_token_from_response(st.as_u16(), "刷新", &v)?;
    // v0.2.673：上游未轮换或返回空白 refresh_token 时回传 None，由上层保留旧 refresh_token。
    let rt = v673_qoder_rotated_rt(&v);
    // v0.2.666：刷新响应缺失过期时间时保守回落 3600s，避免 expires_at 永久为空。
    // v0.2.671：已过期 / 0 的绝对时间同样回落 3600s，避免刷新完成后立刻再次临期。
    let now = qoder_now_unix();
    let exp = qoder_exp_valid(&v, now).unwrap_or_else(|| now.saturating_add(3600));
    Ok((tok, rt, Some(exp)))
}

/// v0.2.576：Qoder 过期时间字段归一 —— 先去首尾空白，再仅剥一层前导 UTF-8 BOM，再 trim。
/// 常规输入与旧写法 `raw.trim()` 逐字节相同；双 BOM 只剥一层。
fn trim_qoder_exp_text(raw: &str) -> &str {
    let t = raw.trim();
    t.strip_prefix('\u{feff}').unwrap_or(t).trim()
}

/// v0.2.576：有限非负浮点转 u64 的饱和转换。
/// NaN / -Inf / 负数回落 0；+Inf 与 >= 2^64 的有限数饱和到 u64::MAX（不再依赖 `as` 转换语义）；
/// 常规有限非负输入小数截断，逐位等于旧写法 `f as u64`。
fn f64_to_u64_sat(f: f64) -> u64 {
    if f.is_nan() || f <= 0.0 {
        0
    } else if f >= u64::MAX as f64 {
        u64::MAX
    } else {
        f as u64
    }
}

/// 从 Qoder 令牌响应里解析过期时间（expires_at RFC3339 / 毫秒时间戳 / expires_in 秒）。
fn qoder_exp_from(v: &Value) -> Option<u64> {
    qoder_exp_from_at(v, qoder_now_unix())
}

/// v0.2.672：可注入 `now` 的解析版本，保证 `expires_in` 相对秒数与 `qoder_exp_valid`
/// 使用同一个基准时钟（旧写法在单测/边界时刻下会与传入的 now 不一致）。
fn qoder_exp_from_at(v: &Value, now: u64) -> Option<u64> {
    if let Some(e) = v.get("expires_at") {
        if let Some(raw) = e.as_str() {
            // v0.2.552：先 trim 再试 RFC3339 / 整数，避免带首尾空白的合法时间被丢弃。
            // v0.2.576：改走 trim_qoder_exp_text（额外仅剥一层前导 BOM）；常规输入逐字节不变。
            let s = trim_qoder_exp_text(raw);
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
                return u64::try_from(dt.timestamp()).ok();
            }
            if let Ok(n) = s.parse::<u64>() {
                return Some(if n > 10_000_000_000 { n / 1000 } else { n });
            }
        }
        if let Some(n) = e.as_u64() {
            return Some(if n > 10_000_000_000 { n / 1000 } else { n });
        }
    }
    v.get("expires_in").and_then(|x| expires_in_unix(x, now))
}

/// v0.2.671：只接受严格晚于 `now` 的绝对过期时间。
/// 上游返回 `expires_at = 0` / 过去时间（或 `expires_in = 0`）时返回 None，
/// 由调用方回落 3600s，避免登录/刷新完成后 token 立刻被判定临期而反复刷新。
fn qoder_exp_valid(v: &Value, now: u64) -> Option<u64> {
    qoder_exp_from_at(v, now).filter(|e| *e > now)
}

/// v0.2.673：从 Qoder 响应提取非空 refresh_token（trim 后非空）。
/// 上游轮换响应里 `refresh_token: ""` / 纯空白 / 非字符串一律视为未轮换（None），
/// 避免上层把已有可用 refresh_token 覆盖成空串。
pub(crate) fn v673_qoder_rotated_rt(v: &Value) -> Option<String> {
    v.get("refresh_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// v0.2.528：当前 Unix 秒（1970 前系统时钟不再 `as u64` 回卷成极大值）。
fn qoder_now_unix() -> u64 {
    u64::try_from(Utc::now().timestamp()).unwrap_or(0)
}

/// v0.2.528：把 `expires_in`（秒 / 毫秒整数、字符串数字或有限正浮点）转成绝对过期时间。
/// 旧写法直接 `now as u64 + secs` 在超大 / 负数输入下会溢出（debug panic）或回卷；
/// 非有限数 / 负数 / 非数字一律返回 None。`now` 由调用方注入便于单测。
fn expires_in_unix(e: &Value, now: u64) -> Option<u64> {
    let raw = match e {
        Value::Number(n) => {
            if let Some(u) = n.as_u64() {
                u
            } else {
                let f = n.as_f64()?;
                if !f.is_finite() || f < 0.0 {
                    return None;
                }
                // v0.2.576：饱和转换；常规有限非负输入与旧 `f as u64` 逐位一致。
                f64_to_u64_sat(f)
            }
        }
        Value::String(s) => {
            // v0.2.576：字符串分支改走 trim_qoder_exp_text（去空白 + 仅剥一层前导 BOM）。
            let t = trim_qoder_exp_text(s);
            if let Ok(u) = t.parse::<u64>() {
                u
            } else {
                let f = t.parse::<f64>().ok()?;
                if !f.is_finite() || f < 0.0 {
                    return None;
                }
                // v0.2.576：饱和转换；常规有限非负输入与旧 `f as u64` 逐位一致。
                f64_to_u64_sat(f)
            }
        }
        _ => return None,
    };
    let secs = v586_duration_secs(raw);
    Some(now.saturating_add(secs))
}

/// v0.2.586：把 `expires_in` 原始值归一为秒并封顶 100 年。
///
/// 大于 10_000_000 视作毫秒（整除以 1000），再钳到 `100 * 365 * 24 * 3600 = 3_153_600_000` 秒。
/// 全整数运算，`raw = 0` 返回 0，`raw = u64::MAX` 经除法后仍被上限钳住，无溢出。
fn v586_duration_secs(raw: u64) -> u64 {
    let secs = if raw > 10_000_000 { raw / 1000 } else { raw };
    secs.min(100 * 365 * 24 * 3600)
}

/// v0.2.658：Qoder 请求 `max_tokens` 上限钳位（纯函数）—— `v.min(QODER_MAX_OUTPUT_TOKENS)`。
///
/// 与旧内联 `.map(|v| v.min(QODER_MAX_OUTPUT_TOKENS))` 逐值一致（调用前已过滤为正数）：
/// 小于等于 32_768 原样返回，超过则封顶 32_768；含 `i64::MAX` 亦封顶，无算术溢出。
pub fn v658_qoder_max_tokens_cap(v: i64) -> i64 {
    v.min(QODER_MAX_OUTPUT_TOKENS)
}

#[derive(Clone, Debug)]
pub struct LocalImportedToken {
    pub label: String,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<u64>,
    pub user_id: Option<String>,
    pub account_id: Option<String>,
    pub domain: Option<String>,
}

/// 扫描本机 Qoder 登录凭证（`~/.qoder` / `%APPDATA%/Qoder`）。
pub fn qoder_import_local() -> Result<LocalImportedToken, String> {
    let mut dirs_to_try: Vec<PathBuf> = Vec::new();
    if let Some(cfg) = dirs::config_dir() {
        dirs_to_try.push(cfg.join("Qoder"));
    }
    if let Some(home) = dirs::home_dir() {
        dirs_to_try.push(home.join(".qoder"));
        dirs_to_try.push(home.join(".config").join("Qoder"));
    }
    for root in dirs_to_try {
        for rel in [
            "SharedClientCache/auth.json",
            "User/globalStorage/storage.json",
            "auth.json",
        ] {
            let p = root.join(rel);
            let Ok(raw) = std::fs::read_to_string(&p) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<Value>(strip_utf8_bom(&raw)) else {
                continue;
            };
            if let Some(tok) = find_first_str(&v, &["token", "access_token", "accessToken", "security_oauth_token"]) {
                let uid = find_first_str(&v, &["user_id", "uid", "userId"]);
                let label = find_first_str(&v, &["email", "name", "nickname"])
                    .unwrap_or_else(|| "Qoder Local".into());
                let rt = find_first_str(&v, &["refresh_token", "refreshToken", "pat"]);
                return Ok(LocalImportedToken {
                    label,
                    access_token: tok,
                    refresh_token: rt,
                    expires_at: None,
                    user_id: uid,
                    account_id: find_first_str(&v, &["machine_id", "machineId"]),
                    domain: None,
                });
            }
        }
    }
    Err("未在本机 Qoder 目录找到登录凭据，请使用设备流登录或手动导入 PAT（pt-）".into())
}

// ════════════════════════════════════════════════════════════════════════════
// ② CodeArts 华为云码道（SDK-HMAC-SHA256 + STS/DPoP ES256 + 心跳名额管理）
// ════════════════════════════════════════════════════════════════════════════

pub const CODEARTS_SNAP_HOST: &str = "snap-access.cn-north-4.myhuaweicloud.com";
pub const CODEARTS_CHAT_PATH: &str = "/api/v2/chat/completions";
pub const CODEARTS_HEARTBEAT_PATH: &str = "/snap-manager/v1/chat-session/heartbeat";
pub const CODEARTS_MODEL_BUILTIN_PATH: &str = "/v1/model/builtin";
pub const CODEARTS_OPS_DELIVERY_PATH: &str = "/v1/ops/delivery";
pub const CODEARTS_OPS_CLAIM_PATH: &str = "/v1/ops/claim";
pub const CODEARTS_OPS_CONFIRM_PATH: &str = "/v1/ops/confirm";
pub const CODEARTS_CLIENT_ID: &str = "codearts-agent";
pub const CODEARTS_PORTAL_AUTHORIZE: &str = "https://codearts.huaweicloud.com/portal/authorize";
pub const CODEARTS_STS_TOKEN_ENDPOINT: &str = "https://sts.cn-north-4.myhuaweicloud.com/v1/oauth2/tokens";

pub const CODEARTS_BUILTIN_MODELS: &[&str] = &[
    "claude-sonnet-4-6",
    "claude-sonnet-4-5",
    "deepseek-v3.2",
    "deepseek-r1",
    "qwen3-coder-480b",
    "glm-4.7",
];

#[derive(Clone, Debug)]
pub struct CodeartsFingerprint {
    pub seed: String,
    pub user_agent: String,
}

impl CodeartsFingerprint {
    pub fn derive(account_seed: &str) -> Self {
        let digest = Sha256::digest(account_seed.as_bytes());
        let seed: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
        let user_agent = format!(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) CodeArts Agent/1.109.5 Chrome/126.0.6478.234 \
             Electron/31.7.7 Safari/537.36 device/{seed}"
        );
        Self { seed, user_agent }
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn rfc3986_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn canonical_query_str(parsed: &url::Url) -> String {
    let mut pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .map(|(k, v)| (rfc3986_encode(&k), rfc3986_encode(&v)))
        .collect();
    pairs.sort();
    pairs
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&")
}

/// CodeArts / Huawei APIG `SDK-HMAC-SHA256` 签名器（同时支持长期 AK/SK 与 OAuth STS 临时凭据）。
#[allow(clippy::too_many_arguments)]
pub fn sign_codearts_request(
    ak: &str,
    sk: &str,
    security_token: Option<&str>,
    account_id: &str,
    method: &str,
    url: &str,
    body: &[u8],
    extra_headers: &[(&str, &str)],
    sdk_date_override: Option<&str>,
) -> Result<Vec<(String, String)>, String> {
    if ak.trim().is_empty() || sk.trim().is_empty() {
        return Err("CodeArts 凭据缺少 AK 或 SK".into());
    }
    let parsed = url::Url::parse(url).map_err(|e| format!("CodeArts URL 无效: {e}"))?;
    let host = parsed.host_str().ok_or("CodeArts URL 缺少 host")?;
    let host_hdr = match parsed.port() {
        Some(p) => format!("{host}:{p}"),
        None => host.to_string(),
    };
    let sdk_date = sdk_date_override
        .map(str::to_string)
        .unwrap_or_else(|| Utc::now().format("%Y%m%dT%H%M%SZ").to_string());

    let mut headers: Vec<(String, String)> = Vec::new();
    for (k, v) in extra_headers {
        let lk = k.trim().to_ascii_lowercase();
        if lk.is_empty() || lk == "authorization" {
            continue;
        }
        headers.push((lk, v.trim().to_string()));
    }
    headers.push(("host".into(), host_hdr));
    if !headers.iter().any(|(k, _)| k == "content-type") {
        headers.push(("content-type".into(), "application/json".into()));
    }
    headers.retain(|(k, _)| k != "x-sdk-date");
    headers.push(("x-sdk-date".into(), sdk_date.clone()));

    let st = security_token.map(str::trim).filter(|s| !s.is_empty());
    let payload_hash = hex_lower(&Sha256::digest(body));
    if let Some(tok) = st {
        headers.retain(|(k, _)| k != "x-security-token" && k != "x-sdk-content-sha256");
        headers.push(("x-security-token".into(), tok.to_string()));
        headers.push(("x-sdk-content-sha256".into(), payload_hash.clone()));
    }
    headers.sort_by(|a, b| a.0.cmp(&b.0));

    let signed_headers = headers
        .iter()
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>()
        .join(";");
    let canonical_headers: String = headers.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    let mut canonical_uri = parsed.path().to_string();
    if !canonical_uri.ends_with('/') {
        canonical_uri.push('/');
    }
    let canonical_query = canonical_query_str(&parsed);
    let canonical_req = format!(
        "{method}\n{canonical_uri}\n{canonical_query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );
    let string_to_sign = format!(
        "SDK-HMAC-SHA256\n{sdk_date}\n{}",
        hex_lower(&Sha256::digest(canonical_req.as_bytes()))
    );
    let mut mac = <Hmac<Sha256> as hmac::Mac>::new_from_slice(sk.trim().as_bytes())
        .map_err(|_| "CodeArts HMAC 初始化失败".to_string())?;
    mac.update(string_to_sign.as_bytes());
    let sig = hex_lower(&mac.finalize().into_bytes());
    let auth = format!("SDK-HMAC-SHA256 Access={}, SignedHeaders={signed_headers}, Signature={sig}", ak.trim());

    let fp = CodeartsFingerprint::derive(account_id);
    let mut out = Vec::with_capacity(headers.len() + 7);
    out.push(("authorization".into(), auth));
    for (k, v) in headers {
        if k != "host" {
            out.push((k, v));
        }
    }
    out.push(("ide-name".into(), "CodeArts Agent".into()));
    out.push(("ide-version".into(), "1.109.5".into()));
    out.push(("plugin-name".into(), "snap_vscode".into()));
    out.push(("plugin-version".into(), "26.11.200".into()));
    out.push(("user-agent".into(), fp.user_agent));
    out.push(("x-snap-traceid".into(), uuid_v4_simple()));
    Ok(out)
}

pub fn codearts_parse_creds(raw_token: &str) -> Result<(String, String, Option<String>), String> {
    // v0.2.549：Windows 记事本/编辑器常给 JSON 凭证带 UTF-8 BOM，先剥掉再判首字符。
    let trimmed = raw_token.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.starts_with('{') {
        let v: Value = serde_json::from_str(trimmed).map_err(|e| format!("CodeArts JSON 凭证无效: {e}"))?;
        let ak = find_first_str(&v, &["ak", "access_key", "accessKey", "access_key_id"])
            .ok_or("CodeArts JSON 缺少 ak")?;
        let sk = find_first_str(&v, &["sk", "secret_key", "secretKey", "secret_access_key"])
            .ok_or("CodeArts JSON 缺少 sk")?;
        let st = find_first_str(&v, &["security_token", "securityToken"]);
        return Ok((ak, sk, st));
    }
    if let Some((ak, sk)) = trimmed.split_once(':') {
        let (a, s) = (ak.trim(), sk.trim());
        if !a.is_empty() && !s.is_empty() {
            return Ok((a.into(), s.into(), None));
        }
    }
    Err("CodeArts 凭证支持 `AK:SK` 或 JSON 对象 `{ak, sk, security_token?}`".into())
}

pub struct CodeartsOAuthStart {
    pub verifier: String,
    pub dpop_key_pem: String,
    pub ticket_id: String,
    pub auth_url: String,
}

pub fn codearts_start_oauth(port: u16) -> Result<CodeartsOAuthStart, String> {
    let verifier = random_hex(32);
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(Sha256::digest(verifier.as_bytes()));
    let ticket_id = random_hex(16);
    let mut seed = [0u8; 32];
    for b in seed.iter_mut() {
        *b = rand::random();
    }
    let signing = SigningKey::from_bytes((&seed).into()).map_err(|e| e.to_string())?;
    let pem = signing
        .to_pkcs8_pem(p256::pkcs8::LineEnding::LF)
        .map_err(|e| e.to_string())?
        .to_string();
    let auth_url = format!(
        "{CODEARTS_PORTAL_AUTHORIZE}?theme=2&locale=zh-cn&uri_scheme={CODEARTS_CLIENT_ID}&client_id={CODEARTS_CLIENT_ID}&port={port}&code_challenge={challenge}&code_challenge_method=SHA-256&ticket_id={ticket_id}&plugin-name=snap_AIIDE&plugin-version=5.2.0"
    );
    Ok(CodeartsOAuthStart {
        verifier,
        dpop_key_pem: pem,
        ticket_id,
        auth_url,
    })
}

fn sign_dpop_es256(pem: &str, htm: &str, htu: &str) -> Result<String, String> {
    let signing = SigningKey::from_pkcs8_pem(pem).map_err(|e| format!("DPoP 密钥无效: {e}"))?;
    let point = signing.verifying_key().to_encoded_point(false);
    let b = point.as_bytes();
    let x = b.get(1..33).unwrap_or(&[]);
    let y = b.get(33..65).unwrap_or(&[]);
    let b64 = |d: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(d);
    let hdr = json!({"alg":"ES256","typ":"dpop+jwt","jwk":{"kty":"EC","crv":"P-256","x":b64(x),"y":b64(y)}});
    let pay = json!({"htm":htm,"htu":htu,"iat":Utc::now().timestamp(),"jti":random_hex(16)});
    let input = format!("{}.{}", b64(hdr.to_string().as_bytes()), b64(pay.to_string().as_bytes()));
    let sig: Signature = signing.sign(input.as_bytes());
    Ok(format!("{input}.{}", b64(&sig.to_bytes())))
}

pub async fn codearts_exchange_code(
    client: &Client,
    code: &str,
    verifier: &str,
    dpop_pem: &str,
    port: u16,
) -> Result<(String, Option<String>, Option<u64>, String), String> {
    let dpop = sign_dpop_es256(dpop_pem, "POST", CODEARTS_STS_TOKEN_ENDPOINT)?;
    let redirect = format!("http://127.0.0.1:{port}/oauth/callback");
    let mut req = client.post(CODEARTS_STS_TOKEN_ENDPOINT).header("DPoP", dpop);
    for (k, val) in
        v666_oauth_browser_headers("https://codearts.huaweicloud.com", "https://codearts.huaweicloud.com/")
    {
        req = req.header(k, val);
    }
    let resp = req
        .form(&[
            ("client_id", CODEARTS_CLIENT_ID),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect.as_str()),
            ("code_verifier", verifier),
        ])
        .send()
        .await
        .map_err(|e| format!("CodeArts STS 交换失败: {e}"))?;
    let st = resp.status();
    let v: Value = resp.json().await.map_err(|e| format!("CodeArts STS 解析失败 ({st}): {e}"))?;
    let ak = find_first_str(&v, &["access_key_id", "ak", "accessKeyId"])
        .ok_or_else(|| format!("CodeArts STS 未返回 AK ({st}): {v}"))?;
    let sk = find_first_str(&v, &["secret_access_key", "sk", "secretAccessKey"])
        .ok_or_else(|| format!("CodeArts STS 未返回 SK ({st}): {v}"))?;
    let sec = find_first_str(&v, &["security_token", "securityToken"]);
    let rt = find_first_str(&v, &["refresh_token"]);
    // v0.2.528：与 Qoder 同口径解析 expires_in（兼容字符串 / 浮点 / 毫秒，饱和防溢出）。
    // v0.2.666：上游缺 expires_in 时保守回落 3600s，确保登录完成后 expires_at 必定写入。
    // v0.2.672：expires_in = 0 / 无效值同样回落 3600s，避免登录完成即被标记临期。
    let now = qoder_now_unix();
    let exp = qoder_exp_valid(&v, now).unwrap_or_else(|| now.saturating_add(3600));
    let packed_tok = json!({"ak": ak, "sk": sk, "security_token": sec.unwrap_or_default()}).to_string();
    let label = find_first_str(&v, &["user_name", "user_id"]).unwrap_or_else(|| "CodeArts OAuth".into());
    Ok((packed_tok, rt, Some(exp), label))
}

pub async fn codearts_heartbeat(
    client: &Client,
    ak: &str,
    sk: &str,
    security_token: Option<&str>,
    account_id: &str,
    session_id: &str,
    status: &str,
) {
    let url = format!("https://{CODEARTS_SNAP_HOST}{CODEARTS_HEARTBEAT_PATH}?status={status}");
    let Ok(hdrs) = sign_codearts_request(
        ak,
        sk,
        security_token,
        account_id,
        "PUT",
        &url,
        b"",
        &[("user-session-id", session_id)],
        None,
    ) else {
        return;
    };
    let mut req = client.put(&url);
    for (k, v) in hdrs {
        req = req.header(&k, v);
    }
    let _ = req.send().await;
}

pub fn codearts_import_local() -> Result<LocalImportedToken, String> {
    let mut dirs_to_try = Vec::new();
    if let Some(h) = dirs::home_dir() {
        dirs_to_try.push(h.join(".codearts"));
    }
    if let Some(cfg) = dirs::config_dir() {
        dirs_to_try.push(cfg.join("CodeArts"));
        dirs_to_try.push(cfg.join("Code"));
    }
    for root in dirs_to_try {
        for rel in ["credentials.json", "auth.json", "User/globalStorage/storage.json"] {
            let p = root.join(rel);
            let Ok(raw) = std::fs::read_to_string(&p) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<Value>(strip_utf8_bom(&raw)) else {
                continue;
            };
            if let (Some(ak), Some(sk)) = (
                find_first_str(&v, &["ak", "access_key", "accessKey", "access_key_id"]),
                find_first_str(&v, &["sk", "secret_key", "secretKey", "secret_access_key"]),
            ) {
                let st = find_first_str(&v, &["security_token", "securityToken"]);
                let tok = json!({"ak": ak, "sk": sk, "security_token": st.unwrap_or_default()}).to_string();
                return Ok(LocalImportedToken {
                    label: find_first_str(&v, &["name", "user_name", "user_id"]).unwrap_or_else(|| "CodeArts Local".into()),
                    access_token: tok,
                    refresh_token: find_first_str(&v, &["refresh_token"]),
                    expires_at: None,
                    user_id: find_first_str(&v, &["user_id", "uid"]),
                    account_id: Some(format!("ca-{}", &hex_lower(&Sha256::digest(ak.as_bytes()))[..12])),
                    domain: None,
                });
            }
        }
    }
    Err("未在本机找到 CodeArts AK/SK 或 OAuth 凭据，请手动输入 `AK:SK` 或通过 OAuth 绑定".into())
}

// ════════════════════════════════════════════════════════════════════════════
// ③ 豆包 Doubao（Cookies 状态检测 + Quota/Checkin/Web 会话导入）
// ════════════════════════════════════════════════════════════════════════════

pub const DOUBAO_BUILTIN_MODELS: &[&str] = &[
    "doubao-seed-1.6",
    "doubao-pro-256k",
    "doubao-1.5-pro",
];

const DOUBAO_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36 SamanthaDoubao/2.27.12";
/// v0.2.679：签到/活动接口走豆包工作客户端 UA（服务端会从 UA 读取客户端标识）。
const DOUBAO_WORK_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36 SamanthaDoubaoWork/2.42.17";
const DOUBAO_SITE_ORIGIN: &str = "https://www.doubao.com";
const DOUBAO_QUOTA_URL: &str = "https://www.doubao.com/alice/commerce/sale/subscription/quota/summary/";
/// v0.2.679：旧 `landing/checkin` 已废弃（真号上也常直接 HTTP 400），改为
/// 详情查询 + 奖励领取 + 复查详情三步，契约与实测参考实现一致。
const DOUBAO_CHECKIN_DETAIL_PATH: &str = "/alice/ug/campaign/v3/detail/";
const DOUBAO_CHECKIN_CLAIM_PATH: &str = "/alice/ug/campaign/item/reward/claim/";
const DOUBAO_CAMPAIGN_GROUP: &str = "pc_incentive_task_mvp_v3";
const DOUBAO_DAILY_SIGNIN_ITEM: &str = "daily_signin";
/// v0.2.679：活动详情/领取要求页面同款 Web 形态 query（缺少
/// `doubao_device_platform=web` / `aid=497858` 会被上游判为异常会话或 400）。
const DOUBAO_CAMPAIGN_QUERY: &str = "?version_code=20800&language=zh&device_platform=web&doubao_device_platform=web&aid=497858&real_aid=497858&pkg_type=release_version&pc_version=2.40.19&region=CN&sys_region=CN&samantha_web=1&web_platform=work_desktop&use-olympus-account=1&runtime=web";
const DOUBAO_HTTP_TIMEOUT_SECS: u64 = 20;

/// v0.2.678：把可能回显在错误里的 Cookie / Token 字段统一替换成 `***`。
/// 纯字符扫描实现（ASCII 小写折叠不改变字节边界），绝不打印原始 Cookie 值。
pub(crate) fn doubao_redact_sensitive(input: &str) -> String {
    const KEYS: &[&str] = &[
        "sessionid_ss",
        "sessionid",
        "sid_guard",
        "uid_tt_ss",
        "uid_tt",
        "passport_csrf_token_default",
        "passport_csrf_token",
        "odin_tt",
        "ttwid",
        "s_v_web_id",
        "sid_tt",
    ];
    let lower = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut line_start = 0usize;
    while line_start <= input.len() {
        let line_end = input[line_start..]
            .find('\n')
            .map(|rel| line_start + rel)
            .unwrap_or(input.len());
        let line = &input[line_start..line_end];
        let line_lower = &lower[line_start..line_end];
        let mut redacted_line = line.to_string();
        for header in ["cookie:", "set-cookie:"] {
            if let Some(pos) = line_lower.find(header) {
                redacted_line = format!("{}Cookie: ***", &line[..pos]);
                break;
            }
        }
        out.push_str(&redacted_line);
        if line_end >= input.len() {
            break;
        }
        out.push('\n');
        line_start = line_end + 1;
    }
    for key in KEYS {
        out = doubao_redact_kv(&out, key);
    }
    out
}

fn doubao_redact_kv(input: &str, key: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < input.len() {
        if lower[i..].starts_with(key) {
            let before_ok = i == 0 || {
                let b = bytes[i - 1];
                !(b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            };
            let after = i + key.len();
            let mut j = after;
            while j < input.len() && matches!(bytes[j], b' ' | b'\t') {
                j += 1;
            }
            if before_ok && j < input.len() && bytes[j] == b'=' {
                out.push_str(&input[i..=j]);
                j += 1;
                let mut k = j;
                while k < input.len() && matches!(bytes[k], b' ' | b'\t') {
                    k += 1;
                }
                out.push_str(&input[j..k]);
                let mut end = k;
                while end < input.len() {
                    let b = bytes[end];
                    if matches!(
                        b,
                        b';' | b'&' | b'\n' | b'\r' | b' ' | b'\t' | b'"' | b'\'' | b'<' | b'>' | b',' | b'}'
                    ) {
                        break;
                    }
                    end += 1;
                }
                if end > k {
                    out.push_str("***");
                }
                i = end;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap_or('\u{fffd}');
        out.push(ch);
        i += ch.len_utf8().max(1);
    }
    out
}

/// v0.2.678：错误摘要统一脱敏 + 折叠空白 + 按字符数裁剪（末尾省略号计入上限）。
pub(crate) fn doubao_crop_text(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let collapsed = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let redacted = doubao_redact_sensitive(&collapsed);
    if redacted.chars().count() <= max_chars {
        return redacted;
    }
    let take = max_chars.saturating_sub(1).max(1);
    let mut out: String = redacted.chars().take(take).collect();
    out.push('…');
    out
}

/// v0.2.678：Chromium/Electron Windows DPAPI 最小 FFI（仅解密本机 Local State 的 os_crypt key）。
#[cfg(windows)]
mod doubao_dpapi {
    use std::ffi::c_void;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    pub fn unprotect(input: &[u8]) -> Option<Vec<u8>> {
        if input.is_empty() || input.len() > u32::MAX as usize {
            return None;
        }
        let in_blob = DataBlob {
            cb_data: input.len() as u32,
            pb_data: input.as_ptr() as *mut u8,
        };
        let mut out = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                &mut out,
            )
        };
        if ok == 0 || out.pb_data.is_null() || out.cb_data == 0 {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(out.pb_data, out.cb_data as usize).to_vec() };
        unsafe {
            LocalFree(out.pb_data as *mut c_void);
        }
        Some(bytes)
    }
}

#[cfg(windows)]
fn doubao_dpapi_unprotect(input: &[u8]) -> Option<Vec<u8>> {
    doubao_dpapi::unprotect(input)
}

#[cfg(not(windows))]
fn doubao_dpapi_unprotect(_input: &[u8]) -> Option<Vec<u8>> {
    None
}

/// 从 Local State 的 `os_crypt.encrypted_key` 解出 AES-256-GCM Cookie 主密钥。
fn doubao_os_crypt_key(local_state: Option<&Value>) -> Option<[u8; 32]> {
    let b64 = local_state?
        .pointer("/os_crypt/encrypted_key")?
        .as_str()?
        .trim();
    if b64.is_empty() {
        return None;
    }
    let raw = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    let blob = raw.strip_prefix(b"DPAPI")?;
    let key = doubao_dpapi_unprotect(blob)?;
    if key.len() != 32 {
        return None;
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&key);
    Some(out)
}

/// 解密 Chromium/Electron `v10` / `v11`（Windows DPAPI + AES-256-GCM）Cookie；
/// 明文直接按 UTF-8 读取；`v20`（App-Bound）不尝试绕过，返回 None 由调用方给出导入提示。
fn doubao_decrypt_cookie_value(bytes: &[u8], key: Option<&[u8; 32]>) -> Option<String> {
    let decrypted = if bytes.starts_with(b"v10") || bytes.starts_with(b"v11") {
        let key = key?;
        let payload = bytes.get(3..)?;
        if payload.len() < 12 + 16 {
            return None;
        }
        let cipher = <Aes256Gcm as aes_gcm::KeyInit>::new_from_slice(key).ok()?;
        let nonce = aes_gcm::Nonce::from_slice(&payload[..12]);
        let plain = cipher.decrypt(nonce, &payload[12..]).ok()?;
        // Chromium 130+ / 新版 Electron 会在明文头附加 32 字节 host_key SHA256，兼容两种格式。
        if let Ok(s) = String::from_utf8(plain.clone()) {
            s
        } else if plain.len() > 32 {
            String::from_utf8(plain[32..].to_vec()).ok()?
        } else {
            return None;
        }
    } else if bytes.starts_with(b"v20") {
        return None;
    } else {
        String::from_utf8(bytes.to_vec()).ok()?
    };
    let trimmed = decrypted.trim_matches('\0').trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// Chromium Cookies 的 `expires_utc` 为 1601-01-01 起的微秒数；0 表示会话 Cookie 不按时间过期。
fn doubao_chromium_expired(expires_utc: i64, now_unix_secs: i64) -> bool {
    if expires_utc <= 0 {
        return false;
    }
    let now_chromium_us =
        (now_unix_secs.max(0) as i128 + 11_644_473_600i128).saturating_mul(1_000_000i128);
    expires_utc as i128 <= now_chromium_us
}

/// 扫描本机 Doubao Desktop `Cookies` SQLite 表检验 `sessionid` 状态或导入 Cookie。
/// v0.2.666：支持从 Local State / Cookies 读取明文 sessionid（非 v10/v11 加密值）。
/// v0.2.678：支持 Windows DPAPI + AES-256-GCM 解密 Chromium v10/v11 Cookie、识别过期 Cookie、
/// 优先 `sessionid` 并兼容 `sessionid_ss` 及同域附属字段（sid_guard 等），错误提示统一脱敏裁剪。
pub fn doubao_import_local() -> Result<LocalImportedToken, String> {
    let Some(local) = dirs::data_local_dir() else {
        return Err("无法定位 LocalAppData 目录".into());
    };
    // v0.2.679：豆包桌面端现分为个人版（Doubao）与豆包工作（DoubaoWork），
    // 两者都是 Chromium/Electron 形态，User Data 下都有 Local State + Cookies；
    // 旧实现只认 `LocalAppData/Doubao/User Data`，豆包工作用户点一键本机导入必 400。
    let mut dirs: Vec<PathBuf> = Vec::new();
    for name in ["DoubaoWork", "Doubao", "DoubaoLinkRouter", "DoubaoLink"] {
        let p = local.join(name).join("User Data");
        if p.is_dir() && !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    if dirs.is_empty() {
        return Err(
            "未安装或未登录豆包桌面端（缺少 LocalAppData/Doubao/User Data 或 DoubaoWork/User Data）"
                .into(),
        );
    }
    let now_unix = chrono::Utc::now().timestamp();
    let mut first_err: Option<String> = None;
    for ud in dirs {
        match doubao_import_from_user_data(&ud, now_unix) {
            Ok(tok) => return Ok(tok),
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
        }
    }
    Err(first_err.unwrap_or_else(|| {
        "未在豆包桌面端检测到已登录的 sessionid，请先登录后导入 Cookie".into()
    }))
}

/// v0.2.679：从单个 Chromium `User Data` 目录（Doubao / DoubaoWork）导入豆包 Cookie。
fn doubao_import_from_user_data(
    ud: &Path,
    now_unix: i64,
) -> Result<LocalImportedToken, String> {
    if !ud.exists() {
        return Err("未安装或未登录豆包桌面端（缺少 User Data）".into());
    }
    let mut profile: Option<String> = None;
    let mut local_state: Option<Value> = None;
    if let Ok(raw) = std::fs::read_to_string(ud.join("Local State")) {
        if let Ok(v) = serde_json::from_str::<Value>(strip_utf8_bom(&raw)) {
            if let Some(p) = v
                .pointer("/profile/last_used")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                profile = Some(p.to_string());
            }
            if let Some(tok) = find_first_str(&v, &["sessionid"]) {
                if let Ok(norm) = doubao_cookie_norm(&format!("sessionid={tok}")) {
                    let uid = find_first_str(&v, &["user_id", "uid"]);
                    return Ok(LocalImportedToken {
                        label: uid
                            .as_ref()
                            .map(|u| format!("Doubao {u}"))
                            .unwrap_or_else(|| "Doubao Desktop".into()),
                        access_token: norm,
                        refresh_token: None,
                        expires_at: None,
                        user_id: uid,
                        account_id: None,
                        domain: Some("www.doubao.com".into()),
                    });
                }
            }
            local_state = Some(v);
        }
    }
    let os_key = doubao_os_crypt_key(local_state.as_ref());
    let mut profiles: Vec<String> = Vec::new();
    if let Some(p) = profile {
        profiles.push(p);
    }
    // v0.2.679：Local State 的 profiles_order 里含嵌套子档案（aha\users\...），
    // 以及老版本把 Cookies 直接放档案根目录；统一归一成相对 User Data 的路径。
    if let Some(order) = local_state
        .as_ref()
        .and_then(|v| v.pointer("/profile/profiles_order"))
        .and_then(Value::as_array)
    {
        for p in order {
            if let Some(s) = p.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                let norm = s.replace('\\', "/");
                if !norm.contains("..") && !profiles.iter().any(|x| x == &norm) {
                    profiles.push(norm);
                }
            }
        }
    }
    for p in ["Default", "Profile 1"] {
        if !profiles.iter().any(|x| x == p) {
            profiles.push(p.to_string());
        }
    }
    if let Ok(rd) = std::fs::read_dir(ud) {
        for ent in rd.flatten() {
            let name = ent.file_name().to_string_lossy().to_string();
            if ent.path().is_dir()
                && !name.starts_with('.')
                && !profiles.iter().any(|x| x == &name)
                && (ent.path().join("Network").join("Cookies").is_file()
                    || ent.path().join("Cookies").is_file())
            {
                profiles.push(name);
            }
        }
    }
    let mut saw_db = false;
    let mut last_hint = String::new();
    for prof in profiles {
        let prof_dir = ud.join(&prof);
        let cookie_db = {
            let net = prof_dir.join("Network").join("Cookies");
            if net.is_file() {
                net
            } else {
                prof_dir.join("Cookies")
            }
        };
        if !cookie_db.is_file() {
            continue;
        }
        saw_db = true;
        let tmp = std::env::temp_dir().join(format!("rg_doubao_cookies_{}.db", random_hex(4)));
        if let Err(e) = std::fs::copy(&cookie_db, &tmp) {
            last_hint = format!(
                "检测到豆包 Cookies 数据库 ({}) 但复制失败: {}；可能正被桌面端占用，请完全退出豆包后重试，或用「手动导入」粘贴浏览器 Cookie (`sessionid=...`)",
                cookie_db.display(),
                doubao_crop_text(&e.to_string(), 120)
            );
            continue;
        }
        let mut pairs: Vec<(String, String)> = Vec::new();
        let mut session_rows: i64 = 0;
        let mut expired_session = false;
        let mut encrypted_unreadable = false;
        let mut read_err: Option<String> = None;
        match rusqlite::Connection::open_with_flags(
            &tmp,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        ) {
            Ok(conn) => {
                let query = conn.prepare(
                    "SELECT host_key, name, value, encrypted_value, expires_utc FROM cookies WHERE host_key LIKE '%doubao.com'",
                );
                match query {
                    Ok(mut stmt) => {
                        let rows = stmt.query([]);
                        match rows {
                            Ok(mut rows) => {
                                while let Ok(Some(row)) = rows.next() {
                                    let name = row
                                        .get::<_, String>(1)
                                        .ok()
                                        .map(|s| s.trim().to_string())
                                        .unwrap_or_default();
                                    if name.is_empty()
                                        || !name
                                            .chars()
                                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
                                    {
                                        continue;
                                    }
                                    let name_lower = name.to_ascii_lowercase();
                                    let is_session =
                                        name_lower == "sessionid" || name_lower == "sessionid_ss";
                                    if is_session {
                                        session_rows += 1;
                                    }
                                    let host = row.get::<_, String>(0).unwrap_or_default();
                                    let expires_utc = row.get::<_, i64>(4).unwrap_or(0);
                                    if doubao_chromium_expired(expires_utc, now_unix) {
                                        if is_session {
                                            expired_session = true;
                                        }
                                        continue;
                                    }
                                    let read_col = |idx: usize| -> Option<Vec<u8>> {
                                        match row.get_ref(idx).ok()? {
                                            rusqlite::types::ValueRef::Text(b)
                                            | rusqlite::types::ValueRef::Blob(b) => {
                                                Some(b.to_vec())
                                            }
                                            _ => None,
                                        }
                                    };
                                    let mut val: Option<String> = None;
                                    if let Some(raw) = read_col(2).filter(|b| !b.is_empty()) {
                                        val = doubao_decrypt_cookie_value(&raw, os_key.as_ref());
                                    }
                                    if val.is_none() {
                                        if let Some(enc) = read_col(3).filter(|b| !b.is_empty()) {
                                            val = doubao_decrypt_cookie_value(&enc, os_key.as_ref());
                                            if val.is_none() && (enc.starts_with(b"v10") || enc.starts_with(b"v11")) {
                                                encrypted_unreadable = true;
                                            }
                                        }
                                    }
                                    let Some(value) = val else { continue };
                                    // 只接收能通过统一 Cookie 校验的键值，避免把损坏值写入账号。
                                    let Ok(norm) = doubao_cookie_norm(&format!("{name}={value}")) else {
                                        continue;
                                    };
                                    let Some((k, v)) = norm.split_once('=') else { continue };
                                    if let Some(slot) = pairs.iter_mut().find(|(ek, _)| ek.eq_ignore_ascii_case(k)) {
                                        *slot = (k.to_string(), v.to_string());
                                    } else {
                                        // 记录 host 供排序：主域 www.doubao.com 优先。
                                        let _ = host;
                                        pairs.push((k.to_string(), v.to_string()));
                                    }
                                }
                            }
                            Err(e) => read_err = Some(e.to_string()),
                        }
                    }
                    Err(e) => read_err = Some(e.to_string()),
                }
            }
            Err(e) => read_err = Some(e.to_string()),
        }
        let _ = std::fs::remove_file(&tmp);
        let has_session = pairs.iter().any(|(k, _)| {
            k.eq_ignore_ascii_case("sessionid") || k.eq_ignore_ascii_case("sessionid_ss")
        });
        if has_session {
            // sessionid 优先，其次 sessionid_ss，再其余附属字段。
            pairs.sort_by_key(|(k, _)| {
                if k.eq_ignore_ascii_case("sessionid") {
                    0
                } else if k.eq_ignore_ascii_case("sessionid_ss") {
                    1
                } else {
                    2
                }
            });
            let cookie = match doubao_cookie_norm(
                &pairs
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("; "),
            ) {
                Ok(c) => c,
                Err(e) => {
                    last_hint = format!("豆包本机 Cookie 无效: {}", doubao_crop_text(&e, 120));
                    continue;
                }
            };
            return Ok(LocalImportedToken {
                label: "Doubao Desktop".into(),
                access_token: cookie,
                refresh_token: None,
                expires_at: None,
                user_id: None,
                account_id: None,
                domain: Some("www.doubao.com".into()),
            });
        }
        if let Some(e) = read_err {
            last_hint = format!(
                "读取豆包 Cookies 数据库 ({}) 失败: {}；请退出豆包后重试，或用「手动导入」粘贴浏览器 Cookie (`sessionid=...`) 或通过内置 MITM 代理自动抓取",
                cookie_db.display(),
                doubao_crop_text(&e, 120)
            );
            continue;
        }
        if expired_session {
            last_hint = "检测到豆包 sessionid 已过期：请在豆包桌面端重新登录后导入，或从浏览器复制新的 Cookie 用「手动导入」粘贴 `sessionid=...`".into();
            continue;
        }
        if session_rows > 0 || encrypted_unreadable {
            last_hint = "检测到豆包 Chromium 加密 sessionid 但无法用本机 DPAPI 密钥解密（可能为 v20 App-Bound 加密或 Local State 不可用）：请退出豆包后从浏览器复制 Cookie 用「手动导入」粘贴 `sessionid=...`，或通过内置 MITM 代理自动抓取".into();
            break;
        }
    }
    if !last_hint.is_empty() {
        return Err(last_hint);
    }
    if saw_db {
        return Err("检测到豆包 Cookies 数据库但未找到有效的 doubao.com sessionid/sessionid_ss，请先在豆包桌面端登录，或用「手动导入」粘贴浏览器 Cookie (`sessionid=...`)；若桌面端已退出，旧 Cookie 可能已过期".into());
    }
    Err("未在豆包桌面端检测到已登录的 sessionid，请先登录后导入 Cookie".into())
}

/// v0.2.666：明文 Cookie 字符串导入助手（供管理接口「粘贴 Cookie 导入」或前端调用）。
/// 与 `doubao_query_quota` / `doubao_run_checkin` 使用同一 `doubao_cookie_norm` 口径：
/// 兼容 `Cookie:` 前缀、多行/分号分隔、裸 `sessionid`，并校验空键/空 sessionid。
pub fn doubao_import_cookie_string(
    cookie_str: &str,
    label: Option<&str>,
) -> Result<LocalImportedToken, String> {
    let cookie = doubao_cookie_norm(cookie_str)?;
    let label = label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| "Doubao Cookie".to_string());
    Ok(LocalImportedToken {
        label,
        access_token: cookie,
        refresh_token: None,
        expires_at: None,
        user_id: None,
        account_id: None,
        domain: Some("www.doubao.com".into()),
    })
}

/// 豆包接口响应体上限：签到/额度正常只有几 KB，1 MiB 足够宽裕，防止异常回包撑爆内存。
const DOUBAO_BODY_LIMIT: usize = 1024 * 1024;

/// v0.2.634：归一豆包 Cookie；空串/纯空白直接拒绝，不再把空值拼成 `sessionid=` 发上游。
/// v0.2.666：支持 `Cookie:` 前缀、多行/分号分隔归一、裸 token 补 `sessionid=`，
/// 并拒绝缺 `=` 的脏片段、空 Cookie 名与空 `sessionid` 值。
/// v0.2.678：兼容 `Set-Cookie:`（自动剔除 Path/Domain/HttpOnly 等属性）、外层/值引号，
/// 支持 `sessionid_ss` 作为备用会话 Cookie，拒绝控制字符与损坏的 sessionid 空白，
/// 所有错误提示不再回显原始 Cookie/Token 内容。
pub fn doubao_cookie_norm(cookie_str: &str) -> Result<String, String> {
    let mut raw = cookie_str
        .trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let mut set_cookie = false;
    for _ in 0..2 {
        let lower = raw.to_ascii_lowercase();
        if lower.starts_with("set-cookie:") {
            set_cookie = true;
            raw = raw["set-cookie:".len()..].trim();
        } else if lower.starts_with("cookie:") {
            raw = raw["cookie:".len()..].trim();
        } else {
            break;
        }
    }
    raw = raw.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if raw.len() >= 2
        && ((raw.starts_with('"') && raw.ends_with('"'))
            || (raw.starts_with('\'') && raw.ends_with('\'')))
    {
        raw = raw[1..raw.len() - 1].trim();
    }
    if raw.is_empty() {
        return Err("豆包 Cookie 不能为空，请粘贴浏览器 Cookie（sessionid=...）或先用本机导入".into());
    }
    if raw
        .chars()
        .any(|c| c == '\0' || (c.is_control() && !matches!(c, '\n' | '\r' | '\t')))
    {
        return Err("豆包 Cookie 包含非法控制字符（可能复制不完整或已损坏），请重新复制".into());
    }
    if !raw.contains('=') {
        if raw
            .chars()
            .any(|c| c == ';' || c == '\n' || c == '\r' || c == '\t' || c.is_whitespace())
        {
            return Err("豆包 Cookie 格式不正确：应为 `sessionid=...; sid_guard=...`，或直接粘贴纯 sessionid".into());
        }
        return Ok(format!("sessionid={raw}"));
    }
    let mut pairs: Vec<String> = Vec::new();
    let mut has_session = false;
    for seg in raw.split(|c| c == ';' || c == '\n' || c == '\r') {
        let seg = seg.trim();
        if seg.is_empty() {
            continue;
        }
        let Some((k, val)) = seg.split_once('=') else {
            if set_cookie {
                // Set-Cookie 的 HttpOnly / Secure / Partitioned 等无值属性直接忽略。
                continue;
            }
            return Err("豆包 Cookie 格式不正确（存在缺少 `=` 的片段，内容已隐藏）".into());
        };
        let k = k.trim();
        let mut val = val.trim();
        if set_cookie
            && [
                "path",
                "domain",
                "expires",
                "max-age",
                "samesite",
                "priority",
                "partitioned",
                "secure",
                "httponly",
                "version",
                "comment",
            ]
            .iter()
            .any(|a| k.eq_ignore_ascii_case(a))
        {
            continue;
        }
        if val.len() >= 2
            && ((val.starts_with('"') && val.ends_with('"'))
                || (val.starts_with('\'') && val.ends_with('\'')))
        {
            val = val[1..val.len() - 1].trim();
        }
        if k.is_empty() {
            return Err("豆包 Cookie 格式不正确：存在空 Cookie 名（应形如 `sessionid=...`）".into());
        }
        if k.chars().any(|c| c.is_control() || c.is_whitespace() || c == ';' || c == '=') {
            return Err("豆包 Cookie 格式不正确：Cookie 名包含非法字符（内容已隐藏）".into());
        }
        if val.chars().any(|c| c == '\0' || c.is_control()) {
            return Err("豆包 Cookie 片段值包含非法控制字符（可能已损坏，内容已隐藏）".into());
        }
        if k.eq_ignore_ascii_case("sessionid") || k.eq_ignore_ascii_case("sessionid_ss") {
            if val.is_empty() {
                return Err(
                    "豆包 Cookie 的 sessionid 为空，请重新复制浏览器 Cookie（`sessionid=...; sid_guard=...`）"
                        .into(),
                );
            }
            if val.chars().any(|c| c.is_whitespace()) {
                return Err("豆包 Cookie 的 sessionid 含非法空白（可能复制不完整或已损坏），请重新复制 `sessionid=...`".into());
            }
            has_session = true;
        }
        pairs.push(format!("{k}={val}"));
    }
    if pairs.is_empty() {
        return Err("豆包 Cookie 不能为空，请粘贴浏览器 Cookie（sessionid=...）或先用本机导入".into());
    }
    // v0.2.667：必须包含非空 sessionid，避免只有 sid_guard 等附属字段的 Cookie 被导入成不可用账号。
    // v0.2.678：兼容部分浏览器只保留 `sessionid_ss` 的情况。
    if !has_session {
        return Err(
            "豆包 Cookie 缺少 sessionid（或 sessionid_ss），请粘贴包含 `sessionid=...` 的完整浏览器 Cookie（如 `sessionid=...; sid_guard=...`）"
                .into(),
        );
    }
    Ok(pairs.join("; "))
}

/// v0.2.679：活动详情请求体（`v3/detail/`）。
fn doubao_detail_body() -> Value {
    json!({
        "campaign_group_code": DOUBAO_CAMPAIGN_GROUP,
    })
}

/// v0.2.679：领取每日签到奖励请求体（`item/reward/claim/`）。
/// 字段必须是 `campaign_item_code`（误写 `campaign_code` 上游回 710010202）。
fn doubao_claim_body() -> Value {
    json!({
        "task_id": "",
        "campaign_group_code": DOUBAO_CAMPAIGN_GROUP,
        "campaign_item_code": DOUBAO_DAILY_SIGNIN_ITEM,
    })
}

/// v0.2.679：活动详情外层业务码是否成功（`code` 缺省按成功，数字/字符串 0 或 200 成功）。
fn doubao_outer_code_ok(v: &Value) -> bool {
    let Some(code) = v.get("code") else {
        return true;
    };
    let ok_num = |n: i64| n == 0 || n == 200;
    if let Some(n) = code.as_i64() {
        return ok_num(n);
    }
    if let Some(s) = code.as_str() {
        let t = s.trim();
        return t.is_empty() || t == "0" || t == "200";
    }
    if let Some(f) = code.as_f64() {
        return f == 0.0 || f == 200.0;
    }
    true
}

/// v0.2.679：从 `v3/detail/` 解析 `daily_signin` 是否今日已签到。
/// 兼容 `daily_checkin.checked_in_today` 与 `task_status == 3`（已领取）两种字段。
fn doubao_detail_checked_today(detail: &Value) -> Option<bool> {
    let tasks = detail.pointer("/data/tasks")?.as_array()?;
    for t in tasks {
        let is_daily = ["campaign_code", "task_kind", "campaign_item_code", "item_code"]
            .iter()
            .any(|k| {
                t.get(*k)
                    .and_then(Value::as_str)
                    .map(|s| s.trim().eq_ignore_ascii_case(DOUBAO_DAILY_SIGNIN_ITEM))
                    .unwrap_or(false)
            });
        if !is_daily {
            continue;
        }
        if let Some(b) = t
            .pointer("/daily_checkin/checked_in_today")
            .and_then(Value::as_bool)
        {
            return Some(b);
        }
        if let Some(st) = t.get("task_status").and_then(Value::as_i64) {
            return Some(st == 3);
        }
        return Some(false);
    }
    None
}

/// v0.2.679：提取领取响应里的 `biz_error.code`（字符串/数字都归一为字符串）。
fn doubao_claim_biz_code(claim: &Value) -> Option<String> {
    let err = claim
        .pointer("/data/biz_error")
        .or_else(|| claim.pointer("/data/bizError"))
        .or_else(|| claim.pointer("/biz_error"))?;
    let code = err.get("code")?;
    if let Some(n) = code.as_i64() {
        return Some(n.to_string());
    }
    if let Some(s) = code.as_str() {
        let t = s.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    None
}

/// v0.2.679：领取响应里的 `biz_error.code` 是否属于前端成功码表 `0/4/6`。
/// 缺省（无 biz_error）视为可继续复查；`2` 暂不符合、`3` 确认中、其它均非成功。
fn doubao_claim_biz_ok(claim: &Value) -> bool {
    match doubao_claim_biz_code(claim) {
        None => true,
        Some(c) => matches!(c.as_str(), "0" | "4" | "6"),
    }
}

/// v0.2.679：领取 biz_error 文案（附码），供失败时展示。
fn doubao_claim_biz_msg(claim: &Value) -> String {
    let code = doubao_claim_biz_code(claim).unwrap_or_else(|| "unknown".into());
    let msg = claim
        .pointer("/data/biz_error/msg")
        .or_else(|| claim.pointer("/data/biz_error/message"))
        .or_else(|| claim.pointer("/data/bizError/msg"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("");
    if msg.is_empty() {
        format!("豆包签到领取失败（biz_error={code}）")
    } else {
        format!("豆包签到领取失败（biz_error={code}）：{msg}")
    }
}

fn doubao_cookie_csrf(cookie: &str) -> Option<String> {
    for seg in cookie.split(';') {
        let Some((k, v)) = seg.trim().split_once('=') else {
            continue;
        };
        let k = k.trim();
        if k.eq_ignore_ascii_case("passport_csrf_token")
            || k.eq_ignore_ascii_case("passport_csrf_token_default")
        {
            let v = v.trim().trim_matches('"');
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// v0.2.678：豆包 Web 接口统一请求头（Cookie / UA / Accept / Origin / Referer / Client-Hints / CSRF）。
fn doubao_request_headers(
    cookie: &str,
    origin: &str,
    referer: &str,
) -> Vec<(&'static str, String)> {
    let mut headers = vec![
        ("Cookie", cookie.to_string()),
        ("User-Agent", DOUBAO_UA.to_string()),
        ("Accept", "application/json, text/plain, */*".to_string()),
        ("Accept-Language", "zh-CN,zh;q=0.9,en;q=0.8".to_string()),
        ("Origin", origin.to_string()),
        ("Referer", referer.to_string()),
        (
            "sec-ch-ua",
            "\"Chromium\";v=\"147\", \"Not.A/Brand\";v=\"24\", \"Google Chrome\";v=\"147\""
                .to_string(),
        ),
        ("sec-ch-ua-mobile", "?0".to_string()),
        ("sec-ch-ua-platform", "\"Windows\"".to_string()),
        ("sec-fetch-site", "same-origin".to_string()),
        ("sec-fetch-mode", "cors".to_string()),
        ("sec-fetch-dest", "empty".to_string()),
    ];
    if let Some(csrf) = doubao_cookie_csrf(cookie) {
        headers.push(("x-csrf-token", csrf.clone()));
        headers.push(("x-tt-passport-csrf-token", csrf));
    }
    headers
}

pub async fn doubao_query_quota(client: &Client, cookie_str: &str) -> Result<Value, String> {
    let cookie = doubao_cookie_norm(cookie_str)?;
    let mut req = client
        .post(DOUBAO_QUOTA_URL)
        .timeout(std::time::Duration::from_secs(DOUBAO_HTTP_TIMEOUT_SECS));
    // v0.2.679：额度汇总接口契约只带 `product_line=membership`（带 aid 会被真号判 400）。
    for (k, v) in doubao_request_headers(
        &cookie,
        "https://www.doubao.com",
        "https://www.doubao.com/member/quota-management",
    ) {
        req = req.header(k, v);
    }
    let resp = req
        .json(&json!({"product_line": "membership"}))
        .send()
        .await
        .map_err(|e| format!("豆包额度请求失败: {}", doubao_crop_text(&e.to_string(), 160)))?;
    let st = resp.status();
    // v0.2.634：限长读取，避免异常回包无限增长。
    let raw = crate::upstream::read_limited(resp, DOUBAO_BODY_LIMIT).await;
    let text = String::from_utf8_lossy(&raw);
    if !st.is_success() {
        let summary = serde_json::from_str::<Value>(&text)
            .map(|v| doubao_body_summary(&v))
            .unwrap_or_else(|_| doubao_crop_text(&text, 160));
        return Err(format!("豆包额度查询失败 (HTTP {}): {}", st.as_u16(), summary));
    }
    let trimmed = text.trim();
    let v: Value = serde_json::from_str(trimmed).map_err(|_| {
        format!(
            "豆包额度响应解析失败 (HTTP {}，非 JSON): {}",
            st.as_u16(),
            doubao_crop_text(trimmed, 160)
        )
    })?;
    if !v.is_object() {
        return Err(format!(
            "豆包额度响应格式异常 (HTTP {}): {}",
            st.as_u16(),
            doubao_body_summary(&v)
        ));
    }
    Ok(v)
}

fn doubao_find_msg(v: &Value) -> Option<String> {
    fn walk(v: &Value, depth: usize) -> Option<String> {
        if depth > 4 {
            return None;
        }
        match v {
            Value::Object(map) => {
                for key in [
                    "msg",
                    "message",
                    "error_msg",
                    "err_msg",
                    "errmsg",
                    "status_msg",
                    "error",
                    "toast",
                    "tip",
                ] {
                    if let Some(s) = map
                        .get(key)
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        return Some(s.to_string());
                    }
                }
                for key in ["data", "result", "body"] {
                    if let Some(child) = map.get(key) {
                        if let Some(s) = walk(child, depth + 1) {
                            return Some(s);
                        }
                    }
                }
                None
            }
            Value::Array(arr) => arr.iter().find_map(|item| walk(item, depth + 1)),
            _ => None,
        }
    }
    walk(v, 0)
}

/// v0.2.634：从豆包响应 JSON 提炼一段简短摘要（优先 msg/message，其次原文截断）。
/// v0.2.678：递归读取 data/result 中的消息，脱敏 Cookie/Token 并裁剪到 160 字符以内。
fn doubao_body_summary(v: &Value) -> String {
    if let Some(s) = doubao_find_msg(v) {
        let c = doubao_crop_text(&s, 160);
        if !c.is_empty() {
            return c;
        }
    }
    if let Some(s) = v.get("raw").and_then(Value::as_str) {
        return doubao_crop_text(s, 160);
    }
    doubao_crop_text(&v.to_string(), 160)
}

/// v0.2.679：活动接口专用请求头（在统一豆包头基础上换成豆包工作客户端 UA + `/chat/` Referer）。
fn doubao_campaign_headers(cookie: &str) -> Vec<(&'static str, String)> {
    let mut hs = doubao_request_headers(
        cookie,
        DOUBAO_SITE_ORIGIN,
        "https://www.doubao.com/chat/",
    );
    for (k, v) in hs.iter_mut() {
        if *k == "User-Agent" {
            *v = DOUBAO_WORK_UA.to_string();
        }
    }
    hs
}

/// v0.2.679：POST 一个豆包活动 JSON 接口并返回解析后的对象。
/// 非 2xx、空响应、非 JSON、非对象都返回带 HTTP 状态码的明确错误。
async fn doubao_campaign_post(
    client: &Client,
    cookie: &str,
    path: &str,
    body: &Value,
) -> Result<(u16, Value), String> {
    let url = format!("{DOUBAO_SITE_ORIGIN}{path}{DOUBAO_CAMPAIGN_QUERY}");
    let mut req = client
        .post(&url)
        .timeout(std::time::Duration::from_secs(DOUBAO_HTTP_TIMEOUT_SECS));
    for (k, v) in doubao_campaign_headers(cookie) {
        req = req.header(k, v);
    }
    let resp = req
        .json(body)
        .send()
        .await
        .map_err(|e| format!("豆包签到请求失败: {}", doubao_crop_text(&e.to_string(), 160)))?;
    let st = resp.status();
    let raw = crate::upstream::read_limited(resp, DOUBAO_BODY_LIMIT).await;
    let text = String::from_utf8_lossy(&raw).into_owned();
    if !st.is_success() {
        let summary = serde_json::from_str::<Value>(&text)
            .map(|v| doubao_body_summary(&v))
            .unwrap_or_else(|_| doubao_crop_text(&text, 160));
        return Err(format!("豆包签到失败 (HTTP {}): {}", st.as_u16(), summary));
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(format!(
            "豆包签到失败 (HTTP {}): 响应为空（非 JSON）",
            st.as_u16()
        ));
    }
    let parsed: Value = serde_json::from_str(trimmed).map_err(|_| {
        format!(
            "豆包签到失败 (HTTP {}): 响应不是 JSON: {}",
            st.as_u16(),
            doubao_crop_text(trimmed, 160)
        )
    })?;
    if !parsed.is_object() {
        return Err(format!(
            "豆包签到失败 (HTTP {}): 响应 JSON 不是对象: {}",
            st.as_u16(),
            doubao_body_summary(&parsed)
        ));
    }
    Ok((st.as_u16(), parsed))
}

/// v0.2.679：豆包每日签到（旧 `landing/checkin` 已废弃）：
/// 1) `v3/detail/` 查 `daily_signin` 今日状态，已签直接返回 `already` 文案；
/// 2) `item/reward/claim/` 领取（`campaign_item_code=daily_signin`），检查 `biz_error` 码；
/// 3) 复查 `v3/detail/`，只有 `checked_in_today` 翻 `true` 才算成功。
pub async fn doubao_run_checkin(client: &Client, cookie_str: &str) -> Result<Value, String> {
    let cookie = doubao_cookie_norm(cookie_str)?;
    let (_, detail1) = doubao_campaign_post(
        client,
        &cookie,
        DOUBAO_CHECKIN_DETAIL_PATH,
        &doubao_detail_body(),
    )
    .await?;
    if !doubao_outer_code_ok(&detail1) {
        return Ok(json!({ "status": 200, "body": detail1, "step": "detail" }));
    }
    if doubao_detail_checked_today(&detail1) == Some(true) {
        return Ok(json!({
            "status": 200,
            "body": { "code": 0, "msg": "今日已签到" },
            "step": "detail",
            "detail": detail1,
        }));
    }
    let (_, claim) = doubao_campaign_post(
        client,
        &cookie,
        DOUBAO_CHECKIN_CLAIM_PATH,
        &doubao_claim_body(),
    )
    .await?;
    if !doubao_outer_code_ok(&claim) {
        return Ok(json!({ "status": 200, "body": claim, "step": "claim" }));
    }
    if !doubao_claim_biz_ok(&claim) {
        let msg = doubao_claim_biz_msg(&claim);
        return Ok(json!({
            "status": 200,
            "body": { "code": 0, "msg": msg },
            "step": "claim",
            "claim": claim,
        }));
    }
    let (_, detail2) = doubao_campaign_post(
        client,
        &cookie,
        DOUBAO_CHECKIN_DETAIL_PATH,
        &doubao_detail_body(),
    )
    .await?;
    if doubao_outer_code_ok(&detail2) && doubao_detail_checked_today(&detail2) == Some(true) {
        return Ok(json!({
            "status": 200,
            "body": { "code": 0, "msg": "签到成功" },
            "step": "claim",
            "detail": detail2,
            "claim": claim,
        }));
    }
    Ok(json!({
        "status": 200,
        "body": { "code": 0, "msg": "豆包签到失败：领取后复查详情未显示今日已签到" },
        "step": "verify",
        "detail": detail2,
        "claim": claim,
    }))
}

/// CodeArts 账密/OAuth 凭证与 Qoder 免费/OpenAI-compat 转发助手共用小工具。
fn find_first_str(v: &Value, keys: &[&str]) -> Option<String> {
    match v {
        Value::Object(map) => {
            for k in keys {
                if let Some(s) = map.get(*k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                    return Some(s.to_string());
                }
            }
            for val in map.values() {
                if let Some(hit) = find_first_str(val, keys) {
                    return Some(hit);
                }
            }
            None
        }
        Value::Array(arr) => arr.iter().find_map(|item| find_first_str(item, keys)),
        _ => None,
    }
}

// ════════════════════════════════════════════════════════════════════════════
// ④ JWT Claims 无依赖解码检视器（B7）
// ════════════════════════════════════════════════════════════════════════════

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JwtInspectResult {
    pub valid_format: bool,
    pub header: Value,
    pub payload: Value,
    pub subject: Option<String>,
    pub email: Option<String>,
    pub issuer: Option<String>,
    pub exp: Option<u64>,
    pub iat: Option<u64>,
    pub expired: bool,
    pub ttl_secs: Option<i64>,
}

pub fn decode_jwt_claims(token: &str) -> Result<JwtInspectResult, String> {
    let raw_trim = token.trim();
    // v0.2.549：Authorization 方案名按 RFC 7235 大小写无关处理，`bearer `/`BEARER ` 同样剥离。
    let raw = raw_trim
        .strip_prefix("Bearer ")
        .or_else(|| {
            raw_trim
                .get(..7)
                .filter(|p| p.eq_ignore_ascii_case("bearer "))
                .map(|_| &raw_trim[7..])
        })
        .unwrap_or(raw_trim)
        .trim();
    let parts: Vec<&str> = raw.split('.').collect();
    if parts.len() < 2 {
        return Err("不是标准 JWT 三段格式 (header.payload.sig)".into());
    }
    let decode_seg = |s: &str| -> Result<Value, String> {
        let cleaned = s.trim_end_matches('=');
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(cleaned)
            .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(cleaned))
            .map_err(|e| format!("JWT Base64 解码失败: {e}"))?;
        serde_json::from_slice(&bytes).map_err(|e| format!("JWT JSON 解析失败: {e}"))
    };
    let header = decode_seg(parts[0])?;
    let payload = decode_seg(parts[1])?;
    let now = Utc::now().timestamp();
    let exp = payload.get("exp").and_then(Value::as_u64);
    let iat = payload.get("iat").and_then(Value::as_u64);
    let ttl_secs = exp.map(|e| i64::try_from(e).unwrap_or(i64::MAX).saturating_sub(now));
    Ok(JwtInspectResult {
        valid_format: parts.len() == 3,
        header,
        subject: payload.get("sub").and_then(Value::as_str).map(str::to_string),
        email: payload
            .get("email")
            .or_else(|| payload.pointer("/https://api.openai.com/profile/email"))
            .and_then(Value::as_str)
            .map(str::to_string),
        issuer: payload.get("iss").and_then(Value::as_str).map(str::to_string),
        exp,
        iat,
        expired: ttl_secs.is_some_and(|t| t <= 0),
        ttl_secs,
        payload,
    })
}

pub fn default_user_config_dir() -> Option<PathBuf> {
    dirs::config_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_qoder_body_matches_reference_vector() {
        assert_eq!(encode_qoder_body(b"hi"), b"$HzP");
        assert!(encode_qoder_body(b"").is_empty());
    }

    #[test]
    fn codearts_hmac_sha256_produces_valid_signature() {
        let hdrs = sign_codearts_request(
            "test-ak",
            "test-sk",
            None,
            "ca-test-123",
            "POST",
            "https://snap-access.cn-north-4.myhuaweicloud.com/api/v2/chat/completions",
            br#"{"model":"claude-sonnet-4-6"}"#,
            &[],
            Some("20261208T120000Z"),
        )
        .unwrap();
        let auth = hdrs.iter().find(|(k, _)| k == "authorization").unwrap().1.clone();
        assert!(auth.starts_with("SDK-HMAC-SHA256 Access=test-ak, SignedHeaders="));
        assert!(hdrs.iter().any(|(k, v)| k == "ide-name" && v == "CodeArts Agent"));
    }

    #[test]
    fn jwt_decoder_extracts_claims() {
        let hdr = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256"}"#);
        let pay = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(br#"{"sub":"u123","email":"a@b.c","exp":4102444800}"#);
        let res = decode_jwt_claims(&format!("{hdr}.{pay}.sig")).unwrap();
        assert_eq!(res.subject.as_deref(), Some("u123"));
        assert_eq!(res.email.as_deref(), Some("a@b.c"));
        assert!(!res.expired);
    }

    #[test]
    fn jwt_decoder_treats_exp_above_i64_max_as_future() {
        let hdr = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(br#"{"alg":"none"}"#);
        let pay = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(br#"{"exp":18446744073709551615}"#);
        let res = decode_jwt_claims(&format!("{hdr}.{pay}.sig")).unwrap();
        assert_eq!(res.exp, Some(u64::MAX));
        assert!(!res.expired, "ttl={:?}", res.ttl_secs);
        assert!(res.ttl_secs.unwrap() > 0);
    }

    #[test]
    fn expires_in_unix_handles_strings_floats_millis_and_saturates() {
        let now = 1_700_000_000u64;
        assert_eq!(expires_in_unix(&json!(3600), now), Some(now + 3600));
        assert_eq!(expires_in_unix(&json!("3600"), now), Some(now + 3600));
        assert_eq!(expires_in_unix(&json!(" 3600 "), now), Some(now + 3600));
        assert_eq!(expires_in_unix(&json!(3600.9), now), Some(now + 3600));
        // 毫秒值（> 10_000_000 阈值）按毫秒折算：36_000_000ms = 10 小时 = 36000 秒。
        assert_eq!(expires_in_unix(&json!(36_000_000u64), now), Some(now + 36_000));
        assert_eq!(expires_in_unix(&json!("36000000"), now), Some(now + 36_000));
        // 负数 / 非有限 / 非数字 / null 一律 None，不产生回卷的极大时间戳。
        for bad in [json!(-1), json!(-1.5), json!("-5"), json!("abc"), json!(null), json!(true)] {
            assert_eq!(expires_in_unix(&bad, now), None, "{bad}");
        }
        // 极大 expires_in 饱和在合理上限（100 年），不溢出 panic。
        let huge = expires_in_unix(&json!(u64::MAX), now).expect("huge");
        assert_eq!(huge, now + 100 * 365 * 24 * 3600);
        let huge_float = expires_in_unix(&json!(1.0e300f64), now).expect("huge float");
        assert_eq!(huge_float, now + 100 * 365 * 24 * 3600);
        assert_eq!(expires_in_unix(&json!(1.0e300f64), u64::MAX), Some(u64::MAX));
        // qoder_now_unix 在当前真实时钟下为正常正数（非 0 / 非回卷值）。
        assert!(qoder_now_unix() > 1_600_000_000);
    }

    #[test]
    fn qoder_exp_from_rejects_pre_epoch_rfc3339_time() {
        assert_eq!(
            qoder_exp_from(&json!({"expires_at": "1969-12-31T23:59:59Z"})),
            None
        );
        assert_eq!(
            qoder_exp_from(&json!({"expires_at": "1970-01-01T00:00:01Z"})),
            Some(1)
        );
        assert_eq!(
            qoder_exp_from(&json!({"expires_at": "1798675200000"})),
            Some(1798675200)
        );
        assert_eq!(
            qoder_exp_from(&json!({"expires_at": 1798675200000u64})),
            Some(1798675200)
        );
        assert_eq!(qoder_exp_from(&json!({})), None);
    }
    // ---- §4.418：extra_providers.rs 三个纯测试直测 Qoder 模型名归一/三段编码/签名路径/SSE 信封拆包、CodeArts RFC3986/query/凭据解析/签名向量与指纹、find_first_str/JWT 解码边角 ----
    #[test]
    fn resolve_qoder_model_encode_signature_path_and_uuid_edges() {
        let cases: &[(&str, &str, &str, bool)] = &[
            ("qwen4max", "Qwen4-Max", "qmodel_latest", true),
            ("qmodel-latest", "Qwen4-Max", "qmodel_latest", true),
            (" Qwen 4-Max ", "Qwen4-Max", "qmodel_latest", true),
            ("qwen3.8max", "Qwen3.8-Max", "qmodel_38max", true),
            ("qmodel-38-max", "Qwen3.8-Max", "qmodel_38max", true),
            ("qwen3.8flash", "Qwen3.8-Flash", "qfmodel", true),
            ("QFModel", "Qwen3.8-Flash", "qfmodel", true),
            ("deepseek-v4-pro", "DeepSeek-V4-Pro", "dmodel", true),
            ("dmodel", "DeepSeek-V4-Pro", "dmodel", true),
            ("deepseekflash", "DeepSeek-Flash", "dfmodel", false),
            ("deepseek-4.1-flash", "DeepSeek-Flash", "dfmodel", false),
            ("dfmodel", "DeepSeek-Flash", "dfmodel", false),
            ("kimi-k3.1-pro", "Kimi-K3.1-Pro", "kmodel_latest", false),
            ("Kimi K3", "Kimi-K3.1-Pro", "kmodel_latest", false),
            ("kmodel-late", "Kimi-K3.1-Pro", "kmodel_latest", false),
            ("kmodel-full", "Kimi-K3.1-Pro", "kmodel_latest", false),
            ("kmodel-flash", "Kimi-K3.1-Pro", "kmodel_latest", false),
            ("kmodel-latest", "Kimi-K3.1-Pro", "kmodel_latest", false),
            ("glm5.4", "GLM-5.4", "gmodel_latest", true),
            ("glm-5.3", "GLM-5.4", "gmodel_latest", true),
            ("gmodel-latest", "GLM-5.4", "gmodel_latest", true),
            ("gmodel", "GLM-5.4", "gmodel_latest", true),
            ("step-5-preview", "Step-5-Preview", "jmodel", true),
            ("jmodel", "Step-5-Preview", "jmodel", true),
            ("minimax-m3.1-flash", "MiniMax-M3.1-Flash", "mmodel", true),
            ("minimax-m2.7", "MiniMax-M3.1-Flash", "mmodel", true),
            ("mmodel", "MiniMax-M3.1-Flash", "mmodel", true),
            ("hunger-g", "HungerG", "hmodel", true),
            ("hmodel", "HungerG", "hmodel", true),
        ];
        for (input, disp, key, reasoning) in cases {
            assert_eq!(
                resolve_qoder_model_key(input),
                (disp.to_string(), key.to_string(), *reasoning),
                "{input}"
            );
        }
        for builtin in QODER_BUILTIN_MODELS {
            let (disp, _key, _r) = resolve_qoder_model_key(builtin);
            assert_eq!(&disp, builtin, "{builtin}");
        }
        assert_eq!(
            resolve_qoder_model_key(" Custom-Model "),
            (
                " Custom-Model ".to_string(),
                " Custom-Model ".to_string(),
                false
            )
        );
        assert_eq!(
            resolve_qoder_model_key("glm-5.2"),
            ("glm-5.2".to_string(), "glm-5.2".to_string(), false)
        );
        assert_eq!(
            resolve_qoder_model_key(""),
            (String::new(), String::new(), false)
        );

        let vectors: &[(&[u8], &[u8])] = &[
            (b"hi", b"$HzP"),
            (b"abc", b"MSK#"),
            (b"abcd", b"$$KMD_#S"),
            (b"a", b"$p$#"),
            (b"ab", b"$SB#"),
            (b"hello world", b"YuHp$Hq&J(WPHFru"),
            (b"\x00\xff\x01", b"dvq_"),
            (b"", b""),
        ];
        for (plain, want) in vectors {
            let got = encode_qoder_body(plain);
            assert_eq!(&got[..], *want, "{plain:?}");
            for &b in &got {
                assert!(b == b'$' || QODER_CUSTOM_ALPHABET.contains(&b), "{b}");
            }
        }
        let same = encode_qoder_body(b"hello world");
        assert_eq!(same, encode_qoder_body(b"hello world"));
        assert_eq!(encode_qoder_body(b"hi").len(), 4);
        for n in 1..=40usize {
            let src = vec![b'x'; n];
            let enc = encode_qoder_body(&src);
            let expect_len = base64::engine::general_purpose::STANDARD.encode(&src).len();
            assert_eq!(enc.len(), expect_len, "n={n}");
        }

        assert_eq!(
            qoder_signature_path("https://gateway.qoder.com.cn/algo/api/v2/x?Encode=1").unwrap(),
            "/api/v2/x"
        );
        assert_eq!(
            qoder_signature_path("https://h.example.com/algo").unwrap(),
            ""
        );
        assert_eq!(
            qoder_signature_path("https://h.example.com/foo/algo/bar").unwrap(),
            "/foo/algo/bar"
        );
        assert_eq!(
            qoder_signature_path("https://h.example.com/algorithm/x").unwrap(),
            "rithm/x"
        );
        assert_eq!(qoder_signature_path("https://h.example.com").unwrap(), "/");
        assert!(qoder_signature_path("not a url")
            .unwrap_err()
            .contains("请求地址无效"));

        let os = qoder_machine_os();
        assert!(
            [
                "x86_64_windows",
                "aarch64_windows",
                "x86_64_darwin",
                "aarch64_darwin",
                "x86_64_linux",
                "aarch64_linux"
            ]
            .contains(&os.as_str()),
            "{os}"
        );

        let simple = uuid_v4_simple();
        assert_eq!(simple.len(), 32);
        assert!(simple
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert_eq!(&simple[12..13], "4");
        assert!(matches!(&simple[16..17], "8" | "9" | "a" | "b"));
        let hyphen = uuid_v4_hyphenated();
        assert_eq!(hyphen.len(), 36);
        let parts: Vec<&str> = hyphen.split('-').collect();
        assert_eq!(
            parts.iter().map(|p| p.len()).collect::<Vec<_>>(),
            vec![8, 4, 4, 4, 12]
        );
        assert_eq!(&parts[2][..1], "4");
        assert!(matches!(&parts[3][..1], "8" | "9" | "a" | "b"));
        assert!(hyphen
            .bytes()
            .filter(|b| *b != b'-')
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert_ne!(hyphen, uuid_v4_hyphenated());
        assert_ne!(simple, uuid_v4_simple());
        let rh = random_hex(4);
        assert_eq!(rh.len(), 8);
        assert!(rh
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert_ne!(rh, random_hex(4));
        assert_eq!(random_hex(0), "");
        assert_eq!(hex_lower(&[0x00, 0x0f, 0xff, 0xa5]), "000fffa5");
        assert_eq!(hex_lower(&[]), "");
    }

    #[test]
    fn qoder_unwrap_sse_rfc3986_query_and_codearts_parse_creds_edges() {
        assert!(matches!(qoder_unwrap_sse_data(""), QoderSseUnwrapped::Skip));
        assert!(matches!(
            qoder_unwrap_sse_data("   \n\t "),
            QoderSseUnwrapped::Skip
        ));
        assert!(matches!(
            qoder_unwrap_sse_data("[DONE]"),
            QoderSseUnwrapped::Done
        ));
        assert!(matches!(
            qoder_unwrap_sse_data("  [DONE] \n"),
            QoderSseUnwrapped::Done
        ));
        assert!(matches!(
            qoder_unwrap_sse_data("not json"),
            QoderSseUnwrapped::Skip
        ));
        assert!(matches!(
            qoder_unwrap_sse_data("{\"statusCodeValue\":200}"),
            QoderSseUnwrapped::Skip
        ));
        assert!(matches!(
            qoder_unwrap_sse_data("{}"),
            QoderSseUnwrapped::Skip
        ));
        assert!(matches!(
            qoder_unwrap_sse_data("{\"body\":null}"),
            QoderSseUnwrapped::Skip
        ));
        assert!(matches!(
            qoder_unwrap_sse_data("{\"body\":\"[DONE]\"}"),
            QoderSseUnwrapped::Done
        ));
        assert!(matches!(
            qoder_unwrap_sse_data("{\"body\":\"plain text\"}"),
            QoderSseUnwrapped::Skip
        ));
        assert!(matches!(
            qoder_unwrap_sse_data("{\"body\":\"\"}"),
            QoderSseUnwrapped::Skip
        ));
        match qoder_unwrap_sse_data("{\"statusCodeValue\":200,\"body\":\"{\\\"a\\\":1}\"}") {
            QoderSseUnwrapped::Chunk(v) => assert_eq!(v, json!({"a": 1})),
            _ => panic!("expected chunk"),
        }
        match qoder_unwrap_sse_data("{\"statusCodeValue\":200,\"body\":[1,2,{\"k\":true}]}") {
            QoderSseUnwrapped::Chunk(v) => assert_eq!(v, json!([1, 2, {"k": true}])),
            _ => panic!("expected chunk"),
        }
        match qoder_unwrap_sse_data("{\"body\":42}") {
            QoderSseUnwrapped::Chunk(v) => assert_eq!(v, json!(42)),
            _ => panic!("expected chunk"),
        }
        match qoder_unwrap_sse_data("{\"statusCodeValue\":\"200\",\"body\":{\"ok\":1}}") {
            QoderSseUnwrapped::Chunk(v) => assert_eq!(v, json!({"ok": 1})),
            _ => panic!("expected chunk"),
        }
        match qoder_unwrap_sse_data("{\"statusCodeValue\":429,\"body\":\"busy\"}") {
            QoderSseUnwrapped::Err(code, msg) => {
                assert_eq!(code, 429);
                assert_eq!(msg, "busy");
            }
            _ => panic!("expected err"),
        }
        match qoder_unwrap_sse_data("{\"statusCodeValue\":401,\"body\":{\"error\":\"bad\"}}") {
            QoderSseUnwrapped::Err(code, msg) => {
                assert_eq!(code, 401);
                assert_eq!(msg, "{\"error\":\"bad\"}");
            }
            _ => panic!("expected err"),
        }
        match qoder_unwrap_sse_data("{\"statusCodeValue\":500}") {
            QoderSseUnwrapped::Err(code, msg) => {
                assert_eq!(code, 500);
                assert_eq!(msg, "");
            }
            _ => panic!("expected err"),
        }
        match qoder_unwrap_sse_data("{\"statusCodeValue\":999,\"body\":\"x\"}") {
            QoderSseUnwrapped::Err(code, msg) => {
                assert_eq!(code, 502);
                assert_eq!(msg, "x");
            }
            _ => panic!("expected err"),
        }
        match qoder_unwrap_sse_data("{\"statusCodeValue\":42,\"body\":\"x\"}") {
            QoderSseUnwrapped::Err(code, _) => assert_eq!(code, 502),
            _ => panic!("expected err"),
        }
        match qoder_unwrap_sse_data("{\"statusCodeValue\":599,\"body\":null}") {
            QoderSseUnwrapped::Err(code, msg) => {
                assert_eq!(code, 599);
                assert_eq!(msg, "null");
            }
            _ => panic!("expected err"),
        }
        match qoder_unwrap_sse_data("{\"statusCodeValue\":100,\"body\":\"[DONE]\"}") {
            QoderSseUnwrapped::Err(code, msg) => {
                assert_eq!(code, 100);
                assert_eq!(msg, "[DONE]");
            }
            _ => panic!("expected err"),
        }

        assert_eq!(rfc3986_encode(""), "");
        assert_eq!(rfc3986_encode("AZaz09-_.~"), "AZaz09-_.~");
        assert_eq!(
            rfc3986_encode("A-Z a_z.~0/9?&=#中"),
            "A-Z%20a_z.~0%2F9%3F%26%3D%23%E4%B8%AD"
        );
        assert_eq!(rfc3986_encode("%20"), "%2520");
        assert_eq!(rfc3986_encode("a+b"), "a%2Bb");
        assert_eq!(rfc3986_encode(" x"), "%20x");

        let u = url::Url::parse("https://h.example.com/p?b=2&a=1&a=0&c=x%20y&d=%2F&e").unwrap();
        assert_eq!(canonical_query_str(&u), "a=0&a=1&b=2&c=x%20y&d=%2F&e=");
        let u2 = url::Url::parse("https://h.example.com/p?b%20k=1&a=2&a=1").unwrap();
        assert_eq!(canonical_query_str(&u2), "a=1&a=2&b%20k=1");
        let u3 = url::Url::parse("https://h.example.com/p").unwrap();
        assert_eq!(canonical_query_str(&u3), "");

        assert_eq!(
            codearts_parse_creds("  AK1 : SK1  "),
            Ok(("AK1".into(), "SK1".into(), None))
        );
        assert_eq!(
            codearts_parse_creds("a:b:c"),
            Ok(("a".into(), "b:c".into(), None))
        );
        assert_eq!(
            codearts_parse_creds("{\"ak\":\" A \",\"sk\":\" S \",\"security_token\":\" T \"}"),
            Ok(("A".into(), "S".into(), Some("T".into())))
        );
        assert_eq!(
            codearts_parse_creds(
                "{\"nested\":{\"access_key\":\"x\",\"secretKey\":\"y\"},\"securityToken\":\"z\"}"
            ),
            Ok(("x".into(), "y".into(), Some("z".into())))
        );
        assert_eq!(
            codearts_parse_creds(
                "{\"access_key_id\":\"  \",\"accessKey\":\"k\",\"secret_access_key\":\"s\"}"
            ),
            Ok(("k".into(), "s".into(), None))
        );
        assert_eq!(
            codearts_parse_creds("{\"ak\":7,\"sk\":\"s\"}").unwrap_err(),
            "CodeArts JSON 缺少 ak"
        );
        assert_eq!(
            codearts_parse_creds("{\"ak\":\"k\",\"sk\":\"  \"}").unwrap_err(),
            "CodeArts JSON 缺少 sk"
        );
        assert!(codearts_parse_creds("{bad json")
            .unwrap_err()
            .contains("CodeArts JSON 凭证无效"));
        for bad in [
            ":sk", "ak:", " : ", "plain", "", "  ", "[1,2]", "a:b", " ak :  ",
        ] {
            let got = codearts_parse_creds(bad);
            if bad == "a:b" {
                assert_eq!(got, Ok(("a".into(), "b".into(), None)));
            } else if bad == " ak :  " {
                assert!(got.is_err(), "{bad}");
            } else {
                assert!(got.is_err(), "{bad}");
                if !bad.starts_with('{') {
                    assert!(got.unwrap_err().contains("AK:SK"), "{bad}");
                }
            }
        }

        let v = json!({"x": 1, "k2": "  ", "k1": 5, "nested": {"k1": " hit "}});
        assert_eq!(find_first_str(&v, &["k1", "k2"]), Some("hit".to_string()));
        assert_eq!(
            find_first_str(&json!({"k2": " v2 ", "k1": " v1 "}), &["k1", "k2"]),
            Some("v1".to_string())
        );
        assert_eq!(
            find_first_str(&json!([{"a": 1}, {"deep": {"a": " arr "}}]), &["a"]),
            Some("arr".to_string())
        );
        assert_eq!(
            find_first_str(&json!({"arr": [1, {"b": " in "}], "a": ""}), &["a", "b"]),
            Some("in".to_string())
        );
        assert_eq!(find_first_str(&json!("str"), &["a"]), None);
        assert_eq!(find_first_str(&json!(null), &["a"]), None);
        assert_eq!(find_first_str(&json!([]), &["a"]), None);
        assert_eq!(find_first_str(&json!({"a": "x"}), &[]), None);
        assert_eq!(
            find_first_str(&json!({"a": "\u{3000} x \n"}), &["a"]),
            Some("x".to_string())
        );
    }

    #[test]
    fn sign_codearts_vectors_fingerprint_and_decode_jwt_edges() {
        let h1 = sign_codearts_request(
            "AK",
            "SK",
            None,
            "acc",
            "GET",
            "https://h.example.com:8443/p/a?z=1&a=%20x",
            b"",
            &[
                ("X-Custom", " v "),
                ("Authorization", "Bearer z"),
                ("X-SDK-Date", "old"),
                ("content-type", "text/plain"),
            ],
            Some("20260102T030405Z"),
        )
        .unwrap();
        assert_eq!(
            h1[0].1,
            "SDK-HMAC-SHA256 Access=AK, SignedHeaders=content-type;host;x-custom;x-sdk-date, Signature=f4af08490bc19b9e77a210ce375db7f6679b47a35840f1d40f1a4913b4fa1bbc"
        );
        assert_eq!(
            h1.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(),
            vec![
                "authorization",
                "content-type",
                "x-custom",
                "x-sdk-date",
                "ide-name",
                "ide-version",
                "plugin-name",
                "plugin-version",
                "user-agent",
                "x-snap-traceid"
            ]
        );
        let d1: std::collections::HashMap<&str, &str> =
            h1.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert_eq!(d1["content-type"], "text/plain");
        assert_eq!(d1["x-custom"], "v");
        assert_eq!(d1["x-sdk-date"], "20260102T030405Z");
        assert_eq!(d1["ide-name"], "CodeArts Agent");
        assert_eq!(d1["ide-version"], "1.109.5");
        assert_eq!(d1["plugin-name"], "snap_vscode");
        assert_eq!(d1["plugin-version"], "26.11.200");
        assert_eq!(
            d1["user-agent"],
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) CodeArts Agent/1.109.5 Chrome/126.0.6478.234 Electron/31.7.7 Safari/537.36 device/414322309db5c06d"
        );
        let trace = d1["x-snap-traceid"];
        assert_eq!(trace.len(), 32);
        assert!(trace
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert!(!h1.iter().any(|(k, _)| k == "host"));

        let h2 = sign_codearts_request(
            " ak ",
            " sk ",
            Some(" tok "),
            "acc",
            "POST",
            "https://snap.example.com/v1/x",
            b"hello",
            &[
                ("X-Session", " s1 "),
                ("x-security-token", "old"),
                ("User-Agent", "UA/1"),
            ],
            Some("20260102T030405Z"),
        )
        .unwrap();
        assert_eq!(
            h2[0].1,
            "SDK-HMAC-SHA256 Access=ak, SignedHeaders=content-type;host;user-agent;x-sdk-content-sha256;x-sdk-date;x-security-token;x-session, Signature=34ddaac54029eb23d77de8bd8bc4ca6be96ca1ab7ab441177963b2411a1d3e0c"
        );
        let d2: std::collections::HashMap<&str, &str> =
            h2.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert_eq!(d2["content-type"], "application/json");
        assert!(h2.iter().any(|(k, v)| k == "user-agent" && v == "UA/1"));
        assert_eq!(
            d2["user-agent"],
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) CodeArts Agent/1.109.5 Chrome/126.0.6478.234 Electron/31.7.7 Safari/537.36 device/414322309db5c06d"
        );
        assert_eq!(
            d2["x-sdk-content-sha256"],
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
        assert_eq!(d2["x-security-token"], "tok");
        assert_eq!(d2["x-session"], "s1");
        assert!(!h2.iter().any(|(k, _)| k == "x-security-token-old"));

        let h3 = sign_codearts_request(
            "AK",
            "SK",
            Some("  "),
            "acc",
            "PUT",
            "https://snap.example.com/v1/x/",
            b"",
            &[
                (" ", "x"),
                ("Authorization", "keep"),
                ("Content-Type", " app/json "),
                ("x-sdk-date", "old"),
                ("x-security-token", "drop"),
                ("x-sdk-content-sha256", "drop"),
            ],
            Some("20260102T030405Z"),
        )
        .unwrap();
        assert_eq!(
            h3[0].1,
            "SDK-HMAC-SHA256 Access=AK, SignedHeaders=content-type;host;x-sdk-content-sha256;x-sdk-date;x-security-token, Signature=d1725c0c1bffcc64836ba5d41b86b84fc0e1dc2bb24e42d197d72ca1c5d5cd8f"
        );
        assert_eq!(
            h3.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(),
            vec![
                "authorization",
                "content-type",
                "x-sdk-content-sha256",
                "x-sdk-date",
                "x-security-token",
                "ide-name",
                "ide-version",
                "plugin-name",
                "plugin-version",
                "user-agent",
                "x-snap-traceid"
            ]
        );
        let d3: std::collections::HashMap<&str, &str> =
            h3.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert_eq!(d3["content-type"], "app/json");
        assert_eq!(d3["x-security-token"], "drop");
        assert_eq!(d3["x-sdk-content-sha256"], "drop");

        assert_eq!(
            sign_codearts_request(
                " ",
                "SK",
                None,
                "a",
                "GET",
                "https://h.example.com/",
                b"",
                &[],
                None
            )
            .unwrap_err(),
            "CodeArts 凭据缺少 AK 或 SK"
        );
        assert_eq!(
            sign_codearts_request(
                "AK",
                "",
                None,
                "a",
                "GET",
                "https://h.example.com/",
                b"",
                &[],
                None
            )
            .unwrap_err(),
            "CodeArts 凭据缺少 AK 或 SK"
        );
        assert!(
            sign_codearts_request("AK", "SK", None, "a", "GET", "not a url", b"", &[], None)
                .unwrap_err()
                .starts_with("CodeArts URL 无效")
        );
        let auto = sign_codearts_request(
            "AK",
            "SK",
            None,
            "acc",
            "GET",
            "https://h.example.com/",
            b"",
            &[],
            None,
        )
        .unwrap();
        let auto_date = &auto.iter().find(|(k, _)| k == "x-sdk-date").unwrap().1;
        assert_eq!(auto_date.len(), 16);
        assert!(
            auto_date.ends_with('Z') && auto_date.contains('T'),
            "{auto_date}"
        );
        assert!(auto[0].1.starts_with(
            "SDK-HMAC-SHA256 Access=AK, SignedHeaders=content-type;host;x-sdk-date, Signature="
        ));

        let fp = CodeartsFingerprint::derive("acc");
        assert_eq!(fp.seed, "414322309db5c06d");
        assert!(fp.user_agent.ends_with("device/414322309db5c06d"));
        assert_eq!(
            CodeartsFingerprint::derive("ca-test-123").seed,
            "bd57a91386e15b19"
        );
        assert_eq!(CodeartsFingerprint::derive("").seed, "e3b0c44298fc1c14");
        assert_ne!(
            CodeartsFingerprint::derive("a").seed,
            CodeartsFingerprint::derive("b").seed
        );

        let b64u = |s: &str| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(s.as_bytes());
        let hdr = b64u("{\"alg\":\"HS256\",\"typ\":\"JWT\"}");
        let pay = b64u(
            "{\"sub\":\" u1 \",\"email\":\"e@x\",\"iss\":\"iss1\",\"iat\":100,\"exp\":4102444800}",
        );
        let r = decode_jwt_claims(&format!("Bearer {hdr}.{pay}.sig")).unwrap();
        assert!(r.valid_format);
        assert_eq!(r.header, json!({"alg": "HS256", "typ": "JWT"}));
        assert_eq!(r.subject.as_deref(), Some(" u1 "));
        assert_eq!(r.email.as_deref(), Some("e@x"));
        assert_eq!(r.issuer.as_deref(), Some("iss1"));
        assert_eq!(r.exp, Some(4102444800));
        assert_eq!(r.iat, Some(100));
        assert!(!r.expired);
        let ttl = r.ttl_secs.expect("ttl");
        let expect = 4102444800i64 - chrono::Utc::now().timestamp();
        assert!(ttl <= expect + 1 && ttl >= expect - 1, "{ttl} vs {expect}");

        let padded_hdr = base64::engine::general_purpose::STANDARD.encode(br#"{"alg":"RS256"}"#);
        let r2 = decode_jwt_claims(&format!("  {padded_hdr}.{pay}  ")).unwrap();
        assert!(!r2.valid_format);
        assert_eq!(r2.header, json!({"alg": "RS256"}));
        assert_eq!(r2.subject.as_deref(), Some(" u1 "));

        let old_pay = b64u("{\"exp\":1,\"iat\":2}");
        let r3 = decode_jwt_claims(&format!("{hdr}.{old_pay}.x")).unwrap();
        assert!(r3.expired);
        assert!(r3.ttl_secs.unwrap() < 0);
        assert_eq!(r3.iat, Some(2));
        assert_eq!(r3.subject, None);
        assert_eq!(r3.email, None);
        assert_eq!(r3.issuer, None);

        let bare = b64u("{\"sub\":7,\"email\":null,\"iss\":\"\",\"exp\":\"soon\"}");
        let r4 = decode_jwt_claims(&format!("{hdr}.{bare}.x.y")).unwrap();
        assert!(!r4.valid_format);
        assert_eq!(r4.subject, None);
        assert_eq!(r4.email, None);
        assert_eq!(r4.issuer, Some(String::new()));
        assert_eq!(r4.exp, None);
        assert_eq!(r4.ttl_secs, None);
        assert!(!r4.expired);

        let arr_pay = b64u("[1,2]");
        let r5 = decode_jwt_claims(&format!("{hdr}.{arr_pay}.x")).unwrap();
        assert_eq!(r5.payload, json!([1, 2]));
        assert_eq!(r5.subject, None);
        assert_eq!(r5.exp, None);
        assert!(!r5.expired);

        assert!(decode_jwt_claims("abc")
            .unwrap_err()
            .contains("不是标准 JWT 三段格式"));
        assert!(decode_jwt_claims("")
            .unwrap_err()
            .contains("不是标准 JWT 三段格式"));
        assert!(decode_jwt_claims("!!!.###.x")
            .unwrap_err()
            .contains("JWT Base64 解码失败"));
        assert!(decode_jwt_claims(&format!("{hdr}.!!!.x"))
            .unwrap_err()
            .contains("JWT Base64 解码失败"));
        assert!(decode_jwt_claims(&format!("{hdr}.{}.x", b64u("not json")))
            .unwrap_err()
            .contains("JWT JSON 解析失败"));
        assert_eq!(
            decode_jwt_claims(&format!("{}.{pay}.x", b64u("[1]")))
                .unwrap()
                .header,
            json!([1])
        );

        let _ = default_user_config_dir();
        assert_eq!(QODER_CUSTOM_ALPHABET.len(), 64);
        assert_eq!(QODER_STD_ALPHABET.len(), 64);
        assert_eq!(QODER_MAX_OUTPUT_TOKENS, 32_768);
        assert_eq!(CODEARTS_BUILTIN_MODELS.len(), 6);
        assert_eq!(
            DOUBAO_BUILTIN_MODELS,
            ["doubao-seed-1.6", "doubao-pro-256k", "doubao-1.5-pro"].as_slice()
        );
    }

    #[test]
    fn v549_codearts_creds_strips_utf8_bom() {
        // 手算：前导 BOM + 空白剥掉后按 JSON 解析，ak/sk 两端 trim。
        let bom = "\u{feff}  {\"ak\":\" A \",\"sk\":\" S \"}";
        assert_eq!(
            codearts_parse_creds(bom),
            Ok(("A".into(), "S".into(), None))
        );
        // 手算：BOM 后是 AK:SK 走冒号分支。
        assert_eq!(
            codearts_parse_creds("\u{feff}AK:SK"),
            Ok(("AK".into(), "SK".into(), None))
        );
    }

    #[test]
    fn v549_jwt_bearer_scheme_is_case_insensitive() {
        let b64u = |s: &str| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(s.as_bytes());
        let hdr = b64u("{\"alg\":\"none\"}");
        let pay = b64u("{\"sub\":\"u549\",\"exp\":4102444800}");
        let jwt = format!("{hdr}.{pay}.sig");
        // 手算：`bearer `/`BEARER ` 均按方案剥离，subject 仍为 u549。
        let lower = decode_jwt_claims(&format!("bearer {jwt}")).unwrap();
        assert_eq!(lower.subject.as_deref(), Some("u549"));
        assert_eq!(lower.exp, Some(4102444800));
        let upper = decode_jwt_claims(&format!("  BEARER   {jwt}  ")).unwrap();
        assert_eq!(upper.subject.as_deref(), Some("u549"));
        assert!(upper.valid_format);
        // 仅前缀是 Bearer 但缺空格不算方案，仍按原串当 JWT 解码并报错。
        assert!(decode_jwt_claims(&format!("Bearer{jwt}")).is_err());
    }
}

#[cfg(test)]
mod qoder_err_tests {
    use super::*;

    const RESOURCE_LIMIT_FRAME: &str = r#"{"error":{"code":403,"message":"{\"code\":\"403\",\"message\":\"{\\\"code\\\":\\\"10605\\\",\\\"message\\\":\\\"{\\\\\\\"errorCode\\\\\\\":0,\\\\\\\"isQueued\\\\\\\":true,\\\\\\\"modelKey\\\\\\\":\\\\\\\"dfmodel\\\\\\\",\\\\\\\"queueCount\\\\\\\":1,\\\\\\\"queueType\\\\\\\":\\\\\\\"p4\\\\\\\",\\\\\\\"retryAfterSeconds\\\\\\\":60,\\\\\\\"serviceAvailable\\\\\\\":true,\\\\\\\"subCode\\\\\\\":\\\\\\\"RESOURCE_LIMIT\\\\\\\",\\\\\\\"waitTime\\\\\\\":60}\\\",\\\"subCode\\\":\\\"RESOURCE_LIMIT\\\"}\"}"}}"#;

    #[test]
    fn resource_limit_frame_is_429_with_retry_hint() {
        match qoder_unwrap_sse_data(RESOURCE_LIMIT_FRAME) {
            QoderSseUnwrapped::Err(code, msg) => {
                assert_eq!(code, 429, "msg={msg}");
                assert!(msg.contains("RESOURCE_LIMIT"), "msg={msg}");
                assert!(msg.contains("60"), "msg={msg}");
            }
            _ => panic!("expected Err for resource-limit frame"),
        }
    }

    #[test]
    fn plain_error_frame_is_502_with_message() {
        match qoder_unwrap_sse_data(r#"{"error":{"code":403,"message":"{\"code\":\"40001\",\"message\":\"bad request\"}"}}"#) {
            QoderSseUnwrapped::Err(code, msg) => {
                assert_eq!(code, 502, "msg={msg}");
                assert!(msg.contains("40001"), "msg={msg}");
                assert!(msg.contains("bad request"), "msg={msg}");
            }
            _ => panic!("expected Err for plain error frame"),
        }
        assert_eq!(qoder_parse_upstream_error("upstream boom").0, 502);
    }

    #[test]
    fn envelope_body_error_frame_is_429() {
        // 真实上游形态：{statusCodeValue:200, body:"{\"error\":{...}}"}; 较多层嵌套 10605
        let body = RESOURCE_LIMIT_FRAME.replace('\\', "\\\\").replace('"', "\\\"");
        let env = format!(r#"{{"statusCodeValue":200,"body":"{}"}}"#, body);
        match qoder_unwrap_sse_data(&env) {
            QoderSseUnwrapped::Err(code, msg) => {
                assert_eq!(code, 429, "msg={msg}");
                assert!(msg.contains("60"), "msg={msg}");
            }
            _ => panic!("expected Err for envelope body error"),
        }
        // 外层 403 + 内层 10605 排队 → 仍按 429 暴露
        let env2 = format!(r#"{{"statusCodeValue":403,"body":"{}"}}"#, body.replace("\\n", ""));
        match qoder_unwrap_sse_data(&env2) {
            QoderSseUnwrapped::Err(code, msg) => {
                assert_eq!(code, 429, "msg={msg}");
            }
            _ => panic!("expected Err for 403 envelope"),
        }
    }

    #[test]
    fn v550_strip_utf8_bom_lets_local_json_parse() {
        // 手算：带 BOM 的 JSON 直接解析必失败；剥掉 U+FEFF 后字段值保持原样（含 trim 语义处由调用方处理）。
        let raw = "\u{feff}{\"token\":\" tok_1 \",\"refresh_token\":\"rt_1\"}";
        assert!(serde_json::from_str::<Value>(raw).is_err());
        let v: Value = serde_json::from_str(strip_utf8_bom(raw)).unwrap();
        assert_eq!(
            find_first_str(&v, &["token", "access_token"]),
            Some("tok_1".to_string())
        );
        assert_eq!(
            find_first_str(&v, &["refresh_token"]),
            Some("rt_1".to_string())
        );
        // 无 BOM 逐位不变。
        let plain = "{\"token\":\"tok_1\"}";
        assert_eq!(strip_utf8_bom(plain), plain);
        assert_eq!(strip_utf8_bom(""), "");
        // 只剥一个前导 BOM（双 BOM 仍保留第二个，不吞数据）。
        assert_eq!(strip_utf8_bom("\u{feff}\u{feff}x"), "\u{feff}x");
    }

    #[test]
    fn v552_qoder_exp_from_trims_and_handles_boundaries() {
        // 手算：2026-01-01T00:00:00Z = 2025-01-01(1735689600) + 365*86400(31536000) = 1767225600。
        assert_eq!(
            qoder_exp_from(&json!({"expires_at": " 2026-01-01T00:00:00Z "})),
            Some(1_767_225_600)
        );
        assert_eq!(
            qoder_exp_from(&json!({"expires_at": "\n1970-01-01T00:00:01Z\t"})),
            Some(1)
        );
        // 1969 年（负时间戳）仍拒绝。
        assert_eq!(
            qoder_exp_from(&json!({"expires_at": " 1969-12-31T23:59:59Z "})),
            None
        );
        // 带空白的秒级整数原样返回；毫秒级（> 10_000_000_000）折算为秒。
        assert_eq!(
            qoder_exp_from(&json!({"expires_at": " 1798675200 "})),
            Some(1_798_675_200)
        );
        assert_eq!(
            qoder_exp_from(&json!({"expires_at": " 1798675200000 "})),
            Some(1_798_675_200)
        );
        // 恰好等于阈值 10_000_000_000 不除 1000；+1 才除。
        assert_eq!(
            qoder_exp_from(&json!({"expires_at": "10000000000"})),
            Some(10_000_000_000)
        );
        assert_eq!(
            qoder_exp_from(&json!({"expires_at": "10000000001"})),
            Some(10_000_000)
        );
        // 负号 / 非数字 / 超 u64 整数均落空（回退 expires_in 也不存在 → None）。
        assert_eq!(qoder_exp_from(&json!({"expires_at": "-1"})), None);
        assert_eq!(qoder_exp_from(&json!({"expires_at": "abc"})), None);
        assert_eq!(
            qoder_exp_from(&json!({"expires_at": "99999999999999999999999"})),
            None
        );
    }

    // ---- v0.2.576：Qoder 过期时间文本单 BOM 归一 + 浮点转 u64 饱和 ----

    #[test]
    fn v576_trim_qoder_exp_text_strips_single_bom_and_keeps_plain_inputs() {
        // 算式：trim → strip_prefix('\u{feff}') 仅剥一层 → 再 trim；无 BOM 等价 raw.trim()。
        assert_eq!(trim_qoder_exp_text("1798675200"), "1798675200");
        assert_eq!(trim_qoder_exp_text("  2026-01-01T00:00:00Z \n"), "2026-01-01T00:00:00Z");
        assert_eq!(trim_qoder_exp_text(""), "");
        assert_eq!(trim_qoder_exp_text(" \t\r\n"), "");
        // 单个前导 BOM（含被空白包住）剥掉。
        assert_eq!(trim_qoder_exp_text("\u{feff}1798675200"), "1798675200");
        assert_eq!(trim_qoder_exp_text(" \u{feff} 1798675200 \n"), "1798675200");
        // 仅 BOM / BOM+空白 → 空串。
        assert_eq!(trim_qoder_exp_text("\u{feff}"), "");
        assert_eq!(trim_qoder_exp_text("  \u{feff}\t"), "");
        // 只剥一层：双 BOM 剩一个 BOM（不吞第二层）。
        assert_eq!(trim_qoder_exp_text("\u{feff}\u{feff}1798675200"), "\u{feff}1798675200");
        assert_eq!(trim_qoder_exp_text("\u{feff}\u{feff}"), "\u{feff}");
        // 中间 BOM 不算前导，原样保留。
        assert_eq!(trim_qoder_exp_text("17\u{feff}9"), "17\u{feff}9");
    }

    #[test]
    fn v576_f64_to_u64_sat_and_qoder_exp_tolerate_bom() {
        // f64_to_u64_sat：NaN / -Inf / 负数回落 0。
        assert_eq!(f64_to_u64_sat(f64::NAN), 0);
        assert_eq!(f64_to_u64_sat(f64::NEG_INFINITY), 0);
        assert_eq!(f64_to_u64_sat(-1.0), 0);
        assert_eq!(f64_to_u64_sat(-0.0), 0);
        // +Inf 与超上限有限数饱和到 u64::MAX（1e20 > 2^64≈1.8446744e19）。
        assert_eq!(f64_to_u64_sat(f64::INFINITY), u64::MAX);
        assert_eq!(f64_to_u64_sat(f64::MAX), u64::MAX);
        assert_eq!(f64_to_u64_sat(1e20), u64::MAX);
        assert_eq!(f64_to_u64_sat(18446744073709551616.0), u64::MAX);
        // 常规有限非负输入：与旧写法 `f as u64` 逐位一致（小数截断）。
        assert_eq!(f64_to_u64_sat(0.0), 0);
        assert_eq!(f64_to_u64_sat(0.9), 0);
        assert_eq!(f64_to_u64_sat(42.9), 42);
        assert_eq!(f64_to_u64_sat(1_700_000_000.0), 1_700_000_000);
        // 2^63 = 9223372036854775808 略低于 2^64，原样转出。
        assert_eq!(f64_to_u64_sat(9223372036854775808.0), 9223372036854775808);
        // 2^64 - 2048 = 18446744073709549568 是 < 2^64 的最大可表示 f64。
        assert_eq!(f64_to_u64_sat(18446744073709549568.0), 18446744073709549568);

        // 接线：带一个前导 BOM 的字符串 expires_at 剥掉后与纯文本同结果；RFC3339 同样可解析。
        assert_eq!(
            qoder_exp_from(&json!({"expires_at": "\u{feff}1798675200"})),
            Some(1_798_675_200)
        );
        assert_eq!(
            qoder_exp_from(&json!({"expires_at": " \u{feff} 2026-01-01T00:00:00Z \n"})),
            Some(1_767_225_600)
        );
        // 双 BOM 只剥一层 → 第二层留在串首 → 既非 RFC3339 也非整数 → None。
        assert_eq!(qoder_exp_from(&json!({"expires_at": "\u{feff}\u{feff}1798675200"})), None);
        // 仅 BOM 视作空 → None；常规输入不变。
        assert_eq!(qoder_exp_from(&json!({"expires_at": "\u{feff}"})), None);
        assert_eq!(qoder_exp_from(&json!({"expires_at": "1798675200"})), Some(1_798_675_200));
    }

    #[test]
    fn v586_duration_secs_matches_inline_and_clamps_edges() {
        use super::v586_duration_secs;
        // 手算：raw=0 → 秒分支，0。
        assert_eq!(v586_duration_secs(0), 0);
        // 手算：raw=10_000_000 不触发毫秒分支（严格大于才除 1000），原样 10_000_000。
        assert_eq!(v586_duration_secs(10_000_000), 10_000_000);
        // 手算：raw=10_000_001 触发毫秒分支 → 10_000_001 / 1000 = 10_000。
        assert_eq!(v586_duration_secs(10_000_001), 10_000);
        // 手算：raw=10_999 → 秒分支不除，原样 10_999；raw=10_999_999 / 1000 = 10_999。
        assert_eq!(v586_duration_secs(10_999), 10_999);
        assert_eq!(v586_duration_secs(10_999_999), 10_999);
        // 手算：3_153_600_000 > 10_000_000 走毫秒分支 → 3_153_600 秒。
        assert_eq!(v586_duration_secs(3_153_600_000), 3_153_600);
        // 毫秒分支：3_153_600_001_000 ms → 3_153_600_001 s，被上限 100 年钳回。
        // 上限 100 * 365 * 24 * 3600 = 3_153_600_000 秒。
        // 毫秒分支：3_153_600_000_000 ms → 3_153_600_000 s 恰好上限。
        assert_eq!(v586_duration_secs(3_153_600_000_000), 3_153_600_000);
        // 毫秒分支越界 1 ms → 3_153_600_000 s（整除截断），1000 ms 越界 → 钳回上限。
        assert_eq!(v586_duration_secs(3_153_600_000_999), 3_153_600_000);
        assert_eq!(v586_duration_secs(3_153_600_001_000), 3_153_600_000);
        // 极值：u64::MAX 先除 1000（18446744073709551）再被上限钳住。
        assert_eq!(v586_duration_secs(u64::MAX), 3_153_600_000);
    }

    // ---------- v0.2.648：RSA 密文左补零偏移抽成纯函数 v648_rsa_left_pad_offset ----------
    #[test]
    fn v648_rsa_left_pad_offset_matches_inline_and_edges() {
        use super::v648_rsa_left_pad_offset;
        // 典型 2048 位模数：key_len = 256 字节。
        assert_eq!(v648_rsa_left_pad_offset(256, 0), 256);
        assert_eq!(v648_rsa_left_pad_offset(256, 1), 255);
        assert_eq!(v648_rsa_left_pad_offset(256, 128), 128);
        assert_eq!(v648_rsa_left_pad_offset(256, 255), 1);
        // raw_len 恰等 key_len：无需补零，偏移 0。
        assert_eq!(v648_rsa_left_pad_offset(256, 256), 0);
        // raw_len > key_len：饱和为 0，不回绕、不 panic。
        assert_eq!(v648_rsa_left_pad_offset(256, 257), 0);
        assert_eq!(v648_rsa_left_pad_offset(0, 1), 0);
        assert_eq!(v648_rsa_left_pad_offset(1, usize::MAX), 0);
        // 零长度：两侧同为 0 → 0。
        assert_eq!(v648_rsa_left_pad_offset(0, 0), 0);
        // usize::MAX 边界：key_len = MAX、raw_len 小值 → MAX - raw_len。
        assert_eq!(v648_rsa_left_pad_offset(usize::MAX, 0), usize::MAX);
        assert_eq!(v648_rsa_left_pad_offset(usize::MAX, 1), usize::MAX - 1);
        assert_eq!(v648_rsa_left_pad_offset(usize::MAX, usize::MAX), 0);
        // 逐对对照旧内联式：9 × 9 = 81 组。
        let keys = [0usize, 1, 16, 256, 257, 512, 1024, usize::MAX - 1, usize::MAX];
        let raws = [0usize, 1, 16, 255, 256, 257, 512, usize::MAX - 1, usize::MAX];
        let mut cases = 0usize;
        let mut zeroed = 0usize;
        for &k in &keys {
            for &r in &raws {
                let old = k.saturating_sub(r);
                let got = v648_rsa_left_pad_offset(k, r);
                assert_eq!(got, old, "k={k} r={r}");
                if got == 0 {
                    zeroed += 1;
                }
                cases += 1;
            }
        }
        assert_eq!(cases, 9 * 9);
        // 归零组数经 Python 逐组实算核对：81 组中 41 组饱和归零、40 组为正。
        assert_eq!(zeroed, 41);
        assert_eq!(cases - zeroed, 40);
    }

    // ---------- v0.2.658：v658_qoder_max_tokens_cap（v.min(QODER_MAX_OUTPUT_TOKENS)） ----------
    #[test]
    fn v658_qoder_max_tokens_cap_matches_inline_min() {
        let vals = [
            i64::MIN,
            -1,
            0,
            1,
            1024,
            32_767,
            32_768,
            32_769,
            65_536,
            131_072,
            i64::MAX - 1,
            i64::MAX,
        ];
        let mut capped = 0usize;
        let mut same = 0usize;
        for v in vals {
            let old = v.min(QODER_MAX_OUTPUT_TOKENS);
            assert_eq!(v658_qoder_max_tokens_cap(v), old, "v={v}");
            if old != v {
                capped += 1;
            } else {
                same += 1;
            }
        }
        // Python 逐值实算：12 个样本中 32769/65536/131072/i64::MAX-1/i64::MAX 共 5 个被封顶到 32768，
        // 其余 7 个（含负值与 i64::MIN）原样返回。
        assert_eq!(vals.len(), 12);
        assert_eq!(capped, 5);
        assert_eq!(same, 7);
        assert_eq!(QODER_MAX_OUTPUT_TOKENS, 32_768);
        // 与旧内联链 `.filter(|v| *v > 0).map(|v| v.min(QODER_MAX_OUTPUT_TOKENS)).unwrap_or(...)` 逐值一致。
        let samples: [Option<i64>; 7] = [
            None,
            Some(0),
            Some(-5),
            Some(1),
            Some(32_768),
            Some(32_769),
            Some(i64::MAX),
        ];
        let mut positive = 0usize;
        let mut resolved = 0usize;
        for s in samples {
            let old = s
                .filter(|v| *v > 0)
                .map(|v| v.min(QODER_MAX_OUTPUT_TOKENS))
                .unwrap_or(QODER_MAX_OUTPUT_TOKENS);
            let new = s
                .filter(|v| *v > 0)
                .map(v658_qoder_max_tokens_cap)
                .unwrap_or(QODER_MAX_OUTPUT_TOKENS);
            assert_eq!(new, old);
            if s.is_some_and(|v| v > 0) {
                positive += 1;
            }
            if s == Some(32_768) {
                resolved += 1;
            }
        }
        assert_eq!(positive, 4);
        assert_eq!(resolved, 1);
        assert_eq!(v658_qoder_max_tokens_cap(32_769), 32_768);
        assert_eq!(v658_qoder_max_tokens_cap(i64::MAX), 32_768);
        assert_eq!(v658_qoder_max_tokens_cap(i64::MIN), i64::MIN);
        // json 数值放进对象里取字段。
        let obj = json!({
            "small": v658_qoder_max_tokens_cap(1024),
            "exact": v658_qoder_max_tokens_cap(32_768),
            "big": v658_qoder_max_tokens_cap(i64::MAX),
        });
        assert_eq!(obj["small"].as_i64(), Some(1024));
        assert_eq!(obj["exact"].as_i64(), Some(32_768));
        assert_eq!(obj["big"].as_i64(), Some(32_768));
    }

    // ---- v0.2.666：豆包 Cookie 归一/明文导入助手 + OAuth 统一浏览器请求头 ----
    #[test]
    fn v666_doubao_cookie_norm_handles_prefix_newlines_bare_token_and_errors() {
        // Cookie: 前缀 + 多行/分号 → 去前缀、逐段 trim 后用 "; " 重连。
        assert_eq!(
            doubao_cookie_norm("Cookie: sessionid=abc; sid_guard=xyz\n; foo=bar").unwrap(),
            "sessionid=abc; sid_guard=xyz; foo=bar"
        );
        // 小写 cookie: 前缀、CRLF、制表符/多空格。
        assert_eq!(
            doubao_cookie_norm("  cookie:\r\n sessionid=abc \r\n sid_guard=x y \r\n").unwrap(),
            "sessionid=abc; sid_guard=x y"
        );
        // 裸 token（无 '=' 且无空白）→ 补 sessionid=。
        assert_eq!(doubao_cookie_norm("  abc123  ").unwrap(), "sessionid=abc123");
        // 常规 "k=v; k2=v2" 去首尾空白、段内空白保留在值里。
        assert_eq!(
            doubao_cookie_norm(" sessionid=abc ; sid_guard=xyz ").unwrap(),
            "sessionid=abc; sid_guard=xyz"
        );
        // 空值/脏片段/空 Cookie 名/sessionid 空值 → 明确错误，不发送 sessionid= 空值。
        for bad in [
            "",
            "   ",
            "cookie:   ",
            "=abc",
            "sessionid=",
            "sessionid=abc\nno-equals-here",
            "abc def",
            "; ;",
        ] {
            assert!(doubao_cookie_norm(bad).is_err(), "bad={bad:?}");
        }
        let empty_sid = doubao_cookie_norm("sessionid= ; sid_guard=x").unwrap_err();
        assert!(empty_sid.contains("sessionid") && empty_sid.contains("为空"), "{empty_sid}");
    }

    #[test]
    fn v666_doubao_import_cookie_string_builds_local_imported_token() {
        let t = doubao_import_cookie_string("Cookie: sessionid=abc; sid_guard=xyz", Some(" 我的豆包 "))
            .unwrap();
        assert_eq!(t.label, "我的豆包");
        assert_eq!(t.access_token, "sessionid=abc; sid_guard=xyz");
        assert_eq!(t.domain.as_deref(), Some("www.doubao.com"));
        assert!(t.refresh_token.is_none());
        assert!(t.expires_at.is_none());
        assert!(t.user_id.is_none());
        assert!(t.account_id.is_none());
        // label 缺省/全空白 → 默认 "Doubao Cookie"；裸 token 自动补 sessionid=。
        let t2 = doubao_import_cookie_string("  tok-only  ", None).unwrap();
        assert_eq!(t2.label, "Doubao Cookie");
        assert_eq!(t2.access_token, "sessionid=tok-only");
        let t3 = doubao_import_cookie_string("sessionid=v", Some("   ")).unwrap();
        assert_eq!(t3.label, "Doubao Cookie");
        assert_eq!(t3.access_token, "sessionid=v");
        assert!(doubao_import_cookie_string("   ", None).is_err());
        assert!(doubao_import_cookie_string("sessionid=", None).is_err());
    }

    #[test]
    fn v666_oauth_browser_headers_unified_and_safe() {
        let hs = v666_oauth_browser_headers("https://qoder.cn", "https://qoder.cn/");
        // 手算：8 个键（UA / Accept / Accept-Language / Origin / Referer / 3 个 Client-Hint）。
        assert_eq!(hs.len(), 8);
        let kv = |k: &str| hs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        assert_eq!(kv("user-agent"), Some(V666_OAUTH_BROWSER_UA));
        assert!(kv("user-agent").unwrap().contains("Chrome/147"));
        assert_eq!(kv("origin"), Some("https://qoder.cn"));
        assert_eq!(kv("referer"), Some("https://qoder.cn/"));
        assert_eq!(kv("sec-ch-ua-mobile"), Some("?0"));
        assert_eq!(kv("sec-ch-ua-platform"), Some("\"Windows\""));
        assert!(kv("sec-ch-ua").unwrap().contains("Chromium"));
        assert!(kv("accept").unwrap().contains("application/json"));
        assert!(kv("accept-language").unwrap().contains("zh-CN"));
        // 浏览器头不得夹带凭据类头。
        assert!(!hs
            .iter()
            .any(|(k, _)| *k == "authorization" || k.contains("cookie") || k.contains("refresh")));
    }

    #[test]
    fn v667_doubao_cookie_norm_requires_nonempty_sessionid() {
        // 只有附属字段、缺少 sessionid → 拒绝导入，避免写入不可用账号。
        for bad in [
            "foo=bar",
            "Cookie: sid_guard=xyz; foo=bar",
            "sid_guard=xyz\nother=1",
        ] {
            let err = doubao_cookie_norm(bad).unwrap_err();
            assert!(err.contains("sessionid"), "bad={bad:?} err={err}");
        }
        // 大小写不敏感识别 sessionid，位于任意段均可；原键名与顺序保持不变。
        assert_eq!(
            doubao_cookie_norm("Cookie: sid_guard=x; SessionID=abc").unwrap(),
            "sid_guard=x; SessionID=abc"
        );
        // 合法含 sessionid 的 Cookie 不受影响。
        assert_eq!(
            doubao_cookie_norm("sessionid=abc; sid_guard=xyz").unwrap(),
            "sessionid=abc; sid_guard=xyz"
        );
        // import 助手与 quota/checkin 共用同一归一校验：缺 sessionid 直接报错。
        assert!(doubao_import_cookie_string("sid_guard=xyz", None).is_err());
    }

    #[test]
    fn v668_qoder_refresh_error_classifies_fatal_and_retryable() {
        // 网络/解析错误（status=0）、5xx、429 一律 retryable，即使正文回显 invalid_grant。
        for (st, body) in [
            (0u16, "connection reset invalid_grant"),
            (502, "{\"error\":\"invalid_grant\"}"),
            (500, "refresh_token invalid"),
            (429, "invalid_token too many requests"),
        ] {
            let e = v668_qoder_refresh_error(st, "刷新", body);
            assert!(e.contains("[retryable]"), "st={st} e={e}");
            assert!(!e.contains("[fatal]"), "st={st} e={e}");
        }
        // 401/403 与 4xx 的 refresh token 失效关键词 -> fatal。
        for (st, body) in [
            (401u16, ""),
            (403, "forbidden"),
            (400, "{\"error\":\"invalid_grant\"}"),
            (400, "invalid refresh token"),
            (422, "refresh_token 已失效"),
            (200, "{\"code\":\"access_denied\"}"),
        ] {
            let e = v668_qoder_refresh_error(st, "刷新", body);
            assert!(e.contains("[fatal]"), "st={st} e={e}");
        }
        // 其他普通 4xx 不误标 fatal。
        let e = v668_qoder_refresh_error(400, "PAT 换票", "{\"error\":\"invalid_request\"}");
        assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "{e}");
        assert!(e.contains("PAT 换票") && e.contains("status=400"), "{e}");
        // 超长正文裁剪到 240 字符以内。
        let long = "x".repeat(1000);
        let e = v668_qoder_refresh_error(400, "刷新", &long);
        assert!(e.chars().count() < 300, "len={}", e.chars().count());
    }

    #[test]
    fn v669_qoder_token_from_response_checks_status_and_non_empty() {
        // 正常 2xx：兼容 token / access_token / device_token，并 trim 首尾空白。
        assert_eq!(
            v669_qoder_token_from_response(200, "刷新", &json!({"device_token": " dt "})).unwrap(),
            "dt"
        );
        assert_eq!(
            v669_qoder_token_from_response(200, "PAT 换票", &json!({"access_token": "at"})).unwrap(),
            "at"
        );
        assert_eq!(
            v669_qoder_token_from_response(201, "刷新", &json!({"token": "t"})).unwrap(),
            "t"
        );
        // 200 但 token 为空/空白/缺失 -> 结构化错误，不再当成功写空 access_token。
        for v in [
            json!({"token": ""}),
            json!({"device_token": "   "}),
            json!({"access_token": null}),
            json!({}),
        ] {
            let e = v669_qoder_token_from_response(200, "刷新", &v).unwrap_err();
            assert!(e.contains("[retryable]") && e.contains("刷新"), "v={v} e={e}");
        }
        // 401/403 即使响应里带 token 键也必须返回 fatal 错误。
        for st in [401u16, 403] {
            let e = v669_qoder_token_from_response(st, "刷新", &json!({"token": "stale"})).unwrap_err();
            assert!(e.contains("[fatal]"), "st={st} e={e}");
        }
        // 400 + invalid_grant 即使带 access_token 键也判 fatal，不回退为成功。
        let e = v669_qoder_token_from_response(
            400,
            "PAT 换票",
            &json!({"error": "invalid_grant", "access_token": "stale"}),
        )
        .unwrap_err();
        assert!(e.contains("[fatal]") && e.contains("PAT 换票"), "{e}");
        // 普通 4xx 仍 retryable。
        let e = v669_qoder_token_from_response(400, "刷新", &json!({"error": "invalid_request"})).unwrap_err();
        assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "{e}");
    }

    #[test]
    fn v670_qoder_refresh_error_recognizes_expired_token_variants() {
        // v0.2.670：与 Trae / 订阅致命词表对齐，4xx 下的 expired_token 等变体判 fatal。
        for body in [
            "{\"error\":\"expired_token\"}",
            "token_expired",
            "refresh_token_expired",
            "invalid token",
            "token invalid",
        ] {
            let e = v668_qoder_refresh_error(400, "刷新", body);
            assert!(e.contains("[fatal]"), "body={body} e={e}");
        }
        // 瞬态状态仍优先归 retryable，即使正文回显 expired_token。
        for st in [0u16, 429, 500, 502, 503] {
            let e = v668_qoder_refresh_error(st, "刷新", "expired_token invalid_grant");
            assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "st={st} e={e}");
        }
    }

    #[test]
    fn v671_qoder_exp_valid_rejects_expired_times_and_keywords_aligned() {
        let now = 1_700_000_000u64;
        // 严格晚于 now 的绝对过期时间保留。
        assert_eq!(
            qoder_exp_valid(&json!({"expires_at": "2027-01-01T00:00:00Z"}), now),
            Some(1_798_761_600)
        );
        assert_eq!(
            qoder_exp_valid(&json!({"expires_at": 1_798_675_200u64}), now),
            Some(1_798_675_200)
        );
        // 缺失 / 0 / 过去时间 / 等于 now 均视为无效，交调用方回落 3600s。
        for v in [
            json!({}),
            json!({"expires_at": "1970-01-01T00:00:01Z"}),
            json!({"expires_at": "10000000001"}),
            json!({"expires_at": 1u64}),
            json!({"expires_at": 1_700_000_000u64}),
        ] {
            assert_eq!(qoder_exp_valid(&v, now), None, "v={v}");
        }
        // 新增致命关键词（unauthorized / 已被撤销）：4xx 判 fatal，瞬态状态仍 retryable。
        for body in ["unauthorized", "token 已被撤销", "已被撤销"] {
            let e = v668_qoder_refresh_error(400, "刷新", body);
            assert!(e.contains("[fatal]"), "body={body} e={e}");
        }
        for st in [0u16, 429, 500, 502] {
            let e = v668_qoder_refresh_error(st, "刷新", "unauthorized 已被撤销");
            assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "st={st} e={e}");
        }
    }

    #[test]
    fn v672_qoder_exp_valid_uses_injected_now_and_codearts_keywords_aligned() {
        let now = 1_700_000_000u64;
        // expires_in 相对秒数以传入 now 为基准校验（旧实现内部取真实时钟）。
        assert_eq!(qoder_exp_valid(&json!({"expires_in": 1800}), now), Some(now + 1800));
        assert_eq!(qoder_exp_valid(&json!({"expires_in": " 60 "}), now), Some(now + 60));
        // 0 / 负数 / 非数字视为无效，交调用方（Qoder/CodeArts）回落 3600s，不再写入 now 立即临期。
        for v in [
            json!({"expires_in": 0}),
            json!({"expires_in": "0"}),
            json!({"expires_in": -1}),
            json!({"expires_in": "abc"}),
            json!({"expires_in": null}),
        ] {
            assert_eq!(qoder_exp_valid(&v, now), None, "v={v}");
        }
        // 设备凭据 / 缺 refresh_token 致命词与 subscriptions 对齐；瞬态仍 retryable。
        for body in ["设备凭据缺失", "DeviceCredential empty", "缺少 refresh_token", "未携带 refresh_token"] {
            let e = v668_qoder_refresh_error(400, "刷新", body);
            assert!(e.contains("[fatal]"), "body={body} e={e}");
        }
        for st in [0u16, 429, 502] {
            let e = v668_qoder_refresh_error(st, "刷新", "设备凭据");
            assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "st={st} e={e}");
        }
    }

    #[test]
    fn v673_qoder_rotated_rt_ignores_blank_and_trims_valid() {
        // 正常轮换：trim 后返回新 refresh_token。
        assert_eq!(
            v673_qoder_rotated_rt(&json!({"refresh_token": "  rt_new  "})).as_deref(),
            Some("rt_new")
        );
        assert_eq!(
            v673_qoder_rotated_rt(&json!({"token": "t", "refresh_token": "rt2"})).as_deref(),
            Some("rt2")
        );
        // 空白 / 空串 / null / 数字 / 缺失 -> None（上层保留旧 refresh_token，不覆盖成空串）。
        for v in [
            json!({"refresh_token": ""}),
            json!({"refresh_token": "   \t "}),
            json!({"refresh_token": null}),
            json!({"refresh_token": 123}),
            json!({"token": "t"}),
        ] {
            assert_eq!(v673_qoder_rotated_rt(&v), None, "v={v}");
        }
    }

    #[test]
    fn v674_qoder_token_from_response_rejects_2xx_business_error() {
        // 2xx + token + 成功业务码 / 空 error 字段 -> 成功。
        assert_eq!(
            v669_qoder_token_from_response(
                200,
                "刷新",
                &json!({"code": 0, "error": "", "device_token": " dt "})
            )
            .unwrap(),
            "dt"
        );
        assert_eq!(
            v669_qoder_token_from_response(
                200,
                "PAT 换票",
                &json!({"code": "200", "error": null, "token": "t"})
            )
            .unwrap(),
            "t"
        );
        // 2xx + 残留 token + 致命 error / 业务文案 -> [fatal]。
        for v in [
            json!({"error": "access_denied", "token": "stale"}),
            json!({"code": 40001, "message": "invalid_grant", "token": "stale"}),
            json!({"errcode": "401", "error": "unauthorized", "device_token": "stale"}),
        ] {
            let e = v669_qoder_token_from_response(200, "刷新", &v).unwrap_err();
            assert!(e.contains("[fatal]"), "v={v} e={e}");
            assert!(e.contains("刷新"), "v={v} e={e}");
        }
        // 2xx + 残留 token + 普通业务错误码 -> [retryable]，不当成功也不误标重登。
        for v in [
            json!({"code": 500, "message": "temporary busy", "token": "stale"}),
            json!({"error": "server_error", "access_token": "stale"}),
        ] {
            let e = v669_qoder_token_from_response(200, "刷新", &v).unwrap_err();
            assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "v={v} e={e}");
        }
    }

    // ---- v0.2.678：豆包 Cookie 兼容解析 / 损坏拒绝 / 错误脱敏裁剪 / 请求头与过期判定 ----
    #[test]
    fn v678_doubao_cookie_norm_accepts_set_cookie_quotes_and_sessionid_ss() {
        // Set-Cookie 头：自动剔除 Path/Domain/HttpOnly/Secure 等属性，只保留 Cookie 键值。
        assert_eq!(
            doubao_cookie_norm(
                "Set-Cookie: sessionid=abc; Path=/; Domain=.doubao.com; HttpOnly; Secure; SameSite=Lax"
            )
            .unwrap(),
            "sessionid=abc"
        );
        // 整段引号 / 值引号 / 多余空白均可归一。
        assert_eq!(
            doubao_cookie_norm("  \"sessionid=abc; sid_guard=xyz\"  ").unwrap(),
            "sessionid=abc; sid_guard=xyz"
        );
        assert_eq!(
            doubao_cookie_norm("Cookie: sessionid=\"abc\"; sid_guard='x y'").unwrap(),
            "sessionid=abc; sid_guard=x y"
        );
        // 只保留 sessionid_ss 的浏览器 Cookie 也可导入（保留原键名）。
        assert_eq!(
            doubao_cookie_norm("sessionid_ss=secure123; sid_guard=xyz").unwrap(),
            "sessionid_ss=secure123; sid_guard=xyz"
        );
        assert_eq!(
            doubao_cookie_norm("SessionID_SS=secure123").unwrap(),
            "SessionID_SS=secure123"
        );
        // 裸 sessionid_ss 也可作为 token 导入。
        let t = doubao_import_cookie_string("sessionid_ss=secure123", Some("豆包")).unwrap();
        assert_eq!(t.access_token, "sessionid_ss=secure123");
        assert_eq!(t.domain.as_deref(), Some("www.doubao.com"));
        // 损坏/控制字符/空白 sessionid 必须拒绝，且错误信息不回显敏感值。
        for bad in [
            "sessionid=abc def; sid_guard=xyz",
            "sessionid=abc\u{0007}def",
            "Cookie: sessionid=abc\nsecret-token-without-equals",
            "Cookie: sessionid=abc; =value",
            "Cookie: sessionid=; sid_guard=sec",
            "foo=SECRETVALUE",
        ] {
            let err = doubao_cookie_norm(bad).unwrap_err();
            assert!(!err.contains("SECRETVALUE"), "bad={bad:?} err={err}");
            assert!(!err.contains("abc def"), "bad={bad:?} err={err}");
            assert!(!err.contains("secret-token-without-equals"), "bad={bad:?} err={err}");
        }
    }

    #[test]
    fn v678_doubao_body_summary_redacts_tokens_and_crops() {
        let v = json!({
            "code": 1001,
            "msg": "登录失效 sessionid=supersecret123; sid_guard=guardsecret456 Cookie: sessionid=cookiesecret789",
            "data": {"detail": "ignored"}
        });
        let s = doubao_body_summary(&v);
        assert!(!s.contains("supersecret123"), "{s}");
        assert!(!s.contains("guardsecret456"), "{s}");
        assert!(!s.contains("cookiesecret789"), "{s}");
        assert!(s.contains("登录失效"), "{s}");
        assert!(s.contains("sessionid=***"), "{s}");
        assert!(s.chars().count() <= 160, "len={}", s.chars().count());

        // 嵌套 data.msg 提取 + 纯文本 HTML 折叠空白裁剪。
        let nested = json!({"data": {"msg": "风控拦截 captcha", "sessionid": "hidden"}});
        assert!(doubao_body_summary(&nested).contains("风控拦截"));
        let html = format!("<html>\n  <body>{}</body></html>", "x".repeat(500));
        let raw = json!({"raw": html});
        let s2 = doubao_body_summary(&raw);
        assert!(s2.chars().count() <= 160, "len={}", s2.chars().count());
        assert!(!s2.contains('\n'), "{s2}");

        // 直接调用脱敏函数：Cookie 整行与各类键值均不可见原值。
        let red = doubao_redact_sensitive(
            "Cookie: sessionid=line-secret; sid_guard=line-guard\nbody sessionid=kv-secret; passport_csrf_token=csrf-secret",
        );
        for secret in ["line-secret", "line-guard", "kv-secret", "csrf-secret"] {
            assert!(!red.contains(secret), "secret={secret} red={red}");
        }
        assert!(red.contains("***"), "{red}");
    }

    #[test]
    fn v678_doubao_checkin_body_headers_and_cookie_expiry() {
        // v0.2.679：旧 landing/checkin 请求体已替换为详情/领取两步请求体。
        let detail = doubao_detail_body();
        assert_eq!(detail["campaign_group_code"], "pc_incentive_task_mvp_v3");
        let claim = doubao_claim_body();
        assert_eq!(claim["task_id"], "");
        assert_eq!(claim["campaign_group_code"], "pc_incentive_task_mvp_v3");
        assert_eq!(claim["campaign_item_code"], "daily_signin");
        assert!(claim.get("campaign_code").is_none());
        assert!(DOUBAO_CAMPAIGN_QUERY.contains("doubao_device_platform=web"));
        assert!(DOUBAO_CAMPAIGN_QUERY.contains("aid=497858"));
        assert!(DOUBAO_CAMPAIGN_QUERY.contains("device_platform=web"));
        assert!(DOUBAO_CHECKIN_DETAIL_PATH.ends_with("/v3/detail/"));
        assert!(DOUBAO_CHECKIN_CLAIM_PATH.ends_with("/item/reward/claim/"));
        let chs = doubao_campaign_headers("sessionid=abc");
        let cua = chs
            .iter()
            .find(|(k, _)| *k == "User-Agent")
            .map(|(_, v)| v.as_str())
            .unwrap();
        assert!(cua.contains("SamanthaDoubaoWork/2.42.17"));
        assert!(chs
            .iter()
            .any(|(k, v)| *k == "Referer" && v == "https://www.doubao.com/chat/"));

        let hs = doubao_request_headers(
            "sessionid=abc; passport_csrf_token=csrf123",
            "https://www.doubao.com",
            "https://www.doubao.com/pc/agent-explore",
        );
        let kv = |k: &str| hs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        assert_eq!(kv("Cookie"), Some("sessionid=abc; passport_csrf_token=csrf123"));
        assert!(kv("User-Agent").unwrap().contains("SamanthaDoubao"));
        assert_eq!(kv("Accept"), Some("application/json, text/plain, */*"));
        assert_eq!(kv("Origin"), Some("https://www.doubao.com"));
        assert_eq!(kv("x-csrf-token"), Some("csrf123"));
        assert_eq!(kv("x-tt-passport-csrf-token"), Some("csrf123"));
        // 没有 csrf cookie 时不发送伪造 CSRF 头。
        let hs2 = doubao_request_headers("sessionid=abc", "o", "r");
        assert!(!hs2.iter().any(|(k, _)| k.contains("csrf")));

        // Chromium expires_utc：0=会话 Cookie 未过期；1601 纪元换算后过去/未来判定。
        let now = 1_800_000_000i64;
        assert!(!doubao_chromium_expired(0, now));
        let expired = (now + 11_644_473_600 - 10) * 1_000_000;
        let future = (now + 11_644_473_600 + 3600) * 1_000_000;
        assert!(doubao_chromium_expired(expired, now));
        assert!(!doubao_chromium_expired(future, now));
        assert!(doubao_chromium_expired(1, now));

        // 损坏/加密但无密钥的值不得被当成明文 Cookie。
        assert!(doubao_decrypt_cookie_value(&[0xff, 0xfe, 0x00], None).is_none());
        assert!(doubao_decrypt_cookie_value(b"v10short", None).is_none());
        assert_eq!(
            doubao_decrypt_cookie_value(b"plain-session", None).as_deref(),
            Some("plain-session")
        );
    }

    // ---------- v0.2.679：活动详情/领取响应解析（detail → claim → detail 复查） ----------
    #[test]
    fn v679_doubao_detail_checked_today_and_outer_code() {
        // 外层 code：缺省、0、200、字符串 "0"/"200"/空串均成功；其它失败。
        assert!(doubao_outer_code_ok(&json!({})));
        assert!(doubao_outer_code_ok(&json!({"code": 0})));
        assert!(doubao_outer_code_ok(&json!({"code": 200})));
        assert!(doubao_outer_code_ok(&json!({"code": "0"})));
        assert!(doubao_outer_code_ok(&json!({"code": " 200 "})));
        assert!(doubao_outer_code_ok(&json!({"code": ""})));
        assert!(!doubao_outer_code_ok(&json!({"code": 710012001})));
        assert!(!doubao_outer_code_ok(&json!({"code": "710010202"})));
        assert!(!doubao_outer_code_ok(&json!({"code": -1})));
        assert!(doubao_outer_code_ok(&json!({"code": 0.0})));
        assert!(!doubao_outer_code_ok(&json!({"code": 1.5})));

        // daily_signin 未签：checked_in_today=false。
        let not_yet = json!({"data": {"tasks": [
            {"campaign_code": "other_task", "daily_checkin": {"checked_in_today": true}},
            {"campaign_code": "daily_signin", "task_status": 1,
             "daily_checkin": {"checked_in_today": false}}
        ]}});
        assert_eq!(doubao_detail_checked_today(&not_yet), Some(false));

        // 已签：checked_in_today=true 优先于 task_status。
        let done = json!({"data": {"tasks": [
            {"task_kind": "daily_signin", "task_status": 1,
             "daily_checkin": {"checked_in_today": true}}
        ]}});
        assert_eq!(doubao_detail_checked_today(&done), Some(true));

        // 无 daily_checkin 字段时回落 task_status：3=已领取，其余未签。
        let st3 = json!({"data": {"tasks": [
            {"campaign_item_code": "daily_signin", "task_status": 3}
        ]}});
        assert_eq!(doubao_detail_checked_today(&st3), Some(true));
        let st1 = json!({"data": {"tasks": [
            {"item_code": "daily_signin", "task_status": 1}
        ]}});
        assert_eq!(doubao_detail_checked_today(&st1), Some(false));
        let st_none = json!({"data": {"tasks": [
            {"campaign_code": "daily_signin"}
        ]}});
        assert_eq!(doubao_detail_checked_today(&st_none), Some(false));

        // 缺 tasks / 非数组 / 没有 daily_signin 任务 → None（不误判已签）。
        assert_eq!(doubao_detail_checked_today(&json!({})), None);
        assert_eq!(doubao_detail_checked_today(&json!({"data": {}})), None);
        assert_eq!(
            doubao_detail_checked_today(&json!({"data": {"tasks": {}}})),
            None
        );
        assert_eq!(
            doubao_detail_checked_today(&json!({"data": {"tasks": [
                {"campaign_code": "other", "task_status": 3}
            ]}})),
            None
        );
    }

    #[test]
    fn v679_doubao_claim_biz_code_ok_and_msg() {
        // 无 biz_error / biz_error.code 缺省 → 可继续复查（ok）。
        assert_eq!(doubao_claim_biz_code(&json!({})), None);
        assert_eq!(doubao_claim_biz_code(&json!({"data": {}})), None);
        assert_eq!(doubao_claim_biz_code(&json!({"data": {"biz_error": {}}})), None);
        assert!(doubao_claim_biz_ok(&json!({})));
        assert!(doubao_claim_biz_ok(&json!({"data": {"biz_error": {}}})));

        // 前端成功码表 0/4/6（数字与字符串都要识别）。
        for c in [0, 4, 6] {
            let v = json!({"data": {"biz_error": {"code": c, "msg": "ok"}}});
            assert_eq!(doubao_claim_biz_code(&v).as_deref(), Some(c.to_string().as_str()));
            assert!(doubao_claim_biz_ok(&v), "code={c}");
        }
        for c in ["0", "4", " 6 "] {
            let v = json!({"data": {"biz_error": {"code": c}}});
            assert!(doubao_claim_biz_ok(&v), "code={c}");
        }

        // 非成功码：2（暂不符合）/3（确认中）/其它数字或字符串 → 失败。
        for c in [2, 3, 5, 710010202] {
            let v = json!({"data": {"biz_error": {"code": c}}});
            assert!(!doubao_claim_biz_ok(&v), "code={c}");
        }
        for c in ["2", "3", "710010202", "ERR"] {
            let v = json!({"data": {"biz_error": {"code": c}}});
            assert!(!doubao_claim_biz_ok(&v), "code={c}");
        }
        // bizError 驼峰 / 顶层 biz_error 兼容。
        assert_eq!(
            doubao_claim_biz_code(&json!({"data": {"bizError": {"code": 4}}})).as_deref(),
            Some("4")
        );
        assert_eq!(
            doubao_claim_biz_code(&json!({"biz_error": {"code": "2"}})).as_deref(),
            Some("2")
        );

        // 文案：带 msg 附码；缺 msg 给兜底文案；空白 msg 也走兜底。
        let with_msg = json!({"data": {"biz_error": {"code": 2, "msg": " 今日奖励已领完 "}}});
        let m = doubao_claim_biz_msg(&with_msg);
        assert!(m.contains("biz_error=2"), "{m}");
        assert!(m.contains("今日奖励已领完"), "{m}");
        let no_msg = json!({"data": {"biz_error": {"code": 3}}});
        let m2 = doubao_claim_biz_msg(&no_msg);
        assert!(m2.contains("biz_error=3"), "{m2}");
        let blank_msg = json!({"data": {"biz_error": {"code": 5, "msg": "   "}}});
        assert!(doubao_claim_biz_msg(&blank_msg).contains("biz_error=5"));
        let no_code = json!({});
        assert!(doubao_claim_biz_msg(&no_code).contains("biz_error=unknown"));
    }
}
