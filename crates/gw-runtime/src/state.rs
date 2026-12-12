//! 运行时状态：账号/组/模型的健康度与并发计数。
//!
//! 设计目标：单次选号只做几十次原子读 + 一次小锁，不做字符串比较以外的分配，
//! 这样即便 16000 组 × 16000 账号的全池扫描也能在亚毫秒级完成。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;

use gw_core::model::model_key;

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 冷却/黑名单的秒级时间常量，全部来自生产环境实测值。
pub mod ttl {
    /// 账号↔出口 IP 绑定时长
    pub const BIND: u64 = 30 * 60;
    /// 单个代理失败后的短拉黑
    pub const PROXY_BAD: u64 = 180;
    /// 同一出口连续不通满 5 次 → 长拉黑
    pub const PROXY_BLACKLIST: u64 = 6 * 3600;
    /// 401/403 密钥失效冷却
    pub const AUTH_COOL: u64 = 180;
    /// 429 限速冷却（限速通常是短窗口，长了白废账号）
    pub const RATE_COOL: u64 = 15;
    /// 429 后的静默期：这期间不排除，只排到队尾
    pub const RATE_QUIET: u64 = 10;
    /// 账号×模型 判定"没有该模型"的静默期
    pub const MODEL_BAD: u64 = 1800;
    /// 同账号同模型连续 3 次都说没有 → 长时间不再碰
    pub const MODEL_BAD_HARD: u64 = 4 * 3600;
    /// 连续失败 5 次 → 摘除 2 小时
    pub const QUARANTINE_MID: u64 = 2 * 3600;
    /// 连续失败 8 次 → 摘除 6 小时
    pub const QUARANTINE_HARD: u64 = 6 * 3600;
    /// 主力组"冷却中仍可垫底接棒"的窗口
    pub const FUNNEL_SOFT: u64 = 10;
    /// 粘滞会话（同 prompt_cache_key 尽量同账号）时长
    pub const STICKY: u64 = 3600;
}

/// 单账号运行时状态。
pub struct AcctState {
    /// 账号名（配置里的稳定标识）
    pub name: String,
    /// 正在处理的请求数（最小连接数调度的核心指标）
    pub inflight: AtomicU32,
    pub ok: AtomicU64,
    pub fail: AtomicU64,
    /// 连续失败次数（成功后清零）
    pub consec_fail: AtomicU32,
    /// 硬冷却截止（毫秒时间戳，0=无）
    pub cool_until: AtomicU64,
    /// 限速冷却截止
    pub rate_until: AtomicU64,
    /// 最近一次 429 的时间（用于"排到队尾"而不是排除）
    pub last_429: AtomicU64,
    /// 窗口内的成功/失败（每 60 秒一个桶，共 10 桶 = 近 10 分钟成功率）
    pub window: Mutex<HealthWindow>,
    /// 账号×模型 黑名单：归一模型 key → (截止毫秒, 连续次数)
    pub model_bad: Mutex<HashMap<String, (u64, u32)>>,
    /// 被选中次数（累计）
    pub picks: AtomicU64,
    /// 最近一次被选中的时间（毫秒），用于突发公平性
    pub last_pick: AtomicU64,
    /// 最近一次成功的往返耗时（毫秒，0=还没测过）
    pub last_ms: AtomicU64,
}

