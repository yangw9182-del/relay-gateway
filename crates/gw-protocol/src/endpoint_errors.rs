//! 上游「端点不对 / 该换 API」错误的识别，以及 4xx 中文/转义错误体的解码。
//!
//! 移植自 magpie `internal/catalog/catalog.go` 的 `WrongEndpoint`、
//! `ToolsConflict`、`NoRoute`、`APIRefused`、`NoChannel`、`PointsToImagesAPI`、
//! `PointsToChat`、`Words`。其中 2026-12-27 的提交 `f2332601` 新增了对
//! `endpoint_not_supported` 与中文「…不支持 /v1/messages；请改用
//! /v1/chat/completions」的识别（ccodes.dev 一类转发的 403，按模型记住改走
//! Chat；`model_not_in_group` 不算，因为那说的是模型整个分组都没有）。
//!
//! 纯逻辑、无 IO；只提供判定，不改路由。

use serde_json::Value;

/// 上游错误体中可识别的「模型存在、但不在所问的端点上」措辞（小写比较）。
const WRONG_ENDPOINT_PHRASES: &[&str] = &[
    "not a chat model",
    "not supported in the v1/chat/completions",
    "not supported in /v1/chat/completions",
    "not supported in the v1/responses",
    "not supported in /v1/responses",
    "only supported in v1/responses",
    "only supported in /v1/responses",
    "use v1/completions",
    "use /v1/completions",
    "use v1/responses",
    "use /v1/responses",
    "use v1/chat/completions",
    "use /v1/chat/completions",
    "not accessible via the", // Copilot
    "unsupported_api_for_model",
    // Copilot 的 /v1/messages：模型只在别的 API 上有（GPT-4.1、Gemini…）；
    // 模型根本不存在时它说的是 model_not_supported
    "no model endpoints available given user constraints",
    // OpenCode
    "is not supported for format",
    "does not support this protocol",
    // 带工具只在 Responses 上服务的中转（#1308）
    "requires responses",
    // AgentRouter 中文拒绝（#3766）
    "不支持 /v1/chat/completions 接口",
    "改用 /v1/responses",
    // 反过来：只开 Chat 的模型被问 Messages（ccodes.dev 403，2026-12-27 f2332601）。
    // 分组整个没有该模型时它返回 model_not_in_group，不点名任何端点，不算。
    "改用 /v1/chat/completions",
    "endpoint_not_supported",
    // WandAPI 一类的「入口协议」措辞（404）
    "入口协议",
];

/// 把错误体变成「可直接做子串匹配的文本」：若体里有 `\u` 转义，则尝试按
/// JSON 解析，并把所有字符串值按遍历顺序各加一个换行接在原体之后（Go
/// `Words` 的原样移植），这样被 `json.dumps` 转义成 `\uXXXX` 的中文也能
/// 被读到；不是合法 JSON 时原样返回。
pub fn words(body: &[u8]) -> Vec<u8> {
    if !body.windows(2).any(|w| w == b"\\u") {
        return body.to_vec();
    }
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return body.to_vec();
    };
    let mut out = body.to_vec();
    fn walk(out: &mut Vec<u8>, v: &Value) {
        match v {
            Value::String(s) => {
                out.push(b'\n');
                out.extend_from_slice(s.as_bytes());
            }
            Value::Array(items) => {
                for x in items {
                    walk(out, x);
                }
            }
            Value::Object(map) => {
                for x in map.values() {
                    walk(out, x);
                }
            }
            _ => {}
        }
    }
    walk(&mut out, &v);
    out
}

/// 解码后的小写文本，供各判定函数匹配。
fn folded(body: &[u8]) -> String {
    String::from_utf8_lossy(&words(body)).to_lowercase()
}

/// 把 `words` 里的转义字符串按 JSON 语义取出后做子串匹配的辅助（测试用不到）。
pub fn contains_phrase(body: &[u8], phrase: &str) -> bool {
    folded(body).contains(&phrase.to_lowercase())
}

/// 某厂商的拒绝提到 images/generations：模型是画图的，该走 Images API。
pub fn points_to_images_api(text: &str) -> bool {
    text.to_lowercase().contains("images/generations")
}

/// 反向：Images API 的拒绝提到 chat/completions。
pub fn points_to_chat(text: &str) -> bool {
    text.to_lowercase().contains("chat/completions")
}

