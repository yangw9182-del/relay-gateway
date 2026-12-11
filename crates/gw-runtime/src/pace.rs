//! 账号级节流（`next_ok_at`）与共享池发车槽。
//!
//! 这一层与 `state` 里的冷却语义**故意分开**：
//!
//! - 冷却（`cool_until` / `rate_until`）表示"这个号现在坏了，别用"；
//! - 节流（`next_ok_at`）表示"这个号还是好的，但刚发过车，再等一会儿更划算"。
//!
//! 两者的区别在生产网关的实测里非常关键。商汤每个账号是**独立的分钟级
//! tpm/rpm 桶**，一条 150k~250k 字符的 prompt 会吃掉大半个桶，所以真正的
//! 约束是"每个号多久能再发一次"，而不是"这个号是不是挂了"。
//!
//! 实测 429 后重撞的成功率（16 个账号的真实采样）：
//!
//! | 间隔 | 成功率 |
//! |------|--------|
//! | ≤0.3s | 4.2% |
//! | 1~2s | 0.9% |
//! | 2~4s | 1.9% |
//! | **3~4s** | **41~45%** |
//! | 8~15s | 13.1% |
//! | 15~30s | 21.0% |
//!
//! 旧逻辑"429 只冷 2 秒、0.05 秒换号"的结果是：一个请求在 2~5 秒内把 16 个
//! 账号全刷一遍，主力成功率只有 6%。改成 3 秒节流后，请求会**在同一个号上
//! 等够时间再重试**，而不是把整池号烧掉。
//!
//! 共享池（`pool_shared`）是另一回事：实测同时并发 16 个号只有 1 个成功、
//! 间隔 1s 顺序发是 4 个、换 6 个出口 IP 命中 0 个 —— **换号换 IP 都不能扩容，
//! 池子总量是固定的**。所以对共享池节流的是**组**（发车槽），不是账号。

use std::collections::HashMap;

use parking_lot::Mutex;
use serde_json::Value;

/// 一次成功发车后，同一个账号下一次可发车的最短间隔。
pub const ACCT_PACE_GAP_MS: u64 = 3_000;
/// 429 后该账号的静默时长（与 `ttl::RATE_QUIET` 的"排到队尾"配合使用）。
pub const ACCT_PACE_429_MS: u64 = 15_000;
/// 账号级静默上限，防止一个号被无限期挂住。
pub const ACCT_PACE_MAX_MS: u64 = 30_000;

/// 共享池发车槽：健康时的槽宽。
pub const POOL_SLOT_MIN_MS: u64 = 80;
/// 共享池发车槽：最近有 429 时的槽宽（放慢，但不要慢到把延迟全睡掉）。
pub const POOL_SLOT_MAX_MS: u64 = 300;
/// 共享池一次成功后的额外让位（慢降快升，不清零）。
pub const POOL_OK_GAP_MS: u64 = 250;
/// 共享池空闲这么久就把积压的槽位清零。
pub const POOL_IDLE_RESET_MS: u64 = 8_000;
/// 单次选号最多让上层等多久（与生产网关 `PACE_MAX_WAIT` 一致）。
pub const MAX_WAIT_MS: u64 = 8_000;

/// 键上限，超过就清理已经过期的条目（节流表只对开启 `pace_acct` 的组建表）。
const MAX_ENTRIES: usize = 20_000;

#[derive(Clone, Copy, Default)]
struct PaceEntry {
    next_ok_ms: u64,
    /// 连续 429 次数，用于指数退避与面板解释
    n: u32,
}

#[derive(Clone, Copy, Default)]
struct GateEntry {
    /// 下一个可用槽位
    until_ms: u64,
    /// 积压发车数
    n: u32,
    last_ms: u64,
}

static PACE: Mutex<Option<HashMap<(String, String), PaceEntry>>> = Mutex::new(None);
static GATE: Mutex<Option<HashMap<String, GateEntry>>> = Mutex::new(None);

fn with_pace<T>(f: impl FnOnce(&mut HashMap<(String, String), PaceEntry>) -> T) -> T {
    let mut g = PACE.lock();
    let m = g.get_or_insert_with(HashMap::new);
    f(m)
}

