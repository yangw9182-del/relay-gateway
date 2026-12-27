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
use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::Mutex;
use serde_json::Value;

/// 一次成功发车后，同一个账号下一次可发车的最短间隔。
pub const ACCT_PACE_GAP_MS: u64 = 3_000;
/// 429 后该账号的静默时长（与 `ttl::RATE_QUIET` 的"排到队尾"配合使用）。
pub const ACCT_PACE_429_MS: u64 = 15_000;
/// 账号级静默上限，防止一个号被无限期挂住。
pub const ACCT_PACE_MAX_MS: u64 = 30_000;

/// 共享池发车槽：没有 429 时的基础槽宽（对齐 8787 `POOL_SHARED_SLOT_MIN` 0.06s）。
pub const POOL_SLOT_MIN_MS: u64 = 60;
/// 共享池发车槽：连续 429 时的槽宽上限（对齐 8787 `POOL_SHARED_SLOT_MAX` 0.12s）。
pub const POOL_SLOT_MAX_MS: u64 = 120;
/// 共享池一次成功后的额外让位（对齐 8787 `Z129_POOL_OK_RELEASE` 0.04s）。
pub const POOL_OK_GAP_MS: u64 = 40;
/// RTT 自适应槽宽：单次往返耗时 × 0.004，夹在 [3ms, 10ms]（对齐 8787 P2-Z50）。
pub const POOL_SLOT_W_RTT_FLOOR_MS: f64 = 3.0;
pub const POOL_SLOT_W_RTT_CEIL_MS: f64 = 10.0;
/// 冷启动（还没有成功 RTT 样本）按 15ms 计（8787 `POOL_SHARED_SLOT_RTT_CAP`）。
pub const POOL_SLOT_RTT_COLD_MS: f64 = 15.0;
/// 连续 429 惩罚倍率后的槽宽夹在 [4ms, 24ms]（8787 `pool_gate_reserve`）。
pub const POOL_SLOT_W_FLOOR_MS: f64 = 4.0;
pub const POOL_SLOT_W_CEIL_MS: f64 = 24.0;
/// 排到这么久就视为队尾：直接告知等待时长但不再往后占槽，避免雪崩（8787 `POOL_SHARED_TAIL_WAIT`）。
pub const POOL_TAIL_WAIT_MS: u64 = 6_000;
/// 共享池池级 429 反馈：组闸门指数退避 1.1s × 1.2^(n-1)，封顶 2.2s，再加 0..120ms 抖动。
pub const POOL_429_GAP_BASE_MS: f64 = 1_100.0;
pub const POOL_429_GAP_ESC: f64 = 1.2;
pub const POOL_429_GAP_MAX_MS: f64 = 2_200.0;
pub const POOL_429_JITTER_MS: u64 = 120;
/// 组闸门连续 429 计数 n 每秒衰减 0.3（8787 `POOL_SHARED_DECAY`）。
pub const POOL_DECAY_PER_SEC: f64 = 0.3;
/// 最近成功 RTT 样本数。
const POOL_OK_SAMPLES: usize = 8;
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

#[derive(Clone, Default)]
struct GateEntry {
    /// 下一个可用槽位
    until_ms: u64,
    /// 连续池级 429 计数（成功清零，随时间衰减）
    n: f64,
    /// n 最近一次变化的时刻（衰减基准）
    nt_ms: u64,
    last_ms: u64,
    /// 最近成功请求的耗时样本（毫秒），用于 RTT 自适应槽宽
    ok_dts: Vec<u64>,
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
        let e = m.entry((gid.to_string(), acct.to_string())).or_default();
        // v0.2.505：now 接近 u64::MAX 时相加饱和，不在 debug 下 panic、也不回绕成过去时刻。
        e.next_ok_ms = e.next_ok_ms.max(now.saturating_add(ACCT_PACE_GAP_MS));
    });
}

/// 记一次 429：用 `=` 而不是 `max`，否则 3 秒的锁会把更短的静默"压"回去。
pub fn note_rate(gid: &str, acct: &str, now: u64, pool_level: bool) {
    with_pace(|m| {
        prune_pace(m, now);
        let e = m.entry((gid.to_string(), acct.to_string())).or_default();
        e.n = e.n.saturating_add(1);
        // 指数退避：15s → 24s → 30s（封顶），池级 429 用更短的 0.4s 档，
        // 因为共享池的瓶颈在组而不在号，把号按住只会制造长尾。
        let ms = if pool_level {
            400
        } else {
            let exp = 1.6f64.powi(e.n.saturating_sub(1).min(3) as i32);
            ((ACCT_PACE_429_MS as f64) * exp).min(ACCT_PACE_MAX_MS as f64) as u64
        };
        e.next_ok_ms = now.saturating_add(ms);
    });
    if pool_level {
        // 共享池池级 429：整组一个池子被打穿，同步推高组闸门（8787 z129_pool_feedback）。
        gate_rate(gid, now);
    }
}

