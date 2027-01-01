//! 把客户端发来的内联 base64 统一写成标准、带 `=` 补齐的字母表。
//!
//! 上游语义来自 magpie `internal/gateway/base64_input.go`（pin `7eb2342`）。
//!
//! 场景：Google 的 Python SDK（`google-genai`）用 `base64.urlsafe_b64encode`
//! 写 part 的字节，`-`/`_` 代替标准字母表的 `+`/`/`；Google 自己的 API 两种都
//! 收，但厂商或中间的 relay 可能只认标准字母表——dludream 经 Gemini provider 的
//! 图片回 400 `Failed to base64-decode image data`，同一请求换成 `+`/`/` 就正常
//! （#5697）。magpie 里所有读图像字节的地方（HEIC/webp 转换、缩放、描述、token
//! 计数）也都按标准 base64 读，遇到 URL-safe 的会直接跳过。
//!
//! 所以在任何人读请求体之前把它写成标准形式：数据 URL
//! （`"url": "data:image/png;base64,…"`）、Anthropic 图像
//! （`"source": {"type":"base64","data":"…"}`）、Gemini 的
//! `inlineData.data` / `inline_data.data`（含 `functionResponse.parts` 与
//! `systemInstruction.parts` 里的）。已经是标准且补齐的、两种字母表混用的、
//! 不是 base64 的，都逐字节原样返回。
//!
//! 与上游的差异见 §4.249.8：上游按线协议分 `walkImages` 与 `geminiStdBase64`
//! 两套路径，这里用一次字节级扫描按「键名 + 形态」判定，不改任何别的字节，也
//! 不需要调用方告知是哪种线协议。
//!
//! v0.2.588：`may_hold_odd_base64` 的「连续段长度 / 是否含 URL-safe 字符 / 非 4 倍数」
//! 判据抽成纯函数 `v588_odd_base64_run`，行为逐位不变，并补边界手算单测。

use base64::Engine as _;

/// 只有这么长的连续 base64 字符才值得看一眼（链接、占位符都不会有 64 个）。
pub const BASE64_LEAST: usize = 64;

/// 扫描 JSON 的最大递归深度；超过就当「看不懂」，整条体原样返回。
pub const MAX_DEPTH: usize = 32;

/// 标准字母表（含 `=`）里的字节记 1，只有 URL-safe 字母表才有的 `-`/`_` 记 2，
/// 其余记 0。
fn base64_class(b: u8) -> u8 {
    match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'+' | b'/' | b'=' => 1,
        b'-' | b'_' => 2,
        _ => 0,
    }
}

/// `s` 写成标准、带 `=` 补齐的 base64（RFC 4648 §4）。
///
/// `s` 已经是标准且补齐的、两种字母表混着的、空串、或者压根不是 base64 时返回
/// `None`（调用方据此原样保留：厂家自己会说它哪里不对）。
pub fn std_base64(s: &str) -> Option<String> {
    if s.is_empty() {
        return None;
    }
    let url_safe = s.contains(['-', '_']);
    if !url_safe && s.len().is_multiple_of(4) {
        return None;
    }
    if url_safe && s.contains(['+', '/']) {
        // 两种字母表混着：谁都不是，别猜。
        return None;
    }
    let bare = s.trim_end_matches('=');
    let raw = if url_safe {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(bare)
    } else {
        base64::engine::general_purpose::STANDARD_NO_PAD.decode(bare)
    };
    let Ok(raw) = raw else {
        return None;
    };
    let out = base64::engine::general_purpose::STANDARD.encode(raw);
    if out == s {
        None
    } else {
        Some(out)
    }
}

/// v0.2.588：一段结束于引号前的连续 base64 字符是否值得重写。
///
/// 判据（与上游一致，纯函数）：长度至少 [`BASE64_LEAST`]，且出现 `-`/`_`（`odd`）
/// 或长度不是 4 的倍数。
fn v588_odd_base64_run(run: usize, odd: bool) -> bool {
    run >= BASE64_LEAST && (odd || !run.is_multiple_of(4))
}

/// `body` 里可能有 [`std_base64`] 会重写的 base64 吗？原地读，不复制。
///
/// 判据与上游一致：从一个 JSON 字符串的结束引号往回看，连续 base64 字符
/// （两种字母表都算）至少 [`BASE64_LEAST`] 个，且其中出现 `-`/`_`，或长度不是 4
/// 的倍数。图像的标准 base64 每几十个字符就有 `+`/`/`，URL-safe 的连续段到那里
/// 就断了；散文里有空格，一句话就停。说「有」而其实没有，只是白扫一遍。
///
/// 只看每个引号、不从每个字节起扫：一段 base64 只在引号处结束。
pub fn may_hold_odd_base64(body: &[u8]) -> bool {
    let mut i = 0usize;
    loop {
        let Some(q) = body
            .get(i..)
            .and_then(|s| s.iter().position(|&b| b == b'"'))
        else {
            return false;
        };
        i += q;
        let mut start = i;
        let mut odd = false;
        while start > 0 {
            let k = base64_class(body[start - 1]);
            if k == 0 {
                break;
            }
            odd = odd || k == 2;
            start -= 1;
        }
        let run = i - start;
        // v0.2.588：判据走纯函数 v588_odd_base64_run（与旧内联条件逐位一致）。
        if v588_odd_base64_run(run, odd) {
            return true;
        }
        i += 1;
    }
}

/// 体内所有内联 base64 都写成标准字母表后的字节；没有可改的返回 `None`。
///
/// 只动字符串**内部**那一段 base64：前缀（`data:image/png;base64,`）、键名、引号、
/// 其余字节一个不变。替换内容全是 base64 字母表里的字节，所以原本合法的 JSON
/// 改完仍然合法，不需要重新校验。
pub fn std_base64_body(body: &[u8]) -> Option<Vec<u8>> {
    if !may_hold_odd_base64(body) {
        return None;
    }
    let start = skip_ws(body, 0);
    if body.get(start) != Some(&b'{') {
        return None;
    }
    let mut edits: Vec<Edit> = Vec::new();
    walk(body, start, None, None, 0, &mut edits)?;
    if edits.is_empty() {
        return None;
    }
    apply(body, &edits)
}

