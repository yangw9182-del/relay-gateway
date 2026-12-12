//! Trae CN / SOLO 登录解密、DeviceProof 签名与 `llm_utils_chat` 协议适配（纯 Rust，无 Tauri/Bun 依赖）。
//!
//! 仅在用户开启 `trae` 订阅反向代理池或触发导入/OAuth 登录时按需调用，关闭时零常驻内存。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD as B64_URL};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256, Sha512};

/// Trae iCube byteCrypto 常量表（与 Trae CN `main.js` 对齐）。
const WOE_T: [u8; 64] = [
    82, 9, 106, 213, 48, 54, 165, 56, 191, 64, 163, 158, 129, 243, 215, 251, 124, 227, 57, 130, 155, 47, 255, 135,
    52, 142, 67, 68, 196, 222, 233, 203, 84, 123, 148, 50, 166, 194, 35, 61, 238, 76, 149, 11, 66, 250, 195, 78, 8,
    46, 161, 102, 40, 217, 36, 178, 118, 91, 162, 73, 109, 139, 209, 37,
];
const VOE_T: [u8; 64] = [
    31, 221, 168, 51, 136, 7, 199, 49, 177, 18, 16, 89, 39, 128, 236, 95, 96, 81, 127, 169, 25, 181, 74, 13, 45, 229,
    122, 159, 147, 201, 156, 239, 160, 224, 59, 77, 174, 42, 245, 176, 200, 235, 187, 60, 131, 83, 153, 97, 23, 43,
    4, 126, 186, 119, 214, 38, 225, 105, 20, 99, 85, 33, 12, 125,
];
const JOE_T: [u8; 64] = [
    191, 192, 216, 250, 122, 246, 220, 97, 31, 254, 98, 27, 8, 72, 71, 176, 135, 99, 96, 18, 127, 101, 203, 104, 211,
    102, 191, 125, 37, 72, 150, 156, 51, 229, 121, 35, 17, 153, 141, 177, 110, 131, 150, 128, 172, 255, 254, 6, 18,
    140, 55, 62, 236, 249, 135, 64, 135, 12, 117, 4, 89, 149, 168, 209,
];
const HOE_T: [u8; 64] = [
    246, 204, 26, 232, 232, 70, 129, 109, 223, 146, 169, 242, 23, 241, 105, 145, 50, 196, 165, 42, 254, 120, 3, 54,
    244, 207, 209, 85, 53, 6, 138, 106, 175, 148, 31, 204, 186, 186, 165, 182, 87, 142, 49, 10, 39, 110, 26, 154,
    86, 56, 173, 125, 18, 64, 198, 225, 99, 99, 83, 82, 191, 134, 76, 170,
];

const TC_HEADER: [u8; 6] = [116, 99, 5, 16, 0, 0];
const RANDOM_LEN: usize = 32;
const HEADER_LEN: usize = 6;
const SHA512_LEN: usize = 64;

pub const TRAE_OAUTH_CLIENT_ID: &str = "ono9krqynydwx5";
pub const TRAE_APP_ID: &str = "6eefa01c-1036-4c7e-9ca5-d891f63bfcd8";
pub const TRAE_OAUTH_LOOPBACK_PORT: u16 = 17388;
pub const TRAE_AGENT_HOST: &str = "https://trae-api-cn.mchost.guru";
pub const TRAE_EP_LLM_CHAT: &str = "/api/agent/v3/llm_utils_chat";
pub const TRAE_IDE_VERSION: &str = "0.1.50";
pub const TRAE_IDE_VERSION_CODE: &str = "20260811";
pub const TRAE_EXCHANGE_COM_URL: &str = "https://api.trae.com.cn/cloudide/api/v3/trae/oauth/ExchangeToken";
pub const TRAE_EXCHANGE_NEW_URL: &str = "https://api.trae.com.cn/trae/api/v3/oauth/ExchangeToken";
const TRAE_PLATFORM_CODE: i64 = 10;

const EXCHANGE_HOST_ALLOWLIST: [&str; 3] = ["api.trae.com.cn", "api.trae.cn", "api.trae.com"];

fn sha512_bytes(buf: &[u8]) -> [u8; SHA512_LEN] {
    let mut h = Sha512::new();
    h.update(buf);
    h.finalize().into()
}

fn derive_keys(random: &[u8], pepper: &[u8; 64]) -> ([u8; 16], [u8; 16]) {
    let o = sha512_bytes(random);
    let mut n = [0u8; 128];
    n[..SHA512_LEN].copy_from_slice(&o);
    n[SHA512_LEN..].copy_from_slice(pepper);
    let c = sha512_bytes(&n);
    let mut key = [0u8; 16];
    let mut iv = [0u8; 16];
    key.copy_from_slice(&c[..16]);
    iv.copy_from_slice(&c[16..32]);
    (key, iv)
}

