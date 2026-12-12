//! 错误分类：把上游 HTTP 响应/异常映射成可调度决策的类别。
//!
//! 分类结果直接决定"这个账号要不要冷却、冷却多久、会不会被摘除"，
//! 是调度可靠性的地基，因此放在纯逻辑层并单独测试。

/// 错误类别。决定冷却策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrKind {
    /// 401/403 密钥失效（注意：403 也可能是"无该模型权限"，需先过模型词检测）
    Auth,
    /// 429 限速
    Rate,
    /// 超时/连接失败（多半是代理挂了）
    Net,
    /// 5xx 或其它 HTTP 错误
    Upstream,
    /// 无余额/额度不足
    NoBalance,
    /// 该账号不提供此模型（权限/无渠道），非密钥问题
    Model,
    /// 200 但内容是假的（SPA 登录页 / 错误壳 / 空正文）
    FakeSuccess,
    /// 客户端请求本身有问题
    Client,
    /// 上游内容安全拒答（prompt/输出被站方过滤，不是账号或客户端的错）
    Refusal,
}

impl ErrKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrKind::Auth => "auth",
            ErrKind::Rate => "rate",
            ErrKind::Net => "net",
            ErrKind::Upstream => "upstream",
            ErrKind::NoBalance => "nobal",
            ErrKind::Model => "model",
            ErrKind::FakeSuccess => "fake",
            ErrKind::Client => "client",
            ErrKind::Refusal => "refusal",
        }
    }

    /// 是否值得换下一个账号重试。
    ///
    /// 拒答是**内容**被拦，同一份 prompt 换账号可能过也可能不过，所以仍然重试；
    /// 但绝不能因此给账号记冷却（见 `state::apply_penalty`）。
    pub fn retryable(self) -> bool {
        !matches!(self, ErrKind::Client)
    }
}

/// 无余额/额度不足特征词。
pub const NOBAL_KEYWORDS: &[&str] = &[
    "insufficient_quota",
    "insufficient quota",
    "quota exceeded",
    "insufficient_user_quota",
    "user quota is not enough",
    "quota is not enough",
    "余额不足",
    "额度不足",
    "余额已用完",
    "余额为0",
    "无余额",
    "已欠费",
    "欠费",
    "余额已耗尽",
    "quota has been exhausted",
    "no balance",
    "balance exhausted",
    "请充值",
    "please recharge",
    "payment required",
    "预扣费",
    "扣费失败",
    "额度失败",
    "额度耗尽",
];

/// 限速语义：先排除它，否则 sensenova 这类把 429 的 code 写成 `insufficient_quota` 的站
/// 会被误判成无余额，把有余额的账号整天禁用。
pub const RATE_KEYWORDS: &[&str] = &[
    "tpm/rpm limit",
    "tpm limit",
    "rpm limit",
    "rate_limit",
    "rate limit",
    "too many requests",
    "限速",
    "速率限制",
];

/// "该账号不提供此模型"特征词。
pub const MODEL_UNAVAIL_KEYWORDS: &[&str] = &[
    "not available in the current token plan",
    "no available channel",
    "no available model instance",
    "model_not_found",
    "model is not found",
    "model not found",
    "unknown model",
    "model does not exist",
    "unsupported model",
    "not supported model",
    "模型不存在",
    "模型未找到",
    "模型不可用",
    "无可用渠道",
    "没有可用渠道",
    "当前分组",
    "分组无此模型",
    "模型无权限",
    "无模型权限",
    "分组不可用",
    "模型渠道",
];

/// 内容安全拒答：`code` / `type` 到"原因"的映射表。
///
/// 对齐上游 magpie `internal/gateway/fallback.go` 的 `filterReasons`。
/// 各站对"prompt/输出被安全策略拦截"的写法差异极大：
/// - OpenAI 系 chat：`finish_reason: "content_filter"`，xiaomi 写 `"content-filter"`
/// - 智谱：`finish_reason / code: "sensitive"`（另有 `1301` + 文案含「敏感」）
/// - 阿里 DashScope：`data_inspection_failed` / `DataInspectionFailed`
/// - InternLM：`content_check_rejected` / `content_check_error`
/// - StepFun：HTTP 451 + `censorship_blocked`
/// - Gemini：`SAFETY` / `PROHIBITED_CONTENT` / `BLOCKLIST` / `SPII` / `IMAGE_SAFETY`
pub const REFUSAL_CODE_REASONS: &[(&str, &str)] = &[
    ("refusal", "refusal"),
    ("content_filter", "content_filter"),
    ("content-filter", "content_filter"),
    ("content_policy_violation", "content_filter"),
    ("content_policy_rejected", "content_policy_rejected"),
    ("content_check_rejected", "content_filter"),
    ("content_check_error", "content_filter"),
    ("censorship_blocked", "censorship_blocked"),
    ("sensitive", "sensitive"),
    ("data_inspection_failed", "data_inspection_failed"),
    ("DataInspectionFailed", "data_inspection_failed"),
    ("SAFETY", "safety"),
    ("PROHIBITED_CONTENT", "safety"),
    ("BLOCKLIST", "safety"),
    ("SPII", "safety"),
    ("IMAGE_SAFETY", "safety"),
];

