//! 远限速（far 429）收口：把「要等几小时」的 429 说成「额度用完了」。
//!
//! 移植自 magpie `internal/gateway/far_reset.go`（pin `7eb2342`，6023 B）。
//!
//! 要解决的是这么一种卡死：上游回 429，`Retry-After` 是数小时（全部账号的
//! 5 小时/周窗口都花光了，或厂商把自己配额耗尽的时间直接透传上来）。那已经
//! 不是「一时的速率」，是**额度用完了**。可客户端只会照着 Retry-After 干等：
//!
//! - Codex 认不出类型的 429 一律当 `RetryLimit`，**真的按 Retry-After 睡满**：
//!   一次 `Retry-After: 221106` 能让它卡在 "Thinking" 好几天，界面上既没有
//!   报错也没有在飞的请求；
//! - Claude Code 与 Anthropic / OpenAI 的 SDK 会认到「周」级的 Retry-After；
//! - Gemini CLI 对没带 `RetryInfo` 的 429 也会重试。
//!
//! 解法是按**各客户端会停下的措辞**把这个拒绝说出来，让这一轮立刻结束：
//!
//! - 所有协议：`x-should-retry: false`（Anthropic / OpenAI 的 SDK，Claude Code
//!   也在内，**先看这个头再看状态码**）；
//! - Responses：`error.type = usage_limit_reached` + `resets_at`（Codex 不重试
//!   这个类型），并把网关自己的话放进 `x-codex-promo-message`，Codex 会显示成
//!   「You've hit your usage limit. <话>, or try again at <时间>」；没给 code 时
//!   补 `insufficient_quota`（OpenCode 见到它会停）；
//! - Chat / Completions：没给 code 时补 `insufficient_quota`；
//! - Gemini：往 `error.details` 里追加一条 `google.rpc.RetryInfo`（带等待秒数），
//!   Gemini CLI 见到超过 300s 的就会结束这一轮。
//!
//! `Retry-After` 本身**原样发出去**（前面若还叠着另一个网关，它要按这个数休息
//! 账号）。**不超过 [`FAR_WAIT_SECS`] 的等待仍是普通限速：整包原样放行**，
//! 头、体一个字节都不动。

use serde_json::{Map, Value};

use crate::bodycap::Shape;

/// 429 还能算「限速」的最长等待；超过它就是额度用完了。
///
/// 取的正是 Gemini CLI 的 `MAX_RETRYABLE_DELAY_SECONDS`：再长它也停下。
pub const FAR_WAIT_SECS: u64 = 300;

/// 远 429 的错误体最多重新说这么多字节；再长就原样发出去。
pub const FAR_BODY_MOST: usize = 64 << 10;

/// 放进 `x-codex-promo-message` 的话最多这么长。
pub const PROMO_MOST: usize = 600;

/// ChatGPT 后端自己用来表示「这个账号对 Codex 已经没额度了」的错误类型。
///
/// 这两种是上游自己说的、Codex 本来就认的措辞，**原样留着，不再改写**。
const CODEX_OUT_TYPES: [&str; 2] = ["usage_limit_reached", "usage_not_included"];

/// Gemini 的「多久以后再来」详情类型。
const GEMINI_RETRY_INFO: &str = "type.googleapis.com/google.rpc.RetryInfo";

/// v0.2.584：把 `wait_secs: u64` 饱和转成 `i64`（超过 `i64::MAX` 封顶，不依赖 `as` 回绕）。
/// 正常输入（<= i64::MAX）与原 `i64::try_from(..).unwrap_or(i64::MAX)` 逐位一致。
fn v584_wait_secs_i64(wait_secs: u64) -> i64 {
    i64::try_from(wait_secs).unwrap_or(i64::MAX)
}

/// v0.2.649：促销文案截断后回找空格时，是否在超过半程（`PROMO_MOST / 2`）处切在空格上。
///
/// 与原内联 `i > PROMO_MOST / 2` 逐值等价；纯比较不溢出。
fn v649_promo_space_cut(i: usize) -> bool {
    i > PROMO_MOST / 2
}

/// 这次 429 要等多久，且它是不是「远」到该按额度耗尽来说。
///
/// `wait` 是上游 `Retry-After` 解析出的秒数（本地 `upstream::parse_retry_after`
/// 已把「秒数」与「HTTP-date」两种形式都折成秒）。没有这个头、或者等待不超过
/// [`FAR_WAIT_SECS`] 时返回 `None`：那是普通限速，一切照旧。
pub fn far_wait(wait: Option<u64>) -> Option<u64> {
    match wait {
        Some(secs) if secs > FAR_WAIT_SECS => Some(secs),
        _ => None,
    }
}