/// OpenAI 新版对 Chat Completions 上「带工具 + 推理」的拒绝，只点名
/// Responses 是可用之处：`tools conflict with the (requested|default)
/// 'reasoning_effort' in Chat Completions`（正则
/// `(?i)tools conflict with the (?:requested|default)\W+reasoning_effort\W+in chat completions`）。
/// 入参是已小写、解码后的文本。
fn tools_conflict_folded(msg: &str) -> bool {
    fn is_word_char(c: char) -> bool {
        c.is_ascii_alphanumeric() || c == '_'
    }
    const NEEDLE: &str = "tools conflict with the ";
    for (idx, _) in msg.match_indices(NEEDLE) {
        let mut rest = &msg[idx + NEEDLE.len()..];
        rest = if let Some(r) = rest.strip_prefix("requested") {
            r
        } else if let Some(r) = rest.strip_prefix("default") {
            r
        } else {
            continue;
        };
        // \W+：至少一个非单词字符
        let after_word = rest.trim_start_matches(|c: char| !is_word_char(c));
        if after_word.len() == rest.len() {
            continue;
        }
        let Some(after_effort) = after_word.strip_prefix("reasoning_effort") else {
            continue;
        };
        let after_gap = after_effort.trim_start_matches(|c: char| !is_word_char(c));
        if after_gap.len() == after_effort.len() {
            continue;
        }
        if after_gap.starts_with("in chat completions") {
            return true;
        }
    }
    false
}

/// `body` 是否是上述 tools/reasoning_effort 冲突拒绝。
pub fn tools_conflict(body: &[u8]) -> bool {
    tools_conflict_folded(&folded(body))
}

/// 中转（New API 系）答复「该 API 的通道不支持此端点」：`not implemented`
/// 或 `endpoint not supported`，状态码 ≥400（常见 400 或 500）。
pub fn no_route(status: i32, body: &[u8]) -> bool {
    if status < 400 {
        return false;
    }
    let msg = folded(body);
    msg.contains("not implemented") || msg.contains("endpoint not supported")
}

/// 拒绝针对的是 API 本身而非模型：sub2api 对未放行 Messages 的 key 组返回
/// 403 `This group does not allow /v1/messages dispatch`。
pub fn api_refused(status: i32, body: &[u8]) -> bool {
    if !(400..500).contains(&status) {
        return false;
    }
    folded(body).contains("does not allow /v1/messages dispatch")
}

/// 503（或部分 fork 的 404）表示所问 API 上没有模型对应的通道：
/// 换同一中转的另一个 API 可能就能用。
pub fn no_channel(status: i32, body: &[u8]) -> bool {
    if status != 503 && status != 404 {
        return false;
    }
    let msg = folded(body);
    for phrase in ["no available channel", "无可用渠道", "没有可用渠道"] {
        if msg.contains(phrase) {
            return true;
        }
    }
    // 404 且 code/type 为 model_not_found 时，还要求消息点名了 channel /
    // 渠道 / 分组 / under group；否则那只是「模型不存在」。
    if status == 404 {
        if let Ok(v) = serde_json::from_slice::<Value>(body) {
            if let Some(err) = v.get("error") {
                let code = err.get("code").and_then(Value::as_str).unwrap_or("");
                let kind = err.get("type").and_then(Value::as_str).unwrap_or("");
                if code == "model_not_found" || kind == "model_not_found" {
                    let m = err
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_lowercase();
                    return ["channel", "渠道", "分组", "under group"]
                        .iter()
                        .any(|p| m.contains(p));
                }
            }
        }
    }
    false
}

