//! Anthropic Messages ↔ OpenAI Chat 转换（P1 待实现）。
//!
//! 本文件是**脚手架**，实现规格见 `docs/handoff-p1-antigravity.md` §3.1。
//! 不要在这里做 IO——`gw-protocol` 保持纯逻辑，才能 100% 单测。
//!
//! 要实现的两个方向 + 一个状态机：
//! - `pub fn request_to_chat(body: &Value) -> Result<Value, String>`
//! - `pub fn response_from_chat(chat: &Value, model: &str) -> Value`
//! - `pub struct AnthropicStreamEncoder`（`message_start → content_block_start →
//!   *_delta* → content_block_stop → [工具块重复] → message_delta → message_stop`）
//!
//! 两条最容易踩的：
//! 1. `tool_result` 必须排在同轮 text 之前，且紧跟带 `tool_calls` 的 assistant 消息。
//! 2. `thinking` 块**丢弃**、`thinking` 参数**接受但不转发**——否则多数中转站直接 400。

// TODO(P1): request_to_chat
// TODO(P1): response_from_chat
// TODO(P1): AnthropicStreamEncoder