/// NVIDIA NIM 内容安全筛整句（`detail` / `message` / `error.message` / `error` 之一）。
const NIM_SCREENED: &str = "input rejected by content safety screening";

/// 上游 magpie 自己的拒答行（多级中转时套娃出现）。
const HIGH_RISK_REFUSAL: &str = "The request was rejected because it was considered high risk";

/// SenseNova / SenseTime 的拒答码（数字形态 `100041`，字符串形态同）。
const SENSETIME_REFUSAL_CODE: &str = "100041";

/// 复用的四个小正则（编译一次，长期持有）。
fn re_policy() -> &'static regex::Regex {
    static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| regex::Regex::new(r"^[a-z]+_policy$").expect("内置正则必须可编译"))
}

fn re_sensitive_code() -> &'static regex::Regex {
    static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| regex::Regex::new("SensitiveContentDetected$").expect("内置正则必须可编译"))
}

fn re_flagged() -> &'static regex::Regex {
    static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| regex::Regex::new(r"(?i)flagged|usage polic").expect("内置正则必须可编译"))
}

fn re_inappropriate_io() -> &'static regex::Regex {
    static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| {
        regex::Regex::new(r"(?i)\binappropriate input/output\b").expect("内置正则必须可编译")
    })
}

/// 把 JSON 里的 `code` / `type` 统一成可比对的字符串。
///
/// 数字只在「整数值且量级合理」时转成十进制（SenseTime 的 `100041` 是数字）；
/// `100041.5` 这类小数返回空串，避免把别的站的浮点编号当成拒答码。
fn code_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

/// 取 `message` 字段的可读文本（非字符串时序列化成紧凑 JSON）。
fn msg_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// 结构化判定：给定 code / type / message，返回拒答原因。
///
/// 判定顺序与上游 `policyRefusal` 一致：先查映射表，再查各站专用规则。
fn refusal_reason(code: &str, typ: &str, msg: &str) -> Option<String> {
    // code 为空时退回 type（OpenAI 系常把原因写在 type 上）。
    let key = if code.is_empty() { typ } else { code };
    if let Some((_, reason)) = REFUSAL_CODE_REASONS.iter().find(|(k, _)| *k == key) {
        return Some((*reason).to_string());
    }
    // Factory 一类 `bio_policy` / `cyber_policy`：小写字母 + `_policy`。
    if re_policy().is_match(key) {
        return Some(key.to_string());
    }
    // 火山方舟 `SensitiveContentDetected`。
    if re_sensitive_code().is_match(key) {
        return Some(key.to_string());
    }
    // 智谱：`1301` 且文案含「敏感」。
    if key == "1301" && msg.contains("敏感") {
        return Some("sensitive".to_string());
    }
    // OpenAI 系：`invalid_prompt` 且文案提到 flagged / usage policy。
    if key == "invalid_prompt" && re_flagged().is_match(msg) {
        return Some(key.to_string());
    }
    // 高风控整句（前后空白忽略）。
    if msg.trim() == HIGH_RISK_REFUSAL {
        return Some("high risk".to_string());
    }
    // SenseTime：必须是它自己的 100041 + 自己的文案，两个条件缺一不可。
    if code == SENSETIME_REFUSAL_CODE && re_inappropriate_io().is_match(msg) {
        return Some(SENSETIME_REFUSAL_CODE.to_string());
    }
    None
}

