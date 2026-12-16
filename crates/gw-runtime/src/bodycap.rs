//! 按「单请求字节上限」重发：把过大的历史图像换成一行说明，让会话能继续。
//!
//! 上游语义来自 magpie `internal/gateway/body_cap.go`（pin `7eb2342`）。
//!
//! 场景：Codex 每一轮都会把整段对话（含截图 base64）重发一遍。一旦突破厂商的
//! 单请求字节上限（Command Code 32 MB、Anthropic `request_too_large`、
//! DeepSeek 413…），之后每一轮都会被同一个上限拒绝——压缩也不行（压缩请求本身
//! 也超限），会话彻底走不动。
//!
//! 处理办法：把**历史消息**里最老的图像整块换成一行中性说明
//! （[`IMAGE_LEFT_OUT`]），只动图像本身，其余字节一个不变；最新一条用户消息里
//! 的图像、所有文本与工具输出全部保留。拟合目标不是刚好卡在上限，而是上限的
//! 3/4（[`cap_room`]），给后面几轮的增长留出空间，免得每轮都触发一次重发。
//!
//! 所有函数都是纯逻辑或显式传参，便于 `cargo test` 直接对拍；进程级上限记忆
//! 放在 [`BodyCaps`]。

use std::collections::HashMap;
use std::sync::OnceLock;

use parking_lot::Mutex;
use regex::Regex;
use serde_json::Value;

/// 小于 4 MiB 的请求即使被 HTML 页拒绝，也不当成「太大」——小请求撞页是反代
/// 自己的故障，重发只会更糟。
pub const PAGE_CAP_LEAST: usize = 4 << 20;

/// 历史图像被剔除后写回的说明文字（中性措辞，不提网关也不提厂商）。
pub const IMAGE_LEFT_OUT: &str =
    "[An earlier image was left out here to keep this request under its size limit.]";

/// 太小的图像不理会（链接、占位符都不会有 1 KiB）。
pub const IMAGE_LEAST: usize = 1 << 10;

/// 图像扫描的最大递归深度。
pub const MAX_DEPTH: usize = 6;

/// 拒绝后最多再试几轮。
pub const REFIT_ROUNDS: usize = 3;

/// Codex 的上下文压缩提示词开头。整条用户消息就等于它时，不算「用户自己写的」
/// 那一轮，因此不该被当成最新用户消息去保护它的图像。
///
/// 上游是整串比较；这里取开头一句做前缀比较（结论一致，且不依赖完整原文）。
pub const CODEX_COMPACT_PROMPT: &str = "You are performing a CONTEXT CHECKPOINT COMPACTION.";

/// 拟合目标：上限的 3/4（整数先除后乘，与上游 `n/4*3` 一致）。
pub fn cap_room(n: usize) -> usize {
    n / 4 * 3
}

/// 触发阈值：请求到上限的 9/10 才动手（与上游 `n/10*9` 一致）。
pub fn cap_near(n: usize) -> usize {
    n / 10 * 9
}

/// 报文里的形态。决定历史数组叫 `messages` / `input` / `contents`，以及图像
/// part 的形状。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Chat,
    Responses,
    Anthropic,
    Gemini,
}

impl Shape {
    /// 历史数组的字段名。
    pub fn history_key(self) -> &'static str {
        match self {
            Shape::Responses => "input",
            Shape::Gemini => "contents",
            _ => "messages",
        }
    }

    /// 单条消息里「内容」的字段名。
    fn content_key(self) -> &'static str {
        match self {
            Shape::Gemini => "parts",
            _ => "content",
        }
    }
}

fn body_cap_words() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)request[ _](body|entity|payload)( size)?( is| was)? (too large|too big|over|larger than|exceeds?|exceeded)|request body is [\d.]+ ?[kmg]i?b|payload too large|entity too large|request_too_large|(body|request|payload) (size )?(exceeds?|exceeded|is over|is larger than) (the )?(max|limit|\d)|length limit exceeded|maximum allowed number of bytes|limit for one request|(max(imum)?|request) (request |body )*size (limit )?(exceeded|of)",
        )
        .expect("body cap 词表正则必须合法")
    })
}

