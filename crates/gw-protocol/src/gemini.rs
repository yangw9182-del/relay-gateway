//! Google Gemini generateContent ↔ OpenAI Chat（P1 待实现）。
//!
//! 规格见 `docs/handoff-p1-antigravity.md` §3.2。三条与别家不同：
//! 1. 流式由 URL 后缀 `:streamGenerateContent` 决定，**不看 body 的 stream 字段**。
//! 2. SSE 的 `data` 是完整 `GenerateContentResponse`，**没有 `[DONE]` 哨兵**。
//! 3. `functionResponse` 不带 id，要按 name 顺序与上一次 `functionCall` 配对。

// TODO(P1): request_to_chat
// TODO(P1): response_from_chat
// TODO(P1): GeminiStreamEncoder（工具增量攒到 finish 时一次性发完整 functionCall）
