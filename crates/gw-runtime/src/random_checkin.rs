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

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RandomCheckinDayRecord {
    pub status: String, // "ok" | "risk_skip" | "failed"
    pub message: String,
    pub hhmm: String,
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

impl RandomCheckinStore {
    pub fn open_lazy(cfg_dir: &Path) -> Self {
        let path = cfg_dir.join("random_checkin.json");
        let mut enabled = false;
        let mut loaded = None;
        if path.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if let Ok(cfg) = serde_json::from_str::<RandomCheckinConfig>(&raw) {
                    if cfg.enabled {
                        enabled = true;
                        loaded = Some(cfg);
                    }
                }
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
        std::fs::write(&self.path, txt).map_err(|e| e.to_string())?;
        self.enabled.store(on, Ordering::Release);
        *self.data.write() = if on { Some(cfg) } else { None };
        Ok(())
    }

    pub fn record_outcome(&self, platform: &str, uid: &str, ok: bool, message: &str) {
        if !self.is_enabled() {
            return;
        }
        let today = Local::now().format("%Y-%m-%d").to_string();
        let hhmm = Local::now().format("%H:%M").to_string();
        let status = if ok {
            "ok"
        } else if looks_like_risk_control(message) {
            "risk_skip"
        } else {
            "failed"
        };
        let mut cfg = self.get();
        cfg.records
            .entry(today)
            .or_default()
            .insert(
                format!("{platform}:{uid}"),
                RandomCheckinDayRecord {
                    status: status.into(),
                    message: message.chars().take(240).collect(),
                    hhmm,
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
}