fn cap_sizes() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(\d+(?:\.\d+)?)\s*(bytes|b|kb|kib|mb|mib|gb|gib)\b")
            .expect("上限数字正则必须合法")
    })
}

/// 这个拒绝是不是「请求体太大」。
///
/// - `status < 400`（成功）、`401`/`403`（鉴权）、`429`（限流）一律不算；
/// - `too_long` 是「模型上下文窗口满」，与字节上限是两码事，由调用方判定后传入；
/// - 否则 `413` 一定算，其余状态码看报文里有没有 [`body_cap_words`] 的措辞。
pub fn byte_cap_refusal(status: u16, err_body: &[u8], too_long: bool) -> bool {
    if status < 400 || status == 401 || status == 403 || status == 429 {
        return false;
    }
    if too_long {
        return false;
    }
    let words = String::from_utf8_lossy(err_body);
    status == 413 || body_cap_words().is_match(&words)
}

/// 上游（或它前面的反代）是不是用一张 HTML 页面拒绝了这个大请求。
///
/// 事故：某 OpenAI 兼容 DeepSeek 反代对 8.2 MB 的一轮直接回 nginx 502 页，
/// Claude Code 连重发 9 次。空 body 不算——上游掉线时对大请求也回空，当成
/// 「太大」会让 Codex 去压缩一个根本没超限的会话。
pub fn page_over_size(status: u16, err_body: &[u8], sent: usize) -> bool {
    if sent < PAGE_CAP_LEAST {
        return false;
    }
    if !matches!(status, 413 | 500 | 502 | 503 | 504 | 520..=524) {
        return false;
    }
    looks_like_web_page(err_body)
}

fn looks_like_web_page(body: &[u8]) -> bool {
    if body.is_empty() {
        return false;
    }
    let text = String::from_utf8_lossy(body);
    let head = text.trim_start().to_ascii_lowercase();
    head.starts_with("<!doctype") || head.starts_with("<html") || head.contains("<html")
}

/// 从拒绝报文里读出「上限是多少字节」。
///
/// 只认比 `sent` 小、且不小于 1 KiB 的数字（报文里常把 body 自身大小也写出来）。
/// 1 MB 按 2^20 计：`32 MB (33554432 bytes)` 就是这么算的。返回 0 表示报文没写。
pub fn stated_cap(err_body: &[u8], sent: usize) -> usize {
    let text = String::from_utf8_lossy(err_body);
    let mut best = 0usize;
    for caps in cap_sizes().captures_iter(&text) {
        let Some(num) = caps.get(1) else { continue };
        let Ok(f) = num.as_str().parse::<f64>() else {
            continue;
        };
        if !f.is_finite() || f <= 0.0 {
            continue;
        }
        let unit = match caps
            .get(2)
            .map(|m| m.as_str().to_ascii_lowercase())
            .unwrap_or_default()
            .as_str()
        {
            "bytes" | "b" => 1usize,
            "kb" | "kib" => 1 << 10,
            "mb" | "mib" => 1 << 20,
            "gb" | "gib" => 1 << 30,
            _ => continue,
        };
        let n = (f * unit as f64) as usize;
        if n < (1 << 10) || n >= sent {
            continue;
        }
        if best == 0 || n < best {
            best = n;
        }
    }
    best
}

/// 进程内的「这个上游一次最多吃多少字节」记忆。保留更小的值：上限不会自己变大，
/// 变大的那次通常是报文里带了别的数字。
#[derive(Debug, Default)]
pub struct BodyCaps {
    inner: Mutex<HashMap<String, usize>>,
}

