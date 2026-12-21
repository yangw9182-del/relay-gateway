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

use gw_api::app::{
    cli_arg as arg, discover_config_path, remember_config_path, resolve_sibling,
};
use gw_api::{App, AppConfig, Ctx};
use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};

const APP_TITLE: &str = "Relay Gateway";
const DEFAULT_PORT: u16 = 8788;

/// 主窗口当前是否可见。隐藏到托盘后，后台线程才会周期性回收空闲工作集；
/// 窗口可见时前端每 10s 会拉一次 stats，回收收益低、反而增加页面抖动，故不动。
static WINDOW_VISIBLE: AtomicBool = AtomicBool::new(true);

/// 是否处于「置顶悬浮小窗」模式。该模式窗口几何（350x186）是临时的，
/// 不能写进 window.json（§4.434：旧版把 145x20 @ -25600 存了进去）。
static MINI_MODE: AtomicBool = AtomicBool::new(false);

/// 通知前端窗口当前是否活跃（可见且未最小化）。前端据此写 `data-hidden`，
/// 让 WebView2 在最小化到托盘/隐藏时彻底停掉所有动画与 backdrop 模糊（§4.434）。
fn emit_window_active(app: &tauri::AppHandle, active: bool) {
    WINDOW_VISIBLE.store(active, Ordering::Relaxed);
    // 去重：拖动/缩放窗口时 Resized 每帧触发，状态没变就不必再发事件。
    static LAST_ACTIVE: AtomicBool = AtomicBool::new(true);
    if LAST_ACTIVE.swap(active, Ordering::Relaxed) != active {
        let _ = app.emit("rg-window-active", active);
    }
}

/// 桌面端同样用 mimalloc：Tauri 前端 + 后台内核同进程，堆更省更稳。
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// 工作线程数：`RELAY_GATEWAY_WORKERS` 覆盖，限制 1..=64，默认 `fallback`。
fn worker_threads(fallback: usize) -> usize {
    std::env::var("RELAY_GATEWAY_WORKERS")
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .filter(|n| (1..=64).contains(n))
        .unwrap_or(fallback)
}

/// mimalloc 常驻内存调优（必须在首次分配之前设置，C 库在初始化时读取）。
///
/// 桌面端与内核同进程，Tauri 的 WebView 也会占一大块，堆水位更要压住：
/// - `PURGE_DELAY=0`：空闲页立即归还操作系统，隐藏到托盘后常驻更快回落
/// - `ARENA_EAGER_COMMIT=0`：arena 按需提交，避免一次性占满物理页
///
/// 只在本进程内设置，且不覆盖用户已显式指定的值（`var_os` 已存在则跳过）。
fn tune_mimalloc() {
    for (k, v) in [
        ("MIMALLOC_PURGE_DELAY", "0"),
        ("MIMALLOC_ARENA_EAGER_COMMIT", "0"),
    ] {
        if std::env::var_os(k).is_none() {
            // edition 2021 下 `set_var` 是安全函数；此处仍在单线程、尚未有任何分配。
            std::env::set_var(k, v);
        }
    }
}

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
    /// 由 `--hidden` 指定：开机自启时静默进托盘，不弹主窗口。
    start_hidden: bool,
}

fn base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 当所有自动发现路径都找不到 `gateway_config.json` 时，弹窗让用户挑选一次并记忆路径。
fn pick_config_file_dialog() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct OpenFileNameW {
            l_struct_size: u32,
            hwnd_owner: isize,
            h_instance: isize,
            lpstr_filter: *const u16,
            lpstr_custom_filter: *mut u16,
            n_max_custom_filter: u32,
            n_filter_index: u32,
            lpstr_file: *mut u16,
            n_max_file: u32,
            lpstr_file_title: *mut u16,
            n_max_file_title: u32,
            lpstr_initial_dir: *const u16,
            lpstr_title: *const u16,
            flags: u32,
            n_file_offset: u16,
            n_file_extension: u16,
            lpstr_def_ext: *const u16,
            l_cust_data: isize,
            lpfn_hook: isize,
            lp_template_name: *const u16,
            pv_reserved: isize,
            dw_reserved: u32,
            flags_ex: u32,
        }
        #[link(name = "comdlg32")]
        extern "system" {
            fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
        }
        let filter: Vec<u16> = "Relay Gateway Config (gateway_config.json)\0gateway_config.json;*.json\0All Files (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title: Vec<u16> = "请选择 gateway_config.json 配置文件\0".encode_utf16().collect();
        let mut file_buf = vec![0u16; 1024];
        let mut ofn = OpenFileNameW {
            l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
            hwnd_owner: 0,
            h_instance: 0,
            lpstr_filter: filter.as_ptr(),
            lpstr_custom_filter: std::ptr::null_mut(),
            n_max_custom_filter: 0,
            n_filter_index: 1,
            lpstr_file: file_buf.as_mut_ptr(),
            n_max_file: file_buf.len() as u32,
            lpstr_file_title: std::ptr::null_mut(),
            n_max_file_title: 0,
            lpstr_initial_dir: std::ptr::null(),
            lpstr_title: title.as_ptr(),
            flags: 0x0008_1800, // OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST
            n_file_offset: 0,
            n_file_extension: 0,
            lpstr_def_ext: std::ptr::null(),
            l_cust_data: 0,
            lpfn_hook: 0,
            lp_template_name: std::ptr::null(),
            pv_reserved: 0,
            dw_reserved: 0,
            flags_ex: 0,
        };
        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        if ok != 0 {
            let len = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
            if len > 0 {
                return Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..len])));
            }
        }
    }
    None
}