impl AcctState {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            inflight: AtomicU32::new(0),
            ok: AtomicU64::new(0),
            fail: AtomicU64::new(0),
            consec_fail: AtomicU32::new(0),
            cool_until: AtomicU64::new(0),
            rate_until: AtomicU64::new(0),
            last_429: AtomicU64::new(0),
            window: Mutex::new(HealthWindow::default()),
            model_bad: Mutex::new(HashMap::new()),
            picks: AtomicU64::new(0),
            last_pick: AtomicU64::new(0),
            last_ms: AtomicU64::new(0),
        }
    }

    /// 速度因子：快站加权，慢站降权。未测过按 1.0。
    pub fn speed_factor(&self) -> f64 {
        let ms = self.last_ms.load(Ordering::Relaxed);
        if ms == 0 {
            1.0
        } else if ms < 3000 {
            1.5
        } else if ms < 10000 {
            1.0
        } else {
            0.5
        }
    }

    /// 是否在 429 静默期内（该期间只排到队尾，不排除）。
    pub fn in_rate_quiet(&self, now: u64) -> bool {
        let t = self.last_429.load(Ordering::Relaxed);
        t > 0 && now.saturating_sub(t) < ttl::RATE_QUIET * 1000
    }

    pub fn is_hard_cooled(&self, now: u64) -> bool {
        self.cool_until.load(Ordering::Relaxed) > now
    }

    pub fn is_rate_cooled(&self, now: u64) -> bool {
        self.rate_until.load(Ordering::Relaxed) > now
    }

    /// 近 10 分钟成功率（拉普拉斯平滑，新账号按 0.6 起）。
    pub fn health(&self) -> f64 {
        let w = self.window.lock();
        let (ok, fail) = w.totals();
        (ok as f64 + 1.8) / ((ok + fail) as f64 + 3.0)
    }

    /// 近 10 分钟成功率映射到 [0.5, 1.0] 的加权因子（与生产网关同式）。
    ///
    /// `0.5 + 0.5 * clamp((ok - fail) / max(1, ok))`：样本少时不会把新账号打死，
    /// 差站失败多于成功才明显沉底。
    pub fn health_factor(&self) -> f64 {
        let w = self.window.lock();
        let (ok, fail) = w.totals();
        drop(w);
        let ratio = (ok as f64 - fail as f64) / (ok.max(1) as f64);
        0.5 + 0.5 * ratio.clamp(-1.0, 1.0)
    }

    /// 该账号是否被判定为"没有这个模型"。
    pub fn model_blocked(&self, mkey: &str, now: u64) -> bool {
        if mkey.is_empty() {
            return false;
        }
        let g = self.model_bad.lock();
        matches!(g.get(mkey), Some((until, _)) if *until > now)
    }

    pub fn mark_model_bad(&self, model: &str) {
        let mk = model_key(model);
        if mk.is_empty() {
            return;
        }
        let now = now_ms();
        let mut g = self.model_bad.lock();
        if g.len() > 64 {
            g.retain(|_, (until, _)| *until > now);
        }
        let e = g.entry(mk).or_insert((0, 0));
        e.1 = e.1.saturating_add(1);
        e.0 = now + if e.1 >= 3 { ttl::MODEL_BAD_HARD } else { ttl::MODEL_BAD } * 1000;
    }

    pub fn record_ok(&self, _delta_tokens: u64) {
        self.ok.fetch_add(1, Ordering::Relaxed);
        self.consec_fail.store(0, Ordering::Relaxed);
        self.cool_until.store(0, Ordering::Relaxed);
        self.rate_until.store(0, Ordering::Relaxed);
        self.window.lock().record(true);
    }

    /// 记一次成功并带上这次往返耗时（用于速度因子）。
    pub fn record_ok_ms(&self, ms: u64) {
        self.last_ms.store(ms, Ordering::Relaxed);
        self.record_ok(0);
    }

    pub fn record_fail(&self) {
        self.fail.fetch_add(1, Ordering::Relaxed);
        self.window.lock().record(false);
    }

    /// 按错误类别施加冷却。返回该账号是否因此被"摘除"。
    pub fn apply_penalty(&self, kind: gw_core::ErrKind) -> bool {
        // 内容安全拒答是 prompt/输出被站方过滤，与账号健康无关：既不冷却，
        // 也不计入连续失败（否则同一份"过不了"的 prompt 会把好账号一路推到摘除）。
        if matches!(kind, gw_core::ErrKind::Refusal) {
            return false;
        }
        let now = now_ms();
        let cf = self.consec_fail.fetch_add(1, Ordering::Relaxed) + 1;
        match kind {
            gw_core::ErrKind::Auth => {
                self.cool_until
                    .fetch_max(now + ttl::AUTH_COOL * 1000, Ordering::Relaxed);
            }
            gw_core::ErrKind::Rate => {
                self.last_429.store(now, Ordering::Relaxed);
                self.rate_until
                    .fetch_max(now + ttl::RATE_COOL * 1000, Ordering::Relaxed);
            }
            gw_core::ErrKind::NoBalance => {
                // 无余额是确定性失败：长冷却，避免每轮都去撞。
                self.cool_until
                    .fetch_max(now + ttl::QUARANTINE_HARD * 1000, Ordering::Relaxed);
                return true;
            }
            gw_core::ErrKind::Net => {
                self.cool_until
                    .fetch_max(now + ttl::RATE_COOL * 1000, Ordering::Relaxed);
            }
            gw_core::ErrKind::Upstream => {
                if cf >= 3 {
                    self.cool_until
                        .fetch_max(now + ttl::RATE_COOL * 2000, Ordering::Relaxed);
                }
            }
            gw_core::ErrKind::FakeSuccess => {
                // 假成功（200 + 登录页/错误壳）：站点坏了，别把它当可用站。
                if cf >= 2 {
                    self.cool_until
                        .fetch_max(now + ttl::AUTH_COOL * 1000, Ordering::Relaxed);
                }
            }
            // 内容安全拒答是 prompt/输出被站方过滤，与账号健康无关：既不冷却，
            // 也不该累积到摘除阈值（同一份 prompt 换号可能过，账号本身没问题）。
            gw_core::ErrKind::Model | gw_core::ErrKind::Client | gw_core::ErrKind::Refusal => {}
        }
        // 分级摘除：连续失败够多就真的摘出去，别在"冷却→回来→再失败"里打转。
        if cf >= 8 {
            self.cool_until
                .fetch_max(now + ttl::QUARANTINE_HARD * 1000, Ordering::Relaxed);
            return true;
        }
        if cf >= 5 {
            self.cool_until
                .fetch_max(now + ttl::QUARANTINE_MID * 1000, Ordering::Relaxed);
            return true;
        }
        false
    }
}