impl BodyCaps {
    /// 已知上限；0 表示还不知道。
    pub fn of(&self, id: &str) -> usize {
        *self.inner.lock().get(id).unwrap_or(&0)
    }

    /// 记下上限，返回当前生效值（保留更小的那个）。
    pub fn learn(&self, id: &str, n: usize) -> usize {
        let mut g = self.inner.lock();
        let old = *g.get(id).unwrap_or(&0);
        if old > 0 && old <= n {
            return old;
        }
        g.insert(id.to_string(), n);
        n
    }
}

/// 人读的 MB 文本（`8.2 MB`），只用在上限报错的措辞里。
pub fn mb(n: usize) -> String {
    let m = n as f64 / (1024.0 * 1024.0);
    if m >= 10.0 {
        format!("{m:.0} MB")
    } else {
        format!("{m:.1} MB")
    }
}

// ---------------------------------------------------------------------------
// 图像剔除：只改图像本身，其余字节一个不动
// ---------------------------------------------------------------------------

/// 一张可剔除的历史图像在 body 里的字节区间，以及替换后写进去的内容。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapImage {
    pub at: usize,
    pub end: usize,
    pub with: String,
}

/// 这个 part 是图像吗？是的话返回替换用的紧凑 JSON。
///
/// 输出与上游一致：文本部分先按 JSON 字符串转义（带引号），再拼成 part 对象。
pub fn image_replacement(shape: Shape, part: &Value, said: &str) -> Option<String> {
    let text = serde_json::to_string(said).unwrap_or_else(|_| "\"\"".to_string());
    let kind = part.get("type").and_then(Value::as_str).unwrap_or("");
    match shape {
        Shape::Responses if kind == "input_image" => {
            Some(format!("{{\"type\":\"input_text\",\"text\":{text}}}"))
        }
        Shape::Chat if kind == "image_url" || kind == "input_image" => {
            Some(format!("{{\"type\":\"text\",\"text\":{text}}}"))
        }
        Shape::Anthropic if kind == "image" => {
            Some(format!("{{\"type\":\"text\",\"text\":{text}}}"))
        }
        Shape::Gemini => {
            for key in ["inlineData", "inline_data"] {
                let Some(d) = part.get(key).and_then(Value::as_object) else {
                    continue;
                };
                let mime = d
                    .get("mimeType")
                    .or_else(|| d.get("mime_type"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if mime.starts_with("image/") {
                    return Some(format!("{{\"text\":{text}}}"));
                }
            }
            None
        }
        _ => None,
    }
}

/// 历史里的全部图像（最老在前）。`all` 为真时连最新一条用户消息里的图像也算。
pub fn collect_images(
    shape: Shape,
    body: &[u8],
    least: usize,
    all: bool,
    said: &str,
) -> Vec<CapImage> {
    let Some((open, end)) = history_region(shape, body) else {
        return Vec::new();
    };
    let items = arr_items(body, open, end);
    let keep = if all {
        None
    } else {
        latest_user_index(shape, body, &items)
    };
    let mut out = Vec::new();
    for (i, sp) in items.iter().enumerate() {
        if Some(i) == keep {
            continue;
        }
        walk_images(shape, body, *sp, 0, said, least, &mut out);
    }
    out
}

/// 有多少张可以剔除的历史图像。
pub fn count_images(shape: Shape, body: &[u8]) -> usize {
    collect_images(shape, body, IMAGE_LEAST, false, IMAGE_LEFT_OUT).len()
}

/// 把 `body` 压到 `most` 字节以下：从最老的图像开始整块替换。
///
/// 返回 `(新字节, 剔除张数, 是否成功)`。压不下来（图像不够多）时原样返回、`ok`
/// 为假——调用方据此决定是继续重发还是直接报错。
pub fn without_old_images(shape: Shape, body: &[u8], most: usize) -> (Vec<u8>, usize, bool) {
    without_images(shape, body, most, false)
}

/// 同 [`without_old_images`]，但 `all` 为真时连**最新一条用户消息**里的图像也剔。
///
/// 压缩请求（把整段对话缩成文字摘要）用它：截图对摘要没有信息增益，却最容易
/// 撑爆单请求上限。
pub fn without_images(shape: Shape, body: &[u8], most: usize, all: bool) -> (Vec<u8>, usize, bool) {
    if body.len() <= most {
        return (body.to_vec(), 0, true);
    }
    let imgs = collect_images(shape, body, IMAGE_LEAST, all, IMAGE_LEFT_OUT);
    let mut need = body.len() - most;
    let mut n = 0;
    while n < imgs.len() && need > 0 {
        let im = &imgs[n];
        need = need.saturating_sub((im.end - im.at).saturating_sub(im.with.len()));
        n += 1;
    }
    if need > 0 {
        return (body.to_vec(), 0, false);
    }
    let mut out: Vec<u8> = Vec::with_capacity(body.len());
    let mut last = 0usize;
    for im in &imgs[..n] {
        out.extend_from_slice(&body[last..im.at]);
        out.extend_from_slice(im.with.as_bytes());
        last = im.end;
    }
    out.extend_from_slice(&body[last..]);
    (out, n, true)
}

/// 最新一条「用户自己写的」消息的下标；没有则 `None`。
///
/// 只有工具结果的 user 消息不算（那是工具回灌）；整条就等于 Codex 压缩提示词的
/// 也不算（那是压缩请求）。
fn latest_user_index(shape: Shape, body: &[u8], items: &[Span]) -> Option<usize> {
    for i in (0..items.len()).rev() {
        let sp = items[i];
        let Ok(v) = serde_json::from_slice::<Value>(&body[sp.start..sp.end]) else {
            continue;
        };
        if user_owned(shape, &v) {
            return Some(i);
        }
    }
    None
}

fn user_owned(shape: Shape, msg: &Value) -> bool {
    if msg.get("role").and_then(Value::as_str) != Some("user") {
        return false;
    }
    if shape == Shape::Responses {
        if let Some(t) = msg.get("type").and_then(Value::as_str) {
            if t != "message" {
                return false;
            }
        }
    }
    let mut said = String::new();
    let own = match msg.get(shape.content_key()) {
        None => true,
        Some(Value::Array(parts)) => {
            let mut own = false;
            for p in parts {
                if p.get("type").and_then(Value::as_str) == Some("tool_result")
                    || p.get("functionResponse").is_some()
                    || p.get("function_response").is_some()
                {
                    continue;
                }
                own = true;
                if let Some(t) = p.get("text").and_then(Value::as_str) {
                    said.push_str(t);
                }
            }
            own
        }
        Some(other) => {
            if let Some(t) = other.as_str() {
                said.push_str(t);
            }
            true
        }
    };
    own && !said.trim().starts_with(CODEX_COMPACT_PROMPT)
}

fn walk_images(
    shape: Shape,
    body: &[u8],
    sp: Span,
    depth: usize,
    said: &str,
    least: usize,
    out: &mut Vec<CapImage>,
) {
    if depth > MAX_DEPTH || sp.end <= sp.start || sp.end > body.len() {
        return;
    }
    let raw = &body[sp.start..sp.end];
    let open = raw[0];
    if open != b'{' && open != b'[' {
        return;
    }
    if open == b'{' && looks_like_image_object(raw) {
        if let Ok(v) = serde_json::from_slice::<Value>(raw) {
            if let Some(with) = image_replacement(shape, &v, said) {
                if raw.len() >= least && sp.start > 0 {
                    out.push(CapImage {
                        at: sp.start,
                        end: sp.end,
                        with,
                    });
                }
                // 命中图像就不再往下走（里面的 base64 不该再被当成候选）。
                return;
            }
        }
    }
    for child in if open == b'{' {
        obj_members(body, sp.start, sp.end)
            .into_iter()
            .map(|(_, s)| s)
            .collect::<Vec<_>>()
    } else {
        arr_items(body, sp.start, sp.end)
    } {
        walk_images(shape, body, child, depth + 1, said, least, out);
    }
}

/// 便宜的预筛：原文里根本没有 image 相关字段就不必解析。
fn looks_like_image_object(raw: &[u8]) -> bool {
    // §4.245：以前是逐字节 windows 扫描；换成只在最稀有字节处比对的
    // `bodyhas::has`，答案逐字节相同。
    crate::bodyhas::has(raw, b"image")
        || crate::bodyhas::has(raw, b"inlineData")
        || crate::bodyhas::has(raw, b"inline_data")
}

// ---------------------------------------------------------------------------
// 最小 JSON 扫描器：只为了拿到每个值的原始字节区间
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Span {
    start: usize,
    end: usize,
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\n' | b'\r') {
        i += 1;
    }
    i
}

fn scan_string(b: &[u8], i: usize) -> Option<usize> {
    if b.get(i) != Some(&b'"') {
        return None;
    }
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            b'"' => return Some(j + 1),
            _ => j += 1,
        }
    }
    None
}