fn with_gate<T>(f: impl FnOnce(&mut HashMap<String, GateEntry>) -> T) -> T {
    let mut g = GATE.lock();
    let m = g.get_or_insert_with(HashMap::new);
    f(m)
}

fn prune_pace(m: &mut HashMap<(String, String), PaceEntry>, now: u64) {
    if m.len() > MAX_ENTRIES {
        m.retain(|_, e| e.next_ok_ms > now);
    }
}

/// 该账号还要等多久才能发车（毫秒，0 = 立即可发）。
pub fn acct_wait(gid: &str, acct: &str, now: u64) -> u64 {
    with_pace(|m| {
        m.get(&(gid.to_string(), acct.to_string()))
            .map(|e| e.next_ok_ms.saturating_sub(now))
            .unwrap_or(0)
    })
}

/// 登记一次发车（在请求真正发出**之前**调，因为流式请求可能跑 60 秒）。
pub fn note_pick(gid: &str, acct: &str, now: u64) {
    with_pace(|m| {
        prune_pace(m, now);
        let e = m
            .entry((gid.to_string(), acct.to_string()))
            .or_default();
        e.next_ok_ms = e.next_ok_ms.max(now + ACCT_PACE_GAP_MS);
    });
}

/// 记一次 429：用 `=` 而不是 `max`，否则 3 秒的锁会把更短的静默"压"回去。
pub fn note_rate(gid: &str, acct: &str, now: u64, pool_level: bool) {
    with_pace(|m| {
        prune_pace(m, now);
        let e = m
            .entry((gid.to_string(), acct.to_string()))
            .or_default();
        e.n = e.n.saturating_add(1);
        // 指数退避：15s → 24s → 30s（封顶），池级 429 用更短的 0.4s 档，
        // 因为共享池的瓶颈在组而不在号，把号按住只会制造长尾。
        let ms = if pool_level {
            400
        } else {
            let exp = 1.6f64.powi(e.n.saturating_sub(1).min(3) as i32);
            ((ACCT_PACE_429_MS as f64) * exp).min(ACCT_PACE_MAX_MS as f64) as u64
        };
        e.next_ok_ms = now + ms;
    });
}

/// 记一次成功：重置退避，并从此刻起重新计 3 秒间隔。
pub fn note_ok(gid: &str, acct: &str, now: u64) {
    with_pace(|m| {
        let e = m
            .entry((gid.to_string(), acct.to_string()))
            .or_default();
        e.n = 0;
        e.next_ok_ms = now + ACCT_PACE_GAP_MS;
    });
}

/// 共享池当前还要等多久才能发车（毫秒，只读）。
pub fn gate_wait(gid: &str, now: u64) -> u64 {
    with_gate(|m| {
        m.get(gid)
            .map(|e| e.until_ms.saturating_sub(now))
            .unwrap_or(0)
    })
}

/// 原子预约一个发车槽，返回需要等待的毫秒数。
///
/// 槽宽随积压增长：空闲用 80ms，有积压用 300ms；同时最多积压
/// `POOL_SLOT_MAX_MS` 这么久，超出的请求立刻放行（宁可撞一下也不要睡死）。
pub fn reserve(gid: &str, now: u64) -> u64 {
    with_gate(|m| {
        let e = m.entry(gid.to_string()).or_default();
        if e.last_ms == 0 || now.saturating_sub(e.last_ms) > POOL_IDLE_RESET_MS {
            e.n = 0;
        }
        // 槽宽只在真的有积压时才放大：1~3 辆用 80ms（允许突发），
        // 积压到 4 辆以上放慢到 300ms（说明可能在撞 429）。
        let w = if e.n >= 4 {
            POOL_SLOT_MAX_MS
        } else {
            POOL_SLOT_MIN_MS
        };
        let slot = e.until_ms.max(now);
        let wait = slot.saturating_sub(now);
        e.last_ms = now;
        if wait > POOL_SLOT_MAX_MS {
            e.until_ms = now + POOL_SLOT_MAX_MS;
            POOL_SLOT_MAX_MS
        } else {
            e.until_ms = slot + w;
            e.n = e.n.saturating_add(1);
            wait
        }
    })
}

