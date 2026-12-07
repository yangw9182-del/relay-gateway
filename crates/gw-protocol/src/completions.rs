//! 旧版 `/v1/completions` ↔ OpenAI Chat（纯逻辑，无 IO）。

use bytes::Bytes;
use serde_json::{json, Map, Value};

use crate::chat::{first_choice, make_id, resp_model, text_of};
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sse::SseBuffer;

    #[test]
    fn array_prompt_takes_first_item() {
        let chat = request_to_chat(&json!({"model": "m", "prompt": ["first", "second"]}),).unwrap();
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
}
