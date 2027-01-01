//! 压缩（compaction）请求识别：分层移植 magpie `internal/gateway/compacting.go`（pin `7eb2342`）。
//!
//! 各个 agent 在上下文快满时，会发一条「把这段对话总结成摘要」的请求。它的形状
//! 与普通对话请求完全一样（同一模型、同一接口、同一套 system/messages），所以
//! 在不看内容之前，网关根本分不出哪条是压缩请求。上游的识别办法是**只认各家
//! agent 自己写死的那几句开场白**：
//!
//! - 有的 agent 把压缩指令放在 **system** 最前面（Claude Code、OpenCode、Pi、
//!   Gemini CLI、Qwen Code、Minis、Kimi Code、Alma 首次/二次合并）；
//! - 有的放在**最后一条 user 消息**里（Codex、Kimi Code、Minis、Alma、DeepSeek
//!   Harness），其中 Minis 还要求消息以 `Compact this conversation into a context
//!   summary:` 开头之后在正文里带上指令。
//!
//! ## 为什么只在前 2048 字节里找
//!
//! agent 发压缩指令前可能会带上自己的前导：Claude Code 的 billing header / 身份行、
//! 一句 `CRITICAL: Respond with TEXT ONLY` 之类的开场白，实测约 420 字节。但再往里
//! 就是**引用**了——agent 每轮会把自己的记忆、笔记、或者用户正在谈论的内容塞进
//! system；如果在那儿找到「把对话总结一下」这句话，那只是在谈论压缩，不是压缩
//! 请求本身。所以上游定了一个硬边界 [`COMPACT_LEAD`] = 2048 字节：命中位置必须
//! `0 <= idx <= 2048`，更靠后的一律不算。
//!
//! ## 本模块只做识别，不做路由
//!
//! `magpie` 拿识别结果去做模型规则分流（把压缩请求送到便宜/长上下文的号）；本地
//! 网关目前没有「模型规则表」，所以本轮把它接在两处已有机制上：
//!
//! 1. `relay.rs` 的用量账本：命中时在 `usage_ledger.extra` 里标
//!    `"purpose": "compact"`（不命中时不加字段，旧记录逐字节不变）；
//! 2. 压缩请求本质是「把整段对话缩成文字摘要」，历史截图对摘要毫无信息增益却最
//!    容易撑爆单请求上限：命中且该站上限已知时，`within_cap` 走全部图像剔除路径
//!    （见 `bodycap::without_images`）。
//!
//! 两个消费点都只在命中时才有行为变化，不命中时逐字节等价旧路径。

use serde_json::Value;

/// 命中压缩请求时写进账本 `extra.purpose` 的值（与上游 `KindCompact` 同字）。
pub const KIND_COMPACT: &str = "compact";

/// 前导容忍上限（字节）：压缩指令的开头必须落在文本前 2048 字节内。
///
/// `leads` 用字节下标比较（与 Go `strings.Index` 一致），所以设成 `usize` 字节数。
pub const COMPACT_LEAD: usize = 2048;

/// 各 agent 在 **system prompt** 开头写死的压缩指令（按上游顺序，不得乱序）。
pub const COMPACT_SYSTEMS: [&str; 9] = [
    // Claude Code 2.1（旧版）/ OpenCode 之前
    "You are a helpful AI assistant tasked with summarizing conversations.",
    // OpenCode
    "You are a context summarization agent.",
    // Pi
    "You are a context summarization assistant.",
    // Gemini CLI
    "You are a specialized system component responsible for distilling chat history into a structured XML <state_snapshot>",
    // Qwen Code
    "You are the component that summarizes a conversation when its context window is about to overflow.",
    // Minis
    "You are a context compaction engine. Your summary will REPLACE the original messages in the conversation context window.",
    // Kimi Code
    "You are a helpful assistant that compacts conversation context.",
    // Alma 首次压缩
    "You are compacting a long conversation so it can continue WITHOUT losing context.",
    // Alma 二次合并
    "You are UPDATING an existing conversation summary with new activity so the conversation can continue WITHOUT losing context.",
];

/// 一条放在**最后一条 user 消息**里的压缩指令。
///
/// `opens` 为空：只要指令出现在文本前 [`COMPACT_LEAD`] 字节内就算命中。
/// `opens` 非空：文本（去掉开头空白后）必须以 `opens` 开头，**并且**正文里包含
/// `ask`——用来覆盖 Minis 这种「先写一句固定引子，再贴整段对话，最后才给指令」的形状。
#[derive(Clone, Copy, Debug)]
pub struct CompactAsk {
    pub ask: &'static str,
    pub opens: &'static str,
}

