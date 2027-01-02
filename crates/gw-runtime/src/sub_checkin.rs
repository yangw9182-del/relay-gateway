//! 订阅反代池原生自动签到与活动领取引擎（WorkBuddy 签到+成长中心三活动、Trae 签到、Qoder Campaigns 全活动、CodeArts Ops、Doubao）。
//!
//! 设计原则：
//! - 严格按需无状态：不驻留后台线程与内存缓存，仅在手动触发或随机错峰调度到达窗口时调用一次。
//! - 防风控合规：
//!   1. WorkBuddy (CN / Intl)：带版本 UA (`WorkBuddy/5.8.4`) + 账号级稳定 `X-Machine-ID`/`X-Session-ID`，严禁带 `X-Refresh-Token`；
//!   2. Trae (CN / SOLO)：持久化同账号设备指纹 (`x-device-id`/`x-market-user-id`/`vscode-sessionid`)，先 `status` 预检再 `claim`；
//!   3. Qoder：严格使用最小鉴权四件套请求头（不带 `Cosy-Machine*` 指纹头族），多活动间随机 0.9–1.8s 抖动，遇 `BLOCKED` 立即停手不重撞。

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::extra_providers::{
    codearts_parse_creds, decode_jwt_claims, doubao_crop_text, doubao_redact_sensitive,
    doubao_run_checkin, sign_codearts_request, CODEARTS_OPS_CLAIM_PATH, CODEARTS_OPS_CONFIRM_PATH,
    CODEARTS_OPS_DELIVERY_PATH, CODEARTS_SNAP_HOST,
};
use crate::subscriptions::SubAccount;
use crate::trae_auth::{random_hex, DeviceCredential};

const WB_BASE_CN: &str = "https://www.codebuddy.cn";
const WB_BASE_INTL: &str = "https://www.workbuddy.ai";
const WB_DESKTOP_UA: &str = "WorkBuddy/5.8.4";
const WB_LOTTERY_MAX_DRAWS: usize = 20;

const TRAE_STATUS_URL: &str = "https://api.trae.cn/trae/api/v2/ug/checkin_credits/status";
const TRAE_CLAIM_URL: &str = "https://api.trae.cn/trae/api/v2/ug/checkin_credits/claim";

const QODER_OPEN_API_BASE: &str = "https://openapi.qoder.com.cn";

/// 签到/活动接口响应体的读取上限。
///
/// 这几个站（WorkBuddy / Qoder / CodeArts）都是**第三方**，响应体大小不可控：
/// `reqwest::Response::text()` / `json()` 不设上限，遇到异常回包（错误页、
/// 被劫持的 HTML、或干脆无限流）会把进程撑爆。签到类响应正常只有几 KB，
/// 1 MiB 已经宽裕到不可能误伤。
const MAX_CHECKIN_BODY: usize = 1024 * 1024;

/// 限长读取签到接口正文（超限截断），失败时返回空串以保持调用方原有降级语义。
async fn read_checkin_text(resp: reqwest::Response) -> String {
    let raw = crate::upstream::read_limited(resp, MAX_CHECKIN_BODY).await;
    String::from_utf8_lossy(&raw).into_owned()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CheckinActivitiesConfig {
    pub wb_travel: bool,
    pub wb_lottery: bool,
    pub wb_tasks: bool,
    pub include_activities: bool,
}

impl Default for CheckinActivitiesConfig {
    fn default() -> Self {
        Self {
            wb_travel: true,
            wb_lottery: true,
            wb_tasks: true,
            include_activities: true,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ActivityItemResult {
    pub kind: String,
    pub status: String, // "success" | "already" | "skip" | "fail"
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reward: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AccountCheckinResult {
    pub provider: String,
    pub account_id: String,
    pub account: String,
    pub status: String, // "success" | "already" | "skip" | "fail"
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reward: Option<f64>,
    #[serde(default)]
    pub activities: Vec<ActivityItemResult>,
    pub risk_control: bool,
    #[serde(skip_serializing)]
    pub needs_refresh: bool,
}

fn dig<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    if let Some(obj) = v.as_object() {
        for &k in keys {
            if let Some(val) = obj.get(k) {
                return Some(val);
            }
        }
        if let Some(data) = obj.get("data") {
            return dig(data, keys);
        }
    }
    None
}

fn val_str(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").trim().to_string()
}

fn val_num(v: Option<&Value>) -> Option<f64> {
    let v = v?;
    match v {
        Value::Bool(_) => None,
        Value::Number(n) => n.as_f64().filter(|f| f.is_finite()),
        // v0.2.522：字符串数字可能是 `inf`/`NaN`/溢出大数，非有限值一律视为缺失，
        // 避免奖励/余额/额度被污染成非有限并在 JSON 中变成 null。
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|f| f.is_finite()),
        _ => None,
    }
}

/// v0.2.523：有限浮点累加（奖励/额度合计）。单项已在 `val_num` 过滤为非有限，
/// 但多个极大的有限值（如 1e308 + 1e308）相加仍可能溢出成 +Inf，进而在 JSON 里变 null。
/// 溢出时忽略本次加数（与 `parse_reward` 忽略非有限项同口径），已有合计保持有限。
fn finite_acc(acc: f64, add: f64) -> f64 {
    if !acc.is_finite() {
        return if add.is_finite() { add } else { 0.0 };
    }
    let r = acc + add;
    if r.is_finite() {
        r
    } else {
        acc
    }
}

fn val_truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => {
            let l = s.trim().to_ascii_lowercase();
            matches!(l.as_str(), "1" | "true" | "yes" | "ok")
        }
        _ => false,
    }
}

fn deep_find<'a>(v: &'a Value, keys: &[&str], depth: usize) -> Option<&'a Value> {
    if depth > 6 {
        return None;
    }
    match v {
        Value::Object(map) => {
            for &k in keys {
                if let Some(val) = map.get(k) {
                    return Some(val);
                }
            }
            map.values().find_map(|child| deep_find(child, keys, depth + 1))
        }
        Value::Array(arr) => arr.iter().find_map(|child| deep_find(child, keys, depth + 1)),
        _ => None,
    }
}

fn sha256_hex_16(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    digest[..16].iter().map(|b| format!("{b:02x}")).collect()
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

/// v0.2.585：礼貌抖动延迟（毫秒）——旧内联式 `min_ms + (entropy % span_ms.max(1))`。
///
/// 常规有限输入与原式逐位一致；`span_ms == 0` 时取 1 防除零（余数恒 0）；
/// 加法改饱和加，`min_ms` 接近 `u64::MAX` 时不再溢出 panic。
fn v585_jitter_delay(min_ms: u64, span_ms: u64, entropy: u64) -> u64 {
    let span = span_ms.max(1);
    min_ms.saturating_add(entropy % span)
}

async fn polite_jitter_ms(min_ms: u64, span_ms: u64) {
    let entropy = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(17);
    // v0.2.585：走纯函数 v585_jitter_delay（span 0 守卫 + 饱和加）。
    let delay = v585_jitter_delay(min_ms, span_ms, entropy);
    tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
}

// ════════════════════════════════════════════════════════════════════════════
// ① WorkBuddy (CN & Intl)：每日签到 + 成长中心（巡游 Travel / 盲盒 Lottery / 任务 Tasks）
// ════════════════════════════════════════════════════════════════════════════

pub fn wb_billing_headers(acct: &SubAccount) -> Vec<(&'static str, String)> {
    let mut h = vec![
        ("authorization", format!("Bearer {}", acct.access_token)),
        ("user-agent", WB_DESKTOP_UA.to_string()),
        ("content-type", "application/json".to_string()),
    ];
    let uid = acct.user_id.as_deref().unwrap_or("").trim();
    if uid.is_empty() {
        h.push(("x-no-user-id", "1".to_string()));
    } else {
        h.push(("x-user-id", uid.to_string()));
        h.push(("x-machine-id", sha256_hex_16(&format!("wb-fingerprint:machine:{uid}"))));
        h.push(("x-session-id", sha256_hex_16(&format!("wb-fingerprint:session:{uid}"))));
    }
    if let Some(dom) = acct.domain.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        h.push(("x-domain", dom.to_string()));
    }
    h
}

