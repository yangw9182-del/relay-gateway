//! §4.244：Codex 会话压缩连续失败时的熔断（移植 magpie `internal/gateway/codex_compact_guard.go`）。
//!
//! Codex 在实验性的 context_management 模式下会在后台压缩对话：历史每变一步就发起一次，
//! 失败的那次被静默丢掉。于是「摘要永远装不上」的对话会在每一步都再要一次摘要——上游那
//! 边一次对话 6 小时发起过 1169 次压缩，每次都按整段对话计费，摘要一次都没落地。前台压缩
//! 遇 5xx / 429 时 Codex 自己还会重问两次。
//!
//! 这里的规则：同一个 `model + prompt_cache_key`（一条对话）连续 3 次压缩失败、且每次都在
//! 上一次失败的 5 分钟之内，就**立刻回 400**并把原因说清楚（Codex 遇 4xx 不再重问），不请求
//! 任何模型；直到最后一次失败过去 5 分钟才放行一次。摘要成功一次就清零。
//!
//! 没有 `prompt_cache_key` 的请求一律不计数（`compact_key` 返回空串），于是拿不到对话身份的
//! 请求与本模块之前的行为完全一致。
//!
//! v0.2.588：把失败计数推进（窗口内累加、超窗归零后从 1 起算、`u32` 饱和）抽成纯函数
//! `v588_next_fail_count`，`failed` 沿用同一口径，并补手算单测。
//!
//! v0.2.639：`failed` 的跳过判定 `status == 401 || status == 403` 抽成纯函数
//! `v639_compact_auth_status_skipped(status: u16) -> bool`（仅替换状态比较本身，
//! `key.is_empty()` 短路、锁获取与 `why_cut` 顺序不变）；单测 18 → 19。
//!
//! v0.2.644：`held` 的熔断窗口判定 `now_ms.saturating_sub(c.last) < COMPACT_HELD_FOR_MS`
//! 抽成纯函数 `v644_compact_hold_window_active(now_ms: u64, last_ms: u64) -> bool`
//! （全 u64 域逐值一致，含时钟回拨/饱和边界；`key.is_empty()`、`c.n` 门槛与 left_ms 顺序不变）；单测 19 → 20。

use std::collections::HashMap;
use std::sync::Mutex;

/// 连续失败到这个次数才熔断。
pub const COMPACT_FAILS_MOST: u32 = 3;
/// 熔断保持时长（也是「连续」的判定窗口）：5 分钟。
pub const COMPACT_HELD_FOR_MS: u64 = 5 * 60 * 1000;
/// 记下来的失败原因最多留这么多个**字节**。
pub const WHY_MOST: usize = 300;
/// v0.2.537：同时跟踪的对话条数上限，防止大量不同 `prompt_cache_key` 在窗口内失败时
/// 这张表无界增长；超限时淘汰最久未失败的一条（不淘汰本次写入）。
const MAX_TRACKED: usize = 4096;

/// 一条对话的压缩身份：`model` + NUL + `prompt_cache_key`。
///
/// `prompt_cache_key` 为空（或请求根本不是压缩）就返回空串——空串在本模块里就是
/// 「不计数、不熔断」，调用方据此跳过全部逻辑。
/// v0.2.553：`prompt_cache_key` 先 trim 首尾空白；纯空白（或 trim 后为空）与空串同口径
/// 返回空串（不计数、不熔断）；无首尾空白的正常输入逐字节不变。
pub fn compact_key(model: &str, prompt_cache_key: &str) -> String {
    let key = prompt_cache_key.trim();
    if key.is_empty() {
        return String::new();
    }
    format!("{model}\u{0}{key}")
}

/// 失败原因截到 `WHY_MOST` 字节，超过就加省略号。
///
/// 按字节截断可能落在多字节字符中间，这里退到最近的字符边界，避免切出半个汉字。
fn why_cut(why: &str) -> String {
    if why.len() <= WHY_MOST {
        return why.to_string();
    }
    let mut end = WHY_MOST;
    while end > 0 && !why.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = why[..end].to_string();
    out.push('…');
    out
}

/// v0.2.659：`go_dur` 是否采用「分+秒」形态（纯判定，原内联 `if secs >= 60`）。
///
/// 与旧内联式逐位一致：`secs >= 60`（含 60、61、3600、`u64::MAX`）→ `true`
/// （输出 `{分}m{秒}s`）；`secs < 60`（0..=59）→ `false`（输出 `{secs}s`）。
pub fn v659_go_dur_uses_minutes(secs: u64) -> bool {
    // v0.2.659：满 60 秒改写成「分+秒」形态。
    secs >= 60
}

/// Go 的 `time.Duration.String()` 常见形态：`5m0s` / `4m12s` / `59s`。
///
/// 上游把剩余时间直接塞进那句话里，跟着 Go 的写法能让两边的错误文案一致。
fn go_dur(secs: u64) -> String {
    if v659_go_dur_uses_minutes(secs) {
        format!("{}m{}s", secs / 60, secs % 60)
    } else {
        format!("{secs}s")
    }
}

/// v0.2.568：毫秒四舍五入到整秒，等价于 `(ms + 500) / 1000`（Go `Duration.Round(time.Second)`
/// 的半入口径）。`ms.saturating_add(500)` 在 `ms > u64::MAX - 500` 时饱和到 `u64::MAX`，
/// 不再发生加法溢出；所有 `ms <= u64::MAX - 500` 的输入与原式逐位一致。
fn round_ms_to_secs(ms: u64) -> u64 {
    ms.saturating_add(500) / 1000
}

