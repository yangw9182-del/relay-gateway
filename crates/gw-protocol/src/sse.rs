//! SSE 分词：把上游字节流切成完整事件，**绝不假设分段边界**。
//!
//! TCP 不保证一次 `read` 拿到完整行，生产上见过一个 JSON 事件被切成 5 段、
//! 也见过半个 UTF-8 汉字跨段（所以这里全程按字节处理，只在最后才转字符串）。

use bytes::Bytes;

/// 一个 SSE 事件。
#[derive(Debug, Clone, Default)]
pub struct SseEvent {
    pub event: String,
    pub data: String,
}

impl SseEvent {
    pub fn is_done(&self) -> bool {
        self.data.trim() == "[DONE]"
    }

    /// data 解析成 JSON；`[DONE]` 与非 JSON 都返回 None。
    pub fn json(&self) -> Option<serde_json::Value> {
        if self.is_done() {
            return None;
        }
        serde_json::from_str(self.data.trim()).ok()
    }
}

/// 增量缓冲。`push` 进字节，`next_event` 出一个完整事件。
#[derive(Default)]
pub struct SseBuffer {
    buf: Vec<u8>,
    /// 单事件上限：防某个站吐一条永不结束的巨型事件把内存吃穿。
    max_event: usize,
}

impl SseBuffer {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(8192),
            max_event: 1 << 20,
        }
    }

    pub fn push(&mut self, chunk: &[u8]) {
        self.buf.extend_from_slice(chunk);
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// 取出下一个完整事件；不完整则返回 None 等更多字节。
    pub fn next_event(&mut self) -> Option<SseEvent> {
        let end = find_separator(&self.buf)?;
        let block: Vec<u8> = self.buf.drain(..end.1).collect();
        let body = &block[..end.0];
        Some(parse_block(body))
    }

    /// 结尾没有空行但还有残留（部分站最后一个事件不带 `\n\n`）时兜底取出。
    pub fn take_rest(&mut self) -> Option<SseEvent> {
        if self.buf.iter().all(|b| b.is_ascii_whitespace()) {
            self.buf.clear();
            return None;
        }
        let block = std::mem::take(&mut self.buf);
        let ev = parse_block(&block);
        if ev.data.is_empty() && ev.event.is_empty() {
            None
        } else {
            Some(ev)
        }
    }

    /// 缓冲是否已经超过单事件上限（超了就当垃圾丢掉，避免 OOM）。
    pub fn overflowed(&self) -> bool {
        self.buf.len() > self.max_event
    }
}

/// 找块结束位置：返回 (内容长度, 分隔符总长)
fn find_separator(buf: &[u8]) -> Option<(usize, usize)> {
    let mut i = 0;
    while i < buf.len() {
        // \n\n
        if buf[i] == b'\n' && i + 1 < buf.len() && buf[i + 1] == b'\n' {
            return Some((i, i + 2));
        }
        // \r\n\r\n
        if buf[i] == b'\r'
            && i + 3 < buf.len()
            && buf[i + 1] == b'\n'
            && buf[i + 2] == b'\r'
            && buf[i + 3] == b'\n'
        {
            return Some((i, i + 4));
        }
        i += 1;
    }
    None
}

fn parse_block(body: &[u8]) -> SseEvent {
    let text = String::from_utf8_lossy(body);
    let mut ev = SseEvent::default();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix("event:") {
            ev.event = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("data:") {
            if !ev.data.is_empty() {
                ev.data.push('\n');
            }
            ev.data.push_str(rest.strip_prefix(' ').unwrap_or(rest));
        } else if ev.data.is_empty() && !line.trim().is_empty() && !line.starts_with(':') {
            // 少数站直接吐裸 JSON（不是严格 SSE），当 data 收下
            ev.data.push_str(line);
        }
    }
    ev
}

/// 构造一个 SSE 事件字节串。
pub fn frame(event: Option<&str>, data: &str) -> Bytes {
    let mut s = String::with_capacity(data.len() + 24);
    if let Some(e) = event {
        s.push_str("event: ");
        s.push_str(e);
        s.push('\n');
    }
    for line in data.split('\n') {
        s.push_str("data: ");
        s.push_str(line);
        s.push('\n');
    }
    s.push('\n');
    Bytes::from(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_across_chunks() {
        let mut b = SseBuffer::new();
        b.push(b"data: {\"a\":1}\n");
        assert!(b.next_event().is_none(), "半个事件不该出");
        b.push(b"\ndata: [DONE]\n\n");
        let e1 = b.next_event().expect("第一个事件");
        assert_eq!(e1.data, "{\"a\":1}");
        assert_eq!(e1.json().unwrap()["a"], 1);
        let e2 = b.next_event().expect("done");
        assert!(e2.is_done());
        assert!(b.next_event().is_none());
    }

    #[test]
    fn handles_crlf_and_event_name() {
        let mut b = SseBuffer::new();
        b.push(b"event: message_start\r\ndata: {\"type\":\"message_start\"}\r\n\r\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "message_start");
        assert_eq!(e.json().unwrap()["type"], "message_start");
    }

    #[test]
    fn tail_without_blank_line() {
        let mut b = SseBuffer::new();
        b.push(b"data: {\"x\":2}");
        assert!(b.next_event().is_none());
        let e = b.take_rest().unwrap();
        assert_eq!(e.json().unwrap()["x"], 2);
    }

    #[test]
    fn frame_roundtrip() {
        let f = frame(Some("content_block_delta"), "{\"a\":1}");
        let mut b = SseBuffer::new();
        b.push(&f);
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "content_block_delta");
        assert_eq!(e.data, "{\"a\":1}");
    }
}
