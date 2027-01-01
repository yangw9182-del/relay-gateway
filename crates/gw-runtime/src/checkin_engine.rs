//! 签到引擎：`relay_checkin.py` 的 Rust 移植。
//!
//! 覆盖 Python 侧的网络与会话流程：
//! - 手写 Cookie 罐（`HttpPool` 的 reqwest 客户端没有 cookie_store）
//! - 登录（`token` / `newapi-user` / `cookie` / `reuse-cookie` 四种会话类型，
//!   `username` / `account` 两种字段 × 原始名 / `@qq.com` 后缀，pre_get 暖 cookie）
//! - 会话缓存 `sessions_cache/<key>.cookie`、refresh 换 token、cookie 校验
//! - 路由记忆 `_ck_route.json`、已验证代理表 `_ovs_proxies.json`、DNS fake-ip 判据
//! - `user_info` / `checkin`（含 奖励/签到/额度文案）/ `altcha_checkin`（SHA-256 PoW）/
//!   `logout`（404 记忆 7 天）/ `revoke-others`（同注册域站数 >= 5 才清会话槽）
//! - 失败重试链（换代理 → 直连 → 代理池）、懒解锁、签到后的余额核对、
//!   多账号合并、`newapi-jwt`、`xingya-checkin`
//!
//! 刻意不移植：curl_cffi TLS 指纹降级、CapMonster 打码、各种自定义站
//! （oauth / custom-* / vyceai 等），这些类型统一返回「非NewAPI系」。
//!
//! v0.2.593：`route_of` 的代理/直连成功率比较内联式
//! `p_ok as f64 / p_n.max(1).max(1) as f64` 抽成纯函数 `v593_route_ok_ratio` 并加退化守卫。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::checkin::{self, CheckinResult, CheckinSite, SiteAccount};
use crate::upstream::HttpPool;

const UA_WIN: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";
const UA_MAC: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Safari/605.1.15";
const UA_ALIVE: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0 Safari/537.36";
const UA_DEFAULT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
const UA_MOZ: &str = "Mozilla/5.0";

const LOGIN_TIMEOUT: u64 = 8;
const API_TIMEOUT: u64 = 10;
const ROUTE_TTL: u64 = 60;
const DNS_TTL: u64 = 1800;
const ROUTE_FLUSH_DIRTY: usize = 32;
const OVS_TTL: u64 = 900;

pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 文件戳 `(mtime 纳秒, 字节数)`，用于判断 `_ck_route.json` 是否被外部改过。
fn file_stamp(path: &std::path::Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let mt = meta.modified().ok()?;
    let ns = mt
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    Some((ns, meta.len()))
}

fn env_is(k: &str) -> bool {
    matches!(
        std::env::var(k).unwrap_or_default().trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "on" | "yes"
    )
}

fn trunc(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// 鉴权头名字（同 `checkin.rs::header_name`，此处独立一份避免暴露私有函数）。
pub(crate) fn hdr_name(v: Option<&Value>) -> String {
    const DEFAULT: &str = "New-Api-User";
    match v {
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() { DEFAULT.to_string() } else { t.to_string() }
        }
        Some(Value::Object(m)) => m
            .keys()
            .map(|k| k.trim())
            .find(|k| !k.is_empty())
            .unwrap_or(DEFAULT)
            .to_string(),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .find(|k| !k.is_empty())
            .unwrap_or(DEFAULT)
            .to_string(),
        _ => DEFAULT.to_string(),
    }
}

/// 站点宿主名（小写，不带端口）。
fn host_of(base: &str) -> String {
    let b = base.trim();
    let after = match b.find("://") {
        Some(i) => &b[i + 3..],
        None => b,
    };
    let host = after.split('/').next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = if host.starts_with('[') {
        host.split(']').next().map(|h| format!("{h}]")).unwrap_or_default()
    } else {
        host.split(':').next().unwrap_or("").to_string()
    };
    // v0.2.562：FQDN 末尾的点（`example.com.`）与 `example.com` 是同一宿主，统一去掉；
    // 无尾点的正常主机名逐字节不变。
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

/// 注册域：去掉协议与端口后取最后两段。
fn site_reg(base: &str) -> String {
    let h = host_of(base);
    let labels: Vec<&str> = h.split('.').filter(|x| !x.is_empty()).collect();
    if labels.len() >= 2 {
        format!("{}.{}", labels[labels.len() - 2], labels[labels.len() - 1])
    } else {
        h
    }
}

/// Python `_http_proxy`：socks/空 → None；否则返回可交给 reqwest 的 `http://ip:port`。
fn http_proxy(p: Option<&str>) -> Option<String> {
    // v0.2.566：先剥一个前导 UTF-8 BOM（配置粘贴常见），并丢弃 scheme 后空/纯空白 host 的退化值；
    // 常规有限输入（无 BOM、含主机）逐字节保持旧结果。
    let raw = p?;
    let p = raw.strip_prefix('\u{feff}').unwrap_or(raw).trim();
    if p.is_empty() {
        return None;
    }
    if p.contains("://") {
        if p.to_ascii_lowercase().starts_with("socks") {
            return None;
        }
        let bare = p.split_once("://").map(|x| x.1).unwrap_or("");
        if bare.trim().is_empty() {
            None
        } else {
            Some(format!("http://{bare}"))
        }
    } else {
        Some(format!("http://{p}"))
    }
}

/// 会话缓存文件名里的 key（保留 Unicode 字母数字与 `_ . - @`）。
fn cache_key(name: &str, username: &str) -> String {
    format!("{name}.{username}")
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '_' | '.' | '-' | '@') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// ALTCHA PoW：找最小的 `n`（0..=maxn）使 `sha256(salt + n)` 的十六进制等于 `target`。
fn altcha_solve(salt: &str, target: &str, maxn: u64) -> Option<u64> {
    let mut h = Sha256::new();
    for i in 0..=maxn {
        h.update(salt.as_bytes());
        h.update(i.to_string().as_bytes());
        let out = h.finalize_reset();
        let hex: String = out.iter().map(|b| format!("{b:02x}")).collect();
        if hex == target {
            return Some(i);
        }
    }
    None
}

pub(crate) type Jar = Vec<(String, String)>;

fn jar_absorb(jar: &mut Jar, set_cookies: &[(String, String)]) {
    for sc in set_cookies {
        let kv = sc.0.split(';').next().unwrap_or("").trim();
        if kv.is_empty() {
            continue;
        }
        let Some((nm, val)) = kv.split_once('=') else {
            continue;
        };
        let nm = nm.trim();
        if nm.is_empty() {
            continue;
        }
        if let Some(slot) = jar.iter_mut().find(|(k, _)| k == nm) {
            slot.1 = val.trim().to_string();
        } else {
            jar.push((nm.to_string(), val.trim().to_string()));
        }
    }
}

fn jar_merge_cookie_str(ck: &str, set_cookies: &[(String, String)]) -> String {
    let mut parts: Vec<String> = ck
        .split("; ")
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(String::from)
        .collect();
    for sc in set_cookies {
        let kv = sc.0.split(';').next().unwrap_or("").trim();
        if kv.is_empty() {
            continue;
        }
        let Some((nm, _)) = kv.split_once('=') else {
            continue;
        };
        let nm = nm.trim();
        let prefix = format!("{nm}=");
        parts.retain(|p| !p.starts_with(&prefix));
        parts.push(kv.to_string());
    }
    parts.join("; ")
}

fn jar_str(jar: &Jar) -> String {
    jar.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ")
}

/// `altcha_checkin` 里的 `_post`：始终 POST + JSON，失败返回 `(0, {_err})`。
#[allow(clippy::too_many_arguments)]
async fn altcha_post(
    http: &HttpPool,
    base: &str,
    proxy: Option<&str>,
    path: &str,
    body: Option<&Value>,
    extra: &[(String, String)],
    token: Option<&str>,
    net: &mut Net,
) -> (u16, Value) {
    let url = format!("{}{}", base.trim_end_matches('/'), path);
    let client = http.client(http_proxy(proxy).as_deref());
    let mut rb = client
        .post(&url)
        .timeout(Duration::from_secs(API_TIMEOUT))
        .header("Content-Type", "application/json")
        .header("User-Agent", UA_DEFAULT);
    if let Some(t) = token.filter(|t| !t.is_empty()) {
        rb = rb.header("Authorization", format!("Bearer {t}"));
    }
    for (k, v) in extra {
        if !k.is_empty() {
            rb = rb.header(k.as_str(), v.as_str());
        }
    }
    if let Some(b) = body {
        rb = rb.body(serde_json::to_vec(b).unwrap_or_default());
    }
    match rb.send().await {
        Ok(resp) => {
            let st = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            (st, serde_json::from_str::<Value>(&text).unwrap_or_else(|_| json!({})))
        }
        Err(e) => {
            net.net_fail = true;
            (0, json!({"_err": trunc(&format!("{e}"), 150)}))
        }
    }
}

/// `newapi_jwt_run` 的请求：UA_WIN + JSON，可选 Bearer 与 New-Api-User。
async fn req_jwt(
    client: &reqwest::Client,
    base: &str,
    path: &str,
    data: Option<&Value>,
    token: Option<&str>,
    uid: &str,
) -> (u16, String) {
    let url = format!("{base}{path}");
    let method = if data.is_some() { reqwest::Method::POST } else { reqwest::Method::GET };
    let mut rb = client
        .request(method, &url)
        .timeout(Duration::from_secs(20))
        .header("User-Agent", UA_WIN)
        .header("Content-Type", "application/json");
    if let Some(t) = token.filter(|t| !t.is_empty()) {
        rb = rb.header("Authorization", format!("Bearer {t}"));
        if !uid.is_empty() {
            rb = rb.header("New-Api-User", uid);
        }
    }
    if let Some(d) = data {
        rb = rb.body(serde_json::to_vec(d).unwrap_or_default());
    }
    match rb.send().await {
        Ok(r) => {
            let st = r.status().as_u16();
            let text = r.text().await.unwrap_or_default();
            (st, text)
        }
        Err(e) => (0u16, trunc(&e.to_string(), 120)),
    }
}

/// `xingya_checkin_run` 的请求：直接连接，最多 3 次，间隔 3 秒。
async fn xingya_call(
    client: &reqwest::Client,
    base: &str,
    path: &str,
    body: Option<Value>,
    method: Option<&str>,
    hdr: &[(String, String)],
    t: u64,
) -> (u16, String) {
    let mut last: (u16, String) = (0, String::new());
    let m = method.unwrap_or(if body.is_some() { "POST" } else { "GET" });
    let meth = reqwest::Method::from_bytes(m.as_bytes()).unwrap_or(reqwest::Method::GET);
    for attempt in 0..3 {
        let url = format!("{base}{path}");
        let mut rb = client
            .request(meth.clone(), &url)
            .timeout(Duration::from_secs(t))
            .header("Content-Type", "application/json")
            .header("User-Agent", UA_WIN);
        for (k, v) in hdr {
            rb = rb.header(k.as_str(), v.as_str());
        }
        if let Some(b) = &body {
            rb = rb.body(serde_json::to_vec(b).unwrap_or_default());
        }
        match rb.send().await {
            Ok(r) => {
                let st = r.status().as_u16();
                let text = r.text().await.unwrap_or_default();
                return (st, text);
            }
            Err(e) => {
                last = (0, format!("RequestException:{}", trunc(&e.to_string(), 60)));
                if attempt < 2 {
                    tokio::time::sleep(Duration::from_secs(3)).await;
                }
            }
        }
    }
    last
}

/// 每站网络副状态（对应 Python 线程本地 `_tls.net_fail` / `_tls.why`）。
#[derive(Debug, Clone, Default)]
pub(crate) struct Net {
    pub why: String,
    pub net_fail: bool,
}

impl Net {
    fn note_why(&mut self, x: &str) {
        let x = x.trim();
        if self.why.trim().is_empty() && !x.is_empty() {
            self.why = trunc(x, 100);
        }
    }

    fn fail_msg(&self, tag: &str) -> String {
        let head = if tag.is_empty() {
            "登录失败".to_string()
        } else {
            format!("登录失败({tag})")
        };
        let why = self.why.trim();
        if why.is_empty() {
            head
        } else {
            format!("{head}({})", trunc(why, 100))
        }
    }
}

fn secs_f64(v: &Value) -> Option<f64> {
    // v0.2.522：`inf`/`NaN`/溢出数字串解析为非有限值后，`as i64` 会饱和成 i64::MAX，
    // 污染路由计数与额度判断；非有限值统一视为缺失（调用方按 0 兜底，正常有限值不变）。
    let parsed = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    };
    parsed.filter(|f| f.is_finite())
}

/// v0.2.580：路由计数 `d_n` / `d_ok` / `p_n` / `p_ok` 与磁盘 `ts` 的 u64 读取。
/// 常规非负有限值（JSON 数字或数字字符串）与旧写法 `secs_f64(...).unwrap_or(0.0) as u64` 逐位一致
/// （截断取整，如 100.9 → 100）；缺失 / 非有限 / 负数 / 超出 u64 上限一律返回 0
/// （旧写法对负数与 NaN 虽也是 0，但显式守卫后不依赖 float→int 转换语义，也不 panic）。
fn v580_secs_to_u64(v: Option<&Value>) -> u64 {
    match v.and_then(secs_f64) {
        Some(f) if f > 0.0 && f < (u64::MAX as f64) => f as u64,
        _ => 0,
    }
}

/// 路由计数 `+1`：读取旧值（缺失/非有限按 0）后饱和加一。
///
/// v0.2.542：旧写法 `... as i64 + 1` 在旧值已是 `i64::MAX`（例如外部把 `d_n`
/// 写成 `9223372036854775807` 或更大数值）时会溢出 panic / 回绕成负数；
/// 正常数值下截断口径与结果逐位不变。
fn route_counter_next(v: Option<&Value>) -> i64 {
    (v.and_then(secs_f64).unwrap_or(0.0) as i64).saturating_add(1)
}

/// v0.2.593：`route_of` 里代理/直连成功率比较的内联式
/// `ok as f64 / n.max(1).max(1) as f64` 抽成纯函数并加退化守卫。
/// 常规非负有限输入逐位一致；`n <= 0` 时按 `n = 1`（旧写法 `max(1)` 同口径），
/// 负的 `ok`（异常外部数据）按 0 计，结果永不为 NaN / 负 / 超过有限值。
/// 唯一与旧写法的差别在 `n == i64::MIN`：旧写法 `max(1)` 也是 1，所以这里
/// 统一 `n.max(1) as f64`。极大 `ok`/`n` 转 f64 饱和但不 panic。
fn v593_route_ok_ratio(ok: i64, n: i64) -> f64 {
    let ok = ok.max(0) as f64;
    let denom = n.max(1) as f64;
    let r = ok / denom;
    if r.is_finite() {
        r
    } else {
        0.0
    }
}

/// v0.2.652：DNS fake-ip 判定 `ip.starts_with("198.18.") || ip.starts_with("198.19.")`
/// 抽成纯函数（区分大小写的前缀匹配；非 IP 文本如 `"198.18."` 本身同样命中，逐位一致）。
pub fn v652_fakeip_prefix(ip: &str) -> bool {
    ip.starts_with("198.18.") || ip.starts_with("198.19.")
}

fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// 登录后的会话形态。
#[derive(Debug, Clone)]
pub(crate) enum Session {
    Token(String),
    NewApiUser { uid: String, jar: Jar, hdr: String },
    Cookie { uid: String, jar: Jar, hdr: String },
    ReuseCookie { ck: String, uid: String, token: String, hdr: String },
}

