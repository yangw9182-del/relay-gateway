//! 站点×模型 30 天历史成功率与小时级 Token 统计。
//!
//! 启动时如果配置目录旁存在 Python 版留下的 `stats_history.json`，
//! 会把近 30 天桶载入内存，并在每次转发请求结束时实时累加，
//! 让 `/api/stats/matrix` 与 `/api/stats/tokentrend` 与 Python 版保持同构。
//!
//! v0.2.570：`stats_history.json` 解析抽成 `parse_history_map` 并先剥 UTF-8 BOM（带 BOM 的合法历史不再整份丢弃），空白/无 BOM 逐字节沿用旧行为。
//! v0.2.578：生成 / 端到端 TPS 内联式抽成 `v578_tps_from_tokens_ms`（常规正数逐位不变，非有限或非正耗时按 0）。
//! v0.2.579：成功率百分比与窗口均值速率两条内联式分别抽成 `v579_ratio_pct_1dp` / `v579_avg_rate_2dp`（常规有限输入逐位不变，非有限/非正分母安全回落 0）。
//! v0.2.580：matrix / tokentrend 两处窗口小时数内联式抽成 `v580_win_hours`（常规有限窗口逐位不变，上限 cap=0 安全返回 0）。

use std::collections::{HashMap, VecDeque};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;
use serde::Serialize;

const MAX_HIST_HOURS: u64 = 30 * 24;
pub(crate) const MAX_TOK_HOURS: u64 = 120 * 24;

fn now_hour() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() / 3600)
        .unwrap_or(0)
}

/// 一次调度尝试的路由样本（v0.2.487：统计口径与成熟网关对齐）。
#[derive(Debug, Clone, Copy, Default)]
pub struct RouteSample {
    /// 是否属于主力组（入口组 `sensenova` + 所有 `tier=fast` 启用组）。
    pub primary: bool,
    pub ok: bool,
    /// 本次尝试耗时（流式=首字 TTFT，非流式=整包耗时）。
    pub ms: u64,
    pub stream: bool,
    /// 仅流式成功为真首字延迟；非流式与失败一律 0（不再拿整包耗时冒充首字）。
    pub ttft_ms: u64,
    /// 请求级总耗时（含之前失败尝试与退避，直到本次成功/最终失败）。
    pub total_ms: u64,
    /// 生成阶段耗时：流式 = total_ms - ttft_ms；非流式 = total_ms。
    pub gen_ms: u64,
    /// 第几次尝试（1 = 一次成功；>1 记为被抢救回来的请求）。
    pub attempt: u8,
    pub completion_tokens: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RouteMetric {
    pub primary_attempts: u64,
    pub primary_ok: u64,
    pub other_attempts: u64,
    pub other_ok: u64,
    /// 真首字延迟累计（仅流式成功且 ttft_ms > 0）。
    pub ttft_sum_ms: u64,
    pub ttft_n: u64,
    pub primary_ttft_sum_ms: u64,
    pub primary_ttft_n: u64,
    pub other_ttft_sum_ms: u64,
    pub other_ttft_n: u64,
    /// 成功请求的端到端耗时（仅 ok 请求，含重试等待）。
    pub ok_lat_sum_ms: u64,
    pub ok_lat_n: u64,
    /// 最近 256 条成功耗时样本（算 p50 / p90 / p95）。
    #[serde(skip)]
    pub ok_lats: VecDeque<u32>,
    /// attempt > 1 的成功请求数（被前序失败尝试救回来的请求）。
    pub rec_ok: u64,
    /// 最终失败的请求数。
    pub final_fail: u64,
    /// 生成 token 数（completion_tokens）与生成期耗时累计，用于聚合 TPS = Σtokens / Σgen_ms。
    pub comp_tokens: u64,
    pub gen_ms_sum: u64,
    pub primary_tokens: u64,
    pub other_tokens: u64,
}

impl RouteMetric {
    pub const LAT_RING: usize = 256;

    /// 百分比（0–100，保留 1 位小数）；分母为 0 或结果非有限时返回 0。
    pub fn pct(num: u64, den: u64) -> f64 {
        if den == 0 {
            return 0.0;
        }
        // v0.2.535：先除后乘，中间值保持在 [0, 1000] 量级（常规输入结果与旧写法一致），
        // 再用 is_finite 兜底，保证返回值永不出现 NaN / ±Inf（serde_json 对非有限值会序列化成 null）。
        let v = ((num as f64) / (den as f64) * 1000.0).round() / 10.0;
        if v.is_finite() {
            v
        } else {
            0.0
        }
    }

    /// 近邻秩百分位：p ∈ (0,100]。
    pub fn percentile_sorted(v: &[u32], p: f64) -> u64 {
        if v.is_empty() {
            return 0;
        }
        // NaN / 负值 / 0 百分位夹到首个元素，+Inf / >=100 夹到末元素。
        if p.is_nan() || p <= 0.0 {
            return v[0] as u64;
        }
        if p >= 100.0 {
            return *v.last().unwrap_or(&0) as u64;
        }
        let n = v.len();
        // v0.2.535：先算 ceil 并校验有限且 >= 1 再转 usize，避免 `as usize` 对非有限/越界值
        // 静默饱和（NaN→0、+Inf→usize::MAX）后还要依赖 saturating_sub / min 兜底。
        let raw = (p / 100.0 * n as f64).ceil();
        let idx = if raw.is_finite() && raw >= 1.0 {
            // raw <= n（p < 100 已在上方拦截），`raw as usize` 不会超过 n。
            (raw as usize).saturating_sub(1).min(n - 1)
        } else {
            0
        };
        v[idx] as u64
    }

