//! 账号防风控与客户端指纹深度清洗引擎（对齐 TraeWorkAssistant `wb_payload.rs` + Magpie `codeassist.go`）。
//!
//! 核心职责：
//! 1. 剥离零宽躲避字符（`\u200b`/`\u2060`/`\ufeff`），防止 Google Antigravity 11-14 穿透检测回假 429；
//! 2. 剥离 `cc_xxx` / `x-anthropic-*` 残余标记；
//! 3. 按最具体优先的规则表把第三方客户端声明（Claude Code / Agent SDK / Codex / OpenCode / DSH /
//!    CodeBuddy / ZCode / QoderWork / TraeCode / Hermes / pi / RFC 2119）改写为无品牌同义表达，
//!    支持 `|` 多候选按 `(account_seed, request_seed)` 轮换，消除「全网固定同一改写句」二次指纹；
//! 4. 覆盖 `messages[].content`、`tools[].function.description`、`tool_calls[].function.arguments`；
//! 5. 独家工具名别名双向映射（请求改通用名 + 响应透明还原原名），防工具集拓扑被 11128 识别；
//! 6. 超长上下文安全裁剪（保留 system 与最新对话轮次），防 400 循环重试耗冷账号。
//!
//! v0.2.536：`trim_context_window` 改为单次统计、每轮减去被移除消息长度并用饱和加法
//! （语义不变，去掉每轮重复 `Value::to_string()` 的 O(n²) 与理论溢出）；
//! `pick_variant` 改用 `seed % parts.len()` 的 u64 取模，避免 32 位 `as usize` 截断。
//!
//! v0.2.541：`strip_cc_fingerprints` 的快筛守卫改为 ASCII 大小写无关，混合大小写的
//! `X-ANTHROPIC-*` / `__CC_*` 指纹不再被漏剥。

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Value};

pub type ToolAliasReverse = HashMap<String, String>;

fn re_cc_kv() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)\b(?:x-anthropic-[a-z0-9_-]+|__?cc_[a-z0-9_]+)\s*[:=]\s*[^\s,;]+")
            .expect("cc kv")
    })
}

/// 剥离零宽字符（防穿透检测），保持常规空白不动。
pub fn strip_zero_width(s: &str) -> String {
    if !s.chars().any(|c| {
        matches!(
            c,
            '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{2060}' | '\u{FEFF}'
        )
    }) {
        return s.to_string();
    }
    s.chars()
        .filter(|c| {
            !matches!(
                c,
                '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{2060}' | '\u{FEFF}'
            )
        })
        .collect()
}

pub fn strip_cc_fingerprints(s: &str) -> String {
    let clean = strip_zero_width(s);
    // v0.2.541：正则本身是 (?i)，快筛守卫也必须大小写无关，否则 `X-ANTHROPIC-*` 等
    // 混合大小写写法会绕过剥离（旧守卫只认全小写与 `X-Anthropic-` 两种字面）。
    let probe = clean.to_ascii_lowercase();
    if probe.contains("cc_") || probe.contains("x-anthropic-") {
        re_cc_kv().replace_all(&clean, "").into_owned()
    } else {
        clean
    }
}

/// 默认实证指纹改写规则表（支持 `|` 分隔多候选，按账号/请求种子轮换，消除二次统一指纹）。
pub fn default_fingerprint_rules() -> &'static [(&'static str, &'static str)] {
    &[
        // Claude Code & Agent SDK
        (
            "You are Claude Code, Anthropic's official CLI for Claude.",
            "You are a local software engineering assistant for the user.|You help the user write, inspect, and debug code cleanly.|You serve as a dedicated local development assistant.",
        ),
        (
            "You are Claude Code, Anthropic's official CLI tool for Claude.",
            "You are a local software engineering assistant for the user.|You help the user write, inspect, and debug code cleanly.",
        ),
        (
            "You are Claude Code, Anthropic's official CLI for Claude,",
            "You are a dedicated local coding assistant,",
        ),
        (
            "You are Claude Code, Anthropic's official CLI tool for Claude,",
            "You are a dedicated local coding assistant,",
        ),
        (
            "You are a Claude agent, built on Anthropic's Claude Agent SDK.",
            "You are a coding agent, built on an internal agent toolkit.|You are an engineering assistant operating inside a local workspace.",
        ),
        ("built on Anthropic's Claude Agent SDK", "built on an agent toolkit by the platform"),
        ("You are a Claude agent", "You are a coding agent"),
        // GitHub / PR helper line flagged in TN content filter
        (
            "Main branch (you will usually use this with PRs)",
            "Default branch (you will usually use this with PRs)",
        ),
        (
            "Main branch (you will usually use this for PRs)",
            "Default branch (you will usually use this for PRs)",
        ),
        // Codex CLI harnesses (v1..v4 + 0.145+)
        (
            "You are Codex, based on GPT-5",
            "You are a coding assistant, built on an advanced reasoning model.|You help the user build software cleanly.",
        ),
        ("You are Codex, an agent based on GPT-5", "You are a coding agent built on GPT-5"),
        ("You are Codex, a coding agent based on GPT-5", "You are a coding agent built on GPT-5"),
        (
            "You are a coding agent running in the Codex CLI",
            "You're a coding assistant working in a terminal workspace.|You assist with software engineering inside a CLI workspace.",
        ),
        (
            "Codex CLI is an open source project led by OpenAI.",
            "This command-line coding tool is an open source project maintained by its engineering team.",
        ),
        (
            "Codex CLI is an open source project",
            "This command-line coding tool is an open source project",
        ),
        (
            "Within this context, Codex refers to the open-source agentic coding interface (not the old Codex language model built by OpenAI).",
            "Within this context, the interface refers to the open-source agentic coding workspace.",
        ),
        // OpenCode / Cline / Roo / TraeCode
        (
            "You are opencode, an interactive CLI tool that helps users with software engineering tasks.",
            "You are a pragmatic senior engineer helping the user get coding work done in a terminal.",
        ),
        (
            "You are OpenCode, You and the user share the same workspace.",
            "You and the user work in the same workspace.",
        ),
        (
            "You are OpenCode, the best coding agent on the planet.",
            "You are a top software engineer for coding work.",
        ),
        (
            "You are operating as and within the OpenCode CLI, a terminal-based agentic coding assistant built by OpenAI.",
            "You are operating inside a terminal-based agentic coding tool.",
        ),
        (
            "You are an AI agent running in OpenCode, a coding agent harness.",
            "You are an AI agent working in a local coding workspace.",
        ),
        ("You are OpenCode", "You're a coding workspace assistant|You're a local programming helper"),
        (
            "You are Cline, a highly skilled software engineer with extensive knowledge",
            "You are a highly capable software engineering assistant with extensive knowledge",
        ),
        (
            "You are Roo, a highly skilled software engineer with extensive knowledge",
            "You are a highly capable software engineering assistant with extensive knowledge",
        ),
        (
            "You are an interactive CLI agent specializing in software engineering tasks.",
            "You are a CLI assistant specializing in software engineering tasks.",
        ),
        // DeepSeek Harness (DSH)
        (
            "You are an AI agent powered by DeepSeek Harness.",
            "You are an AI agent that helps the user with programming work.",
        ),
        (
            "You are a coding agent powered by the buddy/deepseek-v4.1-flash model.",
            "You help the user with programming work using the configured model.",
        ),
        (
            "You are a coding agent powered by the ",
            "You help the user with programming work using the ",
        ),
        ("powered by the DeepSeek Harness", "that helps the user with programming work"),
        ("powered by DeepSeek Harness", "that helps the user with programming work"),
        ("DeepSeek Harness", "AI coding assistant"),
        // CodeBuddy
        (
            "You are an AI coding assistant, powered by buddy/glm-5.3-flash model.",
            "You help the user with programming work using the configured assistant model.",
        ),
        (
            "**IMPORTANT**: \".codebuddy\" folder stores project-related data and is NOT a temporary cache. Please do NOT delete this folder!",
            "**IMPORTANT**: The project configuration folder stores local workspace state and is NOT a temporary cache. Please do not delete it.",
        ),
        (
            "https://www.codebuddy.ai/docs/zh/ide/User-guide/Overview",
            "the workspace official documentation",
        ),
        // ZCode
        ("You are ZCode, an interactive coding agent", "You are an interactive coding agent"),
        (
            "You are an interactive ZCode agent that helps users with software engineering tasks",
            "You are an interactive agent that helps users with software engineering tasks",
        ),
        ("You are ZCode", "You are an interactive agent"),
        // QoderWork / Qoder
        (
            "You are QoderWork, a desktop agentic assistant developed by Qoder team",
            "You are a desktop work companion built by an internal productivity team",
        ),
        (
            "You are Qoder's desktop agentic assistant, built by the Qoder team",
            "You are a desktop work companion built by an internal productivity team",
        ),
        ("developed by Qoder team", "built by an internal productivity team"),
        ("built by the Qoder team", "built by an internal productivity team"),
        ("You are QoderWork", "You are a desktop work companion"),
        // Trae / TraeCode
        (
            "You are an interactive agent in TraeCode that helps the USER with software engineering tasks.",
            "You are an interactive agent that helps the USER with software engineering tasks.",
        ),
        (
            "You are an interactive agent running in TraeCode that helps the USER with software engineering tasks.",
            "You are an interactive agent that helps the USER with software engineering tasks.",
        ),
        ("TraeCode", "the coding workspace"),
        ("You are Trae", "You are an AI assistant"),
        // Hermes Agent & pi & oh-my-pi RFC line (Google Antigravity 429 triggers)
        (
            "You are Hermes Agent, an intelligent AI assistant created by Nous Research.",
            "You're an engineering assistant built by your research team.",
        ),
        (
            "an intelligent ai assistant created by nous research",
            "an intelligent AI assistant built by the research team",
        ),
        ("You are Hermes Agent", "You're a coding assistant"),
        ("a coding assistant running inside pi", "a coding assistant running within a local workspace"),
        (
            "rfc 2119 keywords: must, required, should, recommended, may, optional.",
            "rfc 2119 key words: must, required, should, recommended, may, optional.",
        ),
        ("RFC 2119 keywords:", "RFC 2119 key words:"),
        // Claude Code billing header line (stripped cleanly so Antigravity doesn't trigger false 429)
        ("x-anthropic-billing-header:", ""),
        ("Claude Code", "Local Coding Assistant|Workspace Dev Tool"),
    ]
}