fn scan_value(b: &[u8], i: usize) -> Option<usize> {
    let i = skip_ws(b, i);
    match *b.get(i)? {
        b'"' => scan_string(b, i),
        b'{' | b'[' => {
            let open = b[i];
            let close = if open == b'{' { b'}' } else { b']' };
            let mut depth = 0usize;
            let mut j = i;
            while j < b.len() {
                match b[j] {
                    b'"' => {
                        j = scan_string(b, j)?;
                        continue;
                    }
                    c if c == b'{' || c == b'[' => depth += 1,
                    c if c == b'}' || c == b']' => {
                        if c != close && depth == 1 {
                            return None;
                        }
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            return Some(j + 1);
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            None
        }
        _ => {
            let mut j = i;
            while j < b.len() && !matches!(b[j], b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r')
            {
                j += 1;
            }
            if j == i {
                None
            } else {
                Some(j)
            }
        }
    }
}

fn arr_items(b: &[u8], open: usize, end: usize) -> Vec<Span> {
    let mut out = Vec::new();
    let mut i = open + 1;
    loop {
        i = skip_ws(b, i);
        if i >= end || b[i] == b']' {
            break;
        }
        let Some(ve) = scan_value(b, i) else { break };
        out.push(Span { start: i, end: ve });
        i = skip_ws(b, ve);
        if b.get(i) == Some(&b',') {
            i += 1;
        } else {
            break;
        }
    }
    out
}

fn obj_members(b: &[u8], open: usize, end: usize) -> Vec<(String, Span)> {
    let mut out = Vec::new();
    let mut i = open + 1;
    loop {
        i = skip_ws(b, i);
        if i >= end || b[i] == b'}' {
            break;
        }
        let Some(ke) = scan_string(b, i) else { break };
        let key = serde_json::from_slice::<String>(&b[i..ke]).unwrap_or_default();
        i = skip_ws(b, ke);
        if b.get(i) != Some(&b':') {
            break;
        }
        let vs = skip_ws(b, i + 1);
        let Some(ve) = scan_value(b, vs) else { break };
        out.push((key, Span { start: vs, end: ve }));
        i = skip_ws(b, ve);
        if b.get(i) == Some(&b',') {
            i += 1;
        } else {
            break;
        }
    }
    out
}

/// 历史数组在 body 里的位置：`(左括号下标, 右括号下标 + 1)`。
fn history_region(shape: Shape, body: &[u8]) -> Option<(usize, usize)> {
    let start = skip_ws(body, 0);
    if body.get(start) != Some(&b'{') {
        return None;
    }
    let end = scan_value(body, start)?;
    for (key, sp) in obj_members(body, start, end) {
        if key == shape.history_key() && body.get(sp.start) == Some(&b'[') {
            return Some((sp.start, sp.end));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn chat_body() -> Vec<u8> {
        let pad = "A".repeat(2048);
        serde_json::to_vec(&json!({
            "model": "gpt-x",
            "messages": [
                {"role": "system", "content": "sys"},
                {"role": "user", "content": [
                    {"type": "text", "text": "look"},
                    {"type": "image_url", "image_url": {"url": pad}}
                ]},
                {"role": "assistant", "content": "ok"},
                {"role": "user", "content": [
                    {"type": "text", "text": "and now?"},
                    {"type": "image_url", "image_url": {"url": pad}}
                ]}
            ]
        }))
        .expect("序列化")
    }

    #[test]
    fn cap_room_and_cap_near_use_integer_math() {
        assert_eq!(cap_room(1023), 765);
        assert_eq!(cap_room(4 << 20), 3 << 20);
        assert_eq!(cap_near(1000), 900);
        assert_eq!(cap_near(4096), 3681);
    }

    #[test]
    fn stated_cap_picks_smallest_plausible_limit() {
        let body =
            b"(HTTP 413) request body is 41943040 bytes, over the 33554432 bytes (32 MB) limit";
        // 40 MB 的请求，报文里既写了 body 自身（40 MB）也写了上限（32 MB）
        assert_eq!(stated_cap(body, 40 << 20), 32 << 20);
        // 没有数字
        assert_eq!(stated_cap(b"payload too large", 40 << 20), 0);
        // 数字比 sent 还大 → 不是上限
        assert_eq!(stated_cap(b"limit 64 MB", 8 << 20), 0);
        // 太小的数字（几百字节）→ 不是上限
        assert_eq!(stated_cap(b"limit 512 bytes", 8 << 20), 0);
    }

    #[test]
    fn byte_cap_refusal_rules() {
        assert!(byte_cap_refusal(413, b"", false));
        assert!(byte_cap_refusal(400, b"Request body is too large", false));
        assert!(byte_cap_refusal(400, b"payload too large", false));
        assert!(byte_cap_refusal(
            422,
            b"{\"error\":\"request_too_large\"}",
            false
        ));
        // 鉴权 / 限流 / 成功都不算
        assert!(!byte_cap_refusal(401, b"request entity too large", false));
        assert!(!byte_cap_refusal(403, b"payload too large", false));
        assert!(!byte_cap_refusal(429, b"payload too large", false));
        assert!(!byte_cap_refusal(200, b"payload too large", false));
        // 模型上下文窗口满 ≠ 字节上限
        assert!(!byte_cap_refusal(413, b"payload too large", true));
    }

    #[test]
    fn page_over_size_needs_web_page_and_big_body() {
        let html = b"<html><head><title>502 Bad Gateway</title></head><body>nginx</body></html>";
        assert!(page_over_size(502, html, 8 << 20));
        assert!(page_over_size(413, html, 8 << 20));
        // 小请求撞页是反代自己的故障
        assert!(!page_over_size(502, html, 1 << 20));
        // 空 body 不说大小，不能当成「太大」
        assert!(!page_over_size(502, b"", 8 << 20));
        // 状态码不在名单里
        assert!(!page_over_size(400, html, 8 << 20));
        // 不是网页
        assert!(!page_over_size(
            502,
            b"{\"error\":\"bad gateway\"}",
            8 << 20
        ));
    }

    #[test]
    fn body_caps_keep_the_smaller_learned_limit() {
        let caps = BodyCaps::default();
        assert_eq!(caps.of("g1"), 0);
        assert_eq!(caps.learn("g1", 32 << 20), 32 << 20);
        assert_eq!(caps.learn("g1", 64 << 20), 32 << 20);
        assert_eq!(caps.learn("g1", 8 << 20), 8 << 20);
        assert_eq!(caps.of("g1"), 8 << 20);
        assert_eq!(caps.of("g2"), 0);
    }

    #[test]
    fn image_replacement_matches_each_wire_shape() {
        let said = "left out";
        let chat = json!({"type": "image_url", "image_url": {"url": "data:..."}});
        assert_eq!(
            image_replacement(Shape::Chat, &chat, said).as_deref(),
            Some("{\"type\":\"text\",\"text\":\"left out\"}")
        );
        let chat_in = json!({"type": "input_image", "image_url": "data:..."});
        assert_eq!(
            image_replacement(Shape::Chat, &chat_in, said).as_deref(),
            Some("{\"type\":\"text\",\"text\":\"left out\"}")
        );
        let resp = json!({"type": "input_image", "image_url": "data:..."});
        assert_eq!(
            image_replacement(Shape::Responses, &resp, said).as_deref(),
            Some("{\"type\":\"input_text\",\"text\":\"left out\"}")
        );
        let anth = json!({"type": "image", "source": {"type": "base64"}});
        assert_eq!(
            image_replacement(Shape::Anthropic, &anth, said).as_deref(),
            Some("{\"type\":\"text\",\"text\":\"left out\"}")
        );
        let gem = json!({"inlineData": {"mimeType": "image/png", "data": "..."}});
        assert_eq!(
            image_replacement(Shape::Gemini, &gem, said).as_deref(),
            Some("{\"text\":\"left out\"}")
        );
        // 非图像
        let text = json!({"type": "text", "text": "hi"});
        assert!(image_replacement(Shape::Chat, &text, said).is_none());
        // Gemini 里 inlineData 不是图像 mime
        let pdf = json!({"inlineData": {"mimeType": "application/pdf", "data": "..."}});
        assert!(image_replacement(Shape::Gemini, &pdf, said).is_none());
    }

    #[test]
    fn latest_user_message_images_are_kept() {
        let body = chat_body();
        let imgs = collect_images(Shape::Chat, &body, IMAGE_LEAST, false, IMAGE_LEFT_OUT);
        assert_eq!(imgs.len(), 1, "只该剔最老那条用户消息里的图");
        // 最新一条用户消息里的图仍然在
        assert_eq!(count_images(Shape::Chat, &body), 1);
        let all = collect_images(Shape::Chat, &body, IMAGE_LEAST, true, IMAGE_LEFT_OUT);
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn tool_result_only_message_is_not_the_latest_user() {
        let body = serde_json::to_vec(&json!({
            "messages": [
                {"role": "user", "content": "look"},
                {"role": "user", "content": [{"type": "tool_result", "content": "ok"}]}
            ]
        }))
        .expect("序列化");
        // 最后一条 user 只有 tool_result → 保护的是上一条真正的用户消息
        let keep = latest_user_index(
            Shape::Chat,
            &body,
            &arr_items(
                &body,
                {
                    let (open, end) = history_region(Shape::Chat, &body).expect("有 messages");
                    let _ = end;
                    open
                },
                body.len() - 1,
            ),
        );
        assert_eq!(keep, Some(0));
    }

    #[test]
    fn codex_compact_prompt_is_not_a_user_message() {
        let body = serde_json::to_vec(&json!({
            "messages": [
                {"role": "user", "content": "real question"},
                {"role": "user", "content": "You are performing a CONTEXT CHECKPOINT COMPACTION. Please blah"}
            ]
        }))
        .expect("序列化");
        let (open, end) = history_region(Shape::Chat, &body).expect("有 messages");
        let items = arr_items(&body, open, end);
        assert_eq!(latest_user_index(Shape::Chat, &body, &items), Some(0));
    }

    #[test]
    fn without_old_images_rewrites_only_the_image() {
        let body = chat_body();
        // 只要求省下 1 KiB：一张图的净省额约 2 KiB，够。
        let most = body.len() - (1 << 10);
        let (out, left, ok) = without_old_images(Shape::Chat, &body, most);
        assert!(ok);
        assert_eq!(left, 1);
        assert!(out.len() <= most);
        // 其余文本与最新的图完全保留
        let text = String::from_utf8_lossy(&out);
        assert!(text.contains("\"sys\""));
        assert!(text.contains("\"and now?\""));
        assert!(text.contains(IMAGE_LEFT_OUT));
        // 被换掉的那张图的 base64 已经不在了，最新那张还在
        assert_eq!(text.matches(&"A".repeat(2048)).count(), 1);
        // 只替换了图像那一块：除该段外前缀与后缀字节完全一致
        let first = &collect_images(Shape::Chat, &body, IMAGE_LEAST, true, IMAGE_LEFT_OUT)[0];
        assert!(out.starts_with(&body[..first.at]));
        assert!(out.ends_with(&body[first.end..]));
        // 再压一次：没有可剔的图了，压不下去
        let (_, left2, ok2) = without_old_images(Shape::Chat, &out, out.len() - (1 << 10));
        assert!(!ok2);
        assert_eq!(left2, 0);
    }

    #[test]
    fn without_images_all_also_drops_the_latest_user_image() {
        let body = chat_body();
        // all=true 时两张图都在候选里：要求省下 3 KB，一张约 2 KB 不够，必须两张都剔
        let most = body.len() - 3000;
        let (out, left, ok) = without_images(Shape::Chat, &body, most, true);
        assert!(ok);
        assert_eq!(left, 2);
        assert!(out.len() <= most);
        let text = String::from_utf8_lossy(&out);
        assert_eq!(text.matches(&"A".repeat(2048)).count(), 0);
        assert!(text.contains("and now?"));
        // 旧入口不受影响：只有最老的一张可剔，省不下 3 KB → 原样返回、ok=false
        let (old, left_old, ok_old) = without_old_images(Shape::Chat, &body, most);
        assert!(!ok_old);
        assert_eq!(left_old, 0);
        assert_eq!(old, body);
    }

    #[test]
    fn tiny_images_are_ignored() {
        let body = serde_json::to_vec(&json!({
            "messages": [
                {"role": "user", "content": [{"type": "image_url", "image_url": {"url": "x"}}]},
                {"role": "assistant", "content": "ok"}
            ]
        }))
        .expect("序列化");
        // 图太小（< 1 KiB）→ 不当成候选
        assert_eq!(count_images(Shape::Chat, &body), 0);
    }

    #[test]
    fn scanner_survives_braces_inside_strings() {
        let body = br#"{"messages":[{"role":"user","content":"a {\"nested\": [1,2]} b"},{"role":"assistant","content":"ok"}]}"#;
        let (open, end) = history_region(Shape::Chat, body).expect("有 messages");
        let items = arr_items(body, open, end);
        assert_eq!(items.len(), 2);
        assert_eq!(
            &body[items[0].start..items[0].end],
            br#"{"role":"user","content":"a {\"nested\": [1,2]} b"}"#
        );
    }

    #[test]
    fn gemini_and_responses_shapes_are_recognised() {
        let gem = serde_json::to_vec(&json!({
            "contents": [
                {"role": "user", "parts": [
                    {"inlineData": {"mimeType": "image/png", "data": "A".repeat(2048)}}
                ]},
                {"role": "user", "parts": [{"text": "next"}]}
            ]
        }))
        .expect("序列化");
        assert_eq!(count_images(Shape::Gemini, &gem), 1);

        let resp = serde_json::to_vec(&json!({
            "input": [
                {"type": "message", "role": "user", "content": [
                    {"type": "input_image", "image_url": "A".repeat(2048)}
                ]},
                {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "next"}]}
            ]
        }))
        .expect("序列化");
        assert_eq!(count_images(Shape::Responses, &resp), 1);
    }
}