    pub fn lat_percentile(&self, p: f64) -> u64 {
        let mut v: Vec<u32> = self.ok_lats.iter().copied().collect();
        v.sort_unstable();
        Self::percentile_sorted(&v, p)
    }
}

#[derive(Default)]
struct Inner {
    /// `(gid, model, hour) -> (ok, fail)`，按字符串池共享 `Arc<str>` 节省内存
    hist: HashMap<(Arc<str>, Arc<str>, u64), (u64, u64)>,
    /// `hour -> (tokens, reqs)`，趋势图只按小时汇总，避免每小时都存冗余 gid/model 键
    tok: HashMap<u64, (u64, u64)>,
    /// `(utc_day, gid) -> tokens`
    day_gid_tokens: HashMap<(Box<str>, Arc<str>), u64>,
    /// 最近一次 `record_tokens` 写入的 UTC 日；跨天时据此清理旧的 `day_gid_tokens` 键。
    tok_day: Option<Box<str>>,
    /// `model -> RouteMetric` (本次启动主力/其它路由统计与首字均值)
    routes: HashMap<String, RouteMetric>,
}

fn intern_str(pool: &mut HashMap<String, Arc<str>>, s: &str) -> Arc<str> {
    if let Some(existing) = pool.get(s) {
        return existing.clone();
    }
    let arc: Arc<str> = Arc::from(s);
    pool.insert(s.to_string(), arc.clone());
    arc
}

fn utc_day_str() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

pub struct HistStore {
    inner: Mutex<Inner>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MatrixRow {
    pub gid: String,
    pub model: String,
    pub ok: u64,
    pub fail: u64,
    pub rate: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrendPoint {
    pub hour: u64,
    pub ts: u64,
    pub tokens: u64,
    pub reqs: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrendSummary {
    pub series: Vec<TrendPoint>,
    pub total_tokens: u64,
    pub total_reqs: u64,
    pub max_tokens: u64,
    pub avg_tps: f64,
    /// v0.2.508 新增（仅新增字段）：实际覆盖的小时桶数（降采样后）与有效窗口秒数。
    /// 旧 `avg_tps` 分母沿用请求的 `win_secs.max(1)` 保持向后兼容，新前端可按需改用这两个字段自算。
    pub bucket_count: usize,
    pub span_secs: u64,
}

/// v0.2.570：解析历史统计文件字节流；容忍 Windows 记事本写入的 UTF-8 BOM。
/// 无 BOM 时切片与旧 `from_slice(&raw)` 逐字节一致；空/纯空白/损坏仍返回 None。
fn parse_history_map(raw: &[u8]) -> Option<HashMap<String, [u64; 2]>> {
    let raw = raw.strip_prefix(&[0xEFu8, 0xBB, 0xBF][..]).unwrap_or(raw);
    if raw.iter().all(|b| b.is_ascii_whitespace()) {
        return None;
    }
    serde_json::from_slice::<HashMap<String, [u64; 2]>>(raw).ok()
}

/// v0.2.578：Token 吞吐（TPS = tokens × 1000 / 毫秒，保留两位小数）。
/// 任一输入非有限或任一耗时（毫秒分母）非正返回 0.0；计算或四舍五入后非有限返回 0.0。
/// 正常正有限输入与旧内联式 `(tokens * 1000 / ms * 100).round() / 100` 逐位一致。
fn v578_tps_from_tokens_ms(tokens: f64, ms: f64) -> f64 {
    if !tokens.is_finite() || !ms.is_finite() || tokens <= 0.0 || ms <= 0.0 {
        return 0.0;
    }
    let raw = tokens * 1000.0 / ms;
    if !raw.is_finite() {
        return 0.0;
    }
    let v = (raw * 100.0).round() / 100.0;
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// v0.2.579：成功率百分比（0–100，保留 1 位小数），即 `((num * 100 / den) * 10).round() / 10`。
/// 常规有限正分母输入与旧内联式逐位一致；分母 <= 0 返回 0.0；任一输入非有限返回 0.0；
/// 计算或四舍五入后非有限（溢出成 ±Inf / NaN）回落 0.0。
fn v579_ratio_pct_1dp(num: f64, den: f64) -> f64 {
    if !num.is_finite() || !den.is_finite() || den <= 0.0 {
        return 0.0;
    }
    let raw = num * 100.0 / den;
    if !raw.is_finite() {
        return 0.0;
    }
    let v = (raw * 10.0).round() / 10.0;
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// v0.2.579：窗口均值速率（保留 2 位小数），即 `(total / secs * 100).round() / 100`。
/// 常规有限正窗口输入与旧内联式逐位一致；窗口秒数 <= 0 或任一输入非有限返回 0.0；
/// 计算或四舍五入后非有限回落 0.0。
fn v579_avg_rate_2dp(total: f64, secs: f64) -> f64 {
    if !total.is_finite() || !secs.is_finite() || total <= 0.0 || secs <= 0.0 {
        return 0.0;
    }
    let raw = total / secs;
    if !raw.is_finite() {
        return 0.0;
    }
    let v = (raw * 100.0).round() / 100.0;
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// v0.2.580：把窗口秒数换算成小时桶数并夹到 `[1, cap]`，即 `(win_secs.max(3600) / 3600).clamp(1, cap)`。
/// 常规有限窗口与旧内联式逐位一致；`cap == 0` 时返回 0（不再让 `clamp(1, 0)` 在 debug 下 panic）；
/// 结果始终落在 `[0, cap]`，极大 `win_secs`（含 u64::MAX）不会生成超长桶序列。
fn v580_win_hours(win_secs: u64, cap: u64) -> u64 {
    if cap == 0 {
        return 0;
    }
    (win_secs.max(3600) / 3600).clamp(1, cap)
}

/// v0.2.582：趋势降采样步长 `ceil(len / points)`，至少 1。
/// 常规 `len > points > 0` 与旧内联式逐位一致；`points == 0` / `len == 0` /
/// `len <= points` 一律返回 1（`chunks(0)` 会 panic，这里结构上杜绝）；
/// 极端 `len`（如 usize::MAX）经 f64 饱和转换不会回绕成 0。
fn v582_downsample_step(len: usize, points: usize) -> usize {
    if len == 0 || points == 0 || len <= points {
        return 1;
    }
    let ratio = len as f64 / points as f64;
    if !ratio.is_finite() || ratio <= 1.0 {
        return 1;
    }
    let step = ratio.ceil() as usize;
    step.max(1)
}

/// v0.2.648：历史小时桶是否越出保留窗口（纯函数，`HistStore::open` 两处内联
/// `h > cur_h || cur_h.saturating_sub(h) > cap` 抽离）。
///
/// 全 u64 域与旧内联式逐位一致：
/// - `h > cur_h`（未来小时桶 / 时钟回拨脏文件）→ `true`（丢弃）；
/// - `h <= cur_h` 且 `cur_h - h > cap`（差严格大于窗口上限）→ `true`；
/// - 差恰等 `cap`（边界，含 `cap = 0` 且 `h == cur_h`）→ `false`（保留在窗口内）。
/// 全程 `u64` 比较 + 饱和减，无溢出、无非有限值（NaN/Inf）路径。
pub fn v648_hist_bucket_out_of_window(h: u64, cur_h: u64, cap: u64) -> bool {
    h > cur_h || cur_h.saturating_sub(h) > cap
}

impl HistStore {
    pub fn open(path: &Path) -> Self {
        let mut inner = Inner::default();
        if let Ok(raw) = std::fs::read(path) {
            let cur_h = now_hour();
            // 直接反序列化成定长数组，避免构建整棵 serde_json::Value 树造成的启动堆峰值
            if let Some(map) = parse_history_map(&raw) {
                let mut pool: HashMap<String, Arc<str>> = HashMap::new();
                for (k, [a, b]) in map {
                    if let Some(rest) = k.strip_prefix("T|") {
                        let Some((_, h_str)) = rest.rsplit_once('|') else {
                            continue;
                        };
                        let Ok(h) = h_str.parse::<u64>() else { continue };
                        // 未来小时桶（时钟回拨/脏文件）不能永久驻留：旧条件只看
                        // cur_h.saturating_sub(h)，未来值恒为 0 永不淘汰。
                        if v648_hist_bucket_out_of_window(h, cur_h, MAX_TOK_HOURS) {
                            continue;
                        }
                        let e = inner.tok.entry(h).or_insert((0, 0));
                        e.0 = e.0.saturating_add(a);
                        e.1 = e.1.saturating_add(b);
                    } else {
                        let Some((gm, h_str)) = k.rsplit_once('|') else {
                            continue;
                        };
                        let Ok(h) = h_str.parse::<u64>() else { continue };
                        if v648_hist_bucket_out_of_window(h, cur_h, MAX_HIST_HOURS) {
                            continue;
                        }
                        if let Some((gid, model)) = gm.split_once('|') {
                            let ga = intern_str(&mut pool, gid);
                            let ma = intern_str(&mut pool, model);
                            inner.hist.insert((ga, ma, h), (a, b));
                        }
                    }
                }
                inner.hist.shrink_to_fit();
                inner.tok.shrink_to_fit();
            }
        }
        Self {
            inner: Mutex::new(inner),
        }
    }

    pub fn record(&self, gid: &str, model: &str, ok: bool) {
        if gid.is_empty() || model.is_empty() {
            return;
        }
        let h = now_hour();
        let mut g = self.inner.lock();
        let e = g
            .hist
            .entry((Arc::from(gid), Arc::from(model), h))
            .or_insert((0, 0));
        if ok {
            e.0 = e.0.saturating_add(1);
        } else {
            e.1 = e.1.saturating_add(1);
        }
    }

    pub fn record_tokens(&self, gid: &str, _model: &str, tokens: u64) {
        if gid.is_empty() {
            return;
        }
        let h = now_hour();
        let day: Box<str> = utc_day_str().into_boxed_str();
        let mut g = self.inner.lock();
        // v0.2.507：day_used 只读当前 UTC 日；跨天后旧日的 `(utc_day, gid)` 永远不再命中，
        // 不清会随天数×gid 数无界累积。每天首次写入时剔除旧日键（热路径仍是一次比较）。
        if g.tok_day.as_deref() != Some(day.as_ref()) {
            g.day_gid_tokens.retain(|(d, _), _| d.as_ref() == day.as_ref());
            g.tok_day = Some(day.clone());
        }
        let e = g.tok.entry(h).or_insert((0, 0));
        e.0 = e.0.saturating_add(tokens);
        e.1 = e.1.saturating_add(1);
        let d = g.day_gid_tokens.entry((day, Arc::from(gid))).or_insert(0);
        *d = d.saturating_add(tokens);
    }

    pub fn day_used(&self, gid: &str) -> u64 {
        let day: Box<str> = utc_day_str().into_boxed_str();
        let g = self.inner.lock();
        g.day_gid_tokens
            .get(&(day, Arc::from(gid)))
            .copied()
            .unwrap_or(0)
    }

    pub fn record_route(&self, model: &str, s: &RouteSample) {
        if model.is_empty() {
            return;
        }
        let mut g = self.inner.lock();
        let rm = g.routes.entry(model.to_string()).or_default();
        if s.primary {
            rm.primary_attempts = rm.primary_attempts.saturating_add(1);
            if s.ok {
                rm.primary_ok = rm.primary_ok.saturating_add(1);
            }
        } else {
            rm.other_attempts = rm.other_attempts.saturating_add(1);
            if s.ok {
                rm.other_ok = rm.other_ok.saturating_add(1);
            }
        }
        if !s.ok {
            return;
        }
        if s.ttft_ms > 0 {
            rm.ttft_sum_ms = rm.ttft_sum_ms.saturating_add(s.ttft_ms);
            rm.ttft_n = rm.ttft_n.saturating_add(1);
            if s.primary {
                rm.primary_ttft_sum_ms = rm.primary_ttft_sum_ms.saturating_add(s.ttft_ms);
                rm.primary_ttft_n = rm.primary_ttft_n.saturating_add(1);
            } else {
                rm.other_ttft_sum_ms = rm.other_ttft_sum_ms.saturating_add(s.ttft_ms);
                rm.other_ttft_n = rm.other_ttft_n.saturating_add(1);
            }
        }
        if s.total_ms > 0 {
            rm.ok_lat_sum_ms = rm.ok_lat_sum_ms.saturating_add(s.total_ms);
            rm.ok_lat_n = rm.ok_lat_n.saturating_add(1);
            if rm.ok_lats.len() >= RouteMetric::LAT_RING {
                rm.ok_lats.pop_front();
            }
            rm.ok_lats.push_back(s.total_ms.min(u32::MAX as u64) as u32);
        }
        if s.attempt > 1 {
            rm.rec_ok = rm.rec_ok.saturating_add(1);
        }
        if s.completion_tokens > 0 {
            rm.comp_tokens = rm.comp_tokens.saturating_add(s.completion_tokens);
            rm.gen_ms_sum = rm.gen_ms_sum.saturating_add(s.gen_ms);
            if s.primary {
                rm.primary_tokens = rm.primary_tokens.saturating_add(s.completion_tokens);
            } else {
                rm.other_tokens = rm.other_tokens.saturating_add(s.completion_tokens);
            }
        }
    }

    /// 请求最终失败（该模型记一次）。
    pub fn record_final_fail(&self, model: &str) {
        if model.is_empty() {
            return;
        }
        let mut g = self.inner.lock();
        let e = g.routes.entry(model.to_string()).or_default();
        e.final_fail = e.final_fail.saturating_add(1);
    }

    fn aggregate_locked(g: &Inner) -> (RouteMetric, Vec<u32>) {
        let mut m = RouteMetric::default();
        let mut all_lats: Vec<u32> = Vec::new();
        for rm in g.routes.values() {
            m.primary_attempts = m.primary_attempts.saturating_add(rm.primary_attempts);
            m.primary_ok = m.primary_ok.saturating_add(rm.primary_ok);
            m.other_attempts = m.other_attempts.saturating_add(rm.other_attempts);
            m.other_ok = m.other_ok.saturating_add(rm.other_ok);
            m.ttft_sum_ms = m.ttft_sum_ms.saturating_add(rm.ttft_sum_ms);
            m.ttft_n = m.ttft_n.saturating_add(rm.ttft_n);
            m.primary_ttft_sum_ms = m.primary_ttft_sum_ms.saturating_add(rm.primary_ttft_sum_ms);
            m.primary_ttft_n = m.primary_ttft_n.saturating_add(rm.primary_ttft_n);
            m.other_ttft_sum_ms = m.other_ttft_sum_ms.saturating_add(rm.other_ttft_sum_ms);
            m.other_ttft_n = m.other_ttft_n.saturating_add(rm.other_ttft_n);
            m.ok_lat_sum_ms = m.ok_lat_sum_ms.saturating_add(rm.ok_lat_sum_ms);
            m.ok_lat_n = m.ok_lat_n.saturating_add(rm.ok_lat_n);
            m.rec_ok = m.rec_ok.saturating_add(rm.rec_ok);
            m.final_fail = m.final_fail.saturating_add(rm.final_fail);
            m.comp_tokens = m.comp_tokens.saturating_add(rm.comp_tokens);
            m.gen_ms_sum = m.gen_ms_sum.saturating_add(rm.gen_ms_sum);
            m.primary_tokens = m.primary_tokens.saturating_add(rm.primary_tokens);
            m.other_tokens = m.other_tokens.saturating_add(rm.other_tokens);
            all_lats.extend(rm.ok_lats.iter().copied());
        }
        all_lats.sort_unstable();
        (m, all_lats)
    }

    /// 全模型聚合 SLA 口径（面板总览用）。
    pub fn overall(&self) -> Value {
        let g = self.inner.lock();
        let (m, all_lats) = Self::aggregate_locked(&g);
        Self::overall_from_metric(&m, &all_lats)
    }

    fn overall_from_metric(m: &RouteMetric, all_lats: &[u32]) -> Value {
        let attempts = m.primary_attempts.saturating_add(m.other_attempts);
        let ok = m.primary_ok.saturating_add(m.other_ok);
        let ttft_avg = if m.ttft_n > 0 { m.ttft_sum_ms / m.ttft_n } else { 0 };
        let p_ttft = if m.primary_ttft_n > 0 { m.primary_ttft_sum_ms / m.primary_ttft_n } else { 0 };
        let o_ttft = if m.other_ttft_n > 0 { m.other_ttft_sum_ms / m.other_ttft_n } else { 0 };
        let ok_avg = if m.ok_lat_n > 0 { m.ok_lat_sum_ms / m.ok_lat_n } else { 0 };
        // v0.2.578：生成 / 端到端 TPS 改走 v578_tps_from_tokens_ms（常规正数结果逐位不变，非有限按 0）。
        let gen_tps = v578_tps_from_tokens_ms(m.comp_tokens as f64, m.gen_ms_sum as f64);
        let e2e_tps = v578_tps_from_tokens_ms(m.comp_tokens as f64, m.ok_lat_sum_ms as f64);
        let fail_req = m.rec_ok.saturating_add(m.final_fail);
        // v0.2.500（仅新增字段，向后兼容）：
        // - fail / fail_pct：尝试级失败数与失败率（= 100 - success_pct），方便画仪表盘；
        // - avg_ms：尝试级均值耗时（成功耗时累计 / 全部尝试数），与旧字段 ok_avg_ms（只算成功）互补。
        let fail_attempts = attempts.saturating_sub(ok);
        let avg_ms = if attempts > 0 {
            m.ok_lat_sum_ms / attempts
        } else {
            0
        };
        json!({
            "attempts": attempts,
            "ok": ok,
            "success_pct": RouteMetric::pct(ok, attempts),
            "fail": fail_attempts,
            "fail_pct": RouteMetric::pct(fail_attempts, attempts),
            "avg_ms": avg_ms,
            "primary_attempts": m.primary_attempts,
            "primary_ok": m.primary_ok,
            "other_attempts": m.other_attempts,
            "other_ok": m.other_ok,
            "primary_success_pct": RouteMetric::pct(m.primary_ok, m.primary_attempts),
            "other_success_pct": RouteMetric::pct(m.other_ok, m.other_attempts),
            "primary_share_pct": RouteMetric::pct(m.primary_ok, ok),
            "other_share_pct": RouteMetric::pct(m.other_ok, ok),
            "primary_token_share_pct": RouteMetric::pct(
                m.primary_tokens,
                m.primary_tokens.saturating_add(m.other_tokens),
            ),
            "ttft_avg_ms": ttft_avg,
            "ttft_n": m.ttft_n,
            "primary_ttft_avg_ms": p_ttft,
            "other_ttft_avg_ms": o_ttft,
            "ok_avg_ms": ok_avg,
            "ok_n": m.ok_lat_n,
            "t2s_p50_ms": RouteMetric::percentile_sorted(&all_lats, 50.0),
            "t2s_p90_ms": RouteMetric::percentile_sorted(&all_lats, 90.0),
            "t2s_p95_ms": RouteMetric::percentile_sorted(&all_lats, 95.0),
            // v0.2.508 新增（仅新增字段）：全模型聚合补 p99，与 callhist / CallSummaryAcc 口径一致。
            "t2s_p99_ms": RouteMetric::percentile_sorted(&all_lats, 99.0),
            "recovered": m.rec_ok,
            "final_fail": m.final_fail,
            "recovery_rate_pct": RouteMetric::pct(m.rec_ok, fail_req),
            "gen_tps": gen_tps,
            "e2e_tps": e2e_tps,
            "completion_tokens": m.comp_tokens,
        })
    }

    pub fn route_detail(&self, model: &str) -> Option<RouteMetric> {
        let g = self.inner.lock();
        g.routes.get(model).cloned()
    }

    /// v0.2.510：返回全模型聚合 SLA + 逐模型 SLA（按 attempts 降序、模型名升序固定排序）。
    /// 逐模型明细与 `/api/stats.sla` 同口径（尝试级成功率/失败率、TTFT 只算流式成功、
    /// p50/p90/p95/p99 近邻秩），供前端按模型下钻；旧 `sla` 字段保持不变。
    /// 调用方：`/api/stats` 的 `sla` + 新增 `sla_by_model`。
    pub fn route_stats(&self) -> (Value, Vec<Value>) {
        let g = self.inner.lock();
        let (m, all_lats) = Self::aggregate_locked(&g);
        let overall = Self::overall_from_metric(&m, &all_lats);
        let mut by_model: Vec<Value> = g
            .routes
            .iter()
            .map(|(model, rm)| {
                let mut row = Self::route_metric_json(rm);
                if let Some(o) = row.as_object_mut() {
                    o.insert("model".into(), json!(model));
                }
                row
            })
            .collect();
        by_model.sort_by(|a, b| {
            b["attempts"]
                .as_u64()
                .cmp(&a["attempts"].as_u64())
                .then_with(|| a["model"].as_str().cmp(&b["model"].as_str()))
        });
        (overall, by_model)
    }

    /// 单模型 SLA 指标（不含 `model` 键；`/api/stats.routes[]`、`/api/stats.sla.by_model[]` 共用）。
    pub fn route_metric_json(rm: &RouteMetric) -> Value {
        let attempts = rm.primary_attempts.saturating_add(rm.other_attempts);
        let ok = rm.primary_ok.saturating_add(rm.other_ok);
        let fail_attempts = attempts.saturating_sub(ok);
        let avg_ms = if attempts > 0 {
            rm.ok_lat_sum_ms / attempts
        } else {
            0
        };
        let ttft_avg = if rm.ttft_n > 0 { rm.ttft_sum_ms / rm.ttft_n } else { 0 };
        let p_ttft = if rm.primary_ttft_n > 0 {
            rm.primary_ttft_sum_ms / rm.primary_ttft_n
        } else {
            0
        };
        let o_ttft = if rm.other_ttft_n > 0 {
            rm.other_ttft_sum_ms / rm.other_ttft_n
        } else {
            0
        };
        let ok_avg = if rm.ok_lat_n > 0 { rm.ok_lat_sum_ms / rm.ok_lat_n } else { 0 };
        let gen_tps = v578_tps_from_tokens_ms(rm.comp_tokens as f64, rm.gen_ms_sum as f64);
        let e2e_tps = v578_tps_from_tokens_ms(rm.comp_tokens as f64, rm.ok_lat_sum_ms as f64);
        let mut lats: Vec<u32> = rm.ok_lats.iter().copied().collect();
        lats.sort_unstable();
        let fail_req = rm.rec_ok.saturating_add(rm.final_fail);
        json!({
            "attempts": attempts,
            "ok": ok,
            "success_pct": RouteMetric::pct(ok, attempts),
            "fail": fail_attempts,
            "fail_pct": RouteMetric::pct(fail_attempts, attempts),
            "avg_ms": avg_ms,
            "primary_attempts": rm.primary_attempts,
            "primary_ok": rm.primary_ok,
            "other_attempts": rm.other_attempts,
            "other_ok": rm.other_ok,
            "primary_success_pct": RouteMetric::pct(rm.primary_ok, rm.primary_attempts),
            "other_success_pct": RouteMetric::pct(rm.other_ok, rm.other_attempts),
            "primary_share_pct": RouteMetric::pct(rm.primary_ok, ok),
            "other_share_pct": RouteMetric::pct(rm.other_ok, ok),
            "primary_token_share_pct": RouteMetric::pct(
                rm.primary_tokens,
                rm.primary_tokens.saturating_add(rm.other_tokens),
            ),
            "ttft_avg_ms": ttft_avg,
            "ttft_n": rm.ttft_n,
            "primary_ttft_avg_ms": p_ttft,
            "other_ttft_avg_ms": o_ttft,
            "ok_avg_ms": ok_avg,
            "ok_n": rm.ok_lat_n,
            "t2s_p50_ms": RouteMetric::percentile_sorted(&lats, 50.0),
            "t2s_p90_ms": RouteMetric::percentile_sorted(&lats, 90.0),
            "t2s_p95_ms": RouteMetric::percentile_sorted(&lats, 95.0),
            "t2s_p99_ms": RouteMetric::percentile_sorted(&lats, 99.0),
            "recovered": rm.rec_ok,
            "final_fail": rm.final_fail,
            "recovery_rate_pct": RouteMetric::pct(rm.rec_ok, fail_req),
            "gen_tps": gen_tps,
            "e2e_tps": e2e_tps,
            "completion_tokens": rm.comp_tokens,
        })
    }

    /// v0.2.510：返回全模型聚合 SLA（与旧 `overall()` 逐字段一致）。
    pub fn overall_with_models(&self) -> (Value, Vec<Value>) {
        self.route_stats()
    }

    pub fn matrix(&self, win_secs: u64) -> Vec<MatrixRow> {
        let cur_h = now_hour();
        // v0.2.524：窗口小时数钳到保留上限 MAX_HIST_HOURS（30 天），
        // 直接调用传入极大 win_secs（如 u64::MAX）不再把全量历史都算进窗口；
        // 常规窗口（>=3600 秒）口径不变。
        // v0.2.580：窗口小时数改走 v580_win_hours（常规值逐位不变，cap=0 安全返回 0）。
        let win_h = v580_win_hours(win_secs, MAX_HIST_HOURS);
        let min_h = cur_h.saturating_sub(win_h);
        let mut agg: HashMap<(Arc<str>, Arc<str>), (u64, u64)> = HashMap::new();
        {
            let g = self.inner.lock();
            for ((gid, model, h), (ok, fail)) in &g.hist {
                // 同时排除窗口之前与未来小时（未来桶不得出现在当前窗口里）。
                if *h < min_h || *h > cur_h {
                    continue;
                }
                // v0.2.516：零计数对不参与聚合（避免产生空行）；正常记录不受影响。
                let (ok, fail) = (*ok, *fail);
                if ok == 0 && fail == 0 {
                    continue;
                }
                let e = agg.entry((gid.clone(), model.clone())).or_insert((0, 0));
                e.0 = e.0.saturating_add(ok);
                e.1 = e.1.saturating_add(fail);
            }
        }
        let mut rows: Vec<MatrixRow> = agg
            .into_iter()
            .filter_map(|((gid, model), (ok, fail))| {
                let tot = ok.saturating_add(fail);
                if tot == 0 {
                    return None;
                }
                // v0.2.579：改走 v579_ratio_pct_1dp（常规值逐位不变，非有限/非正分母回落 0）。
                let rate = v579_ratio_pct_1dp(ok as f64, tot as f64);
                Some(MatrixRow {
                    gid: gid.to_string(),
                    model: model.to_string(),
                    ok,
                    fail,
                    rate,
                })
            })
            .collect();
        // 总量降序；并列时按 gid/model 升序固定次序，避免 HashMap 迭代顺序导致
        // `/api/stats/matrix` 的 `.take(500)` 截断结果在两次轮询间漂移。
        // v0.2.535：并列第三键用 (ok, fail) 降序兜底 —— gid+model 相同但计数分裂在多条
        // 记录时（总票与 (gid, model) 的 HashMap 键保证唯一，这里只是防御性兜底，
        // 正常数据下永不触发），让排序键全序、重复调用结果逐字节稳定。
        rows.sort_by(|a, b| {
            b.ok.saturating_add(b.fail)
                .cmp(&a.ok.saturating_add(a.fail))
                .then_with(|| a.gid.cmp(&b.gid))
                .then_with(|| a.model.cmp(&b.model))
                .then_with(|| b.ok.cmp(&a.ok))
                .then_with(|| b.fail.cmp(&a.fail))
        });
        rows
    }

    pub fn tokentrend(&self, win_secs: u64, pts: Option<usize>) -> TrendSummary {
        let cur_h = now_hour();
        // v0.2.580：趋势窗口小时数改走 v580_win_hours（常规值逐位不变，cap=0 安全返回 0）。
        let span_h = v580_win_hours(win_secs, MAX_TOK_HOURS);
        let min_h = cur_h.saturating_sub(span_h);
        let mut series: Vec<TrendPoint> = {
            let g = self.inner.lock();
            (min_h..=cur_h)
                .map(|h| {
                    let (tokens, reqs) = g.tok.get(&h).copied().unwrap_or((0, 0));
                    TrendPoint {
                        hour: h,
                        ts: h.saturating_mul(3600).saturating_mul(1000),
                        tokens,
                        reqs,
                    }
                })
                .collect()
        };
        if let Some(p) = pts {
            if p > 0 && series.len() > p {
                // v0.2.582：步长改走 v582_downsample_step（常规值逐位一致，守卫零/边界）。
                let step = v582_downsample_step(series.len(), p);
                let mut down = Vec::with_capacity(p);
                for chunk in series.chunks(step.max(1)) {
                    let tokens = chunk.iter().fold(0u64, |a, x| a.saturating_add(x.tokens));
                    let reqs = chunk.iter().fold(0u64, |a, x| a.saturating_add(x.reqs));
                    if let Some(last) = chunk.last() {
                        down.push(TrendPoint {
                            hour: last.hour,
                            ts: last.ts,
                            tokens,
                            reqs,
                        });
                    }
                }
                series = down;
            }
        }
        let total_tokens: u64 = series
            .iter()
            .fold(0u64, |a, x| a.saturating_add(x.tokens));
        let total_reqs: u64 = series
            .iter()
            .fold(0u64, |a, x| a.saturating_add(x.reqs));
        let max_tokens = series.iter().map(|x| x.tokens).max().unwrap_or(0);
        // v0.2.579：改走 v579_avg_rate_2dp（常规值逐位不变，非有限/非正窗口回落 0）。
        let avg_tps = v579_avg_rate_2dp(total_tokens as f64, win_secs.max(1) as f64);
        let bucket_count = series.len();
        let span_secs = span_h.saturating_mul(3600);
        TrendSummary {
            series,
            total_tokens,
            total_reqs,
            max_tokens,
            avg_tps,
            bucket_count,
            span_secs,
        }
    }
}

/// v0.2.678：首页实时账号健康列表的一行（gateway/8787 与 relay 分池，字段统一）。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AccountHealthRow {
    /// `"gateway"`（8787 网关直连）或 `"relay"`（订阅池反代）。
    pub scope: &'static str,
    /// gateway：组 id；relay：provider id。
    pub gid: String,
    /// relay：provider id；gateway：空串（保留统一字段）。
    pub provider: String,
    /// gateway：账号名；relay：账号 label（空则 id），不含任何令牌。
    pub name: String,
    pub enabled: bool,
    pub ok: u64,
    pub fail: u64,
    pub attempts: u64,
    pub success_pct: f64,
    /// 0..1 健康度（与 `AcctState::health()` 同口径的拉普拉斯平滑）。
    pub health: f64,
    pub last_ms: u64,
    pub speed_factor: f64,
    pub inflight: u32,
    pub consec_fail: u32,
    pub cool_left_s: u64,
    pub rate_left_s: u64,
    pub rate_hits: u32,
    pub models_blocked: usize,
    pub needs_relogin: bool,
    pub last_error: String,
}

/// v0.2.678：账号是否属于 sensenova（大小写不敏感，去首尾空白及前导 `/`）。
pub(crate) fn v678_is_sensenova(gid: &str, provider: &str) -> bool {
    let hit = |raw: &str| {
        let t = raw.trim().trim_start_matches('/');
        !t.is_empty() && t.eq_ignore_ascii_case("sensenova")
    };
    hit(gid) || hit(provider)
}

/// v0.2.678：由成功/失败计数计算 0..1 健康度（拉普拉斯平滑 `(ok + 1.8) / (ok + fail + 3.0)`，
/// 保留两位小数；溢出/非有限回落中性 0.6）。与 gateway 侧 `AcctState::health()` 同公式。
pub(crate) fn v678_health_ratio(ok: u64, fail: u64) -> f64 {
    let num = ok as f64 + 1.8;
    let den = ok as f64 + fail as f64 + 3.0;
    if !num.is_finite() || !den.is_finite() || den <= 0.0 {
        return 0.6;
    }
    let v = (num / den * 100.0).round() / 100.0;
    if v.is_finite() {
        v
    } else {
        0.6
    }
}

/// v0.2.678：由 ok/fail 计数构造统一健康行（纯函数；attempts/success_pct 在此一次算好）。
pub(crate) fn v678_account_health_row(
    scope: &'static str,
    gid: &str,
    provider: &str,
    name: &str,
    enabled: bool,
    ok: u64,
    fail: u64,
    health: f64,
    last_ms: u64,
    speed_factor: f64,
    inflight: u32,
    consec_fail: u32,
    cool_left_s: u64,
    rate_left_s: u64,
    rate_hits: u32,
    models_blocked: usize,
    needs_relogin: bool,
    last_error: &str,
) -> AccountHealthRow {
    let attempts = ok.saturating_add(fail);
    let health = if health.is_finite() {
        ((health * 100.0).round() / 100.0).clamp(0.0, 1.0)
    } else {
        0.6
    };
    AccountHealthRow {
        scope,
        gid: gid.to_string(),
        provider: provider.to_string(),
        name: name.to_string(),
        enabled,
        ok,
        fail,
        attempts,
        success_pct: RouteMetric::pct(ok, attempts),
        health,
        last_ms,
        speed_factor: if speed_factor.is_finite() {
            speed_factor
        } else {
            1.0
        },
        inflight,
        consec_fail,
        cool_left_s,
        rate_left_s,
        rate_hits,
        models_blocked,
        needs_relogin,
        last_error: last_error.to_string(),
    }
}

fn v678_scope_rank(scope: &str) -> u8 {
    match scope {
        "gateway" => 0,
        "relay" => 1,
        _ => 2,
    }
}

fn v678_row_cooling(r: &AccountHealthRow) -> bool {
    r.cool_left_s > 0 || r.rate_left_s > 0
}

/// v0.2.678：账号健康列表确定性排序：
/// 1. sensenova 置顶；2. 冷却/限速中优先；3. gateway 在 relay 前；
/// 4. 连续失败多优先；5. 健康度低优先；6. 失败多优先；7. gid/name/provider/scope 全序兜底。
pub(crate) fn v678_account_health_sort(rows: &mut [AccountHealthRow]) {
    rows.sort_by(|a, b| {
        let pa = v678_is_sensenova(&a.gid, &a.provider);
        let pb = v678_is_sensenova(&b.gid, &b.provider);
        pb.cmp(&pa)
            .then_with(|| v678_row_cooling(b).cmp(&v678_row_cooling(a)))
            .then_with(|| v678_scope_rank(a.scope).cmp(&v678_scope_rank(b.scope)))
            .then_with(|| b.consec_fail.cmp(&a.consec_fail))
            .then_with(|| a.health.total_cmp(&b.health))
            .then_with(|| b.fail.cmp(&a.fail))
            .then_with(|| a.gid.cmp(&b.gid))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.provider.cmp(&b.provider))
            .then_with(|| a.scope.cmp(b.scope))
    });
}

/// v0.2.678：账号健康列表汇总（对全量行统计，截断前口径）。
pub(crate) fn v678_account_health_summary(rows: &[AccountHealthRow]) -> Value {
    let mut gateway = 0u64;
    let mut relay = 0u64;
    let mut cooling = 0u64;
    let mut rate_limited = 0u64;
    let mut hard_cooled = 0u64;
    let mut needs_relogin = 0u64;
    let mut pinned = 0u64;
    let mut failing = 0u64;
    for r in rows {
        match r.scope {
            "gateway" => gateway = gateway.saturating_add(1),
            "relay" => relay = relay.saturating_add(1),
            _ => {}
        }
        if r.cool_left_s > 0 {
            hard_cooled = hard_cooled.saturating_add(1);
        }
        if r.rate_left_s > 0 {
            rate_limited = rate_limited.saturating_add(1);
        }
        if v678_row_cooling(r) {
            cooling = cooling.saturating_add(1);
        }
        if r.needs_relogin {
            needs_relogin = needs_relogin.saturating_add(1);
        }
        if v678_is_sensenova(&r.gid, &r.provider) {
            pinned = pinned.saturating_add(1);
        }
        if r.consec_fail > 0 || r.fail > r.ok {
            failing = failing.saturating_add(1);
        }
    }
    json!({
        "total": rows.len(),
        "gateway": gateway,
        "relay": relay,
        "cooling": cooling,
        "hard_cooled": hard_cooled,
        "rate_limited": rate_limited,
        "needs_relogin": needs_relogin,
        "pinned": pinned,
        "failing": failing,
    })
}

/// v0.2.678：单行健康 JSON（非有限数回落有限值，保证输出 number 不是 null）。
pub(crate) fn v678_account_health_row_json(r: &AccountHealthRow) -> Value {
    let success_pct = if r.success_pct.is_finite() {
        r.success_pct
    } else {
        0.0
    };
    let health = if r.health.is_finite() { r.health } else { 0.6 };
    let speed_factor = if r.speed_factor.is_finite() {
        r.speed_factor
    } else {
        1.0
    };
    json!({
        "scope": r.scope,
        "gid": r.gid,
        "provider": r.provider,
        "name": r.name,
        "enabled": r.enabled,
        "ok": r.ok,
        "fail": r.fail,
        "calls": r.attempts,
        "attempts": r.attempts,
        "success_pct": success_pct,
        "health": health,
        "last_ms": r.last_ms,
        "speed_factor": speed_factor,
        "inflight": r.inflight,
        "consec_fail": r.consec_fail,
        "cool_left_s": r.cool_left_s,
        "rate_left_s": r.rate_left_s,
        "rate_hits": r.rate_hits,
        "models_blocked": r.models_blocked,
        "cooling": v678_row_cooling(r),
        "rate_limited": r.rate_left_s > 0,
        "needs_relogin": r.needs_relogin,
        "last_error": r.last_error,
        "pinned": v678_is_sensenova(&r.gid, &r.provider),
    })
}

/// v0.2.678：实时账号健康列表 JSON：排序 → 汇总（全量口径）→ 截断（limit=0 不截断）。
pub(crate) fn v678_account_health_json(mut rows: Vec<AccountHealthRow>, limit: usize, now_ms: u64) -> Value {
    v678_account_health_sort(&mut rows);
    let summary = v678_account_health_summary(&rows);
    let total = rows.len();
    if limit > 0 && rows.len() > limit {
        rows.truncate(limit);
    }
    let accounts: Vec<Value> = rows.iter().map(v678_account_health_row_json).collect();
    json!({
        "generated_ms": now_ms,
        "total": total,
        "returned": accounts.len(),
        "limit": limit,
        "summary": summary,
        "accounts": accounts,
    })
}

#[cfg(test)]
mod tests {
    use super::{HistStore, RouteMetric, RouteSample};

    #[test]
    fn pct_rounds_to_one_decimal_and_handles_zero_den() {
        assert_eq!(RouteMetric::pct(0, 0), 0.0);
        assert_eq!(RouteMetric::pct(1, 3), 33.3);
        assert_eq!(RouteMetric::pct(2, 3), 66.7);
        assert_eq!(RouteMetric::pct(3, 3), 100.0);
        assert_eq!(RouteMetric::pct(u64::MAX, u64::MAX), 100.0);
    }

    #[test]
    fn percentile_sorted_uses_nearest_rank() {
        assert_eq!(RouteMetric::percentile_sorted(&[], 50.0), 0);
        let v = [10u32, 20, 30, 40, 50];
        assert_eq!(RouteMetric::percentile_sorted(&v, 50.0), 30);
        assert_eq!(RouteMetric::percentile_sorted(&v, 90.0), 50);
        assert_eq!(RouteMetric::percentile_sorted(&v, 95.0), 50);
        // 越界百分位夹到端点，不会 panic。
        assert_eq!(RouteMetric::percentile_sorted(&v, 0.0), 10);
        assert_eq!(RouteMetric::percentile_sorted(&v, 100.0), 50);
    }

    #[test]
    fn overall_aggregates_primary_and_other_shares() {
        let h = HistStore::open(std::path::Path::new("__gw_hist_test_absent__.json"));
        let sample = |primary: bool, ok: bool, total_ms: u64, ttft_ms: u64, ct: u64, attempt: u8| RouteSample {
            primary,
            ok,
            ms: if ttft_ms > 0 { ttft_ms } else { total_ms },
            stream: ttft_ms > 0,
            ttft_ms,
            total_ms,
            gen_ms: total_ms.saturating_sub(ttft_ms),
            attempt,
            completion_tokens: ct,
        };
        // 主力：2 次成功（其中 1 次被救回），1 次失败。
        h.record_route("m", &sample(true, true, 1000, 300, 50, 1));
        h.record_route("m", &sample(true, true, 2000, 500, 80, 2));
        h.record_route("m", &sample(true, false, 0, 0, 0, 1));
        // 其他站：1 次成功，1 次失败。
        h.record_route("m", &sample(false, true, 3000, 0, 20, 1));
        h.record_route("m", &sample(false, false, 0, 0, 0, 1));
        h.record_final_fail("m");
        // 空模型名不应写入任何指标。
        h.record_route("", &sample(true, true, 500, 0, 10, 1));

        let o = h.overall();
        assert_eq!(o["attempts"], 5);
        assert_eq!(o["ok"], 3);
        assert_eq!(o["success_pct"], 60.0);
        // v0.2.500 新增：尝试级失败数/失败率与均值耗时（成功耗时累计 6000 / 5 = 1200）。
        assert_eq!(o["fail"], 2);
        assert_eq!(o["fail_pct"], 40.0);
        assert_eq!(o["avg_ms"], 1200);
        assert_eq!(o["primary_attempts"], 3);
        assert_eq!(o["primary_ok"], 2);
        assert_eq!(o["other_attempts"], 2);
        assert_eq!(o["other_ok"], 1);
        assert_eq!(o["primary_share_pct"], 66.7);
        assert_eq!(o["other_share_pct"], 33.3);
        assert_eq!(o["primary_token_share_pct"], 86.7);
        // TTFT 只统计流式成功： (300+500)/2 = 400。
        assert_eq!(o["ttft_avg_ms"], 400);
        assert_eq!(o["ttft_n"], 2);
        // 成功耗时均值只算 ok 请求：(1000+2000+3000)/3 = 2000。
        assert_eq!(o["ok_avg_ms"], 2000);
        assert_eq!(o["ok_n"], 3);
        assert_eq!(o["recovered"], 1);
        assert_eq!(o["final_fail"], 1);
        // recovery_rate = rec_ok / (rec_ok + final_fail) = 50%。
        assert_eq!(o["recovery_rate_pct"], 50.0);
        assert_eq!(o["completion_tokens"], 150);
        // 生成期耗时：700 + 1500 + 3000 = 5200ms，150 tok => 28.85 tps。
        assert_eq!(o["gen_tps"], 28.85);
        // v0.2.508 新增：全模型聚合 p99（耗时样本 [1000, 2000, 3000]，最近邻秩 99% = 3000）。
        assert_eq!(o["t2s_p99_ms"], 3000);
    }

    #[test]
    fn overall_is_zeroed_without_samples() {
        let h = HistStore::open(std::path::Path::new("__gw_hist_test_absent__.json"));
        let o = h.overall();
        assert_eq!(o["attempts"], 0);
        assert_eq!(o["success_pct"], 0.0);
        assert_eq!(o["fail"], 0);
        assert_eq!(o["fail_pct"], 0.0);
        assert_eq!(o["avg_ms"], 0);
        assert_eq!(o["primary_share_pct"], 0.0);
        assert_eq!(o["other_share_pct"], 0.0);
        assert_eq!(o["recovery_rate_pct"], 0.0);
        assert_eq!(o["gen_tps"], 0.0);
    }

    #[test]
    fn percentile_and_record_saturate_on_extreme_values() {
        use super::RouteMetric;
        let v = [10u32, 20, 30, 40, 50];
        // 非有限 / 负 / 0 百分位夹到首个元素，>100 夹到末元素，不 panic、不 NaN 索引。
        assert_eq!(RouteMetric::percentile_sorted(&v, f64::NAN), 10);
        assert_eq!(RouteMetric::percentile_sorted(&v, -5.0), 10);
        assert_eq!(RouteMetric::percentile_sorted(&v, f64::INFINITY), 50);
        assert_eq!(RouteMetric::percentile_sorted(&v, 150.0), 50);
        assert_eq!(RouteMetric::percentile_sorted(&[7], f64::NAN), 7);

        // record_route 在极端计数下饱和不 panic（lat / tokens / attempts 均走 saturating）。
        let h = HistStore::open(std::path::Path::new("__gw_hist_test_absent__.json"));
        let s = RouteSample {
            primary: true,
            ok: true,
            ms: u64::MAX,
            stream: true,
            ttft_ms: u64::MAX,
            total_ms: u64::MAX,
            gen_ms: u64::MAX,
            attempt: 2,
            completion_tokens: u64::MAX,
        };
        h.record_route("sat", &s);
        h.record_route("sat", &s);
        h.record_final_fail("sat");
        let rm = h.route_detail("sat").expect("应有记录");
        assert_eq!(rm.primary_attempts, 2);
        assert_eq!(rm.ok_lat_sum_ms, u64::MAX, "耗时累加饱和");
        assert_eq!(rm.ttft_sum_ms, u64::MAX);
        assert_eq!(rm.primary_tokens, u64::MAX);
        assert_eq!(rm.ok_lats.len(), 2);
        assert_eq!(rm.ok_lats[0], u32::MAX, "超过 u32::MAX 的耗时夹到上限");
        let o = h.overall();
        assert!(o["success_pct"].is_number(), "极端值下 success_pct 仍是有限数: {o}");
        assert_eq!(o["success_pct"], 100.0);
        assert_eq!(o["fail"], 0);
    }

    // ---------- v0.2.505 ----------

    #[test]
    fn open_skips_future_hour_buckets_and_matrix_is_deterministic() {
        let path = std::env::temp_dir().join(format!(
            "gw_hist_505_{}_{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let cur_h = super::now_hour();
        let future_h = cur_h + 500_000;
        // 脏文件里的「未来小时」桶：旧逻辑按 saturating_sub 判定永远不为过期，
        // 永久驻留内存，且会被 matrix() 的 `*h < min_h` 过滤放进来。
        let json_body = format!(
            r#"{{
                "g1|future-model|{future_h}": [100, 0],
                "g1|past-model|{cur_h}": [3, 1],
                "T|g1|{future_h}": [99999, 5]
            }}"#
        );
        std::fs::write(&path, json_body).unwrap();
        let h = HistStore::open(&path);
        let rows = h.matrix(30 * 24 * 3600);
        assert!(
            rows.iter().all(|r| r.model != "future-model"),
            "未来小时桶不得进入 matrix: {rows:?}"
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].model, "past-model");
        assert_eq!((rows[0].ok, rows[0].fail), (3, 1));
        // tokentrend 的总量来自当前小时序列，未来小时桶不应被统计进来。
        let tr = h.tokentrend(3600, None);
        assert_eq!(tr.total_tokens, 0, "未来小时的 token 桶必须被丢弃");
        assert_eq!(tr.total_reqs, 0);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn matrix_ties_sorted_by_gid_then_model() {
        let h = HistStore::open(std::path::Path::new("__gw_hist_test_absent_505__.json"));
        let s = RouteSample {
            primary: true,
            ok: true,
            ms: 100,
            stream: false,
            ttft_ms: 0,
            total_ms: 100,
            gen_ms: 100,
            attempt: 1,
            completion_tokens: 0,
        };
        // 三组同票（ok=1）记录，写入顺序故意打乱；输出必须按 (gid, model) 升序固定。
        h.record("g_b", "m2", true);
        h.record("g_b", "m1", true);
        h.record("g_a", "m9", true);
        h.record_route("m_route", &s);
        let rows = h.matrix(3600 * 24);
        // 至少包含 hist 的三条（按 gid,model 升序）；route 样本不进 hist。
        let keys: Vec<(String, String)> = rows.iter().map(|r| (r.gid.clone(), r.model.clone())).collect();
        assert_eq!(
            keys,
            vec![
                ("g_a".to_string(), "m9".to_string()),
                ("g_b".to_string(), "m1".to_string()),
                ("g_b".to_string(), "m2".to_string()),
            ]
        );
    }

    // ---------- v0.2.507 ----------

    #[test]
    fn record_tokens_prunes_stale_day_gid_keys_on_day_rollover() {
        use std::sync::Arc;
        let h = HistStore::open(std::path::Path::new("__gw_hist_test_absent_507__.json"));
        // 模拟跨天前的历史残留：昨日与更早日期的 gid token 键。
        {
            let mut g = h.inner.lock();
            g.day_gid_tokens
                .insert(("1999-01-01".into(), Arc::from("g_old")), 111);
            g.day_gid_tokens
                .insert(("2000-02-02".into(), Arc::from("g_mid")), 222);
            g.tok_day = Some("1999-01-01".into());
        }
        // 今天首次记账：旧日键被清理，仅保留今日与当前 gid。
        h.record_tokens("g_new", "m", 42);
        {
            let g = h.inner.lock();
            assert_eq!(g.day_gid_tokens.len(), 1, "旧日键必须清理");
            let today = super::utc_day_str();
            assert_eq!(
                g.day_gid_tokens.get(&(today.into_boxed_str(), Arc::from("g_new"))),
                Some(&42)
            );
        }
        // 同日再次记账：不清理当日其它 gid 的累计。
        h.record_tokens("g_new2", "m", 7);
        h.record_tokens("g_new", "m", 8);
        {
            let g = h.inner.lock();
            assert_eq!(g.day_gid_tokens.len(), 2);
        }
        assert_eq!(h.day_used("g_new"), 50);
        assert_eq!(h.day_used("g_old"), 0);
    }

    // ---------- v0.2.508 ----------

    #[test]
    fn overall_zero_samples_p99_is_zero() {
        let h = HistStore::open(std::path::Path::new("__gw_hist_test_absent_508__.json"));
        let o = h.overall();
        assert_eq!(o["t2s_p99_ms"], 0);
    }

    #[test]
    fn tokentrend_additive_span_fields_and_saturating_ts() {
        let h = HistStore::open(std::path::Path::new("__gw_hist_test_absent_508b__.json"));
        let cur_h = super::now_hour();
        {
            let mut g = h.inner.lock();
            g.tok.insert(cur_h, (3600, 3));
            // 极端小时值：旧 `h * 3600 * 1000` 会溢出 panic（debug）/ 回绕（release），新代码饱和。
            g.tok.insert(u64::MAX, (7, 1));
        }
        let tr = h.tokentrend(7200, None);
        // win=7200 => span_h=2 => min_h..=cur_h 共 3 个桶（含当前小时），旧字段 avg_tps 口径不变。
        assert_eq!(tr.bucket_count, 3);
        assert_eq!(tr.series.len(), 3);
        assert_eq!(tr.span_secs, 7200);
        assert_eq!(tr.total_tokens, 3600);
        assert_eq!(tr.avg_tps, 0.5);
        // 未来小时 u64::MAX 不进入窗口（min_h..=cur_h），因此不会触发 ts 计算。
        assert!(tr.series.iter().all(|p| p.ts <= (cur_h).saturating_mul(3_600_000)));
        // pts 降采样后 bucket_count 反映实际输出桶数。
        let down = h.tokentrend(7200, Some(2));
        assert_eq!(down.bucket_count, down.series.len());
        assert!(down.bucket_count <= 2);
        assert_eq!(down.span_secs, 7200);
    }

    // ---------- v0.2.510：逐模型 SLA（sla_by_model） ----------

    #[test]
    fn route_stats_overall_matches_legacy_and_by_model_is_deterministic() {
        let h = HistStore::open(std::path::Path::new("__gw_hist_test_absent_510__.json"));
        let sample = |primary: bool, ok: bool, total_ms: u64, ttft_ms: u64, ct: u64, attempt: u8| RouteSample {
            primary,
            ok,
            ms: if ttft_ms > 0 { ttft_ms } else { total_ms },
            stream: ttft_ms > 0,
            ttft_ms,
            total_ms,
            gen_ms: total_ms.saturating_sub(ttft_ms),
            attempt,
            completion_tokens: ct,
        };
        // b_model 2 次尝试；a_model 2 次尝试同票，排序必须按模型名升序固定。
        h.record_route("b_model", &sample(true, true, 1000, 100, 10, 1));
        h.record_route("b_model", &sample(true, false, 0, 0, 0, 1));
        h.record_route("a_model", &sample(false, true, 2000, 0, 20, 1));
        h.record_route("a_model", &sample(false, true, 4000, 0, 30, 1));
        // 空模型不写入。
        h.record_route("", &sample(true, true, 1, 0, 0, 1));

        let legacy = h.overall();
        let (overall, by_model) = h.route_stats();
        assert_eq!(overall, legacy, "新总览必须与旧 overall() 逐字段一致");
        assert_eq!(by_model.len(), 2);
        assert_eq!(by_model[0]["model"], "a_model", "同 attempts 时按模型名升序");
        assert_eq!(by_model[1]["model"], "b_model");
        let a = &by_model[0];
        assert_eq!(a["attempts"], 2);
        assert_eq!(a["ok"], 2);
        assert_eq!(a["success_pct"], 100.0);
        assert_eq!(a["fail"], 0);
        assert_eq!(a["fail_pct"], 0.0);
        assert_eq!(a["primary_attempts"], 0);
        assert_eq!(a["other_attempts"], 2);
        assert_eq!(a["ok_avg_ms"], 3000);
        // 成功耗时样本 [2000, 4000]：近邻秩 p50 = 2000，p95 = 4000。
        assert_eq!(a["t2s_p50_ms"], 2000);
        assert_eq!(a["t2s_p95_ms"], 4000);
        let b = &by_model[1];
        assert_eq!(b["attempts"], 2);
        assert_eq!(b["ok"], 1);
        assert_eq!(b["success_pct"], 50.0);
        assert_eq!(b["fail"], 1);
        assert_eq!(b["fail_pct"], 50.0);
        assert_eq!(b["primary_success_pct"], 50.0);
        assert_eq!(b["ok_avg_ms"], 1000);

        // 空样本：总览与旧口径一致，by_model 为空数组。
        let empty = HistStore::open(std::path::Path::new("__gw_hist_test_absent_510e__.json"));
        let legacy_e = empty.overall();
        let (ov_e, bm_e) = empty.route_stats();
        assert_eq!(ov_e, legacy_e);
        assert!(bm_e.is_empty());
        assert_eq!(ov_e["success_pct"], 0.0);
        assert_eq!(ov_e["t2s_p99_ms"], 0);
    }

    // ---------- v0.2.516：matrix 跳过零计数对，不产生 NaN/空行 ----------

    #[test]
    fn matrix_skips_zero_count_pairs() {
        use std::sync::Arc;
        let h = HistStore::open(std::path::Path::new("__gw_hist_test_absent_516__.json"));
        let cur_h = super::now_hour();
        {
            let mut g = h.inner.lock();
            // 零计数对（外部脏数据）不参与聚合，总数为 0 不得进入输出（rate 无意义）。
            g.hist.insert(
                (Arc::from("g_zero"), Arc::from("m_zero"), cur_h),
                (0, 0),
            );
            g.hist.insert(
                (Arc::from("g_ok"), Arc::from("m_ok"), cur_h),
                (2, 1),
            );
        }
        let rows = h.matrix(3600);
        assert!(
            rows.iter().all(|r| r.gid != "g_zero"),
            "零计数对不得出现在 matrix: {rows:?}"
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].gid, "g_ok");
        assert!((rows[0].rate - 66.7).abs() < 1e-9, "rate={}", rows[0].rate);
    }

    // ---------- v0.2.524：matrix 窗口小时数钳到保留上限 ----------

    #[test]
    fn matrix_clamps_huge_window_to_retained_history_hours() {
        use super::MAX_HIST_HOURS;
        use std::sync::Arc;
        let h = HistStore::open(std::path::Path::new("__gw_hist_test_absent_524__.json"));
        let cur_h = super::now_hour();
        {
            let mut g = h.inner.lock();
            // 当前小时：正常在窗口内。
            g.hist.insert((Arc::from("g_now"), Arc::from("m_now"), cur_h), (2, 1));
            // 31 天前（超过 30 天保留上限）：用极大 win_secs 也不得被算进窗口。
            let too_old = cur_h.saturating_sub(MAX_HIST_HOURS + 24);
            g.hist.insert((Arc::from("g_old"), Arc::from("m_old"), too_old), (9, 0));
            // 恰好 30 天边界之内：仍应保留。
            let edge = cur_h.saturating_sub(MAX_HIST_HOURS);
            g.hist.insert((Arc::from("g_edge"), Arc::from("m_edge"), edge), (4, 1));
        }
        // 常规 30 天窗口与极大窗口结果一致，且都不含超过 30 天的旧桶。
        let normal = h.matrix(30 * 24 * 3600);
        let huge = h.matrix(u64::MAX);
        let ids = |rows: &[super::MatrixRow]| -> Vec<(String, String)> {
            rows.iter().map(|r| (r.gid.clone(), r.model.clone())).collect()
        };
        assert_eq!(ids(&normal), ids(&huge), "极大 win 与 30 天窗口口径一致");
        assert!(huge.iter().all(|r| r.gid != "g_old"), "超过保留上限的旧桶不得进入窗口: {huge:?}");
        assert!(huge.iter().any(|r| r.gid == "g_now"));
        assert!(huge.iter().any(|r| r.gid == "g_edge"), "边界内 30 天桶仍保留");
        // 超过上限的窗口不再扩大结果（与 30 天一致）。
        assert_eq!(ids(&h.matrix(90 * 24 * 3600)), ids(&normal));
    }

    // ---------- v0.2.535：pct/percentile 非有限防溢出 + tokentrend 降采样/边界防御 ----------

    #[test]
    fn pct_and_percentile_guard_against_overflow_and_tiny_positive_edges() {
        // 极大计数：先除后乘 + is_finite 护栏，结果必须有限且正确（不会变成 NaN/Inf）。
        let p = RouteMetric::pct(u64::MAX, u64::MAX);
        assert!(p.is_finite(), "pct 不得为非有限值: {p}");
        assert_eq!(p, 100.0);
        let p2 = RouteMetric::pct(u64::MAX, 1);
        assert!(p2.is_finite(), "单边极大分子也不得为非有限值: {p2}");
        assert_eq!(RouteMetric::pct(0, 10), 0.0);
        assert_eq!(RouteMetric::pct(10, 0), 0.0);
        assert_eq!(RouteMetric::pct(1, 8), 12.5);
        assert_eq!(RouteMetric::pct(7, 8), 87.5);
        // 极大样本量做 pct，结果有限且不出现 NaN。
        let den = u64::MAX / 2;
        assert!(RouteMetric::pct(den, den).is_finite());
        assert_eq!(RouteMetric::pct(den, den), 100.0);

        // percentile_sorted 在极小正百分位与极大百分位处不 panic 且索引合法。
        let v = [7u32, 11, 13];
        assert_eq!(RouteMetric::percentile_sorted(&v, 1e-300), 7);
        assert_eq!(RouteMetric::percentile_sorted(&v, f64::MIN_POSITIVE), 7);
        assert_eq!(RouteMetric::percentile_sorted(&v, 99.999_999), 13);
        assert_eq!(RouteMetric::percentile_sorted(&v, f64::INFINITY), 13);
        assert_eq!(RouteMetric::percentile_sorted(&v, f64::NEG_INFINITY), 7);
        assert_eq!(RouteMetric::percentile_sorted(&v, f64::NAN), 7);
        assert_eq!(RouteMetric::percentile_sorted(&[], 50.0), 0);
        assert_eq!(RouteMetric::percentile_sorted(&[42u32], 0.0001), 42);
        // 任意 p ∈ (0,100] 的结果都必须落在样本 [min, max] 内。
        for p in [0.1_f64, 1.0, 33.3, 50.0, 66.6, 95.0, 99.9, 99.999] {
            let got = RouteMetric::percentile_sorted(&v, p);
            assert!(got >= 7 && got <= 13, "p={p} got={got}");
        }
    }

    #[test]
    fn tokentrend_clamps_window_downsampling_and_extreme_win_secs() {
        let h = HistStore::open(std::path::Path::new("__gw_hist_test_absent_535__.json"));
        let cur_h = super::now_hour();
        {
            let mut g = h.inner.lock();
            g.tok.insert(cur_h, (1_000, 4));
        }
        // win_secs=0 / 小于 3600 一律按 1 小时窗口处理：span_h=1 → 连续小时桶（通常 2 个；
        // 跨整点瞬间内部 now_hour 可能已 +1 而多出 1 桶，故用区间断言）。
        let zero = h.tokentrend(0, None);
        assert!(
            zero.bucket_count >= 2 && zero.bucket_count <= 3,
            "bucket_count={}",
            zero.bucket_count
        );
        assert_eq!(zero.bucket_count, zero.series.len());
        assert_eq!(zero.total_tokens, 1_000);
        assert_eq!(zero.span_secs, 3600);
        assert!(zero.series.windows(2).all(|w| w[1].hour == w[0].hour + 1));
        assert!(zero.series.iter().all(|p| p.ts == p.hour.saturating_mul(3_600_000)));
        assert!(zero.series.iter().any(|p| p.hour == cur_h && p.tokens == 1_000 && p.reqs == 4));
        // win_secs = u64::MAX：span_h 钳到 MAX_TOK_HOURS（120 天），不会生成超长序列；
        // 且 avg_tps = 1000 / u64::MAX ≈ 0.0（有限）。
        let huge = h.tokentrend(u64::MAX, None);
        assert_eq!(huge.span_secs, super::MAX_TOK_HOURS * 3600);
        assert!(
            huge.bucket_count as u64 <= super::MAX_TOK_HOURS + 2,
            "bucket_count={}",
            huge.bucket_count
        );
        assert!(huge.avg_tps.is_finite());
        assert_eq!(huge.total_tokens, 1_000);
        // pts = Some(0) 视为不降采样；pts > 序列长度不降采样（1 小时窗口仍是 2~3 个桶）。
        let p0 = h.tokentrend(3600, Some(0));
        assert!(p0.bucket_count >= 2 && p0.bucket_count <= 3, "p0={}", p0.bucket_count);
        let pbig = h.tokentrend(3600, Some(999));
        assert!(pbig.bucket_count >= 2 && pbig.bucket_count <= 3, "pbig={}", pbig.bucket_count);
        // pts = Some(1) 把 24h 窗口（25 个桶）压成 1 个点；降采样保持 tokens 总量不变，
        // 但注意 reqs 只在每个 chunk 的末桶取值（既有语义，此处仅锁住不 panic 与点数上限）。
        let wide = h.tokentrend(24 * 3600, Some(1));
        assert_eq!(wide.bucket_count, 1);
        assert_eq!(wide.total_tokens, 1_000);
        assert_eq!(wide.series.len(), 1);
        assert!(wide.avg_tps.is_finite());
        // 降采样后点数不超过请求的 pts，且至少 1 个点。
        let pts3 = h.tokentrend(24 * 3600, Some(3));
        assert!(pts3.bucket_count <= 3, "bucket_count={}", pts3.bucket_count);
        assert!(pts3.bucket_count >= 1);
        assert_eq!(pts3.total_tokens, 1_000);
        // 降采样序列小时严格递增，末桶不早于写入时的当前小时。
        assert!(pts3.series.windows(2).all(|w| w[0].hour < w[1].hour));
        assert!(pts3.series.last().map(|p| p.hour >= cur_h).unwrap_or(false));
    }
    // ---------- v0.2.570：stats_history.json BOM 容错（抽成 parse_history_map） ----------

    #[test]
    fn v570_parse_history_map_strips_bom_and_rejects_blank_or_garbage() {
        use super::parse_history_map;
        // 手算：BOM 三字节 EF BB BF 剥掉后就是普通 JSON；无 BOM 与旧 from_slice 等价。
        let body = br#"{"T|g1|100":[7,2],"g1|m|100":[3,1]}"#;
        let plain = parse_history_map(body).expect("无 BOM 合法 JSON 可解析");
        assert_eq!(plain.get("T|g1|100"), Some(&[7, 2]));
        assert_eq!(plain.get("g1|m|100"), Some(&[3, 1]));
        let bom_text = format!("\u{feff}{}", std::str::from_utf8(body).unwrap());
        let bom = parse_history_map(bom_text.as_bytes()).expect("带 BOM 合法 JSON 同样可解析");
        assert_eq!(bom, plain, "剥 BOM 后解析结果应与无 BOM 完全一致");
        // 手算：UTF-8 编码的 U+FEFF 恰为 EF BB BF，与 filesystem 读到的一致。
        assert!(bom_text.as_bytes().starts_with(&[0xEF, 0xBB, 0xBF]));
        // 空 / 纯空白 / 仅 BOM / 损坏 JSON 一律 None（不 panic、不产生半截数据）。
        assert!(parse_history_map(b"").is_none());
        assert!(parse_history_map(b"  \n\t ").is_none());
        assert!(parse_history_map("\u{feff}  ".as_bytes()).is_none());
        assert!(parse_history_map("\u{feff}{not json".as_bytes()).is_none());
        assert!(parse_history_map(b"{\"a\":1}").is_none());
    }

    // ---------- v0.2.578：生成 / 端到端 TPS 抽成纯函数 v578_tps_from_tokens_ms ----------

    #[test]
    fn v578_tps_from_tokens_ms_matches_inline_formula_and_guards_edges() {
        use super::v578_tps_from_tokens_ms;
        // 正常值：与旧内联式 (tokens * 1000 / ms * 100).round() / 100 逐位一致。
        assert_eq!(v578_tps_from_tokens_ms(100.0, 1000.0), 100.0);
        assert_eq!(v578_tps_from_tokens_ms(50.0, 2000.0), 25.0);
        assert_eq!(v578_tps_from_tokens_ms(3.0, 2000.0), 1.5);
        assert_eq!(v578_tps_from_tokens_ms(1.0, 3.0), 333.33);
        assert_eq!(v578_tps_from_tokens_ms(1.0, 6.0), 166.67);
        assert_eq!(v578_tps_from_tokens_ms(7.0, 3.0), 2333.33);
        assert_eq!(v578_tps_from_tokens_ms(1.0, 7.0), 142.86);
        assert_eq!(v578_tps_from_tokens_ms(2.0, 3.0), 666.67);
        // 零令牌 / 零耗时 / 负耗时：一律返回 0.0（旧 else 分支口径）。
        assert_eq!(v578_tps_from_tokens_ms(0.0, 1000.0), 0.0);
        assert_eq!(v578_tps_from_tokens_ms(100.0, 0.0), 0.0);
        assert_eq!(v578_tps_from_tokens_ms(100.0, -50.0), 0.0);
        assert_eq!(v578_tps_from_tokens_ms(-1.0, 1000.0), 0.0);
        // 非有限输入：一律 0.0，不让 NaN / Inf 进入 JSON（serde 会序列化成 null）。
        assert_eq!(v578_tps_from_tokens_ms(f64::NAN, 1000.0), 0.0);
        assert_eq!(v578_tps_from_tokens_ms(100.0, f64::NAN), 0.0);
        assert_eq!(v578_tps_from_tokens_ms(f64::INFINITY, 1000.0), 0.0);
        assert_eq!(v578_tps_from_tokens_ms(100.0, f64::INFINITY), 0.0);
        assert_eq!(v578_tps_from_tokens_ms(f64::NEG_INFINITY, 1000.0), 0.0);
        assert_eq!(v578_tps_from_tokens_ms(100.0, f64::NEG_INFINITY), 0.0);
        // 极大计数：常规分母下结果仍有限；极端比值溢出时回落 0.0。
        let big = v578_tps_from_tokens_ms(u64::MAX as f64, 1000.0);
        assert_eq!(big, (((u64::MAX as f64) * 1000.0 / 1000.0 * 100.0).round()) / 100.0);
        assert!(big.is_finite());
        let overflow = v578_tps_from_tokens_ms(f64::MAX, 1.0e-300);
        assert_eq!(overflow, 0.0);
        // 端到端：空指标旧口径 gen_tps / e2e_tps 均为 0.0。
        let m = RouteMetric::default();
        let v = HistStore::overall_from_metric(&m, &[]);
        assert_eq!(v["gen_tps"], 0.0);
        assert_eq!(v["e2e_tps"], 0.0);
    }

    // ---------- v0.2.579：成功率百分比抽成纯函数 v579_ratio_pct_1dp ----------
    #[test]
    fn v579_ratio_pct_1dp_matches_inline_formula_and_guards_edges() {
        use super::v579_ratio_pct_1dp;
        // 常规值：与旧内联式 ((ok * 100 / tot) * 10).round() / 10 逐位一致。
        for (ok, tot) in [(1.0_f64, 3.0_f64), (2.0, 3.0), (1.0, 6.0), (5.0, 8.0), (999.0, 1000.0)] {
            let old = (ok * 100.0 / tot * 10.0).round() / 10.0;
            assert_eq!(v579_ratio_pct_1dp(ok, tot), old);
        }
        assert_eq!(v579_ratio_pct_1dp(1.0, 3.0), 33.3);
        assert_eq!(v579_ratio_pct_1dp(2.0, 3.0), 66.7);
        assert_eq!(v579_ratio_pct_1dp(3.0, 3.0), 100.0);
        assert_eq!(v579_ratio_pct_1dp(0.0, 5.0), 0.0);
        // 边界：分母 0 / 负值返回 0.0。
        assert_eq!(v579_ratio_pct_1dp(1.0, 0.0), 0.0);
        assert_eq!(v579_ratio_pct_1dp(1.0, -3.0), 0.0);
        assert_eq!(v579_ratio_pct_1dp(-1.0, 3.0), -33.3);
        // 非有限输入：一律 0.0，不让 NaN / Inf 进入 JSON。
        assert_eq!(v579_ratio_pct_1dp(f64::NAN, 3.0), 0.0);
        assert_eq!(v579_ratio_pct_1dp(1.0, f64::NAN), 0.0);
        assert_eq!(v579_ratio_pct_1dp(f64::INFINITY, 3.0), 0.0);
        assert_eq!(v579_ratio_pct_1dp(1.0, f64::INFINITY), 0.0);
        assert_eq!(v579_ratio_pct_1dp(f64::NEG_INFINITY, 3.0), 0.0);
        assert_eq!(v579_ratio_pct_1dp(1.0, f64::NEG_INFINITY), 0.0);
        // 极大计数：f64::MAX 先乘 100 溢出为 +Inf，回落 0.0 且结果有限。
        let big = v579_ratio_pct_1dp(u64::MAX as f64, u64::MAX as f64);
        assert_eq!(big, (((u64::MAX as f64) * 100.0 / (u64::MAX as f64) * 10.0).round()) / 10.0);
        assert_eq!(v579_ratio_pct_1dp(f64::MAX, 1.0), 0.0);
        assert_eq!(v579_ratio_pct_1dp(f64::MAX, 1.0e-300), 0.0);
    }

    // ---------- v0.2.579：窗口均值速率抽成纯函数 v579_avg_rate_2dp ----------
    #[test]
    fn v579_avg_rate_2dp_matches_inline_formula_and_guards_edges() {
        use super::v579_avg_rate_2dp;
        // 常规值：与旧内联式 (total / secs * 100).round() / 100 逐位一致。
        for (total, secs) in [(1000.0_f64, 60.0_f64), (12345.0, 3600.0), (1.0, 3.0), (7.0, 8.0)] {
            let old = (total / secs * 100.0).round() / 100.0;
            assert_eq!(v579_avg_rate_2dp(total, secs), old);
        }
        assert_eq!(v579_avg_rate_2dp(1000.0, 60.0), 16.67);
        assert_eq!(v579_avg_rate_2dp(12345.0, 3600.0), 3.43);
        assert_eq!(v579_avg_rate_2dp(0.0, 60.0), 0.0);
        // 边界：窗口 <= 0 或总量负值返回 0.0。
        assert_eq!(v579_avg_rate_2dp(100.0, 0.0), 0.0);
        assert_eq!(v579_avg_rate_2dp(100.0, -60.0), 0.0);
        assert_eq!(v579_avg_rate_2dp(-5.0, 60.0), 0.0);
        assert_eq!(v579_avg_rate_2dp(-5.0, -60.0), 0.0);
        // 非有限输入：一律 0.0。
        assert_eq!(v579_avg_rate_2dp(f64::NAN, 60.0), 0.0);
        assert_eq!(v579_avg_rate_2dp(100.0, f64::NAN), 0.0);
        assert_eq!(v579_avg_rate_2dp(f64::INFINITY, 60.0), 0.0);
        assert_eq!(v579_avg_rate_2dp(100.0, f64::INFINITY), 0.0);
        assert_eq!(v579_avg_rate_2dp(f64::NEG_INFINITY, 60.0), 0.0);
        assert_eq!(v579_avg_rate_2dp(100.0, f64::NEG_INFINITY), 0.0);
        // 极大值：u64::MAX 在常规窗口下结果有限；极端小分母乘 100 溢出时回落 0.0。
        let big = v579_avg_rate_2dp(u64::MAX as f64, 3600.0 as f64);
        assert_eq!(big, ((u64::MAX as f64 / 3600.0) * 100.0).round() / 100.0);
        assert!(big.is_finite());
        assert_eq!(v579_avg_rate_2dp(f64::MAX, 1.0e-300), 0.0);
    }

    // ---------- v0.2.580：窗口小时数抽成纯函数 v580_win_hours ----------
    #[test]
    fn v580_win_hours_matches_inline_formula_and_guards_edges() {
        use super::{v580_win_hours, MAX_HIST_HOURS, MAX_TOK_HOURS};
        // 常规值：与旧内联式 (win_secs.max(3600) / 3600).clamp(1, cap) 逐位一致。
        for (win, cap) in [
            (0u64, 720u64),
            (1, 720),
            (3599, 720),
            (3600, 720),
            (7200, 720),
            (86_400, 720),
            (30 * 86_400, 720),
            (31 * 86_400, 720),
            (u64::MAX, 720),
            (7200, 2880),
            (121 * 86_400, 2880),
            (u64::MAX, 2880),
        ] {
            let old = (win.max(3600) / 3600).clamp(1, cap);
            assert_eq!(v580_win_hours(win, cap), old, "win={win} cap={cap}");
        }
        // 手算：0/1/3599/3600 秒都按 1 小时；7200 → 2；86400 → 24；30 天 → 720；
        // matrix 上限 720（30 天），tokentrend 上限 2880（120 天）。
        assert_eq!(MAX_HIST_HOURS, 720);
        assert_eq!(MAX_TOK_HOURS, 2880);
        assert_eq!(v580_win_hours(0, MAX_HIST_HOURS), 1);
        assert_eq!(v580_win_hours(1, MAX_HIST_HOURS), 1);
        assert_eq!(v580_win_hours(3599, MAX_HIST_HOURS), 1);
        assert_eq!(v580_win_hours(3600, MAX_HIST_HOURS), 1);
        assert_eq!(v580_win_hours(7200, MAX_HIST_HOURS), 2);
        assert_eq!(v580_win_hours(86_400, MAX_HIST_HOURS), 24);
        assert_eq!(v580_win_hours(30 * 86_400, MAX_HIST_HOURS), 720);
        assert_eq!(v580_win_hours(30 * 86_400 + 1, MAX_HIST_HOURS), 720);
        assert_eq!(v580_win_hours(u64::MAX, MAX_HIST_HOURS), 720);
        assert_eq!(v580_win_hours(120 * 86_400, MAX_TOK_HOURS), 2880);
        assert_eq!(v580_win_hours(121 * 86_400, MAX_TOK_HOURS), 2880);
        assert_eq!(v580_win_hours(u64::MAX, MAX_TOK_HOURS), 2880);
        // 边界：cap == 0 返回 0（旧写法 clamp(1, 0) 会在 debug 下 panic）；cap == 1 恒为 1。
        assert_eq!(v580_win_hours(0, 0), 0);
        assert_eq!(v580_win_hours(u64::MAX, 0), 0);
        assert_eq!(v580_win_hours(0, 1), 1);
        assert_eq!(v580_win_hours(u64::MAX, 1), 1);
        // 极大 win_secs：先 max(3600) 再除，不发生加法/乘法溢出。
        assert_eq!(v580_win_hours(u64::MAX, u64::MAX), u64::MAX / 3600);
    }

    // ---------- v0.2.582：tokentrend 降采样步长抽成纯函数 ----------

    #[test]
    fn v582_downsample_step_matches_inline_and_guards_edges() {
        use super::v582_downsample_step;
        // 常规 len > points > 0：与旧内联式 `ceil(len as f64 / points as f64) as usize` 逐位一致。
        for (len, p) in [
            (10usize, 3usize),
            (9, 3),
            (7, 5),
            (100, 7),
            (1000, 10),
            (10, 1),
            (2, 1),
            (1_000_000, 999),
        ] {
            let old = (len as f64 / p as f64).ceil() as usize;
            assert_eq!(v582_downsample_step(len, p), old, "len={len} p={p}");
        }
        // 手算锚点：10/3=3.33…→ceil 4；9/3=3→3；7/5=1.4→2；100/7=14.285…→15；
        // 1000/10=100；10/1=10；2/1=2。
        assert_eq!(v582_downsample_step(10, 3), 4);
        assert_eq!(v582_downsample_step(9, 3), 3);
        assert_eq!(v582_downsample_step(7, 5), 2);
        assert_eq!(v582_downsample_step(100, 7), 15);
        assert_eq!(v582_downsample_step(1000, 10), 100);
        assert_eq!(v582_downsample_step(10, 1), 10);
        assert_eq!(v582_downsample_step(2, 1), 2);
        // 守卫：len==0 / p==0 / len<=p 一律 1（step.max(1) 与原调用口径一致，绝不 0）。
        assert_eq!(v582_downsample_step(0, 0), 1);
        assert_eq!(v582_downsample_step(0, 5), 1);
        assert_eq!(v582_downsample_step(5, 0), 1);
        assert_eq!(v582_downsample_step(1, 1), 1);
        assert_eq!(v582_downsample_step(5, 5), 1);
        assert_eq!(v582_downsample_step(5, 10), 1);
        // usize::MAX 边界：len/p 经 f64 饱和转换不小于 1，不会回绕成 0。
        let max_step = v582_downsample_step(usize::MAX, 1);
        assert!(max_step >= 1);
        assert_eq!(v582_downsample_step(usize::MAX, usize::MAX), 1);
        // len 与 points 相邻但都大于 2^53：f64 舍入后比值 1.0 → ceil 1，与旧内联式一致。
        assert_eq!(v582_downsample_step(usize::MAX, usize::MAX - 1), 1);
    }

    // ---------- v0.2.648：历史小时桶越窗判定抽成纯函数 v648_hist_bucket_out_of_window ----------
    #[test]
    fn v648_hist_bucket_out_of_window_matches_inline_and_edges() {
        use super::{v648_hist_bucket_out_of_window, MAX_HIST_HOURS, MAX_TOK_HOURS};
        // 常量核对：30 天 = 720 小时，120 天 = 2880 小时。
        assert_eq!(MAX_HIST_HOURS, 720);
        assert_eq!(MAX_TOK_HOURS, 2880);
        // 常规窗口：差恰等上限保留（false），差上限 + 1 丢弃（true）。
        assert!(!v648_hist_bucket_out_of_window(0, 720, MAX_HIST_HOURS));
        assert!(v648_hist_bucket_out_of_window(0, 721, MAX_HIST_HOURS));
        assert!(v648_hist_bucket_out_of_window(0, 722, MAX_HIST_HOURS));
        assert!(!v648_hist_bucket_out_of_window(1, 720, MAX_HIST_HOURS));
        assert!(!v648_hist_bucket_out_of_window(1, 721, MAX_HIST_HOURS));
        assert!(!v648_hist_bucket_out_of_window(719, 720, MAX_HIST_HOURS));
        assert!(!v648_hist_bucket_out_of_window(720, 720, MAX_HIST_HOURS));
        // 未来小时桶（h > cur_h）恒丢弃，即使差值饱和为 0。
        assert!(v648_hist_bucket_out_of_window(1, 0, MAX_HIST_HOURS));
        assert!(v648_hist_bucket_out_of_window(5, 4, 0));
        assert!(v648_hist_bucket_out_of_window(u64::MAX, u64::MAX - 1, 0));
        // 0 点边界：h == cur_h 且 cap = 0 时差为 0，不算越窗。
        assert!(!v648_hist_bucket_out_of_window(0, 0, 0));
        assert!(!v648_hist_bucket_out_of_window(5, 5, 0));
        assert!(!v648_hist_bucket_out_of_window(u64::MAX, u64::MAX, 0));
        // u64 近极值：差恰等 cap 保留，差 cap + 1 丢弃。
        assert!(!v648_hist_bucket_out_of_window(0, u64::MAX, u64::MAX));
        assert!(!v648_hist_bucket_out_of_window(u64::MAX - 720, u64::MAX, MAX_HIST_HOURS));
        assert!(v648_hist_bucket_out_of_window(u64::MAX - 721, u64::MAX, MAX_HIST_HOURS));
        assert!(!v648_hist_bucket_out_of_window(u64::MAX - 2880, u64::MAX, MAX_TOK_HOURS));
        assert!(v648_hist_bucket_out_of_window(u64::MAX - 2881, u64::MAX, MAX_TOK_HOURS));
        // tokentrend 分支窗口 2880：差 2880 保留，差 2881 丢弃。
        assert!(!v648_hist_bucket_out_of_window(0, 2880, MAX_TOK_HOURS));
        assert!(v648_hist_bucket_out_of_window(0, 2881, MAX_TOK_HOURS));
        assert!(v648_hist_bucket_out_of_window(0, 2882, MAX_TOK_HOURS));
        // 逐组对照旧内联式：h 7 × cur 8 × cap 4 = 224 组。
        let hs = [0u64, 1, 719, 720, 721, 2880, u64::MAX];
        let curs = [0u64, 1, 720, 721, 2880, 2881, u64::MAX - 1, u64::MAX];
        let caps = [0u64, 720, 2880, u64::MAX];
        let mut cases = 0usize;
        let mut dropped = 0usize;
        for &h in &hs {
            for &cur in &curs {
                for &cap in &caps {
                    let old = h > cur || cur.saturating_sub(h) > cap;
                    let got = v648_hist_bucket_out_of_window(h, cur, cap);
                    assert_eq!(got, old, "h={h} cur={cur} cap={cap}");
                    if got {
                        dropped += 1;
                    }
                    cases += 1;
                }
            }
        }
        assert_eq!(cases, 7 * 8 * 4);
        // 丢弃/保留计数经 Python 逐组实算核对：224 组中丢弃 143 组、保留 81 组。
        assert_eq!(dropped, 143);
        assert_eq!(cases - dropped, 81);
    }
}

#[cfg(test)]
mod v678_account_health_tests {
    use super::{
        v678_account_health_json, v678_account_health_row, v678_account_health_sort,
        v678_account_health_summary, v678_health_ratio, v678_is_sensenova, AccountHealthRow,
    };

    #[allow(clippy::too_many_arguments)]
    fn row(
        scope: &'static str,
        gid: &str,
        provider: &str,
        name: &str,
        ok: u64,
        fail: u64,
        health: f64,
        cool_left_s: u64,
        rate_left_s: u64,
    ) -> AccountHealthRow {
        v678_account_health_row(
            scope,
            gid,
            provider,
            name,
            true,
            ok,
            fail,
            health,
            0,
            1.0,
            0,
            0,
            cool_left_s,
            rate_left_s,
            0,
            0,
            false,
            "",
        )
    }

    #[test]
    fn v678_health_ratio_matches_laplace_and_guards_edges() {
        assert_eq!(v678_health_ratio(0, 0), 0.6);
        assert_eq!(v678_health_ratio(10, 0), 0.91); // 11.8 / 13 = 0.9077
        assert_eq!(v678_health_ratio(0, 10), 0.14); // 1.8 / 13 = 0.1385
        assert_eq!(v678_health_ratio(u64::MAX, u64::MAX), 0.5);
        assert!(v678_health_ratio(u64::MAX, 0).is_finite());
        assert!(v678_health_ratio(0, u64::MAX).is_finite());
    }

    #[test]
    fn v678_sensenova_pin_is_case_insensitive_and_trimmed() {
        assert!(v678_is_sensenova("sensenova", ""));
        assert!(v678_is_sensenova(" SensEnova ", ""));
        assert!(v678_is_sensenova("/sensenova", ""));
        assert!(v678_is_sensenova("g1", "sensenova"));
        assert!(!v678_is_sensenova("sensenova2", ""));
        assert!(!v678_is_sensenova("", ""));
        assert!(!v678_is_sensenova("relay", "trae"));
    }

    #[test]
    fn v678_sort_pins_sensenova_then_cooling_then_gateway_and_is_total_order() {
        let mut rows = vec![
            row("relay", "trae", "trae", "acc1", 5, 0, 0.9, 0, 0),
            row("gateway", "zeta", "", "a1", 1, 9, 0.2, 0, 0),
            row("gateway", "beta", "", "a1", 0, 0, 0.6, 30, 0),
            row("gateway", "sensenova", "", "acc_b", 0, 1, 0.3, 0, 0),
            row("gateway", "sensenova", "", "acc_a", 0, 1, 0.3, 0, 0),
            row("relay", "claude", "claude", "x", 2, 2, 0.5, 0, 15),
            row("gateway", "alpha", "", "a0", 3, 0, 0.8, 0, 0),
        ];
        v678_account_health_sort(&mut rows);
        let keys: Vec<(String, String, String)> = rows
            .iter()
            .map(|r| (r.scope.to_string(), r.gid.clone(), r.name.clone()))
            .collect();
        assert_eq!(
            keys,
            vec![
                // sensenova 置顶（即使未冷却/健康度非最低），按 name 升序稳定。
                ("gateway".into(), "sensenova".into(), "acc_a".into()),
                ("gateway".into(), "sensenova".into(), "acc_b".into()),
                // 冷却/限速中优先于未冷却（即 relay claude 排在未冷却 gateway 之前）。
                ("gateway".into(), "beta".into(), "a1".into()),
                ("relay".into(), "claude".into(), "x".into()),
                // 未冷却段：gateway 在 relay 前；gateway 内健康度低者先（zeta 0.2 < alpha 0.8）。
                ("gateway".into(), "zeta".into(), "a1".into()),
                ("gateway".into(), "alpha".into(), "a0".into()),
                ("relay".into(), "trae".into(), "acc1".into()),
            ]
        );
        // 重复排序结果逐字节一致。
        let again = rows.clone();
        v678_account_health_sort(&mut rows);
        assert_eq!(rows, again);
    }

    #[test]
    fn v678_summary_and_json_cap_and_sanitize() {
        let rows = vec![
            row("gateway", "sensenova", "", "a", 10, 0, 1.0, 0, 0),
            row("gateway", "sensenova", "", "b", 0, 5, 0.1, 20, 0),
            row("gateway", "g1", "", "c", 0, 0, f64::NAN, 0, 9),
            row("relay", "trae", "trae", "d", 1, 2, 0.5, 0, 0),
        ];
        let summary = v678_account_health_summary(&rows);
        assert_eq!(summary["total"], 4);
        assert_eq!(summary["gateway"], 3);
        assert_eq!(summary["relay"], 1);
        assert_eq!(summary["cooling"], 2);
        assert_eq!(summary["hard_cooled"], 1);
        assert_eq!(summary["rate_limited"], 1);
        assert_eq!(summary["pinned"], 2);
        // failing：fail > ok 的行（b、d 两行）。
        assert_eq!(summary["failing"], 2);
        let v = v678_account_health_json(rows.clone(), 2, 1234);
        assert_eq!(v["generated_ms"], 1234);
        assert_eq!(v["total"], 4);
        assert_eq!(v["returned"], 2);
        assert_eq!(v["limit"], 2);
        assert_eq!(v["summary"]["total"], 4);
        let list = v["accounts"].as_array().unwrap();
        assert_eq!(list.len(), 2);
        // 同为 sensenova 置顶时冷却中的排在前面。
        assert_eq!(list[0]["pinned"], true);
        assert_eq!(list[0]["gid"], "sensenova");
        assert_eq!(list[0]["cooling"], true);
        assert_eq!(list[1]["pinned"], true);
        assert_eq!(list[1]["gid"], "sensenova");
        assert_eq!(list[1]["cooling"], false);
        // 全量（limit=0）里 NaN health 被净化为有限 number。
        let all = v678_account_health_json(rows.clone(), 0, 0);
        assert_eq!(all["returned"], 4);
        for r in all["accounts"].as_array().unwrap() {
            assert!(r["health"].is_number(), "{r}");
            assert!(r["success_pct"].is_number(), "{r}");
        }
        // 空列表。
        let empty = v678_account_health_json(Vec::new(), 10, 7);
        assert_eq!(empty["total"], 0);
        assert_eq!(empty["returned"], 0);
        assert_eq!(empty["summary"]["cooling"], 0);
    }
}
