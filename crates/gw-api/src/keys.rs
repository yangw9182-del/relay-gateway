//! 分级子 Key (`ck_xxx`) 与每日配额/分组模型白名单（对齐 TraeWorkAssistant F-35 + magpie access）。
//!
//! 密钥采用 SHA/哈希摘要校验（不向 `/api/*` 输出完整明文），每日用量先改内存并打脏标记，
//! 避免高并发转发时每次请求触发整文件写放大。
//!
//! v0.2.536：加载 `gateway_keys.json` 时剥离 UTF-8 BOM（避免合法文件被误判损坏而空库启动）；
//! `model_allowed` 忽略纯空白 pattern，全部空白时按未限制处理（与 `create()` 去空口径一致）。
//!
//! v0.2.635：`consume` / `authenticate_inner` 的每日配额耗尽判定 `daily_limit > 0 && used_today >= daily_limit`
//! 抽成纯函数 `v635_subkey_quota_exhausted(daily_limit, used_today)`（全 u64 范围逐位一致，纯比较无溢出）。
//!
//! v0.2.637：`list_redacted` 当日用量归属判定 `k.day == today` 抽成纯函数
//! `v637_day_matches_today(day, today)`；相等即归属当日（沿用 `used_today`），否则归零，
//! 纯 `&str` 逐码点相等比较，无分配、无 panic，与原内联式逐位一致。
//!
//! v0.2.640：`consume` / `authenticate_inner` 的子 Key 过期判定 `rec.expires_at.is_some_and(|e| now >= e)`
//! 抽成纯函数 `v640_subkey_expired_at(expires_at: Option<u64>, now: u64) -> bool`（`None` 永不过期 → false，
//! `Some(e)` 且 `now >= e`（恰等即过期）→ true；纯 `u64` 比较，全 u64 范围逐位一致，锁语义不变）。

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

/// v0.2.509：子 Key id 生成。时间纳秒 + 进程内 splitmix 序列混合成 64 位十六进制，
/// 保留旧 `k_` 前缀（前端按 id 做路由参数，格式向后兼容）。
fn gen_subkey_id(now: u64) -> String {
    use std::sync::atomic::AtomicU64;
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut h = DefaultHasher::new();
    "rg-subkey-id-v1".hash(&mut h);
    now.hash(&mut h);
    nanos.hash(&mut h);
    seq.hash(&mut h);
    format!("k_{:016x}", h.finish())
}

/// v0.2.560：子 Key 作用域列表（分组 / 模型）归一：逐项 trim、去空、按首次出现顺序去重。
///
/// 干净且无重复的输入（无首尾空白、无空项、无重复）逐字节保持原顺序不变；
/// 手滑粘出的 `" gpt-* "` / `"gpt-*"` 重复项不再在展示与落盘里各占一条。
fn normalize_scope_list(items: Vec<String>) -> Vec<String> {
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out: Vec<String> = Vec::with_capacity(items.len());
    for raw in items {
        let s = raw.trim();
        if s.is_empty() {
            continue;
        }
        if seen.insert(s.to_string()) {
            out.push(s.to_string());
        }
    }
    out
}

/// v0.2.635：子 Key 每日配额耗尽判定（纯函数，`consume` / `authenticate_inner` 两处同式内联）。
///
/// 与旧内联式 `rec.daily_limit > 0 && rec.used_today >= rec.daily_limit` 逐位一致：
/// - `daily_limit == 0`（不限量）→ 恒 `false`，`used_today` 为任意值（含 `u64::MAX`）都不耗尽；
/// - `daily_limit > 0` 且 `used_today >= daily_limit`（恰等即耗尽，含两边同为 `u64::MAX`）→ `true`；
/// - `daily_limit > 0` 且 `used_today < daily_limit`（含 `daily_limit = u64::MAX, used_today = u64::MAX - 1`）→ `false`。
/// 纯 `u64` 比较，不参与算术，无溢出、无回绕、无 panic、无非有限值（NaN/Inf）路径。
fn v635_subkey_quota_exhausted(daily_limit: u64, used_today: u64) -> bool {
    // v0.2.635：0 表示不限量；否则用满（>= 上限）即耗尽。
    daily_limit > 0 && used_today >= daily_limit
}

/// v0.2.637：子 Key 当日用量归属判定（纯函数，`list_redacted` 内联 `k.day == today`）。
///
/// 与旧内联式 `k.day == today` 逐位一致：
/// - `day == today`（逐字节 / 逐码点完全相等，含两边同为空串）→ `true`（沿用 `used_today`）；
/// - `day != today`（跨日、仅空白差异 `" 2026-12-31"` / `"2026-12-31 "`、空串对非空等）→ `false`（用量按 0 展示）。
/// 纯 `&str` 比较，不参与算术，无分配、无溢出、无 panic、无非有限值（NaN/Inf）路径。
fn v637_day_matches_today(day: &str, today: &str) -> bool {
    // v0.2.637：日期串完全相等才视为当日用量。
    day == today
}