/// 近 10 分钟的成功/失败滚动窗口。
#[derive(Default)]
pub struct HealthWindow {
    /// (分钟桶序号, 成功数, 失败数)，最多 10 项
    buckets: std::collections::VecDeque<(u64, u32, u32)>,
}

impl HealthWindow {
    fn minute(now: u64) -> u64 {
        now / 60_000
    }

    fn record(&mut self, ok: bool) {
        let now = now_ms();
        let m = Self::minute(now);
        if let Some(last) = self.buckets.back_mut() {
            if last.0 == m {
                if ok {
                    last.1 += 1;
                } else {
                    last.2 += 1;
                }
                return;
            }
        }
        self.buckets.push_back((m, ok as u32, (!ok) as u32));
        while self.buckets.len() > 10 {
            self.buckets.pop_front();
        }
    }

    pub fn totals(&self) -> (u64, u64) {
        let now = Self::minute(now_ms());
        let mut ok = 0u64;
        let mut fail = 0u64;
        for (m, o, f) in &self.buckets {
            if now.saturating_sub(*m) < 10 {
                ok += *o as u64;
                fail += *f as u64;
            }
        }
        (ok, fail)
    }
}

/// 单组运行时状态。
pub struct GroupState {
    pub name: String,
    pub inflight: AtomicU32,
    pub ok: AtomicU64,
    pub fail: AtomicU64,
    /// 近 120 秒的 429 时间戳（组级熔断依据）
    pub rate_win: Mutex<std::collections::VecDeque<u64>>,
    /// 组×模型 熔断：模型 key → 截止毫秒
    pub gm_dead: Mutex<HashMap<String, u64>>,
    /// 粘滞会话：prompt_cache_key → (账号名, 过期毫秒)
    pub sticky: Mutex<HashMap<String, (String, u64)>>,
}

impl GroupState {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            inflight: AtomicU32::new(0),
            ok: AtomicU64::new(0),
            fail: AtomicU64::new(0),
            rate_win: Mutex::new(Default::default()),
            gm_dead: Mutex::new(HashMap::new()),
            sticky: Mutex::new(HashMap::new()),
        }
    }

    pub fn note_rate(&self) {
        let now = now_ms();
        let mut w = self.rate_win.lock();
        w.push_back(now);
        while w.front().is_some_and(|t| now.saturating_sub(*t) > 120_000) {
            w.pop_front();
        }
    }

    pub fn rate_hits_120s(&self) -> usize {
        let now = now_ms();
        let w = self.rate_win.lock();
        w.iter().filter(|t| now.saturating_sub(**t) <= 120_000).count()
    }

    pub fn is_gm_dead(&self, mkey: &str) -> bool {
        if mkey.is_empty() {
            return false;
        }
        let now = now_ms();
        let g = self.gm_dead.lock();
        matches!(g.get(mkey), Some(until) if *until > now)
    }

    pub fn mark_gm_dead(&self, model: &str, ttl_secs: u64) {
        let mk = model_key(model);
        if mk.is_empty() {
            return;
        }
        let now = now_ms();
        let mut g = self.gm_dead.lock();
        if g.len() > 128 {
            g.retain(|_, u| *u > now);
        }
        g.insert(mk, now + ttl_secs * 1000);
    }

    pub fn clear_gm_dead(&self, model: &str) {
        let mk = model_key(model);
        if !mk.is_empty() {
            self.gm_dead.lock().remove(&mk);
        }
    }

    pub fn sticky_get(&self, key: &str) -> Option<String> {
        if key.is_empty() {
            return None;
        }
        let now = now_ms();
        let g = self.sticky.lock();
        g.get(key).and_then(|(n, until)| {
            if *until > now {
                Some(n.clone())
            } else {
                None
            }
        })
    }

    pub fn sticky_set(&self, key: &str, acct: &str) {
        if key.is_empty() {
            return;
        }
        let now = now_ms();
        let mut g = self.sticky.lock();
        if g.len() > 4096 {
            g.retain(|_, (_, until)| *until > now);
        }
        g.insert(
            key.to_string(),
            (acct.to_string(), now + ttl::STICKY * 1000),
        );
    }
}

