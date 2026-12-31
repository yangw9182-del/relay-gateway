//! 本地统一混合转发代理口（HTTP CONNECT + SOCKS5 -> 活代理池，P1）+ 带代理环境变量启动外部应用。
//!
//! 关闭状态零监听、零后台任务、零堆缓冲；仅用户开启时才绑定 `127.0.0.1:8890`（可改）。
//!
//! v0.2.538：HTTP CONNECT 目标改为 `split_connect_target` 解析 —— `[::1]:443` 不再被
//! `rsplit_once(':')` 切成 `[::1]` + `443`（旧结果会给主机名套上多余的方括号，IPv6
//! 字面量端口直接拒连）；`host:0` 视为端口非法，回落默认 443。
//!
//! v0.2.569：本地转发监听的 `SocketAddr` 解析抽为纯函数 `parse_forward_bind_addr`（先 trim
//! 首尾空白再解析，错误文案与旧内联一致）；空串 / 纯空白 / 越界端口 / 非法地址仍返回错误，
//! 常规 `IP:port` 与 `[IPv6]:port` 输入行为逐字节不变。
//!
//! v0.2.590：上游 SOCKS5 CONNECT 的 `host:port` 目标串拼装抽成纯函数 `v590_lp_socks_target_host_port`；
//! 含 `:` 的 IPv6 主机补方括号，空/纯空白主机退化为 `127.0.0.1:{port}`，常规输入逐字节一致。

use std::net::SocketAddr;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

use crate::proxy::ProxyPool;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LocalForwardConfig {
    pub enabled: bool,
    pub bind: String,
    pub allow_direct_fallback: bool,
}

impl Default for LocalForwardConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bind: "127.0.0.1:8890".into(),
            allow_direct_fallback: true,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct LocalForwardStatus {
    pub running: bool,
    pub bind: String,
    pub allow_direct_fallback: bool,
    pub total_conns: u64,
    pub active_conns: u64,
    pub last_exit: Option<String>,
    pub last_error: Option<String>,
}

pub struct LocalForwardProxy {
    running: AtomicBool,
    allow_direct: AtomicBool,
    bind: Mutex<String>,
    shutdown: Mutex<Option<watch::Sender<bool>>>,
    total_conns: AtomicU64,
    active_conns: AtomicU64,
    last_exit: Mutex<Option<String>>,
    last_error: Mutex<Option<String>>,
}

impl LocalForwardProxy {
    pub fn new_stopped() -> Self {
        Self {
            running: AtomicBool::new(false),
            allow_direct: AtomicBool::new(true),
            bind: Mutex::new("127.0.0.1:8890".into()),
            shutdown: Mutex::new(None),
            total_conns: AtomicU64::new(0),
            active_conns: AtomicU64::new(0),
            last_exit: Mutex::new(None),
            last_error: Mutex::new(None),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn status(&self) -> LocalForwardStatus {
        LocalForwardStatus {
            running: self.is_running(),
            bind: self.bind.lock().clone(),
            allow_direct_fallback: self.allow_direct.load(Ordering::Relaxed),
            total_conns: self.total_conns.load(Ordering::Relaxed),
            active_conns: self.active_conns.load(Ordering::Relaxed),
            last_exit: self.last_exit.lock().clone(),
            last_error: self.last_error.lock().clone(),
        }
    }

    pub async fn start(
        self: &Arc<Self>,
        bind_addr: &str,
        allow_direct: bool,
        pool: Arc<ProxyPool>,
    ) -> Result<LocalForwardStatus, String> {
        self.stop();
        // v0.2.569：监听地址解析走纯函数（trim + SocketAddr 解析，错误文案不变）。
        let addr = parse_forward_bind_addr(bind_addr)?;
        let listener = TcpListener::bind(addr)
            .await
            .map_err(|e| format!("绑定本地代理端口 {addr} 失败: {e}"))?;
        let real_addr = listener.local_addr().map(|a| a.to_string()).unwrap_or_else(|_| bind_addr.into());
        *self.bind.lock() = real_addr.clone();
        self.allow_direct.store(allow_direct, Ordering::Relaxed);
        *self.last_error.lock() = None;

        let (tx, mut rx) = watch::channel(false);
        *self.shutdown.lock() = Some(tx);
        self.running.store(true, Ordering::Release);

        let this = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = rx.changed() => {
                        if *rx.borrow() {
                            break;
                        }
                    }
                    accept_res = listener.accept() => {
                        let Ok((stream, _peer)) = accept_res else {
                            break;
                        };
                        let me = this.clone();
                        let p = pool.clone();
                        tokio::spawn(async move {
                            me.total_conns.fetch_add(1, Ordering::Relaxed);
                            me.active_conns.fetch_add(1, Ordering::Relaxed);
                            if let Err(e) = handle_client(stream, &me, &p).await {
                                *me.last_error.lock() = Some(e);
                            }
                            me.active_conns.fetch_sub(1, Ordering::Relaxed);
                        });
                    }
                }
            }
            this.running.store(false, Ordering::Release);
        });
        Ok(self.status())
    }

    pub fn stop(&self) {
        if let Some(tx) = self.shutdown.lock().take() {
            let _ = tx.send(true);
        }
        self.running.store(false, Ordering::Release);
    }
}

/// v0.2.569：解析本地转发监听的 `SocketAddr`（纯函数）。
///
/// 先 trim 首尾空白再解析；空串 / 纯空白 / 非法地址 / 越界端口返回与旧内联相同的错误文案。
/// 常规输入（`127.0.0.1:8890`、`[::1]:8890`、`0.0.0.0:0`）结果逐字节不变。
fn parse_forward_bind_addr(bind_addr: &str) -> Result<SocketAddr, String> {
    bind_addr
        .trim()
        .parse::<SocketAddr>()
        .map_err(|e| format!("代理监听地址无效 `{bind_addr}`: {e}"))
}

/// 按当前激活的代理地址注入 `HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY` 并启动目标进程。
pub fn launch_with_proxy(exe_path: &str, args: &[String], proxy_url: &str) -> Result<u32, String> {
    let clean_exe = exe_path.trim();
    if clean_exe.is_empty() {
        return Err("程序路径不能为空".into());
    }
    let mut cmd = Command::new(clean_exe);
    cmd.args(args)
        .env("HTTP_PROXY", proxy_url)
        .env("HTTPS_PROXY", proxy_url)
        .env("ALL_PROXY", proxy_url)
        .env("http_proxy", proxy_url)
        .env("https_proxy", proxy_url)
        .env("all_proxy", proxy_url);
    let child = cmd.spawn().map_err(|e| format!("启动带代理进程失败: {e}"))?;
    Ok(child.id())
}