/// 从 JWT 第二段取 `sub`（字符串化）。
fn jwt_sub(token: &str) -> Option<String> {
    let part = token.split('.').nth(1)?;
    let mut padded = part.to_string();
    while padded.len() % 4 != 0 {
        padded.push('=');
    }
    let raw = base64::engine::general_purpose::URL_SAFE
        .decode(padded.as_bytes())
        .ok()?;
    let v: Value = serde_json::from_slice(&raw).ok()?;
    match v.get("sub") {
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn show_num(v: f64) -> String {
    // v0.2.523：非有限值（NaN/±Inf）旧写法会直接拼出 "NaN"/"inf" 进入用户可见文案；
    // 统一按 0 展示。有限值（含极大有限值）保持原有取整/小数格式逐字节不变。
    if !v.is_finite() {
        return "0".to_string();
    }
    if (v.fract()).abs() < 1e-9 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

#[derive(Debug, Default)]
struct RouteState {
    data: Map<String, Value>,
    loaded_at: u64,
    dirty: usize,
    dns: HashMap<String, (bool, u64)>,
    disk_stamp: Option<(u64, u64)>,
}

/// 一轮签到共享的引擎上下文（可克隆，内部共享状态）。
#[derive(Clone)]
pub struct EngineCtx {
    inner: Arc<EngineInner>,
}

struct EngineInner {
    root: PathBuf,
    http: Arc<HttpPool>,
    route: Mutex<RouteState>,
    /// `_ovs_proxies.json` 缓存：`(时刻, 列表)`；克隆 Arc，不复制 Vec。
    ovs: Mutex<Option<(u64, Arc<Vec<String>>)>>,
    ovs_cur: AtomicUsize,
    logout_absent: Mutex<HashMap<String, u64>>,
    fanout: HashMap<String, usize>,
    web_origins: HashMap<String, String>,
    /// `CK_DIRECT_FIRST` 默认值（启动时读一次，避免每站查一次环境变量）。
    direct_first: bool,
    /// `sessions_cache/` 是否已建过（避免每次存会话都 mkdir）。
    sess_dir_ready: std::sync::atomic::AtomicBool,
}

impl EngineCtx {
    /// 用配置目录和站点表构建引擎上下文（fanout / web_origin 一次性预计算）。
    pub fn new(root: PathBuf, http: Arc<HttpPool>, sites: &[CheckinSite]) -> Self {
        let mut fanout: HashMap<String, usize> = HashMap::new();
        let mut web_origins: HashMap<String, String> = HashMap::new();
        for s in sites {
            if s.checkin_enabled == Some(false) || s.gateway_skip {
                continue;
            }
            let base = s.base_url.trim();
            if base.is_empty() {
                continue;
            }
            *fanout.entry(site_reg(base)).or_insert(0) += 1;
            let b = base.trim_end_matches('/');
            if let Some(o) = s.web_origin.as_deref().map(str::trim).filter(|o| !o.is_empty()) {
                web_origins.entry(b.to_string()).or_insert_with(|| o.to_string());
            }
        }
        let direct_first = std::env::var("CK_DIRECT_FIRST")
            .map(|v| v.trim() != "0")
            .unwrap_or(true);
        Self {
            inner: Arc::new(EngineInner {
                root,
                http,
                route: Mutex::new(RouteState::default()),
                ovs: Mutex::new(None),
                ovs_cur: AtomicUsize::new(0),
                logout_absent: Mutex::new(HashMap::new()),
                fanout,
                web_origins,
                direct_first,
                sess_dir_ready: std::sync::atomic::AtomicBool::new(false),
            }),
        }
    }

    fn route_path(&self) -> PathBuf {
        self.inner.root.join("_ck_route.json")
    }

    /// 确保路由表已加载（60s TTL；文件戳变了也会重载）。
    ///
    /// 不再返回整张表的拷贝：`_ck_route.json` 有 5500+ 条，原先每站 `route_of`
    /// 都把整张 `Map<String, Value>` 深拷贝一份（7000 站一轮 ≈ 复制 4 万条对象）。
    fn route_ensure_loaded(&self) {
        let now = now_secs();
        let path = self.route_path();
        let disk_now = file_stamp(&path);
        {
            let g = self.inner.route.lock();
            if g.loaded_at != 0
                && now.saturating_sub(g.loaded_at) < ROUTE_TTL
                && (g.dirty > 0 || g.disk_stamp == disk_now)
            {
                return;
            }
        }
        let disk = std::fs::read(&path)
            .ok()
            .and_then(|raw| {
                let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
                serde_json::from_slice::<Value>(raw).ok()
            })
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        let mut g = self.inner.route.lock();
        // 内存里还没刷盘的条目优先保留；其余以磁盘为准
        let mut merged = disk;
        for (k, v) in g.data.iter() {
            let keep_mem = g.dirty > 0 || !merged.contains_key(k);
            if keep_mem {
                merged.insert(k.clone(), v.clone());
            }
        }
        g.data = merged;
        g.loaded_at = now;
        g.disk_stamp = disk_now;
    }

    fn dns_fakeip(&self, host: &str) -> bool {
        let host = host.trim().to_ascii_lowercase();
        if host.is_empty() {
            return false;
        }
        let now = now_secs();
        {
            let g = self.inner.route.lock();
            if let Some((v, ts)) = g.dns.get(&host) {
                if now.saturating_sub(*ts) < DNS_TTL {
                    return *v;
                }
            }
        }
        let is_fake = std::net::ToSocketAddrs::to_socket_addrs(&format!("{host}:80"))
            .ok()
            .and_then(|mut it| it.next())
            .map(|a| {
                let ip = a.ip().to_string();
                // v0.2.652：fake-ip 前缀判定改走纯函数 v652_fakeip_prefix。
                v652_fakeip_prefix(&ip)
            })
            .unwrap_or(false);
        self.inner.route.lock().dns.insert(host, (is_fake, now));
        is_fake
    }

    /// 异步预热 DNS fake-ip 判定：原实现是同步 `ToSocketAddrs`，在 tokio worker
    /// 线程上解析 DNS 会卡住整个 runtime（慢 DNS 时同线程上的其它站请求全停）。
    /// 结果写进同一张 `dns` 缓存，`route_of` 里的同步 `dns_fakeip` 直接命中。
    async fn prewarm_dns(&self, base: &str) {
        let host = host_of(base);
        if host.is_empty() {
            return;
        }
        let now = now_secs();
        {
            let g = self.inner.route.lock();
            if let Some((_, ts)) = g.dns.get(&host) {
                if now.saturating_sub(*ts) < DNS_TTL {
                    return;
                }
            }
        }
        let is_fake = match tokio::time::timeout(
            Duration::from_secs(5),
            tokio::net::lookup_host((host.as_str(), 80u16)),
        )
        .await
        {
            Ok(Ok(mut it)) => it
                .next()
                .map(|a| {
                    let ip = a.ip().to_string();
                    // v0.2.652：fake-ip 前缀判定改走纯函数 v652_fakeip_prefix。
                    v652_fakeip_prefix(&ip)
                })
                .unwrap_or(false),
            _ => false,
        };
        self.inner.route.lock().dns.insert(host, (is_fake, now));
    }

    /// 该站优先走哪条路：`Some("proxy")` / `Some("direct")` / `None`（无记录）。
    /// v0.2.593：成功率口径见 `v593_route_ok_ratio`。
    pub fn route_of(&self, name: &str, base: Option<&str>) -> Option<&'static str> {
        self.route_ensure_loaded();
        {
            let g = self.inner.route.lock();
            if let Some(e) = g.data.get(name).and_then(Value::as_object) {
                let d_n = e.get("d_n").and_then(secs_f64).unwrap_or(0.0) as i64;
                let p_n = e.get("p_n").and_then(secs_f64).unwrap_or(0.0) as i64;
                if d_n != 0 || p_n != 0 {
                    let d_ok = e.get("d_ok").and_then(secs_f64).unwrap_or(0.0) as i64;
                    let p_ok = e.get("p_ok").and_then(secs_f64).unwrap_or(0.0) as i64;
                    if p_ok > 0 && d_ok == 0 {
                        return Some("proxy");
                    }
                    if d_ok > 0 && p_ok == 0 {
                        return Some("direct");
                    }
                    if d_ok != 0 || p_ok != 0 {
                        // v0.2.593：成功率比较改走 v593_route_ok_ratio（常规非负输入与旧内联式逐位一致）。
                        let pr = v593_route_ok_ratio(p_ok, p_n);
                        let dr = v593_route_ok_ratio(d_ok, d_n);
                        return Some(if pr > dr { "proxy" } else { "direct" });
                    }
                    if d_n != p_n {
                        return Some(if p_n < d_n { "proxy" } else { "direct" });
                    }
                }
                if let Some(mode) = e.get("mode").and_then(Value::as_str) {
                    if mode == "proxy" || mode == "direct" {
                        let okn = e.get("ok_n").and_then(secs_f64).unwrap_or(0.0) as i64;
                        let fn_ = e.get("fail_n").and_then(secs_f64).unwrap_or(0.0) as i64;
                        let mut mode = mode;
                        if fn_ > okn {
                            mode = if mode == "proxy" { "direct" } else { "proxy" };
                        }
                        return Some(if mode == "proxy" { "proxy" } else { "direct" });
                    }
                }
            }
        }
        if let Some(b) = base {
            if self.dns_fakeip(&host_of(b)) {
                return Some("proxy");
            }
        }
        None
    }

    /// 路由记录里的代理（需在已验证代理表里）。
    fn route_proxy_of(&self, name: &str) -> Option<String> {
        self.route_ensure_loaded();
        let px = {
            let g = self.inner.route.lock();
            let e = g.data.get(name).and_then(Value::as_object)?;
            let px = e.get("proxy").map(value_text).unwrap_or_default();
            px.trim().to_string()
        };
        if px.is_empty() || !px.contains(':') {
            return None;
        }
        let live = self.ovs_shared();
        if !live.is_empty() && !live.iter().any(|x| x == &px) {
            let alt = if px.contains("://") { px.clone() } else { format!("http://{px}") };
            if !live.iter().any(|x| x == &alt) {
                return None;
            }
            return Some(alt);
        }
        Some(px)
    }

    /// v0.2.544：路由表超限裁剪的纯函数（可单测）。保留最多 3500 条：
    /// - 首次按 ts 升序淘汰最旧的；ts 相同按 key 升序固定次序（确定性，不依赖 HashMap 迭代顺序）；
    /// - **显式排除本次刚写入的 `keep`** —— 时钟回拨时它的 ts 可能反而最旧，
    ///   但刚记下的路由成败绝不能被裁掉。
    /// 返回实际删除的条数。
    fn trim_route_data(data: &mut Map<String, Value>, keep: &str) -> usize {
        if data.len() <= 3500 {
            return 0;
        }
        let mut pairs: Vec<(String, u64)> = data
            .iter()
            .filter(|(k, _)| k.as_str() != keep)
            // v0.2.580：磁盘 ts 读取改走 v580_secs_to_u64（常规非负有限值逐位不变，负数/非有限/越界归 0）。
            .map(|(k, v)| (k.clone(), v580_secs_to_u64(v.get("ts"))))
            .collect();
        pairs.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        // 把总条数从 `data.len()` 压到 3500。keep 在 data 里，候选数 = data.len()-1，
        // 最多删到只剩 keep 为止（take 自动截断），故不会删掉 keep。
        let drop_n = v658_route_drop_count(data.len());
        let mut removed = 0usize;
        for (k, _) in pairs.into_iter().take(drop_n) {
            if data.remove(&k).is_some() {
                removed += 1;
            }
        }
        removed
    }

    /// 记一条路由成败（dirty 达阈值就刷盘）。
    pub(crate) fn route_note(&self, name: &str, mode: &str, ok: bool, proxy: Option<&str>) {
        if mode != "direct" && mode != "proxy" {
            return;
        }
        let now = now_secs();
        self.route_ensure_loaded();
        let should_flush;
        {
            let mut g = self.inner.route.lock();
            if !matches!(g.data.get(name), Some(Value::Object(_))) {
                g.data.insert(name.to_string(), Value::Object(Map::new()));
            }
            let Some(e) = g.data.get_mut(name).and_then(Value::as_object_mut) else {
                return;
            };
            let (len_key, ok_key) = if mode == "direct" { ("d_n", "d_ok") } else { ("p_n", "p_ok") };
            let n = route_counter_next(e.get(len_key));
            e.insert(len_key.into(), json!(n));
            if ok {
                let n_ok = route_counter_next(e.get(ok_key));
                e.insert(ok_key.into(), json!(n_ok));
            }
            let prev = e.get("mode").and_then(Value::as_str).unwrap_or("").to_string();
            let prev_same = prev == mode;
            if ok {
                let ok_n = if prev_same {
                    route_counter_next(e.get("ok_n"))
                } else {
                    1
                };
                e.insert("mode".into(), json!(mode));
                e.insert("fail_n".into(), json!(0));
                e.insert("ok_n".into(), json!(ok_n));
            }
            match proxy {
                Some(p) if !p.is_empty() => {
                    e.insert("proxy".into(), json!(p));
                }
                _ => {
                    if prev_same {
                        let f = route_counter_next(e.get("fail_n"));
                        e.insert("fail_n".into(), json!(f));
                    }
                }
            }
            e.insert("ts".into(), json!(now));
            g.dirty += 1;
            should_flush = g.dirty >= ROUTE_FLUSH_DIRTY;
            // 条数太多时也别无限增长
            if g.data.len() > 4000 && !should_flush {
                let trimmed = Self::trim_route_data(&mut g.data, name);
                if trimmed > 0 {
                    g.dirty += 1;
                }
            }
        }
        if should_flush {
            self.route_flush();
        }
    }

    fn route_flush(&self) {
        self.route_ensure_loaded();
        let mut g = self.inner.route.lock();
        let dirty = g.dirty;
        g.dirty = 0;
        if dirty == 0 && g.data.is_empty() {
            return;
        }
        let path = self.route_path();
        let disk_now = file_stamp(&path);
        // 磁盘被外部改过才读盘合并（按 ts 新旧）；没改过时内存表就是最新，
        // 直接序列化写盘 —— 原来每次刷盘都整份 clone 内存表再读盘解析一遍。
        if disk_now.is_some() && disk_now != g.disk_stamp {
            let disk = std::fs::read(&path)
                .ok()
                .and_then(|raw| {
                    let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
                    serde_json::from_slice::<Value>(raw).ok()
                })
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();
            for (k, v) in disk {
                match g.data.get(&k) {
                    None => {
                        g.data.insert(k, v);
                    }
                    Some(mem) => {
                        // v0.2.580：ts 比较值改走 v580_secs_to_u64（常规值逐位不变）。
                        let old_ts = v580_secs_to_u64(v.get("ts"));
                        let new_ts = v580_secs_to_u64(mem.get("ts"));
                        if old_ts > new_ts {
                            g.data.insert(k, v);
                        }
                    }
                }
            }
        }
        if let Ok(bytes) = serde_json::to_vec(&g.data) {
            let _ = crate::registry::atomic_write(&path, &bytes);
            g.disk_stamp = file_stamp(&path);
        }
    }

    /// 已验证代理表 `_ovs_proxies.json`（900s 缓存，共享 Arc）。
    fn ovs_shared(&self) -> Arc<Vec<String>> {
        let now = now_secs();
        {
            let g = self.inner.ovs.lock();
            if let Some((ts, list)) = g.as_ref() {
                if now.saturating_sub(*ts) < OVS_TTL {
                    return list.clone();
                }
            }
        }
        let mut out: Vec<String> = Vec::new();
        let push = |p: &str, out: &mut Vec<String>| {
            let p = p.trim();
            if p.is_empty() {
                return;
            }
            let bare = p.split_once("://").map(|x| x.1).unwrap_or(p).trim().to_string();
            if !bare.is_empty() && !out.contains(&bare) {
                out.push(bare);
            }
        };
        if let Some(raw) = std::fs::read(self.inner.root.join("_ovs_proxies.json")).ok() {
            let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
            match serde_json::from_slice::<Value>(raw) {
                Ok(Value::Array(items)) => {
                    for it in items {
                        let p = match &it {
                            Value::Object(m) => m.get("proxy").map(value_text).unwrap_or_default(),
                            Value::String(s) => s.clone(),
                            _ => String::new(),
                        };
                        push(&p, &mut out);
                    }
                }
                Ok(Value::Object(m)) => {
                    if let Some(Value::Array(items)) = m.get("proxies") {
                        for it in items {
                            let p = match it {
                                Value::Object(mm) => mm.get("proxy").map(value_text).unwrap_or_default(),
                                Value::String(s) => s.clone(),
                                _ => String::new(),
                            };
                            push(&p, &mut out);
                        }
                    }
                }
                _ => {}
            }
        }
        let arc = Arc::new(out);
        *self.inner.ovs.lock() = Some((now, arc.clone()));
        arc
    }

    /// 兼容旧调用/测试：返回一份列表拷贝。
    #[cfg_attr(not(test), allow(dead_code))]
    fn ovs_list(&self) -> Vec<String> {
        (*self.ovs_shared()).clone()
    }

    /// 从已验证代理表轮询选一个；`allow_direct == None` 时按 `CK_DIRECT_FIRST`。
    fn pick_proxy(&self, exclude: &[String], allow_direct: Option<bool>) -> Option<String> {
        let allow_direct = allow_direct.unwrap_or(self.inner.direct_first);
        if allow_direct {
            return None;
        }
        let lst = self.ovs_shared();
        if lst.is_empty() {
            return None;
        }
        let ex_hosts: Vec<String> = exclude
            .iter()
            .filter(|x| !x.trim().is_empty())
            .map(|x| {
                let t = x.trim();
                let t = t.split_once("://").map(|y| y.1).unwrap_or(t);
                t.split(':').next().unwrap_or("").to_string()
            })
            .collect();
        let cand: Vec<&String> = if ex_hosts.is_empty() {
            lst.iter().collect()
        } else {
            let filtered: Vec<&String> = lst
                .iter()
                .filter(|x| {
                    let h = x.split(':').next().unwrap_or("");
                    !ex_hosts.iter().any(|e| e == h)
                })
                .collect();
            if filtered.is_empty() { lst.iter().collect() } else { filtered }
        };
        let i = self.inner.ovs_cur.fetch_add(1, Ordering::Relaxed);
        Some(cand[i % cand.len()].clone())
    }

    // ---- 会话缓存 ----

    fn sess_dir(&self) -> PathBuf {
        self.inner.root.join("sessions_cache")
    }

    fn sess_save(&self, key: &str, ck: &str, uid: &str) {
        if ck.trim().is_empty() {
            return;
        }
        let dir = self.sess_dir();
        if !self.inner.sess_dir_ready.swap(true, Ordering::Relaxed) {
            let _ = std::fs::create_dir_all(&dir);
        }
        let body = json!({"ck": ck, "uid": uid, "saved": now_secs()});
        let bytes = serde_json::to_vec(&body).unwrap_or_default();
        let _ = crate::registry::atomic_write(&dir.join(format!("{key}.cookie")), &bytes);
    }

    fn sess_load(&self, key: &str) -> (String, String) {
        let p = self.sess_dir().join(format!("{key}.cookie"));
        let Some(v) = checkin::read_json_loose(&p) else {
            return (String::new(), String::new());
        };
        let ck = v.get("ck").map(value_text).unwrap_or_default();
        let uid = v.get("uid").map(value_text).unwrap_or_default();
        (ck, uid)
    }

    // ---- 通用请求 ----

    /// `_req`：通用 JSON 请求，返回 `(状态码, JSON)`；传输层错误得到 `(0, {_err})`。
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn req(
        &self,
        base: &str,
        path: &str,
        body: Option<&Value>,
        token: Option<&str>,
        cookie_str: Option<&str>,
        mut jar: Option<&mut Jar>,
        extra: &[(String, String)],
        timeout: u64,
        proxy: Option<&str>,
        ua: Option<&str>,
        net: &mut Net,
    ) -> (u16, Value) {
        let url = format!("{}{}", base.trim_end_matches('/'), path);
        let client = self.http_proxy_client(proxy);
        let method = if body.is_some() { reqwest::Method::POST } else { reqwest::Method::GET };
        let mut rb = client
            .request(method, &url)
            .timeout(Duration::from_secs(timeout.max(1)))
            .header("Content-Type", "application/json")
            .header("User-Agent", ua.unwrap_or(UA_DEFAULT));
        if let Some(t) = token.filter(|t| !t.is_empty()) {
            rb = rb.header("Authorization", format!("Bearer {t}"));
        }
        if let Some(c) = cookie_str.filter(|c| !c.is_empty()) {
            rb = rb.header("Cookie", c);
        } else if let Some(j) = jar.as_ref() {
            let c = jar_str(j);
            if !c.is_empty() {
                rb = rb.header("Cookie", c);
            }
        }
        for (k, v) in extra {
            if !k.is_empty() {
                rb = rb.header(k.as_str(), v.as_str());
            }
        }
        if let Some(b) = body {
            rb = rb.body(serde_json::to_vec(b).unwrap_or_default());
        }
        match rb.send().await {
            Ok(resp) => {
                let status = resp.status().as_u16();
                let mut sc: Vec<(String, String)> = Vec::new();
                for (k, v) in resp.headers() {
                    if k.as_str().eq_ignore_ascii_case("set-cookie") {
                        if let Ok(s) = v.to_str() {
                            sc.push((s.to_string(), String::new()));
                        }
                    }
                }
                if let Some(j) = jar.as_mut() {
                    jar_absorb(j, &sc);
                }
                let text = resp.text().await.unwrap_or_default();
                let j = serde_json::from_str::<Value>(&text)
                    .unwrap_or_else(|_| json!({"_raw": trunc(&text, 200)}));
                (status, j)
            }
            Err(e) => {
                net.net_fail = true;
                let em = format!("{e}");
                (0, json!({"_err": trunc(&em, 150)}))
            }
        }
    }

    fn http_proxy_client(&self, proxy: Option<&str>) -> Arc<reqwest::Client> {
        let p = http_proxy(proxy);
        self.inner.http.client(p.as_deref())
    }

    /// 探活：任何 HTTP 响应算活，传输错误算死。
    async fn quick_alive(&self, base: &str) -> bool {
        if host_of(base).is_empty() {
            return false;
        }
        let url = format!("{}/api/status", base.trim_end_matches('/'));
        let client = self.inner.http.client(None);
        match client
            .get(&url)
            .timeout(Duration::from_secs(8))
            .header("User-Agent", UA_ALIVE)
            .send()
            .await
        {
            Ok(_) => true,
            Err(_) => false,
        }
    }

    // ---- refresh / reuse ----

    fn refresh_origin_candidates(base: &str, origin: &str) -> Vec<String> {
        let mut opts: Vec<String> = Vec::new();
        if !origin.is_empty() {
            opts.push(origin.to_string());
        }
        let b = base.trim_end_matches('/');
        opts.push(b.to_string());
        if let Some((scheme, rest)) = b.split_once("://") {
            let scheme = if scheme.is_empty() { "https" } else { scheme };
            let _ = scheme;
            let host = rest.split('/').next().unwrap_or("");
            let parts: Vec<&str> = host.split('.').filter(|x| !x.is_empty()).collect();
            let root = if parts.len() >= 2 {
                format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1])
            } else {
                host.to_string()
            };
            for o in [
                format!("http://{host}"),
                format!("https://{host}"),
                format!("https://www.{root}"),
                format!("http://www.{root}"),
                format!("https://{root}"),
                format!("http://{root}"),
                format!("https://app.{root}"),
            ] {
                opts.push(o);
            }
        }
        let mut out: Vec<String> = Vec::new();
        for mut o in opts {
            if o.is_empty() {
                continue;
            }
            if !out.iter().any(|x| x == &o) {
                out.push(std::mem::take(&mut o));
            }
        }
        out.push(String::new());
        out
    }

    /// 单次 refresh 尝试：返回 `(状态码, token, 轮换后 cookie)`。
    async fn refresh_try(
        &self,
        base: &str,
        ck: &str,
        proxy: Option<&str>,
        ua: Option<&str>,
        origin: &str,
        net: &mut Net,
    ) -> (u16, String, String) {
        let url = format!("{}/api/user/auth/refresh", base.trim_end_matches('/'));
        let client = self.http_proxy_client(proxy);
        let mut rb = client
            .post(&url)
            .timeout(Duration::from_secs(API_TIMEOUT))
            .header("Content-Type", "application/json")
            .header("User-Agent", ua.unwrap_or(UA_DEFAULT))
            .header("Cookie", ck)
            .body("");
        if !origin.is_empty() {
            rb = rb.header("Origin", origin).header("Referer", format!("{origin}/"));
        }
        let resp = match rb.send().await {
            Ok(r) => r,
            Err(_) => {
                net.net_fail = true;
                return (0, String::new(), ck.to_string());
            }
        };
        let status = resp.status().as_u16();
        let mut sc: Vec<(String, String)> = Vec::new();
        for (k, v) in resp.headers() {
            if k.as_str().eq_ignore_ascii_case("set-cookie") {
                if let Ok(s) = v.to_str() {
                    sc.push((s.to_string(), String::new()));
                }
            }
        }
        if status != 200 {
            return (status, String::new(), ck.to_string());
        }
        let text = resp.text().await.unwrap_or_default();
        let j = match serde_json::from_str::<Value>(&text) {
            Ok(j) => j,
            Err(_) => return (0, String::new(), ck.to_string()),
        };
        let mut tok = String::new();
        if j.get("success").and_then(Value::as_bool) == Some(true) {
            let d = j.get("data");
            if let Some(d) = d {
                tok = d
                    .get("access_token")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .or_else(|| d.get("token").and_then(Value::as_str).map(String::from))
                    .unwrap_or_default();
            }
        }
        let nck = jar_merge_cookie_str(ck, &sc);
        let nck = if nck.is_empty() { ck.to_string() } else { nck };
        (200, tok, nck)
    }

    async fn refresh_with_cookie(
        &self,
        base: &str,
        ck: &str,
        proxy: Option<&str>,
        ua: Option<&str>,
        origin: &str,
        net: &mut Net,
    ) -> (String, String) {
        let cands = Self::refresh_origin_candidates(base, origin);
        let mut last_nck = ck.to_string();
        for o in &cands {
            let (st, tok, nck) = self.refresh_try(base, ck, proxy, ua, o, net).await;
            if st == 200 && !tok.is_empty() {
                return (tok, nck);
            }
            if st == 403 {
                continue;
            }
            last_nck = nck;
            if matches!(st, 0 | 200 | 401 | 404) {
                break;
            }
        }
        if proxy.filter(|p| !p.trim().is_empty()).is_some() {
            for o in &cands {
                let (st, tok, nck) = self.refresh_try(base, ck, None, ua, o, net).await;
                if st == 200 && !tok.is_empty() {
                    return (tok, nck);
                }
                if st == 403 {
                    continue;
                }
                last_nck = nck;
                if matches!(st, 0 | 200 | 401 | 404) {
                    break;
                }
            }
        }
        (String::new(), last_nck)
    }

    async fn cookie_auth_ok(
        &self,
        base: &str,
        ck: &str,
        uid: &str,
        proxy: Option<&str>,
        ua: Option<&str>,
        auth_header: &str,
        net: &mut Net,
    ) -> bool {
        let mut extra: Vec<(String, String)> = Vec::new();
        if !uid.is_empty() {
            let h = if auth_header.is_empty() { "New-Api-User" } else { auth_header };
            extra.push((h.to_string(), uid.to_string()));
        }
        let (_, j) = self
            .req(base, "/api/user/self", None, None, Some(ck), None, &extra, API_TIMEOUT, proxy, ua, net)
            .await;
        j.get("success").and_then(Value::as_bool).unwrap_or(false)
    }

    async fn reuse_auth(
        &self,
        base: &str,
        ck: &str,
        uid: &str,
        proxy: Option<&str>,
        ua: Option<&str>,
        origin: &str,
        auth_header: &str,
        net: &mut Net,
    ) -> (Option<&'static str>, String, String) {
        let mut origin = origin.to_string();
        if origin.is_empty() {
            let key = base.trim_end_matches('/');
            if let Some(o) = self.inner.web_origins.get(key) {
                origin = o.clone();
            }
        }
        let (tok, new_ck) = self.refresh_with_cookie(base, ck, proxy, ua, &origin, net).await;
        if !tok.is_empty() {
            return (Some("token"), tok, new_ck);
        }
        if self.cookie_auth_ok(base, ck, uid, proxy, ua, auth_header, net).await {
            return (Some("cookie"), ck.to_string(), ck.to_string());
        }
        (None, String::new(), ck.to_string())
    }

    // ---- login ----

    /// 真登录：先试缓存会话复用，再走 pre_get 暖 cookie + 4 组账号/字段组合。
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn login(
        &self,
        net: &mut Net,
        base: &str,
        username: &str,
        password: &str,
        proxy: Option<&str>,
        pre_get: bool,
        ua: Option<&str>,
        reuse: bool,
        cache_key: &str,
        auth_header: &str,
    ) -> Option<(&'static str, Session)> {
        let fast = env_is("CK_FAST");
        let reuse_only = env_is("CK_REUSE_ONLY");
        let pre_get = pre_get && !fast;
        net.net_fail = false;
        if reuse && !cache_key.is_empty() && (!fast || reuse_only) {
            let (ck, uid) = self.sess_load(cache_key);
            if !ck.is_empty() {
                let (am, at, nck) = self
                    .reuse_auth(base, &ck, &uid, proxy, ua, "", auth_header, net)
                    .await;
                if let Some(am) = am {
                    if !nck.is_empty() && nck != ck {
                        self.sess_save(cache_key, &nck, &uid);
                    }
                    let ck2 = if nck.is_empty() { ck.clone() } else { nck.clone() };
                    return Some((
                        "reuse-cookie",
                        Session::ReuseCookie {
                            ck: ck2,
                            uid,
                            token: if am == "token" { at } else { String::new() },
                            hdr: auth_header.to_string(),
                        },
                    ));
                }
                if reuse_only {
                    net.note_why("reuse 缓存会话失效, 快扫放弃");
                    return None;
                }
                if net.net_fail && !self.quick_alive(base).await {
                    net.note_why("net 域名不可达且无 cffi 通道, 跳过真登录");
                    return None;
                }
            } else if reuse_only {
                net.note_why("无缓存会话, 快扫放弃");
                return None;
            }
        }
        let mut jar: Jar = Vec::new();
        if pre_get {
            let client = self.http_proxy_client(proxy);
            for u in [format!("{base}/sign-in"), format!("{base}/")] {
                let r = client
                    .get(&u)
                    .timeout(Duration::from_secs(LOGIN_TIMEOUT))
                    .header("User-Agent", ua.unwrap_or(UA_MOZ))
                    .send()
                    .await;
                if let Ok(resp) = r {
                    let mut sc: Vec<(String, String)> = Vec::new();
                    for (k, v) in resp.headers() {
                        if k.as_str().eq_ignore_ascii_case("set-cookie") {
                            if let Ok(s) = v.to_str() {
                                sc.push((s.to_string(), String::new()));
                            }
                        }
                    }
                    jar_absorb(&mut jar, &sc);
                    break;
                }
            }
        }

        // 4 组账号/字段组合（fast 下只跑 1 组）。
        let mut jo: Option<Value> = None;
        let mut netf = 0u32;
        let unames: Vec<String> = if fast {
            vec![username.to_string()]
        } else {
            vec![username.to_string(), format!("{username}@qq.com")]
        };
        let fields: &[&str] = if fast { &["username"] } else { &["username", "account"] };
        'outer: for un in &unames {
            for field in fields {
                let mut body = Map::new();
                body.insert((*field).to_string(), json!(un));
                body.insert("password".into(), json!(password));
                let (st, j) = self.do_login(base, &Value::Object(body), &mut jar, proxy, ua, net).await;
                if st == 0 {
                    netf += 1;
                    if netf >= 2 {
                        net.note_why("net 连续两次网络层失败(死域名/黑洞)");
                        return None;
                    }
                    continue;
                }
                let ok = st == 200 && j.get("success").and_then(Value::as_bool) == Some(true);
                if st == 200 && !ok {
                    let m = j.get("message").map(value_text).unwrap_or_default();
                    if !m.is_empty() {
                        net.note_why(&format!("http200 {}", trunc(&m, 60)));
                    }
                }
                if ok {
                    if let Some(res) = self.finish_login(base, &j, &mut jar, proxy, ua, reuse, cache_key, auth_header, net).await {
                        return Some(res);
                    }
                    // finish_login 无结果时不继续：Python 继续下一轮
                }
                if let Some(jj) = Some(j) {
                    jo = Some(jj);
                }
                if ok {
                    break 'outer;
                }
            }
        }
        let _ = jo;
        if netf > 0 {
            let mut body = Map::new();
            body.insert("username".into(), json!(username));
            body.insert("password".into(), json!(password));
            let (st, j) = self.do_login(base, &Value::Object(body), &mut jar, proxy, ua, net).await;
            if st == 200 && j.get("success").and_then(Value::as_bool) == Some(true) {
                if let Some(res) = self.finish_login(base, &j, &mut jar, proxy, ua, reuse, cache_key, auth_header, net).await {
                    return Some(res);
                }
                // 重试路径不再走「只拿 uid 的 newapi-user」兜底
                let d = j.get("data");
                if let Some(d) = d {
                    if d.get("access_token").or_else(|| d.get("token")).and_then(Value::as_str).is_some() {
                        // finish_login 已处理 token
                    }
                }
            }
        }
        if net.why.trim().is_empty() {
            net.note_why("4 组账号/字段组合均未获得凭据");
        }
        None
    }

    async fn do_login(
        &self,
        base: &str,
        body: &Value,
        jar: &mut Jar,
        proxy: Option<&str>,
        ua: Option<&str>,
        net: &mut Net,
    ) -> (u16, Value) {
        let url = format!("{base}/api/user/login");
        let client = self.http_proxy_client(proxy);
        let mut rb = client
            .post(&url)
            .timeout(Duration::from_secs(LOGIN_TIMEOUT))
            .header("Content-Type", "application/json")
            .header("User-Agent", ua.unwrap_or(UA_MOZ));
        let cs = jar_str(jar);
        if !cs.is_empty() {
            rb = rb.header("Cookie", cs);
        }
        rb = rb.body(serde_json::to_vec(body).unwrap_or_default());
        match rb.send().await {
            Ok(resp) => {
                let status = resp.status().as_u16();
                let mut sc: Vec<(String, String)> = Vec::new();
                for (k, v) in resp.headers() {
                    if k.as_str().eq_ignore_ascii_case("set-cookie") {
                        if let Ok(s) = v.to_str() {
                            sc.push((s.to_string(), String::new()));
                        }
                    }
                }
                jar_absorb(jar, &sc);
                let text = resp.text().await.unwrap_or_default();
                let parsed = serde_json::from_str::<Value>(&text).ok();
                if status == 200 {
                    return (200, parsed.unwrap_or_else(|| json!({})));
                }
                let b1 = if text.trim_start().starts_with('{') {
                    parsed
                        .as_ref()
                        .and_then(|j| j.get("message"))
                        .map(value_text)
                        .unwrap_or_default()
                } else {
                    text.clone()
                };
                let note = format!("http{} {}", status, trunc(&b1, 60));
                net.note_why(note.trim());
                (status, parsed.unwrap_or_else(|| json!({})))
            }
            Err(e) => {
                net.net_fail = true;
                let em = format!("{e}");
                net.note_why(&format!("net {}", trunc(&em, 60)));
                (0, json!({"_err": trunc(&em, 120)}))
            }
        }
    }

    /// 登录成功响应 → 会话。返回 `None` 表示无凭据（继续下一组）。
    #[allow(clippy::too_many_arguments)]
    async fn finish_login(
        &self,
        base: &str,
        j: &Value,
        jar: &mut Jar,
        proxy: Option<&str>,
        ua: Option<&str>,
        reuse: bool,
        cache_key: &str,
        auth_header: &str,
        net: &mut Net,
    ) -> Option<(&'static str, Session)> {
        let d = j.get("data");
        let mut tok = String::new();
        if let Some(d) = d {
            if d.is_object() {
                tok = d.get("access_token").map(value_text).unwrap_or_default();
            } else if let Some(s) = d.as_str() {
                if s.starts_with("sk-") {
                    tok = s.to_string();
                }
            }
        }
        if !tok.is_empty() {
            if reuse && !cache_key.is_empty() {
                self.sess_save(cache_key, &jar_str(jar), "");
            }
            return Some(("token", Session::Token(tok)));
        }
        let mut uid = String::new();
        if let Some(d) = d {
            if let Some(o) = d.as_object() {
                for v in [o.get("id"), o.get("user").and_then(|u| u.get("id")), o.get("info").and_then(|u| u.get("id"))].into_iter().flatten() {
                    let s = value_text(v);
                    let s = s.trim().to_string();
                    if !s.is_empty() && s != "0" && s != "null" {
                        uid = s;
                        break;
                    }
                }
            }
        }
        if !uid.is_empty() {
            let extra = vec![(auth_header.to_string(), uid.clone())];
            let (_, j2) = self
                .req(base, "/api/user/self", None, None, None, Some(jar), &extra, API_TIMEOUT, proxy, ua, net)
                .await;
            if j2.get("success").and_then(Value::as_bool) == Some(true) {
                if reuse && !cache_key.is_empty() {
                    self.sess_save(cache_key, &jar_str(jar), &uid);
                }
                return Some((
                    "newapi-user",
                    Session::NewApiUser { uid, jar: jar.clone(), hdr: auth_header.to_string() },
                ));
            }
        }
        if !jar.is_empty() {
            if reuse && !cache_key.is_empty() {
                self.sess_save(cache_key, &jar_str(jar), &uid);
            }
            return Some((
                "cookie",
                Session::Cookie { uid, jar: jar.clone(), hdr: auth_header.to_string() },
            ));
        }
        if !uid.is_empty() {
            if reuse && !cache_key.is_empty() {
                self.sess_save(cache_key, &jar_str(jar), &uid);
            }
            return Some((
                "newapi-user",
                Session::NewApiUser { uid, jar: jar.clone(), hdr: auth_header.to_string() },
            ));
        }
        None
    }

    // ---- 会话 ----

    fn session_mode_str(s: &Session) -> &'static str {
        match s {
            Session::Token(_) => "token",
            Session::NewApiUser { .. } => "newapi-user",
            Session::Cookie { .. } => "cookie",
            Session::ReuseCookie { .. } => "reuse-cookie",
        }
    }

    /// 从会话生成鉴权头（同 `_auth_hdr`）。
    fn auth_hdr_of(s: &Session) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        match s {
            Session::NewApiUser { uid, hdr, .. } | Session::Cookie { uid, hdr, .. } => {
                let u = uid.trim();
                if !u.is_empty() {
                    out.push((hdr.clone(), u.to_string()));
                }
            }
            Session::ReuseCookie { uid, token, hdr, .. } => {
                let u = uid.trim();
                if !u.is_empty() {
                    out.push((hdr.clone(), u.to_string()));
                }
                let t = token.trim();
                if !t.is_empty() {
                    out.push(("Authorization".into(), format!("Bearer {t}")));
                }
            }
            Session::Token(_) => {}
        }
        out
    }

    async fn user_info(
        &self,
        base: &str,
        session: &Session,
        proxy: Option<&str>,
        net: &mut Net,
    ) -> Option<(f64, f64)> {
        let (st, j) = match session {
            Session::Token(tok) => {
                self.req(base, "/api/user/self", None, Some(tok), None, None, &[], API_TIMEOUT, proxy, None, net).await
            }
            Session::NewApiUser { uid, jar, .. } => {
                let extra = vec![("New-Api-User".to_string(), uid.clone())];
                let mut j2 = jar.clone();
                self.req(base, "/api/user/self", None, None, None, Some(&mut j2), &extra, API_TIMEOUT, proxy, None, net).await
            }
            Session::Cookie { jar, .. } => {
                let mut j2 = jar.clone();
                self.req(base, "/api/user/self", None, None, None, Some(&mut j2), &[], API_TIMEOUT, proxy, None, net).await
            }
            Session::ReuseCookie { ck, uid, token, hdr } => {
                if !token.is_empty() {
                    self.req(base, "/api/user/self", None, Some(token), None, None, &[], API_TIMEOUT, proxy, None, net).await
                } else {
                    let (am, at, _) = self.reuse_auth(base, ck, uid, proxy, None, "", hdr, net).await;
                    let Some(am) = am else { return None };
                    if am == "token" {
                        self.req(base, "/api/user/self", None, Some(&at), None, None, &[], API_TIMEOUT, proxy, None, net).await
                    } else {
                        let extra: Vec<(String, String)> = if uid.is_empty() {
                            vec![]
                        } else {
                            vec![("New-Api-User".to_string(), uid.clone())]
                        };
                        self.req(base, "/api/user/self", None, None, Some(ck), None, &extra, API_TIMEOUT, proxy, None, net).await
                    }
                }
            }
        };
        let _ = st;
        if j.get("success").and_then(Value::as_bool) == Some(true) {
            let d = j.get("data");
            let quota = d.and_then(|d| d.get("quota")).and_then(secs_f64).unwrap_or(0.0);
            let used = d.and_then(|d| d.get("used_quota")).and_then(secs_f64).unwrap_or(0.0);
            Some((quota, used))
        } else {
            None
        }
    }

    /// ALTCHA PoW 签到：challenge → 暴力找 n → verify → 带 proof 调 checkin。
    async fn altcha_checkin(
        &self,
        base: &str,
        mode: &str,
        session: &Session,
        proxy: Option<&str>,
        net: &mut Net,
    ) -> (bool, String, Option<f64>, Option<f64>) {
        let token: Option<String> = match (mode, session) {
            ("token", Session::Token(t)) => Some(t.clone()),
            ("reuse-cookie", Session::ReuseCookie { token, .. }) if !token.is_empty() => Some(token.clone()),
            _ => None,
        };
        let mut uid = String::new();
        if let Some(t) = token.as_deref() {
            if let Some(sub) = jwt_sub(t) {
                uid = sub;
            }
        }
        let mut extra: Vec<(String, String)> = Vec::new();
        if !uid.is_empty() {
            extra.push(("New-Api-User".into(), uid.clone()));
        }
        let (st, j) = altcha_post(
            &self.inner.http,
            base,
            proxy,
            "/api/verification/challenges",
            Some(&json!({"purpose": "checkin"})),
            &extra,
            token.as_deref(),
            net,
        )
        .await;
        if st != 200 || j.get("success").and_then(Value::as_bool) != Some(true) {
            return (false, "ALTCHA challenge获取失败".into(), None, None);
        }
        let d = j.get("data").cloned().unwrap_or_else(|| json!({}));
        let ch = d.get("challenge").cloned().unwrap_or_else(|| json!({}));
        let ch_s = ch.get("challenge").and_then(Value::as_str).unwrap_or("").to_string();
        let salt = ch.get("salt").and_then(Value::as_str).unwrap_or("").to_string();
        let maxn = ch.get("maxnumber").and_then(secs_f64).unwrap_or(90000.0) as u64;
        let sig = ch.get("signature").and_then(Value::as_str).unwrap_or("").to_string();
        let algo = ch.get("algorithm").and_then(Value::as_str).unwrap_or("SHA-256").to_string();
        let cid = d.get("challenge_id").cloned().unwrap_or_else(|| json!(""));
        if ch_s.is_empty() || salt.is_empty() {
            return (false, "ALTCHA challenge字段缺失".into(), None, None);
        }
        let t0 = Instant::now();
        let Some(n) = altcha_solve(&salt, &ch_s, maxn) else {
            return (false, "ALTCHA PoW 无解".into(), None, None);
        };
        let took = t0.elapsed().as_millis() as u64;
        let payload_json = json!({
            "algorithm": algo, "challenge": ch_s, "number": n,
            "salt": salt, "signature": sig, "took": took,
        });
        let payload = base64::engine::general_purpose::STANDARD
            .encode(serde_json::to_vec(&payload_json).unwrap_or_default());
        let (st, j) = altcha_post(
            &self.inner.http,
            base,
            proxy,
            "/api/verification/challenges/verify",
            Some(&json!({"purpose": "checkin", "challenge_id": cid, "payload": payload})),
            &extra,
            token.as_deref(),
            net,
        )
        .await;
        let proof = j
            .get("data")
            .and_then(|d| d.get("proof"))
            .map(value_text)
            .unwrap_or_default();
        if st != 200 || j.get("success").and_then(Value::as_bool) != Some(true) || proof.is_empty() {
            return (false, "ALTCHA verify失败".into(), None, None);
        }
        let mut hdr: Vec<(String, String)> = vec![("X-Verification-Proof".into(), proof)];
        if !uid.is_empty() {
            hdr.push(("New-Api-User".into(), uid.clone()));
        }
        let (st, j) = altcha_post(
            &self.inner.http,
            base,
            proxy,
            "/api/user/checkin",
            None,
            &hdr,
            token.as_deref(),
            net,
        )
        .await;
        if st == 200 && j.get("success").and_then(Value::as_bool) == Some(true) {
            let d2 = j.get("data").cloned().unwrap_or_else(|| json!({}));
            let msg = j
                .get("message")
                .and_then(Value::as_str)
                .filter(|m| !m.is_empty())
                .unwrap_or("签到成功")
                .to_string();
            let pre = d2.get("pre_quota").and_then(secs_f64);
            let after = d2
                .get("after_quota")
                .and_then(secs_f64)
                .or_else(|| d2.get("quota_awarded").and_then(secs_f64));
            return (true, msg, pre, after);
        }
        let msg = j
            .get("message")
            .map(value_text)
            .filter(|m| !m.is_empty())
            .or_else(|| j.get("_err").map(value_text))
            .unwrap_or_else(|| format!("HTTP {st}"));
        if msg.contains("已签到") || msg.to_lowercase().contains("already") {
            return (true, msg, None, None);
        }
        (false, msg, None, None)
    }

    /// 签到：返回 `(ok, msg, pre_quota, after_quota)`。
    #[allow(clippy::too_many_arguments)]
    async fn checkin(
        &self,
        base: &str,
        session: &Session,
        proxy: Option<&str>,
        ua: Option<&str>,
        net: &mut Net,
    ) -> (bool, String, Option<f64>, Option<f64>) {
        let mode = Self::session_mode_str(session);
        let (st, j) = match session {
            Session::Token(tok) => {
                self.req(base, "/api/user/checkin", None, Some(tok), None, None, &[], API_TIMEOUT, proxy, ua, net).await
            }
            Session::NewApiUser { uid, jar, hdr } => {
                let mut ah = Self::auth_hdr_of(session);
                if ah.is_empty() && !uid.is_empty() {
                    ah.push((hdr.clone(), uid.clone()));
                }
                let mut j2 = jar.clone();
                self.req(base, "/api/user/checkin", Some(&json!({})), None, None, Some(&mut j2), &ah, API_TIMEOUT, proxy, ua, net).await
            }
            Session::Cookie { jar, .. } => {
                let ah = Self::auth_hdr_of(session);
                let mut j2 = jar.clone();
                self.req(base, "/api/user/checkin", Some(&json!({})), None, None, Some(&mut j2), &ah, API_TIMEOUT, proxy, ua, net).await
            }
            Session::ReuseCookie { ck, uid, token, hdr } => {
                if !token.is_empty() {
                    self.req(base, "/api/user/checkin", None, Some(token), None, None, &[], API_TIMEOUT, proxy, ua, net).await
                } else {
                    let (am, at, _) = self.reuse_auth(base, ck, uid, proxy, ua, "", hdr, net).await;
                    let Some(am) = am else {
                        return (false, "复用会话失效, 需重新登录".into(), None, None);
                    };
                    if am == "token" {
                        self.req(base, "/api/user/checkin", None, Some(&at), None, None, &[], API_TIMEOUT, proxy, ua, net).await
                    } else {
                        let extra: Vec<(String, String)> = if uid.is_empty() {
                            vec![]
                        } else {
                            vec![(hdr.clone(), uid.clone())]
                        };
                        self.req(base, "/api/user/checkin", Some(&json!({})), None, Some(ck), None, &extra, API_TIMEOUT, proxy, ua, net).await
                    }
                }
            }
        };
        let ok_flag = j.get("success").and_then(Value::as_bool) == Some(true);
        if st == 200 && ok_flag {
            let d = j.get("data").cloned().unwrap_or_else(|| json!({}));
            let pre = d.get("pre_quota").and_then(secs_f64);
            let after = d.get("after_quota").and_then(secs_f64);
            let mut aw = d.get("quota_awarded").and_then(secs_f64);
            if aw.is_none() {
                for k in ["award_quota", "quota_change", "checkin_quota", "reward"] {
                    if let Some(v) = d.get(k).and_then(secs_f64) {
                        if v != 0.0 {
                            aw = Some(v);
                            break;
                        }
                    }
                }
            }
            let base_msg = j
                .get("message")
                .map(value_text)
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| "签到成功".into());
            if after.is_none() && aw.map(|v| v != 0.0).unwrap_or(false) {
                let aw = aw.unwrap();
                return (true, format!("{base_msg}(奖励+{})", show_num(aw)), pre, None);
            }
            if let (Some(a), Some(p)) = (after, pre) {
                if a > p {
                    return (true, format!("{base_msg}(签到+{:.0})", a - p), pre, Some(a));
                }
            }
            return (true, base_msg, pre, after);
        }
        let msg = j
            .get("message")
            .map(value_text)
            .filter(|m| !m.is_empty())
            .or_else(|| j.get("_err").map(value_text))
            .unwrap_or_else(|| format!("HTTP {st}"));
        let ml = msg.to_lowercase();
        if ml.contains("verification_required") || ml.contains("security verification") {
            if let Session::ReuseCookie { ck, uid, hdr, .. } = session {
                let (am3, at3, _) = self.reuse_auth(base, ck, uid, proxy, ua, "", hdr, net).await;
                if am3 == Some("token") {
                    let (ok2, msg2, pre2, after2) = self
                        .altcha_checkin(base, "token", &Session::Token(at3), proxy, net)
                        .await;
                    if ok2 {
                        return (true, msg2, pre2, after2);
                    }
                }
            } else {
                let (ok2, msg2, pre2, after2) = self.altcha_checkin(base, mode, session, proxy, net).await;
                if ok2 {
                    return (true, msg2, pre2, after2);
                }
            }
        }
        if msg.contains("已签到") || msg.to_lowercase().contains("checkin") || msg.to_lowercase().contains("already") {
            return (true, msg, None, None);
        }
        (false, msg, None, None)
    }

    async fn logout(
        &self,
        base: &str,
        session: &Session,
        proxy: Option<&str>,
        net: &mut Net,
    ) {
        if matches!(session, Session::ReuseCookie { .. }) {
            return;
        }
        let now = now_secs();
        {
            let g = self.inner.logout_absent.lock();
            if g.get(base).copied().unwrap_or(0) > now {
                return;
            }
        }
        let (st, _) = match session {
            Session::Token(tok) => {
                self.req(base, "/api/user/logout", None, Some(tok), None, None, &[], API_TIMEOUT, proxy, None, net).await
            }
            Session::NewApiUser { uid, jar, .. } => {
                let extra = vec![("New-Api-User".to_string(), uid.clone())];
                let mut j2 = jar.clone();
                self.req(base, "/api/user/logout", None, None, None, Some(&mut j2), &extra, API_TIMEOUT, proxy, None, net).await
            }
            Session::Cookie { jar, .. } => {
                let mut j2 = jar.clone();
                self.req(base, "/api/user/logout", None, None, None, Some(&mut j2), &[], API_TIMEOUT, proxy, None, net).await
            }
            Session::ReuseCookie { .. } => return,
        };
        if st == 404 {
            self.inner.logout_absent.lock().insert(base.to_string(), now + 7 * 86400);
        }
    }

    /// 主动清空本账号其它会话（仅 JWT 且同注册域站数 >= 5 时触发）。
    async fn revoke_others(
        &self,
        base: &str,
        token: &str,
        ua: Option<&str>,
        proxy: Option<&str>,
        net: &mut Net,
    ) {
        let t = token.trim();
        if !(t.starts_with("eyJ") && t.matches('.').count() == 2) {
            return;
        }
        let url = format!("{}/api/user/sessions/revoke-others", base.trim_end_matches('/'));
        let client = self.http_proxy_client(proxy);
        let rb = client
            .post(&url)
            .timeout(Duration::from_secs(20))
            .header("Authorization", format!("Bearer {t}"))
            .header("Content-Type", "application/json")
            .header("User-Agent", ua.unwrap_or(UA_DEFAULT))
            .body("{}");
        let _ = rb.send().await.map(|r| r.status());
        let _ = net;
    }

    // ---- 业务流 ----

    /// 懒解锁：先调用 N 次 chat/completions，再重签一次。
    #[allow(clippy::too_many_arguments)]
    async fn lazy_unlock(
        &self,
        _base: &str,
        proxy: Option<&str>,
        ua: Option<&str>,
        pc_base: &str,
        pc_key: &str,
        pc_model: &str,
        pc_n: u64,
    ) {
        let client = self.http_proxy_client(proxy);
        let body = serde_json::to_vec(&json!({
            "model": pc_model,
            "messages": [{"role": "user", "content": "ping"}],
        }))
        .unwrap_or_default();
        for _ in 0..pc_n {
            let _ = client
                .post(format!("{pc_base}/chat/completions"))
                .timeout(Duration::from_secs(30))
                .header("Content-Type", "application/json")
                .header("User-Agent", ua.unwrap_or(UA_WIN))
                .header("Authorization", format!("Bearer {pc_key}"))
                .body(body.clone())
                .send()
                .await
                .map(|r| r.bytes());
        }
    }

    fn is_retryable_net_msg(msg: &str) -> bool {
        ["urlopen error", "SSL", "EOF", "timed out", "10060", "11001", "[Errno", "handshake", "connection reset"]
            .iter()
            .any(|k| msg.contains(k))
    }

    /// 签到成功后按余额变动补文案（防虚报）。返回 `(ok, msg, after)`。
    fn verify_balance_msg(
        &self,
        name: &str,
        msg: String,
        prev_balance: Option<f64>,
        q2: f64,
    ) -> (bool, String, Option<f64>) {
        if let Some(prev) = prev_balance {
            if q2 > prev * 500000.0 {
                let gain = q2 - (prev * 500000.0).trunc();
                return (true, format!("{msg}(入账+{gain:.0})"), Some(q2));
            }
            let m = msg;
            let mut already = ["已签到", "已签", "already", "打卡"]
                .iter()
                .any(|k| m.contains(k));
            let resp_ok = ["签到成功", "Check-in successful", "checkin", "check-in"]
                .iter()
                .any(|k| m.contains(k));
            if !already {
                if let Some(v) = checkin::read_json_loose(&self.inner.root.join("checkin_state.json")) {
                    let today = checkin::today_str();
                    if let Some(st) = v.get("sites").and_then(|s| s.get(name)) {
                        let day = st.get("day").and_then(Value::as_str).unwrap_or("");
                        let ok = st.get("ok").and_then(Value::as_bool).unwrap_or(false);
                        if day == today && ok {
                            already = true;
                        }
                    }
                }
            }
            if already {
                return (true, format!("{m}(今日已签到,额度无变化)"), None);
            }
            if resp_ok {
                return (true, format!("{m}(签到反馈成功,额度无变化)"), None);
            }
            return (false, format!("{m}(未检测到入账)"), None);
        }
        (true, msg, None)
    }

    async fn finish_after_login(
        &self,
        base: &str,
        mode: &str,
        session: &Session,
        proxy: Option<&str>,
        ua: Option<&str>,
        site: &CheckinSite,
        do_checkin: bool,
        prev_balance: Option<f64>,
        net: &mut Net,
    ) -> (bool, String, Option<f64>, bool) {
        let (mut ok, mut msg, _pre, mut after) =
            self.checkin(base, session, proxy, ua, net).await;
        if !ok && site.pre_checkin_calls.unwrap_or(0) > 0 {
            let key = site.pre_checkin_key.as_deref().unwrap_or("");
            if !key.is_empty() && (msg.contains("次数不足") || msg.contains("暂无签到资格") || msg.contains("调用")) {
                let pc_base = site
                    .pre_checkin_base
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("{}/v1", base.trim_end_matches('/')));
                let pc_model = site
                    .pre_checkin_model
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "gpt-4.1-mini".to_string());
                self.lazy_unlock(
                    base,
                    proxy,
                    ua,
                    &pc_base,
                    key,
                    &pc_model,
                    site.pre_checkin_calls.unwrap_or(0),
                )
                .await;
                let (ok2, msg2, _p2, a2) = self.checkin(base, session, proxy, ua, net).await;
                if ok2 {
                    ok = true;
                    msg = format!("{msg2}(解锁后签到)");
                    after = a2;
                }
            }
        }
        if !ok && Self::is_retryable_net_msg(&msg) {
            let ex: Vec<String> = proxy.filter(|p| !p.trim().is_empty()).map(|p| vec![p.to_string()]).unwrap_or_default();
            let alt = self.pick_proxy(&ex, Some(false));
            if alt.is_some() {
                let (ok2, msg2, _p2, a2) = self.checkin(base, session, alt.as_deref(), None, net).await;
                if ok2 {
                    ok = true;
                    msg = format!("{msg2}(重试代理成功)");
                    after = a2;
                }
            }
        }
        if !ok && proxy.filter(|p| !p.trim().is_empty()).is_some() {
            let (ok2, msg2, _p2, a2) = self.checkin(base, session, None, None, net).await;
            if ok2 {
                ok = true;
                msg = format!("{msg2}(重试本机成功)");
                after = a2;
            }
        }
        if ok && after.is_none() {
            if let Some((q2, _)) = self.user_info(base, session, proxy, net).await {
                let (o2, m2, a2) = self.verify_balance_msg(&site.name, msg.clone(), prev_balance, q2);
                ok = o2;
                msg = m2;
                after = a2;
            }
        }
        if !do_checkin {
            // 仅登录，不签到
            return (true, "登录成功".into(), None, false);
        }
        let _ = mode;
        if ok {
            let new_balance = after
                .filter(|a| *a != 0.0)
                .map(|a| checkin::round4(a / 500000.0));
            let _ = new_balance;
        }
        (ok, msg, after, true)
    }

    async fn finish_after_login_wrap(
        &self,
        base: &str,
        mode: &str,
        session: &Session,
        proxy: Option<&str>,
        ua: Option<&str>,
        site: &CheckinSite,
        do_checkin: bool,
        prev_balance: Option<f64>,
        net: &mut Net,
    ) -> (bool, String, Option<f64>) {
        if !do_checkin {
            return (true, "登录成功".into(), None);
        }
        let (ok, msg, after, _) = self
            .finish_after_login(
                base,
                mode,
                session,
                proxy,
                ua,
                site,
                do_checkin,
                prev_balance,
                net,
            )
            .await;
        (ok, msg, after)
    }

    /// 跑一个站（multi/single 分支、失败重试链、余额核对、登出）。
    /// `username` / `password` 是全局兜底账号（站点未配时用）。
    pub async fn run_one(
        &self,
        site: &CheckinSite,
        username: &str,
        password: &str,
        do_checkin: bool,
    ) -> CheckinResult {
        let t0 = Instant::now();
        let name = site.name.clone();
        let mut net = Net::default();
        let mut base = site.base_url.trim().to_string();
        if !base.is_empty() && !base.to_lowercase().starts_with("http") {
            base = format!("https://{}", base.trim_start_matches('/'));
        }
        let base = base.trim_end_matches('/').to_string();
        let typ = {
            let t = site.r#type.trim().to_lowercase();
            if t.is_empty() { "newapi".to_string() } else { t }
        };
        let kind = checkin::site_kind(&site.r#type).to_string();
        let mut result = CheckinResult {
            name: name.clone(),
            ok: false,
            message: String::new(),
            kind: kind.clone(),
            ms: 0,
            ..Default::default()
        };
        if site.checkin_enabled == Some(false) || site.gateway_skip {
            result.ok = true;
            result.message = "跳过(签到未启用/网关skip,已标记)".into();
            result.ms = t0.elapsed().as_millis() as u64;
            return result;
        }
        if typ == "newapi-jwt" {
            return self.newapi_jwt_run(site, username, password, do_checkin).await;
        }
        if typ == "xingya-checkin" {
            return self.xingya_checkin_run(site, do_checkin).await;
        }
        if base.is_empty() {
            result.message = "缺少 base_url".into();
            result.ms = t0.elapsed().as_millis() as u64;
            return result;
        }
        if !(typ == "newapi" || typ == "oneapi") {
            result.message = "非NewAPI系".into();
            result.ms = t0.elapsed().as_millis() as u64;
            return result;
        }
        result.rate = site.rate;
        // 先在独立阻塞池里解析 DNS（fake-ip 判定），别在 work-stealing 线程上同步解析
        self.prewarm_dns(&base).await;

        let fast = env_is("CK_FAST");
        // CK_FAST 下多账号截断（默认 first）。
        let mut accounts: Vec<SiteAccount> = site.accounts.clone();
        if !accounts.is_empty() && fast {
            let mode = std::env::var("CK_FAST_ACC").unwrap_or_default();
            let mode = if mode.trim().is_empty() { "first".to_string() } else { mode };
            match mode.trim() {
                "first" => accounts.truncate(1),
                "rest" => {
                    if !accounts.is_empty() {
                        accounts.remove(0);
                    }
                }
                _ => {}
            }
        }
        let reuse_default = site.session_reuse.unwrap_or(true);
        let pre_get = site.pre_login_get;
        let site_ua = site.ua.as_deref().filter(|s| !s.trim().is_empty());

        if !accounts.is_empty() {
            // ================= 多账号 =================
            let mut rows: Vec<Value> = Vec::new();
            let mut total_balance = 0.0f64;
            let mut any_ok = false;
            for (i, acct) in accounts.iter().enumerate() {
                let acct_uname = if acct.username.is_empty() { username.to_string() } else { acct.username.clone() };
                let acct_pass = if acct.password.is_empty() { password.to_string() } else { acct.password.clone() };
                let mut acct_proxy: Option<String> = acct.proxy.clone().filter(|s| !s.trim().is_empty());
                let acct_ua_owned = if acct.ua.as_deref().unwrap_or("").trim().is_empty() {
                    if i % 2 == 0 { UA_WIN.to_string() } else { UA_MAC.to_string() }
                } else {
                    acct.ua.clone().unwrap_or_default()
                };
                let acct_ua = Some(acct_ua_owned.as_str());
                if acct_proxy.is_none() {
                    let rt = if i == 0 { self.route_of(&name, Some(&base)) } else { None };
                    if rt == Some("proxy") {
                        acct_proxy = self.pick_proxy(&[], Some(false)).or_else(|| self.pick_proxy(&[], Some(true)));
                    } else if rt == Some("direct") {
                        acct_proxy = None;
                    } else {
                        acct_proxy = self.pick_proxy(&[], None);
                    }
                }
                let kap = cache_key(&name, &acct_uname);
                // 头名：acct.header 归一化；空/认不出 → New-Api-User
                let acct_hdr = {
                    let hv = acct.header.as_deref();
                    let h = hdr_name(hv);
                    if h.is_empty() { "New-Api-User".to_string() } else { h }
                };
                let mut lg = self
                    .login(&mut net, &base, &acct_uname, &acct_pass, acct_proxy.as_deref(), pre_get, acct_ua, reuse_default, &kap, &acct_hdr)
                    .await;
                if let Some((m, Session::NewApiUser { hdr, .. } | Session::ReuseCookie { hdr, .. })) = lg.as_mut() {
                    let _ = m;
                    *hdr = acct_hdr.clone();
                }
                if lg.is_none() && acct_proxy.is_some() && !fast {
                    let ex: Vec<String> = acct_proxy.iter().cloned().collect();
                    let alt2 = self.pick_proxy(&ex, Some(false));
                    if let Some((m, s)) = self
                        .login(&mut net, &base, &acct_uname, &acct_pass, alt2.as_deref(), pre_get, acct_ua, reuse_default, &kap, &acct_hdr)
                        .await
                    {
                        acct_proxy = alt2;
                        lg = Some((m, s));
                    }
                }
                if lg.is_none() && acct_proxy.is_some() && !fast {
                    if let Some((m, s)) = self
                        .login(&mut net, &base, &acct_uname, &acct_pass, None, pre_get, acct_ua, reuse_default, &kap, &acct_hdr)
                        .await
                    {
                        acct_proxy = None;
                        lg = Some((m, s));
                    }
                }
                if lg.is_none() {
                    let mut tried: Vec<String> = Vec::new();
                    let tries = if fast { 1 } else { 3 };
                    for _ in 0..tries {
                        let alt = self.pick_proxy(&tried, Some(false));
                        let Some(alt) = alt else { break };
                        if tried.iter().any(|x| x == &alt) { break; }
                        tried.push(alt.clone());
                        if let Some((m, s)) = self
                            .login(&mut net, &base, &acct_uname, &acct_pass, Some(alt.as_str()), pre_get, acct_ua, reuse_default, &kap, &acct_hdr)
                            .await
                        {
                            acct_proxy = Some(alt);
                            lg = Some((m, s));
                            break;
                        }
                    }
                }
                if i == 0 {
                    let mode_str = if acct_proxy.is_some() { "proxy" } else { "direct" };
                    self.route_note(&name, mode_str, lg.is_some(), acct_proxy.as_deref());
                }
                let row_name = format!("{name}#{}", i + 1);
                let Some((smode, mut sval)) = lg else {
                    any_ok = false;
                    rows.push(json!({"name": row_name, "ok": false, "msg": net.fail_msg(""), "session": null, "balance": null}));
                    if net.net_fail
                        && acct_proxy.is_none()
                        && !site.use_proxy_pool
                        && std::env::var("CK_USE_PROXY").map(|v| v == "0").unwrap_or(false)
                    {
                        for j2 in (i + 1)..accounts.len() {
                            rows.push(json!({"name": format!("{name}#{}", j2 + 1), "ok": false, "msg": "站点网络不可达,跳过", "session": null, "balance": null}));
                        }
                        break;
                    }
                    continue;
                };
                // 会话槽清理
                if (smode == "token" || smode == "reuse-cookie")
                    && site.session_revoke != Some(false)
                    && self.inner.fanout.get(&site_reg(&base)).copied().unwrap_or(0) >= 5
                {
                    if let Some(tok) = Self::jwt_token_of(&sval) {
                        self.revoke_others(&base, &tok, acct_ua, acct_proxy.as_deref(), &mut net).await;
                    }
                }
                let mut balance: Option<f64> = None;
                if let Some((quota, _used)) = self.user_info(&base, &sval, acct_proxy.as_deref(), &mut net).await {
                    let b = checkin::round4(quota / 500000.0);
                    balance = Some(b);
                    total_balance += b;
                }
                let mut row_ok = true;
                let mut row_msg = "登录成功".to_string();
                if do_checkin {
                    let (ok, mut msg, after) = self
                        .finish_after_login_wrap(&base, smode, &sval, acct_proxy.as_deref(), acct_ua, site, true, balance, &mut net)
                        .await;
                    if ok && after.is_some() {
                        let b_new = checkin::round4(after.unwrap_or(0.0) / 500000.0);
                        if balance != Some(b_new) {
                            balance = Some(b_new);
                        }
                    }
                    row_ok = ok;
                    row_msg = std::mem::take(&mut msg);
                    // 仅当上一行已有余额时才能算合计；否则沿用登录余额
                    if let Some(b) = balance {
                        let prev_sum: f64 = rows.iter().filter_map(|x| x.get("balance").and_then(Value::as_f64)).sum();
                        total_balance = checkin::round4(prev_sum + b);
                    }
                }
                if smode != "reuse-cookie" {
                    self.logout(&base, &sval, acct_proxy.as_deref(), &mut net).await;
                }
                if row_ok {
                    any_ok = true;
                }
                let _ = &mut sval;
                rows.push(json!({
                    "name": row_name,
                    "ok": row_ok,
                    "msg": row_msg,
                    "session_mode": smode,
                    "balance": balance,
                }));
            }
            if rows.len() == 1 {
                let r = rows.remove(0);
                let mut res = result.clone();
                res.ok = r.get("ok").and_then(Value::as_bool).unwrap_or(false);
                res.message = r.get("msg").and_then(Value::as_str).unwrap_or("").to_string();
                res.balance = r.get("balance").and_then(Value::as_f64);
                res.session_mode = r.get("session_mode").and_then(Value::as_str).map(str::to_string);
                res.ms = t0.elapsed().as_millis() as u64;
                return res;
            }
            result.ok = any_ok;
            result.message = rows
                .iter()
                .map(|r| r.get("msg").and_then(Value::as_str).unwrap_or("").to_string())
                .collect::<Vec<_>>()
                .join("; ");
            result.balance = Some(checkin::round4(total_balance));
            result.accounts = rows;
            result.session_mode = None;
            result.ms = t0.elapsed().as_millis() as u64;
            return result;
        }

        // ================= 单账号 =================
        let uname = if site.account.trim().is_empty() { username.to_string() } else { site.account.trim().to_string() };
        let pass = if site.password.as_deref().unwrap_or("").is_empty() {
            password.to_string()
        } else {
            site.password.clone().unwrap_or_default()
        };
        let mut proxy: Option<String> = site.proxy.clone().filter(|s| !s.trim().is_empty());
        let rt = self.route_of(&name, Some(&base));
        if proxy.is_none() {
            if rt == Some("proxy") {
                proxy = self.route_proxy_of(&name).or_else(|| self.pick_proxy(&[], Some(false)));
                if proxy.is_none() {
                    proxy = self.pick_proxy(&[], Some(true));
                }
            } else if rt == Some("direct") {
                proxy = None;
            } else {
                proxy = self.pick_proxy(&[], None);
            }
        }
        let kap = cache_key(&name, &uname);
        let site_hdr_raw: Option<&Value> = site
            .header
            .as_deref()
            .or(site.auth_header.as_deref());
        let site_hdr = hdr_name(site_hdr_raw);
        let mut lg = self
            .login(&mut net, &base, &uname, &pass, proxy.as_deref(), pre_get, site_ua, reuse_default, &kap, &site_hdr)
            .await;
        self.route_note(&name, if proxy.is_some() { "proxy" } else { "direct" }, lg.is_some(), proxy.as_deref());
        if let Some((_, Session::NewApiUser { hdr, .. } | Session::ReuseCookie { hdr, .. })) = lg.as_mut() {
            *hdr = site_hdr.clone();
        }
        if lg.is_none() && fast {
            result.message = net.fail_msg("快扫");
            result.ms = t0.elapsed().as_millis() as u64;
            return result;
        }
        if lg.is_none() {
            if proxy.is_some() {
                let ex: Vec<String> = proxy.iter().cloned().collect();
                let alt = self.pick_proxy(&ex, Some(false));
                if let Some((m, s)) = self
                    .login(&mut net, &base, &uname, &pass, alt.as_deref(), pre_get, site_ua, reuse_default, &kap, &site_hdr)
                    .await
                {
                    proxy = alt;
                    lg = Some((m, s));
                }
            } else if site.use_proxy_pool {
                let alt = self.pick_proxy(&[], Some(false));
                if let Some((m, s)) = self
                    .login(&mut net, &base, &uname, &pass, alt.as_deref(), pre_get, site_ua, reuse_default, &kap, "New-Api-User")
                    .await
                {
                    proxy = alt;
                    lg = Some((m, s));
                }
            }
            if lg.is_none() {
                if let Some((m, s)) = self
                    .login(&mut net, &base, &uname, &pass, None, pre_get, site_ua, reuse_default, &kap, &site_hdr)
                    .await
                {
                    proxy = None;
                    lg = Some((m, s));
                }
            }
            if lg.is_none() {
                let alt = self.pick_proxy(&[], Some(false));
                if let Some(alt) = alt {
                    if let Some((m, s)) = self
                        .login(&mut net, &base, &uname, &pass, Some(alt.as_str()), pre_get, site_ua, reuse_default, &kap, &site_hdr)
                        .await
                    {
                        proxy = Some(alt);
                        lg = Some((m, s));
                    }
                }
            }
            self.route_note(&name, if proxy.is_some() { "proxy" } else { "direct" }, lg.is_some(), proxy.as_deref());
            if lg.is_none() {
                result.message = net.fail_msg("可能账号密码不对/验证码");
                result.ms = t0.elapsed().as_millis() as u64;
                return result;
            }
        }
        let (smode, mut sval) = lg.unwrap();
        if (smode == "token" || smode == "reuse-cookie")
            && site.session_revoke != Some(false)
            && self.inner.fanout.get(&site_reg(&base)).copied().unwrap_or(0) >= 5
        {
            if let Some(tok) = Self::jwt_token_of(&sval) {
                self.revoke_others(&base, &tok, site_ua, proxy.as_deref(), &mut net).await;
            }
        }
        let mut balance: Option<f64> = None;
        if let Some((quota, _used)) = self.user_info(&base, &sval, proxy.as_deref(), &mut net).await {
            balance = Some(checkin::round4(quota / 500000.0));
        }
        let mut res_ok = true;
        let mut res_msg = "登录成功".to_string();
        if do_checkin {
            let (ok, msg, after) = self
                .finish_after_login_wrap(&base, smode, &sval, proxy.as_deref(), site_ua, site, true, balance, &mut net)
                .await;
            res_ok = ok;
            res_msg = msg;
            if ok {
                if let Some(a) = after {
                    if a != 0.0 {
                        balance = Some(checkin::round4(a / 500000.0));
                    }
                }
            }
        }
        if smode != "reuse-cookie" {
            self.logout(&base, &sval, proxy.as_deref(), &mut net).await;
        }
        let _ = &mut sval;
        result.ok = res_ok;
        result.message = res_msg;
        result.session_mode = Some(smode.to_string());
        result.balance = balance;
        result.ms = t0.elapsed().as_millis() as u64;
        result
    }

    fn jwt_token_of(s: &Session) -> Option<String> {
        match s {
            Session::Token(t) => Some(t.clone()),
            Session::ReuseCookie { token, .. } if !token.is_empty() => Some(token.clone()),
            _ => None,
        }
    }

    /// `newapi-jwt` fork：/api/user/login → access_token，Bearer + New-Api-User 签到。
    async fn newapi_jwt_run(
        &self,
        site: &CheckinSite,
        username: &str,
        password: &str,
        do_checkin: bool,
    ) -> CheckinResult {
        let t0 = Instant::now();
        let name = site.name.clone();
        let mut base = site.base_url.trim().trim_end_matches('/').to_string();
        if !base.is_empty() && !base.to_lowercase().starts_with("http") {
            base = format!("https://{}", base.trim_start_matches('/'));
        }
        let kind = checkin::site_kind(&site.r#type).to_string();
        if base.is_empty() {
            return CheckinResult {
                name,
                ok: false,
                message: "缺少 base_url".into(),
                kind,
                ms: t0.elapsed().as_millis() as u64,
                ..Default::default()
            };
        }
        let px = |p: Option<&str>| -> Option<String> {
            let mut s = p.unwrap_or("").trim().to_string();
            if let Some(r) = s.strip_prefix("http://") {
                s = r.to_string();
            } else if let Some(r) = s.strip_prefix("https://") {
                s = r.to_string();
            }
            if s.is_empty() || s.contains("://") { None } else { Some(s) }
        };
        let client_for = |proxy: Option<&str>| -> Arc<reqwest::Client> {
            match proxy {
                Some(p) => self.inner.http.client(Some(&format!("http://{p}"))),
                None => self.inner.http.client(None),
            }
        };
        let mut accs: Vec<(String, String, String, Option<String>)> = Vec::new();
        if !site.accounts.is_empty() {
            for a in &site.accounts {
                let un = if a.username.is_empty() {
                    if !site.account.is_empty() { site.account.clone() } else { username.to_string() }
                } else { a.username.clone() };
                let pw = if a.password.is_empty() {
                    if site.password.as_deref().unwrap_or("").is_empty() { password.to_string() } else { site.password.clone().unwrap_or_default() }
                } else { a.password.clone() };
                let uid = a.user_id.as_deref().map(value_text).unwrap_or_default().trim().to_string();
                accs.push((un, pw, uid, a.proxy.clone()));
            }
        } else {
            let un = if !site.account.is_empty() {
                site.account.clone()
            } else if let Some(u) = site.username.as_deref().filter(|s| !s.is_empty()) {
                u.to_string()
            } else { username.to_string() };
            let pw = if site.password.as_deref().unwrap_or("").is_empty() { password.to_string() } else { site.password.clone().unwrap_or_default() };
            accs.push((un, pw, String::new(), None));
        }
        let mut msgs: Vec<String> = Vec::new();
        let mut ok_any = false;
        let mut total_balance: Option<f64> = None;
        let mut acc_rows: Vec<Value> = Vec::new();
        for (un, pw, mut uid, aproxy) in accs {
            if un.trim().is_empty() || pw.is_empty() {
                msgs.push("缺账号/密码".into());
                acc_rows.push(json!({"name": trunc(&un, 60), "ok": false, "msg": "缺账号/密码", "balance": null}));
                continue;
            }
            let mut proxies: Vec<Option<String>> = vec![None];
            let mut seen: Vec<String> = Vec::new();
            if let Some(p) = px(aproxy.as_deref()) {
                if !seen.contains(&p) { seen.push(p.clone()); proxies.push(Some(p)); }
            }
            for _ in 0..3 {
                if let Some(p) = px(self.pick_proxy(&[], None).as_deref()) {
                    if !seen.contains(&p) { seen.push(p.clone()); proxies.push(Some(p)); }
                }
            }
            let mut token: Option<String> = None;
            let mut login_j: Option<Value> = None;
            let mut work_proxy: Option<String> = None;
            let mut last_st = 0u16;
            let mut last_body = String::new();
            for pxo in &proxies {
                let client = client_for(pxo.as_deref());
                let body = json!({"username": un, "password": pw});
                let (st, text) = req_jwt(&client, &base, "/api/user/login", Some(&body), None, "").await;
                last_st = st;
                last_body = text.clone();
                if st == 200 {
                    let lj: Option<Value> = serde_json::from_str(&text).ok();
                    let tk = lj.as_ref().and_then(|j| {
                        let d = j.get("data");
                        if let Some(d) = d.and_then(Value::as_object) {
                            d.get("access_token").or_else(|| d.get("token")).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
                        } else if let Some(d) = d.and_then(Value::as_str) {
                            if d.is_empty() { None } else { Some(d.to_string()) }
                        } else {
                            j.get("access_token").or_else(|| j.get("token")).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
                        }
                    });
                    login_j = lj;
                    if let Some(t) = tk {
                        token = Some(t);
                        work_proxy = pxo.clone();
                        break;
                    }
                }
            }
            let Some(token) = token else {
                let wm = format!("登录失败(http{} {})", last_st, trunc(&last_body, 80));
                msgs.push(wm.clone());
                acc_rows.push(json!({"name": trunc(&un, 60), "ok": false, "msg": wm, "balance": null}));
                continue;
            };
            if uid.is_empty() {
                if let Some(d) = login_j.as_ref().and_then(|j| j.get("data")).and_then(Value::as_object) {
                    if let Some(id) = d.get("id") {
                        let s = value_text(id);
                        if !s.is_empty() && s != "0" { uid = s; }
                    }
                }
            }
            let client = client_for(work_proxy.as_deref());
            let mut ok = false;
            let mut msg = String::new();
            let mut bal: Option<f64> = None;
            if do_checkin {
                for method in ["POST", "GET"] {
                    let data = if method == "POST" { Some(json!({})) } else { None };
                    let (st, body) = req_jwt(&client, &base, "/api/user/checkin", data.as_ref(), Some(&token), &uid).await;
                    let b = body.to_lowercase();
                    let is_ok_json = serde_json::from_str::<Value>(&body).ok().and_then(|j| j.get("success").and_then(Value::as_bool)).unwrap_or(false);
                    if st == 200 && is_ok_json {
                        ok = true;
                        msg = "签到成功".into();
                        break;
                    }
                    if st == 200 && (b.contains("already checked in") || body.contains("已签到")) {
                        ok = true;
                        msg = "今日已签到".into();
                        break;
                    }
                    msg = format!("checkin st{st}");
                    if st != 404 && st != 405 {
                        break;
                    }
                }
            } else {
                ok = true;
                msg = "已登录".into();
            }
            if ok {
                ok_any = true;
                let (st3, body3) = req_jwt(&client, &base, "/api/user/self", None, Some(&token), &uid).await;
                let _ = st3;
                if let Ok(j) = serde_json::from_str::<Value>(&body3) {
                    let q = j.get("data").and_then(|d| d.get("quota")).and_then(secs_f64).unwrap_or(0.0);
                    let b = checkin::round4(q / 500000.0);
                    bal = Some(b);
                    total_balance = Some(match total_balance {
                        Some(t) => t + b,
                        None => b,
                    });
                }
            }
            acc_rows.push(json!({"name": trunc(&un, 60), "ok": ok, "msg": msg, "balance": if ok { bal } else { None }}));
            msgs.push(msg);
        }
        let msg_joined = trunc(&msgs.join("; "), 140);
        CheckinResult {
            name,
            ok: ok_any,
            message: msg_joined,
            kind,
            ms: t0.elapsed().as_millis() as u64,
            session_mode: Some("jwt".into()),
            balance: total_balance,
            accounts: acc_rows,
            rate: site.rate,
        }
    }

    /// `xingya-checkin`：新版每日签到（login → 状态 → claim → key 明文 → 模型列表）。
    async fn xingya_checkin_run(&self, site: &CheckinSite, do_checkin: bool) -> CheckinResult {
        let t0 = Instant::now();
        let name = site.name.clone();
        let base = site.base_url.trim().trim_end_matches('/').to_string();
        let kind = checkin::site_kind(&site.r#type).to_string();
        let client = self.inner.http.client(None);
        let mut accs: Vec<(String, String, String)> = Vec::new();
        if !site.accounts.is_empty() {
            for a in &site.accounts {
                let uid = a.user_id.as_deref().map(value_text).unwrap_or_default();
                accs.push((a.username.clone(), a.password.clone(), uid));
            }
        } else {
            accs.push((site.account.clone(), site.password.clone().unwrap_or_default(), String::new()));
        }
        let mut tok = String::new();
        let mut lastb = String::new();
        for (un, pw, uid0) in &accs {
            let (st, b) = xingya_call(&client, &base, "/api/user/login", Some(json!({"username": un, "password": pw})), None, &[], 30).await;
            lastb = b.clone();
            let d = serde_json::from_str::<Value>(&b).ok().and_then(|j| j.get("data").cloned()).unwrap_or(Value::Null);
            if st == 200 {
                if let Some(t) = d.get("access_token").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    tok = t.to_string();
                    let mut uid = d.get("id").map(value_text).unwrap_or_default();
                    if uid.is_empty() || uid == "0" { uid = uid0.clone(); }
                    if uid.is_empty() {
                        uid = jwt_sub(&tok).unwrap_or_default();
                    }
                    let _ = uid;
                    break;
                }
            }
        }
        if tok.is_empty() {
            return CheckinResult {
                name,
                ok: false,
                message: format!("登录失败: {}", trunc(&lastb, 80)),
                kind,
                ms: t0.elapsed().as_millis() as u64,
                session_mode: None,
                balance: None,
                accounts: vec![],
                rate: site.rate,
            };
        }
        let hdr = vec![("Authorization".to_string(), format!("Bearer {tok}"))];
        let (st, b) = xingya_call(&client, &base, "/api/user/xingya-checkin", None, Some("GET"), &hdr, 30).await;
        let dj = serde_json::from_str::<Value>(&b).ok().unwrap_or(Value::Null);
        let d = dj.get("data").cloned().unwrap_or(Value::Null);
        if st != 200 {
            return CheckinResult {
                name,
                ok: false,
                message: format!("签到状态查询失败: {}", trunc(&b, 80)),
                kind,
                ms: t0.elapsed().as_millis() as u64,
                session_mode: Some("token".into()),
                balance: None,
                accounts: vec![],
                rate: site.rate,
            };
        }
        let tr = d.get("today_record").cloned().unwrap_or(Value::Null);
        let wal = d.get("wallet").cloned().unwrap_or(Value::Null);
        let mut balance: Option<f64> = wal.get("available").and_then(secs_f64);
        let ok: bool;
        let mut msg;
        let mut awarded: f64 = 0.0;
        if do_checkin {
            if tr.get("checked_in").and_then(Value::as_bool) == Some(true) {
                ok = true;
                msg = "今日已签到".to_string();
                awarded = tr.get("quota_awarded").and_then(secs_f64).unwrap_or(0.0);
            } else {
                let (st2, b2) = xingya_call(&client, &base, "/api/user/xingya-daily-claim", Some(json!({})), None, &hdr, 30).await;
                let j = serde_json::from_str::<Value>(&b2).ok().unwrap_or(Value::Null);
                let dd = j.get("data").cloned().unwrap_or(Value::Null);
                let cond = j.get("success").and_then(Value::as_bool) == Some(true) || dd.as_object().map(|o| !o.is_empty()).unwrap_or(false);
                if st2 == 200 && cond {
                    if dd.get("already_claimed").and_then(Value::as_bool) == Some(true) {
                        ok = true;
                        msg = "今日已签到".to_string();
                    } else {
                        ok = true;
                        awarded = dd.get("quota_awarded").and_then(secs_f64).unwrap_or(0.0);
                        msg = format!("签到成功 +{}", show_num(awarded));
                    }
                } else {
                    return CheckinResult {
                        name,
                        ok: false,
                        message: format!("签到失败: {}", trunc(&b2, 80)),
                        kind,
                        ms: t0.elapsed().as_millis() as u64,
                        session_mode: Some("token".into()),
                        balance,
                        accounts: vec![],
                        rate: site.rate,
                    };
                }
            }
        } else {
            ok = true;
            msg = "登录OK(未签到)".to_string();
        }
        if awarded != 0.0 {
            msg.push_str(&format!(" (今日累计 {})", show_num(awarded)));
        }
        // 取签到 token 的明文 key
        let mut tid: i64 = 0;
        let mut hdr = hdr;
        for attempt in 0..3 {
            let (_, b) = xingya_call(&client, &base, "/api/user/xingya-checkin/key", Some(json!({})), None, &hdr, 30).await;
            let j = serde_json::from_str::<Value>(&b).ok().unwrap_or(Value::Null);
            tid = j.get("data").and_then(|d| d.get("token")).and_then(|t| t.get("id")).map(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0)).unwrap_or(0);
            if tid != 0 { break; }
            // relogin
            let mut nt = String::new();
            for (un, pw, _) in &accs {
                let (st2, b2) = xingya_call(&client, &base, "/api/user/login", Some(json!({"username": un, "password": pw})), None, &[], 30).await;
                let d2 = serde_json::from_str::<Value>(&b2).ok().and_then(|j| j.get("data").cloned()).unwrap_or(Value::Null);
                if st2 == 200 {
                    if let Some(t) = d2.get("access_token").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                        nt = t.to_string();
                        break;
                    }
                }
            }
            if !nt.is_empty() {
                hdr = vec![("Authorization".to_string(), format!("Bearer {nt}"))];
            }
            if attempt < 2 {
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
        let mut key = String::new();
        if tid != 0 {
            for p in [format!("/api/token/{tid}/key"), format!("/api/token/{tid}")] {
                let is_key = p.ends_with("/key");
                let (_, b) = xingya_call(&client, &base, &p, if is_key { Some(json!({})) } else { None }, Some(if is_key { "POST" } else { "GET" }), &hdr, 30).await;
                let j = serde_json::from_str::<Value>(&b).ok().unwrap_or(Value::Null);
                let k = j.get("data").and_then(|d| d.get("key")).and_then(Value::as_str).unwrap_or("").to_string();
                if k.len() >= 30 && !k.contains('*') {
                    key = k;
                    break;
                }
            }
        }
        let _ = key;
        // 末尾补余额 / 当月额度
        let (_, b) = xingya_call(&client, &base, "/api/user/xingya-checkin", None, Some("GET"), &hdr, 30).await;
        if let Ok(j) = serde_json::from_str::<Value>(&b) {
            if let Some(d2) = j.get("data") {
                if let Some(av) = d2.get("wallet").and_then(|w| w.get("available")).and_then(secs_f64) {
                    if av != 0.0 { balance = Some(av); }
                }
            }
        }
        CheckinResult {
            name,
            ok,
            message: msg,
            kind,
            ms: t0.elapsed().as_millis() as u64,
            session_mode: Some("token".into()),
            balance,
            accounts: vec![],
            rate: site.rate,
        }
    }
}

/// v0.2.658：路由表超限裁剪时需删除的条数（纯函数）—— `len.saturating_sub(3500)`。
///
/// 与 `trim_route_data` 内旧内联式 `data.len().saturating_sub(3500)` 全 `usize` 域逐位一致：
/// `len <= 3500` 返回 0（`len == 3500` 恰为 0），超出返回 `len - 3500`，饱和减不会下溢。
pub fn v658_route_drop_count(len: usize) -> usize {
    len.saturating_sub(3500)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "gw_ckeng_{}_{}",
            tag,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn cache_key_keeps_unicode_and_safe_chars() {
        assert_eq!(cache_key("站点A", "u@x.com"), "站点A.u@x.com");
        assert_eq!(cache_key("a/b:c", "d e"), "a_b_c.d_e");
        assert_eq!(cache_key("..", "x-y_z"), "...x-y_z");
    }

    #[test]
    fn hdr_name_maps_all_shapes() {
        assert_eq!(hdr_name(Some(&json!("X-Token"))), "X-Token");
        assert_eq!(hdr_name(Some(&json!("  "))), "New-Api-User");
        assert_eq!(hdr_name(Some(&json!({"X-User": ""}))), "X-User");
        assert_eq!(hdr_name(Some(&json!(["" , "X-A"]))), "X-A");
        assert_eq!(hdr_name(Some(&json!(5))), "New-Api-User");
        assert_eq!(hdr_name(None), "New-Api-User");
    }

    #[test]
    fn fail_msg_and_note_why_match_python() {
        let mut n = Net::default();
        assert_eq!(n.fail_msg(""), "登录失败");
        assert_eq!(n.fail_msg("快扫"), "登录失败(快扫)");
        n.note_why("http429 限流");
        n.note_why("第二次不该覆盖");
        assert_eq!(n.why, "http429 限流");
        assert_eq!(n.fail_msg("快扫"), "登录失败(快扫)(http429 限流)");
        let mut n2 = Net::default();
        n2.note_why(&"x".repeat(200));
        assert_eq!(n2.why.chars().count(), 100);
    }

    #[test]
    fn altcha_solve_finds_number_for_known_hash() {
        // 真值：sha256("salt" + "7")
        let target = {
            let mut h = Sha256::new();
            h.update(b"salt7");
            format!("{:x}", h.finalize())
        };
        assert_eq!(altcha_solve("salt", &target, 50), Some(7));
        assert_eq!(altcha_solve("salt", "deadbeef", 50), None);
    }

    #[test]
    fn show_num_and_jwt_sub() {
        assert_eq!(show_num(500000.0), "500000");
        assert_eq!(show_num(1.5), "1.5");
        // {"sub": 42}
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(br#"{"sub":42}"#);
        let tok = format!("eyJhbGciOiJIUzI1NiJ9.{payload}.sig");
        assert_eq!(jwt_sub(&tok).as_deref(), Some("42"));
        assert_eq!(jwt_sub("not-a-jwt"), None);
    }

    #[test]
    fn route_decision_prefers_evidence_and_flips_on_failures() {
        let dir = tmp_dir("route");
        let http = Arc::new(HttpPool::new().unwrap());
        // 注：route_of 在 route_all 里按文件 mtime / 60s 缓存；这里直接写盘前先
        // 构造全新引擎实例，避免缓存干扰。
        std::fs::write(
            dir.join("_ck_route.json"),
            serde_json::to_vec(&json!({
                "a": {"d_n": 3, "d_ok": 0, "p_n": 2, "p_ok": 2},
                "b": {"d_n": 2, "d_ok": 2, "p_n": 1, "p_ok": 0},
                "c": {"d_n": 1, "d_ok": 0, "p_n": 2, "p_ok": 0},
                "d": {"d_n": 1, "d_ok": 0, "p_n": 1, "p_ok": 0, "mode": "direct", "ok_n": 0, "fail_n": 3},
                "e": {"mode": "proxy", "ok_n": 5, "fail_n": 1}
            }))
            .unwrap(),
        )
        .unwrap();
        let eng = EngineCtx::new(dir.clone(), http.clone(), &[]);
        assert_eq!(eng.route_of("a", None), Some("proxy"));
        assert_eq!(eng.route_of("b", None), Some("direct"));
        // 两边都没成功过：谁失败得少走谁（c: d_n=1 < p_n=2 → direct）
        assert_eq!(eng.route_of("c", None), Some("direct"));
        assert_eq!(eng.route_of("d", None), Some("proxy"));
        assert_eq!(eng.route_of("e", None), Some("proxy"));
        assert_eq!(eng.route_of("zzz", None), None);
        // route_note 记一次成功，重复到刷盘阈值（32 次）触发 flush 后写盘
        for _ in 0..32 {
            eng.route_note("e", "direct", true, None);
        }
        let disk: Value =
            serde_json::from_slice(&std::fs::read(dir.join("_ck_route.json")).unwrap()).unwrap();
        let e = disk.get("e").unwrap();
        assert_eq!(e.get("mode").and_then(Value::as_str), Some("direct"));
        assert_eq!(e.get("d_n").and_then(Value::as_u64), Some(32));
        assert_eq!(e.get("d_ok").and_then(Value::as_u64), Some(32));
        // Python 口径：ok 分支先置 fail_n=0，随后没带 proxy 且 prev==mode 再 +1 → 1
        assert_eq!(e.get("fail_n").and_then(Value::as_u64), Some(1));
        // 原文件里的 a/b/c/d 仍在（合并而非覆盖）
        assert!(disk.get("a").is_some() && disk.get("d").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pick_proxy_uses_pool_round_robin_and_excludes_hosts() {
        let dir = tmp_dir("pick");
        let http = Arc::new(HttpPool::new().unwrap());
        std::fs::write(
            dir.join("_ovs_proxies.json"),
            serde_json::to_vec(&json!({
                "proxies": [
                    {"proxy": "http://1.1.1.1:80"},
                    {"proxy": "2.2.2.2:81"},
                    {"proxy": "3.3.3.3:82"}
                ]
            }))
            .unwrap(),
        )
        .unwrap();
        let eng = EngineCtx::new(dir.clone(), http, &[]);
        let lst = eng.ovs_list();
        assert_eq!(lst, vec!["1.1.1.1:80".to_string(), "2.2.2.2:81".into(), "3.3.3.3:82".into()]);
        // allow_direct=True 直接返回 None
        assert_eq!(eng.pick_proxy(&[], Some(true)), None);
        // allow_direct=False，排除首个 host 后只在剩余两个里轮转
        let a = eng.pick_proxy(&["http://1.1.1.1:80".to_string()], Some(false)).unwrap();
        let b = eng.pick_proxy(&["http://1.1.1.1:80".to_string()], Some(false)).unwrap();
        assert_ne!(a, "1.1.1.1:80");
        assert_ne!(b, "1.1.1.1:80");
        assert_ne!(a, b);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sessions_cache_roundtrip_and_sanitize() {
        let dir = tmp_dir("sess");
        let http = Arc::new(HttpPool::new().unwrap());
        let eng = EngineCtx::new(dir.clone(), http, &[]);
        let key = cache_key("站 a/b", "user@x");
        assert!(!key.contains('/'));
        assert_eq!(eng.sess_load(&key), (String::new(), String::new()));
        eng.sess_save(&key, "sid=abc; c=d", "42");
        assert_eq!(eng.sess_load(&key), ("sid=abc; c=d".to_string(), "42".to_string()));
        eng.sess_save(&key, "", "99"); // 空 cookie 不写
        assert_eq!(eng.sess_load(&key).1, "42");
        assert!(dir.join("sessions_cache").join(format!("{key}.cookie")).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refresh_origin_candidates_order_and_dedupe() {
        let dir = tmp_dir("origin");
        let http = Arc::new(HttpPool::new().unwrap());
        let _eng = EngineCtx::new(dir.clone(), http, &[]);
        let c = EngineCtx::refresh_origin_candidates("https://api.foo.example.com/", "https://web.foo.example.com");
        assert_eq!(c[0], "https://web.foo.example.com");
        assert_eq!(c[1], "https://api.foo.example.com");
        assert!(c.contains(&"https://example.com".to_string()));
        assert!(c.contains(&"https://www.example.com".to_string()));
        assert!(c.contains(&"https://app.example.com".to_string()));
        assert_eq!(c.last().unwrap(), "");
        let n = c.len();
        let mut uniq = c.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(uniq.len(), n, "候选必须去重");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn http_proxy_normalization() {
        assert_eq!(http_proxy(None), None);
        assert_eq!(http_proxy(Some("  ")), None);
        assert_eq!(http_proxy(Some("socks5://1.2.3.4:1080")), None);
        assert_eq!(http_proxy(Some("http://1.2.3.4:80")).as_deref(), Some("http://1.2.3.4:80"));
        assert_eq!(http_proxy(Some("1.2.3.4:80")).as_deref(), Some("http://1.2.3.4:80"));
    }

    #[test]
    fn v566_http_proxy_strips_bom_and_drops_empty_host() {
        // 手算：无 BOM 常规值逐字保持旧口径。
        assert_eq!(http_proxy(None), None);
        assert_eq!(http_proxy(Some("  ")), None);
        assert_eq!(http_proxy(Some("socks5://1.2.3.4:1080")), None);
        assert_eq!(http_proxy(Some("http://1.2.3.4:80")).as_deref(), Some("http://1.2.3.4:80"));
        assert_eq!(http_proxy(Some("1.2.3.4:80")).as_deref(), Some("http://1.2.3.4:80"));
        // 新增：前导 BOM 剥离后与无 BOM 同结果。
        assert_eq!(http_proxy(Some("\u{feff}http://1.2.3.4:80")).as_deref(), Some("http://1.2.3.4:80"));
        assert_eq!(http_proxy(Some("\u{feff} 1.2.3.4:80 ")).as_deref(), Some("http://1.2.3.4:80"));
        assert_eq!(http_proxy(Some("\u{feff}")), None);
        // 退化值：scheme 后空 host / 纯空白 host → None（不再拼出裸 "http://"）。
        assert_eq!(http_proxy(Some("http://")), None);
        assert_eq!(http_proxy(Some("https://   ")), None);
        // socks 仍优先返回 None（大小写无关）。
        assert_eq!(http_proxy(Some("SOCKS5://1.2.3.4:1080")), None);
    }

    #[test]
    fn route_flush_merges_external_disk_changes() {
        let dir = tmp_dir("routemerge");
        let http = Arc::new(HttpPool::new().unwrap());
        std::fs::write(
            dir.join("_ck_route.json"),
            serde_json::to_vec(&json!({"a": {"mode": "direct", "ts": 100}})).unwrap(),
        )
        .unwrap();
        let eng = EngineCtx::new(dir.clone(), http, &[]);
        assert_eq!(eng.route_of("a", None), Some("direct"));
        // 外部（Python 轮）改了磁盘：修改 mtime/len 都变，next note 后刷盘要合并
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(
            dir.join("_ck_route.json"),
            serde_json::to_vec(&json!({
                "a": {"mode": "direct", "ts": 100},
                "ext_new": {"mode": "proxy", "ts": 200},
                "ext_newer": {"mode": "proxy", "ts": 9999999999u64}
            }))
            .unwrap(),
        )
        .unwrap();
        for i in 0..32 {
            eng.route_note(&format!("m{i}"), "direct", true, None);
        }
        let disk: Value =
            serde_json::from_slice(&std::fs::read(dir.join("_ck_route.json")).unwrap()).unwrap();
        assert!(disk.get("a").is_some());
        assert!(disk.get("ext_new").is_some());
        // 外部更新的时间戳不会被内存旧记录盖掉
        assert_eq!(
            disk.get("ext_newer").and_then(|v| v.get("mode")).and_then(Value::as_str),
            Some("proxy")
        );
        assert!(disk.get("m31").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn jar_absorb_replaces_and_merges() {
        let mut jar: Jar = vec![("a".into(), "1".into()), ("b".into(), "2".into())];
        jar_absorb(&mut jar, &[("a=9; Path=/".into(), String::new()), ("c=3; HttpOnly".into(), String::new())]);
        assert_eq!(jar_str(&jar), "a=9; b=2; c=3");
        let merged = jar_merge_cookie_str("x=1; a=1", &[("a=9; Path=/".into(), String::new()), ("c=3".into(), String::new())]);
        assert_eq!(merged, "x=1; a=9; c=3");
    }

    #[test]
    fn secs_f64_rejects_non_finite_strings_and_keeps_finite_values() {
        // v0.2.522：非有限字符串不得经 `as i64` 变成 i64::MAX 污染路由计数/额度。
        assert_eq!(secs_f64(&json!(3)), Some(3.0));
        assert_eq!(secs_f64(&json!(2.5)), Some(2.5));
        assert_eq!(secs_f64(&json!(" 3.25 ")), Some(3.25));
        assert_eq!(secs_f64(&json!("42")), Some(42.0));
        for bad in [
            json!("inf"),
            json!("-inf"),
            json!("Infinity"),
            json!("NaN"),
            json!("nan"),
            json!("1e999"),
            json!("9".repeat(400)),
            json!("bad"),
            json!(""),
            json!(null),
            json!(true),
            json!([1]),
        ] {
            assert_eq!(secs_f64(&bad), None, "{bad}");
        }
    }

    #[test]
    fn show_num_sanitizes_non_finite_and_keeps_finite_format() {
        // v0.2.523：非有限值不再拼出 "NaN"/"inf"。
        assert_eq!(show_num(f64::NAN), "0");
        assert_eq!(show_num(f64::INFINITY), "0");
        assert_eq!(show_num(f64::NEG_INFINITY), "0");
        // 有限值保持既有格式：整数不带小数点、小数原样。
        assert_eq!(show_num(500000.0), "500000");
        assert_eq!(show_num(1.5), "1.5");
        assert_eq!(show_num(0.0), "0");
        assert_eq!(show_num(-0.0), "0");
        assert_eq!(show_num(-2.5), "-2.5");
        assert_eq!(show_num(123.456), "123.456");
    }

    #[test]
    fn v542_route_counter_next_saturates_at_i64_max_and_keeps_normal_values() {
        // 缺失 / 非有限 → 旧值 0 → 1（与旧 `.unwrap_or(0.0) as i64 + 1` 同口径）。
        assert_eq!(route_counter_next(None), 1);
        assert_eq!(route_counter_next(Some(&json!("NaN"))), 1);
        assert_eq!(route_counter_next(Some(&json!("inf"))), 1);
        // 正常数值：整数、字符串小数都按 `as i64` 截断后 +1。
        assert_eq!(route_counter_next(Some(&json!(0))), 1);
        assert_eq!(route_counter_next(Some(&json!(32))), 33);
        assert_eq!(route_counter_next(Some(&json!(" 5.9 "))), 6);
        // 负数仍按截断后 +1（旧行为不变：-5 → -4）。
        assert_eq!(route_counter_next(Some(&json!(-5))), -4);
        // 极端旧值：+1 饱和在 i64::MAX，不再溢出 panic 或回绕成负数。
        assert_eq!(route_counter_next(Some(&json!(i64::MAX))), i64::MAX);
        assert_eq!(route_counter_next(Some(&json!(5e30))), i64::MAX);
        // 9e15 在 i64 范围内，等价于 9_000_000_000_000_000 + 1。
        assert_eq!(route_counter_next(Some(&json!(9e15))), 9_000_000_000_000_001);
    }

    #[test]
    fn v544_trim_route_data_keeps_newest_and_protects_keep() {
        // 小表不裁剪。
        let mut small: Map<String, Value> = Map::new();
        small.insert("a".into(), json!({"ts": 1}));
        assert_eq!(EngineCtx::trim_route_data(&mut small, "a"), 0);
        assert_eq!(small.len(), 1);

        // 4001 条：k0000..k4000。初始 ts = 下标 i；再把 k0001..k0005 的 ts 改成 0
        // （制造与 keep 并列最旧 ts 的候选，用来验证 tie-break 按 key 升序）。
        let mut data: Map<String, Value> = Map::new();
        for i in 0..4001u64 {
            data.insert(format!("k{i:04}"), json!({"ts": i, "mode": "direct"}));
        }
        for i in 1..=5u64 {
            data.insert(format!("k{i:04}"), json!({"ts": 0}));
        }
        // keep = k0000（ts=0 最旧之一）。drop_n = 4001 - 3500 = 501。
        // 候选按 (ts, key) 升序：ts=0 的 k0001..k0005（5 条），再 ts=6..=501 的 k0006..k0501（496 条）；
        // 共删 501 条，剩 keep + ts=502..4000 共 1 + 3499 = 3500 条。
        let removed = EngineCtx::trim_route_data(&mut data, "k0000");
        assert_eq!(removed, 501);
        assert_eq!(data.len(), 3500);
        // keep 必须在（即使 ts=0 最小，旧实现会把它优先淘汰）。
        assert!(data.contains_key("k0000"), "keep 必须保留");
        for i in 1..=5u64 {
            assert!(!data.contains_key(&format!("k{i:04}")), "k{i:04} 应被淘汰");
        }
        assert!(!data.contains_key("k0501"), "ts=501 应被淘汰");
        assert!(data.contains_key("k0502"), "ts=502 应保留");
        assert!(data.contains_key("k4000"), "最新一条必须保留");
        // 刚好 3500 条的边界不再触发裁剪。
        assert_eq!(EngineCtx::trim_route_data(&mut data, "k4000"), 0);
        assert_eq!(data.len(), 3500);
        // 3501 条时只删最旧的 1 条（keep 为最新条）。候选里 ts=0 有 k0000 与 zzz，
        // 按 key 升序先淘汰 k0000，zzz 保留。
        data.insert("zzz".into(), json!({"ts": 0}));
        assert_eq!(data.len(), 3501);
        assert_eq!(EngineCtx::trim_route_data(&mut data, "k4000"), 1);
        assert_eq!(data.len(), 3500);
        assert!(!data.contains_key("k0000"), "ts=0 且 key 最小的 k0000 应被淘汰");
        assert!(data.contains_key("zzz"), "同 ts 下 key 更大的 zzz 保留");
    }

    // ---------- v0.2.562：host_of 去 FQDN 尾点 ----------

    #[test]
    fn v562_host_of_trims_trailing_dot_and_keeps_normal_hosts() {
        assert_eq!(host_of("https://api.example.com:8443/v1"), "api.example.com");
        assert_eq!(host_of("  HTTPS://Example.COM/path  "), "example.com");
        assert_eq!(host_of("user:pw@host.example.com:443"), "host.example.com");
        assert_eq!(host_of("https://[::1]:8080/x"), "[::1]");
        assert_eq!(host_of("https://example.com./v1"), "example.com");
        assert_eq!(host_of("example.com."), "example.com");
        assert_eq!(host_of(""), "");
        // site_reg 同样跟随去尾点。
        assert_eq!(site_reg("https://api.example.com./v1"), "example.com");
    }

    // ---------- v0.2.580：路由计数 / 磁盘 ts 的 u64 读取抽成纯函数 v580_secs_to_u64 ----------
    #[test]
    fn v580_secs_to_u64_matches_inline_formula_and_guards_edges() {
        use super::v580_secs_to_u64;
        // 常规 JSON 数字：与旧写法 `as u64` 截断口径逐位一致（100.9 → 100）。
        for n in [0u64, 1, 59, 100, 1_800_000_000] {
            let v = json!({ "ts": n });
            let old = v.get("ts").and_then(secs_f64).unwrap_or(0.0) as u64;
            assert_eq!(v580_secs_to_u64(v.get("ts")), old, "n={n}");
            assert_eq!(v580_secs_to_u64(v.get("ts")), n);
        }
        for n in [9_007_199_254_740_992u64, 9_007_199_254_740_994] {
            let v = json!({ "ts": n });
            let old = v.get("ts").and_then(secs_f64).unwrap_or(0.0) as u64;
            assert_eq!(v580_secs_to_u64(v.get("ts")), old, "n={n}");
        }
        assert_eq!(v580_secs_to_u64(Some(&json!(9_007_199_254_740_992u64))), 9_007_199_254_740_992);
        // 3000 秒：JSON 数字、浮点、带空白数字串三种形态一致。
        assert_eq!(v580_secs_to_u64(Some(&json!(3000))), 3000);
        assert_eq!(v580_secs_to_u64(Some(&json!(" 3000 "))), 3000);
        assert_eq!(v580_secs_to_u64(Some(&json!(3000.5))), 3000);
        for f in [0.9_f64, 1.0, 7.25, 100.9, 1_800_000_000.75] {
            let v = json!({ "ts": f });
            let old = v.get("ts").and_then(secs_f64).unwrap_or(0.0) as u64;
            assert_eq!(v580_secs_to_u64(v.get("ts")), old, "f={f}");
        }
        // 手算：100.9 → 100；7.25 → 7；0.9 → 0。
        assert_eq!(v580_secs_to_u64(Some(&json!(100.9))), 100);
        assert_eq!(v580_secs_to_u64(Some(&json!(7.25))), 7);
        assert_eq!(v580_secs_to_u64(Some(&json!(0.9))), 0);
        // 数字字符串：先 trim 再解析（与 secs_f64 同口径）。
        assert_eq!(v580_secs_to_u64(Some(&json!(" 42 "))), 42);
        assert_eq!(v580_secs_to_u64(Some(&json!("100.9"))), 100);
        assert_eq!(v580_secs_to_u64(Some(&json!("abc"))), 0);
        // 缺失 / 空 / 非数字类型：0。
        assert_eq!(v580_secs_to_u64(None), 0);
        assert_eq!(v580_secs_to_u64(Some(&json!(null))), 0);
        assert_eq!(v580_secs_to_u64(Some(&json!(true))), 0);
        assert_eq!(v580_secs_to_u64(Some(&json!({}))), 0);
        // 负数 / 非有限：0（非有限经 secs_f64 已被过滤，负数由守卫拦截）。
        assert_eq!(v580_secs_to_u64(Some(&json!(-1.0))), 0);
        assert_eq!(v580_secs_to_u64(Some(&json!(-0.5))), 0);
        assert_eq!(v580_secs_to_u64(Some(&json!("-9"))), 0);
        assert_eq!(v580_secs_to_u64(Some(&json!("NaN"))), 0);
        assert_eq!(v580_secs_to_u64(Some(&json!("inf"))), 0);
        // 越界：≥ u64::MAX 量级（含 JSON 大数）归 0，不 panic、不回绕。
        assert_eq!(v580_secs_to_u64(Some(&json!(1.0e20))), 0);
        assert_eq!(v580_secs_to_u64(Some(&json!("1e30"))), 0);
        assert_eq!(v580_secs_to_u64(Some(&json!(u64::MAX))), 0);
        // 常规大值（远小于 2^53）保持精确。
        assert_eq!(v580_secs_to_u64(Some(&json!(1_800_000_000_000u64))), 1_800_000_000_000);
    }

    // ---------- v0.2.593：route_of 成功率比较纯函数 v593_route_ok_ratio ----------

    #[test]
    fn v593_route_ok_ratio_branches() {
        // 手算：常规非负输入与旧内联式 `ok as f64 / n.max(1).max(1) as f64` 逐位一致。
        // 9/10 = 0.9（f64 二进制表示比较用 to_bits 与内联式对齐）。
        assert_eq!(v593_route_ok_ratio(9, 10).to_bits(), (9.0_f64 / 10.0_f64).to_bits());
        assert_eq!(v593_route_ok_ratio(1, 2), 0.5);
        assert_eq!(v593_route_ok_ratio(3, 4), 0.75);
        assert_eq!(v593_route_ok_ratio(5, 5), 1.0);
        assert_eq!(v593_route_ok_ratio(0, 5), 0.0);
        // 与旧内联式逐位一致（含较大、非整数精度不易直读的比值）。
        for (ok, n) in [(0i64, 1i64), (1, 1), (7, 9), (100, 300), (999, 1000), (123456, 654321)] {
            let old = ok as f64 / n.max(1).max(1) as f64;
            assert_eq!(v593_route_ok_ratio(ok, n).to_bits(), old.to_bits(), "ok={ok} n={n}");
        }
        // 分母退化：n == 0 / 负数按 max(1) 视作 1（与旧写法同口径），不会除零变 Inf/NaN。
        assert_eq!(v593_route_ok_ratio(5, 0), 5.0);
        assert_eq!(v593_route_ok_ratio(5, -7), 5.0);
        assert!(v593_route_ok_ratio(1, 0).is_finite());
        assert_eq!(v593_route_ok_ratio(0, 0), 0.0);
        // 负 ok（异常外部数据）按 0 计（守卫），结果不为负。
        assert_eq!(v593_route_ok_ratio(-3, 10), 0.0);
        assert_eq!(v593_route_ok_ratio(i64::MIN, 10), 0.0);
        assert_eq!(v593_route_ok_ratio(i64::MIN, i64::MIN), 0.0);
        // 极值：不 panic、结果有限且与旧式 i64::MAX 行为一致（i64::MAX as f64 / 1.0）。
        assert!(v593_route_ok_ratio(i64::MAX, i64::MAX).is_finite());
        assert_eq!(v593_route_ok_ratio(i64::MAX, i64::MAX), 1.0);
        assert_eq!(v593_route_ok_ratio(i64::MAX, 1), i64::MAX as f64);
        // 典型路由场景比较：proxy 3/4=0.75 > direct 2/4=0.5 → proxy 胜出。
        assert!(v593_route_ok_ratio(3, 4) > v593_route_ok_ratio(2, 4));
        // 相等（含 0/0 与 0/5）按旧式 `pr > dr` 为 false → 走 direct。
        assert!(!(v593_route_ok_ratio(0, 0) > v593_route_ok_ratio(0, 5)));
    }

    // ---------- v0.2.652：DNS fake-ip 前缀判定纯函数 ----------
    #[test]
    fn v652_fakeip_prefix_matches_inline_and_edges() {
        use super::v652_fakeip_prefix;
        // 198.18.0.0/15 两段前缀（含 198.18. / 198.19.）命中。
        assert!(v652_fakeip_prefix("198.18.0.1"));
        assert!(v652_fakeip_prefix("198.19.255.255"));
        assert!(v652_fakeip_prefix("198.18."));
        assert!(v652_fakeip_prefix("198.19."));
        assert!(v652_fakeip_prefix("198.18.0.1 "));
        // 前缀残缺 / 邻段 / 带前导空格 / 含 IPv6 映射均不命中。
        assert!(!v652_fakeip_prefix(""));
        assert!(!v652_fakeip_prefix("198.18"));
        assert!(!v652_fakeip_prefix("198.180.0.1"));
        assert!(!v652_fakeip_prefix("198.20.0.1"));
        assert!(!v652_fakeip_prefix("2198.18.1"));
        assert!(!v652_fakeip_prefix("1981.8.0.1"));
        assert!(!v652_fakeip_prefix(" 198.18.0.1"));
        assert!(!v652_fakeip_prefix("::ffff:198.18.0.1"));
        // 与旧内联表达式逐值一致。
        let cases = [
            "",
            "198.18.0.1",
            "198.19.0.1",
            "198.18.",
            "198.19.",
            "198.18",
            "198.180.0.1",
            "198.20.0.1",
            "2198.18.1",
            "::ffff:198.18.0.1",
            "127.0.0.1",
        ];
        for ip in cases {
            let old = ip.starts_with("198.18.") || ip.starts_with("198.19.");
            assert_eq!(v652_fakeip_prefix(ip), old, "ip={ip}");
        }
        // json 布尔放进对象里取字段。
        let obj = json!({
            "fake": v652_fakeip_prefix("198.19.1.2"),
            "real": v652_fakeip_prefix("198.20.1.2")
        });
        assert_eq!(obj["fake"].as_bool(), Some(true));
        assert_eq!(obj["real"].as_bool(), Some(false));
    }

    // ---------- v0.2.658：v658_route_drop_count（len.saturating_sub(3500)） ----------
    #[test]
    fn v658_route_drop_count_matches_inline_saturating_sub() {
        let vals = [
            0usize,
            1,
            100,
            3499,
            3500,
            3501,
            4000,
            4001,
            10_000,
            usize::MAX - 1,
            usize::MAX,
        ];
        let mut zero = 0usize;
        let mut pos = 0usize;
        for v in vals {
            let old = v.saturating_sub(3500);
            assert_eq!(v658_route_drop_count(v), old, "v={v}");
            if v658_route_drop_count(v) == 0 {
                zero += 1;
            } else {
                pos += 1;
            }
        }
        // Python 逐值实算：11 个样本中 0..=3500 共 5 个返回 0，其余 6 个为正的 len-3500。
        assert_eq!(vals.len(), 11);
        assert_eq!(zero, 5);
        assert_eq!(pos, 6);
        // 边界：3500 恰为 0，3501 → 1，u64 末值饱和减结果与旧式一致。
        assert_eq!(v658_route_drop_count(0), 0);
        assert_eq!(v658_route_drop_count(3500), 0);
        assert_eq!(v658_route_drop_count(3501), 1);
        assert_eq!(v658_route_drop_count(4001), 501);
        assert_eq!(v658_route_drop_count(usize::MAX), usize::MAX - 3500);
        // 与旧内联在 trim 场景的数值对齐：4001 条 → 删 501 剩 3500 条；3500 条 → 删 0 条。
        assert_eq!(4001usize - v658_route_drop_count(4001), 3500);
        assert_eq!(3500usize - v658_route_drop_count(3500), 3500);
        // json 数值放进对象里取字段。
        let obj = json!({
            "exact": v658_route_drop_count(3500),
            "over": v658_route_drop_count(4001),
            "huge": v658_route_drop_count(usize::MAX),
        });
        assert_eq!(obj["exact"].as_u64(), Some(0));
        assert_eq!(obj["over"].as_u64(), Some(501));
        assert!(obj["huge"].is_u64());
    }
}
