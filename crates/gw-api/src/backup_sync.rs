//! M3: AES-256-GCM 口令加密配置备份包 + WebDAV / S3 / GitHub Gist 云端同步（按需执行，零常驻开销）。
//!
//! v0.2.650：导入/导出两侧共用的口令长度下限判定 `passphrase.len() < 4` 抽成纯函数
//! `v650_passphrase_too_short`（按 UTF-8 字节数 `< 4`），常规口令逐值不变。

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine as _;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::protocols_ext::sign_aws_sigv4;

const BACKUP_MAGIC: &str = "RGWBAK1";

const BACKUP_FILES: &[&str] = &[
    "config.toml",
    "subscriptions.json",
    "routing_policy.json",
    "random_checkin.json",
    "subkeys.json",
    "ledger_config.json",
];

fn derive_key32(passphrase: &str, salt: &[u8; 16]) -> [u8; 32] {
    let mut state = [0u8; 32];
    let mut h = Sha256::new();
    h.update(salt);
    h.update(passphrase.as_bytes());
    state.copy_from_slice(&h.finalize());
    // 10,000 轮迭代强化密钥拉伸，纯 Rust 零外部依赖且防彩虹表
    for i in 0u32..10_000 {
        let mut iter_h = Sha256::new();
        iter_h.update(state);
        iter_h.update(salt);
        iter_h.update(i.to_le_bytes());
        state.copy_from_slice(&iter_h.finalize());
    }
    state
}

#[derive(Serialize, Deserialize)]
struct EncryptedEnvelope {
    magic: String,
    salt_b64: String,
    nonce_b64: String,
    ciphertext_b64: String,
}

/// v0.2.650：备份口令是否过短 —— `passphrase.len() < 4` 抽成纯函数（按 UTF-8 字节数）。
/// 与旧内联式 `passphrase.len() < 4` 对任意字节长度逐值一致（含 `usize::MAX`）。
pub fn v650_passphrase_too_short(n: usize) -> bool {
    n < 4
}

/// 将核心配置文件打包 + Gzip 压缩 + AES-256-GCM 加密成可携带的 Base64 JSON 信封。
pub fn export_encrypted_bundle(cfg_dir: &Path, passphrase: &str) -> Result<String, String> {
    // v0.2.573：与导入侧同口径先归一（去空白 + 仅剥一层前导 BOM），常规口令逐字节不变。
    let passphrase = trim_backup_passphrase(passphrase);
    if v650_passphrase_too_short(passphrase.len()) {
        return Err("备份口令长度至少 4 个字符".into());
    }
    let mut files = BTreeMap::new();
    for name in BACKUP_FILES {
        let p = cfg_dir.join(name);
        if p.is_file() {
            if let Ok(content) = std::fs::read_to_string(&p) {
                files.insert((*name).to_string(), content);
            }
        }
    }
    let plain_json = serde_json::to_vec(&json!({
        "version": 1,
        "exported_at": chrono::Utc::now().to_rfc3339(),
        "files": files,
    }))
    .map_err(|e| e.to_string())?;

    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&plain_json).map_err(|e| e.to_string())?;
    let gz = enc.finish().map_err(|e| e.to_string())?;

    let uuid1 = gw_runtime::extra_providers::uuid_v4_hyphenated().replace('-', "");
    let uuid2 = gw_runtime::extra_providers::uuid_v4_hyphenated().replace('-', "");
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    salt.copy_from_slice(&uuid1.as_bytes()[..16]);
    nonce_bytes.copy_from_slice(&uuid2.as_bytes()[..12]);

    // v0.2.528：长度校验已按 trim 后口径，派生密钥同样使用 trim 后的口令，
    // 避免 `"  secret  "` 与 `"secret"` 校验一致却生成两把不同密钥。
    // v0.2.573：passphrase 已在函数入口走 trim_backup_passphrase 归一，直接参与派生。
    let key = derive_key32(passphrase, &salt);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), gz.as_slice())
        .map_err(|e| format!("AES-GCM 加密失败: {e}"))?;

    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    let env = EncryptedEnvelope {
        magic: BACKUP_MAGIC.into(),
        salt_b64: b64(&salt),
        nonce_b64: b64(&nonce_bytes),
        ciphertext_b64: b64(&ciphertext),
    };
    serde_json::to_string_pretty(&env).map_err(|e| e.to_string())
}

/// v0.2.573：备份口令归一 —— 去首尾空白并仅剥一层前导 UTF-8 BOM，再 trim。
/// 导入/导出两侧共用同一口径（旧导出只 trim 不去 BOM，带 BOM 的口令两边派生不一致）；
/// 常规输入与旧写法 `passphrase.trim()` 逐字节相同，双 BOM 只剥一层。
fn trim_backup_passphrase(raw: &str) -> &str {
    let t = raw.trim();
    t.strip_prefix('\u{feff}').unwrap_or(t).trim()
}

