//! 会话粘滞（affinity）：把 magpie `internal/gateway/affinity.go` 的核心语义
//! 按「契约可对拍」的方式移植过来，落在转发的选号层。
//!
//! 上游语义（magpie pin `7eb2342`）：
//! - `historyID(body)`：把请求体 `messages` / `input` 逐条写入 sha256，跳过
//!   `system` / `developer`，写到第一条非 `user` 条目为止（含它）；首条即非
//!   `user`（客户端把历史截断）返回空；取摘要前 12 字节 hex，前缀
//!   `magpie-history-`。
//! - `stickKey(scope, in, body)`：会话标识 + 子代理后缀 `|agent:<id>`——
//!   子代理与主代理分开粘滞。真实事故：Claude Code 子代理的 session id 与主
//!   会话相同，子代理把主会话的 stick 抢走，主会话下一轮被判 no-cache 换号，
//!   缓存写到另一账号。
//! - `strictStick`：Strict 模式下，带会话名的请求额外按 history 哈希记录一张
//!   fork 映射表，对话被分叉后回来还能找回原账号。
//! - `stickKeep = 30 天`，`sticksKept = 4096`；落盘文件 <-> 内存按 mtime 比对，
//!   重启/进程交接不丢粘滞。
//!
//! 本地是纯 Rust，不依赖 Go 运行时；所有函数都是纯逻辑或显式传入闭包，便于
//! `cargo test` 直接做 Golden 对拍。
//!
//! v0.2.594：粘滞表条数上限判定（`trim_sticks` 的 `sticks.len() > STICKS_KEPT`）抽成纯函数
//! `v594_sticks_over_cap`（常规长度逐值一致，`usize` 极值无溢出）。

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// 粘滞记录保留时长：30 天（同 magpie `stickKeep`）。
pub const STICK_KEEP_MS: u64 = 30 * 24 * 3600 * 1000;
/// 落盘最多保留的条数（同 magpie `sticksKept`）。
pub const STICKS_KEPT: usize = 4096;
/// fork 映射表上限（同 magpie 的 4096）。
pub const FORKS_KEPT: usize = 4096;

/// v0.2.647：粘滞记录是否仍在保留期内（旧 `Stick::alive` 内联
/// `at <= now && now - at <= STICK_KEEP_MS` 抽出的纯函数）。
/// `at > now`（未来时间戳）直接 false，不会发生减法下溢；恰等 30 天仍存活，多 1ms 即过期。
pub fn v647_stick_alive(at: u64, now: u64) -> bool {
    at <= now && now - at <= STICK_KEEP_MS
}

/// 会话粘滞模式（对应 magpie 的 Affinity 模式字符串）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AffinityMode {
    /// 不粘滞（off）
    #[default]
    Off,
    /// 按会话标识粘滞（session）
    Session,
    /// 严格模式：会话名在场时额外按 history 哈希建 fork 映射
    Strict,
}

impl AffinityMode {
    pub fn as_str(self) -> &'static str {
        match self {
            AffinityMode::Off => "off",
            AffinityMode::Session => "session",
            AffinityMode::Strict => "strict",
        }
    }

    /// 从配置字符串解析；未知值按 Off。
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "session" => AffinityMode::Session,
            "strict" => AffinityMode::Strict,
            _ => AffinityMode::Off,
        }
    }
}

/// 一条粘滞记录：某个会话键上一次落在哪个组 / 账号，以及当时的模型与时间。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Stick {
    /// 组 id（scope）
    #[serde(default)]
    pub gid: String,
    /// 账号名（上次回答者）
    pub who: String,
    /// 上次回答时的模型
    #[serde(default)]
    pub model: String,
    /// 上次回答时刻（毫秒时间戳）
    #[serde(default)]
    pub at: u64,
}

impl Stick {
    pub fn new(
        gid: impl Into<String>,
        who: impl Into<String>,
        model: impl Into<String>,
        at: u64,
    ) -> Self {
        Self {
            gid: gid.into(),
            who: who.into(),
            model: model.into(),
            at,
        }
    }

    /// 是否仍在保留期内。
    pub fn alive(&self, now: u64) -> bool {
        v647_stick_alive(self.at, now)
    }
}

/// 落盘格式：版本号 + 记录表 + fork 映射表。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SticksFile {
    #[serde(default = "default_version")]
    pub v: u32,
    #[serde(default)]
    pub sticks: HashMap<String, Stick>,
    #[serde(default)]
    pub forks: HashMap<String, String>,
}

fn default_version() -> u32 {
    1
}

/// 粘滞表：内存缓存 + 可选落盘文件，语义照搬 magpie `sticks` 全局状态。
///
/// 落盘读写在锁外做（先锁内拍快照/查内存，落盘后再回填），避免慢盘拖住选号。
/// 同一时刻只有本进程一个写者，所以 mtime 比对只需防「别的进程/人工改了文件」。
pub struct StickyTable {
    inner: Mutex<StickyInner>,
    /// 落盘路径；`None` = 纯内存（单测默认）
    path: Option<std::path::PathBuf>,
}

#[derive(Default)]
struct StickyInner {
    sticks: HashMap<String, Stick>,
    forks: HashMap<String, String>,
    /// 上次读盘时文件的修改时间（秒）
    from_mtime: u64,
    /// 上次写盘后自己的修改时间
    mod_mtime: u64,
}

impl StickyTable {
    /// 纯内存表（不落盘）。
    pub fn memory() -> Self {
        Self {
            inner: Mutex::new(StickyInner::default()),
            path: None,
        }
    }

    /// 指定落盘文件；创建时不读盘，首次读取时懒加载。
    pub fn with_path(path: std::path::PathBuf) -> Self {
        Self {
            inner: Mutex::new(StickyInner::default()),
            path: Some(path),
        }
    }

