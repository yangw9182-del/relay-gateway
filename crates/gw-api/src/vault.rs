//! P5: 本地凭证保险库 —— 用 Windows DPAPI（`CryptProtectData`，用户态绑定）加密
//! 存放不该以明文落在磁盘上的小秘密（入口密钥副本、订阅 refresh token、Webhook 签名等）。
//!
//! 设计约束（与 Python 侧共存的硬红线）：
//! * **绝不写入 `gateway_config.json`**。Python 版照样读写它，任何 Rust 侧字段变化
//!   都可能把 Python 的字段抹掉。保险库是独立文件 `vault.bin`，与配置文件无关。
//! * 默认关闭：没有 `vault.bin` 时零文件句柄、零内存、零后台线程。
//! * 明文只在校验/取出那一刻存在，取完立即丢弃；`lock()` 可主动清空内存副本。
//! * 非 Windows / DPAPI 失败时退化为 AES-256-GCM + 机器绑定密钥（`sha2` 派生），
//!   保证同一台机器能解开、换机解不开。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use parking_lot::RwLock;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// 文件头：`GWV1` + 后端标记。
const MAGIC: &[u8; 4] = b"GWV1";
const BACKEND_DPAPI: u8 = 1;
const BACKEND_AES: u8 = 2;
/// AES-GCM nonce 长度（96 bit）。
const NONCE_LEN: usize = 12;