/// v0.2.574：备份信封源文本归一 —— 先 trim 掉外层空白/换行，再仅剥一层前导 UTF-8 BOM。
/// 常规 bundle（直接以 '{' 开头）与旧写法 `strip_prefix('\u{feff}').unwrap_or(s)` 逐字节相同；
/// 双 BOM 只剥一层（第二层 BOM 保留，serde_json 仍按格式错误拒绝）；空白/仅 BOM 归一为空串。
fn clean_bundle_json(raw: &str) -> &str {
    let t = raw.trim();
    t.strip_prefix('\u{feff}').unwrap_or(t)
}

/// v0.2.595：解压读取上限的 take 字节数 —— 比上限多读 1 字节以探测超限，
/// 用饱和加避免上限取 `u64::MAX` 时溢出；常规上限逐值不变。
fn v595_bundle_take_limit(cap: u64) -> u64 {
    cap.saturating_add(1)
}

pub fn import_encrypted_bundle(
    cfg_dir: &Path,
    bundle_json: &str,
    passphrase: &str,
) -> Result<Vec<String>, String> {
    // v0.2.528：导入侧与导出侧同口径校验并 trim 口令（空白口令此前会直接参与派生）。
    // v0.2.573：口令先走 trim_backup_passphrase（去空白 + 仅剥一层前导 BOM）。
    let passphrase = trim_backup_passphrase(passphrase);
    if v650_passphrase_too_short(passphrase.len()) {
        return Err("备份口令长度至少 4 个字符".into());
    }
    // v0.2.565：云端/Gist 转发的备份 JSON 可能带 UTF-8 BOM（U+FEFF），只剥一层再解析；
    // 无 BOM 的常规 bundle 逐字节不变。
    // v0.2.574：改走 clean_bundle_json（先 trim 再仅剥一层前导 BOM）；常规 JSON 以 '{' 开头逐字节不变。
    let bundle_src = clean_bundle_json(bundle_json);
    let env: EncryptedEnvelope =
        serde_json::from_str(bundle_src).map_err(|e| format!("备份格式解析失败: {e}"))?;
    if env.magic != BACKUP_MAGIC {
        return Err("无效的 RelayGateway 加密备份头".into());
    }
    let b64 = base64::engine::general_purpose::STANDARD;
    let salt_vec = b64.decode(&env.salt_b64).map_err(|e| e.to_string())?;
    let nonce_vec = b64.decode(&env.nonce_b64).map_err(|e| e.to_string())?;
    let ct = b64.decode(&env.ciphertext_b64).map_err(|e| e.to_string())?;
    if salt_vec.len() != 16 || nonce_vec.len() != 12 {
        return Err("盐值或随机数长度异常".into());
    }
    let mut salt = [0u8; 16];
    salt.copy_from_slice(&salt_vec);
    let key = derive_key32(passphrase, &salt);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    let gz = cipher
        .decrypt(Nonce::from_slice(&nonce_vec), ct.as_slice())
        .map_err(|_| "备份口令错误或数据已损坏".to_string())?;

    // 解压上限：Gzip 解压比极高（几十 MB 空白压缩后只有几 KB），云端内容不可信，
    // 不设上限时一个刻意构造的备份包就能把进程内存撑爆。配置备份正常远小于 16 MiB。
    const MAX_BUNDLE_PLAIN: u64 = 16 * 1024 * 1024;
    let mut dec = GzDecoder::new(gz.as_slice());
    let mut plain = String::new();
    let mut limited = (&mut dec).take(v595_bundle_take_limit(MAX_BUNDLE_PLAIN));
    limited
        .read_to_string(&mut plain)
        .map_err(|e| format!("解压备份内容失败: {e}"))?;
    if plain.len() as u64 > MAX_BUNDLE_PLAIN {
        return Err("备份解压后内容超过 16 MiB 上限，已拒绝导入".into());
    }
    let doc: Value = serde_json::from_str(&plain).map_err(|e| e.to_string())?;
    let files = doc
        .get("files")
        .and_then(Value::as_object)
        .ok_or("备份缺少 files 字段")?;

    std::fs::create_dir_all(cfg_dir).map_err(|e| e.to_string())?;
    let mut restored = Vec::new();
    for (name, val) in files {
        if !BACKUP_FILES.contains(&name.as_str()) {
            continue;
        }
        if let Some(txt) = val.as_str() {
            // 恢复是「用云端内容覆盖本地正式文件」，绝不能写出半截内容。
            gw_runtime::registry::atomic_write(&cfg_dir.join(name), txt.as_bytes())
                .map_err(|e| format!("恢复 {name} 失败: {e}"))?;
            restored.push(name.clone());
        }
    }
    Ok(restored)
}

#[derive(Deserialize)]
pub struct CloudSyncTarget {
    pub kind: String, // "webdav" | "s3" | "github_gist"
    pub direction: String, // "push" | "pull"
    pub url: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password_or_token: String,
    #[serde(default)]
    pub s3_region: String,
    #[serde(default)]
    pub s3_secret_key: String,
    pub passphrase: String,
}

