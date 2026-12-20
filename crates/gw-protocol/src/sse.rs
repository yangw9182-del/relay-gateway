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
    // §4.348：没有 SSE 字段的块可能是上游直接吐的裸 JSON（不是严格 SSE）。旧行为只收
    // 首行，这里额外记下所有非空裸行；若整块是一个 JSON 错误对象（或只含一个元素的
    // 数组包着它），按上游 `sse_bare.go` 的 `bareError` 压成一行 data 事件。
    let mut saw_field = false;
    let mut bare: Vec<&str> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix("event:") {
            saw_field = true;
            ev.event = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("data:") {
            saw_field = true;
            if !ev.data.is_empty() {
                ev.data.push('\n');
            }
            ev.data.push_str(rest.strip_prefix(' ').unwrap_or(rest));
        } else if !line.trim().is_empty() && !line.starts_with(':') {
            // 少数站直接吐裸 JSON（不是严格 SSE），当 data 收下
            if ev.data.is_empty() {
                ev.data.push_str(line);
            }
            bare.push(line);
        }
    }
    if !saw_field && !bare.is_empty() {
        if let Some(compact) = bare_error(&bare.join("\n")) {
            ev.data = compact;
        }
    }
    ev
}

/// §4.348：上游 `sse_bare.go` 的 `bareError`（#8c733bb362）。单独成行的裸 JSON 若是
/// 厂商的错误对象，压成一行 JSON 当 data 事件交出：Google `{"error":{"code",
/// "message","status"}}`、OpenAI `{"error":{...}}`、Anthropic `{"type":"error",
/// "error":{...}}`，或只含一个这种对象的数组（Google 的 JSON 数组流）。其它返回 None，
/// 调用方保持旧行为逐字节不变。成员顺序保留（工作区 serde_json 开了 preserve_order）。
fn bare_error(text: &str) -> Option<String> {
    let t = text.trim();
    let owned;
    let t = if t.starts_with('[') {
        let list: Vec<serde_json::Value> = serde_json::from_str(t).ok()?;
        if list.len() != 1 {
            return None;
        }
        owned = list.into_iter().next()?.to_string();
        owned.as_str()
    } else {
        t
    };
    if !t.starts_with('{') {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(t).ok()?;
    let obj = v.as_object()?;
    let is_error_type = obj.get("type").and_then(serde_json::Value::as_str) == Some("error");
    let carries_error = obj.get("error").map(|e| !e.is_null()).unwrap_or(false);
    if !is_error_type && !carries_error {
        return None;
    }
    Some(v.to_string())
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

    // ---- §4.348：裸 JSON 错误对象成 data 事件（上游 sse_bare.go 的 bareError） ----

    #[test]
    fn a_bare_error_object_becomes_one_data_event() {
        // Google 的裸错误行（单行）本就当 data 收下；成员顺序保持不变
        let mut b = SseBuffer::new();
        b.push(b"{\"error\":{\"code\":400,\"message\":\"Request contains an invalid argument.\",\"status\":\"INVALID_ARGUMENT\"}}\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(
            e.data,
            "{\"error\":{\"code\":400,\"message\":\"Request contains an invalid argument.\",\"status\":\"INVALID_ARGUMENT\"}}"
        );
        assert_eq!(e.json().unwrap()["error"]["status"], "INVALID_ARGUMENT");

        // 空行之后即使没有结尾空行，take_rest 也给出同一事件
        let mut b = SseBuffer::new();
        b.push(b"{\"error\":{\"code\":429,\"message\":\"slow down\"}}");
        assert!(b.next_event().is_none());
        let e = b.take_rest().unwrap();
        assert_eq!(e.json().unwrap()["error"]["code"], 429);
        assert!(b.take_rest().is_none());

        // Anthropic 形状：{type:"error"} 即使没有 error 字段也算；OpenAI 形状带空白
        let mut b = SseBuffer::new();
        b.push(b"{\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.json().unwrap()["type"], "error");
        assert_eq!(e.data.split('\n').count(), 1);
    }

    #[test]
    fn a_pretty_printed_bare_error_becomes_one_compact_data_event() {
        let mut b = SseBuffer::new();
        b.push(b"{\n  \"error\": {\n    \"code\": 400,\n    \"message\": \"bad\",\n    \"status\": \"INVALID_ARGUMENT\"\n  }\n}\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(
            e.data,
            "{\"error\":{\"code\":400,\"message\":\"bad\",\"status\":\"INVALID_ARGUMENT\"}}"
        );
        assert_eq!(e.json().unwrap()["error"]["code"], 400);
    }

    #[test]
    fn a_single_element_array_bare_error_is_unwrapped_but_other_values_are_not() {
        let mut b = SseBuffer::new();
        b.push(
            b"[{\"error\":{\"code\":503,\"message\":\"later\",\"status\":\"UNAVAILABLE\"}}]\n\n",
        );
        let e = b.next_event().unwrap();
        assert_eq!(
            e.data,
            "{\"error\":{\"code\":503,\"message\":\"later\",\"status\":\"UNAVAILABLE\"}}"
        );
        assert_eq!(e.json().unwrap()["error"]["status"], "UNAVAILABLE");

        // 两元素的数组不是错误事件：保持旧行为（首行原样当 data）
        let mut b = SseBuffer::new();
        b.push(b"[{\"error\":{\"code\":1}},{\"error\":{\"code\":2}}]\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.json().unwrap().as_array().unwrap().len(), 2);

        // 非错误裸 JSON 与多行非错误：旧行为逐字节不变（首行是 data，后续行忽略）
        let mut b = SseBuffer::new();
        b.push(b"{\"a\":1}\n\n");
        assert_eq!(b.next_event().unwrap().data, "{\"a\":1}");
        let mut b = SseBuffer::new();
        b.push(b"{\n  \"a\": 1\n}\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "{");
        assert!(e.json().is_none());

        // 没有 error 字段且 type 不是 error 的对象/数组/标量都不动
        let mut b = SseBuffer::new();
        b.push(b"{\"type\":\"message\",\"error\":null}\n\n");
        assert_eq!(
            b.next_event().unwrap().data,
            "{\"type\":\"message\",\"error\":null}"
        );
        let mut b = SseBuffer::new();
        b.push(b"[{\"type\":\"error\"}]\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "{\"type\":\"error\"}");
        assert_eq!(e.json().unwrap()["type"], "error");
    }

    #[test]
    fn strict_sse_blocks_are_untouched_by_bare_error_detection() {
        // data: 行里的错误照旧（多行 data: 用换行拼接），不 compact、不改写
        let mut b = SseBuffer::new();
        b.push(b"data: {\ndata:   \"error\": {\"code\":400}\ndata: }\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "{\n  \"error\": {\"code\":400}\n}");
        assert_eq!(e.json().unwrap()["error"]["code"], 400);

        // 有 data: 行的块后面跟裸错误行：旧行为 unchanged（data 只来自 data: 行）
        let mut b = SseBuffer::new();
        b.push(b"data: {\"a\":1}\n{\"error\":{\"code\":400}}\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "{\"a\":1}");

        // 同块有 event: 字段时也不当裸块，data 原样
        let mut b = SseBuffer::new();
        b.push(b"event: error\ndata: {\"error\":{\"code\":400}}\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "error");
        assert_eq!(e.data, "{\"error\":{\"code\":400}}");
        // event: 行后没有 data: 的裸错误对象：也保持旧行为原样交出（不 compact 也没关系）
        let mut b = SseBuffer::new();
        b.push(b"event: error\n{\"error\": {\"code\":400}}\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "error");
        assert_eq!(e.data, "{\"error\": {\"code\":400}}");

        // 注释开头 + 裸错误行：仍当 data（上游 sseField 注释行也会释放 hold）
        let mut b = SseBuffer::new();
        b.push(b": keepalive\n{\"error\":{\"code\":400}}\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "{\"error\":{\"code\":400}}");
    }

    // ---- §4.350：bare_error 的边界（非 null 的 error 值都算 carries；type 大小写敏感；空白/键序/数组/流尾） ----

    #[test]
    fn bare_error_treats_any_non_null_error_value_as_an_error() {
        for (raw, want) in [
            ("{\"error\": \"\"}", "{\"error\":\"\"}"),
            ("{\"error\": {}}", "{\"error\":{}}"),
            ("{\"error\": 0}", "{\"error\":0}"),
            ("{\"error\": false}", "{\"error\":false}"),
            ("{\"error\": []}", "{\"error\":[]}"),
            ("{\"error\": true}", "{\"error\":true}"),
            (
                "{\"type\": \"error\", \"error\": null}",
                "{\"type\":\"error\",\"error\":null}",
            ),
            ("{\"type\": \"error\"}", "{\"type\":\"error\"}"),
        ] {
            let mut b = SseBuffer::new();
            b.push(format!("{raw}\n\n").as_bytes());
            let e = b.next_event().unwrap();
            assert_eq!(e.data, want, "{raw}");
            assert!(e.json().is_some(), "{raw}");
        }
        // 没有 error 字段 / error 为 null 且 type 不是小写 "error"：不是错误对象，旧行为原样
        for raw in [
            "{\"error\": null}",
            "{\"type\": \"ERROR\", \"error\": null}",
            "{\"type\": \"Error\"}",
            "{\"type\": \"message\"}",
            "{\"error\": null, \"type\": \"message\"}",
        ] {
            let mut b = SseBuffer::new();
            b.push(format!("{raw}\n\n").as_bytes());
            let e = b.next_event().unwrap();
            assert_eq!(e.data, raw, "{raw}");
        }
    }

    #[test]
    fn bare_error_compacts_padding_keeps_member_order_and_handles_tail() {
        // 前后空白与成员间空格的错误对象压成紧凑一行，成员顺序保留
        let mut b = SseBuffer::new();
        b.push(b"  {\"type\": \"error\", \"error\": {\"b\": 2, \"a\": 1}}  \n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "{\"type\":\"error\",\"error\":{\"b\":2,\"a\":1}}");

        // 没有结尾空行的多行错误：next_event 等不到，take_rest 后压成一行
        let mut b = SseBuffer::new();
        b.push(b"{\n  \"error\": {\n    \"code\": 500\n  }\n}");
        assert!(b.next_event().is_none());
        let e = b.take_rest().unwrap();
        assert_eq!(e.data, "{\"error\":{\"code\":500}}");
        assert!(b.take_rest().is_none());

        // 单元素数组里不是错误对象（或元素不止一个）：保持旧行为整行原样
        for raw in [
            "[{\"error\": null}]",
            "[{\"a\": 1}]",
            "[\"x\"]",
            "[]",
            "[{\"error\":{\"code\":1}}, {\"error\":{\"code\":2}}]",
        ] {
            let mut b = SseBuffer::new();
            b.push(format!("{raw}\n\n").as_bytes());
            let e = b.next_event().unwrap();
            assert_eq!(e.data, raw, "{raw}");
        }

        // 单元素数组里是错误对象（type 形式也算）：解包成紧凑对象，丢掉数组括号
        let mut b = SseBuffer::new();
        b.push(b"[ {\"type\": \"error\", \"error\": {\"message\": \"x\"}} ]\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "{\"type\":\"error\",\"error\":{\"message\":\"x\"}}");
    }

    // ---- §4.357：SseBuffer / SseEvent 解析边界（字段去空白与多行 data、分隔符与混合换行、take_rest 清理、overflowed 阈值） ----

    #[test]
    fn event_and_data_fields_trim_and_join_multiline_data() {
        // event 值去两端空白；data 只去掉冒号后的一个空格；其余字段与裸行在有字段的块里忽略
        let mut b = SseBuffer::new();
        b.push(b"event:  ping  \ndata:first\ndata:  second\nid: 7\nretry: 5\nunknown\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "ping");
        assert_eq!(e.data, "first\n second");
        assert!(e.json().is_none(), "多行且带前导空格的 data 不是 JSON");

        // 注释行与无冒号的行不产生任何字段；data 只去掉一个前导空格，其余空白保留
        let mut b = SseBuffer::new();
        b.push(b": keepalive\ndata:   padded  \n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "  padded  ");

        // frame 生成的多行 data 经缓冲区原样拼回（每行各一个 data: 前缀）
        let f = frame(Some("e"), "a\nb");
        assert_eq!(&f[..], b"event: e\ndata: a\ndata: b\n\n");
        let mut b = SseBuffer::new();
        b.push(&f);
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "e");
        assert_eq!(e.data, "a\nb");
    }

    #[test]
    fn separator_accepts_lf_and_crlf_and_mixed_boundaries_across_chunks() {
        // \r\n\r\n 与 \n\n 都切：\r\n\r\n 不会在里面的 \n 上误切成半截
        let mut b = SseBuffer::new();
        b.push(b"data: a\r\n\r\ndata: b\n\n");
        assert_eq!(b.next_event().unwrap().data, "a");
        assert_eq!(b.next_event().unwrap().data, "b");
        assert!(b.next_event().is_none());

        // 分隔符跨块：\r\n\r 先到不算，补齐 \n 才出事件
        let mut b = SseBuffer::new();
        b.push(b"data: x\r\n\r");
        assert!(b.next_event().is_none());
        b.push(b"\ndata: y\n");
        assert_eq!(b.next_event().unwrap().data, "x");
        assert!(b.next_event().is_none(), "y 只有单个换行还不完整");

        // 混合 \r\n\n：在 \n\n 处切成两个块，块尾 \r 被行尾清理，两块各自成一个事件
        let mut b = SseBuffer::new();
        b.push(b"data: a\r\n\ndata: b\n\n");
        assert_eq!(b.next_event().unwrap().data, "a");
        assert_eq!(b.next_event().unwrap().data, "b");
        assert!(b.next_event().is_none());

        // \n\r\n 不是分隔符（既不匹配 \n\n 也不匹配 \r\n\r\n）：整块留给后面的 \n\n
        let mut b = SseBuffer::new();
        b.push(b"data: a\n\r\ndata: b\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "a\nb");
        assert!(b.next_event().is_none());
    }

    #[test]
    fn take_rest_clears_whitespace_and_ignores_empty_event_fields() {
        // 空白残留：清空缓冲并返回 None
        let mut b = SseBuffer::new();
        b.push(b"  \n\t\r\n");
        assert!(b.take_rest().is_none());
        assert!(b.is_empty());

        // 空缓冲
        let mut b = SseBuffer::new();
        assert!(b.take_rest().is_none());

        // 只有注释：没有 data 也没有 event，返回 None 但缓冲已取走
        let mut b = SseBuffer::new();
        b.push(b": keepalive");
        assert!(b.take_rest().is_none());
        assert!(b.is_empty());

        // 只有 event 字段：仍交出事件（data 为空）；再取为空
        let mut b = SseBuffer::new();
        b.push(b"event: ping\n");
        let e = b.take_rest().unwrap();
        assert_eq!(e.event, "ping");
        assert_eq!(e.data, "");
        assert!(b.take_rest().is_none());

        // 没有空行的裸 JSON 兜底成事件；取走后缓冲清空
        let mut b = SseBuffer::new();
        b.push(b"{\"a\":1}");
        let e = b.take_rest().unwrap();
        assert_eq!(e.json().unwrap()["a"], 1);
        assert!(b.is_empty());
        assert!(b.take_rest().is_none());
    }

    #[test]
    fn overflowed_is_strictly_above_the_one_mebibyte_cap() {
        let mut b = SseBuffer::new();
        assert!(b.is_empty());
        assert!(!b.overflowed());
        b.push(&vec![b'x'; 1 << 20]);
        assert!(!b.overflowed(), "恰好等于上限不算超");
        b.push(b"x");
        assert!(b.overflowed(), "超过上限才报");
        assert!(!b.is_empty());
    }

    #[test]
    fn is_done_and_json_trim_the_data_before_deciding() {
        let done = SseEvent {
            event: String::new(),
            data: "  [DONE]  ".to_string(),
        };
        assert!(done.is_done());
        assert!(done.json().is_none(), "[DONE] 一律不当 JSON");

        let padded = SseEvent {
            event: String::new(),
            data: " \t{\"a\":1}\n ".to_string(),
        };
        assert!(!padded.is_done());
        assert_eq!(padded.json().unwrap()["a"], 1);

        let bad = SseEvent {
            event: String::new(),
            data: "not-json".to_string(),
        };
        assert!(!bad.is_done());
        assert!(bad.json().is_none());

        let empty = SseEvent::default();
        assert!(!empty.is_done());
        assert!(empty.json().is_none());

        // [DONE] 大小写与附加文字都不算完成标记
        for raw in ["[done]", "[DONE] x", " [DONE]"] {
            let ev = SseEvent {
                event: String::new(),
                data: raw.to_string(),
            };
            assert_eq!(ev.is_done(), raw == " [DONE]", "{raw}");
        }
    }

    // ---- §4.370：parse_block 的 event 重复/顺序与空块、bare_error 嵌套数组与非错误多行、frame 无 event / 空 data、空 chunk 与脏换行 ----

    #[test]
    fn parse_block_event_lines_override_and_data_order_does_not_matter() {
        // 两行 event: 后者覆盖前者；data 行累加。
        let mut b = SseBuffer::new();
        b.push(b"event: first\nevent: second\ndata: one\ndata: two\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "second");
        assert_eq!(e.data, "one\ntwo");
        // data 行在 event 行之前或夹在中间都不影响：data 只按顺序拼接。
        let mut b = SseBuffer::new();
        b.push(b"data: x\nevent: first\nevent: second\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "second");
        assert_eq!(e.data, "x");
        // `data:` 后没有空格也收；多个字符的空格只去掉一个。
        let mut b = SseBuffer::new();
        b.push(b"data:x\ndata:  y\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "x\n y");
    }

    #[test]
    fn empty_block_comment_only_and_event_without_data_are_still_events() {
        // 空块 \n\n：交出默认事件（event 与 data 都为空），不是 None。
        let mut b = SseBuffer::new();
        b.push(b"\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "");
        assert!(b.is_empty());
        // 只有注释行的块：同样交出默认事件。
        let mut b = SseBuffer::new();
        b.push(b": just a comment\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "");
        // 只有 event: 没有 data:：event 有值、data 为空。
        let mut b = SseBuffer::new();
        b.push(b"event: ping\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "ping");
        assert_eq!(e.data, "");
        assert!(!e.is_done());
        assert!(e.json().is_none());
        // 空 data 行后接非空 data 行：不补前导换行（data 仍空时直接收）；非空之后空行补一个换行。
        let mut b = SseBuffer::new();
        b.push(b"data:\ndata: b\n\n");
        assert_eq!(b.next_event().unwrap().data, "b");
        let mut b = SseBuffer::new();
        b.push(b"data: a\ndata:\n\n");
        assert_eq!(b.next_event().unwrap().data, "a\n");
    }

    #[test]
    fn bare_error_nested_arrays_scalars_and_multiline_non_errors() {
        // 直接调 bare_error：嵌套数组虽只有一个元素，但元素本身是数组不是对象 → None。
        assert_eq!(bare_error("[[{\"error\":1}]]"), None);
        assert_eq!(bare_error("[1]"), None);
        assert_eq!(bare_error("[{\"error\":1}]\n[{\"error\":2}]"), None);
        // 带前后空白与空格的单元素 error 数组仍解包。
        assert_eq!(
            bare_error("  [ {\"type\":\"error\"} ]  "),
            Some("{\"type\":\"error\"}".to_string())
        );
        // 缓冲区里：嵌套数组保持旧行为（首行原样当 data）。
        let mut b = SseBuffer::new();
        b.push(b"[[{\"error\":1}]]\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "[[{\"error\":1}]]");
        assert!(e.json().is_some());
        // 两行裸错误对象拼起来不是合法 JSON：bare_error None，data 只取首行（旧行为）。
        let mut b = SseBuffer::new();
        b.push(b"{\"error\":1}\n{\"error\":2}\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "{\"error\":1}");
        // 多行裸非 JSON：首行当 data，与 §4.348 的旧行为一致。
        let mut b = SseBuffer::new();
        b.push(b"hello\nworld\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "hello");
        // 单元素数字数组：不是对象 → None，首行原样。
        let mut b = SseBuffer::new();
        b.push(b"[42]\n\n");
        assert_eq!(b.next_event().unwrap().data, "[42]");
    }

    #[test]
    fn frame_without_event_and_with_empty_or_trailing_newline_data_roundtrips() {
        // None：不写 event 行。
        assert_eq!(&frame(None, "hello")[..], b"data: hello\n\n");
        // event 但 data 为空串：仍写一行空 data:（冒号后一个空格）。
        assert_eq!(&frame(Some("e"), "")[..], b"event: e\ndata: \n\n");
        let mut b = SseBuffer::new();
        b.push(&frame(Some("e"), ""));
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "e");
        assert_eq!(e.data, "");
        // data 末尾换行：split 出空行 → 多一行空 data:。
        assert_eq!(&frame(None, "a\nb\n")[..], b"data: a\ndata: b\ndata: \n\n");
        // 无 event 帧解析回来的 event 为空。
        let mut b = SseBuffer::new();
        b.push(&frame(None, "x"));
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "x");
    }

    #[test]
    fn empty_chunks_dirty_carriage_returns_and_multiple_events_per_push() {
        // push 空 chunk 与空缓冲 next_event：什么都不变。
        let mut b = SseBuffer::new();
        b.push(b"");
        assert!(b.is_empty());
        assert!(b.next_event().is_none());
        // 一次 push 多个事件：逐个取出直到空，且再取为 None。
        b.push(b"data: 1\n\ndata: 2\n\ndata: 3\n\n");
        assert_eq!(b.next_event().unwrap().data, "1");
        assert_eq!(b.next_event().unwrap().data, "2");
        assert_eq!(b.next_event().unwrap().data, "3");
        assert!(b.next_event().is_none());
        assert!(b.is_empty());
        // \r\r\n\n：\n\n 处切开，块尾多个 \r 被 line 清理（trim_end_matches('\r')）。
        let mut b = SseBuffer::new();
        b.push(b"data: a\r\r\n\ndata: b\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "a");
        assert_eq!(b.next_event().unwrap().data, "b");
        // next_event 不理会 overflowed：超上限的缓冲照样先切出前面完整的事件。
        let mut b = SseBuffer::new();
        b.push(b"data: ok\n\n");
        b.push(&vec![b'x'; (1 << 20) + 1]);
        assert!(b.overflowed());
        assert_eq!(b.next_event().unwrap().data, "ok");
        assert!(b.overflowed(), "剩下的大缓冲不会因切事件被清掉");
    }

    // ---- §4.389：sse.rs 三个纯测试（无 event/data 字段的未知字段行落成裸行 data、非法 UTF-8 有损解码；bare_error 对非字符串 type / 非对象数组元素 / 空串与半截 JSON 的拒绝、SseEvent::json 标量与 Unicode 空白 [DONE]；起始分隔符与连续空块、仅 CR 的 take_rest、frame 含 CRLF 的 data 回收） ----

    #[test]
    fn parse_block_unknown_field_lines_become_bare_data_and_lossy_utf8() {
        // 只有 id:/retry: 这类未知字段行、没有 event:/data: 时：saw_field 仍为 false，
        // 首个非空裸行直接当 data（bare_error 拼接失败 → 保留首行旧行为）。
        let mut b = SseBuffer::new();
        b.push(b"id: 7\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "id: 7");
        assert!(e.json().is_none());

        // 未知字段行后跟裸错误对象：拼接文本不是 JSON，bare_error 拒绝，data 只取首行。
        let mut b = SseBuffer::new();
        b.push(b"retry: 5\n{\"error\":{\"code\":1}}\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "retry: 5");
        assert!(e.json().is_none());

        // 未知字段行与空白裸行：空白裸行不以 ':' 开头被跳过，首个未知字段行仍成 data。
        let mut b = SseBuffer::new();
        b.push(b"  \nid: 9\n  \n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "id: 9");

        // data: 行里的非法 UTF-8 字节经 lossy 解码成 U+FFFD，不 panic。
        let mut b = SseBuffer::new();
        b.push(b"data: \xff\xfe\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "\u{FFFD}\u{FFFD}");
        assert!(e.json().is_none());

        // 裸行非法 UTF-8：不是 JSON 错误对象；有损后首行原样当 data。
        let mut b = SseBuffer::new();
        b.push(b"\xff{not json}\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "\u{FFFD}{not json}");
        assert!(e.json().is_none());

        // 裸错误对象字符串值里的非法 UTF-8：lossy 后仍是合法 JSON，压成紧凑一行。
        let mut b = SseBuffer::new();
        b.push(b"{\"error\": \"\xff\"}\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "{\"error\":\"\u{FFFD}\"}");
        assert_eq!(e.json().unwrap()["error"], "\u{FFFD}");
    }

    #[test]
    fn bare_error_rejects_non_string_type_and_non_object_elements_and_json_scalars_parse() {
        // type 不是字符串（数字 / 数组 / 对象 / 布尔）且无 error 字段：不算错误对象。
        assert_eq!(bare_error("{\"type\": 7}"), None);
        assert_eq!(bare_error("{\"type\": [\"error\"]}"), None);
        assert_eq!(bare_error("{\"type\": {\"k\": \"error\"}}"), None);
        assert_eq!(bare_error("{\"type\": true}"), None);
        // type 带尾随空格 / 大小写变化：不是精确的小写 "error"。
        assert_eq!(bare_error("{\"type\": \"error \"}"), None);
        assert_eq!(bare_error("{\"type\": \" error\"}"), None);
        // type 非字符串但 error 非 null：仍算 carries_error，紧凑输出。
        assert_eq!(
            bare_error("{\"type\": 7, \"error\": 0}"),
            Some("{\"type\":7,\"error\":0}".to_string())
        );
        // 单元素数组里不是对象（布尔 / null / 字符串）或空串 / 半截 JSON：一律 None。
        assert_eq!(bare_error("[true]"), None);
        assert_eq!(bare_error("[null]"), None);
        assert_eq!(bare_error("[\"x\"]"), None);
        assert_eq!(bare_error("[{]"), None);
        assert_eq!(bare_error(""), None);
        assert_eq!(bare_error("   \n\t "), None);
        assert_eq!(bare_error("{"), None);
        // 空对象与空数组：既无 error 字段也无 type → None。
        assert_eq!(bare_error("{}"), None);
        assert_eq!(bare_error("[]"), None);

        // SseEvent::json：标量、空数组/空对象都是合法 JSON，返回 Some 原值。
        for raw in ["7", "\"x\"", "true", "false", "null", "[]", "{}"] {
            let ev = SseEvent {
                event: String::new(),
                data: raw.to_string(),
            };
            let want: serde_json::Value = serde_json::from_str(raw).unwrap();
            assert_eq!(ev.json().unwrap(), want, "{raw}");
            assert!(!ev.is_done(), "{raw}");
        }
        // is_done 用 Unicode 空白 trim：NBSP / 全角空格包住的 [DONE] 也算完成标记。
        for raw in ["\u{a0}[DONE]", "[DONE]\u{3000}", "\u{3000}[DONE]\u{a0}"] {
            let ev = SseEvent {
                event: String::new(),
                data: raw.to_string(),
            };
            assert!(ev.is_done(), "{raw}");
            assert!(ev.json().is_none(), "{raw}");
        }
    }

    #[test]
    fn separator_leading_back_to_back_empty_blocks_and_frame_carriage_return_data() {
        // 缓冲开头就是 \n\n：立刻交出一个默认空事件，再取为 None。
        let mut b = SseBuffer::new();
        b.push(b"\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "");
        assert!(b.is_empty());
        assert!(b.next_event().is_none());

        // 开头就是 \r\n\r\n：同样先出空事件，后面的事件不受影响。
        let mut b = SseBuffer::new();
        b.push(b"\r\n\r\ndata: a\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "a");
        assert!(b.next_event().is_none());

        // 连续四个换行：切成两个空事件，随后缓冲清空。
        let mut b = SseBuffer::new();
        b.push(b"\n\n\n\n");
        assert_eq!(b.next_event().unwrap().data, "");
        assert_eq!(b.next_event().unwrap().data, "");
        assert!(b.next_event().is_none());
        assert!(b.is_empty());

        // 仅 CR / CRLF 空白残留：take_rest 判全 ASCII 空白 → 清空并返回 None。
        let mut b = SseBuffer::new();
        b.push(b"\r");
        assert!(b.take_rest().is_none());
        assert!(b.is_empty());
        b.push(b"\r\n");
        assert!(b.take_rest().is_none());
        assert!(b.is_empty());

        // frame 只按 \n 切行：data 里的 \r 留在行尾，经缓冲区行尾清理后拼字回 \n。
        let f = frame(None, "a\r\nb");
        assert_eq!(&f[..], b"data: a\r\ndata: b\n\n");
        let mut b = SseBuffer::new();
        b.push(&f);
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "a\nb");

        // event 为空串的 frame 仍写 event: 行并以空 event 解析回来。
        let f = frame(Some(""), "x");
        assert_eq!(&f[..], b"event: \ndata: x\n\n");
        let mut b = SseBuffer::new();
        b.push(&f);
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "x");
    }

    // ---- §4.396：sse.rs 三个纯测试：find_separator 与 \n / CR 交叠的前导块、超限事件本身被 drain 后 overflowed 复位、take_rest 清掉超限缓冲；parse_block 无空格 event: / 空 event 值 / 空 data: 后的裸行 / data 后注释与未知行 / tab 开头；take_rest 空 event / 空 data / 注释加裸错误 / 非 ASCII 空白；bare_error 单元素数组成员序与转义、BOM 与尾随垃圾拒绝、无 error 的 type:error 数组解包；frame 空/纯换行 data 与含空格事件名、SseEvent 内部空白 ----

    #[test]
    fn separator_overlaps_leading_blank_lines_and_overlong_event_drain() {
        // \n\r\n\r\n：前面的 \n 不是分隔符的一部分，被 \r\n\r\n 留在上一个块里，
        // 只切出一个默认空事件，后面的事件照常。
        let mut b = SseBuffer::new();
        b.push(b"\n\r\n\r\ndata: a\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "a");
        assert!(b.next_event().is_none());
        assert!(b.is_empty());

        // \r\n\r\n\n：先按 \r\n\r\n 切（(0,4)），剩下的 \n 留在缓冲区里成为下一块的开头。
        let mut b = SseBuffer::new();
        b.push(b"\r\n\r\n\ndata: a\n\n");
        assert_eq!(b.next_event().unwrap().data, "");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "a");
        assert!(b.next_event().is_none());

        // \r\r\n\r\n：从第二个 \r 起匹配 \r\n\r\n（(1,5)），块体只有一个 \r，
        // 行尾清理后是空行，仍是默认空事件。
        let mut b = SseBuffer::new();
        b.push(b"\r\r\n\r\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "");
        assert!(b.is_empty());

        // 超限缓冲里的事件本身被 next_event 整块 drain 掉后，overflowed 复位。
        let mut b = SseBuffer::new();
        b.push(b"data: ");
        b.push(&vec![b'x'; 1 << 20]);
        b.push(b"\n\n");
        assert!(b.overflowed());
        let e = b.next_event().unwrap();
        assert_eq!(e.data.len(), 1 << 20);
        assert!(e.data.bytes().all(|c| c == b'x'));
        assert!(b.is_empty());
        assert!(!b.overflowed());

        // take_rest 同样会把超限缓冲整体取走并复位 overflowed；再取为空。
        let mut b = SseBuffer::new();
        b.push(&vec![b'y'; (1 << 20) + 1]);
        assert!(b.overflowed());
        let e = b.take_rest().unwrap();
        assert_eq!(e.data.len(), (1 << 20) + 1);
        assert!(e.data.bytes().all(|c| c == b'y'));
        assert!(b.is_empty());
        assert!(!b.overflowed());
        assert!(b.take_rest().is_none());
    }

    #[test]
    fn parse_block_empty_data_bare_lines_event_shapes_and_take_rest_non_ascii_edges() {
        // event: 后不跟空格也收；冒号只在字段前缀处切一次，值里的冒号保留。
        let mut b = SseBuffer::new();
        b.push(b"event:ping\ndata: v\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "ping");
        assert_eq!(e.data, "v");
        let mut b = SseBuffer::new();
        b.push(b"event: first:second\ndata: x\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "first:second");
        assert_eq!(e.data, "x");
        // event 值去两端空白但保留内部空格。
        let mut b = SseBuffer::new();
        b.push(b"event:  two words  \ndata: y\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "two words");
        assert_eq!(e.data, "y");
        // event: 只有空白 → 空 event；event: 空值单独成块仍交出一个事件。
        let mut b = SseBuffer::new();
        b.push(b"event:   \ndata: a\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "a");
        let mut b = SseBuffer::new();
        b.push(b"event:\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "");

        // data: 为空时，紧随的裸行因为 ev.data 还空被收进 data；saw_field 已为真，
        // 所以不走 bare_error 改写。
        let mut b = SseBuffer::new();
        b.push(b"data:\nfoo\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "foo");
        assert!(e.json().is_none());
        // data: 后只剥一个空格，tab 开头的值原样保留。
        let mut b = SseBuffer::new();
        b.push(b"data:\t x\n\n");
        assert_eq!(b.next_event().unwrap().data, "\t x");
        // data: 行之后的注释与未知字段行不改变 data。
        let mut b = SseBuffer::new();
        b.push(b"data: a\n: comment\nunknown\n\n");
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "");
        assert_eq!(e.data, "a");

        // take_rest：只有被 trim 成空值的 event: 字段 → 交不出事件但缓冲清空。
        let mut b = SseBuffer::new();
        b.push(b"event:   \n");
        assert!(b.take_rest().is_none());
        assert!(b.is_empty());
        // take_rest：只有空 data: 字段 → 同样清空返回 None。
        let mut b = SseBuffer::new();
        b.push(b"data:\n");
        assert!(b.take_rest().is_none());
        assert!(b.is_empty());
        // take_rest：注释行 + 无空行的裸错误对象 → 裸错误压成一行交出。
        let mut b = SseBuffer::new();
        b.push(b": comment\n{\"error\":{\"b\":2,\"a\":1}}");
        let e = b.take_rest().unwrap();
        assert_eq!(e.data, "{\"error\":{\"b\":2,\"a\":1}}");
        assert!(b.is_empty());
        // take_rest：非 ASCII 空白（NBSP）不算 is_ascii_whitespace，会走 parse_block，
        // Unicode trim 后没有裸行 → None，但缓冲照样被取空。
        let mut b = SseBuffer::new();
        b.push("\u{a0}\n".as_bytes());
        assert!(b.take_rest().is_none());
        assert!(b.is_empty());
    }

    #[test]
    fn bare_error_array_member_order_escapes_bom_and_frame_newline_edges() {
        // 单元素数组解包：成员顺序保留，嵌套数组与字符串里的换行转义经重序列化归一。
        assert_eq!(
            bare_error(r#"[{"z": 1, "error": {"msg": "line1\nline2"}, "a": [true, null]}]"#),
            Some(r#"{"z":1,"error":{"msg":"line1\nline2"},"a":[true,null]}"#.to_string())
        );
        // 对象里的引号与换行重新转义成紧凑 JSON。
        assert_eq!(
            bare_error(r#"{ "error": { "quote": "\"hi\"", "line": "a\nb" } }"#),
            Some(r#"{"error":{"quote":"\"hi\"","line":"a\nb"}}"#.to_string())
        );
        // 数组里只有 type:"error" 没有 error 字段（error:null）：解包后仍算错误对象。
        assert_eq!(
            bare_error(r#"[ {"type": "error", "error": null} ]"#),
            Some(r#"{"type":"error","error":null}"#.to_string())
        );
        // 尾随垃圾让 JSON 解析失败；单元素数字数组不是对象；BOM 开头的对象不以 '{' 起。
        assert_eq!(bare_error(r#"{"error":1} trailing"#), None);
        assert_eq!(bare_error(r#"[{"error":1}] trailing"#), None);
        assert_eq!(bare_error("[1.0]"), None);
        assert_eq!(bare_error("\u{feff}{\"error\":1}"), None);

        // 缓冲区里的 BOM 裸行不当错误对象：原样首行作 data，json 解析失败。
        let mut b = SseBuffer::new();
        b.push("\u{feff}{\"error\":1}\n\n".as_bytes());
        let e = b.next_event().unwrap();
        assert_eq!(e.data, "\u{feff}{\"error\":1}");
        assert!(e.json().is_none());

        // frame：空 data 与纯换行 data 的每一行都写出一个空 data: 行。
        assert_eq!(&frame(None, "")[..], b"data: \n\n");
        assert_eq!(&frame(None, "\n")[..], b"data: \ndata: \n\n");
        assert_eq!(&frame(Some("e"), "\n")[..], b"event: e\ndata: \ndata: \n\n");
        assert_eq!(&frame(None, "\n\n")[..], b"data: \ndata: \ndata: \n\n");
        let mut b = SseBuffer::new();
        b.push(&frame(None, "\n"));
        assert_eq!(b.next_event().unwrap().data, "");
        // 事件名里的空格不被去掉，解析回来仍是同一个名字。
        assert_eq!(&frame(Some("a b"), "x")[..], b"event: a b\ndata: x\n\n");
        let mut b = SseBuffer::new();
        b.push(&frame(Some("a b"), "x"));
        let e = b.next_event().unwrap();
        assert_eq!(e.event, "a b");
        assert_eq!(e.data, "x");

        // [DONE] 内部夹空白不算完成标记；前后带换行的精确 [DONE] 才算。
        let spaced = SseEvent {
            event: String::new(),
            data: "[DO NE]".to_string(),
        };
        assert!(!spaced.is_done());
        assert!(spaced.json().is_none());
        let wrapped = SseEvent {
            event: String::new(),
            data: "\n[DONE]\r\n".to_string(),
        };
        assert!(wrapped.is_done());
        assert!(wrapped.json().is_none());
    }

    // ---- §4.408：sse.rs 三个纯测试：find_separator 直接返回偏移与 \n/\r\n 交叠优先；parse_block 直接字段/CR 行尾/裸行/有损 UTF-8 与 BOM；parse_block 裸错误压缩的 saw_field 门与 error 非空判定 ----

    #[test]
    fn find_separator_direct_offsets_and_overlap_precedence_edges() {
        for buf in [
            &b""[..],
            b"a",
            b"\n",
            b"\r",
            b"\r\n",
            b"a\r\nb",
            b"a\nb",
            b"\n\r",
            b"\r\r\n\r",
            b"\r\n\rx",
            b"a\r\n\r",
        ] {
            assert_eq!(find_separator(buf), None, "{buf:?}");
        }
        assert_eq!(find_separator(b"\n\n"), Some((0, 2)));
        assert_eq!(find_separator(b"a\n\nb"), Some((1, 3)));
        assert_eq!(find_separator(b"\n\n\n"), Some((0, 2)));
        assert_eq!(find_separator(b"abc\n\n"), Some((3, 5)));
        assert_eq!(find_separator(b"a\r\n\nb"), Some((2, 4)));

        assert_eq!(find_separator(b"\r\n\r\n"), Some((0, 4)));
        assert_eq!(find_separator(b"x\r\n\r\ny"), Some((1, 5)));
        assert_eq!(find_separator(b"\r\r\n\r\n"), Some((1, 5)));

        assert_eq!(find_separator(b"\n\n\r\n\r\n"), Some((0, 2)));
        assert_eq!(find_separator(b"a\n\r\n\r\n"), Some((2, 6)));
        assert_eq!(find_separator(b"\r\n\r\n\n\n"), Some((0, 4)));
        assert_eq!(find_separator(&vec![b'z'; 4096]), None);
        let mut big = vec![b'a'; 4095];
        big.extend_from_slice(b"\n\nrest");
        assert_eq!(find_separator(&big), Some((4095, 4097)));
    }

    #[test]
    fn parse_block_direct_fields_cr_bare_lines_and_utf8_edges() {
        let empty = parse_block(b"");
        assert_eq!((empty.event.as_str(), empty.data.as_str()), ("", ""));
        assert!(empty.json().is_none());
        assert!(!empty.is_done());

        assert_eq!(parse_block(b"data: hello").data, "hello");
        assert_eq!(parse_block(b"data: a\ndata: b").data, "a\nb");
        assert_eq!(parse_block(b"data:  x").data, " x");
        assert_eq!(parse_block(b"data:\tx").data, "\tx");
        assert_eq!(parse_block(b"data:x").data, "x");
        assert_eq!(parse_block(b"data:").data, "");
        assert_eq!(parse_block(b"data: a\ndata:\ndata: b").data, "a\n\nb");
        assert_eq!(parse_block(b"data: a\n\ndata: b").data, "a\nb");

        assert_eq!(parse_block(b"event: ping ").event, "ping");
        assert_eq!(parse_block(b"event:\tping\t").event, "ping");
        assert_eq!(parse_block(b"event:").event, "");
        assert_eq!(parse_block(b"event:   ").event, "");
        assert_eq!(parse_block(b"event: a b ").event, "a b");
        let both = parse_block(b"event: first\nevent: second\ndata: y");
        assert_eq!((both.event.as_str(), both.data.as_str()), ("second", "y"));

        let crlf = parse_block(b"event: e\r\ndata: a\r\ndata: b\r\n");
        assert_eq!((crlf.event.as_str(), crlf.data.as_str()), ("e", "a\nb"));
        assert_eq!(parse_block(b"data: a\r\r\n").data, "a");
        assert_eq!(parse_block(b"data: a\rb").data, "a\rb");
        assert_eq!(parse_block(b"data: a\r").data, "a");

        assert_eq!(parse_block(b": c").data, "");
        assert_eq!(parse_block(b":c\n: d").data, "");
        assert_eq!(parse_block(b": c\ndata: x").data, "x");

        assert_eq!(parse_block(b"hello").data, "hello");
        assert_eq!(parse_block(b"  hello  ").data, "  hello  ");
        assert_eq!(parse_block(b"{\"a\":1}").data, "{\"a\":1}");
        assert_eq!(parse_block(b"  : x").data, "  : x");
        assert_eq!(parse_block(b"abc\ndef").data, "abc");
        assert_eq!(parse_block(b"abc\n: comment\ndata: d").data, "abc\nd");

        assert_eq!(parse_block("data: 中".as_bytes()).data, "中");
        assert_eq!(parse_block(b"data: \xff\xfe").data, "\u{FFFD}\u{FFFD}");
        assert_eq!(parse_block(b"\xff{not json}").data, "\u{FFFD}{not json}");
        assert_eq!(
            parse_block("\u{feff}data: x".as_bytes()).data,
            "\u{feff}data: x"
        );

        let ev_bare = parse_block(b"event: ping\nhello");
        assert_eq!(
            (ev_bare.event.as_str(), ev_bare.data.as_str()),
            ("ping", "hello")
        );
    }

    #[test]
    fn parse_block_direct_bare_error_collapse_guards_and_saw_field_edges() {
        assert_eq!(
            parse_block(b"{\"error\":{\"code\":1}}").data,
            "{\"error\":{\"code\":1}}"
        );
        assert_eq!(
            parse_block(b"{\n  \"error\": {\n    \"code\": 1\n  }\n}").data,
            "{\"error\":{\"code\":1}}"
        );
        assert_eq!(
            parse_block(b"[\n {\"type\": \"error\"}\n]").data,
            "{\"type\":\"error\"}"
        );
        assert_eq!(
            parse_block(b"{\"type\":\"error\",\"error\":null}").data,
            "{\"type\":\"error\",\"error\":null}"
        );
        assert_eq!(parse_block(b"{\"error\":0}").data, "{\"error\":0}");
        assert_eq!(parse_block(b"{\"error\":\"\"}").data, "{\"error\":\"\"}");

        assert_eq!(parse_block(b"{\"a\":1}").data, "{\"a\":1}");
        assert_eq!(parse_block(b"{\n \"a\": 1\n}").data, "{");
        assert_eq!(parse_block(b"[1]").data, "[1]");
        assert_eq!(
            parse_block(b"[{\"error\":1},{\"error\":2}]").data,
            "[{\"error\":1},{\"error\":2}]"
        );
        assert_eq!(parse_block(b"{\n \"error\": null\n}").data, "{");

        let with_event = parse_block(b"event: x\n{ \"error\" : 1 }");
        assert_eq!(with_event.event, "x");
        assert_eq!(with_event.data, "{ \"error\" : 1 }");
        assert_eq!(parse_block(b"data: y\n{\"error\":1}").data, "y");
        assert_eq!(
            parse_block(b"{\"error\":1}\ndata: y").data,
            "{\"error\":1}\ny"
        );
        let err_then_event = parse_block(b"{\"error\":1}\nevent: x");
        assert_eq!(err_then_event.event, "x");
        assert_eq!(err_then_event.data, "{\"error\":1}");
        assert_eq!(parse_block(b"line1\nline2").data, "line1");
    }
}
