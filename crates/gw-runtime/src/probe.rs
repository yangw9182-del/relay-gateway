//! 逐模型能力探测：给每个"被真实用到的模型"生成/刷新 `chat_caps.d/<model_key>.json`。
//!
//! 为什么必须探测：`models_inventory.json` 只说明"站方 `/models` 列表里写了这个名字"，
//! 不等于 `chat/completions` 真能吐字。生产 Python 版实测过：1052 个声明支持的组里，
//! 只有 151 个真的出字。选号如果不看实测结果，就会在几十个死站上逐个撞 400/超时，
//! 客户端等满墙钟只拿到 502。
//!
//! 判定口径（与 `_probe_model.py` 逐条对齐）：
//! - 有 `choices[0].message` / `delta` / `text` 且正文不是站点错误话术 → 可用
//! - 回包 `model` 字段与请求名不等价（站方偷偷路由到别的模型）→ 不可用
//! - 200 但正文是 `生成失败` / `余额不足` / `not found` 之类 → 不可用（空壳）
//! - 403 / 429 / 5xx 才换另一套请求头重试一次，其余状态码一次定性
//!
//! 写盘策略：**合并而不是覆盖**。只跑部分组（limit）时，没探到的组要保留上次结论，
//! 否则一次小规模刷新会把整份快照削成几条，选号立刻退化成全池乱撞。
//!
//! v0.2.597：`probe_one` 里「哪些状态码值得换头重试」的内联 `matches!` 抽成纯函数
//! `v597_probe_status_retryable`，常规状态码判定逐位不变。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::stream::{FuturesUnordered, StreamExt};
use serde_json::{json, Value};

use gw_core::model::model_key;

use crate::caps::CapsKind;
use crate::registry::Snapshot;
use crate::upstream::{self, HttpPool, UpstreamOutcome, UpstreamRequest};

/// 空壳正文判定：结构合法但正文是站点错误话术。
///
/// 实测 `suanlicat.top` 对任何模型都回 200 + "生成失败"，不拦就会被记成
/// "这站有这个模型且可用"，反而把真能出字的站挤下去。
const STUBS: &[&str] = &[
    "生成失败",
    "请求失败",
    "调用失败",
    "处理失败",
    "服务异常",
    "生成内容失败",
    "内部错误",
    "系统繁忙",
    "请稍后重试",
    "额度不足",
    "余额不足",
    "模型不可用",
    "无可用渠道",
    "not found",
    "error",
    "failed",
    "generation failed",
    "request failed",
];

fn detect_stub(text: &str) -> Option<&'static str> {
    let t = text.trim().trim_matches(|c: char| " \t\r\n.。!！,，:：".contains(c));
    if t.is_empty() {
        return None;
    }
    let tl = t.to_lowercase();
    for s in STUBS {
        if tl == s.to_lowercase() {
            return Some(s);
        }
    }
    None
}