/// 发行版装到 `%LOCALAPPDATA%\Relay Gateway`（安装目录随时会被升级覆盖、卸载删除），
/// 所以用户数据一律落在旁边的 `%LOCALAPPDATA%\RelayGateway`，升级/重装都不丢。
fn default_data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(base_dir)
        .join("RelayGateway")
}

/// 全新安装、且自动发现不到任何配置时，生成一份最小可用配置。
///
/// 只写 `{"groups":{}}`：`entry_key` 为空即不校验，面板能直接进，
/// 站点/账号由用户自己在面板里加。绝不能写死任何密钥——这是要发给别人的包。
fn create_first_run_config(dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join("gateway_config.json");
    if !path.is_file() {
        // 原子写：首次运行配置模板若写成半截，用户第一次启动就闸死
        gw_runtime::registry::atomic_write(&path, b"{\n  \"groups\": {}\n}\n")?;
    }
    Ok(path)
}

fn geom_path() -> PathBuf {
    default_data_dir().join("window.json")
}

/// 记住窗口大小/位置/最大化状态，下次启动原样恢复。
///
/// 不做太频繁的落盘：只在隐藏、关闭、退出时写一次，避免拖动窗口时反复写盘。
fn save_window_geom(app: &tauri::AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    // §4.434：最小化 / 悬浮小窗 / 被系统挪到屏外时的几何是临时态，绝不落盘。
    // 之前把 mini 模式的 350x186（乃至 145x20 @ -25600）写进 window.json，
    // 下次启动 restore 只能硬夹回 960x620，位置还可能落到看不见的地方。
    if MINI_MODE.load(Ordering::Relaxed) || w.is_minimized().unwrap_or(false) {
        return;
    }
    let maximized = w.is_maximized().unwrap_or(false);
    let scale = w.scale_factor().unwrap_or(1.0);
    let (sw, sh) = w
        .inner_size()
        .map(|s| (s.width as f64 / scale, s.height as f64 / scale))
        .unwrap_or((1340.0, 860.0));
    let (sw, sh) = (sw.max(960.0), sh.max(620.0));
    let pos = w
        .outer_position()
        .ok()
        .map(|p| (p.x as f64 / scale, p.y as f64 / scale));
    // 位置落在所有显示器之外（最小化时 Windows 常报告 -32000/-25600）则不写坐标。
    let pos = pos.filter(|&(x, y)| {
        w.available_monitors()
            .map(|ms| {
                ms.iter().any(|m| {
                    let p = m.position();
                    let sz = m.size();
                    let (sx, sy) = (sz.width as f64 / m.scale_factor(), sz.height as f64 / m.scale_factor());
                    x >= p.x as f64 && y >= p.y as f64 && x < p.x as f64 + sx && y < p.y as f64 + sy
                })
            })
            .unwrap_or(false)
    });
    let v = serde_json::json!({
        "w": sw.round(),
        "h": sh.round(),
        "x": pos.map(|p| p.0.round()),
        "y": pos.map(|p| p.1.round()),
        "max": maximized,
    });
    if std::fs::create_dir_all(default_data_dir()).is_ok() {
        // 原子写：半截 JSON 会让下次启动的 restore 读不到几何（虽不致命，但统一口径）
        let _ = gw_runtime::registry::atomic_write(&geom_path(), v.to_string().as_bytes());
    }
}