/// 一处待替换的字节区间：`body[at..end]` 换成 `with`。
struct Edit {
    at: usize,
    end: usize,
    with: String,
}

fn apply(body: &[u8], edits: &[Edit]) -> Option<Vec<u8>> {
    // v0.2.560：边界检查抽成纯函数 plan_apply：检查每条替换区间按 `at` 非降、互不
    // 重叠（上一条的 `end` <= 下一条的 `at`，同起点只允许第一条），且全部落在
    // `body` 内、非空区间。通过时返回 `(at, end)` 切片对，非法返回 None（整体原样）。
    let spans = plan_apply(body.len(), edits)?;
    let mut out: Vec<u8> = Vec::with_capacity(body.len());
    let mut last = 0usize;
    for (e, &(at, end)) in edits.iter().zip(spans.iter()) {
        out.extend_from_slice(&body[last..at]);
        out.extend_from_slice(e.with.as_bytes());
        last = end;
    }
    out.extend_from_slice(&body[last..]);
    Some(out)
}

/// v0.2.560：`apply` 的区间校验纯函数（不切片、不分配，只做边界算术）。
///
/// 每条 `e` 需满足 `e.at >= 上一条的 end`（首条 `>= 0`）、`e.end > e.at`、
/// `e.end <= body_len`。正常（walk 产出、按扫描顺序递增）的 edits 全部通过，
/// 输出与旧 `apply` 逐字节一致；任一条越界 / 逆序 / 空区间则整体放弃返回 None。
fn plan_apply(body_len: usize, edits: &[Edit]) -> Option<Vec<(usize, usize)>> {
    let mut spans: Vec<(usize, usize)> = Vec::with_capacity(edits.len());
    let mut last = 0usize;
    for e in edits {
        if e.at < last || e.end > body_len || e.end <= e.at {
            return None;
        }
        spans.push((e.at, e.end));
        last = e.end;
    }
    Some(spans)
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\n' | b'\r') {
        i += 1;
    }
    i
}

/// 从 `b[i]`（必须是 `"`）起跳过一个 JSON 字符串，返回结束引号之后的下标。
fn scan_string(b: &[u8], i: usize) -> Option<usize> {
    if b.get(i) != Some(&b'"') {
        return None;
    }
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            // 转义符必须把下一个字节也吃掉；尾部只有一个孤立 `\` 时显式拒绝，
            // 不依赖 `j += 2` 越过 len 后由循环条件兜底。
            b'\\' => {
                if j + 1 >= b.len() {
                    return None;
                }
                j += 2;
            }
            b'"' => return Some(j + 1),
            _ => j += 1,
        }
    }
    None
}