async fn handle_client(
    client: TcpStream,
    state: &LocalForwardProxy,
    pool: &ProxyPool,
) -> Result<(), String> {
    let mut first = [0u8; 1];
    client.peek(&mut first).await.map_err(|e| e.to_string())?;
    let upstream_url = pool.pick_for("local-forward", "all");
    if let Some(ref u) = upstream_url {
        *state.last_exit.lock() = Some(u.clone());
    } else if state.allow_direct.load(Ordering::Relaxed) {
        *state.last_exit.lock() = Some("direct".into());
    } else {
        return Err("代理池暂无可用活节点且禁止直连兜底".into());
    }

    if first[0] == 0x05 {
        handle_socks5(client, upstream_url.as_deref(), state.allow_direct.load(Ordering::Relaxed)).await
    } else {
        handle_http(client, upstream_url.as_deref(), state.allow_direct.load(Ordering::Relaxed)).await
    }
}

/// v0.2.590：上游 SOCKS5 目标 `host:port` 拼装（含 `:` 的 IPv6 主机套方括号）。
/// 常规主机（无空白、无括号）与旧内联写法逐字节一致；空/纯空白主机退化守卫为
/// `127.0.0.1:{port}`（不再拼出非法目标 `:{port}`）；已带方括号的主机不再重复套括号。
fn v590_lp_socks_target_host_port(host: &str, port: u16) -> String {
    let h = host.trim();
    if h.is_empty() {
        return format!("127.0.0.1:{port}");
    }
    let bracketed = h.starts_with('[') && h.ends_with(']');
    if h.contains(':') && !bracketed {
        format!("[{h}]:{port}")
    } else {
        format!("{h}:{port}")
    }
}