/// 恢复上次的窗口几何。位置落在任何显示器之外（换了显示器/拔了外接屏）就只恢复大小。
fn restore_window_geom(app: &tauri::AppHandle) {
    let Ok(raw) = std::fs::read_to_string(geom_path()) else { return };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else { return };
    let Some(w) = app.get_webview_window("main") else { return };
    let width = v.get("w").and_then(|x| x.as_f64()).unwrap_or(1340.0).max(960.0);
    let height = v.get("h").and_then(|x| x.as_f64()).unwrap_or(860.0).max(620.0);
    let _ = w.set_size(tauri::LogicalSize::new(width, height));
    if let (Some(x), Some(y)) = (
        v.get("x").and_then(|x| x.as_f64()),
        v.get("y").and_then(|x| x.as_f64()),
    ) {
        // 只认「落在一块真实屏幕内」的坐标，双屏拔掉后旧坐标会跑到看不见的地方。
        let on_screen = w
            .available_monitors()
            .map(|ms| {
                ms.iter().any(|m| {
                    let p = m.position();
                    let s = m.size();
                    let (sx, sy) = (s.width as f64 / m.scale_factor(), s.height as f64 / m.scale_factor());
                    x >= p.x as f64 && y >= p.y as f64 && x < p.x as f64 + sx && y < p.y as f64 + sy
                })
            })
            .unwrap_or(false);
        if on_screen {
            let _ = w.set_position(tauri::LogicalPosition::new(x, y));
        }
    }
    if v.get("max").and_then(|x| x.as_bool()).unwrap_or(false) {
        let _ = w.maximize();
    }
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
        // 旧实现用 `with_writer(move || f.try_clone().expect(...))`：
        // 每写一条日志就复制一次句柄，`try_clone` 失败（句柄耗尽 / 磁盘异常）会 panic，
        // 而且在日志写入路径上 panic —— 二次崩溃，连日志都留不下。
        // 这里改成「共享同一句柄」：克隆只在初始化阶段做一次，失败就退回 stdout。
        match f.try_clone() {
            Ok(fallback_file) => {
                let writer = Mutex::new(FileOrConsole {
                    file: Some(f),
                    fallback: fallback_file,
                });
                let _ = tracing_subscriber::fmt()
                    .with_env_filter(filter)
                    .with_ansi(false)
                    .with_writer(writer)
                    .try_init();
                return;
            }
            Err(e) => {
                eprintln!("日志句柄初始化失败，改用标准输出：{e}");
            }
        }
    }
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

/// 日志落盘器：正常写文件；锁中毒或写失败时不 panic，退回同一句柄写标准输出侧。
///
/// 关键点：`MakeWriter` 的实现直接落在 `Mutex<FileOrConsole>` 上（`tracing-subscriber`
/// 内置支持 `Mutex<W>`），因此每条日志只是加锁写一次，**不再 clone 文件句柄**。
struct FileOrConsole {
    file: Option<std::fs::File>,
    /// 与 `file` 同源的句柄；文件写不进去时用它兜底（避免一条日志都丢）。
    fallback: std::fs::File,
}

impl std::io::Write for FileOrConsole {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self.file.as_mut() {
            Some(f) => match f.write(buf) {
                Ok(n) => Ok(n),
                Err(_) => {
                    // 磁盘满 / 句柄被关：降级到备用句柄，日志不丢，进程不崩
                    self.fallback.write(buf)
                }
            },
            None => self.fallback.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if let Some(f) = self.file.as_mut() {
            let _ = f.flush();
        }
        self.fallback.flush()
    }
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        emit_window_active(app, true);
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
    save_window_geom(app);
    if let Some(window) = app.get_webview_window("main") {
        let max = window.is_maximized().unwrap_or(false);
        if let Some(st) = app.try_state::<DesktopState>() {
            st.maximized_before_hide.store(max, Ordering::Relaxed);
        }
        let _ = window.hide();
        emit_window_active(app, false);
        gw_api::app::trim_working_set();
    }
}

/// 弹出系统文件选择框，返回用户挑中的配置文件路径（取消则 `None`）。
#[tauri::command]
fn pick_config_file() -> Option<String> {
    pick_config_file_dialog().map(|p| p.display().to_string())
}

