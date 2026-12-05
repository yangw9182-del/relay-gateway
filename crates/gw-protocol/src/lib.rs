//! gw-protocol：协议层（纯逻辑，无 IO）。
//!
//! 目标：让网关同时说 OpenAI Chat / OpenAI Responses / Anthropic Messages /
//! Google Gemini 四种线协议，而**调度与上游执行只有一份**。
//!
//! 做法（与生产网关一致，也是 magpie 的思路）：
//! **请求侧先归一到 OpenAI Chat 的内部形状**，上游仍按 chat 发；
//! 响应侧再按客户端要的协议重新编码，流式则由各自的 `StreamEncoder` 逐块转写。
//!
//! 这样调度的所有判断（选号、冷却、别名、能力快照）只认一份数据结构，
//! 换协议不会碰到调度内核——这是"少写一半代码还不容易错"的关键。
//!
//! 三条硬约束（都是真实故障换来的）：
//! 1. 上游不一定支持目标协议，所以**只能往 chat 归一，不能假设上游会说 Anthropic**。
//! 2. 流式转写必须**按行缓冲**：TCP 分段不保证落在 SSE 行边界上。
//! 3. 见到 tool_calls 就**不能再下发 `finish_reason=stop`**——否则 Vercel AI SDK
//!    这类客户端会把待执行的工具调用全部取消。

use serde_json::Value;

pub mod anthropic;
pub mod chat;
pub mod completions;
pub mod gemini;
pub mod sse;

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

/// 客户端是否要流式。四个协议里字段名不同，这里统一问。
pub fn wants_stream(wire: Wire, body: &Value) -> bool {
    match wire {
        Wire::Gemini => body
            .get("stream")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        _ => body
            .get("stream")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}
