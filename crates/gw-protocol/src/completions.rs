//! 旧版 `/v1/completions` ↔ OpenAI Chat（纯逻辑，无 IO）。

use bytes::Bytes;
use serde_json::{json, Map, Value};

use crate::chat::{first_choice, make_id, resp_model, text_of, thinking_of};
use crate::gemini::{stream_error_message, stream_error_status};
use crate::responses::stream_error_vendor_code;
use crate::sse::{frame, SseEvent};
use crate::StreamEncoder;

/// legacy `/v1/completions` → OpenAI Chat Completions。
pub fn request_to_chat(body: &Value) -> Result<Value, String> {
    let Some(src) = body.as_object() else {
        return Err("请求体必须是 JSON 对象".into());
    };
    let mut out = Map::new();
    if let Some(m) = src.get("model") {
        out.insert("model".into(), m.clone());
    }
    let prompt_text = match src.get("prompt") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(arr)) => arr
            .first()
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };
    out.insert(
        "messages".into(),
        json!([{"role": "user", "content": prompt_text}]),
    );
    for k in [
        "max_tokens",
        "temperature",
        "top_p",
        "stop",
        "presence_penalty",
        "frequency_penalty",
        "seed",
        "user",
    ] {
        if let Some(v) = src.get(k) {
            out.insert(k.into(), v.clone());
        }
    }
    out.insert(
        "stream".into(),
        Value::Bool(src.get("stream").and_then(Value::as_bool).unwrap_or(false)),
    );
    Ok(Value::Object(out))
}

/// OpenAI Chat JSON 响应 → legacy `/v1/completions` 响应。
pub fn response_from_chat(chat: &Value, req_model: &str) -> Value {
    let model = resp_model(chat, req_model);
    let c0 = first_choice(chat);
    let text = c0
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .map(text_of)
        .unwrap_or_default();
    let finish = c0
        .and_then(|c| c.get("finish_reason"))
        .cloned()
        .unwrap_or(json!("stop"));

    json!({
        "id": chat.get("id").cloned().unwrap_or_else(|| json!(make_id("cmpl", &model))),
        "object": "text_completion",
        "created": chat.get("created").cloned().unwrap_or(json!(0)),
        "model": model,
        "choices": [{
            "text": text,
            "index": 0,
            "logprobs": Value::Null,
            "finish_reason": finish,
        }],
        "usage": chat.get("usage").cloned().unwrap_or(json!({})),
    })
}

/// legacy `/v1/completions` 流式编码器（末尾发 `data: [DONE]`）。
pub struct CompletionsStreamEncoder {
    id: String,
    model: String,
    done_sent: bool,
}

impl CompletionsStreamEncoder {
    pub fn new(model: &str) -> Self {
        Self {
            id: make_id("cmpl", model),
            model: model.to_string(),
            done_sent: false,
        }
    }
}

impl StreamEncoder for CompletionsStreamEncoder {
    fn on_event(&mut self, ev: SseEvent) -> Vec<Bytes> {
        if self.done_sent {
            return Vec::new();
        }
        if ev.is_done() {
            self.done_sent = true;
            return vec![frame(None, "[DONE]")];
        }
        let Some(v) = ev.json() else {
            return Vec::new();
        };
        // §4.333：Chat 流里的 error 事件（`data: {"error":{...}}`，上游
        // `chatEncoder.event` 的 KError 分支，mag_chat.go L1990–2002）：以前
        // 因为没有 `choices` 被整帧丢弃，finish 还照发 `[DONE]`。现在写一帧
        // `data: {"error":{message,type,code?}}` 并结束流（不再发 `[DONE]`；
        // 后续事件与 finish 都一个字节不发）。`type` 同上游：413 且 code 不是
        // `context_length_exceeded` 时是 `request_too_large`，其余一律
        // `api_error`；`code` 只有上游给了合格的词（streamErrorCode 口径）才写。
        if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
            let status = stream_error_status(err);
            let msg = stream_error_message(err);
            let code = stream_error_vendor_code(&v, err);
            let typ = if status == 413 && code.as_deref() != Some("context_length_exceeded") {
                "request_too_large"
            } else {
                "api_error"
            };
            let mut failed = Map::new();
            failed.insert("type".into(), json!(typ));
            failed.insert("message".into(), json!(msg));
            if let Some(c) = code {
                failed.insert("code".into(), json!(c));
            }
            self.done_sent = true;
            return vec![frame(None, &json!({"error": failed}).to_string())];
        }
        let Some(c0) = first_choice(&v) else {
            return Vec::new();
        };
        let text = c0
            .pointer("/delta/content")
            .and_then(Value::as_str)
            .unwrap_or("");
        let finish = c0.get("finish_reason").cloned().unwrap_or(Value::Null);
        if text.is_empty() && finish.is_null() {
            return Vec::new();
        }
        let payload = json!({
            "id": self.id,
            "object": "text_completion",
            "created": v.get("created").cloned().unwrap_or(json!(0)),
            "model": self.model,
            "choices": [{
                "text": text,
                "index": 0,
                "logprobs": Value::Null,
                "finish_reason": finish,
            }]
        });
        vec![frame(None, &payload.to_string())]
    }

    fn finish(&mut self) -> Vec<Bytes> {
        if !self.done_sent {
            self.done_sent = true;
            vec![frame(None, "[DONE]")]
        } else {
            Vec::new()
        }
    }
}

// ---------- §4.300 Ollama `/api/chat` 与 `/api/generate` 的完整换算 ----------
//
// 移植 magpie `internal/gateway/ollama_chat.go` 的 `ollamaChatBody` /
// `ollamaMessages` / `ollamaContent` / `ollamaImageType`（请求侧）与
// `chunk` / `part` / `toolCalls`（回复侧）。Ollama 的工具调用参数是**对象**
// 而 Chat 的是 JSON 字符串，本地在进出两个方向上各翻一次；工具结果按 id、
// 再按工具名、最后按顺序配回调用（Ollama 0.12 之前的调用没有 id）。
//
// 本地不逐块把上游 SSE 转成 NDJSON（那条路要经 relay 的 encoder 注入，与
// 文档 .8 记的取舍一致）：上游一律按整包取回，客户端要流式时把整包拆成
// 「内容一行 + done 一行」两行 NDJSON。

/// Ollama 的 `/api/chat` / `/api/generate` 请求体 → Chat Completions 请求体。
///
/// `generate` 为真按 `/api/generate` 的形状（`system` + `prompt` + `images`）
/// 拼两条消息，否则按 `/api/chat` 的 `messages` 逐条换算（`ollama_messages`）。
/// 恒写 `"stream": false`：上游按整包取回，客户端要流式由
/// [`ollama_stream_frames`] 在出口拆行。
pub fn ollama_request_to_chat(body: &Value, generate: bool) -> Result<Value, String> {
    let Some(src) = body.as_object() else {
        return Err("请求体必须是 JSON 对象".into());
    };
    let model = src
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if model.is_empty() {
        return Err("model is required".into());
    }
    let mut out = Map::new();
    out.insert("model".into(), Value::String(model));

    let msgs = if generate {
        let mut msgs: Vec<Value> = Vec::new();
        if let Some(sys) = src.get("system").and_then(Value::as_str) {
            if !sys.is_empty() {
                msgs.push(json!({"role": "system", "content": sys}));
            }
        }
        let prompt = src.get("prompt").and_then(Value::as_str).unwrap_or("");
        let images = ollama_images(src.get("images"));
        msgs.push(json!({"role": "user", "content": ollama_content(prompt, &images)}));
        msgs
    } else {
        let empty: Vec<Value> = Vec::new();
        let list = src
            .get("messages")
            .and_then(Value::as_array)
            .unwrap_or(&empty);
        ollama_messages(list)?
    };
    out.insert("messages".into(), Value::Array(msgs));
    out.insert("stream".into(), Value::Bool(false));

    // Ollama 的工具就是 Chat Completions 自己的形状，原样搬
    if !generate {
        if let Some(tools) = src.get("tools") {
            if tools.as_array().is_some_and(|a| !a.is_empty()) {
                out.insert("tools".into(), tools.clone());
            }
        }
    }
    if let Some(fmt) = src.get("format") {
        if let Some(rf) = ollama_response_format(fmt)? {
            out.insert("response_format".into(), rf);
        }
    }
    // Chat 一侧认的 options；其余（num_ctx、top_k、repeat_penalty…）是本地
    // 跑批引擎自己的，搬过去只会被上游当未知参数
    if let Some(opts) = src.get("options").and_then(Value::as_object) {
        for k in [
            "temperature",
            "top_p",
            "seed",
            "presence_penalty",
            "frequency_penalty",
        ] {
            if let Some(v) = opts.get(k) {
                if !v.is_null() {
                    out.insert(k.into(), v.clone());
                }
            }
        }
        if let Some(v) = opts.get("stop") {
            if !v.is_null() {
                out.insert("stop".into(), v.clone());
            }
        }
        // -1 是不限、-2 是填满窗口，两者都是「不写 max_tokens」
        if let Some(n) = opts.get("num_predict").and_then(Value::as_f64) {
            if n > 0.0 {
                out.insert("max_tokens".into(), json!(n as i64));
            }
        }
    }
    match src.get("think") {
        Some(Value::String(s)) => {
            if !s.is_empty() {
                out.insert("reasoning_effort".into(), Value::String(s.clone()));
            }
        }
        Some(Value::Null) | Some(Value::Bool(_)) | None => {}
        Some(other) => return Err(format!("invalid think value: {other}")),
    }
    Ok(Value::Object(out))
}