#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;

    #[repr(C)]
    pub struct DataBlob {
        pub cb_data: u32,
        pub pb_data: *mut u8,
    }

    pub const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    extern "system" {
        pub fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *const c_void,
            p_prompt_struct: *const c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
        pub fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *const c_void,
            p_prompt_struct: *const c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    /// 用当前 Windows 用户身份加密（同机同用户才能解）。
    pub fn protect(plain: &[u8]) -> Option<Vec<u8>> {
        let mut out = DataBlob { cb_data: 0, pb_data: std::ptr::null_mut() };
        let input = DataBlob {
            cb_data: plain.len() as u32,
            // DPAPI 不修改输入，这里借用一份可变指针是安全的
            pb_data: plain.as_ptr() as *mut u8,
        };
        let ok = unsafe {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 || out.pb_data.is_null() {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(out.pb_data, out.cb_data as usize) }.to_vec();
        unsafe {
            LocalFree(out.pb_data as *mut c_void);
        }
        Some(bytes)
    }

    /// 解密；密钥或用户不匹配时返回 `None`（不 panic）。
    pub fn unprotect(sealed: &[u8]) -> Option<Vec<u8>> {
        let mut out = DataBlob { cb_data: 0, pb_data: std::ptr::null_mut() };
        let input = DataBlob {
            cb_data: sealed.len() as u32,
            pb_data: sealed.as_ptr() as *mut u8,
        };
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 || out.pb_data.is_null() {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(out.pb_data, out.cb_data as usize) }.to_vec();
        unsafe {
            LocalFree(out.pb_data as *mut c_void);
        }
        Some(bytes)
    }
}

/// 机密条目：名字 → 值。只在内存里以 `HashMap` 形式短时存在。
pub type Secrets = std::collections::BTreeMap<String, String>;

/// v0.2.568：条目名归一 —— 去掉首尾空白，再去掉首尾可能被编辑器/配置带入的 UTF-8 BOM
/// （`\u{feff}`），之后再次 trim。无空白无 BOM 的常规输入逐字节原样返回。
fn trim_entry_name(name: &str) -> &str {
    name.trim()
        .trim_matches('\u{feff}')
        .trim()
}

pub struct VaultStore {
    path: PathBuf,
    /// 是否存在 `vault.bin`（存在才允许读写，关闭时零开销）
    enabled: AtomicBool,
    /// 解锁后的内存副本；`lock()` 置空
    cache: RwLock<Option<Secrets>>,
}

impl VaultStore {
    /// 惰性打开：只做一次 `is_file()`，不读盘、不解密。
    pub fn open_lazy(cfg_dir: &Path) -> Arc<Self> {
        let path = cfg_dir.join("vault.bin");
        let enabled = path.is_file();
        Arc::new(Self {
            path,
            enabled: AtomicBool::new(enabled),
            cache: RwLock::new(None),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// 面板展示用：不泄密，只给名字与后端类型。
    pub fn status(&self) -> Value {
        let backend = self.backend_label();
        let names: Vec<String> = self
            .load()
            .map(|s| s.keys().cloned().collect())
            .unwrap_or_default();
        json!({
            "enabled": self.enabled(),
            "backend": backend,
            "count": names.len(),
            "names": names,
            "path": self.path.display().to_string(),
            "cached": self.cache.read().is_some(),
        })
    }

    fn backend_label(&self) -> &'static str {
        // §4.637：文件头至少要有「4 字节 MAGIC + 1 字节后端 + 1 字节负载」才能算
        // 有效密文（与 `unseal` 的 `raw.len() < 6` 门槛一致）。5 字节残文件若仍报
        // dpapi/aes-gcm 会让面板误以为保险库可用，实际永远解不开。
        match std::fs::read(&self.path) {
            Ok(bytes) if bytes.len() >= 6 && bytes[..4] == *MAGIC => match bytes[4] {
                BACKEND_DPAPI => "dpapi",
                BACKEND_AES => "aes-gcm",
                _ => "unknown",
            },
            _ => "none",
        }
    }

    /// 读取并解密全部条目；失败返回空表（不报错打断面板）。
    pub fn load(&self) -> Option<Secrets> {
        if !self.enabled() {
            return None;
        }
        if let Some(c) = self.cache.read().as_ref() {
            return Some(c.clone());
        }
        let raw = std::fs::read(&self.path).ok()?;
        let plain = unseal(&raw)?;
        let secrets: Secrets = serde_json::from_slice(&plain).ok()?;
        *self.cache.write() = Some(secrets.clone());
        Some(secrets)
    }

    /// 严格读取：**写路径专用**，区分「还没有保险库」与「有但读不出来」。
    ///
    /// `load()` 把两种情况都折成 `None`，过去 `set()/delete()` 用
    /// `load().unwrap_or_default()` 起步再整表覆写 —— 一旦 `vault.bin` 损坏、
    /// DPAPI 换了用户、AES 密钥派生失败，就会拿空表覆盖掉用户的全部密钥，
    /// 而且是不可恢复的数据丢失。写路径现在走这里：
    ///
    /// * `Ok(empty)` —— 文件不存在（首次写入），从空表起步是正确语义；
    /// * `Err(原因)` —— 文件存在但解不开/解析失败，**放弃本次写入**，
    ///   旧文件原样保留，报错交还调用方（UI 会显示为一次失败的写入）。
    fn load_checked(&self) -> Result<Secrets, String> {
        if !self.enabled() {
            // `enabled` 只在 `open_lazy` 与成功写入后置位；文件被外部删掉时
            // 状态可能还是 true，所以这里再看一眼磁盘。
            if !self.path.exists() {
                return Ok(Secrets::new());
            }
        }
        if let Some(c) = self.cache.read().as_ref() {
            return Ok(c.clone());
        }
        let raw = std::fs::read(&self.path).map_err(|e| format!("保险库读取失败：{e}"))?;
        let plain = unseal(&raw).ok_or("保险库解密失败：文件损坏或不属于当前用户/机器")?;
        let secrets: Secrets = serde_json::from_slice(&plain)
            .map_err(|e| format!("保险库内容解析失败：{e}"))?;
        *self.cache.write() = Some(secrets.clone());
        Ok(secrets)
    }

    /// 取单条（不存在或未启用返回 None）。条目名与 `set` 同口径 trim，避免 `" token "` 取不到刚写入的 `"token"`。
    /// v0.2.568：改名走 `trim_entry_name`（首尾空白 + BOM 归一）。
    pub fn get(&self, name: &str) -> Option<String> {
        self.load()?.get(trim_entry_name(name)).cloned()
    }

    /// 写入/覆盖一条。返回是否成功。
    ///
    /// 走 `load_checked`：**读不出旧内容就拒绝写入**，绝不拿空表把用户密钥
    /// 整表覆盖（详见 `load_checked` 的注释）。
    pub fn set(&self, name: &str, value: &str) -> Result<(), String> {
        // v0.2.568：条目名走 `trim_entry_name`（首尾空白 + BOM 归一）。
        let name = trim_entry_name(name);
        if name.is_empty() {
            return Err("条目名不能为空".into());
        }
        let mut secrets = self.load_checked()?;
        secrets.insert(name.to_string(), value.to_string());
        self.write_all(&secrets)
    }

    /// 删除一条。同样走 `load_checked`：读不出旧内容时不会误判「删完就空了」
    /// 而把整个 `vault.bin` 删掉。
    pub fn delete(&self, name: &str) -> Result<(), String> {
        let mut secrets = self.load_checked()?;
        // 与 `set`一致先 trim：旧写法 `set(" token ", v)` 存成 `token`，再 `delete(" token ")` 静默删不掉。
        // v0.2.568：条目名走 `trim_entry_name`（首尾空白 + BOM 归一）。
        secrets.remove(trim_entry_name(name));
        if secrets.is_empty() {
            if self.path.exists() {
                std::fs::remove_file(&self.path).map_err(|e| e.to_string())?;
            }
            self.enabled.store(false, Ordering::Relaxed);
            *self.cache.write() = None;
            return Ok(());
        }
        self.write_all(&secrets)
    }

    /// 清空内存明文副本（不删文件）。
    pub fn lock(&self) {
        *self.cache.write() = None;
    }

    fn write_all(&self, secrets: &Secrets) -> Result<(), String> {
        if let Some(p) = self.path.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let plain = serde_json::to_vec(secrets).map_err(|e| e.to_string())?;
        let sealed = seal(&plain).ok_or("加密失败：DPAPI 与 AES-GCM 均不可用")?;
        // 先写临时文件再改名：崩溃时不会留下半截保险库，把用户密钥一起毁掉。
        // Windows 上 rename 到已存在文件会失败，必须走「先删再改名」的原子替换。
        let tmp = self.path.with_extension("bin.tmp");
        std::fs::write(&tmp, &sealed).map_err(|e| e.to_string())?;
        match std::fs::rename(&tmp, &self.path) {
            Ok(()) => {}
            Err(_) => {
                let _ = std::fs::remove_file(&self.path);
                std::fs::rename(&tmp, &self.path).map_err(|e| e.to_string())?;
            }
        }
        self.enabled.store(true, Ordering::Relaxed);
        *self.cache.write() = Some(secrets.clone());
        Ok(())
    }
}

/// 加密：优先 DPAPI，失败退回 AES-256-GCM。
fn seal(plain: &[u8]) -> Option<Vec<u8>> {
    #[cfg(windows)]
    {
        if let Some(ct) = dpapi::protect(plain) {
            let mut out = Vec::with_capacity(5 + ct.len());
            out.extend_from_slice(MAGIC);
            out.push(BACKEND_DPAPI);
            out.extend_from_slice(&ct);
            return Some(out);
        }
    }
    aes_seal(plain)
}

/// v0.2.651：`unseal` 的密文头最短长度门槛 —— 把旧内联条件
/// `raw.len() < 6 || &raw[..4] != MAGIC` 里的长度判据抽成纯函数。
/// 返回 `true` 表示旧条件「过短（或不足 4 字节 MAGIC）」成立；
/// 调用点：`unseal` 开头 `if v651_unseal_too_short(raw) || &raw[..4] != MAGIC`。
/// 常规 >= 6 字节密文与原式逐位一致；< 6 返回 true 直接不猜。
pub fn v651_unseal_too_short(raw: &[u8]) -> bool {
    raw.len() < 6
}

/// 解密：按文件头选择后端。
fn unseal(raw: &[u8]) -> Option<Vec<u8>> {
    if v651_unseal_too_short(raw) || &raw[..4] != MAGIC {
        return None;
    }
    match raw[4] {
        BACKEND_DPAPI => {
            #[cfg(windows)]
            {
                return dpapi::unprotect(&raw[5..]);
            }
            #[cfg(not(windows))]
            {
                return None;
            }
        }
        BACKEND_AES => aes_unseal(&raw[5..]),
        _ => None,
    }
}

/// 机器绑定密钥：机器 GUID（Windows）/ 主机名+用户名（其它平台）派生一次。
fn machine_key() -> [u8; 32] {
    let mut seed = String::from("relay-gateway-vault-v1|");
    seed.push_str(&machine_fingerprint());
    let mut h = Sha256::new();
    h.update(seed.as_bytes());
    let d = h.finalize();
    let mut k = [0u8; 32];
    k.copy_from_slice(&d);
    k
}

fn machine_fingerprint() -> String {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_LOCAL_MACHINE;
        use winreg::RegKey;
        if let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\Microsoft\Cryptography")
        {
            if let Ok(guid) = k.get_value::<String, _>("MachineGuid") {
                if !guid.trim().is_empty() {
                    return guid.trim().to_string();
                }
            }
        }
    }
    let host = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "localhost".into());
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "user".into());
    format!("{host}|{user}")
}