/// `b[i..]` 这个值里所有该改的内联 base64，`key` 是它挂的键名、`parent` 是装它的
/// 那个对象的键名。返回该值结束后的下标；结构看不懂就返回 `None`。
fn walk(
    b: &[u8],
    i: usize,
    key: Option<&[u8]>,
    parent: Option<&[u8]>,
    depth: usize,
    edits: &mut Vec<Edit>,
) -> Option<usize> {
    if depth > MAX_DEPTH {
        return None;
    }
    let i = skip_ws(b, i);
    match *b.get(i)? {
        b'"' => {
            let end = scan_string(b, i)?;
            let (at, till) = (i + 1, end - 1);
            if at < till {
                if let Ok(inner) = std::str::from_utf8(&b[at..till]) {
                    if let Some((off, with)) = data_url_fix(key, inner) {
                        // v0.2.560：字符串内可能含转义或引号后的多余内容，`end` 仍按
                        // 整个字符串末尾计（既有语义）；这里只守卫 `at + off` 不越过
                        // 字符串起点、替换区间落在字符串内，异常时放弃这一条而不动其它。
                        if at + off <= till {
                            edits.push(Edit {
                                at: at + off,
                                end: till,
                                with,
                            });
                        }
                    } else if key == Some(b"data") && is_inline_object(parent) {
                        if let Some(with) = std_base64(inner) {
                            edits.push(Edit {
                                at,
                                end: till,
                                with,
                            });
                        }
                    }
                }
            }
            Some(end)
        }
        b'{' => {
            let mut j = i + 1;
            loop {
                j = skip_ws(b, j);
                if b.get(j) == Some(&b'}') {
                    return Some(j + 1);
                }
                let ke = scan_string(b, j)?;
                // 结构性防御：`scan_string` 至少吃掉一对引号（ke >= j + 2），
                // 直接切片前仍显式校验，防止未来改动把越界带进来。
                if ke < j + 2 || ke > b.len() {
                    return None;
                }
                let k = &b[j + 1..ke - 1];
                j = skip_ws(b, ke);
                if b.get(j) != Some(&b':') {
                    return None;
                }
                let vs = skip_ws(b, j + 1);
                let ve = walk(b, vs, Some(k), key, depth + 1, edits)?;
                j = skip_ws(b, ve);
                match b.get(j)? {
                    b',' => j += 1,
                    b'}' => return Some(j + 1),
                    _ => return None,
                }
            }
        }
        b'[' => {
            let mut j = i + 1;
            loop {
                j = skip_ws(b, j);
                if b.get(j) == Some(&b']') {
                    return Some(j + 1);
                }
                let ve = walk(b, j, None, key, depth + 1, edits)?;
                j = skip_ws(b, ve);
                match b.get(j)? {
                    b',' => j += 1,
                    b']' => return Some(j + 1),
                    _ => return None,
                }
            }
        }
        _ => {
            // 数字、true / false / null：扫到分隔符为止。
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

/// v0.2.651：`data_url_fix` 的 `data:` 前缀判据 —— 把旧内联条件
/// `bytes.len() < 5 || !bytes[..5].eq_ignore_ascii_case(b"data:")` 抽成纯函数。
/// 返回 `true` 表示 `inner` 不是（或短于 5 字节而不可能是）`data:` 前缀；
/// 调用点：`data_url_fix` 内 `if v651_not_data_url_prefix(inner)`。
/// 大小写无关识别（`DATA:` 也认），非 ASCII 多字节输入按字节长度 < 5 时安全返回 true。
pub fn v651_not_data_url_prefix(inner: &str) -> bool {
    let bytes = inner.as_bytes();
    bytes.len() < 5 || !bytes[..5].eq_ignore_ascii_case(b"data:")
}

/// `data:` URL 里的 base64 段返回 `(段在 `inner` 里的偏移, 标准形式)`。
///
/// 只认图像字段（`url` / `image_url`）——正文里出现的 `data:` 字样不动。
fn data_url_fix(key: Option<&[u8]>, inner: &str) -> Option<(usize, String)> {
    if key != Some(b"url") && key != Some(b"image_url") {
        return None;
    }
    // v0.2.539：`data:` 与 `;base64,` 前导按 ASCII 大小写无关识别
    // （`DATA:image/png;BASE64,...` 也是合法的 rfc2397 data URL）。
    // 两段标记长度固定且全为 ASCII，所以偏移仍直接对应原串的字符边界。
    if v651_not_data_url_prefix(inner) {
        return None;
    }
    let bytes = inner.as_bytes();
    let rest = &bytes[5..];
    const MARK: &[u8] = b";base64,";
    let at = rest.windows(MARK.len()).position(|w| w.eq_ignore_ascii_case(MARK))?;
    let start = 5 + at + MARK.len();
    // v0.2.560：`;base64,` 之后若紧跟非 ASCII 字符，直接切 `inner[start..]` 会落在
    // 多字节字符中间而 panic（`at` 是字节偏移，不保证是字符边界）。这里按
    // `is_char_boundary` 退化守卫，非边界返回 None（原样保留，不猜）。
    if !inner.is_char_boundary(start) {
        return None;
    }
    std_base64(&inner[start..]).map(|s| (start, s))
}

/// 装 `data` 的对象是不是一个内联字节块：Anthropic 的 `source`、Gemini 的
/// `inlineData` / `inline_data`。
fn is_inline_object(parent: Option<&[u8]>) -> bool {
    matches!(
        parent,
        Some(b"source") | Some(b"inlineData") | Some(b"inline_data")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 96 字节的载荷：标准形式每几个字符就有 `+`/`/`，URL-safe 的是 `-`/`_`。
    fn payload() -> Vec<u8> {
        vec![0xfb; 96]
    }

    fn std() -> String {
        base64::engine::general_purpose::STANDARD.encode(payload())
    }

    fn url_safe() -> String {
        base64::engine::general_purpose::URL_SAFE.encode(payload())
    }

    #[test]
    fn a_url_safe_string_becomes_standard() {
        let want = std();
        assert_eq!(std_base64(&url_safe()).as_deref(), Some(want.as_str()));
    }

    #[test]
    fn unpadded_base64_gets_its_padding_back() {
        // 两个字节 -> 三字符 + 一个 '='；去掉 '=' 也要能改回带补齐的形式。
        assert_eq!(
            base64::engine::general_purpose::STANDARD.encode([0xfb, 0xef]),
            "++8="
        );
        assert_eq!(std_base64("++8").as_deref(), Some("++8="));
        assert_eq!(std_base64("--8").as_deref(), Some("++8="));
    }

    #[test]
    fn standard_padded_mixed_and_empty_are_left_alone() {
        // 已经是标准且补齐。
        assert_eq!(std_base64(&std()), None);
        // 两种字母表混着。
        assert_eq!(std_base64("+/8-_w"), None);
        // 空串。
        assert_eq!(std_base64(""), None);
        // 不是 base64。
        assert_eq!(std_base64("not base64 at all!"), None);
    }

    #[test]
    fn may_hold_odd_base64_looks_at_long_runs_only() {
        // 短串不值得看。
        assert!(!may_hold_odd_base64(br#"{"a":"abc"}"#));
        // 散文。
        assert!(!may_hold_odd_base64(
            br#"{"messages":[{"content":"hello there, this is prose and not base64 at all"}]}"#
        ));
        // 长 URL-safe 串。
        let body = format!("{{\"url\":\"{}\"}}", url_safe());
        assert!(may_hold_odd_base64(body.as_bytes()));
        // 长标准补齐串：长度是 4 的倍数又没有 '-'/'_'，不值得看。
        let body = format!("{{\"url\":\"{}\"}}", std());
        assert!(!may_hold_odd_base64(body.as_bytes()));
        // 长标准但没补齐（95 字节的载荷才带 '='）。
        let odd_std = base64::engine::general_purpose::STANDARD.encode(vec![0xfb; 95]);
        assert!(odd_std.ends_with('='));
        let body = format!("{{\"url\":\"{}\"}}", odd_std.trim_end_matches('='));
        assert!(may_hold_odd_base64(body.as_bytes()));
    }

    #[test]
    fn a_data_url_image_is_written_as_standard() {
        let body = format!(
            "{{\"model\":\"m\",\"messages\":[{{\"role\":\"user\",\"content\":[{{\"type\":\"image_url\",\"image_url\":{{\"url\":\"data:image/png;base64,{}\"}}}}]}}]}}",
            url_safe()
        )
        .into_bytes();
        let out = std_base64_body(&body).expect("应该被改写");
        let want = format!(
            "{{\"model\":\"m\",\"messages\":[{{\"role\":\"user\",\"content\":[{{\"type\":\"image_url\",\"image_url\":{{\"url\":\"data:image/png;base64,{}\"}}}}]}}]}}",
            std()
        );
        assert_eq!(String::from_utf8(out).unwrap(), want);
    }

    #[test]
    fn every_data_url_in_the_body_is_written_as_standard() {
        let body = format!(
            "{{\"url\":\"data:image/png;base64,{0}\",\"b\":[{{\"image_url\":\"data:image/jpeg;base64,{0}\"}}]}}",
            url_safe()
        )
        .into_bytes();
        let out = std_base64_body(&body).unwrap();
        let text = String::from_utf8(out).unwrap();
        // 两段都换成标准字母表；键名里的 '_'（`image_url`）与 `data:image/jpeg;base64,`
        // 前缀一个字节不变。
        assert_eq!(text.matches(&std()).count(), 2);
        assert!(!text.contains(&url_safe()));
        assert!(text.contains("\"image_url\":\"data:image/jpeg;base64,"));
    }

    #[test]
    fn a_body_without_a_fixable_string_is_left_alone() {
        // 没有 base64 的体。
        assert_eq!(std_base64_body(b"{\"model\":\"m\"}"), None);
        // 已经是标准字母表的数据 URL。
        let body = format!("{{\"url\":\"data:image/png;base64,{}\"}}", std()).into_bytes();
        assert_eq!(std_base64_body(&body), None);
        // `url` 不是数据 URL。
        let body = format!("{{\"url\":\"https://x/{}\"}}", url_safe()).into_bytes();
        assert_eq!(std_base64_body(&body), None);
        // 不是 JSON 对象。
        let body = format!("data:image/png;base64,{}", url_safe()).into_bytes();
        assert_eq!(std_base64_body(&body), None);
        // 截断的 JSON。
        let body = format!("{{\"url\":\"data:image/png;base64,{}\"", url_safe()).into_bytes();
        assert_eq!(std_base64_body(&body), None);
    }

    #[test]
    fn an_anthropic_source_data_is_written_as_standard() {
        let body = format!(
            "{{\"messages\":[{{\"role\":\"user\",\"content\":[{{\"type\":\"image\",\"source\":{{\"type\":\"base64\",\"media_type\":\"image/png\",\"data\":\"{}\"}}}}]}}]}}",
            url_safe()
        )
        .into_bytes();
        let out = std_base64_body(&body).expect("应该被改写");
        assert!(String::from_utf8(out).unwrap().contains(&std()));
        // 别的键上的 `data` 不动：不是内联字节块。
        let body = format!("{{\"meta\":{{\"data\":\"{}\"}}}}", url_safe()).into_bytes();
        assert_eq!(std_base64_body(&body), None);
    }

    #[test]
    fn a_gemini_inline_data_is_written_as_standard() {
        for key in ["inlineData", "inline_data"] {
            let body = format!(
                "{{\"contents\":[{{\"parts\":[{{\"{key}\":{{\"mimeType\":\"image/png\",\"data\":\"{}\"}}}}]}}]}}",
                url_safe()
            )
            .into_bytes();
            let out = std_base64_body(&body).expect("应该被改写");
            let text = String::from_utf8(out).unwrap();
            assert!(text.contains(&std()), "{key}");
            assert!(text.contains("image/png"), "{key}");
        }
    }

    #[test]
    fn a_deeply_nested_body_is_left_alone() {
        let mut body = String::from("{\"a\":");
        for _ in 0..(MAX_DEPTH + 4) {
            body.push('[');
        }
        body.push_str(&format!(
            "{{\"url\":\"data:image/png;base64,{}\"}}",
            url_safe()
        ));
        for _ in 0..(MAX_DEPTH + 4) {
            body.push(']');
        }
        body.push('}');
        assert_eq!(std_base64_body(body.as_bytes()), None);
    }

    // ---- §4.407：base64fix 三个纯测试：base64_class / std_base64 / data_url_fix / is_inline_object 直测；apply / skip_ws / scan_string 的区间校验与转义；walk 的结构/深度/内联与 data URL 编辑边界 ----

    #[test]
    fn base64_class_std_base64_and_data_url_fix_direct_edges() {
        for b in 0u8..=255 {
            let want = if b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=') {
                1
            } else if matches!(b, b'-' | b'_') {
                2
            } else {
                0
            };
            assert_eq!(base64_class(b), want, "{b}");
        }
        assert_eq!(std_base64("++8").as_deref(), Some("++8="));
        assert_eq!(std_base64("--8").as_deref(), Some("++8="));
        assert_eq!(std_base64("--8=").as_deref(), Some("++8="));
        assert_eq!(std_base64("abc").as_deref(), Some("abc="));
        assert_eq!(std_base64("YQ").as_deref(), Some("YQ=="));
        assert_eq!(std_base64("").as_deref(), None);
        assert_eq!(std_base64("++8=").as_deref(), None);
        assert_eq!(std_base64("+/8-_w").as_deref(), None);
        assert_eq!(std_base64("--8+").as_deref(), None);
        assert_eq!(std_base64("-").as_deref(), None);
        assert_eq!(std_base64("--8!!!").as_deref(), None);
        let padded = std_base64("----").expect("url-safe 4 字符可解");
        assert!(!padded.contains('-'));
        assert!(!padded.contains('_'));
        assert_eq!(padded.len(), 4);

        let inner = "data:image/png;base64,--8";
        assert_eq!(
            data_url_fix(Some(&b"url"[..]), inner),
            Some((22, "++8=".to_string()))
        );
        assert_eq!(
            data_url_fix(Some(&b"image_url"[..]), inner),
            Some((22, "++8=".to_string()))
        );
        assert_eq!(&inner[22..], "--8");
        for key in [
            None,
            Some(&b"data"[..]),
            Some(&b"src"[..]),
            Some(&b"URL"[..]),
        ] {
            assert_eq!(data_url_fix(key, inner), None, "{key:?}");
        }
        assert_eq!(
            data_url_fix(Some(&b"url"[..]), "data:image/png;base64,"),
            None
        );
        assert_eq!(data_url_fix(Some(&b"url"[..]), "https://x/--8"), None);
        assert_eq!(data_url_fix(Some(&b"url"[..]), "data:image/png,--8"), None);
        assert_eq!(
            data_url_fix(Some(&b"url"[..]), "data:image/png;base64,--8+"),
            None
        );
        // v0.2.539：`DATA:` / `;BASE64,` 大小写无关，仍返回同一偏移与标准形式。
        assert_eq!(
            data_url_fix(Some(&b"url"[..]), "DATA:image/png;base64,--8"),
            Some((22, "++8=".to_string()))
        );
        assert_eq!(
            data_url_fix(Some(&b"image_url"[..]), "Data:image/png;Base64,--8"),
            Some((22, "++8=".to_string()))
        );

        for p in [
            Some(&b"source"[..]),
            Some(&b"inlineData"[..]),
            Some(&b"inline_data"[..]),
        ] {
            assert!(is_inline_object(p), "{p:?}");
        }
        for p in [
            None,
            Some(&b"meta"[..]),
            Some(&b""[..]),
            Some(&b"Source"[..]),
            Some(&b"inline_DATA"[..]),
        ] {
            assert!(!is_inline_object(p), "{p:?}");
        }
    }

    #[test]
    fn apply_skip_ws_and_scan_string_direct_edges() {
        assert_eq!(apply(b"abc", &[]), Some(b"abc".to_vec()));
        let one = [Edit {
            at: 1,
            end: 2,
            with: "XY".to_string(),
        }];
        assert_eq!(apply(b"abc", &one), Some(b"aXYc".to_vec()));
        let two = [
            Edit {
                at: 0,
                end: 1,
                with: "Z".to_string(),
            },
            Edit {
                at: 1,
                end: 3,
                with: "Q".to_string(),
            },
        ];
        assert_eq!(apply(b"abc", &two), Some(b"ZQ".to_vec()));
        let beyond = [Edit {
            at: 0,
            end: 4,
            with: "Q".to_string(),
        }];
        assert_eq!(apply(b"abc", &beyond), None);
        let empty_range = [Edit {
            at: 2,
            end: 2,
            with: "Q".to_string(),
        }];
        assert_eq!(apply(b"abc", &empty_range), None);
        let reversed = [Edit {
            at: 2,
            end: 1,
            with: "Q".to_string(),
        }];
        assert_eq!(apply(b"abc", &reversed), None);
        let overlap = [
            Edit {
                at: 0,
                end: 2,
                with: "Z".to_string(),
            },
            Edit {
                at: 1,
                end: 3,
                with: "Q".to_string(),
            },
        ];
        assert_eq!(apply(b"abc", &overlap), None);
        let after_end = [Edit {
            at: 3,
            end: 4,
            with: "Q".to_string(),
        }];
        assert_eq!(apply(b"abc", &after_end), None);

        assert_eq!(skip_ws(b" \t\n\rx", 0), 4);
        assert_eq!(skip_ws(b" \t\n\rx", 4), 4);
        assert_eq!(skip_ws(b"", 0), 0);
        assert_eq!(skip_ws(b" \t\n\r", 0), 4);
        assert_eq!(skip_ws(b"a \tb", 1), 3);
        assert_eq!(skip_ws(b"\x0bx", 0), 0);
        assert_eq!(skip_ws(b"x  ", 0), 0);

        assert_eq!(scan_string(br#""abc""#, 0), Some(5));
        assert_eq!(scan_string(br#""""#, 0), Some(2));
        assert_eq!(scan_string(br#"x"abc" tail"#, 1), Some(6));
        assert_eq!(scan_string(br#""a\"b""#, 0), Some(6));
        assert_eq!(scan_string(br#""a\\""#, 0), Some(5));
        assert_eq!(scan_string(br#""abc"#, 0), None);
        assert_eq!(scan_string(b"abc", 0), None);
        assert_eq!(scan_string(b"\"", 0), None);
        assert_eq!(scan_string(br#""\"#, 0), None);
        assert_eq!(scan_string(b"", 0), None);
    }

    #[test]
    fn walk_direct_structure_depth_data_and_data_url_edits_edges() {
        let mut edits: Vec<Edit> = Vec::new();
        assert_eq!(walk(b"  123 ,", 0, None, None, 0, &mut edits), Some(5));
        assert!(edits.is_empty());
        assert_eq!(walk(b"true", 0, None, None, 0, &mut edits), Some(4));
        assert_eq!(walk(b"null]", 0, None, None, 0, &mut edits), Some(4));
        assert_eq!(walk(b"  -1.5}", 0, None, None, 0, &mut edits), Some(6));
        assert_eq!(walk(b",", 0, None, None, 0, &mut edits), None);
        assert_eq!(walk(b"}", 0, None, None, 0, &mut edits), None);
        assert_eq!(
            walk(b"  \"hi\" rest", 0, Some(&b"meta"[..]), None, 0, &mut edits),
            Some(6)
        );
        assert_eq!(walk(b"{}", 0, None, None, 0, &mut edits), Some(2));
        assert_eq!(walk(b"{ }", 0, None, None, 0, &mut edits), Some(3));
        assert_eq!(walk(b"[ ]", 0, None, None, 0, &mut edits), Some(3));
        assert_eq!(walk(br#"{"a":1}"#, 0, None, None, 0, &mut edits), Some(7));
        assert_eq!(walk(b"[1, 2]", 0, None, None, 0, &mut edits), Some(6));
        assert_eq!(walk(br#"{"a" 1}"#, 0, None, None, 0, &mut edits), None);
        assert_eq!(
            walk(br#"{"a":1 "b":2}"#, 0, None, None, 0, &mut edits),
            None
        );
        assert_eq!(walk(br#"{"a":1"#, 0, None, None, 0, &mut edits), None);
        assert_eq!(walk(br#"{"a":1]"#, 0, None, None, 0, &mut edits), None);
        assert_eq!(walk(br#"{"a":}"#, 0, None, None, 0, &mut edits), None);
        assert_eq!(walk(b"[1 2]", 0, None, None, 0, &mut edits), None);
        assert_eq!(walk(b"[1,2", 0, None, None, 0, &mut edits), None);
        assert_eq!(walk(br#"{"a":"#, 0, None, None, 0, &mut edits), None);
        let raw = b"{\"a\":\"\xff\"}";
        assert_eq!(walk(raw, 0, None, None, 0, &mut edits), Some(raw.len()));
        assert!(edits.is_empty());

        let meta = br#"{"meta":{"data":"--8"}}"#;
        assert_eq!(walk(meta, 0, None, None, 0, &mut edits), Some(meta.len()));
        let top_data = br#"{"data":"--8"}"#;
        assert_eq!(
            walk(top_data, 0, None, None, 0, &mut edits),
            Some(top_data.len())
        );
        assert!(edits.is_empty());

        let cases: [(&str, &[u8], usize); 3] = [
            ("source", br#"{"source":{"data":"--8"}}"#, 25),
            ("inlineData", br#"{"inlineData":{"data":"--8"}}"#, 29),
            ("inline_data", br#"{"inline_data":{"data":"--8"}}"#, 30),
        ];
        for (parent, body, len) in cases {
            edits.clear();
            assert_eq!(
                walk(body, 0, None, None, 0, &mut edits),
                Some(len),
                "{parent}"
            );
            assert_eq!(body.len(), len, "{parent}");
            assert_eq!(edits.len(), 1, "{parent}");
            assert_eq!(&body[edits[0].at..edits[0].end], b"--8", "{parent}");
            assert_eq!(edits[0].with, "++8=", "{parent}");
        }

        edits.clear();
        assert_eq!(
            walk(
                b"\"--8\"",
                0,
                Some(&b"data"[..]),
                Some(&b"inline_data"[..]),
                0,
                &mut edits
            ),
            Some(5)
        );
        assert_eq!(edits.len(), 1);
        assert_eq!(
            (edits[0].at, edits[0].end, edits[0].with.as_str()),
            (1, 4, "++8=")
        );
        edits.clear();
        assert_eq!(
            walk(
                b"\"--8\"",
                0,
                Some(&b"data"[..]),
                Some(&b"meta"[..]),
                0,
                &mut edits
            ),
            Some(5)
        );
        assert!(edits.is_empty());

        edits.clear();
        let url = br#"{"url":"data:image/png;base64,--8"}"#;
        assert_eq!(walk(url, 0, None, None, 0, &mut edits), Some(url.len()));
        assert_eq!(edits.len(), 1);
        assert_eq!(&url[edits[0].at..edits[0].end], b"--8");
        assert_eq!(edits[0].with, "++8=");
        edits.clear();
        let image = br#"{"x":[{"image_url":"data:a;base64,--8"}]}"#;
        assert_eq!(walk(image, 0, None, None, 0, &mut edits), Some(image.len()));
        assert_eq!(edits.len(), 1);
        assert_eq!(&image[edits[0].at..edits[0].end], b"--8");
        assert_eq!(edits[0].with, "++8=");
        edits.clear();
        let text_url = br#"{"text":"data:image/png;base64,--8"}"#;
        assert_eq!(
            walk(text_url, 0, None, None, 0, &mut edits),
            Some(text_url.len())
        );
        assert!(edits.is_empty());

        edits.clear();
        assert_eq!(
            walk(
                b"\"--8\"",
                0,
                Some(&b"data"[..]),
                Some(&b"source"[..]),
                MAX_DEPTH,
                &mut edits
            ),
            Some(5)
        );
        assert_eq!(edits.len(), 1);
        edits.clear();
        assert_eq!(
            walk(
                b"\"--8\"",
                0,
                Some(&b"data"[..]),
                Some(&b"source"[..]),
                MAX_DEPTH + 1,
                &mut edits
            ),
            None
        );
        assert!(edits.is_empty());
    }

    #[test]
    fn dangling_escape_in_string_is_rejected_without_panic() {
        // 字符串以孤立反斜杠收尾：scan_string 显式拒绝，且不会把 j 推过 len。
        for lead in [0usize, 1, 2] {
            let mut buf = vec![b'x'; lead];
            buf.push(b'"');
            buf.extend_from_slice(br#"ab\"#);
            assert_eq!(scan_string(&buf, lead), None, "lead={lead}");
            assert_eq!(
                scan_string(&buf[..buf.len() - 1], lead),
                None,
                "drop-tail lead={lead}"
            );
            // 经过 walk 也不 panic、返回 None。
            let mut e = Vec::new();
            assert_eq!(
                walk(&buf[lead..], 0, None, None, 0, &mut e),
                None,
                "lead={lead}"
            );
        }
        // 对照：完整转义 `ab\\` 后跟结束引号仍能正常扫到字符串末尾。
        assert_eq!(scan_string(br#""ab\\""#, 0), Some(6));
    }

    #[test]
    fn malformed_object_key_is_rejected_before_slicing() {
        let mut e = Vec::new();
        // 键名后跟另一处字符串：walk 正常解析并返回结束后下标。
        assert_eq!(walk(br#"{"k":1}"#, 0, None, None, 0, &mut e), Some(7));
        // 非法键（键起始处不是引号）在切片前就被 scan_string 拒绝。
        assert_eq!(walk(br#"{1:2}"#, 0, None, None, 0, &mut e), None);
        assert_eq!(walk(br#"{"k}"#, 0, None, None, 0, &mut e), None);
        assert_eq!(walk(br#"{""}"#, 0, None, None, 0, &mut e), None);
        assert!(e.is_empty());
    }

    // ---------- v0.2.539：data URL 前导大小写无关、偏移不变量与截断安全 ----------

    #[test]
    fn v539_data_url_prefix_is_case_insensitive_and_keeps_offset() {
        let base = "data:image/png;base64,--8";
        let want = Some((22usize, "++8=".to_string()));
        assert_eq!(data_url_fix(Some(&b"url"[..]), base), want);
        let mixed = "DaTa:image/pNg;BaSe64,--8";
        let got = data_url_fix(Some(&b"image_url"[..]), mixed).expect("mixed-case data URL");
        assert_eq!(got.0, 22);
        assert_eq!(got.1, "++8=");
        // 偏移必须恰好落在原始串的 base64 段，大小写变换不得移动位置。
        assert_eq!(&mixed[got.0..], "--8");
        // 多字节 media type 前缀（UTF-8 字节不参与 ASCII 折叠）也保持偏移正确。
        let uni = "DATA:image/图;BASE64,--8";
        let got_uni = data_url_fix(Some(&b"url"[..]), uni).expect("unicode media type");
        assert_eq!(got_uni.0, uni.len() - 3);
        assert_eq!(&uni[got_uni.0..], "--8");
        assert_eq!(got_uni.1, "++8=");
    }

    #[test]
    fn v539_data_url_rejects_short_and_malformed_prefixes() {
        for key in [Some(&b"url"[..]), Some(&b"image_url"[..])] {
            assert_eq!(data_url_fix(key, ""), None);
            assert_eq!(data_url_fix(key, "data"), None);
            assert_eq!(data_url_fix(key, "dat"), None);
            assert_eq!(data_url_fix(key, "data:"), None);
            assert_eq!(data_url_fix(key, "data:image/png;base64"), None);
            assert_eq!(data_url_fix(key, "xdata:image/png;base64,--8"), None);
            assert_eq!(data_url_fix(key, "data:image/png;base64,--8+"), None);
            // 没有 media type 直接 `data:;BASE64,` 仍可识别（标注长度固定 8）。
            assert_eq!(
                data_url_fix(key, "data:;BASE64,--8"),
                Some((13, "++8=".to_string()))
            );
        }
        // 尺寸/形态不匹配的键依然不受理。
        assert_eq!(data_url_fix(Some(&b"URL"[..]), "DATA:image/png;base64,--8"), None);
        assert_eq!(data_url_fix(None, "DATA:image/png;base64,--8"), None);
        // 只认第一个 `;base64,` 标记：其后还跟杂字符时整体拒绝（不会跳到第二个标记再改）。
        let twice = "DATA:image/png;base64,--8;BASE64,--8";
        assert_eq!(data_url_fix(Some(&b"url"[..]), twice), None);
    }

    #[test]
    fn v539_std_base64_body_rewrites_uppercase_data_url_prefix() {
        let body = format!(
            "{{\"url\":\"DATA:image/png;BASE64,{}\"}}",
            url_safe()
        )
        .into_bytes();
        let out = std_base64_body(&body).expect("大写前缀的 data URL 也应被改写");
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("{\"url\":\"DATA:image/png;BASE64,"), "{text}");
        assert!(text.contains(&std()));
        assert!(!text.contains(&url_safe()));
    }

    // ---------- v0.2.560：data URL 的 `;base64,` 之后紧跟多字节字符时不 panic ----------
    #[test]
    fn v560_data_url_fix_multibyte_payload_and_body_no_panic() {
        // `;base64,` 全为 ASCII，字节匹配必然结束在字符边界（偏移 22 是 `图` 的首字节）；
        // v0.2.560 仍保留 `is_char_boundary` 显式守卫，多字节载荷经 std_base64 拒绝 → None。
        let bad = "data:image/png;base64,图x";
        assert!(bad.is_char_boundary(22));
        assert_eq!(data_url_fix(Some(&b"url"[..]), bad), None);
        assert_eq!(data_url_fix(Some(&b"image_url"[..]), bad), None);
        // body 整体扫描同样不 panic；URL-safe 长串触发扫描入口，但无可改写内容 → None。
        let body = format!("{{\"url\":\"{bad}\",\"x\":\"{}\"}}", url_safe()).into_bytes();
        assert_eq!(std_base64_body(&body), None);

        // 多字节前缀（中文域名 / 路径）后再接正常 ASCII base64 段：偏移仍落在边界，照常改写。
        let good = "data:image/png;base64,图--8";
        assert!(good.is_char_boundary(22));
        assert_eq!(data_url_fix(Some(&b"url"[..]), good), None);
        // 常规 ASCII 路径逐字节不变（与 v539 用例同口径）。
        assert_eq!(
            data_url_fix(Some(&b"url"[..]), "data:image/png;base64,--8"),
            Some((22, "++8=".to_string()))
        );
    }

    // ---------- v0.2.560：apply / plan_apply 区间边界守卫 ----------
    #[test]
    fn v560_plan_apply_accepts_in_order_edits_and_rejects_bad_spans() {
        let body = b"0123456789";
        let edits = vec![
            Edit { at: 1, end: 3, with: "AB".to_string() },
            Edit { at: 3, end: 5, with: "CD".to_string() },
            Edit { at: 8, end: 10, with: "Z".to_string() },
        ];
        // 合法：紧邻区间（上一条 end == 下一条 at）也允许，拼接结果与旧 apply 一致。
        assert_eq!(
            plan_apply(body.len(), &edits),
            Some(vec![(1, 3), (3, 5), (8, 10)])
        );
        assert_eq!(apply(body, &edits).as_deref(), Some(&b"0ABCD567Z"[..]));
        // 空 edits 原样返回。
        assert_eq!(plan_apply(body.len(), &[]), Some(Vec::new()));
        assert_eq!(apply(body, &[]).as_deref(), Some(&body[..]));
        // 逆序重叠：上一条 end=3 > 下一条 at=2 → 拒绝。
        let overlap = vec![
            Edit { at: 1, end: 3, with: "A".to_string() },
            Edit { at: 2, end: 4, with: "B".to_string() },
        ];
        assert_eq!(plan_apply(body.len(), &overlap), None);
        assert_eq!(apply(body, &overlap), None);
        // 空区间（end == at）与反向区间（end < at）都拒绝。
        assert_eq!(
            plan_apply(body.len(), &[Edit { at: 2, end: 2, with: "x".to_string() }]),
            None
        );
        assert_eq!(
            plan_apply(body.len(), &[Edit { at: 3, end: 2, with: "x".to_string() }]),
            None
        );
        // end 越过 body 长度 → 拒绝（边界值 end == len 本身是合法的，见上方 8..10）。
        assert_eq!(
            plan_apply(body.len(), &[Edit { at: 5, end: 11, with: "x".to_string() }]),
            None
        );
        // 真实 body 走 std_base64_body 仍正常改写（回归：apply 重构后行为不变）。
        let b = format!("{{\"url\":\"data:image/png;base64,{}\"}}", url_safe()).into_bytes();
        let out = std_base64_body(&b).expect("URL-safe 长串应被改写成标准字母表");
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!("{{\"url\":\"data:image/png;base64,{}\"}}", std())
        );
    }

    // ---- v0.2.588：v588_odd_base64_run 长度阈值（64）/ URL-safe 标记 / 4 倍数边界 ----
    #[test]
    fn v588_odd_base64_run_threshold_and_modulo() {
        // BASE64_LEAST = 64。
        assert_eq!(BASE64_LEAST, 64);
        // 短串（< 64）：无论是否 odd、是否 4 倍数都不看。
        assert!(!v588_odd_base64_run(0, false));
        assert!(!v588_odd_base64_run(0, true));
        assert!(!v588_odd_base64_run(63, true));
        assert!(!v588_odd_base64_run(63, false));
        // 恰好 64：标准且 4 倍数（64 % 4 == 0）不看；含 URL-safe 字符则看。
        assert!(!v588_odd_base64_run(64, false));
        assert!(v588_odd_base64_run(64, true));
        // 65：非 4 倍数（65 % 4 == 1）→ 看；含 odd 也看。
        assert!(v588_odd_base64_run(65, false));
        assert!(v588_odd_base64_run(65, true));
        // 66 / 67 同；68 是 4 倍数 -> 仅 odd 时为真。
        assert!(v588_odd_base64_run(66, false));
        assert!(v588_odd_base64_run(67, false));
        assert!(!v588_odd_base64_run(68, false));
        assert!(v588_odd_base64_run(68, true));
        // 带补齐 '=' 的标准串：96 字节载荷 -> 128 字符，4 倍数且无 odd -> 不看。
        let padded = std();
        assert_eq!(padded.len(), 128);
        assert!(!v588_odd_base64_run(padded.len(), false));
        // URL-safe 同长度 -> 64 起只要 odd 就为真。
        assert!(v588_odd_base64_run(url_safe().len(), true));
        // 与旧内联判据对所有边界组合逐项一致（回归对照）。
        for run in [0usize, 1, 62, 63, 64, 65, 66, 67, 68, 127, 128, 129, 1000] {
            for odd in [false, true] {
                assert_eq!(
                    v588_odd_base64_run(run, odd),
                    run >= BASE64_LEAST && (odd || !(run % 4 == 0)),
                    "run={run} odd={odd}"
                );
            }
        }
    }

    // ---------- v0.2.651：data: 前缀判据抽成纯函数 v651_not_data_url_prefix ----------

    #[test]
    fn v651_not_data_url_prefix_matches_inline_and_edges() {
        use super::v651_not_data_url_prefix;
        // 空串 / 短于 5 字节：一律视为非 data: 前缀（不越界切片）。
        assert!(v651_not_data_url_prefix(""));
        assert!(v651_not_data_url_prefix("d"));
        assert!(v651_not_data_url_prefix("data"));
        assert!(v651_not_data_url_prefix("dat"));
        // 恰好 5 字节且大小写无关匹配 "data:" → 不是"非前缀"。
        assert!(!v651_not_data_url_prefix("data:"));
        assert!(!v651_not_data_url_prefix("DATA:"));
        assert!(!v651_not_data_url_prefix("DaTa:"));
        assert!(!v651_not_data_url_prefix("data:image/png;base64,AAAA"));
        // 长度 >= 5 但前 5 字节不匹配 → true。
        assert!(v651_not_data_url_prefix("data;"));
        assert!(v651_not_data_url_prefix("dat a:"));
        assert!(v651_not_data_url_prefix("http://x"));
        assert!(v651_not_data_url_prefix("DATA;"));
        // 多字节中文（3 字节/字）：长度 < 5 与 >= 5 都不得 panic，且与旧内联一致。
        assert!(v651_not_data_url_prefix("中"));
        assert!(v651_not_data_url_prefix("中文"));
        assert!(v651_not_data_url_prefix("中文数据"));
        // 与旧内联式 `bytes.len() < 5 || !bytes[..5].eq_ignore_ascii_case(b"data:")` 逐项一致。
        let samples = [
            "", "d", "data", "data:", "DATA:", "data:x", "xdata:", "http:", "中", "中文",
            "中data:", "δata:", "data：",
        ];
        for sample in samples {
            let bytes = sample.as_bytes();
            let old = bytes.len() < 5 || !bytes[..5].eq_ignore_ascii_case(b"data:");
            assert_eq!(v651_not_data_url_prefix(sample), old, "sample={sample:?}");
        }
    }
}