fn note_ok_in(m: &mut HashMap<(String, String), PaceEntry>, gid: &str, acct: &str, now: u64) {
    // v0.2.507：与 note_pick / note_rate 一致，写前先按上限清理过期条目，
    // 否则只走成功路径的 PACE 表可超过 MAX_ENTRIES 无界增长。
    prune_pace(m, now);
    let e = m.entry((gid.to_string(), acct.to_string())).or_default();
    e.n = 0;
    e.next_ok_ms = now.saturating_add(ACCT_PACE_GAP_MS);
}

/// 记一次成功：重置退避，并从此刻起重新计 3 秒间隔。
pub fn note_ok(gid: &str, acct: &str, now: u64) {
    with_pace(|m| note_ok_in(m, gid, acct, now));
}

/// 共享池当前还要等多久才能发车（毫秒，只读）。
pub fn gate_wait(gid: &str, now: u64) -> u64 {
    with_gate(|m| {
        m.get(gid)
            .map(|e| e.until_ms.saturating_sub(now))
            .unwrap_or(0)
    })
}

/// 抖动：0..=120ms（无 rand 依赖的 splitmix64 低位）。
fn jitter_ms() -> u64 {
    static JIT: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let mut x = JIT.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x % (POOL_429_JITTER_MS + 1)
}

fn median_rtt(ok: &[u64]) -> f64 {
    if ok.is_empty() {
        return POOL_SLOT_RTT_COLD_MS;
    }
    let mut v = ok.to_vec();
    v.sort_unstable();
    let m = v.len() / 2;
    if v.len() % 2 == 0 {
        // v0.2.505：两个超大 RTT 直接相加会 u64 溢出（debug panic / release 回绕成小值），
        // 先各自转 f64 再取均值。
        v[m - 1] as f64 / 2.0 + v[m] as f64 / 2.0
    } else {
        v[m] as f64
    }
}

/// 原子预约一个发车槽，返回需要等待的毫秒数。
///
/// 对齐 8787 `pool_gate_reserve`（P2-Z9/Z50/Z55 实测）：
/// - 连续 429 计数 `n` 每秒衰减 0.3；成功清零；
/// - 槽宽按最近成功 RTT 中位数自适应：`clamp(rtt × 0.004, 3ms, 10ms)`，
///   再乘 429 惩罚 `1 + 2×min(1, n/4)`，夹在 [4ms, 24ms] 且不超过 `POOL_SLOT_MAX_MS`；
/// - 队尾（等待 ≥ `POOL_TAIL_WAIT_MS`）只返回等待时长，不再往后推进 `until`，
///   避免一批并发最后几笔被反复踢出本组形成雪崩。
pub fn reserve(gid: &str, now: u64) -> u64 {
    with_gate(|m| {
        let e = m.entry(gid.to_string()).or_default();
        if e.nt_ms == 0 {
            e.nt_ms = now;
        }
        if now > e.nt_ms {
            let dec = (now - e.nt_ms) as f64 / 1000.0 * POOL_DECAY_PER_SEC;
            if dec > 0.0 {
                e.n = (e.n - dec).max(0.0);
                e.nt_ms = now;
            }
        }
        let rtt = median_rtt(&e.ok_dts);
        let w_rtt = (rtt * 0.004).clamp(POOL_SLOT_W_RTT_FLOOR_MS, POOL_SLOT_W_RTT_CEIL_MS);
        let pen = 1.0 + 2.0 * (e.n / 4.0).min(1.0);
        let w = (w_rtt * pen)
            .clamp(POOL_SLOT_W_FLOOR_MS, POOL_SLOT_W_CEIL_MS)
            .min(POOL_SLOT_MAX_MS as f64);
        let slot = e.until_ms.max(now);
        let wait = slot.saturating_sub(now);
        e.last_ms = now;
        if wait >= POOL_TAIL_WAIT_MS {
            return wait;
        }
        e.until_ms = slot.saturating_add(w.round() as u64);
        e.nt_ms = now;
        wait
    })
}

