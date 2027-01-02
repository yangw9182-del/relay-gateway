//! Trae CN / SOLO 登录解密、DeviceProof 签名与 `llm_utils_chat` 协议适配（纯 Rust，无 Tauri/Bun 依赖）。
//!
//! 仅在用户开启 `trae` 订阅反向代理池或触发导入/OAuth 登录时按需调用，关闭时零常驻内存。
//!
//! v0.2.666：刷新解析 `ResponseMetadata.Error.Code` / `StandardCode`（20101 / refresh token invalid 为 fatal，
//! 网络/5xx 可重试）；缺少 DeviceCredential 明确报错；按上游 `expiresIn` 回传过期秒数；
//! OAuth/刷新统一浏览器请求头。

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
/// Trae CN 的 SOLO agent-v3 任务通道（喜鹊 magpie `agentv3.mjs`）：当
/// `llm_utils_chat` 对所有模型都回 4011 时，同一账号/设备换走这个端点仍能拿到回复。
pub const TRAE_V3_BILLING_HOST: &str = "https://api5-normal.mchost.guru";
pub const TRAE_V3_PATH: &str = "/api/agent/v3/create_agent_task";
pub const TRAE_V3_CLIENT_VERSION: &str = "3.4.38";
pub const TRAE_V3_CLIENT_CODE: &str = "20261124";
/// Trae CN 客户端内置的 body 密封密钥（32 字节，hex）。
const TRAE_V3_BASE_KEY: &str = "6195f24ca4d430f8a4833de7db8dac37d148a084e7464a351ffa68585c16b955";
const TRAE_V3_OLD_IMAGE: &str = "[历史图片（早前轮次已发过，本轮未重新附上）]";

pub const TRAE_IDE_VERSION_CODE: &str = "20260811";
pub const TRAE_EXCHANGE_COM_URL: &str = "https://api.trae.com.cn/cloudide/api/v3/trae/oauth/ExchangeToken";
pub const TRAE_EXCHANGE_NEW_URL: &str = "https://api.trae.com.cn/trae/api/v3/oauth/ExchangeToken";
const TRAE_PLATFORM_CODE: i64 = 10;
/// v0.2.666：上游未返回 expiresIn 时的保守过期秒数（1800-3600 区间取上限）。
pub const TRAE_DEFAULT_EXPIRES_IN: u64 = 3600;
/// v0.2.666：OAuth 交换 / 刷新统一浏览器请求头里的 UA。
pub const TRAE_BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36";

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


/// v0.2.655：Trae 本地会话条目 token 长度门槛 `tok.len() > 20` 抽成纯函数（无副作用、无全局状态）。
/// 按 UTF-8 字节长度判定：0..=20 字节返回 `false`（过短，跳过），>= 21 字节返回 `true`；
/// 多字节非 ASCII 与超长串同样安全（纯 `&str` 字节长度比较，不 trim、不按字符数计）。
/// 不参与算术、无溢出、无非有限值路径；与旧内联式 `tok.len() > 20` 逐位一致。
pub fn v655_token_len_acceptable(tok: &str) -> bool {
    // v0.2.655：严格大于 20 字节才视为可用 token。
    tok.len() > 20
}

