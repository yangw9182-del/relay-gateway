//! v0.2.656：第三方 provider 插件「可领取赠额时自动领取」后台调度（zcode 抢积分）。
//!
//! 背景：zcode 插件 `auth.checkin`（claimDaily）在 ZCode 放出赠额计划时直接领取并返回
//! `outcome = "claimed"`；未放出时返回 `inactive` / `ineligible` / `done` 并附 `until`
//! （约 30 分钟后复查），被限流时附更长的 `until`（插件内最长 6 小时）。旧版网关只在
//! 桌面端点「签到」按钮时才调用 `POST /api/providers/checkin`，不会自己复查；本模块
//! 每 60 秒巡检一次「已登录 + 已启用 + hasCheckin」的 provider，到期（`next_at <= now`）
//! 就调用 `ProviderHost::checkin`，把插件给的 `until` 换算成下一次复查时间。
//!
//! 默认开启：`GW_PROVIDER_CLAIM=0|false|off` 可关（忽略首尾空白与 ASCII 大小写）。
//! 无 provider 登录时每 tick 只读一个 `AtomicBool`，零子进程、零网络。
//! 状态存进程内存（与插件自己的 rateWait 一样，重启即清空，重启后先等 75 秒再首查）。
//!
//! v0.2.656：纯函数 `v656_provider_claim_default_on` / `v656_parse_until_secs` /
//! `v656_recheck_wait_secs` / `v656_keys_needing_claim`，全部有手算单测覆盖。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::app::Ctx;
use crate::relay::{api_error, bearer};

/// 巡检间隔（秒）。
const TICK_SECS: u64 = 60;
/// 启动后首次巡检前的等待（秒），不抢启动流量。
const FIRST_DELAY_SECS: u64 = 75;
/// 插件没给 `until`（或解析失败）时的默认复查间隔（秒）。
const DEFAULT_WAIT_SECS: u64 = 1800;
/// 两次复查之间的最短间隔（秒），防止 `until` 已过期时空转热循环。
const MIN_WAIT_SECS: u64 = 300;
/// 两次复查之间的最长间隔（秒），与插件限流上限 6 小时一致。
const MAX_WAIT_SECS: u64 = 21600;

/// v0.2.656：`GW_PROVIDER_CLAIM` 开关解析 —— 缺省开启；只有显式 `0` / `false` / `off`
/// （忽略首尾空白与 ASCII 大小写）才关闭，其余取值（含空串、`1`、`on`、`yes`）保持开启。
fn v656_provider_claim_default_on(raw: Option<&str>) -> bool {
    match raw {
        None => true,
        Some(v) => !matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "off"
        ),
    }
}

fn provider_claim_enabled() -> bool {
    v656_provider_claim_default_on(std::env::var("GW_PROVIDER_CLAIM").ok().as_deref())
}

/// v0.2.656：把插件返回的 `until`（RFC3339 字符串）解析成 Unix 秒。
/// 支持 `Z` 与 `+08:00` 等时区偏移以及小数秒（截断到秒）；空串 / 非法 / 1970 之前返回 None。
fn v656_parse_until_secs(raw: &str) -> Option<u64> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    let dt = chrono::DateTime::parse_from_rfc3339(t).ok()?;
    u64::try_from(dt.timestamp()).ok()
}

/// v0.2.656：下一次自动复查的等待秒数。
/// - `until` 可解析：取 `until - now`（饱和减法），再钳制到 [300, 21600]；
/// - `until` 缺失或不可解析：默认 1800 秒（在钳制区间内，原样返回）。
fn v656_recheck_wait_secs(until: Option<u64>, now: u64) -> u64 {
    let raw = match until {
        Some(u) => u.saturating_sub(now),
        None => DEFAULT_WAIT_SECS,
    };
    raw.clamp(MIN_WAIT_SECS, MAX_WAIT_SECS)
}