/// `status` 处于 4xx、且错误体表明「模型存在但不在所问的端点/协议上」：
/// 应改问同一上游的另一个 API（并可按模型记住）。
///
/// 只认 400..=499；5xx 与 2xx 一律不算。429 的 rate limit 文案不含上述
/// 任何措辞，也会返回 `false`。
pub fn wrong_endpoint(status: i32, body: &[u8]) -> bool {
    if !(400..500).contains(&status) {
        return false;
    }
    let msg = folded(body);
    if WRONG_ENDPOINT_PHRASES.iter().any(|p| msg.contains(p)) {
        return true;
    }
    tools_conflict_folded(&msg) || api_refused(status, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CC_ODES_NO_MESSAGES: &str = r#"{"error":{"classification":"client","message":"当前模型在这个分组不支持 /v1/messages；请改用 /v1/chat/completions","type":"endpoint_not_supported"}}"#;
    const CC_ODES_NOT_IN_GROUP: &str = r#"{"error":{"classification":"client","message":"这把密钥配置的分组无法调用该模型，请检查密钥的分组配置或重新创建密钥","type":"model_not_in_group"}}"#;
    const SUB2API_NO_DISPATCH: &str = r#"{"type":"error","error":{"type":"permission_error","message":"This group does not allow /v1/messages dispatch"}}"#;
    const TOOLS_ON_CHAT_REFUSED: &str = r#"{"error":{"message":"status_code=400, gpt-6.1-sol requires Responses for tool calls; this account only supports Chat Completions","type":"invalid_request_error"}}"#;
    const AGENT_ROUTER_REFUSAL: &str = r#"{"error":{"message":"模型 gpt-5.6-sol 不支持 /v1/chat/completions 接口，请改用 /v1/responses（OpenAI Responses API）。","type":"invalid_request_error"}}"#;

    fn tools_conflict_refusal(effort: &str) -> String {
        let which = if effort.is_empty() {
            "the default 'reasoning_effort'"
        } else {
            "the requested 'reasoning_effort'"
        };
        format!(
            "{{\"error\":{{\"message\":\"On this model, function tools conflict with {which} in Chat Completions. To disable reasoning in Chat, set 'reasoning_effort' to 'none'. For reasoning across tool turns, check whether /v1/responses supports your model and settings.\",\"type\":\"invalid_request_error\"}}}}"
        )
    }

    /// 把非 ASCII 字符转成 Go `strconv.QuoteToASCII` / Python `json.dumps`
    /// 风格的 `\uXXXX` 转义，验证 `Words` 能读回转义后的中文。
    fn ascii_escaped(message: &str) -> String {
        let mut esc = String::new();
        for c in message.chars() {
            let cp = c as u32;
            if cp < 0x80 {
                if c == '"' || c == '\\' {
                    esc.push('\\');
                }
                esc.push(c);
            } else {
                esc.push_str(&format!("\\u{cp:04x}"));
            }
        }
        format!(r#"{{"error":{{"message":"{esc}","type":"invalid_request_error"}}}}"#)
    }

    // 上游 gateway_test.go TestWrongEndpoint 的向量（含 2026-12-27 新增的 ccodes 403）
    #[test]
    fn wrong_endpoint_matches_upstream_vectors() {
        let conflict_high = tools_conflict_refusal("high");
        let conflict_default = tools_conflict_refusal("");
        let agent_said = "模型 gpt-5.6-sol 不支持 /v1/chat/completions 接口，请改用 /v1/responses（OpenAI Responses API）。";
        let escaped = ascii_escaped(agent_said);
        let cases: Vec<(i32, String, bool)> = vec![
            (400, r#"{"error":{"message":"not a chat model; use /v1/responses"}}"#.into(), true),
            (404, "use v1/completions".into(), true),
            (400, r#"{"code":null,"message":"model \"gpt-6-sol\" is not accessible via the /chat/completions endpoint","type":"invalid_request_error"}"#.into(), true),
            (400, r#"{"error":{"message":"model not accessible","code":"unsupported_api_for_model"}}"#.into(), true),
            (400, r#"{"type":"error","error":{"type":"ModelError","message":"Model grok-4.7 is not supported for format anthropic"}}"#.into(), true),
            (400, r#"{"type":"error","error":{"type":"invalid_request_error","message":"Model does not support this protocol."}}"#.into(), true),
            (400, "no model endpoints available given user constraints\n".into(), true),
            (400, TOOLS_ON_CHAT_REFUSED.into(), true),
            (400, conflict_high, true),
            (400, conflict_default, true),
            (400, AGENT_ROUTER_REFUSAL.into(), true),
            (400, escaped, true),
            (400, r#"{"error":{"message":"模型 gpt-5.6-sol 不支持 /v1/chat/completions 接口"}}"#.into(), true),
            (400, r#"{"error":{"message":"请改用 /v1/responses（OpenAI Responses API）。"}}"#.into(), true),
            (404, r#"{"error":{"message":"模型 gpt-6.1-sol 不支持当前入口协议","type":"new_api_error"}}"#.into(), true),
            (404, r#"{"error":{"message":"模型 gpt-6.1-sol 不存在","type":"new_api_error"}}"#.into(), false),
            (404, r#"{"error":{"message":"当前没有能承接该入口协议的货源","type":"new_api_error"}}"#.into(), true),
            (403, SUB2API_NO_DISPATCH.into(), true),
            // ccodes.dev 403：只在 Chat 上服务的模型被问 Messages；分组整个没有时不算
            (403, CC_ODES_NO_MESSAGES.into(), true),
            (403, r#"{"error":{"message":"当前模型在这个分组不支持 /v1/messages；请改用 /v1/chat/completions"}}"#.into(), true),
            (403, CC_ODES_NOT_IN_GROUP.into(), false),
            (400, r#"{"error":{"message":"当前分组 default 下对于模型 gone 无可用渠道"}}"#.into(), false),
            (400, r#"{"error":{"message":"The requested model is not supported.","code":"model_not_supported"}}"#.into(), false),
            (429, "rate limit".into(), false),
            (500, "use v1/responses".into(), false),
            (200, "use v1/responses".into(), false),
        ];
        for (status, body, want) in cases {
            assert_eq!(wrong_endpoint(status, body.as_bytes()), want, "status {status}: {body}");
        }
    }

    #[test]
    fn tools_conflict_needs_both_parts_and_a_separator() {
        let msg = tools_conflict_refusal("high");
        assert!(tools_conflict(msg.as_bytes()));
        assert!(tools_conflict(tools_conflict_refusal("").as_bytes()));
        // 引号是 \W，算分隔符（上游正则如此）：`requested'reasoning_effort'in` 仍匹配
        assert!(tools_conflict(br#"{"error":{"message":"tools conflict with the requested'reasoning_effort'in chat completions"}}"#));
        // 没有非单词字符分隔（`_` 是单词字符）、或中间词不对，都不算
        assert!(!tools_conflict(br#"{"error":{"message":"tools conflict with the requested_reasoning_effort_in chat completions"}}"#));
        assert!(!tools_conflict(br#"{"error":{"message":"tools conflict with the requested reasoning in chat completions"}}"#));
        // 字面量被转义成 \u 后仍能读到
        let escaped = ascii_escaped("tools conflict with the default 'reasoning_effort' in Chat Completions");
        assert!(tools_conflict(escaped.as_bytes()));
    }

    #[test]
    fn no_route_api_refused_and_no_channel() {
        assert!(no_route(500, b"not implemented"));
        assert!(no_route(400, b"codex channel: /v1/chat/completions endpoint not supported"));
        assert!(!no_route(200, b"not implemented"));
        assert!(!no_route(400, b"ordinary bad request"));

        assert!(api_refused(403, SUB2API_NO_DISPATCH.as_bytes()));
        assert!(!api_refused(500, SUB2API_NO_DISPATCH.as_bytes()));
        // 转义后的同一消息也认
        assert!(api_refused(
            403,
            ascii_escaped("This group does not allow /v1/messages dispatch").as_bytes()
        ));

        let channel_claude = r#"{"type":"error","error":{"type":"new_api_error","message":"No available channel for model gpt-6.1-sol under group default (request id: 20261111093000123456789)"}}"#;
        let channel_openai = r#"{"error":{"message":"No available channel for model claude-sonnet-4-5 under group default (request id: 20261111093000123456790)","type":"new_api_error","param":"","code":"model_not_found"}}"#;
        assert!(no_channel(503, channel_claude.as_bytes()));
        assert!(no_channel(503, channel_openai.as_bytes()));
        assert!(no_channel(404, r#"{"error":{"message":"no channel for model m under group g","type":"model_not_found","code":"model_not_found"}}"#.as_bytes()));
        assert!(no_channel(404, r#"{"error":{"message":"模型 m 无可用渠道","code":"model_not_found"}}"#.as_bytes()));
        assert!(!no_channel(404, r#"{"error":{"message":"model m not found","type":"model_not_found","code":"model_not_found"}}"#.as_bytes()));
        assert!(!no_channel(400, channel_claude.as_bytes()));
        assert!(!no_channel(404, b"not found"));
    }

    #[test]
    fn words_decodes_json_escapes_and_keeps_non_json() {
        let raw = br#"{"error":{"message":"plain"}}"#;
        assert_eq!(words(raw), raw.to_vec());
        let raw_with_escape = br#"{"error":{"message":"\u4e2d\u6587"}}"#;
        let got = words(raw_with_escape);
        let text = String::from_utf8(got).unwrap();
        assert!(text.contains("\n中文"), "{text}");
        // 非法 JSON：即使含 \u 也原样返回
        let broken = br#"{"error": "\u12"#;
        assert_eq!(words(broken), broken.to_vec());
        assert!(points_to_images_api("Model X is an image model. Use /v1/Images/Generations"));
        assert!(points_to_chat("this model draws; use /v1/Chat/Completions instead"));
        assert!(!points_to_chat("use /v1/images/generations"));
        assert!(contains_phrase(raw_with_escape, "中文"));
    }
}
