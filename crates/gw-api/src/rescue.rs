//! 签到自动抢救 / 自动注册 / key 续期（Rust 原生实现）。
//!
//! 复刻 Python 版 `auto_rescue.py` 三段语义，核心阶段（阶段 0 强试、阶段 R 注册、续期）
//! 为纯 Rust 原生实现；仅阶段 1 浏览器抢救在 `browser_checkin_cdp.py` 存在时才以 Python
//! 子进程作为可选补充（脚本不存在自动跳过，不影响其它阶段）。
//!
//! * 阶段 0：对当日失败站做强制重试，直接复用 [`crate::admin::run_checkin`]
//!   （跳过判定 / 瞬态重试 / 落盘护栏全部现成）。
//! * 阶段 1：打码站 / 需要真浏览器的站交给 `browser_checkin_cdp.py`
//!   （若同目录存在），每站每天最多一次。浏览器接管属于「人机交互」范畴，
//!   继续保留 Python 子进程，但它是可选的：脚本不在就跳过本阶段。
//! * 阶段 R：凭据死站（「凭据错」/「登录失败」）走原生注册管线
//!   —— 注册 → 登录 → 签到探测 → 建 key → 回写签到配置与网关账号表。
//! * 续期：`renew_keys` 打开时，对「账号有用户名密码但 key 为空 / 已失效」的
//!   网关组重跑 登录 → 建 key → 回写，产出新 key 直接可用。
//!
//! 所有跨轮状态落 `rescue_state.json`，日预算落 `_register_day.json`
//! （字段与 Python 版完全同名，两边可以交替跑，互不破坏）。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::app::Ctx;

// ───────────────────────── 常量 ─────────────────────────

/// 自动抢救循环周期（秒）。
pub const CYCLE_SECS: u64 = 30 * 60;
/// 启动后首次执行前的等待（秒）。重启频繁时不会每重启一次就跑一轮。
pub const STARTUP_DELAY_SECS: u64 = 15 * 60;
/// 阶段 0 每轮最多强试站数。
const STAGE0_MAX: usize = 20;
/// 阶段 0 每站累计尝试次数上限，超过就交给浏览器阶段。
const STAGE0_ATT: u32 = 3;
/// 阶段 1 每轮最多站数。
const STAGE1_MAX: usize = 40;
/// 阶段 1 里 CDP 引擎每轮只试这么多站（每站 1~3 分钟）。
const STAGE1_CDP: usize = 6;
/// CDP 单站硬超时（秒）。
const CDP_SITE_TIMEOUT: u64 = 180;
/// 注册阶段：单次注册管线的并发。
const REG_CONCURRENCY: usize = 4;
/// 注册阶段：每站 HTTP 超时（秒）。
const REG_HTTP_TIMEOUT: u64 = 18;
/// 新站补签：每轮最多补几站。
const NEW_SITES_MAX: usize = 10;
/// 连续 30 天没轮到注册的 turnstile 站点会被遗忘，允许再试一次。
const TURNSTILE_FORGET_SECS: u64 = 30 * 86_400;
/// 续期每轮最多处理几个组。
const RENEW_MAX: usize = 8;

const STATE_FILE: &str = "rescue_state.json";
const REG_DAY_FILE: &str = "_register_day.json";
const TURNSTILE_FILE: &str = "_reg_turnstile_skip.json";
const CDP_SCRIPT: &str = "browser_checkin_cdp.py";

/// 注册管线固定凭据（与 Python `_r604_batch_loose_reg.py` 同值，
/// 站方没有邮箱验证，这就是既定事实，不要改）。
const REG_EMAIL: &str = "2832926282@qq.com";
const REG_PWD: &str = "Trae@17717917442";
const REG_TOKEN_NAME: &str = "r604-main";

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// 永久死因（命中即当日收敛，不再消耗重试）。
const UNFIXABLE: &[&str] = &[
    "签到功能未启用",
    "Check-in feature is not enabled",
    "非NewAPI系",
    "not_found",
    "还差",
    "永久余额",
    "仅首次签到",
    "未检测到额度入账",
    "Database error",
    "405 Not Allowed",
    "502 Bad Gateway",
    "404 Not Found",
    "404 page not found",
    "http404",
    "http405",
    "停服",
    "已暂停",
    "pw:凭据错",
    "pw:WAF",
    "pw:网络不可达",
    "pw:其它",
    "签到接口未开放",
    // 验证码类：无人值守无解
    "Turnstile",
    "turnstile",
    "人机验证",
    "图形验证码",
    "验证码参数为空",
    "验证码无效",
    "验证码不能为空",
    "Aliyun Captcha",
    "Security check",
    "Just a moment",
    "请完成人机验证",
    "滑块",
    // 付费门槛类
    "累计充值",
    "累计实付",
    "充值门槛",
    "昨日用量不足",
    "daily check-in has moved",
    "Please review and accept",
];

fn is_unfixable(msg: &str) -> bool {
    UNFIXABLE.iter().any(|k| msg.contains(k))
}

fn is_cred_dead(msg: &str) -> bool {
    msg.contains("凭据错") || msg.contains("登录失败")
}

/// 阶段 0 失败后的下次重试时刻：`now + 1800 * att`，全程饱和不溢出。
///
/// v0.2.542：`att` 来自落盘 JSON（可被外部改成极大值），旧的 `now + 1800 * att as u64`
/// 在极端值下会溢出 panic（debug）或回绕到过去（release），导致重试节奏错乱。
fn stage0_next_retry(now: u64, att: u32) -> u64 {
    now.saturating_add(1800u64.saturating_mul(att as u64))
}

/// v0.2.586: `used + hosts.len() as u64` saturating add for the daily register
/// budget counter, so a corrupt `n` near `u64::MAX` cannot overflow in debug.
fn v586_reg_day_after(used: u64, added: usize) -> u64 {
    used.saturating_add(added as u64)
}

/// v0.2.647：阶段 R 今日剩余注册名额 `register_per_day.saturating_sub(used)`（纯函数）。
/// 与旧内联式逐位一致：预算已用完/超额（used >= per_day）返回 0；极值不回绕、不 panic。
fn v647_reg_left_budget(register_per_day: u64, used: u64) -> u64 {
    register_per_day.saturating_sub(used)
}

// ───────────────────────── 落盘状态 ─────────────────────────