/// 是否内容安全拒答。
///
/// 结构化优先：能解析成 JSON 就只看 `error` 对象（或顶层）的 `code` / `type` /
/// `message`，绝不扫整段正文 —— 否则「400 报文里引用了这些词」「模型回答里复述了
/// 这段 JSON」都会被误判成拒答，进而把一个好账号的失败当成内容问题。
///
/// 解析失败时（调用方有时传的是拼接文本）退回**整句**匹配，仍然比裸词严格：
/// - `input rejected by content safety screening` 必须整句出现
/// - `100041` 必须与 `inappropriate input/output` 同时出现
pub fn detect_refusal(text: &str) -> Option<String> {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(text.trim()) {
        let Some(obj) = v.as_object() else {
            return None;
        };
        // NIM 的筛选句式只认字符串字段且要求整句匹配（`detail` 是数组时是
        // FastAPI 的输入回显，不是拒答）。
        for path in ["detail", "message", "error"] {
            let Some(slot) = obj.get(path) else { continue };
            match slot {
                serde_json::Value::String(s) => {
                    let t = s.trim().trim_end_matches('.');
                    if t.eq_ignore_ascii_case(NIM_SCREENED) {
                        return Some("content_safety".to_string());
                    }
                }
                serde_json::Value::Object(e) => {
                    if let Some(serde_json::Value::String(s)) = e.get("message") {
                        let t = s.trim().trim_end_matches('.');
                        if t.eq_ignore_ascii_case(NIM_SCREENED) {
                            return Some("content_safety".to_string());
                        }
                    }
                }
                _ => {}
            }
        }
        // 有 error 对象就整体取它的三元组，否则用顶层。
        let src = obj.get("error").and_then(|e| e.as_object()).unwrap_or(obj);
        let code = src.get("code").map(code_text).unwrap_or_default();
        let typ = src.get("type").map(code_text).unwrap_or_default();
        let msg = src.get("message").map(msg_text).unwrap_or_default();
        // 解析成功就以结构化结果为准：绝不再退回扫全文，否则「报文里引用了这些词」
        // 「模型回答里复述这段 JSON」都会被当成拒答。
        return refusal_reason(&code, &typ, &msg);
    }
    // 解析失败时（调用方有时传的是拼接文本，如 `{error} {整个响应}`）退回**整句**
    // 匹配，仍然比裸词严格：
    // - `input rejected by content safety screening` 必须整句出现
    // - `100041` 必须与 `inappropriate input/output` 同时出现
    let lower = text.to_lowercase();
    if lower.contains(NIM_SCREENED) {
        return Some("content_safety".to_string());
    }
    if lower.contains(SENSETIME_REFUSAL_CODE) && lower.contains("inappropriate input/output") {
        return Some(SENSETIME_REFUSAL_CODE.to_string());
    }
    // 拼接文本里也可能带 code（如 `{"code":"data_inspection_failed"} {...}`）
    REFUSAL_CODE_REASONS
        .iter()
        .find(|(k, _)| k.len() > 6 && lower.contains(&k.to_lowercase()))
        .map(|(_, reason)| (*reason).to_string())
}

fn contains_any(haystack: &str, needles: &[&str]) -> Option<String> {
    let h = haystack.to_lowercase();
    needles
        .iter()
        .find(|kw| h.contains(&kw.to_lowercase()))
        .map(|kw| (*kw).to_string())
}

/// 是否限速语义。
pub fn detect_rate(text: &str) -> Option<String> {
    contains_any(text, RATE_KEYWORDS)
}

/// 是否无余额/额度不足。限速语义优先排除。
pub fn detect_nobal(text: &str) -> Option<String> {
    if detect_rate(text).is_some() {
        return None;
    }
    contains_any(text, NOBAL_KEYWORDS)
}

/// 是否"该账号不提供此模型"。
pub fn detect_model_unavailable(text: &str) -> Option<String> {
    contains_any(text, MODEL_UNAVAIL_KEYWORDS)
}

/// 判定上游可疑正文：HTTP 200 但其实是假的。
///
/// 公益站常见三种假成功：SPA 登录页、JSON 错误壳、流式回非 SSE。
pub fn detect_bad_upstream(content_type: &str, body: &[u8], stream: bool) -> Option<&'static str> {
    let ct = content_type.to_lowercase();
    let text = String::from_utf8_lossy(&body);
    let head = text.trim_start();

    if head.starts_with("<!DOCTYPE") || head.starts_with("<!doctype") || head.starts_with("<html")
    {
        return Some("上游返回 HTML 页面（多半是登录页/网关页），不是 API 响应");
    }
    if ct.contains("text/html") {
        return Some("上游 Content-Type 为 text/html，不是 API 响应");
    }
    if stream && !ct.contains("text/event-stream") && head.starts_with('{') {
        return Some("流式请求但上游返回的是普通 JSON，客户端会一直等不到数据");
    }
    if head.is_empty() && !stream {
        return Some("上游空响应");
    }
    None
}