/// 模型路由计数（面板"哪个模型被谁用过"）。
#[derive(Default, Clone)]
pub struct RouteStat {
    pub attempts: u64,
    pub ok: u64,
    pub last_ts: u64,
    pub last_gid: String,
}

/// 脱敏代理标签（去除账号密码，空值归一为 `direct`）。
pub fn mask_proxy_label(proxy: Option<&str>) -> String {
    let Some(raw) = proxy.map(str::trim).filter(|s| !s.is_empty()) else {
        return "direct".into();
    };
    if let Ok(u) = url::Url::parse(raw) {
        if let Some(h) = u.host_str() {
            return match u.port() {
                Some(p) => format!("{}://{h}:{p}", u.scheme()),
                None => format!("{}://{h}", u.scheme()),
            };
        }
    }
    raw.rsplit('@').next().unwrap_or(raw).chars().take(48).collect()
}

/// 最近调用记录，供面板展示实时流量与全链路诊断。
#[derive(Clone, Default)]
pub struct CallRecord {
    pub ts: u64,
    pub gid: String,
    pub model: String,
    pub account: String,
    pub stream: bool,
    pub ms: u64,
    pub ok: bool,
    pub note: String,
    pub protocol: String,
    pub req_model: String,
    pub real_model: String,
    pub status: u16,
    pub ttft_ms: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cached_tokens: u64,
    pub client_key: String,
    pub proxy: String,
    pub attempt: u8,
    pub err_kind: String,
}

/// 一分钟粒度的时序采样点（面板折线图用）。
#[derive(Default, Clone)]
pub struct Sample {
    pub ts: u64,
    pub ok: u64,
    pub fail: u64,
}

/// 全局运行时状态容器。
pub struct State {
    pub accounts: Mutex<HashMap<String, Arc<AcctState>>>,
    pub groups: Mutex<HashMap<String, Arc<GroupState>>>,
    pub routes: Mutex<HashMap<String, RouteStat>>,
    pub calls: Mutex<std::collections::VecDeque<CallRecord>>,
    pub boot_ts: u64,
    pub req_ok: AtomicU64,
    pub req_fail: AtomicU64,
    pub last_client_ts: AtomicU64,
    /// 被真实请求过的模型（后台探测优先补测它们）
    pub hot_models: Mutex<HashMap<String, u64>>,
    /// 已封存的分钟桶（最多 3 小时）
    pub series: Mutex<std::collections::VecDeque<Sample>>,
    /// 当前这一分钟正在累计的桶
    pub cur: Mutex<Sample>,
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

fn acct_key(gid: &str, name: &str) -> String {
    let mut s = String::with_capacity(gid.len() + name.len() + 1);
    s.push_str(gid);
    s.push('\u{1}');
    s.push_str(name);
    s
}

impl State {
    pub fn new() -> Self {
        Self {
            accounts: Mutex::new(HashMap::new()),
            groups: Mutex::new(HashMap::new()),
            routes: Mutex::new(HashMap::new()),
            calls: Mutex::new(Default::default()),
            boot_ts: now_ms(),
            req_ok: AtomicU64::new(0),
            req_fail: AtomicU64::new(0),
            last_client_ts: AtomicU64::new(0),
            hot_models: Mutex::new(HashMap::new()),
            series: Mutex::new(Default::default()),
            cur: Mutex::new(Sample::default()),
        }
    }

    /// 取（或惰性创建）账号状态。
    pub fn acct(&self, gid: &str, name: &str) -> Arc<AcctState> {
        let k = acct_key(gid, name);
        let mut m = self.accounts.lock();
        m.entry(k)
            .or_insert_with(|| Arc::new(AcctState::new(name)))
            .clone()
    }

    /// 只看不建（面板轮询用，避免为全池账号建状态）。
    pub fn acct_existing(&self, gid: &str, name: &str) -> Option<Arc<AcctState>> {
        self.accounts.lock().get(&acct_key(gid, name)).cloned()
    }