/// Ollama 的 `format`（`"json"` 或一份 JSON schema） → Chat 的 `response_format`。
fn ollama_response_format(fmt: &Value) -> Result<Option<Value>, String> {
    match fmt {
        Value::Null => Ok(None),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                return Ok(None);
            }
            if t == "json" {
                return Ok(Some(json!({"type": "json_object"})));
            }
            if t.starts_with('{') {
                let schema: Value =
                    serde_json::from_str(t).map_err(|_| format!("invalid format: {t}"))?;
                return Ok(Some(
                    json!({"type": "json_schema", "json_schema": {"name": "response", "schema": schema}}),
                ));
            }
            Err(format!("invalid format: {t}"))
        }
        Value::Object(o) => Ok(Some(
            json!({"type": "json_schema", "json_schema": {"name": "response", "schema": Value::Object(o.clone())}}),
        )),
        other => Err(format!("invalid format: {other}")),
    }
}

/// `images` 数组里的裸 base64（可能已带 `data:` 前缀）。
fn ollama_images(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// 一条消息的文本与图片 → Chat 的 `content`（无图是纯字符串，有图是 parts）。
fn ollama_content(text: &str, images: &[String]) -> Value {
    if images.is_empty() {
        return json!(text);
    }
    let mut parts: Vec<Value> = Vec::new();
    if !text.is_empty() {
        parts.push(json!({"type": "text", "text": text}));
    }
    for img in images {
        let url = if img.starts_with("data:") {
            img.clone()
        } else {
            format!("data:{};base64,{}", ollama_image_type(img), img)
        };
        parts.push(json!({"type": "image_url", "image_url": {"url": url}}));
    }
    Value::Array(parts)
}

/// 裸 base64 图片的媒体类型，按 base64 头直接比对。
///
/// 上游 `ollamaImageType` 是解出前 64 字符再走 `http.DetectContentType`；本地
/// 不解码，直接比各格式 base64 前缀（覆盖 png / jpeg / gif / webp / bmp /
/// tiff），认不出的一律 `image/png` —— 与上游的兜底相同，见文档 .8。
fn ollama_image_type(b64: &str) -> &'static str {
    if b64.starts_with("iVBORw0KGgo") {
        "image/png"
    } else if b64.starts_with("/9j/") {
        "image/jpeg"
    } else if b64.starts_with("R0lGOD") {
        "image/gif"
    } else if b64.starts_with("UklGR") {
        "image/webp"
    } else if b64.starts_with("Qk") {
        "image/bmp"
    } else if b64.starts_with("SUkq") || b64.starts_with("TU0A") {
        "image/tiff"
    } else {
        "image/png"
    }
}

/// Ollama 的 `messages` → Chat 的 `messages`。
fn ollama_messages(list: &[Value]) -> Result<Vec<Value>, String> {
    // 还没被任何 tool 结果认领的调用：(id, 工具名)
    let mut open: Vec<(String, String)> = Vec::new();
    let mut out: Vec<Value> = Vec::with_capacity(list.len());
    for (i, m) in list.iter().enumerate() {
        let role = m
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_lowercase();
        match role.as_str() {
            "system" | "developer" => {
                let content = m.get("content").and_then(Value::as_str).unwrap_or("");
                out.push(json!({"role": role, "content": content}));
            }
            "user" => {
                let content = m.get("content").and_then(Value::as_str).unwrap_or("");
                let images = ollama_images(m.get("images"));
                out.push(json!({"role": "user", "content": ollama_content(content, &images)}));
            }
            "assistant" => {
                let content = m.get("content").and_then(Value::as_str).unwrap_or("");
                let mut msg = Map::new();
                msg.insert("role".into(), json!("assistant"));
                msg.insert("content".into(), json!(content));
                if let Some(th) = m.get("thinking").and_then(Value::as_str) {
                    if !th.is_empty() {
                        msg.insert("reasoning_content".into(), json!(th));
                    }
                }
                if let Some(calls) = m.get("tool_calls").and_then(Value::as_array) {
                    if !calls.is_empty() {
                        open.clear();
                        let mut arr: Vec<Value> = Vec::with_capacity(calls.len());
                        for (j, tc) in calls.iter().enumerate() {
                            // Ollama 0.12 之前的调用没有 id，补一个稳定的
                            let id = match tc.get("id").and_then(Value::as_str) {
                                Some(s) if !s.is_empty() => s.to_string(),
                                _ => format!("call_{i}_{j}"),
                            };
                            let name = tc
                                .pointer("/function/name")
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            let args = ollama_call_args(tc.pointer("/function/arguments"));
                            arr.push(json!({
                                "id": id,
                                "type": "function",
                                "function": {"name": name, "arguments": args},
                            }));
                            open.push((id, name.to_string()));
                        }
                        msg.insert("tool_calls".into(), Value::Array(arr));
                        if content.is_empty() {
                            msg.insert("content".into(), Value::Null);
                        }
                    }
                }
                out.push(Value::Object(msg));
            }
            "tool" => {
                let mut id = m
                    .get("tool_call_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let tool_name = m.get("tool_name").and_then(Value::as_str).unwrap_or("");
                let mut pick: Option<usize> = None;
                for (j, (cid, cname)) in open.iter().enumerate() {
                    if (!id.is_empty() && *cid == id)
                        || (id.is_empty() && !tool_name.is_empty() && cname == tool_name)
                    {
                        pick = Some(j);
                        break;
                    }
                }
                if pick.is_none() && id.is_empty() && !open.is_empty() {
                    pick = Some(0);
                }
                if let Some(j) = pick {
                    id = open.remove(j).0;
                }
                if id.is_empty() {
                    return Err(format!(
                        "messages[{i}]: a tool result with no tool call before it"
                    ));
                }
                let content = m.get("content").and_then(Value::as_str).unwrap_or("");
                out.push(json!({"role": "tool", "tool_call_id": id, "content": content}));
                let images = ollama_images(m.get("images"));
                if !images.is_empty() {
                    // Chat 的 tool 消息只装文本，图另起一条 user 消息
                    out.push(json!({"role": "user", "content": ollama_content("", &images)}));
                }
            }
            other => return Err(format!("messages[{i}]: unknown role {other:?}")),
        }
    }
    Ok(out)
}

/// 请求里一个工具的 `arguments` → Chat 的 arguments 字符串。
fn ollama_call_args(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "{}".to_string(),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                "{}".to_string()
            } else {
                t.to_string()
            }
        }
        Some(other) => other.to_string(),
    }
}

/// Chat 整包回复 → Ollama 的回复对象（`/api/chat` 用 `message`，
/// `/api/generate` 用 `response`）。`created_at` 由调用方给（本 crate 不引时间库）。
///
/// 上游 `part()` 还报 `total_duration` / `prompt_eval_duration` /
/// `eval_duration` 三个真实耗时；本地是整包取回、没有逐块读数，就不报这几个
/// 字段（客户端只是少一个速度数字），token 计数照 `usage` 报。
pub fn ollama_response_from_chat(
    chat: &Value,
    model: &str,
    created_at: &str,
    generate: bool,
) -> Value {
    let c0 = first_choice(chat);
    let msg = c0.and_then(|c| c.get("message"));
    let content = msg
        .and_then(|m| m.get("content"))
        .map(text_of)
        .unwrap_or_default();
    let thinking = msg.map(thinking_of).unwrap_or_default();
    let calls = ollama_tool_calls(msg.and_then(|m| m.get("tool_calls")));
    let finish = c0
        .and_then(|c| c.get("finish_reason"))
        .and_then(Value::as_str)
        .unwrap_or("");

    let mut out = Map::new();
    out.insert("model".into(), json!(model));
    out.insert("created_at".into(), json!(created_at));
    if generate {
        out.insert("response".into(), json!(content));
        if !thinking.is_empty() {
            out.insert("thinking".into(), json!(thinking));
        }
    } else {
        let mut m = Map::new();
        m.insert("role".into(), json!("assistant"));
        m.insert("content".into(), json!(content));
        if !thinking.is_empty() {
            m.insert("thinking".into(), json!(thinking));
        }
        if !calls.is_empty() {
            m.insert("tool_calls".into(), Value::Array(calls));
        }
        out.insert("message".into(), Value::Object(m));
    }
    out.insert("done".into(), Value::Bool(true));
    out.insert(
        "done_reason".into(),
        json!(if finish == "length" { "length" } else { "stop" }),
    );
    if let Some(u) = chat.get("usage") {
        if let Some(n) = u.get("prompt_tokens").and_then(Value::as_i64) {
            out.insert("prompt_eval_count".into(), json!(n));
        }
        if let Some(n) = u.get("completion_tokens").and_then(Value::as_i64) {
            out.insert("eval_count".into(), json!(n));
        }
    }
    Value::Object(out)
}