/// v0.2.656：从 `ProviderHost::view()` 的视图里挑出「已登录 + 已启用 + 支持签到」的 provider key。
/// 字段缺失或不是布尔 `true` 一律排除；空 key 跳过；顺序与视图一致。
fn v656_keys_needing_claim(view: &Value) -> Vec<String> {
    let Some(arr) = view.get("providers").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for p in arr {
        let has = p.get("hasCheckin").and_then(Value::as_bool) == Some(true);
        let enabled = p.get("enabled").and_then(Value::as_bool) == Some(true);
        let signed = p.get("signed_in").and_then(Value::as_bool) == Some(true);
        if !(has && enabled && signed) {
            continue;
        }
        if let Some(k) = p.get("key").and_then(Value::as_str) {
            if !k.is_empty() {
                out.push(k.to_string());
            }
        }
    }
    out
}

#[derive(Clone, Default)]
struct ClaimState {
    next_at: u64,
    last_run: u64,
    outcome: String,
    message: String,
}

fn claim_states() -> &'static Mutex<HashMap<String, ClaimState>> {
    static STATES: OnceLock<Mutex<HashMap<String, ClaimState>>> = OnceLock::new();
    STATES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 自动领取调度状态（给 `GET /api/providers/checkin/status` 与日志用）。
pub fn status_view() -> Value {
    let now = now_secs();
    let mut entries = Vec::new();
    if let Ok(g) = claim_states().lock() {
        let mut keys: Vec<&String> = g.keys().collect();
        keys.sort();
        for k in keys {
            if let Some(st) = g.get(k) {
                entries.push(json!({
                    "key": k.as_str(),
                    "next_at": st.next_at,
                    "due_in_secs": st.next_at.saturating_sub(now),
                    "last_run": st.last_run,
                    "outcome": st.outcome,
                    "message": st.message,
                }));
            }
        }
    }
    json!({
        "enabled": provider_claim_enabled(),
        "tick_secs": TICK_SECS,
        "first_delay_secs": FIRST_DELAY_SECS,
        "default_wait_secs": DEFAULT_WAIT_SECS,
        "min_wait_secs": MIN_WAIT_SECS,
        "max_wait_secs": MAX_WAIT_SECS,
        "now": now,
        "entries": entries,
    })
}

/// `GET /api/providers/checkin/status` —— 自动领取赠额调度状态（根密钥鉴权）。
pub async fn claim_status(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if !matches!(
        ctx.authorize_readonly(&bearer(&headers)),
        crate::keys::SubKeyAuth::Root
    ) {
        return api_error(StatusCode::UNAUTHORIZED, "auth", "invalid root api key");
    }
    Json(status_view()).into_response()
}

/// 执行一轮巡检：返回本轮真正调用插件的 key 数（0 表示无 provider 或全部未到期）。
pub async fn run_tick(ctx: &Ctx) -> usize {
    let ph = ctx.provider_host.clone();
    let keys = match tokio::task::spawn_blocking(move || v656_keys_needing_claim(&ph.view())).await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::debug!(error = %e, "provider 自动领取赠额：读取 provider 视图失败");
            return 0;
        }
    };
    let mut ran = 0usize;
    for key in keys {
        let now0 = now_secs();
        let due = match claim_states().lock() {
            Ok(g) => g.get(&key).map(|s| s.next_at <= now0).unwrap_or(true),
            Err(_) => true,
        };
        if !due {
            continue;
        }
        let ph2 = ctx.provider_host.clone();
        let k2 = key.clone();
        let res = tokio::task::spawn_blocking(move || ph2.checkin(&k2)).await;
        ran += 1;
        let now = now_secs();
        let (outcome, message, until) = match res {
            Ok(Ok(v)) => {
                let outcome = v
                    .get("outcome")
                    .and_then(Value::as_str)
                    .unwrap_or("failed")
                    .to_string();
                let message = v
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let until = v
                    .get("until")
                    .and_then(Value::as_str)
                    .and_then(v656_parse_until_secs);
                (outcome, message, until)
            }
            Ok(Err(e)) => ("failed".to_string(), e, None),
            Err(e) => ("failed".to_string(), format!("provider task failed: {e}"), None),
        };
        let wait = v656_recheck_wait_secs(until, now);
        let next_at = now.saturating_add(wait);
        if let Ok(mut g) = claim_states().lock() {
            g.insert(
                key.clone(),
                ClaimState {
                    next_at,
                    last_run: now,
                    outcome: outcome.clone(),
                    message: message.clone(),
                },
            );
        }
        if outcome == "claimed" {
            tracing::info!(provider = %key, message = %message, "provider 自动领取赠额成功");
        } else {
            tracing::info!(
                provider = %key,
                outcome = %outcome,
                wait_secs = wait,
                message = %message,
                "provider 自动领取赠额巡检"
            );
        }
    }
    ran
}