/// 单站抢救进度。字段名与 Python `rescue_state.json` 完全一致。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteRescue {
    #[serde(default)]
    pub day: String,
    /// 阶段 0 已尝试次数
    #[serde(default)]
    pub att: u32,
    /// 下次可执行时刻（epoch 秒）
    #[serde(default)]
    pub next: u64,
    /// 0 = 接口强试，1 = 浏览器，2 = 今日收敛
    #[serde(default)]
    pub stage: u8,
    /// 浏览器阶段上次尝试日期
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bt: String,
    /// 注册阶段上次尝试日期
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rt: String,
    /// 阶段 0 是否已救活
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub revived: bool,
}

impl Default for SiteRescue {
    fn default() -> Self {
        Self {
            day: String::new(),
            att: 0,
            next: 0,
            stage: 0,
            bt: String::new(),
            rt: String::new(),
            revived: false,
        }
    }
}

/// `rescue_state.json` 全量。`meta` 沿用 Python 的 `_meta` 键（放在单独字段里，
/// 序列化时还原成 `_meta`），两边交替读写不会互相清掉。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RescueState {
    #[serde(default)]
    pub sites: BTreeMap<String, SiteRescue>,
    #[serde(default, rename = "_meta")]
    pub meta: Option<Value>,
}

fn read_json(path: &Path) -> Option<Value> {
    let raw = std::fs::read(path).ok()?;
    let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
    serde_json::from_slice(raw).ok()
}

fn load_state(dir: &Path) -> RescueState {
    read_json(&dir.join(STATE_FILE))
        .and_then(|v| serde_json::from_value::<RescueState>(v).ok())
        .unwrap_or_default()
}

fn save_state(dir: &Path, st: &RescueState) {
    let Ok(bytes) = serde_json::to_vec(st) else {
        return;
    };
    let _ = gw_runtime::registry::atomic_write(&dir.join(STATE_FILE), &bytes);
}

/// 注册日预算 `{"day":"YYYY-MM-DD","n":N}`。
fn load_reg_day(dir: &Path, today: &str) -> u64 {
    match read_json(&dir.join(REG_DAY_FILE)) {
        Some(v) if v.get("day").and_then(Value::as_str) == Some(today) => {
            v.get("n").and_then(Value::as_u64).unwrap_or(0)
        }
        _ => 0,
    }
}

fn save_reg_day(dir: &Path, today: &str, n: u64) {
    let bytes = serde_json::to_vec(&json!({"day": today, "n": n})).unwrap_or_default();
    let _ = gw_runtime::registry::atomic_write(&dir.join(REG_DAY_FILE), &bytes);
}

/// turnstile 跳过表：`{host: epoch_secs}`，超过 30 天自动遗忘。
fn load_turnstile(dir: &Path) -> Map<String, Value> {
    let now = now_secs();
    let mut out = Map::new();
    if let Some(Value::Object(m)) = read_json(&dir.join(TURNSTILE_FILE)) {
        for (k, v) in m {
            let ts = v.as_u64().unwrap_or(0);
            if now.saturating_sub(ts) < TURNSTILE_FORGET_SECS {
                out.insert(k, json!(ts));
            }
        }
    }
    out
}