/// v0.2.640：子 Key 过期判定（纯函数，`consume` / `authenticate_inner` 两处同式内联）。
///
/// 与旧内联式 `rec.expires_at.is_some_and(|e| now >= e)` 逐位一致：
/// - `expires_at == None`（永不过期）→ 恒 `false`，`now` 为任意值（含 0 与 `u64::MAX`）都不算过期；
/// - `expires_at == Some(e)` 且 `now >= e`（恰等即过期，含两边同为 `u64::MAX`）→ `true`；
/// - `expires_at == Some(e)` 且 `now < e`（含 `e = u64::MAX, now = u64::MAX - 1`）→ `false`；
///   `Some(0)` 时 `now >= 0` 恒真，任意 `now` 均判过期。
/// 纯 `u64` 比较，不参与算术，无溢出、无回绕、无 panic、无非有限值（NaN/Inf）路径。
fn v640_subkey_expired_at(expires_at: Option<u64>, now: u64) -> bool {
    // v0.2.640：无过期时间永不过期；否则到达/超过截止秒即过期。
    expires_at.is_some_and(|e| now >= e)
}

impl KeyStore {
    pub fn open(config_dir: &Path) -> Self {
        let path = config_dir.join("gateway_keys.json");
        let keys = match std::fs::read(&path) {
            Ok(raw) => {
                // v0.2.536：容忍 UTF-8 BOM（Windows 记事本编辑后常见）。先剥 BOM 再判空/解析，
                // 避免把带 BOM 的合法 gateway_keys.json 误判成损坏文件而空库启动。
                let raw = raw
                    .strip_prefix(&[0xEFu8, 0xBB, 0xBF][..])
                    .unwrap_or(raw.as_slice());
                if raw.iter().all(|b| b.is_ascii_whitespace()) {
                    Vec::new()
                } else {
                    match serde_json::from_slice::<KeyFile>(raw) {
                        Ok(f) => f.keys,
                        Err(e) => {
                            // 解析不了就**不能**当空库启动：下一次落盘会把整份子 Key
                            // 覆写成只剩新加的那一个，用户所有 `ck_` 密钥瞬间失效。
                            // 先把损坏文件另存一份再空启动 —— 与 `checkin.rs` 里
                            // 「疑似状态丢失时另存 rejected 文件」同一口径，事后可人工恢复。
                            let bak = path.with_extension(format!("corrupt.{}", now_secs()));
                            match std::fs::copy(&path, &bak) {
                                Ok(_) => eprintln!(
                                    "[keys] gateway_keys.json 解析失败，已另存 {}, 以空库启动: {e}",
                                    bak.display()
                                ),
                                Err(ce) => eprintln!(
                                    "[keys] gateway_keys.json 解析失败且无法另存（{ce}），以空库启动: {e}"
                                ),
                            }
                            Vec::new()
                        }
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => {
                eprintln!("[keys] 读取 gateway_keys.json 失败: {e}（以空库启动，暂不落盘）");
                Vec::new()
            }
        };
        Self {
            path,
            keys: Mutex::new(keys),
            dirty: AtomicBool::new(false),
        }
    }

    /// v0.2.651：`create` 里的子 Key 展示名归一 —— 把旧内联表达式
    /// `if name.trim().is_empty() { "sub-key".to_string() } else { name.trim().to_string() }`
    /// 抽成纯函数。返回去首尾空白后的名字；空/纯空白回退到 `"sub-key"`。
    /// 调用点：`KeyStore::create` 内 `let clean_name = Self::v651_clean_subkey_name(&name);`。
    /// 常规非空名字与原内联式逐字节一致；多字节中文/emoji 按 trim 字符边界处理。
    pub fn v651_clean_subkey_name(name: &str) -> String {
        if name.trim().is_empty() {
            "sub-key".to_string()
        } else {
            name.trim().to_string()
        }
    }

    /// v0.2.585：子 Key 过期时间戳（`now + ttl_hours * 3600`，全饱和）。
    ///
    /// 原内联式：`ttl_hours.filter(|h| *h > 0).map(|h| now.saturating_add(h.saturating_mul(3600)))`。
    /// 常规输入与原式逐位一致；`None` / `0` 返回 `None`（永不过期），
    /// 乘法与加法均饱和，`u64::MAX` 级输入不再溢出。
    fn v585_expires_at(now: u64, ttl_hours: Option<u64>) -> Option<u64> {
        ttl_hours
            .filter(|h| *h > 0)
            .map(|h| now.saturating_add(h.saturating_mul(3600)))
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
        let clean_name = Self::v651_clean_subkey_name(&name);
        let token = gen_subkey_token(&clean_name);
        let now = now_secs();
        let tail: String = token.chars().rev().take(4).collect::<String>().chars().rev().collect();
        let rec = SubKeyRecord {
            // v0.2.509：原 `now & 0xffff_ffff` 只有 32 位熵，同一秒内连续创建会撞出重复 id
            // （后续 toggle/delete 按 id 查找只命中第一个）。改用与 token 同源的 64 位
            // 时间纳秒 + 已有 id 去重计数，几乎不可能碰撞且不改变 `k_` 前缀格式。
            id: gen_subkey_id(now),
            name: clean_name,
            prefix: token.chars().take(7).collect(),
            tail,
            hash: hash_secret(&token),
            enabled: true,
            // v0.2.560：trim + 去空 + 去重收口到 normalize_scope_list（顺序保持首次出现）。
            allowed_groups: normalize_scope_list(allowed_groups),
            allowed_models: normalize_scope_list(allowed_models),
            daily_limit,
            // v0.2.509：ttl_hours 极大（如 u64::MAX）时 now + h*3600 会溢出 panic / 回绕；
            // 饱和到 u64::MAX 表示"几乎不过期"，不再在创建时崩溃。
            // v0.2.585：走纯函数 v585_expires_at（饱和乘加，退化输入 None/0 仍不过期）。
            expires_at: Self::v585_expires_at(now, ttl_hours),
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
                // v0.2.637：当日归属判定走纯函数 v637_day_matches_today（逐位一致）。
                let used = if v637_day_matches_today(&k.day, &today) {
                    k.used_today
                } else {
                    0
                };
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
        // v0.2.555：id 去首尾空白（正常 id 逐字节不变），与 vault 的条目名口径一致。
        let id = id.trim();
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
        // v0.2.555：同上，容忍调用方带首尾空白。
        let id = id.trim();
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
        // v0.2.557：与 toggle/delete（v0.2.555）统一，consume 也先去掉 id 首尾空白，
        // `"  k_xxx "` 与 `k_xxx` 命中同一条记录；不带空白的 id 逐字节不变。
        let id = id.trim();
        let today = utc_day();
        let now = now_secs();
        let mut g = self.keys.lock();
        let Some(rec) = g.iter_mut().find(|k| k.id == id) else {
            return Err(0);
        };
        // v0.2.640：过期判定走纯函数 v640_subkey_expired_at（逐位一致）。
        if !rec.enabled || v640_subkey_expired_at(rec.expires_at, now) {
            return Err(0);
        }
        if rec.day != today {
            rec.day = today;
            rec.used_today = 0;
        }
        // v0.2.635：配额耗尽判定走纯函数 v635_subkey_quota_exhausted（逐位一致）。
        if v635_subkey_quota_exhausted(rec.daily_limit, rec.used_today) {
            return Err(rec.daily_limit);
        }
        // v0.2.509：饱和自增，极端注入/长期运行不溢出回绕（配额判定只看 used_today>=limit，语义不变）。
        rec.used_today = rec.used_today.saturating_add(1);
        rec.total_reqs = rec.total_reqs.saturating_add(1);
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
        // v0.2.640：过期判定走纯函数 v640_subkey_expired_at（逐位一致）。
        if v640_subkey_expired_at(rec.expires_at, now) {
            return SubKeyAuth::Expired;
        }
        if rec.day != today {
            rec.day = today;
            rec.used_today = 0;
        }
        // v0.2.635：配额耗尽判定走纯函数 v635_subkey_quota_exhausted（逐位一致）。
        if v635_subkey_quota_exhausted(rec.daily_limit, rec.used_today) {
            return SubKeyAuth::QuotaExceeded {
                limit: rec.daily_limit,
            };
        }
        if consume {
            // v0.2.509：饱和自增（见 consume 同口径说明）。
            rec.used_today = rec.used_today.saturating_add(1);
            rec.total_reqs = rec.total_reqs.saturating_add(1);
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
        // v0.2.536：纯空白 pattern（旧数据/手工编辑的 `"  "`）与 create() 的去空口径一致：
        // 忽略空白项；若过滤后没有任何 pattern，等价于未限制，不再把所有模型全判为不允许。
        let pats: Vec<String> = allowed_models
            .iter()
            .map(|pat| pat.trim().to_ascii_lowercase())
            .filter(|pl| !pl.is_empty())
            .collect();
        if pats.is_empty() {
            return true;
        }
        // v0.2.558：模型名为空 / 纯空白时不再靠 pattern 硬匹配（旧写法若 pattern 含
        // `*` 或 `?` 会返回 true，把缺少模型名的探测/元数据请求放行）。
        if ml.is_empty() {
            return false;
        }
        pats.iter()
            .any(|pl| pl == "*" || pl == &ml || glob_match(pl, &ml))
    }

    /// 定时把内存里的用量计数落盘（由 `tasks.rs` 的 5 秒看门狗调用）。
    ///
    /// 返回值保留 `()`：调用方是定时循环，不该因为一次写盘失败就中断。
    /// 但**不能静默丢弃错误**——早先是 `let _ = self.save_now();`，
    /// 磁盘满 / 文件只读 / 权限被改时子 Key 的 `used_today` / `total_reqs`
    /// 会永久停在旧值，而配额判定只看内存，界面上完全看不出异常。
    /// 这里改成记 warn（日志里有绝对路径，用户能直接定位），
    /// 并把 dirty 重新置位，让下一个 tick（5 秒后）再试一次。
    pub fn flush_if_dirty(&self) {
        if self.dirty.swap(false, Ordering::AcqRel) {
            if let Err(e) = self.save_now() {
                self.dirty.store(true, Ordering::Relaxed);
                tracing::warn!(
                    error = %e,
                    path = %self.path.display(),
                    "子 Key 用量落盘失败，已重新置脏等待下次重试"
                );
            }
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
        // 原子替换（先临时文件再 rename）：直接 fs::write 一次崩溃就可能留下
        // 半截 JSON，而 `open` 侧遇到半截文件会走「另存 corrupt + 空库」，
        // 用户的全部子 Key 要人工干预才能救回。
        gw_runtime::registry::atomic_write(&self.path, &data)?;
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

    /// 半截/损坏的 `gateway_keys.json` 必须另存一份再空启动，绝不能静默丢弃。
    #[test]
    fn corrupt_keyfile_is_backed_up_before_empty_start() {
        let dir = std::env::temp_dir().join(format!("rg_keys_bad_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("gateway_keys.json");
        std::fs::write(&p, r#"{"keys":[{"id":"k_1""#).unwrap();

        let store = KeyStore::open(&dir);
        assert!(store.list_redacted().is_empty(), "损坏文件只能空启动");

        let baks: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("corrupt"))
            .collect();
        assert_eq!(baks.len(), 1, "必须留一份 corrupt 副本供人工恢复");
        assert_eq!(
            std::fs::read_to_string(baks[0].path()).unwrap(),
            r#"{"keys":[{"id":"k_1""#,
            "副本必须与原文件逐字节一致"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.509：子 Key id 唯一性 / 配额饱和 / 过期时间饱和 ----------

    #[test]
    fn subkey_ids_are_unique_within_same_second() {
        let dir = std::env::temp_dir().join(format!("rg_keys_uid_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = KeyStore::open(&dir);
        let mut ids = std::collections::HashSet::new();
        let mut recs = Vec::new();
        // 同一秒内连续建 32 个子 Key：旧实现 `now & 0xffff_ffff` 全部相同。
        for i in 0..32 {
            let (rec, tok) = store.create(format!("k{i}"), vec![], vec![], 0, None).unwrap();
            assert!(rec.id.starts_with("k_"), "id 前缀保持向后兼容: {}", rec.id);
            assert!(ids.insert(rec.id.clone()), "id 必须唯一: {}", rec.id);
            recs.push((rec, tok));
        }
        // toggle 只命中目标，不会误伤同秒创建的其它 Key。
        let (second, _) = &recs[1];
        assert!(store.toggle(&second.id, false).unwrap());
        assert!(store.delete(&second.id).unwrap());
        let left = store.list_redacted();
        assert_eq!(left.len(), 31);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn subkey_quota_counts_saturate_and_huge_ttl_does_not_overflow() {
        let dir = std::env::temp_dir().join(format!("rg_keys_sat_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = KeyStore::open(&dir);
        // 极大 ttl_hours：旧写法 now + h*3600 溢出 panic / 回绕；现饱和到 u64::MAX。
        let (rec, tok) = store.create("huge".into(), vec![], vec![], 0, Some(u64::MAX)).unwrap();
        assert_eq!(rec.expires_at, Some(u64::MAX));
        // 直接注入极大计数后 consume / authenticate 不回绕为 0。
        {
            let mut g = store.keys.lock();
            let k = g.iter_mut().find(|k| k.id == rec.id).unwrap();
            k.used_today = u64::MAX;
            k.total_reqs = u64::MAX;
            k.day = utc_day();
        }
        assert!(store.consume(&rec.id).is_ok(), "daily_limit=0 不限量，饱和后仍放行");
        let _ = store.authenticate(&tok);
        let left = store.list_redacted();
        let row = left.iter().find(|v| v["id"] == rec.id.as_str()).unwrap();
        assert_eq!(row["used_today"], u64::MAX, "used_today 饱和不回绕");
        assert_eq!(row["total_reqs"], u64::MAX, "total_reqs 饱和不回绕");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.536：BOM 容错 / 空白模型 pattern ----------

    #[test]
    fn open_strips_utf8_bom_without_losing_subkeys() {
        let dir = std::env::temp_dir().join(format!("rg_keys_bom_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = KeyStore::open(&dir);
        let (rec, tok) = store.create("bom".into(), vec![], vec![], 0, None).unwrap();
        let p = dir.join("gateway_keys.json");
        let body = std::fs::read(&p).unwrap();
        let mut with_bom: Vec<u8> = vec![0xEFu8, 0xBB, 0xBF];
        with_bom.extend_from_slice(&body);
        std::fs::write(&p, &with_bom).unwrap();

        let reopened = KeyStore::open(&dir);
        let list = reopened.list_redacted();
        assert_eq!(list.len(), 1, "带 BOM 的合法文件不得被当成损坏文件清空");
        assert_eq!(list[0]["id"], rec.id.as_str());
        assert!(matches!(reopened.verify_only(&tok), SubKeyAuth::Scoped { .. }));
        let corrupt: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("corrupt"))
            .collect();
        assert!(corrupt.is_empty(), "BOM 不应触发 corrupt 备份");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn model_allowed_blank_patterns_fall_back_to_unrestricted() {
        let blank: Vec<String> = vec!["   ".into(), "\t".into()];
        assert!(KeyStore::model_allowed(&blank, "anything"));
        let mixed: Vec<String> = vec!["  ".into(), " GPT-* ".into()];
        assert!(KeyStore::model_allowed(&mixed, "gpt-4o"));
        assert!(!KeyStore::model_allowed(&mixed, "claude-3"));
        assert!(KeyStore::model_allowed(&[], "anything"));
    }

    // ---- v0.2.555：toggle/delete 的 id 首尾空白归一 ----
    #[test]
    fn v555_toggle_and_delete_trim_id_whitespace() {
        let dir = std::env::temp_dir().join(format!("rg_keys_v555_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = KeyStore::open(&dir);
        let (rec, tok) = store.create("trim".into(), vec![], vec![], 0, None).unwrap();

        // 带首尾空白禁用命中同一条记录；verify_only 只看启用态且不扣配额。
        assert!(store.toggle(&format!("  {} \t", rec.id), false).unwrap());
        assert!(matches!(store.verify_only(&tok), SubKeyAuth::Invalid));
        // 带空白重新启用后恢复 Scoped；同样不扣配额。
        assert!(store.toggle(&format!("\n{} ", rec.id), true).unwrap());
        assert!(matches!(store.verify_only(&tok), SubKeyAuth::Scoped { .. }));
        // 只有空白或未知 id 不命中任何记录。
        assert!(!store.toggle("   ", false).unwrap());
        // 带空白删除命中，删完只剩空库；再次带空白删除返回 false。
        assert!(store.delete(&format!(" {}  ", rec.id)).unwrap());
        assert!(store.list_redacted().is_empty());
        assert!(!store.delete(&format!(" {}  ", rec.id)).unwrap());
        assert!(matches!(store.verify_only(&tok), SubKeyAuth::Invalid));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- v0.2.557：consume 与 toggle/delete 一样先 trim id ----
    #[test]
    fn v557_consume_trims_id_whitespace() {
        let dir = std::env::temp_dir().join(format!("rg_keys_v557_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = KeyStore::open(&dir);
        let (rec, tok) = store.create("c".into(), vec![], vec![], 0, None).unwrap();
        // 带首尾空白的 id 命中同一条记录并累计一次。
        assert!(store.consume(&format!("  {}\t", rec.id)).is_ok());
        // 原样 id 命中同一条记录（逐字节不变），累计到第 2 次。
        assert!(store.consume(&rec.id).is_ok());
        let list = store.list_redacted();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["total_reqs"], 2);
        assert_eq!(list[0]["used_today"], 2);
        // 只含空白 / 未知 id 仍然找不到记录。
        assert_eq!(store.consume("   "), Err(0));
        assert_eq!(store.consume(" k_unknown "), Err(0));
        // 无空白 id 形态与 token 校验仍不受影响。
        assert!(matches!(store.verify_only(&tok), SubKeyAuth::Scoped { .. }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- v0.2.558：model_allowed 空 / 纯空白模型名不再被通配 pattern 放行 ----
    #[test]
    fn v558_model_allowed_blank_model_is_denied_when_restricted() {
        let star: Vec<String> = vec!["*".into()];
        let any: Vec<String> = vec!["gpt-*".into(), " . ".into()];
        // 未限制（空列表或纯空白 pattern）仍放行任意模型名。
        assert!(KeyStore::model_allowed(&[], ""));
        assert!(KeyStore::model_allowed(&["  ".into()], ""));
        // 有限制时空模型名一律拒绝，即使 pattern 为通配 `*` / `gpt-*`（旧写法会误放行）。
        assert!(!KeyStore::model_allowed(&star, ""));
        assert!(!KeyStore::model_allowed(&star, "   \t"));
        assert!(!KeyStore::model_allowed(&any, "  "));
        assert!(!KeyStore::model_allowed(&["gpt-4o".into()], ""));
        // 非空模型名常规路径不变。
        assert!(KeyStore::model_allowed(&star, "claude-3"));
        assert!(KeyStore::model_allowed(&any, " GPT-4o "));
        assert!(KeyStore::model_allowed(&["gpt-4o".into()], "GPT-4o"));
        assert!(!KeyStore::model_allowed(&["gpt-4o".into()], "claude-3"));
    }

    // ---- v0.2.560：作用域列表 trim + 去空 + 保序去重 ----
    #[test]
    fn v560_normalize_scope_list_trims_dedups_and_keeps_order() {
        // 常规输入（无空白、无重复）逐字节保序不变。
        let clean = vec!["sensenova".to_string(), "openai".to_string()];
        assert_eq!(normalize_scope_list(clean.clone()), clean);
        // 空列表仍为空。
        assert_eq!(normalize_scope_list(Vec::new()), Vec::<String>::new());
        // 空白 / 空项被去掉；trim 后相同的重复项只保留首次出现的那个。
        let messy = vec![
            "  ".to_string(),
            " gpt-4o ".to_string(),
            "".to_string(),
            "gpt-4o".to_string(),
            "\tgpt-4o\n".to_string(),
            "claude-3".to_string(),
            "  claude-3  ".to_string(),
        ];
        assert_eq!(
            normalize_scope_list(messy),
            vec!["gpt-4o".to_string(), "claude-3".to_string()]
        );
        // 全部空白时为空列表（与 model_allowed「空列表=不限制」口径衔接）。
        assert!(normalize_scope_list(vec![" ".into(), "\t".into()]).is_empty());

        // create() 落盘的 allowed_groups / allowed_models 同样去掉空白与重复项。
        let dir = std::env::temp_dir().join(format!("rg_keys_v560_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = KeyStore::open(&dir);
        let (rec, _) = store
            .create(
                " scope ".into(),
                vec![" a ".into(), "a".into(), "  ".into(), "b".into()],
                vec!["gpt-*".into(), " gpt-* ".into(), "".into()],
                0,
                None,
            )
            .unwrap();
        assert_eq!(rec.name, "scope");
        assert_eq!(rec.allowed_groups, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(rec.allowed_models, vec!["gpt-*".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- v0.2.585：v585_expires_at 饱和乘加与 None/0 守卫 ----
    #[test]
    fn v585_expires_at_matches_inline_and_saturates_edges() {
        // 手算：now=1000, ttl=24 → 1000 + 24*3600 = 87400。
        assert_eq!(KeyStore::v585_expires_at(1000, Some(24)), Some(87_400));
        assert_eq!(KeyStore::v585_expires_at(1000, Some(1)), Some(4600));
        // None / 0 不过期，返回 None。
        assert_eq!(KeyStore::v585_expires_at(1000, None), None);
        assert_eq!(KeyStore::v585_expires_at(1000, Some(0)), None);
        // 乘法溢出饱和到 u64::MAX。
        assert_eq!(KeyStore::v585_expires_at(1000, Some(u64::MAX)), Some(u64::MAX));
        // 加法溢出饱和到 u64::MAX（u64::MAX + 3600 → u64::MAX）。
        assert_eq!(KeyStore::v585_expires_at(u64::MAX, Some(1)), Some(u64::MAX));
        // 恰好到边界：u64::MAX - 3600 + 3600 = u64::MAX。
        assert_eq!(
            KeyStore::v585_expires_at(u64::MAX - 3600, Some(1)),
            Some(u64::MAX)
        );
        // 差 1 字节不再溢出：u64::MAX - 3601 + 3600 = u64::MAX - 1。
        assert_eq!(
            KeyStore::v585_expires_at(u64::MAX - 3601, Some(1)),
            Some(u64::MAX - 1)
        );
        // now=0 时就是 h*3600。
        assert_eq!(KeyStore::v585_expires_at(0, Some(2)), Some(7200));
    }

    // ---------- v0.2.635：每日配额耗尽判定抽成纯函数 v635_subkey_quota_exhausted ----------
    #[test]
    fn v635_subkey_quota_exhausted_branches() {
        use super::v635_subkey_quota_exhausted;

        // 手算：daily_limit == 0 表示不限量，used_today 任意值（含 u64::MAX）都不算耗尽。
        assert!(!v635_subkey_quota_exhausted(0, 0));
        assert!(!v635_subkey_quota_exhausted(0, 100));
        assert!(!v635_subkey_quota_exhausted(0, u64::MAX));
        // daily_limit > 0：恰等即耗尽（>= 判定），差 1 仍放行。
        assert!(!v635_subkey_quota_exhausted(1, 0));
        assert!(v635_subkey_quota_exhausted(1, 1));
        assert!(v635_subkey_quota_exhausted(1, 2));
        assert!(!v635_subkey_quota_exhausted(2, 1));
        assert!(v635_subkey_quota_exhausted(2, 2));
        // u64 边界：u64::MAX 为上限时 used=MAX-1 放行、used=MAX 耗尽；两边同为 MAX 仍耗尽。
        assert_eq!(u64::MAX, 18_446_744_073_709_551_615);
        assert!(!v635_subkey_quota_exhausted(u64::MAX, u64::MAX - 1));
        assert!(v635_subkey_quota_exhausted(u64::MAX, u64::MAX));
        // 逐对对照旧内联式 `daily_limit > 0 && used_today >= daily_limit`。
        let vals = [0u64, 1, 2, 3, 5, u64::MAX - 1, u64::MAX];
        let mut pairs = 0usize;
        for limit in vals {
            for used in vals {
                let old = limit > 0 && used >= limit;
                assert_eq!(
                    v635_subkey_quota_exhausted(limit, used),
                    old,
                    "limit={limit} used={used}"
                );
                pairs += 1;
            }
        }
        assert_eq!(pairs, 49);
    }

    // ---------- v0.2.637：当日用量归属判定抽成纯函数 v637_day_matches_today ----------
    #[test]
    fn v637_day_matches_today_branches_match_inline_and_edges() {
        use super::v637_day_matches_today;

        // 手算：完全相同（含两边同为空串）→ true；跨日 / 空白差异 / 空串对非空 → false。
        assert!(v637_day_matches_today("", ""));
        assert!(v637_day_matches_today("2026-12-31", "2026-12-31"));
        assert!(!v637_day_matches_today("2026-12-30", "2026-12-31"));
        assert!(!v637_day_matches_today("2026-12-31", "2026-12-30"));
        assert!(!v637_day_matches_today("2026-12-31 ", "2026-12-31"));
        assert!(!v637_day_matches_today(" 2026-12-31", "2026-12-31"));
        assert!(!v637_day_matches_today("", "2026-12-31"));
        assert!(!v637_day_matches_today("2026-12-31", ""));
        // 长度不同 / 仅大小写或分隔符差异同样不等。
        assert!(!v637_day_matches_today("2026-12-31T00:00:00Z", "2026-12-31"));
        assert!(!v637_day_matches_today("2026/12/31", "2026-12-31"));

        // 逐对对照旧内联式 `day == today`：6 个候选日期 × 6 = 36 对，仅对角线上 6 对为 true。
        let days = [
            "",
            "2026-12-31",
            "2026-12-30",
            " 2026-12-31",
            "2026-12-31 ",
            "2026-12-31T00:00:00Z",
        ];
        let mut pairs = 0usize;
        let mut same = 0usize;
        for day in days {
            for today in days {
                let old = day == today;
                assert_eq!(
                    v637_day_matches_today(day, today),
                    old,
                    "day={day} today={today}"
                );
                assert_eq!(v637_day_matches_today(day, today), v637_day_matches_today(today, day));
                if v637_day_matches_today(day, today) {
                    same += 1;
                }
                pairs += 1;
            }
        }
        assert_eq!(pairs, 36);
        assert_eq!(same, 6);

        // 旧内联循环对照：5 条子 Key 记录按 `if rec.day == today { used } else { 0 }` 求和，
        // 当日 2 条（用量 11 + 33）计入，跨日 / 空日期行归零 → 44。
        let today = "2026-12-31";
        let rows: [(&str, u64); 5] = [
            ("2026-12-31", 11),
            ("2026-12-30", 22),
            ("2026-12-31", 33),
            ("", 44),
            ("2026-12-31 ", 55),
        ];
        let mut sum_used = 0u64;
        let mut today_rows = 0usize;
        for &(day, used) in &rows {
            let shown = if v637_day_matches_today(day, today) {
                used
            } else {
                0
            };
            let old = if day == today { used } else { 0 };
            assert_eq!(shown, old);
            sum_used += shown;
            if v637_day_matches_today(day, today) {
                today_rows += 1;
            }
        }
        assert_eq!(today_rows, 2);
        assert_eq!(sum_used, 44);
    }

    // ---------- v0.2.640：子 Key 过期判定抽成纯函数 v640_subkey_expired_at ----------
    #[test]
    fn v640_subkey_expired_at_branches_match_inline_and_edges() {
        use super::v640_subkey_expired_at;

        // 手算：None 永不过期，now 为任意值（含 0 与 u64::MAX）都不算过期。
        assert!(!v640_subkey_expired_at(None, 0));
        assert!(!v640_subkey_expired_at(None, 100));
        assert!(!v640_subkey_expired_at(None, u64::MAX));
        // Some(e)：恰等即过期（>= 判定），差 1 秒未过期；e = 0 时任意 now >= 0 均过期。
        assert!(v640_subkey_expired_at(Some(0), 0));
        assert!(v640_subkey_expired_at(Some(0), 1));
        assert!(!v640_subkey_expired_at(Some(1), 0));
        assert!(v640_subkey_expired_at(Some(1), 1));
        assert!(v640_subkey_expired_at(Some(1), 2));
        assert!(!v640_subkey_expired_at(Some(100), 99));
        assert!(v640_subkey_expired_at(Some(100), 100));
        assert!(v640_subkey_expired_at(Some(100), 101));
        // u64 边界：u64::MAX 为截止时 now=MAX-1 未过期、now=MAX 过期；两边同为 MAX 仍过期。
        assert_eq!(u64::MAX, 18_446_744_073_709_551_615);
        assert!(!v640_subkey_expired_at(Some(u64::MAX), u64::MAX - 1));
        assert!(v640_subkey_expired_at(Some(u64::MAX), u64::MAX));
        // 逐对对照旧内联式 `expires_at.is_some_and(|e| now >= e)`：6 个截止候选 × 7 个 now = 42 对，20 对判过期。
        let exps: [Option<u64>; 6] = [None, Some(0), Some(1), Some(100), Some(u64::MAX - 1), Some(u64::MAX)];
        let nows = [0u64, 1, 99, 100, 101, u64::MAX - 1, u64::MAX];
        let mut pairs = 0usize;
        let mut expired = 0usize;
        for e in exps {
            for now in nows {
                let old = e.is_some_and(|x| now >= x);
                assert_eq!(
                    v640_subkey_expired_at(e, now),
                    old,
                    "e={e:?} now={now}"
                );
                if v640_subkey_expired_at(e, now) {
                    expired += 1;
                }
                pairs += 1;
            }
        }
        assert_eq!(pairs, 42);
        assert_eq!(expired, 20);
        // 旧内联门控循环对照：`enabled && !expired` 才放行，3 行放行、5 行拒绝（含禁用与过期各分支）。
        let rows: [(bool, Option<u64>, u64); 8] = [
            (true, None, 5),
            (true, Some(10), 9),
            (true, Some(10), 10),
            (true, Some(u64::MAX), u64::MAX - 1),
            (false, Some(10), 0),
            (true, Some(0), 0),
            (true, Some(u64::MAX), u64::MAX),
            (false, None, 100),
        ];
        let mut allowed = 0usize;
        let mut denied = 0usize;
        for &(enabled, exp, now) in &rows {
            let old_allow = enabled && !exp.is_some_and(|e| now >= e);
            let new_allow = enabled && !v640_subkey_expired_at(exp, now);
            assert_eq!(new_allow, old_allow);
            if new_allow {
                allowed += 1;
            } else {
                denied += 1;
            }
        }
        assert_eq!(allowed, 3);
        assert_eq!(denied, 5);
    }

    // ---------- v0.2.651：子 Key 展示名归一抽成纯函数 v651_clean_subkey_name ----------

    #[test]
    fn v651_clean_subkey_name_matches_inline_and_edges() {
        // 空串 / 纯空白回退默认名 "sub-key"。
        assert_eq!(KeyStore::v651_clean_subkey_name(""), "sub-key");
        assert_eq!(KeyStore::v651_clean_subkey_name(" "), "sub-key");
        assert_eq!(KeyStore::v651_clean_subkey_name("\t\r\n"), "sub-key");
        assert_eq!(KeyStore::v651_clean_subkey_name(" \u{3000} "), "sub-key");
        // 常规名字去首尾空白后原样保留。
        assert_eq!(KeyStore::v651_clean_subkey_name("my-key"), "my-key");
        assert_eq!(KeyStore::v651_clean_subkey_name("  my-key  "), "my-key");
        assert_eq!(KeyStore::v651_clean_subkey_name("\tkey_1\n"), "key_1");
        // 中文 / emoji 名字按 trim 字符边界保留完整。
        assert_eq!(KeyStore::v651_clean_subkey_name(" 密钥甲 "), "密钥甲");
        assert_eq!(KeyStore::v651_clean_subkey_name("\u{feff}key"), "\u{feff}key");
        // 与旧内联式逐项一致（回归对照）。
        let samples = [
            "", " ", "   ", "\t\n", "a", " a ", "sub-key", " 中文 ", "🔑", " 🔑🔒 ",
            "a\u{3000}b", "\u{00a0}x\u{00a0}",
        ];
        for sample in samples {
            let old = if sample.trim().is_empty() {
                "sub-key".to_string()
            } else {
                sample.trim().to_string()
            };
            assert_eq!(KeyStore::v651_clean_subkey_name(sample), old, "sample={sample:?}");
        }
        // 结果字节长度与字符数一致于旧式（纯 ASCII 名字）。
        assert_eq!(KeyStore::v651_clean_subkey_name("  abc  ").len(), 3);
        assert_eq!(KeyStore::v651_clean_subkey_name("  abc  ").chars().count(), 3);
        assert_eq!(KeyStore::v651_clean_subkey_name(" ").len(), "sub-key".len());
    }
}