/// 共享池一次成功后让出一点位置（慢降快升，不清零）。
pub fn gate_ok(gid: &str, now: u64) {
    with_gate(|m| {
        if let Some(e) = m.get_mut(gid) {
            e.n = e.n.saturating_sub(1);
            e.until_ms = e.until_ms.max(now + POOL_OK_GAP_MS);
            e.last_ms = now;
        }
    });
}

/// 读组开关：`extra["pace_acct"]` / `extra["pool_shared"]`，缺省 false。
pub fn flag(extra: &serde_json::Map<String, Value>, key: &str) -> bool {
    extra.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// 读组级并发上限：`extra["max_inflight"]`（账号级）与 `extra["max_group_inflight"]`。
///
/// 返回 `(账号级上限, 组级上限)`，0 表示不限制。
pub fn inflight_caps(extra: &serde_json::Map<String, Value>) -> (u32, u32) {
    let acct = extra
        .get("max_inflight")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(64) as u32;
    let group = extra
        .get("max_group_inflight")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(4096) as u32;
    (acct, group)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_pick_sets_gap_and_wait_decays() {
        let now = 1_000_000;
        note_pick("t_gap", "a1", now);
        assert_eq!(acct_wait("t_gap", "a1", now), ACCT_PACE_GAP_MS);
        assert_eq!(
            acct_wait("t_gap", "a1", now + ACCT_PACE_GAP_MS),
            0,
            "到点即放行"
        );
    }

    #[test]
    fn note_rate_backs_off_then_resets_on_ok() {
        let now = 2_000_000;
        note_rate("t_rate", "a1", now, false);
        let w1 = acct_wait("t_rate", "a1", now);
        assert!(w1 >= ACCT_PACE_429_MS && w1 <= ACCT_PACE_MAX_MS);
        note_rate("t_rate", "a1", now, false);
        let w2 = acct_wait("t_rate", "a1", now);
        assert!(w2 > w1, "连续 429 应当退避更久：{w2} > {w1}");
        assert!(w2 <= ACCT_PACE_MAX_MS, "退避要有上限");
        note_ok("t_rate", "a1", now);
        assert_eq!(acct_wait("t_rate", "a1", now), ACCT_PACE_GAP_MS);
        // 成功后再 429 应当回到第一档，而不是接着上次的指数。
        note_rate("t_rate", "a1", now, false);
        assert_eq!(acct_wait("t_rate", "a1", now), ACCT_PACE_429_MS);
    }

    #[test]
    fn pool_gate_slots_are_short_and_capped() {
        let now = 3_000_000;
        let w0 = reserve("t_pool", now);
        assert_eq!(w0, 0, "空池第一辆直接放行");
        let w1 = reserve("t_pool", now);
        assert_eq!(w1, POOL_SLOT_MIN_MS, "第二辆等一个基础槽");
        // 猛冲 40 次，必须被封在 POOL_SLOT_MAX_MS 以内，不能睡死。
        let mut max_seen = 0;
        for i in 1..40 {
            max_seen = max_seen.max(reserve("t_pool", now + i));
        }
        assert!(max_seen <= POOL_SLOT_MAX_MS, "积压不能突破上限：{max_seen}");
        gate_ok("t_pool", now + 100);
        assert_eq!(gate_wait("t_pool", now + 100), POOL_OK_GAP_MS);
    }

    #[test]
    fn idle_pool_resets_backlog() {
        let now = 4_000_000;
        for i in 0..5 {
            reserve("t_idle", now + i);
        }
        // 空闲超过 8 秒后积压清零，下一辆回到基础槽宽（应等 0，而非 300）。
        let later = now + POOL_IDLE_RESET_MS + 10;
        assert_eq!(reserve("t_idle", later), 0, "积压清零后的第一辆直接放行");
        assert_eq!(reserve("t_idle", later), POOL_SLOT_MIN_MS);
    }

    #[test]
    fn inflight_caps_parse_and_clamp() {
        let mut m = serde_json::Map::new();
        assert_eq!(inflight_caps(&m), (0, 0));
        m.insert("max_inflight".into(), serde_json::json!(3));
        m.insert("max_group_inflight".into(), serde_json::json!(9999));
        assert_eq!(inflight_caps(&m), (3, 4096));
    }
}