fn save_turnstile(dir: &Path, m: &Map<String, Value>) {
    let bytes = serde_json::to_vec(&Value::Object(m.clone())).unwrap_or_default();
    let _ = gw_runtime::registry::atomic_write(&dir.join(TURNSTILE_FILE), &bytes);
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn today() -> String {
    gw_runtime::checkin::today_str()
}

// ───────────────────────── 配置读取 ─────────────────────────

/// `checkin_auto` 的生效值（默认值与面板一致）。
#[derive(Debug, Clone, Copy)]
pub struct AutoCfg {
    pub rescue: bool,
    pub register: bool,
    pub register_per_day: u64,
    pub renew_keys: bool,
    pub renew_per_day: u64,
}

pub fn auto_cfg(ctx: &Ctx) -> AutoCfg {
    let snap = ctx.registry.snapshot();
    let m = snap.cfg.checkin_auto.as_ref().and_then(Value::as_object);
    let b = |k: &str, d: bool| {
        m.and_then(|x| x.get(k)).and_then(Value::as_bool).unwrap_or(d)
    };
    let u = |k: &str, d: u64| {
        m.and_then(|x| x.get(k)).and_then(Value::as_u64).unwrap_or(d)
    };
    AutoCfg {
        rescue: b("rescue", true),
        register: b("register", false),
        register_per_day: u("register_per_day", 20).clamp(1, 500),
        renew_keys: b("renew_keys", false),
        renew_per_day: u("renew_per_day", 10).clamp(1, 500),
    }
}

// ───────────────────────── HTTP 小工具 ─────────────────────────

fn base_host(url: &str) -> String {
    // v0.2.554：先 trim，再剥 scheme；带 userinfo（`user:pass@host`）时取最后一个 `@`
    // 之后的部分，避免账号里的冒号被当作端口分隔截断出用户名。无 userinfo 的常规输入
    // 逐位不变。
    let mut t = url.trim();
    for scheme in ["https://", "http://"] {
        if let Some(head) = t.get(..scheme.len()) {
            if head.eq_ignore_ascii_case(scheme) {
                t = &t[scheme.len()..];
                break;
            }
        }
    }
    let t = t.split('/').next().unwrap_or(t);
    let t = t.rsplit_once('@').map(|(_, h)| h).unwrap_or(t);
    t.split(':').next().unwrap_or(t).trim().to_ascii_lowercase()
}

struct Resp {
    status: u16,
    body: Value,
    text: String,
}

async fn post_json(
    http: &gw_runtime::upstream::HttpPool,
    url: &str,
    body: &Value,
    bearer: Option<&str>,
    uid: Option<&str>,
) -> Result<Resp, String> {
    let client = http.client(None);
    let mut req = client
        .post(url)
        .timeout(std::time::Duration::from_secs(REG_HTTP_TIMEOUT))
        .header("user-agent", UA)
        .header("accept", "application/json,text/plain,*/*")
        .header("accept-language", "zh-CN,zh;q=0.9")
        .header("content-type", "application/json")
        .json(body);
    if let Some(t) = bearer.filter(|t| !t.trim().is_empty()) {
        req = req.header("authorization", format!("Bearer {}", t.trim()));
    }
    if let Some(u) = uid.filter(|u| !u.trim().is_empty()) {
        req = req.header("New-Api-User", u.trim().to_string());
    }
    let resp = req.send().await.map_err(|e| format!("请求失败：{e}"))?;
    let status = resp.status().as_u16();
    // 目标站点不可控，正文限长 1 MiB（登录/注册接口响应都很小）。
    let raw = gw_runtime::upstream::read_limited(resp, 1024 * 1024).await;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let body = serde_json::from_str::<Value>(&text).unwrap_or(Value::Null);
    Ok(Resp { status, body, text })
}

fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// 站点文案：优先 `message`/`msg`，再退到原始文本。
fn msg_of(r: &Resp) -> String {
    let m = r
        .body
        .get("message")
        .or_else(|| r.body.get("msg"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| clip(&r.text, 160));
    m
}

/// 用户名规则：`("r604g" + host 去非字母数字、去 www)[:20]`。
fn username_for(host: &str) -> String {
    // v0.2.563：先 trim 首尾空白并把 ASCII 大写统一成小写，再抽取字母数字；
    // 带空白或大写 `WWW.Example.COM` 的同一站点会归一到同一个用户名，
    // 原本已是小写的正常输入逐字节不变。
    let host = host.trim().to_ascii_lowercase();
    let mut u: String = host.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if let Some(rest) = u.strip_prefix("www") {
        u = rest.to_string();
    }
    // v0.2.563：退化守卫——抽完为空（空串/纯符号/纯非 ASCII）时补 `x`，
    // 避免所有这类站点撞成同一个 `r604g`；正常输入 u 非空，不受影响。
    if u.is_empty() {
        u.push('x');
    }
    format!("r604g{}", u).chars().take(20).collect()
}

// ───────────────────────── 注册管线 ─────────────────────────

/// 单站注册结果。
#[derive(Debug, Clone, Default, Serialize)]
pub struct RegOutcome {
    pub host: String,
    /// 账号是否可用（注册成功或已注册且登录成功）
    pub reg_ok: bool,
    pub msg: String,
    /// 需要人机验证
    pub turnstile: bool,
    /// 走「已注册」回收路径成功
    pub recovered: bool,
    pub key: String,
    pub username: String,
}

/// 登录 → 取 uid/access_token。
async fn login(
    http: &gw_runtime::upstream::HttpPool,
    host: &str,
    user: &str,
    pwd: &str,
) -> Result<(String, Option<String>, Option<String>), String> {
    let url = format!("https://{host}/api/user/login");
    let body = json!({"username": user, "password": pwd, "turnstile": "test"});
    let r = post_json(http, &url, &body, None, None).await?;
    if r.status != 200 {
        return Err(format!("登录失败 HTTP {}：{}", r.status, clip(&r.text, 140)));
    }
    let d = r.body.get("data").filter(|d| d.is_object());
    let tok = d
        .and_then(|d| d.get("access_token"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let uid = d.and_then(|d| d.get("id")).map(|v| match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    });
    let uid = uid.filter(|u| !u.is_empty());
    if tok.is_empty() && uid.is_none() {
        return Err(format!("登录失败：{}", clip(&r.text, 140)));
    }
    Ok((tok, uid, d.and_then(|d| d.get("quota")).map(|q| q.to_string())))
}

/// 登录态下：签到探测 + 建 key。
async fn probe_and_key(
    http: &gw_runtime::upstream::HttpPool,
    host: &str,
    tok: &str,
    uid: Option<&str>,
) -> (String, String) {
    let base = format!("https://{host}");
    let ck = post_json(
        http,
        &format!("{base}/api/user/checkin"),
        &json!({}),
        Some(tok),
        uid,
    )
    .await
    .map(|r| msg_of(&r))
    .unwrap_or_default();
    let uidh = if tok.is_empty() { uid } else { None };
    let create = json!({
        "name": REG_TOKEN_NAME,
        "remain_quota": -1,
        "expired_time": -1,
        "unlimited_quota": true
    });
    let cr = match post_json(http, &format!("{base}/api/token/"), &create, Some(tok), uidh).await {
        Ok(r) => r,
        Err(e) => return (ck, format!("建 key 失败：{e}")),
    };
    let tid = cr
        .body
        .get("data")
        .and_then(|d| d.get("id"))
        .or_else(|| cr.body.get("id"))
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        })
        .unwrap_or_default();
    if tid.is_empty() {
        return (ck, format!("建 key 失败 HTTP {}：{}", cr.status, clip(&cr.text, 140)));
    }
    match post_json(
        http,
        &format!("{base}/api/token/{tid}/key"),
        &json!({}),
        Some(tok),
        uidh,
    )
    .await
    {
        Ok(r) => {
            let key = match r.body.get("data") {
                Some(Value::String(s)) => s.trim().to_string(),
                Some(v) => v.to_string(),
                None => String::new(),
            };
            if key.is_empty() {
                (ck, format!("取 key 失败：{}", clip(&r.text, 140)))
            } else {
                (ck, key)
            }
        }
        Err(e) => (ck, format!("取 key 失败：{e}")),
    }
}

/// 注册单站：注册 → 登录 → 签到探测 → 建 key。
pub async fn register_site(
    http: &gw_runtime::upstream::HttpPool,
    host: &str,
) -> RegOutcome {
    let uname = username_for(host);
    let mut out = RegOutcome {
        host: host.to_string(),
        username: uname.clone(),
        ..Default::default()
    };
    let reg = json!({
        "email": REG_EMAIL,
        "username": uname,
        "password": REG_PWD,
        "confirm_password": REG_PWD,
        "verification_code": "000000",
        "turnstile": "test"
    });
    let r = match post_json(
        http,
        &format!("https://{host}/api/user/register"),
        &reg,
        None,
        None,
    )
    .await
    {
        Ok(r) => r,
        Err(e) => {
            out.msg = e;
            return out;
        }
    };
    let rmsg = msg_of(&r);
    let low = rmsg.to_ascii_lowercase();
    out.turnstile = low.contains("turnstile") || rmsg.contains("人机验证") || rmsg.contains("验证码");
    let already = (rmsg.contains("已注册") || rmsg.contains("已存在") || low.contains("exists"))
        && rmsg.contains("邮箱");
    let success = r.status == 200 && r.body.get("success").and_then(Value::as_bool) != Some(false);
    out.msg = format!("register HTTP {}：{}", r.status, clip(&rmsg, 120));
    if !success && !already {
        return out;
    }
    // 已注册的站：直接用既定凭据登录回收，不需要新注册。
    match login(http, host, &uname, REG_PWD).await {
        Ok((tok, uid, _q)) => {
            out.recovered = already;
            out.reg_ok = true;
            let (_ck, key) = probe_and_key(http, host, &tok, uid.as_deref()).await;
            out.key = key;
            out.msg = format!("{} → 登录成功", out.msg);
        }
        Err(e) => {
            out.msg = format!("{} → {e}", out.msg);
        }
    }
    out
}

// ───────────────────────── 回写 ─────────────────────────

/// 把新 key 并入网关账号表。
///
/// 走 `registry.mutate`（有「组数骤降拒写」护栏），而不是 Python 的
/// `.tmp + os.replace`。规则与 Python `_gw_upsert_group` 一致：
/// 同组同账号名覆盖 key，同组其它账号只追加，绝不覆盖别人的 key。
pub fn upsert_group(ctx: &Ctx, host: &str, key: &str, uname: &str) -> anyhow::Result<bool> {
    if key.trim().is_empty() {
        return Ok(false);
    }
    let host = host.to_ascii_lowercase();
    let key = key.trim().to_string();
    let uname = uname.to_string();
    let hit = Arc::new(AtomicBool::new(false));
    let hit2 = hit.clone();
    ctx.registry.mutate(move |cfg| {
        let base = format!("https://{host}");
        let gname = format!(
            "e_{}",
            host.replace('.', "_")
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect::<String>()
        );
        let found = cfg.groups.iter().find_map(|(k, v)| {
            let b = v.get("base_url").and_then(Value::as_str)?;
            b.trim_end_matches('/').contains(&host).then(|| k.clone())
        });
        match found {
            Some(gid) => {
                let Some(g) = cfg.groups.get_mut(&gid).and_then(Value::as_object_mut) else {
                    return;
                };
                let accs = g
                    .entry("accounts")
                    .or_insert_with(|| Value::Array(Vec::new()));
                let Some(arr) = accs.as_array_mut() else {
                    return;
                };
                let mut replaced = false;
                for a in arr.iter_mut() {
                    if a.get("name").and_then(Value::as_str) == Some(uname.as_str()) {
                        if let Some(o) = a.as_object_mut() {
                            o.insert("key".into(), Value::String(key.clone()));
                            o.entry("enabled").or_insert(Value::Bool(true));
                            replaced = true;
                        }
                    }
                }
                if !replaced {
                    arr.push(json!({"name": uname, "key": key, "enabled": true}));
                }
                hit2.store(true, Ordering::SeqCst);
            }
            None => {
                let g = json!({
                    "_comment": format!("auto {}", today()),
                    "path": format!("/{gname}"),
                    "base_url": format!("{base}/v1"),
                    "request_url": format!("{base}/v1/chat/completions"),
                    "default": "gpt-4o-mini",
                    "use_proxy": true,
                    "probe": true,
                    "weight": 0.5,
                    "speed": 0.7,
                    "tier": "slow",
                    "balance_mode": "model",
                    "accounts": [{"name": uname, "key": key}],
                    "upstream_models": []
                });
                cfg.groups.insert(gname, g);
                hit2.store(true, Ordering::SeqCst);
            }
        }
    })?;
    Ok(hit.load(Ordering::SeqCst))
}

/// 把新账号写回 `checkin_config.json`（剥 BOM → Value → 备份 → 原子写）。
///
/// 返回被改写的站点名。绝不整份重排结构，只动 `username`/`password` 两个键。
pub fn write_checkin_cred(
    path: &Path,
    pairs: &[(String, String, String)],
) -> anyhow::Result<Vec<String>> {
    if pairs.is_empty() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read(path)?;
    let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
    let mut cfg: Value = serde_json::from_slice(raw)?;
    let Some(arr) = cfg.get_mut("sites").and_then(Value::as_array_mut) else {
        return Ok(Vec::new());
    };
    let mut changed = Vec::new();
    for s in arr.iter_mut() {
        let Some(name) = s.get("name").and_then(Value::as_str).map(str::to_string) else {
            continue;
        };
        let host = base_host(s.get("base_url").and_then(Value::as_str).unwrap_or(""));
        if host.is_empty() {
            continue;
        }
        let Some((_, user, pwd)) = pairs.iter().find(|(h, _, _)| h == &host) else {
            continue;
        };
        if let Some(o) = s.as_object_mut() {
            o.insert("username".into(), Value::String(user.clone()));
            o.insert("password".into(), Value::String(pwd.clone()));
            changed.push(name);
        }
    }
    if changed.is_empty() {
        return Ok(changed);
    }
    let text = serde_json::to_vec_pretty(&cfg)?;
    let bak = path.with_extension(format!(
        "json.bak_rust_{}",
        chrono::Local::now().format("%Y%m%d_%H%M%S")
    ));
    let _ = std::fs::copy(path, &bak);
    gw_runtime::registry::atomic_write(path, &text)?;
    Ok(changed)
}

// ───────────────────────── 阶段 0 / 1 / R ─────────────────────────

/// 当日失败站：`day == today && !ok`。
fn failed_today(ctx: &Ctx, today: &str) -> BTreeMap<String, (String, f64, usize)> {
    let snap = ctx.checkin_state.snapshot();
    let mut out = BTreeMap::new();
    for (name, st) in &snap.sites {
        if st.day.as_str() == today && !st.ok {
            let accs = st.accounts.len();
            let bal = st.balance.unwrap_or(0.0);
            out.insert(name.clone(), (st.msg.clone(), bal, accs));
        }
    }
    out
}

/// 新站补签：配置里启用、但状态里还没有记录的站。
async fn check_new_sites(ctx: &Ctx, log: &mut Vec<String>) -> Vec<String> {
    let Ok(cfg) = ctx.checkin.load_config() else {
        return Vec::new();
    };
    let snap = ctx.checkin_state.snapshot();
    let mut new: Vec<String> = Vec::new();
    for s in &cfg.sites {
        if s.name.is_empty() || s.checkin_enabled == Some(false) || s.gateway_skip {
            continue;
        }
        let known = snap.sites.contains_key(&s.name) || snap.empty.contains(&s.name);
        if !known {
            new.push(s.name.clone());
        }
    }
    new.truncate(NEW_SITES_MAX);
    if !new.is_empty() {
        log.push(format!("[新站补签] {} 站", new.len()));
        let _ = crate::admin::run_checkin(ctx, false, true, &new, 2).await;
    }
    new
}

/// 阶段 0：对 `names` 强制重试一次，返回救活名单。
async fn stage0(ctx: &Ctx, names: &[String]) -> Vec<String> {
    if names.is_empty() {
        return Vec::new();
    }
    let _ = crate::admin::run_checkin(ctx, false, true, names, 3).await;
    let today = today();
    let snap = ctx.checkin_state.snapshot();
    names
        .iter()
        .filter(|n| snap.sites.get(*n).map(|s| s.done_on(&today)).unwrap_or(false))
        .cloned()
        .collect()
}

/// 阶段 1：真浏览器抢救（可选，脚本不在就跳过）。
async fn stage1(ctx: &Ctx, dir: &Path, names: &[String], log: &mut Vec<String>) -> Vec<String> {
    let script = dir.join(CDP_SCRIPT);
    if names.is_empty() || !script.exists() {
        return Vec::new();
    }
    let mut revived = Vec::new();
    let batch: Vec<String> = names.iter().take(STAGE1_CDP).cloned().collect();
    for n in &batch {
        let script2 = script.clone();
        let dir2 = dir.to_path_buf();
        let name = n.clone();
        let join = tokio::task::spawn_blocking(move || {
            let mut cmd = std::process::Command::new("python");
            cmd.arg("-X")
                .arg("utf8")
                .arg(&script2)
                .arg("--site")
                .arg(&name)
                .current_dir(&dir2)
                .stdin(std::process::Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            }
            cmd.output()
        });
        // 单站硬超时：卡死站最多浪费 3 分钟。超时后不再等它，
        // 子进程会随站点自身的内部超时退出（Python 侧自己有兜底）。
        match tokio::time::timeout(std::time::Duration::from_secs(CDP_SITE_TIMEOUT), join).await {
            Ok(Ok(Err(e))) => log.push(format!("[阶段1] {n} 启动浏览器失败：{e}")),
            Ok(Ok(Ok(o))) if !o.status.success() => {
                log.push(format!("[阶段1] {n} 浏览器退出码 {:?}", o.status.code()))
            }
            Err(_) => log.push(format!("[阶段1] {n} 超时 {}s，跳过", CDP_SITE_TIMEOUT)),
            _ => {}
        }
    }
    let today = today();
    let snap = ctx.checkin_state.snapshot();
    for n in &batch {
        if snap.sites.get(n).map(|s| s.done_on(&today)).unwrap_or(false) {
            revived.push(n.clone());
        }
    }
    revived
}

/// 阶段 R：凭据死站自动重新注册。
/// v0.2.521: deterministic balance ordering for rescue-register candidates.
/// Orders by balance descending, then accounts descending, then site name ascending.
fn rescue_balance_order(
    a: &(String, f64, usize),
    b: &(String, f64, usize),
) -> std::cmp::Ordering {
    b.1.total_cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0))
}