fn aes_seal(plain: &[u8]) -> Option<Vec<u8>> {
    let key = machine_key();
    let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
    // nonce：时间戳 + 进程内计数，足以避免同机小规模重复（保险库写入频率极低）
    let mut nonce = [0u8; NONCE_LEN];
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    nonce[..8].copy_from_slice(&now.to_le_bytes());
    nonce[8..].copy_from_slice(&(std::process::id() as u32).to_le_bytes());
    let ct = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload { msg: plain, aad: MAGIC },
        )
        .ok()?;
    let mut out = Vec::with_capacity(5 + NONCE_LEN + ct.len());
    out.extend_from_slice(MAGIC);
    out.push(BACKEND_AES);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Some(out)
}

fn aes_unseal(body: &[u8]) -> Option<Vec<u8>> {
    if body.len() <= NONCE_LEN {
        return None;
    }
    let (nonce, ct) = body.split_at(NONCE_LEN);
    let key = machine_key();
    let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
    cipher
        .decrypt(
            Nonce::from_slice(nonce),
            Payload { msg: ct, aad: MAGIC },
        )
        .ok()
}

/// 保险库里的里氏条目列表（面板/备份用，不含值）。
pub fn redacted(secrets: &Secrets) -> Value {
    let items: Vec<Value> = secrets
        .iter()
        .map(|(k, v)| {
            json!({
                "name": k,
                "value_len": v.len(),
                "hint": mask_hint(v),
            })
        })
        .collect();
    json!(items)
}

