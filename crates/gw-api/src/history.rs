//! 站点×模型 30 天历史成功率与小时级 Token 统计。
//!
//! 启动时如果配置目录旁存在 Python 版留下的 `stats_history.json`，
//! 会把近 30 天桶载入内存，并在每次转发请求结束时实时累加，
//! 让 `/api/stats/matrix` 与 `/api/stats/tokentrend` 与 Python 版保持同构。

use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;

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
    /// `(gid, model, hour) -> (ok, fail)`
    hist: HashMap<(String, String, u64), (u64, u64)>,
    /// `(gid, model, hour) -> (tokens, reqs)`
    tok: HashMap<(String, String, u64), (u64, u64)>,
    /// `(utc_day, gid) -> tokens`
    day_gid_tokens: HashMap<(String, String), u64>,
    /// `model -> RouteMetric` (本次启动主力/其它路由统计与首字均值)
    routes: HashMap<String, RouteMetric>,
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
            if let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(&raw) {
                for (k, v) in map {
                    let Some(arr) = v.as_array() else { continue };
                    let a = arr.first().and_then(Value::as_u64).unwrap_or(0);
                    let b = arr.get(1).and_then(Value::as_u64).unwrap_or(0);
                    if let Some(rest) = k.strip_prefix("T|") {
                        let parts: Vec<&str> = rest.rsplitn(2, '|').collect();
                        if parts.len() != 2 {
                            continue;
                        }
                        let Ok(h) = parts[0].parse::<u64>() else { continue };
                        if cur_h.saturating_sub(h) > MAX_TOK_HOURS {
                            continue;
                        }
                        if let Some((gid, model)) = parts[1].split_once('|') {
                            inner
                                .tok
                                .insert((gid.to_string(), model.to_string(), h), (a, b));
                        }
                    } else {
                        let parts: Vec<&str> = k.rsplitn(2, '|').collect();
                        if parts.len() != 2 {
                            continue;
                        }
                        let Ok(h) = parts[0].parse::<u64>() else { continue };
                        if cur_h.saturating_sub(h) > MAX_HIST_HOURS {
                            continue;
                        }
                        if let Some((gid, model)) = parts[1].split_once('|') {
                            inner
                                .hist
                                .insert((gid.to_string(), model.to_string(), h), (a, b));
                        }
                    }
                }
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
            .entry((gid.to_string(), model.to_string(), h))
            .or_insert((0, 0));
        if ok {
            e.0 += 1;
        } else {
            e.1 += 1;
        }
    }

    pub fn record_tokens(&self, gid: &str, model: &str, tokens: u64) {
        if gid.is_empty() {
            return;
        }
        let h = now_hour();
        let day = utc_day_str();
        let mut g = self.inner.lock();
        let e = g
            .tok
            .entry((gid.to_string(), model.to_string(), h))
            .or_insert((0, 0));
        e.0 += tokens;
        e.1 += 1;
        *g.day_gid_tokens
            .entry((day, gid.to_string()))
            .or_insert(0) += tokens;
    }

    pub fn day_used(&self, gid: &str) -> u64 {
        let day = utc_day_str();
        let g = self.inner.lock();
        g.day_gid_tokens
            .get(&(day, gid.to_string()))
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
        let mut agg: HashMap<(String, String), (u64, u64)> = HashMap::new();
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
                    gid,
                    model,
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
        let mut by_h: HashMap<u64, (u64, u64)> = HashMap::new();
        {
            let g = self.inner.lock();
            for ((_, _, h), (tk, rq)) in &g.tok {
                if *h < min_h {
                    continue;
                }
                let e = by_h.entry(*h).or_insert((0, 0));
                e.0 += *tk;
                e.1 += *rq;
            }
        }
        let mut series: Vec<TrendPoint> = (min_h..=cur_h)
            .map(|h| {
                let (tokens, reqs) = by_h.get(&h).copied().unwrap_or((0, 0));
                TrendPoint {
                    hour: h,
                    ts: h * 3600 * 1000,
                    tokens,
                    reqs,
                }
            })
            .collect();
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
