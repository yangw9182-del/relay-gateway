//! 本地统一混合转发代理口（HTTP CONNECT + SOCKS5 -> 活代理池，P1）+ 带代理环境变量启动外部应用。
//!
//! 关闭状态零监听、零后台任务、零堆缓冲；仅用户开启时才绑定 `127.0.0.1:8890`（可改）。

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
        let addr: SocketAddr = bind_addr
            .trim()
            .parse()
            .map_err(|e| format!("代理监听地址无效 `{bind_addr}`: {e}"))?;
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
                            let target_hp = if host.contains(':') {
                                format!("[{host}]:{port}")
                            } else {
                                format!("{host}:{port}")
                            };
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
                                    if head.lines().next().is_some_and(|l| l.contains(" 200 ")) {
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
        if buf.len() > 16384 {
            return Err("HTTP 代理请求头过长".into());
        }
    }
    let header_str = String::from_utf8_lossy(&buf[..hdr_end]);
    let first_line = header_str.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");

    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = target
            .rsplit_once(':')
            .and_then(|(h, p)| p.parse::<u16>().ok().map(|pn| (h.to_string(), pn)))
            .unwrap_or_else(|| (target.to_string(), 443));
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
}