/// v0.2.657：Trae 聊天请求 `max_tokens` 缺省回落值（纯函数）。
///
/// 旧内联式 `.and_then(Value::as_u64).filter(|&n| n > 0).unwrap_or(4096)`：
/// `Some(n)` 且 `n > 0` 原值返回；`None` / `Some(0)` / 负数无法转 u64 一律回落 4096。
/// 纯 u64 比较，无溢出、无 panic，行为与旧内联逐位一致。
pub fn v657_trae_chat_max_tokens(raw: Option<u64>) -> u64 {
    match raw {
        Some(n) if n > 0 => n,
        _ => 4096,
    }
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
        // v0.2.550：storage.json 若被 Windows 编辑器写入 UTF-8 BOM，旧写法会整份解析失败
        // 并静默跳过该凭证；先剥一个前导 BOM（无 BOM 逐位不变）。
        let cleaned = raw.strip_prefix('\u{feff}').unwrap_or(raw.as_str());
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(cleaned) else {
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
                // v0.2.655：token 长度门槛走纯函数 v655_token_len_acceptable（逐位一致）。
                if v655_token_len_acceptable(&tok) {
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
        if strip_cloud_ide_jwt_prefix(&tok).is_none() && tok.starts_with("eyJ") {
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

/// v0.2.550：识别 `Cloud-IDE-JWT ` 前缀（ASCII 大小写不敏感），返回裸 token 切片；
/// 无前缀返回 None。前缀全为 ASCII，切片偏移一定落在 char 边界上，多字节内容安全。
fn strip_cloud_ide_jwt_prefix(token: &str) -> Option<&str> {
    const PFX: &[u8] = b"Cloud-IDE-JWT ";
    let bytes = token.as_bytes();
    if bytes.len() >= PFX.len() && bytes[..PFX.len()].eq_ignore_ascii_case(PFX) {
        Some(&token[PFX.len()..])
    } else {
        None
    }
}

/// v0.2.550：把 token 规范化为 `Cloud-IDE-JWT <裸 token>`（前缀统一大写，首尾空白先 trim；
/// 前缀后的多余空白一并收敛）。无前缀时等价旧写法 `format!("Cloud-IDE-JWT {raw}")`，
/// 常规输入逐位不变；小写/混合大小写前缀不再被重复拼接成 `Cloud-IDE-JWT cloud-ide-jwt ...`。
/// v0.2.575：入口改走 `trim_trae_jwt`（先 trim，再仅剥一层前导 UTF-8 BOM，再 trim）。
/// 算式：`t = trim_trae_jwt(raw)`；有前缀 → `"Cloud-IDE-JWT " + strip_prefix(t).trim()`，
/// 无前缀 → `"Cloud-IDE-JWT " + t`。常规输入与旧写法 `raw.trim()` 逐位一致；
/// 仅一层前导 BOM 被剥掉，双 BOM 保留第二个 U+FEFF。
fn canonical_cloud_ide_jwt(raw: &str) -> String {
    let t = trim_trae_jwt(raw);
    match strip_cloud_ide_jwt_prefix(t) {
        Some(rest) => format!("Cloud-IDE-JWT {}", rest.trim()),
        None => format!("Cloud-IDE-JWT {t}"),
    }
}

/// v0.2.574：JWT / token 文本归一 —— 去首尾空白并仅剥一层前导 UTF-8 BOM 再 trim。
/// 常规输入与旧写法 `raw.trim()` 逐字节相同；双 BOM 只剥一层（第二个 U+FEFF 保留）。
fn trim_trae_jwt(raw: &str) -> &str {
    let t = raw.trim();
    t.strip_prefix('\u{feff}').unwrap_or(t).trim()
}

pub fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            // v0.2.550：`u8::from_str_radix` 会接受前导 `+`（如 `%+4` 被误当 0x04），
            // 这里强制两位都是 ASCII 十六进制字符；非合法 %XX 原样保留（常规输入不变）。
            let h1 = bytes[i + 1];
            let h2 = bytes[i + 2];
            if h1.is_ascii_hexdigit() && h2.is_ascii_hexdigit() {
                if let Ok(v) = u8::from_str_radix(
                    std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""),
                    16,
                ) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    // v0.2.634：解码后若不是合法 UTF-8（如 `%E4%ZZ` 截断序列），旧实现走
    // `from_utf8_lossy` 会产出 U+FFFD 乱码并原样写进回环页/错误提示。这里改为把
    // 非法字节按 `%XX` 原样还原，不再生成替换字符；合法 UTF-8 解码结果不变。
    match String::from_utf8(out) {
        Ok(t) => t,
        Err(e) => {
            let bytes = e.into_bytes();
            let mut res = String::with_capacity(bytes.len() + 8);
            let mut rest: &[u8] = &bytes;
            while !rest.is_empty() {
                match std::str::from_utf8(rest) {
                    Ok(valid) => {
                        res.push_str(valid);
                        break;
                    }
                    Err(err) => {
                        let ok = err.valid_up_to();
                        if ok > 0 {
                            if let Ok(valid) = std::str::from_utf8(&rest[..ok]) {
                                res.push_str(valid);
                            }
                        }
                        let bad = err.error_len().unwrap_or(rest.len() - ok);
                        for b in &rest[ok..ok + bad] {
                            res.push('%');
                            res.push(char::from_digit((b >> 4) as u32, 16).unwrap_or('0').to_ascii_uppercase());
                            res.push(char::from_digit((b & 0xF) as u32, 16).unwrap_or('0').to_ascii_uppercase());
                        }
                        rest = &rest[ok + bad..];
                    }
                }
            }
            res
        }
    }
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
        // v0.2.634：设备字段含空白/特殊字符时也做百分号编码，避免授权 URL 被截断或解析错位。
        mid = url_encode(&cred.machine_id),
        did = url_encode(&cred.device_id),
    );
    (url, state, verifier, redirect_uri)
}

fn validate_exchange_host(host: &str) -> Result<String, String> {
    // v0.2.550：回调 URL 的 host 参数经 URL 解码后可能带首尾空白（如 `%20api.trae.cn%20`），
    // 先 trim 再解析，避免合法官方 host 因空白被判不在白名单；常规输入逐位不变。
    let host = host.trim();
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

/// v0.2.666：DeviceCredential 关键字段缺失判定（纯函数）。
/// device_id / machine_id / private_key_pem 任一为空（仅空白）即视为缺失，刷新前明确报错。
pub fn v666_device_credential_missing(cred: &DeviceCredential) -> bool {
    cred.device_id.trim().is_empty()
        || cred.machine_id.trim().is_empty()
        || cred.private_key_pem.trim().is_empty()
}

/// v0.2.666：Trae OAuth 交换 / 刷新统一浏览器请求头（贴近官方 Web/桌面端）。
pub fn v666_trae_browser_headers(cred: &DeviceCredential) -> Vec<(&'static str, String)> {
    vec![
        ("user-agent", TRAE_BROWSER_UA.to_string()),
        ("accept", "application/json, text/plain, */*".to_string()),
        ("accept-language", "zh-CN,zh;q=0.9,en;q=0.8".to_string()),
        ("origin", "https://www.trae.cn".to_string()),
        ("referer", "https://www.trae.cn/".to_string()),
        (
            "sec-ch-ua",
            "\"Chromium\";v=\"147\", \"Not.A/Brand\";v=\"24\", \"Google Chrome\";v=\"147\"".to_string(),
        ),
        ("sec-ch-ua-mobile", "?0".to_string()),
        ("sec-ch-ua-platform", "\"Windows\"".to_string()),
        ("x-device-id", cred.device_id.clone()),
        ("x-machine-id", cred.machine_id.clone()),
    ]
}

/// v0.2.666：解析 Trae 响应里的 expiresIn / expires_in（数字或数字字符串，仅接受 > 0）。
pub fn v666_trae_expires_in(v: &Value) -> Option<u64> {
    let scopes = [v.get("Result").unwrap_or(v), v];
    for scope in scopes {
        for key in ["expiresIn", "expires_in", "ExpiresIn", "expiresInSeconds"] {
            let Some(raw) = scope.get(key) else {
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
    }
    None
}

/// v0.2.666：解析 Trae `ResponseMetadata.Error.Code` / `StandardCode` 及 HTTP 状态。
/// 返回 `Some((fatal, 可判定错误文本))`：20101 / refresh token invalid / 401/403 为 fatal，
/// 5xx/网络/其他临时错误为 retryable；无显式错误返回 None。
pub fn v666_trae_response_error(status: u16, v: &Value) -> Option<(bool, String)> {
    let meta = v.get("ResponseMetadata");
    // v0.2.666：`Error: null` / 空对象不算错误；StandardCode 同时兼容顶层与 Error 内。
    let err_obj = meta
        .and_then(|m| m.get("Error"))
        .filter(|e| !e.is_null() && !e.as_object().is_some_and(|m| m.is_empty()));
    let pick_code = |c: &Value| {
        c.as_str()
            .map(str::trim)
            .map(str::to_string)
            .or_else(|| c.as_i64().map(|n| n.to_string()))
            .unwrap_or_default()
    };
    let code = err_obj
        .and_then(|e| e.get("Code"))
        .or_else(|| meta.and_then(|m| m.get("ErrorCode")))
        .map(|c| pick_code(c))
        .filter(|s| !s.is_empty());
    let std_code = meta
        .and_then(|m| m.get("StandardCode"))
        .or_else(|| err_obj.and_then(|e| e.get("StandardCode")))
        .map(|c| pick_code(c))
        .filter(|s| !s.is_empty());
    let msg = [
        err_obj.and_then(|e| e.get("Message")),
        meta.and_then(|m| m.get("Message")),
        v.get("Message"),
        v.get("message"),
        v.get("msg"),
        v.get("error_description"),
        v.get("error"),
    ]
    .into_iter()
    .flatten()
    .filter_map(|x| x.as_str().map(str::trim).filter(|s| !s.is_empty()))
    .next()
    .unwrap_or("")
    .to_string();
    let has_result_token = find_string_ci(v.get("Result").unwrap_or(v), &["Token", "AccessToken", "access_token"]).is_some();
    let code_bad = code
        .as_deref()
        .is_some_and(|c| !matches!(c.to_ascii_lowercase().as_str(), "0" | "200" | "ok" | "success"));
    let std_bad = std_code
        .as_deref()
        .is_some_and(|c| !matches!(c.to_ascii_lowercase().as_str(), "0" | "200" | "ok" | "success"));
    let status_bad = !(200..300).contains(&status);
    // v0.2.675：显式业务错误信号 —— 顶层 error/error_description 非空，或 ResponseMetadata.Error
    // 为非空对象/字符串（带 Message/Code/StandardCode）。即使 2xx 残留 token 也不能当成功。
    let err_field_present = ["error", "error_description"].iter().any(|k| match v.get(*k) {
        Some(Value::String(s)) => !s.trim().is_empty(),
        Some(Value::Object(m)) => !m.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        _ => false,
    });
    let err_obj_bad = err_obj.is_some_and(|e| {
        e.as_str().is_some_and(|s| !s.trim().is_empty())
            || e.get("Message").and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty())
            || e.get("Code").is_some_and(|c| !c.is_null())
            || e.get("StandardCode").is_some_and(|c| !c.is_null())
    });
    let business_err = err_field_present || err_obj_bad;
    let lower = msg.to_ascii_lowercase();
    let fatal_msg = [
        "refresh token invalid",
        "invalid refresh token",
        "invalid_grant",
        "invalid_token",
        "expired_token",
        "token_expired",
        "refresh_token_expired",
        "invalid token",
        "token invalid",
        "refresh token expired",
        "refresh_token expired",
        "revoked",
        "access_denied",
        "已失效",
        "已过期",
        "已被撤销",
        // v0.2.672：与 subscriptions.rs 致命词表补齐 unauthorized / 缺 refresh_token / 设备凭据。
        "unauthorized",
        "缺少 refresh_token",
        "未携带 refresh_token",
        "设备凭据",
        "devicecredential",
        "device_credential",
        "device credential",
    ]
    .iter()
    .any(|n| lower.contains(n));
    // v0.2.674：2xx 带 token 但携带致命错误文案（如 invalid_grant / access_denied）时
    // 不能短路成成功，避免残留 token 掩盖失败回包。
    let explicit = code_bad
        || std_bad
        || status == 401
        || status == 403
        || status >= 500
        || fatal_msg
        || (!msg.is_empty() && !has_result_token)
        || (status_bad && !has_result_token)
        || (err_obj.is_some() && !has_result_token)
        || business_err;
    if !explicit
        || (has_result_token && !code_bad && !std_bad && !status_bad && !fatal_msg && !business_err)
    {
        return None;
    }
    let fatal_code = matches!(code.as_deref(), Some("20101")) || matches!(std_code.as_deref(), Some("20101"));
    // v0.2.666：5xx 归可重试（除非显式 20101 业务码）；2xx/4xx 业务错误按消息判定。
    let fatal = fatal_code || status == 401 || status == 403 || (status < 500 && fatal_msg);
    let tag = if fatal { "fatal" } else { "retryable" };
    // v0.2.675：错误详情统一裁剪到 240 字符，避免把超长上游回包写进账号状态。
    let detail = if msg.is_empty() {
        v.to_string().chars().take(200).collect::<String>()
    } else {
        msg.chars().take(240).collect::<String>()
    };
    Some((
        fatal,
        format!(
            "Trae refresh 失败 ({status}, [{tag}], code={}, standard_code={}): {detail}",
            code.as_deref().unwrap_or("none"),
            std_code.as_deref().unwrap_or("none")
        ),
    ))
}

/// v0.2.675：Trae ExchangeToken / refresh 收到非 JSON 响应时的结构化错误（纯函数）。
/// 401/403 标 `[fatal]`（避免被当成可重试错误无限重试），其余（网络/5xx/HTML 错误页）标 `[retryable]`；
/// 保留状态码与操作名，细节裁剪到 160 字符。
pub fn v675_trae_non_json_error(status: u16, op: &str, err: &str) -> String {
    let tag = if status == 401 || status == 403 {
        "fatal"
    } else {
        "retryable"
    };
    let clipped: String = err.trim().chars().take(160).collect();
    format!("{op} 响应非 JSON ({status}, [{tag}]): {clipped}")
}

/// v0.2.673：回调走 refreshToken 分支时选择最终 refresh_token（纯函数）。
/// 刷新响应若轮换出新 refresh_token（trim 后非空）则以新值为准；否则保留回调里的原值，
/// 避免把轮换后的新令牌丢弃、继续用可能已失效的旧令牌。
pub fn v673_trae_callback_refresh_token(query_rt: &str, rotated: Option<String>) -> String {
    rotated
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| query_rt.to_string())
}

/// 解析 Trae OAuth 回调并按需完成 AuthCode -> Token 交换。
/// v0.2.666：返回 `(access_token, refresh_token, user_id, label, expires_in)`。
pub async fn complete_trae_oauth_callback(
    http: &reqwest::Client,
    callback_url: &str,
    verifier: &str,
    cred: &DeviceCredential,
) -> Result<(String, Option<String>, Option<String>, String, Option<u64>), String> {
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
        let query_exp = ["expiresIn", "expires_in"]
            .iter()
            .find_map(|k| params.get(*k))
            .and_then(|s| s.trim().parse::<u64>().ok())
            .filter(|n| *n > 0);
        let (token, final_rt, exp) = match at {
            Some(t) => (canonical_cloud_ide_jwt(&t), rt.clone(), query_exp),
            None => {
                let (new_at, new_rt, _, exp) = refresh_trae_token(http, rt, cred).await?;
                // v0.2.673：保留刷新响应轮换出的新 refresh_token，而不是丢弃后回写旧值。
                let final_rt = v673_trae_callback_refresh_token(rt, new_rt);
                (new_at, final_rt, exp.or(query_exp))
            }
        };
        return Ok((token, Some(final_rt), uid, label, exp));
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
    let mut req = http.post(&url).header("content-type", "application/json").header("x-cloudide-token", "");
    for (k, val) in v666_trae_browser_headers(cred) {
        req = req.header(k, val);
    }
    let resp = req
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Trae ExchangeToken 网络错误 [retryable]: {e}"))?;
    let status = resp.status().as_u16();
    let v: Value = resp
        .json()
        .await
        .map_err(|e| v675_trae_non_json_error(status, "Trae ExchangeToken", &e.to_string()))?;
    if let Some((_, err)) = v666_trae_response_error(status, &v) {
        return Err(err);
    }
    let (tok, rt, uid, label) = extract_exchange_result(&v)?;
    Ok((tok, rt, uid, label, v666_trae_expires_in(&v)))
}

/// v0.2.666：刷新 Trae token，返回 `(access_token, refresh_token, user_id, expires_in)`。
pub async fn refresh_trae_token(
    http: &reqwest::Client,
    refresh_token: &str,
    cred: &DeviceCredential,
) -> Result<(String, Option<String>, Option<String>, Option<u64>), String> {
    if v666_device_credential_missing(cred) {
        return Err("[fatal] Trae 缺少 DeviceCredential（设备凭据），请重新登录或重新导入本机会话".into());
    }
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
        let proof = match sign_device_proof(cred, sign_path, TRAE_OAUTH_CLIENT_ID, refresh_token, fmt) {
            Ok(p) => p,
            Err(e) => {
                last_err = format!("Trae 生成 DeviceProof 失败 [retryable]: {e}");
                continue;
            }
        };
        let payload = json!({
            "ClientID": TRAE_OAUTH_CLIENT_ID,
            "RefreshToken": refresh_token,
            "DeviceID": cred.device_id,
            "PlatformCode": TRAE_PLATFORM_CODE,
            "DeviceProof": proof,
        });
        let mut req = http
            .post(url)
            .header("content-type", "application/json")
            .header("x-cloudide-token", "");
        for (k, val) in v666_trae_browser_headers(cred) {
            req = req.header(k, val);
        }
        let resp = match req.json(&payload).send().await {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("请求 {url} 失败 [retryable]: {e}");
                continue;
            }
        };
        let status = resp.status().as_u16();
        let v: Value = match resp.json::<Value>().await {
            Ok(v) => v,
            Err(e) => {
                // v0.2.675：统一走结构化非 JSON 错误助手（401/403 fatal、细节裁剪）。
                last_err = v675_trae_non_json_error(status, &url, &e.to_string());
                continue;
            }
        };
        if let Some((fatal, err)) = v666_trae_response_error(status, &v) {
            if fatal {
                return Err(err);
            }
            last_err = err;
            continue;
        }
        match extract_exchange_result(&v) {
            Ok((tok, new_rt, uid, _)) => return Ok((tok, new_rt, uid, v666_trae_expires_in(&v))),
            Err(e) => last_err = e,
        }
    }
    Err(if last_err.is_empty() {
        "[retryable] Trae refresh_token 刷新失败".into()
    } else {
        last_err
    })
}

fn extract_exchange_result(v: &Value) -> Result<(String, Option<String>, Option<String>, String), String> {
    let res = v.get("Result").unwrap_or(v);
    let raw_tok = find_string_ci(res, &["Token", "AccessToken", "access_token"])
        .ok_or_else(|| format!("Trae 响应未包含 Token: {v}"))?;
    let token = canonical_cloud_ide_jwt(&raw_tok);
    let rt = find_string_ci(res, &["RefreshToken", "refresh_token"]);
    let uid = find_string_ci(res, &["UserID", "userId", "user_id"]);
    let label = find_string_ci(res, &["UserName", "userName", "Name"])
        .or_else(|| uid.clone())
        .unwrap_or_else(|| "Trae SOLO".into());
    Ok((token, rt, uid, label))
}

/// v0.2.572：Trae 模型名归一 —— 去首尾空白并剥掉**一层**前导 UTF-8 BOM，
/// 再把可选的 `trae/` 前缀剥一层（如 `"\u{feff} trae/glm-5.3-max "` → `"glm-5.3-max"`）。
/// 无 BOM 的常规输入结果与旧写法 `model.trim().strip_prefix("trae/")` 逐字节一致。
fn trae_model_raw(model: &str) -> &str {
    let t = model.trim();
    let t = t.strip_prefix('\u{feff}').unwrap_or(t).trim();
    t.strip_prefix("trae/").unwrap_or(t)
}

/// Trae SOLO `model_config` 映射。
pub fn trae_model_config(model: &str) -> (String, String, &'static str) {
    let raw = trae_model_raw(model);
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
    let stripped = trae_model_raw(model_raw);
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

    let max_tokens = v657_trae_chat_max_tokens(
        obj.get("max_tokens")
            .or_else(|| obj.get("max_completion_tokens"))
            .and_then(|v| v.as_u64()),
    );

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

    // 实测（2026-12-22）：聊天端点只认裸 JWT，带 "Cloud-IDE-JWT " 前缀会直接 401；
    // 刷新/签到端点头部仍保留前缀，所以只在聊天请求里去前缀。
    let ide_token = {
        // v0.2.574：先走 trim_trae_jwt（去空白 + 仅剥一层前导 BOM），再剥大小写无关前缀。
        let t = trim_trae_jwt(jwt_token);
        strip_cloud_ide_jwt_prefix(t).unwrap_or(t).to_string()
    };
    let headers = vec![
        ("content-type", "application/json".to_string()),
        ("user-agent", "TraeClient/TTNet".to_string()),
        ("x-ide-token", ide_token),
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


// ============================================================================
// Trae CN SOLO agent-v3 任务通道（移植自喜鹊 magpie `agentv3.mjs`）
//
// 2026-12-21 起 Trae CN 对部分账号的 `llm_utils_chat` 全模型回 4011，但同一
// token/设备走 `POST https://api5-normal.mchost.guru/api/agent/v3/create_agent_task`
// 能拿到 200 与模型回复。请求 body 用 Trae 客户端内置密钥 AES-256-GCM 密封：
//   key   = BASE_KEY 前 8 字节 XOR 随机 salt（hex 作为 x-request-pin）
//   nonce = 12 字节随机；AAD = ASCII 十进制 unix 秒（x-requested-at）
//   body  = base64(nonce ‖ ciphertext ‖ tag)
// 会话压成单条 prompt（user_input），system 走 raw_rules，工具作为一个名为
// "client" 的 MCP server（mcp_tool_name 必须是 map，列表会 400）；模型调用以
// `run_mcp {server_name, tool_name, args}` 回来，需要解包成普通 tool_calls。
// ============================================================================

/// 密封后的 v3 请求体与配套头值。
#[derive(Clone, Debug)]
pub struct TraeSealedV3 {
    pub body: String,
    pub pin: String,
    pub at: String,
    pub at_ms: u128,
}

fn v3_random_bytes(n: usize) -> Vec<u8> {
    use p256::elliptic_curve::rand_core::{OsRng, RngCore as _};
    let mut out = vec![0u8; n];
    OsRng.fill_bytes(&mut out);
    out
}

fn hex_of(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn unhex_of(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let hi = (b[i] as char).to_digit(16)?;
        let lo = (b[i + 1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
        i += 2;
    }
    Some(out)
}

fn v3_key_from_salt(salt: &[u8]) -> Option<[u8; 32]> {
    let mut key = unhex_of(TRAE_V3_BASE_KEY)?;
    if key.len() != 32 {
        return None;
    }
    for i in 0..8 {
        key[i] ^= *salt.get(i).unwrap_or(&0);
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&key);
    Some(out)
}

/// 用给定 salt/nonce/at 密封（确定性入口，便于单测；生产走 `seal_trae_v3`）。
pub fn seal_trae_v3_with(plain: &str, salt: &[u8; 8], nonce: &[u8; 12], at: u64) -> Result<TraeSealedV3, String> {
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    use aes_gcm::{Aes256Gcm, Nonce};
    let key = v3_key_from_salt(salt).ok_or_else(|| "Trae v3 密钥非法".to_string())?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("Trae v3 初始化密钥失败: {e}"))?;
    let aad = at.to_string();
    let ct = cipher
        .encrypt(Nonce::from_slice(nonce), Payload { msg: plain.as_bytes(), aad: aad.as_bytes() })
        .map_err(|e| format!("Trae v3 密封失败: {e}"))?;
    // aes-gcm 的 encrypt 输出是 ciphertext ‖ tag(16)。
    let mut all = Vec::with_capacity(12 + ct.len());
    all.extend_from_slice(nonce);
    all.extend_from_slice(&ct);
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    Ok(TraeSealedV3 {
        body: B64.encode(&all),
        pin: hex_of(salt),
        at: aad,
        at_ms: now_ms,
    })
}

/// 生产密封入口：随机 salt/nonce，当前 unix 秒。
pub fn seal_trae_v3(plain: &str) -> Result<TraeSealedV3, String> {
    let salt_v = v3_random_bytes(8);
    let nonce_v = v3_random_bytes(12);
    let mut salt = [0u8; 8];
    salt.copy_from_slice(&salt_v);
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&nonce_v);
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    seal_trae_v3_with(plain, &salt, &nonce, at)
}

/// seal 的逆操作（单测/排障）。
pub fn unseal_trae_v3(body: &str, pin: &str, at: &str) -> Result<String, String> {
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    use aes_gcm::{Aes256Gcm, Nonce};
    let salt = unhex_of(pin).ok_or_else(|| "pin 非法".to_string())?;
    let key = v3_key_from_salt(&salt).ok_or_else(|| "Trae v3 密钥非法".to_string())?;
    let all = B64.decode(body.trim()).map_err(|e| format!("body base64 非法: {e}"))?;
    if all.len() < 12 + 16 {
        return Err("body 太短".into());
    }
    let (nonce, rest) = all.split_at(12);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("Trae v3 初始化密钥失败: {e}"))?;
    let pt = cipher
        .decrypt(Nonce::from_slice(nonce), Payload { msg: rest, aad: at.as_bytes() })
        .map_err(|e| format!("Trae v3 解密失败: {e}"))?;
    String::from_utf8(pt).map_err(|e| format!("Trae v3 明文非 UTF-8: {e}"))
}

fn v3_is_image(p: &Value) -> bool {
    p.is_object()
        && (matches!(p.get("type").and_then(Value::as_str), Some("image_url" | "image" | "input_image"))
            || p.get("image_url").is_some())
}

fn v3_text_of(p: &Value) -> String {
    match p {
        Value::String(s) => s.clone(),
        Value::Object(o) => match o.get("type").and_then(Value::as_str) {
            Some("text" | "input_text" | "output_text") => o
                .get("text")
                .or_else(|| o.get("content"))
                .map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))
                .unwrap_or_default(),
            _ if o.get("type").is_none() && o.contains_key("text") => o
                .get("text")
                .or_else(|| o.get("content"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

fn v3_parts(c: Option<&Value>) -> Vec<&Value> {
    match c {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::String(_)) => vec![c.unwrap()],
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
    }
}

fn v3_said(c: Option<&Value>) -> String {
    v3_parts(c)
        .into_iter()
        .map(|p| if v3_is_image(p) { TRAE_V3_OLD_IMAGE.to_string() } else { v3_text_of(p) })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// 把 OpenAI messages 压成 v3 任务接受的一条 prompt 与独立的 system 文本。
/// 最后一轮 user 带图片时返回 None（v3 通道不解图片，回退 llm_utils_chat）。
pub fn trae_v3_flatten(messages: &Value) -> Option<(String, String)> {
    let arr = messages.as_array()?;
    let mut turn = arr.len();
    while turn > 0 && arr[turn - 1].get("role").and_then(Value::as_str) == Some("user") {
        turn -= 1;
    }
    for m in &arr[turn..] {
        if v3_parts(m.get("content")).into_iter().any(v3_is_image) {
            return None;
        }
    }
    let mut names: HashMap<String, String> = HashMap::new();
    for m in arr {
        if let Some(Value::Array(tcs)) = m.get("tool_calls") {
            for c in tcs {
                let id = c.get("id").and_then(Value::as_str).unwrap_or("");
                let name = c.pointer("/function/name").and_then(Value::as_str).unwrap_or("");
                if !id.is_empty() && !name.is_empty() {
                    names.insert(id.to_string(), name.to_string());
                }
            }
        }
    }
    let mut blocks: Vec<String> = Vec::new();
    let mut system: Vec<String> = Vec::new();
    for m in arr {
        if !m.is_object() {
            continue;
        }
        let role = m.get("role").and_then(Value::as_str).unwrap_or("user").to_ascii_lowercase();
        let said = v3_said(m.get("content"));
        if role == "system" || role == "developer" {
            if !said.is_empty() {
                system.push(said);
            }
            continue;
        }
        if role == "user" {
            blocks.push(format!("User: {said}"));
        } else if role == "assistant" {
            let mut out = if said.is_empty() { "Assistant:".to_string() } else { format!("Assistant: {said}") };
            if let Some(Value::Array(tcs)) = m.get("tool_calls") {
                for c in tcs {
                    let name = c
                        .pointer("/function/name")
                        .and_then(Value::as_str)
                        .or_else(|| c.get("name").and_then(Value::as_str))
                        .unwrap_or("")
                        .trim();
                    let args = match c.pointer("/function/arguments") {
                        Some(Value::String(a)) => a.clone(),
                        Some(Value::Null) | None => String::new(),
                        Some(other) => other.to_string(),
                    };
                    let id = c.get("id").and_then(Value::as_str).unwrap_or("");
                    out.push_str(&format!(
                        "\n[Assistant called tool {name} (call_id={id}) with arguments: {args}]"
                    ));
                }
            }
            blocks.push(out);
        } else if role == "tool" || role == "function" {
            let id = m.get("tool_call_id").and_then(Value::as_str).unwrap_or("");
            let name = m
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| names.get(id).cloned())
                .unwrap_or_default();
            let name = name.trim();
            let head = if name.is_empty() {
                format!("Tool result (call_id={id}):\n")
            } else {
                format!("Tool result (call_id={id}, name={name}):\n")
            };
            blocks.push(format!("{head}{said}"));
        } else {
            blocks.push(format!("{role}: {said}"));
        }
    }
    if blocks.is_empty() {
        return None;
    }
    Some((blocks.join("\n\n"), system.join("\n\n")))
}

/// tools → v3 的 MCP server `client`：返回 (mcp_tool_list, mcp_tool_name)。
fn trae_v3_tools(req: &Value) -> (Value, Value) {
    let empty = (json!([]), json!({}));
    if req.get("tool_choice").and_then(Value::as_str) == Some("none") {
        return empty;
    }
    let Some(tools) = req.get("tools").and_then(Value::as_array) else {
        return empty;
    };
    let only = match req.get("tool_choice") {
        Some(Value::Object(o)) => o
            .get("function")
            .and_then(|f| f.get("name"))
            .or_else(|| o.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        Some(Value::String(s)) if !matches!(s.as_str(), "auto" | "required" | "any" | "") => s.clone(),
        _ => String::new(),
    };
    let mut seen: Vec<String> = Vec::new();
    let mut list: Vec<Value> = Vec::new();
    for t in tools {
        let fnv = t.get("function").filter(|f| f.is_object()).unwrap_or(t);
        let name = fnv.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
        if name.is_empty() || seen.contains(&name) || (!only.is_empty() && name != only) {
            continue;
        }
        seen.push(name.clone());
        let schema = match fnv.get("parameters") {
            Some(Value::String(s)) => s.clone(),
            Some(v) if !v.is_null() => v.to_string(),
            _ => json!({"type": "object", "properties": {}}).to_string(),
        };
        list.push(json!({
            "name": name,
            "full_label": format!("client_{name}"),
            "description": fnv.get("description").and_then(Value::as_str).unwrap_or(""),
            "input_schema": schema,
        }));
    }
    if list.is_empty() {
        return empty;
    }
    let names: Vec<String> = seen.clone();
    (
        json!([{ "server_name": "client", "defer_loading_server_name": "client", "tools": list }]),
        json!({ "client": names }),
    )
}

fn trae_v3_variables(cred_uid: &str, model: &str, prompt: &str, system: &str) -> Value {
    use chrono::{Datelike, Timelike, Utc};
    // 北京时间（UTC+8），与喜鹊 dayOf 的 Asia/Shanghai 一致。
    let bj = Utc::now() + chrono::Duration::hours(8);
    let date = format!("{:04}-{:02}-{:02}", bj.year(), bj.month(), bj.day());
    let weekday = match bj.weekday().num_days_from_monday() {
        0 => "Monday",
        1 => "Tuesday",
        2 => "Wednesday",
        3 => "Thursday",
        4 => "Friday",
        5 => "Saturday",
        _ => "Sunday",
    };
    let stamp = format!(
        "{:04}{:02}{:02} {:02}:{:02}:{:02}, {weekday}",
        bj.year(),
        bj.month(),
        bj.day(),
        bj.hour(),
        bj.minute(),
        bj.second()
    );
    let mut m = serde_json::Map::new();
    m.insert("agent_name".into(), json!("Agent"));
    m.insert("agent_type".into(), json!("solo_agent"));
    m.insert("is_solo_mode".into(), json!(true));
    m.insert("is_in_chat_mode".into(), json!(false));
    m.insert("is_in_plan_v2".into(), json!(true));
    m.insert("finish_tool_name".into(), json!("finish"));
    m.insert("response_can_be_text".into(), json!(true));
    m.insert("native_function_call".into(), json!(true));
    m.insert("is_auto_mode".into(), json!(false));
    m.insert("powered_by".into(), json!(model));
    m.insert("date".into(), json!(date));
    m.insert("current_time".into(), json!(stamp));
    m.insert("user_timezone".into(), json!("Asia/Shanghai"));
    m.insert("workspace_folder".into(), json!(""));
    m.insert("workspace_folders".into(), json!(""));
    m.insert("workspace_rule".into(), json!(""));
    m.insert("global_rule".into(), json!(""));
    m.insert("left_turns".into(), json!(null));
    m.insert("enable_multi_agent_reader".into(), json!(false));
    m.insert("sub_agents".into(), json!(null));
    m.insert("parent_agent_instruction".into(), json!(null));
    m.insert("user_auto_run_prompt".into(), json!(null));
    m.insert("custom_agent_prompt".into(), json!(if system.is_empty() { Value::Null } else { Value::String(system.to_string()) }));
    m.insert("system_type".into(), json!("Windows"));
    m.insert("locale".into(), json!("zh-cn"));
    m.insert("language_settings".into(), json!("zh-cn"));
    m.insert("environment_context".into(), json!(""));
    m.insert("os_version".into(), json!("Windows 11 Pro"));
    m.insert("available_commands".into(), json!(null));
    m.insert("actived_environments".into(), json!(""));
    m.insert("supported_environments".into(), json!(""));
    m.insert("init_env_enabled".into(), json!("true"));
    m.insert("has_terminal_info".into(), json!(true));
    m.insert("max_terminals_count".into(), json!(5));
    m.insert("available_terminals_count".into(), json!(0));
    m.insert("available_terminals".into(), json!("<available_terminal>\nNo available terminals. Running command will automatically create a new terminal.\n</available_terminal>"));
    m.insert("terminal_shell_type".into(), json!("powershell7+"));
    m.insert("memory_info".into(), json!(null));
    m.insert("project_chat_memory_folder".into(), json!(""));
    m.insert("chat_memory_folder".into(), json!(""));
    m.insert("project_id_for_chat_memory".into(), json!(""));
    m.insert("enable_chat_memory_with_history".into(), json!(false));
    m.insert("enable_todo_list".into(), json!(true));
    m.insert("empty_todo_list".into(), json!(true));
    m.insert("current_filename".into(), json!(""));
    m.insert("brand".into(), json!("Trae"));
    m.insert("hash_workspace".into(), json!(false));
    m.insert("hash_code".into(), json!(0));
    m.insert("hash_file".into(), json!(0));
    m.insert("hash_folder".into(), json!(0));
    m.insert("is_command".into(), json!(false));
    m.insert("identifier".into(), json!(""));
    m.insert("is_inline_chat".into(), json!(false));
    m.insert("badge_clickable".into(), json!(true));
    m.insert("workspace_path".into(), json!(""));
    m.insert("file_path".into(), json!(null));
    m.insert("is_workspace_folder_changed".into(), json!(false));
    m.insert("is_worktree".into(), json!(false));
    m.insert("home_dir".into(), json!(""));
    m.insert("unique_user_id".into(), json!(cred_uid));
    m.insert("workspace_id".into(), json!(""));
    m.insert("user_data_dir".into(), json!(""));
    m.insert("skills_dir".into(), json!(null));
    m.insert("vm_session_base_dir".into(), json!(null));
    m.insert("work_dir".into(), json!(null));
    m.insert("upload_dir".into(), json!(null));
    m.insert("design_libraries_dir".into(), json!(null));
    m.insert("enable_terminal_tool".into(), json!(null));
    m.insert("enable_plan_mode".into(), json!(null));
    m.insert("language".into(), json!(""));
    m.insert("raw_input".into(), json!(prompt));
    m.insert("input".into(), json!(prompt));
    m.insert("doc_type".into(), json!(""));
    m.insert("sandbox_mode_enabled".into(), json!("true"));
    m.insert("sandbox_filesystem_config".into(), json!(""));
    m.insert("sandbox_network_config".into(), json!(null));
    Value::Object(m)

}

/// v3 任务模型名：llm_utils_chat 用的 `-max` 后缀要剥掉，但自身名字就以 `-max`
/// 结尾的内置模型（如 `qwen3.8-max`）保持原样，否则 Trae 不认（4001）。
pub fn trae_v3_base_model(model_raw: &str) -> String {
    let raw = trae_model_raw(model_raw);
    if let Some(base) = raw.strip_suffix("-max") {
        if !trae_builtin_models().contains(&raw) {
            return base.to_string();
        }
    }
    raw.to_string()
}

/// 构建 v3 任务 JSON（未密封）。最后一轮 user 带图片 / 没有可用内容时返回 None。
pub fn build_trae_v3_body(
    openai_body: &Value,
    token_raw: &str,
    uid: &str,
    device_id: &str,
    model: &str,
    conv: &str,
) -> Option<Value> {
    let messages = openai_body.get("messages")?;
    let (prompt, system) = trae_v3_flatten(messages)?;
    let (mcp_tool_list, mcp_tool_name) = trae_v3_tools(openai_body);
    let query = json!([{ "type": "text", "data": { "content": prompt } }]).to_string();
    let uid_s = uid.to_string();
    let bearer_key = if device_id.is_empty() { uid_s.clone() } else { device_id.to_string() };
    let vars = trae_v3_variables(&bearer_key, model, &prompt, &system).to_string();
    let conversation_id = if conv.is_empty() { crate::extra_providers::uuid_v4_hyphenated() } else { conv.to_string() };
    let mut bm = serde_json::Map::new();
    bm.insert("agent_id".into(), Value::Null);
    bm.insert("tunnel_id".into(), Value::Null);
    bm.insert("is_custom_model".into(), json!(false));
    bm.insert("provider".into(), json!(""));
    bm.insert("conversation_id".into(), json!(conversation_id));
    bm.insert("session_id".into(), json!(random_hex(24)));
    bm.insert("user_id".into(), json!(uid_s));
    bm.insert("device_id".into(), json!(device_id));
    bm.insert("ide_version".into(), json!(TRAE_V3_CLIENT_VERSION));
    bm.insert("plugin_channel".into(), json!("stable_cn"));
    bm.insert("agent_type".into(), json!("solo_agent"));
    bm.insert("function".into(), json!("solo_agent"));
    bm.insert("config_name".into(), json!(model));
    bm.insert("model_name".into(), json!(model));
    bm.insert("config_source".into(), json!(1));
    bm.insert("agent_version".into(), json!("v3"));
    bm.insert("mode_type".into(), json!(2));
    bm.insert("is_solo_mode".into(), json!(true));
    bm.insert("session_type".into(), json!("side_chat"));
    bm.insert("permission_profile_id".into(), json!("auto_approval"));
    bm.insert("extra".into(), json!({ "auth_token": token_raw, "user_scope": "marscode" }));
    bm.insert("query".into(), json!(query));
    bm.insert("user_input".into(), json!({
        "id": random_hex(24),
        "messages": [{ "type": "text", "text_content": prompt }],
        "query": query,
    }));
    bm.insert("history_id_list".into(), json!([]));
    bm.insert("missing_history".into(), Value::Null);
    bm.insert("available_tool_list".into(), json!([]));
    bm.insert("mcp_tool_list".into(), mcp_tool_list);
    bm.insert("mcp_tool_name".into(), mcp_tool_name);
    bm.insert("render_context".into(), json!({ "variables": vars, "references": {} }));
    bm.insert("request_seq".into(), json!(1));
    bm.insert("queue_id".into(), Value::Null);
    bm.insert("custom_agent_list".into(), json!([]));
    bm.insert("custom_subagent_info".into(), json!({}));
    bm.insert("extra_config".into(), json!({
        "disable_parallel_agent": true, "enable_todo_list": true, "enable_core_memory": false,
        "enable_ask_user_question_tool_user_config": true, "enable_init_command_user_config": false,
        "enable_chat_memory_user_config": false, "enable_cloud_memory_client_config": false,
        "disable_exit_plan_mode_tool": true, "visible_session_ids": null, "hooks_configured": false,
    }));
    bm.insert("skill_list".into(), json!([]));
    bm.insert("skill_list_changed".into(), json!(false));
    bm.insert("access_type".into(), json!(0));
    bm.insert("is_remote_req".into(), json!(false));
    bm.insert("mcp_folder_base_path".into(), json!(""));
    bm.insert("enable_decouple_model_extra_config".into(), json!(true));
    bm.insert("history_message_limit".into(), json!(600));
    bm.insert(
        "raw_rules".into(),
        if system.is_empty() {
            json!([])
        } else {
            json!([{ "file_path": "SYSTEM_INSTRUCTIONS.md", "content": system, "rule_type": "always_apply" }])
        },
    );
    let mut body = Value::Object(bm);
    if let Some(eff) = openai_body
        .get("reasoning_effort")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        body["reasoning_effort_level"] = json!(eff);
    }
    Some(body)
}

/// v3 请求头（与 `agentv3.mjs` 的 `v3Headers` 对齐）。返回的请求体是密封后的原始
/// base64 字符串，用 `send_post_raw_json` 发。
pub fn build_trae_v3_headers(
    token_with_prefix: &str,
    uid: &str,
    device_id: &str,
    machine_id: &str,
    sealed: &TraeSealedV3,
) -> Vec<(&'static str, String)> {
    let token = {
        // v0.2.574：先走 trim_trae_jwt（去空白 + 仅剥一层前导 BOM），再剥大小写无关前缀。
        let t = trim_trae_jwt(token_with_prefix);
        strip_cloud_ide_jwt_prefix(t).unwrap_or(t)
    };
    let trace = random_hex(32);
    let span = random_hex(16);
    vec![
        ("Content-Type", "application/json".to_string()),
        ("Accept", "text/event-stream".to_string()),
        ("User-Agent", "TraeClient/TTNet".to_string()),
        ("Authorization", format!("Cloud-IDE-JWT {token}")),
        ("X-Cloudide-Token", token.to_string()),
        ("X-Ide-Token", token.to_string()),
        ("X-Uid", uid.to_string()),
        ("X-App-Id", TRAE_APP_ID.to_string()),
        ("App-Version", TRAE_V3_CLIENT_VERSION.to_string()),
        ("X-App-Version", TRAE_V3_CLIENT_VERSION.to_string()),
        ("X-Ide-Version", TRAE_V3_CLIENT_VERSION.to_string()),
        ("X-Ide-Version-Code", TRAE_V3_CLIENT_CODE.to_string()),
        ("X-App-Version-Code", TRAE_V3_CLIENT_CODE.to_string()),
        ("X-Ide-Version-Type", "stable".to_string()),
        ("X-Plugin-Channel", "stable_cn".to_string()),
        ("Package-Type", "stable_cn".to_string()),
        ("X-Device-Id", device_id.to_string()),
        ("X-Machine-Id", machine_id.to_string()),
        ("X-Device-Type", "windows".to_string()),
        ("X-Device-Cpu", "Intel".to_string()),
        ("X-OS-Version", "Windows 11 Pro".to_string()),
        ("X-Device-Brand", "All%20Series".to_string()),
        ("Request-Traffic-Type", "prod".to_string()),
        ("X-User-Region", "CN".to_string()),
        ("X-Harness", "1".to_string()),
        ("X-Bridge-Transport", "aha".to_string()),
        ("X-Agent-Host-Type", "0".to_string()),
        ("X-Lgw-Req-Sdk-Type", "3".to_string()),
        ("X-Custom-Trace-Id", trace.clone()),
        ("Traceparent", format!("00-{trace}-{span}-01")),
        ("X-Flow-Traceparent", format!("04-{trace}-{span}-01")),
        ("X-Request-Id", format!("req_{}", crate::extra_providers::uuid_v4_hyphenated())),
        ("X-Trae-Request-Id", crate::extra_providers::uuid_v4_hyphenated()),
        ("X-Request-Pin", sealed.pin.clone()),
        ("X-Requested-At", sealed.at.clone()),
        ("X-Requested-At-Ms", sealed.at_ms.to_string()),
    ]
}

/// v3 事件流解码器：把 `{event,data}` SSE 转成 OpenAI 分片 / 聚合 JSON。
/// 与 `TraeSseDecoder` 同形，额外处理 `tool_call` 碎片合并与 `run_mcp` 解包，
/// 并在流末尾统一落盘 tool_calls（喜鹊 `v3Parts` 是等 turn_completion 才吐调用）。
pub struct TraeV3Decoder {
    chat_id: String,
    model: String,
    cur_event: String,
    cur_data: String,
    text_acc: String,
    reasoning_acc: String,
    declared_tools: Vec<String>,
    calls: Vec<TraeV3Call>,
    usage: Option<Value>,
    finish_reason: Option<String>,
    done: bool,
    task_completed: Option<bool>,
    said_text: bool,
    sent_done: bool,
}

struct TraeV3Call {
    id: String,
    name: String,
    pieces: Vec<Value>,
}

impl TraeV3Decoder {
    pub fn new(model: &str, declared_tools: Vec<String>) -> Self {
        Self {
            chat_id: format!("chatcmpl-trae-{}", random_hex(16)),
            model: model.to_string(),
            cur_event: String::new(),
            cur_data: String::new(),
            text_acc: String::new(),
            reasoning_acc: String::new(),
            declared_tools,
            calls: Vec::new(),
            usage: None,
            finish_reason: None,
            done: false,
            task_completed: None,
            said_text: false,
            sent_done: false,
        }
    }

    /// 是否已收到 turn_completion / done / chat_done 收尾事件。
    pub fn is_finished(&self) -> bool {
        self.done
    }

    /// 已收到收尾事件但还没吐出合并后的 tool_calls/finish/[DONE]。
    pub fn needs_finish(&self) -> bool {
        self.done && !self.sent_done
    }

    pub fn feed_lines(&mut self, text: &str) -> Result<Vec<String>, (i64, String)> {
        let mut out = Vec::new();
        for raw in text.lines() {
            let line = raw.trim_end_matches('\r');
            if line.is_empty() {
                if !self.cur_event.is_empty() || !self.cur_data.is_empty() {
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
        let parsed: Value = match serde_json::from_str(data.trim()) {
            Ok(v) => v,
            Err(_) => return Ok(None),
        };
        let d = parsed.as_object();
        if event == "error"
            || (event.is_empty()
                && d.is_some_and(|o| (o.contains_key("code") || o.contains_key("error")) && !o.get("thought").is_some_and(|v| !v.is_null() && v.as_str() != Some("")) && !o.get("content").is_some_and(|v| !v.is_null() && v.as_str() != Some(""))))
        {
            let o = d;
            let err_obj = o.and_then(|o| o.get("error")).filter(|e| e.is_object());
            let code = o
                .and_then(|o| o.get("code"))
                .or_else(|| err_obj.and_then(|e| e.get("code")))
                .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
                .unwrap_or(502);
            let msg = o
                .and_then(|o| o.get("message").or_else(|| o.get("msg")))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| err_obj.and_then(|e| e.get("message")).and_then(|v| v.as_str()).map(str::to_string))
                .or_else(|| if parsed.is_string() { parsed.as_str().map(str::to_string) } else { None })
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Trae's agent task returned an error".to_string());
            return Err((code, msg));
        }
        match event {
            "thought" | "output" | "message" => {
                let o = match d {
                    Some(o) => o,
                    None => return Ok(None),
                };
                let reasoning = o.get("reasoning_content").and_then(Value::as_str).unwrap_or("");
                let text = if event == "thought" {
                    o.get("thought").and_then(Value::as_str).unwrap_or("")
                } else {
                    o.get("response").or_else(|| o.get("content")).and_then(Value::as_str).unwrap_or("")
                };
                let mut delta = serde_json::Map::new();
                if !text.is_empty() {
                    self.said_text = true;
                    self.text_acc.push_str(text);
                    delta.insert("content".into(), json!(text));
                }
                if !reasoning.is_empty() {
                    self.reasoning_acc.push_str(reasoning);
                    delta.insert("reasoning_content".into(), json!(reasoning));
                }
                let chunks = self.delta_chunks(delta);
                Ok(if chunks.is_empty() { None } else { Some(chunks) })
            }
            "tool_call" => {
                let o = match d {
                    Some(o) => o,
                    None => return Ok(None),
                };
                let id = str_field(o, &["toolcall_id", "tool_call_id", "toolCallId"]);
                let name = str_field(o, &["tool_name", "name"]);
                if id.is_empty() && name.is_empty() {
                    return Ok(None);
                }
                let key = if id.is_empty() { format!("name:{name}") } else { id.clone() };
                let idx = match self.calls.iter().position(|c| c.id == key) {
                    Some(i) => i,
                    None => {
                        self.calls.push(TraeV3Call {
                            id: if id.is_empty() { format!("call_{}", random_hex(12)) } else { id.clone() },
                            name: name.clone(),
                            pieces: Vec::new(),
                        });
                        // v0.2.543：刚 push 后 len >= 1；用 saturating_sub 做防御式下标，避免上限调整时下溢。
                        self.calls.len().saturating_sub(1)
                    }
                };
                if !name.is_empty() {
                    self.calls[idx].name = name;
                }
                if let Some(args) = o.get("arguments").or_else(|| o.get("args")) {
                    if !args.is_null() && args.as_str() != Some("") {
                        self.calls[idx].pieces.push(args.clone());
                    }
                }
                Ok(None)
            }
            "token_usage" => {
                if let Some(o) = d {
                    let raw = o.get("usage").filter(|u| u.is_object()).cloned().unwrap_or(parsed.clone());
                    if let Some(u) = trae_v3_tokens_of(&raw) {
                        self.usage = Some(u);
                    }
                }
                Ok(None)
            }
            "turn_completion" | "done" | "chat_done" => {
                self.done = true;
                if let Some(o) = d {
                    if let Some(tc) = o.get("task_completion") {
                        self.task_completed = Some(tc.as_bool().unwrap_or(false));
                    }
                    let fr_raw = o
                        .get("finish_reason")
                        .or_else(|| o.get("stop_reason"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_ascii_lowercase();
                    let mapped = match fr_raw.as_str() {
                        "end_turn" | "stop" => Some("stop"),
                        "tool_use" | "tool_calls" => Some("tool_calls"),
                        "max_tokens" | "length" => Some("length"),
                        "content_filter" => Some("content_filter"),
                        _ => None,
                    };
                    if let Some(m) = mapped {
                        self.finish_reason = Some(m.to_string());
                    }
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    fn delta_chunks(&self, delta: serde_json::Map<String, Value>) -> Vec<String> {
        if delta.is_empty() {
            return Vec::new();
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
        vec![format!("data: {chunk}\n\n")]
    }

    /// 结束当前流：校验 done / 有输出，吐出合并后的 tool_calls、usage、finish 与 [DONE]。
    pub fn finish_stream(&mut self) -> Result<Vec<String>, (i64, String)> {
        if !self.done {
            return Err((502, "Trae's agent task ended before its turn did".to_string()));
        }
        let out_calls = self.resolved_calls();
        if out_calls.is_empty() && !self.said_text {
            let msg = if self.task_completed == Some(false) {
                "Trae's agent task ended its turn unfinished, with nothing said"
            } else {
                "Trae's agent task answered nothing"
            };
            return Err((502, msg.to_string()));
        }
        self.sent_done = true;
        let mut chunks = Vec::new();
        if !out_calls.is_empty() {
            let mut delta_calls = Vec::new();
            for (i, c) in out_calls.iter().enumerate() {
                delta_calls.push(json!({
                    "index": i,
                    "id": c["id"],
                    "type": "function",
                    "function": { "name": c["function"]["name"], "arguments": c["function"]["arguments"] }
                }));
            }
            chunks.extend(self.delta_chunks({
                let mut m = serde_json::Map::new();
                m.insert("tool_calls".into(), Value::Array(delta_calls));
                m
            }));
        }
        let fr = if !out_calls.is_empty() && self.finish_reason.as_deref() != Some("length") {
            "tool_calls".to_string()
        } else {
            self.finish_reason.clone().unwrap_or_else(|| "stop".to_string())
        };
        let mut chunk = json!({
            "id": self.chat_id,
            "object": "chat.completion.chunk",
            "model": self.model,
            "choices": [{ "index": 0, "delta": {}, "finish_reason": fr }]
        });
        if let Some(u) = self.usage.as_ref() {
            chunk["usage"] = u.clone();
        }
        chunks.push(format!("data: {chunk}\n\n"));
        chunks.push("data: [DONE]\n\n".to_string());
        Ok(chunks)
    }

    fn resolved_calls(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for c in &self.calls {
            let merged = merge_v3_args(&c.pieces);
            let (name, args) = unwrap_v3_call(&c.name, merged, &self.declared_tools);
            if name.is_empty() {
                continue;
            }
            let args_s = args.to_string();
            out.push(json!({
                "id": c.id,
                "type": "function",
                "function": { "name": name, "arguments": args_s }
            }));
        }
        out
    }

    pub fn into_completion_json(self) -> Result<Value, (i64, String)> {
        if !self.done {
            return Err((502, "Trae's agent task ended before its turn did".to_string()));
        }
        let out_calls = self.resolved_calls();
        if out_calls.is_empty() && !self.said_text {
            let msg = if self.task_completed == Some(false) {
                "Trae's agent task ended its turn unfinished, with nothing said"
            } else {
                "Trae's agent task answered nothing"
            };
            return Err((502, msg.to_string()));
        }
        let mut msg = json!({
            "role": "assistant",
            "content": if self.text_acc.is_empty() && !out_calls.is_empty() { Value::Null } else { Value::String(self.text_acc.clone()) }
        });
        if !self.reasoning_acc.is_empty() {
            msg["reasoning_content"] = json!(self.reasoning_acc);
        }
        if !out_calls.is_empty() {
            msg["tool_calls"] = Value::Array(out_calls.clone());
        }
        let fr = if !out_calls.is_empty() && self.finish_reason.as_deref() != Some("length") {
            "tool_calls".to_string()
        } else {
            self.finish_reason.unwrap_or_else(|| "stop".to_string())
        };
        let mut out = json!({
            "id": self.chat_id,
            "object": "chat.completion",
            "model": self.model,
            "choices": [{ "index": 0, "message": msg, "finish_reason": fr }],
        });
        if let Some(u) = self.usage {
            out["usage"] = u;
        }
        Ok(out)
    }
}

fn str_field(o: &serde_json::Map<String, Value>, keys: &[&str]) -> String {
    for k in keys {
        if let Some(v) = o.get(*k) {
            if v.is_string() {
                return v.as_str().unwrap_or("").trim().to_string();
            }
            if v.is_number() {
                return v.to_string();
            }
        }
    }
    String::new()
}

/// v0.2.575：非负浮点计数转 u64 的饱和守卫（供 `num_field` 使用）。
/// 算式：`!n.is_finite() || n <= 0.0` → 0（NaN / ±Inf / 负数 / 零，等价旧写法
/// `n.is_finite() && n > 0.0` 未通过时继续尝试下一个键）；
/// `n >= u64::MAX as f64`（含超大有限值，如 1e20、f64::MAX）→ u64::MAX（旧写法 `as u64`
/// 的溢出饱和依赖平台，这里显式归一，参照 `ops_ext::oidc_exp_unix` v541 口径）；
/// 其余正向有限值仍按旧写法 `n as u64` 截断，常规输入逐位一致。
fn v575_token_count_sat(n: f64) -> u64 {
    if !n.is_finite() || n <= 0.0 {
        0
    } else if n >= (u64::MAX as f64) {
        u64::MAX
    } else {
        n as u64
    }
}

/// v0.2.575：先取 `as_u64` 整数字段（含 u64::MAX 逐位不变）；否则用 `v575_token_count_sat`
/// 归一 f64 字段。回落：负数 / 0 / NaN / ±Inf 得 0，与旧写法「跳过继续找下一个键」一致
/// （该键无效时仍遍历后续 keys）；全部未命中返回 0。
fn num_field(o: &serde_json::Map<String, Value>, keys: &[&str]) -> u64 {
    for k in keys {
        if let Some(v) = o.get(*k) {
            if let Some(n) = v.as_u64() {
                return n;
            }
            if let Some(n) = v.as_f64() {
                // 仅有限正数采纳（与旧写法 `n.is_finite() && n > 0.0` 同条件）；
                // 0 < n < 1 截断为 0 仍立即返回 0（不跳下一个键），保持旧行为。
                if n.is_finite() && n > 0.0 {
                    return v575_token_count_sat(n);
                }
            }
        }
    }
    0
}

/// Trae v3 的 token_usage → OpenAI usage（prompt/completion/total + 缓存命中详情）。
fn trae_v3_tokens_of(u: &Value) -> Option<Value> {
    let o = u.as_object()?;
    let p = num_field(o, &["prompt_tokens", "input_tokens", "promptTokens", "inputTokens"]);
    let c = num_field(o, &["completion_tokens", "output_tokens", "completionTokens", "outputTokens"]);
    if p == 0 && c == 0 {
        return None;
    }
    let total = num_field(o, &["total_tokens", "totalTokens"]);
    let mut out = json!({
        "prompt_tokens": p,
        "completion_tokens": c,
        // v0.2.543：缺省 total 时用饱和加，防止极端 u64 输入在 debug 下 panic / release 回绕。
        "total_tokens": if total > 0 { total } else { p.saturating_add(c) },
    });
    let details = o.get("prompt_tokens_details").and_then(Value::as_object);
    let read = [
        details.and_then(|d| d.get("cached_tokens")).and_then(Value::as_u64).unwrap_or(0),
        o.get("prompt_cache_hit_tokens").and_then(Value::as_u64).unwrap_or(0),
        o.get("cached_tokens").and_then(Value::as_u64).unwrap_or(0),
    ]
    .into_iter()
    .max()
    .unwrap_or(0);
    let write = details.and_then(|d| d.get("cache_write_tokens")).and_then(Value::as_u64).unwrap_or(0);
    if read > 0 || write > 0 {
        let mut pd = serde_json::Map::new();
        pd.insert("cached_tokens".into(), json!(read));
        if write > 0 {
            pd.insert("cache_write_tokens".into(), json!(write));
        }
        out["prompt_tokens_details"] = Value::Object(pd);
    }
    Some(out)
}

/// tool_call 参数碎片合并：字符串键取“完整前缀或续片”，非字符串键整值覆盖。
fn merge_v3_args(pieces: &[Value]) -> Value {
    let mut order: Vec<String> = Vec::new();
    let mut strs: HashMap<String, String> = HashMap::new();
    let mut raws: HashMap<String, Value> = HashMap::new();
    let visit = |o: &serde_json::Map<String, Value>, order: &mut Vec<String>, strs: &mut HashMap<String, String>, raws: &mut HashMap<String, Value>| {
        for (k, v) in o {
            if !order.contains(k) {
                order.push(k.clone());
            }
            if let Some(s) = v.as_str() {
                if s.is_empty() {
                    continue;
                }
                let cur = strs.get(k).cloned().unwrap_or_default();
                let merged = if !cur.is_empty() && s.starts_with(cur.as_str()) { s.to_string() } else { format!("{cur}{s}") };
                strs.insert(k.clone(), merged);
                // v0.2.543：同一 key 最新值类型胜出，字符串覆盖旧的原始值，避免旧类型残留。
                raws.remove(k);
            } else {
                raws.insert(k.clone(), v.clone());
                // v0.2.543：非字符串整值覆盖，清掉同 key 之前累积的字符串碎片。
                strs.remove(k);
            }
        }
    };
    for p in pieces {
        let parsed;
        let o = match p {
            Value::String(s) => match serde_json::from_str::<Value>(s) {
                Ok(Value::Object(o)) => { parsed = Value::Object(o.clone()); parsed.as_object().unwrap() }
                _ => continue,
            },
            Value::Object(o) => o,
            _ => continue,
        };
        visit(o, &mut order, &mut strs, &mut raws);
    }
    let mut out = serde_json::Map::new();
    for k in order {
        if let Some(s) = strs.get(&k) {
            out.insert(k, Value::String(s.clone()));
        } else if let Some(v) = raws.get(&k) {
            out.insert(k, v.clone());
        }
    }
    Value::Object(out)
}

/// `run_mcp {server_name, tool_name, args}` → 内层真实工具名（去掉 `client_` 前缀）
/// 与参数对象。
fn unwrap_v3_call(name: &str, args: Value, declared: &[String]) -> (String, Value) {
    let empty_args = if args.is_object() { args.clone() } else { json!({}) };
    if name != "run_mcp" || !args.is_object() {
        return (name.to_string(), empty_args);
    }
    let mut inner = args
        .get("tool_name")
        .or_else(|| args.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if inner.is_empty() {
        return (name.to_string(), args);
    }
    if !declared.iter().any(|d| d == &inner) && inner.starts_with("client_") {
        let stripped = inner.trim_start_matches("client_").to_string();
        if declared.iter().any(|d| d == &stripped) {
            inner = stripped;
        }
    }
    let mut a = args.get("args").or_else(|| args.get("arguments")).cloned().unwrap_or_else(|| json!({}));
    if let Value::String(s) = &a {
        a = match serde_json::from_str::<Value>(s) {
            Ok(v @ Value::Object(_)) => v,
            _ => json!({ "arguments": s }),
        };
    }
    if !a.is_object() {
        a = json!({});
    }
    (inner, a)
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

    // ---- §4.420：trae_auth.rs 三个纯测试直测 tc 信封向量/derive_keys/random_hex/PKCE、url 编解码与 OAuth URL/host 白名单、exchange/model config、prepare 请求 ID/头/SSE 解码器边角 ----
    #[test]
    fn tc_decrypt_vectors_derive_keys_random_hex_and_pkce_edges() {
        let pub_vec = "dGMFEAAAERERERERERERERERERERERERERERERERERERERERERHVvtzyuNVIw5eqXsiQycCxiubQR+CITZAEjctPGrdzYmUi1maIMGxPwn+rlyhh/m3JCQXsGFr3VZuuUNFNsWCN5/GqmrWMFv3gocxYMNFQiA==";
        let prv_vec = "dGMFEAAAERERERERERERERERERERERERERERERERERERERERERFK4mYeesJ8tE5sNa1fh7Rd8ThZhSA6U43cbmtETj5rLPRc9rLDVI9PKT4ZxWs14cj1CndbVpKAKzy4XWwUVVORfXdmj0gaMav9uWoHbua4tQ==";
        assert_eq!(
            tc_decrypt(&format!("  {pub_vec}\n"), false).unwrap(),
            "{\"token\":\"abc\"}"
        );
        assert_eq!(tc_decrypt(prv_vec, true).unwrap(), "hello 世界");
        assert!(tc_decrypt(pub_vec, true).is_err(), "wrong mode must fail");
        assert!(tc_decrypt(prv_vec, false).is_err(), "wrong mode must fail");

        let bad_tag = "dGMFEAAAERERERERERERERERERERERERERERERERERERERERERHPEOOSvavqJMKkDzeItELerLEiB2b1vCZW7AOaiS1n0XoLTHd0xwWMc0TA53Ve12CACdIVAbBGv7FAjRw9WSloGHQ8SP5jj0/+GOrgZaxPFA==";
        assert!(tc_decrypt(bad_tag, false)
            .unwrap_err()
            .contains("完整性校验失败"));

        let short = "dGMFEAAAAAAAAAAAAAAAAA==";
        assert!(tc_decrypt(short, false)
            .unwrap_err()
            .starts_with("tc 信封长度异常"));

        let wrong_magic =
            "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
        assert!(tc_decrypt(wrong_magic, false)
            .unwrap_err()
            .contains("magic 不匹配"));
        assert!(tc_decrypt("!!!notbase64", false)
            .unwrap_err()
            .contains("base64 解码失败"));

        let short_plain = "dGMFEAAAERERERERERERERERERERERERERERERERERERERERERF2YZ2tlPra7/qx/DPjL2WGMdubaac9CtN0C4GxLffPYwuwZHZ8aVOR+T9NCwG8P43xu9Lm4n5GO7ZUtlBs088Bq0hen+ckxncnAOPjRi7xEQ==";
        assert_eq!(
            tc_decrypt(short_plain, false).unwrap_err(),
            "tc 解密后明文过短"
        );

        let bad_pad = "dGMFEAAAEREREREREREREREREREREREREREREREREREREREREREAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
        assert!(tc_decrypt(bad_pad, false)
            .unwrap_err()
            .contains("AES-128-CBC 解密失败"));

        let pub_pepper: [u8; 64] = std::array::from_fn(|i| WOE_T[i] ^ VOE_T[i]);
        let prv_pepper: [u8; 64] = std::array::from_fn(|i| JOE_T[i] ^ HOE_T[i]);
        assert_eq!(&pub_pepper[..6], &[77u8, 212, 194, 230, 184, 49]);
        assert_eq!(&prv_pepper[..6], &[73u8, 12, 194, 18, 146, 176]);
        assert_eq!(TC_HEADER, [116u8, 99, 5, 16, 0, 0], "tc header constant");
        assert_eq!(RANDOM_LEN, 32);
        assert_eq!(HEADER_LEN, 6);
        assert_eq!(SHA512_LEN, 64);

        let hex = |b: &[u8]| -> String { b.iter().map(|x| format!("{x:02x}")).collect() };
        assert_eq!(
            hex(&sha512_bytes(b"abc")),
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
        );
        assert_eq!(
            hex(&sha512_bytes(b"")),
            "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e"
        );
        let rnd = [0x11u8; 32];
        let (pk, piv) = derive_keys(&rnd, &pub_pepper);
        assert_eq!(hex(&pk), "e9dbd977a2078717b9595926097e8a40");
        assert_eq!(hex(&piv), "97a7204c49eaf2345ec8417c49c991de");
        let (sk, siv) = derive_keys(&rnd, &prv_pepper);
        assert_eq!(hex(&sk), "3724dbaff5a5aac6f83eb9323d9f04da");
        assert_eq!(hex(&siv), "7d9bba5bb1544740f057da23e2335efb");
        assert_ne!(pk, sk);

        assert_eq!(random_hex(0), "");
        for n in [1usize, 2, 7, 16, 32, 33, 64] {
            let h = random_hex(n);
            assert_eq!(h.len(), n, "len {n}");
            assert!(h
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        }
        assert_ne!(random_hex(32), random_hex(32));

        assert_eq!(
            build_pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(
            build_pkce_challenge("abc"),
            "ungWv48Bz-pBQUDeXa4iI7ADYaOWF3qctBD_YfIAFa0"
        );
        assert_eq!(
            build_pkce_challenge(""),
            "47DEQpj8HBSa-_TImW-5JCeuQeRkm5NMpJWZG3hSuFU"
        );
    }

    #[test]
    fn url_helpers_oauth_url_host_exchange_and_model_edges() {
        assert_eq!(url_encode("AZaz09-_.~"), "AZaz09-_.~");
        assert_eq!(url_encode("a/b?c=d&e f+g"), "a%2Fb%3Fc%3Dd%26e%20f%2Bg");
        assert_eq!(url_encode("中"), "%E4%B8%AD");
        assert_eq!(url_encode(""), "");

        assert_eq!(url_decode("a%20b+c"), "a b c");
        assert_eq!(url_decode("%ZZ"), "%ZZ");
        assert_eq!(url_decode("100%"), "100%");
        assert_eq!(url_decode("a%2"), "a%2");
        assert_eq!(url_decode("x%2By"), "x+y");
        assert_eq!(url_decode("%E4%B8%AD"), "中");
        assert_eq!(url_decode("%2b"), "+");
        assert_eq!(url_decode("+%2B"), " +");
        assert_eq!(url_decode("%25"), "%");
        assert_eq!(url_decode("%41%42"), "AB");
        assert_eq!(url_decode(""), "");
        assert_eq!(url_decode("%"), "%");

        let q = parse_query_params(
            "http://127.0.0.1:17388/cb?code=ab%20c&state=xyz&flag&empty=&a=1&a=2#frag=9",
        );
        assert_eq!(q.get("code").map(String::as_str), Some("ab c"));
        assert_eq!(q.get("state").map(String::as_str), Some("xyz"));
        assert_eq!(q.get("flag").map(String::as_str), Some(""));
        assert_eq!(q.get("empty").map(String::as_str), Some(""));
        assert_eq!(q.get("a").map(String::as_str), Some("2"));
        assert!(!q.contains_key("frag"));
        assert_eq!(q.len(), 5);

        let bare = parse_query_params("x=1&x=2&+k+=+v+&=skip&noval&nk=%E4%B8%AD");
        assert_eq!(bare.get("x").map(String::as_str), Some("2"));
        assert_eq!(bare.get(" k ").map(String::as_str), Some(" v "));
        assert_eq!(bare.get("nk").map(String::as_str), Some("中"));
        assert_eq!(bare.get("noval").map(String::as_str), Some(""));
        assert!(!bare.contains_key(""));
        assert_eq!(bare.len(), 4);
        let lead = parse_query_params("?k=v&z=1");
        assert_eq!(lead.get("k").map(String::as_str), Some("v"));
        assert_eq!(lead.get("z").map(String::as_str), Some("1"));
        assert!(parse_query_params("").is_empty());
        assert!(
            parse_query_params("??a=1").is_empty(),
            "second ? is content before first ?"
        );
        let frag_only = parse_query_params("a=1#b=2");
        assert_eq!(frag_only.len(), 1);
        assert_eq!(frag_only.get("a").map(String::as_str), Some("1"));

        let cred = DeviceCredential {
            device_id: "123456789012345".to_string(),
            private_key_pem: String::new(),
            machine_id: "mach-abc".to_string(),
            app_version: "0.1.50".to_string(),
            source_app: "test".to_string(),
        };
        let (url, state, verifier, redirect) = build_trae_oauth_url(&cred, 9999);
        assert_eq!(redirect, "http://127.0.0.1:9999/authorize");
        assert_eq!(state.len(), 32);
        assert!(state
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert_eq!(verifier.len(), 64);
        assert!(verifier
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert!(url.starts_with("https://www.trae.cn/authorization?login_version=1&auth_from=trae&login_channel=native_ide&plugin_version=1.0.32049&auth_type=local&client_id=ono9krqynydwx5&redirect=0&login_trace_id="));
        let up = parse_query_params(&url);
        assert_eq!(
            up.get("login_trace_id").map(String::as_str),
            Some(state.as_str())
        );
        assert_eq!(
            up.get("auth_callback_url").map(String::as_str),
            Some("http://127.0.0.1:9999/authorize")
        );
        assert_eq!(up.get("machine_id").map(String::as_str), Some("mach-abc"));
        assert_eq!(
            up.get("device_id").map(String::as_str),
            Some("123456789012345")
        );
        assert_eq!(
            up.get("x_device_id").map(String::as_str),
            Some("123456789012345")
        );
        assert_eq!(up.get("x_machine_id").map(String::as_str), Some("mach-abc"));
        assert_eq!(up.get("x_device_brand").map(String::as_str), Some("PC"));
        assert_eq!(up.get("x_device_type").map(String::as_str), Some("windows"));
        assert_eq!(up.get("x_os_version").map(String::as_str), Some("Windows"));
        assert_eq!(up.get("x_env").map(String::as_str), Some(""));
        assert_eq!(
            up.get("x_app_version").map(String::as_str),
            Some("1.0.29684")
        );
        assert_eq!(up.get("x_app_type").map(String::as_str), Some("stable"));
        let challenge = build_pkce_challenge(&verifier);
        assert_eq!(
            up.get("code_challenge").map(String::as_str),
            Some(challenge.as_str())
        );
        assert_eq!(
            up.get("code_challenge_method").map(String::as_str),
            Some("S256")
        );
        assert_eq!(up.get("channel_name").map(String::as_str), Some("common"));
        assert!(url.contains("auth_callback_url=http%3A%2F%2F127.0.0.1%3A9999%2Fauthorize"));
        let (url2, state2, verifier2, _) = build_trae_oauth_url(&cred, 9999);
        assert_ne!(url, url2);
        assert_ne!(state, state2);
        assert_ne!(verifier, verifier2);

        assert_eq!(
            validate_exchange_host("api.trae.com.cn").unwrap(),
            "https://api.trae.com.cn"
        );
        assert_eq!(
            validate_exchange_host("https://api.trae.cn/").unwrap(),
            "https://api.trae.cn"
        );
        assert_eq!(
            validate_exchange_host("HTTPS://API.TRAE.COM/path?q=1").unwrap(),
            "https://api.trae.com"
        );
        assert_eq!(
            validate_exchange_host("https://user:pass@api.trae.cn:443/x").unwrap(),
            "https://api.trae.cn"
        );
        assert_eq!(
            validate_exchange_host("api.trae.com:8443").unwrap(),
            "https://api.trae.com"
        );
        assert_eq!(
            validate_exchange_host("evil.com").unwrap_err(),
            "回调 host 不在 Trae 官方白名单内: evil.com"
        );
        assert!(validate_exchange_host("api.trae.com.evil.com")
            .unwrap_err()
            .contains("api.trae.com.evil.com"));
        assert!(validate_exchange_host("")
            .unwrap_err()
            .contains("不在 Trae 官方白名单内: "));
        assert_eq!(
            EXCHANGE_HOST_ALLOWLIST,
            ["api.trae.com.cn", "api.trae.cn", "api.trae.com"]
        );
        assert_eq!(TRAE_OAUTH_CLIENT_ID, "ono9krqynydwx5");
        assert_eq!(TRAE_APP_ID, "6eefa01c-1036-4c7e-9ca5-d891f63bfcd8");
        assert_eq!(TRAE_OAUTH_LOOPBACK_PORT, 17388);
        assert_eq!(TRAE_AGENT_HOST, "https://trae-api-cn.mchost.guru");
        assert_eq!(TRAE_EP_LLM_CHAT, "/api/agent/v3/llm_utils_chat");
        assert_eq!(TRAE_IDE_VERSION, "0.1.50");
        assert_eq!(TRAE_IDE_VERSION_CODE, "20260811");
        assert_eq!(
            TRAE_EXCHANGE_COM_URL,
            "https://api.trae.com.cn/cloudide/api/v3/trae/oauth/ExchangeToken"
        );
        assert_eq!(
            TRAE_EXCHANGE_NEW_URL,
            "https://api.trae.com.cn/trae/api/v3/oauth/ExchangeToken"
        );
        assert_eq!(TRAE_PLATFORM_CODE, 10);

        assert_eq!(
            find_string_ci(&json!({"TOKEN": " t "}), &["token"]),
            Some("t".to_string())
        );
        assert_eq!(
            find_string_ci(
                &json!({"token": "  ", "nested": {"accessToken": " a "}}),
                &["token", "accessToken"]
            ),
            Some("a".to_string())
        );
        assert_eq!(
            find_string_ci(&json!([1, {"x": " v "}]), &["X"]),
            Some("v".to_string())
        );
        assert_eq!(
            find_string_ci(
                &json!({"access_token": "a", "Token": "t", "AccessToken": "b"}),
                &["Token", "AccessToken", "access_token"]
            ),
            Some("t".to_string())
        );
        assert_eq!(
            find_string_ci(
                &json!({"Token": 7, "accessToken": "b"}),
                &["Token", "accessToken"]
            ),
            Some("b".to_string())
        );
        assert_eq!(
            find_string_ci(
                &json!({"nested": {"Token": "n"}, "accessToken": "b"}),
                &["Token", "accessToken"]
            ),
            Some("b".to_string())
        );
        assert_eq!(find_string_ci(&json!("s"), &["a"]), None);
        assert_eq!(find_string_ci(&json!(null), &["a"]), None);
        assert_eq!(find_string_ci(&json!([]), &["a"]), None);
        assert_eq!(find_string_ci(&json!({"a": "x"}), &[]), None);

        let r1 = extract_exchange_result(&json!({
            "Result": {"Token": "tok", "RefreshToken": "rt", "UserID": "u9", "UserName": "Nick"}
        }))
        .unwrap();
        assert_eq!(
            r1,
            (
                "Cloud-IDE-JWT tok".to_string(),
                Some("rt".to_string()),
                Some("u9".to_string()),
                "Nick".to_string()
            )
        );
        let r2 =
            extract_exchange_result(&json!({"Result": {"Token": "Cloud-IDE-JWT abc"}})).unwrap();
        assert_eq!(r2.0, "Cloud-IDE-JWT abc");
        assert_eq!(r2.1, None);
        assert_eq!(r2.2, None);
        assert_eq!(r2.3, "Trae SOLO");
        let r3 = extract_exchange_result(&json!({
            "access_token": " a ", "refresh_token": "r", "user_id": "u", "Name": "N"
        }))
        .unwrap();
        assert_eq!(
            r3,
            (
                "Cloud-IDE-JWT a".to_string(),
                Some("r".to_string()),
                Some("u".to_string()),
                "N".to_string()
            )
        );
        let r4 = extract_exchange_result(
            &json!({"Result": {"Token": "t", "userId": "u7", "UserName": "  "}}),
        )
        .unwrap();
        assert_eq!(r4.2.as_deref(), Some("u7"));
        assert_eq!(r4.3, "u7");
        let r5 = extract_exchange_result(&json!({"Result": {"Data": {"Token": "deep"}}})).unwrap();
        assert_eq!(r5.0, "Cloud-IDE-JWT deep");
        let r6 = extract_exchange_result(&json!({"Result": {"Token": 7, "UserName": "x"}}));
        assert!(r6.unwrap_err().contains("Trae 响应未包含 Token"));
        let r7 = extract_exchange_result(&json!({"Result": {"uid": "u", "Token": "t"}})).unwrap();
        assert_eq!(r7.2, None);
        assert_eq!(r7.3, "Trae SOLO");

        let model_cases: &[(&str, &str, &str, &str)] = &[
            (
                "doubao-seed-evolving",
                "Doubao-Seed-Evolving",
                "Doubao-Seed-Evolving__dev",
                "solo_work_lite",
            ),
            (
                "doubao-seed-2.1-pro",
                "Doubao-Seed-2.1-Pro",
                "Doubao-Seed-2.1-Pro__dev",
                "solo_work_lite",
            ),
            (
                "seed-code-pro-0430",
                "Doubao-Seed-2.1-Pro",
                "Doubao-Seed-2.1-Pro__dev",
                "solo_work_lite",
            ),
            (
                "doubao-seed-2.1-turbo",
                "Doubao-Seed-2.1-Turbo",
                "Doubao-Seed-2.1-Turbo__dev",
                "solo_work_lite",
            ),
            (
                "doubao-seed-code",
                "Doubao-Seed-Code",
                "Doubao-Seed-Code__dev",
                "solo_work_lite",
            ),
            (
                "glm-5.3-flash",
                "glm-5.3-flash",
                "glm-5.3-flash__dev",
                "solo_work_lite",
            ),
            (
                "qwen3.8-flash",
                "qwen3.8-flash",
                "qwen3.8-flash__dev",
                "solo_work_lite",
            ),
            ("glm-5.2", "glm-5.2", "glm-5.2__dev", "solo_work_lite"),
            ("glm-5.3", "glm-5.3", "glm-5.3__dev", "solo_work_lite"),
            ("glm-5", "glm-5", "glm-5__dev", "solo_work_lite"),
            (
                "glm-5-turbo",
                "glm-5-turbo",
                "glm-5-turbo__dev",
                "solo_work_lite",
            ),
            (
                "deepseek-v4.1-flash",
                "deepseek-v4.1-flash",
                "deepseek-v4.1-flash__dev",
                "solo_agent",
            ),
            (
                "deepseek-v4-flash",
                "DeepSeek-V4-Flash",
                "deepseek_v4_flash__dev",
                "solo_work_lite",
            ),
            (
                "deepseek-v4-flash-official",
                "DeepSeek-V4-Flash-Official",
                "DeepSeek-V4-Flash-Official__dev",
                "solo_work_lite",
            ),
            (
                "deepseek-v4-pro",
                "DeepSeek-V4-Pro",
                "deepseek_v4_pro__dev",
                "solo_work_lite",
            ),
            (
                "deepseek-v4-pro-official",
                "DeepSeek-V4-Pro-Official",
                "DeepSeek-V4-Pro-Official__dev",
                "solo_work_lite",
            ),
            ("kimi-k2.6", "kimi-k2.6", "kimi-k2.6__dev", "solo_work_lite"),
            (
                "kimi-k2.7-code",
                "kimi-k2.7-code",
                "kimi-k2.7-code__dev",
                "solo_work_lite",
            ),
            (
                "kimi-k2.8-preview",
                "kimi-k2.8-preview",
                "kimi-k2.8-preview__dev",
                "solo_work_lite",
            ),
            ("kimi-k3", "kimi-k3", "kimi-k3__dev", "solo_work_lite"),
            (
                "minimax-m3",
                "minimax-m3",
                "minimax-m3__dev",
                "solo_work_lite",
            ),
            ("qwen3.8-max", "qwen3.8", "qwen3.8__dev", "solo_work_lite"),
            (
                "qwen-3.7-plus",
                "qwen-3.7-plus",
                "qwen-3.7-plus__dev",
                "solo_work_lite",
            ),
            (
                "trae/DeepSeek-V4-Pro-max",
                "DeepSeek-V4-Pro",
                "deepseek_v4_pro__dev",
                "solo_work_lite",
            ),
            (
                "  glm-5.3-max ",
                "glm-5.3",
                "glm-5.3__dev",
                "solo_work_lite",
            ),
            (
                "  GLM-5.3-MAX ",
                "GLM-5.3-MAX",
                "GLM-5.3-MAX__dev",
                "solo_work_lite",
            ),
            (
                "Unknown-Model",
                "Unknown-Model",
                "Unknown-Model__dev",
                "solo_work_lite",
            ),
            ("trae/Foo-max", "Foo", "Foo__dev", "solo_work_lite"),
            ("", "", "__dev", "solo_work_lite"),
        ];
        for (input, want_disp, want_name, want_fn) in model_cases {
            assert_eq!(
                trae_model_config(input),
                (want_disp.to_string(), want_name.to_string(), *want_fn),
                "{input}"
            );
        }
        assert_eq!(
            trae_builtin_models(),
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
        );
    }

    #[test]
    fn prepare_trae_request_ids_headers_and_sse_decoder_edges() {
        let cred = DeviceCredential {
            device_id: "dev123".to_string(),
            private_key_pem: String::new(),
            machine_id: "mach456".to_string(),
            app_version: "0.1.50".to_string(),
            source_app: "test".to_string(),
        };

        let body = json!({
            "model": "trae/DeepSeek-V4-Pro-max",
            "messages": [{"role": "user", "content": "hi"}],
            "stream": false,
            "max_tokens": 0,
            "max_completion_tokens": 321,
            "tools": [{"type": "function", "function": {"name": "get_weather", "description": "d", "parameters": {"type": "object"}}}],
            "tool_choice": "auto"
        });
        let body_before = body.clone();
        let (headers, out, rev) =
            prepare_trae_chat_request_ext(&body, "jwt-xyz", "u1", &cred, 0, false, false);
        assert_eq!(body, body_before, "input must not be mutated");
        assert!(rev.is_empty());
        assert_eq!(
            headers.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
            vec![
                "content-type",
                "user-agent",
                "x-ide-token",
                "x-app-id",
                "x-app-version",
                "x-app-version-code",
                "x-ide-version",
                "x-ide-version-code",
                "x-ide-version-type",
                "x-device-type",
                "x-device-id",
                "x-machine-id",
                "request-traffic-type",
                "package-type",
                "x-lgw-req-sdk-type",
                "x-lscbd-aid",
                "x-lscbd-platform",
                "x-ss-dp",
                "referer"
            ]
        );
        let hm: std::collections::HashMap<&str, &str> =
            headers.iter().map(|(k, v)| (*k, v.as_str())).collect();
        assert_eq!(hm["content-type"], "application/json");
        assert_eq!(hm["user-agent"], "TraeClient/TTNet");
        assert_eq!(hm["x-ide-token"], "jwt-xyz");
        assert_eq!(hm["x-app-id"], "6eefa01c-1036-4c7e-9ca5-d891f63bfcd8");
        assert_eq!(hm["x-app-version"], "default");
        assert_eq!(hm["x-app-version-code"], "20260811");
        assert_eq!(hm["x-ide-version"], "0.1.50");
        assert_eq!(hm["x-ide-version-code"], "20260811");
        assert_eq!(hm["x-ide-version-type"], "stable");
        assert_eq!(hm["x-device-type"], "windows");
        assert_eq!(hm["x-device-id"], "dev123");
        assert_eq!(hm["x-machine-id"], "mach456");
        assert_eq!(hm["request-traffic-type"], "prod");
        assert_eq!(hm["package-type"], "stable_cn");
        assert_eq!(hm["x-lgw-req-sdk-type"], "3");
        assert_eq!(hm["x-lscbd-aid"], "787976");
        assert_eq!(hm["x-lscbd-platform"], "windows");
        assert_eq!(hm["x-ss-dp"], "787976");
        assert_eq!(hm["referer"], "https://trae-api-cn.mchost.guru/");
        assert_eq!(headers.len(), 19);

        assert_eq!(out["model"], "DeepSeek-V4-Pro-max");
        assert_eq!(out["config_name"], "DeepSeek-V4-Pro");
        assert_eq!(out["model_name"], "deepseek_v4_pro__dev");
        assert_eq!(out["function"], "solo_work_lite");
        assert_eq!(out["stream"].as_bool(), Some(true));
        assert_eq!(out["max_tokens"], 4096);
        assert_eq!(
            out["conversation_id"],
            "42e836a7-7e21-b617-b752-7b60d0a7d254"
        );
        assert_eq!(out["user_id"], "u1");
        assert_eq!(out["session_id"], "53ab46b0-ee88-b9b4-fb5c-b23936ca1b73");
        assert_eq!(out["device_id"], "dev123");
        assert_eq!(out["machine_id"], "mach456");
        assert_eq!(out["project_id"], "88627e72-ee9a-eace-5072-94c140a03eef");
        assert_eq!(out["workspace_id"], "e04cdd");
        assert_eq!(out["prompt_max_tokens"], 168000);
        assert_eq!(out["mode"], "FunctionCall");
        assert_eq!(out["ide_version"], "0.1.50");
        assert_eq!(out["ide_version_code"], "20260811");
        assert_eq!(out["app_id"], "6eefa01c-1036-4c7e-9ca5-d891f63bfcd8");
        assert_eq!(out["package_type"], "stable_cn");
        assert_eq!(out["is_max_mode"].as_bool(), Some(true));
        assert_eq!(
            out["messages"][0]["content"],
            json!([{"type": "text", "text": "hi"}])
        );

        let body2 = json!({
            "messages": [{"role": "system", "content": "sys"}, {"role": "user", "content": "yo"}],
            "max_completion_tokens": 321,
            "session_id": "sess-1",
            "user": "ignored"
        });
        let (_, out2) = prepare_trae_chat_request(&body2, "j", "u1", &cred);
        assert_eq!(out2["model"], "deepseek-v4-flash");
        assert_eq!(out2["config_name"], "DeepSeek-V4-Flash");
        assert_eq!(out2["model_name"], "deepseek_v4_flash__dev");
        assert_eq!(out2["max_tokens"], 321);
        assert_eq!(out2["conversation_id"], "sess-1");
        assert_eq!(out2["session_id"], "b15c7891-a919-e9ab-c089-dfe96d0e09e7");
        assert_eq!(out2["project_id"], "59504a62-7bc5-4140-f253-d0f70afac9a4");
        assert!(out2.get("is_max_mode").is_none());
        assert_eq!(
            out2["messages"][0]["content"],
            json!([{"type": "text", "text": "sys"}])
        );

        let (_, out3) = prepare_trae_chat_request(&json!([1, 2, 3]), "j", "u1", &cred);
        assert_eq!(out3["model"], "deepseek-v4-flash");
        assert_eq!(
            out3["conversation_id"],
            "62e98d5e-305d-eff6-7018-d28507557968"
        );
        assert_eq!(out3["session_id"], "6d19a58c-66a7-d274-3509-2291a6e81670");
        assert_eq!(out3["project_id"], "fe9134bf-3213-6185-f693-662c6fc1f4bb");
        assert!(out3.get("messages").is_none());
        assert_eq!(out3["max_tokens"], 4096);

        let body4 = json!({
            "model": "deepseek-v4-flash",
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": "ok", "tool_calls": [{"id": "t1", "type": "function", "function": {"name": "f", "arguments": "{}"}}]}
            ],
            "max_tokens": 7
        });
        let (_, out4) = prepare_trae_chat_request(&body4, "j", "u1", &cred);
        assert_eq!(out4["max_tokens"], 7);
        assert_eq!(
            out4["messages"][1]["content"],
            json!([{"type": "text", "text": "ok"}])
        );
        assert!(out4["messages"][1]["tool_calls"][0]
            .get("function")
            .is_none());
        assert_eq!(
            out4["messages"][1]["tool_calls"][0]["function_call"]["name"],
            "f"
        );
        assert_eq!(
            out4["messages"][1]["tool_calls"][0]["function_call"]["arguments"],
            "{}"
        );

        let dec0 = TraeSseDecoder::new("m1");
        let full0 = dec0.into_completion_json();
        assert_eq!(full0["object"], "chat.completion");
        assert_eq!(full0["model"], "m1");
        assert_eq!(full0["choices"][0]["message"]["role"], "assistant");
        assert_eq!(full0["choices"][0]["message"]["content"], "");
        assert!(full0["choices"][0]["message"]
            .get("reasoning_content")
            .is_none());
        assert!(full0["choices"][0]["message"].get("tool_calls").is_none());
        assert_eq!(full0["choices"][0]["finish_reason"], "stop");
        assert!(full0.get("usage").is_none());
        let id0 = full0["id"].as_str().unwrap();
        assert!(id0.starts_with("chatcmpl-trae-"));
        assert_eq!(id0.len(), "chatcmpl-trae-".len() + 16);

        let parse = |s: &str| -> Value {
            let t = s
                .strip_prefix("data: ")
                .unwrap()
                .strip_suffix("\n\n")
                .unwrap();
            serde_json::from_str(t).unwrap()
        };

        let mut dec = TraeSseDecoder::new("m2");
        let raw = "event: output\r\ndata: {\"response\":\"A\"}\r\n\r\nevent: thought\ndata: {\"thought\":\"T\",\"reasoning_content\":\"R\"}\n\nevent: token_usage\ndata: {\"prompt_tokens\":3,\"completion_tokens\":4}\n\nevent: weird\ndata: {\"x\":1}\n\nevent: output\ndata: not-json\n\n";
        let chunks = dec.feed_lines(raw).unwrap();
        assert_eq!(chunks.len(), 2);
        let c0 = parse(&chunks[0]);
        assert_eq!(c0["object"], "chat.completion.chunk");
        assert_eq!(c0["choices"][0]["index"], 0);
        assert_eq!(c0["choices"][0]["delta"]["content"], "A");
        assert!(c0["choices"][0]["delta"].get("reasoning_content").is_none());
        assert_eq!(c0["choices"][0]["finish_reason"], Value::Null);
        let c1 = parse(&chunks[1]);
        assert_eq!(c1["choices"][0]["delta"]["content"], "T");
        assert_eq!(c1["choices"][0]["delta"]["reasoning_content"], "R");
        assert!(dec.usage.is_some());

        let tc_chunks = dec
            .feed_lines(
                "event: output\ndata: {\"response\":\"\",\"tool_calls\":[{\"index\":1,\"id\":\"call_b\",\"function_call\":{\"name\":\"fb\",\"arguments\":\"{\\\"x\\\":\"}}]}\n\nevent: output\ndata: {\"tool_calls\":[{\"index\":0,\"id\":\"call_a\",\"function_call\":{\"name\":\"fa\",\"arguments\":\"{}\"}},{\"index\":1,\"function_call\":{\"arguments\":\"1}\"}}]}\n\nevent: done\ndata: {}\n\n",
            )
            .unwrap();
        assert_eq!(tc_chunks.len(), 4);
        let t0 = parse(&tc_chunks[0]);
        let t0_tc = &t0["choices"][0]["delta"]["tool_calls"][0];
        assert_eq!(t0_tc["index"], 1);
        assert_eq!(t0_tc["id"], "call_b");
        assert_eq!(t0_tc["function"]["name"], "fb");
        assert_eq!(t0_tc["function"]["arguments"], "{\"x\":");
        assert!(t0_tc.get("function_call").is_none());
        assert!(t0["choices"][0]["delta"].get("content").is_none());
        let t1 = parse(&tc_chunks[1]);
        let t1_tcs = t1["choices"][0]["delta"]["tool_calls"].as_array().unwrap();
        assert_eq!(t1_tcs.len(), 2);
        assert_eq!(t1_tcs[0]["index"], 0);
        assert_eq!(t1_tcs[0]["function"]["name"], "fa");
        assert_eq!(t1_tcs[1]["index"], 1);
        assert!(t1_tcs[1].get("id").is_none());
        let t_done = parse(&tc_chunks[2]);
        assert_eq!(t_done["choices"][0]["finish_reason"], "tool_calls");
        assert_eq!(
            t_done["usage"],
            json!({"prompt_tokens": 3, "completion_tokens": 4})
        );
        assert_eq!(tc_chunks[3], "data: [DONE]\n\n");
        assert!(dec.finish_if_open().is_none(), "already done");
        let full = dec.into_completion_json();
        assert_eq!(full["choices"][0]["finish_reason"], "tool_calls");
        assert_eq!(
            full["usage"],
            json!({"prompt_tokens": 3, "completion_tokens": 4})
        );
        assert_eq!(full["choices"][0]["message"]["content"], "AT");
        assert_eq!(full["choices"][0]["message"]["reasoning_content"], "R");
        let ftc = full["choices"][0]["message"]["tool_calls"]
            .as_array()
            .unwrap();
        assert_eq!(ftc.len(), 2);
        assert_eq!(ftc[0]["id"], "call_a");
        assert_eq!(ftc[0]["function"]["name"], "fa");
        assert_eq!(ftc[0]["function"]["arguments"], "{}");
        assert_eq!(ftc[1]["id"], "call_b");
        assert_eq!(ftc[1]["function"]["name"], "fb");
        assert_eq!(ftc[1]["function"]["arguments"], "{\"x\":1}");
        assert_eq!(ftc[1]["type"], "function");

        let mut dec_len = TraeSseDecoder::new("m3");
        let cs = dec_len
            .feed_lines("event: done\ndata: {\"finish_reason\":\"length\"}\n\n")
            .unwrap();
        assert_eq!(cs.len(), 2);
        assert_eq!(parse(&cs[0])["choices"][0]["finish_reason"], "length");
        assert!(parse(&cs[0]).get("usage").is_none());
        assert_eq!(cs[1], "data: [DONE]\n\n");

        let mut dec_bad = TraeSseDecoder::new("m4");
        let cs2 = dec_bad
            .feed_lines("event: turn_completion\ndata: {\"finish_reason\":\"weird\"}\n\n")
            .unwrap();
        assert_eq!(parse(&cs2[0])["choices"][0]["finish_reason"], "stop");

        let mut dec_tc = TraeSseDecoder::new("m4b");
        let cs_tc = dec_tc
            .feed_lines("event: done\ndata: {\"finish_reason\":\"function_call\"}\n\n")
            .unwrap();
        assert_eq!(
            parse(&cs_tc[0])["choices"][0]["finish_reason"],
            "function_call"
        );

        let mut dec_err = TraeSseDecoder::new("m5");
        assert_eq!(
            dec_err
                .feed_lines("event: error\ndata: {\"code\":429,\"message\":\"rate\"}\n\n")
                .unwrap_err(),
            (429, "rate".to_string())
        );
        assert_eq!(
            dec_err
                .feed_lines("event: error\ndata: {}\n\n")
                .unwrap_err(),
            (502, "Trae 上游返回错误".to_string())
        );
        assert_eq!(
            dec_err
                .feed_lines("event: error\ndata: {\"code\":\"500\",\"message\":7}\n\n")
                .unwrap_err(),
            (502, "Trae 上游返回错误".to_string())
        );
        assert!(dec_err
            .feed_lines("data: {\"response\":\"x\"}\n\n")
            .unwrap()
            .is_empty());
        assert!(dec_err
            .feed_lines("event: output\ndata: [1,2]\n\n")
            .unwrap()
            .is_empty());
        assert!(dec_err
            .feed_lines("event: output\ndata: {\"response\":5,\"tool_calls\":[]}\n\n")
            .unwrap()
            .is_empty());

        let mut dec_open = TraeSseDecoder::new("m6");
        assert_eq!(
            dec_open
                .feed_lines("event: output\ndata: {\"response\":\"hi\"}\n\n")
                .unwrap()
                .len(),
            1
        );
        let fin = dec_open.finish_if_open().unwrap();
        assert_eq!(fin.len(), 2);
        assert_eq!(parse(&fin[0])["choices"][0]["finish_reason"], "stop");
        assert_eq!(fin[1], "data: [DONE]\n\n");
        assert!(dec_open.finish_if_open().is_none());

        let mut dec_open_tc = TraeSseDecoder::new("m7");
        dec_open_tc
            .feed_lines(
                "event: output\ndata: {\"tool_calls\":[{\"id\":\"c\",\"function_call\":{\"name\":\"n\",\"arguments\":\"{}\"}}]}\n\n",
            )
            .unwrap();
        let fin2 = dec_open_tc.finish_if_open().unwrap();
        assert_eq!(parse(&fin2[0])["choices"][0]["finish_reason"], "tool_calls");
        let full7 = dec_open_tc.into_completion_json();
        assert_eq!(
            full7["choices"][0]["finish_reason"], "stop",
            "finish_if_open 只发分片，不写入 finish_reason 字段"
        );
        assert_eq!(full7["choices"][0]["message"]["content"], Value::Null);
        let tc7 = full7["choices"][0]["message"]["tool_calls"]
            .as_array()
            .unwrap();
        assert_eq!(tc7.len(), 1);
        assert_eq!(tc7[0]["id"], "c");
        assert_eq!(tc7[0]["function"]["name"], "n");
        assert_eq!(tc7[0]["function"]["arguments"], "{}");
    }

    #[test]
    fn trae_v3_seal_roundtrip_and_wire_shape() {
        let plain = r#"{"hello":"世界"}"#;
        let salt = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let nonce = [9u8; 12];
        let sealed = seal_trae_v3_with(plain, &salt, &nonce, 1_700_000_000).unwrap();
        assert_eq!(sealed.pin, "0102030405060708");
        assert_eq!(sealed.at, "1700000000");
        let raw = base64::engine::general_purpose::STANDARD.decode(&sealed.body).unwrap();
        // nonce(12) + ciphertext(len) + tag(16)
        assert_eq!(raw.len(), 12 + plain.len() + 16);
        assert_eq!(&raw[..12], &nonce);
        let back = unseal_trae_v3(&sealed.body, &sealed.pin, &sealed.at).unwrap();
        assert_eq!(back, plain);
        // AAD 不匹配（at 改一位）必须解密失败
        assert!(unseal_trae_v3(&sealed.body, &sealed.pin, "1700000001").is_err());
        // 生产入口：pin 是 16 位 hex、body 是合法 base64
        let live = seal_trae_v3(plain).unwrap();
        assert_eq!(live.pin.len(), 16);
        assert!(unseal_trae_v3(&live.body, &live.pin, &live.at).is_ok());
    }

    #[test]
    fn trae_v3_flatten_messages_and_tools() {
        let body = json!({
            "model": "deepseek-v4.1-flash",
            "messages": [
                {"role": "system", "content": "You are a helper."},
                {"role": "user", "content": [{"type": "text", "text": "hi"}]},
                {"role": "assistant", "content": null, "tool_calls": [
                    {"id": "c1", "type": "function", "function": {"name": "get_weather", "arguments": "{\"city\":\"SZ\"}"}}
                ]},
                {"role": "tool", "tool_call_id": "c1", "content": "sunny"},
                {"role": "user", "content": "again"}
            ],
            "tools": [{"type": "function", "function": {"name": "get_weather", "description": "d", "parameters": {"type": "object"}}}]
        });
        let (prompt, system) = trae_v3_flatten(&body["messages"]).unwrap();
        assert_eq!(system, "You are a helper.");
        assert!(prompt.contains("User: hi"));
        assert!(prompt.contains("[Assistant called tool get_weather (call_id=c1) with arguments: {\"city\":\"SZ\"}]"));
        assert!(prompt.contains("Tool result (call_id=c1, name=get_weather):\nsunny"));
        assert!(prompt.ends_with("User: again"));
        let built = build_trae_v3_body(&body, "tok", "u1", "dev-1", "deepseek-v4.1-flash", "").unwrap();
        assert_eq!(built["mcp_tool_list"][0]["server_name"], "client");
        assert_eq!(built["mcp_tool_name"]["client"][0], "get_weather");
        assert_eq!(built["raw_rules"][0]["file_path"], "SYSTEM_INSTRUCTIONS.md");
        assert_eq!(built["config_name"], "deepseek-v4.1-flash");
        assert_eq!(built["agent_version"], "v3");
        assert_eq!(built["extra"]["auth_token"], "tok");
        // 最后一轮 user 带图 → v3 不支持
        let with_img = json!({"messages": [
            {"role": "user", "content": [{"type": "text", "text": "look"}, {"type": "image_url", "image_url": {"url": "data:image/png;base64,xx"}}]}
        ]});
        assert!(build_trae_v3_body(&with_img, "tok", "u1", "dev-1", "m", "").is_none());
        // 早前轮次带图 → 占位符
        let old_img = json!({"messages": [
            {"role": "user", "content": [{"type": "text", "text": "look"}, {"type": "image_url", "image_url": {"url": "x"}}]},
            {"role": "assistant", "content": "ok"},
            {"role": "user", "content": "next"}
        ]});
        let (p2, _) = trae_v3_flatten(&old_img["messages"]).unwrap();
        assert!(p2.contains("历史图片"));
        // -max 后缀剥离规则
        assert_eq!(trae_v3_base_model("trae/deepseek-v4.1-flash-max"), "deepseek-v4.1-flash");
        assert_eq!(trae_v3_base_model("qwen3.8-max"), "qwen3.8-max");
    }

    #[test]
    fn trae_v3_decoder_stream_and_completion() {
        let sse = concat!(
            "event: thought\ndata: {\"thought\":\"想一想\",\"reasoning_content\":\"r\"}\n\n",
            "event: output\ndata: {\"response\":\"你好\"}\n\n",
            "event: tool_call\ndata: {\"toolcall_id\":\"t1\",\"tool_name\":\"run_mcp\",\"arguments\":{\"tool_name\":\"client_get_weather\",\"args\":\"{\\\"city\\\":\"}}\n\n",
            "event: tool_call\ndata: {\"toolcall_id\":\"t1\",\"arguments\":{\"args\":\"\\\"SZ\\\"}\"}}\n\n",
            "event: token_usage\ndata: {\"usage\":{\"input_tokens\":5,\"output_tokens\":7,\"total_tokens\":12}}\n\n",
            "event: turn_completion\ndata: {\"finish_reason\":\"tool_use\"}\n\n",
        );
        let mut dec = TraeV3Decoder::new("deepseek-v4.1-flash", vec!["get_weather".into()]);
        let chunks = dec.feed_lines(sse).unwrap();
        let joined = chunks.concat();
        assert!(joined.contains("想一想"));
        assert!(joined.contains("你好"));
        assert!(!joined.contains("[DONE]"));
        let comp = dec.into_completion_json().unwrap();
        assert_eq!(comp["choices"][0]["finish_reason"], "tool_calls");
        assert_eq!(comp["choices"][0]["message"]["content"], "想一想你好");
        assert_eq!(comp["choices"][0]["message"]["reasoning_content"], "r");
        let tc = &comp["choices"][0]["message"]["tool_calls"][0];
        assert_eq!(tc["id"], "t1");
        assert_eq!(tc["function"]["name"], "get_weather");
        let args: Value = serde_json::from_str(tc["function"]["arguments"].as_str().unwrap()).unwrap();
        assert_eq!(args["city"], "SZ");
        assert_eq!(comp["usage"]["prompt_tokens"], 5);
        assert_eq!(comp["usage"]["completion_tokens"], 7);
        assert_eq!(comp["usage"]["total_tokens"], 12);

        // 流式：finish_stream 输出 tool_calls 分片 + finish + [DONE]
        let mut dec2 = TraeV3Decoder::new("m", vec!["get_weather".into()]);
        let _ = dec2.feed_lines(sse).unwrap();
        let tail = dec2.finish_stream().unwrap().concat();
        assert!(tail.contains("\"tool_calls\""));
        assert!(tail.contains("data: [DONE]"));

        // 没等到 turn_completion 就断流 → 报错
        let mut dec3 = TraeV3Decoder::new("m", vec![]);
        let _ = dec3.feed_lines("event: output\ndata: {\"response\":\"x\"}\n\n").unwrap();
        assert!(dec3.finish_stream().is_err());

        // error 事件
        let mut dec4 = TraeV3Decoder::new("m", vec![]);
        let e = dec4.feed_lines("event: error\ndata: {\"code\":4011,\"message\":\"rate\"}\n\n").unwrap_err();
        assert_eq!(e.0, 4011);
    }

    // ---------- v0.2.543：token 饱和加与非字符串参数覆盖顺序 ----------

    #[test]
    fn trae_v3_tokens_of_saturates_and_handles_overrides() {
        let u = trae_v3_tokens_of(&json!({"prompt_tokens": u64::MAX, "completion_tokens": 1})).unwrap();
        assert_eq!(u["total_tokens"], json!(u64::MAX), "p + c 必须饱和到 u64::MAX");
        assert_eq!(u["prompt_tokens"], json!(u64::MAX));
        let u2 = trae_v3_tokens_of(&json!({"input_tokens": u64::MAX, "output_tokens": u64::MAX})).unwrap();
        assert_eq!(u2["total_tokens"], json!(u64::MAX));
        // total_tokens 为 0 回退到饱和和；显式正值优先。
        let u3 = trae_v3_tokens_of(&json!({"prompt_tokens": 3, "completion_tokens": 4, "total_tokens": 0})).unwrap();
        assert_eq!(u3["total_tokens"], 7);
        let u4 = trae_v3_tokens_of(&json!({"prompt_tokens": 3, "completion_tokens": 4, "total_tokens": 99})).unwrap();
        assert_eq!(u4["total_tokens"], 99);
        assert!(trae_v3_tokens_of(&json!({"prompt_tokens": 0, "completion_tokens": 0})).is_none());
        assert!(trae_v3_tokens_of(&json!("x")).is_none());
    }

    #[test]
    fn merge_v3_args_latest_value_type_wins() {
        // 先字符串后被对象/数字覆盖：最终应取最新非字符串值。
        let a = merge_v3_args(&[json!({"a":"1","b":2,"c":"x"}), json!({"a":{"x":1},"b":"ok"})]);
        assert_eq!(a["a"], json!({"x": 1}));
        assert_eq!(a["b"], json!("ok"));
        assert_eq!(a["c"], json!("x"));
        assert!(a.as_object().unwrap().keys().count() == 3);
        // 先数字后被字符串覆盖：最终取字符串（不残留旧 raw）。
        let b = merge_v3_args(&[json!({"n":7}), json!({"n":"seven"})]);
        assert_eq!(b["n"], json!("seven"));
        // 字符串碎片续接规则保持不变（前缀幂等 / 续片拼接），且不影响其它 key。
        let c = merge_v3_args(&[json!({"s":"ab","k":1}), json!({"s":"c","z":true})]);
        assert_eq!(c["s"], json!("abc"));
        assert_eq!(c["k"], 1);
        assert_eq!(c["z"], true);
        // 非对象 / 非法字符串片段被忽略。
        let d = merge_v3_args(&[json!(42), json!("not-json"), json!({"ok":1})]);
        assert_eq!(d, json!({"ok":1}));
    }

    #[test]
    fn v550_validate_exchange_host_trims_and_keeps_rejection() {
        // 手算：首尾空白/换行先 trim，官方 host 归一为小写 https:// 形式。
        assert_eq!(
            validate_exchange_host("  api.trae.cn  ").unwrap(),
            "https://api.trae.cn"
        );
        assert_eq!(
            validate_exchange_host("\thttps://API.TRAE.COM.CN/x\n").unwrap(),
            "https://api.trae.com.cn"
        );
        // 常规输入逐位不变。
        assert_eq!(
            validate_exchange_host("api.trae.com:8443").unwrap(),
            "https://api.trae.com"
        );
        // 真恶意 host 即便带空白也必须继续拒绝。
        assert_eq!(
            validate_exchange_host("  evil.com  ").unwrap_err(),
            "回调 host 不在 Trae 官方白名单内: evil.com"
        );
        assert!(validate_exchange_host("   ").is_err());
    }

    #[test]
    fn v550_cloud_ide_jwt_prefix_is_ascii_case_insensitive_and_single() {
        // 手算：小写/混合大小写前缀均识别为同一前缀，只保留一个大写 "Cloud-IDE-JWT "。
        assert_eq!(
            strip_cloud_ide_jwt_prefix("Cloud-IDE-JWT abc"),
            Some("abc")
        );
        assert_eq!(
            strip_cloud_ide_jwt_prefix("cloud-ide-jwt abc"),
            Some("abc")
        );
        assert_eq!(
            strip_cloud_ide_jwt_prefix("ClOuD-Ide-JwT abc"),
            Some("abc")
        );
        assert_eq!(strip_cloud_ide_jwt_prefix("Cloud-IDE-JWT"), None);
        assert_eq!(strip_cloud_ide_jwt_prefix("Cloud-IDE-JWTX abc"), None);
        assert_eq!(strip_cloud_ide_jwt_prefix("abc"), None);
        assert_eq!(strip_cloud_ide_jwt_prefix(""), None);

        assert_eq!(canonical_cloud_ide_jwt("abc"), "Cloud-IDE-JWT abc");
        assert_eq!(
            canonical_cloud_ide_jwt("  abc  "),
            "Cloud-IDE-JWT abc"
        );
        assert_eq!(
            canonical_cloud_ide_jwt("cloud-ide-jwt abc"),
            "Cloud-IDE-JWT abc"
        );
        assert_eq!(
            canonical_cloud_ide_jwt("CLOUD-IDE-JWT   abc"),
            "Cloud-IDE-JWT abc"
        );

        // extract_exchange_result：小写前缀不再被重复拼接，常规输出逐位不变。
        let (tok, _, _, _) = extract_exchange_result(&json!({
            "Result": {"Token": " cloud-ide-jwt  tok1 ", "UserName": "N"}
        }))
        .unwrap();
        assert_eq!(tok, "Cloud-IDE-JWT tok1");
        let (tok_plain, _, _, _) =
            extract_exchange_result(&json!({"Result": {"Token": "tok1"}})).unwrap();
        assert_eq!(tok_plain, "Cloud-IDE-JWT tok1");

        // v3 头：大小写前缀同样剥成裸 token，Authorization 统一大写方案。
        let sealed = TraeSealedV3 {
            body: String::new(),
            pin: String::new(),
            at: String::new(),
            at_ms: 0,
        };
        let hdrs = build_trae_v3_headers(" cloud-ide-jwt raw1 ", "u1", "d1", "m1", &sealed);
        let get = |hs: &[(&'static str, String)], k: &str| -> Option<String> {
            hs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone())
        };
        assert_eq!(
            get(&hdrs, "Authorization").as_deref(),
            Some("Cloud-IDE-JWT raw1")
        );
        assert_eq!(get(&hdrs, "X-Ide-Token").as_deref(), Some("raw1"));
        assert_eq!(get(&hdrs, "X-Cloudide-Token").as_deref(), Some("raw1"));
    }

    #[test]
    fn v550_url_decode_requires_two_ascii_hex_digits() {
        // 手算：`%+4` 旧写法被 from_str_radix 当成 0x04；现在 `%` 原样保留，
        // 后面的 `+` 仍按表单规则变空格，所以 `%+4` → `"% 4"`。
        assert_eq!(url_decode("%+4"), "% 4");
        assert_eq!(url_decode("a%+41b"), "a% 41b");
        assert_eq!(url_decode("%-1"), "%-1");
        assert_eq!(url_decode("% 41"), "% 41");
        assert_eq!(url_decode("%x41"), "%x41");
        // 常规 %XX（含大小写与多字节）逐位不变。
        assert_eq!(url_decode("%41%42"), "AB");
        assert_eq!(url_decode("%2b"), "+");
        assert_eq!(url_decode("a%20b+c"), "a b c");
        assert_eq!(url_decode("%E4%B8%AD"), "中");
        assert_eq!(url_decode("%ZZ"), "%ZZ");
        assert_eq!(url_decode("100%"), "100%");
        // 多字节字符紧邻 % 不 panic、不被破坏。
        assert_eq!(url_decode("中%41"), "中A");
        assert_eq!(url_decode("%中"), "%中");
    }

    #[test]
    fn v550_scan_trae_paths_strips_utf8_bom() {
        // 手算：带 BOM 的 storage.json 剥掉 U+FEFF 后能扫描出 token（长度 > 20）。
        let tag = format!(
            "gw_trae_v550_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let dir = std::env::temp_dir().join(&tag);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("storage.json");
        let inner = "{\"token\":\"tok_1234567890123456789012345\",\"refreshToken\":\"rt1\",\"userId\":\"u1\"}";
        let body = serde_json::json!({
            "iCubeAuthInfo://icube:acct1": inner
        })
        .to_string();
        std::fs::write(&p, format!("\u{feff}{body}")).unwrap();
        let got = scan_trae_paths(std::slice::from_ref(&p)).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].access_token, "tok_1234567890123456789012345");
        assert_eq!(got[0].refresh_token.as_deref(), Some("rt1"));
        assert_eq!(got[0].user_id.as_deref(), Some("u1"));
        assert_eq!(got[0].label, "u1");

        // 常规无 BOM 结果逐位一致。
        std::fs::write(&p, &body).unwrap();
        let plain = scan_trae_paths(std::slice::from_ref(&p)).unwrap();
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].access_token, got[0].access_token);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.572：Trae 模型名容忍前导 BOM 与多余空白 ----------

    #[test]
    fn v572_trae_model_raw_trims_bom_and_prefix_once() {
        // 算式：trim → 仅剥一个前导 U+FEFF → trim → 仅剥一层 `trae/`。
        assert_eq!(trae_model_raw("glm-5.3"), "glm-5.3");
        assert_eq!(trae_model_raw("  trae/glm-5.3-max  "), "glm-5.3-max");
        assert_eq!(trae_model_raw("\u{feff}trae/deepseek-v4-pro"), "deepseek-v4-pro");
        assert_eq!(trae_model_raw(" \u{feff} trae/GLM-5.3-MAX \n"), "GLM-5.3-MAX");
        // `trae/` 只剥一层：`trae/trae/x` 保留第二层。
        assert_eq!(trae_model_raw("\u{feff}trae/trae/x"), "trae/x");
        // 只剥一个 BOM：第二个 BOM 留在模型名里（不静默吞）。
        assert_eq!(trae_model_raw("\u{feff}\u{feff}glm-5.3"), "\u{feff}glm-5.3");
        // 仅空白 / 仅 BOM 归为空串。
        assert_eq!(trae_model_raw("  \t\n"), "");
        assert_eq!(trae_model_raw("\u{feff}"), "");
        // 中间 BOM 不受影响。
        assert_eq!(trae_model_raw("glm\u{feff}5.3"), "glm\u{feff}5.3");

        // 调用点接线：带 BOM 的 `trae/` 前缀模型与去 BOM 后的普通输入走同一映射。
        // （`qwen3.8-max` 剥 `-max` 后落在 `qwen3.8` 兜底分支：显示 `qwen3.8`、名 `qwen3.8__dev`。）
        let got = trae_model_config("\u{feff} trae/qwen3.8-max ");
        assert_eq!(got.0, "qwen3.8");
        assert_eq!(got.1, "qwen3.8__dev");
        assert_eq!(got.2, "solo_work_lite");
        let plain = trae_model_config("qwen3.8-max");
        assert_eq!(got, plain);
        // `-max` 仍从未知模型末尾剥掉（旧行为不变）。
        assert_eq!(
            trae_model_config("\u{feff}trae/Unknown-Model-max").0,
            "Unknown-Model"
        );
        // v3 基础模型：去掉 `trae/` 与未知模型的 `-max`；内置 `qwen3.8-max` 保持原样。
        assert_eq!(trae_v3_base_model("\u{feff}trae/deepseek-v4.1-flash-max"), "deepseek-v4.1-flash");
        assert_eq!(trae_v3_base_model("\u{feff} trae/qwen3.8-max "), "qwen3.8-max");
        // 普通无 BOM 输入与旧口径一致。
        assert_eq!(trae_v3_base_model("trae/deepseek-v4-pro"), "deepseek-v4-pro");
        assert_eq!(trae_v3_base_model("  glm-5.3-max  "), "glm-5.3");
    }

    // ---------- v0.2.574：Trae JWT 字段（聊天 x-ide-token / v3 头）容忍单个前导 BOM ----------

    #[test]
    fn v574_trim_trae_jwt_strips_single_bom_and_keeps_plain_inputs() {
        // 算式：trim → strip_prefix('\u{feff}') 仅剥一层 → 再 trim；无 BOM 时等价 raw.trim()。
        assert_eq!(trim_trae_jwt("jwt-xyz"), "jwt-xyz");
        assert_eq!(trim_trae_jwt("  jwt-xyz \t\n"), "jwt-xyz");
        assert_eq!(trim_trae_jwt(""), "");
        assert_eq!(trim_trae_jwt("   \r\n"), "");
        // 单个前导 BOM（含被空白包住）剥掉。
        assert_eq!(trim_trae_jwt("\u{feff}jwt-xyz"), "jwt-xyz");
        assert_eq!(trim_trae_jwt(" \u{feff} jwt-xyz \n"), "jwt-xyz");
        // 仅 BOM / BOM+空白 → 空串。
        assert_eq!(trim_trae_jwt("\u{feff}"), "");
        assert_eq!(trim_trae_jwt(" \u{feff}\t"), "");
        // 只剥一层：双 BOM 剩一个 BOM（非空，7 字节 + 3 字节 = 10 字节）。
        assert_eq!(trim_trae_jwt("\u{feff}\u{feff}jwt-xyz"), "\u{feff}jwt-xyz");
        assert_eq!(trim_trae_jwt("\u{feff}\u{feff}jwt-xyz").len(), 10);
        // 中间 BOM 不剥。
        assert_eq!(trim_trae_jwt("a\u{feff}b"), "a\u{feff}b");
    }

    #[test]
    fn v574_trae_headers_and_v3_headers_tolerate_single_leading_bom() {
        // 聊天头 x-ide-token：带一个前导 BOM 的裸 JWT 与纯 JWT 同结果；BOM 不进头值。
        let cred = DeviceCredential {
            device_id: "dev123".to_string(),
            private_key_pem: String::new(),
            machine_id: "mach456".to_string(),
            app_version: "0.1.50".to_string(),
            source_app: "test".to_string(),
        };
        let body = json!({
            "model": "deepseek-v4-flash",
            "messages": [{"role": "user", "content": "hi"}],
        });
        let tok_of = |hs: &[(&'static str, String)]| -> Option<String> {
            hs.iter().find(|(k, _)| *k == "x-ide-token").map(|(_, v)| v.clone())
        };
        let (h_plain, _, _) = prepare_trae_chat_request_ext(&body, "jwt-xyz", "u1", &cred, 0, false, false);
        let (h_bom, _, _) = prepare_trae_chat_request_ext(&body, "\u{feff} jwt-xyz ", "u1", &cred, 0, false, false);
        assert_eq!(tok_of(&h_plain).as_deref(), Some("jwt-xyz"));
        assert_eq!(tok_of(&h_bom), tok_of(&h_plain));
        // 带一个前导 BOM 的 Cloud-IDE-JWT 前缀：剥 BOM 后再剥前缀，拿裸 JWT。
        let (h_pfx_bom, _, _) =
            prepare_trae_chat_request_ext(&body, "\u{feff}Cloud-IDE-JWT raw1", "u1", &cred, 0, false, false);
        assert_eq!(tok_of(&h_pfx_bom).as_deref(), Some("raw1"));
        // 双 BOM：只剥一层，第二层 BOM 留在头值里（不吞数据）。
        let (h_dbl, _, _) =
            prepare_trae_chat_request_ext(&body, "\u{feff}\u{feff}jwt-xyz", "u1", &cred, 0, false, false);
        assert_eq!(tok_of(&h_dbl), Some("\u{feff}jwt-xyz".to_string()));

        // v3 头：Authorization / X-Ide-Token / X-Cloudide-Token 与纯输入一致。
        let sealed = TraeSealedV3 {
            body: String::new(),
            pin: String::new(),
            at: String::new(),
            at_ms: 0,
        };
        let get = |hs: &[(&'static str, String)], k: &str| -> Option<String> {
            hs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone())
        };
        let v3_plain = build_trae_v3_headers("Cloud-IDE-JWT raw1", "u1", "d1", "m1", &sealed);
        let v3_bom = build_trae_v3_headers("\u{feff} raw1 ", "u1", "d1", "m1", &sealed);
        for k in ["Authorization", "X-Ide-Token", "X-Cloudide-Token"] {
            assert_eq!(get(&v3_bom, k), get(&v3_plain, k), "{k}");
        }
        assert_eq!(get(&v3_bom, "Authorization").as_deref(), Some("Cloud-IDE-JWT raw1"));
        assert_eq!(get(&v3_bom, "X-Ide-Token").as_deref(), Some("raw1"));
        // 双 BOM 的 v3 头：只剥一层，头值保留第二层 BOM。
        let v3_dbl = build_trae_v3_headers("\u{feff}\u{feff}raw1", "u1", "d1", "m1", &sealed);
        assert_eq!(get(&v3_dbl, "X-Ide-Token").as_deref(), Some("\u{feff}raw1"));
        assert_eq!(get(&v3_dbl, "Authorization").as_deref(), Some("Cloud-IDE-JWT \u{feff}raw1"));
    }

    // ---------- v0.2.575：token 计数 f64→u64 饱和 + canonical_cloud_ide_jwt 单层 BOM ----------

    #[test]
    fn v575_token_count_sat_handles_non_finite_and_overflow() {
        // 规则：非有限（NaN / ±Inf）或 <= 0 → 0；>= u64::MAX as f64（= 2^64）→ u64::MAX；
        // 其余有限正数保持 `as u64` 截断（向零），常规值与旧写法逐位一致。
        assert_eq!(v575_token_count_sat(100.9), 100);
        assert_eq!(v575_token_count_sat(1.0), 1);
        assert_eq!(v575_token_count_sat(0.5), 0);
        assert_eq!(v575_token_count_sat(0.0), 0);
        assert_eq!(v575_token_count_sat(-0.0), 0);
        assert_eq!(v575_token_count_sat(-5.0), 0);
        assert_eq!(v575_token_count_sat(f64::NAN), 0);
        assert_eq!(v575_token_count_sat(f64::INFINITY), 0);
        assert_eq!(v575_token_count_sat(f64::NEG_INFINITY), 0);
        // 溢出饱和：2^64、1e20、f64::MAX 全部 → u64::MAX（不 panic、不回绕）。
        assert_eq!(v575_token_count_sat(u64::MAX as f64), u64::MAX);
        assert_eq!(v575_token_count_sat(1e20), u64::MAX);
        assert_eq!(v575_token_count_sat(f64::MAX), u64::MAX);
        // 2^63 恰可表示且在 u64 范围内，逐位保留。
        assert_eq!(v575_token_count_sat(9_223_372_036_854_775_808.0), 9_223_372_036_854_775_808);
    }

    #[test]
    fn v575_num_field_saturates_huge_floats_and_keeps_integer_path() {
        // 整数字段路径逐位不变（含 u64::MAX）。
        let o = json!({"prompt_tokens": u64::MAX});
        assert_eq!(num_field(o.as_object().unwrap(), &["prompt_tokens"]), u64::MAX);
        // 超大有限浮点 1e20 旧写法依赖平台溢出，这里显式饱和到 u64::MAX。
        let o = json!({"prompt_tokens": 1e20});
        assert_eq!(num_field(o.as_object().unwrap(), &["prompt_tokens"]), u64::MAX);
        // 回落：首个键缺失 / 非数字 / 负数 / 0 / NaN 字符串时继续找下一个键。
        let o = json!({"bad": "NaN", "a": -1.0, "b": 0.0, "c": 2.9});
        assert_eq!(num_field(o.as_object().unwrap(), &["missing", "bad", "a", "b", "c"]), 2);
        // 0 < n < 1：旧写法 `n.is_finite() && n > 0.0` 成立并直接返回 `0.9 as u64 == 0`，
        // 不再看后面的键；本函数保持同口径（饱和值为 0 仍立即返回）。
        let o = json!({"a": 0.9, "b": 7});
        assert_eq!(num_field(o.as_object().unwrap(), &["a", "b"]), 0);
        // 全部未命中 / 非正 / 非有限 → 0。
        assert_eq!(num_field(json!({}).as_object().unwrap(), &["x"]), 0);
        let o = json!({"a": -0.5, "b": "1"});
        assert_eq!(num_field(o.as_object().unwrap(), &["a", "b"]), 0);
        // 接到真实调用点：trae_v3_tokens_of 对 1e20 饱和，total 用 saturating_add 不溢出。
        let u = trae_v3_tokens_of(&json!({"prompt_tokens": 1e20, "completion_tokens": 2})).unwrap();
        assert_eq!(u["prompt_tokens"], json!(u64::MAX));
        assert_eq!(u["completion_tokens"], json!(2));
        assert_eq!(u["total_tokens"], json!(u64::MAX));
        // 常规值逐位不变。
        let plain = trae_v3_tokens_of(&json!({"prompt_tokens": 3, "completion_tokens": 4})).unwrap();
        assert_eq!(plain["total_tokens"], json!(7));
    }

    #[test]
    fn v575_canonical_cloud_ide_jwt_strips_single_leading_bom() {
        // 常规输入：与旧写法 `raw.trim()` 逐位一致。
        assert_eq!(canonical_cloud_ide_jwt("abc"), "Cloud-IDE-JWT abc");
        assert_eq!(canonical_cloud_ide_jwt("  abc  "), "Cloud-IDE-JWT abc");
        assert_eq!(canonical_cloud_ide_jwt("cloud-ide-jwt abc"), "Cloud-IDE-JWT abc");
        assert_eq!(canonical_cloud_ide_jwt("CLOUD-IDE-JWT   abc"), "Cloud-IDE-JWT abc");
        // 单层前导 BOM（含 BOM 前后夹空白）先剥掉，再按前缀归一。
        assert_eq!(canonical_cloud_ide_jwt("\u{feff}abc"), "Cloud-IDE-JWT abc");
        assert_eq!(canonical_cloud_ide_jwt(" \u{feff} abc \n"), "Cloud-IDE-JWT abc");
        assert_eq!(canonical_cloud_ide_jwt("\u{feff}cloud-ide-jwt tok1"), "Cloud-IDE-JWT tok1");
        assert_eq!(canonical_cloud_ide_jwt("\u{feff}Cloud-IDE-JWT raw1"), "Cloud-IDE-JWT raw1");
        // 仅 BOM / BOM+空白 → 空 token，保留 "Cloud-IDE-JWT " 前缀与单个空格。
        assert_eq!(canonical_cloud_ide_jwt("\u{feff}"), "Cloud-IDE-JWT ");
        assert_eq!(canonical_cloud_ide_jwt(" \u{feff} \t"), "Cloud-IDE-JWT ");
        // 只剥一层：双 BOM 剩 "\u{feff}abc"（3 + 3 = 6 字节内容），不再继续剥。
        assert_eq!(canonical_cloud_ide_jwt("\u{feff}\u{feff}abc"), "Cloud-IDE-JWT \u{feff}abc");
        assert_eq!(canonical_cloud_ide_jwt("\u{feff}\u{feff}abc").len(), "Cloud-IDE-JWT ".len() + 6);
        // 中间 BOM 不动。
        assert_eq!(canonical_cloud_ide_jwt("a\u{feff}b"), "Cloud-IDE-JWT a\u{feff}b");
        // 接线：extract_exchange_result 带前导 BOM 的 Token 与纯 token 同结果。
        let (tok, _, _, _) = extract_exchange_result(&json!({
            "Result": {"Token": "\u{feff} tok1 "}
        }))
        .unwrap();
        assert_eq!(tok, "Cloud-IDE-JWT tok1");
    }

    #[test]
    fn v655_token_len_acceptable_matches_inline_and_edges() {
        use super::v655_token_len_acceptable;
        // 边界两侧：20 字节不达标，21 字节达标。
        assert!(!v655_token_len_acceptable(""));
        assert!(!v655_token_len_acceptable("a"));
        assert!(!v655_token_len_acceptable(&"a".repeat(19)));
        assert!(!v655_token_len_acceptable(&"a".repeat(20)));
        assert!(v655_token_len_acceptable(&"a".repeat(21)));
        assert!(v655_token_len_acceptable(&"a".repeat(22)));
        // 全量小范围枚举：0..=64 字节逐长度与原内联式 `s.len() > 20` 对照。
        for n in 0usize..=64 {
            let s = "x".repeat(n);
            let old = s.len() > 20;
            assert_eq!(v655_token_len_acceptable(&s), old, "len={n}");
            assert_eq!(v655_token_len_acceptable(&s), n > 20);
        }
        // 非 ASCII：按字节计数而非字符数。"中" 占 3 字节：6 字 = 18 字节 false，7 字 = 21 字节 true。
        let han6 = "中".repeat(6);
        let han7 = "中".repeat(7);
        assert_eq!(han6.chars().count(), 6);
        assert_eq!(han6.len(), 18);
        assert_eq!(han7.len(), 21);
        assert!(!v655_token_len_acceptable(&han6));
        assert!(v655_token_len_acceptable(&han7));
        assert_eq!(v655_token_len_acceptable(&han6), han6.len() > 20);
        assert_eq!(v655_token_len_acceptable(&han7), han7.len() > 20);
        // 混合空白/表情：' ' 20 个 + '😀'（4 字节）= 24 字节 true；不 trim（纯空白 20 字节仍 false）。
        let ws20 = " ".repeat(20);
        assert!(!v655_token_len_acceptable(&ws20));
        assert!(v655_token_len_acceptable(&format!("{ws20}😀")));
        // 典型 JWT 形状与极端超长字符串。
        assert!(v655_token_len_acceptable("eyJhbGciOiJIUzI1NiJ9.payload.sig"));
        assert!(!v655_token_len_acceptable("eyJhbGciOiJIUzI1NiJ9"));
        let huge = "z".repeat(100_000);
        assert!(v655_token_len_acceptable(&huge));
        assert_eq!(v655_token_len_acceptable(&huge), huge.len() > 20);
    }

    // ---- v0.2.657：Trae 聊天 max_tokens 缺省回落纯函数 ----
    #[test]
    fn v657_trae_chat_max_tokens_branches() {
        // 缺省 / 0 / 无有效值 → 4096。
        assert_eq!(v657_trae_chat_max_tokens(None), 4096);
        assert_eq!(v657_trae_chat_max_tokens(Some(0)), 4096);
        // 正整数原值返回（含 1 / 321 / 7 / 极大）。
        assert_eq!(v657_trae_chat_max_tokens(Some(1)), 1);
        assert_eq!(v657_trae_chat_max_tokens(Some(7)), 7);
        assert_eq!(v657_trae_chat_max_tokens(Some(321)), 321);
        assert_eq!(v657_trae_chat_max_tokens(Some(4096)), 4096);
        assert_eq!(v657_trae_chat_max_tokens(Some(u64::MAX)), u64::MAX);
        // 与旧内联链 .filter(|&n| n > 0).unwrap_or(4096) 逐值一致。
        for raw in [None, Some(0u64), Some(1), Some(7), Some(321), Some(4096), Some(u64::MAX)] {
            let old = raw.filter(|&n| n > 0).unwrap_or(4096);
            assert_eq!(v657_trae_chat_max_tokens(raw), old, "raw={raw:?}");
        }
    }

    // ---- v0.2.666：Trae 刷新错误结构化（20101 / StandardCode）、DeviceCredential 缺失、
    // expiresIn 解析与统一浏览器请求头 ----
    #[test]
    fn v666_trae_device_credential_missing_checks_all_three_fields() {
        let base = DeviceCredential {
            device_id: "700000000000001".into(),
            private_key_pem: "-----BEGIN PRIVATE KEY-----\nMIIB\n-----END PRIVATE KEY-----".into(),
            machine_id: "machine-1".into(),
            app_version: TRAE_IDE_VERSION.into(),
            source_app: "test".into(),
        };
        assert!(!v666_device_credential_missing(&base));
        let cases = [
            DeviceCredential { device_id: String::new(), ..base.clone() },
            DeviceCredential { device_id: "   ".into(), ..base.clone() },
            DeviceCredential { machine_id: "\t\n".into(), ..base.clone() },
            DeviceCredential { private_key_pem: String::new(), ..base.clone() },
        ];
        // 手算：4 个缺字段变体全部判定缺失；原完整凭据与带空白但非空的字段不算缺失。
        assert_eq!(cases.iter().filter(|c| v666_device_credential_missing(c)).count(), 4);
        for c in &cases {
            assert!(v666_device_credential_missing(c));
        }
        let spaced = DeviceCredential {
            device_id: " 700000000000001 ".into(),
            machine_id: " m ".into(),
            private_key_pem: " pem ".into(),
            ..base
        };
        assert!(!v666_device_credential_missing(&spaced));
    }

    #[test]
    fn v666_trae_response_error_classifies_20101_standard_code_and_5xx() {
        // Error.Code = 20101 -> fatal，文本含 code=20101。
        let v = json!({
            "ResponseMetadata": {
                "Error": {"Code": "20101", "Message": "refresh token invalid"},
                "StandardCode": "InvalidParameter"
            }
        });
        let (fatal, err) = v666_trae_response_error(200, &v).unwrap();
        assert!(fatal, "{err}");
        assert!(err.contains("[fatal]") && err.contains("code=20101"), "{err}");
        assert!(err.contains("refresh token invalid"), "{err}");
        // 顶层 StandardCode = 20101（Error 缺失）也判 fatal。
        let v = json!({"ResponseMetadata": {"StandardCode": 20101, "Message": "refresh invalid"}});
        let (fatal, err) = v666_trae_response_error(200, &v).unwrap();
        assert!(fatal && err.contains("standard_code=20101"), "{err}");
        // Error.StandardCode = 20101 同样识别。
        let v = json!({"ResponseMetadata": {"Error": {"StandardCode": "20101", "Message": "x"}}});
        let (fatal, err) = v666_trae_response_error(200, &v).unwrap();
        assert!(fatal && err.contains("standard_code=20101"), "{err}");
        // 消息 refresh token invalid 即使无 code 也 fatal。
        let v = json!({"ResponseMetadata": {"Message": "Refresh Token Invalid"}});
        let (fatal, err) = v666_trae_response_error(200, &v).unwrap();
        assert!(fatal && err.contains("[fatal]"), "{err}");
        // 5xx 属于 retryable（即使消息里含 expired 字样也不误判 fatal）。
        let v = json!({"ResponseMetadata": {"Error": {"Code": "500", "Message": "refresh token expired"}}});
        let (fatal, err) = v666_trae_response_error(502, &v).unwrap();
        assert!(!fatal && err.contains("[retryable]"), "{err}");
        // 401/403 fatal。
        for st in [401u16, 403] {
            let (fatal, err) = v666_trae_response_error(st, &json!({"message": "nope"})).unwrap();
            assert!(fatal && err.contains("[fatal]"), "st={st} err={err}");
        }
        // 成功响应（有 token）且 Error:null / StandardCode=0 -> None。
        let ok = json!({
            "Result": {"Token": "Cloud-IDE-JWT tok1", "expiresIn": 1800},
            "ResponseMetadata": {"Error": null, "StandardCode": "0", "RequestId": "r1"}
        });
        assert!(v666_trae_response_error(200, &ok).is_none());
        // 普通 2xx 且无任何错误信息 -> None。
        assert!(v666_trae_response_error(200, &json!({"Result": {"Token": "tok2"}})).is_none());
        assert!(v666_trae_response_error(404, &json!({"message": "not found"})).is_some());
    }

    #[test]
    fn v669_trae_response_error_treats_oauth_token_errors_as_fatal_on_4xx() {
        // v0.2.669：OAuth 标准错误码 invalid_token / expired_token / token_expired 在 2xx/4xx
        // 下与既有 invalid_grant 同口径判 fatal，避免 refresh_trae_token 重试后仍返回
        // [retryable] 而漏标 needs_relogin。
        for (st, msg) in [
            (200u16, "invalid_token"),
            (400, "expired_token"),
            (401, "token_expired"),
            (400, "refresh_token_expired"),
        ] {
            let v = json!({"ResponseMetadata": {"Error": {"Code": "AUTH_FAILED", "Message": msg}}});
            let (fatal, err) = v666_trae_response_error(st, &v).unwrap();
            assert!(fatal && err.contains("[fatal]"), "st={st} msg={msg} err={err}");
        }
        // 5xx 仍优先归 retryable（除非显式 20101 业务码）。
        let v = json!({"ResponseMetadata": {"Error": {"Code": "500", "Message": "invalid_token"}}});
        let (fatal, err) = v666_trae_response_error(502, &v).unwrap();
        assert!(!fatal && err.contains("[retryable]"), "{err}");
        // 显式 20101 在 5xx 仍 fatal，既有语义保持不变。
        let v = json!({"ResponseMetadata": {"Error": {"Code": "20101", "Message": "x"}}});
        let (fatal, err) = v666_trae_response_error(502, &v).unwrap();
        assert!(fatal && err.contains("[fatal]"), "{err}");
        // 非 token 失效类消息在 4xx 仍是 retryable。
        let v = json!({"ResponseMetadata": {"Error": {"Code": "400", "Message": "invalid_request"}}});
        let (fatal, err) = v666_trae_response_error(400, &v).unwrap();
        assert!(!fatal && err.contains("[retryable]"), "{err}");
    }

    #[test]
    fn v666_trae_expires_in_parses_result_and_top_level() {
        assert_eq!(v666_trae_expires_in(&json!({"Result": {"expiresIn": 1800}})), Some(1800));
        assert_eq!(v666_trae_expires_in(&json!({"Result": {"expires_in": " 900 "}})), Some(900));
        assert_eq!(v666_trae_expires_in(&json!({"expiresIn": 3600})), Some(3600));
        assert_eq!(v666_trae_expires_in(&json!({"ExpiresIn": 7200})), Some(7200));
        assert_eq!(v666_trae_expires_in(&json!({"Result": {"expiresIn": 0}})), None);
        assert_eq!(v666_trae_expires_in(&json!({"Result": {"expiresIn": "abc"}})), None);
        assert_eq!(v666_trae_expires_in(&json!({"Result": {"Token": "t"}})), None);
        // 手算：默认保守过期秒数在 1800-3600 区间。
        assert!((1800..=3600).contains(&TRAE_DEFAULT_EXPIRES_IN));
        assert_eq!(TRAE_DEFAULT_EXPIRES_IN, 3600);
    }

    #[test]
    fn v666_trae_browser_headers_unified() {
        let cred = DeviceCredential {
            device_id: "dev-1".into(),
            private_key_pem: "pem".into(),
            machine_id: "mac-1".into(),
            app_version: TRAE_IDE_VERSION.into(),
            source_app: "test".into(),
        };
        let hs = v666_trae_browser_headers(&cred);
        let kv = |k: &str| hs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
        assert_eq!(kv("user-agent").as_deref(), Some(TRAE_BROWSER_UA));
        assert!(kv("user-agent").unwrap().contains("Chrome/"));
        assert!(kv("accept").unwrap().contains("application/json"));
        assert_eq!(kv("origin").as_deref(), Some("https://www.trae.cn"));
        assert_eq!(kv("referer").as_deref(), Some("https://www.trae.cn/"));
        assert!(kv("sec-ch-ua").unwrap().contains("Chromium"));
        assert_eq!(kv("sec-ch-ua-mobile").as_deref(), Some("?0"));
        assert_eq!(kv("sec-ch-ua-platform").as_deref(), Some("\"Windows\""));
        assert_eq!(kv("x-device-id").as_deref(), Some("dev-1"));
        assert_eq!(kv("x-machine-id").as_deref(), Some("mac-1"));
        // 手算：共 10 个请求头键，且不含 refresh token / authorization。
        assert_eq!(hs.len(), 10);
        assert!(!hs.iter().any(|(k, _)| k.contains("refresh") || *k == "authorization"));
    }

    #[test]
    fn v671_trae_response_error_access_denied_fatal_on_4xx() {
        // v0.2.671：access_denied 与 subscriptions / WorkBuddy / Qoder 致命词表对齐。
        for st in [200u16, 400, 401, 403] {
            let v = json!({"ResponseMetadata": {"Error": {"Code": "AUTH_FAILED", "Message": "access_denied"}}});
            let (fatal, err) = v666_trae_response_error(st, &v).unwrap();
            assert!(fatal && err.contains("[fatal]"), "st={st} err={err}");
        }
        // 5xx 仍优先归 retryable（除非显式 20101）。
        let v = json!({"ResponseMetadata": {"Error": {"Code": "500", "Message": "access_denied"}}});
        let (fatal, err) = v666_trae_response_error(502, &v).unwrap();
        assert!(!fatal && err.contains("[retryable]"), "{err}");
    }

    #[test]
    fn v672_trae_response_error_keywords_aligned_with_subscription_table() {
        for msg in [
            "unauthorized",
            "缺少 refresh_token",
            "未携带 refresh_token",
            "缺少设备凭据",
            "DeviceCredential missing",
            "device_credential empty",
            "device credential gone",
            "refresh_token 已失效",
            "刷新令牌已失效",
        ] {
            for st in [200u16, 400] {
                let v = json!({"ResponseMetadata": {"Error": {"Code": "AUTH_FAILED", "Message": msg}}});
                let (fatal, err) = v666_trae_response_error(st, &v).unwrap();
                assert!(fatal && err.contains("[fatal]"), "st={st} msg={msg} err={err}");
            }
        }
        // 5xx 仍优先 retryable（除非显式 20101 业务码）。
        let v = json!({"ResponseMetadata": {"Error": {"Code": "500", "Message": "unauthorized"}}});
        let (fatal, err) = v666_trae_response_error(502, &v).unwrap();
        assert!(!fatal && err.contains("[retryable]"), "{err}");
        // 非致命普通 4xx 文案不误判。
        let v = json!({"ResponseMetadata": {"Error": {"Code": "400", "Message": "invalid_request"}}});
        let (fatal, err) = v666_trae_response_error(400, &v).unwrap();
        assert!(!fatal && err.contains("[retryable]"), "{err}");
    }

    #[test]
    fn v673_trae_callback_refresh_token_prefers_rotated_nonempty() {
        // 刷新响应轮换出新 refresh_token：优先采用 trim 后的新值。
        assert_eq!(
            v673_trae_callback_refresh_token("rt_query", Some("  rt_rotated  ".into())),
            "rt_rotated"
        );
        // 未轮换（None）或空白串：保留回调里的原 refresh_token，逐字节不变。
        assert_eq!(v673_trae_callback_refresh_token("rt_query", None), "rt_query");
        assert_eq!(
            v673_trae_callback_refresh_token("rt_query", Some(String::new())),
            "rt_query"
        );
        assert_eq!(
            v673_trae_callback_refresh_token("rt_query", Some("   \t ".into())),
            "rt_query"
        );
    }

    #[test]
    fn v674_trae_response_error_2xx_token_with_fatal_message_is_error() {
        // 2xx + token + 非致命普通 message -> 仍视为成功（不误伤正常回包）。
        assert!(v666_trae_response_error(
            200,
            &json!({"Result": {"Token": "tok"}, "message": "ok"})
        )
        .is_none());
        // 2xx + token + 致命错误文案（顶层 / ResponseMetadata.Error.Message）-> 必须报错并标 fatal。
        for v in [
            json!({"Result": {"Token": "stale"}, "message": "invalid_grant"}),
            json!({"Result": {"Token": "stale"}, "ResponseMetadata": {"Error": {"Message": "access_denied"}}}),
            json!({
                "Result": {"Token": "stale"},
                "ResponseMetadata": {"Error": {"Code": "AUTH_FAILED", "Message": "refresh token invalid"}}
            }),
        ] {
            let (fatal, err) =
                v666_trae_response_error(200, &v).unwrap_or_else(|| panic!("must be error: {v}"));
            assert!(fatal && err.contains("[fatal]"), "v={v} err={err}");
        }
        // 2xx + token + 业务码 20101 -> fatal。
        let v = json!({
            "Result": {"Token": "stale"},
            "ResponseMetadata": {"StandardCode": "20101", "Message": "x"}
        });
        let (fatal, err) = v666_trae_response_error(200, &v).unwrap();
        assert!(fatal && err.contains("[fatal]"), "{err}");
        // 5xx + token + 致命文案仍归 retryable（除非显式 20101）。
        let v = json!({
            "Result": {"Token": "stale"},
            "ResponseMetadata": {"Error": {"Code": "500", "Message": "invalid_grant"}}
        });
        let (fatal, err) = v666_trae_response_error(502, &v).unwrap();
        assert!(!fatal && err.contains("[retryable]"), "{err}");
    }

    #[test]
    fn v675_trae_response_error_2xx_token_with_business_error_and_non_json_fatal() {
        // 2xx + token + 非致命显式 error 字段 / ResponseMetadata.Error 对象 -> 不能短路成成功。
        for v in [
            json!({"Result": {"Token": "stale"}, "error": "server_error"}),
            json!({"Result": {"Token": "stale"}, "error": {"code": "temporarily_unavailable"}}),
            json!({"Result": {"Token": "stale"}, "ResponseMetadata": {"Error": {"Message": "server busy"}}}),
            json!({"Result": {"Token": "stale"}, "ResponseMetadata": {"Error": {"Code": "500", "Message": "busy"}}}),
        ] {
            let (fatal, err) =
                v666_trae_response_error(200, &v).unwrap_or_else(|| panic!("must be error: {v}"));
            assert!(!fatal && err.contains("[retryable]") && !err.contains("[fatal]"), "v={v} err={err}");
        }
        // 2xx + token + 显式致命 error 字段 -> fatal。
        for v in [
            json!({"Result": {"Token": "stale"}, "error": "invalid_grant"}),
            json!({"Result": {"Token": "stale"}, "ResponseMetadata": {"Error": {"Message": "access_denied"}}}),
        ] {
            let (fatal, err) =
                v666_trae_response_error(200, &v).unwrap_or_else(|| panic!("must be error: {v}"));
            assert!(fatal && err.contains("[fatal]"), "v={v} err={err}");
        }
        // 正常 2xx + token + 普通 message（无 error 字段）仍为成功，不误伤。
        assert!(v666_trae_response_error(
            200,
            &json!({"Result": {"Token": "tok"}, "message": "ok", "error": null})
        )
        .is_none());
        assert!(v666_trae_response_error(
            200,
            &json!({"Result": {"Token": "tok"}, "ResponseMetadata": {"Error": null, "StandardCode": "0"}})
        )
        .is_none());
        // 超长错误消息裁剪到 240 字符以内。
        let long_msg = format!("invalid_grant {}", "e".repeat(1000));
        let v = json!({"ResponseMetadata": {"Error": {"Code": "AUTH_FAILED", "Message": long_msg}}});
        let (fatal, err) = v666_trae_response_error(400, &v).unwrap();
        assert!(fatal && err.contains("[fatal]"), "err={err}");
        assert!(err.chars().count() < 360, "len={}", err.chars().count());
        // 非 JSON 响应：401/403 标 fatal，其余（网络/5xx/4xx）标 retryable，细节裁剪。
        for st in [401u16, 403] {
            let e = v675_trae_non_json_error(st, "Trae ExchangeToken", "unexpected EOF");
            assert!(e.contains("[fatal]") && e.contains(&st.to_string()), "st={st} e={e}");
            assert!(e.contains("Trae ExchangeToken") && e.contains("unexpected EOF"), "e={e}");
        }
        for st in [0u16, 400, 429, 500, 502] {
            let e = v675_trae_non_json_error(st, "https://api.trae.com.cn/x", &"x".repeat(500));
            assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "st={st} e={e}");
            assert!(e.chars().count() < 260, "st={st} len={}", e.chars().count());
        }
    }
}
