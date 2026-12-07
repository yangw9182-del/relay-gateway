//! Anthropic Messages ↔ OpenAI Chat 转换（纯逻辑，无 IO）。

use std::collections::BTreeMap;

use bytes::Bytes;
use serde_json::{json, Map, Value};

use crate::chat::{
    anthropic_stop, anthropic_tool_choice, args_object, first_choice, make_id, resp_model, text_of,
    thinking_of, tool_calls_of, usage_num,
};
use crate::sse::{frame, SseEvent};
use crate::StreamEncoder;

fn extract_system(sys: &Value) -> Option<String> {
    match sys {
        Value::String(s) => {
            let t = s.trim();
            (!t.is_empty()).then(|| s.clone())
        }
        Value::Array(arr) => {
            let mut parts = Vec::new();
            for item in arr {
                if let Some(t) = item.get("text").and_then(Value::as_str) {
                    if !t.is_empty() {
                        parts.push(t.to_string());
                    }
                } else if let Some(s) = item.as_str() {
                    if !s.is_empty() {
                        parts.push(s.to_string());
                    }
                }
            }
            (!parts.is_empty()).then(|| parts.join("\n\n"))
        }
        _ => None,
    }
}

fn convert_content_block_for_chat(b: &Value) -> Option<Value> {
    let ty = b.get("type").and_then(Value::as_str).unwrap_or("");
    match ty {
        "text" => {
            let text = b.get("text").and_then(Value::as_str).unwrap_or("");
            Some(json!({"type": "text", "text": text}))
        }
        "image" => {
            let src = b.get("source")?;
            let st = src.get("type").and_then(Value::as_str).unwrap_or("");
            if st == "base64" {
                let mt = src
                    .get("media_type")
                    .and_then(Value::as_str)
                    .unwrap_or("image/png");
                let data = src.get("data").and_then(Value::as_str).unwrap_or("");
                Some(json!({
                    "type": "image_url",
                    "image_url": {"url": format!("data:{mt};base64,{data}")}
                }))
            } else if st == "url" {
                let url = src.get("url").and_then(Value::as_str).unwrap_or("");
                Some(json!({"type": "image_url", "image_url": {"url": url}}))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Anthropic Messages 请求体 → OpenAI Chat Completions 请求体。
pub fn request_to_chat(body: &Value) -> Result<Value, String> {
    let Some(src) = body.as_object() else {
        return Err("请求体必须是 JSON 对象".into());
    };
    let mut out = Map::new();
    if let Some(m) = src.get("model") {
        out.insert("model".into(), m.clone());
    }

    let mut messages: Vec<Value> = Vec::new();
    if let Some(sys_txt) = src.get("system").and_then(extract_system) {
        messages.push(json!({"role": "system", "content": sys_txt}));
    }

    if let Some(Value::Array(msgs)) = src.get("messages") {
        for msg in msgs {
            let role = msg.get("role").and_then(Value::as_str).unwrap_or("user");
            let content = msg.get("content").unwrap_or(&Value::Null);
            match content {
                Value::String(s) => {
                    messages.push(json!({"role": role, "content": s}));
                }
                Value::Array(blocks) => {
                    let mut tool_results: Vec<Value> = Vec::new();
                    let mut tool_calls: Vec<Value> = Vec::new();
                    let mut normal_blocks: Vec<Value> = Vec::new();

                    for b in blocks {
                        let ty = b.get("type").and_then(Value::as_str).unwrap_or("");
                        match ty {
                            "thinking" | "redacted_thinking" => {
                                // 上游中转站不能回传 thinking 块
                            }
                            "tool_result" => {
                                let id = b
                                    .get("tool_use_id")
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                let c = b.get("content").unwrap_or(&Value::Null);
                                let str_content = match c {
                                    Value::String(s) => Value::String(s.clone()),
                                    Value::Array(_) => Value::String(text_of(c)),
                                    Value::Null => Value::String(String::new()),
                                    other => Value::String(other.to_string()),
                                };
                                tool_results.push(json!({
                                    "role": "tool",
                                    "tool_call_id": id,
                                    "content": str_content,
                                }));
                            }
                            "tool_use" => {
                                let id = b
                                    .get("id")
                                    .and_then(Value::as_str)
                                    .map(str::to_string)
                                    .unwrap_or_else(|| make_id("call", "tu"));
                                let name = b.get("name").and_then(Value::as_str).unwrap_or("");
                                let args = b
                                    .get("input")
                                    .map(|v| match v {
                                        Value::String(s) => s.clone(),
                                        other => other.to_string(),
                                    })
                                    .unwrap_or_else(|| "{}".into());
                                tool_calls.push(json!({
                                    "id": id,
                                    "type": "function",
                                    "function": {"name": name, "arguments": args},
                                }));
                            }
                            _ => {
                                if let Some(nb) = convert_content_block_for_chat(b) {
                                    normal_blocks.push(nb);
                                }
                            }
                        }
                    }

                    // 关键约束：同一条 user 消息里的 tool_result 必须在文本前面
                    if !tool_results.is_empty() {
                        messages.extend(tool_results);
                    }

                    if role == "assistant" {
                        if !tool_calls.is_empty() || !normal_blocks.is_empty() {
                            let mut am = Map::new();
                            am.insert("role".into(), json!("assistant"));
                            if normal_blocks.is_empty() {
                                am.insert("content".into(), Value::Null);
                            } else if normal_blocks
                                .iter()
                                .all(|x| x.get("type").and_then(Value::as_str) == Some("text"))
                            {
                                let joined: String = normal_blocks
                                    .iter()
                                    .filter_map(|x| x.get("text").and_then(Value::as_str))
                                    .collect::<Vec<_>>()
                                    .join("");
                                am.insert("content".into(), Value::String(joined));
                            } else {
                                am.insert("content".into(), Value::Array(normal_blocks));
                            }
                            if !tool_calls.is_empty() {
                                am.insert("tool_calls".into(), Value::Array(tool_calls));
                            }
                            messages.push(Value::Object(am));
                        }
                    } else if !normal_blocks.is_empty() {
                        if normal_blocks
                            .iter()
                            .all(|x| x.get("type").and_then(Value::as_str) == Some("text"))
                        {
                            let joined: String = normal_blocks
                                .iter()
                                .filter_map(|x| x.get("text").and_then(Value::as_str))
                                .collect::<Vec<_>>()
                                .join("");
                            messages.push(json!({"role": role, "content": joined}));
                        } else {
                            messages.push(json!({"role": role, "content": normal_blocks}));
                        }
                    }
                }
                _ => {
                    messages.push(json!({"role": role, "content": ""}));
                }
            }
        }
    }
    out.insert("messages".into(), Value::Array(messages));

    if let Some(Value::Array(tools)) = src.get("tools") {
        let mut chat_tools = Vec::new();
        for t in tools {
            let Some(name) = t.get("name").and_then(Value::as_str) else {
                continue;
            };
            let mut f = Map::new();
            f.insert("name".into(), json!(name));
            if let Some(d) = t.get("description") {
                f.insert("description".into(), d.clone());
            }
            f.insert(
                "parameters".into(),
                t.get("input_schema")
                    .cloned()
                    .unwrap_or_else(|| json!({"type": "object", "properties": {}})),
            );
            chat_tools.push(json!({"type": "function", "function": Value::Object(f)}));
        }
        if !chat_tools.is_empty() {
            out.insert("tools".into(), Value::Array(chat_tools));
        }
    }

    if let Some(tc) = src.get("tool_choice").and_then(anthropic_tool_choice) {
        out.insert("tool_choice".into(), tc);
    }

    let max_tokens = src
        .get("max_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(1024);
    out.insert("max_tokens".into(), json!(max_tokens));

    if let Some(v) = src.get("temperature") {
        out.insert("temperature".into(), v.clone());
    }
    if let Some(v) = src.get("top_p") {
        out.insert("top_p".into(), v.clone());
    }
    if let Some(v) = src.get("stop_sequences") {
        out.insert("stop".into(), v.clone());
    }
    if let Some(uid) = src
        .get("metadata")
        .and_then(|m| m.get("user_id"))
        .and_then(Value::as_str)
    {
        if !uid.trim().is_empty() {
            out.insert("user".into(), json!(uid.trim()));
        }
    }
    if let Some(th) = src.get("thinking") {
        if th.get("type").and_then(Value::as_str) == Some("enabled") {
            let budget = th.get("budget_tokens").and_then(Value::as_u64).unwrap_or(8192);
            let effort = if budget >= 16_000 {
                "high"
            } else if budget >= 4_000 {
                "medium"
            } else {
                "low"
            };
            out.insert("reasoning_effort".into(), json!(effort));
        } else if th.get("type").and_then(Value::as_str) == Some("adaptive") {
            out.insert("reasoning_effort".into(), json!("high"));
        }
    }
    out.insert(
        "stream".into(),
        Value::Bool(src.get("stream").and_then(Value::as_bool).unwrap_or(false)),
    );
    Ok(Value::Object(out))
}

/// OpenAI Chat Completions JSON 响应 → Anthropic Messages 响应。
pub fn response_from_chat(chat: &Value, req_model: &str) -> Value {
    let model = resp_model(chat, req_model);
    let choice = first_choice(chat);
    let msg = choice.and_then(|c| c.get("message")).unwrap_or(&Value::Null);
    let finish = choice
        .and_then(|c| c.get("finish_reason"))
        .and_then(Value::as_str);

    let thinking = thinking_of(msg);
    let text = msg.get("content").map(text_of).unwrap_or_default();
    let calls = tool_calls_of(msg);

    let mut content: Vec<Value> = Vec::new();
    if !thinking.is_empty() {
        content.push(json!({"type": "thinking", "thinking": thinking}));
    }
    if !text.is_empty() || (thinking.is_empty() && calls.is_empty()) {
        content.push(json!({"type": "text", "text": text}));
    }
    for c in &calls {
        content.push(json!({
            "type": "tool_use",
            "id": if c.id.is_empty() { make_id("toolu", &c.name) } else { c.id.clone() },
            "name": c.name,
            "input": args_object(&c.arguments),
        }));
    }

    let usage = chat.get("usage").unwrap_or(&Value::Null);
    let in_tok = usage_num(usage, &["prompt_tokens", "input_tokens"]).unwrap_or(0);
    let out_tok = usage_num(usage, &["completion_tokens", "output_tokens"]).unwrap_or(0);
    let cache_read = usage
        .pointer("/prompt_tokens_details/cached_tokens")
        .and_then(Value::as_u64)
        .or_else(|| usage_num(usage, &["cache_read_input_tokens"]));

    let mut uobj = json!({"input_tokens": in_tok, "output_tokens": out_tok});
    if let Some(cr) = cache_read {
        uobj["cache_read_input_tokens"] = json!(cr);
    }

    json!({
        "id": make_id("msg", &model),
        "type": "message",
        "role": "assistant",
        "model": model,
        "content": content,
        "stop_reason": anthropic_stop(finish, !calls.is_empty()),
        "stop_sequence": Value::Null,
        "usage": uobj,
    })
}

/// 本地快速估算 `/v1/messages/count_tokens`。
pub fn count_tokens_estimate(body: &Value) -> u64 {
    fn chars_of(v: &Value) -> usize {
        match v {
            Value::String(s) => s.chars().count(),
            Value::Array(a) => a.iter().map(chars_of).sum(),
            Value::Object(o) => o.values().map(chars_of).sum(),
            _ => 0,
        }
    }
    let mut chars = 0usize;
    if let Some(s) = body.get("system") {
        chars += chars_of(s);
    }
    if let Some(m) = body.get("messages") {
        chars += chars_of(m);
    }
    if let Some(t) = body.get("tools") {
        chars += chars_of(t);
    }
    ((chars / 3).max(1)) as u64
}

#[derive(Default)]
struct PendingToolBlock {
    block_index: usize,
    id: String,
    name: String,
    started: bool,
    stopped: bool,
}

/// Anthropic 流式状态机：把上游 OpenAI Chat SSE 事件严格编码为 Anthropic Messages 事件序列。
pub struct AnthropicStreamEncoder {
    model: String,
    msg_id: String,
    started_msg: bool,
    next_index: usize,
    thinking_idx: Option<usize>,
    text_idx: Option<usize>,
    tools: BTreeMap<usize, PendingToolBlock>,
    finish_reason: Option<String>,
    saw_any_tool: bool,
    in_tokens: u64,
    out_tokens: u64,
    finished: bool,
}

impl AnthropicStreamEncoder {
    pub fn new(model: &str) -> Self {
        Self {
            model: model.to_string(),
            msg_id: make_id("msg", model),
            started_msg: false,
            next_index: 0,
            thinking_idx: None,
            text_idx: None,
            tools: BTreeMap::new(),
            finish_reason: None,
            saw_any_tool: false,
            in_tokens: 0,
            out_tokens: 0,
            finished: false,
        }
    }

    fn ensure_started(&mut self, out: &mut Vec<Bytes>) {
        if self.started_msg {
            return;
        }
        self.started_msg = true;
        let payload = json!({
            "type": "message_start",
            "message": {
                "id": self.msg_id,
                "type": "message",
                "role": "assistant",
                "model": self.model,
                "content": [],
                "stop_reason": Value::Null,
                "stop_sequence": Value::Null,
                "usage": {"input_tokens": self.in_tokens, "output_tokens": 1}
            }
        });
        out.push(frame(Some("message_start"), &payload.to_string()));
    }

    fn close_thinking(&mut self, out: &mut Vec<Bytes>) {
        if let Some(idx) = self.thinking_idx.take() {
            let p = json!({"type": "content_block_stop", "index": idx});
            out.push(frame(Some("content_block_stop"), &p.to_string()));
        }
    }

    fn close_text(&mut self, out: &mut Vec<Bytes>) {
        if let Some(idx) = self.text_idx.take() {
            let p = json!({"type": "content_block_stop", "index": idx});
            out.push(frame(Some("content_block_stop"), &p.to_string()));
        }
    }

    fn close_all_blocks(&mut self, out: &mut Vec<Bytes>) {
        self.close_thinking(out);
        self.close_text(out);
        for blk in self.tools.values_mut() {
            if blk.started && !blk.stopped {
                blk.stopped = true;
                let p = json!({"type": "content_block_stop", "index": blk.block_index});
                out.push(frame(Some("content_block_stop"), &p.to_string()));
            }
        }
    }

    fn emit_finish(&mut self, out: &mut Vec<Bytes>) {
        if self.finished {
            return;
        }
        self.finished = true;
        self.ensure_started(out);
        self.close_all_blocks(out);
        let stop = anthropic_stop(self.finish_reason.as_deref(), self.saw_any_tool);
        let md = json!({
            "type": "message_delta",
            "delta": {"stop_reason": stop, "stop_sequence": Value::Null},
            "usage": {"output_tokens": self.out_tokens}
        });
        out.push(frame(Some("message_delta"), &md.to_string()));
        out.push(frame(Some("message_stop"), r#"{"type":"message_stop"}"#));
    }
}

impl StreamEncoder for AnthropicStreamEncoder {
    fn on_event(&mut self, ev: SseEvent) -> Vec<Bytes> {
        let mut out = Vec::new();
        if self.finished {
            return out;
        }
        if ev.is_done() {
            self.emit_finish(&mut out);
            return out;
        }
        let Some(v) = ev.json() else {
            return out;
        };
        if let Some(m) = v.get("model").and_then(Value::as_str) {
            if !m.is_empty() && self.model.is_empty() {
                self.model = m.to_string();
            }
        }
        if let Some(u) = v.get("usage") {
            if let Some(n) = usage_num(u, &["prompt_tokens", "input_tokens"]) {
                self.in_tokens = n;
            }
            if let Some(n) = usage_num(u, &["completion_tokens", "output_tokens"]) {
                self.out_tokens = n;
            }
        }
        let Some(c0) = first_choice(&v) else {
            return out;
        };
        if let Some(fr) = c0.get("finish_reason").and_then(Value::as_str) {
            if !fr.is_empty() {
                self.finish_reason = Some(fr.to_string());
            }
        }
        let delta = c0.get("delta").unwrap_or(&Value::Null);

        let think = thinking_of(delta);
        if !think.is_empty() {
            self.ensure_started(&mut out);
            if self.thinking_idx.is_none() {
                let idx = self.next_index;
                self.next_index += 1;
                self.thinking_idx = Some(idx);
                let sb = json!({"type": "content_block_start", "index": idx, "content_block": {"type": "thinking", "thinking": ""}});
                out.push(frame(Some("content_block_start"), &sb.to_string()));
            }
            if let Some(idx) = self.thinking_idx {
                let db = json!({"type": "content_block_delta", "index": idx, "delta": {"type": "thinking_delta", "thinking": think}});
                out.push(frame(Some("content_block_delta"), &db.to_string()));
            }
        }

        // 先 flush text，再开工具块
        if let Some(txt) = delta.get("content").and_then(Value::as_str) {
            if !txt.is_empty() {
                self.ensure_started(&mut out);
                self.close_thinking(&mut out);
                if self.text_idx.is_none() {
                    let idx = self.next_index;
                    self.next_index += 1;
                    self.text_idx = Some(idx);
                    let sb = json!({"type": "content_block_start", "index": idx, "content_block": {"type": "text", "text": ""}});
                    out.push(frame(Some("content_block_start"), &sb.to_string()));
                }
                if let Some(idx) = self.text_idx {
                    let db = json!({"type": "content_block_delta", "index": idx, "delta": {"type": "text_delta", "text": txt}});
                    out.push(frame(Some("content_block_delta"), &db.to_string()));
                }
            }
        }

        if let Some(Value::Array(tcs)) = delta.get("tool_calls") {
            self.ensure_started(&mut out);
            self.close_thinking(&mut out);
            self.close_text(&mut out);
            for tc in tcs {
                self.saw_any_tool = true;
                let t_idx = tc.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let id_opt = tc.get("id").and_then(Value::as_str);
                let name_opt = tc.pointer("/function/name").and_then(Value::as_str);
                let args_opt = tc.pointer("/function/arguments").and_then(Value::as_str);

                if !self.tools.contains_key(&t_idx) {
                    let b_idx = self.next_index;
                    self.next_index += 1;
                    self.tools.insert(
                        t_idx,
                        PendingToolBlock {
                            block_index: b_idx,
                            id: id_opt
                                .filter(|s| !s.is_empty())
                                .map(str::to_string)
                                .unwrap_or_else(|| make_id("toolu", &format!("t{t_idx}"))),
                            name: name_opt.unwrap_or("").to_string(),
                            started: false,
                            stopped: false,
                        },
                    );
                }
                let blk = self.tools.get_mut(&t_idx).expect("inserted above");
                if let Some(id) = id_opt.filter(|s| !s.is_empty()) {
                    blk.id = id.to_string();
                }
                if let Some(nm) = name_opt.filter(|s| !s.is_empty()) {
                    blk.name = nm.to_string();
                }
                if !blk.started && (!blk.name.is_empty() || args_opt.is_some()) {
                    blk.started = true;
                    let sb = json!({
                        "type": "content_block_start",
                        "index": blk.block_index,
                        "content_block": {
                            "type": "tool_use",
                            "id": blk.id,
                            "name": blk.name,
                            "input": {}
                        }
                    });
                    out.push(frame(Some("content_block_start"), &sb.to_string()));
                }
                if let Some(part) = args_opt {
                    if !part.is_empty() {
                        let db = json!({
                            "type": "content_block_delta",
                            "index": blk.block_index,
                            "delta": {"type": "input_json_delta", "partial_json": part}
                        });
                        out.push(frame(Some("content_block_delta"), &db.to_string()));
                    }
                }
            }
        }
        out
    }

    fn finish(&mut self) -> Vec<Bytes> {
        let mut out = Vec::new();
        if !self.finished && (self.started_msg || self.finish_reason.is_some()) {
            self.emit_finish(&mut out);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sse::SseBuffer;

    #[test]
    fn request_places_tool_result_before_text_and_strips_thinking() {
        let req = json!({
            "model": "claude-sonnet-4-5",
            "system": [{"type": "text", "text": "S1"}, {"type": "text", "text": "S2"}],
            "max_tokens": 2048,
            "thinking": {"type": "enabled", "budget_tokens": 1024},
            "tools": [{"name": "bash", "description": "run", "input_schema": {"type": "object"}}],
            "messages": [
                {"role": "assistant", "content": [
                    {"type": "thinking", "thinking": "secret"},
                    {"type": "tool_use", "id": "tu_1", "name": "bash", "input": {"cmd": "ls"}}
                ]},
                {"role": "user", "content": [
                    {"type": "text", "text": "after"},
                    {"type": "tool_result", "tool_use_id": "tu_1", "content": "ok"}
                ]}
            ]
        });
        let chat = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[0]["content"], "S1\n\nS2");
        assert_eq!(msgs[1]["role"], "assistant");
        assert_eq!(msgs[1]["tool_calls"][0]["id"], "tu_1");
        assert!(msgs[1]["content"].is_null());
        assert_eq!(msgs[2]["role"], "tool");
        assert_eq!(msgs[2]["tool_call_id"], "tu_1");
        assert_eq!(msgs[3]["role"], "user");
        assert_eq!(msgs[3]["content"], "after");
        assert!(chat.get("thinking").is_none());
    }

    #[test]
    fn response_from_chat_decodes_tool_input_as_object() {
        let chat = json!({
            "model": "claude-sonnet-4-5",
            "choices": [{
                "finish_reason": "stop",
                "message": {
                    "role": "assistant",
                    "content": "Wait",
                    "tool_calls": [{"id": "c1", "function": {"name": "calc", "arguments": "{\"n\":7}"}}]
                }
            }],
            "usage": {"prompt_tokens": 10, "completion_tokens": 5}
        });
        let resp = response_from_chat(&chat, "fallback");
        assert_eq!(resp["stop_reason"], "tool_use");
        assert_eq!(resp["content"][0]["text"], "Wait");
        assert_eq!(resp["content"][1]["type"], "tool_use");
        assert_eq!(resp["content"][1]["input"]["n"], 7);
    }

    #[test]
    fn stream_encoder_follows_exact_anthropic_event_sequence() {
        let mut enc = AnthropicStreamEncoder::new("claude-test");
        let chunks = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"},\"index\":0}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"t1\",\"function\":{\"name\":\"fn\",\"arguments\":\"{\\\"a\\\":\"}}]},\"index\":0}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"1}\"}}]},\"finish_reason\":\"tool_calls\"}],\"usage\":{\"completion_tokens\":9}}\n\n",
            "data: [DONE]\n\n"
        );
        let mut buf = SseBuffer::new();
        buf.push(chunks.as_bytes());
        let mut produced = Vec::new();
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                produced.push(String::from_utf8_lossy(&b).to_string());
            }
        }
        let all = produced.join("");
        let seq = [
            "event: message_start",
            "event: content_block_start",
            "\"type\":\"text_delta\"",
            "event: content_block_stop",
            "\"type\":\"tool_use\"",
            "\"type\":\"input_json_delta\"",
            "event: message_delta",
            "event: message_stop",
        ];
        let mut pos = 0;
        for marker in seq {
            let found = all[pos..].find(marker).unwrap_or_else(|| panic!("missing {marker} in {all}"));
            pos += found;
        }
    }

    #[test]
    fn count_tokens_returns_nonzero_estimate() {
        let n = count_tokens_estimate(&json!({"system": "hello world", "messages": [{"role": "user", "content": "123456"}]}));
        assert!(n >= 5);
    }
}
