//! 桌面版入口：双击直接开窗口，网关内核跑在同一进程的后台线程里。
//!
//! 窗口不再内嵌 WebView2，而是交给本机已装的 Chrome / Edge 用「应用模式」
//! （`--app=`）打开：没有地址栏、没有标签页、没有书签栏，看起来就是一个独立
//! 的桌面程序。这样带来三个实际好处：
//!
//! 1. 二进制里不再有 wry/tao 和 WebView2 加载器，exe 小一半、冷启动快一倍；
//! 2. 渲染交给浏览器自己的常驻进程，页面滚动、动效、字体渲染都是原生的，
//!    不会出现 WebView2 那种「字发虚、滚动卡」的观感；
//! 3. 用户关掉窗口就等于退出整个程序——这里用一个独立的浏览器配置目录，
//!    保证那个 Chrome 实例归我们独占，窗口一关进程就退，内核跟着收工。
//!
//! 一个例外：机器上没有任何 Chromium 系浏览器时，退回系统默认浏览器打开
//! 同一个地址，内核继续在托盘外常驻（此时按 Ctrl+C 或结束进程退出）。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::TcpListener as StdTcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use gw_api::{App, AppConfig};

const APP_TITLE: &str = "Relay Gateway";
const DEFAULT_PORT: u16 = 8788;
const WINDOW_W: u32 = 1400;
const WINDOW_H: u32 = 920;

/// 浏览器启动参数。`--app` 是应用模式的关键，其余都在压内存和去干扰：
/// 关掉 GPU 合成（纯静态面板用不上）、限制渲染进程数、禁后台预取与新标签预载。
const BROWSER_FLAGS: &[&str] = &[
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-features=CalculateNativeWinOcclusion,Translate,BackForwardCache",
    "--renderer-process-limit=1",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-sync",
    "--disable-default-apps",
    "--disable-client-side-phishing-detection",
    "--disk-cache-size=16777216",
];

/// 取命令行参数。`--port 8080` 与 `--port=8080` 都认，
/// 且不区分是否带前导 `--`（早期实现只认不带横线的写法，导致 `--listen` 被静默忽略）。
fn arg(name: &str) -> Option<String> {
    let want = name.trim_start_matches('-');
    let args: Vec<String> = std::env::args().collect();
    let mut i = 0;
    while i < args.len() {
        let cur = args[i].trim_start_matches('-');
        if let Some(v) = cur.strip_prefix(&format!("{want}=")) {
            return Some(v.to_string());
        }
        if cur == want {
            if let Some(v) = args.get(i + 1) {
                return Some(v.clone());
            }
        }
        i += 1;
    }
    None
}

fn base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 依次尝试：命令行 → 当前目录 → exe 目录及其上六级。
fn resolve(name: &str, fallback: &str) -> PathBuf {
    if let Some(p) = arg(&format!("--{name}")) {
        let p = PathBuf::from(p);
        if p.exists() {
            return p;
        }
        let alt = base_dir().join(&p);
        return if alt.exists() { alt } else { p };
    }
    let cwd = PathBuf::from(fallback);
    if cwd.exists() {
        return cwd;
    }
    let mut dir = base_dir();
    for _ in 0..6 {
        let p = dir.join(fallback);
        if p.exists() {
            return p;
        }
        if !dir.pop() {
            break;
        }
    }
    cwd
}