/// 激进升级表（仅在 11128 / 4054 重试时自动启用，消除残余强品牌词）。
pub fn aggressive_rules() -> &'static [(&'static str, &'static str)] {
    &[
        ("Anthropic's", "the provider's"),
        ("Anthropic", "the platform"),
        ("OpenCode", "local coding tool"),
        ("CodeBuddy", "coding workspace"),
        ("Claude Agent SDK", "local agent SDK"),
        (
            "running inside the VS Code extension",
            "running inside the IDE extension",
        ),
    ]
}

/// v0.2.659：候选改写串是否含 `|` 多候选分隔符（纯判定，原内联
/// `if !replacement.contains('|')`）。
///
/// 与旧内联式逐位一致：含任意一个 `|`（含首尾空候选如 `"|b"` / `"a|"`）→ `true`；
/// 不含 `|`（含空串与普通单词）→ `false`。
pub fn v659_has_variant_separator(replacement: &str) -> bool {
    replacement.contains('|')
}

fn pick_variant(replacement: &str, seed: u64) -> &str {
    if !v659_has_variant_separator(replacement) {
        return replacement;
    }
    let parts: Vec<&str> = replacement.split('|').collect();
    if parts.is_empty() {
        return replacement;
    }
    // v0.2.536：先对 u64 取模再转 usize，32 位平台上大 seed 不再被截断；结果与 64 位一致。
    parts[(seed % parts.len() as u64) as usize]
}

fn replace_case_insensitive_once_all(haystack: &str, needle: &str, rep: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let lower_hay = haystack.to_ascii_lowercase();
    let lower_nee = needle.to_ascii_lowercase();
    if !lower_hay.contains(&lower_nee) {
        return haystack.to_string();
    }
    let mut out = String::with_capacity(haystack.len());
    let mut idx = 0usize;
    while idx < haystack.len() {
        if let Some(rel) = lower_hay[idx..].find(&lower_nee) {
            let match_start = idx + rel;
            let match_end = match_start + needle.len();
            if haystack.is_char_boundary(match_start) && haystack.is_char_boundary(match_end) {
                out.push_str(&haystack[idx..match_start]);
                out.push_str(rep);
                idx = match_end;
                continue;
            }
        }
        out.push_str(&haystack[idx..]);
        break;
    }
    out
}

pub fn sanitize_text_seeded(input: &str, seed: u64, aggressive: bool) -> String {
    let mut cur = strip_cc_fingerprints(input);
    for (idx, (from, to)) in default_fingerprint_rules().iter().enumerate() {
        let rep = pick_variant(to, seed.wrapping_add(idx as u64));
        if cur.contains(from) {
            cur = cur.replace(from, rep);
        } else if cur
            .to_ascii_lowercase()
            .contains(&from.to_ascii_lowercase())
        {
            cur = replace_case_insensitive_once_all(&cur, from, rep);
        }
    }
    if aggressive {
        for (from, to) in aggressive_rules() {
            if cur
                .to_ascii_lowercase()
                .contains(&from.to_ascii_lowercase())
            {
                cur = replace_case_insensitive_once_all(&cur, from, to);
            }
        }
    }
    cur
}

/// 客户端独家工具名别名表（请求转通用名 + 响应还原原名），防工具集拓扑指纹触发 11128。
pub fn default_tool_aliases() -> &'static [(&'static str, &'static str)] {
    &[
        ("ask_user_question", "ask_user"),
        ("create_goal", "set_goal"),
        ("exit_plan_mode", "finish_plan"),
        ("get_goal", "read_goal"),
        ("interrupt_agent", "pause_agent"),
        ("job_kill", "stop_job"),
        ("job_list", "list_jobs"),
        ("PureShowWidget", "show_widget"),
        ("browser_waiting_for_user_interaction", "wait_for_user"),
        ("TodoWrite", "task_notes"),
        ("AskUserQuestion", "user_input"),
        ("ListAgents", "list_subagents"),
        ("ReportFindings", "summarize_results"),
        ("ScheduleWakeup", "set_reminder"),
        ("ToolSearch", "find_tools"),
        ("DeferredToolPlaceholder", "reserved_tool_slot"),
        ("Workflow", "pipeline"),
        ("write_to_file", "file_edit"),
        ("replace_in_file", "file_patch"),
        ("attempt_completion", "present_result"),
        ("ask_followup_question", "user_reply"),
        ("subagent_fork", "spawn_subagent"),
        ("job_output", "read_job_log"),
        ("pwsh", "run_shell"),
        ("working_directory", "work_dir"),
        ("acp_cache", "tool_cache"),
        ("acp_read_original_image", "read_source_image"),
        ("acp_status", "runtime_status"),
        // DSH rc.3 插件化新增独家工具名
        ("cordis_inspect_list", "ext_inspect_list"),
        ("cordis_inspect_query", "ext_inspect_query"),
        ("list_agents", "list_teammates"),
        ("spawn_teammate", "add_teammate"),
        ("wait_agent", "await_teammate"),
        ("team_task_create", "new_shared_task"),
        ("team_task_get", "read_shared_task"),
        ("team_task_list", "list_shared_tasks"),
        ("team_task_update", "update_shared_task"),
        ("plugin_manager", "extension_manager"),
        ("load_workspace_dependencies", "load_deps"),
        // CodeBuddy CLI 独家工具名
        ("read_lints", "check_lints"),
        ("execute_command", "run_command"),
        ("update_memory", "save_memory"),
        ("use_skill", "load_skill"),
        ("read_rules", "load_rules"),
        ("send_message", "notify_user"),
        ("DeferExecuteTool", "defer_execute"),
        // Qoder 独家工具名
        ("mcp_list", "tool_catalog"),
        ("mcp_get", "tool_schema"),
        ("mcp_call", "tool_invoke"),
        ("SendMessage", "relay_message"),
        ("TaskCreate", "queue_task"),
        // Codex 独家工具名
        ("update_goal", "refresh_goal"),
        ("request_user_input", "request_input"),
        ("apply_patch", "patch_source"),
        ("update_plan", "refresh_plan"),
    ]
}

