//! 桌面端正式入口（Tauri 2 原生窗口 + 系统托盘 + 进程内网关内核）。
//!
//! 双击 `relay-gateway.exe` 直接启动独立桌面应用：
//! - 无边框自绘 Apple 风格标题栏（可拖拽、最小化到托盘、最大化/还原、关闭确认）；
//! - Windows 系统托盘常驻与右键菜单（打开面板、一键签到、全部换新出口、退出）；
//! - 单实例防多开：重复双击直接唤醒已有主窗口；
//! - 网关核心（`gw-api` + `gw-runtime`）运行在同进程后台 Tokio 运行时中。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::TcpListener as StdTcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

use gw_api::{App, AppConfig, Ctx};
use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};

const APP_TITLE: &str = "Relay Gateway";
const DEFAULT_PORT: u16 = 8788;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GatewayInfo {
    base_url: String,
    entry_key: String,
    version: String,
    listen: String,
    config_path: String,
}

struct DesktopState {
    ctx: Ctx,
    listen: String,
    config_path: PathBuf,
    tray: Mutex<Option<TrayIcon>>,
    maximized_before_hide: AtomicBool,
}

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

fn free_port(preferred: u16) -> u16 {
    for offset in 0..20u16 {
        let port = preferred.saturating_add(offset);
        if StdTcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
    preferred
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

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        if let Some(st) = app.try_state::<DesktopState>() {
            if st.maximized_before_hide.swap(false, Ordering::Relaxed) {
                let _ = window.unmaximize();
                let _ = window.maximize();
            }
        }
        let _ = window.set_focus();
    }
}

fn hide_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let max = window.is_maximized().unwrap_or(false);
        if let Some(st) = app.try_state::<DesktopState>() {
            st.maximized_before_hide.store(max, Ordering::Relaxed);
        }
        let _ = window.hide();
        gw_api::app::trim_working_set();
    }
}

#[tauri::command]
fn get_gateway_info(state: tauri::State<'_, DesktopState>) -> GatewayInfo {
    let snap = state.ctx.registry.snapshot();
    GatewayInfo {
        base_url: format!("http://{}", state.listen),
        entry_key: snap.cfg.entry_key.clone().unwrap_or_default(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        listen: state.listen.clone(),
        config_path: state.config_path.display().to_string(),
    }
}

#[tauri::command]
fn minimize_to_tray(app: tauri::AppHandle) {
    hide_main_window(&app);
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    app.exit(0);
}

#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    let u = url.trim();
    if !(u.starts_with("http://") || u.starts_with("https://")) {
        return Err("仅支持 http/https 链接".into());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", u])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(u)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn update_tray_tooltip(state: tauri::State<'_, DesktopState>, text: String) {
    if let Ok(guard) = state.tray.lock() {
        if let Some(tray) = guard.as_ref() {
            let _ = tray.set_tooltip(Some(&text));
        }
    }
}

#[tauri::command]
fn set_mini_mode(app: tauri::AppHandle, mini: bool) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不存在".to_string())?;
    if mini {
        if window.is_maximized().unwrap_or(false) {
            let _ = window.unmaximize();
        }
        window
            .set_min_size(Some(tauri::LogicalSize::new(300.0, 140.0)))
            .map_err(|e| e.to_string())?;
        window
            .set_size(tauri::LogicalSize::new(350.0, 186.0))
            .map_err(|e| e.to_string())?;
        window.set_always_on_top(true).map_err(|e| e.to_string())?;
        window.set_resizable(false).map_err(|e| e.to_string())?;
    } else {
        window.set_always_on_top(false).map_err(|e| e.to_string())?;
        window.set_resizable(true).map_err(|e| e.to_string())?;
        window
            .set_min_size(Some(tauri::LogicalSize::new(960.0, 620.0)))
            .map_err(|e| e.to_string())?;
        window
            .set_size(tauri::LogicalSize::new(1340.0, 860.0))
            .map_err(|e| e.to_string())?;
        let _ = window.center();
    }
    Ok(())
}