async fn stage_register(
    ctx: &Ctx,
    dir: &Path,
    st: &mut RescueState,
    failed: &BTreeMap<String, (String, f64, usize)>,
    cfg: AutoCfg,
    log: &mut Vec<String>,
) -> Vec<String> {
    let today = today();
    let mut cand: Vec<(String, f64, usize)> = failed
        .iter()
        .filter(|(n, (msg, _, _))| {
            is_cred_dead(msg) && st.sites.get(*n).map(|r| r.rt != today).unwrap_or(true)
        })
        .map(|(n, (_, bal, accs))| (n.clone(), *bal, *accs))
        .collect();
    if cand.is_empty() {
        return Vec::new();
    }
    // 预算有限：优先历史余额高、账号多的失败站，别把名额浪费在低价值站。
    // v0.2.521: tolerate NaN / Inf balances via `total_cmp` and fall back to the
    // fixed (accounts desc, name asc) tie-break so ordering stays deterministic.
    cand.sort_by(|a, b| rescue_balance_order(a, b));
    let used = load_reg_day(dir, &today);
    let left = v647_reg_left_budget(cfg.register_per_day, used) as usize;
    if left == 0 {
        log.push(format!(
            "[阶段R] 今日注册预算已用完（{}/{}）",
            used, cfg.register_per_day
        ));
        return Vec::new();
    }
    // 有 capmonster 打码额度时不再跳过 turnstile 站（与 Python 同口径）。
    let capmonster = read_json(&ctx.checkin.config_path)
        .and_then(|v| {
            v.get("capmonster_key")
                .and_then(Value::as_str)
                .map(|s| !s.trim().is_empty())
        })
        .unwrap_or(false);
    let mut skips = load_turnstile(dir);
    if capmonster {
        skips.clear();
    }
    let hosts: Vec<String> = cand
        .iter()
        .map(|(n, _, _)| n.clone())
        .filter(|n| {
            // 站点名未必等于 host：先按名字直接匹配，再按配置 base_url 归一到 host。
            let h = host_of_site(ctx, n);
            !skips.contains_key(&h) && !skips.contains_key(n)
        })
        .take(left)
        .collect();
    if hosts.is_empty() {
        log.push("[阶段R] 候选站全部在 turnstile 跳过表里".into());
        return Vec::new();
    }
    // 先预扣预算，跑挂了也不重来（防一天刷爆站方）。
    // v0.2.586: 单次计算，饱和加法防止畸形计数溢出。
    let used_after = v586_reg_day_after(used, hosts.len());
    save_reg_day(dir, &today, used_after);
    log.push(format!(
        "[阶段R] 注册 {} 站（今日 {}/{}）",
        hosts.len(),
        used_after,
        cfg.register_per_day
    ));

    let mut futs = Vec::new();
    for n in &hosts {
        let http = ctx.http.clone();
        let host = host_of_site(ctx, n);
        let site = n.clone();
        futs.push(async move {
            let o = register_site(&http, &host).await;
            (site, host, o)
        });
    }
    let mut outcomes: Vec<(String, String, RegOutcome)> = Vec::new();
    let mut buf = Vec::new();
    for f in futs {
        buf.push(f);
        if buf.len() >= REG_CONCURRENCY {
            let batch = std::mem::take(&mut buf);
            outcomes.extend(futures_util::future::join_all(batch).await);
        }
    }
    if !buf.is_empty() {
        outcomes.extend(futures_util::future::join_all(buf).await);
    }

    let mut ok_hosts = Vec::new();
    let mut pairs = Vec::new();
    for (site, host, o) in &outcomes {
        st.sites.entry(site.clone()).or_default().rt = today.clone();
        if o.turnstile {
            skips.insert(host.clone(), json!(now_secs()));
        }
        if !o.reg_ok {
            log.push(format!("[阶段R] {site} 失败：{}", clip(&o.msg, 120)));
            continue;
        }
        ok_hosts.push(host.clone());
        pairs.push((host.clone(), o.username.clone(), REG_PWD.to_string()));
        if !o.key.is_empty() {
            match upsert_group(ctx, host, &o.key, &o.username) {
                Ok(true) => log.push(format!("[阶段R] {site} 已并入网关账号表")),
                Ok(false) => log.push(format!("[阶段R] {site} key 为空，跳过并组")),
                Err(e) => log.push(format!("[阶段R] {site} 并组失败：{e}")),
            }
        }
    }
    save_turnstile(dir, &skips);
    if !pairs.is_empty() {
        match write_checkin_cred(&ctx.checkin.config_path, &pairs) {
            Ok(changed) if !changed.is_empty() => {
                log.push(format!("[阶段R] 签到配置已回写 {} 站", changed.len()));
                // 立刻用新账号强签一次，今日面板马上能看到。
                let _ = crate::admin::run_checkin(ctx, false, true, &changed, 4).await;
            }
            Ok(_) => {}
            Err(e) => log.push(format!("[阶段R] 回写签到配置失败：{e}")),
        }
    }
    ok_hosts
}