/// v0.2.575：云同步字段归一 —— 去首尾空白并仅剥一层前导 UTF-8 BOM，再 trim。
/// 算式：`t = raw.trim(); t.strip_prefix('\u{feff}').unwrap_or(t).trim()`。
/// 常规输入与非 BOM 字段逐字节不变；双 BOM 只剥一层（第二个 U+FEFF 保留）；
/// 空白 / 仅 BOM / BOM+空白 归一为空串。
fn v575_clean_sync_field(raw: &str) -> &str {
    let t = raw.trim();
    t.strip_prefix('\u{feff}').unwrap_or(t).trim()
}

/// v0.2.575：S3 区域缺省回落 —— 先走 `v575_clean_sync_field` 归一，
/// 结果为空（缺失 / 纯空白 / 纯 BOM）回落 `"us-east-1"`；非空区域原样返回。
fn v575_s3_region_or_default(raw: &str) -> &str {
    let r = v575_clean_sync_field(raw);
    if r.is_empty() {
        "us-east-1"
    } else {
        r
    }
}

pub async fn sync_cloud(cfg_dir: &Path, client: &Client, req: &CloudSyncTarget) -> Result<Value, String> {
    // v0.2.575：kind/direction/url/s3_region 先归一（去空白 + 仅剥一层前导 BOM），
    // 再走原有分发；常规字段逐位不变，带 BOM 的粘贴配置与纯文本同路径。
    let kind = v575_clean_sync_field(&req.kind);
    let direction = v575_clean_sync_field(&req.direction);
    let url = v575_clean_sync_field(&req.url);
    match (kind, direction) {
        ("webdav", "push") => {
            let bundle = export_encrypted_bundle(cfg_dir, &req.passphrase)?;
            let mut r = client.put(url).body(bundle);
            if !req.username.is_empty() || !req.password_or_token.is_empty() {
                r = r.basic_auth(&req.username, Some(&req.password_or_token));
            }
            let resp = r.send().await.map_err(|e| format!("WebDAV 上传失败: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("WebDAV 返回 {}", resp.status()));
            }
            Ok(json!({"ok": true, "target": "webdav", "direction": "push"}))
        }
        ("webdav", "pull") => {
            let mut r = client.get(url);
            if !req.username.is_empty() || !req.password_or_token.is_empty() {
                r = r.basic_auth(&req.username, Some(&req.password_or_token));
            }
            let resp = r.send().await.map_err(|e| format!("WebDAV 下载失败: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("WebDAV 返回 {}", resp.status()));
            }
            let txt = read_sync_text(resp).await?;
            let restored = import_encrypted_bundle(cfg_dir, &txt, &req.passphrase)?;
            Ok(json!({"ok": true, "target": "webdav", "restored": restored}))
        }
        ("s3", dir @ ("push" | "pull")) => {
            let parsed = url::Url::parse(url).map_err(|e| e.to_string())?;
            let host = parsed.host_str().ok_or("S3 URL 缺少 host")?;
            let region = v575_s3_region_or_default(&req.s3_region);
            let amz_date = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
            let method = if dir == "push" { "PUT" } else { "GET" };
            let body_bytes = if dir == "push" {
                export_encrypted_bundle(cfg_dir, &req.passphrase)?.into_bytes()
            } else {
                Vec::new()
            };
            let sig_hdrs = sign_aws_sigv4(
                &req.username,
                &req.s3_secret_key,
                region,
                "s3",
                method,
                host,
                parsed.path(),
                &body_bytes,
                &amz_date,
            );
            let mut builder = if dir == "push" {
                client.put(url).body(body_bytes)
            } else {
                client.get(url)
            };
            for (k, v) in sig_hdrs {
                builder = builder.header(&k, v);
            }
            let resp = builder.send().await.map_err(|e| format!("S3 同步失败: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("S3 返回 {}", resp.status()));
            }
            if dir == "pull" {
                let txt = read_sync_text(resp).await?;
                let restored = import_encrypted_bundle(cfg_dir, &txt, &req.passphrase)?;
                return Ok(json!({"ok": true, "target": "s3", "restored": restored}));
            }
            Ok(json!({"ok": true, "target": "s3", "direction": "push"}))
        }
        ("github_gist", "push") => {
            let bundle = export_encrypted_bundle(cfg_dir, &req.passphrase)?;
            let api_url = if url.contains("api.github.com/gists") {
                url.to_string()
            } else {
                "https://api.github.com/gists".into()
            };
            let payload = json!({
                "description": "RelayGateway Encrypted Backup",
                "public": false,
                "files": { "relay-gateway-backup.json": { "content": bundle } }
            });
            let builder = if api_url.ends_with("/gists") {
                client.post(&api_url)
            } else {
                client.patch(&api_url)
            };
            let resp = builder
                .header("authorization", format!("Bearer {}", req.password_or_token))
                .header("user-agent", "RelayGateway/1.0")
                .json(&payload)
                .send()
                .await
                .map_err(|e| format!("Gist 上传失败: {e}"))?;
            let v: Value = read_sync_json(resp).await?;
            Ok(json!({"ok": true, "target": "github_gist", "gist_url": v.get("html_url"), "id": v.get("id")}))
        }
        ("github_gist", "pull") => {
            let resp = client
                .get(url)
                .header("authorization", format!("Bearer {}", req.password_or_token))
                .header("user-agent", "RelayGateway/1.0")
                .send()
                .await
                .map_err(|e| format!("Gist 拉取失败: {e}"))?;
            let v: Value = read_sync_json(resp).await?;
            let content = v
                .pointer("/files/relay-gateway-backup.json/content")
                .and_then(Value::as_str)
                .ok_or("Gist 中未找到 relay-gateway-backup.json")?;
            let restored = import_encrypted_bundle(cfg_dir, content, &req.passphrase)?;
            Ok(json!({"ok": true, "target": "github_gist", "restored": restored}))
        }
        _ => Err("不支持的云同步方式".into()),
    }
}

/// 云同步响应体的读取上限：bundle 是加密后的配置备份，可能上百 KB，但绝不会到 32 MiB。
const MAX_SYNC_BODY: usize = 32 * 1024 * 1024;

/// 限长读取云同步正文。目标 URL 由用户填写，不可信；`resp.text()` 不设上限。
async fn read_sync_text(resp: reqwest::Response) -> Result<String, String> {
    let raw = gw_runtime::upstream::read_limited(resp, MAX_SYNC_BODY).await;
    Ok(String::from_utf8_lossy(&raw).into_owned())
}

/// 限长读取云同步正文并解析 JSON（替代无上限的 `Response::json()`）。
async fn read_sync_json(resp: reqwest::Response) -> Result<Value, String> {
    let text = read_sync_text(resp).await?;
    serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aes_gcm_backup_roundtrip_and_wrong_passphrase_rejected() {
        let dir = std::env::temp_dir().join("gw_bak_test");
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("routing_policy.json"), "{\"strategy\":\"smart\"}").unwrap();
        let bundle = export_encrypted_bundle(&dir, "secret-1234").unwrap();
        assert!(import_encrypted_bundle(&dir, &bundle, "wrong-pass").is_err());

        let out_dir = std::env::temp_dir().join("gw_bak_test_out");
        let restored = import_encrypted_bundle(&out_dir, &bundle, "secret-1234").unwrap();
        assert!(restored.contains(&"routing_policy.json".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&out_dir);
    }

    /// 压缩炸弹 / 异常超大备份必须在写出任何文件之前被拒绝。
    #[test]
    fn import_rejects_decompression_bomb_without_writing() {
        use std::io::Write as _;
        // 构造解压后 17 MiB 的 JSON（全空白压缩后仅十几 KB）。
        let mut plain = Vec::new();
        plain.extend_from_slice(b"{\"files\":{\"routing_policy.json\":\"");
        plain.resize((17 * 1024 * 1024) as usize, b' ');
        plain.extend_from_slice(b"\"}}");
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&plain).unwrap();
        let gz = enc.finish().unwrap();

        let salt = [b'a'; 16];
        let nonce = [b'b'; 12];
        let key = derive_key32("secret-1234", &salt);
        let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
        let ct = cipher
            .encrypt(Nonce::from_slice(&nonce), gz.as_slice())
            .unwrap();
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        let env = serde_json::to_string(&EncryptedEnvelope {
            magic: BACKUP_MAGIC.into(),
            salt_b64: b64(&salt),
            nonce_b64: b64(&nonce),
            ciphertext_b64: b64(&ct),
        })
        .unwrap();

        let out_dir = std::env::temp_dir().join(format!("gw_bak_bomb_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out_dir);
        let err = import_encrypted_bundle(&out_dir, &env, "secret-1234").unwrap_err();
        assert!(err.contains("16 MiB"), "err={err}");
        assert!(!out_dir.join("routing_policy.json").exists(), "超限备份不得落盘");
        assert!(!out_dir.exists(), "被拒绝的导入不应创建目标目录");
        let _ = std::fs::remove_dir_all(&out_dir);

        // 上限以内的正常包仍可导入（控制文件只有几十字节）。
        let dir2 = std::env::temp_dir().join(format!("gw_bak_ok_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir2);
        std::fs::create_dir_all(&dir2).unwrap();
        std::fs::write(dir2.join("routing_policy.json"), "{\"strategy\":\"smart\"}").unwrap();
        let ok_bundle = export_encrypted_bundle(&dir2, "secret-1234").unwrap();
        let restored = import_encrypted_bundle(&dir2, &ok_bundle, "secret-1234").unwrap();
        assert!(restored.contains(&"routing_policy.json".to_string()));
        let _ = std::fs::remove_dir_all(&dir2);
    }

    /// v0.2.528：口令首尾空白在导入导出两侧同口径 trim；过短口令双向拒绝。
    #[test]
    fn backup_passphrase_is_trimmed_consistently_and_short_rejected() {
        let dir = std::env::temp_dir().join(format!("gw_bak_trim_in_{}", std::process::id()));
        let out_dir = std::env::temp_dir().join(format!("gw_bak_trim_out_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&out_dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("routing_policy.json"), "{\"strategy\":\"smart\"}").unwrap();

        // 导出用带首尾空白口令，导入用 trim 后口令可解开；反之亦然。
        let bundle = export_encrypted_bundle(&dir, "  secret-1234  ").unwrap();
        let restored = import_encrypted_bundle(&out_dir, &bundle, "secret-1234").unwrap();
        assert!(restored.contains(&"routing_policy.json".to_string()));
        let bundle2 = export_encrypted_bundle(&dir, "secret-1234").unwrap();
        let out2 = std::env::temp_dir().join(format!("gw_bak_trim_out2_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out2);
        let restored2 = import_encrypted_bundle(&out2, &bundle2, "  secret-1234  ").unwrap();
        assert!(restored2.contains(&"routing_policy.json".to_string()));

        // 空白或 trim 后不足 4 字符的口令导出 / 导入都拒绝，且拒绝时不得落盘。
        for bad in ["", "   ", "  ab  ", "abc"] {
            assert!(export_encrypted_bundle(&dir, bad).is_err(), "export {bad:?}");
            assert!(
                import_encrypted_bundle(&out_dir, &bundle, bad).is_err(),
                "import {bad:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&out_dir);
        let _ = std::fs::remove_dir_all(&out2);
    }

    /// v0.2.565：备份 JSON 信封带 UTF-8 BOM 时导入仍可解析；无 BOM 往返与口令校验口径不变。
    #[test]
    fn v565_import_encrypted_bundle_strips_utf8_bom_and_keeps_plain_roundtrip() {
        let dir = std::env::temp_dir().join(format!("gw_bak_v565_in_{}", std::process::id()));
        let out_plain =
            std::env::temp_dir().join(format!("gw_bak_v565_plain_{}", std::process::id()));
        let out_bom = std::env::temp_dir().join(format!("gw_bak_v565_bom_{}", std::process::id()));
        for d in [&dir, &out_plain, &out_bom] {
            let _ = std::fs::remove_dir_all(d);
        }
        std::fs::create_dir_all(&dir).unwrap();
        let body = "{\"strategy\":\"order\"}";
        std::fs::write(dir.join("routing_policy.json"), body).unwrap();

        let bundle = export_encrypted_bundle(&dir, "secret-1234").unwrap();
        // 常规无 BOM 的 bundle 仍可导入，落盘内容逐字节一致。
        let restored = import_encrypted_bundle(&out_plain, &bundle, "secret-1234").unwrap();
        assert_eq!(restored, vec!["routing_policy.json".to_string()]);
        assert_eq!(
            std::fs::read_to_string(out_plain.join("routing_policy.json")).unwrap(),
            body
        );

        // 前导 U+FEFF：旧实现 serde_json 直接报「备份格式解析失败」；现在正常解开并落盘。
        let with_bom = format!("\u{feff}{bundle}");
        let restored_bom = import_encrypted_bundle(&out_bom, &with_bom, "secret-1234").unwrap();
        assert_eq!(restored_bom, vec!["routing_policy.json".to_string()]);
        assert_eq!(
            std::fs::read_to_string(out_bom.join("routing_policy.json")).unwrap(),
            body
        );

        // 口令错误仍按原错误文案拒绝；只剥一层 BOM，两层仍按格式错误拒绝。
        assert_eq!(
            import_encrypted_bundle(&out_bom, &with_bom, "wrong-pass").unwrap_err(),
            "备份口令错误或数据已损坏"
        );
        let double_bom = format!("\u{feff}\u{feff}{bundle}");
        let err = import_encrypted_bundle(&out_bom, &double_bom, "secret-1234").unwrap_err();
        assert!(err.starts_with("备份格式解析失败:"), "err={err}");

        for d in [&dir, &out_plain, &out_bom] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// v0.2.573：备份口令先 trim 再仅剥一层前导 UTF-8 BOM 再 trim；导入/导出/派生三处同口径。
    #[test]
    fn v573_trim_backup_passphrase_strips_single_bom_and_keeps_plain() {
        // 算式：trim → strip_prefix('\u{feff}') 仅剥一层 → 再 trim；无 BOM 时与旧 passphrase.trim() 逐字节一致。
        assert_eq!(trim_backup_passphrase("secret-1234"), "secret-1234");
        assert_eq!(trim_backup_passphrase("  secret-1234 \t\n"), "secret-1234");
        assert_eq!(trim_backup_passphrase(""), "");
        assert_eq!(trim_backup_passphrase("   \t"), "");
        // 单个前导 BOM（含被空白包住）剥掉。
        assert_eq!(trim_backup_passphrase("\u{feff}secret-1234"), "secret-1234");
        assert_eq!(trim_backup_passphrase(" \u{feff} secret-1234 \n"), "secret-1234");
        // 仅 BOM / BOM+空白 → 空串（len 0 < 4 → 两侧都报“口令长度至少 4 个字符”）。
        assert_eq!(trim_backup_passphrase("\u{feff}"), "");
        assert_eq!(trim_backup_passphrase(" \u{feff} "), "");
        // 只剥一层：双 BOM 剩下的那个 BOM 仍计 3 字节，所以 "\u{feff}abc" 归一后长度 = 3 + 3 = 6 字节 ≥ 4。
        assert_eq!(trim_backup_passphrase("\u{feff}\u{feff}abc"), "\u{feff}abc");
        assert_eq!(trim_backup_passphrase("\u{feff}\u{feff}abc").len(), 6);
        // 中间 BOM 不剥。
        assert_eq!(trim_backup_passphrase("sec\u{feff}ret"), "sec\u{feff}ret");
    }

    #[test]
    fn v573_backup_passphrase_bom_normalized_on_both_export_and_import() {
        let dir = std::env::temp_dir().join(format!("gw_bak_v573_in_{}", std::process::id()));
        let out_bom_pass = std::env::temp_dir().join(format!("gw_bak_v573_out_bp_{}", std::process::id()));
        let out_plain = std::env::temp_dir().join(format!("gw_bak_v573_out_plain_{}", std::process::id()));
        let out_double = std::env::temp_dir().join(format!("gw_bak_v573_out_double_{}", std::process::id()));
        for d in [&dir, &out_bom_pass, &out_plain, &out_double] {
            let _ = std::fs::remove_dir_all(d);
        }
        std::fs::create_dir_all(&dir).unwrap();
        let body = "{\"strategy\":\"smart\"}";
        std::fs::write(dir.join("routing_policy.json"), body).unwrap();

        // 导出用带一个前导 BOM 的口令 → 归一成 "secret-1234"；用纯口令可解开。
        let bundle_bom = export_encrypted_bundle(&dir, "\u{feff}secret-1234").unwrap();
        let bundle_plain = export_encrypted_bundle(&dir, "secret-1234").unwrap();
        let r1 = import_encrypted_bundle(&out_plain, &bundle_plain, "secret-1234").unwrap();
        assert_eq!(r1, vec!["routing_policy.json".to_string()]);
        assert_eq!(std::fs::read_to_string(out_plain.join("routing_policy.json")).unwrap(), body);
        // 带 BOM 导出的包用纯口令（或 trim 后带 BOM 的口令）解开。
        let r2 = import_encrypted_bundle(&out_bom_pass, &bundle_bom, " secret-1234 ").unwrap();
        assert_eq!(r2, vec!["routing_policy.json".to_string()]);
        assert_eq!(std::fs::read_to_string(out_bom_pass.join("routing_policy.json")).unwrap(), body);
        assert!(import_encrypted_bundle(
            &out_bom_pass,
            &bundle_plain,
            "\u{feff}secret-1234"
        )
        .is_ok());
        // 仅 BOM / BOM+空白口令两侧都按过短拒绝，且不落盘。
        for bad in ["\u{feff}", "\u{feff}   "] {
            assert!(export_encrypted_bundle(&dir, bad).is_err(), "export {bad:?}");
            assert!(
                import_encrypted_bundle(&out_double, &bundle_plain, bad).is_err(),
                "import {bad:?}"
            );
        }
        assert!(!out_double.exists());
        // 只剥一层：双 BOM 口令归一为 "\u{feff}secret-1234"，与单 BOM / 纯口令派生不同 → 解不开。
        let err = import_encrypted_bundle(
            &out_double,
            &bundle_plain,
            "\u{feff}\u{feff}secret-1234",
        )
        .unwrap_err();
        assert_eq!(err, "备份口令错误或数据已损坏");
        assert!(!out_double.exists());

        for d in [&dir, &out_bom_pass, &out_plain, &out_double] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// v0.2.574：备份信封源文本先 trim 再仅剥一层前导 BOM；常规 JSON 逐字节不变。
    #[test]
    fn v574_clean_bundle_json_trims_then_strips_single_bom() {
        // 算式：trim → strip_prefix('\u{feff}') 仅剥一层。常规 JSON 以 '{' 开头，trim 不动。
        assert_eq!(clean_bundle_json("{\"a\":1}"), "{\"a\":1}");
        assert_eq!(clean_bundle_json("  {\"a\":1}\n"), "{\"a\":1}");
        assert_eq!(clean_bundle_json(""), "");
        assert_eq!(clean_bundle_json(" \r\n\t"), "");
        // 单个前导 BOM（含被空白/换行包住）剥掉；函数只剥一层 BOM、不再二次 trim，BOM 后的空格保留。
        assert_eq!(clean_bundle_json("\u{feff}{\"a\":1}"), "{\"a\":1}");
        assert_eq!(clean_bundle_json(" \u{feff} {\"a\":1} \n"), " {\"a\":1}");
        assert_eq!(clean_bundle_json(" \u{feff}{\"a\":1} \n"), "{\"a\":1}");
        // 仅 BOM / BOM+空白 → 空串（serde_json 报格式错误）。
        assert_eq!(clean_bundle_json("\u{feff}"), "");
        assert_eq!(clean_bundle_json(" \u{feff}\t"), "");
        // 只剥一层：双 BOM 剩一个 BOM（长度 = 3 + 7 = 10 字节），不静默吞第二层。
        assert_eq!(clean_bundle_json("\u{feff}\u{feff}{\"a\":1}"), "\u{feff}{\"a\":1}");
        assert_eq!(clean_bundle_json("\u{feff}\u{feff}{\"a\":1}").len(), 10);
        // BOM 在 JSON 之后（非前导）不剥。
        assert_eq!(clean_bundle_json("{\"a\":1}\u{feff}"), "{\"a\":1}\u{feff}");
    }

    /// v0.2.574：信封外层带空白/换行 + 前导 BOM 的 bundle 仍能导入；双 BOM 仍拒绝且不落盘。
    #[test]
    fn v574_import_bundle_tolerates_outer_ws_and_single_bom_only() {
        let dir = std::env::temp_dir().join(format!("gw_bak_v574_in_{}", std::process::id()));
        let out_ws = std::env::temp_dir().join(format!("gw_bak_v574_out_ws_{}", std::process::id()));
        let out_double = std::env::temp_dir().join(format!("gw_bak_v574_out_dbl_{}", std::process::id()));
        for d in [&dir, &out_ws, &out_double] {
            let _ = std::fs::remove_dir_all(d);
        }
        std::fs::create_dir_all(&dir).unwrap();
        let body = "{\"strategy\":\"smart\"}";
        std::fs::write(dir.join("routing_policy.json"), body).unwrap();
        let bundle = export_encrypted_bundle(&dir, "secret-1234").unwrap();

        // 换行 + BOM + 尾随换行：旧实现 serde_json 直接报格式错误；现在可导入并逐字节落盘。
        let wrapped = format!("\n \u{feff}{bundle}\r\n");
        let restored = import_encrypted_bundle(&out_ws, &wrapped, "secret-1234").unwrap();
        assert_eq!(restored, vec!["routing_policy.json".to_string()]);
        assert_eq!(std::fs::read_to_string(out_ws.join("routing_policy.json")).unwrap(), body);

        // 双 BOM：只剥一层，第二层仍让 serde_json 报格式错误，且不落盘。
        let double = format!("\u{feff}\u{feff}{bundle}");
        let err = import_encrypted_bundle(&out_double, &double, "secret-1234").unwrap_err();
        assert!(err.starts_with("备份格式解析失败:"), "err={err}");
        assert!(!out_double.exists());
        // 纯空白 / 仅 BOM 亦报格式错误且不落盘。
        for bad in ["", "  \n", "\u{feff}", " \u{feff} "] {
            let err = import_encrypted_bundle(&out_double, bad, "secret-1234").unwrap_err();
            assert!(err.starts_with("备份格式解析失败:"), "bad={bad:?} err={err}");
        }
        assert!(!out_double.exists());
        for d in [&dir, &out_ws, &out_double] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    // ---------- v0.2.575：云同步字段 kind/direction/url/s3_region 去空白 + 仅剥一层前导 BOM ----------

    #[test]
    fn v575_clean_sync_field_strips_single_bom_and_keeps_plain_inputs() {
        // 算式：t = raw.trim(); t.strip_prefix('\u{feff}').unwrap_or(t).trim()。
        // 常规无 BOM 字段与旧写法 raw.trim() 逐字节一致。
        assert_eq!(v575_clean_sync_field("webdav"), "webdav");
        assert_eq!(v575_clean_sync_field("  push \t\n"), "push");
        assert_eq!(v575_clean_sync_field("https://s3.example/b"), "https://s3.example/b");
        assert_eq!(v575_clean_sync_field(""), "");
        assert_eq!(v575_clean_sync_field("   \r\n\t"), "");
        // 一层前导 BOM（含 BOM 前后夹空白）被剥掉。
        assert_eq!(v575_clean_sync_field("\u{feff}webdav"), "webdav");
        assert_eq!(v575_clean_sync_field(" \u{feff} webdav \n"), "webdav");
        // 仅 BOM / BOM+空白 → 空串（回落默认分支 / 默认区域）。
        assert_eq!(v575_clean_sync_field("\u{feff}"), "");
        assert_eq!(v575_clean_sync_field(" \u{feff}\t"), "");
        // 只剥一层：双 BOM 剩一层，长度 = 原长 - 3 字节。
        assert_eq!(v575_clean_sync_field("\u{feff}\u{feff}webdav"), "\u{feff}webdav");
        assert_eq!(v575_clean_sync_field("\u{feff}\u{feff}webdav").len(), 9);
        // 中间 BOM 不动。
        assert_eq!(v575_clean_sync_field("we\u{feff}b"), "we\u{feff}b");
    }

    #[test]
    fn v575_s3_region_or_default_falls_back_only_when_blank() {
        // 算式：r = v575_clean_sync_field(raw)；r.is_empty() ? "us-east-1" : r。
        // 常规区域与旧写法 `if req.s3_region.is_empty() { "us-east-1" } else { &req.s3_region }` 一致。
        assert_eq!(v575_s3_region_or_default("us-west-2"), "us-west-2");
        assert_eq!(v575_s3_region_or_default("  ap-east-1 \n"), "ap-east-1");
        assert_eq!(v575_s3_region_or_default("\u{feff}eu-central-1"), "eu-central-1");
        assert_eq!(v575_s3_region_or_default(" \u{feff} sa-east-1 \t"), "sa-east-1");
        // 空 / 纯空白 / 纯 BOM / BOM+空白 → 回落 "us-east-1"。
        assert_eq!(v575_s3_region_or_default(""), "us-east-1");
        assert_eq!(v575_s3_region_or_default("   \t\r\n"), "us-east-1");
        assert_eq!(v575_s3_region_or_default("\u{feff}"), "us-east-1");
        assert_eq!(v575_s3_region_or_default(" \u{feff} "), "us-east-1");
        // 双 BOM 只剥一层：剩 "\u{feff}x" 非空，不回落到默认区域（原样保留第二层 BOM）。
        assert_eq!(v575_s3_region_or_default("\u{feff}\u{feff}x"), "\u{feff}x");
        // 反序列化入口仍接受带 BOM 的 JSON 字段，交由 sync_cloud 的归一处理。
        let t: CloudSyncTarget = serde_json::from_value(json!({
            "kind": "\u{feff}s3",
            "direction": " push ",
            "url": " https://s3.example/b/k ",
            "s3_region": "\u{feff}",
            "passphrase": "secret-1234"
        }))
        .unwrap();
        assert_eq!(v575_clean_sync_field(&t.kind), "s3");
        assert_eq!(v575_clean_sync_field(&t.direction), "push");
        assert_eq!(v575_clean_sync_field(&t.url), "https://s3.example/b/k");
        assert_eq!(v575_s3_region_or_default(&t.s3_region), "us-east-1");
    }

    // ---------- v0.2.595：解压读取上限 take 字节数（上限 + 1，饱和） ----------
    #[test]
    fn v595_bundle_take_limit_branches() {
        // 常规上限：16 MiB 上限 → 多读 1 字节探测超限。
        const CAP16: u64 = 16 * 1024 * 1024;
        assert_eq!(v595_bundle_take_limit(CAP16), CAP16 + 1);
        assert_eq!(v595_bundle_take_limit(0), 1);
        assert_eq!(v595_bundle_take_limit(1), 2);
        // 边界：u64::MAX 饱和停在 u64::MAX，不溢出、不 panic。
        assert_eq!(v595_bundle_take_limit(u64::MAX), u64::MAX);
        assert_eq!(v595_bundle_take_limit(u64::MAX - 1), u64::MAX);
        // 与旧式 `MAX + 1` 在常规区间逐值一致。
        for cap in [0u64, 1, 1024, CAP16, u32::MAX as u64] {
            assert_eq!(v595_bundle_take_limit(cap), cap + 1);
        }
        let obj = json!({ "take": v595_bundle_take_limit(CAP16) });
        assert_eq!(obj["take"].as_u64(), Some(CAP16 + 1));
    }

    // ---------- v0.2.650：备份口令长度下限 len < 4 抽成纯函数 v650_passphrase_too_short ----------
    #[test]
    fn v650_passphrase_too_short_matches_inline_and_edges() {
        use super::v650_passphrase_too_short;
        // 旧内联式 `n < 4` 对照：浅常量逐值一致。
        for n in [0usize, 1, 2, 3, 4, 5, 100] {
            assert_eq!(v650_passphrase_too_short(n), n < 4, "n={n}");
        }
        // 阈值两侧：3 为过短 true，4 为 false。
        let short: usize = 3;
        let enough: usize = 4;
        assert!(v650_passphrase_too_short(short));
        assert!(!v650_passphrase_too_short(enough));
        // 深常量：usize::MAX 与 usize::MAX - 1 均为 false（18446744073709551615 / ...614）。
        let max = usize::MAX;
        assert!(!v650_passphrase_too_short(max));
        assert!(!v650_passphrase_too_short(max - 1));
        assert_eq!(v650_passphrase_too_short(max), max < 4);
        assert_eq!(v650_passphrase_too_short(max - 1), (max - 1) < 4);
        // 实际口令按 UTF-8 字节长度走同一判定：空/单字节/双字节/三字节中文均过短。
        for s in ["", "a", "ab", "abc", "密", "密码"] {
            assert_eq!(
                v650_passphrase_too_short(s.len()),
                s.len() < 4,
                "s={s:?} len={}",
                s.len()
            );
            assert_eq!(v650_passphrase_too_short(s.len()), s.len() < 4);
        }
        assert_eq!("密".len(), 3);
        assert!(v650_passphrase_too_short("密".len()));
        assert!(!v650_passphrase_too_short("a密".len()));
        assert!(!v650_passphrase_too_short("abcd".len()));
        // json 侧验证：数值/布尔放入对象后按字段断言。
        let obj = serde_json::json!({
            "short": v650_passphrase_too_short(short),
            "enough": v650_passphrase_too_short(enough),
            "max": v650_passphrase_too_short(max),
            "max_value": max,
        });
        assert_eq!(obj["short"].as_bool(), Some(true));
        assert_eq!(obj["enough"].as_bool(), Some(false));
        assert_eq!(obj["max"].as_bool(), Some(false));
        assert_eq!(obj["max_value"].as_u64(), Some(18_446_744_073_709_551_615));
    }
}
