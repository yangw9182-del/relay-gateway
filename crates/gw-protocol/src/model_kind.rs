//! 模型名称/模态判定：聊天模型、以及「这个 id 是给别的 API 用的」。
//!
//! 移植自 magpie `internal/catalog/catalog.go` 的 `ServesOf` / `bareID` 与
//! `internal/catalog/chats.go` 的 `chatsByName` / `chats` / `talks`
//! （提交 `84c1b511`，2026-12-24：群聊落到 embedding/rerank/audio 模型
//! 的问题）。models.dev 目录的加载、`SameModel` 点/横线归一与 canonical
//! 改名都留在调用方；这里只做不依赖 IO 的纯判定。

/// 模型 id 自带的 API 类型（非聊天、非图片/视频）。
pub const SERVES_EMBEDDING: &str = "embedding";
pub const SERVES_RERANK: &str = "rerank";
pub const SERVES_SPEECH: &str = "speech";
pub const SERVES_TRANSCRIPTION: &str = "transcription";

/// 模型 id 的小写裸名（去掉最后一个 `/` 之前的厂商/渠道前缀）。
pub fn bare_id(id: &str) -> String {
    let lower = id.to_lowercase();
    match lower.rfind('/') {
        Some(i) => lower[i + 1..].to_string(),
        None => lower,
    }
}

/// 仅从 id 判断模型是给哪个非聊天 API 用的；普通模型返回 `""`。
///
/// `gpt-live-*` / `gpt-realtime-*` 虽带 transcribe/whisper 字样，但它们是
/// Realtime API 专用，不算文件转写；`voyage-*` 是 Voyage AI 的 embedding。
pub fn serves_of(id: &str) -> &'static str {
    let lower = id.to_lowercase();
    let id = match lower.rfind('/') {
        Some(i) => &lower[i + 1..],
        None => &lower,
    };
    if id.starts_with("gpt-live-") || id.starts_with("gpt-realtime-") {
        return "";
    }
    if id.contains("rerank") {
        return SERVES_RERANK;
    }
    if id.contains("embed") || id.starts_with("bge-") || id.starts_with("voyage-") {
        return SERVES_EMBEDDING;
    }
    if id.contains("whisper")
        || id.contains("transcribe")
        || (id.starts_with("mimo-") && (id.ends_with("-asr") || id.contains("-asr-")))
    {
        return SERVES_TRANSCRIPTION;
    }
    if id.starts_with("tts-") || id.contains("-tts") {
        return SERVES_SPEECH;
    }
    ""
}

/// 仅按裸 id 的命名规则看它像不像聊天模型：不是别的 API 的模型、不是
/// realtime、不含 `-live`。（最终是否聊天模型还要看目录里各 provider
/// 的模态投票，见 [`model_chats`]。）
pub fn chats_by_name(bare: &str) -> bool {
    serves_of(bare).is_empty() && !bare.contains("realtime") && !bare.contains("-live")
}

/// models.dev 一行说模型能不能聊：输入为空或含 `text`，且输出为空或含
/// `text`。什么都没写的是聊天模型（列表本身就是聊天模型列表）。
pub fn talks(input: &[&str], output: &[&str]) -> bool {
    fn says(kinds: &[&str]) -> bool {
        kinds.is_empty() || kinds.iter().any(|&k| k == "text")
    }
    says(input) && says(output)
}

/// 判断 `id` 是否聊天模型。`rows` 是目录中匹配到该裸 id 的模型行
/// （每项是 `(input 模态, output 模态)`，可能来自多个 provider；**未
/// 列出**时传空切片）。
///
/// 规则与上游 `Chats` 一致：
/// - 未列出（`rows` 为空）→ `false`；
/// - id 命名规则直接排除（tTS/embedding/rerank/realtime/-live 等）→ `false`；
/// - 否则按行投票：每行能聊 `+1`，不能聊 `-1`；票数 `< 0` 才算不能聊，
///   平票（0）算能聊（voice 模型的一行不足以否定别家的文本行）。
pub fn model_chats(id: &str, rows: &[(&[&str], &[&str])]) -> bool {
    if !chats_by_name(&bare_id(id)) || rows.is_empty() {
        return false;
    }
    let votes: i32 = rows
        .iter()
        .map(|(input, output)| if talks(input, output) { 1 } else { -1 })
        .sum();
    votes >= 0
}