/// 把桌面端切到「用户已有的那份 gateway_config.json」。
///
/// 不复制文件：配置动辄几 MB 且会持续被面板写回，复制一份立刻产生两份互相打架的数据。
/// 做法是写一条一次性「待生效路径」再重启进程——重启后新配置路径优先于
/// `--config` 与自动发现，读完即删除，避免以后手动换配置被陈旧记录劫持。
#[tauri::command]
fn attach_config(app: tauri::AppHandle, path: String) -> Result<(), String> {
    let p = PathBuf::from(path.trim());
    if !p.is_file() {
        return Err("配置文件不存在".into());
    }
    let data = std::fs::read(&p).map_err(|e| format!("读取失败：{e}"))?;
    let v: serde_json::Value = serde_json::from_slice(&data)
        .map_err(|e| format!("不是合法 JSON，可能选错了文件：{e}"))?;
    if v.get("groups").is_none() {
        return Err("文件里没有 groups 字段，看起来不是 gateway_config.json".into());
    }
    let dir = default_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建数据目录：{e}"))?;
    gw_runtime::registry::atomic_write(
        &dir.join("pending_config.txt"),
        p.display().to_string().as_bytes(),
    )
    .map_err(|e| format!("写入待生效路径失败：{e}"))?;
    remember_config_path(&p);
    // 重启走 Tauri 自带流程：退出当前事件循环后原地拉起同目录 exe。
    app.restart();
}

