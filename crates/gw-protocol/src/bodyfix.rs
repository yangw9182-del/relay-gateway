//! 请求体里「不是文本的文本」修复（移植 magpie `internal/gateway/body_text.go`）。
//!
//! 一个 agent 发来的 JSON 体里，字符串可能夹着两种坏东西：
//!
//! - **非 UTF-8 的字节**：tool result 原样带上了文件内容（GBK 源码、日志被截在半个
//!   汉字上），或被编码成 UTF-8 的孤立代理 `\xed\xa0\x80`；
//! - **没有配对同伴的代理转义**：Python 的 `json.dumps` 之外的写法留下的 `\ud800`。
//!
//! 上游各家的反应互不相同：DeepSeek 与 OpenAI 回 400，MiniMax 回 200 但内容为空，
//! 于是同一个请求在路由组里「看落到谁」就成或败。Anthropic 那句
//! `no low surrogate in string` 尤其致命——一次 400 之后，会话余下每一轮都会重发
//! 同一段历史，于是每一轮都失败。
//!
//! 这里的做法是在解析之前把它们折成 **U+FFFD**（替换字符），也就是 Go 自己的 JSON
//! 解码器与所有 WHATWG 文本解码器给出的结果；**每个坏字节换一个 U+FFFD**，与
//! `encoding/json` 的输出一致。不因为坏字节而拒请求：那是 agent 如实转述的文件字节。
//!
//! 只动 JSON 体——multipart 上传与音频不是文本。已经合法的体**原样返回不拷贝**
//! （检查只有一次 `str::from_utf8` 与一趟反斜杠扫描），所以正常请求零代价。

/// U+FFFD 的 UTF-8 编码（一个坏字节换这三字节）。
const REPLACEMENT: [u8; 3] = [0xEF, 0xBF, 0xBD];
/// 孤立代理转义在**转义形式**下的替换串：原文是 `\ud800` 这 6 个字节，输出也写成
/// 6 个字节的 `\ufffd`，因为这段体接下来要交给 JSON 解码器（不能直接放原始 U+FFFD）。
const REPLACEMENT_ESCAPE: [u8; 6] = *b"\\ufffd";

/// 读一个 `\uXXXX` 的 4 位十六进制值；不是合法的 `\u` + 4 位十六进制时返回 -1。
///
/// 入参从**反斜杠**开始（与上游一致：调用方传 `&body[i..]`，`i` 指向 `\`）。
fn hex4(b: &[u8]) -> i32 {
    let d = match b {
        [b'\\', b'u', rest @ ..] => rest,
        _ => return -1,
    };
    if d.len() < 4 {
        return -1;
    }
    let mut v: i32 = 0;
    for &c in &d[..4] {
        let n = match c {
            b'0'..=b'9' => (c - b'0') as i32,
            b'a'..=b'f' => (c - b'a') as i32 + 10,
            b'A'..=b'F' => (c - b'A') as i32 + 10,
            _ => return -1,
        };
        v = v * 16 + n;
    }
    v
}

/// `body[i..]` 处是否是一个低代理的转义。
fn low_next(body: &[u8], i: usize) -> bool {
    if i > body.len() {
        return false;
    }
    let lo = hex4(&body[i..]);
    (0xDC00..=0xDFFF).contains(&lo)
}

/// 媒体类型是否可能装字节而不是文本。
///
/// 只按 `mime.ParseMediaType` 的结果分类：先切掉 `;` 后的参数、去空白、转小写。
/// 与上游的差别只在「参数区不合法」这种坏头上——那时上游拿整串去掉空白再比前缀，
/// 结论与这里相同（`multipart/` 仍然是 `multipart/` 前缀）。
fn bytes_media(ct: &str) -> bool {
    let mt = ct
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    mt.starts_with("multipart/")
        || mt.starts_with("audio/")
        || mt.starts_with("image/")
        || mt.starts_with("video/")
        || mt == "application/octet-stream"
        || mt == "application/x-www-form-urlencoded"
}