#[cfg(test)]
mod tests {
    use super::*;

    // 上游 serves_test.go 的 id 归类
    #[test]
    fn serves_of_reads_the_api_from_the_id() {
        for (id, want) in [
            ("chat-model", ""),
            ("text-embedding-3-small", SERVES_EMBEDDING),
            ("openai/text-embedding-3-small", SERVES_EMBEDDING),
            ("BAAI/bge-reranker-v2-m3", SERVES_RERANK),
            ("bge-m3", SERVES_EMBEDDING),
            ("voyage-4", SERVES_EMBEDDING),
            ("tts-1", SERVES_SPEECH),
            ("gpt-4o-mini-tts", SERVES_SPEECH),
            ("whisper-1", SERVES_TRANSCRIPTION),
            ("gpt-4o-transcribe", SERVES_TRANSCRIPTION),
            ("mimo-v2.5-asr", SERVES_TRANSCRIPTION),
            ("mimo-v2.5", ""),
            // Realtime API 专用：先于 transcribe/whisper 判断
            ("gpt-live-transcribe", ""),
            ("gpt-realtime-whisper", ""),
        ] {
            assert_eq!(serves_of(id), want, "{id}");
        }
        assert_eq!(bare_id("OpenAI/GPT-Audio"), "gpt-audio");
        assert_eq!(bare_id("GPT-Audio"), "gpt-audio");
    }

    #[test]
    fn talks_needs_text_in_and_text_out() {
        assert!(talks(&[], &[]));
        assert!(talks(&["text", "image"], &["text"]));
        assert!(talks(&["text", "audio"], &["text", "audio"]));
        assert!(!talks(&["audio"], &["text"]));
        assert!(!talks(&["text"], &["audio"]));
        assert!(!talks(&[], &["audio"]));
    }

    // 上游 chats_test.go TestChats（行按裸 id 直接给出）
    #[test]
    fn model_chats_on_catalog_rows() {
        type Row = (&'static [&'static str], &'static [&'static str]);
        let audio: Row = (&["text", "audio"], &["text", "audio"]);
        let audio_out: Row = (&["text", "audio"], &["text"]);
        let asr: Row = (&["audio"], &["text"]);
        let omni: Row = (&["text", "image", "audio", "video"], &["text", "audio"]);
        let text: Row = (&["text", "image"], &["text"]);
        let voice: Row = (&["text"], &["audio"]);
        let none: Row = (&[], &[]);
        let text_in_text_out: Row = (&["text"], &["text"]);
        for (id, rows, want) in [
            ("gpt-audio", vec![audio], true),
            ("openai/gpt-audio", vec![audio], true),
            ("GPT-Audio", vec![audio], true),
            ("qwen3.8-omni-flash", vec![omni], true),
            ("stepaudio-3-chat", vec![audio_out], true),
            ("gpt-6.3-sol", vec![text], true),
            ("says-nothing", vec![none], true),
            ("qwen3-asr-flash", vec![asr], false),
            ("mai-voice-2", vec![voice], false),
            // 三家：两家 voice、一家 text → 不能聊
            ("wizard-9", vec![voice, voice, text_in_text_out], false),
            ("gpt-4o-transcribe", vec![audio_out], false),
            ("gpt-realtime-2", vec![audio], false),
            ("gpt-live-1", vec![audio], false),
            ("cosyvoice-unknown", vec![], false),
            ("relay-voice-nobody-1", vec![], false),
            ("", vec![], false),
        ] {
            assert_eq!(model_chats(id, &rows), want, "{id}");
        }
    }

    // 上游 chats_test.go TestChatsWhenProvidersAreEvenlySplit
    #[test]
    fn model_chats_tie_goes_to_talking() {
        let voice: (&[&str], &[&str]) = (&["text"], &["audio"]);
        let text: (&[&str], &[&str]) = (&["text"], &["text"]);
        assert!(model_chats("wizard-9", &[voice, text]));
    }
}
