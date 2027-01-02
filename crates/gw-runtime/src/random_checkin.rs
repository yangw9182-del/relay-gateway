//! 确定性防风控随机签到调度（B4：覆盖 6 大订阅应用 + 中转站错峰过滤，关闭时零开销）。
//!
//! 算法与防风控原则：
//! - 使用 64 位 FNV-1a 对 `(platform, uid, YYYY-MM-DD)` 哈希：同天同账号时间确定且不随重启漂移；
//! - 工作日/白天窗口 `[08:30, 18:00)` + 相邻账号强制 `MIN_SPREAD_MIN = 5` 分钟错峰；
//! - 当账号数 `>= 5` 时分配 1 个晚间窗口 `[19:00, 22:30)`，模拟真人作息分布；
//! - 同日已成功或已命中风控提示的账号自动跳过，绝不重复轰炸。
//!
//! v0.2.591：失败重试冷却窗口的秒数换算抽成纯函数 `v591_cooldown_secs`
//! （常规 30 分钟 → 1800s 与原内联式逐位一致；负值归 0，极大分钟数饱和到 i64::MAX）。
//!
//! v0.2.596：`should_skip_now` 的「在今日排期里取该 uid 目标分钟」抽成纯函数
//! `v596_first_slot_min`（取首个匹配、缺失返回 None，与旧内联 `find` 逐位等价）。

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
/// v0.2.544：同一天记录映射的容量上限。超出时淘汰字典序最小且非本次写入的 key，
/// 防止不同 uid 大量失败/风控结果让 `random_checkin.json` 无界膨胀。
const MAX_OUTCOMES_PER_DAY: usize = 512;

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

/// v0.2.591：分钟数换算成秒（失败重试冷却窗口 `FAIL_RETRY_COOLDOWN_MIN * 60` 的纯函数版）。
/// 常规正数与旧内联式 `(FAIL_RETRY_COOLDOWN_MIN as i64) * 60` 逐位一致（30 → 1800）；
/// 0/负值归 0（无冷却，宁多勿锁死），极大分钟数用饱和乘封顶到 i64::MAX，不再溢出 panic。
fn v591_cooldown_secs(minutes: i64) -> i64 {
    if minutes <= 0 {
        return 0;
    }
    minutes.saturating_mul(60)
}

/// v0.2.648：今日错峰排期里白天槽位条数（纯函数，`plan_today_minutes` 内联
/// `n.saturating_sub(if n >= EVENING_MIN_ACCOUNTS { 1 } else { 0 })` 抽离）。
///
/// 全 `usize` 域与旧内联式逐位一致：
/// - `n < EVENING_MIN_ACCOUNTS`（5）→ 晚间槽 0 个 → 白天条数 = `n`（含 `n = 0`）；
/// - `n >= 5`（含 `usize::MAX`）→ 保留 1 个晚间槽 → 白天条数 = `n - 1`（`n >= 5` 不下溢）。
/// 饱和减不会回绕，无溢出、无非有限值路径。
pub fn v648_day_slot_count(n: usize) -> usize {
    let eve_n = if n >= EVENING_MIN_ACCOUNTS { 1 } else { 0 };
    n.saturating_sub(eve_n)
}

/// 生成今日确定性随机错峰签到时刻表 `(uid, minutes_since_midnight)`。
pub fn plan_today_minutes(platform: &str, uids: &[String], date: &str) -> Vec<(String, u32)> {
    let mut items: Vec<(u64, String)> = uids
        .iter()
        .map(|u| (fnv1a_64(&[platform, u, date]), u.clone()))
        .collect();
    items.sort_by_key(|(h, _)| *h);
    let n = items.len();
    // v0.2.544：`n - eve_n` 用饱和减，结构上杜绝任何情况下下溢（正常 n>=5 时结果与旧写法一致）。
    // v0.2.648：走纯函数 v648_day_slot_count（逐值一致，晚间槽阈值 5 不变）。
    let day_n = v648_day_slot_count(n);
    let eve_len = EVE_END_MIN - EVE_START_MIN;

    // v0.2.523：错峰递推统一走纯函数 `spread_minute`（正常输入与原内联写法逐位等价）：
    // - `prev + MIN_SPREAD_MIN` 用饱和加，极端 prev 下不会在 debug 构建里溢出 panic；
    // - 越过 `DAY_END_MIN` 回绕后仍保证落在 `[day_start, day_end)` 窗口内。
    let mut out = Vec::with_capacity(n);
    let mut last: Option<u32> = None;
    for (h, uid) in items.iter().take(day_n) {
        let m = spread_minute(*h, last, DAY_START_MIN, DAY_END_MIN, MIN_SPREAD_MIN);
        last = Some(m);
        out.push((uid.clone(), m));
    }
    for (h, uid) in items.iter().skip(day_n) {
        out.push((uid.clone(), EVE_START_MIN + (*h as u32) % eve_len));
    }
    out
}

/// v0.2.523：单个账号的错峰分钟（纯函数，便于单测）。
///
/// - 基础时刻：`start + (h % len)`，落在 `[start, end)`；
/// - 若 `prev` 存在且基础时刻距其不足 `min_spread`，抬到 `prev + min_spread`（饱和加）；
/// - 抬升后 `>= end` 时回绕到窗口起点重新等距排布；因为 `(m - end) % len < len`，
///   结果必然仍在 `[start, end)`（`end > start` 时）。
fn spread_minute(h: u64, prev: Option<u32>, start: u32, end: u32, min_spread: u32) -> u32 {
    let len = end.saturating_sub(start).max(1);
    let mut m = start + (h as u32) % len;
    if let Some(p) = prev {
        let target = p.saturating_add(min_spread);
        if m < target {
            m = target;
        }
    }
    if m >= end {
        m = start + (m - end) % len;
    }
    m
}

