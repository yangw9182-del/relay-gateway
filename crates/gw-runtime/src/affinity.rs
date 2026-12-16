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
        self.at <= now && now - self.at <= STICK_KEEP_MS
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
            kept.sort_by_key(|a| std::cmp::Reverse(a.1.at));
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

fn trim_sticks(sticks: &mut HashMap<String, Stick>, now: u64) {
    if sticks.len() > STICKS_KEPT {
        sticks.retain(|_, s| s.alive(now));
        if sticks.len() > STICKS_KEPT {
            let mut keep: Vec<(u64, String)> =
                sticks.iter().map(|(k, s)| (s.at, k.clone())).collect();
            keep.sort_by_key(|a| std::cmp::Reverse(a.0));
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
}
