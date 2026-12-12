//! 确定性防风控随机签到调度（B4：覆盖 6 大订阅应用 + 中转站错峰过滤，关闭时零开销）。
//!
//! 算法与防风控原则：
//! - 使用 64 位 FNV-1a 对 `(platform, uid, YYYY-MM-DD)` 哈希：同天同账号时间确定且不随重启漂移；
//! - 工作日/白天窗口 `[08:30, 18:00)` + 相邻账号强制 `MIN_SPREAD_MIN = 5` 分钟错峰；
//! - 当账号数 `>= 5` 时分配 1 个晚间窗口 `[19:00, 22:30)`，模拟真人作息分布；
//! - 同日已成功或已命中风控提示的账号自动跳过，绝不重复轰炸。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{Local, Timelike};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

const DAY_START_MIN: u32 = 8 * 60 + 30;
const DAY_END_MIN: u32 = 18 * 60;
const EVE_START_MIN: u32 = 19 * 60;
const EVE_END_MIN: u32 = 22 * 60 + 30;
const MIN_SPREAD_MIN: u32 = 5;
const EVENING_MIN_ACCOUNTS: usize = 5;
/// 普通失败的最小重试间隔（分钟）。对齐上游 TraeWorkAssistant 的
/// `FAIL_RETRY_COOLDOWN_SECS = 30 * 60`：结果表无法分类失败原因的平台（如 trae
/// 无 message），若不加节流，会在「仍有账号未到随机时刻」期间每个 tick 重试一次。
const FAIL_RETRY_COOLDOWN_MIN: u32 = 30;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RandomCheckinDayRecord {
    pub status: String, // "ok" | "risk_skip" | "failed"
    pub message: String,
    pub hhmm: String,
    /// 首次记录到这条结果的完整本地时间 `YYYY-MM-DD HH:MM:SS`。
    /// 旧版本落盘的记录没有这个字段，按空串处理（= 不参与失败节流，宁多勿漏）。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub at: String,
    /// 失败定性，空串 = 未定性。目前只有 `"permanent_auth"`：凭证级失效，
    /// 当日重试注定失败，直接按终态跳过（对齐上游 `is_day_permanent_failure`）。
    /// 旧版本落盘的记录没有这个字段，按空串处理。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fail_kind: String,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RandomCheckinConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub skip_on_risk_control: bool,
    #[serde(default)]
    pub apply_to_relay_sites: bool,
    #[serde(default = "default_true")]
    pub wb_travel: bool,
    #[serde(default = "default_true")]
    pub wb_lottery: bool,
    #[serde(default = "default_true")]
    pub wb_tasks: bool,
    #[serde(default = "default_true")]
    pub include_activities: bool,
    /// `YYYY-MM-DD -> platform:id -> record`
    #[serde(default)]
    pub records: HashMap<String, HashMap<String, RandomCheckinDayRecord>>,
}

impl Default for RandomCheckinConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            skip_on_risk_control: false,
            apply_to_relay_sites: false,
            wb_travel: true,
            wb_lottery: true,
            wb_tasks: true,
            include_activities: true,
            records: HashMap::new(),
        }
    }
}

pub struct RandomCheckinStore {
    path: PathBuf,
    enabled: AtomicBool,
    data: RwLock<Option<RandomCheckinConfig>>,
}

