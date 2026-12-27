//! gw-protocol：协议层（纯逻辑，无 IO）。
//!
//! 目标：让网关同时说 OpenAI Chat / OpenAI Legacy Completions / OpenAI Responses /
//! Anthropic Messages / Google Gemini 五种线协议，而**调度与上游执行只有一份**。

use bytes::Bytes;
use serde_json::Value;

pub mod amount;
pub mod anthropic;
pub mod bodyfix;
pub mod chat;
pub mod completions;
pub mod effort_range;
pub mod endpoint_errors;
pub mod gemini;
pub mod model_kind;
pub mod responses;
pub mod sse;

/// 流式编码器接口：把上游 OpenAI Chat SSE 事件逐块转写为目标协议帧。
pub trait StreamEncoder: Send {
    fn on_event(&mut self, ev: sse::SseEvent) -> Vec<Bytes>;
    fn finish(&mut self) -> Vec<Bytes>;
}

/// 线协议。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wire {
    /// OpenAI Chat Completions（原生，无需转换）
    Chat,
    /// OpenAI 旧版 `/v1/completions`（prompt → text）
    Completions,
    /// OpenAI Responses（`/v1/responses`）
    Responses,
    /// Anthropic Messages（`/v1/messages`）
    Anthropic,
    /// Google Gemini（`/v1beta/models/{m}:generateContent`）
    Gemini,
}

impl Wire {
    pub fn as_str(self) -> &'static str {
        match self {
            Wire::Chat => "openai-chat",
            Wire::Completions => "openai-completions",
            Wire::Responses => "openai-responses",
            Wire::Anthropic => "anthropic-messages",
            Wire::Gemini => "google-gemini",
        }
    }

    /// 该协议的错误体形状。客户端 SDK 对错误体也挑形状，塞错会被当成成功。
    pub fn error_body(self, message: &str, kind: &str) -> Value {
        match self {
            Wire::Anthropic => serde_json::json!({
                "type": "error",
                "error": {"type": anthropic_error_type(kind), "message": message},
            }),
            Wire::Gemini => serde_json::json!({
                "error": {
                    "code": gemini_code(kind),
                    "message": message,
                    "status": kind.to_ascii_uppercase(),
                }
            }),
            _ => serde_json::json!({
                "error": {"message": message, "type": kind, "code": kind}
            }),
        }
    }
}

fn anthropic_error_type(kind: &str) -> &'static str {
    match kind {
        "auth" => "authentication_error",
        "rate" => "rate_limit_error",
        "client" | "invalid_request_error" => "invalid_request_error",
        "model" | "model_not_found" => "not_found_error",
        "nobal" | "insufficient_quota" => "invalid_request_error",
        _ => "api_error",
    }
}

fn gemini_code(kind: &str) -> u16 {
    match kind {
        "auth" => 401,
        "rate" => 429,
        "model" | "model_not_found" => 404,
        "client" | "invalid_request_error" => 400,
        "nobal" => 429,
        _ => 500,
    }
}

/// 客户端是否要流式。
pub fn wants_stream(_wire: Wire, body: &Value) -> bool {
    body.get("stream").and_then(Value::as_bool).unwrap_or(false)
}
