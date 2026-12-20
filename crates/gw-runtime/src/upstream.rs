//! 上游客户端：真正把请求发出去，并在"假成功"上把关。
//!
//! 三个可靠性要点（都是生产环境踩出来的）：
//!
//! 1. **首字节确认**：连接建立 ≠ 能出字。SSE 必须读到第一个完整事件（`\n\n`）才算成功，
//!    否则客户端会收到一条空流、界面永远停在"规划下一步"。
//! 2. **假成功识别**：公益站常见 `200 + SPA 登录页`、`200 + JSON 错误壳`、
//!    `流式请求回普通 JSON`。三种都必须拦截换号，绝不能透传给客户端。
//! 3. **超时分离**：流式按"首字节 20s"掐，非流式按"整包 150s"掐，
//!    死站不占着连接白等。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use futures_util::stream::BoxStream as FutBoxStream;
use futures_util::StreamExt;
use gw_core::error::{classify, detect_bad_upstream, ErrKind};
use parking_lot::RwLock;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

/// 伪装成浏览器时的 UA（部分站按 UA 拒绝 SDK 直连）。
pub const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
     Chrome/131.0.0.0 Safari/537.36";

/// 按代理缓存的客户端条目上限。
///
/// 每个客户端自带连接池与 TLS 会话缓存（常驻约几十 KB 起，连接多时上 MB）。
/// 代理池几百上千个出口时，逐个建客户端会一路吃内存且永不释放；这里给个硬上限，
/// 超过就整体清空重建——被清掉的下次请求会重建，只是多一次握手，不会出错。
const PROXY_CLIENT_MAX: usize = 128;

/// 客户端池：直连一个，每个代理一个。
///
/// reqwest 的代理是客户端级配置，换代理只能换客户端；这里按代理地址缓存，
/// 让"同一代理的后续请求"仍然复用连接与 TLS 会话。
pub struct HttpPool {
    direct: Arc<reqwest::Client>,
    by_proxy: RwLock<HashMap<String, Arc<reqwest::Client>>>,
    /// §4.236：代理 URL 非法/构建失败时被迫回退直连的累计次数。
    /// 回退本身保留（不能把整条请求打挂），但这意味着本机出口 IP 会暴露给上游，
    /// 必须可观测——之前只有一条 warn 日志，用户和 `/api/sys/status` 都看不见。
    fallback_direct: AtomicU64,
}

impl HttpPool {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            direct: Arc::new(build_client(None)?),
            by_proxy: RwLock::new(HashMap::new()),
            fallback_direct: AtomicU64::new(0),
        })
    }

    /// 代理构建失败、被迫走直连的累计次数（启动以来）。
    pub fn fallback_direct_count(&self) -> u64 {
        self.fallback_direct.load(Ordering::Relaxed)
    }

    /// 取该代理对应的客户端；`None`/空 为直连。
    pub fn client(&self, proxy: Option<&str>) -> Arc<reqwest::Client> {
        match proxy.map(str::trim).filter(|p| !p.is_empty()) {
            None => self.direct.clone(),
            Some(p) => {
                if let Some(c) = self.by_proxy.read().get(p) {
                    return c.clone();
                }
                let c = Arc::new(build_client(Some(p)).unwrap_or_else(|e| {
                    self.fallback_direct.fetch_add(1, Ordering::Relaxed);
                    tracing::warn!(proxy = %p, error = %e, "代理客户端构建失败，回退直连（本机出口 IP 将暴露给上游）");
                    build_client(None).expect("直连客户端必然可建")
                }));
                {
                    let mut w = self.by_proxy.write();
                    // 有界：条目满则整体清空（无淘汰链表，代价只是一次重新握手）。
                    if w.len() >= PROXY_CLIENT_MAX {
                        w.clear();
                    }
                    w.insert(p.to_string(), c.clone());
                }
                c
            }
        }
    }
}

fn build_client(proxy: Option<&str>) -> anyhow::Result<reqwest::Client> {
    let mut b = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        // 空闲连接 45s 就回收：原 90s 下每个代理客户端最多攒 8 条空闲连接，
        // 128 个代理客户端叠加起来是常驻几十 MB 的隐患，而 45s 对复用小流量请求仍够用。
        .pool_idle_timeout(Duration::from_secs(45))
        .pool_max_idle_per_host(8)
        .tcp_keepalive(Duration::from_secs(60))
        // ── HTTP/2 指纹对齐（不更换 TLS 栈时能做到的部分）──
        // Chrome 用 6MB 初始流窗口 + 自适应流控，h2 默认只有 64KB。这个差异
        // 会被部分 WAF 当作"非浏览器客户端"信号；而且 64KB 窗口在长上下文
        // 大响应时会反复等窗口，吞吐也更差。两边都受益。
        .http2_adaptive_window(true)
        .http2_initial_stream_window_size(6 * 1024 * 1024)
        .http2_initial_connection_window_size(15 * 1024 * 1024)
        // HTTP/1.1 头名保持小写（与 Chrome 一致）——这是 hyper 默认行为，
        // 不要调 `.http1_title_case_headers()`（那个会把头名变成 Title-Case）。
        // 不继承系统代理：走不走代理由配置逐组决定
        .no_proxy();
    if let Some(p) = proxy {
        b = b.proxy(reqwest::Proxy::all(p)?);
    }
    Ok(b.build()?)
}

/// 指纹能力清单：给 `/api/settings/masking` 与文档用的自述。
///
/// 说明一件容易被误解的事：**TLS 握手指纹（JA3/JA4）本进程无法伪造**。
/// reqwest 走 rustls，ClientHello 的扩展顺序、曲线偏好、ALPS 等都是编译期固定的，
/// 改不了。所以"浏览器模式"能做到的是 HTTP 层自洽（UA / Sec-CH-UA / Sec-Fetch /
/// Accept-Encoding / 头顺序 / HTTP2 窗口），让站点在应用层看起来像 Chrome；
/// 若某站直接校验 JA3，只有换 BoringSSL 级客户端（rquest/impit）才能绕过，
/// 那是替换整个 HTTP 栈的量级，不在本进程范围内。
pub const FINGERPRINT_CAPS: &[(&str, &str)] = &[
    ("ua_pool", "按账号稳定分配 Chrome 大版本，UA/sec-ch-ua 自洽"),
    ("client_hints", "sec-ch-ua / sec-ch-ua-mobile / sec-ch-ua-platform"),
    ("fetch_metadata", "sec-fetch-site / sec-fetch-mode / sec-fetch-dest / priority"),
    ("encoding", "accept-encoding 只声明本端可解：gzip, deflate, br"),
    ("http2", "自适应流控 + 6MB 流窗口 + 15MB 连接窗口（对齐 Chrome）"),
    ("sdk_mode", "非浏览器模式带全套 x-stainless-*（lang/os/arch/runtime/timeout/retry-count）"),
    ("tls_ja3", "不支持：rustls 指纹固定，需要 BoringSSL 级客户端"),
];

/// 一次上游调用的请求参数。
pub struct UpstreamRequest<'a> {
    pub url: &'a str,
    pub api_key: &'a str,
    /// 已序列化的请求体（模型名已改写为目标站写法）
    pub body: Bytes,
    pub stream: bool,
    /// 代理（`http://ip:port` / `socks5://ip:port`）
    pub proxy: Option<String>,
    /// 首字节超时
    pub first_byte_timeout: Duration,
    /// 整包超时（非流式 / 流式读完的硬上限）
    pub total_timeout: Duration,
    /// 浏览器伪装请求头
    pub browser_headers: bool,
    /// 该账号固定使用的 (openai-python 版本, CPython 版本)。
    ///
    /// 由 `gw_core::fingerprint::account_profile` 按账号名稳定分配——同一个账号
    /// 每次都报同一台机器，多账号在站方看来是不同设备。
    pub sdk_version: (String, String),
    /// 是否带 `content-type`（GET /models 之类无体请求必须不带）
    pub has_body: bool,
    /// 额外请求头（组级透传）
    pub extra_headers: Vec<(String, String)>,
}

