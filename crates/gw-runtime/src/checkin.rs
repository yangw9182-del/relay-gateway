//! 中转站自动签到：兼容既有 `checkin_config.json` / `checkin_state.json`。
//!
//! 站点类型（新 API 站为主）：
//! - `newapi`：POST `/api/user/checkin`，`Authorization: Bearer <system access token>`
//! - `newapi-jwt`：同上，但用用户名密码登录换 JWT 再签
//! - `xingya-checkin`：`/api/claim` 语义
//!
//! 关键可靠性约束（都是踩过的）：
//! 1. **状态文件绝不能截断**：读失败要保留内存副本，写入前比对旧文件，
//!    旧站点数远大于新数时拒绝写入（历史上出过 4158 站被写成 139 站的事故）。
//! 2. **并发只用来跑请求，落盘必须串行**：每个 worker 只把结果塞队列，
//!    主线程独占写盘。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// 站点类型。
pub fn site_kind(t: &str) -> &'static str {
    match t.trim().to_ascii_lowercase().as_str() {
        "newapi-jwt" => "newapi-jwt",
        "xingya-checkin" => "xingya-checkin",
        _ => "newapi",
    }
}

/// 签到配置（保留未知字段，便于与 Python 侧共存）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CheckinConfig {
    #[serde(default)]
    pub sites: Vec<CheckinSite>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CheckinSite {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub r#type: String,
    /// 系统访问令牌（newapi 的 access token，形如 sk-...）
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub accounts: Vec<SiteAccount>,
    /// 该站同时是转发组时，签到额度和网关同源
    #[serde(default)]
    pub gateway_skip: bool,
    #[serde(default)]
    pub checkin_enabled: Option<bool>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SiteAccount {
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub user_id: Option<Value>,
    #[serde(default)]
    pub header: Option<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// 单站签到结果。
#[derive(Debug, Clone, Serialize)]
pub struct CheckinResult {
    pub name: String,
    pub ok: bool,
    /// 站点回报的奖励文案（"签到成功，获得 500000 额度"）
    pub message: String,
    pub kind: String,
    pub ms: u64,
}

/// 签到状态：`{"sites": {name: {...}}}`，字段与 Python 版一致。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CheckinState {
    #[serde(default)]
    pub sites: BTreeMap<String, Value>,
}

/// 状态仓库：读失败不覆盖，写入前做体积护栏。
pub struct StateStore {
    path: PathBuf,
    state: Mutex<CheckinState>,
    /// 读失败时是否已经报警
    pub degraded: AtomicU64,
    /// 概览统计缓存：`(缓存时刻, 汇总)`。2.8 万站每次 5 秒轮询都重算太浪费。
    summary: Mutex<Option<(u64, TodaySummary)>>,
}

/// 今日签到汇总，供概览卡片使用。
#[derive(Debug, Clone, Default, Serialize)]
pub struct TodaySummary {
    pub ok_today: usize,
    pub failing: usize,
    pub today_in: f64,
    pub ran_today: usize,
}

impl StateStore {
    pub fn open(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref().to_path_buf();
        let state = match std::fs::read(&path) {
            Ok(raw) => {
                let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
                match serde_json::from_slice::<CheckinState>(raw) {
                    Ok(s) => s,
                    Err(e) => {
                        // 坏文件另存，绝不静默清空（历史事故：4158 站被截断成 139 站）
                        let bad = path.with_extension(format!("corrupt.{}", now_secs()));
                        let _ = std::fs::rename(&path, &bad);
                        tracing::error!(error = %e, path = %bad.display(), "签到状态解析失败，已另存为坏文件");
                        CheckinState::default()
                    }
                }
            }
            Err(_) => CheckinState::default(),
        };
        Self {
            path,
            state: Mutex::new(state),
            degraded: AtomicU64::new(0),
            summary: Mutex::new(None),
        }
    }

    /// 今日汇总（带 5 秒缓存）。
    pub fn summary(&self) -> TodaySummary {
        let now = now_secs();
        {
            let g = self.summary.lock();
            if let Some((at, s)) = g.as_ref() {
                if now.saturating_sub(*at) < 5 {
                    return s.clone();
                }
            }
        }
        let today = today_str();
        let st = self.state.lock();
        let mut out = TodaySummary::default();
        for v in st.sites.values() {
            let ok = v.get("ok").and_then(Value::as_bool).unwrap_or(false);
            let day = v.get("day").and_then(|d| d.as_str()).unwrap_or("");
            if day == today {
                out.ran_today += 1;
                out.today_in += v.get("today_in").and_then(Value::as_f64).unwrap_or(0.0);
                if ok {
                    out.ok_today += 1;
                }
            }
            // 今天失败 3 次以上才算"反复失败"，瞬时冷却不算
            let fail_day = v.get("fail_day").and_then(|d| d.as_str()).unwrap_or("");
            let fail_n = v.get("fail_n").and_then(Value::as_u64).unwrap_or(0);
            if !ok && fail_day == today && fail_n >= 3 {
                out.failing += 1;
            }
        }
        out.today_in = (out.today_in * 100.0).round() / 100.0;
        drop(st);
        *self.summary.lock() = Some((now, out.clone()));
        out
    }

    /// 写入后让汇总缓存失效。
    fn invalidate_summary(&self) {
        *self.summary.lock() = None;
    }

    pub fn get(&self, name: &str) -> Option<Value> {
        self.state.lock().sites.get(name).cloned()
    }

    pub fn count(&self) -> usize {
        self.state.lock().sites.len()
    }

    pub fn all(&self) -> CheckinState {
        self.state.lock().clone()
    }

    /// 应用一批结果并落盘。落盘带护栏：新站点数 < 旧数 60% 且旧数 > 200 时拒绝。
    ///
    /// 字段口径**必须与 Python 版 relay_checkin.py 的 `_apply_result` 一致**，
    /// 否则两边交替写同一个 checkin_state.json 时，面板统计会互相看不见：
    /// `last_run` 是 `"%Y-%m-%d %H:%M:%S"` 字符串、`msg` 而不是 `message`、
    /// `day` 是 `"%Y-%m-%d"`、失败要写 `fail_n/fail_day/cred_n/cred_day/cooldown_until`。
    pub fn apply(&self, results: &[(String, CheckinResult)]) -> anyhow::Result<()> {
        {
            let mut s = self.state.lock();
            let cur = now_secs();
            let day = today_str();
            let stamp = now_text();
            for (name, r) in results {
                let entry = s
                    .sites
                    .entry(name.clone())
                    .or_insert_with(|| Value::Object(Map::new()));
                let Some(obj) = entry.as_object_mut() else { continue };
                obj.insert("last_run".into(), Value::String(stamp.clone()));
                obj.insert("ok".into(), Value::Bool(r.ok));
                obj.insert("msg".into(), Value::String(r.message.clone()));
                obj.insert("ms".into(), Value::from(r.ms));
                if r.ok {
                    obj.insert("day".into(), Value::String(day.clone()));
                    obj.insert("fail_day".into(), Value::String(day.clone()));
                    obj.insert("fail_n".into(), Value::from(0));
                    obj.insert("cred_day".into(), Value::String(day.clone()));
                    obj.insert("cred_n".into(), Value::from(0));
                    obj.insert("cooldown_until".into(), Value::from(0));
                    // 成功后必须清掉验证码标记，否则会继续被 7 天窗口挡在门外
                    obj.remove("hum_day");
                    // 当日入账：与 Python 同口径 —— 只认 msg 里的「入账+N」，单调取大
                    let gain = parse_reward(&r.message);
                    let prev = obj.get("today_in").and_then(Value::as_f64).unwrap_or(0.0);
                    if gain > prev {
                        obj.insert("today_in".into(), json!(gain));
                    } else if !obj.contains_key("today_in") {
                        obj.insert("today_in".into(), json!(0));
                    }
                } else {
                    let msg = r.message.clone();
                    let same_day = obj.get("fail_day").and_then(|v| v.as_str()) == Some(day.as_str());
                    let n = if same_day {
                        obj.get("fail_n").and_then(Value::as_u64).unwrap_or(0) + 1
                    } else {
                        1
                    };
                    obj.insert("fail_day".into(), Value::String(day.clone()));
                    obj.insert("fail_n".into(), Value::from(n));
                    if is_captcha(&msg) {
                        // 站方要人机验证：只打标记（7 天窗口跳过），不累加凭据失败
                        obj.insert("hum_day".into(), Value::String(day.clone()));
                        obj.insert("cred_n".into(), Value::from(0));
                    } else if msg.contains("登录失败") && !is_transient(&msg) {
                        // 凭据级失败按"不同日期"累计：连续 3 天仍登录失败 → 判定不可恢复
                        let cred_day =
                            obj.get("cred_day").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        if cred_day != day {
                            let cn = obj.get("cred_n").and_then(Value::as_u64).unwrap_or(0) + 1;
                            obj.insert("cred_day".into(), Value::String(day.clone()));
                            obj.insert("cred_n".into(), Value::from(cn));
                        }
                    } else if is_transient(&msg) {
                        // 瞬时类：不累计也不清零，只记今天见过
                        obj.insert("trans_day".into(), Value::String(day.clone()));
                    } else {
                        obj.insert("cred_day".into(), Value::String(day.clone()));
                    }
                    // 冷却口径（r638 定稿）：瞬态一律 30 分钟，只有真·永久失败才 6 小时。
                    // 旧的"一律 6h"实测把 1000+ 个可跑站锁死在一天之外。
                    let cool = if is_transient(&msg) { 30 * 60 } else { 6 * 3600 };
                    obj.insert("cooldown_until".into(), Value::from(cur + cool));
                }
            }
        }
        self.invalidate_summary();
        self.save()
    }

    /// 是否应在自动轮里跳过该站（与 Python 版 `run_all` 的 skip 判定同口径）。
    pub fn should_skip(&self, name: &str, now: u64, today: &str) -> bool {
        let Some(v) = self.get(name) else { return false };
        let cool = v.get("cooldown_until").and_then(Value::as_u64).unwrap_or(0);
        if cool > now {
            return true;
        }
        let ok = v.get("ok").and_then(Value::as_bool).unwrap_or(false);
        if ok && v.get("day").and_then(|d| d.as_str()) == Some(today) {
            return true;
        }
        let msg = v.get("msg").and_then(|m| m.as_str()).unwrap_or("");
        // 凭据/域名已死：连续 3 天登录失败
        if v.get("cred_n").and_then(Value::as_u64).unwrap_or(0) >= 3 && msg.contains("登录失败") {
            return true;
        }
        // 今天已失败 3 次：当天不再打扰上游
        let last_day = v
            .get("last_run")
            .and_then(|s| s.as_str())
            .map(|s| &s[..s.len().min(10)])
            .unwrap_or("");
        if last_day == today && v.get("fail_n").and_then(Value::as_u64).unwrap_or(0) >= 3 {
            return true;
        }
        // 站本身不支持签到 / 已停服：自动轮长期跳过（手动 force 仍可重试）
        if is_hopeless(msg) {
            return true;
        }
        false
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let snapshot = self.all();
        let new_count = snapshot.sites.len();
        // 护栏：旧文件很大而新状态骤减 → 拒绝写（宁可不写，也不能把历史战绩抹掉）
        if let Ok(meta) = std::fs::metadata(&self.path) {
            // 小文件（几百字节）里不可能是几百个站，读它没意义；其余都要比对。
            if meta.len() > 1024 {
                if let Ok(raw) = std::fs::read(&self.path) {
                    let old: CheckinState = serde_json::from_slice(&raw).unwrap_or_default();
                    let old_count = old.sites.len();
                    if old_count > 200 && new_count * 10 < old_count * 6 {
                        let reject = self
                            .path
                            .with_extension(format!("rejected.{}", now_secs()));
                        let _ = std::fs::write(&reject, &raw);
                        let _ = std::fs::write(
                            self.path.with_extension(format!("new.{}", now_secs())),
                            serde_json::to_vec_pretty(&snapshot)?,
                        );
                        self.degraded.store(now_secs(), Ordering::Relaxed);
                        anyhow::bail!(
                            "拒绝写入签到状态：旧 {old_count} 站 → 新 {new_count} 站，疑似状态丢失（旧文件已另存）"
                        );
                    }
                }
            }
        }
        let text = serde_json::to_vec_pretty(&snapshot)?;
        crate::registry::atomic_write(&self.path, &text)?;
        Ok(())
    }
}

/// 签到执行器。
pub struct Checkiner {
    pub config_path: PathBuf,
    pub http: std::sync::Arc<crate::upstream::HttpPool>,
    pub running: std::sync::atomic::AtomicBool,
}

impl Checkiner {
    pub fn load_config(&self) -> anyhow::Result<CheckinConfig> {
        let raw = std::fs::read(&self.config_path)?;
        let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
        Ok(serde_json::from_slice(raw)?)
    }

    /// 跑一批站点。`only` 非空时只跑名字匹配的站。
    ///
    /// 并发只用于请求；结果收集到本地后由调用方统一落盘。
    pub async fn run(
        &self,
        sites: &[CheckinSite],
        dry: bool,
        concurrency: usize,
    ) -> Vec<(String, CheckinResult)> {
        if dry {
            return sites
                .iter()
                .map(|s| {
                    (
                        s.name.clone(),
                        CheckinResult {
                            name: s.name.clone(),
                            ok: false,
                            message: "dry-run：未发请求".into(),
                            kind: site_kind(&s.r#type).to_string(),
                            ms: 0,
                        },
                    )
                })
                .collect();
        }
        let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(concurrency.clamp(1, 32)));
        let mut tasks = Vec::with_capacity(sites.len());
        for site in sites {
            let sem = sem.clone();
            let http = self.http.clone();
            let site = site.clone();
            tasks.push(tokio::spawn(async move {
                let _permit = sem.acquire().await.ok();
                let r = do_checkin(&http, &site).await;
                (site.name.clone(), r)
            }));
        }
        let mut out = Vec::with_capacity(tasks.len());
        for t in tasks {
            if let Ok(v) = t.await {
                out.push(v);
            }
        }
        out
    }
}

/// 单站签到。
pub async fn do_checkin(
    http: &crate::upstream::HttpPool,
    site: &CheckinSite,
) -> CheckinResult {
    let t0 = std::time::Instant::now();
    let kind = site_kind(&site.r#type);
    let base = site.base_url.trim().trim_end_matches('/');
    let mut result = CheckinResult {
        name: site.name.clone(),
        ok: false,
        message: String::new(),
        kind: kind.to_string(),
        ms: 0,
    };
    if base.is_empty() {
        result.message = "缺少 base_url".into();
        return result;
    }

    let token = match kind {
        "newapi-jwt" => match login_jwt(http, site, base).await {
            Ok(t) => t,
            Err(e) => {
                result.message = e;
                result.ms = t0.elapsed().as_millis() as u64;
                return result;
            }
        },
        _ => site.account.trim().to_string(),
    };

    if token.is_empty() && kind == "newapi" {
        result.message = "缺少访问令牌（account 为空）".into();
        result.ms = t0.elapsed().as_millis() as u64;
        return result;
    }

    let path = match kind {
        "xingya-checkin" => "/api/claim",
        _ => "/api/user/checkin",
    };
    let url = format!("{base}{path}");
    let client = http.client(None);
    let mut req = client
        .post(&url)
        .timeout(Duration::from_secs(20))
        .header("accept", "application/json")
        .header("content-type", "application/json")
        .body("{}");
    if !token.is_empty() {
        req = req.header("authorization", format!("Bearer {token}"));
    }
    if let Some(Value::Object(h)) = site.accounts.first().and_then(|a| a.header.clone()) {
        for (k, v) in h {
            if let Some(s) = v.as_str() {
                req = req.header(k, s);
            }
        }
    }

    match req.send().await {
        Err(e) => {
            result.message = format!("请求失败：{e}");
        }
        Ok(resp) => {
            let status = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            let msg = v
                .get("message")
                .or_else(|| v.get("msg"))
                .and_then(|m| m.as_str())
                .or_else(|| v.get("data").and_then(|d| d.get("message")).and_then(|m| m.as_str()))
                .unwrap_or("")
                .to_string();
            let success = v
                .get("success")
                .and_then(Value::as_bool)
                .or_else(|| v.get("ret").and_then(Value::as_i64).map(|x| x == 1))
                .unwrap_or(status == 200);
            // "今日已签到"算成功，不该记成失败
            let already = msg.contains("已签到") || msg.contains("already");
            result.ok = success || already;
            result.message = if msg.is_empty() {
                if result.ok {
                    format!("HTTP {status} 签到成功")
                } else {
                    format!("HTTP {status}：{}", text.chars().take(160).collect::<String>())
                }
            } else {
                msg
            };
        }
    }
    result.ms = t0.elapsed().as_millis() as u64;
    result
}

/// 用户名密码登录换 JWT（newapi-jwt 站点）。
async fn login_jwt(
    http: &crate::upstream::HttpPool,
    site: &CheckinSite,
    base: &str,
) -> Result<String, String> {
    let acct = site.accounts.first().ok_or("该站未配置账号")?;
    if acct.username.trim().is_empty() || acct.password.is_empty() {
        return Err("该站账号或密码为空".into());
    }
    let client = http.client(None);
    let resp = client
        .post(format!("{base}/api/user/login"))
        .timeout(Duration::from_secs(20))
        .header("content-type", "application/json")
        .json(&serde_json::json!({
            "username": acct.username,
            "password": acct.password,
        }))
        .send()
        .await
        .map_err(|e| format!("登录请求失败：{e}"))?;
    let v: Value = resp.json().await.map_err(|e| format!("登录响应非 JSON：{e}"))?;
    // newapi 的 access_token 可能在 data.access_token / data.token / 直接 access_token
    let tok = v
        .get("data")
        .and_then(|d| d.get("access_token").or_else(|| d.get("token")))
        .and_then(Value::as_str)
        .or_else(|| v.get("access_token").and_then(Value::as_str))
        .unwrap_or("");
    if tok.is_empty() {
        return Err(format!(
            "登录未拿到令牌：{}",
            v.to_string().chars().take(160).collect::<String>()
        ));
    }
    Ok(tok.to_string())
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 本地时间 `"%Y-%m-%d %H:%M:%S"`（与 Python `time.strftime` 同格式）。
pub fn now_text() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// 本地日期 `"%Y-%m-%d"`。
pub fn today_str() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// 瞬态失败关键词 —— 一律 30 分钟冷却，下一片就能重试。
const TRANSIENT: &[&str] = &[
    "AUTH_SESSION_LIMIT",
    "Too Many",
    "429",
    "登录失败",
    "复用会话失效",
    "签到失败",
    "Turnstile token 为空",
    "SSL handshake",
    "handshake timeout",
    "WinError 10060",
    "WinError 10061",
    "timed out",
    "Timeout",
    "Connection",
    "ReadTimeout",
    "URLError",
    "网络",
    "系统繁忙",
    "稍后重试",
];

/// 人机验证关键词 —— 打 `hum_day` 标记，7 天窗口内自动轮跳过。
const CAPTCHA_HINTS: &[&str] = &[
    "turnstile",
    "人机验证",
    "图形验证码",
    "验证码参数为空",
    "验证码无效",
    "验证码不能为空",
    "captcha",
    "security check",
    "just a moment",
    "pow_failed",
    "aliyun captcha",
    "please complete the verification",
    "验证失败",
    "滑块",
];

/// 站本身不可跑（不是失败）—— 自动轮永久跳过，手动 force 仍可重试。
const HOPELESS: &[&str] = &[
    "pw:网络不可达",
    "pw:凭据错",
    "pw:WAF",
    "签到功能未启用",
    "Check-in feature is not enabled",
    "非NewAPI系",
    "not_found",
    "404 Not Found",
    "停服",
    "已暂停",
    "累计实付满",
];

pub fn is_transient(msg: &str) -> bool {
    TRANSIENT.iter().any(|k| msg.contains(k))
}

pub fn is_captcha(msg: &str) -> bool {
    let low = msg.to_ascii_lowercase();
    CAPTCHA_HINTS.iter().any(|k| msg.contains(k) || low.contains(k))
}

pub fn is_hopeless(msg: &str) -> bool {
    HOPELESS.iter().any(|k| msg.contains(k))
}

/// 从站点文案里抠奖励额度：`入账+500000` / `奖励 +1.5`。
pub fn parse_reward(msg: &str) -> f64 {
    let mut total = 0.0;
    for seg in msg.split('入').skip(1) {
        // 形如 "账+500000" / "账 + 12.5"
        let rest = seg.trim_start_matches('账').trim_start();
        let rest = rest.trim_start_matches('+').trim_start();
        let num: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if let Ok(v) = num.parse::<f64>() {
            total += v;
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 站点类型归一() {
        assert_eq!(site_kind("newapi"), "newapi");
        assert_eq!(site_kind("NewAPI-JWT"), "newapi-jwt");
        assert_eq!(site_kind("xingya-checkin"), "xingya-checkin");
        assert_eq!(site_kind("乱写"), "newapi");
    }

    #[test]
    fn 状态护栏拒绝截断() {
        let dir = std::env::temp_dir().join(format!("gwck{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("state.json");
        let mut sites = BTreeMap::new();
        for i in 0..300 {
            sites.insert(format!("site{i}"), Value::Object(Map::new()));
        }
        std::fs::write(
            &p,
            serde_json::to_vec(&CheckinState { sites }).unwrap(),
        )
        .unwrap();
        let store = StateStore::open(&p);
        assert_eq!(store.count(), 300);
        // 只剩 3 站 → 必须拒绝
        let mut tiny = CheckinState::default();
        tiny.sites.insert("only".into(), Value::Object(Map::new()));
        *store.state.lock() = tiny;
        assert!(store.save().is_err(), "骤减必须被拒绝");
        // 原文件仍在
        let back: CheckinState =
            serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(back.sites.len(), 300);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
