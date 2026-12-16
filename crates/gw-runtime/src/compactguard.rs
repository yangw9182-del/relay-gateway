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

use std::collections::HashMap;
use std::sync::Mutex;

/// 连续失败到这个次数才熔断。
pub const COMPACT_FAILS_MOST: u32 = 3;
/// 熔断保持时长（也是「连续」的判定窗口）：5 分钟。
pub const COMPACT_HELD_FOR_MS: u64 = 5 * 60 * 1000;
/// 记下来的失败原因最多留这么多个**字节**。
pub const WHY_MOST: usize = 300;

/// 一条对话的压缩身份：`model` + NUL + `prompt_cache_key`。
///
/// `prompt_cache_key` 为空（或请求根本不是压缩）就返回空串——空串在本模块里就是
/// 「不计数、不熔断」，调用方据此跳过全部逻辑。
pub fn compact_key(model: &str, prompt_cache_key: &str) -> String {
    if prompt_cache_key.is_empty() {
        return String::new();
    }
    format!("{model}\u{0}{prompt_cache_key}")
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

/// Go 的 `time.Duration.String()` 常见形态：`5m0s` / `4m12s` / `59s`。
///
/// 上游把剩余时间直接塞进那句话里，跟着 Go 的写法能让两边的错误文案一致。
fn go_dur(secs: u64) -> String {
    if secs >= 60 {
        format!("{}m{}s", secs / 60, secs % 60)
    } else {
        format!("{secs}s")
    }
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
        if since >= COMPACT_HELD_FOR_MS {
            return None;
        }
        let left_ms = COMPACT_HELD_FOR_MS - since;
        // 四舍五入到秒，与 Go 的 `Duration.Round(time.Second)` 一致。
        let left_secs = (left_ms + 500) / 1000;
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
        if key.is_empty() || status == 401 || status == 403 {
            return;
        }
        let why = why_cut(why);
        let Ok(mut m) = self.m.lock() else {
            return;
        };
        let mut c = m.remove(key).unwrap_or_default();
        // 距上一次失败已经超过窗口，那就不算「连续」，从 1 重新数。
        if now_ms.saturating_sub(c.last) >= COMPACT_HELD_FOR_MS {
            c.n = 0;
        }
        c.n = c.n.saturating_add(1);
        c.last = now_ms;
        c.why = why;
        m.insert(key.to_string(), c);
        // 顺手清掉已经过期的条目：不清理的话这张表只增不减。
        m.retain(|_, v| now_ms.saturating_sub(v.last) < COMPACT_HELD_FOR_MS);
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
}