impl<'a> UpstreamRequest<'a> {
    pub fn new(url: &'a str, api_key: &'a str, body: Bytes, stream: bool) -> Self {
        Self {
            url,
            api_key,
            body,
            stream,
            proxy: None,
            first_byte_timeout: Duration::from_secs(if stream { 20 } else { 150 }),
            total_timeout: Duration::from_secs(if stream { 300 } else { 150 }),
            browser_headers: false,
            sdk_version: (
                gw_core::fingerprint::CLIENT_PROFILES[0].0.to_string(),
                gw_core::fingerprint::CLIENT_PROFILES[0].1.to_string(),
            ),
            has_body: true,
            extra_headers: Vec::new(),
        }
    }
}

/// 上游返回：要么是可以通过的响应，要么是一个已归类的错误。
pub enum UpstreamOutcome {
    /// 非流式，正文已读全
    Json {
        body: Bytes,
        content_type: String,
        status: u16,
        ms: u64,
    },
    /// 流式，首事件已确认。
    /// `head` 是已经读到的前缀（必须先写给客户端），`rest` 是剩余字节流。
    Stream {
        head: Bytes,
        rest: BoxStream,
        content_type: String,
        ms: u64,
    },
    Fail {
        kind: ErrKind,
        status: u16,
        detail: String,
        ms: u64,
        /// 上游 `Retry-After` 头解析出的秒数（429/503 时用于决定冷却时长）。
        retry_after: Option<u64>,
        /// 非 2xx 时的原始错误体（限 64 KiB）。
        ///
        /// §4.239 用：报文里写着「一次最多收多少字节」时，要靠原始字节才读得准
        /// （`detail` 已被截断成人读文本）。流式/连接层失败没有可读正文，一律 `None`。
        raw: Option<Bytes>,
    },
}

impl UpstreamOutcome {
    pub fn is_ok(&self) -> bool {
        !matches!(self, UpstreamOutcome::Fail { .. })
    }
}

/// 把 `name: value` 塞进头部表（名字/值非法则静默丢弃，绝不因一个脏头整单失败）。
fn put(h: &mut HeaderMap, name: &str, value: &str) {
    if let (Ok(n), Ok(v)) = (
        HeaderName::from_bytes(name.as_bytes()),
        HeaderValue::from_str(value),
    ) {
        h.insert(n, v);
    }
}

/// 组装请求头。
///
/// 默认走 **SDK 指纹**：与官方 `openai-python` 逐字一致的头部组合 + 该账号固定
/// 的 SDK/CPython 版本号。这不是"锦上添花"——实测 `modelgateai.com` 之类的新 API
/// 站，只要 UA 不是 `OpenAI/Python x.y.z` 或者 `Accept-Encoding` 形状不对，就会把
/// 请求体里的 model 读成空值，回一句 `model name cannot be empty`，让整条重试链
/// 白白烧掉一轮上游额度。早先用 `dsh-gateway/1.0 (rust)` 打真实站，命中的全是
/// 这个 400。
///
/// 组配置 `browser_headers=true` 时改用浏览器头（部分站的 WAF 拦 SDK 头）。
fn build_headers(req: &UpstreamRequest<'_>) -> HeaderMap {
    let mut h = HeaderMap::new();
    put(
        &mut h,
        "accept",
        if req.stream {
            "text/event-stream"
        } else {
            "application/json"
        },
    );
    if req.browser_headers {
        // 每个账号一个稳定的 Chrome 大版本：UA / Sec-CH-UA / accept-language 三者自洽，
        // 多个账号在站方看来是"不同版本的 Chrome"，而不是同一台机器换 key 刷额度。
        let seed = format!("{}/{}", req.sdk_version.0, req.sdk_version.1);
        let ua = gw_core::fingerprint::browser_user_agent(&seed);
        let hint = gw_core::fingerprint::sec_ch_ua(&seed);
        put(&mut h, "user-agent", &ua);
        put(&mut h, "accept", "application/json, text/plain, */*");
        put(&mut h, "accept-language", "zh-CN,zh;q=0.9,en;q=0.8");
        put(&mut h, "sec-ch-ua", &hint);
        put(&mut h, "sec-ch-ua-mobile", "?0");
        put(&mut h, "sec-ch-ua-platform", "\"Windows\"");
        // 补全 fetch 元数据组与压缩编码声明。Chrome 对普通 fetch/XHR 一律带 sec-fetch-* 三件套，
        // 缺了反而比多带更显眼：新版 WAF 会拿 sec-fetch-* 做"是不是真浏览器"的判定。
        // accept-encoding 只声明本端真能解的 gzip/deflate/br，不谎报 zstd —— 谎报会让上游回
        // zstd 而本端解不开，整条链路直接报错。
        put(&mut h, "accept-encoding", "gzip, deflate, br");
        put(&mut h, "sec-fetch-site", "same-origin");
        put(&mut h, "sec-fetch-mode", "cors");
        put(&mut h, "sec-fetch-dest", "empty");
        put(&mut h, "priority", "u=1, i");
    } else {
        let (ver, pyver) = (&req.sdk_version.0, &req.sdk_version.1);
        put(&mut h, "user-agent", &format!("OpenAI/Python {ver}"));
        put(&mut h, "accept-encoding", "gzip, deflate");
        put(&mut h, "connection", "keep-alive");
        put(&mut h, "x-stainless-lang", "python");
        put(&mut h, "x-stainless-package-version", ver);
        put(&mut h, "x-stainless-os", "Windows");
        put(&mut h, "x-stainless-arch", "x64");
        put(&mut h, "x-stainless-runtime", "CPython");
        put(&mut h, "x-stainless-runtime-version", pyver);
        put(&mut h, "x-stainless-async", "false");
        put(&mut h, "x-stainless-retry-count", "0");
        // 真实 SDK 每条请求都带 x-stainless-timeout；少了会被指纹系统判成伪装。
        put(&mut h, "x-stainless-timeout", "600");
        // .stream() 助手才会带这个头，无条件带上反而是异常形状。
        if req.stream {
            put(&mut h, "x-stainless-helper-method", "stream");
        }
    }
    if req.has_body {
        put(&mut h, "content-type", "application/json");
    }
    for (k, v) in &req.extra_headers {
        put(&mut h, k, v);
    }
    h
}

/// 剩余流类型：错误统一转成 String，方便直接进响应体。
pub type BoxStream = FutBoxStream<'static, Result<Bytes, String>>;

/// SSE 首事件的最大读取字节（防某站一条事件就几十 KB 卡住首字节判定）
const HEAD_LIMIT: usize = 4096;

/// 把 reqwest 的字节流擦成 `BoxStream`。
fn boxed(
    s: impl futures_util::Stream<Item = Result<Bytes, reqwest::Error>> + Send + 'static,
) -> BoxStream {
    Box::pin(s.map(|r| r.map_err(|e| e.to_string())))
}