/// 站点名 → host（配置里查 `base_url`；查不到就把名字当 host 用）。
fn host_of_site(ctx: &Ctx, name: &str) -> String {
    if let Ok(cfg) = ctx.checkin.load_config() {
        if let Some(s) = cfg.sites.iter().find(|s| s.name == name) {
            let h = base_host(&s.base_url);
            if !h.is_empty() {
                return h;
            }
        }
    }
    name.to_ascii_lowercase()
}

/// key 续期：网关里「有用户名密码、但 key 空/失效」的组重跑 登录 → 建 key。
async fn renew_keys(ctx: &Ctx, cfg: AutoCfg, log: &mut Vec<String>) -> Vec<String> {
    if !cfg.renew_keys {
        return Vec::new();
    }
    let snap = ctx.registry.snapshot();
    let mut todo: Vec<(String, String, String, String)> = Vec::new();
    for idx in 0..snap.groups.len() {
        let Some(g) = snap.group_by_idx(idx) else {
            continue;
        };
        if !g.enabled {
            continue;
        }
        let host = base_host(g.cfg.base_url.as_deref().unwrap_or(""));
        if host.is_empty() {
            continue;
        }
        let gid = g.id.clone();
        for a in &g.cfg.accounts {
            let key_bad = a.key.trim().is_empty();
            if !key_bad {
                continue;
            }
            let Some(user) = a.username.as_deref().map(str::trim) else {
                continue;
            };
            let Some(pwd) = a.password.as_deref().map(str::trim) else {
                continue;
            };
            if user.is_empty() || pwd.is_empty() {
                continue;
            }
            todo.push((
                gid.clone(),
                host.clone(),
                user.to_string(),
                pwd.to_string(),
            ));
            break;
        }
        if todo.len() >= RENEW_MAX || todo.len() >= cfg.renew_per_day as usize {
            break;
        }
    }
    if todo.is_empty() {
        return Vec::new();
    }
    let mut done = Vec::new();
    for (gid, host, user, pwd) in todo {
        match login(&ctx.http, &host, &user, &pwd).await {
            Ok((tok, uid, _q)) => {
                let (_ck, key) = probe_and_key(&ctx.http, &host, &tok, uid.as_deref()).await;
                if key.is_empty() {
                    log.push(format!("[续期] {gid} 建 key 失败：{key}"));
                    continue;
                }
                match upsert_group(ctx, &host, &key, &user) {
                    Ok(_) => {
                        log.push(format!("[续期] {gid} 已换新 key"));
                        done.push(gid);
                    }
                    Err(e) => log.push(format!("[续期] {gid} 回写失败：{e}")),
                }
            }
            Err(e) => log.push(format!("[续期] {gid} 登录失败：{}", clip(&e, 120))),
        }
    }
    done
}

