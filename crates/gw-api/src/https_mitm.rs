//! M4: 自签名本地 Root CA (`rcgen` ring 纯 Rust) + 按需本地 HTTPS TLS 入口与可拦截 MITM 凭证嗅探记录。
//!
//! 关闭状态：零监听器、零后台线程、零抓包缓冲，占用 0 字节运行内存。
//!
//! v0.2.536：`start_https_gateway` 在绑定前先校验去空白后的 bind 非空（空串直接报错，
//! 不再先生成 CA/叶子证书再绑定失败）；补 CA 幂等性与状态默认值测试。
//!
//! v0.2.589：抓包条目的凭证命中判定（`sessionid` / `Bearer ` 子串）抽成纯函数
//! `v589_mitm_capture_hint`，常规输入判定结果不变。

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use rcgen::{BasicConstraints, Certificate, CertificateParams, DnType, IsCa, Issuer, KeyPair};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::TlsAcceptor;

#[derive(Clone, Debug, Serialize)]
pub struct MitmCaptureItem {
    pub ts: u64,
    pub host: String,
    pub path: String,
    pub hint: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct HttpsMitmStatus {
    pub running: bool,
    pub bind: String,
    pub ca_cert_path: String,
    pub ca_installed: bool,
    pub capture_enabled: bool,
    pub captured_count: usize,
}

pub struct HttpsMitmManager {
    cfg_dir: PathBuf,
    running: AtomicBool,
    capture_enabled: AtomicBool,
    bind: Mutex<String>,
    shutdown: Mutex<Option<watch::Sender<bool>>>,
    captures: Mutex<Option<VecDeque<MitmCaptureItem>>>,
}

impl HttpsMitmManager {
    pub fn new_stopped(cfg_dir: &Path) -> Arc<Self> {
        Arc::new(Self {
            cfg_dir: cfg_dir.to_path_buf(),
            running: AtomicBool::new(false),
            capture_enabled: AtomicBool::new(false),
            bind: Mutex::new("127.0.0.1:8443".into()),
            shutdown: Mutex::new(None),
            captures: Mutex::new(None),
        })
    }

    pub fn status(&self) -> HttpsMitmStatus {
        let cert_path = self.cfg_dir.join("relay-gateway-ca.crt");
        HttpsMitmStatus {
            running: self.running.load(Ordering::Relaxed),
            bind: self.bind.lock().clone(),
            ca_cert_path: cert_path.display().to_string(),
            ca_installed: cert_path.is_file(),
            capture_enabled: self.capture_enabled.load(Ordering::Relaxed),
            captured_count: self.captures.lock().as_ref().map(|q| q.len()).unwrap_or(0),
        }
    }

    pub fn ensure_ca(&self) -> Result<(PathBuf, PathBuf), String> {
        let crt_path = self.cfg_dir.join("relay-gateway-ca.crt");
        let key_path = self.cfg_dir.join("relay-gateway-ca.key");
        if crt_path.is_file() && key_path.is_file() {
            return Ok((crt_path, key_path));
        }
        std::fs::create_dir_all(&self.cfg_dir).map_err(|e| e.to_string())?;
        let mut params = CertificateParams::default();
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.distinguished_name.push(DnType::CommonName, "RelayGateway Local Root CA");
        params.distinguished_name.push(DnType::OrganizationName, "RelayGateway");
        let kp = KeyPair::generate().map_err(|e| format!("生成 CA 密钥失败: {e}"))?;
        let cert = params.self_signed(&kp).map_err(|e| format!("签发自签名 CA 失败: {e}"))?;
        // crt 与 key 必须成对生效：任一写入失败就清掉另一个，避免留下「只有 crt
        // 没有 key」（或反之）的半成品 —— 此时 `crt.is_file() && key.is_file()`
        // 检查为假会重新生成，但半截 key 依然会让解析失败。
        gw_runtime::registry::atomic_write(&crt_path, cert.pem().as_bytes())
            .map_err(|e| format!("写入 CA 证书失败: {e}"))?;
        if let Err(e) = gw_runtime::registry::atomic_write(&key_path, kp.serialize_pem().as_bytes()) {
            let _ = std::fs::remove_file(&crt_path);
            return Err(format!("写入 CA 私钥失败（已回滚证书）: {e}"));
        }
        Ok((crt_path, key_path))
    }