/// 把模型名拆成词干，判"回包里的 model 是不是我请求的那个"。
///
/// 与 `_probe_model.py:name_canon` 同口径：去掉供应商/中转前缀、纯日期段，
/// 按非字母数字切词，丢掉单字符词（单个数字是版本信息，要留）。
/// `command-r-08-2024` → `["command","08"]`；`glm-v4-flash-0731-fast` →
/// `["glm","v4","flash","fast"]`。
fn name_canon(m: &str) -> Vec<String> {
    let mut s = m.trim().to_lowercase();
    // 方括号里的中文标签
    while let (Some(a), Some(b)) = (s.find('['), s.find(']')) {
        if b > a {
            s.replace_range(a..=b, "");
        } else {
            break;
        }
    }
    // 供应商前缀 `Ali/` `openai/`
    if let Some(pos) = s.find('/') {
        let head = &s[..pos];
        let ok = !head.is_empty()
            && head
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-');
        if ok {
            s = s[pos + 1..].to_string();
        }
    }
    for tail in [":free", "-free"] {
        if let Some(t) = s.strip_suffix(tail) {
            s = t.to_string();
        }
    }
    // 纯日期段：2024-11-20 / 20241120 / 2024.11.20
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    while i < chars.len() {
        // 8 位纯数字
        if chars[i].is_ascii_digit() {
            let mut j = i;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            let run = j - i;
            let next_sep = chars.get(j).copied();
            let prev_ok = i == 0 || !chars[i - 1].is_ascii_digit();
            if prev_ok && (run == 8 || run == 6 || run == 4) && !matches!(next_sep, Some(c) if c.is_ascii_digit())
            {
                out.push(' ');
                i = j;
                continue;
            }
            // 4 位年份被分隔符包着：2024-11-20
            if run == 4 && prev_ok {
                let sep_after = matches!(next_sep, Some('-') | Some('_') | Some('.'));
                if sep_after {
                    // 检查 4-2-2 形状
                    let d2 = chars.get(j + 1).map(|c| c.is_ascii_digit()).unwrap_or(false);
                    let d3 = chars.get(j + 2).map(|c| c.is_ascii_digit()).unwrap_or(false);
                    let sep2 = chars.get(j + 3).copied();
                    let d4 = chars.get(j + 4).map(|c| c.is_ascii_digit()).unwrap_or(false);
                    let d5 = chars.get(j + 5).map(|c| c.is_ascii_digit()).unwrap_or(false);
                    if d2 && d3 && matches!(sep2, Some('-') | Some('_') | Some('.')) && d4 && d5 {
                        out.push(' ');
                        i = j + 6;
                        continue;
                    }
                }
            }
            for c in &chars[i..j] {
                out.push(*c);
            }
            i = j;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty() && (t.len() >= 2 || t.chars().all(|c| c.is_ascii_digit())))
        .map(|t| t.to_string())
        .collect()
}

/// 两个模型名是否指同一个模型（宽容，目标是"不浪费每一家"）。
///
/// 判据与生产实现一致：词干集合相等，或共享 ≥2 个词干。
/// 真站常回别名/展示名/版本后缀（请求 `glm-v4-flash` 回
/// `the model-V4-Flash-0731-Fast`），这些共享 ≥2 个词干算同一模型；
/// 换族路由（请求 `v4-flash` 回 `glm-r1-7`）只共享不到 2 个，算偷换。
fn name_equiv(a: &str, b: &str) -> bool {
    let ta = name_canon(a);
    let tb = name_canon(b);
    if ta.is_empty() || tb.is_empty() {
        return true; // 名字不可解析时不武断判偷换
    }
    let sa: std::collections::HashSet<&String> = ta.iter().collect();
    let sb: std::collections::HashSet<&String> = tb.iter().collect();
    if sa == sb {
        return true;
    }
    sa.intersection(&sb).count() >= 2
}

#[derive(Debug, Clone)]
pub struct ProbeOpts {
    /// 最多探多少个组（0 = 全部）
    pub limit: usize,
    /// 并发数（免费站很多会超时，并发低了一轮跑几十分钟）
    pub concurrency: usize,
    /// 不按清单过滤，全部启用组都探（慢，但能发现清单外的能力）
    pub all: bool,
    /// 单次请求超时
    pub timeout: Duration,
}

impl Default for ProbeOpts {
    fn default() -> Self {
        Self {
            limit: 0,
            concurrency: 24,
            all: false,
            timeout: Duration::from_secs(12),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProbeReport {
    pub model: String,
    pub model_key: String,
    pub probed: usize,
    pub ok: usize,
    pub ms: u64,
    pub path: String,
}

/// 探测单个组。返回 `(kind, lat, code, err)`。
async fn probe_one(
    gid: &str,
    chat_url: &str,
    key: &str,
    sdk: (String, String),
    browser_headers: bool,
    model: &str,
    pool: &HttpPool,
    timeout: Duration,
) -> (CapsKind, f64, i64, String) {
    let body = json!({
        "model": model,
        "messages": [{ "role": "user", "content": "reply with: ok" }],
        "max_tokens": 8,
        "stream": false,
    });
    let raw = serde_json::to_vec(&body).unwrap_or_default();
    let mut last = (CapsKind::Unknown, 0.0, 0i64, String::from("no attempt"));

    // 两套头：先 SDK 指纹（真实客户端形状），再浏览器头（部分站 WAF 只放行浏览器）。
    for (pass, browser) in [(0u8, browser_headers), (1u8, !browser_headers)] {
        if pass == 1 && !matches!(last.0, CapsKind::Unknown) {
            break; // 已经有明确结论，不必换头重试
        }
        let t0 = Instant::now();
        let mut req = UpstreamRequest::new(chat_url, key, raw.clone().into(), false);
        req.browser_headers = browser;
        req.sdk_version = sdk.clone();
        req.first_byte_timeout = timeout;
        req.total_timeout = timeout;
        let ms = t0.elapsed().as_secs_f64();
        match upstream::call(pool, &req).await {
            UpstreamOutcome::Json {
                body,
                content_type,
                status,
                ..
            } => {
                let lat = t0.elapsed().as_secs_f64();
                let text = String::from_utf8_lossy(&body).to_string();
                let _ = (content_type, status);
                match serde_json::from_slice::<Value>(&body) {
                    Ok(v) => {
                        let ch = v.get("choices").and_then(|c| c.as_array()).and_then(|a| a.first());
                        let msg = ch
                            .and_then(|c| c.get("message"))
                            .and_then(|m| m.as_object());
                        let content = msg
                            .and_then(|m| m.get("content"))
                            .and_then(|c| c.as_str())
                            .or_else(|| ch.and_then(|c| c.get("text")).and_then(|t| t.as_str()))
                            .unwrap_or("");
                        // 思考型模型在 max_tokens 只有 8 时，正文空间被思考吃光，
                        // content 空但 reasoning 有内容 —— 这已经证明"站真能出字"，
                        // 不能记成 NoModel。
                        let thinking = msg
                            .and_then(|m| {
                                m.get("reasoning_content")
                                    .or_else(|| m.get("reasoning"))
                            })
                            .and_then(|c| c.as_str())
                            .unwrap_or("");
                        let has_shape = msg.is_some()
                            || ch.and_then(|c| c.get("delta")).is_some()
                            || ch.and_then(|c| c.get("text")).is_some();
                        if !has_shape {
                            last = (
                                CapsKind::Proto,
                                0.0,
                                200,
                                format!("200-but-no-choices:{}", head(&text, 120)),
                            );
                            continue;
                        }
                        if !thinking.trim().is_empty() && content.trim().is_empty() {
                            // 思考已出字，说明站认得这个模型；不用 stub/子名再判
                            return (CapsKind::Ok, lat, 200, String::new());
                        }
                        if let Some(stub) = detect_stub(content) {
                            last = (
                                CapsKind::NoModel,
                                0.0,
                                200,
                                format!("200-but-stub:{stub}:{}", head(&text, 110)),
                            );
                            continue;
                        }
                        let ret = v.get("model").and_then(|m| m.as_str()).unwrap_or("");
                        if !ret.is_empty() && !name_equiv(ret, model) {
                            last = (
                                CapsKind::NoModel,
                                0.0,
                                200,
                                format!("model-substituted:{ret}:{}", head(&text, 110)),
                            );
                            continue;
                        }
                        return (CapsKind::Ok, lat, 200, String::new());
                    }
                    Err(_) => {
                        last = (
                            CapsKind::Proto,
                            0.0,
                            200,
                            format!("200-but-not-json:{}", head(&text, 120)),
                        );
                        continue;
                    }
                }
            }
            UpstreamOutcome::Stream { .. } => {
                // 探针发的是 stream:false，不该拿到流；拿到说明站方无视了 stream 字段，
                // 但能出流本身是好事，按可用记。
                return (CapsKind::Ok, t0.elapsed().as_secs_f64(), 200, String::new());
            }
            UpstreamOutcome::Fail {
                kind: _,
                status,
                detail,
                ..
            } => {
                let lat = t0.elapsed().as_secs_f64();
                let k = CapsKind::classify(status as i64, &detail, false);
                last = (k, lat, status as i64, head(&detail, 180));
                // 只有"可能是临时抖动/被 WAF 挡"的状态才值得换头再试一次
                if !v597_probe_status_retryable(status) {
                    break;
                }
            }
        }
        let _ = gid;
        let _ = ms;
    }
    last
}

fn head(s: &str, n: usize) -> String {
    let t = s.replace('\n', " ").replace('\r', " ");
    if t.chars().count() <= n {
        t
    } else {
        t.chars().take(n).collect()
    }
}

/// 读已有快照（合并用）。损坏就当空的。
fn load_existing(path: &Path) -> HashMap<String, Value> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    // v0.2.564：容忍 Windows 工具写出的 UTF-8 BOM 前缀（serde_json 不认 BOM 会整份判损坏）；
    // 无 BOM 的常规快照逐字节不变。
    let text = text.trim_start_matches('\u{feff}');
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return HashMap::new();
    };
    v.get("groups")
        .and_then(|g| g.as_object())
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default()
}

/// 探测一个模型在全池的真实可用性，写 `chat_caps.d/<model_key>.json`。
///
/// 待探组的选择顺序（与 `_probe_model.py` 一致，但优先已实测 ok 的组，先保收益）：
/// 1. 清单里声明有这个模型（`inv_map` 命中，用站方真实写法）
/// 2. 上一轮快照里 ok 的组（复核，防止一次抖动被永久踢掉）
/// 3. `all=true` 时其余全部启用组
pub async fn probe_model(
    snap: &Arc<Snapshot>,
    pool: &HttpPool,
    model: &str,
    opts: &ProbeOpts,
    out_dir: &Path,
) -> ProbeReport {
    let t0 = Instant::now();
    let mk = model_key(model);
    let mut rep = ProbeReport {
        model: model.to_string(),
        model_key: mk.clone(),
        ..Default::default()
    };
    if mk.is_empty() {
        return rep;
    }
    let path = out_dir.join(format!("{mk}.json"));
    let prev = load_existing(&path);
    rep.path = path.to_string_lossy().to_string();

    // 待探清单：gid → (chat_url, key, sdk, browser_headers)
    let mut todo: Vec<(String, String, String, (String, String), bool, String)> = Vec::new();
    let mut seen: std::collections::HashSet<String> = Default::default();

    let sdk_of = |g: &crate::registry::GroupView| -> (String, String) {
        let first = g
            .cfg
            .accounts
            .iter()
            .find(|a| a.is_enabled())
            .map(|a| a.name.clone())
            .unwrap_or_default();
        gw_core::fingerprint::account_profile(&g.cfg.accounts, &first)
    };

    // 1) 清单声明有 → 用站方真实写法
    for gi in snap.candidate_groups(model) {
        let g = &snap.groups[gi];
        let Some((idx, acct)) = g.enabled_accounts().next() else {
            continue;
        };
        if acct.key.trim().is_empty() {
            continue;
        }
        // 用 match_model 而不是 inv_map：它还会走 model_rewrite，
        // 这样"靠改写认识这个模型"的组（sensenova 的 glm-flash →
        // sensenova-6.8-flash）才会拿站方真实名去探。
        let Some(real) = g.match_model(model, idx, false) else {
            continue;
        };
        if !seen.insert(g.id.clone()) {
            continue;
        }
        todo.push((
            g.id.clone(),
            g.chat_url.clone(),
            acct.key.clone(),
            sdk_of(g),
            g.cfg
                .browser_headers
                .as_ref()
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            real,
        ));
    }

    // 2) 上一轮 ok 的组复核（清单可能漏了它，但实测出过字）
    let prev_ok: Vec<String> = prev
        .iter()
        .filter(|(_, v)| v.get("ok").and_then(|v| v.as_bool()) == Some(true))
        .map(|(k, _)| k.clone())
        .collect();
    for gid in prev_ok {
        if !seen.insert(gid.clone()) {
            continue;
        }
        let Some(gi) = snap.index_of(&gid) else {
            continue;
        };
        let g = &snap.groups[gi];
        if !g.enabled {
            continue;
        }
        let Some((idx, acct)) = g.enabled_accounts().next() else {
            continue;
        };
        if acct.key.trim().is_empty() {
            continue;
        }
        let Some(real) = g.match_model(model, idx, false) else {
            continue;
        };
        todo.push((
            gid,
            g.chat_url.clone(),
            acct.key.clone(),
            sdk_of(g),
            g.cfg
                .browser_headers
                .as_ref()
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            real,
        ));
    }

    // 3) 兜底全池
    if opts.all {
        for g in snap.groups.iter() {
            if !g.enabled || seen.contains(&g.id) {
                continue;
            }
            let Some((idx, acct)) = g.enabled_accounts().next() else {
                continue;
            };
            if acct.key.trim().is_empty() {
                continue;
            }
            let Some(real) = g.match_model(model, idx, false) else {
                continue;
            };
            seen.insert(g.id.clone());
            todo.push((
                g.id.clone(),
                g.chat_url.clone(),
                acct.key.clone(),
                sdk_of(g),
                g.cfg
                    .browser_headers
                    .as_ref()
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                real,
            ));
        }
    }

    if opts.limit > 0 && todo.len() > opts.limit {
        todo.truncate(opts.limit);
    }

    // 并发跑，边跑边记（一轮可能几十分钟，中途崩了也要留下成果）
    let conc = v645_probe_concurrency_floor(opts.concurrency);
    let mut results: HashMap<String, Value> = prev.clone();
    let total = todo.len();
    let mut done = 0usize;
    let mut ok_n = 0usize;
    let mut it = todo.into_iter();
    let mut inflight = FuturesUnordered::new();

    loop {
        while inflight.len() < conc {
            match it.next() {
                Some((gid, url, key, sdk, bh, real)) => {
                    let model = real.clone();
                    let pool_ref = pool;
                    inflight.push(async move {
                        let r = probe_one(
                            &gid, &url, &key, sdk, bh, &model, pool_ref, opts.timeout,
                        )
                        .await;
                        (gid, r)
                    });
                }
                None => break,
            }
        }
        if inflight.is_empty() {
            break;
        }
        if let Some((gid, (kind, lat, code, err))) = inflight.next().await {
            done += 1;
            if kind.is_ok() {
                ok_n += 1;
            }
            results.insert(
                gid,
                json!({
                    "ok": kind.is_ok(),
                    "hdr": if kind.is_ok() { "sdk" } else { "" },
                    "code": code,
                    "err": err,
                    // v0.2.580：延迟展示舍入改走 v580_secs_2dp（常规值逐位不变，非有限/负值归 0）。
                    "lat": v580_secs_2dp(lat),
                }),
            );
            if done % 100 == 0 {
                save_caps(&path, model, &mk, &results);
            }
        }
    }

    save_caps(&path, model, &mk, &results);
    rep.probed = done;
    rep.ok = ok_n;
    rep.ms = t0.elapsed().as_millis() as u64;
    let _ = total;
    rep
}

/// v0.2.645：探测并发数下限钳位（`opts.concurrency.max(1)`）抽成纯函数。
/// 与旧内联 `max(1)` 逐位一致：`0` 归一为 1，`1` 及以上原样返回，`usize::MAX` 不溢出。
fn v645_probe_concurrency_floor(concurrency: usize) -> usize {
    concurrency.max(1)
}

/// v0.2.580：秒级延迟保留两位小数的展示舍入，即 `(lat * 100.0).round() / 100.0`。
/// 常规有限延迟与旧内联式逐位一致；非有限（NaN / ±Inf）或负值返回 0.0；
/// 相乘溢出成 ±Inf 或四舍五入后非有限回落 0.0，不再把非有限数写进快照 JSON（会变成 null）。
fn v580_secs_2dp(lat: f64) -> f64 {
    if !lat.is_finite() || lat < 0.0 {
        return 0.0;
    }
    let raw = lat * 100.0;
    if !raw.is_finite() {
        return 0.0;
    }
    let v = raw.round() / 100.0;
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// v0.2.597：上游失败状态码是否值得换一套请求头重试一次（纯函数）。
/// 与旧内联 `matches!(status, 403 | 429 | 500 | 502 | 503 | 0)` 对全部 u16 状态码逐位一致。
fn v597_probe_status_retryable(status: u16) -> bool {
    matches!(status, 403 | 429 | 500 | 502 | 503 | 0)
}

/// 写快照（先写临时文件再 rename，别让网关读到半截 JSON）。
fn save_caps(path: &Path, model: &str, mk: &str, groups: &HashMap<String, Value>) {
    let doc = json!({
        "model": model,
        "model_key": mk,
        "at": chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        "groups": groups,
    });
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string(&doc) {
        let _ = crate::registry::atomic_write(path, text.as_bytes());
    }
}

/// 该模型的快照是否还新鲜（不存在 / 过期都算需要重探）。
pub fn needs_probe(dir: &Path, model: &str, ttl: u64) -> bool {
    let mk = model_key(model);
    if mk.is_empty() {
        return false;
    }
    let p = dir.join(format!("{mk}.json"));
    let Ok(md) = std::fs::metadata(&p) else {
        return true;
    };
    // v0.2.543：同名目录也能被 metadata 读到并带 mtime，不能当新鲜快照。
    if !md.is_file() {
        return true;
    }
    let Ok(t) = md.modified() else { return true };
    let Ok(d) = t.duration_since(std::time::UNIX_EPOCH) else {
        return true;
    };
    gw_core::model::now_secs().saturating_sub(d.as_secs()) >= ttl
}

/// 目录下已有的快照文件数（面板展示用）。
pub fn count_snapshots(dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    rd.filter_map(|e| e.ok())
        // v0.2.543：只统计真实文件，目录名为 *.json 不计入快照数。
        .filter(|e| e.path().is_file())
        .filter(|e| e.path().extension().map(|x| x == "json").unwrap_or(false))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_detection_matches_python_scope() {
        assert_eq!(detect_stub("生成失败"), Some("生成失败"));
        assert_eq!(detect_stub("  余额不足。"), Some("余额不足"));
        assert_eq!(detect_stub("Not Found"), Some("not found"));
        // 正常回复不能被当空壳
        assert_eq!(detect_stub("ok"), None);
        assert_eq!(detect_stub("The answer is 42"), None);
        // 空正文不算"空壳话术"（由调用方判 has_shape）
        assert_eq!(detect_stub(""), None);
    }

    #[test]
    fn model_name_equivalence_tolerates_versions() {
        // 完全同名、日期尾巴、供应商前缀展示名都要认
        assert!(name_equiv("gpt-5.6-terra", "gpt-5.6-terra"));
        assert!(name_equiv("command-r-08", "command-r-08-2024"));
        assert!(name_equiv("glm-v4-flash", "the model-V4-Flash-0731-Fast"));
        assert!(name_equiv("glm-v4-flash", "Ali/glm-v4-flash-0731"));
        // 换族路由是偷换，不能认
        assert!(!name_equiv("glm-v4-flash", "glm-r1-7"));
        assert!(!name_equiv("claude-sonnet-4-5", "gpt-5.6-terra"));
    }

    #[test]
    fn needs_probe_true_when_missing() {
        let dir = std::env::temp_dir().join("gwprobe_test_x");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(needs_probe(&dir, "no-such-model", 60));
        assert!(!needs_probe(&dir, "", 60));
    }

    use std::path::PathBuf;

    // ---- §4.429：probe.rs 三个纯测试直测 detect_stub/name_canon/name_equiv/head、快照读写/needs_probe/count_snapshots，以及本地 mock 服务器下的 probe_one/probe_model 异步路径 ----
    fn probe_tmp(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "gw_probe_4429_{}_{}_{}",
            tag,
            std::process::id(),
            nanos
        ))
    }

    struct ProbeMock {
        base: String,
        url: String,
        seen: Arc<std::sync::Mutex<Vec<String>>>,
        handle: tokio::task::JoinHandle<()>,
    }

    async fn probe_mock(responses: Vec<(u16, &'static str, String)>) -> ProbeMock {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen2 = seen.clone();
        let handle = tokio::spawn(async move {
            for (status, ct, body) in responses {
                let Ok((mut sock, _)) = listener.accept().await else {
                    return;
                };
                let mut buf: Vec<u8> = Vec::new();
                let mut tmp = [0u8; 4096];
                let mut hend: Option<usize> = None;
                loop {
                    if hend.is_none() {
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            hend = Some(pos + 4);
                        }
                    }
                    if let Some(h) = hend {
                        let head_txt = String::from_utf8_lossy(&buf[..h]).to_string();
                        let cl = head_txt
                            .lines()
                            .find_map(|l| {
                                let (k, v) = l.split_once(':')?;
                                if k.eq_ignore_ascii_case("content-length") {
                                    v.trim().parse::<usize>().ok()
                                } else {
                                    None
                                }
                            })
                            .unwrap_or(0);
                        if buf.len() >= h + cl {
                            break;
                        }
                    }
                    let n = sock.read(&mut tmp).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                }
                seen2
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&buf).to_string());
                let reason = match status {
                    200 => "OK",
                    401 => "Unauthorized",
                    403 => "Forbidden",
                    429 => "Too Many Requests",
                    _ => "Status",
                };
                let resp = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        });
        ProbeMock {
            base: format!("http://{addr}/v1"),
            url: format!("http://{addr}/v1/chat/completions"),
            seen,
            handle,
        }
    }

    #[test]
    fn probe_stub_canon_equiv_and_head_edges() {
        assert_eq!(STUBS.len(), 18);
        for &s in STUBS {
            assert_eq!(detect_stub(s), Some(s), "{s}");
            let up = s.to_uppercase();
            assert_eq!(detect_stub(&up), Some(s), "{up}");
        }
        assert_eq!(detect_stub("  余额不足。"), Some("余额不足"));
        assert_eq!(detect_stub("，生成失败！"), Some("生成失败"));
        assert_eq!(detect_stub("。。:：!!  "), None);
        assert_eq!(detect_stub(" \t\r\n "), None);
        assert_eq!(detect_stub("error happened"), None);
        assert_eq!(detect_stub("生成失败 了"), None);
        assert_eq!(detect_stub("not-found"), None);
        assert_eq!(detect_stub("ok"), None);

        let cases: &[(&str, &[&str])] = &[
            ("command-r-08-2024", &["command", "08"]),
            ("glm-v4-flash-0731-fast", &["glm", "v4", "flash", "fast"]),
            ("glm-v4-flash-20241120", &["glm", "v4", "flash"]),
            ("glm-v4-flash-0731", &["glm", "v4", "flash"]),
            ("model-2024.11.20", &["model", "11", "20"]),
            ("model-2024-11-20", &["model", "11", "20"]),
            ("x-2024_11_20", &["11", "20"]),
            ("OpenAI/gpt-5-2024-11-20", &["gpt", "5", "11", "20"]),
            ("[中文标签]GPT-5", &["gpt", "5"]),
            ("[a]b[c]d", &["bd"]),
            ("[unclosed", &["unclosed"]),
            ("close]only", &["close", "only"]),
            ("Ali/GLM-4.7", &["glm", "4", "7"]),
            ("foo_bar/Model-X", &["model"]),
            ("/model", &["model"]),
            ("a b/model", &["model"]),
            ("x/y/z", &[]),
            ("abc:free", &["abc"]),
            ("abc-free", &["abc"]),
            ("abc-free:free", &["abc"]),
            ("abc_free", &["abc", "free"]),
            ("中文模型", &[]),
            ("gpt-5", &["gpt", "5"]),
            ("a1-b2", &["a1", "b2"]),
            ("gpt5.4", &["gpt5", "4"]),
            ("123456", &[]),
            ("1234567", &["1234567"]),
            ("2024", &[]),
            ("", &[]),
        ];
        for (raw, want) in cases {
            let got = name_canon(raw);
            assert_eq!(got, *want, "{raw}");
        }

        assert!(name_equiv("", "gpt-5"));
        assert!(name_equiv("gpt-5", ""));
        assert!(name_equiv("中文", "x"));
        assert!(name_equiv("x", "y"));
        assert!(name_equiv("gpt-5", "gpt-5"));
        assert!(name_equiv("gpt-5", "gpt-5-2024"));
        assert!(name_equiv("gpt-5.4", "GPT-5-4"));
        assert!(name_equiv("glm-v4-flash", "glm-v4-other"));
        assert!(!name_equiv("glm-v4-flash", "glm-r1"));
        assert!(!name_equiv("a1", "b2"));
        assert!(!name_equiv("other-model", "gpt-5.4"));
        assert!(!name_equiv("glm-4.7", "other-m2"));
        assert!(!name_equiv("glm-4.7", "other-model"));

        assert_eq!(head("abc", 5), "abc");
        assert_eq!(head("", 5), "");
        assert_eq!(head("abcdef", 3), "abc");
        assert_eq!(head("abc", 0), "");
        assert_eq!(head("a\nb\rc", 10), "a b c");
        assert_eq!(head("a\r\nb", 3), "a  ");
        assert_eq!(head("一二三四五", 3), "一二三");
        assert_eq!(head("😀😀😀", 2), "😀😀");
    }

    #[test]
    fn probe_snapshot_io_and_needs_probe_edges() {
        let opts = ProbeOpts::default();
        assert_eq!(opts.limit, 0);
        assert_eq!(opts.concurrency, 24);
        assert!(!opts.all);
        assert_eq!(opts.timeout, Duration::from_secs(12));
        let rep = ProbeReport::default();
        assert_eq!(rep.model, "");
        assert_eq!(rep.model_key, "");
        assert_eq!(rep.probed, 0);
        assert_eq!(rep.ok, 0);
        assert_eq!(rep.ms, 0);
        assert_eq!(rep.path, "");

        let dir = probe_tmp("io");
        assert!(!dir.exists());
        assert_eq!(count_snapshots(&dir), 0);
        assert!(load_existing(&dir.join("missing.json")).is_empty());
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(count_snapshots(&dir), 0);

        let bad = dir.join("bad.json");
        std::fs::write(&bad, "not-json").unwrap();
        assert!(load_existing(&bad).is_empty());
        std::fs::write(&bad, "{}").unwrap();
        assert!(load_existing(&bad).is_empty());
        std::fs::write(&bad, r#"{"groups":[1,2,3]}"#).unwrap();
        assert!(load_existing(&bad).is_empty());
        std::fs::write(&bad, r#"{"groups":null}"#).unwrap();
        assert!(load_existing(&bad).is_empty());
        std::fs::write(
            &bad,
            r#"{"model":"x","groups":{"g1":{"ok":true},"g2":{"ok":false,"code":401}}}"#,
        )
        .unwrap();
        let loaded = load_existing(&bad);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded["g1"], json!({"ok": true}));
        assert_eq!(loaded["g2"], json!({"ok": false, "code": 401}));

        assert!(!needs_probe(&dir, "", 3600));
        assert!(!needs_probe(&dir, "gpt-*", 3600));
        assert!(!needs_probe(&dir, "a|b", 3600));
        let mk = model_key("gpt-5.4");
        assert!(!mk.is_empty());
        assert!(needs_probe(&dir, "gpt-5.4", 3600));

        let snap = dir.join(format!("{mk}.json"));
        let mut groups: HashMap<String, Value> = HashMap::new();
        groups.insert("g1".into(), json!({"ok": true, "hdr": "sdk"}));
        groups.insert("g2".into(), json!({"ok": false, "err": "boom"}));
        save_caps(&snap, "gpt-5.4", &mk, &groups);
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(&snap).unwrap()).unwrap();
        assert_eq!(doc["model"], "gpt-5.4");
        assert_eq!(doc["model_key"], mk);
        assert_eq!(doc["groups"], json!(groups));
        let at = doc["at"].as_str().unwrap();
        assert_eq!(at.chars().count(), 19);
        let ab = at.as_bytes();
        assert_eq!(ab[4], b'-');
        assert_eq!(ab[7], b'-');
        assert_eq!(ab[10], b' ');
        assert_eq!(ab[13], b':');
        assert_eq!(ab[16], b':');
        let names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert!(!names.iter().any(|n| n.contains(".tmp")));
        assert!(names.contains(&format!("{mk}.json")));

        assert!(!needs_probe(&dir, "gpt-5.4", 3600));
        assert!(!needs_probe(&dir, "GPT-5.4", 3600));
        assert!(needs_probe(&dir, "gpt-5.4", 0));
        assert!(needs_probe(&dir, "other-model", 3600));

        let nested = dir.join("nested").join("deep").join("m.json");
        let mut g2: HashMap<String, Value> = HashMap::new();
        g2.insert("gx".into(), json!({"ok": true}));
        save_caps(&nested, "Model-M", "modelm", &g2);
        assert!(nested.exists());
        let nd: Value = serde_json::from_str(&std::fs::read_to_string(&nested).unwrap()).unwrap();
        assert_eq!(nd["model"], "Model-M");
        assert_eq!(nd["model_key"], "modelm");
        assert_eq!(nd["groups"], json!({"gx": {"ok": true}}));
        assert_eq!(load_existing(&nested).len(), 1);
        save_caps(&nested, "Model-M", "modelm", &HashMap::new());
        let nd2: Value = serde_json::from_str(&std::fs::read_to_string(&nested).unwrap()).unwrap();
        assert_eq!(nd2["groups"], json!({}));
        assert!(load_existing(&nested).is_empty());

        let count_dir = dir.join("cnt");
        std::fs::create_dir_all(&count_dir).unwrap();
        for f in ["a.json", "b.JSON", "c.json", "notes.txt", "d.json.bak"] {
            std::fs::write(count_dir.join(f), "{}").unwrap();
        }
        assert_eq!(count_snapshots(&count_dir), 2);
        assert_eq!(count_snapshots(&dir), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn probe_one_and_probe_model_mock_async_edges() {
        let pool = HttpPool::new().expect("direct client");
        let sdk = ("probe-sdk".to_string(), "1.2.3".to_string());

        // (a) 非法密钥在发请求之前就被本地拦截：classify(0, "密钥…") → Auth，且不会再换头重试
        let r = probe_one(
            "g_invalid",
            "http://127.0.0.1:1/v1/chat/completions",
            "bad\nkey",
            sdk.clone(),
            false,
            "gpt-5.4",
            &pool,
            Duration::from_millis(800),
        )
        .await;
        assert_eq!(r.0, CapsKind::Auth);
        assert_eq!(r.2, 0);
        assert_eq!(r.3, "密钥含非法字符，无法放进请求头");
        assert!(r.1 >= 0.0);

        // (b) 本地监听但永不回包：两套头各自超时一次，返回 Unknown/0
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let holds = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let holds2 = holds.clone();
        let hold_task = tokio::spawn(async move {
            let mut socks = Vec::new();
            while let Ok((sock, _)) = listener.accept().await {
                holds2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                socks.push(sock);
                if socks.len() >= 2 {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    break;
                }
            }
        });
        let r = probe_one(
            "g_timeout",
            &format!("http://{addr}/v1/chat/completions"),
            "sk-ok",
            sdk.clone(),
            false,
            "gpt-5.4",
            &pool,
            Duration::from_millis(200),
        )
        .await;
        for _ in 0..100 {
            if holds.load(std::sync::atomic::Ordering::SeqCst) >= 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(holds.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert_eq!(r.0, CapsKind::Unknown);
        assert_eq!(r.2, 0);
        assert_eq!(r.3, "上游 0 秒内无响应（首字节超时）");
        assert!(r.1 >= 0.0);
        hold_task.abort();

        // (c1) 200 正常出字：Ok，且请求体/鉴权头形状正确，只打一次
        let mock = probe_mock(vec![(
            200,
            "application/json",
            r#"{"model":"gpt-5.4","choices":[{"message":{"content":"ok"}}]}"#.to_string(),
        )])
        .await;
        let r = probe_one(
            "g_ok",
            &mock.url,
            "sk-test-key",
            sdk.clone(),
            false,
            "gpt-5.4",
            &pool,
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(r.0, CapsKind::Ok);
        assert_eq!(r.2, 200);
        assert_eq!(r.3, "");
        assert!(r.1 >= 0.0);
        {
            let seen = mock.seen.lock().unwrap();
            assert_eq!(seen.len(), 1);
            let req = &seen[0];
            assert!(req.contains("\"model\":\"gpt-5.4\""));
            assert!(req.contains("\"max_tokens\":8"));
            assert!(req.contains("\"stream\":false"));
            assert!(req.contains("reply with: ok"));
            assert!(req.to_lowercase().contains("bearer sk-test-key"));
        }
        mock.handle.abort();

        // (c2) 200 空壳话术 → NoModel（err 带 200-but-stub 前缀与正文）
        let mock = probe_mock(vec![(
            200,
            "application/json",
            r#"{"model":"gpt-5.4","choices":[{"message":{"content":"生成失败。"}}]}"#.to_string(),
        )])
        .await;
        let r = probe_one(
            "g_stub",
            &mock.url,
            "sk-1",
            sdk.clone(),
            false,
            "gpt-5.4",
            &pool,
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(r.0, CapsKind::NoModel);
        assert_eq!(r.1, 0.0);
        assert_eq!(r.2, 200);
        assert!(r.3.starts_with("200-but-stub:生成失败:"), "{}", r.3);
        assert!(r.3.contains("生成失败。"));
        assert_eq!(mock.seen.lock().unwrap().len(), 1);
        mock.handle.abort();

        // (c3) 回包 model 被换成别的族 → NoModel（model-substituted）
        let mock = probe_mock(vec![(
            200,
            "application/json",
            r#"{"model":"other-model","choices":[{"message":{"content":"ok"}}]}"#.to_string(),
        )])
        .await;
        let r = probe_one(
            "g_sub",
            &mock.url,
            "sk-1",
            sdk.clone(),
            false,
            "gpt-5.4",
            &pool,
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(r.0, CapsKind::NoModel);
        assert_eq!(r.1, 0.0);
        assert_eq!(r.2, 200);
        assert!(r.3.starts_with("model-substituted:other-model:"), "{}", r.3);
        assert_eq!(mock.seen.lock().unwrap().len(), 1);
        mock.handle.abort();

        // (c4) 回包 model 只是别名/版本写法差异 → 仍判 Ok
        let mock = probe_mock(vec![(
            200,
            "application/json",
            r#"{"model":"GPT-5-4","choices":[{"message":{"content":"ok"}}]}"#.to_string(),
        )])
        .await;
        let r = probe_one(
            "g_alias",
            &mock.url,
            "sk-1",
            sdk.clone(),
            false,
            "gpt-5.4",
            &pool,
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(r.0, CapsKind::Ok);
        assert_eq!(r.2, 200);
        assert_eq!(r.3, "");
        mock.handle.abort();

        // (c5) 只有 reasoning_content 出字：先于 stub/改名判定，直接 Ok
        let mock = probe_mock(vec![(
            200,
            "application/json",
            r#"{"model":"totally-other","choices":[{"message":{"content":"","reasoning_content":"思考中"}}]}"#
                .to_string(),
        )])
        .await;
        let r = probe_one(
            "g_think",
            &mock.url,
            "sk-1",
            sdk.clone(),
            false,
            "gpt-5.4",
            &pool,
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(r.0, CapsKind::Ok);
        assert_eq!(r.2, 200);
        assert_eq!(r.3, "");
        assert_eq!(mock.seen.lock().unwrap().len(), 1);
        mock.handle.abort();

        // (c6) 200 但结构没有 choices/message → Proto（200-but-no-choices）
        let mock = probe_mock(vec![(200, "application/json", r#"{"foo":1}"#.to_string())]).await;
        let r = probe_one(
            "g_shape",
            &mock.url,
            "sk-1",
            sdk.clone(),
            false,
            "gpt-5.4",
            &pool,
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(r.0, CapsKind::Proto);
        assert_eq!(r.1, 0.0);
        assert_eq!(r.2, 200);
        assert_eq!(r.3, "200-but-no-choices:{\"foo\":1}");
        mock.handle.abort();

        // (c7) 200 空正文：被 upstream 的空壳拦截转成 Fail(200)，probe_one 归 Unknown
        let empty_detail = "上游返回 200 但正文为空（choices[0].message.content 为空）";
        let mock = probe_mock(vec![(
            200,
            "application/json",
            r#"{"choices":[{"message":{"content":""}}]}"#.to_string(),
        )])
        .await;
        let r = probe_one(
            "g_empty",
            &mock.url,
            "sk-1",
            sdk.clone(),
            false,
            "gpt-5.4",
            &pool,
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(r.0, CapsKind::Unknown);
        assert_eq!(r.2, 200);
        assert_eq!(r.3, empty_detail);
        assert_eq!(mock.seen.lock().unwrap().len(), 1);
        mock.handle.abort();

        // (c8) 403：Auth，只打一次（结论已明确，不再换头）
        let mock = probe_mock(vec![(
            403,
            "application/json",
            r#"{"error":{"message":"forbidden"}}"#.to_string(),
        )])
        .await;
        let r = probe_one(
            "g_403",
            &mock.url,
            "sk-1",
            sdk.clone(),
            false,
            "gpt-5.4",
            &pool,
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(r.0, CapsKind::Auth);
        assert_eq!(r.2, 403);
        assert!(r.3.starts_with("HTTP 403："), "{}", r.3);
        assert!(r.3.contains("forbidden"));
        assert_eq!(mock.seen.lock().unwrap().len(), 1);
        mock.handle.abort();

        // (c9) 401 但正文含"不支持"：模型关键词优先于状态码 → NoModel
        let mock = probe_mock(vec![(
            401,
            "application/json",
            r#"{"error":{"message":"模型不支持"}}"#.to_string(),
        )])
        .await;
        let r = probe_one(
            "g_401m",
            &mock.url,
            "sk-1",
            sdk.clone(),
            false,
            "gpt-5.4",
            &pool,
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(r.0, CapsKind::NoModel);
        assert_eq!(r.2, 401);
        assert!(r.3.starts_with("HTTP 401："), "{}", r.3);
        assert!(r.3.contains("模型不支持"));
        mock.handle.abort();

        // (c10) 429 纯文本：归 Unknown 且属可重试集合 → 换头重试一次，共 2 次请求
        let mock = probe_mock(vec![
            (429, "text/plain", "rate limited".to_string()),
            (429, "text/plain", "rate limited".to_string()),
        ])
        .await;
        let r = probe_one(
            "g_429",
            &mock.url,
            "sk-1",
            sdk.clone(),
            false,
            "gpt-5.4",
            &pool,
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(r.0, CapsKind::Unknown);
        assert_eq!(r.2, 429);
        assert_eq!(r.3, "HTTP 429：rate limited");
        assert_eq!(mock.seen.lock().unwrap().len(), 2);
        mock.handle.abort();

        // (c11) 500 纯文本：同样重试一次，最终返回最后一次结果
        let mock = probe_mock(vec![
            (500, "text/plain", "boom".to_string()),
            (500, "text/plain", "boom".to_string()),
        ])
        .await;
        let r = probe_one(
            "g_500",
            &mock.url,
            "sk-1",
            sdk.clone(),
            false,
            "gpt-5.4",
            &pool,
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(r.0, CapsKind::Unknown);
        assert_eq!(r.2, 500);
        assert_eq!(r.3, "HTTP 500：boom");
        assert_eq!(mock.seen.lock().unwrap().len(), 2);
        mock.handle.abort();

        // (c12) 200 非 JSON：upstream 转 Fail(FakeSuccess)，非重试代码 → 一次定性
        let mock = probe_mock(vec![(200, "application/json", "not-json".to_string())]).await;
        let r = probe_one(
            "g_notjson",
            &mock.url,
            "sk-1",
            sdk.clone(),
            false,
            "gpt-5.4",
            &pool,
            Duration::from_secs(2),
        )
        .await;
        assert_eq!(r.0, CapsKind::Unknown);
        assert_eq!(r.2, 200);
        assert_eq!(r.3, "上游返回的不是合法 JSON：not-json");
        assert_eq!(mock.seen.lock().unwrap().len(), 1);
        mock.handle.abort();

        // (d) probe_model：model_key 为空的伪模型直接返回默认报告，不写任何文件
        let dir = probe_tmp("model");
        std::fs::create_dir_all(&dir).unwrap();
        let empty_cfg = dir.join("empty.json");
        std::fs::write(&empty_cfg, r#"{"groups":{}}"#).unwrap();
        let empty_snap = Arc::new(Snapshot::load(&empty_cfg).unwrap());
        let out_dir = dir.join("caps_out");
        let opts = ProbeOpts::default();
        for bad_model in ["", "gpt-*", "a|b"] {
            let rep = probe_model(&empty_snap, &pool, bad_model, &opts, &out_dir).await;
            assert_eq!(rep.model, bad_model);
            assert_eq!(rep.model_key, "");
            assert_eq!(rep.probed, 0);
            assert_eq!(rep.ok, 0);
            assert_eq!(rep.ms, 0);
            assert_eq!(rep.path, "");
        }
        assert!(!out_dir.exists());

        // (e) probe_model：候选筛选、并发、全池兜底、limit 截断与旧快照合并保留
        let ok_body = r#"{"model":"gpt-5.4","choices":[{"message":{"content":"ok"}}]}"#.to_string();
        let ok_resps: Vec<(u16, &'static str, String)> = (0..6)
            .map(|_| (200, "application/json", ok_body.clone()))
            .collect();
        let mock_ok = probe_mock(ok_resps).await;
        let bad_body = r#"{"error":{"message":"bad key"}}"#.to_string();
        let bad_resps: Vec<(u16, &'static str, String)> = (0..3)
            .map(|_| (401, "application/json", bad_body.clone()))
            .collect();
        let mock_bad = probe_mock(bad_resps).await;
        let cfg_path = dir.join("gateway.json");
        let cfg = json!({
            "exposed_models": ["gpt-5.4"],
            "groups": {
                "g_ok": {
                    "name": "ok-group",
                    "base_url": mock_ok.base.clone(),
                    "upstream_models": ["gpt-5.4"],
                    "accounts": [{"name": "acc-ok", "key": "sk-ok"}]
                },
                "g_bad": {
                    "name": "bad-group",
                    "base_url": mock_bad.base.clone(),
                    "models": ["gpt-5.4"],
                    "browser_headers": true,
                    "accounts": [{"name": "acc-bad", "key": "sk-bad"}]
                },
                "g_disabled": {
                    "enabled": false,
                    "base_url": mock_ok.base.clone(),
                    "models": ["gpt-5.4"],
                    "accounts": [{"name": "acc-off", "key": "sk-off"}]
                },
                "g_nokey": {
                    "base_url": mock_ok.base.clone(),
                    "models": ["gpt-5.4"],
                    "accounts": [{"name": "acc-blank", "key": "   "}]
                },
                "g_wild": {
                    "name": "wild-group",
                    "base_url": mock_ok.base.clone(),
                    "accounts": [{"name": "acc-wild", "key": "sk-wild"}]
                }
            }
        });
        std::fs::write(&cfg_path, cfg.to_string()).unwrap();
        let snap = Arc::new(Snapshot::load(&cfg_path).unwrap());
        let mk = model_key("gpt-5.4");
        let cap_path = out_dir.join(format!("{mk}.json"));

        let opts1 = ProbeOpts {
            limit: 0,
            concurrency: 2,
            all: false,
            timeout: Duration::from_secs(2),
        };
        let rep1 = probe_model(&snap, &pool, "gpt-5.4", &opts1, &out_dir).await;
        assert_eq!(rep1.model, "gpt-5.4");
        assert_eq!(rep1.model_key, mk);
        assert_eq!(rep1.probed, 2);
        assert_eq!(rep1.ok, 1);
        assert_eq!(rep1.path, cap_path.to_string_lossy().to_string());
        assert!(cap_path.exists());
        let doc1: Value =
            serde_json::from_str(&std::fs::read_to_string(&cap_path).unwrap()).unwrap();
        assert_eq!(doc1["model"], "gpt-5.4");
        assert_eq!(doc1["model_key"], mk);
        assert_eq!(doc1["at"].as_str().unwrap().len(), 19);
        let g1 = doc1["groups"].as_object().unwrap();
        assert_eq!(g1.len(), 2);
        assert_eq!(g1["g_ok"]["ok"], true);
        assert_eq!(g1["g_ok"]["hdr"], "sdk");
        assert_eq!(g1["g_ok"]["code"], 200);
        assert_eq!(g1["g_ok"]["err"], "");
        assert!(g1["g_ok"]["lat"].is_number());
        assert_eq!(g1["g_bad"]["ok"], false);
        assert_eq!(g1["g_bad"]["hdr"], "");
        assert_eq!(g1["g_bad"]["code"], 401);
        assert!(g1["g_bad"]["err"]
            .as_str()
            .unwrap()
            .starts_with("HTTP 401："));
        assert!(g1["g_bad"]["lat"].is_number());
        assert_eq!(mock_ok.seen.lock().unwrap().len(), 1);
        assert_eq!(mock_bad.seen.lock().unwrap().len(), 1);

        // all=true + concurrency=0（按 1 处理）：额外兜底 g_wild（无清单组认识任意模型）
        let opts2 = ProbeOpts {
            limit: 0,
            concurrency: 0,
            all: true,
            timeout: Duration::from_secs(2),
        };
        let rep2 = probe_model(&snap, &pool, "gpt-5.4", &opts2, &out_dir).await;
        assert_eq!(rep2.probed, 3);
        assert_eq!(rep2.ok, 2);
        assert_eq!(mock_ok.seen.lock().unwrap().len(), 3);
        assert_eq!(mock_bad.seen.lock().unwrap().len(), 2);
        let doc2: Value =
            serde_json::from_str(&std::fs::read_to_string(&cap_path).unwrap()).unwrap();
        let g2 = doc2["groups"].as_object().unwrap();
        assert_eq!(g2.len(), 3);
        assert_eq!(g2["g_wild"]["ok"], true);
        assert_eq!(g2["g_wild"]["hdr"], "sdk");
        assert_eq!(g2["g_wild"]["code"], 200);
        assert_eq!(g2["g_wild"]["err"], "");

        // limit=1：只探第一个候选，其余旧条目原样保留（合并而非覆盖）
        let opts3 = ProbeOpts {
            limit: 1,
            concurrency: 1,
            all: false,
            timeout: Duration::from_secs(2),
        };
        let rep3 = probe_model(&snap, &pool, "gpt-5.4", &opts3, &out_dir).await;
        assert_eq!(rep3.probed, 1);
        assert_eq!(rep3.ok, 1);
        assert_eq!(mock_ok.seen.lock().unwrap().len(), 4);
        assert_eq!(mock_bad.seen.lock().unwrap().len(), 2);
        let doc3: Value =
            serde_json::from_str(&std::fs::read_to_string(&cap_path).unwrap()).unwrap();
        let g3 = doc3["groups"].as_object().unwrap();
        assert_eq!(g3.len(), 3);
        assert_eq!(g3["g_wild"]["ok"], true);
        assert_eq!(g3["g_bad"]["ok"], false);

        // all=false：清单命中 + 上一轮 ok 的 g_wild 复核，共 3 组
        let opts4 = ProbeOpts {
            limit: 0,
            concurrency: 1,
            all: false,
            timeout: Duration::from_secs(2),
        };
        let rep4 = probe_model(&snap, &pool, "gpt-5.4", &opts4, &out_dir).await;
        assert_eq!(rep4.probed, 3);
        assert_eq!(rep4.ok, 2);
        assert_eq!(mock_ok.seen.lock().unwrap().len(), 6);
        assert_eq!(mock_bad.seen.lock().unwrap().len(), 3);
        let doc4: Value =
            serde_json::from_str(&std::fs::read_to_string(&cap_path).unwrap()).unwrap();
        let g4 = doc4["groups"].as_object().unwrap();
        assert_eq!(g4.len(), 3);
        assert_eq!(g4["g_ok"]["ok"], true);
        assert_eq!(g4["g_wild"]["ok"], true);
        assert_eq!(g4["g_bad"]["ok"], false);
        assert!(!g4.contains_key("g_disabled"));
        assert!(!g4.contains_key("g_nokey"));

        mock_ok.handle.abort();
        mock_bad.handle.abort();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.543：目录伪装成 *.json 快照的过滤 ----------

    #[test]
    fn snapshot_helpers_ignore_directories_named_json() {
        let dir = probe_tmp("dirjson");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.json"), "{}").unwrap();
        std::fs::write(dir.join("c.json"), "{}").unwrap();
        std::fs::write(dir.join("b.JSON"), "{}").unwrap();
        std::fs::create_dir_all(dir.join("d.json")).unwrap();

        assert_eq!(count_snapshots(&dir), 2, "目录 d.json 不得计入快照数");

        let mk = model_key("gpt-5.4");
        assert!(!mk.is_empty());
        let fake = dir.join(format!("{mk}.json"));
        std::fs::create_dir_all(&fake).unwrap();
        assert!(
            needs_probe(&dir, "gpt-5.4", 3600),
            "同名目录不得被当成新鲜快照"
        );
        std::fs::remove_dir_all(&fake).unwrap();
        std::fs::write(&fake, "{}").unwrap();
        assert!(!needs_probe(&dir, "gpt-5.4", 3600), "真实文件仍按 mtime 判定新鲜");

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.564：快照读取容忍前导 UTF-8 BOM ----------

    #[test]
    fn v564_load_existing_strips_leading_utf8_bom() {
        let dir = probe_tmp("bom");
        std::fs::create_dir_all(&dir).unwrap();
        let bom_file = dir.join("bom.json");
        let body = r#"{"groups":{"g1":{"ok":true},"g2":{"ok":false,"code":401}}}"#;
        std::fs::write(&bom_file, format!("\u{feff}{body}")).unwrap();
        // 手算：剥前导 BOM 后 JSON 完整解析，groups 两项原样保留。
        let loaded = load_existing(&bom_file);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded["g1"], json!({"ok": true}));
        assert_eq!(loaded["g2"], json!({"ok": false, "code": 401}));
        // 无 BOM 的同内容快照结果逐项一致。
        let plain_file = dir.join("plain.json");
        std::fs::write(&plain_file, body).unwrap();
        assert_eq!(load_existing(&plain_file), loaded);
        // 仅 BOM / BOM 后非 JSON 仍按损坏处理为空表。
        let only_bom = dir.join("only_bom.json");
        std::fs::write(&only_bom, "\u{feff}").unwrap();
        assert!(load_existing(&only_bom).is_empty());
        let bad = dir.join("bad_bom.json");
        std::fs::write(&bad, "\u{feff}not-json").unwrap();
        assert!(load_existing(&bad).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.580：延迟展示舍入抽成纯函数 v580_secs_2dp ----------
    #[test]
    fn v580_secs_2dp_matches_inline_formula_and_guards_edges() {
        use super::v580_secs_2dp;
        // 常规有限非负延迟：与旧内联式 (lat * 100.0).round() / 100.0 逐位一致。
        for lat in [0.0_f64, 0.001, 0.004, 0.005, 0.123, 0.125, 0.129, 1.0, 2.5, 12.345, 99.999, 1234.5678] {
            let old = (lat * 100.0).round() / 100.0;
            assert_eq!(v580_secs_2dp(lat), old, "lat={lat}");
        }
        // 手算样例：0.001 → 0.0（0.1 舍到 0）；0.004 → 0.0；0.005 → 0.01（0.5 远离零舍入）；
        // 0.123 → 12.3.round()=12 → 0.12；0.125 → 12.5.round()=13 → 0.13；0.129 → 12.9.round()=13 → 0.13；
        // 12.345 → 1234.5.round()=1235 → 12.35；1234.5678 → 123456.78.round()=123457 → 1234.57。
        assert_eq!(v580_secs_2dp(0.0), 0.0);
        assert_eq!(v580_secs_2dp(0.001), 0.0);
        assert_eq!(v580_secs_2dp(0.004), 0.0);
        assert_eq!(v580_secs_2dp(0.005), 0.01);
        assert_eq!(v580_secs_2dp(0.123), 0.12);
        assert_eq!(v580_secs_2dp(0.125), 0.13);
        assert_eq!(v580_secs_2dp(0.129), 0.13);
        assert_eq!(v580_secs_2dp(1.0), 1.0);
        assert_eq!(v580_secs_2dp(12.345), 12.35);
        assert_eq!(v580_secs_2dp(1234.5678), 1234.57);
        // 负值 / 非有限：一律 0.0，不再把 NaN / Inf / null 写进快照。
        assert_eq!(v580_secs_2dp(-0.001), 0.0);
        assert_eq!(v580_secs_2dp(-12.345), 0.0);
        assert_eq!(v580_secs_2dp(f64::NAN), 0.0);
        assert_eq!(v580_secs_2dp(f64::INFINITY), 0.0);
        assert_eq!(v580_secs_2dp(f64::NEG_INFINITY), 0.0);
        // 极大有限值：lat * 100 溢出为 +Inf → 回落 0.0 且结果有限。
        assert_eq!(v580_secs_2dp(f64::MAX), 0.0);
        assert_eq!(v580_secs_2dp(1.0e307), 0.0);
        assert!(v580_secs_2dp(f64::MAX / 100.0).is_finite());
    }

    // ---------- v0.2.597：失败状态码是否换头重试抽成纯函数 v597_probe_status_retryable ----------
    #[test]
    fn v597_probe_status_retryable_matches_inline_and_guards_edges() {
        // 与旧内联 matches!(status, 403 | 429 | 500 | 502 | 503 | 0) 全量比对与逐项手算。
        for status in 0u16..=u16::MAX {
            let old = matches!(status, 403 | 429 | 500 | 502 | 503 | 0);
            assert_eq!(v597_probe_status_retryable(status), old, "status={status}");
        }
        // 值得换头重试：0（连接层失败无状态码）、403、429、500、502、503。
        assert!(v597_probe_status_retryable(0));
        assert!(v597_probe_status_retryable(403));
        assert!(v597_probe_status_retryable(429));
        assert!(v597_probe_status_retryable(500));
        assert!(v597_probe_status_retryable(502));
        assert!(v597_probe_status_retryable(503));
        // 其余状态码一次定性：不重试。
        assert!(!v597_probe_status_retryable(1));
        assert!(!v597_probe_status_retryable(200));
        assert!(!v597_probe_status_retryable(400));
        assert!(!v597_probe_status_retryable(401));
        assert!(!v597_probe_status_retryable(404));
        assert!(!v597_probe_status_retryable(499));
        assert!(!v597_probe_status_retryable(501));
        assert!(!v597_probe_status_retryable(504));
        assert!(!v597_probe_status_retryable(u16::MAX));
        // json! 侧验证同函数结果可序列化为预期布尔值。
        let v = json!({"retry": v597_probe_status_retryable(429)});
        assert_eq!(v["retry"].as_bool(), Some(true));
        let v2 = json!({"retry": v597_probe_status_retryable(200)});
        assert_eq!(v2["retry"].as_bool(), Some(false));
    }

    // ---------- v0.2.645：探测并发数下限钳位抽成纯函数 v645_probe_concurrency_floor ----------
    #[test]
    fn v645_probe_concurrency_floor_matches_inline_and_edges() {
        use super::v645_probe_concurrency_floor;
        // 手算：0 → 1；1 → 1；2 → 2；24（默认）→ 24；usize::MAX 原样不溢出。
        assert_eq!(v645_probe_concurrency_floor(0), 1);
        assert_eq!(v645_probe_concurrency_floor(1), 1);
        assert_eq!(v645_probe_concurrency_floor(2), 2);
        assert_eq!(v645_probe_concurrency_floor(24), 24);
        assert_eq!(usize::MAX, 18_446_744_073_709_551_615);
        assert_eq!(v645_probe_concurrency_floor(usize::MAX), usize::MAX);
        assert_eq!(v645_probe_concurrency_floor(usize::MAX - 1), usize::MAX - 1);
        // 与旧内联 `concurrency.max(1)` 逐值一致，并统计 0 被抬到 1 的仅 1 组。
        let vals = [
            0usize,
            1,
            2,
            3,
            24,
            1000,
            usize::MAX / 2,
            usize::MAX - 1,
            usize::MAX,
        ];
        let mut cases = 0usize;
        let mut raised = 0usize;
        for c in vals {
            let old = c.max(1);
            assert_eq!(v645_probe_concurrency_floor(c), old, "c={c}");
            if old != c {
                raised += 1;
            }
            cases += 1;
        }
        assert_eq!(cases, 9);
        assert_eq!(raised, 1);
        // 低段循环对照：0..=32 中仅 0 被改写，结果合计 = 1 + (1..=32 之和 528) = 529。
        let mut sum = 0usize;
        for c in 0usize..=32 {
            let old = c.max(1);
            assert_eq!(v645_probe_concurrency_floor(c), old, "c={c}");
            sum += v645_probe_concurrency_floor(c);
        }
        assert_eq!(sum, 529);
    }
}