/// 把 `error` 里的 `code` 补成 `insufficient_quota`（已经有名字就不动）。
pub fn quota_code(e: &mut Map<String, Value>) {
    let named = e
        .get("code")
        .and_then(Value::as_str)
        .is_some_and(|c| !c.is_empty());
    if !named {
        e.insert("code".into(), Value::String("insufficient_quota".into()));
    }
}

/// 把一段话折成能放进 HTTP 头的可见 ASCII（Codex 读的就是头）。
///
/// 破折号/引号/省略号折成 ASCII，其余非可见 ASCII 丢弃，连续空白折成一个空格
/// （且不在开头），超过 [`PROMO_MOST`] 时截到最后一个空格，末尾标点去掉。
pub fn promo_words(msg: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for ch in msg.chars() {
        let ch = match ch {
            '\u{2014}' | '\u{2013}' | '\u{2212}' => '-',
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2026}' => {
                out.push_str("...");
                space = false;
                continue;
            }
            other => other,
        };
        if ch.is_whitespace() {
            if !space && !out.is_empty() {
                out.push(' ');
            }
            space = true;
            continue;
        }
        if !('\u{21}'..='\u{7e}').contains(&ch) {
            continue;
        }
        space = false;
        out.push(ch);
    }
    if out.len() > PROMO_MOST {
        // 只在字符边界上截：上面只留下了 ASCII，所以字节下标即字符下标。
        out.truncate(PROMO_MOST);
        if let Some(i) = out.rfind(' ') {
            if v649_promo_space_cut(i) {
                out.truncate(i);
            }
        }
    }
    out.trim_end_matches([' ', '.', ',', ';', ':']).to_string()
}