/// v0.2.588：一次新失败后的连续失败次数（纯函数）。
///
/// 距上一次失败（`last_ms`）已达到/超过 `COMPACT_HELD_FOR_MS` 时不算「连续」，
/// 从 0 起加 1；时钟回拨（`now_ms < last_ms`）时 `saturating_sub` 得 0，视为窗口内；
/// `n` 已到 `u32::MAX` 时饱和不再增长。
fn v588_next_fail_count(n: u32, now_ms: u64, last_ms: u64) -> u32 {
    let base = if now_ms.saturating_sub(last_ms) >= COMPACT_HELD_FOR_MS {
        0
    } else {
        n
    };
    base.saturating_add(1)
}

/// v0.2.639：压缩失败是否属于「登录问题」而跳过的状态判定（纯函数，`failed` 内联
/// `status == 401 || status == 403`）。
///
/// 与旧内联式 `status == 401 || status == 403` 全 u16 域逐位一致：
/// - `status == 401`（Unauthorized）或 `status == 403`（Forbidden）→ `true`（不计数、不熔断）；
/// - 其余任意状态（含 `0`、400、404、429、500、502 及 `u16::MAX`）→ `false`（照常计数）。
/// 纯 `u16` 相等比较，无算术、无溢出、无 panic；调用处 `key.is_empty() || ...` 的短路顺序不变。
fn v639_compact_auth_status_skipped(status: u16) -> bool {
    // v0.2.639：401/403 是登录问题，不计入压缩失败。
    status == 401 || status == 403
}

/// v0.2.644：熔断保持窗口是否仍生效（纯函数，`held` 内联
/// `now_ms.saturating_sub(c.last) < COMPACT_HELD_FOR_MS`）。
///
/// 与旧内联式全 u64 域逐值一致：
/// - `now_ms.saturating_sub(last_ms) < COMPACT_HELD_FOR_MS`（300_000）→ `true`（仍熔断，
///   剩余时长 = 窗口 - 差，由调用方计算）；
/// - 差恰等窗口或更大 → `false`（到期放行一次）；
/// - 时钟回拨（`now_ms < last_ms`，含 `now=0, last=u64::MAX`）饱和为 0 → `true`（按满额窗口熔断）。
/// 纯饱和减 + 比较，无溢出、无 panic；调用方 `key.is_empty()`、锁中毒、`c.n` 门槛顺序不变。
fn v644_compact_hold_window_active(now_ms: u64, last_ms: u64) -> bool {
    // v0.2.644：距最后一次失败仍不足熔断窗口。
    now_ms.saturating_sub(last_ms) < COMPACT_HELD_FOR_MS
}

#[derive(Clone, Debug, Default)]
struct Fail {
    /// 连续失败次数。
    n: u32,
    /// 最近一次失败的时刻（毫秒）。
    last: u64,
    /// 最近一次失败的原因（已截断）。
    why: String,
}

/// 每条对话的压缩失败状态。共享给所有请求（挂在 `App` 上）。
#[derive(Default)]
pub struct CompactGuard {
    m: Mutex<HashMap<String, Fail>>,
}