/// 启动自动领取赠额后台循环（启动后先等 75 秒，之后每 60 秒 tick 一次）。
///
/// 与 `spawn_sub_checkin_tick` 相同思路：`AtomicBool` 互斥避免上一轮插件调用慢时重叠执行；
/// 关闭开关或无 provider 登录时零网络调用。
pub fn spawn(ctx: Ctx) {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    tokio::spawn(async move {
        if !provider_claim_enabled() {
            tracing::info!("provider 自动领取赠额：GW_PROVIDER_CLAIM 已关闭");
            return;
        }
        tokio::time::sleep(Duration::from_secs(FIRST_DELAY_SECS)).await;
        let mut tick = tokio::time::interval(Duration::from_secs(TICK_SECS));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            if !ctx.provider_host.has_login() {
                continue;
            }
            if RUNNING
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                continue;
            }
            let ran = run_tick(&ctx).await;
            RUNNING.store(false, Ordering::SeqCst);
            if ran > 0 {
                tracing::debug!(ran, "provider 自动领取赠额 tick 完成");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v656_provider_claim_default_on_branches() {
        // 缺省（未设环境变量）开启；只有显式 0 / false / off 关闭。
        assert!(v656_provider_claim_default_on(None));
        assert!(!v656_provider_claim_default_on(Some("0")));
        assert!(!v656_provider_claim_default_on(Some("false")));
        assert!(!v656_provider_claim_default_on(Some("off")));
        assert!(!v656_provider_claim_default_on(Some(" 0 ")));
        assert!(!v656_provider_claim_default_on(Some("\tOFF\n")));
        assert!(!v656_provider_claim_default_on(Some("FaLsE")));
        // 其余取值保持开启（含空串、空白、1、on、yes、未知值）。
        assert!(v656_provider_claim_default_on(Some("")));
        assert!(v656_provider_claim_default_on(Some("   ")));
        assert!(v656_provider_claim_default_on(Some("1")));
        assert!(v656_provider_claim_default_on(Some(" on ")));
        assert!(v656_provider_claim_default_on(Some("TRUE")));
        assert!(v656_provider_claim_default_on(Some("yes")));
        assert!(v656_provider_claim_default_on(Some("2")));
        // 全角数字不是 ASCII '0'，保持开启。
        assert!(v656_provider_claim_default_on(Some("\u{ff10}")));
    }

    #[test]
    fn v656_parse_until_secs_branches() {
        // Python 实算：2027-01-01T09:04:46Z = 1798794286；小数秒截断到秒。
        assert_eq!(v656_parse_until_secs("2027-01-01T09:04:46.709Z"), Some(1798794286));
        assert_eq!(v656_parse_until_secs("2027-01-01T09:04:46Z"), Some(1798794286));
        assert_eq!(v656_parse_until_secs(" 2027-01-01T09:04:46.709Z "), Some(1798794286));
        // 同一时刻的 +08:00 写法（17:04:46+08:00）。
        assert_eq!(v656_parse_until_secs("2027-01-01T17:04:46+08:00"), Some(1798794286));
        assert_eq!(v656_parse_until_secs("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(v656_parse_until_secs("2100-03-01T00:00:00Z"), Some(4107542400));
        // 1970 之前 / 空串 / 非法 / 越界月份一律 None。
        assert_eq!(v656_parse_until_secs("1969-12-31T23:59:59Z"), None);
        assert_eq!(v656_parse_until_secs(""), None);
        assert_eq!(v656_parse_until_secs("   "), None);
        assert_eq!(v656_parse_until_secs("not-a-date"), None);
        assert_eq!(v656_parse_until_secs("2027-13-01T00:00:00Z"), None);
    }

    #[test]
    fn v656_recheck_wait_secs_branches() {
        // 缺省 1800 秒（30 分钟），与 now 无关。
        assert_eq!(v656_recheck_wait_secs(None, 0), 1800);
        assert_eq!(v656_recheck_wait_secs(None, 1798794286), 1800);
        // 正常的 until = now + 1800 → 1800。
        assert_eq!(v656_recheck_wait_secs(Some(1_000_000 + 1800), 1_000_000), 1800);
        // 上限 21600（6 小时）：恰好等于原样，超出钳到 21600。
        assert_eq!(v656_recheck_wait_secs(Some(1_000_000 + 21599), 1_000_000), 21599);
        assert_eq!(v656_recheck_wait_secs(Some(1_000_000 + 21600), 1_000_000), 21600);
        assert_eq!(v656_recheck_wait_secs(Some(1_000_000 + 21601), 1_000_000), 21600);
        // 下限 300（5 分钟）：until 已过期 / 恰好等于 now / 早于 now 都抬到 300。
        assert_eq!(v656_recheck_wait_secs(Some(1_000_000), 1_000_000), 300);
        assert_eq!(v656_recheck_wait_secs(Some(1_000_000 - 5), 1_000_000), 300);
        assert_eq!(v656_recheck_wait_secs(Some(0), 1_000_000), 300);
        assert_eq!(v656_recheck_wait_secs(Some(0), 0), 300);
        // 饱和：until 极大、now 极小不溢出，钳到 21600。
        assert_eq!(v656_recheck_wait_secs(Some(u64::MAX), 5), 21600);
        assert_eq!(v656_recheck_wait_secs(Some(u64::MAX), 0), 21600);
        // 真实样本：until 1798794286，now 1798792486（差 1800）→ 1800。
        assert_eq!(v656_recheck_wait_secs(Some(1798794286), 1798792486), 1800);
    }

    #[test]
    fn v656_keys_needing_claim_filters_view() {
        let view = json!({
            "ok": true,
            "providers": [
                {"key": "@magpie-community/opencode-zcode-auth|zcode", "hasCheckin": true, "enabled": true, "signed_in": true},
                {"key": "@magpie-community/opencode-copilot-auth|github-copilot", "hasCheckin": false, "enabled": true, "signed_in": true},
                {"key": "a|disabled", "hasCheckin": true, "enabled": false, "signed_in": true},
                {"key": "a|signedout", "hasCheckin": true, "enabled": true, "signed_in": false},
                {"key": "a|missing", "enabled": true, "signed_in": true},
                {"key": "a|stringbool", "hasCheckin": "true", "enabled": true, "signed_in": true},
                {"key": "", "hasCheckin": true, "enabled": true, "signed_in": true},
                {"key": "pkg|second", "hasCheckin": true, "enabled": true, "signed_in": true, "extra": 1}
            ]
        });
        let got = v656_keys_needing_claim(&view);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], "@magpie-community/opencode-zcode-auth|zcode");
        assert_eq!(got[1], "pkg|second");
        // 形状异常回落空清单。
        assert!(v656_keys_needing_claim(&json!({})).is_empty());
        assert!(v656_keys_needing_claim(&json!({"providers": []})).is_empty());
        assert!(v656_keys_needing_claim(&json!({"providers": 5})).is_empty());
        assert!(v656_keys_needing_claim(&json!({"providers": [null, 1, "x"]})).is_empty());
    }
}
