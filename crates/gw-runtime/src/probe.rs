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
                if !matches!(status, 403 | 429 | 500 | 502 | 503 | 0) {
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
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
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
    let conc = opts.concurrency.max(1);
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
                    "lat": (lat * 100.0).round() / 100.0,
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
}
