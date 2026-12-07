//! 分级子 Key (`ck_xxx`) 与每日配额/分组模型白名单（对齐 TraeWorkAssistant F-35 + magpie access）。
//!
//! 密钥采用 SHA/哈希摘要校验（不向 `/api/*` 输出完整明文），每日用量先改内存并打脏标记，
//! 避免高并发转发时每次请求触发整文件写放大。

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use gw_core::model::glob_match;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubKeyRecord {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub tail: String,
    pub hash: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub allowed_groups: Vec<String>,
    #[serde(default)]
    pub allowed_models: Vec<String>,
    #[serde(default)]
    pub daily_limit: u64,
    #[serde(default)]
    pub expires_at: Option<u64>,
    #[serde(default)]
    pub used_today: u64,
    #[serde(default)]
    pub day: String,
    #[serde(default)]
    pub total_reqs: u64,
    #[serde(default)]
    pub created_at: u64,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone)]
pub enum SubKeyAuth {
    /// 命中主密钥或账号密钥，无作用域限制
    Root,
    /// 命中分级子 Key，携带约束快照
    Scoped {
        id: String,
        allowed_groups: Vec<String>,
        allowed_models: Vec<String>,
    },
    /// 无效 Key
    Invalid,
    /// 超出当日限额
    QuotaExceeded { limit: u64 },
    /// 已过期
    Expired,
}

#[derive(Default, Serialize, Deserialize)]
struct KeyFile {
    #[serde(default)]
    keys: Vec<SubKeyRecord>,
}

pub struct KeyStore {
    path: PathBuf,
    keys: Mutex<Vec<SubKeyRecord>>,
    dirty: AtomicBool,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn utc_day() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

/// 生成 128-bit 不可逆指纹摘要（不依赖外部加密库，防止密钥明文落盘）。
pub fn hash_secret(secret: &str) -> String {
    let mut h1 = DefaultHasher::new();
    "rg-subkey-v1-a".hash(&mut h1);
    secret.hash(&mut h1);
    let a = h1.finish();

    let mut h2 = DefaultHasher::new();
    "rg-subkey-v1-b".hash(&mut h2);
    secret.len().hash(&mut h2);
    for b in secret.as_bytes().iter().rev() {
        b.hash(&mut h2);
    }
    let b = h2.finish();
    format!("{a:016x}{b:016x}")
}

fn gen_subkey_token(name: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let pid = std::process::id() as u64;
    let mut h1 = DefaultHasher::new();
    name.hash(&mut h1);
    nanos.hash(&mut h1);
    pid.hash(&mut h1);
    let a = h1.finish();

    let mut h2 = DefaultHasher::new();
    (nanos ^ 0x9e37_79b9_7f4a_7c15).hash(&mut h2);
    a.hash(&mut h2);
    let b = h2.finish();
    format!("ck_{a:016x}{b:012x}")
}

impl KeyStore {
    pub fn open(config_dir: &Path) -> Self {
        let path = config_dir.join("gateway_keys.json");
        let keys = std::fs::read(&path)
            .ok()
            .and_then(|raw| serde_json::from_slice::<KeyFile>(&raw).ok())
            .map(|f| f.keys)
            .unwrap_or_default();
        Self {
            path,
            keys: Mutex::new(keys),
            dirty: AtomicBool::new(false),
        }
    }

    /// 新建一个分级子 Key，仅在创建返回时吐出一次完整 `token`。
    pub fn create(
        &self,
        name: String,
        allowed_groups: Vec<String>,
        allowed_models: Vec<String>,
        daily_limit: u64,
        ttl_hours: Option<u64>,
    ) -> anyhow::Result<(SubKeyRecord, String)> {
        let clean_name = if name.trim().is_empty() {
            "sub-key".to_string()
        } else {
            name.trim().to_string()
        };
        let token = gen_subkey_token(&clean_name);
        let now = now_secs();
        let tail: String = token.chars().rev().take(4).collect::<String>().chars().rev().collect();
        let rec = SubKeyRecord {
            id: format!("k_{:x}", now & 0xffff_ffff),
            name: clean_name,
            prefix: token.chars().take(7).collect(),
            tail,
            hash: hash_secret(&token),
            enabled: true,
            allowed_groups: allowed_groups
                .into_iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            allowed_models: allowed_models
                .into_iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            daily_limit,
            expires_at: ttl_hours.filter(|h| *h > 0).map(|h| now + h * 3600),
            used_today: 0,
            day: utc_day(),
            total_reqs: 0,
            created_at: now,
        };
        {
            let mut g = self.keys.lock();
            g.push(rec.clone());
        }
        self.save_now()?;
        Ok((rec, token))
    }

    pub fn list_redacted(&self) -> Vec<Value> {
        let today = utc_day();
        let now = now_secs();
        let g = self.keys.lock();
        g.iter()
            .map(|k| {
                let used = if k.day == today { k.used_today } else { 0 };
                let expired = k.expires_at.is_some_and(|e| now >= e);
                json!({
                    "id": k.id,
                    "name": k.name,
                    "masked": format!("{}•••{}", k.prefix, k.tail),
                    "enabled": k.enabled,
                    "allowed_groups": k.allowed_groups,
                    "allowed_models": k.allowed_models,
                    "daily_limit": k.daily_limit,
                    "used_today": used,
                    "total_reqs": k.total_reqs,
                    "expires_at": k.expires_at,
                    "expired": expired,
                    "created_at": k.created_at,
                })
            })
            .collect()
    }