/// 解密 Trae `tc` 信封（`storage.json` 中 `iCubeAuthInfo://icube-dc:*`）。
pub fn tc_decrypt(b64: &str, private_mode: bool) -> Result<String, String> {
    use cbc::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
    type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;

    let raw = B64
        .decode(b64.trim())
        .map_err(|e| format!("tc 信封 base64 解码失败: {e}"))?;
    if raw.len() < HEADER_LEN + RANDOM_LEN + 16 {
        return Err(format!("tc 信封长度异常: {}", raw.len()));
    }
    if raw[..HEADER_LEN] != TC_HEADER {
        return Err("tc 信封 magic 不匹配（期望 746305100000）".into());
    }
    let random = &raw[HEADER_LEN..HEADER_LEN + RANDOM_LEN];
    let cipher = &raw[HEADER_LEN + RANDOM_LEN..];
    let mut pepper = [0u8; 64];
    for i in 0..64 {
        pepper[i] = if private_mode {
            JOE_T[i] ^ HOE_T[i]
        } else {
            WOE_T[i] ^ VOE_T[i]
        };
    }
    let (key, iv) = derive_keys(random, &pepper);
    let padded = Aes128CbcDec::new((&key).into(), (&iv).into())
        .decrypt_padded_vec_mut::<Pkcs7>(cipher)
        .map_err(|e| format!("AES-128-CBC 解密失败: {e}"))?;
    if padded.len() <= SHA512_LEN {
        return Err("tc 解密后明文过短".into());
    }
    let (tag, body) = padded.split_at(SHA512_LEN);
    if sha512_bytes(body)[..] != tag[..] {
        return Err("tc 信封完整性校验失败（SHA512 不匹配）".into());
    }
    String::from_utf8(body.to_vec()).map_err(|e| format!("tc 明文非 UTF-8: {e}"))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceCredential {
    pub device_id: String,
    pub private_key_pem: String,
    pub machine_id: String,
    pub app_version: String,
    pub source_app: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProofSigFormat {
    P1363,
    Der,
}

pub fn random_hex(len: usize) -> String {
    use p256::elliptic_curve::rand_core::RngCore as _;
    let mut bytes = vec![0u8; len.div_ceil(2)];
    p256::elliptic_curve::rand_core::OsRng.fill_bytes(&mut bytes);
    let mut out = String::with_capacity(len);
    for b in bytes {
        if out.len() >= len {
            break;
        }
        out.push(char::from_digit((b >> 4) as u32, 16).unwrap_or('0'));
        if out.len() >= len {
            break;
        }
        out.push(char::from_digit((b & 0xF) as u32, 16).unwrap_or('0'));
    }
    out
}

pub fn generate_synthetic_device_credential(app_version: &str) -> Result<DeviceCredential, String> {
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::rand_core::{OsRng, RngCore as _};
    use p256::pkcs8::EncodePrivateKey;

    let signing = SigningKey::random(&mut OsRng);
    let pem = signing
        .to_pkcs8_pem(p256::pkcs8::LineEnding::LF)
        .map_err(|e| format!("生成设备私钥 PEM 失败: {e}"))?
        .to_string();

    let mut digits = [0u8; 15];
    OsRng.fill_bytes(&mut digits);
    let mut device_id = String::with_capacity(15);
    device_id.push(char::from_digit(1 + (digits[0] % 9) as u32, 10).unwrap_or('7'));
    for &b in &digits[1..] {
        device_id.push(char::from_digit((b % 10) as u32, 10).unwrap_or('0'));
    }

    let ver = if app_version.trim().is_empty() {
        TRAE_IDE_VERSION
    } else {
        app_version.trim()
    };

    Ok(DeviceCredential {
        device_id,
        private_key_pem: pem,
        machine_id: random_hex(32),
        app_version: ver.to_string(),
        source_app: "synthetic".to_string(),
    })
}

pub fn device_public_key_pem(cred: &DeviceCredential) -> Result<String, String> {
    use p256::ecdsa::SigningKey;
    use p256::pkcs8::{DecodePrivateKey, EncodePublicKey};

    let signing = SigningKey::from_pkcs8_pem(&cred.private_key_pem)
        .map_err(|e| format!("解析设备私钥失败: {e}"))?;
    let verifying = signing.verifying_key();
    verifying
        .to_public_key_pem(p256::pkcs8::LineEnding::LF)
        .map_err(|e| format!("导出设备公钥 PEM 失败: {e}"))
}

pub fn sign_device_proof(
    cred: &DeviceCredential,
    sign_path: &str,
    client_id: &str,
    token_or_code: &str,
    format: ProofSigFormat,
) -> Result<Value, String> {
    use p256::ecdsa::signature::Signer;
    use p256::ecdsa::{Signature, SigningKey};
    use p256::pkcs8::DecodePrivateKey;

    let signing = SigningKey::from_pkcs8_pem(&cred.private_key_pem)
        .map_err(|e| format!("设备私钥解析失败: {e}"))?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let nonce = random_hex(32);
    let msg = format!("POST\n{sign_path}\n{client_id}\n{token_or_code}\n{ts}\n{nonce}");
    let sig: Signature = signing.sign(msg.as_bytes());
    let sig_b64 = match format {
        ProofSigFormat::P1363 => B64.encode(sig.to_bytes()),
        ProofSigFormat::Der => B64.encode(sig.to_der()),
    };
    Ok(json!({
        "Signature": sig_b64,
        "Timestamp": ts,
        "Nonce": nonce,
    }))
}

#[derive(Clone, Debug)]
pub struct LocalTraeSession {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub user_id: Option<String>,
    pub label: String,
    pub device: DeviceCredential,
}

fn candidate_storage_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(cfg) = dirs::config_dir() {
        out.push(cfg.join("Trae CN").join("User").join("globalStorage").join("storage.json"));
        out.push(cfg.join("Trae").join("User").join("globalStorage").join("storage.json"));
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let base = PathBuf::from(appdata);
        for app in ["Trae CN", "Trae"] {
            let p = base.join(app).join("User").join("globalStorage").join("storage.json");
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// 从本机 Trae IDE `storage.json` 扫描已登录的 iCube 会话与设备私钥。
pub fn scan_local_trae_sessions() -> Result<Vec<LocalTraeSession>, String> {
    scan_trae_paths(&candidate_storage_paths())
}

pub fn scan_trae_paths(paths: &[PathBuf]) -> Result<Vec<LocalTraeSession>, String> {
    let mut found = Vec::new();
    let mut device_keys: HashMap<String, DeviceCredential> = HashMap::new();
    let mut auth_blobs: Vec<(String, String, Value)> = Vec::new();

    for path in paths {
        if !path.is_file() {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(path) else {
            continue;
        };
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let machine_id = map
            .get("telemetry.machineId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| random_hex(32));
        let source_app = path
            .ancestors()
            .nth(3)
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Trae")
            .to_string();

        // 第一遍：解出所有 tc 信封
        let mut decrypted: Vec<(String, Value)> = Vec::new();
        for (k, v) in &map {
            if !k.starts_with("iCubeAuthInfo://") {
                continue;
            }
            let text_opt = if let Some(s) = v.as_str() {
                tc_decrypt(s, false)
                    .or_else(|_| tc_decrypt(s, true))
                    .ok()
                    .or_else(|| Some(s.to_string()))
            } else {
                Some(v.to_string())
            };
            let Some(text) = text_opt else {
                continue;
            };
            if let Ok(val) = serde_json::from_str::<Value>(&text) {
                if let Some(dev_id) = k.strip_prefix("iCubeAuthInfo://icube-dc:") {
                    if let Some(pem) = val
                        .get("privateKeyPEM")
                        .or_else(|| val.get("private_key_pem"))
                        .and_then(|v| v.as_str())
                    {
                        device_keys.insert(
                            dev_id.to_string(),
                            DeviceCredential {
                                device_id: dev_id.to_string(),
                                private_key_pem: pem.to_string(),
                                machine_id: machine_id.clone(),
                                app_version: TRAE_IDE_VERSION.to_string(),
                                source_app: source_app.clone(),
                            },
                        );
                    }
                }
                decrypted.push((k.clone(), val));
            }
        }

        // 第二遍：提取带 token 的会话条目
        for (k, val) in decrypted {
            if let Some(tok) = find_string_ci(&val, &["token", "accessToken", "access_token", "jwt"]) {
                if tok.len() > 20 {
                    auth_blobs.push((k, source_app.clone(), val));
                }
            }
        }
    }

    // 本地扫描路径里没有可用设备凭据时才现场造一份。这里不能用 expect：
    // OsRng / PEM 编码在极端环境（受限沙箱、熵源缺失）下会失败，扫描会话本身
    // 是可以"少一条降级结果"的只读操作，不该把整个进程带崩。
    let default_dev = match device_keys.values().next().cloned() {
        Some(d) => d,
        None => generate_synthetic_device_credential(TRAE_IDE_VERSION)?,
    };

    for (k, source_app, val) in auth_blobs {
        let Some(mut tok) = find_string_ci(&val, &["token", "accessToken", "access_token", "jwt"]) else {
            continue;
        };
        if !tok.starts_with("Cloud-IDE-JWT ") && tok.starts_with("eyJ") {
            tok = format!("Cloud-IDE-JWT {tok}");
        }
        let refresh = find_string_ci(&val, &["refreshToken", "refresh_token"]);
        let uid = find_string_ci(&val, &["userId", "user_id", "uid"]);
        let email_or_name = find_string_ci(&val, &["userName", "username", "name", "email", "nickname"]);
        let dev_id = find_string_ci(&val, &["deviceId", "device_id"]);
        let dev = dev_id
            .as_deref()
            .and_then(|id| device_keys.get(id).cloned())
            .unwrap_or_else(|| default_dev.clone());
        let label = email_or_name
            .or_else(|| uid.clone())
            .unwrap_or_else(|| format!("{source_app}:{}", k.rsplit('/').next().unwrap_or("local")));
        if !found.iter().any(|s: &LocalTraeSession| s.access_token == tok) {
            found.push(LocalTraeSession {
                access_token: tok,
                refresh_token: refresh,
                user_id: uid,
                label,
                device: dev,
            });
        }
    }

    if found.is_empty() {
        return Err("本机未检测到已登录的 Trae IDE（storage.json 无有效凭证）".into());
    }
    Ok(found)
}

fn find_string_ci(val: &Value, keys: &[&str]) -> Option<String> {
    match val {
        Value::Object(map) => {
            for want in keys {
                for (k, v) in map {
                    if k.eq_ignore_ascii_case(want) {
                        if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                            return Some(s.to_string());
                        }
                    }
                }
            }
            for v in map.values() {
                if let Some(hit) = find_string_ci(v, keys) {
                    return Some(hit);
                }
            }
            None
        }
        Value::Array(arr) => arr.iter().find_map(|v| find_string_ci(v, keys)),
        _ => None,
    }
}

pub fn build_pkce_challenge(verifier: &str) -> String {
    let mut h = Sha256::new();
    h.update(verifier.as_bytes());
    B64_URL.encode(h.finalize())
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => {
                out.push('%');
                out.push(char::from_digit((b >> 4) as u32, 16).unwrap_or('0').to_ascii_uppercase());
                out.push(char::from_digit((b & 0xF) as u32, 16).unwrap_or('0').to_ascii_uppercase());
            }
        }
    }
    out
}

pub fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(
                std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""),
                16,
            ) {
                out.push(v);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_query_params(raw_url_or_query: &str) -> HashMap<String, String> {
    let q = raw_url_or_query
        .split('?')
        .nth(1)
        .unwrap_or(raw_url_or_query)
        .split('#')
        .next()
        .unwrap_or("");
    let mut map = HashMap::new();
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let mut kv = pair.splitn(2, '=');
        let k = url_decode(kv.next().unwrap_or("").trim());
        let v = url_decode(kv.next().unwrap_or("").trim());
        if !k.is_empty() {
            map.insert(k, v);
        }
    }
    map
}

pub fn build_trae_oauth_url(cred: &DeviceCredential, redirect_port: u16) -> (String, String, String, String) {
    let state = random_hex(32);
    let verifier = random_hex(64);
    let challenge = build_pkce_challenge(&verifier);
    let redirect_uri = format!("http://127.0.0.1:{redirect_port}/authorize");
    let url = format!(
        "https://www.trae.cn/authorization?login_version=1&auth_from=trae&login_channel=native_ide\
        &plugin_version=1.0.32049&auth_type=local&client_id={cid}&redirect=0&login_trace_id={state}\
        &auth_callback_url={redir}&machine_id={mid}&device_id={did}&x_device_id={did}&x_machine_id={mid}\
        &x_device_brand=PC&x_device_type=windows&x_os_version=Windows&x_env=&x_app_version=1.0.29684\
        &x_app_type=stable&code_challenge={challenge}&code_challenge_method=S256&channel_name=common",
        cid = TRAE_OAUTH_CLIENT_ID,
        redir = url_encode(&redirect_uri),
        mid = cred.machine_id,
        did = cred.device_id,
    );
    (url, state, verifier, redirect_uri)
}

fn validate_exchange_host(host: &str) -> Result<String, String> {
    let bare = host
        .split("://")
        .nth(1)
        .unwrap_or(host)
        .trim_end_matches('/')
        .split('/')
        .next()
        .unwrap_or("");
    let host_only = bare
        .rsplit('@')
        .next()
        .unwrap_or(bare)
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if EXCHANGE_HOST_ALLOWLIST.contains(&host_only.as_str()) {
        Ok(format!("https://{host_only}"))
    } else {
        Err(format!("回调 host 不在 Trae 官方白名单内: {host_only}"))
    }
}

/// 解析 Trae OAuth 回调并按需完成 AuthCode -> Token 交换。
pub async fn complete_trae_oauth_callback(
    http: &reqwest::Client,
    callback_url: &str,
    verifier: &str,
    cred: &DeviceCredential,
) -> Result<(String, Option<String>, Option<String>, String), String> {
    let params = parse_query_params(callback_url);
    if let Some(rt) = params
        .get("refreshToken")
        .or_else(|| params.get("refresh_token"))
        .filter(|s| !s.is_empty())
    {
        let at = params
            .get("accessToken")
            .or_else(|| params.get("access_token"))
            .cloned()
            .filter(|s| !s.is_empty());
        let uid = params
            .get("userId")
            .or_else(|| params.get("user_id"))
            .cloned();
        let label = params
            .get("userName")
            .cloned()
            .or_else(|| uid.clone())
            .unwrap_or_else(|| "Trae OAuth".into());
        let token = match at {
            Some(t) if t.starts_with("Cloud-IDE-JWT ") => t,
            Some(t) => format!("Cloud-IDE-JWT {t}"),
            None => {
                let (new_at, _, _) = refresh_trae_token(http, rt, cred).await?;
                new_at
            }
        };
        return Ok((token, Some(rt.clone()), uid, label));
    }

    let code = params
        .get("code")
        .or_else(|| params.get("AuthCode"))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Trae 回调缺少 code 或 refreshToken 参数".to_string())?;
    let host_base = params
        .get("host")
        .filter(|s| !s.is_empty())
        .map(|h| validate_exchange_host(h))
        .transpose()?
        .unwrap_or_else(|| "https://api.trae.com.cn".into());
    let pub_pem = device_public_key_pem(cred)?;
    let url = format!("{host_base}/trae/api/v3/oauth/ExchangeToken");
    let body = json!({
        "ClientID": TRAE_OAUTH_CLIENT_ID,
        "AuthCode": code,
        "CodeVerifier": verifier,
        "DeviceInfo": {
            "DeviceID": cred.device_id,
            "MachineID": cred.machine_id,
            "PlatformCode": TRAE_PLATFORM_CODE,
            "DeviceType": "PC",
            "DeviceName": "",
            "DeviceModel": "",
            "ClientVersion": cred.app_version,
            "DevicePublicKey": pub_pem,
            "DeviceBrand": "",
            "DeviceCPU": "",
            "OSInfo": "",
            "OSVersion": "",
        },
        "IDEVersion": cred.app_version,
    });
    let resp = http
        .post(&url)
        .header("content-type", "application/json")
        .header("x-cloudide-token", "")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Trae ExchangeToken 网络错误: {e}"))?;
    let status = resp.status();
    let v: Value = resp
        .json()
        .await
        .map_err(|e| format!("Trae ExchangeToken 解析失败 ({status}): {e}"))?;
    extract_exchange_result(&v)
}

pub async fn refresh_trae_token(
    http: &reqwest::Client,
    refresh_token: &str,
    cred: &DeviceCredential,
) -> Result<(String, Option<String>, Option<String>), String> {
    let variants = [
        (ProofSigFormat::P1363, TRAE_EXCHANGE_NEW_URL, "/trae/api/v3/oauth/ExchangeToken"),
        (ProofSigFormat::Der, TRAE_EXCHANGE_NEW_URL, "/trae/api/v3/oauth/ExchangeToken"),
        (
            ProofSigFormat::P1363,
            TRAE_EXCHANGE_COM_URL,
            "/cloudide/api/v3/trae/oauth/ExchangeToken",
        ),
    ];
    let mut last_err = String::new();
    for (fmt, url, sign_path) in variants {
        let Ok(proof) = sign_device_proof(cred, sign_path, TRAE_OAUTH_CLIENT_ID, refresh_token, fmt) else {
            continue;
        };
        let payload = json!({
            "ClientID": TRAE_OAUTH_CLIENT_ID,
            "RefreshToken": refresh_token,
            "DeviceID": cred.device_id,
            "PlatformCode": TRAE_PLATFORM_CODE,
            "DeviceProof": proof,
        });
        let Ok(resp) = http
            .post(url)
            .header("content-type", "application/json")
            .header("x-cloudide-token", "")
            .header("x-device-id", &cred.device_id)
            .header("x-machine-id", &cred.machine_id)
            .json(&payload)
            .send()
            .await
        else {
            last_err = format!("请求 {url} 失败");
            continue;
        };
        let Ok(v) = resp.json::<Value>().await else {
            last_err = format!("{url} 响应非 JSON");
            continue;
        };
        match extract_exchange_result(&v) {
            Ok((tok, new_rt, uid, _)) => return Ok((tok, new_rt, uid)),
            Err(e) => last_err = e,
        }
    }
    Err(if last_err.is_empty() {
        "Trae refresh_token 刷新失败".into()
    } else {
        last_err
    })
}

fn extract_exchange_result(v: &Value) -> Result<(String, Option<String>, Option<String>, String), String> {
    let res = v.get("Result").unwrap_or(v);
    let raw_tok = find_string_ci(res, &["Token", "AccessToken", "access_token"])
        .ok_or_else(|| format!("Trae 响应未包含 Token: {v}"))?;
    let token = if raw_tok.starts_with("Cloud-IDE-JWT ") {
        raw_tok
    } else {
        format!("Cloud-IDE-JWT {raw_tok}")
    };
    let rt = find_string_ci(res, &["RefreshToken", "refresh_token"]);
    let uid = find_string_ci(res, &["UserID", "userId", "user_id"]);
    let label = find_string_ci(res, &["UserName", "userName", "Name"])
        .or_else(|| uid.clone())
        .unwrap_or_else(|| "Trae SOLO".into());
    Ok((token, rt, uid, label))
}

/// Trae SOLO `model_config` 映射。
pub fn trae_model_config(model: &str) -> (String, String, &'static str) {
    let raw = model.trim().strip_prefix("trae/").unwrap_or(model.trim());
    let base = raw.strip_suffix("-max").unwrap_or(raw);
    let lower = base.to_ascii_lowercase();
    let mapped = match lower.as_str() {
        "doubao-seed-evolving" => ("Doubao-Seed-Evolving", "Doubao-Seed-Evolving__dev", "solo_work_lite"),
        "doubao-seed-2.1-pro" | "seed-code-pro-0430" => {
            ("Doubao-Seed-2.1-Pro", "Doubao-Seed-2.1-Pro__dev", "solo_work_lite")
        }
        "doubao-seed-2.1-turbo" => ("Doubao-Seed-2.1-Turbo", "Doubao-Seed-2.1-Turbo__dev", "solo_work_lite"),
        "doubao-seed-code" => ("Doubao-Seed-Code", "Doubao-Seed-Code__dev", "solo_work_lite"),
        "glm-5.3-flash" => ("glm-5.3-flash", "glm-5.3-flash__dev", "solo_work_lite"),
        "qwen3.8-flash" => ("qwen3.8-flash", "qwen3.8-flash__dev", "solo_work_lite"),
        "glm-5.2" => ("glm-5.2", "glm-5.2__dev", "solo_work_lite"),
        "glm-5.3" => ("glm-5.3", "glm-5.3__dev", "solo_work_lite"),
        "glm-5" => ("glm-5", "glm-5__dev", "solo_work_lite"),
        "glm-5-turbo" => ("glm-5-turbo", "glm-5-turbo__dev", "solo_work_lite"),
        "deepseek-v4.1-flash" => ("deepseek-v4.1-flash", "deepseek-v4.1-flash__dev", "solo_agent"),
        "deepseek-v4-flash" => ("DeepSeek-V4-Flash", "deepseek_v4_flash__dev", "solo_work_lite"),
        "deepseek-v4-flash-official" => (
            "DeepSeek-V4-Flash-Official",
            "DeepSeek-V4-Flash-Official__dev",
            "solo_work_lite",
        ),
        "deepseek-v4-pro" => ("DeepSeek-V4-Pro", "deepseek_v4_pro__dev", "solo_work_lite"),
        "deepseek-v4-pro-official" => (
            "DeepSeek-V4-Pro-Official",
            "DeepSeek-V4-Pro-Official__dev",
            "solo_work_lite",
        ),
        "kimi-k2.6" => ("kimi-k2.6", "kimi-k2.6__dev", "solo_work_lite"),
        "kimi-k2.7-code" => ("kimi-k2.7-code", "kimi-k2.7-code__dev", "solo_work_lite"),
        "kimi-k2.8-preview" => ("kimi-k2.8-preview", "kimi-k2.8-preview__dev", "solo_work_lite"),
        "kimi-k3" => ("kimi-k3", "kimi-k3__dev", "solo_work_lite"),
        "minimax-m3" => ("minimax-m3", "minimax-m3__dev", "solo_work_lite"),
        "qwen3.8-max" => ("qwen3.8-max", "qwen3.8-max__dev", "solo_work_lite"),
        "qwen-3.7-plus" => ("qwen-3.7-plus", "qwen-3.7-plus__dev", "solo_work_lite"),
        _ => return (base.to_string(), format!("{base}__dev"), "solo_work_lite"),
    };
    (mapped.0.to_string(), mapped.1.to_string(), mapped.2)
}

pub fn trae_builtin_models() -> &'static [&'static str] {
    &[
        "deepseek-v4-flash",
        "deepseek-v4.1-flash",
        "deepseek-v4-pro",
        "doubao-seed-2.1-pro",
        "doubao-seed-2.1-turbo",
        "doubao-seed-code",
        "glm-5.3",
        "glm-5.3-flash",
        "kimi-k2.7-code",
        "kimi-k3",
        "minimax-m3",
        "qwen3.8-max",
        "qwen3.8-flash",
    ]
}

/// 构造发往 Trae SOLO `llm_utils_chat` 的请求头、请求体与工具别名逆映射（含防风控全量清洗与上下文裁剪）。
pub fn prepare_trae_chat_request_ext(
    openai_body: &Value,
    jwt_token: &str,
    user_id: &str,
    cred: &DeviceCredential,
    account_seed: u64,
    aggressive: bool,
    rename_tools: bool,
) -> (Vec<(&'static str, String)>, Value, crate::harness_sanitize::ToolAliasReverse) {
    let model_raw = openai_body
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or("deepseek-v4-flash");
    let stripped = model_raw.trim().strip_prefix("trae/").unwrap_or(model_raw.trim());
    let is_max = stripped.ends_with("-max");
    let (config_name, model_name, function) = trae_model_config(model_raw);

    let mut out = openai_body.clone();
    let rev = crate::harness_sanitize::sanitize_openai_payload(&mut out, account_seed, aggressive, rename_tools);
    if !is_max {
        crate::harness_sanitize::trim_context_window(&mut out, 480_000);
    }
    // 上游 body 不一定是对象（数组 / 字符串 / null 都能进到这里）：直接 expect 会让
    // 一个畸形请求把整个进程打崩。就地归一成对象 —— 与 `gw_protocol::chat::as_obj_mut`
    // 同一语义，畸形体后续会被上游以 400 拒绝，而不是 panic。
    if !out.is_object() {
        out = json!({});
    }
    let obj = out.as_object_mut().expect("刚置为对象");
    if let Some(Value::Array(msgs)) = obj.get_mut("messages") {
        for m in msgs.iter_mut() {
            if let Some(mo) = m.as_object_mut() {
                if let Some(Value::String(s)) = mo.get("content").cloned().as_ref() {
                    mo.insert("content".into(), json!([{ "type": "text", "text": s }]));
                }
                if let Some(Value::Array(tcs)) = mo.get_mut("tool_calls") {
                    for tc in tcs.iter_mut() {
                        if let Some(tco) = tc.as_object_mut() {
                            if let Some(fn_v) = tco.remove("function") {
                                tco.insert("function_call".into(), fn_v);
                            }
                        }
                    }
                }
            }
        }
    }

    let max_tokens = obj
        .get("max_tokens")
        .or_else(|| obj.get("max_completion_tokens"))
        .and_then(|v| v.as_u64())
        .filter(|&n| n > 0)
        .unwrap_or(4096);

    let first_user = obj
        .get("messages")
        .and_then(Value::as_array)
        .and_then(|arr| arr.iter().find(|m| m.get("role").and_then(Value::as_str) == Some("user")))
        .map(|m| m.to_string())
        .unwrap_or_default();
    let stable_uuid = |tag: &str| -> String {
        let mut h = Sha256::new();
        h.update(tag.as_bytes());
        h.update(b":");
        h.update(user_id.as_bytes());
        h.update(b":");
        h.update(cred.device_id.as_bytes());
        h.update(b":");
        h.update(first_user.as_bytes());
        let hx = format!("{:x}", h.finalize());
        format!("{}-{}-{}-{}-{}", &hx[0..8], &hx[8..12], &hx[12..16], &hx[16..20], &hx[20..32])
    };
    let conv_id = obj
        .get("session_id")
        .or_else(|| obj.get("user"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| stable_uuid("trae-conv"));

    obj.insert("model".into(), json!(stripped));
    obj.insert("config_name".into(), json!(config_name));
    obj.insert("model_name".into(), json!(model_name));
    obj.insert("function".into(), json!(function));
    obj.insert("stream".into(), json!(true));
    obj.insert("max_tokens".into(), json!(max_tokens));
    obj.insert("conversation_id".into(), json!(conv_id));
    obj.insert("user_id".into(), json!(user_id));
    obj.insert("session_id".into(), json!(stable_uuid("trae-sess")));
    obj.insert("device_id".into(), json!(cred.device_id));
    obj.insert("machine_id".into(), json!(cred.machine_id));
    obj.insert("project_id".into(), json!(stable_uuid("trae-proj")));
    obj.insert("workspace_id".into(), json!("e04cdd"));
    obj.insert("prompt_max_tokens".into(), json!(168_000));
    obj.insert("mode".into(), json!("FunctionCall"));
    obj.insert("ide_version".into(), json!(TRAE_IDE_VERSION));
    obj.insert("ide_version_code".into(), json!(TRAE_IDE_VERSION_CODE));
    obj.insert("app_id".into(), json!(TRAE_APP_ID));
    obj.insert("package_type".into(), json!("stable_cn"));
    if is_max {
        obj.insert("is_max_mode".into(), json!(true));
    }

    let headers = vec![
        ("content-type", "application/json".to_string()),
        ("user-agent", "TraeClient/TTNet".to_string()),
        ("x-ide-token", jwt_token.to_string()),
        ("x-app-id", TRAE_APP_ID.to_string()),
        ("x-app-version", "default".to_string()),
        ("x-app-version-code", TRAE_IDE_VERSION_CODE.to_string()),
        ("x-ide-version", TRAE_IDE_VERSION.to_string()),
        ("x-ide-version-code", TRAE_IDE_VERSION_CODE.to_string()),
        ("x-ide-version-type", "stable".to_string()),
        ("x-device-type", "windows".to_string()),
        ("x-device-id", cred.device_id.clone()),
        ("x-machine-id", cred.machine_id.clone()),
        ("request-traffic-type", "prod".to_string()),
        ("package-type", "stable_cn".to_string()),
        ("x-lgw-req-sdk-type", "3".to_string()),
        ("x-lscbd-aid", "787976".to_string()),
        ("x-lscbd-platform", "windows".to_string()),
        ("x-ss-dp", "787976".to_string()),
        ("referer", format!("{TRAE_AGENT_HOST}/")),
    ];
    (headers, out, rev)
}

pub fn prepare_trae_chat_request(
    openai_body: &Value,
    jwt_token: &str,
    user_id: &str,
    cred: &DeviceCredential,
) -> (Vec<(&'static str, String)>, Value) {
    let (h, b, _) = prepare_trae_chat_request_ext(openai_body, jwt_token, user_id, cred, 0, false, false);
    (h, b)
}

/// 将 Trae SOLO SSE 事件流（`event:output` / `thought` / `token_usage` / `done` / `error`）转换为标准 OpenAI SSE 分片及聚合 JSON。
#[derive(Default)]
pub struct TraeSseDecoder {
    chat_id: String,
    model: String,
    cur_event: String,
    cur_data: String,
    text_acc: String,
    reasoning_acc: String,
    tool_calls_acc: HashMap<usize, Value>,
    usage: Option<Value>,
    finish_reason: Option<String>,
    sent_done: bool,
}

impl TraeSseDecoder {
    pub fn new(model: &str) -> Self {
        Self {
            chat_id: format!("chatcmpl-trae-{}", random_hex(16)),
            model: model.to_string(),
            ..Default::default()
        }
    }

    /// 喂入一块原始字节（按行切分处理），返回零或多条 `data: ...\n\n` SSE 字符串。
    pub fn feed_lines(&mut self, text: &str) -> Result<Vec<String>, (i64, String)> {
        let mut out = Vec::new();
        for raw in text.lines() {
            let line = raw.trim_end_matches('\r');
            if line.is_empty() {
                if !self.cur_event.is_empty() {
                    let ev = std::mem::take(&mut self.cur_event);
                    let da = std::mem::take(&mut self.cur_data);
                    if let Some(chunks) = self.handle_event(&ev, &da)? {
                        out.extend(chunks);
                    }
                }
                self.cur_event.clear();
                self.cur_data.clear();
            } else if let Some(rest) = line.strip_prefix("event:") {
                self.cur_event = rest.trim().to_string();
            } else if let Some(rest) = line.strip_prefix("data:") {
                self.cur_data.push_str(rest.trim_start());
            }
        }
        Ok(out)
    }

    fn handle_event(&mut self, event: &str, data: &str) -> Result<Option<Vec<String>>, (i64, String)> {
        let raw: Value = match serde_json::from_str(data) {
            Ok(v) => v,
            Err(_) => return Ok(None),
        };
        let obj = match raw.as_object() {
            Some(o) => o,
            None => return Ok(None),
        };
        match event {
            "output" | "thought" => {
                let text = obj
                    .get("response")
                    .or_else(|| obj.get("thought"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let reasoning = obj
                    .get("reasoning_content")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let mut delta = serde_json::Map::new();
                if !text.is_empty() {
                    self.text_acc.push_str(text);
                    delta.insert("content".into(), json!(text));
                }
                if !reasoning.is_empty() {
                    self.reasoning_acc.push_str(reasoning);
                    delta.insert("reasoning_content".into(), json!(reasoning));
                }
                if let Some(Value::Array(tcs)) = obj.get("tool_calls") {
                    let mut normalized = Vec::new();
                    for (idx, tc) in tcs.iter().enumerate() {
                        let index = tc.get("index").and_then(|v| v.as_u64()).unwrap_or(idx as u64) as usize;
                        let mut one = tc.clone();
                        if let Some(m) = one.as_object_mut() {
                            if let Some(fc) = m.remove("function_call") {
                                m.insert("function".into(), fc);
                            }
                            m.insert("index".into(), json!(index));
                        }
                        self.merge_tool_call(index, &one);
                        normalized.push(one);
                    }
                    if !normalized.is_empty() {
                        delta.insert("tool_calls".into(), Value::Array(normalized));
                    }
                }
                if delta.is_empty() {
                    return Ok(None);
                }
                let chunk = json!({
                    "id": self.chat_id,
                    "object": "chat.completion.chunk",
                    "model": self.model,
                    "choices": [{
                        "index": 0,
                        "delta": Value::Object(delta),
                        "finish_reason": Value::Null,
                    }]
                });
                Ok(Some(vec![format!("data: {chunk}\n\n")]))
            }
            "token_usage" => {
                self.usage = Some(raw);
                Ok(None)
            }
            "done" | "turn_completion" => {
                let fr_raw = obj.get("finish_reason").and_then(|v| v.as_str()).unwrap_or("");
                let fr = if !self.tool_calls_acc.is_empty() && (fr_raw.is_empty() || fr_raw == "stop") {
                    "tool_calls"
                } else if matches!(
                    fr_raw,
                    "stop" | "length" | "tool_calls" | "function_call" | "content_filter"
                ) {
                    fr_raw
                } else {
                    "stop"
                };
                self.finish_reason = Some(fr.to_string());
                self.sent_done = true;
                let mut chunk = json!({
                    "id": self.chat_id,
                    "object": "chat.completion.chunk",
                    "model": self.model,
                    "choices": [{
                        "index": 0,
                        "delta": {},
                        "finish_reason": fr,
                    }]
                });
                if let Some(u) = self.usage.as_ref() {
                    chunk["usage"] = u.clone();
                }
                Ok(Some(vec![
                    format!("data: {chunk}\n\n"),
                    "data: [DONE]\n\n".to_string(),
                ]))
            }
            "error" => {
                let code = obj.get("code").and_then(|v| v.as_i64()).unwrap_or(502);
                let msg = obj
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Trae 上游返回错误")
                    .to_string();
                Err((code, msg))
            }
            _ => Ok(None),
        }
    }

    fn merge_tool_call(&mut self, idx: usize, tc: &Value) {
        let entry = self.tool_calls_acc.entry(idx).or_insert_with(|| {
            json!({
                "id": "",
                "type": "function",
                "function": {"name": "", "arguments": ""}
            })
        });
        if let Some(id) = tc.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            entry["id"] = json!(id);
        }
        if let Some(name) = tc.pointer("/function/name").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            entry["function"]["name"] = json!(name);
        }
        if let Some(args) = tc.pointer("/function/arguments").and_then(|v| v.as_str()) {
            let prev = entry["function"]["arguments"].as_str().unwrap_or("");
            entry["function"]["arguments"] = json!(format!("{prev}{args}"));
        }
    }

    pub fn into_completion_json(self) -> Value {
        let mut msg = json!({
            "role": "assistant",
            "content": if self.text_acc.is_empty() && !self.tool_calls_acc.is_empty() {
                Value::Null
            } else {
                Value::String(self.text_acc)
            }
        });
        if !self.reasoning_acc.is_empty() {
            msg["reasoning_content"] = json!(self.reasoning_acc);
        }
        if !self.tool_calls_acc.is_empty() {
            let mut pairs: Vec<(usize, Value)> = self.tool_calls_acc.into_iter().collect();
            pairs.sort_by_key(|(i, _)| *i);
            msg["tool_calls"] = Value::Array(pairs.into_iter().map(|(_, v)| v).collect());
        }
        let fr = self.finish_reason.unwrap_or_else(|| "stop".into());
        let mut out = json!({
            "id": self.chat_id,
            "object": "chat.completion",
            "model": self.model,
            "choices": [{
                "index": 0,
                "message": msg,
                "finish_reason": fr,
            }],
        });
        if let Some(u) = self.usage {
            out["usage"] = u;
        }
        out
    }

    pub fn finish_if_open(&mut self) -> Option<Vec<String>> {
        if self.sent_done {
            return None;
        }
        self.sent_done = true;
        let fr = if self.tool_calls_acc.is_empty() { "stop" } else { "tool_calls" };
        let chunk = json!({
            "id": self.chat_id,
            "object": "chat.completion.chunk",
            "model": self.model,
            "choices": [{
                "index": 0,
                "delta": {},
                "finish_reason": fr,
            }]
        });
        Some(vec![
            format!("data: {chunk}\n\n"),
            "data: [DONE]\n\n".to_string(),
        ])
    }
}

/// 若调用方不借助外部 HTTP，仅用于测试本地 `storage.json` 解析，保留辅助函数。
pub fn storage_dir_hint() -> Option<PathBuf> {
    candidate_storage_paths().into_iter().find(|p| Path::new(p).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pepper_tables_xor_head() {
        let expect = [77u8, 212, 194, 230, 184, 49];
        for i in 0..6 {
            assert_eq!(WOE_T[i] ^ VOE_T[i], expect[i]);
        }
    }

    #[test]
    fn tc_decrypt_rejects_bad_magic() {
        let bad = B64.encode([1u8; 64]);
        assert!(tc_decrypt(&bad, false).is_err());
    }

    #[test]
    fn synthetic_device_and_proof_work() {
        let cred = generate_synthetic_device_credential("0.1.50").unwrap();
        assert_eq!(cred.device_id.len(), 15);
        assert_eq!(cred.machine_id.len(), 32);
        let pub_pem = device_public_key_pem(&cred).unwrap();
        assert!(pub_pem.contains("BEGIN PUBLIC KEY"));
        let proof = sign_device_proof(
            &cred,
            "/trae/api/v3/oauth/ExchangeToken",
            TRAE_OAUTH_CLIENT_ID,
            "rt_test",
            ProofSigFormat::P1363,
        )
        .unwrap();
        assert!(proof.get("Signature").and_then(|v| v.as_str()).is_some());
        assert!(proof.get("Timestamp").and_then(|v| v.as_u64()).is_some());
    }

    #[test]
    fn trae_sse_decoder_to_openai() {
        let mut dec = TraeSseDecoder::new("deepseek-v4-flash");
        let sse = "event: output\ndata: {\"response\":\"Hello \"}\n\nevent: output\ndata: {\"response\":\"Trae!\"}\n\nevent: done\ndata: {\"finish_reason\":\"stop\"}\n\n";
        let chunks = dec.feed_lines(sse).unwrap();
        assert_eq!(chunks.len(), 4);
        let full = dec.into_completion_json();
        assert_eq!(full["choices"][0]["message"]["content"], "Hello Trae!");
        assert_eq!(full["choices"][0]["finish_reason"], "stop");
    }
}