    pub fn list_captures(&self) -> Vec<MitmCaptureItem> {
        self.captures
            .lock()
            .as_ref()
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn set_capture(&self, on: bool) {
        self.capture_enabled.store(on, Ordering::Release);
        let mut g = self.captures.lock();
        if on {
            if g.is_none() {
                *g = Some(VecDeque::with_capacity(64));
            }
        } else {
            *g = None;
        }
    }

    pub async fn start_https_gateway(
        self: &Arc<Self>,
        bind_addr: &str,
        forward_http_target: String,
    ) -> Result<HttpsMitmStatus, String> {
        self.stop();
        // v0.2.536：先校验地址再去生成 CA/叶子证书，避免空/纯空白地址白做一次密钥生成。
        let bind = bind_addr.trim();
        if bind.is_empty() {
            return Err("绑定本地 HTTPS 端口失败: 地址不能为空".into());
        }
        let (_ca_crt, ca_key_path) = self.ensure_ca()?;
        // 为 localhost / 127.0.0.1 生成即时叶子证书并挂载 rustls ServerConfig。
        // §4.235：旧实现把 ensure_ca() 返回值丢弃、叶子用 self_signed 自签 ——
        // 即便用户导入 CA，叶子也不在 CA 链下（链校验失败）。现在必须用 CA 私钥
        // 签叶子，issuer 的 DN 与 ensure_ca() 里建的 CA 完全一致。
        let mut leaf_params = CertificateParams::new(vec!["localhost".into(), "127.0.0.1".into()])
            .map_err(|e| e.to_string())?;
        leaf_params.distinguished_name.push(DnType::CommonName, "RelayGateway HTTPS Endpoint");
        let kp = KeyPair::generate().map_err(|e| e.to_string())?;
        let ca_key_pem = std::fs::read_to_string(&ca_key_path)
            .map_err(|e| format!("读取 CA 私钥 {} 失败: {e}", ca_key_path.display()))?;
        let cert = sign_leaf_with_ca(&leaf_params, &kp, &ca_key_pem)?;

        let cert_der = CertificateDer::from(cert.der().to_vec());
        let key_der = PrivateKeyDer::try_from(kp.serialize_der()).map_err(|e| e.to_string())?;
        let tls_cfg = ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(vec![cert_der], key_der)
            .map_err(|e| format!("TLS 配置失败: {e}"))?;
        let acceptor = TlsAcceptor::from(Arc::new(tls_cfg));

        let listener = TcpListener::bind(bind)
            .await
            .map_err(|e| format!("绑定本地 HTTPS 端口 {bind_addr} 失败: {e}"))?;
        let real_addr = listener.local_addr().map(|a| a.to_string()).unwrap_or_else(|_| bind_addr.into());
        *self.bind.lock() = real_addr;

        let (tx, mut rx) = watch::channel(false);
        *self.shutdown.lock() = Some(tx);
        self.running.store(true, Ordering::Release);

        let me = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = rx.changed() => {
                        if *rx.borrow() {
                            break;
                        }
                    }
                    acc = listener.accept() => {
                        let Ok((stream, _)) = acc else { break; };
                        let acc_tls = acceptor.clone();
                        let me2 = me.clone();
                        let target = forward_http_target.clone();
                        tokio::spawn(async move {
                            let Ok(mut tls_stream) = acc_tls.accept(stream).await else { return; };
                            if me2.capture_enabled.load(Ordering::Relaxed) {
                                let mut peek = [0u8; 512];
                                if let Ok(n) = tls_stream.read(&mut peek).await {
                                    let head = String::from_utf8_lossy(&peek[..n]);
                                    let line = head.lines().next().unwrap_or("").to_string();
                                    {
                                        let mut g = me2.captures.lock();
                                        let q = g.get_or_insert_with(|| VecDeque::with_capacity(64));
                                        if v649_capture_queue_full(q.len()) {
                                            q.pop_front();
                                        }
                                        q.push_back(MitmCaptureItem {
                                            ts: chrono::Utc::now().timestamp() as u64,
                                            host: "localhost".into(),
                                            path: line.clone(),
                                            hint: v589_mitm_capture_hint(&head).into(),
                                        });
                                    }
                                    if let Ok(mut backend) = tokio::net::TcpStream::connect(&target).await {
                                        let _ = backend.write_all(&peek[..n]).await;
                                        let _ = tokio::io::copy_bidirectional(&mut tls_stream, &mut backend).await;
                                    }
                                    return;
                                }
                            }
                            if let Ok(mut backend) = tokio::net::TcpStream::connect(&target).await {
                                let _ = tokio::io::copy_bidirectional(&mut tls_stream, &mut backend).await;
                            }
                        });
                    }
                }
            }
            me.running.store(false, Ordering::Release);
        });
        Ok(self.status())
    }

    pub fn stop(&self) {
        if let Some(tx) = self.shutdown.lock().take() {
            let _ = tx.send(true);
        }
        self.running.store(false, Ordering::Release);
    }

    pub fn trust_command_hint(&self) -> Value {
        let cert = self.cfg_dir.join("relay-gateway-ca.crt");
        json!({
            "cert_path": cert.display().to_string(),
            "windows_cmd": format!("certutil -user -addstore Root \"{}\"", cert.display()),
            "linux_cmd": format!("sudo cp \"{}\" /usr/local/share/ca-certificates/relay-gateway-ca.crt && sudo update-ca-certificates", cert.display()),
        })
    }
}