/// 发一次请求并做首字节 / 假成功判定。
pub async fn call(pool: &HttpPool, req: &UpstreamRequest<'_>) -> UpstreamOutcome {
    let t0 = Instant::now();
    let client = pool.client(req.proxy.as_deref());
    let mut headers = build_headers(req);
    let auth = format!("Bearer {}", req.api_key.trim());
    match HeaderValue::from_str(&auth) {
        Ok(v) => {
            headers.insert(reqwest::header::AUTHORIZATION, v);
        }
        Err(_) => {
            return UpstreamOutcome::Fail {
                kind: ErrKind::Client,
                status: 0,
                detail: "密钥含非法字符，无法放进请求头".into(),
                ms: t0.elapsed().as_millis() as u64,
                retry_after: None,
                raw: None,
            }
        }
    }

    let send = client
        .post(req.url)
        .headers(headers)
        .body(req.body.clone())
        .send();

    let resp = match tokio::time::timeout(req.first_byte_timeout, send).await {
        Err(_) => {
            return UpstreamOutcome::Fail {
                kind: ErrKind::Net,
                status: 0,
                detail: format!("上游 {} 秒内无响应（首字节超时）", req.first_byte_timeout.as_secs()),
                ms: t0.elapsed().as_millis() as u64,
                retry_after: None,
                raw: None,
            }
        }
        Ok(Err(e)) => {
            return UpstreamOutcome::Fail {
                // 连接阶段的失败（超时 / 拒绝 / DNS / TLS）一律归 Net：
                // 这些都不是上游给出的 HTTP 语义错误，重试与降级策略相同。
                kind: ErrKind::Net,
                status: 0,
                detail: format!("连接上游失败：{e}"),
                ms: t0.elapsed().as_millis() as u64,
                retry_after: None,
                raw: None,
            }
        }
        Ok(Ok(r)) => r,
    };

    let status = resp.status().as_u16();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();

    // 非 2xx：读完（限长）正文做错误分类
    if !(200..300).contains(&status) {
        // Retry-After 必须在移动 resp 前取出（read_limited 会消费掉它）。
        let retry_after = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_retry_after);
        let body = read_limited(resp, 64 * 1024).await;
        let text = String::from_utf8_lossy(&body);
        let kind = classify(status, &text);
        let detail = format!(
            "HTTP {status}：{}",
            truncate_chars(text.trim(), 300).replace('\n', " ")
        );
        return UpstreamOutcome::Fail {
            kind,
            status,
            detail,
            ms: t0.elapsed().as_millis() as u64,
            retry_after,
            raw: Some(body),
        };
    }

    // 2xx：按流式/非流式分别做首字节确认
    if req.stream {
        let mut stream = boxed(resp.bytes_stream());
        let mut head: Vec<u8> = Vec::with_capacity(HEAD_LIMIT);
        while head.len() < HEAD_LIMIT {
            match tokio::time::timeout(Duration::from_secs(20), stream.next()).await {
                Ok(Some(Ok(chunk))) => {
                    head.extend_from_slice(&chunk);
                    if head.ends_with(b"\n\n") || head.ends_with(b"\r\n\r\n") {
                        break;
                    }
                }
                Ok(Some(Err(_))) | Ok(None) => break,
                Err(_) => break, // 首事件等了 20s 还没到
            }
        }
        let ms = t0.elapsed().as_millis() as u64;
        if head.is_empty() {
            return UpstreamOutcome::Fail {
                kind: ErrKind::FakeSuccess,
                status,
                detail: "上游返回空流（200 但没有任何 SSE 事件）".into(),
                ms,
                retry_after: None,
                raw: None,
            };
        }
        if let Some(reason) = detect_bad_upstream(&content_type, &head, true) {
            return UpstreamOutcome::Fail {
                kind: ErrKind::FakeSuccess,
                status,
                detail: format!("假成功：{reason}"),
                ms,
                retry_after: None,
                raw: None,
            };
        }
        let head_text = String::from_utf8_lossy(&head).into_owned();
        if let Some(kind) = sse_error_kind(&head_text) {
            return UpstreamOutcome::Fail {
                kind,
                status,
                detail: format!("上游在流中返回错误：{}", truncate_chars(head_text.trim(), 300)),
                ms,
                retry_after: None,
                raw: None,
            };
        }
        UpstreamOutcome::Stream {
            head: Bytes::from(head),
            rest: stream,
            content_type,
            ms,
        }
    } else {
        // 非流式：整包读取，限长防内存爆掉
        let body = read_limited(resp, 32 * 1024 * 1024).await;
        let ms = t0.elapsed().as_millis() as u64;
        if let Some(reason) = detect_bad_upstream(&content_type, &body, false) {
            return UpstreamOutcome::Fail {
                kind: ErrKind::FakeSuccess,
                status,
                detail: format!("假成功：{reason}"),
                ms,
                retry_after: None,
                raw: None,
            };
        }
        let text = String::from_utf8_lossy(&body);
        match serde_json::from_str::<serde_json::Value>(&text) {
            Err(_) => {
                return UpstreamOutcome::Fail {
                    kind: ErrKind::FakeSuccess,
                    status,
                    detail: format!(
                        "上游返回的不是合法 JSON：{}",
                        truncate_chars(text.trim(), 200)
                    ),
                    ms,
                    retry_after: None,
                    raw: None,
                };
            }
            Ok(v) => {
                if let Some(kind) = json_error_kind(&v) {
                    return UpstreamOutcome::Fail {
                        kind,
                        status,
                        detail: format!(
                            "上游以 200 返回错误体：{}",
                            truncate_chars(text.trim(), 300)
                        ),
                        ms,
                        retry_after: None,
                        raw: None,
                    };
                }
                // 空壳正文：结构合法但正文只是站点话术
                if let Some(reason) = empty_content_reason(&v) {
                    return UpstreamOutcome::Fail {
                        kind: ErrKind::FakeSuccess,
                        status,
                        detail: reason,
                        ms,
                        retry_after: None,
                        raw: None,
                    };
                }
            }
        }
        UpstreamOutcome::Json {
            body,
            content_type,
            status,
            ms,
        }
    }
}

/// 解析 `Retry-After` 头：支持「秒数」与「HTTP-date」两种形式。
///
/// 站方大量使用 `Retry-After: 60` 这种秒数；少数用 RFC 7231 日期。
/// 解析失败或为过去时间一律返回 `None`（让调用方退回默认冷却）。
fn parse_retry_after(raw: &str) -> Option<u64> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(secs) = raw.parse::<u64>() {
        return Some(secs);
    }
    // HTTP-date 形如 `Wed, 21 Oct 2015 07:28:00 GMT`
    let dt = chrono::DateTime::parse_from_rfc2822(raw)
        .or_else(|_| chrono::DateTime::parse_from_rfc3339(raw))
        .ok()?;
    let now = chrono::Utc::now();
    let secs = (dt.with_timezone(&chrono::Utc) - now).num_seconds();
    if secs > 0 {
        Some(secs as u64)
    } else {
        None
    }
}

