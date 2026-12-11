//! 可选的 OTLP/HTTP 日志导出（**默认完全关闭，零线程零开销**）。
//!
//! 只有设置了 `OTEL_EXPORTER_OTLP_ENDPOINT`（或 `OTEL_EXPORTER_OTLP_LOGS_ENDPOINT`）
//! 才 install 这个 layer；否则 `main` 走原来的 `fmt()` 分支，不建线程、不建 runtime、
//! 不占一字节缓冲。
//!
//! 出口协议是 OTLP/HTTP JSON（`/v1/logs`），可以直接喂给 OpenTelemetry Collector、
//! SigNoz、Tempo/Loki 的 OTLP 接收端。只导出 tracing 事件（log），不导出 span：
//! 网关的日志已经足够定位问题，导 span 会让每个请求多几十字节的序列化开销。
//!
//! 相关环境变量（与 OTel 规范同名）：
//! - `OTEL_EXPORTER_OTLP_ENDPOINT`      基址，默认追加 `/v1/logs`
//! - `OTEL_EXPORTER_OTLP_LOGS_ENDPOINT` 直接指定完整地址（优先于上面）
//! - `OTEL_SERVICE_NAME`                资源服务名，默认 `relay-gateway`
//! - `OTEL_EXPORTER_OTLP_HEADERS`       `k=v,k2=v2` 形式附加请求头（鉴权用）
//! - `RELAY_GATEWAY_OTLP_LEVEL`         最低导出级别（`warn` 时只发 warn/error）

use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, Layer};

/// 队列上限：导出端堵住时最多积压这么多条，再多就直接丢弃，
/// 绝不让日志把网关的内存拖垮（背压优先级：业务 > 遥测）。
const QUEUE: usize = 4096;
/// 一批最多多少条（OTLP 单包不宜过大）。
const BATCH: usize = 200;
/// 攒批最长等待。
const FLUSH_EVERY: Duration = Duration::from_secs(2);

struct Record {
    time_ns: u128,
    level: &'static str,
    target: String,
    body: String,
}

/// 从一个事件里把 `message` 与其余字段拼成一行文本。
struct TextVisitor {
    message: String,
    extra: String,
}

impl Visit for TextVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message.push_str(value);
        } else {
            if !self.extra.is_empty() {
                self.extra.push(' ');
            }
            self.extra.push_str(field.name());
            self.extra.push('=');
            self.extra.push_str(value);
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.message.push_str(&format!("{value:?}"));
        } else {
            if !self.extra.is_empty() {
                self.extra.push(' ');
            }
            self.extra.push_str(field.name());
            self.extra.push('=');
            self.extra.push_str(&format!("{value:?}"));
        }
    }
}

/// 把一批记录编成 OTLP/HTTP JSON。
fn encode(service: &str, records: &[Record]) -> String {
    let mut logs: Vec<String> = Vec::with_capacity(records.len());
    for r in records {
        let mut body = String::with_capacity(r.body.len() + 32);
        body.push_str(&r.body);
        if !r.target.is_empty() {
            // target 是唯一没法放进 message 又有诊断价值的东西（crate::module）
            body.push_str(" [");
            body.push_str(&r.target);
            body.push(']');
        }
        logs.push(format!(
            "{{\"timeUnixNano\":\"{}\",\"severityText\":\"{}\",\"severityNumber\":{},\"body\":{{\"stringValue\":{}}}}}",
            r.time_ns,
            r.level,
            severity_number(r.level),
            jstr(&body)
        ));
    }
    format!(
        "{{\"resourceLogs\":[{{\"resource\":{{\"attributes\":[{{\"key\":\"service.name\",\"value\":{{\"stringValue\":{}}}}}]}},\"scopeLogs\":[{{\"scope\":{{\"name\":\"gw-cli\"}},\"logRecords\":[{}]}}]}}]}}",
        jstr(service),
        logs.join(",")
    )
}

fn severity_number(level: &str) -> u8 {
    match level {
        "TRACE" => 1,
        "DEBUG" => 5,
        "INFO" => 9,
        "WARN" => 13,
        _ => 17, // ERROR
    }
}

/// 最小 JSON 字符串转义（不引 serde，导出端是冷路径，手写更省依赖）。
fn jstr(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn now_ns() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn min_level_from_env() -> Option<Level> {
    match std::env::var("RELAY_GATEWAY_OTLP_LEVEL")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "error" => Some(Level::ERROR),
        "warn" => Some(Level::WARN),
        "info" => Some(Level::INFO),
        "debug" => Some(Level::DEBUG),
        "off" => None,
        "" => Some(Level::INFO),
        _ => Some(Level::INFO),
    }
}