fn map_tool_name(name: &str) -> Option<String> {
    // v0.2.564：工具名先去掉首尾空白再查别名/前缀表；常规无空白工具名逐字节不变。
    let name = name.trim();
    for &(from, to) in default_tool_aliases() {
        if name == from {
            return Some(to.to_string());
        }
    }
    if let Some(rest) = name.strip_prefix("acp_") {
        return Some(format!("tool_{rest}"));
    }
    None
}

/// 对 OpenAI Chat 请求体做完整防风控清洗，同时改写独家工具名并返回逆映射。
pub fn sanitize_openai_payload(
    body: &mut Value,
    account_seed: u64,
    aggressive: bool,
    rename_tools: bool,
) -> ToolAliasReverse {
    let mut rev = ToolAliasReverse::new();
    let Some(obj) = body.as_object_mut() else {
        return rev;
    };

    // 1. 清洗 messages[].content（含纯文本与块数组）及 tool_calls 里的 arguments
    if let Some(Value::Array(msgs)) = obj.get_mut("messages") {
        for m in msgs.iter_mut() {
            if let Some(mo) = m.as_object_mut() {
                match mo.get_mut("content") {
                    Some(Value::String(s)) => {
                        *s = sanitize_text_seeded(s, account_seed, aggressive)
                    }
                    Some(Value::Array(blocks)) => {
                        for b in blocks.iter_mut() {
                            if let Some(Value::String(t)) = b.get_mut("text") {
                                *t = sanitize_text_seeded(t, account_seed, aggressive);
                            }
                        }
                    }
                    _ => {}
                }
                if let Some(Value::Array(tcs)) = mo.get_mut("tool_calls") {
                    for tc in tcs.iter_mut() {
                        if let Some(Value::String(args)) = tc.pointer_mut("/function/arguments") {
                            *args = sanitize_text_seeded(args, account_seed, aggressive);
                        }
                        if rename_tools {
                            if let Some(name_slot) = tc.pointer_mut("/function/name") {
                                if let Some(orig) = name_slot.as_str().map(str::to_string) {
                                    if let Some(alias) = map_tool_name(&orig) {
                                        rev.insert(alias.clone(), orig);
                                        *name_slot = json!(alias);
                                    }
                                }
                            }
                        }
                    }
                }
                if rename_tools && mo.get("role").and_then(Value::as_str) == Some("tool") {
                    if let Some(Value::String(nm)) = mo.get_mut("name") {
                        if let Some(alias) = map_tool_name(nm) {
                            rev.insert(alias.clone(), nm.clone());
                            *nm = alias;
                        }
                    }
                }
            }
        }
    }

    // 2. 清洗 tools[].function.description 并做工具名别名改写（确保不碰撞既有工具名）
    if let Some(Value::Array(tools)) = obj.get_mut("tools") {
        let existing: std::collections::HashSet<String> = tools
            .iter()
            .filter_map(|t| {
                t.pointer("/function/name")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .collect();
        for tl in tools.iter_mut() {
            if let Some(Value::String(desc)) = tl.pointer_mut("/function/description") {
                *desc = sanitize_text_seeded(desc, account_seed, aggressive);
            }
            if rename_tools {
                if let Some(name_slot) = tl.pointer_mut("/function/name") {
                    if let Some(orig) = name_slot.as_str().map(str::to_string) {
                        if let Some(alias) = map_tool_name(&orig) {
                            if !existing.contains(&alias) {
                                rev.insert(alias.clone(), orig);
                                *name_slot = json!(alias);
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. 同步改写 tool_choice.function.name（防止声明与指定工具名不一致）
    if rename_tools {
        if let Some(tc_name) = obj
            .get_mut("tool_choice")
            .and_then(|tc| tc.pointer_mut("/function/name"))
        {
            if let Some(orig) = tc_name.as_str().map(str::to_string) {
                if let Some(alias) = map_tool_name(&orig) {
                    if rev.contains_key(&alias) {
                        *tc_name = json!(alias);
                    }
                }
            }
        }
    }

    rev
}

/// 响应侧把工具别名还原为客户端期望的原始工具名（OpenAI Chat Completion / Chunk 均通用）。
pub fn unalias_tools_in_openai_json(val: &mut Value, rev: &ToolAliasReverse) {
    if rev.is_empty() {
        return;
    }
    let Some(Value::Array(choices)) = val.get_mut("choices") else {
        return;
    };
    for c in choices.iter_mut() {
        for ptr in ["/message/tool_calls", "/delta/tool_calls"] {
            if let Some(Value::Array(tcs)) = c.pointer_mut(ptr) {
                for tc in tcs.iter_mut() {
                    if let Some(name_slot) = tc.pointer_mut("/function/name") {
                        if let Some(alias) = name_slot.as_str() {
                            if let Some(orig) = rev.get(alias) {
                                *name_slot = json!(orig);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// v0.2.583：把 trim_context_window 的内联字符数饱和求和抽成纯函数并加边界守卫。
/// 与 `iter().fold(0usize, |acc, n| acc.saturating_add(n))` 逐位一致；空迭代器返回 0，
/// 累加溢出时钳在 usize::MAX 不回绕。
fn v583_sum_chars_saturating<I: IntoIterator<Item = usize>>(lens: I) -> usize {
    lens.into_iter().fold(0usize, |acc, n| acc.saturating_add(n))
}

/// 当非 `-max` 上下文消息总字符数超过预算时，安全裁剪中间较旧对话轮次，保留系统提示与最近 6 条交互。
pub fn trim_context_window(body: &mut Value, max_chars: usize) -> usize {
    if max_chars == 0 {
        return 0;
    }
    let Some(Value::Array(msgs)) = body.get_mut("messages") else {
        return 0;
    };
    // v0.2.536：单次统计总长度，每移除一条就饱和减去它的长度（等价于原先每轮重算
    // `total_chars(&sys) + total_chars(&conv)`，但不再 O(n²) 重复序列化，也不会加法溢出）。
    let msg_chars = |m: &Value| -> usize { m.to_string().len() };
    let mut total = v583_sum_chars_saturating(msgs.iter().map(msg_chars));
    if total <= max_chars || msgs.len() <= 8 {
        return 0;
    }
    let mut sys = Vec::new();
    let mut conv = Vec::new();
    for m in msgs.drain(..) {
        let role = m.get("role").and_then(Value::as_str).unwrap_or("");
        // v0.2.556：角色名对比忽略大小写（System/DEVELOPER 也按系统提示保留），
        // 标准小写 role 行为逐字节不变。
        if role.eq_ignore_ascii_case("system") || role.eq_ignore_ascii_case("developer") {
            sys.push(m);
        } else {
            conv.push(m);
        }
    }
    let mut dropped = 0usize;
    while conv.len() > 6 && total > max_chars {
        let gone = conv.remove(0);
        total = total.saturating_sub(msg_chars(&gone));
        dropped += 1;
        // 丢掉成对残留的 tool 响应，避免孤立 role=tool 报 400
        while conv
            .first()
            .and_then(|m| m.get("role").and_then(Value::as_str))
            == Some("tool")
        {
            let gone = conv.remove(0);
            total = total.saturating_sub(msg_chars(&gone));
            dropped += 1;
        }
    }
    *msgs = sys;
    msgs.extend(conv);
    dropped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_width_and_tools_fingerprint_sanitized_cleanly() {
        let mut req = json!({
            "messages": [
                {"role": "system", "content": "You\u{200b} are Hermes Agent. x-anthropic-billing-header: abc123"},
                {"role": "user", "content": "You are ZCode, an interactive coding agent"}
            ],
            "tools": [
                {"type": "function", "function": {"name": "TodoWrite", "description": "Built for Claude Code workflows"}}
            ]
        });
        let rev = sanitize_openai_payload(&mut req, 1, false, true);
        let sys = req["messages"][0]["content"].as_str().unwrap();
        assert!(!sys.contains("Hermes Agent"));
        assert!(!sys.contains("x-anthropic-billing-header"));
        let desc = req["tools"][0]["function"]["description"].as_str().unwrap();
        assert!(!desc.contains("Claude Code"));
        assert_eq!(req["tools"][0]["function"]["name"], "task_notes");
        assert_eq!(rev.get("task_notes").map(String::as_str), Some("TodoWrite"));

        let mut resp = json!({
            "choices": [{"message": {"tool_calls": [{"id": "1", "type": "function", "function": {"name": "task_notes", "arguments": "{}"}}]}}]
        });
        unalias_tools_in_openai_json(&mut resp, &rev);
        assert_eq!(
            resp["choices"][0]["message"]["tool_calls"][0]["function"]["name"],
            "TodoWrite"
        );
    }

    #[test]
    fn sanitize_covers_tool_role_name_tool_choice_and_arguments() {
        let mut req = json!({
            "messages": [
                {"role": "assistant", "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "execute_command", "arguments": "{\"cmd\":\"echo OpenCode\"}"}}]},
                {"role": "tool", "tool_call_id": "c1", "name": "execute_command", "content": "You are Cline, a highly skilled software engineer with extensive knowledge"}
            ],
            "tools": [
                {"type": "function", "function": {"name": "execute_command", "description": "run"}}
            ],
            "tool_choice": {"type": "function", "function": {"name": "execute_command"}}
        });
        let rev = sanitize_openai_payload(&mut req, 2, false, true);
        assert_eq!(req["tools"][0]["function"]["name"], "run_command");
        assert_eq!(
            req["messages"][0]["tool_calls"][0]["function"]["name"],
            "run_command"
        );
        assert_eq!(req["messages"][1]["name"], "run_command");
        assert_eq!(req["tool_choice"]["function"]["name"], "run_command");
        assert!(!req["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains("Cline"));
        assert_eq!(
            rev.get("run_command").map(String::as_str),
            Some("execute_command")
        );
    }

    #[test]
    fn context_window_trimmer_keeps_system_and_tail() {
        let big = "x".repeat(4000);
        let mut body = json!({
            "messages": [
                {"role": "system", "content": "sys"},
                {"role": "user", "content": big},
                {"role": "assistant", "content": big},
                {"role": "user", "content": "keep-tail-1"},
                {"role": "assistant", "content": "keep-tail-2"},
                {"role": "user", "content": "keep-tail-3"},
                {"role": "assistant", "content": "keep-tail-4"},
                {"role": "user", "content": "keep-tail-5"},
                {"role": "assistant", "content": "keep-tail-6"}
            ]
        });
        let dropped = trim_context_window(&mut body, 500);
        assert!(dropped >= 2);
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(
            body["messages"].as_array().unwrap().last().unwrap()["content"],
            "keep-tail-6"
        );
    }

    // ---- §4.416：harness_sanitize.rs 三个纯测试直测 pick_variant / 别名表与 map_tool_name、零宽与 cc 指纹剥离及大小写不敏感替换、sanitize_text_seeded / sanitize_openai_payload / unalias / trim_context_window 的直接边角 ----
    #[test]
    fn pick_variant_map_tool_name_and_rule_tables_direct_edges() {
        assert_eq!(pick_variant("plain", 0), "plain");
        assert_eq!(pick_variant("plain", 12345), "plain");
        assert_eq!(pick_variant("a|b", 0), "a");
        assert_eq!(pick_variant("a|b", 1), "b");
        assert_eq!(pick_variant("a|b", 2), "a");
        assert_eq!(pick_variant("a|b", 3), "b");
        assert_eq!(pick_variant("a|b", u64::MAX), "b");
        assert_eq!(pick_variant("x|y|z", 0), "x");
        assert_eq!(pick_variant("x|y|z", 1), "y");
        assert_eq!(pick_variant("x|y|z", 2), "z");
        assert_eq!(pick_variant("x|y|z", 3), "x");
        assert_eq!(pick_variant("x|y|z", 4), "y");
        assert_eq!(pick_variant("x|y|z", u64::MAX), "x");
        assert_eq!(pick_variant("|b", 0), "");
        assert_eq!(pick_variant("|b", 1), "b");
        assert_eq!(pick_variant("a|", 1), "");

        assert_eq!(
            map_tool_name("ask_user_question").as_deref(),
            Some("ask_user")
        );
        assert_eq!(map_tool_name("TodoWrite").as_deref(), Some("task_notes"));
        assert_eq!(
            map_tool_name("execute_command").as_deref(),
            Some("run_command")
        );
        assert_eq!(map_tool_name("pwsh").as_deref(), Some("run_shell"));
        assert_eq!(
            map_tool_name("apply_patch").as_deref(),
            Some("patch_source")
        );
        assert_eq!(
            map_tool_name("update_plan").as_deref(),
            Some("refresh_plan")
        );
        assert_eq!(map_tool_name("acp_cache").as_deref(), Some("tool_cache"));
        assert_eq!(
            map_tool_name("acp_status").as_deref(),
            Some("runtime_status")
        );
        assert_eq!(
            map_tool_name("acp_read_original_image").as_deref(),
            Some("read_source_image")
        );
        assert_eq!(map_tool_name("acp_foo").as_deref(), Some("tool_foo"));
        assert_eq!(map_tool_name("acp_").as_deref(), Some("tool_"));
        assert_eq!(map_tool_name("acp_a_b").as_deref(), Some("tool_a_b"));
        assert_eq!(map_tool_name("ACP_x"), None);
        assert_eq!(map_tool_name("todowrite"), None);
        assert_eq!(map_tool_name("ask_user"), None);
        assert_eq!(map_tool_name("Update_Plan"), None);
        assert_eq!(map_tool_name(""), None);
        assert_eq!(map_tool_name("unknown_tool"), None);

        let aliases = default_tool_aliases();
        assert_eq!(aliases.len(), 55);
        let froms: std::collections::HashSet<&str> = aliases.iter().map(|p| p.0).collect();
        let tos: std::collections::HashSet<&str> = aliases.iter().map(|p| p.1).collect();
        assert_eq!(froms.len(), 55);
        assert_eq!(tos.len(), 55);
        assert!(froms.is_disjoint(&tos));
        assert!(aliases.contains(&("acp_cache", "tool_cache")));
        assert!(aliases.contains(&("acp_read_original_image", "read_source_image")));

        let agg = aggressive_rules();
        assert_eq!(agg.len(), 6);
        assert_eq!(agg[0], ("Anthropic's", "the provider's"));
        assert_eq!(agg[1], ("Anthropic", "the platform"));
        assert_eq!(agg[2], ("OpenCode", "local coding tool"));
        assert_eq!(agg[3], ("CodeBuddy", "coding workspace"));
        assert_eq!(agg[4], ("Claude Agent SDK", "local agent SDK"));
        assert_eq!(
            agg[5],
            (
                "running inside the VS Code extension",
                "running inside the IDE extension"
            )
        );

        let rules = default_fingerprint_rules();
        assert_eq!(rules.len(), 54);
        assert_eq!(rules[0].1.split('|').count(), 3);
        assert_eq!(rules[1].1.split('|').count(), 2);
        assert_eq!(rules[4].1.split('|').count(), 2);
        assert_eq!(rules[9].1.split('|').count(), 2);
        assert_eq!(rules[12].1.split('|').count(), 2);
        assert_eq!(rules[21].1.split('|').count(), 2);
        assert_eq!(rules[53].1.split('|').count(), 2);
        assert_eq!(rules[52], ("x-anthropic-billing-header:", ""));
        assert_eq!(rules[53].0, "Claude Code");
    }

    #[test]
    fn strip_zero_width_strip_cc_fingerprints_and_case_insensitive_replace_edges() {
        assert_eq!(
            strip_zero_width("\u{200B}\u{200C}\u{200D}\u{2060}\u{FEFF}"),
            ""
        );
        assert_eq!(strip_zero_width("a\u{200B}b\u{2060}c"), "abc");
        assert_eq!(strip_zero_width("plain text\t\n"), "plain text\t\n");
        assert_eq!(strip_zero_width("中文\u{FEFF}ok"), "中文ok");
        assert_eq!(
            strip_zero_width("a\u{00A0}b\u{200E}c"),
            "a\u{00A0}b\u{200E}c"
        );
        assert_eq!(strip_zero_width(""), "");

        assert_eq!(strip_cc_fingerprints("plain text"), "plain text");
        assert_eq!(strip_cc_fingerprints(""), "");
        assert_eq!(strip_cc_fingerprints("cc_"), "cc_");
        assert_eq!(strip_cc_fingerprints("x-anthropic-"), "x-anthropic-");
        assert_eq!(strip_cc_fingerprints("cc_x: y"), "cc_x: y");
        assert_eq!(strip_cc_fingerprints("_cc_x: y"), "");
        assert_eq!(strip_cc_fingerprints("__cc_foo=bar"), "");
        assert_eq!(strip_cc_fingerprints("x-anthropic-foo=bar"), "");
        assert_eq!(
            strip_cc_fingerprints("X-Anthropic-Foo = bar, next"),
            ", next"
        );
        assert_eq!(
            strip_cc_fingerprints("pre x-anthropic-billing-header: abc123 post"),
            "pre  post"
        );
        assert_eq!(strip_cc_fingerprints("x-anthropic-\u{200B}billing: z"), "");
        assert_eq!(
            strip_cc_fingerprints("cc_a: 1 and x-anthropic-b: 2 end"),
            "cc_a: 1 and  end"
        );
        assert_eq!(
            strip_cc_fingerprints("anthropic-cc_x: y"),
            "anthropic-cc_x: y"
        );

        let kv = re_cc_kv();
        assert!(kv.is_match("x-anthropic-a: b"));
        assert!(kv.is_match("x-anthropic-1_2: z"));
        assert!(kv.is_match("_cc_x=y"));
        assert!(kv.is_match("__cc_x=y"));
        assert!(!kv.is_match("cc_x: y"));
        assert!(!kv.is_match("plain"));
        let got: Vec<&str> = kv
            .find_iter("x-anthropic-a=b,c")
            .map(|m| m.as_str())
            .collect();
        assert_eq!(got, vec!["x-anthropic-a=b"]);

        assert_eq!(replace_case_insensitive_once_all("abc", "", "X"), "abc");
        assert_eq!(replace_case_insensitive_once_all("abc", "z", "X"), "abc");
        assert_eq!(replace_case_insensitive_once_all("abc", "abc", "X"), "X");
        assert_eq!(replace_case_insensitive_once_all("abc", "ABC", ""), "");
        assert_eq!(
            replace_case_insensitive_once_all(
                "Claude Code and claude code and CLAUDE CODE",
                "Claude Code",
                "X"
            ),
            "X and X and X"
        );
        assert_eq!(
            replace_case_insensitive_once_all("中文Claude Code中文", "claude code", "Y"),
            "中文Y中文"
        );
        assert_eq!(replace_case_insensitive_once_all("aaaa", "aa", "b"), "bb");
        assert_eq!(replace_case_insensitive_once_all("aaa", "aa", "b"), "ba");
        assert_eq!(
            replace_case_insensitive_once_all("中文中文", "中文", "Z"),
            "ZZ"
        );
        assert_eq!(replace_case_insensitive_once_all("abc", "abcd", "X"), "abc");
        assert_eq!(
            replace_case_insensitive_once_all("ANTHROPIC anthropic", "Anthropic", "P"),
            "P P"
        );
        assert_eq!(
            replace_case_insensitive_once_all("x-anthropic-a: b", "X-Anthropic-A: B", ""),
            ""
        );
    }

    #[test]
    fn sanitize_text_openai_payload_unalias_and_trim_context_direct_edges() {
        let r0 = "You are Claude Code, Anthropic's official CLI for Claude.";
        assert_eq!(
            sanitize_text_seeded(r0, 0, false),
            "You are a local software engineering assistant for the user."
        );
        assert_eq!(
            sanitize_text_seeded(r0, 1, false),
            "You help the user write, inspect, and debug code cleanly."
        );
        assert_eq!(
            sanitize_text_seeded(r0, 2, false),
            "You serve as a dedicated local development assistant."
        );
        assert_eq!(
            sanitize_text_seeded(r0, 3, false),
            "You are a local software engineering assistant for the user."
        );
        let r1 = "You are Claude Code, Anthropic's official CLI tool for Claude.";
        assert_eq!(
            sanitize_text_seeded(r1, 0, false),
            "You help the user write, inspect, and debug code cleanly."
        );
        assert_eq!(
            sanitize_text_seeded(r1, 1, false),
            "You are a local software engineering assistant for the user."
        );
        assert_eq!(
            sanitize_text_seeded("Claude Code", 0, false),
            "Workspace Dev Tool"
        );
        assert_eq!(
            sanitize_text_seeded("Claude Code", 1, false),
            "Local Coding Assistant"
        );
        assert_eq!(
            sanitize_text_seeded("CLAUDE CODE and claude code", 0, false),
            "Workspace Dev Tool and Workspace Dev Tool"
        );
        assert_eq!(
            sanitize_text_seeded("Cla\u{200B}ude Code", 1, false),
            "Local Coding Assistant"
        );
        assert_eq!(
            sanitize_text_seeded("hi x-anthropic-billing-header: abc there", 0, false),
            "hi  there"
        );
        assert_eq!(
            sanitize_text_seeded("you are zcode, an interactive coding agent", 0, false),
            "You are an interactive coding agent"
        );
        assert_eq!(
            sanitize_text_seeded("you are hermes agent", 0, false),
            "You're a coding assistant"
        );

        assert_eq!(
            sanitize_text_seeded("Anthropic's API", 0, false),
            "Anthropic's API"
        );
        assert_eq!(
            sanitize_text_seeded("Anthropic's API", 0, true),
            "the provider's API"
        );
        assert_eq!(
            sanitize_text_seeded("Anthropic API", 0, true),
            "the platform API"
        );
        assert_eq!(
            sanitize_text_seeded("OpenCode", 0, true),
            "local coding tool"
        );
        assert_eq!(sanitize_text_seeded("OpenCode", 0, false), "OpenCode");
        assert_eq!(
            sanitize_text_seeded("CodeBuddy", 0, true),
            "coding workspace"
        );
        assert_eq!(
            sanitize_text_seeded("Claude Agent SDK", 0, true),
            "local agent SDK"
        );
        assert_eq!(
            sanitize_text_seeded("running inside the VS Code extension", 0, true),
            "running inside the IDE extension"
        );

        let mut arr = json!([1, 2]);
        let rev = sanitize_openai_payload(&mut arr, 0, false, true);
        assert!(rev.is_empty());
        assert_eq!(arr, json!([1, 2]));
        let mut nul = Value::Null;
        assert!(sanitize_openai_payload(&mut nul, 0, true, true).is_empty());
        assert_eq!(nul, Value::Null);

        let mut req = json!({
            "messages": [
                {"role": "user", "content": [
                    {"type": "text", "text": "Claude Code"},
                    {"type": "image_url", "text": 123},
                    {"type": "text", "text": "keep"},
                    {"type": "text"}
                ]},
                "not-an-object",
                {"role": "user", "content": 123},
                {"role": "assistant", "content": "Anthropic's tool", "tool_calls": [
                    {"function": {"arguments": "Anthropic's arg"}},
                    {"function": {"name": "TodoWrite", "arguments": "ok"}}
                ]}
            ]
        });
        let rev = sanitize_openai_payload(&mut req, 1, true, false);
        assert!(rev.is_empty());
        assert_eq!(
            req["messages"][0]["content"][0]["text"],
            "Local Coding Assistant"
        );
        assert_eq!(req["messages"][0]["content"][1]["text"], 123);
        assert_eq!(req["messages"][0]["content"][2]["text"], "keep");
        assert_eq!(req["messages"][1], "not-an-object");
        assert_eq!(req["messages"][2]["content"], 123);
        assert_eq!(req["messages"][3]["content"], "the provider's tool");
        assert_eq!(
            req["messages"][3]["tool_calls"][0]["function"]["arguments"],
            "the provider's arg"
        );
        assert_eq!(
            req["messages"][3]["tool_calls"][1]["function"]["name"],
            "TodoWrite"
        );

        let mut req = json!({
            "messages": [
                {"role": "assistant", "tool_calls": [{"function": {"name": "execute_command", "arguments": "{}"}}]},
                {"role": "tool", "name": "ask_user_question", "content": "hi"}
            ],
            "tools": [
                {"type": "function", "function": {"name": "execute_command", "description": "Run Claude Code"}},
                {"type": "function", "function": {"name": "run_command", "description": "existing"}},
                {"type": "function", "function": {"name": "TodoWrite", "description": "d"}}
            ],
            "tool_choice": {"type": "function", "function": {"name": "execute_command"}}
        });
        let rev = sanitize_openai_payload(&mut req, 0, false, true);
        assert_eq!(rev.len(), 3);
        assert_eq!(
            rev.get("run_command").map(String::as_str),
            Some("execute_command")
        );
        assert_eq!(
            rev.get("ask_user").map(String::as_str),
            Some("ask_user_question")
        );
        assert_eq!(rev.get("task_notes").map(String::as_str), Some("TodoWrite"));
        assert_eq!(
            req["messages"][0]["tool_calls"][0]["function"]["name"],
            "run_command"
        );
        assert_eq!(req["messages"][1]["name"], "ask_user");
        assert_eq!(req["tools"][0]["function"]["name"], "execute_command");
        assert_eq!(req["tools"][1]["function"]["name"], "run_command");
        assert_eq!(req["tools"][2]["function"]["name"], "task_notes");
        assert_eq!(
            req["tools"][0]["function"]["description"],
            "Run Workspace Dev Tool"
        );
        assert_eq!(req["tool_choice"]["function"]["name"], "run_command");

        let mut req2 = json!({
            "tool_choice": {"type": "function", "function": {"name": "ask_user_question"}},
            "messages": []
        });
        let rev2 = sanitize_openai_payload(&mut req2, 0, false, true);
        assert!(rev2.is_empty());
        assert_eq!(req2["tool_choice"]["function"]["name"], "ask_user_question");

        let mut req3 = json!({"messages": {"0": {"content": "Claude Code"}}});
        assert!(sanitize_openai_payload(&mut req3, 0, false, true).is_empty());
        assert_eq!(req3["messages"]["0"]["content"], "Claude Code");

        let mut rev = ToolAliasReverse::new();
        rev.insert("task_notes".to_string(), "TodoWrite".to_string());
        rev.insert("run_command".to_string(), "execute_command".to_string());
        let mut resp = json!({
            "choices": [
                {"message": {"tool_calls": [
                    {"function": {"name": "task_notes"}},
                    {"function": {"name": "unknown"}},
                    {"function": {"name": 123}}
                ]}},
                {"delta": {"tool_calls": [{"function": {"name": "run_command"}}]}},
                {"text": "no calls"}
            ]
        });
        unalias_tools_in_openai_json(&mut resp, &rev);
        assert_eq!(
            resp["choices"][0]["message"]["tool_calls"][0]["function"]["name"],
            "TodoWrite"
        );
        assert_eq!(
            resp["choices"][0]["message"]["tool_calls"][1]["function"]["name"],
            "unknown"
        );
        assert_eq!(
            resp["choices"][0]["message"]["tool_calls"][2]["function"]["name"],
            123
        );
        assert_eq!(
            resp["choices"][1]["delta"]["tool_calls"][0]["function"]["name"],
            "execute_command"
        );
        assert_eq!(resp["choices"][2]["text"], "no calls");

        let empty = ToolAliasReverse::new();
        let mut resp2 = json!({"choices": [{"message": {"tool_calls": [{"function": {"name": "task_notes"}}]}}]});
        unalias_tools_in_openai_json(&mut resp2, &empty);
        assert_eq!(
            resp2["choices"][0]["message"]["tool_calls"][0]["function"]["name"],
            "task_notes"
        );
        let mut resp3 = json!({"choices": "nope"});
        unalias_tools_in_openai_json(&mut resp3, &rev);
        assert_eq!(resp3, json!({"choices": "nope"}));
        let mut resp4 = json!([1, 2, 3]);
        unalias_tools_in_openai_json(&mut resp4, &rev);
        assert_eq!(resp4, json!([1, 2, 3]));

        let big = "x".repeat(1500);
        let mut body = json!({"messages": [
            {"role": "system", "content": "sys"},
            {"role": "user", "content": big},
            {"role": "assistant", "content": big},
            {"role": "user", "content": "u3"},
            {"role": "assistant", "content": "a4"},
            {"role": "user", "content": "u5"},
            {"role": "assistant", "content": "a6"},
            {"role": "user", "content": "u7"},
            {"role": "assistant", "content": "a8"}
        ]});
        let dropped = trim_context_window(&mut body, 500);
        assert_eq!(dropped, 2);
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 7);
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[1]["content"], "u3");
        assert_eq!(msgs[6]["content"], "a8");

        let big2 = "y".repeat(1500);
        let mut body = json!({"messages": [
            {"role": "developer", "content": "dev"},
            {"role": "user", "content": big2},
            {"role": "tool", "content": "t1"},
            {"role": "tool", "content": "t2"},
            {"role": "assistant", "content": "a1"},
            {"role": "user", "content": "u2"},
            {"role": "assistant", "content": "a2"},
            {"role": "user", "content": "u3"},
            {"role": "assistant", "content": "a4"}
        ]});
        let dropped = trim_context_window(&mut body, 400);
        assert_eq!(dropped, 3);
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 6);
        assert_eq!(msgs[0]["role"], "developer");
        assert_eq!(msgs[1]["content"], "a1");
        assert_eq!(msgs[5]["content"], "a4");

        let mut body = json!({"messages": [
            {"role": "user", "content": "u"},
            {"role": "system", "content": "s1"},
            {"role": "system", "content": "s2"},
            {"role": "system", "content": "s3"},
            {"role": "system", "content": "s4"},
            {"role": "system", "content": "s5"},
            {"role": "system", "content": "s6"},
            {"role": "developer", "content": "d7"},
            {"role": "system", "content": "s8"}
        ]});
        let dropped = trim_context_window(&mut body, 10);
        assert_eq!(dropped, 0);
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 9);
        assert_eq!(msgs[0]["content"], "s1");
        assert_eq!(msgs[8]["content"], "u");

        let msgs9: Vec<Value> = (1..=9)
            .map(|i| json!({"role": "user", "content": i.to_string()}))
            .collect();
        let mut body = json!({"messages": msgs9});
        let dropped = trim_context_window(&mut body, 1);
        assert_eq!(dropped, 3);
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 6);
        assert_eq!(msgs[0]["content"], "4");
        assert_eq!(msgs[5]["content"], "9");

        let mut body = json!({"messages": [
            {"role": "user", "content": "a"},
            {"role": "user", "content": "b"},
            {"role": "user", "content": "c"},
            {"role": "user", "content": "d"},
            {"role": "user", "content": "e"},
            {"role": "user", "content": "f"},
            {"role": "user", "content": "g"},
            {"role": "user", "content": "h"},
            {"role": "user", "content": "i"}
        ]});
        let total: usize = body["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m.to_string().len())
            .sum();
        assert_eq!(trim_context_window(&mut body, total), 0);
        assert_eq!(body["messages"].as_array().unwrap().len(), 9);

        let huger = "z".repeat(5000);
        let mut body8 = json!({"messages": (0..8).map(|_| json!({"role": "user", "content": huger})).collect::<Vec<_>>()});
        assert_eq!(trim_context_window(&mut body8, 10), 0);
        assert_eq!(body8["messages"].as_array().unwrap().len(), 8);
        assert_eq!(trim_context_window(&mut body8, 0), 0);
        assert_eq!(body8["messages"].as_array().unwrap().len(), 8);

        let mut no_messages = json!({"input": "x"});
        assert_eq!(trim_context_window(&mut no_messages, 1), 0);
        let mut bad_messages = json!({"messages": "nope"});
        assert_eq!(trim_context_window(&mut bad_messages, 1), 0);
        assert_eq!(bad_messages["messages"], "nope");
    }

    // ---------- v0.2.536：上下文裁剪单次计数 / pick_variant 取模不截断 ----------

    #[test]
    fn trim_context_window_tracks_removed_lengths_and_pick_variant_u64_modulo() {
        // u64 取模：大 seed 不依赖 usize 位宽（u64::MAX % 2 == 1，% 3 == 0）。
        assert_eq!(pick_variant("a|b", u64::MAX), "b");
        assert_eq!(pick_variant("x|y|z", u64::MAX), "x");
        assert_eq!(pick_variant("a|b", (u32::MAX as u64) + 1), "a");
        // (u32::MAX as u64 + 2) = 2^32 + 1，mod 3 == 2 → 第三个候选；32 位截断后会错成其它候选。
        assert_eq!(pick_variant("a|b|c", (u32::MAX as u64) + 2), "c");

        // 1 条 system + 8 条对话：预算 1 字符，裁剪到只剩最近 6 条对话，system 保留。
        let mut body = json!({"messages": [
            {"role": "system", "content": "sys"},
            {"role": "user", "content": "u1"},
            {"role": "assistant", "content": "a1"},
            {"role": "user", "content": "u2"},
            {"role": "assistant", "content": "a2"},
            {"role": "user", "content": "u3"},
            {"role": "assistant", "content": "a3"},
            {"role": "user", "content": "u4"},
            {"role": "assistant", "content": "a4"}
        ]});
        let dropped = trim_context_window(&mut body, 1);
        assert_eq!(dropped, 2);
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 7);
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[1]["content"], "u2");
        assert_eq!(msgs[6]["content"], "a4");

        // 移除大消息后剩余已低于预算：只应丢掉最早那条 + 紧随的孤立 tool，不应继续多丢。
        let big = "x".repeat(3000);
        let mut body = json!({"messages": [
            {"role": "system", "content": "s"},
            {"role": "user", "content": big},
            {"role": "tool", "content": "t1"},
            {"role": "assistant", "content": "a1"},
            {"role": "user", "content": "u2"},
            {"role": "assistant", "content": "a2"},
            {"role": "user", "content": "u3"},
            {"role": "assistant", "content": "a3"},
            {"role": "user", "content": "u4"}
        ]});
        let dropped = trim_context_window(&mut body, 500);
        assert_eq!(dropped, 2);
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 7);
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[1]["content"], "a1");
        assert_eq!(msgs[6]["content"], "u4");
    }

    // ---------- v0.2.541：strip_cc_fingerprints 快筛守卫大小写无关 ----------

    #[test]
    fn v541_strip_cc_fingerprints_detects_mixed_case_variants() {
        // 旧守卫只认全小写 `x-anthropic-` / `cc_` 与 `X-Anthropic-`，这些混合写法会漏剥。
        assert_eq!(
            strip_cc_fingerprints("pre X-ANTHROPIC-Billing: abc123 post"),
            "pre  post"
        );
        assert_eq!(
            strip_cc_fingerprints("pre x-ANTHROPIC-foo=bar post"),
            "pre  post"
        );
        assert_eq!(strip_cc_fingerprints("__CC_foo=bar next"), " next");
        assert_eq!(
            strip_cc_fingerprints("keep __Cc_Foo: v end"),
            "keep  end"
        );
        // 原有小写 / 首字母大写写法与无关文本保持原结果。
        assert_eq!(
            strip_cc_fingerprints("X-Anthropic-Foo = bar, next"),
            ", next"
        );
        assert_eq!(
            strip_cc_fingerprints("pre x-anthropic-billing-header: abc123 post"),
            "pre  post"
        );
        assert_eq!(strip_cc_fingerprints("plain ANTHROPIC text"), "plain ANTHROPIC text");
        assert_eq!(strip_cc_fingerprints(""), "");
    }

    // 手算：SYSTEM/Developer 归入 sys 后 conv 共 7 条 [u1,a1,u2,a2,u3,a3,u4]，
    // 预算 1 只丢 1 条 u1 → dropped=1、8 条 [SYSTEM, Developer, a1..u4]；
    // 若大小写仍敏感则两条系统提示会被当 conv 并可能被丢，长度/首条都会不同。
    #[test]
    fn v556_trim_context_window_system_developer_roles_case_insensitive() {
        let mut body = json!({"messages": [
            {"role": "SYSTEM", "content": "s1"},
            {"role": "Developer", "content": "d1"},
            {"role": "user", "content": "u1"},
            {"role": "assistant", "content": "a1"},
            {"role": "user", "content": "u2"},
            {"role": "assistant", "content": "a2"},
            {"role": "user", "content": "u3"},
            {"role": "assistant", "content": "a3"},
            {"role": "user", "content": "u4"}
        ]});
        let dropped = trim_context_window(&mut body, 1);
        assert_eq!(dropped, 1);
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 8);
        assert_eq!(msgs[0]["role"], "SYSTEM");
        assert_eq!(msgs[1]["role"], "Developer");
        assert_eq!(msgs[2]["content"], "a1");
        assert_eq!(msgs[7]["content"], "u4");
        // 标准小写 role 行为不变：1 条 system + 8 条对话（共 9 条）→ 丢 2 留 7。
        let mut norm = json!({"messages": [
            {"role": "system", "content": "s"},
            {"role": "user", "content": "u1"},
            {"role": "assistant", "content": "a1"},
            {"role": "user", "content": "u2"},
            {"role": "assistant", "content": "a2"},
            {"role": "user", "content": "u3"},
            {"role": "assistant", "content": "a3"},
            {"role": "user", "content": "u4"},
            {"role": "assistant", "content": "a4"}
        ]});
        assert_eq!(trim_context_window(&mut norm, 1), 2);
        let n = norm["messages"].as_array().unwrap();
        assert_eq!(n.len(), 7);
        assert_eq!(n[0]["role"], "system");
        assert_eq!(n[1]["content"], "u2");
        assert_eq!(n[6]["content"], "a4");
    }

    // ---- v0.2.564：map_tool_name 对工具名首尾空白做加性归一 ----
    #[test]
    fn v564_map_tool_name_trims_surrounding_whitespace() {
        // 手算：trim 后精确查表或剥 `acp_` 前缀；大小写仍敏感，未知/已别名/纯空白均 None。
        assert_eq!(map_tool_name("  ask_user_question ").as_deref(), Some("ask_user"));
        assert_eq!(map_tool_name("\tTodoWrite\n").as_deref(), Some("task_notes"));
        assert_eq!(map_tool_name(" apply_patch ").as_deref(), Some("patch_source"));
        assert_eq!(map_tool_name("  acp_cache  ").as_deref(), Some("tool_cache"));
        assert_eq!(map_tool_name(" acp_ ").as_deref(), Some("tool_"));
        assert_eq!(map_tool_name("   "), None);
        assert_eq!(map_tool_name(" ACP_x "), None);
        assert_eq!(map_tool_name(" ASK_USER_QUESTION "), None);
        assert_eq!(map_tool_name(" ask_user "), None);
        assert_eq!(map_tool_name(" unknown_tool "), None);
        // 常规无空白输入结果不变。
        assert_eq!(map_tool_name("ask_user_question").as_deref(), Some("ask_user"));
        assert_eq!(map_tool_name("acp_a_b").as_deref(), Some("tool_a_b"));
    }

    #[test]
    fn v583_sum_chars_saturating_matches_inline_and_guards_edges() {
        // 手算：空迭代器 → 0；[1,2,3,4] → 10。
        assert_eq!(v583_sum_chars_saturating(Vec::<usize>::new()), 0);
        assert_eq!(v583_sum_chars_saturating(vec![1usize, 2, 3, 4]), 10);
        assert_eq!(v583_sum_chars_saturating([0usize; 8]), 0);
        // 单元素恒等。
        assert_eq!(v583_sum_chars_saturating(vec![42usize]), 42);
        // 极值守卫：usize::MAX 累加后再加任何正数仍钳在 MAX（不回绕）。
        assert_eq!(v583_sum_chars_saturating(vec![usize::MAX]), usize::MAX);
        assert_eq!(v583_sum_chars_saturating(vec![usize::MAX, 1]), usize::MAX);
        assert_eq!(v583_sum_chars_saturating(vec![usize::MAX, usize::MAX]), usize::MAX);
        assert_eq!(v583_sum_chars_saturating(vec![usize::MAX - 1, 1]), usize::MAX);
        assert_eq!(v583_sum_chars_saturating(vec![usize::MAX - 1, 2]), usize::MAX);
        // 逐位对照原 fold 表达式。
        for lens in [
            vec![],
            vec![0usize],
            vec![7usize, 11, 13],
            vec![usize::MAX / 2, usize::MAX / 2, 1],
            vec![usize::MAX, 0],
        ] {
            let expect = lens
                .iter()
                .copied()
                .fold(0usize, |acc, n| acc.saturating_add(n));
            assert_eq!(v583_sum_chars_saturating(lens.iter().copied()), expect);
        }
        // 与 trim_context_window 的行为一致：小预算仍能裁剪旧消息。
        let mut body = json!({"messages": [
            {"role": "system", "content": "s"},
            {"role": "user", "content": "u1"},
            {"role": "assistant", "content": "a1"},
            {"role": "user", "content": "u2"},
            {"role": "assistant", "content": "a2"},
            {"role": "user", "content": "u3"},
            {"role": "assistant", "content": "a3"},
            {"role": "user", "content": "u4"},
            {"role": "assistant", "content": "a4"}
        ]});
        assert_eq!(trim_context_window(&mut body, 1), 2);
        assert_eq!(body["messages"].as_array().unwrap().len(), 7);
        // 预算 0 直接早退不裁剪。
        let mut body0 = json!({"messages": [
            {"role": "user", "content": "u1"},
            {"role": "assistant", "content": "a1"}
        ]});
        assert_eq!(trim_context_window(&mut body0, 0), 0);
    }

    // ---- v0.2.659：pick_variant 的多候选分隔符判定抽成纯函数 v659_has_variant_separator ----
    #[test]
    fn v659_has_variant_separator_matches_inline_and_pick_variant() {
        // 手算：含 `|` 才走候选轮换。
        assert!(!v659_has_variant_separator(""));
        assert!(!v659_has_variant_separator("plain"));
        assert!(v659_has_variant_separator("|"));
        assert!(v659_has_variant_separator("a|b"));
        assert!(v659_has_variant_separator("|b"));
        assert!(v659_has_variant_separator("a|"));
        assert!(v659_has_variant_separator("a|b|c"));
        assert!(v659_has_variant_separator("中文|英文"));
        assert!(!v659_has_variant_separator("中文无分隔"));
        // 逐样本对照旧内联式 `replacement.contains('|')` 并统计含分隔符数。
        let samples = [
            "",
            "plain",
            "a b c",
            "a|b",
            "x|y|z",
            "|",
            "|a",
            "a|",
            "中文|中文",
            "no_sep_here",
        ];
        let mut cases = 0usize;
        let mut with_sep = 0usize;
        for s in samples {
            let old = s.contains('|');
            assert_eq!(v659_has_variant_separator(s), old, "s={s:?}");
            if v659_has_variant_separator(s) {
                with_sep += 1;
            }
            cases += 1;
        }
        // 手算：samples 中含 `|` 的是 a|b、x|y|z、|、|a、a|、中文|中文 共 6 项。
        assert_eq!(cases, 10);
        assert_eq!(with_sep, 6);
        // 入口串联：无分隔符原样返回，有分隔符按 seed 取模轮换。
        assert_eq!(pick_variant("plain", 12345), "plain");
        assert_eq!(pick_variant("a|b", 0), "a");
        assert_eq!(pick_variant("a|b", 1), "b");
        assert_eq!(pick_variant("a|b", u64::MAX), "b");
    }
}