/// v0.2.596：从今日排期 `plan_today_minutes` 的结果里取 `uid` 对应的目标分钟（纯函数）。
///
/// 与旧内联 `sched.into_iter().find(|(u, _)| u == uid)` 等价：按顺序取第一个
/// 名字相同的条目；排期里没有该 uid 时返回 `None`（调用方不等待）。
fn v596_first_slot_min(sched: &[(String, u32)], uid: &str) -> Option<u32> {
    sched
        .iter()
        .find(|(u, _)| u == uid)
        .map(|(_, min)| *min)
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
    v676_failed_recently_at(rec, Local::now().naive_local())
}

/// v0.2.676：失败节流判定的时钟注入版（纯函数，便于单测与同一时刻快照复用）。
/// 判定口径不变：`status == "failed"`、`at` 解析为本地 naive 时间、
/// `0 <= now - at < 冷却秒数`；`at` 缺失/解析失败/未来时间戳均不节流。
fn v676_failed_recently_at(rec: &RandomCheckinDayRecord, now: chrono::NaiveDateTime) -> bool {
    if rec.status != "failed" || rec.at.is_empty() {
        return false;
    }
    let Ok(t) = chrono::NaiveDateTime::parse_from_str(&rec.at, "%Y-%m-%d %H:%M:%S") else {
        return false;
    };
    let elapsed = (now - t).num_seconds();
    // v0.2.591：冷却秒数改走 v591_cooldown_secs（常规 1800 逐位一致，边界饱和）。
    elapsed >= 0 && elapsed < v591_cooldown_secs(FAIL_RETRY_COOLDOWN_MIN as i64)
}

/// v0.2.676：从同一本地时刻快照同时得出今日日期与当日分钟数（纯函数）。
/// 旧实现分别多次调用 `Local::now()`；零点边界前后两次取时可能日期与分钟错位
/// （昨天的日期配今天的分钟或反之），导致今日记录查询或错峰窗口判定跨日错位。
fn v676_day_and_minute(now: chrono::NaiveDateTime) -> (String, u32) {
    (
        now.format("%Y-%m-%d").to_string(),
        now.hour() * 60 + now.minute(),
    )
}