/// 导出端：独立线程 + 独立 current-thread runtime，只在 env 存在时才起。
fn spawn_exporter(endpoint: String, service: String, headers: Vec<(String, String)>, rx: Receiver<Record>) {
    std::thread::Builder::new()
        .name("otlp-export".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(_) => return,
            };
            let client = match reqwest::Client::builder()
                .timeout(Duration::from_secs(8))
                .build()
            {
                Ok(c) => c,
                Err(_) => return,
            };
            let mut batch: Vec<Record> = Vec::with_capacity(BATCH);
            loop {
                match rx.recv_timeout(FLUSH_EVERY) {
                    Ok(rec) => {
                        batch.push(rec);
                        while batch.len() < BATCH {
                            match rx.try_recv() {
                                Ok(r) => batch.push(r),
                                Err(_) => break,
                            }
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        // 进程退出：把剩下的发完再走
                        if !batch.is_empty() {
                            let body = encode(&service, &batch);
                            let _ = rt.block_on(post(&client, &endpoint, &headers, body));
                        }
                        return;
                    }
                }
                if batch.is_empty() {
                    continue;
                }
                let body = encode(&service, &batch);
                // 失败不重试、不打日志（打日志会回到自己身上形成环），下一批照常发。
                let _ = rt.block_on(post(&client, &endpoint, &headers, body));
                batch.clear();
            }
        })
        .ok();
}

async fn post(
    client: &reqwest::Client,
    endpoint: &str,
    headers: &[(String, String)],
    body: String,
) -> anyhow::Result<()> {
    let mut req = client
        .post(endpoint)
        .header("content-type", "application/json")
        .body(body);
    for (k, v) in headers {
        req = req.header(k.as_str(), v.as_str());
    }
    req.send().await?;
    Ok(())
}

fn parse_headers(raw: &str) -> Vec<(String, String)> {
    raw.split(',')
        .filter_map(|kv| {
            let (k, v) = kv.split_once('=')?;
            let k = k.trim();
            if k.is_empty() {
                return None;
            }
            Some((k.to_string(), v.trim().to_string()))
        })
        .collect()
}

/// 遥测 layer。
pub struct OtlpLayer {
    tx: SyncSender<Record>,
    min: Level,
}

impl<S: Subscriber> Layer<S> for OtlpLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let lv = *event.metadata().level();
        if lv > self.min {
            // Level 排序：ERROR < WARN < INFO < DEBUG，数值越小越严重
            return;
        }
        let mut v = TextVisitor {
            message: String::new(),
            extra: String::new(),
        };
        event.record(&mut v);
        let body = if v.extra.is_empty() {
            v.message
        } else if v.message.is_empty() {
            v.extra
        } else {
            format!("{} {}", v.message, v.extra)
        };
        // try_send：队列满了就丢。日志的价值远低于业务请求。
        let _ = self.tx.try_send(Record {
            time_ns: now_ns(),
            level: match lv {
                Level::TRACE => "TRACE",
                Level::DEBUG => "DEBUG",
                Level::INFO => "INFO",
                Level::WARN => "WARN",
                Level::ERROR => "ERROR",
            },
            target: event.metadata().target().to_string(),
            body,
        });
    }
}

/// 按 env 组装 layer：没配 endpoint 返回 `None`（调用方继续走纯 fmt 分支）。
pub fn layer_from_env() -> Option<OtlpLayer> {
    let endpoint = std::env::var("OTEL_EXPORTER_OTLP_LOGS_ENDPOINT")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT")
                .ok()
                .map(|s| s.trim().trim_end_matches('/').to_string())
                .filter(|s| !s.is_empty())
                .map(|base| {
                    if base.ends_with("/v1/logs") {
                        base
                    } else {
                        format!("{base}/v1/logs")
                    }
                })
        })?;
    let min = min_level_from_env()?;
    let service = std::env::var("OTEL_SERVICE_NAME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "relay-gateway".into());
    let headers = std::env::var("OTEL_EXPORTER_OTLP_HEADERS")
        .map(|s| parse_headers(&s))
        .unwrap_or_default();
    let (tx, rx) = sync_channel(QUEUE);
    spawn_exporter(endpoint, service, headers, rx);
    Some(OtlpLayer { tx, min })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_minimal_json() {
        assert_eq!(jstr("a\"b"), "\"a\\\"b\"");
        assert_eq!(jstr("行\n"), "\"行\\n\"");
    }

    #[test]
    fn encode_is_valid_json_shape() {
        let recs = vec![Record {
            time_ns: 1,
            level: "INFO",
            target: "gw_api::relay".into(),
            body: "上游尝试失败".into(),
        }];
        let s = encode("relay-gateway", &recs);
        assert!(s.starts_with("{\"resourceLogs\":[{\"resource\":"));
        assert!(s.contains("\"severityNumber\":9"));
        assert!(s.contains("gw_api::relay"));
        // 括号配平（够用的结构自检）
        let opens = s.matches('{').count();
        let closes = s.matches('}').count();
        assert_eq!(opens, closes);
    }

    #[test]
    fn headers_parse() {
        let h = parse_headers("Authorization=Bearer x, X-Tenant = t1 ,bad");
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].0, "Authorization");
        assert_eq!(h[1].1, "t1");
    }

    #[test]
    fn endpoint_disabled_without_env() {
        // 没设 env 时必须返回 None（默认零开销）
        if std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT").is_err()
            && std::env::var("OTEL_EXPORTER_OTLP_LOGS_ENDPOINT").is_err()
        {
            assert!(layer_from_env().is_none());
        }
    }
}