/// 共享池一次成功：清零连续 429 计数并把闸门至少再哑 `POOL_OK_GAP_MS`（不清空 `until`）。
pub fn gate_ok(gid: &str, now: u64) {
    gate_ok_ms(gid, now, 0);
}

/// 共享池一次成功并带回本次耗时（毫秒，0 = 未知）：记录 RTT 样本供槽宽自适应。
pub fn gate_ok_ms(gid: &str, now: u64, rtt_ms: u64) {
    with_gate(|m| {
        if let Some(e) = m.get_mut(gid) {
            e.n = 0.0;
            e.nt_ms = now;
            if rtt_ms > 0 {
                e.ok_dts.push(rtt_ms);
                if e.ok_dts.len() > POOL_OK_SAMPLES {
                    e.ok_dts.remove(0);
                }
            }
            e.until_ms = e.until_ms.max(now.saturating_add(POOL_OK_GAP_MS));
            e.last_ms = now;
        }
    });
}

/// 共享池池级 429 反馈（8787 `z129_pool_feedback` pool 档）：n 加一（封顶 8），
/// 组闸门至少再等 `min(2200, 1100×1.2^(n-1)) + 0..120ms 抖动`。
pub fn gate_rate(gid: &str, now: u64) {
    with_gate(|m| {
        let e = m.entry(gid.to_string()).or_default();
        e.n = (e.n + 1.0).min(8.0);
        let exp = POOL_429_GAP_ESC.powi(((e.n as i32) - 1).clamp(0, 6));
        let gap = (POOL_429_GAP_BASE_MS * exp).min(POOL_429_GAP_MAX_MS);
        let until = now
            .saturating_add(gap.round() as u64)
            .saturating_add(jitter_ms());
        e.until_ms = e.until_ms.max(until);
        e.nt_ms = now;
        e.last_ms = now;
    });
}