// ───────────────────────── 主流程 ─────────────────────────

/// 跑一轮自动抢救。返回值直接进面板（`summary` 字段）。
///
/// `skip` 非空表示本轮没做事，原因见值。
pub async fn rescue_once(ctx: &Ctx, manual: bool) -> Value {
    let cfg = auto_cfg(ctx);
    if !cfg.rescue && !manual {
        return json!({"skip": "rescue-disabled"});
    }
    let dir = ctx.config_dir();
    let today = today();
    let now = now_secs();
    // 23 点让路给每日全量轮，避免两轮同时打站方。
    if !manual && chrono::Local::now().format("%H").to_string() == "23" {
        return json!({"skip": "daily-round-window"});
    }
    if ctx
        .checkin
        .running
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return json!({"skip": "checkin-running"});
    }
    let mut log: Vec<String> = Vec::new();
    let out = rescue_inner(ctx, &dir, &today, now, cfg, &mut log).await;
    ctx.checkin
        .running
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let mut st = load_state(&dir);
    let mut summary = out.clone();
    if let Some(o) = summary.as_object_mut() {
        o.insert("log".into(), json!(log.iter().rev().take(60).rev().collect::<Vec<_>>()));
        o.insert("ts".into(), json!(now));
    }
    st.meta = Some(json!({"ts": now, "summary": out}));
    save_state(&dir, &st);
    summary
}

async fn rescue_inner(
    ctx: &Ctx,
    dir: &Path,
    today: &str,
    now: u64,
    cfg: AutoCfg,
    log: &mut Vec<String>,
) -> Value {
    check_new_sites(ctx, log).await;
    let failed = failed_today(ctx, today);
    if failed.is_empty() {
        return json!({"skip": "nothing-failed"});
    }
    let mut st = load_state(dir);
    // 跨天重置
    st.sites.retain(|_, r| r.day == today);
    for n in failed.keys() {
        let r = st.sites.entry(n.clone()).or_insert_with(|| SiteRescue {
            day: today.to_string(),
            ..Default::default()
        });
        r.day = today.to_string();
        let msg = &failed[n].0;
        if is_unfixable(msg) || r.att >= 1 {
            r.stage = 2;
        }
    }
    // 阶段 0
    let b0: Vec<String> = st
        .sites
        .iter()
        .filter(|(n, r)| failed.contains_key(*n) && r.stage == 0 && r.next <= now)
        .map(|(n, _)| n.clone())
        .take(STAGE0_MAX)
        .collect();
    let mut revived0 = Vec::new();
    if !b0.is_empty() {
        log.push(format!("[阶段0] 强制重试 {} 站", b0.len()));
        revived0 = stage0(ctx, &b0).await;
        for n in &b0 {
            let r = st.sites.entry(n.clone()).or_default();
            if revived0.contains(n) {
                r.stage = 2;
                r.revived = true;
            } else {
                r.att = r.att.saturating_add(1);
                r.next = stage0_next_retry(now, r.att);
                if r.att >= STAGE0_ATT {
                    r.stage = 1;
                }
            }
        }
        log.push(format!("[阶段0] 救活 {} 站", revived0.len()));
    }
    // 阶段 1
    let b1: Vec<String> = st
        .sites
        .iter()
        .filter(|(n, r)| {
            failed.contains_key(*n) && r.stage == 1 && r.next <= now && r.bt != today
        })
        .map(|(n, _)| n.clone())
        .take(STAGE1_MAX)
        .collect();
    let mut revived1 = Vec::new();
    if !b1.is_empty() {
        log.push(format!("[阶段1] 浏览器抢救 {} 站", b1.len()));
        revived1 = stage1(ctx, dir, &b1, log).await;
        for n in &b1 {
            let r = st.sites.entry(n.clone()).or_default();
            r.bt = today.to_string();
            r.stage = 2;
            if revived1.contains(n) {
                r.revived = true;
            }
        }
        log.push(format!("[阶段1] 救活 {} 站", revived1.len()));
    }
    // 阶段 R：独立于 0/1 进度，每站每天最多一次。
    let mut registered = Vec::new();
    if cfg.register {
        registered = stage_register(ctx, dir, &mut st, &failed, cfg, log).await;
    }
    // 续期
    let renewed = renew_keys(ctx, cfg, log).await;
    save_state(dir, &st);
    json!({
        "failed_total": failed.len(),
        "stage0": b0.len(),
        "revived0": revived0.len(),
        "stage1": b1.len(),
        "revived1": revived1.len(),
        "registered": registered.len(),
        "renewed": renewed.len(),
    })
}