/// §4.434：前端启动时查询当前窗口是否活跃（可见且未最小化），
/// 避免 `--hidden` 启动时事件早于页面加载而丢失、动画在托盘里空转。
#[tauri::command]
fn get_window_active(app: tauri::AppHandle) -> bool {
    app.get_webview_window("main")
        .map(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
        .unwrap_or(false)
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
    save_window_geom(&app);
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
        MINI_MODE.store(true, Ordering::Relaxed);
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
        emit_window_active(&app, true);
    } else {
        MINI_MODE.store(false, Ordering::Relaxed);
        window.set_always_on_top(false).map_err(|e| e.to_string())?;
        window.set_resizable(true).map_err(|e| e.to_string())?;
        window
            .set_min_size(Some(tauri::LogicalSize::new(960.0, 620.0)))
            .map_err(|e| e.to_string())?;
        window
            .set_size(tauri::LogicalSize::new(1340.0, 860.0))
            .map_err(|e| e.to_string())?;
        let _ = window.center();
        emit_window_active(&app, true);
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
    tune_mimalloc();
    // 限制 WebView2 V8 堆上限与非必要后台特性，降低桌面端常驻内存与后台 CPU。
    //  - max-old-space-size：老生代上限（本项目前端只有几百 KB 代码，96MB 足够）
    //  - max-semi-space-size：新生代减半，减少保留的年轻代页面
    //  - disk-cache-size：HTTP 磁盘缓存压到 32MB（面板本身不走网络资源）
    //  - CalculateNativeWinOcclusion 关掉：省一次窗口遮挡计算
    if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
        std::env::set_var(
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "--js-flags=--max-old-space-size=96 --max-semi-space-size=6 \
             --disk-cache-size=33554432 \
             --disable-features=msSmartScreenProtection,Translate,CalculateNativeWinOcclusion",
        );
    }
    let exe_dir = base_dir();
    let data_dir = default_data_dir();
    // 顺序：一次性待生效路径 → 命令行 --config → 自动发现（exe 同级 / 记忆路径 / 桌面）→ 数据目录 → 老用户弹窗手选 → 全新安装自动生成
    // 「待生效路径」只在用户在面板里换了配置来源后出现一次，读完即删，
    // 防止以后在命令行指定别的配置时被这条陈旧记录劫持。
    let pending_path = data_dir.join("pending_config.txt");
    let mut config_path = match std::fs::read_to_string(&pending_path) {
        Ok(s) if !s.trim().is_empty() => {
            let _ = std::fs::remove_file(&pending_path);
            PathBuf::from(s.trim())
        }
        _ => discover_config_path(arg("config"), &exe_dir),
    };
    if !config_path.is_file() {
        let candidate = data_dir.join("gateway_config.json");
        if candidate.is_file() {
            config_path = candidate;
        }
    }
    if !config_path.is_file() {
        // 只有「以前用过、配置被挪走」的老用户才值得弹一次选文件框；
        // 全新安装没有 marker，直接自动生成，别拿系统对话框拦人。
        let returning_user = data_dir.join("last_config_path.txt").is_file();
        if returning_user {
            if let Some(picked) = pick_config_file_dialog() {
                config_path = picked;
            }
        }
    }
    if !config_path.is_file() {
        // 装完第一次打开：自动建一份空配置进数据目录，双击即用，不再弹「文件不存在」。
        match create_first_run_config(&data_dir) {
            Ok(p) => {
                tracing::info!(path = %p.display(), "首次启动：已生成空配置");
                config_path = p;
            }
            Err(e) => {
                show_fatal(&format!(
                    "无法创建配置目录 {}：{e}\n\n可用命令行指定：relay-gateway.exe --config <你的配置路径>。",
                    data_dir.display()
                ));
                return Ok(());
            }
        }
    }
    if config_path.is_file() {
        remember_config_path(&config_path);
    } else {
        show_fatal(&format!(
            "未找到 gateway_config.json（已查找当前目录、启动目录、数据目录及桌面文件夹）。\n\n可通过命令行指定：relay-gateway.exe --config <你的配置路径>。\n当前尝试路径：{}",
            config_path.display()
        ));
        return Ok(());
    }
    init_logging(&config_path);

    let port = arg("port")
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(DEFAULT_PORT);
    let port = free_port(port);
    let listen = format!("127.0.0.1:{port}");

    let cfg = AppConfig {
        checkin_config: resolve_sibling(&config_path, &exe_dir, arg("checkin-config"), "checkin_config.json", false),
        checkin_state: resolve_sibling(&config_path, &exe_dir, arg("checkin-state"), "checkin_state.json", false),
        proxy_db: resolve_sibling(&config_path, &exe_dir, arg("proxy-db"), "proxy_rust.db", true),
        caps_dir: resolve_sibling(&config_path, &exe_dir, arg("caps-dir"), "chat_caps.d", false),
        config_path: config_path.clone(),
        listen: listen.clone(),
    };

    let (tx, rx) = mpsc::channel::<Result<Ctx, String>>();
    let listen_srv = listen.clone();
    std::thread::Builder::new()
        .name("gw-server".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(worker_threads(3))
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

    let start_hidden = std::env::args().any(|a| a.eq_ignore_ascii_case("--hidden"));
    // 隐藏到托盘时定时通知系统回收空闲页：Trim 只打可回收标记、代价近乎为零，
    // 但能让「后台挂机」时任务管理器里的常驻内存持续走低。
    // 窗口可见时不打扰（前端每秒级轮询会让页面刚被裁掉又立刻重入，反而抖动）。
    WINDOW_VISIBLE.store(!start_hidden, Ordering::Relaxed);
    #[cfg(windows)]
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
        if !WINDOW_VISIBLE.load(Ordering::Relaxed) {
            gw_api::app::trim_working_set();
        }
    });
    let desktop_state = DesktopState {
        ctx,
        listen,
        config_path,
        tray: Mutex::new(None),
        maximized_before_hide: AtomicBool::new(false),
        start_hidden,
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .manage(desktop_state)
        .invoke_handler(tauri::generate_handler![
            get_window_active,
            get_gateway_info,
            minimize_to_tray,
            quit_app,
            open_external,
            open_config_dir,
            set_mini_mode,
            update_tray_tooltip,
            pick_config_file,
            attach_config,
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
                            save_window_geom(app);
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
            // 恢复上次的窗口大小/位置；全新安装时文件不存在，什么都不做。
            restore_window_geom(app.handle());
            // 开机自启（--hidden）时直接藏进托盘，避免每次开机弹面板。
            let hidden = app
                .try_state::<DesktopState>()
                .map(|s| s.start_hidden)
                .unwrap_or(false);
            if hidden {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                    emit_window_active(app.handle(), false);
                    gw_api::app::trim_working_set();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            match event {
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    // 默认关闭按钮收进托盘，不直接杀死网关进程（用户可通过弹窗或托盘退出）
                    api.prevent_close();
                    hide_main_window(window.app_handle());
                }
                // §4.434：窗口被系统最小化（任务栏/快捷键）时也要通知前端停动画，
                // 否则最小化后 WebView2 仍在跑合成帧把 GPU 占满一核。
                tauri::WindowEvent::Resized(_) => {
                    if window.label() == "main" {
                        let minimized = window.is_minimized().unwrap_or(false);
                        let visible = window.is_visible().unwrap_or(false);
                        let active = visible && !minimized;
                        emit_window_active(window.app_handle(), active);
                    }
                }
                tauri::WindowEvent::Focused(focused) => {
                    if window.label() == "main" {
                        let active = *focused
                            && window.is_visible().unwrap_or(false)
                            && !window.is_minimized().unwrap_or(false);
                        emit_window_active(window.app_handle(), active);
                    }
                }
                _ => {}
            }
        })
        .run(tauri::generate_context!())?;

    Ok(())
}