/// 读组开关：`extra["pace_acct"]` / `extra["pool_shared"]`，缺省 false。
pub fn flag(extra: &serde_json::Map<String, Value>, key: &str) -> bool {
    extra.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// 读组级并发上限：`extra["max_inflight"]`（账号级）与 `extra["max_group_inflight"]`。
///
/// 返回 `(账号级上限, 组级上限)`，0 表示不限制。
fn cap_u32(extra: &serde_json::Map<String, Value>, key: &str, max: u64) -> u32 {
    // v0.2.558：除非负整数外也接受整值浮点（1.0 / 8e0，旧写法 as_u64 为 None 会静默落回
    // 0=不限制）；负数、小数、NaN/Inf 与字符串仍按不限制处理，取值统一夹紧到 max。
    match extra.get(key) {
        Some(Value::Number(n)) => n
            .as_u64()
            .or_else(|| {
                n.as_f64()
                    .filter(|f| f.is_finite() && *f >= 0.0 && f.fract() == 0.0)
                    .map(|f| f.min(max as f64) as u64)
            })
            .unwrap_or(0)
            .min(max) as u32,
        _ => 0,
    }
}

pub fn inflight_caps(extra: &serde_json::Map<String, Value>) -> (u32, u32) {
    let acct = cap_u32(extra, "max_inflight", 64);
    let group = cap_u32(extra, "max_group_inflight", 4096);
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
        assert_eq!(w1, POOL_SLOT_W_FLOOR_MS as u64, "第二辆等一个基础槽（冷启动 RTT → 4ms 下限）");
        // 连续预约 24 次，单次等待必须保持很短（每笔槽宽 4ms），不会睡死。
        let mut max_seen = 0;
        for i in 1..25 {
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
        // 8787 语义：计数 n 只在 429 时累加并随时间衰减；连续发车只会推 `until`，
        // 空闲 10 秒后槽位自然到期（`until <= now`），队首回到 wait 0、第二辆回 4ms 下限。
        let later = now + 10_000;
        assert_eq!(reserve("t_idle", later), 0, "积压自然过期后的第一辆直接放行");
        assert_eq!(reserve("t_idle", later), POOL_SLOT_W_FLOOR_MS as u64);
    }

    #[test]
    fn pool_gate_rtt_adaptive_slots() {
        let now = 3_500_000u64;
        let g = "t_496_rtt";
        assert_eq!(reserve(g, now), 0);
        // 记一个 2000ms 的成功 RTT：w_rtt = clamp(2000×0.004=8, 3, 10) = 8ms，n=0 → pen=1 → 8ms。
        gate_ok_ms(g, now, 2000);
        assert_eq!(gate_wait(g, now), POOL_OK_GAP_MS);
        // 此时 until=now+40（OK 让位）：预约等 40ms，并把 until 推进 8ms → now+48。
        assert_eq!(reserve(g, now), 40);
        assert_eq!(reserve(g, now), 48);
        // 两次池级 429 把 n 推到 2；5 秒后 n 衰减到 0.5 → pen = 1+2×0.125 = 1.25 → 槽宽 10ms。
        let g2 = "t_496_rtt_pen";
        assert_eq!(reserve(g2, now), 0);
        gate_ok_ms(g2, now, 2000);
        gate_rate(g2, now);
        gate_rate(g2, now);
        let t2 = now + 5_000;
        assert_eq!(gate_wait(g2, t2), 0, "退避窗口已过");
        assert_eq!(reserve(g2, t2), 0);
        assert_eq!(reserve(g2, t2), 10);
        assert_eq!(reserve(g2, t2), 20);
    }

    #[test]
    fn pool_gate_tail_wait_does_not_advance() {
        let now = 3_600_000u64;
        let g = "t_496_tail";
        with_gate(|m| {
            m.insert(
                g.to_string(),
                GateEntry {
                    until_ms: now + 6_500,
                    ..Default::default()
                },
            );
        });
        assert_eq!(reserve(g, now), 6_500, "队尾直接告知等待时长");
        with_gate(|m| {
            assert_eq!(m.get(g).unwrap().until_ms, now + 6_500, "队尾不再推进 until");
        });
    }

    #[test]
    fn pool_429_backoff_feedback() {
        let now = 3_700_000u64;
        let g = "t_496_fb";
        // 池级 429：n=1 → gap=1100 + jitter(0..120)。
        note_rate(g, "a", now, true);
        let w1 = gate_wait(g, now);
        assert!(w1 >= 1100 && w1 <= 1220, "w1={w1}");
        // 再 429：n=2 → gap=1320 + jitter。
        note_rate(g, "a", now, true);
        let w2 = gate_wait(g, now);
        assert!(w2 >= 1320 && w2 <= 1440, "w2={w2}");
        // 连续 429 封顶 n=8 → gap ≤ 2200 + 120。
        for _ in 0..10 {
            note_rate(g, "a", now, true);
        }
        let wmax = gate_wait(g, now);
        assert!(wmax <= 2200 + 120, "wmax={wmax}");
        {
            let mut nv = 0.0;
            with_gate(|m| {
                nv = m.get(g).unwrap().n;
            });
            assert!((nv - 8.0).abs() < 1e-9, "n 封顶 8: {nv}");
        }
        // 成功清零 n；衰减：伪造 n=4 后 10 秒 → n≈1。
        gate_ok_ms(g, now, 300);
        assert_eq!(gate_wait(g, now + 2200 + 121), 0);
        let g2 = "t_496_decay";
        with_gate(|m| {
            m.insert(
                g2.to_string(),
                GateEntry {
                    n: 4.0,
                    nt_ms: now,
                    ..Default::default()
                },
            );
        });
        reserve(g2, now + 10_000);
        with_gate(|m| {
            let e = m.get(g2).unwrap();
            assert!((e.n - 1.0).abs() < 1e-6, "n 衰减到约 1: {}", e.n);
        });
        // 非池级 429 不触碰组闸门。
        let g3 = "t_496_acct_only";
        note_rate(g3, "a", now, false);
        assert_eq!(gate_wait(g3, now), 0);
    }

    #[test]
    fn inflight_caps_parse_and_clamp() {
        let mut m = serde_json::Map::new();
        assert_eq!(inflight_caps(&m), (0, 0));
        m.insert("max_inflight".into(), serde_json::json!(3));
        m.insert("max_group_inflight".into(), serde_json::json!(9999));
        assert_eq!(inflight_caps(&m), (3, 4096));
    }

    // ---- §4.413：pace.rs 三个纯测试直测 flag/inflight_caps/prune_pace 的直接边角、账号级节流 max/assign/指数退避与 n 饱和，以及共享池 reserve 槽宽/空闲重置边界与 gate_ok/gate_wait ----
    #[test]
    fn flag_inflight_caps_and_prune_pace_direct_edges() {
        let mut m = serde_json::Map::new();
        assert!(!flag(&m, "pace_acct"));
        assert!(!flag(&m, "pool_shared"));
        m.insert("pace_acct".into(), Value::Bool(true));
        m.insert("pool_shared".into(), Value::Bool(false));
        assert!(flag(&m, "pace_acct"));
        assert!(!flag(&m, "pool_shared"));
        for bad in [
            serde_json::json!(1),
            serde_json::json!(0),
            serde_json::json!("true"),
            Value::Null,
            serde_json::json!({"x": true}),
            serde_json::json!([true]),
        ] {
            m.insert("other".into(), bad.clone());
            assert!(!flag(&m, "other"), "{bad}");
        }
        assert!(!flag(&m, "missing"));

        // inflight_caps：缺省 0；u64 生效并分别封顶 64 / 4096；非 u64 一律 0。
        assert_eq!(inflight_caps(&serde_json::Map::new()), (0, 0));
        let mut m = serde_json::Map::new();
        m.insert("max_inflight".into(), serde_json::json!(1));
        m.insert("max_group_inflight".into(), serde_json::json!(1));
        assert_eq!(inflight_caps(&m), (1, 1));
        m.insert("max_inflight".into(), serde_json::json!(64));
        m.insert("max_group_inflight".into(), serde_json::json!(4096));
        assert_eq!(inflight_caps(&m), (64, 4096));
        m.insert("max_inflight".into(), serde_json::json!(65));
        m.insert("max_group_inflight".into(), serde_json::json!(4097));
        assert_eq!(inflight_caps(&m), (64, 4096));
        m.insert("max_inflight".into(), serde_json::json!(u64::MAX));
        m.insert("max_group_inflight".into(), serde_json::json!(u64::MAX));
        assert_eq!(inflight_caps(&m), (64, 4096));
        for bad in [
            serde_json::json!(3.5),
            serde_json::json!(3.0),
            serde_json::json!(-1),
            serde_json::json!("3"),
            Value::Null,
            Value::Bool(true),
            serde_json::json!([3]),
        ] {
            let mut m = serde_json::Map::new();
            m.insert("max_inflight".into(), bad.clone());
            m.insert("max_group_inflight".into(), bad.clone());
            assert_eq!(inflight_caps(&m), (0, 0), "{bad}");
        }
        // 只给一个键时另一个仍是 0。
        let mut m = serde_json::Map::new();
        m.insert("max_group_inflight".into(), serde_json::json!(7));
        assert_eq!(inflight_caps(&m), (0, 7));

        // prune_pace：长度不超过 MAX_ENTRIES 不清；超过时保留 next_ok_ms > now，
        // 等于 now 的也清掉。
        let now = 5_000_000u64;
        let mut p: HashMap<(String, String), PaceEntry> = HashMap::new();
        p.insert(
            ("g".into(), "expired".into()),
            PaceEntry {
                next_ok_ms: now - 1,
                n: 1,
            },
        );
        p.insert(
            ("g".into(), "at_now".into()),
            PaceEntry {
                next_ok_ms: now,
                n: 2,
            },
        );
        p.insert(
            ("g".into(), "future".into()),
            PaceEntry {
                next_ok_ms: now + 1,
                n: 3,
            },
        );
        for i in 0..(MAX_ENTRIES - 3) {
            p.insert(
                ("g".into(), format!("k{i}")),
                PaceEntry {
                    next_ok_ms: now + 10,
                    n: 0,
                },
            );
        }
        assert_eq!(p.len(), MAX_ENTRIES);
        prune_pace(&mut p, now);
        assert_eq!(p.len(), MAX_ENTRIES, "len == MAX_ENTRIES 不清");
        assert!(p.contains_key(&("g".into(), "expired".to_string())));

        p.insert(
            ("g".into(), "extra".into()),
            PaceEntry {
                next_ok_ms: now + 2,
                n: 0,
            },
        );
        assert_eq!(p.len(), MAX_ENTRIES + 1);
        prune_pace(&mut p, now);
        assert!(!p.contains_key(&("g".into(), "expired".to_string())));
        assert!(!p.contains_key(&("g".into(), "at_now".to_string())));
        assert!(p.contains_key(&("g".into(), "future".to_string())));
        assert!(p.contains_key(&("g".into(), "extra".to_string())));
        assert_eq!(p.len(), MAX_ENTRIES - 1, "只剩 next_ok > now 的条目");
        for i in 0..2 {
            p.insert(
                ("g".into(), format!("tail{i}")),
                PaceEntry {
                    next_ok_ms: now + 10,
                    n: 0,
                },
            );
        }
        assert_eq!(p.len(), MAX_ENTRIES + 1);
        prune_pace(&mut p, now + 10);
        assert_eq!(p.len(), 0, "全部到点后一清而空");
    }

    #[test]
    fn acct_pace_note_rate_backoff_assign_and_saturating_edges() {
        let g = "t_4413_acct";
        let now = 6_000_000u64;
        assert_eq!(acct_wait(g, "missing", now), 0);

        // note_pick：max 语义，已排更晚的不会被缩短。
        note_pick(g, "a", now);
        assert_eq!(acct_wait(g, "a", now), ACCT_PACE_GAP_MS);
        assert_eq!(acct_wait(g, "a", now + 1), ACCT_PACE_GAP_MS - 1);
        assert_eq!(acct_wait(g, "a", now + ACCT_PACE_GAP_MS - 1), 1);
        assert_eq!(acct_wait(g, "a", now + ACCT_PACE_GAP_MS), 0);
        assert_eq!(acct_wait(g, "a", now + ACCT_PACE_GAP_MS + 99), 0);
        note_pick(g, "a", now + 1_000);
        assert_eq!(acct_wait(g, "a", now), 4_000, "max 取更晚的");
        note_pick(g, "a", now + 100);
        assert_eq!(acct_wait(g, "a", now), 4_000, "更早的 pick 不缩短");
        // 不同 acct / gid 互不影响。
        assert_eq!(acct_wait(g, "b", now), 0);
        assert_eq!(acct_wait("t_4413_acct_other", "a", now), 0);

        // note_rate 非池级：指数退避 15000 → 24000 → 30000 封顶，后续仍 30000。
        let g2 = "t_4413_rate";
        for (i, want) in [15_000u64, 24_000, 30_000, 30_000, 30_000]
            .into_iter()
            .enumerate()
        {
            note_rate(g2, "a", now, false);
            assert_eq!(acct_wait(g2, "a", now), want, "第 {} 次 429", i + 1);
        }

        // note_ok：重置 n 并把下次可发设为 now + 3000（可缩短更长的退避）。
        note_ok(g2, "a", now);
        assert_eq!(acct_wait(g2, "a", now), ACCT_PACE_GAP_MS);
        note_rate(g2, "a", now, false);
        assert_eq!(
            acct_wait(g2, "a", now),
            ACCT_PACE_429_MS,
            "成功后回到第一档"
        );
        note_ok(g2, "a", now + 500);
        assert_eq!(acct_wait(g2, "a", now + 500), ACCT_PACE_GAP_MS);
        assert_eq!(acct_wait(g2, "a", now), 3_500, "旧时间点看仍有 3.5 秒");
        // note_ok 会新建条目。
        note_ok(g2, "fresh", now);
        assert_eq!(acct_wait(g2, "fresh", now), ACCT_PACE_GAP_MS);

        // note_rate 用 = 赋值：能覆盖更晚的 note_pick 期限，池级 429 只静默 400ms。
        let g3 = "t_4413_assign";
        note_pick(g3, "a", now);
        assert_eq!(acct_wait(g3, "a", now), 3_000);
        note_rate(g3, "a", now + 2_000, true);
        assert_eq!(acct_wait(g3, "a", now + 2_000), 400);
        assert_eq!(acct_wait(g3, "a", now + 2_400), 0);
        // 池级 429 也累加 n：随后非池级 429 落在第二档 24000。
        note_rate(g3, "a", now + 2_000, false);
        assert_eq!(acct_wait(g3, "a", now + 2_000), 24_000);

        // n 饱和：n=u32::MAX 时 saturating_add 不溢出，指数仍封顶 30000。
        let g4 = "t_4413_sat";
        with_pace(|m| {
            m.insert(
                (g4.to_string(), "a".to_string()),
                PaceEntry {
                    next_ok_ms: 0,
                    n: u32::MAX,
                },
            );
        });
        note_rate(g4, "a", now, false);
        assert_eq!(acct_wait(g4, "a", now), ACCT_PACE_MAX_MS);
        // 饱和后 note_pick 的 max 仍取较晚者，note_ok 能清零。
        note_pick(g4, "a", now + ACCT_PACE_MAX_MS + 10_000);
        assert_eq!(
            acct_wait(g4, "a", now),
            ACCT_PACE_MAX_MS + 10_000 + ACCT_PACE_GAP_MS
        );
        note_ok(g4, "a", now);
        assert_eq!(acct_wait(g4, "a", now), ACCT_PACE_GAP_MS);
        note_rate(g4, "a", now, false);
        assert_eq!(acct_wait(g4, "a", now), ACCT_PACE_429_MS);
    }

    #[test]
    fn reserve_gate_ok_and_gate_wait_direct_edges() {
        let now = 7_000_000u64;
        let g = "t_4413_gate_seq";
        // 冷启动 RTT=15ms → w_rtt 夹到 3ms → 槽宽下限 4ms；连续预约偏移 0/4/8/12/16…。
        assert_eq!(reserve(g, now), 0);
        assert_eq!(gate_wait(g, now), 4);
        assert_eq!(reserve(g, now), 4);
        assert_eq!(reserve(g, now), 8);
        assert_eq!(reserve(g, now), 12);
        assert_eq!(gate_wait(g, now), 16);
        assert_eq!(reserve(g, now), 16);
        assert_eq!(reserve(g, now), 20);
        assert_eq!(gate_wait(g, now), 24);
        assert_eq!(reserve("t_4413_gate_other", now), 0, "别的组独立");

        // gate_wait 的 saturating_sub 边界。
        let g_wait = "t_4413_gate_wait";
        assert_eq!(gate_wait(g_wait, now), 0);
        assert_eq!(reserve(g_wait, now), 0);
        assert_eq!(gate_wait(g_wait, now), 4);
        assert_eq!(gate_wait(g_wait, now + 3), 1);
        assert_eq!(gate_wait(g_wait, now + 4), 0);
        assert_eq!(gate_wait(g_wait, now + 5_000), 0);

        // gate_ok：缺条目什么都不做；有条目 n 清零、until 至少 now+40ms、last 更新。
        assert_eq!(gate_wait("t_4413_gate_missing", now), 0);
        gate_ok("t_4413_gate_missing", now);
        assert_eq!(gate_wait("t_4413_gate_missing", now), 0);

        gate_ok(g, now);
        // 此时 until=now+24 早于 now+40，抬到 now+40。
        assert_eq!(gate_wait(g, now), POOL_OK_GAP_MS);
        gate_ok(g, now + 500);
        // max(now+40, now+540) = now+540，从 now+500 看是 40。
        assert_eq!(gate_wait(g, now + 500), POOL_OK_GAP_MS);
        assert_eq!(gate_wait(g, now + 540), 0);

        let g_ok = "t_4413_gate_ok";
        assert_eq!(reserve(g_ok, now), 0);
        gate_ok(g_ok, now);
        assert_eq!(gate_wait(g_ok, now), POOL_OK_GAP_MS, "gate_ok 把 until 抬到 now+40");
        gate_ok(g_ok, now + 1_000);
        assert_eq!(gate_wait(g_ok, now + 1_000), POOL_OK_GAP_MS);

        // 高 RTT 样本下的槽宽：gate_ok_ms(now, 2500) → w_rtt=clamp(10,3,10)=10ms，
        // 过了 OK 让位（now+40）再预约，槽宽按 10ms 计。
        let g_rtt = "t_4413_gate_rtt";
        assert_eq!(reserve(g_rtt, now), 0);
        gate_ok_ms(g_rtt, now, 2500);
        let t2 = now + POOL_OK_GAP_MS;
        assert_eq!(gate_wait(g_rtt, t2), 0);
        assert_eq!(reserve(g_rtt, t2), 0);
        assert_eq!(reserve(g_rtt, t2), 10);
        assert_eq!(reserve(g_rtt, t2), 20);
        assert_eq!(gate_wait(g_rtt, t2), 30);
    }

    // ---------- v0.2.505：极端时间戳 / RTT 饱和 ----------

    #[test]
    fn pace_saturates_at_u64_max_and_median_handles_huge_rtt() {
        let g = "t_505_sat";
        let near_max = u64::MAX - 10;
        note_pick(g, "a", near_max);
        assert_eq!(acct_wait(g, "a", near_max), u64::MAX - near_max, "saturating to MAX");
        assert_eq!(acct_wait(g, "a", u64::MAX), 0);
        note_ok(g, "a", near_max);
        assert_eq!(acct_wait(g, "a", near_max), u64::MAX - near_max);
        note_rate(g, "a", near_max, false);
        assert_eq!(acct_wait(g, "a", near_max), u64::MAX - near_max);

        // median_rtt 偶数样本：两个超大 RTT 不得 u64 相加溢出。
        let med = median_rtt(&[u64::MAX, u64::MAX]);
        assert!(med.is_finite() && med > 0.0);
        assert_eq!(median_rtt(&[]), POOL_SLOT_RTT_COLD_MS);
        assert_eq!(median_rtt(&[10]), 10.0);
        assert_eq!(median_rtt(&[10, 20]), 15.0);
        assert_eq!(median_rtt(&[10, 20, 30]), 20.0);

        // reserve / gate_ok_ms / gate_rate 在 now 接近 u64::MAX 时不 panic、不回绕。
        let g2 = "t_505_gate_sat";
        assert_eq!(reserve(g2, near_max), 0);
        gate_ok_ms(g2, near_max, u64::MAX);
        assert!(gate_wait(g2, near_max) <= POOL_OK_GAP_MS);
        gate_rate(g2, near_max);
        assert!(gate_wait(g2, near_max) <= POOL_429_GAP_MAX_MS as u64 + POOL_429_JITTER_MS);
        let _ = reserve(g2, near_max);
    }

    // ---------- v0.2.507 ----------

    #[test]
    fn note_ok_prunes_expired_entries_at_capacity() {
        let now = 8_000_000u64;
        let mut m: HashMap<(String, String), PaceEntry> = HashMap::new();
        for i in 0..MAX_ENTRIES {
            m.insert(
                ("g".into(), format!("old{i}")),
                PaceEntry { next_ok_ms: now - 1, n: 1 },
            );
        }
        assert_eq!(m.len(), MAX_ENTRIES);
        // 与 prune_pace 语义一致：len == MAX_ENTRIES 时本次不清，插完变 MAX+1。
        note_ok_in(&mut m, "g", "fresh", now);
        assert_eq!(m.len(), MAX_ENTRIES + 1);
        // 下一次成功路径写前 prune 清掉所有已到点条目，只剩仍有效的 fresh。
        note_ok_in(&mut m, "g", "fresh2", now);
        assert_eq!(m.len(), 2, "过期条目已清理: {}", m.len());
        assert!(m.contains_key(&("g".into(), "fresh".to_string())));
        assert!(m.contains_key(&("g".into(), "fresh2".to_string())));
        assert_eq!(m[&("g".into(), "fresh".to_string())].next_ok_ms, now + ACCT_PACE_GAP_MS);
        // 边界：now 接近 u64::MAX 时 next_ok_ms 饱和不回绕。
        note_ok_in(&mut m, "g", "sat", u64::MAX - 1);
        assert_eq!(m[&("g".into(), "sat".to_string())].next_ok_ms, u64::MAX);
    }

    // ---- v0.2.558：inflight_caps 容忍整值浮点并保持原夹紧边界 ----
    #[test]
    fn v558_inflight_caps_accepts_integral_floats_and_rejects_non_integral() {
        let mut m = serde_json::Map::new();
        // 旧写法：3 -> 3；1.0 旧为 0（不限制），新为 1。
        m.insert("max_inflight".into(), serde_json::json!(3));
        m.insert("max_group_inflight".into(), serde_json::json!(8.0));
        assert_eq!(inflight_caps(&m), (3, 8));
        // 越界浮点仍夹紧到上界。
        m.insert("max_inflight".into(), serde_json::json!(64.0));
        m.insert("max_group_inflight".into(), serde_json::json!(5000.0));
        assert_eq!(inflight_caps(&m), (64, 4096));
        // 小数 / 负数 / 字符串 / 布尔 / 超 f64 范围整数都视为不限制。
        for bad in [
            serde_json::json!(2.5),
            serde_json::json!(-1),
            serde_json::json!(-1.0),
            serde_json::json!("3"),
            serde_json::json!(true),
            serde_json::json!(null),
            serde_json::json!(u64::MAX),
        ] {
            m.insert("max_inflight".into(), bad.clone());
            m.insert("max_group_inflight".into(), bad);
            assert_eq!(inflight_caps(&m), (0, 0));
        }
        // 缺键 / 空 map 仍为 (0, 0)。
        assert_eq!(inflight_caps(&serde_json::Map::new()), (0, 0));
    }
}
