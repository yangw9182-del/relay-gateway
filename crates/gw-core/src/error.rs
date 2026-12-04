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
        }
    }

    /// 是否值得换下一个账号重试。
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
}
