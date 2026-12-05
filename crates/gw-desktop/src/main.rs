//! 桌面版入口：双击直接开窗口，网关内核跑在同一进程的后台线程里。
//!
//! 设计要点：
//! - 窗口用系统自带 WebView2（Windows 10/11 预装），不打包 Chromium，二进制只有几 MB；
//! - 内核是 axum + tokio，跑在独立线程，窗口只是它的一个视图；
//! - 端口被占用（已经开过一个窗口）时自动顺延，不会启动失败；
//! - 配置按「当前目录 → exe 同目录 → 上一级」找，双击启动时工作目录不可靠。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::TcpListener as StdTcpListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use gw_api::{App, AppConfig};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::{Icon, WindowBuilder};
use wry::{WebViewBuilder, WebViewBuilderExtWindows};

const APP_TITLE: &str = "Relay Gateway · 代理 IP 网关";
const DEFAULT_PORT: u16 = 8788;

/// WebView2 的启动参数。默认那套参数下，光浏览器进程就要 170-180 MB，
/// 比网关内核本身还多。这个面板是纯静态页 + 5 秒轮询，用不上 GPU 合成、
/// 后台站点预热、渲染进程按站分流这些能力，关掉能省下六成。
///
/// 环境变量 `GW_BARGS` 可以整体覆盖，方便排查到底是哪个开关带来副作用。
const DEFAULT_BARGS: &str = concat!(
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,",
    "CalculateNativeWinOcclusion,BackForwardCache,Translate",
    " --renderer-process-limit=1",
    " --disable-gpu --disable-gpu-compositing --disable-software-rasterizer",
    " --disable-background-networking --disable-component-update",
    " --disable-client-side-phishing-detection --disable-sync",
    " --disable-default-apps --no-first-run --no-default-browser-check",
    " --js-flags=--max-old-space-size=96 --disk-cache-size=8388608",
);

fn browser_args() -> String {
    std::env::var("GW_BARGS").unwrap_or_else(|_| DEFAULT_BARGS.to_string())
}

/// 取命令行参数。`--port 8080` 与 `--port=8080` 都认，
/// 且不区分是否带前导 `--`（早期实现只认不带横线的写法，导致 `--listen` 被静默忽略）。
fn arg(name: &str) -> Option<String> {
    let want = name.trim_start_matches('-');
    let args: Vec<String> = std::env::args().collect();
    let mut i = 0;
    while i < args.len() {
        let cur = args[i].trim_start_matches('-');
        // `--port=8080`
        if let Some(v) = cur.strip_prefix(&format!("{want}=")) {
            return Some(v.to_string());
        }
        // `--port 8080`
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

/// 依次尝试：命令行 → 当前目录 → exe 目录及其上两级。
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

fn load_icon() -> Option<Icon> {
    for name in ["AI控制台.ico", "app.ico", "icon.ico"] {
        for dir in [PathBuf::from("."), base_dir()] {
            let p = dir.join(name);
            if p.exists() {
                if let Ok(icon) = icon_from_ico(&p) {
                    return Some(icon);
                }
            }
        }
    }
    // 兜底：画一个圆角方块（深底 + 绿色边），保证任务栏不是空白图标。
    let (w, h) = (64u32, 64u32);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    let r = 14i32;
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let cx = x.clamp(r, w as i32 - r);
            let cy = y.clamp(r, h as i32 - r);
            let d = ((x - cx).pow(2) + (y - cy).pow(2)) as f32;
            if d > (r * r) as f32 {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            } else if x < 2 || y < 2 || x > w as i32 - 3 || y > h as i32 - 3 {
                rgba.extend_from_slice(&[0x0b, 0x0f, 0x14, 0xff]);
            } else {
                rgba.extend_from_slice(&[0x33, 0xd6, 0xa0, 0xff]);
            }
        }
    }
    Icon::from_rgba(rgba, w, h).ok()
}