/// 一次远 429 该怎么回：改好的错误体 + 要加的头。
pub struct Said {
    /// 要发出去的错误体；没改动时就是传进来的那份。
    pub body: Vec<u8>,
    /// 要在响应上加的头（`x-should-retry` 一定在，促销文案可能不在）。
    pub headers: Vec<(&'static str, String)>,
}

/// 按 `shape` 把这份远 429 的拒绝重新说一遍，让客户端立刻结束这一轮。
///
/// `body` 不是「顶层有 `error` 对象」的形状时，体原样返回（只是照样加头）。
/// `codex_header` 表示进来的请求自己就带了 `x-codex-*` 头——那种情况下 Codex
/// 显示的是它自己的话，不该再塞 [`PROMO_MOST`] 那段。
pub fn end_turn_said(
    shape: Shape,
    body: &[u8],
    wait_secs: u64,
    now_unix: i64,
    codex_header: bool,
) -> Said {
    let mut headers: Vec<(&'static str, String)> = vec![("x-should-retry", "false".to_string())];
    // 体太大就别重说了：只加头（客户端仍然会停，因为头先于状态码被读到）。
    if body.len() > FAR_BODY_MOST {
        return Said {
            body: body.to_vec(),
            headers,
        };
    }
    let Ok(Value::Object(mut top)) = serde_json::from_slice::<Value>(body) else {
        return Said {
            body: body.to_vec(),
            headers,
        };
    };
    let Some(Value::Object(e)) = top.get_mut("error") else {
        return Said {
            body: body.to_vec(),
            headers,
        };
    };
    match shape {
        Shape::Anthropic => {
            // Anthropic 只认状态码与 error.type；加个头就够了，体不动。
            return Said {
                body: body.to_vec(),
                headers,
            };
        }
        Shape::Gemini => {
            let already = e.get("details").and_then(Value::as_array).is_some_and(|d| {
                d.iter()
                    .any(|x| x.get("@type").and_then(Value::as_str) == Some(GEMINI_RETRY_INFO))
            });
            if !already {
                let details = e
                    .entry("details")
                    .or_insert_with(|| Value::Array(Vec::new()));
                if let Value::Array(arr) = details {
                    arr.push(serde_json::json!({
                        "@type": GEMINI_RETRY_INFO,
                        "retryDelay": format!("{wait_secs}s"),
                    }));
                }
            }
        }
        Shape::Responses => {
            if let Some(t) = e.get("type").and_then(Value::as_str) {
                if CODEX_OUT_TYPES.contains(&t) {
                    // 上游自己说的话，Codex 本来就认，别改。
                    return Said {
                        body: body.to_vec(),
                        headers,
                    };
                }
            }
            e.insert("type".into(), Value::String("usage_limit_reached".into()));
            // v0.2.519：`Retry-After` 极端值（秒数超 i64 / 接近 i64::MAX）时旧的
            // `now_unix + wait_secs as i64` 会回绕成负数或 debug 下 panic，且反序列化
            // 出来的巨型秒数会被塞进 `resets_in_seconds`。改为饱和加、秒数钳到 i64::MAX。
            let wait_i64 = v584_wait_secs_i64(wait_secs);
            e.insert(
                "resets_at".into(),
                Value::Number(now_unix.saturating_add(wait_i64).into()),
            );
            e.insert(
                "resets_in_seconds".into(),
                Value::Number(wait_i64.into()),
            );
            // Codex 把 plan_type 与 code 都当字符串读；有一个不是，它就把整条
            // 错误当 RetryLimit 去重试，等于白做。
            let plan_ok = e.get("plan_type").and_then(Value::as_str).is_some();
            if !plan_ok {
                e.remove("plan_type");
            }
            quota_code(e);
            if !codex_header {
                if let Some(msg) = e.get("message").and_then(Value::as_str) {
                    if !msg.is_empty() {
                        let promo = promo_words(msg);
                        if !promo.is_empty() {
                            headers.push(("x-codex-promo-message", promo));
                        }
                    }
                }
            }
        }
        Shape::Chat => quota_code(e),
    }
    match serde_json::to_vec(&Value::Object(top)) {
        Ok(mut out) => {
            out.push(b'\n');
            Said { body: out, headers }
        }
        Err(_) => Said {
            body: body.to_vec(),
            headers,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn far_body(shape: Shape, msg: &str) -> Vec<u8> {
        let mut e = Map::new();
        e.insert("message".into(), Value::String(msg.into()));
        let mut top = Map::new();
        top.insert("error".into(), Value::Object(e));
        let mut out = serde_json::to_vec(&Value::Object(top)).unwrap();
        // shape 只影响后面怎么改，这里只要是个合法的顶层 error 对象就够了。
        let _ = shape;
        out.push(b'\n');
        out
    }

    #[test]
    fn only_waits_past_five_minutes_are_far() {
        assert_eq!(far_wait(None), None);
        assert_eq!(far_wait(Some(0)), None);
        assert_eq!(far_wait(Some(60)), None);
        assert_eq!(far_wait(Some(FAR_WAIT_SECS)), None);
        assert_eq!(far_wait(Some(FAR_WAIT_SECS + 1)), Some(301));
        assert_eq!(far_wait(Some(221_106)), Some(221_106));
    }

    #[test]
    fn chat_gains_insufficient_quota_and_should_not_retry() {
        let body = far_body(Shape::Chat, "all accounts are out for the week");
        let said = end_turn_said(Shape::Chat, &body, 3600, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["code"], "insufficient_quota");
        assert_eq!(v["error"]["message"], "all accounts are out for the week");
        assert_eq!(said.headers[0], ("x-should-retry", "false".to_string()));
        // Chat 没有促销头
        assert_eq!(said.headers.len(), 1);
    }

    #[test]
    fn an_existing_code_is_kept() {
        let body = br#"{"error":{"message":"x","code":"rate_limit_exceeded"}}"#;
        let said = end_turn_said(Shape::Chat, body, 3600, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["code"], "rate_limit_exceeded");
    }

    #[test]
    fn responses_says_usage_limit_reached_with_a_reset_time() {
        let body = far_body(Shape::Responses, "weekly limit reached");
        let said = end_turn_said(Shape::Responses, &body, 3600, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["type"], "usage_limit_reached");
        assert_eq!(v["error"]["resets_at"], 1_700_003_600i64);
        assert_eq!(v["error"]["resets_in_seconds"], 3600);
        assert_eq!(v["error"]["code"], "insufficient_quota");
        // 没有 x-codex-* 头时也要给促销文案
        let promo = said
            .headers
            .iter()
            .find(|(k, _)| *k == "x-codex-promo-message")
            .map(|(_, v)| v.as_str());
        assert_eq!(promo, Some("weekly limit reached"));
    }

    #[test]
    fn a_codex_type_is_left_exactly_as_it_came() {
        let body = br#"{"error":{"type":"usage_limit_reached","message":"weekly"}}"#;
        let said = end_turn_said(Shape::Responses, body, 3600, 1_700_000_000, false);
        assert_eq!(said.body, body.to_vec());
        assert_eq!(said.headers, vec![("x-should-retry", "false".to_string())]);
    }

    #[test]
    fn a_codex_caller_gets_no_promo_message() {
        let body = far_body(Shape::Responses, "weekly limit reached");
        let said = end_turn_said(Shape::Responses, &body, 3600, 1_700_000_000, true);
        assert!(!said
            .headers
            .iter()
            .any(|(k, _)| *k == "x-codex-promo-message"));
    }

    #[test]
    fn responses_drops_a_non_string_plan_type() {
        let body = br#"{"error":{"message":"m","plan_type":42}}"#;
        let said = end_turn_said(Shape::Responses, body, 3600, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert!(v["error"].get("plan_type").is_none());
        assert_eq!(v["error"]["type"], "usage_limit_reached");
    }

    #[test]
    fn gemini_gains_a_retry_info_once() {
        let body = far_body(Shape::Gemini, "quota");
        let said = end_turn_said(Shape::Gemini, &body, 7200, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        let details = v["error"]["details"].as_array().unwrap();
        assert_eq!(details.len(), 1);
        assert_eq!(details[0]["@type"], GEMINI_RETRY_INFO);
        assert_eq!(details[0]["retryDelay"], "7200s");

        // 已经有了就别再加一条
        let once = serde_json::to_vec(&v).unwrap();
        let again = end_turn_said(Shape::Gemini, &once, 7200, 1_700_000_000, false);
        let v2: Value = serde_json::from_slice(&again.body).unwrap();
        assert_eq!(v2["error"]["details"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn anthropic_only_gains_the_header() {
        let body = far_body(Shape::Anthropic, "cap");
        let said = end_turn_said(Shape::Anthropic, &body, 3600, 1_700_000_000, false);
        assert_eq!(said.body, body.to_vec());
        assert_eq!(said.headers, vec![("x-should-retry", "false".to_string())]);
    }

    #[test]
    fn a_body_without_an_error_object_is_kept_whole() {
        for body in [
            &br#"{"message":"nope"}"#[..],
            &br#"not json at all"#[..],
            &br#"{"error":"just a string"}"#[..],
            &b""[..],
        ] {
            let said = end_turn_said(Shape::Chat, body, 3600, 1_700_000_000, false);
            assert_eq!(said.body, body.to_vec());
            assert_eq!(said.headers[0].0, "x-should-retry");
        }
    }

    #[test]
    fn a_huge_body_is_sent_as_it_came() {
        let mut body = vec![b' '; FAR_BODY_MOST];
        body.extend_from_slice(br#"{"error":{"message":"x"}}"#);
        let said = end_turn_said(Shape::Chat, &body, 3600, 1_700_000_000, false);
        assert_eq!(said.body, body);
        assert_eq!(said.headers[0].0, "x-should-retry");
    }

    #[test]
    fn promo_words_keeps_only_visible_ascii() {
        assert_eq!(
            promo_words("You\u{2019}ve hit \u{201c}your\u{201d} limit\u{2026}"),
            "You've hit \"your\" limit"
        );
        // 中文整段丢弃，只剩 ASCII
        assert_eq!(promo_words("额度用完了 quota"), "quota");
        // 连续空白折成一个，且不在开头
        assert_eq!(promo_words("  a \n\t b  "), "a b");
        // 末尾标点去掉
        assert_eq!(promo_words("done."), "done");
        assert_eq!(promo_words(""), "");
    }

    #[test]
    fn promo_words_cuts_a_long_message_at_a_space() {
        let long = format!("{} tail", "a".repeat(PROMO_MOST));
        let got = promo_words(&long);
        assert!(got.len() <= PROMO_MOST);
        assert!(!got.ends_with(' '));
        // 只在后半段找最后一个空格，避免截成很短的一段
        assert_eq!(got, "a".repeat(PROMO_MOST));
    }

    // ---- §4.412：farreset.rs 三个纯测试直测 far_wait/quota_code/promo_words 的直接边角、end_turn_said 的大小与形状守卫及 Gemini details 追加，以及 Responses/Chat 字段改写与促销头边界 ----
    #[test]
    fn far_wait_quota_code_and_promo_words_direct_edges() {
        assert_eq!(far_wait(None), None);
        assert_eq!(far_wait(Some(0)), None);
        assert_eq!(far_wait(Some(299)), None);
        assert_eq!(far_wait(Some(FAR_WAIT_SECS)), None);
        assert_eq!(far_wait(Some(FAR_WAIT_SECS + 1)), Some(FAR_WAIT_SECS + 1));
        assert_eq!(far_wait(Some(u64::MAX)), Some(u64::MAX));

        let mut e = Map::new();
        e.insert("keep".into(), Value::String("v".into()));
        quota_code(&mut e);
        assert_eq!(
            e.get("code").and_then(Value::as_str),
            Some("insufficient_quota")
        );
        assert_eq!(e.get("keep").and_then(Value::as_str), Some("v"));
        assert_eq!(e.len(), 2);
        // 非空字符串 code 原样保留。
        for kept in ["rate_limit_exceeded", "x", " "] {
            let mut e = Map::new();
            e.insert("code".into(), Value::String(kept.into()));
            quota_code(&mut e);
            assert_eq!(e.get("code").and_then(Value::as_str), Some(kept));
        }
        // 空串与非字符串 code 都补成 insufficient_quota。
        for bad in [
            Value::String(String::new()),
            Value::Null,
            Value::Bool(true),
            serde_json::json!(42),
            serde_json::json!({"a": 1}),
            serde_json::json!(["x"]),
        ] {
            let mut e = Map::new();
            e.insert("code".into(), bad.clone());
            quota_code(&mut e);
            assert_eq!(
                e.get("code"),
                Some(&Value::String("insufficient_quota".into())),
                "{bad:?}"
            );
        }

        // promo_words：破折号/引号/省略号折成 ASCII。
        assert_eq!(promo_words("a\u{2014}b\u{2013}c\u{2212}d"), "a-b-c-d");
        assert_eq!(
            promo_words("\u{2018}x\u{2019} \u{201c}y\u{201d}"),
            "'x' \"y\""
        );
        assert_eq!(promo_words("a\u{2026}b"), "a...b");
        assert_eq!(promo_words("a\u{2026} b"), "a... b");
        assert_eq!(promo_words("a \u{2026} b"), "a ... b");
        assert_eq!(promo_words("a  \u{2026}  b"), "a ... b");
        assert_eq!(promo_words("\u{2026}"), "");
        assert_eq!(promo_words("done\u{2026}"), "done");
        // 可见 ASCII 原样保留，连续空白折成一个且不留开头。
        assert_eq!(promo_words(" \t\n a \r\n b  "), "a b");
        assert_eq!(promo_words("a\u{a0}b"), "a b");
        assert_eq!(promo_words("a\u{200b}b"), "ab");
        assert_eq!(promo_words("a\x07b"), "ab");
        assert_eq!(promo_words("a!b?c"), "a!b?c");
        // 末尾 空格 . , ; : 一起去掉。
        assert_eq!(promo_words("a. , ;:"), "a");
        assert_eq!(promo_words("a... "), "a");
        assert_eq!(promo_words("a!!!"), "a!!!");
        assert_eq!(
            promo_words(" \u{989d}\u{5ea6}\u{7528}\u{5b8c}\u{4e86} "),
            ""
        );
        assert_eq!(promo_words("   "), "");
        // 截断：先截到 600，再在 >300 的最后一个空格处截。
        let dense = "a".repeat(PROMO_MOST + 1);
        assert_eq!(promo_words(&dense), "a".repeat(PROMO_MOST));
        let space_at_half = format!(
            "{} {} {}",
            "a".repeat(300),
            "b".repeat(299),
            "c".repeat(100)
        );
        assert_eq!(
            promo_words(&space_at_half),
            format!("{} {}", "a".repeat(300), "b".repeat(299))
        );
        let space_after_half = format!("{} {}", "a".repeat(301), "b".repeat(400));
        assert_eq!(promo_words(&space_after_half), "a".repeat(301));
        let two_spaces = format!(
            "{} {} {}",
            "a".repeat(250),
            "b".repeat(120),
            "c".repeat(300)
        );
        // 600 字节截断处落在 c 段，rfind 是 371 (>300)，停在 b 段后。
        assert_eq!(
            promo_words(&two_spaces),
            format!("{} {}", "a".repeat(250), "b".repeat(120))
        );
        // 省略号把长度顶过 600，再截回并去掉尾巴的点。
        let ellipsis_over = format!("{}\u{2026}", "a".repeat(PROMO_MOST - 1));
        assert_eq!(promo_words(&ellipsis_over), "a".repeat(PROMO_MOST - 1));
    }

    #[test]
    fn end_turn_said_guards_and_gemini_details_direct_edges() {
        let only_header = vec![("x-should-retry", "false".to_string())];
        // 非法 JSON / 非对象顶层 / error 不是对象：体原样，头照加。
        for raw in [
            &b"not json"[..],
            &b"[]"[..],
            &b"null"[..],
            &b"\"str\""[..],
            &b"42"[..],
            &b"{}"[..],
            &br#"{"error":null}"#[..],
            &br#"{"error":[]}"#[..],
            &br#"{"error":"s"}"#[..],
            &br#"{"error":7}"#[..],
            &br#"{"message":"no error"}"#[..],
            &b""[..],
        ] {
            for shape in [
                Shape::Chat,
                Shape::Responses,
                Shape::Anthropic,
                Shape::Gemini,
            ] {
                let said = end_turn_said(shape, raw, 3600, 1_700_000_000, false);
                assert_eq!(said.body, raw.to_vec(), "{shape:?} {raw:?}");
                assert_eq!(said.headers, only_header, "{shape:?} {raw:?}");
            }
        }
        // Anthropic：合法 error 对象也不改体。
        let raw = br#"{"error":{"message":"cap","type":"rate_limit_error"}}"#;
        let said = end_turn_said(Shape::Anthropic, raw, 7200, 1_700_000_000, false);
        assert_eq!(said.body, raw.to_vec());
        assert_eq!(said.headers, only_header);

        // 恰好 FAR_BODY_MOST 字节：仍可解析，会被改写并补换行。
        let prefix = br#"{"error":{"pad":""#;
        let suffix = br#""}}"#;
        let pad = FAR_BODY_MOST - prefix.len() - suffix.len();
        let mut exact = Vec::new();
        exact.extend_from_slice(prefix);
        exact.extend_from_slice("x".repeat(pad).as_bytes());
        exact.extend_from_slice(suffix);
        assert_eq!(exact.len(), FAR_BODY_MOST);
        let said = end_turn_said(Shape::Chat, &exact, 3600, 1_700_000_000, false);
        assert_ne!(said.body, exact);
        assert_eq!(said.body.last(), Some(&b'\n'));
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["code"], "insufficient_quota");
        assert_eq!(v["error"]["pad"].as_str().unwrap().len(), pad);
        // 多 1 字节：整包原样。
        let mut over = exact.clone();
        over.push(b' ');
        assert_eq!(over.len(), FAR_BODY_MOST + 1);
        let said = end_turn_said(Shape::Chat, &over, 3600, 1_700_000_000, false);
        assert_eq!(said.body, over);
        assert_eq!(said.headers, only_header);
        // 顶层多余字段保留（改写后重新序列化）。
        let raw = br#"{"id":"req","error":{"message":"m"}}"#;
        let said = end_turn_said(Shape::Chat, raw, 3600, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["id"], "req");
        assert_eq!(v["error"]["message"], "m");

        // Gemini：缺 details 时新建数组；retryDelay 用传入秒数。
        let raw = br#"{"error":{"message":"quota","status":"RESOURCE_EXHAUSTED"}}"#;
        let said = end_turn_said(Shape::Gemini, raw, 0, 1_700_000_000, false);
        assert_eq!(said.headers, only_header);
        assert_eq!(said.body.last(), Some(&b'\n'));
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["status"], "RESOURCE_EXHAUSTED");
        assert_eq!(
            v["error"]["details"],
            serde_json::json!([{"@type": GEMINI_RETRY_INFO, "retryDelay": "0s"}])
        );
        // 已有其他 details 项：追加在尾部，原项不动。
        let raw = br#"{"error":{"message":"q","details":[{"@type":"other","x":1}]}}"#;
        let said = end_turn_said(Shape::Gemini, raw, 301, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        let details = v["error"]["details"].as_array().unwrap();
        assert_eq!(details.len(), 2);
        assert_eq!(details[0]["@type"], "other");
        assert_eq!(details[1]["@type"], GEMINI_RETRY_INFO);
        assert_eq!(details[1]["retryDelay"], "301s");
        // 已有 RetryInfo（不在第一位也算）：不重复追加。
        let raw = br#"{"error":{"details":[{"@type":"other"},{"@type":"type.googleapis.com/google.rpc.RetryInfo","retryDelay":"9s"}]}}"#;
        let said = end_turn_said(Shape::Gemini, raw, 999, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        let details = v["error"]["details"].as_array().unwrap();
        assert_eq!(details.len(), 2);
        assert_eq!(details[1]["retryDelay"], "9s");
        // @type 不是该值（含非字符串）时仍会追加。
        let raw = br#"{"error":{"details":[{"@type":42},{"type":"type.googleapis.com/google.rpc.RetryInfo"}]}}"#;
        let said = end_turn_said(Shape::Gemini, raw, 5, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["details"].as_array().unwrap().len(), 3);
        // details 不是数组：原样不动，也不 panic，体仍重新序列化补换行。
        for raw in [
            &br#"{"error":{"details":"x"}}"#[..],
            &br#"{"error":{"details":null}}"#[..],
            &br#"{"error":{"details":{"@type":"type.googleapis.com/google.rpc.RetryInfo"}}}"#[..],
            &br#"{"error":{"details":7}}"#[..],
        ] {
            let said = end_turn_said(Shape::Gemini, raw, 600, 1_700_000_000, false);
            assert_eq!(said.headers, only_header);
            let before: Value = serde_json::from_slice(raw).unwrap();
            let after: Value = serde_json::from_slice(&said.body).unwrap();
            assert_eq!(after, before, "{raw:?}");
            assert_eq!(said.body.last(), Some(&b'\n'));
        }
    }

    #[test]
    fn end_turn_said_responses_chat_and_promo_header_direct_edges() {
        let only_header = vec![("x-should-retry", "false".to_string())];
        // Responses：两种 Codex 自带类型都整包原样。
        for t in CODEX_OUT_TYPES {
            let body = format!(r#"{{"error":{{"type":"{t}","message":"weekly"}}}}"#);
            let said = end_turn_said(
                Shape::Responses,
                body.as_bytes(),
                3600,
                1_700_000_000,
                false,
            );
            assert_eq!(said.body, body.as_bytes(), "{t}");
            assert_eq!(said.headers, only_header, "{t}");
        }
        // 其他 string type / 非字符串 type 都被改写。
        for t in [r#""rate_limit_exceeded""#, "42", "null", "true"] {
            let body = format!(r#"{{"error":{{"type":{t},"message":"hi"}}}}"#);
            let said = end_turn_said(
                Shape::Responses,
                body.as_bytes(),
                3600,
                1_700_000_000,
                false,
            );
            let v: Value = serde_json::from_slice(&said.body).unwrap();
            assert_eq!(v["error"]["type"], "usage_limit_reached", "{t}");
        }
        // 字段改写：type 覆盖旧值，resets_at/resets_in_seconds 按传入时间与等待算，
        // plan_type 字符串保留，code 非空保留。
        let body = br#"{"error":{"type":"x","resets_at":1,"resets_in_seconds":2,"plan_type":"pro","code":"kept","message":"weekly limit","extra":true}}"#;
        let said = end_turn_said(Shape::Responses, body, 3600, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["type"], "usage_limit_reached");
        assert_eq!(v["error"]["resets_at"], 1_700_003_600i64);
        assert_eq!(v["error"]["resets_in_seconds"], 3600);
        assert_eq!(v["error"]["plan_type"], "pro");
        assert_eq!(v["error"]["code"], "kept");
        assert_eq!(v["error"]["extra"], true);
        assert_eq!(v["error"]["message"], "weekly limit");
        assert_eq!(
            said.headers,
            vec![
                ("x-should-retry", "false".to_string()),
                ("x-codex-promo-message", "weekly limit".to_string()),
            ]
        );
        // plan_type 空串算字符串保留；非字符串被删除。
        for (pt, kept) in [
            ("\"\"", true),
            ("42", false),
            ("null", false),
            ("true", false),
            ("[]", false),
        ] {
            let body = format!(r#"{{"error":{{"message":"m","plan_type":{pt}}}}}"#);
            let said = end_turn_said(Shape::Responses, body.as_bytes(), 301, 1_700_000_000, true);
            let v: Value = serde_json::from_slice(&said.body).unwrap();
            assert_eq!(v["error"].get("plan_type").is_some(), kept, "{pt}");
            assert_eq!(v["error"]["resets_at"], 1_700_000_301i64);
            assert_eq!(v["error"]["resets_in_seconds"], 301);
            assert_eq!(said.headers, only_header, "codex_header=true");
        }
        // 缺 plan_type 也没有；空串/非字符串 code 都补 insufficient_quota。
        let body = br#"{"error":{"message":"m"}}"#;
        let said = end_turn_said(Shape::Responses, body, 0, -5, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert!(v["error"].get("plan_type").is_none());
        assert_eq!(v["error"]["code"], "insufficient_quota");
        assert_eq!(v["error"]["resets_at"], -5);
        assert_eq!(v["error"]["resets_in_seconds"], 0);
        assert_eq!(
            said.headers,
            vec![
                ("x-should-retry", "false".to_string()),
                ("x-codex-promo-message", "m".to_string()),
            ]
        );
        let body = br#"{"error":{"code":42,"message":"m"}}"#;
        let said = end_turn_said(Shape::Responses, body, 3600, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["code"], "insufficient_quota");
        let body = br#"{"error":{"code":"","message":"m"}}"#;
        let said = end_turn_said(Shape::Responses, body, 3600, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["code"], "insufficient_quota");
        // 文案为空/全空白/纯中文/非字符串/缺失：不产生促销头。
        for body in [
            &br#"{"error":{"message":""}}"#[..],
            &br#"{"error":{"message":"   \t\n"}}"#[..],
            &br#"{"error":{"message":"\u989d\u5ea6\u7528\u5b8c\u4e86"}}"#[..],
            &br#"{"error":{"message":42}}"#[..],
            &br#"{"error":{"other":"m"}}"#[..],
        ] {
            let said = end_turn_said(Shape::Responses, body, 3600, 1_700_000_000, false);
            assert_eq!(said.headers, only_header, "{body:?}");
        }
        // 文案被折成可见 ASCII 后非空才加头，正文原样保留。
        let body = br#"{"error":{"message":"You\u2019ve hit \u201cyour\u201d limit\u2026"}}"#;
        let said = end_turn_said(Shape::Responses, body, 3600, 1_700_000_000, false);
        assert_eq!(
            said.headers,
            vec![
                ("x-should-retry", "false".to_string()),
                (
                    "x-codex-promo-message",
                    "You've hit \"your\" limit".to_string()
                ),
            ]
        );
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(
            v["error"]["message"],
            "You\u{2019}ve hit \u{201c}your\u{201d} limit\u{2026}"
        );

        // Chat：只补 code，其余字段保留；不给促销头；输出带换行。
        let body = br#"{"id":"r1","error":{"message":"quota gone","code":"","other":7}}"#;
        let said = end_turn_said(Shape::Chat, body, 3600, 1_700_000_000, false);
        assert_eq!(said.headers, only_header);
        assert_eq!(said.body.last(), Some(&b'\n'));
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["id"], "r1");
        assert_eq!(v["error"]["code"], "insufficient_quota");
        assert_eq!(v["error"]["message"], "quota gone");
        assert_eq!(v["error"]["other"], 7);
        // Chat 已有 code 保留、无 code 补上。
        let body = br#"{"error":{"code":"limit","message":"m"}}"#;
        let said = end_turn_said(Shape::Chat, body, 3600, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["code"], "limit");
        let body = br#"{"error":{"message":"m"}}"#;
        let said = end_turn_said(Shape::Chat, body, 3600, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["code"], "insufficient_quota");
        assert_eq!(said.headers, only_header);
    }

    #[test]
    fn responses_saturates_extreme_wait_seconds_and_reset_time() {
        // v0.2.519：Retry-After 为极大秒数 / 超大整数时 resets_at 不回绕。
        let body = far_body(Shape::Responses, "weekly limit");
        // 秒数 > i64::MAX：resets_at 饱和到 i64::MAX，resets_in_seconds 钳到 i64::MAX，不 panic。
        let said = end_turn_said(Shape::Responses, &body, u64::MAX, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["resets_at"], i64::MAX);
        assert_eq!(v["error"]["resets_in_seconds"], i64::MAX);
        assert_eq!(v["error"]["type"], "usage_limit_reached");
        // now_unix 接近 i64::MAX 时饱和不回绕成负数。
        let said = end_turn_said(Shape::Responses, &body, 3600, i64::MAX - 10, true);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["resets_at"], i64::MAX);
        assert_eq!(v["error"]["resets_in_seconds"], 3600);
        // 反序列化进来超出 i64::MAX 的整数（serde_json 会当 f64，不能 as i64 回绕）：
        let huge = br#"{"error":{"message":"m","resets_in_seconds":18446744073709551615}}"#;
        let said = end_turn_said(Shape::Responses, huge, 301, 1_700_000_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["resets_at"], 1_700_000_301i64);
        assert_eq!(v["error"]["resets_in_seconds"], 301);
        // 负的 now_unix 保持原算术语义（饱和加只影响极端正值）。
        let said = end_turn_said(Shape::Responses, &body, 300, -1_000, false);
        let v: Value = serde_json::from_slice(&said.body).unwrap();
        assert_eq!(v["error"]["resets_at"], -700);
    }

    // ---- v0.2.584：wait_secs → i64 饱和转纯函数（逐条手算） ----
    #[test]
    fn v584_wait_secs_i64_matches_inline_and_saturates() {
        // 常规小值与边界：原样转 i64。
        assert_eq!(v584_wait_secs_i64(0), 0);
        assert_eq!(v584_wait_secs_i64(1), 1);
        assert_eq!(v584_wait_secs_i64(300), 300);
        assert_eq!(v584_wait_secs_i64(3600), 3600);
        // i64::MAX = 9223372036854775807：恰好可表示，原样返回。
        assert_eq!(v584_wait_secs_i64(i64::MAX as u64), i64::MAX);
        // i64::MAX + 1 与 u64::MAX：超出即封顶 i64::MAX。
        assert_eq!(v584_wait_secs_i64(i64::MAX as u64 + 1), i64::MAX);
        assert_eq!(v584_wait_secs_i64(u64::MAX), i64::MAX);
    }

    // ---- v0.2.649：促销文案截断空格回切阈值 `i > PROMO_MOST / 2` 抽成纯函数 ----
    #[test]
    fn v649_promo_space_cut_matches_inline_and_edges() {
        use super::{v649_promo_space_cut, PROMO_MOST};
        // 先复算旧内联公式对照（若干真实入参）。
        for i in [0usize, 1, 299, 300, 301, 599, 600, 601, usize::MAX - 1, usize::MAX] {
            let old = i > PROMO_MOST / 2;
            assert_eq!(v649_promo_space_cut(i), old, "{i}");
        }
        // PROMO_MOST = 600，半程 = 300：严格大于 300 才切。
        assert_eq!(PROMO_MOST, 600);
        assert!(!v649_promo_space_cut(0));
        assert!(!v649_promo_space_cut(1));
        assert!(!v649_promo_space_cut(299));
        assert!(!v649_promo_space_cut(300));
        assert!(v649_promo_space_cut(301));
        assert!(v649_promo_space_cut(600));
        // 极大值不溢出，仍为真。
        assert!(v649_promo_space_cut(usize::MAX - 1));
        assert!(v649_promo_space_cut(usize::MAX));
        // JSON 对象里取字段断言布尔结果。
        let obj = serde_json::json!({
            "at_half": v649_promo_space_cut(300),
            "over_half": v649_promo_space_cut(301),
            "max": v649_promo_space_cut(usize::MAX),
        });
        assert_eq!(obj["at_half"].as_bool(), Some(false));
        assert_eq!(obj["over_half"].as_bool(), Some(true));
        assert_eq!(obj["max"].as_bool(), Some(true));
    }
}