/// 自动抢救循环：启动等 15 分钟（若上一轮在周期内则只等 60 秒），
/// 之后每 30 分钟一轮。全收敛时每 2 轮打一次心跳。
pub fn spawn_loop(ctx: Ctx) {
    tokio::spawn(async move {
        let dir = ctx.config_dir();
        let last = read_json(&dir.join(STATE_FILE))
            .and_then(|v| v.get("_meta").and_then(|m| m.get("ts")).and_then(Value::as_u64))
            .unwrap_or(0);
        let age = now_secs().saturating_sub(last);
        let wait = if last > 0 && age <= CYCLE_SECS {
            60
        } else {
            STARTUP_DELAY_SECS
        };
        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
        let mut idle_rounds = 0u32;
        loop {
            if auto_cfg(&ctx).rescue {
                let out = rescue_once(&ctx, false).await;
                if out.get("skip").is_some() {
                    idle_rounds += 1;
                    if idle_rounds % 2 == 0 {
                        tracing::info!(target: "gw_api", "自动抢救：{}", out);
                    }
                } else {
                    idle_rounds = 0;
                    tracing::info!(target: "gw_api", "自动抢救完成：{}", out);
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(CYCLE_SECS)).await;
        }
    });
}

/// 状态文件路径（供只读接口展示）。
pub fn state_path(dir: &Path) -> PathBuf {
    dir.join(STATE_FILE)
}

/// 上一轮摘要（`rescue_state.json` 的 `_meta`），供面板展示。
pub fn read_meta(dir: &Path) -> Value {
    read_json(&dir.join(STATE_FILE))
        .and_then(|v| v.get("_meta").cloned())
        .unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 用户名按python规则截断() {
        assert_eq!(username_for("www.example.com"), "r604gexamplecom");
        assert_eq!(
            username_for("a-very-long-hostname-that-exceeds.example.com").len(),
            20
        );
        assert!(username_for("api.x.y").starts_with("r604g"));
    }

    #[test]
    fn base_host_handles_uppercase_scheme_and_port() {
        assert_eq!(base_host("https://Example.COM:8443/x"), "example.com");
        assert_eq!(base_host("HTTPS://Example.COM/v1"), "example.com");
        assert_eq!(base_host("HTTP://API.Example.com:9000"), "api.example.com");
        assert_eq!(base_host("https://a.example.com/v1"), "a.example.com");
        assert_eq!(base_host("plain.example.com:8080/path"), "plain.example.com");
    }

    #[test]
    fn 永久死因命中即收敛() {
        assert!(is_unfixable("pw:凭据错"));
        assert!(is_unfixable("Turnstile 验证失败"));
        assert!(is_unfixable("404 page not found"));
        assert!(!is_unfixable("登录失败：密码错误"));
        assert!(is_cred_dead("登录失败：密码错误"));
        assert!(!is_cred_dead("网络超时"));
    }

    #[test]
    fn 预算文件跨天重置() {
        let dir = std::env::temp_dir().join(format!("gw_rescue_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let today = today();
        save_reg_day(&dir, &today, 7);
        assert_eq!(load_reg_day(&dir, &today), 7);
        assert_eq!(load_reg_day(&dir, "1999-01-01"), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn 状态往返保留字段() {
        let dir = std::env::temp_dir().join(format!("gw_rescue_st_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut st = RescueState::default();
        st.sites.insert(
            "x".into(),
            SiteRescue {
                day: "2026-01-01".into(),
                att: 2,
                stage: 1,
                ..Default::default()
            },
        );
        st.meta = Some(json!({"ts": 1}));
        save_state(&dir, &st);
        let back = load_state(&dir);
        assert_eq!(back.sites["x"].att, 2);
        assert_eq!(back.sites["x"].stage, 1);
        assert_eq!(back.meta.unwrap()["ts"], 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn 回写签到账号只动命中的站() {
        let dir = std::env::temp_dir().join(format!("gw_rescue_ck_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("checkin_config.json");
        let cfg = json!({"sites": [
            {"name": "a", "base_url": "https://a.example.com/v1"},
            {"name": "b", "base_url": "https://b.example.com"}
        ]});
        std::fs::write(&p, serde_json::to_vec(&cfg).unwrap()).unwrap();
        let changed = write_checkin_cred(
            &p,
            &[("a.example.com".into(), "u1".into(), "p1".into())],
        )
        .unwrap();
        assert_eq!(changed, vec!["a".to_string()]);
        let v: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(v["sites"][0]["username"], "u1");
        assert!(v["sites"][1].get("username").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.563：username_for 空白/大小写归一与空串退化守卫 ----------

    #[test]
    fn v563_username_for_trims_lowercases_and_guards_empty() {
        // 手算：防回归——已有正常输入结果不变。
        assert_eq!(username_for("www.example.com"), "r604gexamplecom");
        // 大写 + 首尾空白：trim 后 to_ascii_lowercase，再抽字母数字并去 www。
        assert_eq!(username_for("  WWW.Example.COM  "), "r604gexamplecom");
        // 非 www 前缀的大写主机：仅小写归一，不去前缀。
        assert_eq!(username_for("API.Example.COM"), "r604gapiexamplecom");
        // 退化守卫：空串 / 纯空白 / 纯符号 / 纯非 ASCII / 仅 www 都补 x，不会撞成空尾的 "r604g"。
        assert_eq!(username_for(""), "r604gx");
        assert_eq!(username_for("   "), "r604gx");
        assert_eq!(username_for("---"), "r604gx");
        assert_eq!(username_for("例子"), "r604gx");
        assert_eq!(username_for("www"), "r604gx");
        // 截断到 20 字符：r604g(5) + 15 位 = 20。
        assert_eq!(
            username_for("a-very-long-hostname-that-exceeds.example.com").len(),
            20
        );
    }

    #[test]
    fn v647_reg_left_budget_matches_inline_and_clamps_at_zero() {
        use super::v647_reg_left_budget;
        // 常规：20 - 0 = 20；20 - 7 = 13；20 - 20 = 0；超额 20 - 25 饱和到 0。
        assert_eq!(v647_reg_left_budget(20, 0), 20);
        assert_eq!(v647_reg_left_budget(20, 7), 13);
        assert_eq!(v647_reg_left_budget(20, 20), 0);
        assert_eq!(v647_reg_left_budget(20, 25), 0);
        assert_eq!(v647_reg_left_budget(500, 499), 1);
        assert_eq!(v647_reg_left_budget(1, 2), 0);
        assert_eq!(v647_reg_left_budget(0, 0), 0);
        assert_eq!(v647_reg_left_budget(0, 5), 0);
        // 极值：u64::MAX 预算与边界差 1。
        assert_eq!(
            v647_reg_left_budget(u64::MAX, 0),
            18_446_744_073_709_551_615
        );
        assert_eq!(v647_reg_left_budget(u64::MAX, u64::MAX), 0);
        assert_eq!(v647_reg_left_budget(u64::MAX, u64::MAX - 1), 1);
        assert_eq!(v647_reg_left_budget(u64::MAX, 1), u64::MAX - 1);
        // 逐项对照旧内联式。
        for per in [0u64, 1, 20, 500, u64::MAX] {
            for used in [0u64, 1, 7, 20, 25, u64::MAX - 1, u64::MAX] {
                assert_eq!(
                    v647_reg_left_budget(per, used),
                    per.saturating_sub(used),
                    "per={per} used={used}"
                );
            }
        }
    }
}

#[cfg(test)]
mod v0542_tests {
    use super::stage0_next_retry;

    #[test]
    fn v542_stage0_next_retry_saturates_instead_of_overflowing() {
        // 正常路径：1800 * att 累加，结果与旧写法逐位一致。
        assert_eq!(stage0_next_retry(1_000, 0), 1_000);
        assert_eq!(stage0_next_retry(1_000, 1), 2_800);
        assert_eq!(stage0_next_retry(1_000, 2), 4_600);
        assert_eq!(stage0_next_retry(1_795_615_137, 3), 1_795_620_537);
        // 接近 u64::MAX：饱和到 u64::MAX，不回绕到过去。
        assert_eq!(stage0_next_retry(u64::MAX - 100, 1), u64::MAX);
        assert_eq!(stage0_next_retry(u64::MAX, 0), u64::MAX);
        // att 取 u32::MAX：1800 * 4294967295 = 7_730_941_131_000，加 1 仍远小于 u64::MAX。
        assert_eq!(stage0_next_retry(1, u32::MAX), 7_730_941_131_001);
        assert_eq!(
            stage0_next_retry(u64::MAX - 7_730_941_131_000, u32::MAX),
            u64::MAX
        );
    }
}

#[cfg(test)]
mod v0521_tests {
    use super::{base_host, rescue_balance_order};

    #[test]
    fn rescue_balance_order_is_deterministic_with_non_finite_balances() {
        let mut rows = vec![
            ("b.example".to_string(), f64::NAN, 1usize),
            ("a.example".to_string(), 5.0, 2),
            ("c.example".to_string(), f64::INFINITY, 1),
            ("d.example".to_string(), 5.0, 2),
            ("e.example".to_string(), 5.0, 3),
            ("f.example".to_string(), 0.0, 9),
        ];
        rows.sort_by(|a, b| rescue_balance_order(a, b));
        let names: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
        // +Inf is the largest balance; equals finish by accounts desc then name asc;
        // NaN sorts at the finite end with total_cmp, never panics or scrambles.
        // total_cmp puts positive NaN above +Inf above finite values.
        let want: Vec<String> = [
            "b.example",
            "c.example",
            "e.example",
            "a.example",
            "d.example",
            "f.example",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(names, want);
        // Determinism: shuffling the input produces the same order.
        rows.reverse();
        rows.sort_by(|a, b| rescue_balance_order(a, b));
        let again: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
        assert_eq!(again, names);
    }
    // ---------- v0.2.554：base_host 剥 userinfo 并 trim ----------

    #[test]
    fn v554_base_host_strips_userinfo_and_trims() {
        // 带 userinfo 的 URL 取 @ 之后的 host，账号里的冒号不再被当成端口。
        assert_eq!(base_host("https://user:pass@api.example.com:8443/v1"), "api.example.com");
        assert_eq!(base_host("http://token@Example.COM/v1"), "example.com");
        assert_eq!(base_host("user:pw@plain.example.com:8080/x"), "plain.example.com");
        // 首尾空白同样被 trim。
        assert_eq!(base_host("  https://api.example.com/v1  "), "api.example.com");
        // 既有输入逐位不变。
        assert_eq!(base_host("https://Example.COM:8443/x"), "example.com");
        assert_eq!(base_host("plain.example.com:8080/path"), "plain.example.com");
    }
}

#[cfg(test)]
mod v0586_tests {
    use super::v586_reg_day_after;

    #[test]
    fn v586_reg_day_after_matches_inline_and_saturates_edges() {
        // 手算：used=0, added=3 → 3；used=7, added=5 → 12。
        assert_eq!(v586_reg_day_after(0, 3), 3);
        assert_eq!(v586_reg_day_after(7, 5), 12);
        // 空输入：added=0 原样返回 used。
        assert_eq!(v586_reg_day_after(42, 0), 42);
        assert_eq!(v586_reg_day_after(u64::MAX, 0), u64::MAX);
        assert_eq!(v586_reg_day_after(0, 0), 0);
        // 边界：u64::MAX - 3 + 3 = u64::MAX 不溢出。
        assert_eq!(v586_reg_day_after(u64::MAX - 3, 3), u64::MAX);
        // 差 1 字节：u64::MAX - 2 + 3 饱和到 u64::MAX。
        assert_eq!(v586_reg_day_after(u64::MAX - 2, 3), u64::MAX);
        // 畸形计数叠加 usize::MAX 饱和到 u64::MAX。
        assert_eq!(v586_reg_day_after(1, usize::MAX), u64::MAX);
        assert_eq!(v586_reg_day_after(u64::MAX, usize::MAX), u64::MAX);
    }
}