/// 从 SSE 文本里识别错误事件：有些站 200 + `data: {"error":...}`。
fn sse_error_kind(text: &str) -> Option<ErrKind> {
    for line in text.lines() {
        let line = line.trim();
        let Some(payload) = line.strip_prefix("data:") else {
            continue;
        };
        let payload = payload.trim();
        if payload.is_empty() || payload == "[DONE]" {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(payload) else {
            continue;
        };
        if let Some(kind) = json_error_kind(&v) {
            return Some(kind);
        }
    }
    None
}

/// JSON 体是不是错误壳。
fn json_error_kind(v: &serde_json::Value) -> Option<ErrKind> {
    let err = v.get("error");
    if err.is_none() {
        // 有些站把错误写成 {"success":false,"message":"..."}
        if v.get("success").and_then(|x| x.as_bool()) == Some(false) {
            let text = v.to_string();
            return Some(classify(400, &text));
        }
        return None;
    }
    let err = err.expect("已判空");
    let text = err.to_string() + &v.to_string();
    Some(classify(400, &text))
}

/// 非流式"空壳正文"：结构合法但正文只是站点错误话术。
fn empty_content_reason(v: &serde_json::Value) -> Option<String> {
    let choices = v.get("choices")?.as_array()?;
    let first = choices.first()?;
    let msg = first.get("message");
    let content = msg
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .unwrap_or("");
    let reasoning = msg
        .and_then(|m| m.get("reasoning_content"))
        .and_then(|c| c.as_str())
        .unwrap_or("");
    // 商汤等站把思考写进 `reasoning`（不是 `reasoning_content`），
    // 漏了它会把"正在思考、还没吐正文"的 200 回包误判为空壳。
    let thinking = msg
        .and_then(|m| m.get("reasoning"))
        .and_then(|c| c.as_str())
        .unwrap_or("");
    if !content.trim().is_empty()
        || !reasoning.trim().is_empty()
        || !thinking.trim().is_empty()
    {
        return None;
    }
    // 思考型模型短 max_tokens 时会把正文全吃进 reasoning，这种情况 reasoning 非空，已放过
    Some("上游返回 200 但正文为空（choices[0].message.content 为空）".into())
}

/// 限长读取上游正文，返回前 `limit` 字节。
///
/// `reqwest` 的 `text()` / `bytes()` / `json()` **都不设 body 上限**，
/// 一个坏上游（或中间透明代理）返回几 GB 正文就能把进程撑爆。
/// 凡是在反代/网关里直接读第三方上游响应体的地方，都应该走这里。
///
/// 语义：**遇流错误静默 break，返回已读部分**（不返回 `Result`）。
/// 这是刻意的——已读到的前缀对多数调用方（错误预览、探测、聚合）仍然可用，
/// 与其因为半个 chunk 的 IO 错误丢掉整份响应，不如降级返回。需要区分错误时
/// 请用 `gw-api` 里那份返回 `Result<String, String>` 的实现（`read_body_limited`）。
pub async fn read_limited(resp: reqwest::Response, limit: usize) -> Bytes {
    let mut out: Vec<u8> = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(Ok(chunk)) = stream.next().await {
        out.extend_from_slice(&chunk);
        if out.len() >= limit {
            out.truncate(limit);
            break;
        }
    }
    Bytes::from(out)
}

fn truncate_chars(s: &str, n: usize) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i >= n {
            out.push('…');
            break;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 流中错误事件能被识别() {
        let s = "data: {\"error\":{\"message\":\"余额不足\"}}\n\n";
        assert_eq!(sse_error_kind(s), Some(ErrKind::NoBalance));
        let s = "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n";
        assert_eq!(sse_error_kind(s), None);
    }

    #[test]
    fn 空壳正文被识别() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"choices":[{"message":{"content":""}}]}"#,
        )
        .unwrap();
        assert!(empty_content_reason(&v).is_some());

        let v: serde_json::Value = serde_json::from_str(
            r#"{"choices":[{"message":{"content":"","reasoning_content":"想"}}]}"#,
        )
        .unwrap();
        assert!(empty_content_reason(&v).is_none(), "思考型模型不该被误杀");
    }

    #[test]
    fn 错误壳被识别() {
        let v: serde_json::Value =
            serde_json::from_str(r#"{"success":false,"message":"生成失败"}"#).unwrap();
        assert!(json_error_kind(&v).is_some());
    }

    #[test]
    fn proxy_build_failure_falls_back_and_is_counted() {
        let pool = HttpPool::new().expect("direct client");
        assert_eq!(pool.fallback_direct_count(), 0, "new pool starts at zero");
        // 非法代理 URL（无 scheme/主机）→ build_client(Some) 返回 Err → 回退直连并计数。
        let _c = pool.client(Some("not a valid proxy url"));
        assert_eq!(pool.fallback_direct_count(), 1, "fallback must be observable");
        // 合法直连请求不增加计数。
        let _d = pool.client(None);
        assert_eq!(pool.fallback_direct_count(), 1);
    }

    #[test]
    fn retry_after_支持秒数与日期两种形式() {
        assert_eq!(parse_retry_after("60"), Some(60));
        assert_eq!(parse_retry_after(" 120 "), Some(120));
        // 过去的时间视为无效，交给默认冷却
        assert_eq!(parse_retry_after("Wed, 21 Oct 2015 07:28:00 GMT"), None);
        assert_eq!(parse_retry_after(""), None);
        assert_eq!(parse_retry_after("not-a-number"), None);
        // 未来 10 分钟（用 rfc3339 构造，避免本地时区差异导致的边界抖动）
        let future = (chrono::Utc::now() + chrono::Duration::seconds(600)).to_rfc3339();
        let got = parse_retry_after(&future).unwrap();
        assert!((590..=600).contains(&got), "got {got}");
    }
    // ---- §4.430：upstream.rs 三个纯测试直测请求默认值/两套请求头/头注入与截断、Retry-After/SSE/JSON 错误壳/空壳判定，以及本地 mock 下的非 2xx/流式/非流式 call/read_limited 异步路径 ----
    fn up_header(h: &HeaderMap, name: &str) -> Option<String> {
        h.get(name)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string())
    }

    #[test]
    fn upstream_request_defaults_headers_and_truncate_edges() {
        let url = "http://127.0.0.1:1/v1/chat/completions";
        let stream_req = UpstreamRequest::new(url, "sk-1", Bytes::from_static(b"{}"), true);
        assert_eq!(stream_req.url, url);
        assert_eq!(stream_req.api_key, "sk-1");
        assert_eq!(&stream_req.body[..], b"{}");
        assert!(stream_req.stream);
        assert!(stream_req.proxy.is_none());
        assert_eq!(stream_req.first_byte_timeout, Duration::from_secs(20));
        assert_eq!(stream_req.total_timeout, Duration::from_secs(300));
        assert!(!stream_req.browser_headers);
        assert_eq!(
            stream_req.sdk_version,
            (
                gw_core::fingerprint::CLIENT_PROFILES[0].0.to_string(),
                gw_core::fingerprint::CLIENT_PROFILES[0].1.to_string()
            )
        );
        assert!(stream_req.has_body);
        assert!(stream_req.extra_headers.is_empty());

        let plain_req = UpstreamRequest::new(url, "sk-1", Bytes::new(), false);
        assert_eq!(plain_req.first_byte_timeout, Duration::from_secs(150));
        assert_eq!(plain_req.total_timeout, Duration::from_secs(150));
        assert!(BROWSER_UA.contains("Windows NT 10.0"));
        assert!(BROWSER_UA.contains("Chrome/131.0.0.0"));
        assert!(FINGERPRINT_CAPS
            .iter()
            .any(|(k, v)| *k == "tls_ja3" && v.contains("不支持")));

        // SDK 指纹：流式带 helper-method，非流式不带；无鉴权头（call 里才插）
        let mut sdk = UpstreamRequest::new(url, "sk-1", Bytes::new(), true);
        sdk.sdk_version = ("2.54.0".into(), "3.12.7".into());
        let h = build_headers(&sdk);
        assert_eq!(
            up_header(&h, "accept").as_deref(),
            Some("text/event-stream")
        );
        assert_eq!(
            up_header(&h, "user-agent").as_deref(),
            Some("OpenAI/Python 2.54.0")
        );
        assert_eq!(
            up_header(&h, "accept-encoding").as_deref(),
            Some("gzip, deflate")
        );
        assert_eq!(up_header(&h, "connection").as_deref(), Some("keep-alive"));
        assert_eq!(up_header(&h, "x-stainless-lang").as_deref(), Some("python"));
        assert_eq!(
            up_header(&h, "x-stainless-package-version").as_deref(),
            Some("2.54.0")
        );
        assert_eq!(up_header(&h, "x-stainless-os").as_deref(), Some("Windows"));
        assert_eq!(up_header(&h, "x-stainless-arch").as_deref(), Some("x64"));
        assert_eq!(
            up_header(&h, "x-stainless-runtime").as_deref(),
            Some("CPython")
        );
        assert_eq!(
            up_header(&h, "x-stainless-runtime-version").as_deref(),
            Some("3.12.7")
        );
        assert_eq!(up_header(&h, "x-stainless-async").as_deref(), Some("false"));
        assert_eq!(
            up_header(&h, "x-stainless-retry-count").as_deref(),
            Some("0")
        );
        assert_eq!(up_header(&h, "x-stainless-timeout").as_deref(), Some("600"));
        assert_eq!(
            up_header(&h, "x-stainless-helper-method").as_deref(),
            Some("stream")
        );
        assert_eq!(
            up_header(&h, "content-type").as_deref(),
            Some("application/json")
        );
        assert!(up_header(&h, "authorization").is_none());

        let mut sdk_plain = UpstreamRequest::new(url, "sk-1", Bytes::new(), false);
        sdk_plain.sdk_version = ("2.54.0".into(), "3.12.7".into());
        sdk_plain.has_body = false;
        let h = build_headers(&sdk_plain);
        assert_eq!(up_header(&h, "accept").as_deref(), Some("application/json"));
        assert_eq!(
            up_header(&h, "user-agent").as_deref(),
            Some("OpenAI/Python 2.54.0")
        );
        assert!(up_header(&h, "x-stainless-helper-method").is_none());
        assert!(up_header(&h, "content-type").is_none());
        assert!(up_header(&h, "sec-ch-ua").is_none());

        // 浏览器头：UA/sec-ch-ua 与种子一致；extra 覆盖已有头、非法名/值静默丢弃
        let mut br = UpstreamRequest::new(url, "sk-1", Bytes::new(), true);
        br.browser_headers = true;
        br.sdk_version = ("2.54.0".into(), "3.12.7".into());
        br.has_body = false;
        br.extra_headers = vec![
            ("bad name".into(), "v".into()),
            ("x-bad-value".into(), "a\nb".into()),
            ("X-Extra".into(), "v1".into()),
            ("accept-language".into(), "en-US".into()),
        ];
        let seed = "2.54.0/3.12.7";
        let h = build_headers(&br);
        assert_eq!(
            up_header(&h, "accept").as_deref(),
            Some("application/json, text/plain, */*")
        );
        assert_eq!(
            up_header(&h, "accept-encoding").as_deref(),
            Some("gzip, deflate, br")
        );
        assert_eq!(up_header(&h, "accept-language").as_deref(), Some("en-US"));
        assert_eq!(
            up_header(&h, "user-agent").as_deref(),
            Some(gw_core::fingerprint::browser_user_agent(seed).as_str())
        );
        assert_eq!(
            up_header(&h, "sec-ch-ua").as_deref(),
            Some(gw_core::fingerprint::sec_ch_ua(seed).as_str())
        );
        assert_eq!(up_header(&h, "sec-ch-ua-mobile").as_deref(), Some("?0"));
        assert_eq!(
            up_header(&h, "sec-ch-ua-platform").as_deref(),
            Some("\"Windows\"")
        );
        assert_eq!(
            up_header(&h, "sec-fetch-site").as_deref(),
            Some("same-origin")
        );
        assert_eq!(up_header(&h, "sec-fetch-mode").as_deref(), Some("cors"));
        assert_eq!(up_header(&h, "sec-fetch-dest").as_deref(), Some("empty"));
        assert_eq!(up_header(&h, "priority").as_deref(), Some("u=1, i"));
        assert_eq!(up_header(&h, "x-extra").as_deref(), Some("v1"));
        assert!(up_header(&h, "x-bad-value").is_none());
        assert!(h.keys().all(|k| k.as_str() != "bad name"));
        assert!(up_header(&h, "content-type").is_none());
        assert!(up_header(&h, "connection").is_none());
        assert!(up_header(&h, "x-stainless-lang").is_none());
        assert!(up_header(&h, "x-stainless-helper-method").is_none());
        br.has_body = true;
        let h = build_headers(&br);
        assert_eq!(
            up_header(&h, "content-type").as_deref(),
            Some("application/json")
        );

        // put：同名（大小写不敏感）覆盖只留一个值
        let mut hm = HeaderMap::new();
        put(&mut hm, "x-a", "1");
        put(&mut hm, "X-A", "2");
        put(&mut hm, "bad name", "3");
        put(&mut hm, "x-b", "line\nbreak");
        assert_eq!(up_header(&hm, "x-a").as_deref(), Some("2"));
        assert_eq!(hm.get_all("x-a").iter().count(), 1);
        assert!(up_header(&hm, "x-b").is_none());

        // truncate_chars：n 为保留字符数，超长才补一个省略号
        assert_eq!(truncate_chars("", 0), "");
        assert_eq!(truncate_chars("abc", 3), "abc");
        assert_eq!(truncate_chars("abc", 10), "abc");
        assert_eq!(truncate_chars("abcd", 3), "abc…");
        assert_eq!(truncate_chars("a", 0), "…");
        assert_eq!(truncate_chars("中文测试", 2), "中文…");
        assert_eq!(truncate_chars("😀😀", 1), "😀…");

        // UpstreamOutcome::is_ok
        let ok = UpstreamOutcome::Json {
            body: Bytes::from_static(b"{}"),
            content_type: "application/json".into(),
            status: 200,
            ms: 1,
        };
        assert!(ok.is_ok());
        let bad = UpstreamOutcome::Fail {
            kind: ErrKind::Net,
            status: 0,
            detail: "x".into(),
            ms: 0,
            retry_after: None,
            raw: None,
        };
        assert!(!bad.is_ok());
    }

    #[test]
    fn upstream_retry_after_error_shell_and_empty_content_edges() {
        // Retry-After：秒数/前后空白/0/上界/负数/小数/非法/过去与未来日期
        assert_eq!(parse_retry_after("0"), Some(0));
        assert_eq!(parse_retry_after("  7  "), Some(7));
        assert_eq!(parse_retry_after("18446744073709551615"), Some(u64::MAX));
        assert_eq!(parse_retry_after("-5"), None);
        assert_eq!(parse_retry_after("1.5"), None);
        assert_eq!(parse_retry_after("   "), None);
        assert_eq!(parse_retry_after("Wed, 21 Oct 2015 07:28:00 GMT"), None);
        let past = (chrono::Utc::now() - chrono::Duration::seconds(120)).to_rfc2822();
        assert_eq!(parse_retry_after(&past), None);
        let future2822 = (chrono::Utc::now() + chrono::Duration::seconds(600)).to_rfc2822();
        let got = parse_retry_after(&future2822).expect("rfc2822 未来时间");
        assert!((590..=600).contains(&got), "got {got}");
        let future3339 = (chrono::Utc::now() + chrono::Duration::seconds(300)).to_rfc3339();
        let got = parse_retry_after(&future3339).expect("rfc3339 未来时间");
        assert!((290..=300).contains(&got), "got {got}");

        // sse_error_kind：只认 data: 行里可解析且命中错误壳的 JSON
        let sse: &[(&str, Option<ErrKind>)] = &[
            ("", None),
            ("event: message\ndata: {}\n\n", None),
            ("data: [DONE]\n\n", None),
            ("data: \n\n", None),
            ("data: not-json\n\n", None),
            (
                "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n",
                None,
            ),
            ("data: {\"success\":true}\n\n", None),
            (
                "data: {\"error\":{\"message\":\"余额不足\"}}\r\n\r\n",
                Some(ErrKind::NoBalance),
            ),
            (
                "data: {\"error\":\"quota exceeded\"}\n\n",
                Some(ErrKind::NoBalance),
            ),
            (
                "  data: {\"error\":{\"message\":\"模型不存在\"}}\n\n",
                Some(ErrKind::Model),
            ),
            (
                "data: {\"error\":{\"code\":\"content_filter\",\"message\":\"blocked\"}}\n\n",
                Some(ErrKind::Refusal),
            ),
            (
                "data: {\"success\":false,\"message\":\"生成失败\"}\n\n",
                Some(ErrKind::Upstream),
            ),
            (
                "data: {\"success\":false,\"message\":\"模型不存在\"}\n\n",
                Some(ErrKind::Model),
            ),
            ("data: {\"error\":null}\n\n", Some(ErrKind::Upstream)),
            (
                "data: {}\ndata: {\"error\":{\"message\":\"余额不足\"}}\n\n",
                Some(ErrKind::NoBalance),
            ),
        ];
        for (text, want) in sse {
            assert_eq!(sse_error_kind(text), *want, "sse={text:?}");
        }

        let v = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
        // json_error_kind：无 error 且 success 非 false → None；有 error 时优先于 success
        assert_eq!(json_error_kind(&v("{}")), None);
        assert_eq!(json_error_kind(&v("{\"choices\":[]}")), None);
        assert_eq!(
            json_error_kind(&v("{\"success\":true,\"message\":\"余额不足\"}")),
            None
        );
        assert_eq!(
            json_error_kind(&v("{\"success\":\"false\",\"message\":\"余额不足\"}")),
            None
        );
        assert_eq!(
            json_error_kind(&v("{\"success\":false,\"message\":\"余额不足\"}")),
            Some(ErrKind::NoBalance)
        );
        assert_eq!(
            json_error_kind(&v("{\"success\":false,\"message\":\"模型不存在\"}")),
            Some(ErrKind::Model)
        );
        assert_eq!(
            json_error_kind(&v("{\"success\":false,\"message\":\"生成失败\"}")),
            Some(ErrKind::Upstream)
        );
        assert_eq!(
            json_error_kind(&v("{\"error\":{\"message\":\"invalid api key\"}}")),
            Some(ErrKind::Upstream)
        );

        // empty_content_reason：只看 choices[0].message，content/reasoning_content/reasoning 任一非空白即放行
        let empty_detail = "上游返回 200 但正文为空（choices[0].message.content 为空）";
        for s in [
            "{}",
            "{\"choices\":{}}",
            "{\"choices\":[]}",
            "{\"choices\":[{\"message\":{\"content\":\"hi\"}}]}",
            "{\"choices\":[{\"message\":{\"content\":\"  x \",\"reasoning_content\":\"\"}}]}",
            "{\"choices\":[{\"message\":{\"content\":\"\",\"reasoning_content\":\"想\"}}]}",
            "{\"choices\":[{\"message\":{\"content\":\"\",\"reasoning\":\"思考\"}}]}",
        ] {
            assert_eq!(empty_content_reason(&v(s)), None, "should pass: {s}");
        }
        for s in [
            "{\"choices\":[{}]}",
            "{\"choices\":[{\"message\":{}}]}",
            "{\"choices\":[{\"message\":{\"content\":\"   \\t\\n \"}}]}",
            "{\"choices\":[{\"message\":{\"content\":\"\",\"reasoning_content\":\"  \",\"reasoning\":\"\\t\"}}]}",
            "{\"choices\":[{\"message\":{\"content\":123}}]}",
            "{\"choices\":[{\"message\":{\"content\":null}}]}",
            "{\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}",
            "{\"choices\":[{\"message\":{\"content\":\"\"}},{\"message\":{\"content\":\"second\"}}]}",
        ] {
            assert_eq!(empty_content_reason(&v(s)).as_deref(), Some(empty_detail), "should fail: {s}");
        }
    }

    struct UpReply {
        status: u16,
        ct: &'static str,
        body: Vec<u8>,
        extra: Vec<(&'static str, String)>,
        split_at: Option<usize>,
        gap_ms: u64,
    }

    fn up_reply(status: u16, ct: &'static str, body: &str) -> UpReply {
        UpReply {
            status,
            ct,
            body: body.as_bytes().to_vec(),
            extra: Vec::new(),
            split_at: None,
            gap_ms: 0,
        }
    }

    struct UpMock {
        url: String,
        seen: Arc<std::sync::Mutex<Vec<String>>>,
        handle: tokio::task::JoinHandle<()>,
    }

    async fn up_mock(replies: Vec<UpReply>) -> UpMock {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen2 = seen.clone();
        let handle = tokio::spawn(async move {
            for rep in replies {
                let Ok((mut sock, _)) = listener.accept().await else {
                    return;
                };
                let mut buf: Vec<u8> = Vec::new();
                let mut tmp = [0u8; 4096];
                let mut hend: Option<usize> = None;
                loop {
                    if hend.is_none() {
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            hend = Some(pos + 4);
                        }
                    }
                    if let Some(h) = hend {
                        let head_txt = String::from_utf8_lossy(&buf[..h]).to_string();
                        let cl = head_txt
                            .lines()
                            .find_map(|l| {
                                let (k, v) = l.split_once(':')?;
                                if k.eq_ignore_ascii_case("content-length") {
                                    v.trim().parse::<usize>().ok()
                                } else {
                                    None
                                }
                            })
                            .unwrap_or(0);
                        if buf.len() >= h + cl {
                            break;
                        }
                    }
                    let n = sock.read(&mut tmp).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                }
                seen2
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&buf).to_string());
                let reason = match rep.status {
                    200 => "OK",
                    401 => "Unauthorized",
                    402 => "Payment Required",
                    403 => "Forbidden",
                    404 => "Not Found",
                    429 => "Too Many Requests",
                    500 => "Internal Server Error",
                    503 => "Service Unavailable",
                    _ => "Status",
                };
                let mut head = format!(
                    "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
                    rep.status,
                    rep.ct,
                    rep.body.len()
                );
                for (k, v) in &rep.extra {
                    head.push_str(&format!("{k}: {v}\r\n"));
                }
                head.push_str("\r\n");
                let cut = rep
                    .split_at
                    .filter(|p| *p < rep.body.len())
                    .unwrap_or(rep.body.len());
                let _ = sock.write_all(head.as_bytes()).await;
                let _ = sock.write_all(&rep.body[..cut]).await;
                let _ = sock.flush().await;
                if cut < rep.body.len() {
                    tokio::time::sleep(Duration::from_millis(rep.gap_ms.max(1))).await;
                    let _ = sock.write_all(&rep.body[cut..]).await;
                    let _ = sock.flush().await;
                }
                let _ = sock.shutdown().await;
            }
        });
        UpMock {
            url: format!("http://{addr}/v1/chat/completions"),
            seen,
            handle,
        }
    }

    fn fail_parts(out: UpstreamOutcome) -> (ErrKind, u16, String, Option<u64>, Option<Bytes>) {
        match out {
            UpstreamOutcome::Fail {
                kind,
                status,
                detail,
                retry_after,
                raw,
                ..
            } => (kind, status, detail, retry_after, raw),
            _ => panic!("expected UpstreamOutcome::Fail"),
        }
    }

    fn up_req<'a>(url: &'a str, key: &'a str, stream: bool) -> UpstreamRequest<'a> {
        let mut r =
            UpstreamRequest::new(url, key, Bytes::from_static(b"{\"messages\":[]}"), stream);
        r.first_byte_timeout = Duration::from_secs(2);
        r.total_timeout = Duration::from_secs(2);
        r.sdk_version = ("2.54.0".into(), "3.12.7".into());
        r
    }

    #[tokio::test]
    async fn upstream_call_mock_and_read_limited_async_edges() {
        let pool = HttpPool::new().expect("direct client");

        // (a) 非法密钥：本地拦截，不发请求
        let req = UpstreamRequest::new(
            "http://127.0.0.1:1/v1/chat/completions",
            "bad\nkey",
            Bytes::from_static(b"{}"),
            false,
        );
        let (kind, status, detail, retry_after, raw) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::Client);
        assert_eq!(status, 0);
        assert_eq!(detail, "密钥含非法字符，无法放进请求头");
        assert_eq!(retry_after, None);
        assert!(raw.is_none());

        // (b) 无法连通（本机无监听端口）：Net/0，要么立即「连接上游失败：…」，要么等首字节超时
        let dead = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dead_addr = dead.local_addr().unwrap();
        drop(dead);
        let dead_url = format!("http://{dead_addr}/v1/chat/completions");
        let req = up_req(&dead_url, "sk-1", false);
        let (kind, status, detail, retry_after, raw) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::Net);
        assert_eq!(status, 0);
        assert!(
            detail.starts_with("连接上游失败：") || detail == "上游 2 秒内无响应（首字节超时）",
            "detail={detail}"
        );
        assert_eq!(retry_after, None);
        assert!(raw.is_none());

        // (c) 本地监听但永不回包：首字节超时（120ms 的 as_secs 为 0）
        let hang = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let hang_addr = hang.local_addr().unwrap();
        let hang_task = tokio::spawn(async move {
            let mut socks = Vec::new();
            while let Ok((sock, _)) = hang.accept().await {
                socks.push(sock);
            }
        });
        let hang_url = format!("http://{hang_addr}/v1/chat/completions");
        let mut req = up_req(&hang_url, "sk-1", false);
        req.first_byte_timeout = Duration::from_millis(120);
        let (kind, status, detail, retry_after, raw) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::Net);
        assert_eq!(status, 0);
        assert_eq!(detail, "上游 0 秒内无响应（首字节超时）");
        assert_eq!(retry_after, None);
        assert!(raw.is_none());
        hang_task.abort();

        // (d) 非 2xx：错误分类、Retry-After、detail 截断换行、raw 限长 64 KiB
        let fut2822 = (chrono::Utc::now() + chrono::Duration::seconds(600)).to_rfc2822();
        let huge = "x".repeat(70000);
        let mut r1 = up_reply(
            401,
            "application/json",
            "{\"error\":{\"message\":\"invalid api key\"}}",
        );
        r1.extra.push(("Retry-After", "120".to_string()));
        let mut r2 = up_reply(429, "text/plain", "rate limit");
        r2.extra.push(("Retry-After", "120".to_string()));
        let mut r3 = up_reply(503, "application/json", "模型不存在");
        r3.extra.push(("Retry-After", fut2822.clone()));
        let mock = up_mock(vec![
            r1,
            r2,
            r3,
            up_reply(429, "application/json", "余额不足"),
            up_reply(404, "application/json", "模型不存在"),
            up_reply(402, "application/json", "余额不足"),
            up_reply(500, "text/plain", "line1\nline2"),
            up_reply(500, "text/plain", &huge),
        ])
        .await;

        let req = up_req(&mock.url, "sk-1", false);
        let (kind, status, detail, retry_after, raw) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::Auth);
        assert_eq!(status, 401);
        assert_eq!(
            detail,
            "HTTP 401：{\"error\":{\"message\":\"invalid api key\"}}"
        );
        assert_eq!(retry_after, Some(120));
        assert_eq!(
            raw.as_deref(),
            Some(&b"{\"error\":{\"message\":\"invalid api key\"}}"[..])
        );

        let (kind, status, detail, retry_after, raw) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::Rate);
        assert_eq!(status, 429);
        assert_eq!(detail, "HTTP 429：rate limit");
        assert_eq!(retry_after, Some(120));
        assert_eq!(raw.as_deref(), Some(&b"rate limit"[..]));

        let (kind, status, _, retry_after, raw) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::Upstream);
        assert_eq!(status, 503);
        let ra = retry_after.expect("rfc2822 future Retry-After");
        assert!((590..=600).contains(&ra), "got {ra}");
        assert_eq!(raw.as_deref(), Some("模型不存在".as_bytes()));

        let (kind, status, detail, retry_after, _) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::NoBalance);
        assert_eq!(status, 429);
        assert_eq!(detail, "HTTP 429：余额不足");
        assert_eq!(retry_after, None);

        let (kind, status, _, _, _) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::Model);
        assert_eq!(status, 404);

        let (kind, status, _, _, _) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::NoBalance);
        assert_eq!(status, 402);

        let (kind, status, detail, _, raw) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::Upstream);
        assert_eq!(status, 500);
        assert_eq!(detail, "HTTP 500：line1 line2");
        assert_eq!(raw.as_deref(), Some(&b"line1\nline2"[..]));

        let (kind, status, detail, _, raw) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::Upstream);
        assert_eq!(status, 500);
        assert!(detail.ends_with('…'));
        assert_eq!(detail.chars().count(), "HTTP 500：".chars().count() + 301);
        let raw = raw.expect("raw body");
        assert_eq!(raw.len(), 64 * 1024);
        assert!(raw.iter().all(|b| *b == b'x'));
        assert_eq!(mock.seen.lock().unwrap().len(), 8);
        // 请求侧：鉴权为 Bearer + trim 后 key，SDK 头齐全
        let first_req = mock.seen.lock().unwrap()[0].to_lowercase();
        assert!(first_req.contains("authorization: bearer sk-1"));
        assert!(first_req.contains("user-agent: openai/python 2.54.0"));
        assert!(first_req.contains("content-type: application/json"));
        mock.handle.abort();

        // (e) 流式 2xx：正常首事件 / 跨包剩余流 / 空流 / 非 SSE / HTML / 流中错误
        let ev1 = "data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n\n";
        let ev2 = "data: [DONE]\n\n";
        let split_body = format!("{ev1}{ev2}");
        let mut split = up_reply(200, "text/event-stream", &split_body);
        split.split_at = Some(ev1.len());
        split.gap_ms = 350;
        let mock = up_mock(vec![
            up_reply(200, "text/event-stream", ev1),
            split,
            up_reply(200, "text/event-stream", ""),
            up_reply(200, "application/json", "{\"choices\":[]}"),
            up_reply(200, "text/html", "<html>login</html>"),
            up_reply(200, "text/html", "plain"),
            up_reply(
                200,
                "text/event-stream",
                "data: {\"error\":{\"message\":\"余额不足\"}}\n\n",
            ),
            up_reply(
                200,
                "text/event-stream",
                "data: {\"error\":{\"message\":\"模型不存在\"}}\n\n",
            ),
        ])
        .await;
        let mut req = up_req(&mock.url, "sk-1", true);
        req.sdk_version = ("2.54.0".into(), "3.12.7".into());
        match call(&pool, &req).await {
            UpstreamOutcome::Stream {
                head,
                mut rest,
                content_type,
                ..
            } => {
                assert_eq!(&head[..], ev1.as_bytes());
                assert_eq!(content_type, "text/event-stream");
                assert!(rest.next().await.is_none());
            }
            _ => panic!("expected Stream"),
        }
        match call(&pool, &req).await {
            UpstreamOutcome::Stream { head, mut rest, .. } => {
                assert_eq!(&head[..], ev1.as_bytes());
                let mut got = Vec::new();
                while got.len() < ev2.len() {
                    let part = tokio::time::timeout(Duration::from_secs(3), rest.next())
                        .await
                        .expect("rest chunk timeout")
                        .expect("rest chunk")
                        .expect("rest ok");
                    got.extend_from_slice(&part);
                }
                assert_eq!(&got[..], ev2.as_bytes());
            }
            _ => panic!("expected Stream"),
        }
        let (kind, status, detail, retry_after, raw) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::FakeSuccess);
        assert_eq!(status, 200);
        assert_eq!(detail, "上游返回空流（200 但没有任何 SSE 事件）");
        assert_eq!(retry_after, None);
        assert!(raw.is_none());
        let (kind, status, detail, _, _) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::FakeSuccess);
        assert_eq!(status, 200);
        assert_eq!(
            detail,
            "假成功：流式请求但上游返回的是普通 JSON，客户端会一直等不到数据"
        );
        let (kind, status, detail, _, _) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::FakeSuccess);
        assert_eq!(status, 200);
        assert_eq!(
            detail,
            "假成功：上游返回 HTML 页面（多半是登录页/网关页），不是 API 响应"
        );
        let (kind, status, detail, _, _) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::FakeSuccess);
        assert_eq!(status, 200);
        assert_eq!(
            detail,
            "假成功：上游 Content-Type 为 text/html，不是 API 响应"
        );
        let (kind, status, detail, retry_after, raw) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::NoBalance);
        assert_eq!(status, 200);
        assert!(
            detail.starts_with("上游在流中返回错误："),
            "detail={detail}"
        );
        assert!(detail.contains("余额不足"));
        assert_eq!(retry_after, None);
        assert!(raw.is_none());
        let (kind, status, _, _, _) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::Model);
        assert_eq!(status, 200);
        assert_eq!(mock.seen.lock().unwrap().len(), 8);
        // 流式请求：accept 为 text/event-stream，带 helper-method，无 Sec-Fetch
        let stream_req0 = mock.seen.lock().unwrap()[0].to_lowercase();
        assert!(stream_req0.contains("accept: text/event-stream"));
        assert!(stream_req0.contains("x-stainless-helper-method: stream"));
        assert!(!stream_req0.contains("sec-fetch-site"));
        mock.handle.abort();

        // (f) 非流式 2xx：合法 JSON / 思考字段放行 / 无 choices 放行 / 空正文 / 错误壳 / 非 JSON / 空响应 / HTML
        let valid = "{\"choices\":[{\"message\":{\"content\":\"hi\"}}]}";
        let mock = up_mock(vec![
            up_reply(200, "Application/JSON; Charset=UTF-8", valid),
            up_reply(
                200,
                "application/json",
                "{\"choices\":[{\"message\":{\"content\":\"\",\"reasoning\":\"思考\"}}]}",
            ),
            up_reply(
                200,
                "application/json",
                "{\"choices\":[{\"message\":{\"content\":\"\",\"reasoning_content\":\"想\"}}]}",
            ),
            up_reply(200, "application/json", "{\"foo\":1}"),
            up_reply(200, "application/json", "{\"choices\":[]}"),
            up_reply(
                200,
                "application/json",
                "{\"choices\":[{\"message\":{\"content\":\"   \"}}]}",
            ),
            up_reply(
                200,
                "application/json",
                "{\"error\":{\"message\":\"余额不足\"}}",
            ),
            up_reply(
                200,
                "application/json",
                "{\"success\":false,\"message\":\"quota exceeded\"}",
            ),
            up_reply(200, "application/json", "oops"),
            up_reply(200, "application/json", ""),
            up_reply(200, "text/html", "x"),
            up_reply(200, "application/json", "<!doctype html><html></html>"),
            up_reply(200, "application/json", valid),
        ])
        .await;
        let mut req = up_req(&mock.url, "  sk-trim  ", false);
        req.extra_headers.push(("x-extra".into(), "v1".into()));
        match call(&pool, &req).await {
            UpstreamOutcome::Json {
                body,
                content_type,
                status,
                ..
            } => {
                assert_eq!(&body[..], valid.as_bytes());
                assert_eq!(content_type, "application/json; charset=utf-8");
                assert_eq!(status, 200);
            }
            _ => panic!("expected Json"),
        }
        for _ in 0..4 {
            match call(&pool, &req).await {
                UpstreamOutcome::Json { status, .. } => assert_eq!(status, 200),
                _ => panic!("expected Json for thinking/unknown-shape"),
            }
        }
        let (kind, status, detail, retry_after, raw) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::FakeSuccess);
        assert_eq!(status, 200);
        assert_eq!(
            detail,
            "上游返回 200 但正文为空（choices[0].message.content 为空）"
        );
        assert_eq!(retry_after, None);
        assert!(raw.is_none());
        let (kind, status, detail, _, _) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::NoBalance);
        assert_eq!(status, 200);
        assert_eq!(
            detail,
            "上游以 200 返回错误体：{\"error\":{\"message\":\"余额不足\"}}"
        );
        let (kind, status, detail, _, _) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::NoBalance);
        assert_eq!(status, 200);
        assert_eq!(
            detail,
            "上游以 200 返回错误体：{\"success\":false,\"message\":\"quota exceeded\"}"
        );
        let (kind, status, detail, _, _) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::FakeSuccess);
        assert_eq!(status, 200);
        assert_eq!(detail, "上游返回的不是合法 JSON：oops");
        let (kind, status, detail, _, _) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::FakeSuccess);
        assert_eq!(status, 200);
        assert_eq!(detail, "假成功：上游空响应");
        let (kind, status, detail, _, _) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::FakeSuccess);
        assert_eq!(status, 200);
        assert_eq!(
            detail,
            "假成功：上游 Content-Type 为 text/html，不是 API 响应"
        );
        let (kind, status, detail, _, _) = fail_parts(call(&pool, &req).await);
        assert_eq!(kind, ErrKind::FakeSuccess);
        assert_eq!(status, 200);
        assert_eq!(
            detail,
            "假成功：上游返回 HTML 页面（多半是登录页/网关页），不是 API 响应"
        );
        assert_eq!(mock.seen.lock().unwrap().len(), 12);
        let req0 = mock.seen.lock().unwrap()[0].to_lowercase();
        assert!(req0.contains("authorization: bearer sk-trim"));
        assert!(req0.contains("x-extra: v1"));
        assert!(req0.contains("openai/python 2.54.0"));
        assert!(req0.contains("{\"messages\":[]}"));
        // 浏览器头真实发出：带 sec-fetch-* 与 sec-ch-ua，不带 x-stainless-*
        let mut breq = up_req(&mock.url, "sk-b", false);
        breq.browser_headers = true;
        match call(&pool, &breq).await {
            UpstreamOutcome::Json { status, .. } => assert_eq!(status, 200),
            _ => panic!("expected Json for browser headers"),
        }
        let breq_txt = mock.seen.lock().unwrap()[12].to_lowercase();
        assert!(breq_txt.contains("sec-ch-ua:"));
        assert!(breq_txt.contains("sec-fetch-site: same-origin"));
        assert!(breq_txt.contains("priority: u=1, i"));
        assert!(breq_txt.contains("accept-language: zh-cn,zh;q=0.9,en;q=0.8"));
        assert!(breq_txt.contains("authorization: bearer sk-b"));
        assert!(!breq_txt.contains("x-stainless"));
        assert_eq!(mock.seen.lock().unwrap().len(), 13);
        mock.handle.abort();

        // (g) read_limited：按 limit 截断（大于/等于/小于 0 边界）
        let mock = up_mock(vec![
            up_reply(200, "text/plain", "0123456789"),
            up_reply(200, "text/plain", "0123456789"),
            up_reply(200, "text/plain", "0123456789"),
            up_reply(200, "text/plain", "0123456789"),
        ])
        .await;
        let resp = pool.client(None).get(&mock.url).send().await.expect("get");
        assert_eq!(&read_limited(resp, 4).await[..], b"0123");
        let resp = pool.client(None).get(&mock.url).send().await.expect("get");
        assert_eq!(&read_limited(resp, 100).await[..], b"0123456789");
        let resp = pool.client(None).get(&mock.url).send().await.expect("get");
        assert_eq!(&read_limited(resp, 10).await[..], b"0123456789");
        let resp = pool.client(None).get(&mock.url).send().await.expect("get");
        assert!(read_limited(resp, 0).await.is_empty());
        assert_eq!(mock.seen.lock().unwrap().len(), 4);
        assert!(mock.seen.lock().unwrap()[0].starts_with("GET /v1/chat/completions "));
        mock.handle.abort();
    }
}