/// 这个体是不是一份 JSON 文档：开头（跳过空白）是 `{` 或 `[`，且没有声明成别的字节。
fn json_body(content_type: Option<&str>, body: &[u8]) -> bool {
    if let Some(ct) = content_type.map(str::trim).filter(|s| !s.is_empty()) {
        if bytes_media(ct) {
            return false;
        }
    }
    let t = body
        .iter()
        .position(|&c| !matches!(c, b' ' | b'\t' | b'\r' | b'\n'))
        .map(|i| &body[i..])
        .unwrap_or(&[]);
    !t.is_empty() && (t[0] == b'{' || t[0] == b'[')
}

/// 体里是否有非 UTF-8 字节，或一个没有同伴的代理转义。
fn needs_text(body: &[u8]) -> bool {
    if std::str::from_utf8(body).is_err() {
        return true;
    }
    let mut i = 0usize;
    while i < body.len() {
        let Some(j) = body[i..].iter().position(|&c| c == b'\\') else {
            return false;
        };
        i += j;
        if i + 1 >= body.len() {
            return false;
        }
        if body[i + 1] != b'u' {
            // `\\`、`\"` 之类的转义：跳两个字节，下一个不是转义的起点。
            i += 2;
            continue;
        }
        let r = hex4(&body[i..]);
        if (0xD800..=0xDBFF).contains(&r) {
            if !low_next(body, i + 6) {
                return true;
            }
            // 成对代理，Python 的 json.dumps 写 emoji 就是这种。
            i += 12;
        } else if (0xDC00..=0xDFFF).contains(&r) {
            return true;
        } else {
            i += 2;
        }
    }
    false
}

/// 把每个非 UTF-8 字节与每个孤立代理转义写成 U+FFFD；成对代理的两个转义原样保留。
fn fix_text(body: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(body.len() + 16);
    let mut i = 0usize;
    while i < body.len() {
        let c = body[i];
        if c == b'\\' && i + 1 < body.len() {
            if body[i + 1] != b'u' {
                out.push(c);
                out.push(body[i + 1]);
                i += 2;
                continue;
            }
            let r = hex4(&body[i..]);
            if r < 0 {
                out.push(c);
                out.push(b'u');
                i += 2;
            } else if (0xD800..=0xDBFF).contains(&r) {
                if low_next(body, i + 6) {
                    out.extend_from_slice(&body[i..i + 12]);
                    i += 12;
                    continue;
                }
                out.extend_from_slice(&REPLACEMENT_ESCAPE);
                i += 6;
            } else if (0xDC00..=0xDFFF).contains(&r) {
                out.extend_from_slice(&REPLACEMENT_ESCAPE);
                i += 6;
            } else {
                out.extend_from_slice(&body[i..i + 6]);
                i += 6;
            }
            continue;
        }
        if c < 0x80 {
            out.push(c);
            i += 1;
            continue;
        }
        // 解一个 rune：整段合法就照拷贝一个 rune，开头非法就把这一个字节换成 U+FFFD。
        match std::str::from_utf8(&body[i..]) {
            Ok(s) => {
                let ch = s.chars().next().unwrap_or('\u{FFFD}');
                let n = ch.len_utf8();
                out.extend_from_slice(&body[i..i + n]);
                i += n;
            }
            Err(e) => {
                let valid = e.valid_up_to();
                if valid > 0 {
                    out.extend_from_slice(&body[i..i + valid]);
                    i += valid;
                } else {
                    out.extend_from_slice(&REPLACEMENT);
                    i += 1;
                }
            }
        }
    }
    out
}