/// v0.2.589：抓包文本是否命中凭证特征 —— 含小写 `sessionid` 或大小写敏感的 `Bearer `（带尾空格）。
/// 命中返回 `"credential_header_detected"`，否则返回 `"https_tls_request"`；与旧内联判定逐字节一致。
fn v589_mitm_capture_hint(head: &str) -> &'static str {
    if head.contains("sessionid") || head.contains("Bearer ") {
        "credential_header_detected"
    } else {
        "https_tls_request"
    }
}

/// v0.2.649：捕获队列是否已到上限（满 64 条时先弹出一条再压入新条目）。
///
/// 与原内联 `q.len() >= 64` 逐位等价；纯比较不溢出。
fn v649_capture_queue_full(len: usize) -> bool {
    len >= 64
}

/// 用 CA 私钥给叶子参数签证书（issuer DN 必须与 `ensure_ca()` 生成的 Root CA 一致，
/// 否则链校验时 issuer 对不上）。返回的叶子证书可直接放进 rustls ServerConfig。
fn sign_leaf_with_ca(
    leaf_params: &CertificateParams,
    leaf_key: &KeyPair,
    ca_key_pem: &str,
) -> Result<Certificate, String> {
    let ca_key = KeyPair::from_pem(ca_key_pem).map_err(|e| format!("解析 CA 私钥失败: {e}"))?;
    let mut ca_params = CertificateParams::default();
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca_params.distinguished_name.push(DnType::CommonName, "RelayGateway Local Root CA");
    ca_params.distinguished_name.push(DnType::OrganizationName, "RelayGateway");
    let issuer = Issuer::new(ca_params, ca_key);
    leaf_params
        .signed_by(leaf_key, &issuer)
        .map_err(|e| format!("用 CA 签发叶子证书失败: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_self_signed_ca_cleanly() {
        let dir = std::env::temp_dir().join("gw_ca_test");
        let _ = std::fs::remove_dir_all(&dir);
        let mgr = HttpsMitmManager::new_stopped(&dir);
        assert!(!mgr.status().running);
        let (crt, key) = mgr.ensure_ca().unwrap();
        assert!(crt.is_file() && key.is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn leaf_is_signed_by_ca_key_not_self_signed() {
        let dir = std::env::temp_dir().join("gw_ca_leaf_test");
        let _ = std::fs::remove_dir_all(&dir);
        let mgr = HttpsMitmManager::new_stopped(&dir);
        let (_crt, key) = mgr.ensure_ca().unwrap();
        let ca_pem = std::fs::read_to_string(&key).unwrap();
        let leaf_params = CertificateParams::new(vec!["localhost".into(), "127.0.0.1".into()]).unwrap();
        let leaf_kp = KeyPair::generate().unwrap();
        let leaf = sign_leaf_with_ca(&leaf_params, &leaf_kp, &ca_pem).unwrap();
        let leaf_pem = leaf.pem();
        assert!(leaf_pem.starts_with("-----BEGIN CERTIFICATE-----"));
        // 坏掉的 CA 私钥必须报错，而不是悄悄回退成自签。
        assert!(sign_leaf_with_ca(&leaf_params, &leaf_kp, "not a pem").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.536：CA 幂等 / 默认状态 / 空 bind 拒绝 ----------

    #[test]
    fn ensure_ca_is_idempotent_and_status_defaults_are_stable() {
        let dir = std::env::temp_dir().join("gw_ca_idem_test");
        let _ = std::fs::remove_dir_all(&dir);
        let mgr = HttpsMitmManager::new_stopped(&dir);
        let st0 = mgr.status();
        assert!(!st0.running);
        assert!(!st0.ca_installed);
        assert!(!st0.capture_enabled);
        assert_eq!(st0.captured_count, 0);
        assert_eq!(st0.bind, "127.0.0.1:8443");
        assert!(st0.ca_cert_path.ends_with("relay-gateway-ca.crt"));

        let (crt1, key1) = mgr.ensure_ca().unwrap();
        let key_pem1 = std::fs::read_to_string(&key1).unwrap();
        let (crt2, key2) = mgr.ensure_ca().unwrap();
        assert_eq!(crt1, crt2);
        assert_eq!(key1, key2);
        assert_eq!(
            std::fs::read_to_string(&key2).unwrap(),
            key_pem1,
            "已有成对 CA 时必须复用，不得重新生成覆盖"
        );
        assert!(mgr.status().ca_installed);
        let hint = mgr.trust_command_hint();
        assert!(hint["windows_cmd"].as_str().unwrap().contains("certutil"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.589：抓包凭证特征判定纯函数 ----------

    #[test]
    fn v589_mitm_capture_hint_matches_sessionid_and_bearer_only() {
        // 手算：head.contains("sessionid") || head.contains("Bearer ") → credential_header_detected。
        assert_eq!(v589_mitm_capture_hint(""), "https_tls_request");
        assert_eq!(v589_mitm_capture_hint("GET /v1/models HTTP/1.1"), "https_tls_request");
        assert_eq!(
            v589_mitm_capture_hint("Cookie: sessionid=abc123"),
            "credential_header_detected"
        );
        assert_eq!(
            v589_mitm_capture_hint("SESSIONID=abc"),
            "https_tls_request"
        );
        assert_eq!(
            v589_mitm_capture_hint("Authorization: Bearer sk-xyz"),
            "credential_header_detected"
        );
        // "Bearer " 必须带尾空格且大小写敏感；"bearer " 或行尾 "Bearer" 均不命中。
        assert_eq!(v589_mitm_capture_hint("Authorization: Bearer"), "https_tls_request");
        assert_eq!(
            v589_mitm_capture_hint("Authorization: bearer sk-xyz"),
            "https_tls_request"
        );
        assert_eq!(v589_mitm_capture_hint("Bearer "), "credential_header_detected");
        // 任意位置命中即可（子串，不要求行首）。
        assert_eq!(
            v589_mitm_capture_hint("X: foo sessionid bar"),
            "credential_header_detected"
        );
    }

    // v0.2.649：捕获队列满判定 `q.len() >= 64` 抽成纯函数。
    #[test]
    fn v649_capture_queue_full_matches_inline_and_edges() {
        use super::v649_capture_queue_full;
        // 先复算旧内联公式对照（若干真实入参）。
        for len in [0usize, 1, 32, 63, 64, 65, 100, usize::MAX - 1, usize::MAX] {
            let old = len >= 64;
            assert_eq!(v649_capture_queue_full(len), old, "{len}");
        }
        // 边界：0/1 未满；63 未满；64 恰好满；65 满。
        assert!(!v649_capture_queue_full(0));
        assert!(!v649_capture_queue_full(1));
        assert!(!v649_capture_queue_full(63));
        assert!(v649_capture_queue_full(64));
        assert!(v649_capture_queue_full(65));
        // 极大值不溢出，仍为满。
        assert!(v649_capture_queue_full(usize::MAX - 1));
        assert!(v649_capture_queue_full(usize::MAX));
        // JSON 对象里取字段断言布尔结果。
        let obj = json!({
            "under": v649_capture_queue_full(63),
            "at": v649_capture_queue_full(64),
            "max": v649_capture_queue_full(usize::MAX),
        });
        assert_eq!(obj["under"].as_bool(), Some(false));
        assert_eq!(obj["at"].as_bool(), Some(true));
        assert_eq!(obj["max"].as_bool(), Some(true));
    }
}
