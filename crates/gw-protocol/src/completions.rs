//! 旧版 `/v1/completions` ↔ OpenAI Chat（P1 待实现）。
//!
//! 规格见 `docs/handoff-p1-antigravity.md` §3.3。`prompt` 是字符串时=一条 user 消息；
//! 是数组时**只取第一个**（我们的上游多数不支持多候选），并在 `tracing` 里记一笔。

// TODO(P1): request_to_chat
// TODO(P1): response_from_chat  → {"object":"text_completion","choices":[{"text",...}]}
// TODO(P1): CompletionsStreamEncoder → 末尾必须有 `data: [DONE]`