/// 回复里的工具调用 → Ollama 的形状（参数是对象，带 `index`）。
fn ollama_tool_calls(calls: Option<&Value>) -> Vec<Value> {
    let Some(arr) = calls.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out: Vec<Value> = Vec::new();
    for (i, c) in arr.iter().enumerate() {
        let name = c
            .pointer("/function/name")
            .and_then(Value::as_str)
            .unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let id = match c.get("id").and_then(Value::as_str) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => format!("call_{i}"),
        };
        out.push(json!({
            "id": id,
            "function": {
                "index": i,
                "name": name,
                "arguments": ollama_call_args_obj(c.pointer("/function/arguments")),
            },
        }));
    }
    out
}

/// 回复里一个调用的 `arguments` → Ollama 要的对象。
///
/// 合法 JSON 就原样换成 JSON 值；模型写坏的非空文本包成 JSON 字符串（上游
/// 同：`json.Marshal(args)`）；空的全成 `{}`。
fn ollama_call_args_obj(v: Option<&Value>) -> Value {
    match v {
        None | Some(Value::Null) => json!({}),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                return json!({});
            }
            serde_json::from_str::<Value>(t).unwrap_or_else(|_| json!(t))
        }
        Some(other) => other.clone(),
    }
}

/// 整包回复要不要按流式输出时，拆成「内容一行 + done 一行」的 NDJSON。
///
/// 上游是逐块一行；本地没有逐块读数，就把整块当第一行发出去，再补一行
/// `done: true`（带 `done_reason` 与 token 计数），客户端累积结果一样。
pub fn ollama_stream_frames(reply: &Value) -> Bytes {
    let Some(obj) = reply.as_object() else {
        let mut s = reply.to_string();
        s.push('\n');
        return Bytes::from(s);
    };
    let generate = obj.contains_key("response");
    let mut first = obj.clone();
    first.insert("done".into(), Value::Bool(false));
    first.remove("done_reason");
    first.remove("prompt_eval_count");
    first.remove("eval_count");

    let mut last = Map::new();
    last.insert(
        "model".into(),
        obj.get("model").cloned().unwrap_or_else(|| json!("")),
    );
    if let Some(c) = obj.get("created_at") {
        last.insert("created_at".into(), c.clone());
    }
    last.insert("done".into(), Value::Bool(true));
    last.insert(
        "done_reason".into(),
        obj.get("done_reason")
            .cloned()
            .unwrap_or_else(|| json!("stop")),
    );
    if generate {
        last.insert("response".into(), json!(""));
    } else {
        last.insert(
            "message".into(),
            json!({"role": "assistant", "content": ""}),
        );
    }
    for k in ["prompt_eval_count", "eval_count"] {
        if let Some(v) = obj.get(k) {
            last.insert(k.into(), v.clone());
        }
    }

    let mut s = Value::Object(first).to_string();
    s.push('\n');
    s.push_str(&Value::Object(last).to_string());
    s.push('\n');
    Bytes::from(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sse::SseBuffer;

    #[test]
    fn array_prompt_takes_first_item() {
        let chat = request_to_chat(&json!({"model": "m", "prompt": ["first", "second"]})).unwrap();
        assert_eq!(chat["messages"][0]["content"], "first");
    }

    #[test]
    fn string_prompt_and_response_conversion() {
        let chat = request_to_chat(&json!({"model": "m", "prompt": "hi"})).unwrap();
        assert_eq!(chat["messages"][0]["role"], "user");
        let resp = response_from_chat(
            &json!({"choices": [{"message": {"content": "ok"}, "finish_reason": "stop"}]}),
            "m",
        );
        assert_eq!(resp["object"], "text_completion");
        assert_eq!(resp["choices"][0]["text"], "ok");
    }

    #[test]
    fn stream_ends_with_done() {
        let mut enc = CompletionsStreamEncoder::new("m");
        let mut buf = SseBuffer::new();
        buf.push(b"data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\ndata: [DONE]\n\n");
        let mut out = String::new();
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                out.push_str(&String::from_utf8_lossy(&b));
            }
        }
        assert!(out.contains("text_completion"));
        assert!(out.contains("data: [DONE]"));
    }

    #[test]
    fn an_ollama_generate_request_puts_system_before_the_prompt() {
        let chat = ollama_request_to_chat(
            &json!({"model": "llama3", "system": "be brief", "prompt": "hi",
                "options": {"temperature": 0.3, "num_ctx": 4096, "num_predict": 64,
                    "top_k": 20, "stop": ["\n\n"]}}),
            true,
        )
        .unwrap();
        assert_eq!(chat["messages"][0]["role"], "system");
        assert_eq!(chat["messages"][0]["content"], "be brief");
        assert_eq!(chat["messages"][1]["role"], "user");
        assert_eq!(chat["messages"][1]["content"], "hi");
        assert_eq!(chat["stream"], false);
        assert_eq!(chat["temperature"], 0.3);
        assert_eq!(chat["max_tokens"], 64);
        assert_eq!(chat["stop"], json!(["\n\n"]));
        assert!(chat.get("num_ctx").is_none());
        assert!(chat.get("top_k").is_none());
    }

    #[test]
    fn ollama_format_json_and_schema_become_a_response_format() {
        let chat = ollama_request_to_chat(
            &json!({"model": "m", "prompt": "hi", "format": "json"}),
            true,
        )
        .unwrap();
        assert_eq!(chat["response_format"]["type"], "json_object");

        let schema = json!({"type": "object", "properties": {"a": {"type": "string"}}});
        let chat = ollama_request_to_chat(
            &json!({"model": "m", "prompt": "hi", "format": schema}),
            true,
        )
        .unwrap();
        assert_eq!(chat["response_format"]["type"], "json_schema");
        assert_eq!(chat["response_format"]["json_schema"]["name"], "response");
        assert_eq!(chat["response_format"]["json_schema"]["schema"], schema);

        let bad = ollama_request_to_chat(
            &json!({"model": "m", "messages": [], "format": "xml"}),
            false,
        );
        assert!(bad.unwrap_err().contains("invalid format"));
    }

    #[test]
    fn ollama_tool_results_match_calls_by_id_name_and_order() {
        let chat = ollama_request_to_chat(
            &json!({"model": "m", "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": "", "tool_calls": [
                    {"function": {"name": "lookup", "arguments": {"q": "x"}}},
                    {"id": "call_keep", "function": {"name": "fetch", "arguments": {"u": "y"}}}
                ]},
                {"role": "tool", "content": "A", "tool_name": "lookup"},
                {"role": "tool", "content": "B", "tool_call_id": "call_keep"}
            ]}),
            false,
        )
        .unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs[1]["tool_calls"][0]["id"], "call_1_0");
        assert_eq!(
            msgs[1]["tool_calls"][0]["function"]["arguments"],
            "{\"q\":\"x\"}"
        );
        assert_eq!(msgs[1]["tool_calls"][1]["id"], "call_keep");
        assert_eq!(msgs[1]["content"], Value::Null);
        assert_eq!(msgs[2]["role"], "tool");
        assert_eq!(msgs[2]["tool_call_id"], "call_1_0");
        assert_eq!(msgs[3]["tool_call_id"], "call_keep");

        let orphan = ollama_request_to_chat(
            &json!({"model": "m", "messages": [
                {"role": "user", "content": "hi"},
                {"role": "tool", "content": "A"}
            ]}),
            false,
        );
        assert!(orphan.unwrap_err().contains("no tool call before it"));
    }

    #[test]
    fn ollama_images_become_data_urls() {
        let chat = ollama_request_to_chat(
            &json!({"model": "m", "messages": [
                {"role": "user", "content": "what is this", "images": ["iVBORw0KGgoAAA"]}
            ]}),
            false,
        )
        .unwrap();
        let parts = chat["messages"][0]["content"].as_array().unwrap();
        assert_eq!(parts[0]["type"], "text");
        assert_eq!(parts[1]["type"], "image_url");
        assert_eq!(
            parts[1]["image_url"]["url"],
            "data:image/png;base64,iVBORw0KGgoAAA"
        );
    }

    #[test]
    fn a_whole_chat_reply_becomes_an_ollama_reply_with_object_arguments() {
        let chat = json!({
            "choices": [{"message": {"role": "assistant", "content": "ok",
                "tool_calls": [{"id": "call_x", "type": "function",
                    "function": {"name": "lookup", "arguments": "{\"q\":\"x\"}"}}]},
                "finish_reason": "tool_calls"}],
            "usage": {"prompt_tokens": 7, "completion_tokens": 3}
        });
        let out = ollama_response_from_chat(&chat, "llama3", "2026-01-01T00:00:00Z", false);
        assert_eq!(out["model"], "llama3");
        assert_eq!(out["done"], true);
        assert_eq!(out["done_reason"], "stop");
        assert_eq!(out["message"]["content"], "ok");
        let call = &out["message"]["tool_calls"][0];
        assert_eq!(call["id"], "call_x");
        assert_eq!(call["function"]["index"], 0);
        assert_eq!(call["function"]["arguments"]["q"], "x");

        let gen = ollama_response_from_chat(&chat, "llama3", "2026-01-01T00:00:00Z", true);
        assert_eq!(gen["response"], "ok");
        assert!(gen.get("message").is_none());
    }

    #[test]
    fn a_streamed_ollama_reply_sends_content_then_a_done_line() {
        let chat = json!({
            "choices": [{"message": {"role": "assistant", "content": "hello"},
                "finish_reason": "length"}],
            "usage": {"prompt_tokens": 5, "completion_tokens": 2}
        });
        let reply = ollama_response_from_chat(&chat, "m", "t0", false);
        let frames = ollama_stream_frames(&reply);
        let text = String::from_utf8_lossy(&frames);
        let lines: Vec<&str> = text.trim_end().split('\n').collect();
        assert_eq!(lines.len(), 2);
        let first: Value = serde_json::from_str(lines[0]).unwrap();
        let last: Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(first["message"]["content"], "hello");
        assert_eq!(first["done"], false);
        assert_eq!(last["done"], true);
        assert_eq!(last["done_reason"], "length");
        assert_eq!(last["eval_count"], 2);
        assert_eq!(last["message"]["content"], "");
    }

    #[test]
    fn a_request_without_ollama_fields_is_still_a_plain_chat_request() {
        let chat = ollama_request_to_chat(
            &json!({"model": "m", "messages": [{"role": "user", "content": "hi"}]}),
            false,
        )
        .unwrap();
        assert_eq!(chat["messages"].as_array().unwrap().len(), 1);
        assert!(chat.get("tools").is_none());
        assert!(chat.get("response_format").is_none());
        assert!(chat.get("reasoning_effort").is_none());
    }

    // ---- §4.333：流内 error 事件 → Chat 形状 error 帧并结束流（上游 chatEncoder KError） ----

    fn run_stream(enc: &mut CompletionsStreamEncoder, body: &str) -> String {
        let mut buf = SseBuffer::new();
        buf.push(body.as_bytes());
        let mut out = String::new();
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                out.push_str(&String::from_utf8_lossy(&b));
            }
        }
        out
    }

    #[test]
    fn a_stream_error_event_emits_a_chat_error_frame_and_ends_the_stream() {
        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\ndata: {\"error\":{\"message\":\"Slow down\",\"status\":429}}\n\ndata: [DONE]\n\n",
        );
        let lines: Vec<&str> = out.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(lines.len(), 2, "{out}");
        assert!(lines[0].contains("text_completion"), "{out}");
        let err: Value = serde_json::from_str(lines[1].strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(err["error"]["type"], "api_error");
        assert_eq!(err["error"]["message"], "Slow down");
        assert!(err["error"].get("code").is_none(), "{err}");
        assert!(!out.contains("[DONE]"), "{out}");
        assert!(enc.finish().is_empty());
        assert!(enc
            .on_event(SseEvent {
                event: String::new(),
                data: "{}".into(),
            })
            .is_empty());
    }

    #[test]
    fn too_large_and_vendor_codes_follow_the_chat_encoder() {
        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: {\"error\":{\"message\":\"payload too large\",\"status\":413}}\n\n",
        );
        let err: Value = serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(err["error"]["type"], "request_too_large", "{err}");
        assert!(err["error"].get("code").is_none(), "{err}");

        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: {\"error\":{\"message\":\"too long\",\"status\":413,\"code\":\"context_length_exceeded\"}}\n\n",
        );
        let err: Value = serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(err["error"]["type"], "api_error", "{err}");
        assert_eq!(err["error"]["code"], "context_length_exceeded", "{err}");

        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: {\"type\":\"error\",\"code\":\"rate_limit_exceeded\",\"error\":{\"message\":\"wait\"}}\n\n",
        );
        let err: Value = serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(err["error"]["type"], "api_error", "{err}");
        assert_eq!(err["error"]["code"], "rate_limit_exceeded", "{err}");

        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(&mut enc, "data: {\"error\":\"boom\"}\n\n");
        let err: Value = serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(err["error"]["message"], "boom", "{err}");
        assert_eq!(err["error"]["type"], "api_error", "{err}");

        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: {\"error\":{\"message\":\"x\",\"status\":500,\"code\":\"has space\"}}\n\n",
        );
        let err: Value = serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert!(err["error"].get("code").is_none(), "{err}");
        assert_eq!(err["error"]["type"], "api_error", "{err}");
    }

    #[test]
    fn a_null_error_field_leaves_the_completions_stream_unchanged() {
        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: {\"error\":null}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"ok\"},\"finish_reason\":null}]}\n\ndata: [DONE]\n\n",
        );
        assert!(!out.contains("\"error\""), "{out}");
        assert!(out.contains("text_completion"), "{out}");
        assert!(out.ends_with("data: [DONE]\n\n"), "{out}");
    }

    // ---- §4.352：legacy completions 的整帧与流式边界（id/created/usage 保留、content parts 拼接、空 delta 丢弃、[DONE] 只发一次） ----

    #[test]
    fn a_whole_completion_keeps_id_created_usage_and_wraps_content_parts() {
        let chat = json!({
            "id": "chatcmpl_1",
            "created": 1700000000,
            "model": "gpt-x",
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": [
                        {"type": "thinking", "thinking": "ignored"},
                        {"type": "text", "text": "He"},
                        {"type": "output_text", "text": "llo"},
                        {"type": "text", "text": " ignored", "ignored": true}
                    ],
                    "reasoning_content": "why"
                },
                "finish_reason": "length"
            }],
            "usage": {"prompt_tokens": 3, "completion_tokens": 2, "total_tokens": 5}
        });
        let resp = response_from_chat(&chat, "fallback");
        assert_eq!(resp["id"], "chatcmpl_1");
        assert_eq!(resp["object"], "text_completion");
        assert_eq!(resp["created"], 1700000000);
        assert_eq!(resp["model"], "gpt-x");
        assert_eq!(resp["choices"][0]["text"], "Hello ignored");
        assert_eq!(resp["choices"][0]["index"], 0);
        assert!(resp["choices"][0]["logprobs"].is_null());
        assert_eq!(resp["choices"][0]["finish_reason"], "length");
        assert_eq!(
            resp["usage"],
            json!({"prompt_tokens": 3, "completion_tokens": 2, "total_tokens": 5})
        );

        // 缺 id / created / model / finish_reason 时用局部默认
        let bare = json!({"choices": [{"message": {"content": null}}]});
        let resp = response_from_chat(&bare, "m");
        assert!(resp["id"].as_str().unwrap().starts_with("cmpl_"), "{resp}");
        assert_eq!(resp["created"], 0);
        assert_eq!(resp["model"], "m");
        assert_eq!(resp["choices"][0]["text"], "");
        assert_eq!(resp["choices"][0]["finish_reason"], "stop");
        assert_eq!(resp["usage"], json!({}));

        // finish_reason 存在但为 null 时原样保留 null（不回落 stop）
        let null_finish =
            json!({"choices": [{"message": {"content": "x"}, "finish_reason": null}]});
        let resp = response_from_chat(&null_finish, "m");
        assert!(resp["choices"][0]["finish_reason"].is_null(), "{resp}");

        // 没有可读 choice 时仍是空文本的 stop 回复
        let empty = response_from_chat(&json!({"choices": []}), "m");
        assert_eq!(empty["choices"][0]["text"], "");
        assert_eq!(empty["choices"][0]["finish_reason"], "stop");
    }

    #[test]
    fn a_completion_stream_skips_empty_deltas_and_sends_done_once() {
        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{}}]}\n\n",
                "data: {\"choices\":[]}\n\n",
                "data: not-json\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}],\"created\":123,\"model\":\"other\"}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"late\"}}]}\n\n",
            ),
        );
        let lines: Vec<&str> = out.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(lines.len(), 3, "{out}");
        let first: Value = serde_json::from_str(lines[0].strip_prefix("data: ").unwrap()).unwrap();
        assert!(
            first["id"].as_str().unwrap().starts_with("cmpl_"),
            "{first}"
        );
        assert_eq!(first["object"], "text_completion");
        assert_eq!(first["created"], 123);
        assert_eq!(first["model"], "m");
        assert_eq!(first["choices"][0]["text"], "x");
        assert!(first["choices"][0]["finish_reason"].is_null(), "{first}");
        let second: Value = serde_json::from_str(lines[1].strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(second["id"], first["id"]);
        assert_eq!(second["created"], 0);
        assert_eq!(second["choices"][0]["text"], "");
        assert_eq!(second["choices"][0]["finish_reason"], "stop");
        assert_eq!(lines[2], "data: [DONE]");
        assert!(enc.finish().is_empty());
        assert!(enc
            .on_event(SseEvent {
                event: String::new(),
                data: "{\"choices\":[{\"delta\":{\"content\":\"y\"}}]}".into(),
            })
            .is_empty());

        // 没收到 [DONE] 时 finish() 补一次 [DONE]，再调不再发
        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: {\"choices\":[{\"delta\":{\"content\":\"a\"},\"finish_reason\":\"length\"}]}\n\n",
        );
        let v: Value = serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(v["choices"][0]["text"], "a");
        assert_eq!(v["choices"][0]["finish_reason"], "length");
        let tail = enc.finish();
        assert_eq!(tail.len(), 1);
        assert_eq!(String::from_utf8_lossy(&tail[0]), "data: [DONE]\n\n");
        assert!(enc.finish().is_empty());
        assert!(enc
            .on_event(SseEvent {
                event: String::new(),
                data: "[DONE]".into(),
            })
            .is_empty());
    }

    // ---- §4.364：completions.rs 的 request_to_chat 与 Ollama 换算剩余细边界 ----

    #[test]
    fn request_to_chat_prompt_shapes_errors_and_copied_fields() {
        for bad in [json!([]), json!("hi"), json!(7), json!(null)] {
            assert!(request_to_chat(&bad)
                .unwrap_err()
                .contains("请求体必须是 JSON 对象"));
        }
        // prompt：缺失 / null / 空数组 / 首项不是字符串都成空串；数字、布尔、对象走 to_string。
        assert_eq!(
            request_to_chat(&json!({"model": "m"})).unwrap()["messages"],
            json!([{"role": "user", "content": ""}])
        );
        assert_eq!(
            request_to_chat(&json!({"prompt": null})).unwrap()["messages"][0]["content"],
            ""
        );
        assert_eq!(
            request_to_chat(&json!({"prompt": []})).unwrap()["messages"][0]["content"],
            ""
        );
        assert_eq!(
            request_to_chat(&json!({"prompt": [7, "b"]})).unwrap()["messages"][0]["content"],
            ""
        );
        assert_eq!(
            request_to_chat(&json!({"prompt": 7})).unwrap()["messages"][0]["content"],
            "7"
        );
        assert_eq!(
            request_to_chat(&json!({"prompt": true})).unwrap()["messages"][0]["content"],
            "true"
        );
        assert_eq!(
            request_to_chat(&json!({"prompt": {"a": 1}})).unwrap()["messages"][0]["content"],
            "{\"a\":1}"
        );
        // 只有白名单字段被搬过去；stream 非布尔当 false；model 缺失时不写、为 null 时原样写 null。
        let chat = request_to_chat(&json!({
            "prompt": "p",
            "max_tokens": 9, "temperature": 0.2, "top_p": 0.9, "stop": ["x"],
            "presence_penalty": 0.1, "frequency_penalty": 0.3, "seed": 42, "user": "u",
            "stream": "yes", "n": 2, "echo": true, "logprobs": 1, "suffix": "s"
        }))
        .unwrap();
        assert!(chat.get("model").is_none());
        assert_eq!(chat["stream"], false);
        for (k, v) in [
            ("max_tokens", json!(9)),
            ("temperature", json!(0.2)),
            ("top_p", json!(0.9)),
            ("stop", json!(["x"])),
            ("presence_penalty", json!(0.1)),
            ("frequency_penalty", json!(0.3)),
            ("seed", json!(42)),
            ("user", json!("u")),
        ] {
            assert_eq!(chat[k], v, "{k}");
        }
        for k in ["n", "echo", "logprobs", "suffix"] {
            assert!(chat.get(k).is_none(), "{k}");
        }
        assert_eq!(
            request_to_chat(&json!({"model": "m", "prompt": "p", "stream": true})).unwrap()
                ["stream"],
            true
        );
        let null_model = request_to_chat(&json!({"model": null, "prompt": "p"})).unwrap();
        assert!(null_model.get("model").is_some());
        assert!(null_model["model"].is_null());
    }

    #[test]
    fn ollama_request_model_checks_stream_and_tools_gating() {
        for bad in [
            json!([]),
            json!("m"),
            json!({}),
            json!({"model": 7}),
            json!({"model": "  "}),
        ] {
            assert!(ollama_request_to_chat(&bad, false).is_err(), "{bad}");
        }
        // model 去首尾空白；stream 恒 false；tools 只在 /api/chat 且非空数组时才搬。
        let chat = ollama_request_to_chat(
            &json!({"model": "  m  ", "messages": [], "stream": true,
                "tools": [{"type": "function", "function": {"name": "f"}}]}),
            false,
        )
        .unwrap();
        assert_eq!(chat["model"], "m");
        assert_eq!(chat["stream"], false);
        assert_eq!(chat["tools"][0]["function"]["name"], "f");
        for tools in [json!([]), json!("x"), json!({}), json!(null)] {
            let c = ollama_request_to_chat(
                &json!({"model": "m", "messages": [], "tools": tools}),
                false,
            )
            .unwrap();
            assert!(c.get("tools").is_none(), "{tools}");
        }
        let gen = ollama_request_to_chat(
            &json!({"model": "m", "prompt": "p",
                "tools": [{"type": "function", "function": {"name": "f"}}]}),
            true,
        )
        .unwrap();
        assert!(gen.get("tools").is_none());
        // generate 的 system 只认非空字符串；prompt 缺失成空串；messages 非数组当空列表。
        let g2 = ollama_request_to_chat(&json!({"model": "m", "system": 7}), true).unwrap();
        assert_eq!(g2["messages"], json!([{"role": "user", "content": ""}]));
        let g3 = ollama_request_to_chat(&json!({"model": "m", "system": ""}), true).unwrap();
        assert_eq!(g3["messages"].as_array().unwrap().len(), 1);
        let c2 = ollama_request_to_chat(&json!({"model": "m", "messages": "none"}), false).unwrap();
        assert_eq!(c2["messages"], json!([]));
    }

    #[test]
    fn ollama_options_numeric_edges_and_think_values() {
        let chat = ollama_request_to_chat(
            &json!({"model": "m", "messages": [], "options": {
                "temperature": null, "top_p": 0.9, "seed": 42,
                "presence_penalty": -0.5, "frequency_penalty": 0.25,
                "stop": null, "num_predict": 0, "num_ctx": 8192
            }}),
            false,
        )
        .unwrap();
        assert!(chat.get("temperature").is_none());
        assert_eq!(chat["top_p"], 0.9);
        assert_eq!(chat["seed"], 42);
        assert_eq!(chat["presence_penalty"], -0.5);
        assert_eq!(chat["frequency_penalty"], 0.25);
        assert!(chat.get("stop").is_none());
        assert!(chat.get("max_tokens").is_none());
        assert!(chat.get("num_ctx").is_none());
        for np in [json!(0), json!(-1), json!(-2), json!("12"), json!(null)] {
            let c = ollama_request_to_chat(
                &json!({"model": "m", "messages": [], "options": {"num_predict": np}}),
                false,
            )
            .unwrap();
            assert!(c.get("max_tokens").is_none(), "{np}");
        }
        // 正的小数截断成整数写进 max_tokens；options 不是对象时整段忽略。
        let frac = ollama_request_to_chat(
            &json!({"model": "m", "messages": [], "options": {"num_predict": 12.9}}),
            false,
        )
        .unwrap();
        assert_eq!(frac["max_tokens"], json!(12));
        let opts_str = ollama_request_to_chat(
            &json!({"model": "m", "messages": [], "options": "fast"}),
            false,
        )
        .unwrap();
        assert!(opts_str.get("temperature").is_none());
        // think：非空字符串 → reasoning_effort；空串 / null / 布尔都忽略；数字 / 数组报错。
        let think = ollama_request_to_chat(
            &json!({"model": "m", "messages": [], "think": "high"}),
            false,
        )
        .unwrap();
        assert_eq!(think["reasoning_effort"], "high");
        for ok in [json!(""), json!(null), json!(true), json!(false)] {
            let c =
                ollama_request_to_chat(&json!({"model": "m", "messages": [], "think": ok}), false)
                    .unwrap();
            assert!(c.get("reasoning_effort").is_none(), "{ok}");
        }
        for bad in [json!(5), json!(["high"])] {
            let err =
                ollama_request_to_chat(&json!({"model": "m", "messages": [], "think": bad}), false)
                    .unwrap_err();
            assert!(err.contains("invalid think value"), "{err}");
        }
    }

    #[test]
    fn ollama_format_string_schema_object_and_invalid_forms() {
        // "  json  " 去空白后认 json；空白串 / null 不写 response_format。
        for f in [json!("  json  "), json!(" json ")] {
            let c =
                ollama_request_to_chat(&json!({"model": "m", "messages": [], "format": f}), false)
                    .unwrap();
            assert_eq!(c["response_format"], json!({"type": "json_object"}));
        }
        for f in [json!(""), json!("   "), json!(null)] {
            let c =
                ollama_request_to_chat(&json!({"model": "m", "messages": [], "format": f}), false)
                    .unwrap();
            assert!(c.get("response_format").is_none(), "{f}");
        }
        // 字符串里的 schema（允许首尾空白）与直接对象都成 json_schema，name 恒 response。
        let from_str = ollama_request_to_chat(
            &json!({"model": "m", "messages": [],
                "format": "  {\"type\":\"array\",\"items\":{\"type\":\"string\"}}  "}),
            false,
        )
        .unwrap();
        assert_eq!(
            from_str["response_format"],
            json!({"type": "json_schema", "json_schema": {
                "name": "response", "schema": {"type": "array", "items": {"type": "string"}}
            }})
        );
        let empty_obj =
            ollama_request_to_chat(&json!({"model": "m", "messages": [], "format": {}}), false)
                .unwrap();
        assert_eq!(
            empty_obj["response_format"],
            json!({"type": "json_schema", "json_schema": {"name": "response", "schema": {}}})
        );
        // 坏 JSON 串 / 不以 { 开头的串 / 数字 / 数组 / 布尔都报 invalid format。
        for bad in [
            json!("{bad"),
            json!("xml"),
            json!(" [1] "),
            json!(7),
            json!([]),
            json!(true),
        ] {
            let err = ollama_request_to_chat(
                &json!({"model": "m", "messages": [], "format": bad}),
                false,
            )
            .unwrap_err();
            assert!(err.contains("invalid format"), "{bad}: {err}");
        }
    }

    #[test]
    fn ollama_messages_roles_tool_matching_and_image_followups() {
        let chat = ollama_request_to_chat(
            &json!({"model": "m", "messages": [
                {"role": "USER", "content": 7},
                {"role": "SYSTEM", "content": "be"},
                {"role": "developer", "content": "dev"},
                {"role": "ASSISTANT", "content": "said", "thinking": "plan", "tool_calls": [
                    {"id": "", "function": {"name": "a", "arguments": null}},
                    {"id": 5, "function": {"name": "b", "arguments": "  {\"k\":1}  "}},
                    {"function": {"name": "c", "arguments": 3}}
                ]},
                {"role": "tool", "content": "A", "tool_name": "b"},
                {"role": "tool", "content": "Z", "tool_call_id": "zzz"},
                {"role": "tool", "content": "C"}
            ]}),
            false,
        )
        .unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 7);
        assert_eq!(msgs[0], json!({"role": "user", "content": ""}));
        assert_eq!(msgs[1], json!({"role": "system", "content": "be"}));
        assert_eq!(msgs[2], json!({"role": "developer", "content": "dev"}));
        assert_eq!(msgs[3]["content"], "said");
        assert_eq!(msgs[3]["reasoning_content"], "plan");
        let calls = msgs[3]["tool_calls"].as_array().unwrap();
        assert_eq!(calls[0]["id"], "call_3_0");
        assert_eq!(calls[0]["function"]["arguments"], "{}");
        assert_eq!(calls[1]["id"], "call_3_1");
        assert_eq!(calls[1]["function"]["arguments"], "{\"k\":1}");
        assert_eq!(calls[2]["id"], "call_3_2");
        assert_eq!(calls[2]["function"]["arguments"], "3");
        assert_eq!(
            msgs[4],
            json!({"role": "tool", "tool_call_id": "call_3_1", "content": "A"})
        );
        // 显式但没配上的 id 原样留下；空 id 无 tool_name 时按顺序取第一个未认领的调用。
        assert_eq!(
            msgs[5],
            json!({"role": "tool", "tool_call_id": "zzz", "content": "Z"})
        );
        assert_eq!(
            msgs[6],
            json!({"role": "tool", "tool_call_id": "call_3_0", "content": "C"})
        );

        // 新一条 assistant 的 tool_calls 清空未认领表；content 为空串且带调用时写 null。
        let cleared = ollama_request_to_chat(
            &json!({"model": "m", "messages": [
                {"role": "assistant", "tool_calls": [{"function": {"name": "a"}}]},
                {"role": "assistant", "content": "", "tool_calls": [{"function": {"name": "b"}}]},
                {"role": "tool", "content": "r"}
            ]}),
            false,
        )
        .unwrap();
        let m = cleared["messages"].as_array().unwrap();
        assert_eq!(m[1]["content"], Value::Null);
        assert_eq!(m[2]["tool_call_id"], "call_1_0");

        // tool 结果带图：图另起一条 user 消息；assistant 的空 tool_calls 数组不写键；
        // 空 thinking 不写 reasoning_content。
        let imgs = ollama_request_to_chat(
            &json!({"model": "m", "messages": [
                {"role": "assistant", "content": "x", "thinking": "", "tool_calls": []},
                {"role": "assistant", "content": "", "tool_calls": [{"id": "c1", "function": {"name": "f"}}]},
                {"role": "tool", "content": "res", "tool_call_id": "c1", "images": ["iVBORw0KGgoAAA"]}
            ]}),
            false,
        )
        .unwrap();
        let m = imgs["messages"].as_array().unwrap();
        assert_eq!(m.len(), 4);
        assert_eq!(m[0], json!({"role": "assistant", "content": "x"}));
        assert_eq!(
            m[2],
            json!({"role": "tool", "tool_call_id": "c1", "content": "res"})
        );
        assert_eq!(
            m[3],
            json!({"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,iVBORw0KGgoAAA"}}
            ]})
        );

        // 未知 role（含缺失 role）报错并带下标。
        for (msg, label) in [
            (json!({"role": "wizard", "content": "x"}), "\"wizard\""),
            (json!({"content": "x"}), "\"\""),
        ] {
            let err = ollama_request_to_chat(
                &json!({"model": "m", "messages": [{"role": "user", "content": "hi"}, msg]}),
                false,
            )
            .unwrap_err();
            assert!(err.contains("messages[1]"), "{err}");
            assert!(err.contains(label), "{err}");
        }
    }

    #[test]
    fn ollama_tool_calls_keep_original_indexes_and_wrap_bad_arguments() {
        let chat = json!({"choices": [{"message": {"role": "assistant", "content": null, "tool_calls": [
            {"id": "x", "function": {"name": "", "arguments": "{}"}},
            {"id": "", "function": {"name": "bad", "arguments": "not json"}},
            {"id": "c", "function": {"name": "obj", "arguments": {"a": 1}}},
            {"function": {"name": "num", "arguments": 5}},
            {"id": "e", "function": {"name": "ws", "arguments": "   "}},
            {"id": "n", "function": {"name": "nil", "arguments": null}}
        ]}}]});
        let out = ollama_response_from_chat(&chat, "m", "t0", false);
        let calls = out["message"]["tool_calls"].as_array().unwrap();
        assert_eq!(calls.len(), 5);
        // 无名调用被跳过但仍占原始下标；缺 id / 空串 id 用 call_<原下标>。
        assert_eq!(calls[0]["id"], "call_1");
        assert_eq!(calls[0]["function"]["index"], 1);
        assert_eq!(calls[0]["function"]["arguments"], "not json");
        assert_eq!(calls[1]["id"], "c");
        assert_eq!(calls[1]["function"]["index"], 2);
        assert_eq!(calls[1]["function"]["arguments"], json!({"a": 1}));
        assert_eq!(calls[2]["id"], "call_3");
        assert_eq!(calls[2]["function"]["index"], 3);
        assert_eq!(calls[2]["function"]["arguments"], json!(5));
        assert_eq!(calls[3]["id"], "e");
        assert_eq!(calls[3]["function"]["arguments"], json!({}));
        assert_eq!(calls[4]["id"], "n");
        assert_eq!(calls[4]["function"]["arguments"], json!({}));
        assert!(out["message"].get("thinking").is_none());
        // 非数组 tool_calls / 全是无名调用时不写 tool_calls 键。
        for tc in [json!("bad"), json!(7), json!([{"function": {"name": ""}}])] {
            let c = json!({"choices": [{"message": {"content": "ok", "tool_calls": tc}}]});
            let o = ollama_response_from_chat(&c, "m", "t0", false);
            assert!(o["message"].get("tool_calls").is_none(), "{tc}");
        }
    }

    #[test]
    fn ollama_response_thinking_finish_reason_and_usage_fields() {
        let chat = json!({
            "choices": [{"message": {"content": "ok", "reasoning_content": "why"}, "finish_reason": "length"}],
            "usage": {"prompt_tokens": 3, "completion_tokens": 4}
        });
        let out = ollama_response_from_chat(&chat, "m", "t0", false);
        assert_eq!(out["message"]["thinking"], "why");
        assert_eq!(out["done_reason"], "length");
        assert_eq!(out["prompt_eval_count"], 3);
        assert_eq!(out["eval_count"], 4);
        let gen = ollama_response_from_chat(&chat, "m", "t0", true);
        assert_eq!(gen["thinking"], "why");
        assert_eq!(gen["response"], "ok");
        assert_eq!(gen["done_reason"], "length");
        assert!(gen.get("message").is_none());
        // finish_reason 非 length 或缺失都归 stop；usage 里计数不是整数就不写；无 usage 也不写。
        for fr in [json!("tool_calls"), json!("stop"), json!(null), json!(7)] {
            let c = json!({"choices": [{"message": {"content": "x"}, "finish_reason": fr}]});
            let o = ollama_response_from_chat(&c, "m", "t0", false);
            assert_eq!(o["done_reason"], "stop", "{fr}");
            assert!(o.get("prompt_eval_count").is_none(), "{fr}");
            assert!(o.get("eval_count").is_none(), "{fr}");
        }
        let bad_usage = json!({"choices": [{"message": {"content": "x"}}],
            "usage": {"prompt_tokens": "3", "completion_tokens": 2.5}});
        let o = ollama_response_from_chat(&bad_usage, "m", "t0", false);
        assert!(o.get("prompt_eval_count").is_none());
        assert!(o.get("eval_count").is_none());
        let null_usage = json!({"choices": [{"message": {"content": "x"}}], "usage": null});
        let o = ollama_response_from_chat(&null_usage, "m", "t0", false);
        assert!(o.get("prompt_eval_count").is_none());
        // 没有 choice 时仍是空内容的 stop 回复。
        let none = ollama_response_from_chat(&json!({"choices": []}), "m", "t0", false);
        assert_eq!(none["message"], json!({"role": "assistant", "content": ""}));
        assert_eq!(none["done"], true);
        assert_eq!(none["done_reason"], "stop");
    }

    #[test]
    fn ollama_stream_frames_generate_shape_and_non_object_reply() {
        let reply = json!({
            "model": "g", "created_at": "t1", "response": "hi", "thinking": "why",
            "done": true, "done_reason": "length", "prompt_eval_count": 5, "eval_count": 2
        });
        let frames = ollama_stream_frames(&reply);
        let text = String::from_utf8_lossy(&frames);
        let lines: Vec<&str> = text.trim_end().split('\n').collect();
        assert_eq!(lines.len(), 2);
        let first: Value = serde_json::from_str(lines[0]).unwrap();
        let last: Value = serde_json::from_str(lines[1]).unwrap();
        // 第一行保留 response/thinking/created_at/prompt_eval_count，去掉 done_reason、
        // 带上 done:false；token 计数仍留在第一行以外的字段原样。
        assert_eq!(first["response"], "hi");
        assert_eq!(first["thinking"], "why");
        assert_eq!(first["created_at"], "t1");
        assert_eq!(first["done"], false);
        assert!(first.get("done_reason").is_none());
        assert!(first.get("prompt_eval_count").is_none());
        assert!(first.get("eval_count").is_none());
        // 最后一行：response 空串、done:true、done_reason 照抄；没有 message 键。
        assert_eq!(last["model"], "g");
        assert_eq!(last["created_at"], "t1");
        assert_eq!(last["response"], "");
        assert_eq!(last["done"], true);
        assert_eq!(last["done_reason"], "length");
        assert_eq!(last["prompt_eval_count"], 5);
        assert_eq!(last["eval_count"], 2);
        assert!(last.get("message").is_none());
        assert!(last.get("thinking").is_none());
        // 缺 model / created_at / done_reason 的 chat 形状：model ""、不给 created_at、done_reason "stop"。
        let chat_reply = json!({"message": {"role": "assistant", "content": "yo"}, "done": true});
        let frames = ollama_stream_frames(&chat_reply);
        let text = String::from_utf8_lossy(&frames);
        let lines: Vec<&str> = text.trim_end().split('\n').collect();
        let last: Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(last["model"], "");
        assert!(last.get("created_at").is_none());
        assert_eq!(last["done_reason"], "stop");
        assert_eq!(last["message"], json!({"role": "assistant", "content": ""}));
        assert!(last.get("response").is_none());
        // 非对象回复：原样 to_string 加一个换行。
        assert_eq!(
            ollama_stream_frames(&json!("raw")),
            Bytes::from("\"raw\"\n")
        );
        assert_eq!(ollama_stream_frames(&json!([1, 2])), Bytes::from("[1,2]\n"));
    }

    #[test]
    fn ollama_image_prefixes_data_url_passthrough_and_non_string_images() {
        for (head, mime) in [
            ("iVBORw0KGgo", "image/png"),
            ("/9j/4AAQ", "image/jpeg"),
            ("R0lGODlh", "image/gif"),
            ("UklGRhIA", "image/webp"),
            ("Qk0eAAAA", "image/bmp"),
            ("SUkqAAgA", "image/tiff"),
            ("TU0AKgAA", "image/tiff"),
            ("AAAA", "image/png"),
            ("", "image/png"),
        ] {
            assert_eq!(ollama_image_type(head), mime, "{head}");
        }
        // 已带 data: 前缀原样透传；空文本只出图片 part；非字符串项被过滤。
        assert_eq!(
            ollama_content(
                "cap",
                &[
                    "data:image/jpeg;base64,QUJD".to_string(),
                    "R0lGOD".to_string()
                ]
            ),
            json!([
                {"type": "text", "text": "cap"},
                {"type": "image_url", "image_url": {"url": "data:image/jpeg;base64,QUJD"}},
                {"type": "image_url", "image_url": {"url": "data:image/gif;base64,R0lGOD"}}
            ])
        );
        assert_eq!(
            ollama_content("", &["Qk0e".to_string()]),
            json!([{"type": "image_url", "image_url": {"url": "data:image/bmp;base64,Qk0e"}}])
        );
        assert_eq!(ollama_content("", &[]), json!(""));
        assert_eq!(
            ollama_images(Some(&json!(["a", 7, null, "b"]))),
            vec!["a".to_string(), "b".to_string()]
        );
        assert!(ollama_images(Some(&json!("a"))).is_empty());
        assert!(ollama_images(None).is_empty());
        // generate 侧的 images 同样过滤非字符串并进 user 消息的 parts。
        let g = ollama_request_to_chat(
            &json!({"model": "m", "prompt": "p", "images": ["/9j/abc", 5]}),
            true,
        )
        .unwrap();
        assert_eq!(
            g["messages"][0]["content"],
            json!([
                {"type": "text", "text": "p"},
                {"type": "image_url", "image_url": {"url": "data:image/jpeg;base64,/9j/abc"}}
            ])
        );
    }

    // ---- §4.373：整帧字段为 null / 非对象默认、流内非对象 JSON 与非字符串 delta、数字 code 的 error 分支、未收事件直接 finish；Ollama 消息回落配对与各角色非字符串字段；Ollama 回复 thinking 来源与流帧标量输入/null 保留 ----

    #[test]
    fn response_from_chat_null_fields_and_stream_non_object_or_non_string_deltas() {
        // response_from_chat：字段存在但为 null 时原样保留 null；model 非字符串退回请求模型；text_of 对数字/布尔取 JSON 文本。
        let resp = response_from_chat(
            &json!({
                "id": null,
                "created": null,
                "usage": null,
                "model": 7,
                "choices": [{"message": {"content": 7}, "finish_reason": 7}]
            }),
            "fallback",
        );
        assert!(resp["id"].is_null(), "{resp}");
        assert!(resp["created"].is_null(), "{resp}");
        assert!(resp["usage"].is_null(), "{resp}");
        assert_eq!(resp["model"], "fallback");
        assert_eq!(resp["choices"][0]["text"], "7");
        assert_eq!(resp["choices"][0]["finish_reason"], 7);
        let resp = response_from_chat(
            &json!({"choices": [{"message": {"content": false}}]}),
            "fallback",
        );
        assert_eq!(resp["choices"][0]["text"], "false");
        // chat 非对象：全部默认（id 以 cmpl_ 开头）。
        let resp = response_from_chat(&json!("x"), "fallback");
        let id = resp["id"].as_str().unwrap();
        assert!(id.starts_with("cmpl_"), "{id}");
        assert_eq!(resp["created"], 0);
        assert_eq!(resp["usage"], json!({}));
        assert_eq!(resp["model"], "fallback");
        assert_eq!(resp["choices"][0]["text"], "");
        assert_eq!(resp["choices"][0]["finish_reason"], "stop");

        // 流编码：非对象 JSON（数组/数字/字符串/布尔/null）不出帧也不结束流。
        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: [1,2]\n\ndata: 5\n\ndata: \"x\"\n\ndata: true\n\ndata: null\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n",
        );
        let lines: Vec<&str> = out.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(lines.len(), 2, "{out}");
        assert!(lines[0].contains("\"text\":\"ok\""), "{out}");
        assert_eq!(lines[1], "data: [DONE]");
        // delta.content 非字符串且 finish_reason 为 null → 跳过；finish_reason 非 null 仍出帧（text 空）。
        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: {\"choices\":[{\"delta\":{\"content\":5},\"finish_reason\":null}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":null},\"finish_reason\":null}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":[\"a\"]},\"finish_reason\":null}]}\n\n",
        );
        assert_eq!(out, "");
        assert!(enc.finish().len() == 1);
        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: {\"choices\":[{\"delta\":{\"content\":5},\"finish_reason\":\"stop\"}]}\n\n",
        );
        let v: Value = serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(v["choices"][0]["text"], "");
        assert_eq!(v["choices"][0]["finish_reason"], "stop");
        // finish_reason 为空串（非 null）且 text 空 → 出帧 finish_reason ""；为数字 7 → 保留 7。
        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"\"}]}\n\n",
        );
        let v: Value = serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(v["choices"][0]["finish_reason"], "");
        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":7}]}\n\n",
        );
        let v: Value = serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(v["choices"][0]["finish_reason"], 7);
        // 无 delta 键跳过；choices 首项非对象跳过；created 为 null 保留 null，缺失为 0；model 空串照写。
        let mut enc = CompletionsStreamEncoder::new("");
        assert!(run_stream(&mut enc, "data: {\"choices\":[{}]}\n\n").is_empty());
        assert!(run_stream(&mut enc, "data: {\"choices\":[\"x\"]}\n\n").is_empty());
        let out = run_stream(
            &mut enc,
            "data: {\"created\":null,\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\n",
        );
        let v: Value = serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert!(v["created"].is_null(), "{v}");
        assert_eq!(v["model"], "");
        let out = run_stream(
            &mut enc,
            "data: {\"choices\":[{\"delta\":{\"content\":\"b\"}}]}\n\n",
        );
        let v: Value = serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(v["created"], 0);

        // error 分支：数字 code 不算厂商词（只当 status 来源）；空 message 退回整个对象文本。
        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: {\"error\":{\"message\":\"too big\",\"code\":413}}\n\n",
        );
        let err: Value = serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(err["error"]["type"], "request_too_large", "{err}");
        assert!(err["error"].get("code").is_none(), "{err}");
        assert_eq!(err["error"]["message"], "too big", "{err}");
        assert!(enc.finish().is_empty());
        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: {\"error\":{\"message\":\"m\",\"code\":400}}\n\n",
        );
        let err: Value = serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(err["error"]["type"], "api_error", "{err}");
        let mut enc = CompletionsStreamEncoder::new("m");
        let out = run_stream(
            &mut enc,
            "data: {\"error\":{\"message\":\"\",\"status\":503}}\n\n",
        );
        let err: Value = serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        let msg = err["error"]["message"].as_str().unwrap();
        let parsed: Value = serde_json::from_str(msg).unwrap();
        assert_eq!(parsed["message"], "", "{err}");
        assert_eq!(parsed["status"], 503, "{err}");
        assert!(!out.contains("[DONE]"), "{out}");
        assert!(enc.finish().is_empty());
        assert!(run_stream(
            &mut enc,
            "data: {\"choices\":[{\"delta\":{\"content\":\"z\"}}]}\n\n"
        )
        .is_empty());

        // 未收任何事件直接 finish()：发一帧 [DONE]，二次空，之后 on_event 有效 chunk 也空。
        let mut enc = CompletionsStreamEncoder::new("m");
        let done = enc.finish();
        assert_eq!(done.len(), 1);
        assert_eq!(&done[0][..], b"data: [DONE]\n\n");
        assert!(enc.finish().is_empty());
        assert!(enc
            .on_event(SseEvent {
                event: String::new(),
                data: "{\"choices\":[{\"delta\":{\"content\":\"x\"}}]}".into(),
            })
            .is_empty());
    }

    #[test]
    fn ollama_message_tool_matching_fallbacks_and_role_details() {
        // tool_name 不匹配回落 pick 0；非字符串 tool_call_id 当空串按名匹配第二个；全部认领后再来 tool 报错。
        let chat = ollama_request_to_chat(
            &json!({"model": "m", "messages": [
                {"role": "assistant", "tool_calls": [
                    {"function": {"name": "a"}},
                    {"function": {"name": "b"}}
                ]},
                {"role": "tool", "tool_name": "zzz", "content": "r1"},
                {"role": "tool", "tool_call_id": 5, "tool_name": "b", "content": "r2"}
            ]}),
            false,
        )
        .unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0]["tool_calls"][0]["id"], "call_0_0");
        assert_eq!(msgs[0]["tool_calls"][1]["id"], "call_0_1");
        assert_eq!(msgs[1]["tool_call_id"], "call_0_0");
        assert_eq!(msgs[2]["tool_call_id"], "call_0_1");
        let err = ollama_request_to_chat(
            &json!({"model": "m", "messages": [
                {"role": "assistant", "tool_calls": [{"function": {"name": "a"}}]},
                {"role": "tool", "content": "r1"},
                {"role": "tool", "content": "r2"}
            ]}),
            false,
        )
        .unwrap_err();
        assert!(
            err.contains("messages[2]: a tool result with no tool call before it"),
            "{err}"
        );

        // assistant 非数组 tool_calls 不写键也不清 open；thinking 非字符串不写；content 非字符串且有调用 → null。
        let chat = ollama_request_to_chat(
            &json!({"model": "m", "messages": [
                {"role": "assistant", "content": 5, "thinking": 7, "tool_calls": [{"id": "c1", "function": {"name": "f"}}]},
                {"role": "assistant", "tool_calls": "x"},
                {"role": "tool", "tool_call_id": "c1", "content": "ok"},
                {"role": "system", "content": 7},
                {"role": "DEVELOPER", "content": "dev"},
                {"role": "user", "content": 7, "images": ["Qk0e"]}
            ]}),
            false,
        )
        .unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 6);
        assert!(msgs[0]["content"].is_null(), "{}", msgs[0]);
        assert!(msgs[0].get("reasoning_content").is_none(), "{}", msgs[0]);
        assert_eq!(msgs[0]["tool_calls"][0]["id"], "c1");
        assert_eq!(msgs[1], json!({"role": "assistant", "content": ""}));
        assert_eq!(
            msgs[2],
            json!({"role": "tool", "tool_call_id": "c1", "content": "ok"})
        );
        assert_eq!(msgs[3], json!({"role": "system", "content": ""}));
        assert_eq!(msgs[4], json!({"role": "developer", "content": "dev"}));
        assert_eq!(
            msgs[5],
            json!({"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": "data:image/bmp;base64,Qk0e"}}
            ]})
        );

        // 非字符串 role 当空串 → 未知 role 报错带 ""。
        let err = ollama_request_to_chat(
            &json!({"model": "m", "messages": [{"role": 7, "content": "x"}]}),
            false,
        )
        .unwrap_err();
        assert!(err.contains("messages[0]: unknown role \"\""), "{err}");

        // generate：空白 system 也算非空照写；数字 prompt 当空串；model 两侧 trim。
        let g = ollama_request_to_chat(
            &json!({"model": " m ", "system": "  ", "prompt": 7, "images": ["Qk0e"]}),
            true,
        )
        .unwrap();
        assert_eq!(g["model"], "m");
        let m = g["messages"].as_array().unwrap();
        assert_eq!(m.len(), 2);
        assert_eq!(m[0], json!({"role": "system", "content": "  "}));
        assert_eq!(
            m[1],
            json!({"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": "data:image/bmp;base64,Qk0e"}}
            ]})
        );
    }

    #[test]
    fn ollama_response_and_stream_frames_scalars_null_and_thinking_sources() {
        // thinking 来源顺序：reasoning_content → reasoning → thinking；空串跳过；generate 无 thinking 不写键。
        let r = ollama_response_from_chat(
            &json!({"choices": [{"message": {"content": "ok", "reasoning": "r1"}}]}),
            "m",
            "t",
            false,
        );
        assert_eq!(r["message"]["thinking"], "r1");
        assert!(r.get("thinking").is_none());
        let r = ollama_response_from_chat(
            &json!({"choices": [{"message": {"content": "ok", "thinking": "deep"}}]}),
            "m",
            "t",
            true,
        );
        assert_eq!(r["thinking"], "deep");
        assert!(r["response"].as_str().is_some());
        let r = ollama_response_from_chat(
            &json!({"choices": [{"message": {"content": "x", "reasoning": "", "thinking": "t"}}]}),
            "m",
            "t",
            false,
        );
        assert_eq!(r["message"]["thinking"], "t");
        // content 为数字 7 → text_of "7"；usage 非对象 → 无计数键。
        let r = ollama_response_from_chat(
            &json!({"choices": [{"message": {"content": 7}}], "usage": "x"}),
            "m",
            "t",
            false,
        );
        assert_eq!(r["message"]["content"], "7");
        assert!(r.get("prompt_eval_count").is_none(), "{r}");
        assert!(r.get("eval_count").is_none(), "{r}");
        // generate 且无 thinking → 无 thinking 键。
        let r = ollama_response_from_chat(
            &json!({"choices": [{"message": {"content": "g"}}]}),
            "m",
            "t",
            true,
        );
        assert_eq!(r["response"], "g");
        assert!(r.get("thinking").is_none(), "{r}");

        // 流帧：标量入参照原样 to_string + 换行。
        assert_eq!(&ollama_stream_frames(&json!(null))[..], b"null\n");
        assert_eq!(&ollama_stream_frames(&json!(7))[..], b"7\n");
        assert_eq!(&ollama_stream_frames(&json!(true))[..], b"true\n");
        // response 键存在（即使为 null）即按 generate 形状。
        let nd = ollama_stream_frames(&json!({"model": "g", "response": null, "done": true}));
        let text = String::from_utf8(nd.to_vec()).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        let first: Value = serde_json::from_str(lines[0]).unwrap();
        let last: Value = serde_json::from_str(lines[1]).unwrap();
        assert!(first["response"].is_null(), "{first}");
        assert_eq!(first["done"], false);
        assert_eq!(last["response"], "");
        assert!(last.get("message").is_none(), "{last}");
        // first 去掉 done_reason/prompt_eval_count/eval_count；last 保留 created_at null、model 任意类型、计数与自定义 done_reason。
        let nd = ollama_stream_frames(&json!({
            "model": 7,
            "created_at": null,
            "message": {"role": "assistant", "content": ""},
            "prompt_eval_count": 3,
            "done_reason": "custom"
        }));
        let text = String::from_utf8(nd.to_vec()).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let first: Value = serde_json::from_str(lines[0]).unwrap();
        let last: Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(first["done"], false);
        assert!(first.get("done_reason").is_none(), "{first}");
        assert!(first.get("prompt_eval_count").is_none(), "{first}");
        assert!(first["created_at"].is_null(), "{first}");
        assert_eq!(first["model"], 7);
        assert!(last["created_at"].is_null(), "{last}");
        assert_eq!(last["model"], 7);
        assert_eq!(last["prompt_eval_count"], 3);
        assert_eq!(last["done_reason"], "custom");
        assert_eq!(last["message"], json!({"role": "assistant", "content": ""}));
        assert!(last.get("thinking").is_none(), "{last}");
        assert!(last.get("tool_calls").is_none(), "{last}");
        // prompt_eval_count 为 null：first 去键、last 原样保留 null。
        let nd = ollama_stream_frames(&json!({"model": "m", "prompt_eval_count": null}));
        let text = String::from_utf8(nd.to_vec()).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let first: Value = serde_json::from_str(lines[0]).unwrap();
        let last: Value = serde_json::from_str(lines[1]).unwrap();
        assert!(first.get("prompt_eval_count").is_none(), "{first}");
        assert!(last.get("prompt_eval_count").is_some(), "{last}");
        assert!(last["prompt_eval_count"].is_null(), "{last}");
    }
}