/// 需要修复时返回修好的体；不需要（或不是 JSON 体）返回 `None`，调用方走原路径。
///
/// `content_type` 传**原始** `Content-Type` 头（没有就传 `None`）。
pub fn text_body(content_type: Option<&str>, body: &[u8]) -> Option<Vec<u8>> {
    if !json_body(content_type, body) || !needs_text(body) {
        return None;
    }
    Some(fix_text(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(ct: Option<&str>, body: &[u8]) -> Vec<u8> {
        text_body(ct, body).expect("应该被修复")
    }

    #[test]
    fn a_valid_json_body_is_left_alone() {
        let b = "{\"a\":\"中文\",\"b\":[1,2]}".as_bytes();
        assert_eq!(text_body(Some("application/json"), b), None);
        assert_eq!(text_body(None, b), None);
        // 合法的非 ASCII rune 一个字节都不该被碰。
        let emoji = "{\"a\":\"😀\"}".as_bytes();
        assert_eq!(text_body(None, emoji), None);
    }

    #[test]
    fn each_bad_byte_becomes_one_replacement() {
        let b = b"{\"a\":\"\xff\xfe\"}";
        let out = fixed(None, b);
        let hits = out
            .windows(REPLACEMENT.len())
            .filter(|w| *w == REPLACEMENT)
            .count();
        assert_eq!(hits, 2, "每个坏字节一个 U+FFFD：{:?}", out);
        assert_eq!(out, b"{\"a\":\"\xef\xbf\xbd\xef\xbf\xbd\"}".to_vec());
    }

    #[test]
    fn a_lone_high_surrogate_escape_becomes_the_escape_of_ufffd() {
        let b = b"{\"a\":\"\\ud800\"}";
        assert!(needs_text(b));
        let out = fixed(None, b);
        assert_eq!(out, b"{\"a\":\"\\ufffd\"}".to_vec());
    }

    #[test]
    fn a_lone_low_surrogate_escape_is_replaced() {
        let out = fixed(None, b"{\"a\":\"\\udc00\"}");
        assert_eq!(out, b"{\"a\":\"\\ufffd\"}".to_vec());
    }

    #[test]
    fn a_surrogate_pair_is_kept() {
        let b = b"{\"a\":\"\\ud83d\\ude00\"}";
        assert!(!needs_text(b));
        assert_eq!(text_body(None, b), None);
    }

    #[test]
    fn an_escaped_backslash_is_not_an_escape_of_a_surrogate() {
        // 体里的 `\\ud800` 是「一个反斜杠 + 字面 ud800」，不是代理转义。
        let b = b"{\"a\":\"\\\\ud800\"}";
        assert!(!needs_text(b));
        assert_eq!(text_body(None, b), None);
    }

    #[test]
    fn a_short_or_non_hex_escape_is_copied_as_it_is() {
        let b = b"{\"a\":\"\\u12\"}";
        assert!(!needs_text(b));
        assert_eq!(text_body(None, b), None);
        let b2 = b"{\"a\":\"\\uZZZZ\"}";
        assert!(!needs_text(b2));
        assert_eq!(text_body(None, b2), None);
        // 同一个体里既有坏字节又有不合法转义：不合法的那段原样留下。
        let mixed = fixed(None, b"{\"a\":\"\\uZZZZ\",\"b\":\"\xff\"}");
        assert_eq!(
            mixed,
            b"{\"a\":\"\\uZZZZ\",\"b\":\"\xef\xbf\xbd\"}".to_vec()
        );
    }

    #[test]
    fn non_json_bodies_are_never_touched() {
        // 声明成别的字节种类：一律不动。
        for ct in [
            "multipart/form-data; boundary=x",
            "audio/wav",
            "image/png",
            "video/mp4",
            "application/octet-stream",
            "application/x-www-form-urlencoded",
            "MULTIPART/Form-Data; boundary=y",
        ] {
            assert_eq!(text_body(Some(ct), b"{\"a\":\"\xff\"}"), None, "{ct}");
        }
        // 首字节不是 { 或 [：也不动。
        assert_eq!(text_body(None, b"\xff not json"), None);
        assert_eq!(text_body(None, b""), None);
        assert_eq!(text_body(None, b"   \n\t "), None);
    }

    #[test]
    fn a_missing_content_type_still_reads_the_first_byte() {
        let out = fixed(None, b"  \r\n{\"a\":\"\xff\"}");
        assert_eq!(out, b"  \r\n{\"a\":\"\xef\xbf\xbd\"}".to_vec());
    }

    #[test]
    fn a_fixed_body_parses_as_json() {
        let out = fixed(None, b"{\"a\":\"\\ud800\",\"b\":\"\xff\"}");
        let v: serde_json::Value = serde_json::from_slice(&out).expect("修完必须是合法 JSON");
        assert_eq!(v["a"], "\u{FFFD}");
        assert_eq!(v["b"], "\u{FFFD}");
    }

    #[test]
    fn a_valid_body_after_a_bad_one_is_still_left_alone() {
        // 修完的体再喂一次必须是 None（幂等，不会每轮都改写）。
        let once = fixed(None, b"{\"a\":\"\xff\",\"b\":\"\\ud800\"}");
        assert_eq!(text_body(None, &once), None);
    }

    // ---- §4.374：bytes_media / json_body 的媒体类型参数、大小写与空白，Content-Type 空串；needs_text / fix_text 的代理转义截断与配对；fix_text 合法前缀 + 坏字节与幂等 ----

    #[test]
    fn bytes_media_and_json_body_content_type_and_prefix_edges() {
        for ct in [
            " multipart/form-data ; boundary=x ",
            "  AUDIO/WAV ",
            "image/PNG;charset=x",
            "video/mp4",
            " \tapplication/octet-stream \t",
            "application/x-www-form-urlencoded; a=b",
        ] {
            assert!(bytes_media(ct), "{ct}");
        }
        for ct in [
            "application/json; charset=utf-8",
            "text/plain",
            "multipart",
            "",
            "application/x-www-form-urlencodedx",
        ] {
            assert!(!bytes_media(ct), "{ct}");
        }
        // 空/空白 Content-Type 等同没类型。
        assert!(json_body(Some("  "), b"[1]"));
        assert!(json_body(Some(""), b"[1]"));
        assert!(json_body(None, b" \n[1]"));
        assert!(json_body(None, b"\t\r\n{}"));
        assert!(!json_body(None, b"x {"));
        assert!(!json_body(None, b"   "));
        assert!(!json_body(None, b""));
        // 参数不影响：application/json; charset=utf-8 仍按 JSON 体修。
        let bad = b"{\"a\":\"\xff\"}";
        assert_eq!(text_body(Some("APPLICATION/OCTET-STREAM; x=y"), bad), None);
        assert!(text_body(Some("application/json; charset=utf-8"), bad).is_some());
    }

    #[test]
    fn needs_text_and_fix_text_surrogate_sequences_and_truncated_escapes() {
        // hex4 直接：大小写都收；不足 4 位/非 hex/不以 \u 开头都是 -1。
        assert_eq!(hex4(b"\\u0041"), 0x41);
        assert_eq!(hex4(b"\\uD83D"), 0xD83D);
        assert_eq!(hex4(b"\\u12"), -1);
        assert_eq!(hex4(b"x"), -1);
        assert_eq!(hex4(b"\\x0041"), -1);
        assert_eq!(hex4(b"\\u004G"), -1);
        // low_next：越界/恰在末尾都是 false；大写 hex 的低代理也认。
        let lowbody = b"x\\uDC00";
        assert!(low_next(lowbody, 1));
        assert!(!low_next(lowbody, lowbody.len()));
        assert!(!low_next(lowbody, lowbody.len() + 1));
        // 高代理后跟普通字符 → 替换。
        let high = b"{\"a\":\"\\ud83dX\"}";
        assert!(needs_text(high));
        assert_eq!(fix_text(high), b"{\"a\":\"\\ufffdX\"}");
        // 高代理后跟换行转义（不是 \u）→ 替换 + \n 保留。
        let esc = b"{\"a\":\"\\ud83d\\n\"}";
        assert!(needs_text(esc));
        assert_eq!(fix_text(esc), b"{\"a\":\"\\ufffd\\n\"}");
        // 大写 hex 的成对代理保留原 12 字节。
        let pair = b"{\"a\":\"\\ud83d\\uDC00\"}";
        assert!(!needs_text(pair));
        assert_eq!(fix_text(pair), &pair[..]);
        // 高代理后跟不足 4 位的 \u12 → 高代理替换，\u12 原样。
        let short = b"\"\\ud83d\\u12\"";
        assert!(needs_text(short));
        assert_eq!(fix_text(short), b"\"\\ufffd\\u12\"");
        // 体末尾截断的高代理 → 替换。
        let cut = b"{\"a\":\"\\ud83d";
        assert!(needs_text(cut));
        assert_eq!(fix_text(cut), b"{\"a\":\"\\ufffd");
        // 孤立低代理 → 替换，后跟字符保留。
        let low = b"{\"a\":\"\\udc00X\"}";
        assert!(needs_text(low));
        assert_eq!(fix_text(low), b"{\"a\":\"\\ufffdX\"}");
        // 体末尾的单个反斜杠：合法 UTF-8，needs_text false、text_body None。
        let tail = b"{\"a\":\\";
        assert!(!needs_text(tail));
        assert_eq!(text_body(None, tail), None);
        // 普通 BMP 转义保留。
        let plain = b"{\"a\":\"\\u0041\"}";
        assert!(!needs_text(plain));
        assert_eq!(text_body(None, plain), None);
    }

    #[test]
    fn fix_text_valid_prefix_bad_bytes_and_idempotence_edges() {
        // 合法 3 字节汉字 + 坏字节：汉字原样，坏字节换一个 U+FFFD。
        let mut mixed = Vec::new();
        mixed.extend_from_slice(b"{\"a\":\"");
        mixed.extend_from_slice("中".as_bytes());
        mixed.push(0xff);
        mixed.extend_from_slice(b"\"}");
        let out = fix_text(&mixed);
        assert!(out.starts_with(b"{\"a\":\""));
        assert!(out.ends_with(b"\"}"));
        assert!(out.windows(3).any(|w| w == REPLACEMENT));
        assert!(out.windows(3).any(|w| w == "中".as_bytes()));
        // 截断的多字节序列：每个坏字节一个 U+FFFD，后面的 ASCII 正常保留。
        assert_eq!(
            fix_text(b"{\"a\":\"\xe4\xb8A\"}"),
            b"{\"a\":\"\xef\xbf\xbd\xef\xbf\xbdA\"}"
        );
        assert_eq!(
            fix_text(b"{\"a\":\"\xe4\xb8X\"}"),
            b"{\"a\":\"\xef\xbf\xbd\xef\xbf\xbdX\"}"
        );
        // 4 字节 emoji + 坏字节：emoji 原样 + 一个 U+FFFD。
        let mut emo = Vec::new();
        emo.extend_from_slice(b"{\"a\":\"");
        emo.extend_from_slice("😀".as_bytes());
        emo.push(0xff);
        emo.extend_from_slice(b"\"}");
        let oe = fix_text(&emo);
        assert!(oe.windows(4).any(|w| w == "😀".as_bytes()));
        assert!(oe.windows(3).any(|w| w == REPLACEMENT));
        // 单个高位坏字节与两个连续坏字节。
        assert_eq!(fix_text(b"[\x80]"), b"[\xef\xbf\xbd]");
        assert_eq!(
            fix_text(b"{\"a\":\"\xff\xfe\"}"),
            b"{\"a\":\"\xef\xbf\xbd\xef\xbf\xbd\"}"
        );
        // 修复后幂等：再喂 text_body 返回 None。
        assert_eq!(text_body(None, &out), None);
        assert_eq!(text_body(None, &oe), None);
        // 代理转义 + 坏字节混合体：修复后合法且再喂 None。
        let mut both = Vec::new();
        both.extend_from_slice(b"{\"a\":\"\\ud83d");
        both.push(0xff);
        both.extend_from_slice(b"\"}");
        assert!(needs_text(&both));
        let fixed = fix_text(&both);
        assert!(fixed.windows(6).any(|w| w == b"\\ufffd"));
        assert!(fixed.windows(3).any(|w| w == REPLACEMENT));
        assert_eq!(text_body(None, &fixed), None);
    }
}