    /// 遍历所有已建状态的账号：`(gid, 账号名, 状态)`。
    ///
    /// 「重新探测密钥」要把所有冷却/拉黑一次性清掉，需要全量遍历。
    /// 用已建状态的集合而不是配置里的账号，是因为没被请求过的账号本来就没冷却。
    pub fn all_accounts(&self) -> Vec<(String, String, Arc<AcctState>)> {
        let mut out = Vec::new();
        for (k, st) in self.accounts.lock().iter() {
            let (gid, name) = match k.split_once('\u{1}') {
                Some((g, n)) => (g.to_string(), n.to_string()),
                None => (String::new(), st.name.clone()),
            };
            out.push((gid, name, st.clone()));
        }
        out
    }

    /// 清掉所有账号的冷却、限速与账号×模型黑名单。
    ///
    /// 对应 Python 面板的「重新探测密钥 / recheck」。使用场景：一批账号的
    /// key 被站方补过额度、或者上游刚恢复，旧的黑名单会把它们继续挡在外面。
    /// 返回被清过惩罚的账号数。
    pub fn clear_penalties(&self) -> usize {
        let mut n = 0usize;
        for (_, _, st) in self.all_accounts() {
            let was = st.cool_until.load(Ordering::Relaxed) != 0
                || st.rate_until.load(Ordering::Relaxed) != 0
                || !st.model_bad.lock().is_empty()
                || st.consec_fail.load(Ordering::Relaxed) > 0;
            st.cool_until.store(0, Ordering::Relaxed);
            st.rate_until.store(0, Ordering::Relaxed);
            st.last_429.store(0, Ordering::Relaxed);
            st.consec_fail.store(0, Ordering::Relaxed);
            st.model_bad.lock().clear();
            if was {
                n += 1;
            }
        }
        // 组级熔断（组×模型）也要一起开闸，否则账号虽解禁、组仍被挡
        for g in self.groups.lock().values() {
            g.gm_dead.lock().clear();
            g.rate_win.lock().clear();
        }
        n
    }

    pub fn group(&self, gid: &str) -> Arc<GroupState> {
        let mut m = self.groups.lock();
        m.entry(gid.to_string())
            .or_insert_with(|| Arc::new(GroupState::new(gid)))
            .clone()
    }

    pub fn record_route(&self, model: &str, gid: &str, ok: bool) {
        let mut m = self.routes.lock();
        if m.len() > 4096 {
            m.retain(|_, v| v.last_ts + 30 * 24 * 3600 * 1000 > now_ms());
        }
        let e = m.entry(model.to_string()).or_default();
        e.attempts += 1;
        if ok {
            e.ok += 1;
        }
        e.last_ts = now_ms();
        e.last_gid = gid.to_string();
    }

    pub fn push_call(&self, rec: CallRecord) {
        let mut q = self.calls.lock();
        q.push_back(rec);
        while q.len() > 200 {
            q.pop_front();
        }
    }

    pub fn clear_calls(&self) {
        self.calls.lock().clear();
    }

    /// 记一次结果进分钟桶（跨分钟自动封存，最多保留 3 小时）。
    pub fn bump_series(&self, ok: bool) {
        let now = now_ms() / 1000;
        let bucket = now - now % 60;
        let mut cur = self.cur.lock();
        if cur.ts != bucket {
            if cur.ts != 0 {
                let mut s = self.series.lock();
                s.push_back(cur.clone());
                while s.len() > 180 {
                    s.pop_front();
                }
            }
            cur.ts = bucket;
            cur.ok = 0;
            cur.fail = 0;
        }
        if ok {
            cur.ok += 1;
        } else {
            cur.fail += 1;
        }
    }

    /// 取最近 `minutes` 分钟的采样点（含当前分钟）。
    pub fn series(&self, minutes: u64) -> Vec<Sample> {
        let now = now_ms() / 1000;
        let from = (now - now % 60).saturating_sub(minutes * 60);
        let mut out: Vec<Sample> = self
            .series
            .lock()
            .iter()
            .filter(|s| s.ts >= from)
            .cloned()
            .collect();
        let cur = self.cur.lock().clone();
        if cur.ts >= from && cur.ts != 0 {
            out.push(cur);
        }
        out
    }

    pub fn note_hot_model(&self, model: &str) {
        if model.is_empty() {
            return;
        }
        let mut m = self.hot_models.lock();
        if m.len() > 512 {
            m.clear();
        }
        m.insert(model.to_string(), now_ms());
    }
}

/// 毫秒时间戳（对外别名，避免各模块各写一份）。
pub fn now_millis() -> u64 {
    now_ms()
}