    pub fn toggle(&self, id: &str, enabled: bool) -> anyhow::Result<bool> {
        let hit = {
            let mut g = self.keys.lock();
            if let Some(rec) = g.iter_mut().find(|k| k.id == id) {
                rec.enabled = enabled;
                true
            } else {
                false
            }
        };
        if hit {
            self.save_now()?;
        }
        Ok(hit)
    }

    pub fn delete(&self, id: &str) -> anyhow::Result<bool> {
        let before;
        let after;
        {
            let mut g = self.keys.lock();
            before = g.len();
            g.retain(|k| k.id != id);
            after = g.len();
        }
        if after < before {
            self.save_now()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// 仅校验 `ck_` 子 Key（不扣减每日计数，适用于鉴权检查与权限校验前）。
    pub fn verify_only(&self, token: &str) -> SubKeyAuth {
        self.authenticate_inner(token, false)
    }

    /// 校验 `ck_` 子 Key 并记一笔当日请求。
    pub fn authenticate(&self, token: &str) -> SubKeyAuth {
        self.authenticate_inner(token, true)
    }

    /// 在通过组与模型作用域校验后正式扣减 1 次当日配额。
    pub fn consume(&self, id: &str) -> Result<(), u64> {
        let today = utc_day();
        let now = now_secs();
        let mut g = self.keys.lock();
        let Some(rec) = g.iter_mut().find(|k| k.id == id) else {
            return Err(0);
        };
        if !rec.enabled || rec.expires_at.is_some_and(|e| now >= e) {
            return Err(0);
        }
        if rec.day != today {
            rec.day = today;
            rec.used_today = 0;
        }
        if rec.daily_limit > 0 && rec.used_today >= rec.daily_limit {
            return Err(rec.daily_limit);
        }
        rec.used_today += 1;
        rec.total_reqs += 1;
        self.dirty.store(true, Ordering::Relaxed);
        Ok(())
    }

    fn authenticate_inner(&self, token: &str, consume: bool) -> SubKeyAuth {
        let t = token.trim();
        if !t.starts_with("ck_") {
            return SubKeyAuth::Invalid;
        }
        let digest = hash_secret(t);
        let today = utc_day();
        let now = now_secs();
        let mut g = self.keys.lock();
        let Some(rec) = g.iter_mut().find(|k| k.hash == digest) else {
            return SubKeyAuth::Invalid;
        };
        if !rec.enabled {
            return SubKeyAuth::Invalid;
        }
        if rec.expires_at.is_some_and(|e| now >= e) {
            return SubKeyAuth::Expired;
        }
        if rec.day != today {
            rec.day = today;
            rec.used_today = 0;
        }
        if rec.daily_limit > 0 && rec.used_today >= rec.daily_limit {
            return SubKeyAuth::QuotaExceeded {
                limit: rec.daily_limit,
            };
        }
        if consume {
            rec.used_today += 1;
            rec.total_reqs += 1;
            self.dirty.store(true, Ordering::Relaxed);
        }
        SubKeyAuth::Scoped {
            id: rec.id.clone(),
            allowed_groups: rec.allowed_groups.clone(),
            allowed_models: rec.allowed_models.clone(),
        }
    }

    pub fn model_allowed(allowed_models: &[String], model: &str) -> bool {
        if allowed_models.is_empty() {
            return true;
        }
        let ml = model.trim().to_ascii_lowercase();
        allowed_models.iter().any(|pat| {
            let pl = pat.trim().to_ascii_lowercase();
            pl == "*" || pl == ml || glob_match(&pl, &ml)
        })
    }

    pub fn flush_if_dirty(&self) {
        if self.dirty.swap(false, Ordering::AcqRel) {
            let _ = self.save_now();
        }
    }

    fn save_now(&self) -> anyhow::Result<()> {
        let snapshot = {
            let g = self.keys.lock();
            KeyFile { keys: g.clone() }
        };
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let data = serde_json::to_vec_pretty(&snapshot)?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, data)?;
        std::fs::rename(&tmp, &self.path)?;
        self.dirty.store(false, Ordering::Relaxed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subkey_lifecycle_quota_and_scope() {
        let dir = std::env::temp_dir().join(format!("rg_keys_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = KeyStore::open(&dir);
        let (rec, tok) = store
            .create(
                "dev".into(),
                vec!["sensenova".into()],
                vec!["gpt-*".into()],
                2,
                None,
            )
            .unwrap();
        assert!(tok.starts_with("ck_"));
        assert!(matches!(store.authenticate(&tok), SubKeyAuth::Scoped { .. }));
        assert!(matches!(store.authenticate(&tok), SubKeyAuth::Scoped { .. }));
        assert!(matches!(
            store.authenticate(&tok),
            SubKeyAuth::QuotaExceeded { limit: 2 }
        ));
        assert!(KeyStore::model_allowed(&["gpt-*".into()], "gpt-4o"));
        assert!(!KeyStore::model_allowed(&["gpt-*".into()], "claude-3"));
        assert!(store.toggle(&rec.id, false).unwrap());
        assert!(matches!(store.authenticate(&tok), SubKeyAuth::Invalid));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