impl CompactGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// 这条对话是不是正在熔断。返回 `Some(给客户端看的那句话)` 就是「现在别问了」。
    ///
    /// 判据三条同时成立：条目存在、连续失败已到 `COMPACT_FAILS_MOST`、距最后一次失败
    /// 还不到 `COMPACT_HELD_FOR_MS`。到期之后放行一次，让它重新试。
    pub fn held(&self, key: &str, model: &str, now_ms: u64) -> Option<String> {
        if key.is_empty() {
            return None;
        }
        // 锁中毒（别处 panic）时当作「没有熔断」放行：拦住压缩的收益远小于把请求卡死的代价。
        let m = self.m.lock().ok()?;
        let c = m.get(key)?;
        if c.n < COMPACT_FAILS_MOST {
            return None;
        }
        let since = now_ms.saturating_sub(c.last);
        // v0.2.644：窗口判定改走纯函数 v644_compact_hold_window_active（逐值一致）。
        if !v644_compact_hold_window_active(now_ms, c.last) {
            return None;
        }
        let left_ms = COMPACT_HELD_FOR_MS - since;
        // 四舍五入到秒，与 Go 的 `Duration.Round(time.Second)` 一致。
        // v0.2.568：改走 `round_ms_to_secs`（饱和加，防 `ms + 500` 溢出）。
        let left_secs = round_ms_to_secs(left_ms);
        Some(format!(
            "Couldn't compact the conversation: {model} failed {n} times in a row (last: {why}). \
             magpie waits {left} before asking it again. To compact now, switch this conversation \
             to another model.",
            n = c.n,
            why = c.why,
            left = go_dur(left_secs),
        ))
    }

    /// 记一次压缩失败。
    ///
    /// 两件事被刻意跳过：401/403 说明是登录问题（这一趟没花钱，换好凭据就该放行），
    /// 以及没有对话身份的请求（空 key）。
    pub fn failed(&self, key: &str, status: u16, why: &str, now_ms: u64) {
        // v0.2.639：登录类状态跳过判定走纯函数 v639_compact_auth_status_skipped（逐位一致）。
        if key.is_empty() || v639_compact_auth_status_skipped(status) {
            return;
        }
        let why = why_cut(why);
        let Ok(mut m) = self.m.lock() else {
            return;
        };
        let mut c = m.remove(key).unwrap_or_default();
        // 距上一次失败已经超过窗口，那就不算「连续」，从 1 重新数。
        // v0.2.588：改走 v588_next_fail_count（口径与旧内联写法逐位一致）。
        c.n = v588_next_fail_count(c.n, now_ms, c.last);
        c.last = now_ms;
        c.why = why;
        m.insert(key.to_string(), c);
        // 顺手清掉已经过期的条目：不清理的话这张表只增不减。
        m.retain(|_, v| now_ms.saturating_sub(v.last) < COMPACT_HELD_FOR_MS);
        // v0.2.537：极端情况下窗口内仍有过多条目时，淘汰最久未失败的一条；
        // 排除本次写入的 key（时钟回拨时它的 last 可能反而最旧，不能把刚记的失败丢掉）。
        if m.len() > MAX_TRACKED {
            let victim = m
                .iter()
                .filter(|(k, _)| k.as_str() != key)
                .min_by_key(|(_, v)| v.last)
                .map(|(k, _)| k.to_string());
            if let Some(victim) = victim {
                m.remove(&victim);
            }
        }
    }

    /// 摘要成功，清掉这条对话的失败计数。
    pub fn done(&self, key: &str) {
        if key.is_empty() {
            return;
        }
        if let Ok(mut m) = self.m.lock() {
            m.remove(key);
        }
    }

    /// 当前记着多少条对话（只给单测与运维观测用）。
    pub fn tracked(&self) -> usize {
        self.m.lock().map(|m| m.len()).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 1_700_000_000_000;

    fn guard_with_failures(n: u32, why: &str) -> (CompactGuard, String) {
        let g = CompactGuard::new();
        let key = compact_key("gpt-5-codex", "conv-a");
        for i in 0..n {
            g.failed(&key, 500, why, T0 + u64::from(i) * 1000);
        }
        (g, key)
    }

    #[test]
    fn a_key_needs_a_conversation_id() {
        assert_eq!(compact_key("m", ""), "");
        assert_eq!(compact_key("m", "k"), "m\u{0}k");
        // 同一个对话换模型就是另一条身份。
        assert_ne!(compact_key("a", "k"), compact_key("b", "k"));
    }

    // ---- v0.2.553：compact_key 首尾空白归一，纯空白视为无会话身份 ----
    #[test]
    fn v553_compact_key_trims_whitespace_and_blank_key_is_empty() {
        // 首尾空白被剥掉，与无空白写法得到同一把键（逐字节相等）。
        assert_eq!(compact_key("m", "  conv-a  "), compact_key("m", "conv-a"));
        assert_eq!(compact_key("m", "\tconv-a\n"), "m\u{0}conv-a");
        // 纯空白与空串同口径：返回空串（调用方据此跳过计数与熔断）。
        assert_eq!(compact_key("m", "   "), "");
        assert_eq!(compact_key("m", "\t\r\n"), "");
        // 键内部空白保留原样。
        assert_eq!(compact_key("m", " a b "), "m\u{0}a b");
    }

    #[test]
    fn nothing_is_held_before_the_third_failure() {
        let (g, key) = guard_with_failures(2, "boom");
        assert!(g.held(&key, "gpt-5-codex", T0 + 2000).is_none());
        // 空 key 永远不熔断。
        assert!(g.held("", "gpt-5-codex", T0).is_none());
    }

    #[test]
    fn the_third_failure_holds_with_the_whole_story() {
        let (g, key) = guard_with_failures(3, "upstream said no");
        let msg = g.held(&key, "gpt-5-codex", T0 + 4000).expect("held");
        assert!(msg.contains("gpt-5-codex"), "{msg}");
        assert!(msg.contains("failed 3 times in a row"), "{msg}");
        assert!(msg.contains("upstream said no"), "{msg}");
        // T0+2000 是最后一次失败；再过 2 秒，剩余 4m58s。
        assert!(msg.contains("magpie waits 4m58s"), "{msg}");
        assert!(
            msg.contains("switch this conversation to another model"),
            "{msg}"
        );
    }

    #[test]
    fn a_fresh_failure_still_shows_the_full_five_minutes() {
        let (g, key) = guard_with_failures(3, "boom");
        let last = T0 + 2000;
        let msg = g.held(&key, "gpt-5-codex", last).expect("held");
        assert!(msg.contains("magpie waits 5m0s"), "{msg}");
    }

    #[test]
    fn the_hold_lifts_after_five_minutes() {
        let (g, key) = guard_with_failures(3, "boom");
        let last = T0 + 2000;
        assert!(g
            .held(&key, "gpt-5-codex", last + COMPACT_HELD_FOR_MS)
            .is_none());
        assert!(g
            .held(&key, "gpt-5-codex", last + COMPACT_HELD_FOR_MS + 1)
            .is_none());
    }

    #[test]
    fn a_login_failure_is_not_counted() {
        let g = CompactGuard::new();
        let key = compact_key("m", "k");
        for i in 0..10 {
            g.failed(&key, 401, "unauthorized", T0 + i);
            g.failed(&key, 403, "forbidden", T0 + i);
        }
        assert_eq!(g.tracked(), 0);
        assert!(g.held(&key, "m", T0 + 10).is_none());
    }

    #[test]
    fn a_summary_that_comes_clears_the_count() {
        let (g, key) = guard_with_failures(2, "boom");
        g.done(&key);
        assert_eq!(g.tracked(), 0);
        g.failed(&key, 500, "boom", T0 + 3000);
        // 清零之后重新数，一次失败不该触发熔断。
        assert!(g.held(&key, "gpt-5-codex", T0 + 3000).is_none());
        g.done("");
        assert_eq!(g.tracked(), 1);
    }

    #[test]
    fn a_long_reason_is_cut_at_three_hundred_bytes() {
        let g = CompactGuard::new();
        let key = compact_key("m", "k");
        let why = "x".repeat(400);
        for i in 0..3 {
            g.failed(&key, 500, &why, T0 + i);
        }
        let msg = g.held(&key, "m", T0 + 2).expect("held");
        let got = why_cut(&why);
        assert_eq!(got.len(), WHY_MOST + '…'.len_utf8());
        assert!(got.ends_with('…'));
        assert!(msg.contains(&got), "原因应被截断后原样出现在文案里");
    }

    #[test]
    fn a_multibyte_reason_is_cut_on_a_char_boundary() {
        let why = "错".repeat(200); // 600 字节
        let got = why_cut(&why);
        assert!(got.ends_with('…'));
        // 每个汉字 3 字节，300 正好落在第 100 个字的边界上，于是留下 100 个字再加省略号。
        assert_eq!(got.chars().count(), 100 + 1);
        assert!(why.starts_with(got.trim_end_matches('…')));
    }

    #[test]
    fn failures_further_apart_than_the_window_start_over() {
        let g = CompactGuard::new();
        let key = compact_key("m", "k");
        g.failed(&key, 500, "one", T0);
        g.failed(&key, 500, "two", T0 + 1000);
        // 第三次隔了 6 分钟：不算连续，计数回到 1。
        let far = T0 + 1000 + COMPACT_HELD_FOR_MS + 1;
        g.failed(&key, 500, "three", far);
        assert!(g.held(&key, "m", far).is_none());
    }

    #[test]
    fn an_expired_entry_is_swept_away() {
        let (g, _key) = guard_with_failures(1, "boom");
        assert_eq!(g.tracked(), 1);
        let other = compact_key("m", "conv-b");
        g.failed(&other, 500, "boom", T0 + COMPACT_HELD_FOR_MS + 1);
        // 上一次失败已在窗口之外，旧的条目在这一次写入时被清掉。
        assert_eq!(g.tracked(), 1);
    }

    // ---- §4.410：compactguard.rs 三个纯测试直测 why_cut 字节截断与多字节边界、go_dur 的 Go 风格时长，以及 CompactGuard 的计数/窗口/取整/时钟回拨/清理边角 ----
    #[test]
    fn why_cut_and_go_dur_direct_byte_boundary_and_duration_edges() {
        assert_eq!(why_cut(""), "");
        assert_eq!(why_cut("boom"), "boom");
        let exact300 = format!("a{}bc", "错".repeat(99));
        assert_eq!(exact300.len(), WHY_MOST);
        assert_eq!(why_cut(&exact300), exact300);

        let over = "x".repeat(WHY_MOST + 1);
        let got = why_cut(&over);
        assert_eq!(got, format!("{}…", "x".repeat(WHY_MOST)));
        assert_eq!(got.len(), WHY_MOST + '…'.len_utf8());

        // 3 字节汉字：300 正好落在第 100 个字边界，留下 100 个字 + 省略号。
        let han = "错".repeat(101);
        let got = why_cut(&han);
        assert_eq!(got, format!("{}…", "错".repeat(100)));
        assert_eq!(got.chars().count(), 101);

        // 先 1 个 ASCII 再汉字：300 落在字中间，回退到 298 字节（1 + 99 字）。
        let shifted = format!("a{}", "错".repeat(100));
        assert_eq!(shifted.len(), 301);
        let got = why_cut(&shifted);
        assert_eq!(got, format!("a{}…", "错".repeat(99)));
        assert_eq!(got.len(), 1 + 99 * 3 + '…'.len_utf8());

        // 4 字节 emoji：76 个共 304 字节，300 是 75 个 emoji 的边界。
        let emo = "😀".repeat(76);
        assert_eq!(emo.len(), 304);
        assert_eq!(why_cut(&emo), format!("{}…", "😀".repeat(75)));
        // 1 个 ASCII 再 emoji：回退到 297 字节（1 + 74 个 emoji）。
        let shifted_emo = format!("a{}", "😀".repeat(76));
        assert_eq!(shifted_emo.len(), 305);
        assert_eq!(why_cut(&shifted_emo), format!("a{}…", "😀".repeat(74)));

        // 2 字节字符：300 是 150 个的边界；多 1 个字节后退到 299（1 + 149 个）。
        let two = "é".repeat(151);
        assert_eq!(two.len(), 302);
        assert_eq!(why_cut(&two), format!("{}…", "é".repeat(150)));
        let shifted_two = format!("a{}", "é".repeat(150));
        assert_eq!(shifted_two.len(), 301);
        assert_eq!(why_cut(&shifted_two), format!("a{}…", "é".repeat(149)));

        assert_eq!(go_dur(0), "0s");
        assert_eq!(go_dur(1), "1s");
        assert_eq!(go_dur(59), "59s");
        assert_eq!(go_dur(60), "1m0s");
        assert_eq!(go_dur(61), "1m1s");
        assert_eq!(go_dur(119), "1m59s");
        assert_eq!(go_dur(120), "2m0s");
        assert_eq!(go_dur(299), "4m59s");
        assert_eq!(go_dur(300), "5m0s");
        assert_eq!(go_dur(3599), "59m59s");
        assert_eq!(go_dur(3600), "60m0s");
        assert_eq!(go_dur(3661), "61m1s");
    }

    #[test]
    fn held_rounds_left_seconds_and_window_edges_use_saturating_sub() {
        let g = CompactGuard::new();
        let key = compact_key("m", "k");
        let last = T0 + 2000;
        for i in 0u64..3 {
            g.failed(&key, 500, "boom", T0 + i * 1000);
        }
        // (left_ms + 500) / 1000 四舍五入到秒。
        let at = |now: u64| g.held(&key, "m", now).expect("held");
        assert!(at(last + COMPACT_HELD_FOR_MS - 500).contains("magpie waits 1s before"));
        assert!(at(last + COMPACT_HELD_FOR_MS - 499).contains("magpie waits 0s before"));
        assert!(at(last + COMPACT_HELD_FOR_MS - 1500).contains("magpie waits 2s before"));
        assert!(at(last + COMPACT_HELD_FOR_MS - 1499).contains("magpie waits 1s before"));
        assert!(at(last + COMPACT_HELD_FOR_MS - 1).contains("magpie waits 0s before"));
        assert!(g.held(&key, "m", last + COMPACT_HELD_FOR_MS).is_none());
        // 时钟回拨：saturating_sub 得 0，仍按满额 5m0s 熔断。
        let back = at(last - 123_456);
        assert!(back.contains("magpie waits 5m0s before"));
        assert!(
            back.contains("m failed 3 times in a row (last: boom)"),
            "{back}"
        );
        // 失败超过 3 次时展示实际次数。
        g.failed(&key, 500, "later", last + 1);
        let four = at(last + 2);
        assert!(
            four.contains("m failed 4 times in a row (last: later)"),
            "{four}"
        );
        assert!(four.contains("magpie waits 5m0s before"), "{four}");
        // 同 key 换 model 文案换名字，别的 key 不受影响。
        let msg = g.held(&key, "other-model", last + 2).expect("held");
        assert!(msg.contains("other-model failed 4 times in a row"), "{msg}");
        let other = compact_key("m", "k2");
        assert!(g.held(&other, "m", last + 2).is_none());
    }

    #[test]
    fn failed_status_window_boundaries_done_and_sweep_direct_edges() {
        let g = CompactGuard::new();
        // 空 key 任何入口都无效果。
        g.failed("", 500, "boom", T0);
        g.done("");
        assert_eq!(g.tracked(), 0);
        assert!(g.held("", "m", T0).is_none());

        // 401/403 不计数；其余状态（含 0、400、404、429、500、502）都计数。
        let key = compact_key("m", "k");
        for st in [401u16, 403] {
            g.failed(&key, st, "auth", T0);
        }
        assert_eq!(g.tracked(), 0);
        for (i, st) in [0u16, 400, 404, 429, 500, 502].into_iter().enumerate() {
            g.failed(&key, st, &format!("s{st}"), T0 + 10_000 + i as u64);
        }
        assert_eq!(g.tracked(), 1);
        let last = T0 + 10_000 + 5;
        let msg = g.held(&key, "m", last).expect("held");
        assert!(
            msg.contains("failed 6 times in a row (last: s502)"),
            "{msg}"
        );
        // 距离最后一次失败恰好一个窗口：放行；少 1 毫秒仍熔断。
        assert!(g.held(&key, "m", last + COMPACT_HELD_FOR_MS).is_none());
        assert!(g.held(&key, "m", last + COMPACT_HELD_FOR_MS - 1).is_some());
        // 窗口边界处再失败：saturating_sub >= 窗口，计数回到 1。
        g.failed(&key, 500, "again", last + COMPACT_HELD_FOR_MS);
        assert!(g.held(&key, "m", last + COMPACT_HELD_FOR_MS).is_none());
        assert_eq!(g.tracked(), 1);
        g.failed(&key, 500, "again2", last + COMPACT_HELD_FOR_MS + 1);
        g.failed(&key, 500, "again3", last + COMPACT_HELD_FOR_MS + 2);
        assert!(g.held(&key, "m", last + COMPACT_HELD_FOR_MS + 2).is_some());

        // 时钟回拨时 failed 不清零（saturating_sub 得 0）。
        let k2 = compact_key("m", "k2");
        g.failed(&k2, 500, "a", T0 + 100_000);
        g.failed(&k2, 500, "b", T0 + 99_000);
        g.failed(&k2, 500, "c", T0 + 98_000);
        let msg = g.held(&k2, "m", T0 + 98_000).expect("held");
        assert!(msg.contains("failed 3 times in a row (last: c)"), "{msg}");
        assert!(msg.contains("magpie waits 5m0s before"), "{msg}");

        // 清理：写一条新失败时，超过窗口的旧条目被 retain 掉（严格小于保留），
        // 刚写入的与窗口内 1 毫秒的条目留下。
        let g2 = CompactGuard::new();
        let a = compact_key("m", "a");
        let b = compact_key("m", "b");
        let c = compact_key("m", "c");
        g2.failed(&a, 500, "old", T0);
        g2.failed(&b, 500, "edge", T0 + 1);
        g2.failed(&c, 500, "new", T0 + COMPACT_HELD_FOR_MS);
        assert_eq!(g2.tracked(), 2);
        assert!(g2.held(&a, "m", T0 + COMPACT_HELD_FOR_MS).is_none());
        // 被清理后 a 的计数丢失，即使时钟回到它「看起来还在窗口内」也不熔断。
        assert!(g2.held(&a, "m", T0 + COMPACT_HELD_FOR_MS - 1).is_none());

        // done 只清指定 key，其余保留；重复 done 幂等。
        g2.done(&c);
        assert_eq!(g2.tracked(), 1);
        g2.done(&c);
        assert_eq!(g2.tracked(), 1);
        assert!(g2.held(&b, "m", T0 + COMPACT_HELD_FOR_MS).is_none());
        g2.failed(&b, 500, "x", T0 + COMPACT_HELD_FOR_MS);
        g2.failed(&b, 500, "y", T0 + COMPACT_HELD_FOR_MS + 1);
        g2.failed(&b, 500, "z", T0 + COMPACT_HELD_FOR_MS + 2);
        assert!(g2.held(&b, "m", T0 + COMPACT_HELD_FOR_MS + 2).is_some());
        g2.done(&b);
        assert_eq!(g2.tracked(), 0);
        assert!(g2.held(&b, "m", T0 + COMPACT_HELD_FOR_MS + 2).is_none());

        // 超长原因进熔断文案前已按 WHY_MOST 截断并带省略号。
        let g3 = CompactGuard::new();
        let k3 = compact_key("m", "k3");
        let long = "错".repeat(200);
        for i in 0u64..3 {
            g3.failed(&k3, 500, &long, T0 + i);
        }
        let msg = g3.held(&k3, "m", T0 + 2).expect("held");
        let cut = why_cut(&long);
        assert!(msg.contains(&format!("(last: {cut})")), "{msg}");
        assert!(!msg.contains(&long), "raw long reason must be cut");
    }

    // ---- v0.2.537：窗口内条目数上限，超限淘汰最久未失败的一条且保留本次写入 ----
    #[test]
    fn tracked_conversations_are_capped_by_evicting_oldest() {
        let g = CompactGuard::new();
        for i in 0..MAX_TRACKED {
            let k = compact_key("m", &format!("c{i}"));
            g.failed(&k, 500, "boom", T0 + i as u64);
        }
        assert_eq!(g.tracked(), MAX_TRACKED);
        let extra = compact_key("m", "extra");
        g.failed(&extra, 500, "boom", T0 + MAX_TRACKED as u64);
        assert_eq!(g.tracked(), MAX_TRACKED, "超限后淘汰一条，不再增长");
        let oldest = compact_key("m", "c0");
        assert!(
            !g.m.lock().map(|m| m.contains_key(&oldest)).unwrap_or(true),
            "最久未失败的一条被淘汰"
        );
        assert!(
            g.m.lock().map(|m| m.contains_key(&extra)).unwrap_or(false),
            "本次写入的条目保留"
        );
        assert!(
            g.m.lock().map(|m| m.len()).unwrap_or(0) == MAX_TRACKED,
            "表内条数不超过上限"
        );
        // 被淘汰的对话重新失败从 1 开始计数，两次失败不熔断。
        let later = T0 + MAX_TRACKED as u64 + 1;
        g.failed(&oldest, 500, "again", later);
        g.failed(&oldest, 500, "again", later + 1);
        assert!(g.held(&oldest, "m", later + 1).is_none());
        assert_eq!(g.tracked(), MAX_TRACKED);
    }

    // ---- v0.2.568：round_ms_to_secs 饱和加防溢出，常规毫秒值与 (ms + 500) / 1000 逐位一致 ----
    #[test]
    fn v568_round_ms_to_secs_saturates_and_matches_half_up() {
        // 手算：ms + 500 < 1000 → 0 秒。
        assert_eq!(round_ms_to_secs(0), 0);
        assert_eq!(round_ms_to_secs(499), 0);
        // 边界：499 + 500 = 999 → 0；500 + 500 = 1000 → 1（半入）。
        assert_eq!(round_ms_to_secs(500), 1);
        assert_eq!(round_ms_to_secs(1499), 1); // 1999 / 1000 = 1
        assert_eq!(round_ms_to_secs(1500), 2); // 2000 / 1000 = 2
        // 熔断窗口内取值：left_ms 最大 300000 → 300500 / 1000 = 300 秒。
        assert_eq!(round_ms_to_secs(1), 0); // 501 / 1000 = 0
        assert_eq!(round_ms_to_secs(299_500), 300); // 300000 / 1000 = 300
        assert_eq!(round_ms_to_secs(COMPACT_HELD_FOR_MS), 300);

        // 不溢出的最大值：u64::MAX - 500 加 500 恰为 u64::MAX。
        // u64::MAX = 18446744073709551615；/1000 = 18446744073709551 余 615。
        assert_eq!(round_ms_to_secs(u64::MAX - 500), 18_446_744_073_709_551);
        // 溢出区（旧写法 `ms + 500` 在 debug 下 panic / release 下回绕成 0）：
        // 饱和到 u64::MAX 后再除，仍为 18446744073709551。
        assert_eq!(round_ms_to_secs(u64::MAX - 499), 18_446_744_073_709_551);
        assert_eq!(round_ms_to_secs(u64::MAX), 18_446_744_073_709_551);

        // 熔断文案路径不受影响：held 在窗口内剩余 4m58s 仍与原实现一致。
        let (g, key) = guard_with_failures(3, "boom");
        let msg = g.held(&key, "gpt-5-codex", T0 + 4000).expect("held");
        assert!(msg.contains("magpie waits 4m58s"), "{msg}");
    }

    // ---- v0.2.588：v588_next_fail_count 窗口内累加 / 超窗归零 / 时钟回拨 / u32 饱和 ----
    #[test]
    fn v588_next_fail_count_window_saturating_and_clock_rollback() {
        let w = COMPACT_HELD_FOR_MS; // 300_000
        let last = 1_000_000u64;
        // 手算：窗口内（差 299_999 < 300_000）连续计数 +1。
        assert_eq!(v588_next_fail_count(0, last + w - 1, last), 1);
        assert_eq!(v588_next_fail_count(1, last + w - 1, last), 2);
        assert_eq!(v588_next_fail_count(2, last, last), 3); // 差 0 -> 3
        // 恰好到期（差 == 300_000）不算连续：从 1 重新数。
        assert_eq!(v588_next_fail_count(2, last + w, last), 1);
        assert_eq!(v588_next_fail_count(99, last + w + 12_345, last), 1);
        // 首次失败：c.last 默认为 0，now_ms = T0 远大于窗口 -> 1。
        assert_eq!(v588_next_fail_count(0, T0, 0), 1);
        // 时钟回拨（now < last）：saturating_sub 为 0，按窗口内累加。
        assert_eq!(v588_next_fail_count(2, last - 50_000, last), 3);
        // u32::MAX 饱和不再增长。
        assert_eq!(v588_next_fail_count(u32::MAX, last + 1, last), u32::MAX);
        assert_eq!(v588_next_fail_count(u32::MAX - 1, last + 1, last), u32::MAX);
        // 超窗时即使 n 是 u32::MAX 也重新从 1 开始。
        assert_eq!(v588_next_fail_count(u32::MAX, last + w, last), 1);
        // now_ms = u64::MAX、last_ms = 0：差极大 >= w -> 1；now_ms=0,last_ms=u64::MAX -> 回拨 -> 累加。
        assert_eq!(v588_next_fail_count(5, u64::MAX, 0), 1);
        assert_eq!(v588_next_fail_count(5, 0, u64::MAX), 6);
    }

    // ---- v0.2.639：failed 登录类状态跳过判定抽离 v639_compact_auth_status_skipped ----
    #[test]
    fn v639_compact_auth_status_skipped_branches_match_inline_and_edges() {
        use super::v639_compact_auth_status_skipped;
        let mut cases = 0u32;
        // 手算：仅 401 / 403 跳过，邻近值均计数。
        assert!(v639_compact_auth_status_skipped(401));
        assert!(v639_compact_auth_status_skipped(403));
        assert!(!v639_compact_auth_status_skipped(400));
        assert!(!v639_compact_auth_status_skipped(402));
        assert!(!v639_compact_auth_status_skipped(404));
        assert!(!v639_compact_auth_status_skipped(0));
        assert!(!v639_compact_auth_status_skipped(1));
        assert!(!v639_compact_auth_status_skipped(200));
        assert!(!v639_compact_auth_status_skipped(429));
        assert!(!v639_compact_auth_status_skipped(500));
        assert!(!v639_compact_auth_status_skipped(502));
        assert!(!v639_compact_auth_status_skipped(503));
        // u16 极值边界：u16::MAX 及邻近不命中。
        assert!(!v639_compact_auth_status_skipped(u16::MAX));
        assert!(!v639_compact_auth_status_skipped(u16::MAX - 1));
        // 对照旧内联式：状态集合 × 全体断言。
        let statuses = [
            0u16,
            1,
            100,
            200,
            204,
            301,
            400,
            401,
            402,
            403,
            404,
            429,
            500,
            502,
            503,
            599,
            999,
            4999,
            65534,
            u16::MAX,
        ];
        for status in statuses {
            let old = status == 401 || status == 403;
            assert_eq!(
                v639_compact_auth_status_skipped(status),
                old,
                "status={status}"
            );
            cases += 1;
        }
        assert_eq!(cases, 20);
        // 整段 0..=1023 与旧式逐一一致，仅 401 / 403 两个命中。
        let mut hits = 0u32;
        for status in 0u16..=1023 {
            let old = status == 401 || status == 403;
            assert_eq!(
                v639_compact_auth_status_skipped(status),
                old,
                "status={status}"
            );
            if v639_compact_auth_status_skipped(status) {
                hits += 1;
            }
        }
        assert_eq!(hits, 2);
    }

    // ---- v0.2.644：held 熔断窗口判定抽成纯函数 v644_compact_hold_window_active ----
    #[test]
    fn v644_compact_hold_window_active_branches_match_inline_and_edges() {
        use super::v644_compact_hold_window_active;
        const W: u64 = COMPACT_HELD_FOR_MS; // 300_000
        // 常量核对：5 * 60 * 1000 = 300_000。
        assert_eq!(W, 300_000);
        assert_eq!(COMPACT_HELD_FOR_MS, 5 * 60 * 1000);
        // 手算：last=1000，差 299_999 仍在窗口内；差恰等 300_000 到期；再大 1 也到期。
        assert!(v644_compact_hold_window_active(1000 + W - 1, 1000));
        assert!(!v644_compact_hold_window_active(1000 + W, 1000));
        assert!(!v644_compact_hold_window_active(1000 + W + 1, 1000));
        // 差 0 在窗口内；时钟回拨（now < last）饱和为 0 → 在窗口内。
        assert!(v644_compact_hold_window_active(1000, 1000));
        assert!(v644_compact_hold_window_active(999, 1000));
        assert!(v644_compact_hold_window_active(0, 1000));
        assert!(v644_compact_hold_window_active(0, u64::MAX));
        assert!(v644_compact_hold_window_active(500, u64::MAX - 10));
        // u64 边界：last=0 时 now=W-1 在窗内、now=W 到期；last=u64::MAX-10 可表示的差至多 10 → 在窗内。
        assert!(v644_compact_hold_window_active(W - 1, 0));
        assert!(!v644_compact_hold_window_active(W, 0));
        assert!(v644_compact_hold_window_active(u64::MAX, u64::MAX - 10));
        // now=u64::MAX，last 取使差恰等 W / W-1 / W+1 的三个点（Python 大整数核对）。
        assert_eq!(u64::MAX - W, 18_446_744_073_709_251_615);
        assert!(!v644_compact_hold_window_active(u64::MAX, u64::MAX - W));
        assert!(v644_compact_hold_window_active(u64::MAX, u64::MAX - (W - 1)));
        assert!(!v644_compact_hold_window_active(u64::MAX, u64::MAX - (W + 1)));
        // 逐对对照旧内联式：now 7 × last 9 = 63 组，并核对命中计数（每行 last=0 列仅 now<W 命中）。
        let nows = [0u64, 1, 1000, W - 1, W, W + 1, u64::MAX];
        let lasts = [
            0u64,
            1,
            1000,
            W - 1,
            W,
            W + 1,
            u64::MAX - W,
            u64::MAX - (W - 1),
            u64::MAX,
        ];
        let mut cases = 0usize;
        let mut hits = 0usize;
        for now in nows {
            for last in lasts {
                let old = now.saturating_sub(last) < W;
                let got = v644_compact_hold_window_active(now, last);
                assert_eq!(got, old, "now={now} last={last}");
                if got {
                    hits += 1;
                }
                cases += 1;
            }
        }
        assert_eq!(cases, 63);
        // 手算命中数（Python 大整数逐行核对）：now<=W-1 的 4 行各 9 个全命中（差 < W 或回拨归 0）
        // → 36；now=W 行仅 last=0 差恰等 W 不命中 → 8；now=W+1 行 last=0/1 不命中 → 7；
        // now=u64::MAX 行 last=0,1,1000,W-1,W,W+1 差极大不命中、last=M-W 差恰等 W 不命中，
        // 仅 last=M-(W-1)（差 W-1）与 last=M（差 0）命中 → 2。合计 36+8+7+2 = 53。
        assert_eq!(hits, 53);
        // 重复调用稳定性：同输入 3 次一致。
        for _ in 0..3 {
            assert!(v644_compact_hold_window_active(1000 + W - 1, 1000));
            assert!(!v644_compact_hold_window_active(1000 + W, 1000));
            assert!(v644_compact_hold_window_active(0, u64::MAX));
        }
        // 入口串联核对：guard 三次失败后，T0+2000 起在窗口内被熔断、恰到期放行。
        let (g, key) = guard_with_failures(3, "boom");
        let last = T0 + 2000;
        let expect_held = v644_compact_hold_window_active(last + W - 1, last);
        assert!(expect_held);
        assert!(g.held(&key, "m", last + W - 1).is_some());
        assert!(!v644_compact_hold_window_active(last + W, last));
        assert!(g.held(&key, "m", last + W).is_none());
    }

    // ---- v0.2.659：go_dur 的「分+秒 / 纯秒」形态判定抽成纯函数 v659_go_dur_uses_minutes ----
    #[test]
    fn v659_go_dur_uses_minutes_matches_inline_and_edges() {
        // 手算：0..=59 纯秒；60 起「分+秒」。
        assert!(!v659_go_dur_uses_minutes(0));
        assert!(!v659_go_dur_uses_minutes(1));
        assert!(!v659_go_dur_uses_minutes(58));
        assert!(!v659_go_dur_uses_minutes(59));
        assert!(v659_go_dur_uses_minutes(60));
        assert!(v659_go_dur_uses_minutes(61));
        assert!(v659_go_dur_uses_minutes(300));
        assert!(v659_go_dur_uses_minutes(3600));
        // u64 边界：极大值不 panic、不溢出，稳判 true。
        assert!(v659_go_dur_uses_minutes(u64::MAX));
        assert!(v659_go_dur_uses_minutes(u64::MAX - 1));
        // 逐值对照旧内联式 `secs >= 60`，并统计命中数。
        let vals = [
            0u64,
            1,
            30,
            58,
            59,
            60,
            61,
            119,
            120,
            300,
            3599,
            3600,
            u64::MAX - 1,
            u64::MAX,
        ];
        let mut cases = 0usize;
        let mut uses_min = 0usize;
        for secs in vals {
            let old = secs >= 60;
            assert_eq!(v659_go_dur_uses_minutes(secs), old, "secs={secs}");
            if v659_go_dur_uses_minutes(secs) {
                uses_min += 1;
            }
            cases += 1;
        }
        // 手算：vals 前 5 项（0/1/30/58/59）为纯秒，其余 9 项（60..=u64::MAX）为分+秒。
        assert_eq!(cases, 14);
        assert_eq!(uses_min, 9);
        // 入口串联：go_dur 两种形态边界不变。
        assert_eq!(go_dur(59), "59s");
        assert_eq!(go_dur(60), "1m0s");
        assert_eq!(go_dur(61), "1m1s");
    }
}