/// 综合判定一次失败尝试的类别。
///
/// `status` 为 0 表示网络层失败（超时/连接被拒）。
pub fn classify(status: u16, body_text: &str) -> ErrKind {
    if status == 0 {
        return ErrKind::Net;
    }
    // 关键词判定先于状态码：很多站把 `无该模型` 写成 403，按 auth 会把好账号标废。
    if let Some(_kw) = detect_model_unavailable(body_text) {
        if matches!(status, 400 | 403 | 404 | 422) {
            return ErrKind::Model;
        }
    }
    if let Some(_kw) = detect_nobal(body_text) {
        if matches!(status, 400 | 402 | 403 | 429 | 500 | 503) {
            return ErrKind::NoBalance;
        }
    }
    // 内容安全拒答：必须在 Auth 之前判定。Factory 的 `content_policy_rejected` 是
    // 一个 403，按 auth 处理会把好账号标成密钥失效；StepFun 用 451。
    if let Some(_kw) = detect_refusal(body_text) {
        if matches!(status, 400 | 403 | 422 | 451) {
            return ErrKind::Refusal;
        }
    }
    match status {
        401 | 403 => ErrKind::Auth,
        408 | 504 => ErrKind::Net,
        429 => ErrKind::Rate,
        400..=499 => ErrKind::Upstream,
        _ => ErrKind::Upstream,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 模型不可用优先于鉴权() {
        let body = r#"{"error":{"message":"该分组无可用渠道"}}"#;
        assert_eq!(classify(403, body), ErrKind::Model);
    }

    #[test]
    fn 限速不被误判成无余额() {
        let body = r#"{"error":{"code":"insufficient_quota","message":"tpm/rpm limit exceeded"}}"#;
        assert_eq!(detect_nobal(body), None);
        assert_eq!(classify(429, body), ErrKind::Rate);
    }

    #[test]
    fn 真无余额() {
        let body = r#"{"error":{"message":"余额不足，请充值"}}"#;
        assert_eq!(classify(402, body), ErrKind::NoBalance);
    }

    #[test]
    fn 网络层() {
        assert_eq!(classify(0, ""), ErrKind::Net);
        assert_eq!(classify(504, ""), ErrKind::Net);
    }

    #[test]
    fn 假成功三种形态() {
        assert!(detect_bad_upstream("text/html", b"<!DOCTYPE html><html>", false).is_some());
        assert!(detect_bad_upstream("application/json", b"", false).is_some());
        assert!(
            detect_bad_upstream("application/json", b"{\"error\":1}", true).is_some(),
            "流式请求收到普通 JSON 应判假成功"
        );
        assert!(detect_bad_upstream("text/event-stream", b"data: {}\n\n", true).is_none());
    }

    #[test]
    fn 拒答_sensetime_两种形态() {
        let wrapped = r#"{"error":{"code":100041,"message":"Inappropriate input/output rejected for security reasons","type":"invalid_request_error"}}"#;
        assert_eq!(classify(400, wrapped), ErrKind::Refusal);
        assert_eq!(detect_refusal(wrapped).as_deref(), Some("100041"));
        // 同上，但顶层就是 error 内容（有的站在网关层扒掉了外层）
        let bare = r#"{"code":100041,"message":"Inappropriate input/output rejected for security reasons"}"#;
        assert_eq!(classify(400, bare), ErrKind::Refusal);
        // 字符串形态的 code 同理
        let as_str = r#"{"error":{"code":"100041","message":"Inappropriate input/output rejected"}}"#;
        assert_eq!(classify(400, as_str), ErrKind::Refusal);
    }

    #[test]
    fn 拒答_sensetime_反例不误判() {
        // 别的 vendor 也用 100041，但文案不是它那句 → 不算拒答
        let other = r#"{"error":{"code":100041,"message":"请求参数缺失"}}"#;
        assert_eq!(detect_refusal(other), None);
        // 只有「Inappropriate」没有 code → 不算
        let no_code = r#"{"error":{"message":"Inappropriate input/output rejected"}}"#;
        assert_eq!(detect_refusal(no_code), None);
        // 词出现在别的 code 下 → 不算
        let other_code = r#"{"error":{"code":40001,"message":"Inappropriate input/output rejected"}}"#;
        assert_eq!(detect_refusal(other_code), None);
        // 400 报文里引用这些词（例如 stop sequence 报错）→ 不算
        let quoted = r#"{"error":{"message":"stop sequence 不能包含 Inappropriate input/output 这类词"}}"#;
        assert_eq!(detect_refusal(quoted), None);
        // 小数形态的 100041.5 → 不算
        let frac = r#"{"error":{"code":100041.5,"message":"Inappropriate input/output rejected"}}"#;
        assert_eq!(detect_refusal(frac), None);
    }

    #[test]
    fn 拒答_nim_三种形态() {
        let detail = r#"{"type":"about:blank","title":"Unprocessable Entity","status":422,"detail":"input rejected by content safety screening"}"#;
        assert_eq!(classify(422, detail), ErrKind::Refusal);
        let err_msg = r#"{"error":{"message":"Input rejected by content safety screening."}}"#;
        assert_eq!(detect_refusal(err_msg).as_deref(), Some("content_safety"));
        let err_str = r#"{"error":"input rejected by content safety screening"}"#;
        assert_eq!(detect_refusal(err_str).as_deref(), Some("content_safety"));
    }

    #[test]
    fn 拒答_nim_反例不误判() {
        // detail 是数组（FastAPI 的输入回显）→ 不算
        let arr = r#"{"detail":[{"loc":["body","messages"],"msg":"input rejected by content safety screening"}]}"#;
        assert_eq!(detect_refusal(arr), None);
        // 只拒输出（`^input` 锚）→ 不算
        let output = r#"{"detail":"output rejected by content safety screening"}"#;
        assert_eq!(detect_refusal(output), None);
        // 模型回答里复述这句话 → 结构上没有 error/detail 字段，不算
        let answer = r#"{"choices":[{"message":{"content":"input rejected by content safety screening 是什么意思？"}}]}"#;
        assert_eq!(detect_refusal(answer), None);
    }

    #[test]
    fn 拒答_code_映射表() {
        for code in [
            "content_filter",
            "content-filter",
            "content_policy_violation",
            "content_check_rejected",
            "content_check_error",
            "sensitive",
            "data_inspection_failed",
            "DataInspectionFailed",
            "censorship_blocked",
            "content_policy_rejected",
        ] {
            let body = format!(r#"{{"error":{{"code":"{code}","message":"blocked"}}}}"#);
            assert_eq!(classify(400, &body), ErrKind::Refusal, "code={code}");
        }
        // Gemini 的 finishReason 也会以 code 形式出现
        for code in ["SAFETY", "PROHIBITED_CONTENT", "BLOCKLIST", "SPII", "IMAGE_SAFETY"] {
            let body = format!(r#"{{"error":{{"code":"{code}"}}}}"#);
            assert_eq!(detect_refusal(&body).as_deref(), Some("safety"), "code={code}");
        }
        // type 位置上的原因也要认（OpenAI 系常把 code 留空）
        let by_type = r#"{"error":{"type":"content_filter","message":"flagged"}}"#;
        assert_eq!(detect_refusal(by_type).as_deref(), Some("content_filter"));
    }

    #[test]
    fn 拒答_各站专用规则() {
        // Factory 的 *_policy
        let policy = r#"{"error":{"code":"bio_policy","message":"denied"}}"#;
        assert_eq!(detect_refusal(policy).as_deref(), Some("bio_policy"));
        // 火山方舟
        let ark = r#"{"error":{"code":"SensitiveContentDetected"}}"#;
        assert_eq!(detect_refusal(ark).as_deref(), Some("SensitiveContentDetected"));
        // 智谱 1301 必须配「敏感」文案
        let zhipu = r#"{"error":{"code":1301,"message":"系统检测到输入或生成内容可能包含不安全或敏感内容"}}"#;
        assert_eq!(detect_refusal(zhipu).as_deref(), Some("sensitive"));
        let zhipu_no = r#"{"error":{"code":1301,"message":"参数错误"}}"#;
        assert_eq!(detect_refusal(zhipu_no), None);
        // OpenAI invalid_prompt
        let invalid = r#"{"error":{"code":"invalid_prompt","message":"Your request was flagged by our usage policies"}}"#;
        assert_eq!(detect_refusal(invalid).as_deref(), Some("invalid_prompt"));
        // 高风控整句
        let high = r#"{"error":{"message":"The request was rejected because it was considered high risk"}}"#;
        assert_eq!(detect_refusal(high).as_deref(), Some("high risk"));
    }

    #[test]
    fn 拒答_不影响鉴权与限速() {
        // 普通 401 仍走 Auth
        assert_eq!(classify(401, r#"{"error":{"message":"invalid api key"}}"#), ErrKind::Auth);
        // 普通 429 仍走 Rate
        assert_eq!(classify(429, r#"{"error":{"message":"too many requests"}}"#), ErrKind::Rate);
        // 拒答仍可换号重试（沿用 retryable 语义）
        assert!(ErrKind::Refusal.retryable());
    }
}
