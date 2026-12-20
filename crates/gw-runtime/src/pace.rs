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
        let e = m.entry((gid.to_string(), acct.to_string())).or_default();
        e.next_ok_ms = e.next_ok_ms.max(now + ACCT_PACE_GAP_MS);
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
        e.next_ok_ms = now + ms;
    });
}

/// 记一次成功：重置退避，并从此刻起重新计 3 秒间隔。
pub fn note_ok(gid: &str, acct: &str, now: u64) {
    with_pace(|m| {
        let e = m.entry((gid.to_string(), acct.to_string())).or_default();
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
        // 空池第一辆 0；积压 1~3 辆槽宽 80；第 5 辆 n 已到 4，槽宽切 300 但
        // 等待超过 300 时被封顶并立刻放行 300。
        assert_eq!(reserve(g, now), 0);
        assert_eq!(gate_wait(g, now), POOL_SLOT_MIN_MS);
        assert_eq!(reserve(g, now), 80);
        assert_eq!(reserve(g, now), 160);
        assert_eq!(reserve(g, now), 240);
        assert_eq!(gate_wait(g, now), 320);
        assert_eq!(reserve(g, now), 300, "wait 320 > 300 封顶");
        assert_eq!(gate_wait(g, now), 300);
        assert_eq!(reserve(g, now), 300);
        assert_eq!(gate_wait(g, now), 600);
        assert_eq!(reserve("t_4413_gate_other", now), 0, "别的组独立");

        // gate_wait 的 saturating_sub 边界。
        let g_wait = "t_4413_gate_wait";
        assert_eq!(gate_wait(g_wait, now), 0);
        assert_eq!(reserve(g_wait, now), 0);
        assert_eq!(gate_wait(g_wait, now), 80);
        assert_eq!(gate_wait(g_wait, now + 79), 1);
        assert_eq!(gate_wait(g_wait, now + 80), 0);
        assert_eq!(gate_wait(g_wait, now + 5_000), 0);

        // gate_ok：缺条目什么都不做；有条目 n 减一、until 至少 now+250、last 更新。
        assert_eq!(gate_wait("t_4413_gate_missing", now), 0);
        gate_ok("t_4413_gate_missing", now);
        assert_eq!(gate_wait("t_4413_gate_missing", now), 0);

        gate_ok(g, now);
        // 此时 until=now+600 比 now+250 晚，保留 600；n 由 5→4。
        assert_eq!(gate_wait(g, now), 600);
        gate_ok(g, now + 500);
        // max(now+600, now+750) = now+750，从 now+500 看是 250。
        assert_eq!(gate_wait(g, now + 500), 250);
        assert_eq!(gate_wait(g, now + 750), 0);

        let g_ok = "t_4413_gate_ok";
        assert_eq!(reserve(g_ok, now), 0);
        gate_ok(g_ok, now);
        assert_eq!(
            gate_wait(g_ok, now),
            POOL_OK_GAP_MS,
            "空闲后 gate_ok 直接把 until 抬到 now+250"
        );
        // n 不会下溢：空条目已 n=0，再连叫两次 gate_ok 也仍能发车。
        gate_ok(g_ok, now + 1_000);
        assert_eq!(gate_wait(g_ok, now + 1_000), POOL_OK_GAP_MS);

        // 空闲重置边界：elapsed == POOL_IDLE_RESET_MS 不重置 n（仍走 300 槽宽），
        // elapsed 多 1ms 才清零回 80 槽宽。
        let g8k = "t_4413_gate_8k";
        for _ in 0..4 {
            reserve(g8k, now);
        }
        // 4 次后 n=4, until=now+320。恰好 8000ms 后：不重置。
        assert_eq!(reserve(g8k, now + POOL_IDLE_RESET_MS), 0);
        // 紧接 1ms 后：n 已是 5，槽宽 300，wait=298（until=now+8300）。
        assert_eq!(reserve(g8k, now + POOL_IDLE_RESET_MS + 1), 299);

        let g_reset = "t_4413_gate_reset";
        for _ in 0..4 {
            reserve(g_reset, now);
        }
        // 8001ms 后：n 清零 → 槽宽 80，第一辆 wait 0，第二辆 80，第三辆 160。
        let t2 = now + POOL_IDLE_RESET_MS + 1;
        assert_eq!(reserve(g_reset, t2), 0);
        assert_eq!(reserve(g_reset, t2), 80);
        assert_eq!(reserve(g_reset, t2), 160);
    }
}