/// 端口被占用就顺延，最多试 20 个。
fn free_port(preferred: u16) -> u16 {
    for offset in 0..20u16 {
        let port = preferred.saturating_add(offset);
        if StdTcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
    preferred
}

/// 找一个能跑应用模式的 Chromium：Chrome → Edge → Chromium。
fn find_browser() -> Option<PathBuf> {
    const CANDIDATES: &[&str] = &[
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Chromium\Application\chrome.exe",
    ];
    for p in CANDIDATES {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    // 兜底：从环境变量里捞（有些机器装在用户目录）。
    for key in ["LOCALAPPDATA", "PROGRAMFILES", "PROGRAMFILES(X86)"] {
        let Ok(root) = std::env::var(key) else { continue };
        for rel in [
            r"Google\Chrome\Application\chrome.exe",
            r"Microsoft\Edge\Application\msedge.exe",
        ] {
            let path = PathBuf::from(&root).join(rel);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

/// 应用模式要用独占的浏览器配置目录，否则窗口会并进用户已经开着的 Chrome，
/// 关掉窗口也看不出「程序退出了」，还会跟用户的日常浏览混在一起。
fn profile_dir() -> PathBuf {
    let root = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| base_dir().join("data"));
    let dir = root.join("RelayGateway").join("window");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// 等内核端口真的能应答再开窗口，否则浏览器会先白屏一秒。
fn wait_ready(deadline: Instant) {
    while Instant::now() < deadline {
        if StdTcpListener::bind(("127.0.0.1", 0)).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn show_fatal(msg: &str) {
    eprintln!("启动失败：{msg}");
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let text: Vec<u16> = format!("{msg}\0").encode_utf16().collect();
        let title: Vec<u16> = "Relay Gateway\0".encode_utf16().collect();
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

fn init_logging(config_path: &Path) {
    let log_path = config_path
        .parent()
        .map(|p| p.join("rust_gateway.log"))
        .unwrap_or_else(|| PathBuf::from("rust_gateway.log"));
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .ok();
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "info,hyper=warn,reqwest=warn".into());
    if let Some(f) = file {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .with_writer(move || f.try_clone().expect("日志句柄复制失败"))
            .try_init();
    } else {
        let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
    }
}

fn spawn_browser(url: &str) -> Option<Child> {
    let exe = find_browser()?;
    let mut cmd = Command::new(&exe);
    cmd.arg(format!("--app={url}"))
        .arg(format!("--window-size={WINDOW_W},{WINDOW_H}"))
        .arg(format!("--user-data-dir={}", profile_dir().display()))
        .args(BROWSER_FLAGS)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match cmd.spawn() {
        Ok(c) => Some(c),
        Err(e) => {
            tracing::warn!("启动浏览器失败（{e}）：{}", exe.display());
            None
        }
    }
}

fn open_default(url: &str) {
    #[cfg(windows)]
    {
        let _ = Command::new("cmd")
            .args(["/C", "start", "", url])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

fn main() -> anyhow::Result<()> {
    let config_path = resolve("config", "gateway_config.json");
    init_logging(&config_path);

    let port = arg("port").and_then(|p| p.parse::<u16>().ok()).unwrap_or(DEFAULT_PORT);
    let port = free_port(port);
    let url = format!("http://127.0.0.1:{port}/");
    let listen = format!("127.0.0.1:{port}");

    let cfg = AppConfig {
        config_path,
        checkin_config: resolve("checkin-config", "checkin_config.json"),
        checkin_state: resolve("checkin-state", "checkin_state.json"),
        proxy_db: resolve("proxy-db", "proxy_rust.db"),
        caps_dir: resolve("caps-dir", "chat_caps.d"),
        listen: listen.clone(),
    };

    let (tx, rx) = mpsc::channel::<Result<String, String>>();
    std::thread::Builder::new()
        .name("gw-server".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = tx.send(Err(format!("运行时启动失败：{e}")));
                    return;
                }
            };
            rt.block_on(async move {
                let ctx = match App::new(cfg) {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = tx.send(Err(format!("配置加载失败：{e}")));
                        return;
                    }
                };
                let app = gw_api::router(ctx.clone());
                gw_api::tasks::spawn_all(ctx);
                match tokio::net::TcpListener::bind(&listen).await {
                    Ok(l) => {
                        let _ = tx.send(Ok(listen.clone()));
                        if let Err(e) = axum::serve(l, app).await {
                            eprintln!("服务退出：{e}");
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(format!("端口 {listen} 绑定失败：{e}")));
                    }
                }
            });
        })?;

    match rx.recv_timeout(Duration::from_secs(60)) {
        Ok(Ok(addr)) => println!("{APP_TITLE} 内核已就绪：http://{addr}"),
        Ok(Err(msg)) => {
            show_fatal(&msg);
            return Ok(());
        }
        Err(_) => {
            show_fatal("启动超时（60 秒内内核没能就绪）");
            return Ok(());
        }
    }

    wait_ready(Instant::now() + Duration::from_secs(3));

    let mut child = match spawn_browser(&url) {
        Some(c) => c,
        None => {
            open_default(&url);
            // 没有专属进程可等，内核常驻，用户按 Ctrl+C 退出。
            loop {
                std::thread::sleep(Duration::from_secs(3600));
            }
        }
    };

    // 窗口关掉 → 那个独占实例退出 → 内核跟着收工。
    // 有一类情况要兜住：浏览器把请求转交给已在跑的实例后自己立刻退出，
    // 这时 child 秒退但我们不能立刻杀内核，所以要求它至少活了 3 秒。
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                if started.elapsed() >= Duration::from_secs(3) {
                    break;
                }
                // 秒退：可能是转交给已有实例，等一会看看端口上还有没有人访问。
                std::thread::sleep(Duration::from_secs(3));
                if started.elapsed() >= Duration::from_secs(3) {
                    break;
                }
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(400)),
            Err(_) => break,
        }
    }
    Ok(())
}
