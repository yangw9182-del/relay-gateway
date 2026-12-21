//! §4.435：自绘桌面端的后台 HTTP 通道与单实例互斥。
//!
//! 设计要点：
//! - 所有 `/api/*` 请求走一个常驻后台线程（持有 reqwest blocking Client + Authorization 头），
//!   UI 线程只投递 `Job`、在 `logic()` 里非阻塞收 `Event`，绝不卡帧；
//! - 每次响应后调用 `wake()`（即 `egui::Context::request_repaint`）唤醒 egui；
//! - 同一 key 在飞时不重复投递，避免搜索框每敲一个字发一串请求。

use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

use serde_json::Value;

pub type Key = String;

/// 投递给后台线程的一次 API 调用。
pub struct Job {
    pub key: Key,
    pub method: Method,
    pub path: String,
    pub body: Option<Value>,
    /// 这次调用成功后需要顺带刷新的 key（例如 POST 之后刷新 stats 与当前列表）。
    pub after: Vec<Key>,
    /// POST 成功后给用户的提示文案。
    pub toast: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Delete,
}

/// 后台线程回传 UI 的事件。
pub enum Event {
    /// GET 响应：key → 结果
    Res(Key, Result<Value, String>),
    /// 写操作（POST/DELETE）结果
    Done {
        key: Key,
        ok: bool,
        err: Option<String>,
        toast: Option<String>,
        after: Vec<Key>,
        /// §4.438：写操作成功时的响应 JSON（登录流程 / 导入结果等需要在 UI 里解析）。
        body: Option<Value>,
    },
}

struct Worker {
    base: String,
    client: reqwest::blocking::Client,
}

impl Worker {
    fn run(self, rx: Receiver<Job>, events: Sender<Event>, wake: Box<dyn Fn() + Send>) {
        while let Ok(job) = rx.recv() {
            let url = format!("{}{}", self.base, job.path);
            let rb = match job.method {
                Method::Get => self.client.get(&url),
                Method::Post => {
                    let rb = self.client.post(&url);
                    match &job.body {
                        Some(b) => rb.json(b),
                        None => rb,
                    }
                }
                Method::Delete => self.client.delete(&url),
            };
            let result = rb
                .send()
                .map_err(|e| format!("请求失败：{e}"))
                .and_then(|resp| {
                    let status = resp.status();
                    let text = resp.text().unwrap_or_default();
                    match serde_json::from_str::<Value>(&text) {
                        Ok(v) => {
                            if status.is_success() {
                                Ok(v)
                            } else {
                                let msg = v
                                    .get("error")
                                    .and_then(|e| e.as_str())
                                    .map(|s| s.to_string())
                                    .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
                                Err(msg)
                            }
                        }
                        Err(_) if status.is_success() => Ok(Value::Null),
                        Err(_) => Err(format!("HTTP {}", status.as_u16())),
                    }
                });
            match job.method {
                Method::Get => {
                    let _ = events.send(Event::Res(job.key, result));
                }
                _ => {
                    let (ok, err, body) = match result {
                        Ok(v) => (true, None, Some(v)),
                        Err(e) => (false, Some(e), None),
                    };
                    let _ = events.send(Event::Done {
                        key: job.key,
                        ok,
                        err,
                        toast: job.toast,
                        after: job.after,
                        body,
                    });
                }
            }
            wake();
        }
    }
}

/// 后台 HTTP 通道句柄（UI 线程持有）。
pub struct Api {
    jobs: Sender<Job>,
    events: Receiver<Event>,
    pub inflight: HashMap<Key, u64>,
    seq: u64,
}

