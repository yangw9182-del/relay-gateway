//! 站点×模型 30 天历史成功率与小时级 Token 统计。
//!
//! 启动时如果配置目录旁存在 Python 版留下的 `stats_history.json`，
//! 会把近 30 天桶载入内存，并在每次转发请求结束时实时累加，
//! 让 `/api/stats/matrix` 与 `/api/stats/tokentrend` 与 Python 版保持同构。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;
use serde::Serialize;

const MAX_HIST_HOURS: u64 = 30 * 24;
const MAX_TOK_HOURS: u64 = 120 * 24;

fn now_hour() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() / 3600)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RouteMetric {
    pub primary_attempts: u64,
    pub primary_ok: u64,
    pub other_attempts: u64,
    pub other_ok: u64,
    pub ttft_sum_ms: u64,
    pub ttft_n: u64,
}

#[derive(Default)]
struct Inner {
    /// `(gid, model, hour) -> (ok, fail)`，按字符串池共享 `Arc<str>` 节省内存
    hist: HashMap<(Arc<str>, Arc<str>, u64), (u64, u64)>,
    /// `hour -> (tokens, reqs)`，趋势图只按小时汇总，避免每小时都存冗余 gid/model 键
    tok: HashMap<u64, (u64, u64)>,
    /// `(utc_day, gid) -> tokens`
    day_gid_tokens: HashMap<(Box<str>, Arc<str>), u64>,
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
}

impl HistStore {
    pub fn open(path: &Path) -> Self {
        let mut inner = Inner::default();
        if let Ok(raw) = std::fs::read(path) {
            let cur_h = now_hour();
            // 直接反序列化成定长数组，避免构建整棵 serde_json::Value 树造成的启动堆峰值
            if let Ok(map) = serde_json::from_slice::<HashMap<String, [u64; 2]>>(&raw) {
                let mut pool: HashMap<String, Arc<str>> = HashMap::new();
                for (k, [a, b]) in map {
                    if let Some(rest) = k.strip_prefix("T|") {
                        let Some((_, h_str)) = rest.rsplit_once('|') else {
                            continue;
                        };
                        let Ok(h) = h_str.parse::<u64>() else { continue };
                        if cur_h.saturating_sub(h) > MAX_TOK_HOURS {
                            continue;
                        }
                        let e = inner.tok.entry(h).or_insert((0, 0));
                        e.0 += a;
                        e.1 += b;
                    } else {
                        let Some((gm, h_str)) = k.rsplit_once('|') else {
                            continue;
                        };
                        let Ok(h) = h_str.parse::<u64>() else { continue };
                        if cur_h.saturating_sub(h) > MAX_HIST_HOURS {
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
            e.0 += 1;
        } else {
            e.1 += 1;
        }
    }

    pub fn record_tokens(&self, gid: &str, _model: &str, tokens: u64) {
        if gid.is_empty() {
            return;
        }
        let h = now_hour();
        let day: Box<str> = utc_day_str().into_boxed_str();
        let mut g = self.inner.lock();
        let e = g.tok.entry(h).or_insert((0, 0));
        e.0 += tokens;
        e.1 += 1;
        *g.day_gid_tokens
            .entry((day, Arc::from(gid)))
            .or_insert(0) += tokens;
    }

    pub fn day_used(&self, gid: &str) -> u64 {
        let day: Box<str> = utc_day_str().into_boxed_str();
        let g = self.inner.lock();
        g.day_gid_tokens
            .get(&(day, Arc::from(gid)))
            .copied()
            .unwrap_or(0)
    }

    pub fn record_route(&self, model: &str, is_primary: bool, ok: bool, ms: u64) {
        if model.is_empty() {
            return;
        }
        let mut g = self.inner.lock();
        let rm = g.routes.entry(model.to_string()).or_default();
        if is_primary {
            rm.primary_attempts += 1;
            if ok {
                rm.primary_ok += 1;
            }
        } else {
            rm.other_attempts += 1;
            if ok {
                rm.other_ok += 1;
            }
        }
        if ok && ms > 0 {
            rm.ttft_sum_ms += ms;
            rm.ttft_n += 1;
        }
    }

    pub fn route_detail(&self, model: &str) -> Option<RouteMetric> {
        let g = self.inner.lock();
        g.routes.get(model).cloned()
    }

    pub fn matrix(&self, win_secs: u64) -> Vec<MatrixRow> {
        let min_h = now_hour().saturating_sub(win_secs.max(3600) / 3600);
        let mut agg: HashMap<(Arc<str>, Arc<str>), (u64, u64)> = HashMap::new();
        {
            let g = self.inner.lock();
            for ((gid, model, h), (ok, fail)) in &g.hist {
                if *h < min_h {
                    continue;
                }
                let e = agg.entry((gid.clone(), model.clone())).or_insert((0, 0));
                e.0 += *ok;
                e.1 += *fail;
            }
        }
        let mut rows: Vec<MatrixRow> = agg
            .into_iter()
            .filter(|(_, (ok, fail))| ok + fail > 0)
            .map(|((gid, model), (ok, fail))| {
                let tot = ok + fail;
                let rate = ((ok as f64) * 100.0 / (tot as f64) * 10.0).round() / 10.0;
                MatrixRow {
                    gid: gid.to_string(),
                    model: model.to_string(),
                    ok,
                    fail,
                    rate,
                }
            })
            .collect();
        rows.sort_by(|a, b| (b.ok + b.fail).cmp(&(a.ok + a.fail)));
        rows
    }

    pub fn tokentrend(&self, win_secs: u64, pts: Option<usize>) -> TrendSummary {
        let cur_h = now_hour();
        let span_h = (win_secs.max(3600) / 3600).clamp(1, MAX_TOK_HOURS);
        let min_h = cur_h.saturating_sub(span_h);
        let mut series: Vec<TrendPoint> = {
            let g = self.inner.lock();
            (min_h..=cur_h)
                .map(|h| {
                    let (tokens, reqs) = g.tok.get(&h).copied().unwrap_or((0, 0));
                    TrendPoint {
                        hour: h,
                        ts: h * 3600 * 1000,
                        tokens,
                        reqs,
                    }
                })
                .collect()
        };
        if let Some(p) = pts {
            if p > 0 && series.len() > p {
                let step = (series.len() as f64 / p as f64).ceil() as usize;
                let mut down = Vec::with_capacity(p);
                for chunk in series.chunks(step.max(1)) {
                    let tokens = chunk.iter().map(|x| x.tokens).sum();
                    let reqs = chunk.iter().map(|x| x.reqs).sum();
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
        let total_tokens: u64 = series.iter().map(|x| x.tokens).sum();
        let total_reqs: u64 = series.iter().map(|x| x.reqs).sum();
        let max_tokens = series.iter().map(|x| x.tokens).max().unwrap_or(0);
        let avg_tps = ((total_tokens as f64 / win_secs.max(1) as f64) * 100.0).round() / 100.0;
        TrendSummary {
            series,
            total_tokens,
            total_reqs,
            max_tokens,
            avg_tps,
        }
    }
}
