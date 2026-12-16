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
        Some(i) => i <= COMPACT_LEAD,
        None => false,
    }
}

/// 最后一条 user 消息的「文本部分」里有没有命中任何一条 [`COMPACT_ASKS`]。
fn ask_in_user_text(text: &str) -> bool {
    for a in COMPACT_ASKS {
        if a.opens.is_empty() {
            if leads(text, a.ask) {
                return true;
            }
        } else if text.trim_start().starts_with(a.opens) && text.contains(a.ask) {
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
                let ty = p.get("type").and_then(Value::as_str).unwrap_or("text");
                if ty != "text" {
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
        let role = m.get("role").and_then(Value::as_str).unwrap_or("");
        if role != "system" {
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
        let role = m.get("role").and_then(Value::as_str).unwrap_or("");
        if role != "user" {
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
}