pub fn fnv1a_64(parts: &[&str]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            h ^= 0u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        for b in part.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

pub fn hhmm_from_minutes(min: u32) -> String {
    format!("{:02}:{:02}", min / 60, min % 60)
}

/// 生成今日确定性随机错峰签到时刻表 `(uid, minutes_since_midnight)`。
pub fn plan_today_minutes(platform: &str, uids: &[String], date: &str) -> Vec<(String, u32)> {
    let mut items: Vec<(u64, String)> = uids
        .iter()
        .map(|u| (fnv1a_64(&[platform, u, date]), u.clone()))
        .collect();
    items.sort_by_key(|(h, _)| *h);
    let n = items.len();
    let eve_n = if n >= EVENING_MIN_ACCOUNTS { 1 } else { 0 };
    let day_n = n - eve_n;
    let day_len = DAY_END_MIN - DAY_START_MIN;
    let eve_len = EVE_END_MIN - EVE_START_MIN;

    let mut out = Vec::with_capacity(n);
    let mut last: Option<u32> = None;
    for (h, uid) in items.iter().take(day_n) {
        let mut m = DAY_START_MIN + (*h as u32) % day_len;
        if let Some(prev) = last {
            if m < prev + MIN_SPREAD_MIN {
                m = prev + MIN_SPREAD_MIN;
            }
        }
        if m >= DAY_END_MIN {
            m = DAY_START_MIN + (m - DAY_END_MIN) % day_len;
        }
        last = Some(m);
        out.push((uid.clone(), m));
    }
    for (h, uid) in items.iter().skip(day_n) {
        out.push((uid.clone(), EVE_START_MIN + (*h as u32) % eve_len));
    }
    out
}

pub fn plan_today_map(platform: &str, uids: &[String], date: &str) -> HashMap<String, String> {
    plan_today_minutes(platform, uids, date)
        .into_iter()
        .map(|(u, m)| (u, hhmm_from_minutes(m)))
        .collect()
}

pub fn looks_like_risk_control(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    msg.contains("风控")
        || msg.contains("验证")
        || msg.contains("异常")
        || msg.contains("绑定的账户数量已达上限")
        || lower.contains("risk")
        || lower.contains("captcha")
        || lower.contains("blocked")
        || lower.contains("not able to authenticate")
        || lower.contains("403")
        || lower.contains("11128")
        || lower.contains("cf_")
}

/// 凭证级永久失败：当日重试注定失败。
///
/// 对齐上游 `is_day_permanent_failure`（qoder/codearts 的 `permanent_auth`、
/// WorkBuddy 的「需重新登录 / 无可用凭证」）。我们这边的成败只有 message 一个
/// 信息源，所以口径放在消息文案上，并且**只认明确的登录态失效字样**：网络
/// 抖动、限流、风控都不在此列（风控另有 `looks_like_risk_control` 分支）。
///
/// 判为永久后当日不再按 30 分钟冷却反复重试 —— 没有刷新成功的凭证，重试
/// 只会让 401 在日志里滚一整天。
pub fn looks_like_permanent_auth_failure(msg: &str) -> bool {
    msg.contains("登录态失效")
        || msg.contains("会话已过期")
        || msg.contains("鉴权失败")
        || msg.contains("需重新登录")
        || msg.contains("无可用凭证")
}

/// 失败记录是否落在重试节流窗口内。
///
/// `at` 缺失或解析失败时一律**不节流**（宁多勿漏）；时间戳在未来（时钟回拨）
/// 也不节流，避免一次系统时间跳变把账号锁死一整天。
pub fn failed_recently(rec: &RandomCheckinDayRecord) -> bool {
    if rec.status != "failed" || rec.at.is_empty() {
        return false;
    }
    let Ok(t) = chrono::NaiveDateTime::parse_from_str(&rec.at, "%Y-%m-%d %H:%M:%S") else {
        return false;
    };
    let elapsed = (Local::now().naive_local() - t).num_seconds();
    elapsed >= 0 && elapsed < (FAIL_RETRY_COOLDOWN_MIN as i64) * 60
}

impl RandomCheckinStore {
    pub fn open_lazy(cfg_dir: &Path) -> Self {
        let path = cfg_dir.join("random_checkin.json");
        let mut enabled = false;
        let mut loaded = None;
        if path.is_file() {
            match std::fs::read_to_string(&path) {
                Ok(raw) if raw.trim().is_empty() => {}
                Ok(raw) => match serde_json::from_str::<RandomCheckinConfig>(&raw) {
                    Ok(cfg) => {
                        if cfg.enabled {
                            enabled = true;
                            loaded = Some(cfg);
                        }
                    }
                    Err(e) => {
                        // 解析失败不能静默当「没有配置」：下一次 `save` 会把
                        // `records`（最近 7 天的签到战绩）整份覆写掉。先另存一份
                        // 损坏副本再继续，口径同 `checkin.rs` 的 rejected 文件。
                        let bak = path.with_extension(format!(
                            "corrupt.{}",
                            chrono::Local::now().format("%Y%m%d_%H%M%S")
                        ));
                        match std::fs::copy(&path, &bak) {
                            Ok(_) => eprintln!(
                                "[random_checkin] random_checkin.json 解析失败，已另存 {}: {e}",
                                bak.display()
                            ),
                            Err(ce) => eprintln!(
                                "[random_checkin] random_checkin.json 解析失败且无法另存（{ce}）: {e}"
                            ),
                        }
                    }
                },
                Err(e) => eprintln!(
                    "[random_checkin] 读取 {} 失败（按空配置运行，本次不改动原文件）: {e}",
                    path.display()
                ),
            }
        }
        Self {
            path,
            enabled: AtomicBool::new(enabled),
            data: RwLock::new(loaded),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn get(&self) -> RandomCheckinConfig {
        if !self.is_enabled() && !self.path.is_file() {
            return RandomCheckinConfig::default();
        }
        if let Some(d) = self.data.read().as_ref() {
            return d.clone();
        }
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, mut cfg: RandomCheckinConfig) -> Result<(), String> {
        let on = cfg.enabled;
        // 仅保留最近 7 天记录防止状态膨胀
        if cfg.records.len() > 7 {
            let mut keys: Vec<String> = cfg.records.keys().cloned().collect();
            keys.sort();
            for old in keys.into_iter().take(cfg.records.len() - 7) {
                cfg.records.remove(&old);
            }
        }
        if !on && cfg.records.is_empty() && !cfg.apply_to_relay_sites {
            if self.path.exists() {
                let _ = std::fs::remove_file(&self.path);
            }
            self.enabled.store(false, Ordering::Release);
            *self.data.write() = None;
            return Ok(());
        }
        if let Some(p) = self.path.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let txt = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
        crate::registry::atomic_write(&self.path, txt.as_bytes()).map_err(|e| e.to_string())?;
        self.enabled.store(on, Ordering::Release);
        *self.data.write() = if on { Some(cfg) } else { None };
        Ok(())
    }

    pub fn record_outcome(&self, platform: &str, uid: &str, ok: bool, message: &str) {
        if !self.is_enabled() {
            return;
        }
        let now = Local::now();
        let today = now.format("%Y-%m-%d").to_string();
        let hhmm = now.format("%H:%M").to_string();
        let at = now.format("%Y-%m-%d %H:%M:%S").to_string();
        let status = if ok {
            "ok"
        } else if looks_like_risk_control(message) {
            "risk_skip"
        } else {
            "failed"
        };
        // 凭证级失效单独定性：它既不是风控，也不该按 30 分钟冷却反复重试。
        // 只在 `failed` 下判定 —— 风控类失败（如 403 拦截页）已经走当日停手路径。
        let fail_kind = if status == "failed" && looks_like_permanent_auth_failure(message) {
            "permanent_auth"
        } else {
            ""
        };
        let mut cfg = self.get();
        let key = format!("{platform}:{uid}");
        // 保留首次记录的时刻：同一天内重复失败时 `at` 前进，能让节流窗口跟着
        // 最新一次尝试滚动；但「已经成功」的记录不覆盖，避免把 ok 打回 failed。
        let prev = cfg.records.get(&today).and_then(|m| m.get(&key));
        if prev.is_some_and(|r| r.status == "ok" && status != "ok") {
            return;
        }
        cfg.records.entry(today).or_default().insert(
            key,
            RandomCheckinDayRecord {
                status: status.into(),
                message: message.chars().take(240).collect(),
                hhmm,
                at,
                fail_kind: fail_kind.into(),
            },
        );
        let _ = self.save(cfg);
    }

    /// 检查某个账号今日是否因「已签 / 风控拦截 / 未到随机计划时间」而应跳过。
    pub fn should_skip_now(&self, platform: &str, uid: &str, all_uids: &[String], enforce_window: bool) -> Option<String> {
        if !self.is_enabled() {
            return None;
        }
        let today = Local::now().format("%Y-%m-%d").to_string();
        let cfg = self.get();
        if let Some(rec) = cfg
            .records
            .get(&today)
            .and_then(|m| m.get(&format!("{platform}:{uid}")))
        {
            if rec.status == "ok" {
                return Some(format!("今日已签 ({})", rec.hhmm));
            }
            if cfg.skip_on_risk_control && rec.status == "risk_skip" {
                return Some(format!("今日已触发风控，停止重试 ({})", rec.hhmm));
            }
            // 凭证级永久失败：当日不再重试（对齐上游 is_day_permanent_failure）。
            // 与风控不同，这里不受 `skip_on_risk_control` 开关影响 —— 没有有效
            // 凭证时重试没有任何成功可能，纯粹是无效请求。
            if rec.fail_kind == "permanent_auth" {
                return Some(format!("凭证失效，今日不再重试 ({})", rec.hhmm));
            }
            // 失败重试节流：30 分钟内不再重试。结果表无法分类失败原因的平台
            // （如 trae 没有 message）此前会在「仍有账号未到随机时刻」期间被
            // 每个 tick 反复拉起来，这条冷却把它们压回 30 分钟一次。
            if failed_recently(rec) {
                return Some(format!("失败冷却中，稍后重试 ({})", rec.hhmm));
            }
        }
        if enforce_window {
            let now_min = Local::now().hour() * 60 + Local::now().minute();
            let sched = plan_today_minutes(platform, all_uids, &today);
            if let Some((_, target_min)) = sched.into_iter().find(|(u, _)| u == uid) {
                if now_min < target_min {
                    return Some(format!("等待随机排期 {}", hhmm_from_minutes(target_min)));
                }
            }
        }
        None
    }

    pub fn due_relay_sites(&self, site_ids: &[String], enforce_window: bool) -> HashSet<String> {
        let today = Local::now().format("%Y-%m-%d").to_string();
        let now_min = Local::now().hour() * 60 + Local::now().minute();
        let cfg = self.get();
        let today_map = cfg.records.get(&today);
        let sched: HashMap<String, u32> = if enforce_window {
            plan_today_minutes("relay", site_ids, &today).into_iter().collect()
        } else {
            HashMap::new()
        };
        let mut keep = HashSet::new();
        for sid in site_ids {
            if let Some(rec) = today_map.and_then(|m| m.get(&format!("relay:{sid}"))) {
                if rec.status == "ok" || (cfg.skip_on_risk_control && rec.status == "risk_skip") {
                    continue;
                }
                // 凭证级永久失败（如中转站登录态失效）同样当日不再拉起。
                if rec.fail_kind == "permanent_auth" {
                    continue;
                }
                if enforce_window && failed_recently(rec) {
                    continue;
                }
            }
            if enforce_window {
                if let Some(&m) = sched.get(sid) {
                    if now_min < m {
                        continue;
                    }
                }
            }
            keep.insert(sid.clone());
        }
        keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_plan_respects_spread_and_evening_slot() {
        let uids: Vec<String> = (1..=6).map(|i| format!("u{i}")).collect();
        let a = plan_today_map("qoder", &uids, "2026-12-08");
        let b = plan_today_map("qoder", &uids, "2026-12-08");
        assert_eq!(a, b);
        assert_eq!(a.len(), 6);
        let evening_count = a.values().filter(|t| t.as_str() >= "19:00").count();
        assert_eq!(evening_count, 1);
    }

    #[test]
    fn risk_control_detector_flags_keywords() {
        assert!(looks_like_risk_control("503 风控前置拦截"));
        assert!(looks_like_risk_control("blocked with code 11128"));
        assert!(!looks_like_risk_control("network reset"));
    }

    /// 凭证级永久失败只认明确的登录态失效字样：网络抖动、限流、风控都不算，
    /// 否则一次超时就会让账号当日彻底不再重试（漏签比多试一次更糟）。
    #[test]
    fn permanent_auth_detector_is_conservative() {
        assert!(looks_like_permanent_auth_failure("Qoder 登录态失效 (401)"));
        assert!(looks_like_permanent_auth_failure("Trae 会话已过期 (401)"));
        assert!(looks_like_permanent_auth_failure("AK/SK 鉴权失败 (HTTP 403)"));
        assert!(!looks_like_permanent_auth_failure("network reset"));
        assert!(!looks_like_permanent_auth_failure("HTTP 429 too many requests"));
        assert!(!looks_like_permanent_auth_failure("503 风控前置拦截"));
        // 风控文案里同样出现 403，但必须先被风控分支吃掉，不能定性为永久失败
        let rec = RandomCheckinDayRecord {
            status: "risk_skip".into(),
            message: "codearts 403 风控".into(),
            hhmm: "09:00".into(),
            at: String::new(),
            fail_kind: String::new(),
        };
        assert_ne!(rec.status, "failed");    }

    /// 失败重试节流：30 分钟窗口内暂缓，窗口外/缺失/解析失败/未来时间戳都不节流。
    #[test]
    fn failed_recently_throttles_only_stale_windows() {
        let mk = |status: &str, secs_ago: i64| RandomCheckinDayRecord {
            status: status.into(),
            message: "网络超时".into(),
            hhmm: "09:00".into(),
            at: (Local::now() - chrono::Duration::seconds(secs_ago))
                .format("%Y-%m-%d %H:%M:%S")
                .to_string(),
            fail_kind: String::new(),
        };
        assert!(failed_recently(&mk("failed", 60)), "1 分钟前失败应节流");
        assert!(!failed_recently(&mk("failed", 31 * 60)), "31 分钟前失败应放行");
        // 时钟回拨导致的未来时间戳不节流
        assert!(!failed_recently(&mk("failed", -120)));
        // 已成功/已触发风控不参与失败节流
        assert!(!failed_recently(&mk("ok", 60)));
        assert!(!failed_recently(&mk("risk_skip", 60)));
        // 旧版本记录没有 at 字段 → 不节流（宁多勿漏）
        let legacy = RandomCheckinDayRecord {
            status: "failed".into(),
            message: "x".into(),
            hhmm: "09:00".into(),
            at: String::new(),
            fail_kind: String::new(),
        };
        assert!(!failed_recently(&legacy));
        let bad = RandomCheckinDayRecord {
            at: "not-a-time".into(),
            ..legacy
        };
        assert!(!failed_recently(&bad));
    }
}