    fn file_mtime(path: &std::path::Path) -> u64 {
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    /// 如果落盘文件比内存新（且不是本进程刚写的），把文件里的有效记录合并进来。
    /// 返回是否读了盘。
    fn reload_if_changed(&self, now: u64) -> bool {
        let Some(path) = &self.path else { return false };
        let disk_m = Self::file_mtime(path);
        if disk_m == 0 {
            return false;
        }
        {
            let g = self.inner.lock();
            if disk_m == g.from_mtime || disk_m == g.mod_mtime {
                return false;
            }
        }
        let raw = match std::fs::read(path) {
            Ok(b) => b,
            Err(_) => return false,
        };
        let parsed: SticksFile = match serde_json::from_slice(&raw) {
            Ok(f) => f,
            Err(_) => return false,
        };
        let mut g = self.inner.lock();
        for (k, v) in parsed.sticks {
            if !v.alive(now) || v.who.is_empty() {
                continue;
            }
            match g.sticks.get(&k) {
                Some(cur) if cur.at >= v.at => {}
                _ => {
                    g.sticks.insert(k, v);
                }
            }
        }
        for (k, v) in parsed.forks {
            g.forks.entry(k).or_insert(v);
        }
        g.from_mtime = disk_m;
        let StickyInner { sticks, forks, .. } = &mut *g;
        trim_sticks(sticks, now);
        trim_forks(forks, sticks, now);
        true
    }

    /// 取一条记录（先试内存，再按 mtime 懒读盘）。超过保留期视为不存在。
    pub fn get(&self, key: &str, now: u64) -> Option<Stick> {
        if key.is_empty() {
            return None;
        }
        {
            let g = self.inner.lock();
            if let Some(v) = g.sticks.get(key) {
                if v.alive(now) {
                    return Some(v.clone());
                }
                return None;
            }
        }
        self.reload_if_changed(now);
        let g = self.inner.lock();
        g.sticks.get(key).filter(|v| v.alive(now)).cloned()
    }

    /// 写入一条记录（覆盖同键旧值）。不立即落盘。
    pub fn put(&self, key: &str, stick: Stick) {
        if key.is_empty() || stick.who.is_empty() {
            return;
        }
        let mut g = self.inner.lock();
        g.sticks.insert(key.to_string(), stick);
        trim_sticks(&mut g.sticks, crate::state::now_ms());
    }

    /// fork 映射：`at`（scope + history 哈希）→ 来源会话键。
    pub fn fork_get(&self, at: &str, now: u64) -> Option<String> {
        self.reload_if_changed(now);
        let g = self.inner.lock();
        g.forks.get(at).cloned()
    }

    /// 登记 fork 映射；已存在且来源不同时保留旧来源，除非旧来源已经过期。
    pub fn fork_note(&self, at: &str, from: &str, now: u64) {
        if at.is_empty() || from.is_empty() {
            return;
        }
        let mut g = self.inner.lock();
        match g.forks.get(at) {
            Some(cur) if cur == from => {}
            Some(cur) => {
                let cur_alive = g.sticks.get(cur).is_some_and(|s| s.alive(now));
                if !cur_alive {
                    g.forks.insert(at.to_string(), from.to_string());
                }
            }
            None => {
                g.forks.insert(at.to_string(), from.to_string());
            }
        }
        let StickyInner { sticks, forks, .. } = &mut *g;
        trim_forks(forks, sticks, now);
    }

    /// 落盘（按 `at` 降序保留前 4096 条 + fork 表），原子写。
    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let now = crate::state::now_ms();
        let file = {
            let mut g = self.inner.lock();
            let StickyInner {
                sticks: st_map,
                forks: fk_map,
                ..
            } = &mut *g;
            trim_sticks(st_map, now);
            trim_forks(fk_map, st_map, now);
            let mut kept: Vec<(&String, &Stick)> =
                g.sticks.iter().filter(|(_, s)| s.alive(now)).collect();
            // v0.2.543：与 trim_sticks 同口径，at 降序、同 at 按 key 升序。
            kept.sort_by(|a, b| b.1.at.cmp(&a.1.at).then_with(|| a.0.as_str().cmp(b.0.as_str())));
            kept.truncate(STICKS_KEPT);
            let sticks: HashMap<String, Stick> = kept
                .into_iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            SticksFile {
                v: 1,
                sticks,
                forks: g.forks.clone(),
            }
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let raw = serde_json::to_vec_pretty(&file).unwrap_or_else(|_| b"{}".to_vec());
        crate::registry::atomic_write(path, &raw)?;
        let m = Self::file_mtime(path);
        let mut g = self.inner.lock();
        g.mod_mtime = m;
        g.from_mtime = m;
        Ok(())
    }

    /// 给面板/诊断看的计数。
    pub fn len(&self, now: u64) -> (usize, usize) {
        let g = self.inner.lock();
        (
            g.sticks.values().filter(|s| s.alive(now)).count(),
            g.forks.len(),
        )
    }
}

/// v0.2.594：粘滞表是否超出条数硬上限（旧内联 `sticks.len() > STICKS_KEPT`）。
/// 常规长度逐值一致：`len <= 4096` → false，`len > 4096` → true；纯比较无算术，`usize::MAX` 亦不溢出。
fn v594_sticks_over_cap(len: usize) -> bool {
    len > STICKS_KEPT
}

fn trim_sticks(sticks: &mut HashMap<String, Stick>, now: u64) {
    // v0.2.594：超限判定改走纯函数 v594_sticks_over_cap（常规长度逐值一致）。
    if v594_sticks_over_cap(sticks.len()) {
        sticks.retain(|_, s| s.alive(now));
        // v0.2.594：retain 后再次判超限同样走 v594_sticks_over_cap。
        if v594_sticks_over_cap(sticks.len()) {
            let mut keep: Vec<(u64, String)> =
                sticks.iter().map(|(k, s)| (s.at, k.clone())).collect();
            // v0.2.543：at 降序、同 at 按 key 升序，避免依赖 HashMap 迭代顺序导致淘汰集合不确定。
            keep.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            let drop: Vec<String> = keep.into_iter().skip(STICKS_KEPT).map(|x| x.1).collect();
            for k in drop {
                sticks.remove(&k);
            }
        }
    }
}

fn trim_forks(forks: &mut HashMap<String, String>, sticks: &HashMap<String, Stick>, now: u64) {
    if forks.len() > FORKS_KEPT {
        forks.retain(|_, from| sticks.get(from).is_some_and(|s| s.alive(now)));
        // v0.2.543：来源全部存活时 retain 不会缩小 map；补硬上限，
        // 按 key 升序保留字典序最小的 FORKS_KEPT 条，结果与 HashMap 迭代顺序无关。
        if forks.len() > FORKS_KEPT {
            let mut keys: Vec<String> = forks.keys().cloned().collect();
            keys.sort();
            let drop: Vec<String> = keys.into_iter().skip(FORKS_KEPT).collect();
            for k in drop {
                forks.remove(&k);
            }
        }
    }
}

/// 全局单表（进程内），由 `Picker` 使用。落盘路径在启动时设置（见 `app.rs`）。
static GLOBAL: std::sync::OnceLock<Arc<StickyTable>> = std::sync::OnceLock::new();

/// 取全局表；首次调用时按 `path`（若给了）建表。
pub fn global_with(path: Option<std::path::PathBuf>) -> Arc<StickyTable> {
    GLOBAL
        .get_or_init(|| {
            Arc::new(match path {
                Some(p) => StickyTable::with_path(p),
                None => StickyTable::memory(),
            })
        })
        .clone()
}

/// 取全局表（只读访问）：若启动时没有调 `global_with`，首次调用建一张纯内存表。
///
/// picker 的每次选号都走这里，所以不能要求调用方再传一遍路径；落盘路径
/// 只在进程启动装配阶段由 `app.rs` 的 `global_with(Some(...))` 设定一次。
pub fn global() -> Arc<StickyTable> {
    global_with(None)
}

// ---------------------------------------------------------------------------
// historyID / stickKey / strictStick —— 与 magpie affinity.go 逐条对拍
// ---------------------------------------------------------------------------

/// 会话条目里「开头」的文本：读 `text` 字段或 content 里第一个 text part。
fn entry_text(v: &serde_json::Value) -> String {
    if let Some(serde_json::Value::String(s)) = v.get("text") {
        return s.clone();
    }
    // 绝大多数客户端把 content 写成纯字符串；漏掉这条会让所有历史哈希撞成同一个空串
    if let Some(serde_json::Value::String(s)) = v.get("content") {
        return s.clone();
    }
    if let Some(parts) = v.get("content").and_then(|c| c.as_array()) {
        for p in parts {
            if let Some(serde_json::Value::String(s)) = p.get("text") {
                return s.clone();
            }
        }
    }
    String::new()
}

/// 取会话标识：`prompt_cache_key`、Claude Code 的 session header、或
/// magpie 的 `X-Magpie-Session` / `x-session-id`。
fn request_session_key(headers: &[(String, String)], body: &serde_json::Value) -> String {
    for (k, v) in headers {
        let lk = k.to_ascii_lowercase();
        if matches!(
            lk.as_str(),
            "x-claude-code-session-id"
                | "x-magpie-session"
                | "x-session-id"
                | "session-id"
                | "x-codex-session-id"
        ) && !v.trim().is_empty()
        {
            return v.trim().to_string();
        }
    }
    if let Some(s) = body.get("prompt_cache_key").and_then(|v| v.as_str()) {
        if !s.trim().is_empty() {
            return s.trim().to_string();
        }
    }
    if let Some(s) = body.get("session_id").and_then(|v| v.as_str()) {
        if !s.trim().is_empty() {
            return s.trim().to_string();
        }
    }
    String::new()
}

/// 子代理标识：`x-claude-code-agent-id` 或 `x-agent-id`（magpie `subOf`）。
fn sub_of(headers: &[(String, String)]) -> String {
    for (k, v) in headers {
        let lk = k.to_ascii_lowercase();
        if matches!(
            lk.as_str(),
            "x-claude-code-agent-id" | "x-agent-id" | "x-subagent-id"
        ) && !v.trim().is_empty()
        {
            return v.trim().to_string();
        }
    }
    String::new()
}

/// 是否显式带会话名（magpie `sessionNamed`）。
fn session_named(headers: &[(String, String)], body: &serde_json::Value) -> bool {
    !request_session_key(headers, body).is_empty()
}

/// 拼粘滞键：`scope|会话标识[|agent:子代理]`。
/// 若没有任何会话标识：Session 模式返回 `scope|history:<hash>`；Off 返回空串。
///
/// `off` 严格保持旧行为——只认请求体的 `prompt_cache_key`、不加子代理后缀，
/// 这样默认配置下的粘滞命中面与 v0.2.134 完全一致，升级不会让老用户突然改变
/// 选号结果；只有显式把 `affinity` 开成 `session` / `strict` 才启用 header 识别、
/// history 哈希与子代理分键。
pub fn stick_key(
    scope: &str,
    headers: &[(String, String)],
    body: &serde_json::Value,
    mode: AffinityMode,
) -> String {
    let mut id = if mode == AffinityMode::Off {
        body.get("prompt_cache_key")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    } else {
        request_session_key(headers, body)
    };
    if id.is_empty() {
        if mode == AffinityMode::Off {
            return String::new();
        }
        id = history_id_value(body).unwrap_or_default();
        if id.is_empty() {
            return String::new();
        }
    }
    let mut key = format!("{scope}|{id}");
    if mode != AffinityMode::Off {
        let sub = sub_of(headers);
        if !sub.is_empty() {
            key.push_str("|agent:");
            key.push_str(&sub);
        }
    }
    key
}

/// 严格模式 fork 映射键：`scope|magpie-history-<12hex>`。
fn fork_key(scope: &str, hid: &str) -> String {
    format!("{scope}|{hid}")
}

/// `historyID` 的 Value 版：对 `messages` / `input` 逐条序列化、sha256 前 12 字节 hex。
///
/// 口径与 Go 版一致：
/// - 跳过 role 为 `system` / `developer` 的条目；
/// - 写到第一条非 `user` 条目为止（含它）；
/// - 若第一条非 system/developer 就不是 user（历史被客户端截断）→ `None`；
/// - 若全是 user（还没回答过）→ `None`（没有可对拍的"开头+回答"）；
/// - 返回带 `magpie-history-` 前缀的 24 位 hex 串。
pub fn history_id_value(body: &serde_json::Value) -> Option<String> {
    let items: Vec<&serde_json::Value> = body
        .get("messages")
        .and_then(|m| m.as_array())
        .map(|a| a.iter().collect())
        .filter(|v: &Vec<&serde_json::Value>| !v.is_empty())
        .or_else(|| {
            body.get("input")
                .and_then(|m| m.as_array())
                .map(|a| a.iter().collect())
                .filter(|v: &Vec<&serde_json::Value>| !v.is_empty())
        })
        .unwrap_or_default();
    if items.is_empty() {
        return None;
    }
    let mut h = Sha256::new();
    let mut n = 0usize;
    for it in items {
        let role = it.get("role").and_then(|r| r.as_str()).unwrap_or("");
        if role == "system" || role == "developer" {
            continue;
        }
        if n > 0 {
            h.update(b"\n");
        }
        n += 1;
        h.update(entry_text(it).as_bytes());
        if role != "user" {
            if n == 1 {
                return None;
            }
            let digest = h.finalize();
            let mut hex = String::with_capacity(24);
            for b in &digest[..12] {
                hex.push_str(&format!("{b:02x}"));
            }
            return Some(format!("magpie-history-{hex}"));
        }
    }
    None
}

/// 字节版 `historyID`（与 Go 版同口径；调用方传原始请求体）。
pub fn history_id(body: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    history_id_value(&v)
}

/// 严格模式下的 fork 解析：若按会话键没找到，但 history 哈希能映射回旧会话键，
/// 就沿 fork 表找回旧记录。返回 `(记录, 是否来自 fork)`。
pub fn resolve_strict(
    table: &StickyTable,
    scope: &str,
    headers: &[(String, String)],
    body: &serde_json::Value,
    key: &str,
    now: u64,
) -> (Option<Stick>, bool) {
    let direct = table.get(key, now);
    // 子代理分键不参与 history fork（magpie：strings.Contains(key,"|agent:") 直接返回）
    if key.contains("|agent:") || !session_named(headers, body) {
        return (direct, false);
    }
    let Some(hid) = history_id_value(body) else {
        return (direct, false);
    };
    let at = fork_key(scope, &hid);
    if direct.is_some() {
        table.fork_note(&at, key, now);
        return (direct, false);
    }
    if let Some(from) = table.fork_get(&at, now) {
        if from != key {
            if let Some(prev) = table.get(&from, now) {
                return (Some(prev), true);
            }
        }
    }
    (None, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn msgs(role_text: &[(&str, &str)]) -> serde_json::Value {
        json!({
            "model": "gpt-test",
            "messages": role_text
                .iter()
                .map(|(r, t)| json!({"role": r, "content": t}))
                .collect::<Vec<_>>()
        })
    }

    #[test]
    fn history_id_skips_system_and_hashes_opening_up_to_first_answer() {
        let b = msgs(&[
            ("system", "you are helpful"),
            ("developer", "tools"),
            ("user", "hello there"),
            ("assistant", "hi!"),
            ("user", "second question"),
            ("assistant", "second answer"),
        ]);
        let id = history_id_value(&b).expect("must hash");
        assert!(id.starts_with("magpie-history-"));
        assert_eq!(id.len(), "magpie-history-".len() + 24);
        // system/developer 被跳过；只写到第一条非 user 为止 → 第一轮之后的内容
        // （第二问第二答）不参与哈希：对话继续往下长，哈希不变、仍是同一段
        // 历史前缀。
        let b2 = msgs(&[
            ("user", "hello there"),
            ("assistant", "hi!"),
            ("user", "a completely different follow-up"),
            ("assistant", "a different reply"),
        ]);
        assert_eq!(history_id_value(&b2).as_deref(), Some(id.as_str()));
        // 改开头 → 哈希变
        let b3 = msgs(&[("user", "hello there!"), ("assistant", "hi!")]);
        assert_ne!(history_id_value(&b3).as_deref(), Some(id.as_str()));
        // 改第一轮回答 → 哈希也变（回答本身属于「第一轮」，是分叉前的共同前缀）
        let b4 = msgs(&[("user", "hello there"), ("assistant", "hi there!")]);
        assert_ne!(history_id_value(&b4).as_deref(), Some(id.as_str()));
    }

    #[test]
    fn history_id_none_for_truncated_history_and_unanswered() {
        // 第一条非 system/developer 就是 assistant → 客户端截断，无开头
        let b = msgs(&[("assistant", "hi"), ("user", "later")]);
        assert_eq!(history_id_value(&b), None);
        // 只有 user、还没回答 → 没有开头+回答对，不产哈希
        let b = msgs(&[("user", "only question")]);
        assert_eq!(history_id_value(&b), None);
        // 空 messages / input 数组 → None
        assert_eq!(history_id_value(&json!({"messages": []})), None);
        assert_eq!(history_id_value(&json!({})), None);
    }

    #[test]
    fn history_id_accepts_responses_input_array() {
        let b = json!({"input": [
            {"role": "user", "content": [{"type": "input_text", "text": "q1"}]},
            {"role": "assistant", "content": [{"type": "output_text", "text": "a1"}]}
        ]});
        let id = history_id_value(&b).expect("input array supported");
        assert!(id.starts_with("magpie-history-"));
    }

    #[test]
    fn stick_key_separates_subagent_from_main_session() {
        let body = msgs(&[("user", "q"), ("assistant", "a")]);
        let main = stick_key(
            "g1",
            &headers(&[("x-claude-code-session-id", "S1")]),
            &body,
            AffinityMode::Session,
        );
        let sub = stick_key(
            "g1",
            &headers(&[
                ("x-claude-code-session-id", "S1"),
                ("x-claude-code-agent-id", "agent-7"),
            ]),
            &body,
            AffinityMode::Session,
        );
        assert_eq!(main, "g1|S1");
        assert_eq!(sub, "g1|S1|agent:agent-7");
        assert_ne!(main, sub);
        // 没会话标识：Session 模式退化到 history 哈希，Off 直接空
        let off = stick_key("g1", &headers(&[]), &body, AffinityMode::Off);
        assert_eq!(off, "");
        let sess = stick_key("g1", &headers(&[]), &body, AffinityMode::Session);
        assert!(sess.starts_with("g1|magpie-history-"));
    }

    #[test]
    fn strict_fork_finds_original_stick_after_branch() {
        let table = StickyTable::memory();
        let now = 1_000_000u64;
        let base = msgs(&[("user", "opening"), ("assistant", "answer")]);
        let h1 = headers(&[("x-claude-code-session-id", "S1")]);
        let k1 = stick_key("g1", &h1, &base, AffinityMode::Strict);
        table.put(&k1, Stick::new("g1", "acct-A", "gpt-test", now));
        // 同会话同历史 → 直接命中，不涉及 fork
        let (st, forked) = resolve_strict(&table, "g1", &h1, &base, &k1, now + 1);
        assert!(st.is_some());
        assert!(!forked);
        // 换了会话名但历史开头一致（分叉/迁移）→ fork 表找回 acct-A
        let fork = msgs(&[
            ("system", "prefix"),
            ("user", "opening"),
            ("assistant", "answer"),
            ("user", "branch"),
        ]);
        let h2 = headers(&[("x-claude-code-session-id", "S2")]);
        let k2 = stick_key("g1", &h2, &fork, AffinityMode::Strict);
        assert_ne!(k1, k2);
        let (st, forked) = resolve_strict(&table, "g1", &h2, &fork, &k2, now + 2);
        assert!(forked, "should be found via fork map");
        assert_eq!(st.unwrap().who, "acct-A");
    }

    #[test]
    fn subagent_keys_never_use_history_fork() {
        let table = StickyTable::memory();
        let now = 5_000u64;
        let body = msgs(&[("user", "q"), ("assistant", "a")]);
        let sub = headers(&[
            ("x-claude-code-session-id", "S1"),
            ("x-claude-code-agent-id", "agent-1"),
        ]);
        let k = stick_key("g1", &sub, &body, AffinityMode::Strict);
        let (st, forked) = resolve_strict(&table, "g1", &sub, &body, &k, now);
        assert!(st.is_none());
        assert!(!forked);
        assert_eq!(table.len(now).1, 0);
    }

    #[test]
    fn sticks_expire_after_thirty_days_and_trim_over_cap() {
        let table = StickyTable::memory();
        let now = 100_000_000u64;
        table.put("a", Stick::new("g", "acct", "m", now));
        assert!(table.get("a", now + 1).is_some());
        assert!(table.get("a", now + STICK_KEEP_MS + 1).is_none());
        // 超过 4096 条时只留最新且未过期的
        let t2 = StickyTable::memory();
        for i in 0..(STICKS_KEPT + 50) {
            t2.put(
                &format!("k{i}"),
                Stick::new("g", format!("acct{i}"), "m", now + i as u64),
            );
        }
        assert!(t2.len(now + STICKS_KEPT as u64).0 <= STICKS_KEPT + 50);
        // 过期条目在下次 put 时被清
        let late = now + STICK_KEEP_MS + 10_000_000;
        t2.put("fresh", Stick::new("g", "acct-x", "m", late));
        assert_eq!(t2.len(late).0, 1);
    }

    #[test]
    fn table_roundtrips_through_disk_with_mtime_reload() {
        let dir = std::env::temp_dir().join(format!(
            "gw_affinity_test_{}_{}",
            std::process::id(),
            crate::state::now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("affinity.json");
        // 落盘只保留未过期的记录，所以时间戳必须贴近真实时钟（真实的
        // `now_ms()`），用假时钟会被 30 天 TTL 过滤掉，测出来的就不是落盘语义。
        let now = crate::state::now_ms();
        let a = StickyTable::with_path(path.clone());
        a.put("k1", Stick::new("g1", "acct-A", "m", now));
        a.fork_note("g1|magpie-history-deadbeef", "k1", now);
        a.save().unwrap();
        // 新表实例（模拟重启）读同文件
        let b = StickyTable::with_path(path.clone());
        assert_eq!(b.get("k1", now + 5).map(|s| s.who), Some("acct-A".into()));
        assert_eq!(
            b.fork_get("g1|magpie-history-deadbeef", now + 5).as_deref(),
            Some("k1")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- §4.421：affinity.rs 三个纯测试直测模式/Stick 生命周期/SticksFile 默认、history_id 前缀与文本优先级、stick_key/fork 解析、表上限/trim/落盘重载 ----
    #[test]
    fn affinity_mode_stick_lifecycle_sticksfile_and_history_id_edges() {
        assert_eq!(AffinityMode::default(), AffinityMode::Off);
        assert_eq!(AffinityMode::Off.as_str(), "off");
        assert_eq!(AffinityMode::Session.as_str(), "session");
        assert_eq!(AffinityMode::Strict.as_str(), "strict");
        assert_eq!(AffinityMode::parse(" session "), AffinityMode::Session);
        assert_eq!(AffinityMode::parse("STRICT"), AffinityMode::Strict);
        assert_eq!(AffinityMode::parse(""), AffinityMode::Off);
        assert_eq!(AffinityMode::parse("bogus"), AffinityMode::Off);
        assert_eq!(AffinityMode::parse(" off "), AffinityMode::Off);

        assert_eq!(STICK_KEEP_MS, 30 * 24 * 3600 * 1000);
        assert_eq!(STICKS_KEPT, 4096);
        assert_eq!(FORKS_KEPT, 4096);

        let s = Stick::new("g1", "acct", "m1", 100);
        assert_eq!(s.gid, "g1");
        assert_eq!(s.who, "acct");
        assert_eq!(s.model, "m1");
        assert_eq!(s.at, 100);
        assert!(s.alive(100));
        assert!(s.alive(100 + STICK_KEEP_MS));
        assert!(!s.alive(100 + STICK_KEEP_MS + 1));
        assert!(!s.alive(99), "future timestamp is not alive");
        let zero = Stick::new("g", "w", "", 0);
        assert!(zero.alive(0));
        assert!(zero.alive(STICK_KEEP_MS));
        assert!(!zero.alive(STICK_KEEP_MS + 1));

        assert_eq!(default_version(), 1);
        let file: SticksFile = serde_json::from_value(json!({})).unwrap();
        assert_eq!(file.v, 1);
        assert!(file.sticks.is_empty());
        assert!(file.forks.is_empty());
        let file2: SticksFile = serde_json::from_value(json!({
            "sticks": {"k": {"who": "w"}},
            "forks": {"f": "k"}
        }))
        .unwrap();
        assert_eq!(file2.v, 1);
        let st2 = &file2.sticks["k"];
        assert_eq!(st2.who, "w");
        assert_eq!(st2.gid, "");
        assert_eq!(st2.model, "");
        assert_eq!(st2.at, 0);
        assert_eq!(file2.forks["f"], "k");
        let file3 = SticksFile {
            v: 7,
            sticks: HashMap::from([("k".to_string(), s.clone())]),
            forks: HashMap::from([("f".to_string(), "k".to_string())]),
        };
        let back: SticksFile =
            serde_json::from_str(&serde_json::to_string(&file3).unwrap()).unwrap();
        assert_eq!(back.v, 7);
        assert_eq!(back.sticks["k"], s);
        assert_eq!(back.forks["f"], "k");
        assert_eq!(SticksFile::default().v, 0, "Default derive leaves v=0");

        let hid = |texts: &[&str]| -> String {
            let mut h = Sha256::new();
            for (i, t) in texts.iter().enumerate() {
                if i > 0 {
                    h.update(b"\n");
                }
                h.update(t.as_bytes());
            }
            let d = h.finalize();
            let mut hex = String::new();
            for b in &d[..12] {
                hex.push_str(&format!("{b:02x}"));
            }
            format!("magpie-history-{hex}")
        };
        let simple = json!({
            "messages": [
                {"role": "system", "content": "sys"},
                {"role": "developer", "content": "dev"},
                {"role": "user", "content": "q"},
                {"role": "assistant", "content": "a"},
                {"role": "user", "content": "later"}
            ]
        });
        let id = history_id_value(&simple).unwrap();
        assert_eq!(id, "magpie-history-27d2d5c8276a1f606af38834");
        assert_eq!(id, hid(&["q", "a"]));
        assert_eq!(id.len(), "magpie-history-".len() + 24);

        let text_prec = json!({"messages": [
            {"role": "user", "text": "t", "content": "ignored"},
            {"role": "assistant", "content": "a"}
        ]});
        assert_eq!(
            history_id_value(&text_prec).unwrap(),
            "magpie-history-d4413b90a405df66da44d04c"
        );
        let nonstring_text = json!({"messages": [
            {"role": "user", "text": 5, "content": "c"},
            {"role": "assistant", "content": "a"}
        ]});
        assert_eq!(history_id_value(&nonstring_text).unwrap(), hid(&["c", "a"]));
        let arr_text = json!({"messages": [
            {"role": "user", "content": [{"type": "image"}, {"text": "p1"}, {"text": "p2"}]},
            {"role": "assistant", "content": [{"text": "p3"}]}
        ]});
        assert_eq!(history_id_value(&arr_text).unwrap(), hid(&["p1", "p3"]));
        let arr_no_text = json!({"messages": [
            {"role": "user", "content": [{"type": "image", "text": 7}]},
            {"role": "assistant", "content": "a"}
        ]});
        assert_eq!(
            history_id_value(&arr_no_text).unwrap(),
            "magpie-history-7361a6f4b374745deaf896ac",
            "missing entry text hashes as empty string"
        );
        let no_content = json!({"messages": [
            {"role": "user", "content": "u"},
            {"content": "x"}
        ]});
        assert_eq!(
            history_id_value(&no_content).unwrap(),
            "magpie-history-694858b2ce598e53378e9002",
            "second entry with missing role terminates hashing"
        );
        let unicode = json!({"messages": [
            {"role": "user", "content": "你好"},
            {"role": "assistant", "content": "世界"}
        ]});
        assert_eq!(history_id_value(&unicode).unwrap(), hid(&["你好", "世界"]));

        for b in [
            json!({"messages": [{"role": "assistant", "content": "a"}, {"role": "user", "content": "u"}]}),
            json!({"messages": [{"role": "user", "content": "only"}]}),
            json!({"messages": [{"role": "system", "content": "s"}]}),
            json!({"messages": []}),
            json!({"messages": [], "input": []}),
            json!({"messages": "bad", "input": 5}),
            json!({}),
            json!([1, 2, 3]),
            json!({"messages": ["not-an-object", {"role": "assistant", "content": "a"}]}),
        ] {
            assert_eq!(history_id_value(&b), None, "{b}");
        }

        let inp = json!({"input": [
            {"role": "system", "content": "s"},
            {"role": "user", "content": [{"type": "input_text", "text": "q1"}]},
            {"role": "assistant", "content": [{"type": "output_text", "text": "a1"}]},
            {"role": "user", "content": "tail"}
        ]});
        assert_eq!(
            history_id_value(&inp).unwrap(),
            "magpie-history-6e3534d972589d325a7b97ca"
        );
        let both = json!({
            "messages": [{"role": "user", "content": "q"}, {"role": "assistant", "content": "a"}],
            "input": [{"role": "user", "content": "q1"}, {"role": "assistant", "content": "a1"}]
        });
        assert_eq!(
            history_id_value(&both).unwrap(),
            "magpie-history-27d2d5c8276a1f606af38834",
            "messages wins over input"
        );
        let msg_empty_input_good = json!({
            "messages": [],
            "input": [{"role": "user", "content": "q1"}, {"role": "assistant", "content": "a1"}]
        });
        assert_eq!(
            history_id_value(&msg_empty_input_good).unwrap(),
            "magpie-history-6e3534d972589d325a7b97ca"
        );
        assert_eq!(history_id(b"not json"), None);
        assert_eq!(
            history_id(br#"{"messages":[{"role":"user","content":"q"},{"role":"assistant","content":"a"}]}"#),
            Some("magpie-history-27d2d5c8276a1f606af38834".to_string())
        );
    }

    #[test]
    fn stick_key_off_session_subagent_fork_note_and_resolve_edges() {
        let qa = json!({"messages": [{"role": "user", "content": "q"}, {"role": "assistant", "content": "a"}]});
        let only_user = json!({"messages": [{"role": "user", "content": "q"}]});
        let hh = headers(&[
            ("X-CLAUDE-CODE-SESSION-ID", "  S1  "),
            ("x-session-id", "S2"),
        ]);

        assert_eq!(
            stick_key("g", &hh, &qa, AffinityMode::Off),
            "",
            "Off ignores session headers and history"
        );
        assert_eq!(
            stick_key(
                "g",
                &hh,
                &json!({"prompt_cache_key": "  ck  "}),
                AffinityMode::Off
            ),
            "g|ck"
        );
        assert_eq!(
            stick_key(
                "g",
                &hh,
                &json!({"prompt_cache_key": "  "}),
                AffinityMode::Off
            ),
            ""
        );
        assert_eq!(
            stick_key("g", &hh, &json!({"prompt_cache_key": 7}), AffinityMode::Off),
            ""
        );
        assert_eq!(
            stick_key(
                "g",
                &headers(&[("x-claude-code-agent-id", "ag")]),
                &json!({"prompt_cache_key": "ck"}),
                AffinityMode::Off
            ),
            "g|ck",
            "Off never appends agent suffix"
        );
        assert_eq!(stick_key("g", &[], &only_user, AffinityMode::Off), "");

        assert_eq!(stick_key("g", &hh, &qa, AffinityMode::Session), "g|S1");
        assert_eq!(
            stick_key(
                "g",
                &headers(&[("x-session-id", " S2 "), ("x-claude-code-session-id", "S1")]),
                &qa,
                AffinityMode::Session
            ),
            "g|S2",
            "first matching header in header order wins"
        );
        for key in [
            "x-claude-code-session-id",
            "x-magpie-session",
            "x-session-id",
            "session-id",
            "x-codex-session-id",
        ] {
            let hs = headers(&[(key, " sid ")]);
            assert_eq!(
                stick_key("g", &hs, &qa, AffinityMode::Session),
                "g|sid",
                "{key}"
            );
            assert_eq!(
                stick_key("g", &hs, &qa, AffinityMode::Strict),
                "g|sid",
                "{key}"
            );
        }
        assert_eq!(
            stick_key(
                "g",
                &headers(&[
                    ("x-session-id", "   "),
                    ("x-claude-code-session-id", "S1"),
                    ("x-custom", "ignored")
                ]),
                &qa,
                AffinityMode::Session
            ),
            "g|S1"
        );
        assert_eq!(
            stick_key(
                "g",
                &headers(&[("x-session-id", "  ")]),
                &json!({"prompt_cache_key": " pck "}),
                AffinityMode::Session
            ),
            "g|pck"
        );
        assert_eq!(
            stick_key(
                "g",
                &headers(&[("x-session-id", " ")]),
                &json!({"prompt_cache_key": "  ", "session_id": " body "}),
                AffinityMode::Session
            ),
            "g|body"
        );
        assert_eq!(
            stick_key("g", &[], &only_user, AffinityMode::Session),
            "",
            "no session and no history yields empty"
        );
        assert_eq!(
            stick_key("g", &[], &qa, AffinityMode::Session),
            "g|magpie-history-27d2d5c8276a1f606af38834"
        );
        assert_eq!(
            stick_key("g", &[], &qa, AffinityMode::Strict),
            "g|magpie-history-27d2d5c8276a1f606af38834"
        );

        for key in ["x-claude-code-agent-id", "x-agent-id", "x-subagent-id"] {
            let hs = headers(&[("x-session-id", "S1"), (key, " ag ")]);
            assert_eq!(
                stick_key("g", &hs, &qa, AffinityMode::Session),
                "g|S1|agent:ag",
                "{key}"
            );
            assert_eq!(
                stick_key("g", &hs, &qa, AffinityMode::Strict),
                "g|S1|agent:ag",
                "{key}"
            );
        }
        assert_eq!(
            stick_key(
                "g",
                &headers(&[("x-claude-code-agent-id", "  "), ("x-agent-id", "ag2")]),
                &qa,
                AffinityMode::Session
            ),
            "g|magpie-history-27d2d5c8276a1f606af38834|agent:ag2",
            "agent header is not a session key but still suffixes history key"
        );
        assert_eq!(
            stick_key(
                "g",
                &headers(&[("x-subagent-id", "  ")]),
                &json!({"session_id": "sid"}),
                AffinityMode::Session
            ),
            "g|sid"
        );

        assert!(!session_named(&headers(&[("x-session-id", "  ")]), &qa));
        assert!(session_named(&hh, &qa));
        assert!(session_named(&[], &json!({"prompt_cache_key": "k"})));
        assert_eq!(
            sub_of(&headers(&[
                ("x-claude-code-agent-id", " "),
                ("x-agent-id", " a ")
            ])),
            "a"
        );
        assert_eq!(sub_of(&headers(&[("x-session-id", "S1")])), "");
        assert_eq!(fork_key("g", "magpie-history-abc"), "g|magpie-history-abc");
        assert_eq!(entry_text(&json!({"text": "t", "content": "c"})), "t");
        assert_eq!(entry_text(&json!({"content": "c"})), "c");
        assert_eq!(entry_text(&json!({"text": 1, "content": "c"})), "c");
        assert_eq!(
            entry_text(&json!({"content": [{"text": 7}, {"text": "ok"}]})),
            "ok"
        );
        assert_eq!(entry_text(&json!({})), "");
        assert_eq!(entry_text(&json!({"text": 1})), "");

        let table = StickyTable::memory();
        let now = 1_000_000u64;
        let h1 = headers(&[("x-claude-code-session-id", "S1")]);
        let k1 = stick_key("g1", &h1, &qa, AffinityMode::Strict);
        assert_eq!(
            resolve_strict(&table, "g1", &h1, &qa, &k1, now),
            (None, false)
        );
        table.fork_note("", "k1", now);
        table.fork_note("at", "", now);
        assert_eq!(table.len(now), (0, 0));
        let agent_literal = "g1|S9|agent:x";
        assert_eq!(
            resolve_strict(&table, "g1", &h1, &qa, agent_literal, now),
            (None, false)
        );
        assert_eq!(table.len(now).1, 0);
        let h_empty: &[(String, String)] = &[];
        assert_eq!(
            resolve_strict(&table, "g1", h_empty, &only_user, &k1, now),
            (None, false)
        );
        assert_eq!(
            resolve_strict(&table, "g1", &h1, &only_user, &k1, now),
            (None, false)
        );
        table.put(&k1, Stick::new("g1", "acct-A", "m", now));
        let (d, f) = resolve_strict(&table, "g1", &h1, &qa, &k1, now);
        assert_eq!(d.as_ref().map(|s| s.who.as_str()), Some("acct-A"));
        assert!(!f);
        let at = fork_key("g1", &history_id_value(&qa).unwrap());
        assert_eq!(table.fork_get(&at, now).as_deref(), Some(k1.as_str()));

        let base2 = json!({"messages": [
            {"role": "system", "content": "prefix"},
            {"role": "user", "content": "q"},
            {"role": "assistant", "content": "a"},
            {"role": "user", "content": "tail"}
        ]});
        let h2 = headers(&[("x-claude-code-session-id", "S2")]);
        let k2 = stick_key("g1", &h2, &base2, AffinityMode::Strict);
        assert_ne!(k2, k1);
        let (d2, f2) = resolve_strict(&table, "g1", &h2, &base2, &k2, now + 1);
        assert_eq!(d2.as_ref().map(|s| s.who.as_str()), Some("acct-A"));
        assert!(f2);
        assert_eq!(
            resolve_strict(&table, "g2", &h2, &base2, &k2, now + 1),
            (None, false),
            "fork lookup is scoped"
        );

        let h3 = headers(&[("x-claude-code-session-id", "S3")]);
        let k3 = stick_key("g1", &h3, &base2, AffinityMode::Strict);
        table.put(&k3, Stick::new("g1", "acct-C", "m", now + 2));
        let (d4, f4) = resolve_strict(&table, "g1", &h3, &base2, &k3, now + 3);
        assert_eq!(d4.as_ref().map(|s| s.who.as_str()), Some("acct-C"));
        assert!(!f4);
        assert_eq!(
            table.fork_get(&at, now + 3).as_deref(),
            Some(k1.as_str()),
            "existing fork source kept while alive"
        );
        table.fork_note(&at, &k1, now + 4);
        assert_eq!(table.fork_get(&at, now + 4).as_deref(), Some(k1.as_str()));
        let at_other = "g1|magpie-history-000000000000000000000000";
        table.put("other", Stick::new("g1", "acct-O", "m", now));
        table.fork_note(at_other, "other", now);
        table.fork_note(at_other, &k1, now + 5);
        assert_eq!(
            table.fork_get(at_other, now + 5).as_deref(),
            Some("other"),
            "alive source keeps old fork mapping"
        );
        let late = now + STICK_KEEP_MS + 100;
        table.fork_note(at_other, &k1, late);
        assert_eq!(table.fork_get(at_other, late).as_deref(), Some(k1.as_str()));

        let h4 = headers(&[("x-session-id", "S4")]);
        let k4 = stick_key("g1", &h4, &base2, AffinityMode::Strict);
        let (d5, f5) = resolve_strict(&table, "g1", &h4, &base2, &k4, late + STICK_KEEP_MS + 1);
        assert_eq!((d5, f5), (None, false), "expired fork source gives no hit");

        let ha = headers(&[("x-session-id", "magpie-history-27d2d5c8276a1f606af38834")]);
        let ka = stick_key("g1", &ha, &qa, AffinityMode::Strict);
        let at_qa = fork_key("g1", &history_id_value(&qa).unwrap());
        assert_eq!(ka, at_qa);
        let ta = StickyTable::memory();
        ta.fork_note(&at_qa, &ka, now);
        assert_eq!(
            resolve_strict(&ta, "g1", &ha, &qa, &ka, now),
            (None, false),
            "fork pointing to the same key gives no hit"
        );
    }

    #[test]
    fn sticky_table_caps_trim_fork_and_disk_reload_edges() {
        let now = 1_000_000u64;
        let table = StickyTable::memory();
        assert_eq!(table.len(now), (0, 0));
        assert!(table.get("", now).is_none());
        assert!(table.get("missing", now).is_none());
        table.put("", Stick::new("g", "w", "m", now));
        table.put("k", Stick::new("g", "", "m", now));
        assert_eq!(table.len(now), (0, 0), "empty key or who is ignored");
        table.put("k", Stick::new("g", "w1", "m", now));
        table.put("k", Stick::new("g", "w2", "m2", now + 1));
        assert_eq!(
            table.get("k", now + 1).map(|s| (s.who, s.model)),
            Some(("w2".to_string(), "m2".to_string()))
        );
        assert!(table.get("k", now + STICK_KEEP_MS + 2).is_none());
        assert!(table.save().is_ok(), "memory table save is a no-op Ok");
        let expired = now + STICK_KEEP_MS + 5;
        table.put("old", Stick::new("g", "wold", "m", now));
        assert_eq!(table.len(expired), (0, 0), "len counts only alive sticks");
        assert!(table.get("old", expired).is_none());
        table.put("fresh", Stick::new("g", "wfresh", "m", expired));
        assert!(table.get("old", expired).is_none());
        assert_eq!(
            table.len(expired),
            (1, 0),
            "put below cap does not trim expired entries"
        );

        let mut sticks: HashMap<String, Stick> = HashMap::new();
        for i in 0..(STICKS_KEPT + 3) {
            sticks.insert(format!("k{i}"), Stick::new("g", "w", "m", now + i as u64));
        }
        sticks.insert("dead".to_string(), Stick::new("g", "w", "m", 0));
        trim_sticks(&mut sticks, now + 10_000);
        assert_eq!(sticks.len(), STICKS_KEPT);
        assert!(!sticks.contains_key("dead"));
        assert!(!sticks.contains_key("k0"));
        assert!(!sticks.contains_key("k1"));
        assert!(!sticks.contains_key("k2"));
        assert!(sticks.contains_key("k3"));
        assert!(sticks.contains_key(&format!("k{}", STICKS_KEPT + 2)));
        let mut under: HashMap<String, Stick> = HashMap::new();
        under.insert("dead".to_string(), Stick::new("g", "w", "m", 0));
        trim_sticks(&mut under, now);
        assert_eq!(under.len(), 1, "under cap keeps even expired entries");

        let mut live: HashMap<String, Stick> = HashMap::new();
        live.insert("src-live".to_string(), Stick::new("g", "w", "m", now));
        live.insert("src-dead".to_string(), Stick::new("g", "w", "m", now + 100));
        let mut forks: HashMap<String, String> = HashMap::new();
        for i in 0..FORKS_KEPT {
            forks.insert(format!("f{i}"), "missing".to_string());
        }
        trim_forks(&mut forks, &live, now);
        assert_eq!(forks.len(), FORKS_KEPT, "at cap no trimming");
        forks.insert("keep-live".to_string(), "src-live".to_string());
        forks.insert("keep-dead".to_string(), "src-dead".to_string());
        trim_forks(&mut forks, &live, now);
        assert_eq!(forks.len(), 1);
        assert_eq!(forks.get("keep-live").map(String::as_str), Some("src-live"));

        let t = StickyTable::memory();
        assert!(t.fork_get("at", now).is_none());
        t.fork_note("", "k", now);
        t.fork_note("at", "", now);
        assert_eq!(t.len(now).1, 0);
        t.fork_note("at", "k1", now);
        assert_eq!(t.fork_get("at", now).as_deref(), Some("k1"));
        t.fork_note("at", "k1", now);
        assert_eq!(t.len(now).1, 1);
        let big = StickyTable::memory();
        big.put("alive", Stick::new("g", "w", "m", now));
        for i in 0..=FORKS_KEPT {
            big.fork_note(
                &format!("at{i}"),
                if i == 0 { "alive" } else { "ghost" },
                now,
            );
        }
        let (_, fcnt) = big.len(now);
        assert_eq!(fcnt, 1);
        assert_eq!(big.fork_get("at0", now).as_deref(), Some("alive"));

        let dir = std::env::temp_dir().join(format!(
            "gw_affinity_4421_{}_{}",
            std::process::id(),
            crate::state::now_ms()
        ));
        let path = dir.join("nested").join("affinity.json");
        let missing = StickyTable::with_path(path.clone());
        assert_eq!(missing.get("k", now), None);
        assert_eq!(missing.fork_get("f", now), None);
        missing.save().unwrap();
        assert!(path.is_file(), "save creates missing parent directories");

        let path2 = dir.join("aff2.json");
        std::fs::create_dir_all(&dir).unwrap();
        let t_sec = 1_700_000_000u64;
        let base_ms = t_sec * 1000;
        let write_file = |content: &serde_json::Value, secs: u64| {
            std::fs::write(&path2, serde_json::to_vec(content).unwrap()).unwrap();
            let f = std::fs::OpenOptions::new()
                .write(true)
                .open(&path2)
                .unwrap();
            f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs))
                .unwrap();
        };
        write_file(
            &json!({
                "v": 1,
                "sticks": {
                    "k1": {"who": "A", "at": base_ms},
                    "kX": {"who": "X", "at": 0},
                    "kEmpty": {"who": "", "at": base_ms},
                    "kFuture": {"who": "F", "at": base_ms + 1}
                },
                "forks": {"f_old": "k1"}
            }),
            t_sec,
        );
        let b = StickyTable::with_path(path2.clone());
        assert_eq!(b.get("k1", base_ms).map(|s| s.who), Some("A".into()));
        assert!(b.get("kX", base_ms).is_none());
        assert!(b.get("kEmpty", base_ms).is_none());
        assert!(b.get("kFuture", base_ms).is_none());
        assert_eq!(b.fork_get("f_old", base_ms).as_deref(), Some("k1"));
        assert_eq!(b.len(base_ms), (1, 1));

        write_file(
            &json!({
                "v": 1,
                "sticks": {"k2": {"who": "B", "at": base_ms}},
                "forks": {"f_old": "k2", "f2": "k2"}
            }),
            t_sec,
        );
        assert!(
            b.get("k2", base_ms).is_none(),
            "same mtime as last reload does not re-read"
        );
        write_file(
            &json!({
                "v": 1,
                "sticks": {"k2": {"who": "B", "at": base_ms}},
                "forks": {"f_old": "k2", "f2": "k2"}
            }),
            t_sec + 10,
        );
        assert_eq!(b.get("k2", base_ms).map(|s| s.who), Some("B".into()));
        assert_eq!(
            b.fork_get("f_old", base_ms).as_deref(),
            Some("k1"),
            "reload keeps existing fork mapping"
        );
        assert_eq!(b.fork_get("f2", base_ms).as_deref(), Some("k2"));
        assert_eq!(b.len(base_ms), (2, 2));

        write_file(
            &json!({
                "v": 1,
                "sticks": {
                    "k1": {"who": "OLD", "at": base_ms / 2},
                    "k2": {"who": "NEW", "at": base_ms + 100}
                },
                "forks": {"f_old": "k1", "f2": "k1"}
            }),
            t_sec + 20,
        );
        assert_eq!(
            b.fork_get("f_old", base_ms + 200).as_deref(),
            Some("k1"),
            "fork_get triggers reload and keeps fork source"
        );
        assert_eq!(
            b.get("k2", base_ms + 200).map(|s| s.who),
            Some("NEW".into()),
            "newer disk record replaces older in-memory record"
        );
        assert_eq!(
            b.get("k1", base_ms + 200).map(|s| s.who),
            Some("A".into()),
            "older disk record does not replace newer in-memory record"
        );

        std::fs::write(&path2, b"{broken").unwrap();
        {
            let f = std::fs::OpenOptions::new()
                .write(true)
                .open(&path2)
                .unwrap();
            f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(t_sec + 30))
                .unwrap();
        }
        assert!(
            b.get("zzz", base_ms + 200).is_none(),
            "invalid disk json is ignored"
        );
        assert_eq!(b.get("k1", base_ms + 200).map(|s| s.who), Some("A".into()));
        write_file(
            &json!({
                "v": 1,
                "sticks": {"k3": {"who": "C", "at": base_ms}},
                "forks": {"f3": "k3"}
            }),
            t_sec + 40,
        );
        assert_eq!(b.get("k3", base_ms + 200).map(|s| s.who), Some("C".into()));
        assert_eq!(b.fork_get("f3", base_ms + 200).as_deref(), Some("k3"));

        let path3 = dir.join("save.json");
        let t_save = StickyTable::with_path(path3.clone());
        let rnow = crate::state::now_ms();
        t_save.put("live1", Stick::new("g", "w1", "m", rnow));
        t_save.put("live2", Stick::new("g", "w2", "m", rnow));
        t_save.put("expired", Stick::new("g", "we", "m", 1));
        t_save.fork_note("f_live", "live1", rnow);
        t_save.fork_note("f_dead", "expired", rnow);
        t_save.save().unwrap();
        let raw: SticksFile = serde_json::from_slice(&std::fs::read(&path3).unwrap()).unwrap();
        assert_eq!(raw.v, 1);
        assert!(raw.sticks.contains_key("live1"));
        assert!(raw.sticks.contains_key("live2"));
        assert!(
            !raw.sticks.contains_key("expired"),
            "save drops expired sticks"
        );
        assert_eq!(
            raw.forks.get("f_dead").map(String::as_str),
            Some("expired"),
            "forks under cap are written as-is"
        );
        assert_eq!(
            t_save.inner.lock().mod_mtime,
            StickyTable::file_mtime(&path3)
        );

        let g1 = global();
        let g2 = global_with(None);
        assert!(Arc::ptr_eq(&g1, &g2));
        let g3 = global_with(Some(std::env::temp_dir().join("never_used_4421.json")));
        assert!(Arc::ptr_eq(&g1, &g3));

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.543：trim_sticks 同 at tie-break 与 trim_forks 全 live 硬上限 ----------

    #[test]
    fn trim_sticks_same_at_tie_break_is_deterministic() {
        let now = 2_000_000u64;
        let mut sticks: HashMap<String, Stick> = HashMap::new();
        // 逆序插入 4098 条同 at 记录；旧实现按 HashMap 随机序淘汰，保留集合不确定。
        for i in (0..(STICKS_KEPT + 2)).rev() {
            sticks.insert(format!("k{i:04}"), Stick::new("g", "w", "m", now));
        }
        trim_sticks(&mut sticks, now);
        assert_eq!(sticks.len(), STICKS_KEPT);
        assert!(sticks.contains_key("k0000"));
        assert!(sticks.contains_key("k4095"));
        assert!(!sticks.contains_key("k4096"));
        assert!(!sticks.contains_key("k4097"));

        // 更新的 at 优先保留，即使 key 字典序更大。
        let mut mixed: HashMap<String, Stick> = HashMap::new();
        for i in 0..(STICKS_KEPT + 1) {
            mixed.insert(format!("a{i:04}"), Stick::new("g", "w", "m", now));
        }
        mixed.insert("zzzz".to_string(), Stick::new("g", "w", "m", now + 1));
        trim_sticks(&mut mixed, now + 1);
        assert_eq!(mixed.len(), STICKS_KEPT);
        assert!(mixed.contains_key("zzzz"));
        assert!(mixed.contains_key("a0000"));
        assert!(mixed.contains_key("a4094"));
        assert!(!mixed.contains_key("a4095"));
    }

    #[test]
    fn trim_forks_caps_even_when_all_sources_alive() {
        let now = 2_000_000u64;
        let mut sticks: HashMap<String, Stick> = HashMap::new();
        sticks.insert("alive".to_string(), Stick::new("g", "w", "m", now));
        let mut forks: HashMap<String, String> = HashMap::new();
        for i in 0..(FORKS_KEPT + 100) {
            forks.insert(format!("f{i:05}"), "alive".to_string());
        }
        trim_forks(&mut forks, &sticks, now);
        assert_eq!(forks.len(), FORKS_KEPT, "全部来源存活时也必须封顶");
        assert!(forks.contains_key("f00000"));
        assert!(forks.contains_key("f04095"));
        assert!(!forks.contains_key("f04096"));
        assert!(!forks.contains_key("f04195"));
    }

    // ---------- v0.2.594：粘滞表条数上限判定抽成纯函数 v594_sticks_over_cap ----------

    #[test]
    fn v594_sticks_over_cap_branches() {
        // 算式：len > STICKS_KEPT；手算 STICKS_KEPT = 4096。
        // len = 0 / 1 / 4095 / 4096 → false；4097 / 4146 → true。
        assert_eq!(STICKS_KEPT, 4096);
        assert!(!v594_sticks_over_cap(0));
        assert!(!v594_sticks_over_cap(1));
        assert!(!v594_sticks_over_cap(STICKS_KEPT - 1));
        assert!(!v594_sticks_over_cap(STICKS_KEPT));
        assert!(v594_sticks_over_cap(STICKS_KEPT + 1));
        assert!(v594_sticks_over_cap(STICKS_KEPT + 50));
        // 与旧内联式 `len > STICKS_KEPT` 常规样本逐值一致。
        for len in [0usize, 1, 100, 4095, 4096, 4097, 8192] {
            assert_eq!(v594_sticks_over_cap(len), len > STICKS_KEPT);
        }
        // 退化边界：极大长度 usize::MAX 仍判超限，纯比较不溢出。
        assert!(v594_sticks_over_cap(usize::MAX));
    }

    // ---------- v0.2.647：粘滞存活判定抽成纯函数 v647_stick_alive ----------
    #[test]
    fn v647_stick_alive_branches_match_inline_and_edges() {
        use super::{v647_stick_alive, STICK_KEEP_MS};
        // 常量核对：30 天毫秒数。
        assert_eq!(STICK_KEEP_MS, 2_592_000_000);
        // 常规：at=100，now 在保留窗口内 / 恰等窗口 / 窗口外 1ms。
        assert!(v647_stick_alive(100, 100));
        assert!(v647_stick_alive(100, 101));
        assert!(v647_stick_alive(100, 100 + STICK_KEEP_MS));
        assert!(!v647_stick_alive(100, 100 + STICK_KEEP_MS + 1));
        // at=0 边界（Python 实算：2_592_000_000 与 2_592_000_001）。
        assert!(v647_stick_alive(0, 0));
        assert!(v647_stick_alive(0, 2_592_000_000));
        assert!(!v647_stick_alive(0, 2_592_000_001));
        // 未来时间戳：at > now 一律 false（短路，不发生下溢）。
        assert!(!v647_stick_alive(101, 100));
        assert!(!v647_stick_alive(u64::MAX, 0));
        // 极值：u64::MAX - KEEP = 18_446_744_071_117_551_615 恰等窗口存活，差 1 即过期。
        assert_eq!(u64::MAX - STICK_KEEP_MS, 18_446_744_071_117_551_615);
        assert!(v647_stick_alive(u64::MAX, u64::MAX));
        assert!(v647_stick_alive(u64::MAX - 1, u64::MAX));
        assert!(v647_stick_alive(18_446_744_071_117_551_615, u64::MAX));
        assert!(!v647_stick_alive(18_446_744_071_117_551_614, u64::MAX));
        // 逐项对照旧内联式。
        for at in [0u64, 100, 101, u64::MAX - STICK_KEEP_MS, u64::MAX - 1, u64::MAX] {
            for now in [0u64, 100, 101, 100 + STICK_KEEP_MS, u64::MAX] {
                let old = at <= now && now - at <= STICK_KEEP_MS;
                assert_eq!(v647_stick_alive(at, now), old, "at={at} now={now}");
            }
        }
    }
}