async fn wb_http_json(
    client: &Client,
    method: &str,
    url: &str,
    headers: &[(&'static str, String)],
    body: Option<&Value>,
) -> (u16, Option<Value>, String) {
    let mut req = if method == "GET" {
        client.get(url)
    } else {
        client.post(url)
    };
    for (k, v) in headers {
        req = req.header(*k, v);
    }
    if let Some(b) = body {
        req = req.json(b);
    } else if method != "GET" {
        req = req.body("{}");
    }
    match req.send().await {
        Ok(resp) => {
            let st = resp.status().as_u16();
            let raw = read_checkin_text(resp).await;
            let parsed = serde_json::from_str::<Value>(&raw).ok();
            (st, parsed, raw)
        }
        Err(e) => (0, None, e.to_string()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WbTravelState {
    Idle,
    InTransit,
    Arrived,
}

pub fn classify_wb_travel(b: &Value) -> WbTravelState {
    if val_truthy(deep_find(b, &["arrived", "is_arrived", "has_arrived"], 0)) {
        return WbTravelState::Arrived;
    }
    let has_record = deep_find(b, &["record_id", "recordId"], 0).is_some_and(|v| !v.is_null());
    let has_dest = deep_find(b, &["destination"], 0).is_some_and(|v| !v.is_null());
    let travel_status = deep_find(b, &["trip_status", "travel_status"], 0)
        .map(|v| val_str(Some(v)).to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let status_low = travel_status
        .clone()
        .or_else(|| {
            deep_find(b, &["status"], 0)
                .map(|v| val_str(Some(v)).to_ascii_lowercase())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_default();
    let idle_override = travel_status
        .as_deref()
        .is_some_and(|s| matches!(s, "idle" | "none" | "finished" | "completed" | "ended"));
    let traveling = !idle_override
        && (has_record
            || has_dest
            || matches!(status_low.as_str(), "traveling" | "in_transit" | "running" | "ongoing"));
    if traveling {
        WbTravelState::InTransit
    } else {
        WbTravelState::Idle
    }
}

async fn wb_growth_travel(
    client: &Client,
    base: &str,
    headers: &[(&'static str, String)],
) -> ActivityItemResult {
    let g = format!("{base}/v2/activity/growth/buddy/travel");
    let (st, body, raw) = wb_http_json(client, "GET", &format!("{g}/status"), headers, None).await;
    if st == 401 {
        return ActivityItemResult {
            kind: "travel".into(),
            status: "fail".into(),
            message: "登录态失效 (401)".into(),
            reward: None,
        };
    }
    let Some(b) = body.filter(|v| v.is_object() && (200..300).contains(&st)) else {
        return ActivityItemResult {
            kind: "travel".into(),
            status: "fail".into(),
            message: format!("travel/status HTTP {st}: {}", truncate_str(&raw, 80)),
            reward: None,
        };
    };

    let record_id = deep_find(&b, &["record_id", "recordId"], 0)
        .filter(|v| !v.is_null())
        .cloned();
    let mut claim_reward = None;
    let mut claim_msg = String::new();

    match classify_wb_travel(&b) {
        WbTravelState::InTransit => {
            let dest = val_str(deep_find(&b, &["destination", "name", "target"], 0));
            return ActivityItemResult {
                kind: "travel".into(),
                status: "skip".into(),
                message: if dest.is_empty() {
                    "旅行在途".into()
                } else {
                    format!("旅行在途（{dest}）")
                },
                reward: None,
            };
        }
        WbTravelState::Idle => {}
        WbTravelState::Arrived => {
            let claim_body = match &record_id {
                Some(r) => json!({ "record_id": r }),
                None => json!({}),
            };
            let (st1, b1, _r1) =
                wb_http_json(client, "POST", &format!("{g}/claim"), headers, Some(&claim_body)).await;
            if (200..=201).contains(&st1) {
                claim_reward = b1.as_ref().and_then(|v| {
                    val_num(dig(
                        v,
                        &["reward", "credits", "credit", "points", "amount", "energy"],
                    ))
                });
                claim_msg = match claim_reward {
                    Some(rw) => format!("领奖+{rw}"),
                    None => "已领奖".into(),
                };
            } else {
                claim_msg = format!("claim HTTP {st1}");
            }
        }
    }

    // 出发（先读 config 取默认目的地，不阻塞 depart）
    let (_, cfg_b, _) = wb_http_json(client, "GET", &format!("{g}/config"), headers, None).await;
    let dest = cfg_b
        .as_ref()
        .and_then(|v| dig(v, &["destination", "destinations", "name", "target"]).cloned())
        .map(|v| match v {
            Value::Array(a) => a.into_iter().next().unwrap_or(Value::Null),
            other => other,
        });
    let depart_body = match &dest {
        Some(d) if !d.is_null() => json!({ "destination": d }),
        _ => json!({}),
    };
    let (st3, _, _) =
        wb_http_json(client, "POST", &format!("{g}/depart"), headers, Some(&depart_body)).await;
    let ok = (200..=201).contains(&st3);
    let dest_s = dest.as_ref().map(|d| val_str(Some(d))).unwrap_or_default();
    let msg = match (claim_msg.is_empty(), ok) {
        (true, true) => {
            if dest_s.is_empty() {
                "已出发".into()
            } else {
                format!("已出发（{dest_s}）")
            }
        }
        (true, false) => format!("出发失败 (HTTP {st3})"),
        (false, true) => {
            if dest_s.is_empty() {
                format!("{claim_msg}，已再次出发")
            } else {
                format!("{claim_msg}，已出发（{dest_s}）")
            }
        }
        (false, false) => format!("{claim_msg}；出发失败 (HTTP {st3})"),
    };
    ActivityItemResult {
        kind: "travel".into(),
        status: if ok || claim_reward.is_some() {
            "success".into()
        } else {
            "fail".into()
        },
        message: msg,
        reward: claim_reward,
    }
}

async fn wb_growth_lottery(
    client: &Client,
    base: &str,
    headers: &[(&'static str, String)],
) -> ActivityItemResult {
    let g = format!("{base}/v2/activity/growth/lottery");
    let (st, body, raw) = wb_http_json(client, "GET", &format!("{g}/chances"), headers, None).await;
    let Some(b) = body.filter(|v| v.is_object() && (200..300).contains(&st)) else {
        return ActivityItemResult {
            kind: "lottery".into(),
            status: "fail".into(),
            message: format!("lottery/chances HTTP {st}: {}", truncate_str(&raw, 80)),
            reward: None,
        };
    };
    let balance = dig(&b, &["balance", "chances", "count", "remain"]).and_then(|v| match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f.round() as i64)),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    });
    let Some(mut rem) = balance.filter(|&n| n > 0) else {
        return ActivityItemResult {
            kind: "lottery".into(),
            status: "skip".into(),
            message: "无可用盲盒抽奖次数".into(),
            reward: None,
        };
    };
    let mut draws = 0usize;
    let mut total_reward = 0.0;
    let mut has_num_reward = false;
    while rem > 0 && draws < WB_LOTTERY_MAX_DRAWS {
        if draws > 0 {
            polite_jitter_ms(220, 200).await;
        }
        let (st_d, b_d, _) = wb_http_json(client, "POST", &format!("{g}/draw"), headers, None).await;
        if !(200..=201).contains(&st_d) {
            break;
        }
        draws += 1;
        if let Some(rw) = b_d
            .as_ref()
            .and_then(|v| val_num(dig(v, &["reward", "credits", "points", "amount"])))
        {
            total_reward = finite_acc(total_reward, rw);
            has_num_reward = true;
        }
        rem -= 1;
    }
    if draws == 0 {
        return ActivityItemResult {
            kind: "lottery".into(),
            status: "fail".into(),
            message: "lottery/draw 调用失败".into(),
            reward: None,
        };
    }
    ActivityItemResult {
        kind: "lottery".into(),
        status: "success".into(),
        message: if has_num_reward {
            format!("抽取 {draws} 次（共获 +{total_reward}）")
        } else {
            format!("抽取 {draws} 次")
        },
        reward: has_num_reward.then_some(total_reward),
    }
}

async fn wb_growth_tasks(
    client: &Client,
    base: &str,
    headers: &[(&'static str, String)],
) -> ActivityItemResult {
    let g = format!("{base}/v2/activity/growth/tasks");
    let (st, body, raw) = wb_http_json(client, "GET", &g, headers, None).await;
    let Some(b) = body.filter(|v| v.is_object() && (200..300).contains(&st)) else {
        return ActivityItemResult {
            kind: "tasks".into(),
            status: "fail".into(),
            message: format!("tasks HTTP {st}: {}", truncate_str(&raw, 80)),
            reward: None,
        };
    };
    let tasks = dig(&b, &["tasks", "list", "records", "items", "task_list", "taskList"])
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut claimed = 0usize;
    let mut skipped = 0usize;
    for t in tasks {
        let Some(obj) = t.as_object() else {
            continue;
        };
        if !val_truthy(obj.get("has_reward").or_else(|| obj.get("hasReward"))) {
            continue;
        }
        let accept_status = obj
            .get("accept_status")
            .filter(|v| !v.is_null())
            .or_else(|| obj.get("acceptStatus"))
            .or_else(|| obj.get("status"))
            .map(|v| match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .unwrap_or_default();
        if matches!(
            accept_status.trim(),
            "1" | "2" | "claimed" | "accepted" | "已领取" | "true" | "True"
        ) {
            skipped += 1;
            continue;
        }
        let code = obj
            .get("task_code")
            .or_else(|| obj.get("taskCode"))
            .or_else(|| obj.get("code"))
            .filter(|v| !v.is_null())
            .cloned();
        let req_body = match code {
            Some(c) => json!({ "task_code": c }),
            None => json!({}),
        };
        let (st_a, _, _) =
            wb_http_json(client, "POST", &format!("{g}/accept"), headers, Some(&req_body)).await;
        if (200..=201).contains(&st_a) {
            claimed += 1;
        }
    }
    if claimed == 0 {
        return ActivityItemResult {
            kind: "tasks".into(),
            status: "skip".into(),
            message: format!("无待领任务奖励（已领 {skipped} 项）"),
            reward: None,
        };
    }
    ActivityItemResult {
        kind: "tasks".into(),
        status: "success".into(),
        message: format!("领取 {claimed} 项成长任务奖励"),
        reward: None,
    }
}

async fn run_workbuddy(
    client: &Client,
    provider: &str,
    acct: &SubAccount,
    cfg: &CheckinActivitiesConfig,
) -> AccountCheckinResult {
    let is_intl = provider == "workbuddy_intl";
    let (primary_base, alt_base) = if is_intl {
        (WB_BASE_INTL, WB_BASE_CN)
    } else {
        (WB_BASE_CN, WB_BASE_INTL)
    };
    let headers = wb_billing_headers(acct);

    // ① 预检是否已签到
    let mut active_base = primary_base;
    let (st_pre, b_pre, _) = wb_http_json(
        client,
        "GET",
        &format!("{primary_base}/v2/billing/meter/checkin-activity-status"),
        &headers,
        None,
    )
    .await;
    let (st_pre, b_pre) = if st_pre == 404 {
        wb_http_json(
            client,
            "GET",
            &format!("{primary_base}/v2/billing/meter/checkin-status"),
            &headers,
            None,
        )
        .await
        .into_01()
    } else {
        (st_pre, b_pre)
    };
    if st_pre == 401 {
        return AccountCheckinResult {
            provider: provider.to_string(),
            account_id: acct.id.clone(),
            account: acct.label.clone(),
            status: "fail".into(),
            message: "登录态失效 (401)".into(),
            reward: None,
            activities: Vec::new(),
            risk_control: false,
            needs_refresh: true,
        };
    }
    let already_pre = b_pre.as_ref().is_some_and(|b| {
        val_truthy(dig(
            b,
            &["checked_in", "checkedIn", "today_checked_in", "todayCheckedIn", "signed"],
        )) || val_str(dig(b, &["status"])).eq_ignore_ascii_case("already")
    });

    let (mut status, mut message, mut reward, needs_refresh) = if already_pre {
        ("already".to_string(), "今日已签到".to_string(), None, false)
    } else {
        let (mut st_do, mut b_do, mut raw_do) = wb_http_json(
            client,
            "POST",
            &format!("{primary_base}/v2/billing/meter/daily-checkin"),
            &headers,
            None,
        )
        .await;
        if st_do == 0 {
            let r = wb_http_json(
                client,
                "POST",
                &format!("{alt_base}/v2/billing/meter/daily-checkin"),
                &headers,
                None,
            )
            .await;
            if r.0 != 0 {
                active_base = alt_base;
            }
            st_do = r.0;
            b_do = r.1;
            raw_do = r.2;
        }
        if st_do == 401 {
            ("fail".into(), "登录态失效 (401)".into(), None, true)
        } else if st_do == 0 {
            (
                "fail".into(),
                format!("网络不可达: {}", truncate_str(&raw_do, 100)),
                None,
                false,
            )
        } else {
            let code = b_do.as_ref().and_then(|b| dig(b, &["code"])).and_then(Value::as_i64);
            let msg = b_do.as_ref().map(|b| val_str(dig(b, &["message", "msg"]))).unwrap_or_default();
            let msg_low = msg.to_ascii_lowercase();
            if code == Some(10001)
                || msg.contains("已签到")
                || msg_low.contains("repeat")
                || msg_low.contains("already")
            {
                ("already".into(), "今日已签到".into(), None, false)
            } else if (200..=201).contains(&st_do) || matches!(code, Some(0) | Some(200)) {
                let rw = b_do.as_ref().and_then(|b| {
                    val_num(dig(
                        b,
                        &[
                            "reward",
                            "credits",
                            "credit",
                            "points",
                            "amount",
                            "integral",
                            "score",
                            "bonus",
                            "reward_amount",
                            "addCredits",
                            "earned",
                        ],
                    ))
                });
                (
                    "success".into(),
                    if let Some(r) = rw {
                        format!("签到成功（+{r}）")
                    } else {
                        "签到成功".into()
                    },
                    rw,
                    false,
                )
            } else {
                let err_txt = if msg.is_empty() {
                    format!("HTTP {st_do}: {}", truncate_str(&raw_do, 100))
                } else {
                    msg
                };
                ("fail".into(), err_txt, None, false)
            }
        }
    };

    let mut activities = Vec::new();
    if cfg.include_activities && !needs_refresh && status != "fail" {
        if cfg.wb_travel {
            activities.push(wb_growth_travel(client, active_base, &headers).await);
        }
        if cfg.wb_lottery {
            activities.push(wb_growth_lottery(client, active_base, &headers).await);
        }
        if cfg.wb_tasks {
            activities.push(wb_growth_tasks(client, active_base, &headers).await);
        }
        let extra_rw: f64 = activities.iter().filter_map(|a| a.reward).sum();
        if extra_rw > 0.0 {
            reward = Some(reward.unwrap_or(0.0) + extra_rw);
        }
        if status == "already" && activities.iter().any(|a| a.status == "success") {
            status = "success".into();
            let summary: Vec<String> = activities
                .iter()
                .filter(|a| a.status == "success")
                .map(|a| format!("{}:{}", a.kind, a.message))
                .collect();
            message = format!("今日已签到 + 成长活动: {}", summary.join(" | "));
        }
    }

    AccountCheckinResult {
        provider: provider.to_string(),
        account_id: acct.id.clone(),
        account: acct.label.clone(),
        risk_control: crate::random_checkin::looks_like_risk_control(&message),
        status,
        message,
        reward,
        activities,
        needs_refresh,
    }
}

trait IntoStatusBody {
    fn into_01(self) -> (u16, Option<Value>);
}
impl IntoStatusBody for (u16, Option<Value>, String) {
    fn into_01(self) -> (u16, Option<Value>) {
        (self.0, self.1)
    }
}

// ════════════════════════════════════════════════════════════════════════════
// ② Trae (CN / SOLO)：status 预检 + claim + 同账号持久化设备指纹
// ════════════════════════════════════════════════════════════════════════════

pub fn trae_checkin_headers(
    jwt: &str,
    uid: &str,
    dev: &DeviceCredential,
) -> Vec<(&'static str, String)> {
    let auth = if jwt.trim().starts_with("Cloud-IDE-JWT ") {
        jwt.trim().to_string()
    } else {
        format!("Cloud-IDE-JWT {}", jwt.trim())
    };
    let market_uid = sha256_hex_16(&format!("trae-market:{uid}"));
    let sess_id = if dev.machine_id.is_empty() {
        sha256_hex_16(&format!("trae-sess:{uid}"))
    } else {
        dev.machine_id.clone()
    };
    vec![
        ("accept", "*/*".to_string()),
        ("accept-language", "zh-CN".to_string()),
        ("authorization", auth),
        ("content-type", "application/json".to_string()),
        ("user-agent", "VSCode 1.107.1 (TRAE SOLO CN)".to_string()),
        ("x-market-client-id", "VSCode 1.107.1".to_string()),
        ("x-market-user-id", market_uid),
        ("x-user-region", "CN".to_string()),
        ("x-device-id", dev.device_id.clone()),
        ("x-lgw-req-sdk-type", "3".to_string()),
        ("package-type", "stable_cn".to_string()),
        ("x-request-id", random_hex(32)),
        ("x-lscbd-aid", "787976".to_string()),
        ("x-lscbd-platform", "windows".to_string()),
        ("app-version", "0.1.45".to_string()),
        ("x-tt-trace-id", format!("00-{}-01", random_hex(16))),
        ("vscode-sessionid", sess_id),
    ]
}

async fn run_trae(client: &Client, acct: &SubAccount, dev: &DeviceCredential) -> AccountCheckinResult {
    let uid = acct
        .user_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            decode_jwt_claims(&acct.access_token)
                .ok()
                .and_then(|c| c.subject)
        })
        .unwrap_or_else(|| acct.id.clone());
    let headers = trae_checkin_headers(&acct.access_token, &uid, dev);

    // 1. Precheck status
    let (st_pre, b_pre, _) = wb_http_json(client, "POST", TRAE_STATUS_URL, &headers, None).await;
    if st_pre == 401 {
        return AccountCheckinResult {
            provider: "trae".into(),
            account_id: acct.id.clone(),
            account: acct.label.clone(),
            status: "fail".into(),
            message: "Trae 会话已过期 (401)".into(),
            reward: None,
            activities: Vec::new(),
            risk_control: false,
            needs_refresh: true,
        };
    }
    if let Some(ref b) = b_pre {
        if val_truthy(dig(b, &["checked_in", "checkedIn"])) {
            let cur_credits = val_num(dig(b, &["credits"]));
            return AccountCheckinResult {
                provider: "trae".into(),
                account_id: acct.id.clone(),
                account: acct.label.clone(),
                status: "already".into(),
                message: match cur_credits {
                    Some(c) => format!("今日已签到（当前余额 {c}）"),
                    None => "今日已签到".into(),
                },
                reward: None,
                activities: Vec::new(),
                risk_control: false,
                needs_refresh: false,
            };
        }
    }

    // 2. Claim
    let (st_do, b_do, raw_do) = wb_http_json(client, "POST", TRAE_CLAIM_URL, &headers, None).await;
    if st_do == 401 {
        return AccountCheckinResult {
            provider: "trae".into(),
            account_id: acct.id.clone(),
            account: acct.label.clone(),
            status: "fail".into(),
            message: "Trae 会话已过期 (401)".into(),
            reward: None,
            activities: Vec::new(),
            risk_control: false,
            needs_refresh: true,
        };
    }
    let Some(b) = b_do else {
        return AccountCheckinResult {
            provider: "trae".into(),
            account_id: acct.id.clone(),
            account: acct.label.clone(),
            status: "fail".into(),
            message: format!("Trae 签到请求失败 (HTTP {st_do}): {}", truncate_str(&raw_do, 100)),
            reward: None,
            activities: Vec::new(),
            risk_control: false,
            needs_refresh: false,
        };
    };
    let code = b.get("code").and_then(Value::as_i64);
    let msg = b.get("message").and_then(Value::as_str).unwrap_or("").to_string();
    if code == Some(0) {
        let rw = val_num(dig(
            &b,
            &[
                "reward",
                "reward_credits",
                "claim_credits",
                "checkin_credits",
                "delta",
                "increase",
                "obtain",
                "gained",
                "credits",
                "amount",
            ],
        ));
        return AccountCheckinResult {
            provider: "trae".into(),
            account_id: acct.id.clone(),
            account: acct.label.clone(),
            status: "success".into(),
            message: match rw {
                Some(r) => format!("Trae 签到成功（+{r}）"),
                None => "Trae 签到成功".into(),
            },
            reward: rw,
            activities: Vec::new(),
            risk_control: false,
            needs_refresh: false,
        };
    }
    let low = msg.to_ascii_lowercase();
    if msg.contains("今日已经签到") || msg.contains("设备已签到") || low.contains("already checked in") {
        return AccountCheckinResult {
            provider: "trae".into(),
            account_id: acct.id.clone(),
            account: acct.label.clone(),
            status: "already".into(),
            message: "设备今日已签到（已按防风控规则跳过，不再重撞）".into(),
            reward: None,
            activities: Vec::new(),
            risk_control: false,
            needs_refresh: false,
        };
    }
    let risk = low.contains("not able to authenticate you")
        || msg.contains("绑定的账户数量已达上限")
        || low.contains("device limit")
        || crate::random_checkin::looks_like_risk_control(&msg);
    AccountCheckinResult {
        provider: "trae".into(),
        account_id: acct.id.clone(),
        account: acct.label.clone(),
        status: "fail".into(),
        message: if msg.is_empty() {
            format!("Trae 签到失败 (HTTP {st_do}, code={code:?})")
        } else {
            msg
        },
        reward: None,
        activities: Vec::new(),
        risk_control: risk,
        needs_refresh: false,
    }
}

// ════════════════════════════════════════════════════════════════════════════
// ③ Qoder：最小鉴权四件套 + Campaigns 全部活动（0 点签到 + 10 点登录奖励等）
// ════════════════════════════════════════════════════════════════════════════

pub fn qoder_minimal_headers(access_token: &str) -> Vec<(&'static str, String)> {
    vec![
        ("authorization", format!("Bearer {}", access_token.trim())),
        ("cosy-clienttype", "10".to_string()),
        ("user-agent", "Qoder".to_string()),
        ("content-type", "application/json".to_string()),
    ]
}


/// v0.2.655：CodeArts campaign 过滤判定（纯函数，无副作用、无全局状态）。
/// 旧内联跳过条件 `cstat.is_empty() || !(is_daily || (cfg.include_activities && claimable && cstat == "ELIGIBLE"))`
/// 的取反即本函数：`cstat` 非空，且「日常任务 `is_daily` 为真，或（开启活动 `include_activities`、可领取
/// `claimable` 且状态精确为 `"ELIGIBLE"` 大写）」时返回 `true`（纳入处理），其余返回 `false`（跳过）。
/// 状态比较区分大小写、不 trim；纯字符串判空/相等 + 布尔组合，不参与算术、无溢出、无非有限值路径。
pub fn v655_codearts_campaign_considered(
    cstat: &str,
    is_daily: bool,
    include_activities: bool,
    claimable: bool,
) -> bool {
    // v0.2.655：状态为空一律跳过；日常任务直接纳入，其余活动需开启且可领取且 ELIGIBLE。
    !cstat.is_empty()
        && (is_daily || (include_activities && claimable && cstat == "ELIGIBLE"))
}

pub fn is_safe_campaign_id(id: &str) -> bool {
    // v0.2.564：先去掉首尾空白再判字符集（调用方虽已 val_str trim，这里独立防误判）；
    // 纯空白按空串拒绝，常规无空白 id 逐字节不变。
    let id = id.trim();
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

async fn run_qoder(
    client: &Client,
    acct: &SubAccount,
    cfg: &CheckinActivitiesConfig,
) -> AccountCheckinResult {
    let hdrs = qoder_minimal_headers(&acct.access_token);
    let list_url = format!("{QODER_OPEN_API_BASE}/sash/api/v1/me/campaigns");
    let mut req = client.get(&list_url);
    for (k, v) in &hdrs {
        req = req.header(*k, v);
    }
    let (st_list, b_list, raw_list) = match req.send().await {
        Ok(resp) => {
            let st = resp.status().as_u16();
            let raw = read_checkin_text(resp).await;
            let parsed = serde_json::from_str::<Value>(&raw).ok();
            (st, parsed, raw)
        }
        Err(e) => (0, None, e.to_string()),
    };
    if st_list == 401 {
        return AccountCheckinResult {
            provider: "qoder".into(),
            account_id: acct.id.clone(),
            account: acct.label.clone(),
            status: "fail".into(),
            message: "Qoder 登录态失效 (401)".into(),
            reward: None,
            activities: Vec::new(),
            risk_control: false,
            needs_refresh: true,
        };
    }
    let Some(b) = b_list.filter(|v| v.is_object() && (200..=201).contains(&st_list)) else {
        return AccountCheckinResult {
            provider: "qoder".into(),
            account_id: acct.id.clone(),
            account: acct.label.clone(),
            status: "fail".into(),
            message: format!("Qoder campaigns 不可用 (HTTP {st_list}): {}", truncate_str(&raw_list, 100)),
            reward: None,
            activities: Vec::new(),
            risk_control: false,
            needs_refresh: false,
        };
    };

    let campaigns = dig(&b, &["campaigns", "list", "items"])
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if campaigns.is_empty() {
        return AccountCheckinResult {
            provider: "qoder".into(),
            account_id: acct.id.clone(),
            account: acct.label.clone(),
            status: "skip".into(),
            message: "当前无可用活动（empty_campaigns，未满足投放或活动未开启）".into(),
            reward: None,
            activities: Vec::new(),
            risk_control: false,
            needs_refresh: false,
        };
    }

    let mut activities = Vec::new();
    let mut total_reward = 0.0;
    let mut has_reward = false;
    let mut any_success = false;
    let mut any_already = false;
    let mut any_fail = false;
    let mut risk_hit = false;

    for (idx, c) in campaigns.iter().enumerate() {
        let cid = val_str(dig(c, &["campaignId", "campaign_id", "id"]));
        if !is_safe_campaign_id(&cid) {
            continue;
        }
        let cname = {
            let n = val_str(dig(c, &["name", "title", "campaignKey", "campaign_key"]));
            if n.is_empty() { cid.clone() } else { n }
        };
        let cstat = val_str(dig(c, &["claimStatus", "claim_status"])).to_ascii_uppercase();
        if cstat == "CLAIMED" {
            any_already = true;
            activities.push(ActivityItemResult {
                kind: cname,
                status: "already".into(),
                message: "已领取".into(),
                reward: None,
            });
            continue;
        }
        if !cfg.include_activities && idx > 0 {
            continue;
        }
        if cstat != "CLAIMABLE" && !cstat.is_empty() {
            continue;
        }

        polite_jitter_ms(950, 900).await;
        let claim_url = format!("{QODER_OPEN_API_BASE}/sash/api/v1/me/campaigns/{cid}/claim");
        let mut creq = client.post(&claim_url).header("content-length", "0");
        for (k, v) in &hdrs {
            creq = creq.header(*k, v);
        }
        let (cst, cb, craw) = match creq.send().await {
            Ok(resp) => {
                let st = resp.status().as_u16();
                let raw = read_checkin_text(resp).await;
                let parsed = serde_json::from_str::<Value>(&raw).ok();
                (st, parsed, raw)
            }
            Err(e) => (0, None, e.to_string()),
        };
        let resp_status = cb
            .as_ref()
            .and_then(|v| dig(v, &["status"]))
            .map(|v| val_str(Some(v)).to_ascii_uppercase())
            .unwrap_or_default();
        if resp_status == "BLOCKED" {
            risk_hit = true;
            any_fail = true;
            activities.push(ActivityItemResult {
                kind: cname,
                status: "fail".into(),
                message: "触发风控前置拦截 (BLOCKED)，已停手".into(),
                reward: None,
            });
            break;
        }
        let replayed = cb
            .as_ref()
            .and_then(|v| dig(v, &["replayed"]))
            .is_some_and(|v| v.as_bool().unwrap_or(false));
        let rw = cb
            .as_ref()
            .and_then(|v| v.pointer("/benefit/amount"))
            .and_then(|v| val_num(Some(v)))
            .or_else(|| c.pointer("/benefit/amount").and_then(|v| val_num(Some(v))));
        if (200..=201).contains(&cst) {
            if replayed {
                any_already = true;
                activities.push(ActivityItemResult {
                    kind: cname,
                    status: "already".into(),
                    message: "今日已领取（幂等回放）".into(),
                    reward: rw,
                });
            } else {
                any_success = true;
                if let Some(r) = rw {
                    total_reward = finite_acc(total_reward, r);
                    has_reward = true;
                }
                activities.push(ActivityItemResult {
                    kind: cname,
                    status: "success".into(),
                    message: match rw {
                        Some(r) => format!("领取成功 (+{r})"),
                        None => "领取成功".into(),
                    },
                    reward: rw,
                });
            }
        } else {
            any_fail = true;
            activities.push(ActivityItemResult {
                kind: cname,
                status: "fail".into(),
                message: format!("HTTP {cst}: {}", truncate_str(&craw, 80)),
                reward: None,
            });
        }
    }

    let (status, message) = if any_success {
        (
            "success".into(),
            if has_reward {
                format!("Qoder 签到与活动共领取 +{total_reward}")
            } else {
                "Qoder 签到与活动领取成功".into()
            },
        )
    } else if any_fail {
        (
            "fail".into(),
            activities
                .iter()
                .find(|a| a.status == "fail")
                .map(|a| a.message.clone())
                .unwrap_or_else(|| "Qoder 领取失败".into()),
        )
    } else if any_already {
        ("already".into(), format!("今日活动均已领取 ({} 项)", activities.len()))
    } else {
        ("skip".into(), "当前无 CLAIMABLE 待领活动".into())
    };

    AccountCheckinResult {
        provider: "qoder".into(),
        account_id: acct.id.clone(),
        account: acct.label.clone(),
        status,
        message,
        reward: has_reward.then_some(total_reward),
        activities,
        risk_control: risk_hit,
        needs_refresh: false,
    }
}

// ════════════════════════════════════════════════════════════════════════════
// ④ CodeArts (华为云码道) & ⑤ Doubao (豆包)
// ════════════════════════════════════════════════════════════════════════════

async fn run_codearts(
    client: &Client,
    acct: &SubAccount,
    cfg: &CheckinActivitiesConfig,
) -> AccountCheckinResult {
    let (ak, sk, sec_tok) = match codearts_parse_creds(&acct.access_token) {
        Ok(v) => v,
        Err(e) => {
            return AccountCheckinResult {
                provider: "codearts".into(),
                account_id: acct.id.clone(),
                account: acct.label.clone(),
                status: "fail".into(),
                message: e,
                reward: None,
                activities: Vec::new(),
                risk_control: false,
                needs_refresh: false,
            };
        }
    };
    let delivery_url = format!("https://{CODEARTS_SNAP_HOST}{CODEARTS_OPS_DELIVERY_PATH}?channel=IDE");
    let extra = [("agent-type", "PromptCenter")];
    let hdrs = match sign_codearts_request(
        &ak,
        &sk,
        sec_tok.as_deref(),
        &acct.id,
        "GET",
        &delivery_url,
        b"",
        &extra,
        None,
    ) {
        Ok(h) => h,
        Err(e) => {
            return AccountCheckinResult {
                provider: "codearts".into(),
                account_id: acct.id.clone(),
                account: acct.label.clone(),
                status: "fail".into(),
                message: e,
                reward: None,
                activities: Vec::new(),
                risk_control: false,
                needs_refresh: false,
            };
        }
    };
    let mut req = client.get(&delivery_url);
    for (k, v) in hdrs {
        req = req.header(&k, v);
    }
    let (st, b_opt, raw) = match req.send().await {
        Ok(resp) => {
            let st = resp.status().as_u16();
            let raw = read_checkin_text(resp).await;
            (st, serde_json::from_str::<Value>(&raw).ok(), raw)
        }
        Err(e) => (0, None, e.to_string()),
    };
    if st == 401 || st == 403 {
        return AccountCheckinResult {
            provider: "codearts".into(),
            account_id: acct.id.clone(),
            account: acct.label.clone(),
            status: "fail".into(),
            message: format!("AK/SK 鉴权失败 (HTTP {st})"),
            reward: None,
            activities: Vec::new(),
            risk_control: false,
            needs_refresh: acct.refresh_token.is_some(),
        };
    }
    let Some(b) = b_opt.filter(|v| v.is_object() && st == 200) else {
        return AccountCheckinResult {
            provider: "codearts".into(),
            account_id: acct.id.clone(),
            account: acct.label.clone(),
            status: "fail".into(),
            message: format!("CodeArts delivery HTTP {st}: {}", truncate_str(&raw, 100)),
            reward: None,
            activities: Vec::new(),
            risk_control: st == 429,
            needs_refresh: false,
        };
    };

    let data = b.get("data").unwrap_or(&b);
    let campaigns = if let Some(arr) = data.as_array() {
        arr.clone()
    } else {
        ["list", "campaigns", "items", "records"]
            .iter()
            .find_map(|k| data.get(*k).and_then(Value::as_array))
            .cloned()
            .unwrap_or_default()
    };

    let mut total_rw = 0.0;
    let mut has_rw = false;
    let mut did_success = false;
    let mut did_already = false;
    let mut activities = Vec::new();

    for c in &campaigns {
        let typ = val_str(dig(c, &["type", "campaignType"])).to_ascii_uppercase();
        if typ == "INVITE_USER" || typ == "STUDENT_CERTIFIED" {
            continue;
        }
        let cid = dig(c, &["campaignId", "campaign_id", "id"]).cloned().unwrap_or(Value::Null);
        let is_daily = typ == "USER_LOGIN" || cid.as_i64() == Some(1);
        let claimable = val_truthy(dig(c, &["claimable"]));
        let cstat = val_str(dig(c, &["status"])).to_ascii_uppercase();
        // v0.2.655：CodeArts campaign 是否纳入处理走纯函数 v655_codearts_campaign_considered（逐位一致）。
        if !v655_codearts_campaign_considered(&cstat, is_daily, cfg.include_activities, claimable) {
            continue;
        }
        if matches!(cstat.as_str(), "CLAIMED" | "CONFIRMED" | "CONSUMED") {
            did_already = true;
            if cstat == "CLAIMED" {
                let conf_body = serde_json::to_vec(&json!({ "campaignId": cid })).unwrap_or_default();
                let conf_url = format!("https://{CODEARTS_SNAP_HOST}{CODEARTS_OPS_CONFIRM_PATH}");
                if let Ok(ch) = sign_codearts_request(&ak, &sk, sec_tok.as_deref(), &acct.id, "POST", &conf_url, &conf_body, &extra, None) {
                    let mut r = client.post(&conf_url);
                    for (k, v) in ch { r = r.header(&k, v); }
                    let _ = r.body(conf_body).send().await;
                }
            }
            continue;
        }
        if cstat == "ELIGIBLE" {
            let ms = chrono::Utc::now().timestamp_millis();
            let payload = serde_json::to_vec(&json!({
                "campaignId": cid,
                "channel": "IDE",
                "idempotentKey": format!("claim_{}_{ms}", acct.id),
            }))
            .unwrap_or_default();
            let claim_url = format!("https://{CODEARTS_SNAP_HOST}{CODEARTS_OPS_CLAIM_PATH}");
            if let Ok(ch) = sign_codearts_request(&ak, &sk, sec_tok.as_deref(), &acct.id, "POST", &claim_url, &payload, &extra, None) {
                let mut r = client.post(&claim_url);
                for (k, v) in ch { r = r.header(&k, v); }
                if let Ok(resp) = r.body(payload).send().await {
                    let cst = resp.status().as_u16();
                    // 原为 resp.json()（body 无上限），改为限长读取后再解析。
                    let craw = read_checkin_text(resp).await;
                    let cb: Value = serde_json::from_str(&craw).unwrap_or(Value::Null);
                    let cc = cb.get("code").and_then(Value::as_i64).unwrap_or(-1);
                    if (200..300).contains(&cst) && cc == 0 {
                        did_success = true;
                        if let Some(rw) = val_num(dig(&cb, &["benefitAmount", "benefit_amount", "reward"])) {
                            total_rw = finite_acc(total_rw, rw);
                            has_rw = true;
                        }
                        activities.push(ActivityItemResult {
                            kind: if is_daily { "daily".into() } else { format!("ops_{cid}") },
                            status: "success".into(),
                            message: "领取成功".into(),
                            reward: None,
                        });
                        let conf_body = serde_json::to_vec(&json!({ "campaignId": cid })).unwrap_or_default();
                        let conf_url = format!("https://{CODEARTS_SNAP_HOST}{CODEARTS_OPS_CONFIRM_PATH}");
                        if let Ok(ch2) = sign_codearts_request(&ak, &sk, sec_tok.as_deref(), &acct.id, "POST", &conf_url, &conf_body, &extra, None) {
                            let mut r2 = client.post(&conf_url);
                            for (k, v) in ch2 { r2 = r2.header(&k, v); }
                            let _ = r2.body(conf_body).send().await;
                        }
                    } else if cc == 40001 {
                        did_already = true;
                    }
                }
            }
        }
    }

    let (status, message) = if did_success {
        ("success".into(), if has_rw { format!("CodeArts 领取成功 (+{total_rw})") } else { "CodeArts 签到成功".into() })
    } else if did_already {
        ("already".into(), "CodeArts 今日已签到".into())
    } else {
        ("skip".into(), "CodeArts 当前无待领活动".into())
    };
    AccountCheckinResult {
        provider: "codearts".into(),
        account_id: acct.id.clone(),
        account: acct.label.clone(),
        status,
        message,
        reward: has_rw.then_some(total_rw),
        activities,
        risk_control: false,
        needs_refresh: false,
    }
}

/// 签到插件元信息（P6）——每个可签到应用一条"插件描述"。
///
/// 这里只放**元数据**：真正的签到逻辑仍是下面那几个 `run_*` 实现，按 `id` 分发。
/// 这样做的好处是面板、调度器、通知器都能通过 `plugin_for()` 拿到统一描述，
/// 新增一个应用只需要加一行插件描述 + 一个 `run_*` 分支，不再散落 if/else。
pub struct CheckinPlugin {
    /// 与订阅账号池的 provider id 一致
    pub id: &'static str,
    /// 面板显示名
    pub label: &'static str,
    /// 是否支持"活动"（旅行/抽奖/任务）这类附加签到
    pub supports_activities: bool,
    /// 是否需要设备凭证（如 Trae 的机器指纹）
    pub needs_device: bool,
    /// 备注：签到入口/注意点
    pub note: &'static str,
}

/// 已接入的签到插件清单（顺序即面板展示顺序）。
pub const CHECKIN_PLUGINS: &[CheckinPlugin] = &[
    CheckinPlugin {
        id: "workbuddy",
        label: "WorkBuddy",
        supports_activities: true,
        needs_device: false,
        note: "国内版 WorkBuddy，支持旅行/抽奖/任务活动",
    },
    CheckinPlugin {
        id: "workbuddy_intl",
        label: "WorkBuddy 国际版",
        supports_activities: true,
        needs_device: false,
        note: "国际版接口，与国内版共用活动开关",
    },
    CheckinPlugin {
        id: "trae",
        label: "Trae",
        supports_activities: false,
        needs_device: true,
        note: "需要设备凭证；缺失时自动生成合成凭证",
    },
    CheckinPlugin {
        id: "qoder",
        label: "Qoder",
        supports_activities: true,
        needs_device: false,
        note: "UA 固定为 Qoder",
    },
    CheckinPlugin {
        id: "codearts",
        label: "CodeArts",
        supports_activities: true,
        needs_device: false,
        note: "华为云码道，支持活动奖励",
    },
    CheckinPlugin {
        id: "doubao",
        label: "豆包",
        supports_activities: false,
        needs_device: false,
        note: "仅签到，结果按风控关键词判定",
    },
];

/// 按 provider id 取插件描述。
pub fn plugin_for(provider: &str) -> Option<&'static CheckinPlugin> {
    CHECKIN_PLUGINS.iter().find(|p| p.id == provider)
}

/// 所有已接入插件 id（调度器遍历用）。
pub fn plugin_ids() -> Vec<&'static str> {
    CHECKIN_PLUGINS.iter().map(|p| p.id).collect()
}

pub async fn run_account_checkin_and_activities(
    client: &Client,
    provider: &str,
    acct: &SubAccount,
    trae_dev: Option<&DeviceCredential>,
    cfg: &CheckinActivitiesConfig,
) -> AccountCheckinResult {
    match provider {
        "workbuddy" | "workbuddy_intl" => run_workbuddy(client, provider, acct, cfg).await,
        "trae" => {
            let fallback = DeviceCredential {
                device_id: "700000000000001".into(),
                private_key_pem: String::new(),
                machine_id: sha256_hex_16(&format!("trae-fallback:{}", acct.id)),
                app_version: "0.1.45".into(),
                source_app: "fallback".into(),
            };
            run_trae(client, acct, trae_dev.unwrap_or(&fallback)).await
        }
        "qoder" => run_qoder(client, acct, cfg).await,
        "codearts" => run_codearts(client, acct, cfg).await,
        "doubao" => match doubao_run_checkin(client, &acct.access_token).await {
            Ok(v) => {
                // v0.2.634：按响应体业务码/文案判定 success / already / fail，不再恒判成功。
                // v0.2.678：细分登录失效（needs_refresh）、风控、非 JSON/空响应失败。
                let (status, msg) = v634_doubao_checkin_verdict(&v);
                let risk = crate::random_checkin::looks_like_risk_control(&msg);
                let needs_refresh = status == "fail" && doubao_is_login_failure_text(&msg);
                AccountCheckinResult {
                    provider: "doubao".into(),
                    account_id: acct.id.clone(),
                    account: acct.label.clone(),
                    status: status.to_string(),
                    message: doubao_crop_text(&msg, 220),
                    reward: None,
                    activities: Vec::new(),
                    risk_control: risk,
                    needs_refresh,
                }
            }
            Err(e) => {
                let clean = doubao_crop_text(&e, 220);
                let risk = crate::random_checkin::looks_like_risk_control(&clean);
                let needs_refresh = doubao_is_login_failure_text(&e);
                AccountCheckinResult {
                    provider: "doubao".into(),
                    account_id: acct.id.clone(),
                    account: acct.label.clone(),
                    risk_control: risk,
                    status: "fail".into(),
                    message: clean,
                    reward: None,
                    activities: Vec::new(),
                    needs_refresh,
                }
            }
        },
        _ => AccountCheckinResult {
            provider: provider.to_string(),
            account_id: acct.id.clone(),
            account: acct.label.clone(),
            status: "skip".into(),
            message: format!("订阅池 {provider} 无官方每日签到/活动接口"),
            reward: None,
            activities: Vec::new(),
            risk_control: false,
            needs_refresh: false,
        },
    }
}

/// v0.2.678：豆包错误/文案是否指向登录态失效（需要用户重新登录/重新导入 Cookie）。
fn doubao_is_login_failure_text(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    const WORDS: &[&str] = &[
        "未登录",
        "未登陆",
        "请登录",
        "请先登录",
        "重新登录",
        "登录失效",
        "登录已失效",
        "登录过期",
        "登录已过期",
        "登录状态失效",
        "登录状态异常",
        "登录信息已失效",
        "账号已下线",
        "未授权",
        "unauthorized",
        "not logged",
        "not login",
        "login required",
        "session expired",
        "session invalid",
        "invalid session",
        "sessionid expired",
        "invalid sessionid",
        "sessionid 为空",
        "sessionid为空",
        "sessionid 已过期",
        "sessionid 含非法",
        "缺少 sessionid",
        "控制字符",
        "cookie 包含非法",
        "cookie 格式不正确",
        "cookie 无效或已损坏",
        "cookie expired",
        "cookie 失效",
        "cookie失效",
        "cookie 过期",
        "cookie 无效",
        "cookie无效",
        "cookie 已失效",
        "cookie已失效",
        "session 失效",
        "session失效",
    ];
    if WORDS.iter().any(|w| lower.contains(w)) {
        return true;
    }
    // 仅把独立的 401 当作登录失效，避免误伤含 401 数字的普通错误。
    lower
        .split(|c: char| !c.is_ascii_digit())
        .any(|tok| tok == "401")
}

fn doubao_extract_msg(v: &Value) -> Option<String> {
    fn walk(v: &Value, depth: usize) -> Option<String> {
        if depth > 4 {
            return None;
        }
        match v {
            Value::Object(map) => {
                for key in [
                    "msg",
                    "message",
                    "error_msg",
                    "err_msg",
                    "errmsg",
                    "status_msg",
                    "error",
                    "toast",
                    "tip",
                ] {
                    if let Some(s) = map
                        .get(key)
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        return Some(s.to_string());
                    }
                }
                for key in ["data", "result", "body"] {
                    if let Some(child) = map.get(key) {
                        if let Some(s) = walk(child, depth + 1) {
                            return Some(s);
                        }
                    }
                }
                None
            }
            _ => None,
        }
    }
    walk(v, 0)
}

fn doubao_code_is_ok(v: &Value) -> Option<bool> {
    match v {
        Value::Number(n) => n
            .as_f64()
            .map(|f| f == 0.0 || f == 200.0),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                return None;
            }
            if let Ok(f) = t.parse::<f64>() {
                Some(f == 0.0 || f == 200.0)
            } else {
                let l = t.to_ascii_lowercase();
                Some(matches!(l.as_str(), "ok" | "success" | "true"))
            }
        }
        _ => None,
    }
}

fn doubao_collect_codes(body: &Value, include_status: bool) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    let keys = ["code", "status_code", "err_no", "error_code", "err_code"];
    let mut found_top = false;
    for key in keys {
        if let Some(val) = body.get(key) {
            if let Some(ok) = doubao_code_is_ok(val) {
                out.push((key.to_string(), ok));
                found_top = true;
            }
        }
    }
    if include_status {
        if let Some(val) = body.get("status") {
            if let Some(ok) = doubao_code_is_ok(val) {
                out.push(("status".to_string(), ok));
                found_top = true;
            }
        }
    }
    if !found_top {
        for container in ["data", "result"] {
            if let Some(obj) = body.get(container).and_then(Value::as_object) {
                for key in keys {
                    if let Some(val) = obj.get(key) {
                        if let Some(ok) = doubao_code_is_ok(val) {
                            out.push((format!("{container}.{key}"), ok));
                        }
                    }
                }
            }
        }
    }
    out
}

fn doubao_bool_is_false(body: &Value, key: &str) -> bool {
    match body.get(key) {
        Some(Value::Bool(false)) => true,
        Some(Value::String(s)) => s.trim().eq_ignore_ascii_case("false"),
        Some(Value::Number(n)) => n.as_i64() == Some(0),
        _ => false,
    }
}

fn doubao_bool_is_true(body: &Value, key: &str) -> bool {
    match body.get(key) {
        Some(Value::Bool(true)) => true,
        Some(Value::String(s)) => s.trim().eq_ignore_ascii_case("true"),
        Some(Value::Number(n)) => n.as_i64() == Some(1),
        _ => false,
    }
}

fn doubao_error_field_set(body: &Value) -> bool {
    match body.get("error") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                false
            } else {
                !matches!(t.to_ascii_lowercase().as_str(), "0" | "ok" | "success" | "none")
            }
        }
        Some(Value::Object(m)) => !m.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
    }
}

/// v0.2.634：按豆包签到响应体判定结果 `(status, message)`，不再恒判 success。
/// v0.2.678：修复真实响应误判：
/// - 成功业务码同时接受 `0` 与 `200`（数字/字符串），并检查 `code`/`status_code`/`err_no`/
///   `error_code`/`err_code` 及嵌套 `data.code`；
/// - 登录失效 / 风控 / 业务失败关键词优先判 fail，绝不把失败判成功；
/// - 明确 `success=false` / `ok=false` / 非空 `error` 判 fail；
/// - 非 JSON 原始响应（`{"raw":...}`）、空对象、无任何成功证据的对象判 fail；
/// - 已签到/重复签到/already/今日已签判定为 already；
/// - 返回消息只包含服务端文案并统一脱敏裁剪，不回显整段 JSON。
fn v634_doubao_checkin_verdict(v: &Value) -> (&'static str, String) {
    let wrapped = v.get("body").is_some();
    let http_status = if wrapped {
        v.get("status").and_then(Value::as_u64).map(|n| n as u16)
    } else {
        None
    };
    let body = v.get("body").unwrap_or(v);
    if let Some(st) = http_status {
        if !(200..300).contains(&st) {
            let detail = doubao_extract_msg(body).unwrap_or_default();
            let msg = if detail.is_empty() {
                format!("豆包签到失败 (HTTP {st})")
            } else {
                format!("HTTP {st}: {detail}")
            };
            return ("fail", doubao_crop_text(&msg, 160));
        }
    }
    let Some(obj) = body.as_object() else {
        return ("fail", "豆包签到响应格式异常（非 JSON 对象）".into());
    };
    if obj.len() == 1 && obj.contains_key("raw") {
        let raw = obj.get("raw").and_then(Value::as_str).unwrap_or("");
        let msg = format!("豆包签到响应非 JSON: {}", doubao_crop_text(raw, 120));
        return ("fail", doubao_crop_text(&msg, 160));
    }

    let msg_opt = doubao_extract_msg(body);
    let msg_raw = msg_opt.unwrap_or_default();
    let msg_clean = doubao_redact_sensitive(msg_raw.trim());
    let msg_lower = msg_raw.to_ascii_lowercase();

    // 1) 登录失效 / 风控 / 通用失败文案优先，任何业务码都不能覆盖失败信号。
    if doubao_is_login_failure_text(&msg_lower) {
        let out = if msg_clean.is_empty() {
            "豆包登录已失效，请重新登录或重新导入 Cookie".to_string()
        } else {
            msg_clean.clone()
        };
        return ("fail", doubao_crop_text(&out, 160));
    }
    const FAIL_WORDS: &[&str] = &[
        "风控",
        "风险",
        "验证码",
        "安全验证",
        "人机",
        "异常",
        "失败",
        "错误",
        "无效",
        "不支持",
        "缺少",
        "不存在",
        "已结束",
        "未开始",
        "未达成",
        "未满足",
        "无资格",
        "上限",
        "繁忙",
        "稍后",
        "重试",
        "频繁",
        "限流",
        "封禁",
        "违规",
        "禁止",
        "拒绝",
        "拦截",
        "无法",
        "不能",
        "captcha",
        "risk",
        "verify",
        "blocked",
        "failed",
        "failure",
        "error",
        "invalid",
        "denied",
        "forbidden",
        "not found",
        "not allowed",
        "too many",
        "rate limit",
        "try again",
        "busy",
        "unavailable",
        "timeout",
        "limit",
    ];
    if FAIL_WORDS.iter().any(|w| msg_lower.contains(*w)) {
        let out = if msg_clean.is_empty() {
            "豆包签到失败".to_string()
        } else {
            msg_clean.clone()
        };
        return ("fail", doubao_crop_text(&out, 160));
    }

    // 2) 显式失败布尔/error 字段。
    if doubao_bool_is_false(body, "success")
        || doubao_bool_is_false(body, "ok")
        || doubao_error_field_set(body)
    {
        let out = if msg_clean.is_empty() {
            "豆包签到失败（服务端返回失败标记）".to_string()
        } else {
            msg_clean.clone()
        };
        return ("fail", doubao_crop_text(&out, 160));
    }

    // 3) 已签到/重复签到关键词（放在业务码判定前：部分接口重复签到会返回非 0 业务码）。
    const ALREADY_WORDS: &[&str] = &[
        "已签到",
        "重复签到",
        "今日已签",
        "今日已",
        "已签",
        "已领取",
        "已领取过",
        "已完成",
        "已参与",
        "已经签到",
        "already",
        "already signed",
        "already checked",
        "signed today",
        "checked in",
        "checkin done",
    ];
    if ALREADY_WORDS.iter().any(|w| msg_lower.contains(w)) {
        let out = if msg_clean.is_empty() {
            "豆包今日已签到".to_string()
        } else {
            msg_clean.clone()
        };
        return ("already", doubao_crop_text(&out, 160));
    }

    // 4) 业务码：0 / 200 视为成功；其它数值/字符串业务码一律失败。
    let codes = doubao_collect_codes(body, !wrapped);
    if let Some((key, _)) = codes.iter().find(|(_, ok)| !*ok) {
        let raw_val = if key.starts_with("data.") || key.starts_with("result.") {
            let (_, rest) = key.split_once('.').unwrap_or(("", key.as_str()));
            body.get(key.split('.').next().unwrap_or("data"))
                .and_then(|c| c.get(rest))
                .map(|x| x.to_string())
                .unwrap_or_default()
        } else {
            body.get(key).map(|x| x.to_string()).unwrap_or_default()
        };
        let code_txt = doubao_crop_text(&raw_val, 40);
        let out = if msg_clean.is_empty() {
            format!("豆包签到失败（{key}={code_txt}）")
        } else {
            format!("{msg_clean}（{key}={code_txt}）")
        };
        return ("fail", doubao_crop_text(&out, 160));
    }

    // 5) 成功证据：成功业务码 / success=true / 成功关键词 / 非空 data。
    let has_good_code = codes.iter().any(|(_, ok)| *ok);
    let success_word = [
        "成功",
        "完成",
        "已签",
        "已领",
        "领取",
        "获得",
        "ok",
        "success",
        "done",
        "checked in",
        "signed in",
        "thanks",
        "谢谢",
    ]
    .iter()
    .any(|w| msg_lower.contains(w));
    let has_data = ["data", "result"].iter().any(|k| {
        body.get(*k).is_some_and(|d| match d {
            Value::Object(m) => !m.is_empty(),
            Value::Array(a) => !a.is_empty(),
            Value::Bool(b) => *b,
            Value::String(s) => !s.trim().is_empty(),
            Value::Number(_) => true,
            Value::Null => false,
        })
    });
    let success_signal = has_good_code
        || doubao_bool_is_true(body, "success")
        || doubao_bool_is_true(body, "ok")
        || success_word
        || has_data;
    if success_signal {
        let out = if msg_clean.is_empty() {
            "豆包签到成功".to_string()
        } else {
            msg_clean.clone()
        };
        return ("success", doubao_crop_text(&out, 160));
    }
    ("fail", "豆包签到响应缺少业务码或成功结果，无法判定为成功".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wb_headers_omit_refresh_and_derive_device() {
        let acct = SubAccount {
            id: "wb1".into(),
            label: "W1".into(),
            access_token: "tok_abc".into(),
            refresh_token: Some("rt_secret".into()),
            user_id: Some("u-100".into()),
            domain: Some("workbuddy.cn".into()),
            ..Default::default()
        };
        let hdrs = wb_billing_headers(&acct);
        assert!(hdrs.iter().any(|(k, v)| *k == "user-agent" && v == WB_DESKTOP_UA));
        assert!(hdrs.iter().any(|(k, _)| *k == "x-machine-id"));
        assert!(hdrs.iter().any(|(k, _)| *k == "x-session-id"));
        assert!(!hdrs.iter().any(|(k, _)| k.contains("refresh")));
    }

    #[test]
    fn qoder_headers_are_strictly_minimal_four() {
        let hdrs = qoder_minimal_headers("pt-secret");
        assert_eq!(hdrs.len(), 4);
        assert!(hdrs.iter().any(|(k, _)| *k == "authorization"));
        assert!(hdrs.iter().any(|(k, v)| *k == "cosy-clienttype" && v == "10"));
        assert!(hdrs.iter().any(|(k, v)| *k == "user-agent" && v == "Qoder"));
        assert!(!hdrs.iter().any(|(k, _)| k.contains("machine")));
    }

    #[test]
    fn safe_campaign_id_blocks_path_traversal() {
        assert!(is_safe_campaign_id("01a130ea-7c31-71b3-a22b-cbe019571350"));
        assert!(!is_safe_campaign_id("../admin"));
        assert!(!is_safe_campaign_id("id?x=1"));
        assert!(!is_safe_campaign_id(""));
    }

    #[test]
    fn classify_wb_travel_covers_three_states() {
        assert_eq!(classify_wb_travel(&json!({"data": {"arrived": true}})), WbTravelState::Arrived);
        assert_eq!(
            classify_wb_travel(&json!({"data": {"record_id": "rec-1", "trip_status": "traveling"}})),
            WbTravelState::InTransit
        );
        assert_eq!(
            classify_wb_travel(&json!({"data": {"record_id": null, "trip_status": "idle"}})),
            WbTravelState::Idle
        );
    }

    // ---- §4.423：sub_checkin.rs 三个纯测试直测配置/serde、dig/val/deep_find/hash/truncate 帮手、WB/Trae/Qoder 请求头与 Travel 分类、插件清单及未知 provider 跳过 ----
    #[test]
    fn checkin_config_results_dig_val_deep_find_hash_and_truncate_edges() {
        let cfg = CheckinActivitiesConfig::default();
        assert!(cfg.wb_travel && cfg.wb_lottery && cfg.wb_tasks && cfg.include_activities);
        let cfg_empty: CheckinActivitiesConfig = serde_json::from_str("{}").unwrap();
        assert!(
            cfg_empty.wb_travel
                && cfg_empty.wb_lottery
                && cfg_empty.wb_tasks
                && cfg_empty.include_activities
        );
        let cfg_part: CheckinActivitiesConfig = serde_json::from_str(
            "{\"wb_travel\":false,\"wb_lottery\":true,\"wb_tasks\":false,\"include_activities\":false}",
        )
        .unwrap();
        assert!(
            !cfg_part.wb_travel
                && cfg_part.wb_lottery
                && !cfg_part.wb_tasks
                && !cfg_part.include_activities
        );
        let cfg_clone = cfg.clone();
        assert_eq!(json!(cfg_clone), json!(cfg));
        let round: CheckinActivitiesConfig =
            serde_json::from_str(&serde_json::to_string(&cfg_part).unwrap()).unwrap();
        assert_eq!(json!(round), json!(cfg_part));

        let item_some = ActivityItemResult {
            kind: "travel".into(),
            status: "success".into(),
            message: "ok".into(),
            reward: Some(1.5),
        };
        assert_eq!(
            serde_json::to_value(&item_some).unwrap(),
            json!({"kind": "travel", "status": "success", "message": "ok", "reward": 1.5})
        );
        let item_none = ActivityItemResult {
            kind: "lottery".into(),
            status: "already".into(),
            message: "done".into(),
            reward: None,
        };
        let v_none = serde_json::to_value(&item_none).unwrap();
        assert!(
            v_none.get("reward").is_none(),
            "reward None must be omitted"
        );

        let res = AccountCheckinResult {
            provider: "workbuddy".into(),
            account_id: "a1".into(),
            account: "A".into(),
            status: "fail".into(),
            message: "m".into(),
            reward: Some(2.0),
            activities: vec![item_some.clone()],
            risk_control: true,
            needs_refresh: true,
        };
        let rv = serde_json::to_value(&res).unwrap();
        assert_eq!(rv["provider"], "workbuddy");
        assert_eq!(rv["reward"], 2.0);
        assert_eq!(rv["risk_control"], true);
        assert_eq!(rv["activities"].as_array().unwrap().len(), 1);
        assert!(
            rv.get("needs_refresh").is_none(),
            "needs_refresh must be skipped"
        );
        let res2 = AccountCheckinResult {
            reward: None,
            needs_refresh: false,
            ..res.clone()
        };
        assert!(serde_json::to_value(&res2).unwrap().get("reward").is_none());

        let root = json!({"k1": null, "k2": 7, "data": {"k3": "v3", "data": {"k4": "v4"}}});
        assert_eq!(dig(&root, &["k1"]), Some(&Value::Null));
        assert_eq!(dig(&root, &["k2"]), Some(&json!(7)));
        assert_eq!(dig(&root, &["k3"]), Some(&json!("v3")));
        assert_eq!(dig(&root, &["k4"]), Some(&json!("v4")));
        assert_eq!(dig(&root, &["k2", "k3"]), Some(&json!(7)));
        assert_eq!(dig(&root, &["missing"]), None);
        assert_eq!(
            dig(&json!({"data": [{"k": 1}]}), &["k"]),
            None,
            "dig only walks data objects"
        );
        assert_eq!(dig(&json!({"data": {"data": {"x": 1}}}), &["y"]), None);
        assert_eq!(dig(&json!([1, 2]), &["k"]), None);
        assert_eq!(dig(&json!("s"), &["k"]), None);

        assert_eq!(val_str(None), "");
        assert_eq!(val_str(Some(&json!("  hi  "))), "hi");
        assert_eq!(val_str(Some(&json!(7))), "");
        assert_eq!(val_str(Some(&Value::Null)), "");

        assert_eq!(val_num(None), None);
        assert_eq!(val_num(Some(&json!(true))), None);
        assert_eq!(val_num(Some(&json!(false))), None);
        assert_eq!(val_num(Some(&json!(2))), Some(2.0));
        assert_eq!(val_num(Some(&json!(2.5))), Some(2.5));
        assert_eq!(val_num(Some(&json!(" 3.25 "))), Some(3.25));
        assert_eq!(val_num(Some(&json!("bad"))), None);
        assert_eq!(val_num(Some(&json!(""))), None);
        assert_eq!(val_num(Some(&json!(null))), None);
        assert_eq!(val_num(Some(&json!([1]))), None);
        // v0.2.522：非有限字符串（inf/NaN/溢出）不得作为数值透出。
        for bad in ["inf", "-inf", "Infinity", "NaN", "1e999", "9".repeat(400).as_str()] {
            assert_eq!(val_num(Some(&json!(bad))), None, "{bad}");
        }
        assert_eq!(val_num(Some(&json!("1e308"))), Some(1e308));
        assert_eq!(val_num(Some(&json!("-0.5"))), Some(-0.5));

        for (v, want) in [
            (json!(true), true),
            (json!(false), false),
            (json!(1), true),
            (json!(-1), true),
            (json!(0), false),
            (json!(0.0), false),
            (json!("1"), true),
            (json!(" true "), true),
            (json!("YES"), true),
            (json!("ok"), true),
            (json!("on"), false),
            (json!("0"), false),
            (json!(""), false),
            (json!(null), false),
            (json!([1]), false),
            (json!({"a": 1}), false),
        ] {
            assert_eq!(val_truthy(Some(&v)), want, "{v}");
        }
        assert!(!val_truthy(None));

        let deep = json!({"a": {"a": {"a": {"a": {"a": {"a": {"a": {"k": "too-deep"}}}}}}}});
        assert_eq!(deep_find(&deep, &["k"], 0), None, "depth 7 key is cut off");
        let mut cur = json!({"k": "at-depth-6"});
        for _ in 0..6 {
            cur = json!({"wrap": cur});
        }
        assert_eq!(deep_find(&cur, &["k"], 0), Some(&json!("at-depth-6")));
        let arr = json!({"x": [{"y": [{"k": 9}]}]});
        assert_eq!(deep_find(&arr, &["k"], 0), Some(&json!(9)));
        assert_eq!(
            deep_find(&json!({"k": 1, "data": {"k": 2}}), &["data", "k"], 0),
            Some(&json!({"k": 2})),
            "explicit key order wins over recursion"
        );
        assert_eq!(
            deep_find(&json!({"k": 1, "data": {"k": 2}}), &["k", "data"], 0),
            Some(&json!(1))
        );
        assert_eq!(deep_find(&json!([1, "s", null]), &["k"], 0), None);
        assert_eq!(deep_find(&json!(7), &["k"], 0), None);

        assert_eq!(sha256_hex_16("abc"), "ba7816bf8f01cfea414140de5dae2223");
        assert_eq!(sha256_hex_16(""), "e3b0c44298fc1c149afbf4c8996fb924");
        assert_eq!(sha256_hex_16("中文"), sha256_hex_16("中文"));
        assert_ne!(sha256_hex_16("a"), sha256_hex_16("b"));
        assert_eq!(sha256_hex_16("a").len(), 32);

        assert_eq!(truncate_str("abcdef", 3), "abc");
        assert_eq!(truncate_str("abcdef", 0), "");
        assert_eq!(truncate_str("abcdef", 99), "abcdef");
        assert_eq!(truncate_str("中文abc", 2), "中文");
        assert_eq!(truncate_str("中文abc", 4), "中文ab");
        assert_eq!(truncate_str("😀x", 1), "😀");
        assert_eq!(truncate_str("", 5), "");

        assert_eq!(WB_BASE_CN, "https://www.codebuddy.cn");
        assert_eq!(WB_BASE_INTL, "https://www.workbuddy.ai");
        assert_eq!(WB_DESKTOP_UA, "WorkBuddy/5.8.4");
        assert_eq!(WB_LOTTERY_MAX_DRAWS, 20);
        assert_eq!(
            TRAE_STATUS_URL,
            "https://api.trae.cn/trae/api/v2/ug/checkin_credits/status"
        );
        assert_eq!(
            TRAE_CLAIM_URL,
            "https://api.trae.cn/trae/api/v2/ug/checkin_credits/claim"
        );
        assert_eq!(QODER_OPEN_API_BASE, "https://openapi.qoder.com.cn");
        assert_eq!(MAX_CHECKIN_BODY, 1024 * 1024);

        let (st, body) = (201u16, Some(json!({"ok": true})), "raw".to_string()).into_01();
        assert_eq!(st, 201);
        assert_eq!(body, Some(json!({"ok": true})));
        let (st2, body2) = (500u16, None, "err".to_string()).into_01();
        assert_eq!(st2, 500);
        assert!(body2.is_none());
    }

    #[test]
    fn wb_trae_qoder_headers_travel_state_plugins_and_ids_edges() {
        let acct = SubAccount {
            id: "wb1".into(),
            label: "W1".into(),
            access_token: "tok_abc".into(),
            refresh_token: Some("rt_secret".into()),
            user_id: Some("u-100".into()),
            domain: Some("  workbuddy.cn  ".into()),
            ..Default::default()
        };
        let h = wb_billing_headers(&acct);
        assert_eq!(
            h.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
            vec![
                "authorization",
                "user-agent",
                "content-type",
                "x-user-id",
                "x-machine-id",
                "x-session-id",
                "x-domain"
            ]
        );
        assert_eq!(h[0].1, "Bearer tok_abc");
        assert_eq!(h[1].1, "WorkBuddy/5.8.4");
        assert_eq!(h[2].1, "application/json");
        assert_eq!(h[3].1, "u-100");
        assert_eq!(h[4].1, "a7eed0caa2afdae2ed92ff86545a7cbe");
        assert_eq!(h[5].1, "02c636cff40c6931c5c82fe36d93d75d");
        assert_eq!(h[6].1, "workbuddy.cn");
        assert!(h
            .iter()
            .all(|(k, v)| !k.contains("refresh") && !v.contains("rt_secret")));

        let acct_no_uid = SubAccount {
            access_token: "t".into(),
            user_id: Some("   ".into()),
            domain: Some("".into()),
            ..Default::default()
        };
        let h2 = wb_billing_headers(&acct_no_uid);
        assert_eq!(h2.len(), 4);
        assert_eq!(h2[3], ("x-no-user-id", "1".to_string()));
        assert!(!h2.iter().any(|(k, _)| *k == "x-user-id"
            || *k == "x-machine-id"
            || *k == "x-session-id"
            || *k == "x-domain"));

        let acct_no_domain = SubAccount {
            access_token: "t".into(),
            user_id: Some("u2".into()),
            domain: None,
            ..Default::default()
        };
        let h3 = wb_billing_headers(&acct_no_domain);
        assert_eq!(h3.len(), 6);
        assert!(h3.iter().all(|(k, _)| *k != "x-domain"));
        assert_eq!(h3[4].1, sha256_hex_16("wb-fingerprint:machine:u2"));

        let dev = DeviceCredential {
            device_id: "devX".into(),
            private_key_pem: String::new(),
            machine_id: "mach1".into(),
            app_version: "0.1.50".into(),
            source_app: "test".into(),
        };
        let th = trae_checkin_headers("abc", "u1", &dev);
        assert_eq!(
            th.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
            vec![
                "accept",
                "accept-language",
                "authorization",
                "content-type",
                "user-agent",
                "x-market-client-id",
                "x-market-user-id",
                "x-user-region",
                "x-device-id",
                "x-lgw-req-sdk-type",
                "package-type",
                "x-request-id",
                "x-lscbd-aid",
                "x-lscbd-platform",
                "app-version",
                "x-tt-trace-id",
                "vscode-sessionid"
            ]
        );
        assert_eq!(th[0].1, "*/*");
        assert_eq!(th[1].1, "zh-CN");
        assert_eq!(th[2].1, "Cloud-IDE-JWT abc");
        assert_eq!(th[3].1, "application/json");
        assert_eq!(th[4].1, "VSCode 1.107.1 (TRAE SOLO CN)");
        assert_eq!(th[5].1, "VSCode 1.107.1");
        assert_eq!(th[6].1, "2eb8d5c758a7a8d5420db357a4010d91");
        assert_eq!(th[7].1, "CN");
        assert_eq!(th[8].1, "devX");
        assert_eq!(th[9].1, "3");
        assert_eq!(th[10].1, "stable_cn");
        assert_eq!(th[11].1.len(), 32);
        assert!(th[11]
            .1
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert_eq!(th[12].1, "787976");
        assert_eq!(th[13].1, "windows");
        assert_eq!(th[14].1, "0.1.45");
        assert!(th[15].1.starts_with("00-"));
        assert!(th[15].1.ends_with("-01"));
        assert_eq!(th[15].1.len(), 22);
        assert_eq!(th[16].1, "mach1");

        let th_pref = trae_checkin_headers("  Cloud-IDE-JWT xyz  ", "u1", &dev);
        assert_eq!(th_pref[2].1, "Cloud-IDE-JWT xyz");
        let th_again = trae_checkin_headers("abc", "u1", &dev);
        assert_ne!(th[11].1, th_again[11].1);
        assert_ne!(th[15].1, th_again[15].1);

        let dev_empty_machine = DeviceCredential {
            machine_id: String::new(),
            ..dev.clone()
        };
        let th2 = trae_checkin_headers("abc", "u1", &dev_empty_machine);
        assert_eq!(th2[16].1, "87863e0977276805c4e7d63e8507e527");
        let th_other = trae_checkin_headers("abc", "u2", &dev_empty_machine);
        assert_eq!(th_other[6].1, sha256_hex_16("trae-market:u2"));
        assert_ne!(th2[16].1, th_other[16].1);
        let th_blank_uid = trae_checkin_headers("abc", "", &dev);
        assert_eq!(th_blank_uid[6].1, sha256_hex_16("trae-market:"));

        let qh = qoder_minimal_headers("  pt-secret  ");
        assert_eq!(
            qh,
            vec![
                ("authorization", "Bearer pt-secret".to_string()),
                ("cosy-clienttype", "10".to_string()),
                ("user-agent", "Qoder".to_string()),
                ("content-type", "application/json".to_string()),
            ]
        );

        for good in [
            "a",
            "Z9_-",
            "01a130ea-7c31-71b3-a22b-cbe019571350",
            "x-y_z09",
        ] {
            assert!(is_safe_campaign_id(good), "{good}");
        }
        for bad in [
            "", "../admin", "a b", "a?b", "a/b", "a.b", "中文", "a\nb", "a:b",
        ] {
            assert!(!is_safe_campaign_id(bad), "{bad:?}");
        }

        assert_eq!(
            classify_wb_travel(&json!({"arrived": true})),
            WbTravelState::Arrived
        );
        assert_eq!(
            classify_wb_travel(&json!({"is_arrived": " YES "})),
            WbTravelState::Arrived
        );
        assert_eq!(
            classify_wb_travel(&json!({"data": {"has_arrived": 1}})),
            WbTravelState::Arrived
        );
        assert_eq!(
            classify_wb_travel(&json!({"arrived": true, "record_id": null, "trip_status": "idle"})),
            WbTravelState::Arrived,
            "arrived wins even with idle trip status"
        );
        assert_eq!(
            classify_wb_travel(&json!({"record_id": "r"})),
            WbTravelState::InTransit
        );
        assert_eq!(
            classify_wb_travel(&json!({"data": {"recordId": "r"}})),
            WbTravelState::InTransit
        );
        assert_eq!(
            classify_wb_travel(&json!({"destination": "beach"})),
            WbTravelState::InTransit
        );
        for st in ["traveling", "IN_TRANSIT", "running", " ongoing "] {
            assert_eq!(
                classify_wb_travel(&json!({"trip_status": st})),
                WbTravelState::InTransit,
                "{st}"
            );
            assert_eq!(
                classify_wb_travel(&json!({"status": st})),
                WbTravelState::InTransit,
                "{st}"
            );
        }
        for st in ["idle", "none", "finished", "completed", "ended"] {
            assert_eq!(
                classify_wb_travel(
                    &json!({"record_id": "r", "destination": "d", "trip_status": st})
                ),
                WbTravelState::Idle,
                "{st}"
            );
        }
        assert_eq!(
            classify_wb_travel(
                &json!({"record_id": "r", "status": "traveling", "travel_status": "idle"})
            ),
            WbTravelState::Idle,
            "travel_status idle overrides nested status traveling"
        );
        assert_eq!(
            classify_wb_travel(
                &json!({"record_id": null, "destination": null, "trip_status": "idle"})
            ),
            WbTravelState::Idle
        );
        assert_eq!(
            classify_wb_travel(&json!({"trip_status": "weird", "status": "running"})),
            WbTravelState::Idle,
            "non-empty travel_status shadows status"
        );
        assert_eq!(
            classify_wb_travel(&json!({"trip_status": "", "status": "running"})),
            WbTravelState::InTransit
        );
        assert_eq!(
            classify_wb_travel(&json!({"arrived": "false", "record_id": 0})),
            WbTravelState::InTransit
        );
        assert_eq!(
            classify_wb_travel(&json!({"arrived": false})),
            WbTravelState::Idle
        );
        assert_eq!(classify_wb_travel(&json!({})), WbTravelState::Idle);
        assert_eq!(classify_wb_travel(&json!(null)), WbTravelState::Idle);

        assert_eq!(
            plugin_ids(),
            vec![
                "workbuddy",
                "workbuddy_intl",
                "trae",
                "qoder",
                "codearts",
                "doubao"
            ]
        );
        assert_eq!(CHECKIN_PLUGINS.len(), 6);
        let meta: Vec<(&str, &str, bool, bool, &str)> = CHECKIN_PLUGINS
            .iter()
            .map(|p| (p.id, p.label, p.supports_activities, p.needs_device, p.note))
            .collect();
        assert_eq!(
            meta,
            vec![
                (
                    "workbuddy",
                    "WorkBuddy",
                    true,
                    false,
                    "国内版 WorkBuddy，支持旅行/抽奖/任务活动"
                ),
                (
                    "workbuddy_intl",
                    "WorkBuddy 国际版",
                    true,
                    false,
                    "国际版接口，与国内版共用活动开关"
                ),
                (
                    "trae",
                    "Trae",
                    false,
                    true,
                    "需要设备凭证；缺失时自动生成合成凭证"
                ),
                ("qoder", "Qoder", true, false, "UA 固定为 Qoder"),
                (
                    "codearts",
                    "CodeArts",
                    true,
                    false,
                    "华为云码道，支持活动奖励"
                ),
                (
                    "doubao",
                    "豆包",
                    false,
                    false,
                    "仅签到，结果按风控关键词判定"
                ),
            ]
        );
        let mut ids: Vec<&str> = CHECKIN_PLUGINS.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 6, "plugin ids must be unique");
        for p in CHECKIN_PLUGINS {
            let got = plugin_for(p.id).expect("known plugin");
            assert_eq!(got.id, p.id);
            assert_eq!(got.label, p.label);
            assert_eq!(got.supports_activities, p.supports_activities);
            assert_eq!(got.needs_device, p.needs_device);
            assert_eq!(got.note, p.note);
        }
        assert!(plugin_for("Trae").is_none());
        assert!(plugin_for(" trae ").is_none());
        assert!(plugin_for("").is_none());
        assert!(plugin_for("unknown").is_none());
    }

    #[tokio::test]
    async fn run_account_checkin_unknown_provider_skips_without_network() {
        let acct = SubAccount {
            id: "acct-9".into(),
            label: "Pool Nine".into(),
            access_token: "tok".into(),
            ..Default::default()
        };
        let cfg = CheckinActivitiesConfig::default();
        let client = Client::new();
        let unknown =
            run_account_checkin_and_activities(&client, "unknown-provider", &acct, None, &cfg)
                .await;
        assert_eq!(unknown.provider, "unknown-provider");
        assert_eq!(unknown.account_id, "acct-9");
        assert_eq!(unknown.account, "Pool Nine");
        assert_eq!(unknown.status, "skip");
        assert_eq!(
            unknown.message,
            "订阅池 unknown-provider 无官方每日签到/活动接口"
        );
        assert!(unknown.reward.is_none());
        assert!(unknown.activities.is_empty());
        assert!(!unknown.risk_control);
        assert!(!unknown.needs_refresh);

        let empty_provider =
            run_account_checkin_and_activities(&client, "", &acct, None, &cfg).await;
        assert_eq!(empty_provider.provider, "");
        assert_eq!(empty_provider.status, "skip");
        assert_eq!(empty_provider.message, "订阅池  无官方每日签到/活动接口");

        let serialized = serde_json::to_value(&unknown).unwrap();
        assert!(serialized.get("needs_refresh").is_none());
        assert!(serialized.get("reward").is_none());
        assert_eq!(serialized["activities"], json!([]));
        assert_eq!(serialized["risk_control"], false);
    }

    #[test]
    fn finite_acc_ignores_overflowing_addends_and_keeps_finite_totals() {
        // v0.2.523：有限但极大的单项累计溢出成 +Inf 时忽略本次加数，合计保持有限。
        assert_eq!(finite_acc(0.0, 0.0), 0.0);
        assert_eq!(finite_acc(0.0, 1.5), 1.5);
        assert_eq!(finite_acc(1.5, 2.25), 3.75);
        assert_eq!(finite_acc(-1.0, 0.5), -0.5);
        // 1e308 + 1e308 溢出为 +Inf：保留先前有限合计。
        assert_eq!(finite_acc(f64::MAX, f64::MAX), f64::MAX);
        assert_eq!(finite_acc(1.0e308, 1.0e308), 1.0e308);
        assert!(finite_acc(1.0e308, 1.0e308).is_finite());
        // 后续正常值仍可继续累加。
        assert_eq!(finite_acc(1.0e308, 1.0), 1.0e308);
        // 非有限的 add（防御）忽略；非有限的 acc 被有限 add 替换、否则归零。
        assert_eq!(finite_acc(1.0, f64::INFINITY), 1.0);
        assert_eq!(finite_acc(1.0, f64::NAN), 1.0);
        assert_eq!(finite_acc(f64::INFINITY, 2.0), 2.0);
        assert_eq!(finite_acc(f64::NEG_INFINITY, f64::NAN), 0.0);
        assert_eq!(finite_acc(f64::NAN, f64::INFINITY), 0.0);
        assert!(finite_acc(f64::MAX, f64::MAX).is_finite());
        // 单项来源 val_num 已拒绝非有限串；这里验证与聚合叠加后的最终结果可被 JSON 序列化为数字。
        let total = finite_acc(finite_acc(0.0, 1.0e308), 1.0e308);
        let v = json!({ "reward": total });
        assert!(v["reward"].is_number(), "{v}");
        // 极小负数正常累加不触发溢出分支。
        assert_eq!(finite_acc(1.0e308, -1.0e308), 0.0);
    }

    // ---- v0.2.564：is_safe_campaign_id 对首尾空白做加性归一 ----
    #[test]
    fn v564_is_safe_campaign_id_trims_surrounding_whitespace() {
        // 手算：trim 后非空且每个字符 ∈ [A-Za-z0-9_-] → true。
        assert!(is_safe_campaign_id("  camp-1 "));
        assert!(is_safe_campaign_id("\tabc_DEF09\n"));
        assert!(is_safe_campaign_id("  a  "));
        // trim 后为空 → false。
        assert!(!is_safe_campaign_id("   "));
        assert!(!is_safe_campaign_id("\t\n"));
        // 内部空白 / 路径穿越 / 标点即使带外层空白仍拒绝。
        assert!(!is_safe_campaign_id("  ../admin  "));
        assert!(!is_safe_campaign_id(" a b "));
        assert!(!is_safe_campaign_id(" id?x=1 "));
        // 常规无空白输入结果不变。
        assert!(is_safe_campaign_id("x-y_z09"));
        assert!(!is_safe_campaign_id(""));
    }

    // ---- v0.2.585：v585_jitter_delay 抖动延迟（span 0 守卫 + 饱和加） ----
    #[test]
    fn v585_jitter_delay_matches_inline_and_guards_edges() {
        // 手算：220 + (450 % 200) = 220 + 50 = 270。
        assert_eq!(v585_jitter_delay(220, 200, 450), 270);
        // entropy < span 时余数即 entropy：220 + 0 = 220，220 + 199 = 419。
        assert_eq!(v585_jitter_delay(220, 200, 0), 220);
        assert_eq!(v585_jitter_delay(220, 200, 199), 419);
        // entropy == span 时余数 0，回到 min_ms。
        assert_eq!(v585_jitter_delay(220, 200, 200), 220);
        // span_ms == 0 按 1 取余：余数恒 0，结果就是 min_ms。
        assert_eq!(v585_jitter_delay(100, 0, 12_345), 100);
        // span_ms == 1 同样余数恒 0。
        assert_eq!(v585_jitter_delay(0, 1, 7), 0);
        // 极值：u64::MAX % 900 = (2^64-1) % 900 = 15，950 + 15 = 965 不溢出（与旧式逐位一致）。
        assert_eq!(v585_jitter_delay(950, 900, u64::MAX), 965);
        // min_ms 接近上限时饱和到 u64::MAX 而非溢出回绕：MAX + (900 % 900=0) = MAX。
        assert_eq!(v585_jitter_delay(u64::MAX, 900, 900), u64::MAX);
        // MAX + (5 % 3=2) 饱和到 u64::MAX。
        assert_eq!(v585_jitter_delay(u64::MAX, 3, 5), u64::MAX);
    }

    // ---- v0.2.634：豆包签到响应判定（业务码 / 已签到 / 正常） ----
    #[test]
    fn v634_doubao_checkin_verdict_reads_code_and_already_words() {
        let ok = json!({"status": 200, "body": {"code": 0, "msg": "ok"}});
        assert_eq!(v634_doubao_checkin_verdict(&ok).0, "success");
        let already = json!({"status": 200, "body": {"code": 0, "msg": "今日已签到"}});
        assert_eq!(v634_doubao_checkin_verdict(&already).0, "already");
        let bad = json!({"status": 200, "body": {"code": 1001, "msg": "未登录"}});
        assert_eq!(v634_doubao_checkin_verdict(&bad).0, "fail");
        let false_ok = json!({"status": 200, "body": {"success": false}});
        assert_eq!(v634_doubao_checkin_verdict(&false_ok).0, "fail");
    }

    // ---- v0.2.655：CodeArts campaign 过滤判定与原内联跳过量等价 + 布尔全量枚举 ----
    #[test]
    fn v655_codearts_campaign_considered_matches_inline_and_enumeration() {
        use super::v655_codearts_campaign_considered;
        // 状态样本（含空串、规范大写、大小写不符、带空白、非 ASCII 与非 ELIGIBLE 状态）。
        let stats = ["", "ELIGIBLE", "CLAIMABLE", "CLAIMED", "eligible", " ELIGIBLE ", "Eligible", "合规"];
        // 全量枚举：4 个布尔位 × 8 个状态，逐项与原内联跳过条件取反对照。
        for cstat in &stats {
            for &is_daily in &[false, true] {
                for &include_activities in &[false, true] {
                    for &claimable in &[false, true] {
                        let old_skip = cstat.is_empty()
                            || !(is_daily || (include_activities && claimable && *cstat == "ELIGIBLE"));
                        let new_skip = !v655_codearts_campaign_considered(
                            cstat,
                            is_daily,
                            include_activities,
                            claimable,
                        );
                        assert_eq!(new_skip, old_skip, "cstat={cstat:?}");
                    }
                }
            }
        }
        // 分支断言：空状态即便 is_daily 也为 false。
        assert!(!v655_codearts_campaign_considered("", true, true, true));
        // 日常任务：只要状态非空即纳入，与活动开关无关。
        assert!(v655_codearts_campaign_considered("CLAIMED", true, false, false));
        assert!(v655_codearts_campaign_considered("ELIGIBLE", true, false, false));
        // 非日常：需三条件齐备；任一缺失即跳过（阈值两侧逐项）。
        assert!(v655_codearts_campaign_considered("ELIGIBLE", false, true, true));
        assert!(!v655_codearts_campaign_considered("ELIGIBLE", false, true, false));
        assert!(!v655_codearts_campaign_considered("ELIGIBLE", false, false, true));
        assert!(!v655_codearts_campaign_considered("ELIGIBLE", false, false, false));
        // 状态非精确 ELIGIBLE（小写 / 带空白 / 其他状态 / 非 ASCII）均不纳入。
        assert!(!v655_codearts_campaign_considered("eligible", false, true, true));
        assert!(!v655_codearts_campaign_considered(" ELIGIBLE ", false, true, true));
        assert!(!v655_codearts_campaign_considered("CLAIMABLE", false, true, true));
        assert!(!v655_codearts_campaign_considered("合规", false, true, true));
        // 状态字符数核对（Chars 无 .len()，用 .chars().count()）。
        assert_eq!("ELIGIBLE".chars().count(), 8);
        assert_eq!("合".chars().count(), 1);
    }

    // ---- v0.2.678：豆包签到响应分类（成功/已签到/登录失效/风控/非 JSON/业务失败） ----
    #[test]
    fn v678_doubao_checkin_verdict_classifies_success_and_already() {
        for v in [
            json!({"status": 200, "body": {"code": 0, "msg": "ok"}}),
            json!({"status": 200, "body": {"code": 200, "msg": "success"}}),
            json!({"status": 200, "body": {"code": "0"}}),
            json!({"status": 200, "body": {"code": "200", "msg": "ok"}}),
            json!({"status": 200, "body": {"status_code": 0, "status_msg": ""}}),
            json!({"status": 200, "body": {"status_code": 200, "status_msg": ""}}),
            json!({"status": 200, "body": {"err_no": 0, "msg": "签到成功"}}),
            json!({"status": 200, "body": {"error_code": 0, "message": "成功"}}),
            json!({"status": 200, "body": {"success": true, "msg": "领取成功"}}),
            json!({"status": 200, "body": {"ok": true}}),
            json!({"status": 200, "body": {"msg": "签到成功"}}),
            json!({"status": 200, "body": {"code": 0, "data": {"reward": 1}}}),
            json!({"status": 200, "body": {"data": {"code": 0, "msg": "ok"}}}),
            json!({"code": 0, "msg": "ok"}),
            json!({"status": 200, "msg": "ok"}),
        ] {
            let (st, msg) = v634_doubao_checkin_verdict(&v);
            assert_eq!(st, "success", "v={v} msg={msg}");
            assert!(msg.chars().count() <= 160, "v={v} len={}", msg.chars().count());
        }
        for v in [
            json!({"status": 200, "body": {"code": 0, "msg": "今日已签到"}}),
            json!({"status": 200, "body": {"code": 0, "msg": "重复签到"}}),
            json!({"status": 200, "body": {"code": 0, "msg": "今日已签"}}),
            json!({"status": 200, "body": {"code": 0, "msg": "Already checked in"}}),
            json!({"status": 200, "body": {"code": 0, "msg": "signed today"}}),
            json!({"status": 200, "body": {"code": 0, "msg": "已领取"}}),
            json!({"status": 200, "body": {"code": 10002, "msg": "已签到"}}),
        ] {
            let (st, msg) = v634_doubao_checkin_verdict(&v);
            assert_eq!(st, "already", "v={v} msg={msg}");
        }
    }

    #[test]
    fn v678_doubao_checkin_verdict_rejects_failures_and_non_json() {
        for v in [
            json!({"status": 200, "body": {"code": 1001, "msg": "未登录"}}),
            json!({"status": 200, "body": {"code": 0, "msg": "请先登录"}}),
            json!({"status": 200, "body": {"code": 0, "msg": "登录已失效"}}),
            json!({"status": 200, "body": {"msg": "风控拦截"}}),
            json!({"status": 200, "body": {"code": 0, "msg": "需要验证码"}}),
            json!({"status": 200, "body": {"code": 0, "msg": "too many requests"}}),
            json!({"status": 200, "body": {"code": 0, "msg": "系统繁忙"}}),
            json!({"status": 200, "body": {"code": 500, "msg": "ok"}}),
            json!({"status": 200, "body": {"code": "1001", "msg": ""}}),
            json!({"status": 200, "body": {"status_code": 1}}),
            json!({"status": 200, "body": {"success": false}}),
            json!({"status": 200, "body": {"success": "false"}}),
            json!({"status": 200, "body": {"ok": false}}),
            json!({"status": 200, "body": {"error": "boom"}}),
            json!({"status": 200, "body": {"success": false, "msg": "今日已签到"}}),
            json!({"status": 401, "body": {"code": 0, "msg": "ok"}}),
            json!({"status": 403, "body": {"code": 0}}),
            json!({"status": 200, "body": {"raw": "<html>login page</html>"}}),
            json!({"status": 200, "body": {}}),
            json!({"status": 200, "body": {"foo": "bar"}}),
            json!({"status": 200, "body": "<html>not object</html>"}),
            json!({"status": 200, "body": {"data": {"code": 500}}}),
        ] {
            let (st, msg) = v634_doubao_checkin_verdict(&v);
            assert_eq!(st, "fail", "v={v} msg={msg}");
            assert!(!msg.is_empty(), "v={v}");
            assert!(msg.chars().count() <= 160, "v={v} len={}", msg.chars().count());
        }
        // 登录失效文案保留关键词供 needs_refresh 判定；敏感 Cookie/Token 不得回显。
        let leak = json!({
            "status": 200,
            "body": {"code": 1001, "msg": "登录失效 sessionid=SECRETSID123; sid_guard=SECRETGUARD456"}
        });
        let (st, msg) = v634_doubao_checkin_verdict(&leak);
        assert_eq!(st, "fail");
        assert!(msg.contains("登录失效"), "{msg}");
        assert!(!msg.contains("SECRETSID123"), "{msg}");
        assert!(!msg.contains("SECRETGUARD456"), "{msg}");
        // 长 HTML 错误页只保留裁剪后的摘要。
        let long = json!({"status": 200, "body": {"raw": format!("<html>{}</html>", "x".repeat(1000))}});
        let (st, msg) = v634_doubao_checkin_verdict(&long);
        assert_eq!(st, "fail");
        assert!(msg.chars().count() <= 160, "len={}", msg.chars().count());
    }

    #[test]
    fn v678_doubao_login_failure_detector_precise() {
        for s in [
            "HTTP 401",
            "未登录",
            "登录已失效",
            "豆包 Cookie 的 sessionid 为空",
            "sessionid 已过期",
            "响应不是 JSON: 请登录",
            "unauthorized",
        ] {
            assert!(doubao_is_login_failure_text(s), "s={s}");
        }
        for s in [
            "HTTP 500",
            "服务繁忙",
            "今日已签到",
            "sessionid=abc123",
            "code=4010",
            "风控拦截",
        ] {
            assert!(!doubao_is_login_failure_text(s), "s={s}");
        }
    }

    #[tokio::test]
    async fn v678_doubao_checkin_invalid_cookie_fails_with_needs_refresh_no_leak() {
        let client = Client::new();
        let cfg = CheckinActivitiesConfig::default();
        for (tok, needle) in [
            ("sessionid=", "sessionid"),
            ("sessionid=bad value", "空白"),
            ("sessionid=abc\u{0007}def", "控制字符"),
            ("sid_guard=only-guard", "缺少 sessionid"),
        ] {
            let acct = SubAccount {
                id: "doubao-1".into(),
                label: "豆包测试".into(),
                access_token: tok.into(),
                ..Default::default()
            };
            let r = run_account_checkin_and_activities(&client, "doubao", &acct, None, &cfg).await;
            assert_eq!(r.status, "fail", "tok={tok}");
            assert!(r.needs_refresh, "tok={tok} msg={}", r.message);
            assert!(!r.risk_control, "tok={tok} msg={}", r.message);
            assert!(r.message.contains(needle), "tok={tok} msg={}", r.message);
            assert!(!r.message.contains("bad value"), "tok={tok} msg={}", r.message);
            assert!(!r.message.contains("only-guard"), "tok={tok} msg={}", r.message);
            assert!(!r.message.contains('\u{0007}'), "tok={tok}");
        }
    }
}