/// v0.2.584：掩码星号个数抽成纯函数。
///
/// - `n <= 4`：整串掩码，至少 1 个星号（`n.max(1)`，空串退化守卫也返回 1）；
/// - `n > 4`：中间 `(n - 4).min(8)` 个星号（`saturating_sub` 防止极端下溢）。
fn v584_mask_stars(n: usize) -> usize {
    if n <= 4 {
        n.max(1)
    } else {
        n.saturating_sub(4).min(8)
    }
}

/// 只回显首尾各 2 字符，中间一律掩码。
fn mask_hint(v: &str) -> String {
    let n = v.chars().count();
    if n <= 4 {
        return "*".repeat(v584_mask_stars(n));
    }
    let head: String = v.chars().take(2).collect();
    let tail: String = v.chars().skip(n - 2).collect();
    format!("{head}{}{tail}", "*".repeat(v584_mask_stars(n)))
}

/// 常用条目标签名（约定俗成，仅作文档提示）。
pub const KNOWN_NAMES: &[(&str, &str)] = &[
    ("entry_key", "入口密钥副本（仅备份用，配置文件仍是唯一真源）"),
    ("sub_refresh_token", "订阅账号 refresh token"),
    ("webhook_signing_secret", "Webhook 签名密钥"),
    ("bun_plugin_token", "Bun 插件访问令牌"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("gw_vault_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn disabled_vault_has_zero_state() {
        let d = tmp_dir("off");
        let v = VaultStore::open_lazy(&d);
        assert!(!v.enabled());
        assert!(v.get("x").is_none());
        assert_eq!(v.status()["count"], 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn roundtrip_set_get_delete_and_lock() {
        let d = tmp_dir("rt");
        let v = VaultStore::open_lazy(&d);
        v.set("token", "sk-secret-value").unwrap();
        assert!(v.enabled());
        assert!(d.join("vault.bin").is_file());
        assert_eq!(v.get("token").as_deref(), Some("sk-secret-value"));

        v.lock();
        assert!(v.cache.read().is_none());
        // 锁内存后仍能从密文重新解出
        assert_eq!(v.get("token").as_deref(), Some("sk-secret-value"));

        // 换一个进程实例（重新 open）仍可解
        let v2 = VaultStore::open_lazy(&d);
        assert_eq!(v2.get("token").as_deref(), Some("sk-secret-value"));

        v2.delete("token").unwrap();
        assert!(!v2.enabled());
        assert!(!d.join("vault.bin").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn plaintext_never_hits_disk() {
        let d = tmp_dir("plain");
        let v = VaultStore::open_lazy(&d);
        v.set("k", "VERY-UNIQUE-PLAINTEXT-42").unwrap();
        let raw = std::fs::read(d.join("vault.bin")).unwrap();
        let hay = String::from_utf8_lossy(&raw);
        assert!(!hay.contains("VERY-UNIQUE-PLAINTEXT-42"), "密文里出现了明文");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn corrupted_vault_refuses_write_instead_of_wipe() {
        let d = tmp_dir("corrupt");
        let v = VaultStore::open_lazy(&d);
        v.set("token", "ORIGINAL-SECRET-77").unwrap();
        let path = d.join("vault.bin");
        let before = std::fs::read(&path).unwrap();

        // 模拟文件损坏 / 换用户 / 换机器导致解不开
        let mut broken = before.clone();
        let n = broken.len();
        broken[n - 1] ^= 0xFF;
        std::fs::write(&path, &broken).unwrap();

        let v2 = VaultStore::open_lazy(&d);
        // 读侧保持宽松：面板展示不中断，只是看见空列表
        assert_eq!(v2.status()["count"], 0);

        // 写侧必须 fail-closed：报错且**不**覆盖原文件
        let err = v2.set("another", "x").unwrap_err();
        assert!(err.contains("解密失败") || err.contains("解析失败"), "err={err}");
        assert_eq!(std::fs::read(&path).unwrap(), broken, "损坏文件不得被空表覆盖");

        // 删除路径同理：不能误判「删完就空」把文件删掉
        assert!(v2.delete("token").is_err());
        assert!(path.exists(), "删除失败时文件必须保留");

        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn get_and_delete_trim_entry_name_like_set() {
        let d = tmp_dir("trim");
        let v = VaultStore::open_lazy(&d);
        v.set(" token ", "v1").unwrap();
        assert_eq!(v.get("token").as_deref(), Some("v1"));
        assert_eq!(v.get(" token ").as_deref(), Some("v1"), "读取同样应容忍首尾空白");
        v.set("other", "v2").unwrap();
        v.delete(" token ").unwrap();
        assert!(v.get("token").is_none());
        assert_eq!(v.get("other").as_deref(), Some("v2"), "无关条目不受影响");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn mask_hint_keeps_ends_only() {
        assert_eq!(mask_hint("abc"), "***");
        assert_eq!(mask_hint("abcdef"), "ab**ef");
        let long = mask_hint("abcdefghijklmnop");
        assert!(long.starts_with("ab") && long.ends_with("op"));
        assert!(!long.contains('m'));
    }

    // ---- §4.637：unseal / backend_label 边界（坏头、截断、AES 篡改、5 字节残文件）----
    #[test]
    fn unseal_and_backend_label_reject_truncated_or_tampered_blobs() {
        let d = tmp_dir("unseal");
        let v = VaultStore::open_lazy(&d);
        let p = d.join("vault.bin");

        // unseal：过短、错 MAGIC、未知后端一律 None。
        assert!(unseal(b"").is_none());
        assert!(unseal(b"GWV1").is_none());
        assert!(unseal(b"GWV1\x02").is_none());
        assert!(unseal(b"XXXX\x02\x00\x00\x00\x00\x00\x00").is_none());
        assert!(unseal(b"GWV1\x99\x00\x00\x00\x00\x00\x00").is_none());

        // 5 字节残文件（MAGIC + 后端标记，无负载）：面板不得报 dpapi/aes-gcm。
        std::fs::write(&p, b"GWV1\x02").unwrap();
        assert_eq!(v.status()["backend"].as_str(), Some("none"));
        assert!(unseal(&std::fs::read(&p).unwrap()).is_none());

        // 6 字节但后端未知 → backend_label 为 unknown（文件头格式正确）。
        std::fs::write(&p, b"GWV1\x99\x00").unwrap();
        assert_eq!(v.status()["backend"].as_str(), Some("unknown"));

        // AES 后端：自加密可解，篡改密文必须失败而不是返回错误明文。
        let plain = b"secret-payload-42";
        let sealed = aes_seal(plain).expect("aes_seal 必须可用");
        assert!(sealed.len() > 6);
        assert_eq!(&sealed[..4], b"GWV1");
        assert_eq!(sealed[4], BACKEND_AES);
        assert_eq!(unseal(&sealed).as_deref(), Some(&plain[..]));
        assert_eq!(aes_unseal(&sealed[5..]).as_deref(), Some(&plain[..]));

        let mut tampered = sealed.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xFF;
        assert!(unseal(&tampered).is_none(), "篡改密文不得通过认证");

        // 长度不足 nonce + tag 的 AES 负载直接拒绝。
        assert!(aes_unseal(&sealed[5..17]).is_none());

        let _ = std::fs::remove_dir_all(&d);
    }

    // ---- v0.2.568：条目名 BOM/空白归一（trim_entry_name），无 BOM 常规输入逐位不变 ----
    #[test]
    fn v568_trim_entry_name_strips_whitespace_and_bom() {
        // 手算：常规名无首尾空白/无 BOM → 原样返回。
        assert_eq!(trim_entry_name("token"), "token");
        assert_eq!(trim_entry_name("entry_key"), "entry_key");
        // 仅首尾空白：与旧 trim 完全一致。
        assert_eq!(trim_entry_name(" token "), "token");
        assert_eq!(trim_entry_name("\t\r\nkey\n"), "key");
        // 纯空白仍是空串（set 会以「条目名不能为空」拒绝）。
        assert_eq!(trim_entry_name("   "), "");
        assert_eq!(trim_entry_name(""), "");
        // 首部 BOM：剥掉后得到常规名。
        assert_eq!(trim_entry_name("\u{feff}token"), "token");
        // 尾部 BOM：旧 trim 不剥 BOM，新函数剥掉；内部 BOM 原样保留。
        assert_eq!(trim_entry_name("token\u{feff}"), "token");
        assert_eq!(trim_entry_name(" a\u{feff}b "), "a\u{feff}b");
        // BOM 与空白混合在首尾（先 trim 空白 → 去 BOM → 再 trim 空白）。
        assert_eq!(trim_entry_name(" \u{feff} token \u{feff} "), "token");
        // 单独一个 BOM 归一后为空串。
        assert_eq!(trim_entry_name("\u{feff}"), "");
        assert_eq!(trim_entry_name(" \u{feff} "), "");

        // 入库路径同口径：带 BOM/空白的名字写入后可用纯名读取、删除。
        let d = tmp_dir("v568_bom");
        let v = VaultStore::open_lazy(&d);
        assert_eq!(v.set("\u{feff}", "x"), Err("条目名不能为空".to_string()));
        assert_eq!(v.set("   ", "x"), Err("条目名不能为空".to_string()));
        v.set(" \u{feff}token\u{feff} ", "v-bom").unwrap();
        assert_eq!(v.get("token").as_deref(), Some("v-bom"));
        assert_eq!(v.get("\u{feff}token ").as_deref(), Some("v-bom"));
        v.delete("\u{feff} token ").unwrap();
        assert!(v.get("token").is_none());
        assert!(!v.enabled());
        let _ = std::fs::remove_dir_all(&d);
    }

    // ---- v0.2.584：mask_hint 星号个数纯函数（逐条手算） ----
    #[test]
    fn v584_mask_stars_matches_inline_and_guards_edges() {
        // n <= 4：整串掩码，且空串退化守卫为 1。
        assert_eq!(v584_mask_stars(0), 1);
        assert_eq!(v584_mask_stars(1), 1);
        assert_eq!(v584_mask_stars(3), 3);
        assert_eq!(v584_mask_stars(4), 4);
        // n > 4：中间 (n-4).min(8) 个星号。
        assert_eq!(v584_mask_stars(5), 1);
        assert_eq!(v584_mask_stars(11), 7);
        assert_eq!(v584_mask_stars(12), 8);
        assert_eq!(v584_mask_stars(13), 8);
        assert_eq!(v584_mask_stars(16), 8);
        assert_eq!(v584_mask_stars(100), 8);
        // usize::MAX：饱和减后 min(8) 封顶 8。
        assert_eq!(v584_mask_stars(usize::MAX), 8);
        // mask_hint 端到端口径不变。
        assert_eq!(mask_hint("abc"), "***");
        assert_eq!(mask_hint("abcdef"), "ab**ef");
        assert_eq!(mask_hint("abcdefghijklmnop"), "ab********op");
    }

    // ---------- v0.2.651：unseal 最短头长度门槛抽成纯函数 v651_unseal_too_short ----------

    #[test]
    fn v651_unseal_too_short_matches_inline_and_edges() {
        use super::v651_unseal_too_short;
        // 手算：长度 < 6 才视为过短（含 0 / 1 / 4 / 5 字节残文件）。
        assert!(v651_unseal_too_short(&[]));
        assert!(v651_unseal_too_short(&[0u8]));
        assert!(v651_unseal_too_short(b"GWVB"));
        assert!(v651_unseal_too_short(&[0u8, 1, 2, 3, 4]));
        // 长度 6 起不算过短（后续由 MAGIC / 后端字节决定）。
        assert!(!v651_unseal_too_short(&[0u8, 1, 2, 3, 4, 5]));
        assert!(!v651_unseal_too_short(&[7u8; 6]));
        assert!(!v651_unseal_too_short(&[7u8; 64]));
        // 与旧内联式 `raw.len() < 6` 逐长度一致（0..=40）。
        for n in 0usize..=40 {
            let raw = vec![0u8; n];
            let old = raw.len() < 6;
            assert_eq!(v651_unseal_too_short(&raw), old, "n={n}");
        }
        // 退化边界：极长切片仍按纯比较返回 false。
        assert!(!v651_unseal_too_short(&[0u8; 1025]));
        // 与常量 NONCE_LEN 无冲突（NONCE_LEN = 12 > 6）。
        assert!(NONCE_LEN > 6);
    }
}