impl Api {
    /// 启动后台线程。`wake` 在每次收到事件后被调用（传 `ctx.request_repaint`）。
    pub fn start(base_url: String, entry_key: String, wake: impl Fn() + Send + 'static) -> Self {
        let (ev_tx, ev_rx) = channel::<Event>();
        let (job_tx, job_rx) = channel::<Job>();
        let mut headers = reqwest::header::HeaderMap::new();
        if !entry_key.trim().is_empty() {
            if let Ok(v) = reqwest::header::HeaderValue::from_str(&format!(
                "Bearer {}",
                entry_key.trim()
            )) {
                headers.insert(reqwest::header::AUTHORIZATION, v);
            }
        }
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(25))
            .connect_timeout(Duration::from_secs(5))
            .default_headers(headers)
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new());
        let worker = Worker {
            base: base_url.trim_end_matches('/').to_string(),
            client,
        };
        let _ = std::thread::Builder::new()
            .name("ui-http".into())
            .spawn(move || worker.run(job_rx, ev_tx, Box::new(wake)));
        Self {
            jobs: job_tx,
            events: ev_rx,
            inflight: HashMap::new(),
            seq: 0,
        }
    }

    /// 发起 GET（去重：同 key 在飞时忽略）。
    pub fn get(&mut self, key: &str, path: &str) {
        self.submit(key, Method::Get, path, None, vec![], None);
    }

    /// 强制刷新（忽略 inflight 去重，用于“刷新”按钮与定时轮询）。
    pub fn get_force(&mut self, key: &str, path: &str) {
        self.inflight.remove(key);
        self.submit(key, Method::Get, path, None, vec![], None);
    }

    pub fn post(
        &mut self,
        path: &str,
        body: Option<Value>,
        toast: Option<String>,
        after: Vec<&str>,
    ) {
        let key = format!("POST {}", path);
        self.inflight.remove(&key);
        let after: Vec<Key> = after.into_iter().map(|s| s.to_string()).collect();
        self.submit(&key, Method::Post, path, body, after, toast);
    }

    pub fn delete(&mut self, path: &str, toast: Option<String>, after: Vec<&str>) {
        let key = format!("DELETE {}", path);
        self.inflight.remove(&key);
        let after: Vec<Key> = after.into_iter().map(|s| s.to_string()).collect();
        self.submit(&key, Method::Delete, path, None, after, toast);
    }

    fn submit(
        &mut self,
        key: &str,
        method: Method,
        path: &str,
        body: Option<Value>,
        after: Vec<Key>,
        toast: Option<String>,
    ) {
        if self.inflight.contains_key(key) {
            return;
        }
        self.seq += 1;
        let id = self.seq;
        self.inflight.insert(key.to_string(), id);
        let _ = self.jobs.send(Job {
            key: key.to_string(),
            method,
            path: path.to_string(),
            body,
            after,
            toast,
        });
    }

    /// UI 线程非阻塞排空事件队列。
    pub fn pump(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        while let Ok(ev) = self.events.try_recv() {
            match &ev {
                Event::Res(k, _) => {
                    self.inflight.remove(k);
                }
                Event::Done { key, .. } => {
                    self.inflight.remove(key);
                }
            }
            out.push(ev);
        }
        out
    }
}

// ---------- 单实例 ----------

/// Windows 单实例命名互斥；返回 true 表示本进程是唯一实例（拿到互斥）。
/// 拿不到时尝试唤醒已有主窗口（按标题 "Relay Gateway" 找顶层窗口）。
#[cfg(windows)]
pub fn claim_single_instance() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };
    let name: Vec<u16> = "Local\\RelayGatewayNativeUI\0".encode_utf16().collect();
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if handle.is_null() {
        return true;
    }
    let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if already {
        let title: Vec<u16> = "Relay Gateway\0".encode_utf16().collect();
        let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
        if !hwnd.is_null() {
            unsafe {
                ShowWindow(hwnd, SW_RESTORE);
                ShowWindow(hwnd, SW_SHOW);
                SetForegroundWindow(hwnd);
            }
        }
        return false;
    }
    // 故意不关闭句柄：随进程存活，由系统在进程退出时回收。
    true
}

#[cfg(not(windows))]
pub fn claim_single_instance() -> bool {
    true
}

/// 解码 PNG 为 egui 图标 RGBA（编译期内嵌，安装后单 exe 也有图标）。
pub fn decode_icon(bytes: &[u8]) -> Option<eframe::egui::IconData> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let color = info.color_type;
    let w = info.width;
    let h = info.height;
    let raw = &buf[..info.buffer_size()];
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    match color {
        png::ColorType::Rgba => rgba.extend_from_slice(raw),
        png::ColorType::Rgb => {
            for px in raw.as_chunks::<3>().0 {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for px in raw.as_chunks::<2>().0 {
                rgba.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
        }
        png::ColorType::Grayscale => {
            for &g in raw {
                rgba.extend_from_slice(&[g, g, g, 255]);
            }
        }
        _ => return None,
    }
    Some(eframe::egui::IconData {
        rgba,
        width: w,
        height: h,
    })
}

/// 托盘/菜单动作队列：tray-icon / muda 回调只推动作字符串 + 唤醒 egui（通过 request_repaint），
/// UI 在 `logic()` 里取出处理。
pub type ActionQueue = std::sync::Arc<std::sync::Mutex<Vec<String>>>;