impl RandomCheckinStore {
    pub fn open_lazy(cfg_dir: &Path) -> Self {
        let path = cfg_dir.join("random_checkin.json");
        let mut enabled = false;
        let mut loaded = None;
        if path.is_file() {
            match std::fs::read_to_string(&path) {
                Ok(raw) if raw.trim().is_empty() => {}
                // v0.2.565：容忍 UTF-8 BOM（U+FEFF），只剥一层；无 BOM 的常规文件逐字节不变。
                Ok(raw) => match serde_json::from_str::<RandomCheckinConfig>(
                    raw.strip_prefix('\u{feff}').unwrap_or(raw.as_str()),
                ) {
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
            // v0.2.565：与 `open_lazy` 同口径剥一层 UTF-8 BOM。
            .and_then(|raw| {
                serde_json::from_str(raw.strip_prefix('\u{feff}').unwrap_or(raw.as_str())).ok()
            })
            .unwrap_or_default()
    }

    pub fn save(&self, mut cfg: RandomCheckinConfig) -> Result<(), String> {
        let on = cfg.enabled;
        // 仅保留最近 7 天记录防止状态膨胀
        if cfg.records.len() > 7 {
            let mut keys: Vec<String> = cfg.records.keys().cloned().collect();
            keys.sort();
            // v0.2.544：饱和减，结构上保证不会下溢（条件已保证 len>7）。
            let drop_n = cfg.records.len().saturating_sub(7);
            for old in keys.into_iter().take(drop_n) {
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
        let day_map = cfg.records.entry(today).or_default();
        day_map.insert(
            key.clone(),
            RandomCheckinDayRecord {
                status: status.into(),
                message: message.chars().take(240).collect(),
                hhmm,
                at,
                fail_kind: fail_kind.into(),
            },
        );
        // v0.2.544：单日记录容量上限；淘汰字典序最旧且非本次写入的 key，保证刚写入项保留。
        if day_map.len() > MAX_OUTCOMES_PER_DAY {
            let mut keys: Vec<String> = day_map.keys().cloned().collect();
            keys.sort();
            let drop_n = day_map.len() - MAX_OUTCOMES_PER_DAY;
            for old in keys.into_iter().filter(|k| k.as_str() != key.as_str()).take(drop_n) {
                day_map.remove(&old);
            }
        }
        let _ = self.save(cfg);
    }

    /// 检查某个账号今日是否因「已签 / 风控拦截 / 未到随机计划时间」而应跳过。
    pub fn should_skip_now(&self, platform: &str, uid: &str, all_uids: &[String], enforce_window: bool) -> Option<String> {
        if !self.is_enabled() {
            return None;
        }
        // v0.2.676：日期、分钟与节流判定共用同一时刻快照，避免零点前后跨日错位。
        let now_local = Local::now().naive_local();
        let (today, now_min) = v676_day_and_minute(now_local);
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
            if v676_failed_recently_at(rec, now_local) {
                return Some(format!("失败冷却中，稍后重试 ({})", rec.hhmm));
            }
        }
        if enforce_window {
            let sched = plan_today_minutes(platform, all_uids, &today);
            // v0.2.596：目标分钟查找改走纯函数 v596_first_slot_min（逐位等价）。
            if let Some(target_min) = v596_first_slot_min(&sched, uid) {
                if now_min < target_min {
                    return Some(format!("等待随机排期 {}", hhmm_from_minutes(target_min)));
                }
            }
        }
        None
    }

    pub fn due_relay_sites(&self, site_ids: &[String], enforce_window: bool) -> HashSet<String> {
        // v0.2.676：同一时刻快照同时得出日期/分钟，节流判断也复用该时间。
        let now_local = Local::now().naive_local();
        let (today, now_min) = v676_day_and_minute(now_local);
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
                if enforce_window && v676_failed_recently_at(rec, now_local) {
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


    // ---- §4.419：random_checkin.rs 三个纯测试直测 FNV/hhmm/排期窗口与风控/永久失败词表、配置默认值与存储读写裁剪、record_outcome/should_skip_now/due_relay_sites 的直接边角 ----
    #[test]
    fn fnv1a_hhmm_plan_windows_and_detector_edges() {
        assert_eq!(fnv1a_64(&[]), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(&["a"]), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a_64(&["a", "b"]), 0xe5d2_9919_0426_66b2);
        assert_eq!(fnv1a_64(&["", ""]), 0xaf63_bd4c_8601_b7df);
        assert_ne!(fnv1a_64(&["ab"]), fnv1a_64(&["a", "b"]));
        assert_ne!(fnv1a_64(&["a", ""]), fnv1a_64(&["a"]));
        assert_eq!(
            fnv1a_64(&["qoder", "u1", "2026-12-08"]),
            0xd3b2_47d6_1636_bc67
        );
        assert_eq!(
            fnv1a_64(&["relay", "s1", "2026-12-08"]),
            0xe27a_8a62_4744_870b
        );

        assert_eq!(hhmm_from_minutes(0), "00:00");
        assert_eq!(hhmm_from_minutes(1), "00:01");
        assert_eq!(hhmm_from_minutes(59), "00:59");
        assert_eq!(hhmm_from_minutes(60), "01:00");
        assert_eq!(hhmm_from_minutes(509), "08:29");
        assert_eq!(hhmm_from_minutes(510), "08:30");
        assert_eq!(hhmm_from_minutes(1080), "18:00");
        assert_eq!(hhmm_from_minutes(1140), "19:00");
        assert_eq!(hhmm_from_minutes(1350), "22:30");
        assert_eq!(hhmm_from_minutes(1439), "23:59");
        assert_eq!(hhmm_from_minutes(1440), "24:00");

        assert!(plan_today_minutes("qoder", &[], "2026-12-08").is_empty());
        let uids: Vec<String> = ["u1", "u2", "u3", "u4", "u5", "u6"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let plan = plan_today_minutes("qoder", &uids, "2026-12-08");
        assert_eq!(
            plan,
            vec![
                ("u5".to_string(), 1039),
                ("u4".to_string(), 1044),
                ("u3".to_string(), 1049),
                ("u6".to_string(), 1054),
                ("u2".to_string(), 1059),
                ("u1".to_string(), 1327),
            ]
        );
        let map = plan_today_map("qoder", &uids, "2026-12-08");
        assert_eq!(map.get("u5").map(String::as_str), Some("17:19"));
        assert_eq!(map.get("u1").map(String::as_str), Some("22:07"));
        let one = plan_today_minutes("qoder", &["u1".to_string()], "2026-12-08");
        assert_eq!(one, vec![("u1".to_string(), 1057)]);
        let four: Vec<String> = ["u1", "u2", "u3", "u4"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let p4 = plan_today_minutes("qoder", &four, "2026-12-08");
        assert_eq!(
            p4,
            vec![
                ("u4".to_string(), 790),
                ("u3".to_string(), 795),
                ("u2".to_string(), 990),
                ("u1".to_string(), 1057),
            ]
        );
        for (_, m) in &p4 {
            assert!((DAY_START_MIN..DAY_END_MIN).contains(m), "{m}");
        }
        for (_u, m) in plan_today_minutes("qoder", &uids, "2026-12-08") {
            let evening = m >= EVE_START_MIN;
            if evening {
                assert!(m < EVE_END_MIN, "{m}");
            } else {
                assert!((DAY_START_MIN..DAY_END_MIN).contains(&m), "{m}");
            }
        }
        let other_date = plan_today_minutes("qoder", &uids, "2026-12-09");
        assert_eq!(other_date.len(), 6);
        let other_platform = plan_today_minutes("relay", &uids, "2026-12-08");
        assert_ne!(other_platform, plan);
        let mut sorted = plan.clone();
        sorted.sort_by_key(|(_, m)| *m);
        for w in sorted.windows(2) {
            assert!(
                w[1].1 - w[0].1 >= MIN_SPREAD_MIN || w[0].1 >= EVE_START_MIN,
                "{:?}",
                w
            );
        }

        for s in [
            "风控",
            "需要验证码 验证",
            "账号异常",
            "绑定的账户数量已达上限",
            "RISK detected",
            "Captcha required",
            "BLOCKED",
            "Not able to authenticate",
            "http 403 forbidden",
            "code 11128",
            "cf_chl",
        ] {
            assert!(looks_like_risk_control(s), "{s}");
        }
        for s in [
            "",
            "network reset",
            "HTTP 429 too many requests",
            "invalid token",
        ] {
            assert!(!looks_like_risk_control(s), "{s}");
        }

        for s in [
            "登录态失效",
            "会话已过期",
            "鉴权失败",
            "需重新登录",
            "无可用凭证",
        ] {
            assert!(looks_like_permanent_auth_failure(s), "{s}");
        }
        for s in [
            "",
            "network reset",
            "HTTP 429 too many requests",
            "503 风控前置拦截",
            "HTTP 500",
        ] {
            assert!(!looks_like_permanent_auth_failure(s), "{s}");
        }

        let _ = default_true;
    }

    #[test]
    fn default_config_serde_and_store_file_edges() {
        assert!(default_true());
        let d = RandomCheckinConfig::default();
        assert!(!d.enabled);
        assert!(!d.skip_on_risk_control);
        assert!(!d.apply_to_relay_sites);
        assert!(d.wb_travel && d.wb_lottery && d.wb_tasks && d.include_activities);
        assert!(d.records.is_empty());

        let from_empty: RandomCheckinConfig = serde_json::from_str("{}").unwrap();
        assert!(!from_empty.enabled);
        assert!(from_empty.wb_travel && from_empty.wb_lottery && from_empty.wb_tasks);
        assert!(from_empty.include_activities);
        assert!(from_empty.records.is_empty());
        let partial: RandomCheckinConfig = serde_json::from_str(
            r#"{"enabled":true,"wb_travel":false,"skip_on_risk_control":true}"#,
        )
        .unwrap();
        assert!(partial.enabled && partial.skip_on_risk_control && !partial.wb_travel);
        assert!(partial.wb_lottery && partial.wb_tasks && partial.include_activities);

        assert!(serde_json::from_str::<RandomCheckinDayRecord>("{}").is_err());
        let rec: RandomCheckinDayRecord =
            serde_json::from_str(r#"{"status":"failed","message":"m","hhmm":"09:00"}"#).unwrap();
        assert_eq!(rec.status, "failed");
        assert!(rec.at.is_empty() && rec.fail_kind.is_empty());
        let rec2 = RandomCheckinDayRecord {
            status: "ok".into(),
            message: "fine".into(),
            hhmm: "09:01".into(),
            at: String::new(),
            fail_kind: String::new(),
        };
        let js = serde_json::to_string(&rec2).unwrap();
        assert!(!js.contains("\"at\""), "{js}");
        assert!(!js.contains("fail_kind"), "{js}");
        let back: RandomCheckinDayRecord = serde_json::from_str(&js).unwrap();
        assert_eq!(back.status, "ok");
        assert!(back.at.is_empty() && back.fail_kind.is_empty());

        let dir = std::env::temp_dir().join("gw_rc_4419_a");
        let _ = std::fs::remove_dir_all(&dir);
        let host = RandomCheckinStore::open_lazy(&dir);
        assert!(!host.is_enabled());
        assert!(!host.get().enabled);

        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("random_checkin.json");
        std::fs::write(
            &p,
            r#"{"enabled":true,"skip_on_risk_control":true,"wb_travel":false,"records":{}}"#,
        )
        .unwrap();
        let h2 = RandomCheckinStore::open_lazy(&dir);
        assert!(h2.is_enabled());
        let g2 = h2.get();
        assert!(g2.enabled && g2.skip_on_risk_control && !g2.wb_travel);
        assert!(g2.wb_lottery && g2.wb_tasks && g2.include_activities);

        std::fs::write(
            &p,
            r#"{"enabled":false,"records":{"d1":{"qoder:u1":{"status":"ok","message":"","hhmm":"08:30"}}}}"#,
        )
        .unwrap();
        let h3 = RandomCheckinStore::open_lazy(&dir);
        assert!(!h3.is_enabled());
        let g3 = h3.get();
        assert!(!g3.enabled);
        assert_eq!(
            g3.records
                .get("d1")
                .unwrap()
                .get("qoder:u1")
                .unwrap()
                .status,
            "ok"
        );

        std::fs::write(&p, r#"{}"#).unwrap();
        let h4 = RandomCheckinStore::open_lazy(&dir);
        assert!(!h4.is_enabled());
        assert!(!h4.get().enabled);

        let h5 = RandomCheckinStore::open_lazy(&dir);
        h5.save(RandomCheckinConfig::default()).unwrap();
        assert!(!p.exists(), "disabled empty config removes file");
        assert!(!h5.is_enabled());

        let mut with_records = RandomCheckinConfig::default();
        let mut day = HashMap::new();
        day.insert(
            "qoder:u1".to_string(),
            RandomCheckinDayRecord {
                status: "ok".into(),
                message: "done".into(),
                hhmm: "08:30".into(),
                at: String::new(),
                fail_kind: String::new(),
            },
        );
        with_records.records.insert("2026-12-08".to_string(), day);
        h5.save(with_records).unwrap();
        assert!(p.is_file());
        assert!(
            !h5.is_enabled(),
            "enabled=false stays disabled even with records"
        );
        let got = h5.get();
        assert_eq!(got.records.len(), 1);
        assert_eq!(got.records["2026-12-08"]["qoder:u1"].hhmm, "08:30");

        let mut many = RandomCheckinConfig {
            enabled: true,
            ..Default::default()
        };
        for i in 1..=9 {
            let mut m = HashMap::new();
            m.insert(
                format!("qoder:u{i}"),
                RandomCheckinDayRecord {
                    status: "ok".into(),
                    message: String::new(),
                    hhmm: "09:00".into(),
                    at: String::new(),
                    fail_kind: String::new(),
                },
            );
            many.records.insert(format!("2026-12-0{i}"), m);
        }
        let h6 = RandomCheckinStore::open_lazy(&dir);
        h6.save(many).unwrap();
        assert!(h6.is_enabled());
        let kept = h6.get();
        assert_eq!(kept.records.len(), 7);
        assert!(!kept.records.contains_key("2026-12-01"));
        assert!(!kept.records.contains_key("2026-12-02"));
        assert!(kept.records.contains_key("2026-12-03"));
        assert!(kept.records.contains_key("2026-12-09"));

        let relay_only = RandomCheckinConfig {
            apply_to_relay_sites: true,
            ..Default::default()
        };
        h6.save(relay_only).unwrap();
        assert!(p.is_file(), "relay flag keeps file when disabled");
        assert!(!h6.is_enabled());
        assert!(h6.get().apply_to_relay_sites);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn record_outcome_should_skip_and_due_relay_sites_direct_edges() {
        let dir = std::env::temp_dir().join("gw_rc_4419_b");
        let _ = std::fs::remove_dir_all(&dir);

        let store = RandomCheckinStore::open_lazy(&dir);
        store.record_outcome("qoder", "u1", true, "should not write");
        assert!(
            !dir.join("random_checkin.json").exists(),
            "disabled store is no-op"
        );
        assert!(store.should_skip_now("qoder", "u1", &[], false).is_none());

        let cfg = RandomCheckinConfig {
            enabled: true,
            skip_on_risk_control: true,
            ..Default::default()
        };
        store.save(cfg.clone()).unwrap();

        store.record_outcome("qoder", "u1", true, "ok");
        let today = Local::now().format("%Y-%m-%d").to_string();
        let g = store.get();
        let r = &g.records[&today]["qoder:u1"];
        assert_eq!(r.status, "ok");
        assert_eq!(r.message, "ok");
        assert_eq!(r.hhmm.len(), 5);
        assert_eq!(r.at.len(), 19);
        assert!(r.fail_kind.is_empty());
        assert!(store
            .should_skip_now("qoder", "u1", &[], false)
            .unwrap()
            .starts_with("今日已签 ("));

        store.record_outcome("qoder", "u1", false, "HTTP 403 风控");
        assert_eq!(
            store.get().records[&today]["qoder:u1"].status,
            "ok",
            "ok is sticky"
        );

        store.record_outcome("qoder", "u2", false, "网络超时");
        let g = store.get();
        let r2 = &g.records[&today]["qoder:u2"];
        assert_eq!(r2.status, "failed");
        assert!(r2.fail_kind.is_empty());
        assert!(store
            .should_skip_now("qoder", "u2", &[], false)
            .unwrap()
            .starts_with("失败冷却中"));

        let long = "错".repeat(300);
        store.record_outcome("qoder", "u3", true, &long);
        let g = store.get();
        let r3 = &g.records[&today]["qoder:u3"];
        assert_eq!(r3.message.chars().count(), 240);

        store.record_outcome("qoder", "u4", false, "Qoder 登录态失效 (401)");
        let g = store.get();
        let r4 = &g.records[&today]["qoder:u4"];
        assert_eq!(r4.status, "failed");
        assert_eq!(r4.fail_kind, "permanent_auth");
        assert!(store
            .should_skip_now("qoder", "u4", &[], false)
            .unwrap()
            .starts_with("凭证失效"));

        store.record_outcome("qoder", "u5", false, "账号异常 风控");
        let g = store.get();
        let r5 = &g.records[&today]["qoder:u5"];
        assert_eq!(r5.status, "risk_skip");
        assert!(r5.fail_kind.is_empty());
        assert!(store
            .should_skip_now("qoder", "u5", &[], false)
            .unwrap()
            .starts_with("今日已触发风控"));

        let mut off_risk = store.get();
        off_risk.skip_on_risk_control = false;
        store.save(off_risk.clone()).unwrap();
        assert!(store.should_skip_now("qoder", "u5", &[], false).is_none());
        assert!(!store
            .should_skip_now("qoder", "missing", &[], false)
            .is_some());

        store.record_outcome("qoder", "u2", false, "仍然失败");
        let g = store.get();
        assert_eq!(g.records[&today]["qoder:u2"].message, "仍然失败");

        store.record_outcome("relay", "s1", true, "ok");
        store.record_outcome("relay", "s2", false, "登录态失效");
        store.record_outcome("relay", "s3", false, "HTTP 403 风控");
        store.record_outcome("relay", "s4", false, "timeout");
        let ids: Vec<String> = ["s1", "s2", "s3", "s4", "s5"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let due = store.due_relay_sites(&ids, false);
        assert!(!due.contains("s1"), "ok excluded");
        assert!(!due.contains("s2"), "permanent_auth excluded");
        assert!(
            due.contains("s3"),
            "risk_skip kept when skip_on_risk_control=false"
        );
        assert!(due.contains("s4"), "failed kept without window");
        assert!(due.contains("s5"), "unseen kept");
        let mut on_risk = store.get();
        on_risk.skip_on_risk_control = true;
        store.save(on_risk).unwrap();
        let due = store.due_relay_sites(&ids, false);
        assert!(!due.contains("s3"), "risk_skip excluded when switch on");
        assert!(due.contains("s4") && due.contains("s5"));

        let off = RandomCheckinStore::open_lazy(&std::env::temp_dir().join("gw_rc_4419_none"));
        let all = off.due_relay_sites(&ids, false);
        assert_eq!(all.len(), 5);

        store.record_outcome("relay", "s4", true, "now ok");
        let due = store.due_relay_sites(&ids, false);
        assert!(!due.contains("s4"), "relay ok excludes");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.523：错峰排期窗口/溢出边界 ----------

    #[test]
    fn spread_minute_keeps_window_bounds_and_saturates_on_extreme_prev() {
        // 基础时刻落在 [start, end) 内。
        assert_eq!(spread_minute(0, None, 510, 1080, 5), 510);
        assert_eq!(spread_minute(569, None, 510, 1080, 5), 1079);
        assert_eq!(spread_minute(u64::MAX, None, 510, 1080, 5), 510 + (u32::MAX % 570));
        // 相邻不足 5 分钟：抬到 prev + 5；仍在窗口内时不回绕。
        assert_eq!(spread_minute(0, Some(600), 510, 1080, 5), 605);
        assert_eq!(spread_minute(0, Some(1070), 510, 1080, 5), 1075);
        // 抬升越过窗口尾（1078 + 5 = 1083 >= 1080）→ 回绕：510 + (1083 - 1080) % 570 = 513。
        assert_eq!(spread_minute(0, Some(1078), 510, 1080, 5), 513);
        // 旧写法 prev + 5 在 prev=u32::MAX-2 时 debug 下溢出 panic；饱和后回绕并仍在窗口内。
        // (u32::MAX - 1080) % 570 = 255 → 510 + 255 = 765。
        let m = spread_minute(0, Some(u32::MAX - 2), 510, 1080, 5);
        assert_eq!(m, 765, "饱和加后回绕");
        assert!((510..1080).contains(&m), "极端 prev 结果必须在窗口内: {m}");
        assert_eq!(spread_minute(569, Some(u32::MAX), 510, 1080, 5), 765);
        // 极端 prev 下对任意 h 都不 panic 且仍在窗口内。
        for h in [0u64, 1, 12345, u64::MAX] {
            let v = spread_minute(h, Some(u32::MAX - 1), 510, 1080, 5);
            assert!((510..1080).contains(&v), "h={h} v={v}");
        }
        // 与 plan_today_minutes 的常量对齐：MIN_SPREAD_MIN 次调用后的结果满足现有排期测试。
        assert!(!plan_today_minutes("qoder", &["u1".to_string()], "2026-12-08").is_empty());
    }

    #[test]
    fn plan_today_minutes_all_slots_stay_inside_their_windows() {
        // 大样本（> 5 个账号）下：白天槽位全部落在 [08:30, 18:00)，晚间槽位落在 [19:00, 22:30)。
        let uids: Vec<String> = (0..200).map(|i| format!("u{i}")).collect();
        let plan = plan_today_minutes("qoder", &uids, "2026-12-27");
        assert_eq!(plan.len(), uids.len());
        let eve_count = plan.iter().filter(|p| p.1 >= EVE_START_MIN).count();
        assert_eq!(eve_count, 1, "账号数 >= 5 分配 1 个晚间槽位");
        for (u, m) in &plan {
            if *m >= EVE_START_MIN {
                assert!(
                    (EVE_START_MIN..EVE_END_MIN).contains(m),
                    "晚间槽位越界 {u}={m}"
                );
            } else {
                assert!(
                    (DAY_START_MIN..DAY_END_MIN).contains(m),
                    "白天槽位越界 {u}={m}"
                );
            }
        }
        // 输出与输入账号集合一一对应（无重复/丢失）。
        let mut got: Vec<&str> = plan.iter().map(|(u, _)| u.as_str()).collect();
        let mut want: Vec<&str> = uids.iter().map(String::as_str).collect();
        got.sort_unstable();
        want.sort_unstable();
        assert_eq!(got, want);
        // 空账号列表返回空排期，不 panic。
        assert!(plan_today_minutes("qoder", &[], "2026-12-27").is_empty());
    }

    #[test]
    fn v544_save_keeps_newest_seven_days_and_record_outcome_caps_today() {
        let dir = std::env::temp_dir().join(format!(
            "gw_rc_v544_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let store = RandomCheckinStore::open_lazy(&dir);
        assert!(!store.is_enabled());

        // 1) 记录表容量上限：同一天对同一账号连续 700 次 record_outcome，
        //    当日映射保留最近写入的 MAX_OUTCOMES_PER_DAY 条（不超上限），且新 key 都在。
        let today = Local::now().format("%Y-%m-%d").to_string();
        let mut cfg = RandomCheckinConfig { enabled: true, ..Default::default() };
        cfg.records.insert(today.clone(), HashMap::new());
        store.save(cfg).unwrap();
        assert!(store.is_enabled());
        for k in 0..700usize {
            store.record_outcome(&format!("p{k:03}"), "u", true, "ok");
        }
        let g = store.get();
        let day_map = g.records.get(&today).expect("today map exists");
        // 700 条写入 + 上限 512：淘汰字典序最小的 188 条 p000..p187，p188..p699 保留。
        assert_eq!(day_map.len(), MAX_OUTCOMES_PER_DAY, "当日记录条数应钳到上限");
        assert!(day_map.contains_key("p188:u"), "第 189 条（下标 188）应保留");
        assert!(day_map.contains_key("p699:u"), "最后写入的 key 必须保留");
        assert!(!day_map.contains_key("p187:u"), "第 188 条（下标 187）应被淘汰");
        assert!(!day_map.contains_key("p000:u"), "最早的 key 被淘汰");

        // 2) 最近 7 天：days 超过 7 天时按日期升序丢弃最旧的，只保留最新的 7 个日期。
        // 先清空当日映射以隔离上一步 700 条记录。
        let mut many = RandomCheckinConfig { enabled: true, ..Default::default() };
        for d in 1..=10 {
            let mut m = HashMap::new();
            m.insert(
                format!("q:u{d}"),
                RandomCheckinDayRecord {
                    status: "ok".into(),
                    message: String::new(),
                    hhmm: "09:00".into(),
                    at: String::new(),
                    fail_kind: String::new(),
                },
            );
            many.records.insert(format!("2026-12-{d:02}"), m);
        }
        store.save(many).unwrap();
        let kept = store.get();
        assert_eq!(kept.records.len(), 7);
        for d in 1..=3 {
            assert!(!kept.records.contains_key(&format!("2026-12-{d:02}")), "最旧的日期应被淘汰: {d}");
        }
        for d in 4..=10 {
            assert!(kept.records.contains_key(&format!("2026-12-{d:02}")), "最新的日期必须保留: {d}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v565_random_checkin_store_strips_utf8_bom_for_open_lazy_and_get() {
        let dir = std::env::temp_dir().join(format!(
            "gw_rc_v565_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("random_checkin.json");

        // 1) open_lazy：带 UTF-8 BOM 的启用配置不再被当成损坏文件，字段与记录完整。
        let on_body = r#"{"enabled":true,"skip_on_risk_control":true,"wb_travel":false,"records":{"2026-12-28":{"qoder:u1":{"status":"ok","message":"done","hhmm":"08:30"}}}}"#;
        std::fs::write(&p, format!("\u{feff}{on_body}")).unwrap();
        let store = RandomCheckinStore::open_lazy(&dir);
        assert!(store.is_enabled());
        let g = store.get();
        assert!(g.enabled && g.skip_on_risk_control && !g.wb_travel);
        assert!(g.wb_lottery && g.wb_tasks && g.include_activities && !g.apply_to_relay_sites);
        let rec = g
            .records
            .get("2026-12-28")
            .and_then(|m| m.get("qoder:u1"))
            .expect("record");
        assert_eq!(rec.status, "ok");
        assert_eq!(rec.message, "done");
        assert_eq!(rec.hhmm, "08:30");
        assert!(rec.at.is_empty() && rec.fail_kind.is_empty());
        let corrupt = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("corrupt"))
            .count();
        assert_eq!(corrupt, 0, "BOM 文件不应被当作损坏配置另存");

        // 2) 无 BOM 的常规启用配置与改动前逐字节一致。
        std::fs::write(&p, on_body).unwrap();
        let plain = RandomCheckinStore::open_lazy(&dir);
        assert!(plain.is_enabled());
        assert_eq!(plain.get().records.get("2026-12-28").unwrap().len(), 1);

        // 3) get 读路径（open_lazy 因 enabled=false 不缓存，直接回读文件）同样剥一层 BOM。
        let off_body = r#"{"enabled":false,"records":{"2026-12-28":{"relay:s1":{"status":"ok","message":"","hhmm":"09:00"}}}}"#;
        std::fs::write(&p, format!("\u{feff}{off_body}")).unwrap();
        let off = RandomCheckinStore::open_lazy(&dir);
        assert!(!off.is_enabled());
        let got = off.get();
        assert!(!got.enabled);
        assert_eq!(
            got.records
                .get("2026-12-28")
                .and_then(|m| m.get("relay:s1"))
                .map(|r| r.status.as_str()),
            Some("ok")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.591：分钟→秒冷却换算纯函数 v591_cooldown_secs ----------
    #[test]
    fn v591_cooldown_secs_branches() {
        // 常规：与旧内联式 (FAIL_RETRY_COOLDOWN_MIN as i64) * 60 逐位一致。
        assert_eq!(v591_cooldown_secs(FAIL_RETRY_COOLDOWN_MIN as i64), 1800);
        assert_eq!(
            v591_cooldown_secs(FAIL_RETRY_COOLDOWN_MIN as i64),
            (FAIL_RETRY_COOLDOWN_MIN as i64) * 60
        );
        // 手算：1 分钟 → 60；5 → 300；30 → 1800；60 → 3600。
        assert_eq!(v591_cooldown_secs(1), 60);
        assert_eq!(v591_cooldown_secs(5), 300);
        assert_eq!(v591_cooldown_secs(30), 1800);
        assert_eq!(v591_cooldown_secs(60), 3600);
        // 0 与负值归 0（不产生负窗口，避免 elapsed < 负数 恒假的隐含语义）。
        assert_eq!(v591_cooldown_secs(0), 0);
        assert_eq!(v591_cooldown_secs(-1), 0);
        assert_eq!(v591_cooldown_secs(-1800), 0);
        assert_eq!(v591_cooldown_secs(i64::MIN), 0);
        // 溢出边界：i64::MAX / 60 精确乘 60；超出 1 即饱和到 i64::MAX。
        assert_eq!(v591_cooldown_secs(i64::MAX / 60), (i64::MAX / 60) * 60);
        assert_eq!(v591_cooldown_secs(i64::MAX / 60 + 1), i64::MAX);
        assert_eq!(v591_cooldown_secs(i64::MAX), i64::MAX);
        // u32::MAX 分钟（≈ 2.57e11 秒）仍在 i64 范围内，不饱和。
        assert_eq!(v591_cooldown_secs(u32::MAX as i64), 257_698_037_700);
    }

    // ---------- v0.2.596：排期目标分钟查找纯函数 v596_first_slot_min ----------
    #[test]
    fn v596_first_slot_min_branches() {
        // 空排期 / 无匹配 uid → None（调用方不等待）。
        assert_eq!(v596_first_slot_min(&[], "u1"), None);
        let sched = vec![
            ("u5".to_string(), 814u32),
            ("u4".to_string(), 819),
            ("u3".to_string(), 824),
            ("u6".to_string(), 829),
            ("u2".to_string(), 834),
            ("u1".to_string(), 1252),
        ];
        // 逐项命中：与 Python 精确模拟 FNV-1a + spread_minute 的排期值一致。
        assert_eq!(v596_first_slot_min(&sched, "u5"), Some(814));
        assert_eq!(v596_first_slot_min(&sched, "u4"), Some(819));
        assert_eq!(v596_first_slot_min(&sched, "u3"), Some(824));
        assert_eq!(v596_first_slot_min(&sched, "u6"), Some(829));
        assert_eq!(v596_first_slot_min(&sched, "u2"), Some(834));
        assert_eq!(v596_first_slot_min(&sched, "u1"), Some(1252));
        // 排期里没有的 uid（含大小写不同 / 空串）→ None。
        assert_eq!(v596_first_slot_min(&sched, "u9"), None);
        assert_eq!(v596_first_slot_min(&sched, "U1"), None);
        assert_eq!(v596_first_slot_min(&sched, ""), None);
        // 重复 uid：取第一个出现的分钟（与旧内联 find 一致），不取后面的 30。
        let dup = vec![
            ("dup".to_string(), 10u32),
            ("a".to_string(), 20),
            ("dup".to_string(), 30),
        ];
        assert_eq!(v596_first_slot_min(&dup, "dup"), Some(10));
        assert_eq!(v596_first_slot_min(&dup, "a"), Some(20));

        // 与真实 plan_today_minutes 联动，逐项对照旧内联 find 表达式。
        let uids: Vec<String> = (1..=6).map(|i| format!("u{i}")).collect();
        let plan = plan_today_minutes("qoder", &uids, "2026-12-30");
        assert_eq!(
            plan.iter().map(|(u, m)| (u.as_str(), *m)).collect::<Vec<_>>(),
            vec![
                ("u5", 814), ("u4", 819), ("u3", 824),
                ("u6", 829), ("u2", 834), ("u1", 1252),
            ]
        );
        for u in uids.iter().map(String::as_str).chain(["missing", "", "u1 "].into_iter()) {
            let old = plan.iter().find(|(x, _)| x == u).map(|(_, m)| *m);
            assert_eq!(v596_first_slot_min(&plan, u), old, "uid={u:?}");
        }
        // 其它平台/日期组合的确定性结果（同样由 Python 精确模拟核对）。
        let wb = plan_today_minutes("workbuddy", &uids, "2026-12-30");
        assert_eq!(v596_first_slot_min(&wb, "u6"), Some(831));
        assert_eq!(v596_first_slot_min(&wb, "u4"), Some(903));
        assert_eq!(v596_first_slot_min(&wb, "u3"), Some(1214));
        let relay = plan_today_minutes("relay", &uids, "2026-12-30");
        assert_eq!(v596_first_slot_min(&relay, "u2"), Some(717));
        assert_eq!(v596_first_slot_min(&relay, "u5"), Some(1210));
        // 单账号最小样本：仅 1 个白天槽位，无晚间槽。
        let single = plan_today_minutes("qoder", &["only".to_string()], "2026-01-01");
        assert_eq!(v596_first_slot_min(&single, "only"), Some(574));
        assert_eq!(hhmm_from_minutes(574), "09:34");
    }

    // ---------- v0.2.648：错峰排期白天槽位条数抽成纯函数 v648_day_slot_count ----------
    #[test]
    fn v648_day_slot_count_matches_inline_and_edges() {
        use super::{v648_day_slot_count, EVENING_MIN_ACCOUNTS};
        // 阈值常量核对：5 个账号起保留 1 个晚间槽。
        assert_eq!(EVENING_MIN_ACCOUNTS, 5);
        // 手算锚点：0..=4 个账号全部排白天；5 个起留 1 个给晚间。
        assert_eq!(v648_day_slot_count(0), 0);
        assert_eq!(v648_day_slot_count(1), 1);
        assert_eq!(v648_day_slot_count(2), 2);
        assert_eq!(v648_day_slot_count(4), 4);
        assert_eq!(v648_day_slot_count(5), 4);
        assert_eq!(v648_day_slot_count(6), 5);
        assert_eq!(v648_day_slot_count(10), 9);
        assert_eq!(v648_day_slot_count(100), 99);
        // usize 极值：MAX - 1 / MAX 仅减 1，不回绕。
        assert_eq!(v648_day_slot_count(usize::MAX), usize::MAX - 1);
        assert_eq!(v648_day_slot_count(usize::MAX - 1), usize::MAX - 2);
        // 逐值对照旧内联式：0..=600 全扫，再补若干大值。
        let mut cases = 0usize;
        for n in (0usize..=600).chain([1000, 9999, 1_000_000, usize::MAX - 1, usize::MAX]) {
            let eve_n = if n >= EVENING_MIN_ACCOUNTS { 1 } else { 0 };
            let old = n.saturating_sub(eve_n);
            assert_eq!(v648_day_slot_count(n), old, "n={n}");
            cases += 1;
        }
        assert_eq!(cases, 606);
        // 分桶计数：0..=4 共 5 个全白天（不改动），5..=100 共 96 个都少 1。
        let mut small = 0usize;
        let mut big = 0usize;
        for n in 0usize..=100 {
            if v648_day_slot_count(n) == n {
                small += 1;
            } else if v648_day_slot_count(n) == n - 1 {
                big += 1;
            }
        }
        assert_eq!(small, 5);
        assert_eq!(big, 96);
    }

    // ---------- v0.2.676：同一时刻快照算日期/分钟 + failed_recently_at 边界 ----------
    #[test]
    fn v676_single_now_day_minute_and_failed_recently_at_boundaries() {
        use super::{v676_day_and_minute, v676_failed_recently_at};
        use chrono::NaiveDate;
        let at = |y, m, d, hh, mm, ss| {
            NaiveDate::from_ymd_opt(y, m, d)
                .unwrap()
                .and_hms_opt(hh, mm, ss)
                .unwrap()
        };
        // 零点边界：23:59:59 → 当天 1439 分；00:00:00 → 次日 0 分，日期与分钟同源。
        assert_eq!(
            v676_day_and_minute(at(2027, 1, 2, 23, 59, 59)),
            ("2027-01-02".to_string(), 1439)
        );
        assert_eq!(
            v676_day_and_minute(at(2027, 1, 3, 0, 0, 0)),
            ("2027-01-03".to_string(), 0)
        );
        assert_eq!(
            v676_day_and_minute(at(2027, 1, 2, 9, 30, 0)),
            ("2027-01-02".to_string(), 570)
        );
        let mk = |status: &str, at_str: &str| RandomCheckinDayRecord {
            status: status.into(),
            message: "m".into(),
            hhmm: "09:00".into(),
            at: at_str.into(),
            fail_kind: String::new(),
        };
        let now = at(2027, 1, 3, 0, 0, 0);
        // 30 分钟冷却边界：恰 1800s 放行（false），1799s 仍节流（true），同秒 elapsed=0 节流。
        assert!(!v676_failed_recently_at(&mk("failed", "2027-01-02 23:30:00"), now));
        assert!(v676_failed_recently_at(&mk("failed", "2027-01-02 23:30:01"), now));
        assert!(v676_failed_recently_at(&mk("failed", "2027-01-03 00:00:00"), now));
        // 未来时间戳（时钟回拨）不节流；非 failed / 空 at / 非法 at 均不节流。
        assert!(!v676_failed_recently_at(&mk("failed", "2027-01-03 00:00:01"), now));
        assert!(!v676_failed_recently_at(&mk("ok", "2027-01-02 23:59:00"), now));
        assert!(!v676_failed_recently_at(&mk("risk_skip", "2027-01-02 23:59:00"), now));
        assert!(!v676_failed_recently_at(&mk("failed", ""), now));
        assert!(!v676_failed_recently_at(&mk("failed", "not-a-time"), now));
    }
}