#[tauri::command]
fn open_config_dir(state: tauri::State<'_, DesktopState>) -> Result<(), String> {
    let dir = state
        .config_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    // 限制 WebView2 V8 堆上限与非必要后台特性，降低桌面端常驻内存与后台 CPU
    if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
        std::env::set_var(
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "--js-flags=--max-old-space-size=96 --disable-features=msSmartScreenProtection,Translate,CalculateNativeWinOcclusion",
        );
    }
    let config_path = resolve("config", "gateway_config.json");
    init_logging(&config_path);

    let port = arg("port")
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(DEFAULT_PORT);
    let port = free_port(port);
    let listen = format!("127.0.0.1:{port}");

    let cfg = AppConfig {
        config_path: config_path.clone(),
        checkin_config: resolve("checkin-config", "checkin_config.json"),
        checkin_state: resolve("checkin-state", "checkin_state.json"),
        proxy_db: resolve("proxy-db", "proxy_rust.db"),
        caps_dir: resolve("caps-dir", "chat_caps.d"),
        listen: listen.clone(),
    };

    let (tx, rx) = mpsc::channel::<Result<Ctx, String>>();
    let listen_srv = listen.clone();
    std::thread::Builder::new()
        .name("gw-server".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(3)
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
                gw_api::tasks::spawn_all(ctx.clone());
                match tokio::net::TcpListener::bind(&listen_srv).await {
                    Ok(l) => {
                        let _ = tx.send(Ok(ctx));
                        if let Err(e) = axum::serve(l, app).await {
                            tracing::error!("网关服务退出：{e}");
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(format!("端口 {listen_srv} 绑定失败：{e}")));
                    }
                }
            });
        })?;

    let ctx = match rx.recv_timeout(Duration::from_secs(60)) {
        Ok(Ok(ctx)) => {
            tracing::info!("{APP_TITLE} 内核已就绪：http://{listen}");
            ctx
        }
        Ok(Err(msg)) => {
            show_fatal(&msg);
            return Ok(());
        }
        Err(_) => {
            show_fatal("启动超时（60 秒内内核没能就绪）");
            return Ok(());
        }
    };

    let desktop_state = DesktopState {
        ctx,
        listen,
        config_path,
        tray: Mutex::new(None),
        maximized_before_hide: AtomicBool::new(false),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .manage(desktop_state)
        .invoke_handler(tauri::generate_handler![
            get_gateway_info,
            minimize_to_tray,
            quit_app,
            open_external,
            open_config_dir,
            set_mini_mode,
            update_tray_tooltip,
        ])
        .setup(|app| {
            let toggle_item = MenuItem::with_id(app, "toggle", "显示 / 隐藏窗口", true, None::<&str>)?;
            let checkin_item = MenuItem::with_id(app, "checkin", "打开签到面板", true, None::<&str>)?;
            let rebind_item = MenuItem::with_id(app, "rebind", "全部换新出口", true, None::<&str>)?;
            let reload_item = MenuItem::with_id(app, "reload", "重载配置", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出 Relay Gateway", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[
                    &toggle_item,
                    &sep,
                    &checkin_item,
                    &rebind_item,
                    &reload_item,
                    &sep,
                    &quit_item,
                ],
            )?;

            if let Some(icon) = app.default_window_icon().cloned() {
                if let Ok(tray) = TrayIconBuilder::new()
                    .icon(icon)
                    .tooltip(APP_TITLE)
                    .menu(&menu)
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            let app = tray.app_handle();
                            if let Some(w) = app.get_webview_window("main") {
                                if w.is_visible().unwrap_or(false) {
                                    hide_main_window(app);
                                } else {
                                    show_main_window(app);
                                }
                            }
                        }
                    })
                    .on_menu_event(|app, event| match event.id.as_ref() {
                        "toggle" => {
                            if let Some(w) = app.get_webview_window("main") {
                                if w.is_visible().unwrap_or(false) {
                                    hide_main_window(app);
                                } else {
                                    show_main_window(app);
                                }
                            }
                        }
                        "checkin" => {
                            show_main_window(app);
                            let _ = app.emit("tray-nav", "checkin");
                        }
                        "rebind" => {
                            let _ = app.emit("tray-action", "rebind");
                        }
                        "reload" => {
                            let _ = app.emit("tray-action", "reload");
                        }
                        "quit" => {
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.hide();
                            }
                            app.exit(0);
                        }
                        _ => {}
                    })
                    .build(app)
                {
                    if let Some(st) = app.try_state::<DesktopState>() {
                        if let Ok(mut g) = st.tray.lock() {
                            *g = Some(tray);
                        }
                    }
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // 默认关闭按钮收进托盘，不直接杀死网关进程（用户可通过弹窗或托盘退出）
                api.prevent_close();
                hide_main_window(window.app_handle());
            }
        })
        .run(tauri::generate_context!())?;

    Ok(())
}