/// 极简 ICO 解析：只接受 32bpp BMP 帧（绝大多数 .ico 都含这一帧）。
/// PNG 压缩帧直接跳过——图标只是锦上添花，不为它引入解码依赖。
fn icon_from_ico(path: &Path) -> Result<Icon, ()> {
    let data = std::fs::read(path).map_err(|_| ())?;
    if data.len() < 22 || &data[0..4] != [0, 0, 1, 0] {
        return Err(());
    }
    let count = u16::from_le_bytes([data[4], data[5]]) as usize;
    let mut best: Option<(u32, usize, usize)> = None;
    for i in 0..count {
        let off = 6 + i * 16;
        if off + 16 > data.len() {
            break;
        }
        let w = if data[off] == 0 { 256 } else { data[off] as u32 };
        let h = if data[off + 1] == 0 { 256 } else { data[off + 1] as u32 };
        let size = u32::from_le_bytes([data[off + 8], data[off + 9], data[off + 10], data[off + 11]]) as usize;
        let pos = u32::from_le_bytes([data[off + 12], data[off + 13], data[off + 14], data[off + 15]]) as usize;
        if pos + size > data.len() || size < 40 {
            continue;
        }
        if data[pos..pos + 4] == [0x89, 0x50, 0x4E, 0x47] {
            continue; // PNG 帧跳过
        }
        let bpp = u16::from_le_bytes([data[pos + 14], data[pos + 15]]) as usize;
        if bpp != 32 {
            continue;
        }
        let dim = w.min(h);
        if best.map(|(d, _, _)| dim > d).unwrap_or(true) {
            best = Some((dim, pos, size));
        }
    }
    let (dim, pos, size) = best.ok_or(())?;
    let blob = &data[pos..pos + size];
    let header = 40usize;
    let stride = dim as usize * 4;
    let mut rgba = Vec::with_capacity((dim * dim * 4) as usize);
    for row in (0..dim as usize).rev() {
        let start = header + row * stride;
        if start + stride > blob.len() {
            return Err(());
        }
        for x in 0..dim as usize {
            let p = start + x * 4;
            rgba.extend_from_slice(&[blob[p + 2], blob[p + 1], blob[p], blob[p + 3]]);
        }
    }
    Icon::from_rgba(rgba, dim, dim).map_err(|_| ())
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
        .unwrap_or_else(|_| "info,hyper=warn,reqwest=warn,tao=warn,wry=warn".into());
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

    // 内核线程：服务就绪后再开窗口，避免 WebView 抢在端口前面白屏。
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

    match rx.recv_timeout(std::time::Duration::from_secs(60)) {
        Ok(Ok(addr)) => println!("网关内核已就绪：http://{addr}"),
        Ok(Err(msg)) => {
            show_fatal(&msg);
            return Ok(());
        }
        Err(_) => {
            show_fatal("启动超时（60 秒内内核没能就绪）");
            return Ok(());
        }
    }

    let event_loop = EventLoop::new();
    let mut builder = WindowBuilder::new()
        .with_title(APP_TITLE)
        .with_inner_size(LogicalSize::new(1320.0, 860.0))
        .with_min_inner_size(LogicalSize::new(980.0, 640.0))
        .with_resizable(true);
    if let Some(icon) = load_icon() {
        builder = builder.with_window_icon(Some(icon));
    }
    let window = builder.build(&event_loop)?;

    let webview = WebViewBuilder::new()
        .with_url(&url)
        .with_devtools(std::env::var("GW_DEVTOOLS").is_ok())
        .with_additional_browser_args(browser_args())
        .with_background_color((11, 15, 20, 255))
        .build(&window)?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let Event::WindowEvent { event, .. } = event else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                let _ = &webview;
                std::process::exit(0);
            }
            WindowEvent::Resized(_) => {
                let _ = &webview;
            }
            _ => {}
        }
    });
}