/// 各 agent 在最后一条 user 消息里写死的压缩指令（按上游顺序）。
pub const COMPACT_ASKS: [CompactAsk; 7] = [
    // Claude Code /compact 与自动压缩
    CompactAsk {
        ask: "Your task is to create a detailed summary of the conversation so far",
        opens: "",
    },
    // Codex（与 bodycap 的 CODEX_COMPACT_PROMPT 同一句）
    CompactAsk {
        ask: "You are performing a CONTEXT CHECKPOINT COMPACTION.",
        opens: "",
    },
    // Kimi Code
    CompactAsk {
        ask: "You are now given a task to compact this conversation context",
        opens: "",
    },
    // Minis：先固定引子，最后才给指令
    CompactAsk {
        ask: "END OF CONVERSATION TO COMPACT.",
        opens: "Compact this conversation into a context summary:",
    },
    // Alma 二次合并
    CompactAsk {
        ask: "Merge the previous summary with the new conversation.",
        opens: "",
    },
    // Alma 首次压缩
    CompactAsk {
        ask: "Here is the full conversation to compact.",
        opens: "",
    },
    // DeepSeek Harness
    CompactAsk {
        ask: "You are now acting as a compaction engine for this AI coding assistant.",
        opens: "",
    },
];

/// `text` 里能否在 [`COMPACT_LEAD`] 字节以内找到 `p`。
///
/// 与上游 `leads` 同义：`i := strings.Index(text, p); return i >= 0 && i <= compactLead`。
/// 用字节下标（不是字符下标），这样中文前导会更快耗尽预算——与上游在字节层面
/// 计量的口径一致。
pub fn leads(text: &str, p: &str) -> bool {
    match text.find(p) {
        Some(i) => v595_lead_fits(i),
        None => false,
    }
}

/// v0.2.595：命中字节下标是否落在 [`COMPACT_LEAD`] 窗口内（纯函数）。
///
/// 闭区间 `idx <= COMPACT_LEAD`（0 与 2048 均算命中，2049 不算）；纯比较不溢出。
fn v595_lead_fits(idx: usize) -> bool {
    idx <= COMPACT_LEAD
}


/// v0.2.655：`ask_in_user_text` 的 Minis 形状命中判定
/// `text.trim_start().starts_with(opens) && text.contains(ask)` 抽成纯函数（无副作用、无全局状态）。
/// 先去前导空白再比 `opens` 前缀，且正文包含 `ask`；`opens` 为空时 `starts_with("")` 恒真，
/// 退化为 `text.contains(ask)`；不 trim 尾部、只去前导空白；多字节/空串/超长输入均安全；
/// 纯切片前缀/子串判断，不参与算术、无溢出、无非有限值路径，与旧内联式逐位一致。
pub fn v655_opens_ask_match(text: &str, opens: &str, ask: &str) -> bool {
    // v0.2.655：去前导空白后以 opens 开头且包含 ask 才算命中。
    text.trim_start().starts_with(opens) && text.contains(ask)
}

/// 最后一条 user 消息的「文本部分」里有没有命中任何一条 [`COMPACT_ASKS`]。
fn ask_in_user_text(text: &str) -> bool {
    for a in COMPACT_ASKS {
        if a.opens.is_empty() {
            if leads(text, a.ask) {
                return true;
            }
        } else if v655_opens_ask_match(text, a.opens, a.ask) {
            // v0.2.655：opens 引子 + ask 正文命中判定走纯函数 v655_opens_ask_match（逐位一致）。
            return true;
        }
    }
    false
}

/// 从 `content`（字符串或 part 数组）里取出纯文本部分并逐条判 ask。
///
/// - 字符串：整段就是一条文本；
/// - 数组：只看 `type == "text"`（或没有 `type` 但带 `text` 字段）且 `text` 是字符串
///   的 part；`tool_result` / `image_url` 等非文本块不参与（工具回灌不是用户写的）。
fn user_content_is_compact(content: &Value) -> bool {
    match content {
        Value::String(s) => ask_in_user_text(s),
        Value::Array(parts) => {
            for p in parts {
                let ty = p
                    .get("type")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("text");
                // v0.2.554：类型名按 ASCII 大小写无关（`TEXT`/`Text` 与 `text` 同义）。
                // v0.2.557：先 trim 首尾空白（`" text "` 与 `"text"` 同义），无空白逐字节不变。
                if !ty.eq_ignore_ascii_case("text") {
                    continue;
                }
                if let Some(t) = p.get("text").and_then(Value::as_str) {
                    if ask_in_user_text(t) {
                        return true;
                    }
                }
            }
            false
        }
        _ => false,
    }
}

/// 把 system 字段（字符串 / 字符串数组 / part 数组 / 带 text 的对象）折成一段文本。
///
/// 上游 `Request.System` 是单个字符串；本地 Chat 口径里 system 可能是字符串，
/// 也可能是 `[{type:"text", text}]` 或 `["..."]`。逐块用换行拼接后再做 `leads`，
/// 只要某一块命中就等价于命中原文本（拼接不会让一块里的字符位置变远超过块前
/// 的总长，而前导块很短，仍落在 2048 窗口内）。
fn system_text(sys: &Value) -> String {
    fn push_text(v: &Value, out: &mut String) {
        match v {
            Value::String(s) => {
                out.push_str(s);
                out.push('\n');
            }
            Value::Array(a) => {
                for x in a {
                    push_text(x, out);
                }
            }
            Value::Object(o) => {
                if let Some(t) = o.get("text").and_then(Value::as_str) {
                    out.push_str(t);
                    out.push('\n');
                }
            }
            _ => {}
        }
    }
    let mut out = String::new();
    push_text(sys, &mut out);
    out
}