async fn connect_target_via(
    host: &str,
    port: u16,
    upstream: Option<&str>,
    allow_direct: bool,
) -> Result<TcpStream, String> {
    if let Some(u) = upstream {
        if let Ok(parsed) = url::Url::parse(u) {
            if let (Some(uhost), Some(uport)) = (parsed.host_str(), parsed.port_or_known_default()) {
                let raw_host = uhost.trim_start_matches('[').trim_end_matches(']');
                match parsed.scheme() {
                    "http" | "https" => {
                        if let Ok(mut s) = TcpStream::connect((raw_host, uport)).await {
                            // v0.2.590：目标串拼装改走纯函数 v590_lp_socks_target_host_port。
                            let target_hp = v590_lp_socks_target_host_port(host, port);
                            let mut req = format!(
                                "CONNECT {target_hp} HTTP/1.1\r\nHost: {target_hp}\r\nProxy-Connection: keep-alive\r\n"
                            );
                            if !parsed.username().is_empty() || parsed.password().is_some() {
                                use base64::Engine as _;
                                let cred = format!(
                                    "{}:{}",
                                    parsed.username(),
                                    parsed.password().unwrap_or("")
                                );
                                let enc = base64::engine::general_purpose::STANDARD.encode(cred.as_bytes());
                                req.push_str(&format!("Proxy-Authorization: Basic {enc}\r\n"));
                            }
                            req.push_str("\r\n");
                            if s.write_all(req.as_bytes()).await.is_ok() {
                                let mut buf = [0u8; 512];
                                if let Ok(n) = s.read(&mut buf).await {
                                    let head = String::from_utf8_lossy(&buf[..n]);
                                    // v0.2.555：只认状态行 `HTTP/x.y 200 ...`，且状态行
                                    // 恰好是 200（不接受 `2000` / 首行无状态码、只在头里出现 ` 200 `）。
                                    // 正常 `HTTP/1.1 200 Connection Established` 结果不变。
                                    if connect_reply_is_200(&head) {
                                        return Ok(s);
                                    }
                                }
                            }
                        }
                    }
                    "socks5" | "socks5h" if host.len() <= 255 => {
                        if let Ok(mut s) = TcpStream::connect((raw_host, uport)).await {
                            let has_auth = !parsed.username().is_empty() || parsed.password().is_some();
                            let greet: &[u8] = if has_auth {
                                &[0x05, 0x02, 0x00, 0x02]
                            } else {
                                &[0x05, 0x01, 0x00]
                            };
                            if s.write_all(greet).await.is_ok() {
                                let mut rep = [0u8; 2];
                                if s.read_exact(&mut rep).await.is_ok() && rep[0] == 0x05 {
                                    let auth_ok = match rep[1] {
                                        0x00 => true,
                                        0x02 if has_auth => {
                                            let ub = parsed.username().as_bytes();
                                            let pb = parsed.password().unwrap_or("").as_bytes();
                                            if ub.len() <= 255 && pb.len() <= 255 {
                                                let mut pkt = Vec::with_capacity(3 + ub.len() + pb.len());
                                                pkt.push(0x01);
                                                pkt.push(ub.len() as u8);
                                                pkt.extend_from_slice(ub);
                                                pkt.push(pb.len() as u8);
                                                pkt.extend_from_slice(pb);
                                                let mut auth_rep = [0u8; 2];
                                                s.write_all(&pkt).await.is_ok()
                                                    && s.read_exact(&mut auth_rep).await.is_ok()
                                                    && auth_rep[1] == 0x00
                                            } else {
                                                false
                                            }
                                        }
                                        _ => false,
                                    };
                                    if auth_ok {
                                        let mut req = vec![0x05, 0x01, 0x00, 0x03, host.len() as u8];
                                        req.extend_from_slice(host.as_bytes());
                                        req.extend_from_slice(&port.to_be_bytes());
                                        if s.write_all(&req).await.is_ok() {
                                            let mut h = [0u8; 4];
                                            if s.read_exact(&mut h).await.is_ok() && h[1] == 0x00 {
                                                let skip = match h[3] {
                                                    0x01 => 6,
                                                    0x04 => 18,
                                                    0x03 => {
                                                        let mut l = [0u8; 1];
                                                        let _ = s.read_exact(&mut l).await;
                                                        l[0] as usize + 2
                                                    }
                                                    _ => 0,
                                                };
                                                let mut dummy = vec![0u8; skip];
                                                if s.read_exact(&mut dummy).await.is_ok() {
                                                    return Ok(s);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if allow_direct {
        TcpStream::connect((host, port))
            .await
            .map_err(|e| format!("直连 {host}:{port} 失败: {e}"))
    } else {
        Err(format!("上游代理无法抵达 {host}:{port}"))
    }
}

async fn handle_socks5(mut client: TcpStream, upstream: Option<&str>, allow_direct: bool) -> Result<(), String> {
    let mut head = [0u8; 2];
    client.read_exact(&mut head).await.map_err(|e| e.to_string())?;
    let mut methods = vec![0u8; head[1] as usize];
    client.read_exact(&mut methods).await.map_err(|e| e.to_string())?;
    client.write_all(&[0x05, 0x00]).await.map_err(|e| e.to_string())?;

    let mut req = [0u8; 4];
    client.read_exact(&mut req).await.map_err(|e| e.to_string())?;
    let host = match req[3] {
        0x01 => {
            let mut ip = [0u8; 4];
            client.read_exact(&mut ip).await.map_err(|e| e.to_string())?;
            format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3])
        }
        0x03 => {
            let mut l = [0u8; 1];
            client.read_exact(&mut l).await.map_err(|e| e.to_string())?;
            let mut name = vec![0u8; l[0] as usize];
            client.read_exact(&mut name).await.map_err(|e| e.to_string())?;
            String::from_utf8_lossy(&name).to_string()
        }
        0x04 => {
            let mut ip = [0u8; 16];
            client.read_exact(&mut ip).await.map_err(|e| e.to_string())?;
            std::net::Ipv6Addr::from(ip).to_string()
        }
        _ => return Err("未知 SOCKS5 地址类型".into()),
    };
    let mut port_b = [0u8; 2];
    client.read_exact(&mut port_b).await.map_err(|e| e.to_string())?;
    let port = u16::from_be_bytes(port_b);

    let mut remote = connect_target_via(&host, port, upstream, allow_direct).await?;
    client
        .write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
        .await
        .map_err(|e| e.to_string())?;
    let _ = tokio::io::copy_bidirectional(&mut client, &mut remote).await;
    Ok(())
}

/// v0.2.538：解析 HTTP CONNECT 的 `host:port` 目标。
///
/// - `[v6]:port`：方括号内即主机（去掉方括号与 IPv6 zone `%eth0`），端口取右括号后的 `:port`；
///   缺端口或端口非法（0 / 越界 / 非数字）时回落默认 443；
/// - 普通 `host:port`：只有一个 `:` 时按它切分，端口必须 1..=65535，否则端口回落 443；
/// - 没有 `:`、裸 IPv6（多个 `:` 且无方括号）或空主机：整串当主机、端口 443（不再把
///   `2001:db8::1` 错切成主机 `2001:db8:` + 端口 1）。
fn split_connect_target(target: &str) -> (String, u16) {
    let raw = target.trim();
    if let Some(rest) = raw.strip_prefix('[') {
        if let Some((inside, after)) = rest.split_once(']') {
            let host_no_zone = inside.split('%').next().unwrap_or(inside);
            let port = after
                .strip_prefix(':')
                .and_then(|p| p.parse::<u16>().ok())
                .filter(|p| *p != 0)
                .unwrap_or(443);
            return (host_no_zone.to_string(), port);
        }
        // 缺右括号：按普通主机处理，不吞字符。
    }
    if raw.matches(':').count() == 1 {
        if let Some((h, p)) = raw.rsplit_once(':') {
            if !h.is_empty() {
                let port = p
                    .parse::<u16>()
                    .ok()
                    .filter(|pn| *pn != 0)
                    .unwrap_or(443);
                return (h.to_string(), port);
            }
        }
    }
    (raw.to_string(), 443)
}

/// v0.2.555：上游 CONNECT 响应的首行是否为成功的 200。
///
/// 只认状态行（第一行）第二段恰好等于 `200`：`HTTP/1.1 2000 ...`、`X 200 ...`、
/// 首行无 `200` 但头部某行含 ` 200 ` 均判失败；拆分逻辑与 `connect_target_via` 共用。
fn connect_reply_is_200(head: &str) -> bool {
    head.lines().next().is_some_and(|l| {
        let mut parts = l.split_whitespace();
        let proto = parts.next();
        proto.is_some_and(|p| p.starts_with("HTTP/")) && parts.next() == Some("200")
    })
}

/// v0.2.645：HTTP 代理请求头是否超过 16384 字节上限（`buf.len() > 16384`）抽成纯函数。
/// 与旧内联 `len > 16384` 逐位一致：`<= 16384` 返回 false；`16385` 及 `usize::MAX` 返回 true。
fn v645_http_header_too_long(len: usize) -> bool {
    len > 16384
}

async fn handle_http(mut client: TcpStream, upstream: Option<&str>, allow_direct: bool) -> Result<(), String> {
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 1024];
    let hdr_end;
    loop {
        let n = client.read(&mut tmp).await.map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            hdr_end = pos + 4;
            break;
        }
        if v645_http_header_too_long(buf.len()) {
            return Err("HTTP 代理请求头过长".into());
        }
    }
    let header_str = String::from_utf8_lossy(&buf[..hdr_end]);
    let first_line = header_str.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");

    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = split_connect_target(target);
        let mut remote = connect_target_via(&host, port, upstream, allow_direct).await?;
        client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await
            .map_err(|e| e.to_string())?;
        if buf.len() > hdr_end {
            let _ = remote.write_all(&buf[hdr_end..]).await;
        }
        let _ = tokio::io::copy_bidirectional(&mut client, &mut remote).await;
        return Ok(());
    }

    let url = url::Url::parse(target).map_err(|_| "HTTP 代理需要完整 URL".to_string())?;
    let host = url.host_str().ok_or("URL 缺少主机名")?;
    let port = url.port_or_known_default().unwrap_or(80);
    let mut remote = connect_target_via(host, port, upstream, allow_direct).await?;
    remote.write_all(&buf).await.map_err(|e| e.to_string())?;
    let _ = tokio::io::copy_bidirectional(&mut client, &mut remote).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopped_by_default() {
        let p = LocalForwardProxy::new_stopped();
        assert!(!p.is_running());
        assert_eq!(p.status().bind, "127.0.0.1:8890");
    }

    // ---- §4.425：local_proxy.rs 三个纯测试直测配置/状态/stop/launch_with_proxy 边角、start/stop 生命周期与空池错误计数、connect_target_via 伪上游协议及 handle_socks5/handle_http 边角 ----
    use serde_json::{json, Value};

    fn tmp_lp_path(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "gw_localproxy_4425_{tag}_{}_{nanos}",
            std::process::id()
        ))
    }

    async fn tcp_pair() -> (TcpStream, TcpStream) {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let cli = tokio::spawn(async move { TcpStream::connect(addr).await.unwrap() });
        let (srv, _) = l.accept().await.unwrap();
        (cli.await.unwrap(), srv)
    }

    async fn read_hdr(s: &mut TcpStream) -> Vec<u8> {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 256];
        loop {
            let n = s.read(&mut tmp).await.unwrap();
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
        }
        buf
    }

    #[test]
    fn local_forward_config_status_stop_and_launch_edges() {
        let def = LocalForwardConfig::default();
        assert!(!def.enabled);
        assert_eq!(def.bind, "127.0.0.1:8890");
        assert!(def.allow_direct_fallback);
        let jv = serde_json::to_value(&def).unwrap();
        assert_eq!(
            jv,
            json!({"enabled": false, "bind": "127.0.0.1:8890", "allow_direct_fallback": true})
        );
        let back: LocalForwardConfig = serde_json::from_value(jv).unwrap();
        assert!(!back.enabled);
        assert_eq!(back.bind, "127.0.0.1:8890");
        assert!(back.allow_direct_fallback);
        let custom: LocalForwardConfig = serde_json::from_str(
            "{\"enabled\":true,\"bind\":\"127.0.0.1:9999\",\"allow_direct_fallback\":false}",
        )
        .unwrap();
        assert!(custom.enabled);
        assert_eq!(custom.bind, "127.0.0.1:9999");
        assert!(!custom.allow_direct_fallback);
        let cl = custom.clone();
        assert_eq!(cl.bind, custom.bind);
        assert!(serde_json::from_str::<LocalForwardConfig>("{}").is_err());
        assert!(serde_json::from_str::<LocalForwardConfig>("{\"enabled\":true}").is_err());

        let p = LocalForwardProxy::new_stopped();
        assert!(!p.is_running());
        let st = p.status();
        assert!(!st.running);
        assert_eq!(st.bind, "127.0.0.1:8890");
        assert!(st.allow_direct_fallback);
        assert_eq!(st.total_conns, 0);
        assert_eq!(st.active_conns, 0);
        assert!(st.last_exit.is_none());
        assert!(st.last_error.is_none());
        let sj = serde_json::to_value(&st).unwrap();
        assert_eq!(sj["running"], false);
        assert_eq!(sj["bind"], "127.0.0.1:8890");
        assert_eq!(sj["allow_direct_fallback"], true);
        assert_eq!(sj["total_conns"], 0);
        assert_eq!(sj["active_conns"], 0);
        assert_eq!(sj["last_exit"], Value::Null);
        assert_eq!(sj["last_error"], Value::Null);

        p.running.store(true, Ordering::Release);
        p.allow_direct.store(false, Ordering::Relaxed);
        *p.bind.lock() = "127.0.0.1:12345".to_string();
        p.total_conns.store(7, Ordering::Relaxed);
        p.active_conns.store(3, Ordering::Relaxed);
        *p.last_exit.lock() = Some("direct".to_string());
        *p.last_error.lock() = Some("err-x".to_string());
        assert!(p.is_running());
        let st2 = p.status();
        assert!(st2.running);
        assert_eq!(st2.bind, "127.0.0.1:12345");
        assert!(!st2.allow_direct_fallback);
        assert_eq!(st2.total_conns, 7);
        assert_eq!(st2.active_conns, 3);
        assert_eq!(st2.last_exit.as_deref(), Some("direct"));
        assert_eq!(st2.last_error.as_deref(), Some("err-x"));
        p.stop();
        assert!(!p.is_running());
        assert!(p.shutdown.lock().is_none());
        let st3 = p.status();
        assert!(!st3.running);
        assert_eq!(st3.bind, "127.0.0.1:12345");
        assert_eq!(st3.last_exit.as_deref(), Some("direct"));
        p.stop();
        assert!(!p.is_running());

        let (tx, rx) = watch::channel(false);
        *p.shutdown.lock() = Some(tx);
        p.running.store(true, Ordering::Release);
        p.stop();
        assert!(*rx.borrow());
        assert!(p.shutdown.lock().is_none());
        assert!(!p.is_running());
        p.stop();
        assert!(!p.is_running());

        let e1 = launch_with_proxy("", &[], "http://127.0.0.1:8890").unwrap_err();
        assert_eq!(e1, "程序路径不能为空");
        let e2 =
            launch_with_proxy("   \t ", &["a".to_string()], "http://127.0.0.1:8890").unwrap_err();
        assert_eq!(e2, "程序路径不能为空");
        let e3 = launch_with_proxy(
            "definitely-no-such-exe-4425-xyz",
            &[],
            "http://127.0.0.1:8890",
        )
        .unwrap_err();
        assert!(e3.starts_with("启动带代理进程失败:"), "{e3}");
        if cfg!(windows) {
            let args = vec!["/C".to_string(), "exit".to_string(), "0".to_string()];
            let pid = launch_with_proxy("  cmd  ", &args, "http://127.0.0.1:8890").unwrap();
            assert!(pid > 0);
        } else {
            let args = vec!["-c".to_string(), "exit 0".to_string()];
            let pid = launch_with_proxy("  sh  ", &args, "http://127.0.0.1:8890").unwrap();
            assert!(pid > 0);
        }
    }

    #[tokio::test]
    async fn local_forward_start_stop_and_empty_pool_edges() {
        let db = tmp_lp_path("a").join("pool.db");
        let pool = Arc::new(ProxyPool::open(&db).unwrap());
        let state = Arc::new(LocalForwardProxy::new_stopped());

        let e = state
            .start("  not-an-addr ", false, pool.clone())
            .await
            .unwrap_err();
        assert!(e.starts_with("代理监听地址无效 `  not-an-addr `:"), "{e}");
        assert!(!state.is_running());
        let e2 = state
            .start("127.0.0.1:99999", false, pool.clone())
            .await
            .unwrap_err();
        assert!(
            e2.starts_with("代理监听地址无效 `127.0.0.1:99999`:"),
            "{e2}"
        );
        let e3 = state.start("", true, pool.clone()).await.unwrap_err();
        assert!(e3.starts_with("代理监听地址无效 ``:"), "{e3}");
        assert!(!state.is_running());

        *state.last_error.lock() = Some("old".to_string());
        let st = state
            .start(" 127.0.0.1:0 ", false, pool.clone())
            .await
            .unwrap();
        assert!(st.running);
        assert!(st.bind.starts_with("127.0.0.1:"));
        assert_ne!(st.bind, "127.0.0.1:8890");
        assert!(!st.allow_direct_fallback);
        assert_eq!(st.total_conns, 0);
        assert_eq!(st.active_conns, 0);
        assert!(st.last_exit.is_none());
        assert!(st.last_error.is_none(), "start clears previous last_error");
        assert!(state.is_running());
        assert!(state.shutdown.lock().is_some());

        let mut conn = TcpStream::connect(&st.bind).await.unwrap();
        conn.write_all(b"GET http://example.invalid/ HTTP/1.1\r\n\r\n")
            .await
            .unwrap();
        let mut tmp = [0u8; 8];
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), conn.read(&mut tmp)).await;
        let mut found = None;
        for _ in 0..200 {
            if let Some(e) = state.last_error.lock().clone() {
                if state.active_conns.load(Ordering::Relaxed) == 0 {
                    found = Some(e);
                    break;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(found.as_deref(), Some("代理池暂无可用活节点且禁止直连兜底"));
        let st_err = state.status();
        assert_eq!(st_err.total_conns, 1);
        assert_eq!(st_err.active_conns, 0);
        assert!(st_err.last_exit.is_none());
        drop(conn);

        state.stop();
        assert!(!state.is_running());
        assert!(state.shutdown.lock().is_none());
        state.stop();
        assert!(!state.is_running());

        let st_restart = state
            .start("127.0.0.1:0", true, pool.clone())
            .await
            .unwrap();
        assert!(st_restart.running);
        assert!(st_restart.allow_direct_fallback);
        assert!(st_restart.last_error.is_none());
        state.stop();

        let blocker = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let baddr = blocker.local_addr().unwrap().to_string();
        let state2 = Arc::new(LocalForwardProxy::new_stopped());
        let eb = state2.start(&baddr, true, pool.clone()).await.unwrap_err();
        assert!(
            eb.starts_with(&format!("绑定本地代理端口 {baddr} 失败:")),
            "{eb}"
        );
        assert!(!state2.is_running());
        assert_eq!(*state2.bind.lock(), "127.0.0.1:8890");
        drop(blocker);

        drop(pool);
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[tokio::test]
    async fn local_forward_connect_via_and_protocol_errors_edges() {
        tokio::time::timeout(std::time::Duration::from_secs(30), async {
            let e = connect_target_via("127.0.0.1", 9, None, false)
                .await
                .unwrap_err();
            assert_eq!(e, "上游代理无法抵达 127.0.0.1:9");
            let e = connect_target_via("example.invalid", 443, Some("not a url"), false)
                .await
                .unwrap_err();
            assert_eq!(e, "上游代理无法抵达 example.invalid:443");
            let dead = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let dead_addr = dead.local_addr().unwrap();
            drop(dead);
            let dp = dead_addr.port();
            let e =
                connect_target_via("127.0.0.1", dp, Some(&format!("http://{dead_addr}")), false)
                    .await
                    .unwrap_err();
            assert_eq!(e, format!("上游代理无法抵达 127.0.0.1:{dp}"));
            let e = connect_target_via(
                "127.0.0.1",
                dp,
                Some(&format!("socks5://{dead_addr}")),
                false,
            )
            .await
            .unwrap_err();
            assert_eq!(e, format!("上游代理无法抵达 127.0.0.1:{dp}"));
            let e = connect_target_via("127.0.0.1", dp, None, true)
                .await
                .unwrap_err();
            assert!(e.starts_with(&format!("直连 127.0.0.1:{dp} 失败:")), "{e}");

            let up = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let up_addr = up.local_addr().unwrap();
            let srv = tokio::spawn(async move {
                let (mut s, _) = up.accept().await.unwrap();
                let req = String::from_utf8_lossy(&read_hdr(&mut s).await).to_string();
                s.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                    .await
                    .unwrap();
                let mut b = [0u8; 4];
                s.read_exact(&mut b).await.unwrap();
                s.write_all(b"PONG").await.unwrap();
                req
            });
            let mut stream = connect_target_via(
                "example.com",
                8443,
                Some(&format!("http://user:pass@{up_addr}")),
                false,
            )
            .await
            .unwrap();
            stream.write_all(b"ping").await.unwrap();
            let mut b = [0u8; 4];
            stream.read_exact(&mut b).await.unwrap();
            assert_eq!(&b, b"PONG");
            let req = srv.await.unwrap();
            assert!(
                req.starts_with("CONNECT example.com:8443 HTTP/1.1\r\n"),
                "{req}"
            );
            assert!(req.contains("Host: example.com:8443\r\n"));
            assert!(req.contains("Proxy-Connection: keep-alive\r\n"));
            assert!(
                req.contains("Proxy-Authorization: Basic dXNlcjpwYXNz\r\n"),
                "{req}"
            );
            assert!(req.ends_with("\r\n\r\n"));

            let noauth_up = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let na_addr = noauth_up.local_addr().unwrap();
            let na_srv = tokio::spawn(async move {
                let (mut s, _) = noauth_up.accept().await.unwrap();
                let req = String::from_utf8_lossy(&read_hdr(&mut s).await).to_string();
                s.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
                req
            });
            let mut stream =
                connect_target_via("127.0.0.1", 80, Some(&format!("http://{na_addr}/")), false)
                    .await
                    .unwrap();
            let req = na_srv.await.unwrap();
            assert!(
                req.starts_with("CONNECT 127.0.0.1:80 HTTP/1.1\r\n"),
                "{req}"
            );
            assert!(req.contains("Host: 127.0.0.1:80\r\n"));
            assert!(!req.contains("Proxy-Authorization"), "{req}");
            let _ = stream.write_all(b"x").await;

            let bad_up = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let bad_addr = bad_up.local_addr().unwrap();
            let bad_srv = tokio::spawn(async move {
                let (mut s, _) = bad_up.accept().await.unwrap();
                let _ = read_hdr(&mut s).await;
                s.write_all(b"HTTP/1.1 407 Proxy Auth Required\r\n\r\n")
                    .await
                    .unwrap();
            });
            let e = connect_target_via(
                "example.com",
                443,
                Some(&format!("http://{bad_addr}")),
                false,
            )
            .await
            .unwrap_err();
            assert_eq!(e, "上游代理无法抵达 example.com:443");
            bad_srv.await.unwrap();

            let sl = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let sl_addr = sl.local_addr().unwrap();
            let sl_srv = tokio::spawn(async move {
                let (mut s, _) = sl.accept().await.unwrap();
                let mut g = [0u8; 3];
                s.read_exact(&mut g).await.unwrap();
                s.write_all(&[5, 0]).await.unwrap();
                let mut hdr = [0u8; 5];
                s.read_exact(&mut hdr).await.unwrap();
                let mut rest = vec![0u8; hdr[4] as usize + 2];
                s.read_exact(&mut rest).await.unwrap();
                let host = String::from_utf8_lossy(&rest[..rest.len() - 2]).to_string();
                let port = u16::from_be_bytes([rest[rest.len() - 2], rest[rest.len() - 1]]);
                s.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 80])
                    .await
                    .unwrap();
                let mut b = [0u8; 4];
                s.read_exact(&mut b).await.unwrap();
                s.write_all(b"PONG").await.unwrap();
                (g.to_vec(), hdr.to_vec(), host, port)
            });
            let mut stream = connect_target_via(
                "example.com",
                443,
                Some(&format!("socks5://{sl_addr}")),
                false,
            )
            .await
            .unwrap();
            stream.write_all(b"ping").await.unwrap();
            let mut b = [0u8; 4];
            stream.read_exact(&mut b).await.unwrap();
            assert_eq!(&b, b"PONG");
            let (g, hdr, host, port) = sl_srv.await.unwrap();
            assert_eq!(g, vec![5, 1, 0]);
            assert_eq!(hdr, vec![5, 1, 0, 3, 11]);
            assert_eq!(host, "example.com");
            assert_eq!(port, 443);

            let al = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let al_addr = al.local_addr().unwrap();
            let al_srv = tokio::spawn(async move {
                let (mut s, _) = al.accept().await.unwrap();
                let mut g = [0u8; 4];
                s.read_exact(&mut g).await.unwrap();
                s.write_all(&[5, 2]).await.unwrap();
                let mut a = [0u8; 5];
                s.read_exact(&mut a).await.unwrap();
                s.write_all(&[1, 0]).await.unwrap();
                let mut r = [0u8; 5];
                s.read_exact(&mut r).await.unwrap();
                let mut tail = [0u8; 13];
                s.read_exact(&mut tail).await.unwrap();
                s.write_all(&[5, 0, 0, 3, 2, b'x', b'y', 0, 80])
                    .await
                    .unwrap();
                let mut b = [0u8; 4];
                s.read_exact(&mut b).await.unwrap();
                s.write_all(b"PONG").await.unwrap();
                (g.to_vec(), a.to_vec(), r.to_vec())
            });
            let mut stream = connect_target_via(
                "example.com",
                443,
                Some(&format!("socks5h://u:p@{al_addr}")),
                false,
            )
            .await
            .unwrap();
            stream.write_all(b"ping").await.unwrap();
            let mut b = [0u8; 4];
            stream.read_exact(&mut b).await.unwrap();
            assert_eq!(&b, b"PONG");
            let (g, a, r) = al_srv.await.unwrap();
            assert_eq!(g, vec![5, 2, 0, 2]);
            assert_eq!(a, vec![1, 1, b'u', 1, b'p']);
            assert_eq!(r, vec![5, 1, 0, 3, 11]);

            let rl = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let rl_addr = rl.local_addr().unwrap();
            let rl_srv = tokio::spawn(async move {
                let (mut s, _) = rl.accept().await.unwrap();
                let mut g = [0u8; 3];
                s.read_exact(&mut g).await.unwrap();
                s.write_all(&[5, 5]).await.unwrap();
            });
            let e = connect_target_via(
                "example.com",
                443,
                Some(&format!("socks5://{rl_addr}")),
                false,
            )
            .await
            .unwrap_err();
            assert_eq!(e, "上游代理无法抵达 example.com:443");
            rl_srv.await.unwrap();

            let (mut cli, srv) = tcp_pair().await;
            let hs = tokio::spawn(handle_socks5(srv, None, false));
            cli.write_all(&[5, 1, 0]).await.unwrap();
            let mut m = [0u8; 2];
            cli.read_exact(&mut m).await.unwrap();
            assert_eq!(m, [5, 0]);
            cli.write_all(&[5, 1, 0, 5]).await.unwrap();
            assert_eq!(hs.await.unwrap().unwrap_err(), "未知 SOCKS5 地址类型");

            let (mut cli, srv) = tcp_pair().await;
            let hs2 = tokio::spawn(handle_socks5(srv, None, false));
            cli.write_all(&[5, 2, 0, 2, 0x05, 0x01, 0, 1, 127, 0, 0, 1, 0, 9])
                .await
                .unwrap();
            let mut m = [0u8; 2];
            cli.read_exact(&mut m).await.unwrap();
            assert_eq!(
                hs2.await.unwrap().unwrap_err(),
                "上游代理无法抵达 127.0.0.1:9"
            );

            let echo = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let echo_addr = echo.local_addr().unwrap();
            let echo_t = tokio::spawn(async move {
                let (mut s, _) = echo.accept().await.unwrap();
                let mut b = [0u8; 4];
                s.read_exact(&mut b).await.unwrap();
                s.write_all(b"PONG").await.unwrap();
            });
            let (mut cli, srv) = tcp_pair().await;
            let hs3 = tokio::spawn(handle_socks5(srv, None, true));
            cli.write_all(&[5, 1, 0]).await.unwrap();
            let mut m = [0u8; 2];
            cli.read_exact(&mut m).await.unwrap();
            assert_eq!(m, [5, 0]);
            let ep = echo_addr.port().to_be_bytes();
            cli.write_all(&[5, 1, 0, 1, 127, 0, 0, 1, ep[0], ep[1]])
                .await
                .unwrap();
            let mut rep = [0u8; 10];
            cli.read_exact(&mut rep).await.unwrap();
            assert_eq!(rep, [5, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
            cli.write_all(b"ping").await.unwrap();
            let mut b = [0u8; 4];
            cli.read_exact(&mut b).await.unwrap();
            assert_eq!(&b, b"PONG");
            echo_t.await.unwrap();
            hs3.abort();

            let (cli, srv) = tcp_pair().await;
            let he = tokio::spawn(handle_http(srv, None, false));
            drop(cli);
            assert!(he.await.unwrap().is_ok());

            let (mut cli, srv) = tcp_pair().await;
            let he2 = tokio::spawn(handle_http(srv, None, false));
            cli.write_all(b"GET /x HTTP/1.1\r\nHost: a\r\n\r\n")
                .await
                .unwrap();
            assert_eq!(he2.await.unwrap().unwrap_err(), "HTTP 代理需要完整 URL");

            let (mut cli, srv) = tcp_pair().await;
            let he3 = tokio::spawn(handle_http(srv, None, false));
            cli.write_all(b"CONNECT example.com HTTP/1.1\r\n\r\n")
                .await
                .unwrap();
            assert_eq!(
                he3.await.unwrap().unwrap_err(),
                "上游代理无法抵达 example.com:443"
            );

            let (mut cli, srv) = tcp_pair().await;
            let he4 = tokio::spawn(handle_http(srv, None, false));
            cli.write_all(&vec![b'A'; 17000]).await.unwrap();
            assert_eq!(he4.await.unwrap().unwrap_err(), "HTTP 代理请求头过长");

            let echo1 = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let e1_addr = echo1.local_addr().unwrap();
            let e1 = tokio::spawn(async move {
                let (mut s, _) = echo1.accept().await.unwrap();
                let mut b = [0u8; 4];
                s.read_exact(&mut b).await.unwrap();
                s.write_all(b"PONG").await.unwrap();
            });
            let (mut cli, srv) = tcp_pair().await;
            let hc = tokio::spawn(handle_http(srv, None, true));
            let req = format!("CONNECT {e1_addr} HTTP/1.1\r\nHost: {e1_addr}\r\n\r\n");
            cli.write_all(req.as_bytes()).await.unwrap();
            let resp = read_hdr(&mut cli).await;
            assert_eq!(
                String::from_utf8_lossy(&resp),
                "HTTP/1.1 200 Connection Established\r\n\r\n"
            );
            cli.write_all(b"ping").await.unwrap();
            let mut b = [0u8; 4];
            cli.read_exact(&mut b).await.unwrap();
            assert_eq!(&b, b"PONG");
            e1.await.unwrap();
            hc.abort();

            let echo2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let e2_addr = echo2.local_addr().unwrap();
            let e2 = tokio::spawn(async move {
                let (mut s, _) = echo2.accept().await.unwrap();
                let mut b = vec![0u8; 2048];
                let n = s.read(&mut b).await.unwrap();
                s.write_all(&b[..n]).await.unwrap();
            });
            let (mut cli, srv) = tcp_pair().await;
            let hg = tokio::spawn(handle_http(srv, None, true));
            let req = format!("GET http://{e2_addr}/x HTTP/1.1\r\nHost: h\r\n\r\n");
            cli.write_all(req.as_bytes()).await.unwrap();
            let resp = read_hdr(&mut cli).await;
            assert_eq!(&resp, req.as_bytes());
            e2.await.unwrap();
            hg.abort();
        })
        .await
        .unwrap();
    }

    // ---------- v0.2.538：CONNECT 目标解析（IPv6 方括号 / zone / 端口边界） ----------

    #[test]
    fn v538_split_connect_target_ipv6_zone_and_port_edges() {
        assert_eq!(split_connect_target("example.com:8443"), ("example.com".into(), 8443));
        assert_eq!(split_connect_target("example.com"), ("example.com".into(), 443));
        assert_eq!(split_connect_target("  example.com:443  "), ("example.com".into(), 443));
        assert_eq!(split_connect_target("[::1]:443"), ("::1".into(), 443));
        assert_eq!(split_connect_target("[::1]"), ("::1".into(), 443));
        assert_eq!(split_connect_target("[2001:db8::1]:8443"), ("2001:db8::1".into(), 8443));
        assert_eq!(split_connect_target("[fe80::1%eth0]:443"), ("fe80::1".into(), 443));
        assert_eq!(split_connect_target("[::1]:0"), ("::1".into(), 443), "端口 0 回落默认 443");
        assert_eq!(split_connect_target("[::1]:abc"), ("::1".into(), 443));
        assert_eq!(split_connect_target("example.com:0"), ("example.com".into(), 443));
        assert_eq!(split_connect_target("example.com:65536"), ("example.com".into(), 443));
        assert_eq!(split_connect_target("example.com:65535"), ("example.com".into(), 65535));
        assert_eq!(split_connect_target("example.com:1"), ("example.com".into(), 1));
        assert_eq!(split_connect_target("example.com:-1"), ("example.com".into(), 443));
        assert_eq!(split_connect_target("2001:db8::1"), ("2001:db8::1".into(), 443));
        assert_eq!(split_connect_target(""), ("".into(), 443));
        assert_eq!(split_connect_target(":443"), (":443".into(), 443));
        assert_eq!(split_connect_target("[::1"), ("[::1".into(), 443), "缺右括号不吞字符");
        assert_eq!(split_connect_target("[fe80::1%25eth0]:8443"), ("fe80::1".into(), 8443));
    }

    #[tokio::test]
    async fn v538_handle_http_connect_routes_ipv6_and_uppercase_method() {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            for (req, want) in [
                ("CONNECT [::1]:443 HTTP/1.1\r\n\r\n", "上游代理无法抵达 ::1:443"),
                ("CONNECT [::1]:0 HTTP/1.1\r\n\r\n", "上游代理无法抵达 ::1:443"),
                ("connect example.com:8443 HTTP/1.1\r\n\r\n", "上游代理无法抵达 example.com:8443"),
                ("CONNECT example.com:0 HTTP/1.1\r\n\r\n", "上游代理无法抵达 example.com:443"),
            ] {
                let (mut cli, srv) = tcp_pair().await;
                let h = tokio::spawn(handle_http(srv, None, false));
                cli.write_all(req.as_bytes()).await.unwrap();
                let got = h.await.unwrap().unwrap_err();
                assert_eq!(got, want, "req {req:?}");
            }
        })
        .await
        .unwrap();
    }

    // ---- v0.2.555：上游 CONNECT 回包状态行只认 HTTP/x.y 后紧跟 200 ----
    #[test]
    fn v555_connect_reply_is_200_requires_http_status_line_with_exact_200() {
        // 手算：取首行按空白切两段，第一段须以 "HTTP/" 开头，第二段须恰为 "200"。
        assert!(connect_reply_is_200("HTTP/1.1 200 Connection Established\r\n\r\n"));
        assert!(connect_reply_is_200("HTTP/1.0 200 OK"));
        assert!(connect_reply_is_200("  HTTP/1.1   200  "));
        assert!(connect_reply_is_200("HTTP/2 200\r\nX: 404"));
        // 旧写法只做 contains(" 200 ")：首行无状态码但头部某行恰有 ` 200 ` 会误判成功。
        assert!(!connect_reply_is_200("garbage\r\nX-Note: got 200 here\r\n"));
        assert!(!connect_reply_is_200("X 200 OK\r\n"));
        // 状态码必须恰为 200：2000 / 0200 / 201 都不算。
        assert!(!connect_reply_is_200("HTTP/1.1 2000 Weird"));
        assert!(!connect_reply_is_200("HTTP/1.1 0200 Leading"));
        assert!(!connect_reply_is_200("HTTP/1.1 201 Created"));
        assert!(!connect_reply_is_200("HTTP/1.1 403 Forbidden"));
        // 非 HTTP 协议前缀 / 缺状态码 / 空串 / 仅协议。
        assert!(!connect_reply_is_200("ICY 200 OK"));
        assert!(!connect_reply_is_200("HTTP/1.1"));
        assert!(!connect_reply_is_200(""));
        assert!(!connect_reply_is_200("\r\nHTTP/1.1 200 OK"));
        // 末尾不带换行时同样看第一行。
        assert!(connect_reply_is_200("HTTP/1.1 200"));
    }

    // ---------- v0.2.590：上游目标 host:port 拼装抽成纯函数 v590_lp_socks_target_host_port ----------
    #[test]
    fn v590_lp_socks_target_host_port_branches() {
        // 常规 IPv4 / 域名：直接 host:port，与旧内联式逐字节一致。
        assert_eq!(v590_lp_socks_target_host_port("127.0.0.1", 8080), "127.0.0.1:8080");
        assert_eq!(v590_lp_socks_target_host_port("example.com", 443), "example.com:443");
        assert_eq!(v590_lp_socks_target_host_port("example.com", 0), "example.com:0");
        assert_eq!(v590_lp_socks_target_host_port("example.com", 65535), "example.com:65535");
        // IPv6 字面量（含 `:`）：套方括号。
        assert_eq!(v590_lp_socks_target_host_port("::1", 443), "[::1]:443");
        assert_eq!(v590_lp_socks_target_host_port("2001:db8::1", 8443), "[2001:db8::1]:8443");
        // 已带方括号的主机不重复套括号。
        assert_eq!(v590_lp_socks_target_host_port("[::1]", 443), "[::1]:443");
        // 首尾空白 trim 后一致。
        assert_eq!(v590_lp_socks_target_host_port("  example.com  ", 80), "example.com:80");
        // 退化守卫：空串 / 纯空白主机回落回环地址，不拼出非法目标。
        assert_eq!(v590_lp_socks_target_host_port("", 443), "127.0.0.1:443");
        assert_eq!(v590_lp_socks_target_host_port("   ", 1080), "127.0.0.1:1080");
        // 与旧内联写法逐字节一致（正常主机，未带方括号）。
        for (h, p) in [("127.0.0.1", 80u16), ("example.com", 443), ("::1", 8080), ("2001:db8::2", 443)] {
            let old = if h.contains(':') { format!("[{h}]:{p}") } else { format!("{h}:{p}") };
            assert_eq!(v590_lp_socks_target_host_port(h, p), old, "h={h} p={p}");
        }
    }

    // ---------- v0.2.645：HTTP 请求头超长判断抽成纯函数 v645_http_header_too_long ----------
    #[test]
    fn v645_http_header_too_long_matches_inline_and_edges() {
        use super::v645_http_header_too_long;

        // 上限 16384 以内（含恰好 16384）不报超长；16385 起（含 16385 与 usize::MAX）报超长。
        assert!(!v645_http_header_too_long(0));
        assert!(!v645_http_header_too_long(1));
        assert!(!v645_http_header_too_long(16383));
        assert!(!v645_http_header_too_long(16384));
        assert!(v645_http_header_too_long(16385));
        assert!(v645_http_header_too_long(16386));
        assert!(v645_http_header_too_long(1_000_000));
        // usize 边界：最大值 saturating/无溢出，判断为 true。
        assert!(v645_http_header_too_long(usize::MAX));
        assert!(v645_http_header_too_long(usize::MAX - 1));
        // 与旧内联 `len > 16384` 逐值一致，并统计判超长的个数。
        let vals = [
            0usize,
            1,
            4096,
            16383,
            16384,
            16385,
            16386,
            32768,
            usize::MAX - 1,
            usize::MAX,
        ];
        let mut cases = 0usize;
        let mut too_long = 0usize;
        for len in vals {
            let old = len > 16384;
            assert_eq!(v645_http_header_too_long(len), old, "len={len}");
            if v645_http_header_too_long(len) {
                too_long += 1;
            }
            cases += 1;
        }
        assert_eq!(cases, 10);
        assert_eq!(too_long, 5);
        // 边界两侧逐值对照（16380..=16390）：仅 16385..=16390 共 6 个判超长。
        let mut high = 0usize;
        for len in 16380usize..=16390 {
            let old = len > 16384;
            assert_eq!(v645_http_header_too_long(len), old, "len={len}");
            if old {
                high += 1;
            }
        }
        assert_eq!(high, 6);
    }

    #[test]
    fn v569_parse_forward_bind_addr_trims_and_rejects_bad_ports() {
        // 手算：trim 后交给 SocketAddr 解析；常规回环 / 通配 / IPv6 字面量逐字段一致。
        assert_eq!(
            parse_forward_bind_addr("127.0.0.1:8890").unwrap(),
            "127.0.0.1:8890".parse::<SocketAddr>().unwrap()
        );
        assert_eq!(
            parse_forward_bind_addr("  127.0.0.1:8890\t").unwrap(),
            "127.0.0.1:8890".parse::<SocketAddr>().unwrap()
        );
        assert_eq!(
            parse_forward_bind_addr("[::1]:8890").unwrap(),
            "[::1]:8890".parse::<SocketAddr>().unwrap()
        );
        assert_eq!(parse_forward_bind_addr("0.0.0.0:0").unwrap().port(), 0);
        // 空 / 纯空白 / 缺端口 / 端口越界 / 非地址均报错，错误前缀与旧内联一致。
        for bad in ["", "   ", "127.0.0.1", "127.0.0.1:65536", "not-an-addr", "localhost:8890"] {
            let err = parse_forward_bind_addr(bad).unwrap_err();
            assert!(
                err.starts_with(&format!("代理监听地址无效 `{bad}`: ")),
                "bad={bad:?} err={err:?}"
            );
        }
    }
}