/// 这个（Chat 口径的）请求体是不是一条压缩请求？
///
/// 判据与上游 `compacting(req *Request) bool` 一致：
///
/// 1. 非对象 → 不是；
/// 2. system 命中任一 [`COMPACT_SYSTEMS`] → 是；
/// 3. 否则从 `messages` **倒序**找第一条 `role == "user"` 的消息，找到就停（只看这
///    一条），它的文本部分命中任一 [`COMPACT_ASKS`] → 是；
/// 4. 否则不是。
pub fn compacting(body: &Value) -> bool {
    let Some(obj) = body.as_object() else {
        return false;
    };
    // system 的两种落位：独立字段（Anthropic 口径进本模块时的形状），或 Chat
    // 口径里 `messages` 开头那几条 `role == "system"` 的消息（本地 relay 拿到
    // 的永远是后者，因为 `normalize_wire_payload` 已把任何 wire 折成 Chat）。
    let mut sys_text = String::new();
    if let Some(sys) = obj.get("system") {
        sys_text = system_text(sys);
    }
    let Some(Value::Array(msgs)) = obj.get("messages") else {
        for p in COMPACT_SYSTEMS {
            if leads(&sys_text, p) {
                return true;
            }
        }
        return false;
    };
    for m in msgs {
        let role = m
            .get("role")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        // v0.2.554：角色名按 ASCII 大小写无关（`System`/`SYSTEM` 视作系统消息）。
        // v0.2.557：先 trim 首尾空白（`" system "` 视作系统消息），无空白逐字节不变。
        if !role.eq_ignore_ascii_case("system") {
            continue;
        }
        if let Some(c) = m.get("content") {
            sys_text.push_str(&system_text(c));
        }
    }
    for p in COMPACT_SYSTEMS {
        if leads(&sys_text, p) {
            return true;
        }
    }
    for m in msgs.iter().rev() {
        let role = m
            .get("role")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        // v0.2.554：角色名按 ASCII 大小写无关（`User`/`USER` 视作用户消息）。
        // v0.2.557：先 trim 首尾空白（`" user "` 视作用户消息），无空白逐字节不变。
        if !role.eq_ignore_ascii_case("user") {
            continue;
        }
        // 找到第一条（从末尾数）user 消息就 break：压缩指令一定在最新一条里，
        // 更早的 user 消息是历史，不是这次的指令。
        if let Some(c) = m.get("content") {
            return user_content_is_compact(c);
        }
        return false;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sys_chat(system: &str, messages: Value) -> Value {
        json!({"model": "m", "system": system, "messages": messages})
    }

    // v0.2.655：构造在开头 2048 字节内包含 ask 的文本（供 opens/ask 对照样本用）。
    fn lead_containing(ask: &str) -> String {
        format!("前导 {ask} 尾巴")
    }

    #[test]
    fn every_system_prompt_is_recognised() {
        for p in COMPACT_SYSTEMS {
            let body = sys_chat(p, json!([]));
            assert!(compacting(&body), "system 未命中: {p}");
        }
    }

    #[test]
    fn every_user_ask_is_recognised() {
        for a in COMPACT_ASKS {
            let text = if a.opens.is_empty() {
                a.ask.to_string()
            } else {
                format!("{}\n\n...整段对话...\n\n{}", a.opens, a.ask)
            };
            let body = json!({
                "model": "m",
                "messages": [{"role": "user", "content": text}]
            });
            assert!(compacting(&body), "ask 未命中: {}", a.ask);
        }
    }

    #[test]
    fn opens_mode_requires_the_prefix_and_the_ask() {
        let minis = COMPACT_ASKS[3];
        // 只带 ask 不带引子：不算（与 opens=="" 的形状区分开）
        let only_ask = json!({
            "messages": [{"role": "user", "content": format!("前言 {}", minis.ask)}]
        });
        assert!(!compacting(&only_ask));
        // 引子在开头但整段里没有 ask：不算
        let only_opens = json!({
            "messages": [{"role": "user", "content": minis.opens}]
        });
        assert!(!compacting(&only_opens));
        // 引子前有空白：trim_start 后仍算
        let padded = json!({
            "messages": [{"role": "user", "content": format!("\n  {}\n询问 {}\n", minis.opens, minis.ask)}]
        });
        assert!(compacting(&padded));
        // 引子不在开头（前面还有别的话）：不算
        let middle = json!({
            "messages": [{"role": "user", "content": format!("hi {}", minis.opens)}]
        });
        assert!(!compacting(&middle));
    }

    #[test]
    fn lead_boundary_is_2048_bytes() {
        let ask = COMPACT_ASKS[0].ask;
        // 恰好 2048 字节前导：命中位置 == 2048，算
        let pad2048 = "x".repeat(COMPACT_LEAD);
        let body2048 = json!({
            "messages": [{"role": "user", "content": format!("{pad2048}{ask}")}]
        });
        assert!(compacting(&body2048));
        // 2049 字节前导：命中位置 == 2049，不算
        let pad2049 = "x".repeat(COMPACT_LEAD + 1);
        let body2049 = json!({
            "messages": [{"role": "user", "content": format!("{pad2049}{ask}")}]
        });
        assert!(!compacting(&body2049));
    }

    #[test]
    fn only_the_latest_user_message_counts() {
        let ask = COMPACT_ASKS[1].ask;
        // 倒数第二条 user 带压缩指令，最后一条 user 是普通问题：不算
        let body = json!({
            "messages": [
                {"role": "user", "content": ask},
                {"role": "assistant", "content": "好的"},
                {"role": "user", "content": "帮我看一下这个报错"}
            ]
        });
        assert!(!compacting(&body));
        // 最后一条 user 带指令：算
        let body2 = json!({
            "messages": [
                {"role": "user", "content": "旧问题"},
                {"role": "assistant", "content": "旧回答"},
                {"role": "user", "content": ask}
            ]
        });
        assert!(compacting(&body2));
    }

    #[test]
    fn last_message_without_content_or_non_user_is_not_compact() {
        let ask = COMPACT_ASKS[1].ask;
        // 最后一条是 assistant（里面引用了一句 ask）：倒序第一、二条都不是 user 之前
        // 找到的最后一条 user 是普通消息 → 不算
        let body = json!({
            "messages": [
                {"role": "user", "content": "你好"},
                {"role": "assistant", "content": ask}
            ]
        });
        assert!(!compacting(&body));
        // 最后一条 user 没有 content 字段：不算
        let body2 = json!({
            "messages": [{"role": "user"}]
        });
        assert!(!compacting(&body2));
    }

    #[test]
    fn tool_result_password_is_not_a_user_ask() {
        let ask = COMPACT_ASKS[1].ask;
        // 内容数组里只有 tool_result 块（工具回灌），即便它的 content 里带 ask 也不算
        let body = json!({
            "messages": [{
                "role": "user",
                "content": [{"type": "tool_result", "tool_use_id": "x", "content": ask}]
            }]
        });
        assert!(!compacting(&body));
        // Anthropic 形状：user 消息里同时有 text 块与 tool_result 块，text 命中算
        let body2 = json!({
            "messages": [{
                "role": "user",
                "content": [
                    {"type": "tool_result", "tool_use_id": "x", "content": "输出"},
                    {"type": "text", "text": ask}
                ]
            }]
        });
        assert!(compacting(&body2));
    }

    #[test]
    fn part_array_and_string_content_agree() {
        let ask = COMPACT_ASKS[0].ask;
        let arr = json!({
            "messages": [{
                "role": "user",
                "content": [{"type": "text", "text": format!("前言 {ask}")}]
            }]
        });
        assert!(compacting(&arr));
    }

    #[test]
    fn system_array_of_text_blocks_is_recognised() {
        let p = COMPACT_SYSTEMS[1];
        let body = json!({
            "system": [
                {"type": "text", "text": "身份前导"},
                {"type": "text", "text": p}
            ],
            "messages": []
        });
        assert!(compacting(&body));
        // 纯字符串数组也认
        let body2 = json!({"system": ["前导", p], "messages": []});
        assert!(compacting(&body2));
    }

    #[test]
    fn ordinary_chat_is_never_compact() {
        let body = json!({
            "model": "claude-sonnet-4-5",
            "system": "You are a helpful coding assistant.",
            "messages": [
                {"role": "user", "content": "帮我把这段 Rust 代码重构一下"},
                {"role": "assistant", "content": "好的"},
                {"role": "user", "content": "再加个单元测试"}
            ]
        });
        assert!(!compacting(&body));
        // 空对象 / null / 数组：都不是
        assert!(!compacting(&json!({})));
        assert!(!compacting(&Value::Null));
        assert!(!compacting(&json!([1, 2, 3])));
        // 只有 system 没有 messages，且 system 不是压缩指令
        assert!(!compacting(&json!({"system": "普通助手", "messages": []})));
    }

    #[test]
    fn ask_far_inside_a_quoted_conversation_is_not_compact() {
        // 用户把一段很长的日志贴进来，日志里恰好含 ask：命中位置超过 2048 → 不算
        let ask = COMPACT_ASKS[1].ask;
        let log = format!("{} {ask}", "y".repeat(COMPACT_LEAD + 10));
        let body = json!({
            "messages": [{"role": "user", "content": log}]
        });
        assert!(!compacting(&body));
    }

    #[test]
    fn leads_uses_byte_offsets() {
        // "中" 在 UTF-8 里占 3 字节：683 个 "中" = 2049 字节 > 2048，不算
        let lead = "中".repeat(683);
        assert_eq!(lead.len(), 2049);
        assert!(!leads(&format!("{lead}X"), "X"));
        // 682 个 "中" = 2046 字节 + "ab" → "b" 在 2047 字节处，算
        let lead2 = "中".repeat(682);
        assert!(leads(&format!("{lead2}ab"), "b"));
    }

    // ---- §4.411：compact.rs 三个纯测试直测 leads 字节窗口与 ask_in_user_text 的 opens 分支、user_content_is_compact 与 system_text 的 part/嵌套形态，以及 compacting 的 system 消息折叠、非对象/非数组回落与最新 user 缺 content 即停 ----
    #[test]
    fn leads_and_ask_in_user_text_direct_boundaries() {
        assert!(leads("abc", "a"));
        assert!(leads("abc", "abc"));
        assert!(leads("abc", ""));
        assert!(!leads("abc", "abcd"));
        assert!(!leads("", "x"));
        let at_edge = format!("{}NEEDLE", "x".repeat(COMPACT_LEAD));
        assert!(leads(&at_edge, "NEEDLE"));
        let over1 = format!("{}NEEDLE", "x".repeat(COMPACT_LEAD + 1));
        assert!(!leads(&over1, "NEEDLE"));
        // 首次出现超窗时不看后面的第二次出现。
        let twice = format!("{}NEEDLE_NEEDLE", "x".repeat(COMPACT_LEAD + 1));
        assert!(!leads(&twice, "NEEDLE"));
        // 首次出现恰在窗内、第二次在窗外仍算命中首次。
        let first_ok = format!("NEEDLE{}NEEDLE", "x".repeat(COMPACT_LEAD));
        assert!(leads(&first_ok, "NEEDLE"));
        // 字节偏移不是字符偏移：683 个汉字 2049 字节超窗，682 个 2046 字节 + "ab" 时 b 在 2047。
        let han683 = "中".repeat(683);
        assert_eq!(han683.len(), 2049);
        assert!(!leads(&format!("{han683}X"), "X"));
        let han682 = "中".repeat(682);
        assert_eq!(han682.len(), 2046);
        assert!(leads(&format!("{han682}ab"), "b"));
        assert!(leads(&format!("{han682}a"), "a"));
        assert!(leads(&format!("{han682}abc"), "c"));
        assert!(!leads(&format!("{han682}abcd"), "d"));
        // 首个出现恰在 2047（含多字节前导）算，2048 算，2049 不算。
        assert!(leads(&format!("{}a", "x".repeat(COMPACT_LEAD + 1)), "x"));
        assert!(leads(&format!("{}x", "y".repeat(COMPACT_LEAD)), "x"));
        assert!(!leads(&format!("{}x", "y".repeat(COMPACT_LEAD + 1)), "x"));

        // ask_in_user_text：opens 为空时只看 leads 窗口。
        for a in COMPACT_ASKS {
            if a.opens.is_empty() {
                assert!(ask_in_user_text(a.ask), "{}", a.ask);
                assert!(
                    ask_in_user_text(&format!("{}{}", "p".repeat(COMPACT_LEAD), a.ask)),
                    "{}",
                    a.ask
                );
                assert!(
                    !ask_in_user_text(&format!("{} {}x", "p".repeat(COMPACT_LEAD + 1), a.ask)),
                    "{}",
                    a.ask
                );
            }
        }
        let minis = COMPACT_ASKS[3];
        assert!(!minis.opens.is_empty());
        // opens 分支：trim_start 后以 opens 开头且正文任意位置含 ask（不受 2048 字节限制）。
        assert!(ask_in_user_text(&format!("{}\n{}", minis.opens, minis.ask)));
        assert!(!ask_in_user_text(&format!(" \t\n\r {}", minis.opens)));
        let long_body = format!(
            "{}\n{}\n{}",
            minis.opens,
            "z".repeat(COMPACT_LEAD + 100),
            minis.ask
        );
        assert!(ask_in_user_text(&long_body));
        // 先 ask 后 opens 不算（opens 必须在开头）。
        assert!(!ask_in_user_text(&format!(
            "{}\n{}",
            minis.ask, minis.opens
        )));
        // 只有 opens 没 ask、只有 ask 没 opens 都不算。
        assert!(!ask_in_user_text(minis.opens));
        assert!(!ask_in_user_text(minis.ask));
        // opens 前有任何非空白字符都不算。
        assert!(!ask_in_user_text(&format!(
            "hi {}\n{}",
            minis.opens, minis.ask
        )));
        assert!(!ask_in_user_text(""));
        assert!(!ask_in_user_text("   "));
        // opens 为空那条若把 ask 放在 2048 窗内任意位置也命中。
        let claude = COMPACT_ASKS[0];
        assert!(ask_in_user_text(&format!("前缀 {}", claude.ask)));
        assert!(!ask_in_user_text(&format!(
            "{} {}",
            "q".repeat(COMPACT_LEAD + 1),
            claude.ask
        )));
    }

    #[test]
    fn user_content_is_compact_and_system_text_direct_edges() {
        use serde_json::json;
        let ask = COMPACT_ASKS[0].ask;
        // 字符串直通。
        assert!(user_content_is_compact(&json!(ask)));
        assert!(user_content_is_compact(&json!(format!("前言 {ask}"))));
        assert!(!user_content_is_compact(&json!("普通问题")));
        // 非字符串/数组直接假。
        assert!(!user_content_is_compact(&Value::Null));
        assert!(!user_content_is_compact(&json!(123)));
        assert!(!user_content_is_compact(&json!(true)));
        assert!(!user_content_is_compact(&json!({"text": ask})));
        // 数组：缺 type 视为 text；type 为 null/数字/非字符串也走默认 text。
        assert!(user_content_is_compact(&json!([{"text": ask}])));
        assert!(user_content_is_compact(
            &json!([{"type": null, "text": ask}])
        ));
        assert!(user_content_is_compact(&json!([{"type": 7, "text": ask}])));
        // 第一个元素不匹配时继续往后看。
        assert!(user_content_is_compact(&json!([
            {"type": "image_url", "image_url": {"url": "x"}},
            {"type": "text", "text": "no"},
            {"type": "text", "text": ask}
        ])));
        // 非 text 类型（tool_result/image/未知）跳过，即便 text 字段里带 ask。
        assert!(!user_content_is_compact(&json!([
            {"type": "tool_result", "text": ask, "content": ask},
            {"type": "image", "text": ask}
        ])));
        // text 不是字符串的 part 跳过。
        assert!(!user_content_is_compact(&json!([
            {"type": "text", "text": 42},
            {"type": "text", "text": null},
            {"type": "text"}
        ])));
        // 数组里混入非对象项不 panic。
        assert!(!user_content_is_compact(&json!([1, "x", null, [ask]])));
        assert!(user_content_is_compact(
            &json!([7, {"type": "text", "text": ask}])
        ));
        assert!(!user_content_is_compact(&json!([])));

        // system_text：字符串、数组、对象、嵌套数组、非文本项。
        assert_eq!(system_text(&json!("hello")), "hello\n");
        assert_eq!(system_text(&json!("")), "\n");
        assert_eq!(system_text(&json!(null)), "");
        assert_eq!(system_text(&json!(7)), "");
        assert_eq!(system_text(&json!("a")), "a\n");
        assert_eq!(system_text(&json!(["a", "b"])), "a\nb\n");
        assert_eq!(
            system_text(&json!([{"type": "text", "text": "t1"}, {"text": "t2"}])),
            "t1\nt2\n"
        );
        assert_eq!(system_text(&json!({"type": "x", "text": "only"})), "only\n");
        assert_eq!(system_text(&json!({"type": "x", "text": 9})), "");
        assert_eq!(system_text(&json!({"no_text": "x"})), "");
        assert_eq!(
            system_text(&json!(["a", ["b", [{"text": "c"}]], {"text": "d"}, 1, null])),
            "a\nb\nc\nd\n"
        );
        assert_eq!(system_text(&json!(["{not object}"])), "{not object}\n");
        // 递归数组里的字符串同样每个后面都拼换行。
        assert_eq!(system_text(&json!([[], ["x"], []])), "x\n");
        assert_eq!(system_text(&json!([])), "");
    }

    #[test]
    fn compacting_system_messages_roles_and_user_fallback_direct_edges() {
        use serde_json::json;
        let p = COMPACT_SYSTEMS[2];
        let ask = COMPACT_ASKS[1].ask;
        // 非对象全部假。
        assert!(!compacting(&Value::Null));
        assert!(!compacting(&json!(true)));
        assert!(!compacting(&json!("str")));
        assert!(!compacting(&json!(42)));
        assert!(!compacting(&json!([])));
        assert!(!compacting(&json!([{"system": p}])));
        // 无 messages 字段：只查 system 字段。
        assert!(compacting(&json!({"system": p})));
        assert!(compacting(&json!({"system": ["身份", p]})));
        assert!(!compacting(&json!({"system": "普通"})));
        assert!(!compacting(&json!({})));
        // messages 不是数组（字符串/对象/null）：也走同一分支，只查 system。
        assert!(compacting(&json!({"system": p, "messages": "bad"})));
        assert!(!compacting(&json!({"messages": "user" })));
        assert!(!compacting(&json!({"messages": null})));
        assert!(!compacting(
            &json!({"messages": {"role": "user", "content": ask}})
        ));
        // system 字段非命中，但 role=system 的消息（可多条、可不在开头）折叠后命中。
        assert!(compacting(&json!({
            "system": "普通",
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": "ok"},
                {"role": "system", "content": p}
            ]
        })));
        assert!(compacting(&json!({
            "system": ["a", [{"text": "b"}]],
            "messages": [
                {"role": "system", "content": [{"type": "text", "text": "c"}, {"text": p}]},
                {"role": "user", "content": "hi"}
            ]
        })));
        // 拼出来的文本命中位置 > 2048 时不算。
        assert!(!compacting(&json!({
            "system": "s".repeat(COMPACT_LEAD),
            "messages": [
                {"role": "system", "content": "t"},
                {"role": "system", "content": format!("{}x", p)}
            ]
        })));
        // role=system 但无 content/非对象消息被跳过不崩溃；后续 user 仍照常查 ask。
        assert!(compacting(&json!({
            "messages": [
                {"role": "system"},
                7,
                {"role": "system", "content": null},
                {"role": "user", "content": ask}
            ]
        })));
        // 查找 role 缺失/非字符串的消息被跳过；最新 user 之前的 system 里带 ask 不算（ask 只看 user）。
        assert!(!compacting(&json!({
            "messages": [
                {"role": "system", "content": ask},
                {"user": 1},
                {"role": 9, "content": ask},
                {"role": "assistant", "content": "ok"}
            ]
        })));
        // 最新 user 无 content：立即返回 false，不看更早的 user。
        assert!(!compacting(&json!({
            "messages": [
                {"role": "user", "content": ask},
                {"role": "user"}
            ]
        })));
        // 最新 user 的 content 为 null / 数字：false，即便上一条 user 带 ask。
        assert!(!compacting(&json!({
            "messages": [
                {"role": "user", "content": ask},
                {"role": "user", "content": null}
            ]
        })));
        assert!(!compacting(&json!({
            "messages": [
                {"role": "user", "content": ask},
                {"role": "user", "content": 5}
            ]
        })));
        // 最新 user 是 part 数组：text part 命中算，仅 tool_result 算 false。
        assert!(compacting(&json!({
            "messages": [
                {"role": "user", "content": [{"type": "text", "text": format!("hi {ask}")}]}
            ]
        })));
        assert!(!compacting(&json!({
            "messages": [
                {"role": "user", "content": [{"type": "tool_result", "content": ask}]}
            ]
        })));
        // 最新 user 命中 opens 分支（Minis）在 messages 形状下也生效。
        let minis = COMPACT_ASKS[3];
        assert!(compacting(&json!({
            "messages": [
                {"role": "assistant", "content": "空闲"},
                {"role": "user", "content": format!("{}\n{}", minis.opens, minis.ask)}
            ]
        })));
        // 空 messages 数组且 system 未命中：false。
        assert!(!compacting(&json!({"system": "普通", "messages": []})));
        // system 数组 + messages 一同折叠：system 字段后追加 role=system 的正文。
        assert!(compacting(&json!({
            "system": "x".repeat(COMPACT_LEAD - 1),
            "messages": [
                {"role": "system", "content": p}
            ]
        })));
        assert!(!compacting(&json!({
            "system": "x".repeat(COMPACT_LEAD),
            "messages": [
                {"role": "system", "content": p}
            ]
        })));
    }
    // ---------- v0.2.554：role / part.type ASCII 大小写归一 ----------

    #[test]
    fn v554_role_and_part_type_match_ascii_case_insensitively() {
        let p = COMPACT_SYSTEMS[0];
        let ask = COMPACT_ASKS[1].ask;
        // system 字段正常命中，原有路径不变。
        assert!(compacting(&json!({"system": p, "messages": []})));
        // 大写 System 角色消息参与 system 折叠（此前被跳过）。
        assert!(compacting(&json!({
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "System", "content": p}
            ]
        })));
        assert!(!compacting(&json!({
            "messages": [
                {"role": "SYSTEM", "content": "普通提示"},
                {"role": "user", "content": "hi"}
            ]
        })));
        // 大写 USER 是最后一条用户消息：命中 ask。
        assert!(compacting(&json!({
            "messages": [
                {"role": "user", "content": "你好"},
                {"role": "USER", "content": ask}
            ]
        })));
        // 非 user（含大小写变体的 Assistant）仍不命中，回落检查前一条普通 user。
        assert!(!compacting(&json!({
            "messages": [
                {"role": "user", "content": "你好"},
                {"role": "Assistant", "content": ask}
            ]
        })));
        // part type 写 TEXT 仍按文本处理。
        assert!(compacting(&json!({
            "messages": [{
                "role": "user",
                "content": [{"type": "TEXT", "text": ask}]
            }]
        })));
        // 原小写输入结果逐位不变。
        assert!(compacting(&json!({
            "messages": [{"role": "user", "content": ask}]
        })));
    }

    // ---------- v0.2.557：role / part.type 先 trim 首尾空白 ----------
    #[test]
    fn v557_role_and_part_type_trim_whitespace() {
        let p0 = COMPACT_SYSTEMS[0];
        let ask = COMPACT_ASKS[1].ask;
        // 带空白的 system 角色仍折进 system 文本并命中。
        assert!(compacting(&json!({
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": " system\t", "content": p0}
            ]
        })));
        // 仅空白的 system 角色不折入（不命中普通提示）。
        assert!(!compacting(&json!({
            "messages": [
                {"role": "  ", "content": p0},
                {"role": "user", "content": "hi"}
            ]
        })));
        // 带空白的 USER 视为 user，命中最新一条的 ask。
        assert!(compacting(&json!({
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "\nUSER ", "content": ask}
            ]
        })));
        // 带空白的 Assistant 不算 user，不提前命中。
        assert!(!compacting(&json!({
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": " Assistant ", "content": ask}
            ]
        })));
        // part type 带空白按文本块识别。
        assert!(compacting(&json!({
            "messages": [{
                "role": "user",
                "content": [{"type": " TEXT ", "text": ask}]
            }]
        })));
        // tool_result 带空白仍不是文本块。
        assert!(!compacting(&json!({
            "messages": [{
                "role": "user",
                "content": [{"type": " tool_result ", "text": ask}]
            }]
        })));
        // 规范小写输入仍命中。
        assert!(compacting(&json!({
            "messages": [{"role": "user", "content": [{"type": "text", "text": ask}]}]
        })));
    }

    // ---------- v0.2.595：命中下标窗口判定（闭区间 0..=2048） ----------
    #[test]
    fn v595_lead_fits_branches() {
        assert_eq!(COMPACT_LEAD, 2048);
        // 起点与闭区间右端点均算命中。
        assert!(v595_lead_fits(0));
        assert!(v595_lead_fits(1));
        assert!(v595_lead_fits(2047));
        assert!(v595_lead_fits(COMPACT_LEAD));
        // 越界一个字节即不算。
        assert!(!v595_lead_fits(COMPACT_LEAD + 1));
        assert!(!v595_lead_fits(COMPACT_LEAD + 10));
        // 极大下标（含 usize::MAX）纯比较，不溢出、不 panic。
        assert!(!v595_lead_fits(usize::MAX));
        // 与旧式 `i <= COMPACT_LEAD` 逐值一致。
        for i in [0usize, 1, 100, 2047, 2048, 2049, 4096, usize::MAX] {
            assert_eq!(v595_lead_fits(i), i <= COMPACT_LEAD);
        }
        // 与 leads 行为对齐：2048 字节前导命中，2049 字节前导不命中。
        let p = COMPACT_SYSTEMS[0];
        let at_edge = format!("{}{}", "x".repeat(COMPACT_LEAD), p);
        assert!(leads(&at_edge, p));
        let over_edge = "x".repeat(COMPACT_LEAD + 1);
        assert!(!leads(&over_edge, p));
        let obj = json!({
            "fits": v595_lead_fits(COMPACT_LEAD),
            "over": v595_lead_fits(COMPACT_LEAD + 1)
        });
        assert_eq!(obj["fits"].as_bool(), Some(true));
        assert_eq!(obj["over"].as_bool(), Some(false));
    }

    // ---------- v0.2.655：opens 引子 + ask 正文命中判定（分支 + 边界 + 非 ASCII） ----------
    #[test]
    fn v655_opens_ask_match_branches_match_inline_and_edges() {
        use super::v655_opens_ask_match;
        let minis = COMPACT_ASKS[3];
        assert!(!minis.opens.is_empty());
        // 分支断言：前缀 + 正文均满足才命中（前导空白先 trim_start）。
        let hit = format!("  \n {}\n...对话...\n{}", minis.opens, minis.ask);
        assert!(v655_opens_ask_match(&hit, minis.opens, minis.ask));
        assert!(v655_opens_ask_match(
            &format!("{}{}", minis.opens, minis.ask),
            minis.opens,
            minis.ask
        ));
        // 缺 opens 前导（前面有多余非空白字符）→ false，即便正文含 ask。
        assert!(!v655_opens_ask_match(
            &format!("x {} {}", minis.opens, minis.ask),
            minis.opens,
            minis.ask
        ));
        // 只有 opens 没有 ask → false；只有 ask 没 opens → false。
        assert!(!v655_opens_ask_match(minis.opens, minis.opens, minis.ask));
        assert!(!v655_opens_ask_match(minis.ask, minis.opens, minis.ask));
        // opens 为空：starts_with("") 恒真，等价 text.contains(ask)。
        let first = COMPACT_ASKS[0];
        assert_eq!(first.opens, "");
        for text in ["", lead_containing(first.ask).as_str(), "无关文本", "中文"] {
            let old = text.trim_start().starts_with(first.opens) && text.contains(first.ask);
            assert_eq!(v655_opens_ask_match(text, first.opens, first.ask), old);
        }
        // 全部 COMPACT_ASKS 条目与原内联式逐项对照（含空 opens 与非空 opens）。
        let samples = [
            String::from(""),
            String::from("   "),
            minis.opens.to_string(),
            format!("\t\n{}{}", minis.opens, minis.ask),
            format!("{}\n{}", minis.opens, minis.ask),
            format!("前缀{}", minis.ask),
            lead_containing(minis.ask),
            format!(" {}", lead_containing(COMPACT_ASKS[0].ask)),
        ];
        for a in &COMPACT_ASKS {
            for text in &samples {
                let old = if a.opens.is_empty() {
                    text.trim_start().starts_with(a.opens) && text.contains(a.ask)
                } else {
                    text.trim_start().starts_with(a.opens) && text.contains(a.ask)
                };
                assert_eq!(v655_opens_ask_match(text, a.opens, a.ask), old);
            }
        }
        // 非 ASCII 与极端输入：空 ask 恒被 contains 命中；多字节前缀不切坏 UTF-8。
        assert!(v655_opens_ask_match("任何文本", "", ""));
        assert!(!v655_opens_ask_match("任何文本", "开头", "文本"));
        assert!(v655_opens_ask_match("  开头中文正文", "开头", "中文"));
        assert!(!v655_opens_ask_match("", "开头", ""));
        let tail_only = format!("{}x", minis.opens);
        assert!(!v655_opens_ask_match(&tail_only, minis.opens, minis.ask));
        // 尾部空白不影响判定（只 trim_start），opens 后紧跟空格再跟 ask 仍命中。
        assert!(v655_opens_ask_match(
            &format!("{} {}", minis.opens, minis.ask),
            minis.opens,
            minis.ask
        ));
        // 极长输入：仅在末尾含 ask 不要求 2048 字节内（本函数只看 opens 前缀 + contains）。
        let long = format!("{}{}{}", minis.opens, "字".repeat(5000), minis.ask);
        assert!(v655_opens_ask_match(&long, minis.opens, minis.ask));
    }
}
