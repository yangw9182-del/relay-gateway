//! §4.435：桌面端原生自绘入口（egui/eframe + OpenGL + 系统托盘 + 进程内网关内核）。
//!
//! 相比旧 Tauri/WebView2 版本：
//! - 界面由 Rust 直接绘制（egui 即时模式 + glow/OpenGL），不再拉起 msedgewebview2 子进程；
//! - 空闲时 egui 不重绘，窗口最小化/隐藏到托盘后零轮询、零渲染；
//! - 业务内核（gw-api + gw-runtime）仍运行在同进程后台 Tokio 线程，Web 面板 / API 全保留。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod dash;
mod paint;
mod theme;
mod ui;

use std::ffi::OsString;
use std::net::TcpListener as StdTcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use gw_api::app::{
    cli_arg as arg, discover_config_path, remember_config_path, resolve_sibling,
};
use eframe::egui;
use gw_api::{App, AppConfig, Ctx};

pub(crate) const APP_TITLE: &str = "Relay Gateway";
const DEFAULT_PORT: u16 = 8788;
/// v0.2.673：默认 / 最小窗口尺寸（逻辑点），供启动尺寸与几何恢复纯函数共用。
const DEFAULT_WIN_W: f32 = 1340.0;
const DEFAULT_WIN_H: f32 = 860.0;
const MIN_WIN_W: f32 = 960.0;
const MIN_WIN_H: f32 = 620.0;
/// v0.2.673：原地重启子进程等待父进程退出的参数名与上限，避免与单实例互斥竞争。
const RESTART_WAIT_PID_ARG: &str = "--restart-wait-pid";
const RESTART_WAIT_TIMEOUT: Duration = Duration::from_secs(10);

/// v0.2.666：Windows 任务栏分组 / 图标归属用的显式 AppUserModelID。
/// 与 tauri.conf.json 的 identifier 保持一致，安装版快捷方式与运行中窗口可归为同一任务栏项。
const APP_USER_MODEL_ID: &str = "com.relaygateway.desktop";

/// v0.2.668：Shell 要求显式 AppUserModelID 少于 128 个 UTF-16 单元（含结尾 NUL）。
const APP_USER_MODEL_ID_LIMIT_UTF16: usize = 128;

/// v0.2.669：严格校验 AUMID 缓冲满足 Shell 上限 —— 长度必须「小于」128 个 UTF-16 单元
/// （含结尾 NUL，即最多 127 个单元 / 126 个可见单元 + NUL），且末位必须是 NUL。
/// 旧版按 `len > 128` 放行，会误放行 len == 128（127 单元 + NUL）这一 Shell 必然拒绝的边界。
/// v0.2.670：进一步要求至少 1 个可见单元且可见段不含内嵌 NUL，避免空 AUMID / 截断串误调 Shell。
/// v0.2.671：Shell 还要求 AUMID 不含空格 / 控制字符；可见段出现任意 ASCII 空白或控制码直接拒绝。
/// v0.2.672：按 Unicode 码点复核可见段，拒绝孤立代理项（非法 UTF-16）以及 NBSP / 全角空格 / 行分隔符等
/// 非 ASCII 空白与控制码；正常 ASCII 点分 AUMID 与当前常量行为完全不变。
fn aumid_fits_limit(wide: &[u16]) -> bool {
    if wide.len() < 2
        || wide.len() >= APP_USER_MODEL_ID_LIMIT_UTF16
        || wide.last().copied() != Some(0)
    {
        return false;
    }
    let visible = &wide[..wide.len() - 1];
    if visible.is_empty() || visible.contains(&0) {
        return false;
    }
    for decoded in char::decode_utf16(visible.iter().copied()) {
        match decoded {
            Ok(c) if c != '\0' && !c.is_whitespace() && !c.is_control() => {}
            _ => return false,
        }
    }
    true
}

/// v0.2.667：AUMID 的 UTF-16 零结尾缓冲抽成纯函数，便于单测校验结尾与内容。
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn aumid_wide() -> Vec<u16> {
    let wide: Vec<u16> = APP_USER_MODEL_ID
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    debug_assert!(aumid_fits_limit(&wide));
    wide
}

/// v0.2.666：必须在创建任何窗口 / 托盘图标之前调用（main 第一条语句）。
/// FFI 传入的 PCWSTR 指向本函数内的 UTF-16 缓冲；缓冲在调用返回前始终存活。
#[cfg(windows)]
fn set_app_user_model_id() {
    use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    let wide = aumid_wide();
    // v0.2.669：超长 / 未正确零结尾直接跳过，避免必然失败的 Shell 调用。
    if !aumid_fits_limit(&wide) {
        return;
    }
    // HRESULT < 0 表示失败：此时不阻塞启动，窗口仍会回退到 with_icon / exe 资源图标。
    let _hr = unsafe { SetCurrentProcessExplicitAppUserModelID(wide.as_ptr()) };
}

#[cfg(not(windows))]
fn set_app_user_model_id() {}

/// v0.2.356：读取主屏工作区（排除任务栏），并按系统 DPI 换算成 egui 逻辑点。
/// 失败时返回 None，调用方回退到固定默认尺寸（另有 eframe 的 clamp_size_to_monitor_size 兜底）。
#[cfg(windows)]
fn work_area_pt() -> Option<(f32, f32, f32, f32)> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};
    let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut rc as *mut RECT).cast(), 0)
    };
    if ok == 0 || rc.right <= rc.left || rc.bottom <= rc.top {
        return None;
    }
    let dpi = unsafe { GetDpiForSystem() }.max(96) as f32;
    let scale = dpi / 96.0;
    let (w, h) = ((rc.right - rc.left) as f32, (rc.bottom - rc.top) as f32);
    Some((rc.left as f32 / scale, rc.top as f32 / scale, w / scale, h / scale))
}

#[cfg(not(windows))]
fn work_area_pt() -> Option<(f32, f32, f32, f32)> {
    None
}

/// 主窗口当前是否可见。隐藏到托盘后，后台线程才会周期性回收空闲工作集。
pub(crate) static WINDOW_VISIBLE: AtomicBool = AtomicBool::new(true);

/// 桌面端同样用 mimalloc：内核与界面同进程，堆更省更稳。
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

/// mimalloc 常驻内存调优（必须在首次分配之前设置）。
fn tune_mimalloc() {
    for (k, v) in [
        ("MIMALLOC_PURGE_DELAY", "0"),
        ("MIMALLOC_ARENA_EAGER_COMMIT", "0"),
    ] {
        if std::env::var_os(k).is_none() {
            std::env::set_var(k, v);
        }
    }
}

pub(crate) fn base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 当所有自动发现路径都找不到 `gateway_config.json` 时，弹窗让用户挑选一次并记忆路径。
pub(crate) fn pick_config_file_dialog() -> Option<PathBuf> {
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

/// v0.2.676：解析 LOCALAPPDATA 根目录 —— 去首尾空白与成对双引号；缺失 / 空串 / 纯空白 / 仅引号
/// 一律返回 None，由 default_data_dir 回退到 exe 所在目录，避免数据目录退化成相对当前工作目录的
/// `RelayGateway`（导致窗口几何 / 偏好 / 日志写错位置）。
fn localappdata_root(raw: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let raw = raw?.to_string_lossy();
    let s = raw.trim();
    let s = match s.strip_prefix('"').and_then(|inner| inner.strip_suffix('"')) {
        Some(inner) => inner.trim(),
        None => s,
    };
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

/// 用户数据目录：`%LOCALAPPDATA%\RelayGateway`。
pub(crate) fn default_data_dir() -> PathBuf {
    localappdata_root(std::env::var_os("LOCALAPPDATA").as_deref())
        .unwrap_or_else(base_dir)
        .join("RelayGateway")
}

/// 全新安装、且自动发现不到任何配置时，生成一份最小可用配置。
fn create_first_run_config(dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join("gateway_config.json");
    if !path.is_file() {
        gw_runtime::registry::atomic_write(&path, b"{\n  \"groups\": {}\n}\n")?;
    }
    Ok(path)
}

pub(crate) fn geom_path() -> PathBuf {
    default_data_dir().join("window.json")
}

/// 把用户挑选的配置文件记为「一次性待生效路径」，重启后优先加载（读完即删）。
pub(crate) fn write_pending_config(p: &Path) {
    let dir = default_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = gw_runtime::registry::atomic_write(
        &dir.join("pending_config.txt"),
        p.display().to_string().as_bytes(),
    );
    remember_config_path(p);
}

/// v0.2.676：监听端口解析纯函数 —— 去首尾空白，拒绝 0（`--port 0` 会让系统随机分配端口，
/// 而监听串 / base_url 仍写成 `127.0.0.1:0`，桌面窗口与 Web 面板都连不上）以及非数字 / 溢出值，
/// 统一回退默认端口；`fallback` 自身为 0 时同样兜底到默认端口。
fn parse_listen_port(raw: Option<&str>, fallback: u16) -> u16 {
    let fb = if fallback == 0 { DEFAULT_PORT } else { fallback };
    raw.and_then(|s| s.trim().parse::<u16>().ok())
        .filter(|&p| p != 0)
        .unwrap_or(fb)
}

fn free_port(preferred: u16) -> u16 {
    // v0.2.676：直接调用方传入 0 时同样回退默认端口，避免把 0 号端口当成已占用探测结果返回。
    let preferred = if preferred == 0 { DEFAULT_PORT } else { preferred };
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

/// v0.2.676：日志文件候选路径 —— 首选配置文件同目录的 `rust_gateway.log`（保持既有位置）；
/// 该目录只读 / 不可写（如 Program Files 下的安装目录）时回退到数据目录同名日志；两处相同则只保留一份，
/// 不重复尝试打开同一文件。
fn log_file_candidates(config_path: &Path, data_dir: &Path) -> Vec<PathBuf> {
    let primary = match config_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
    {
        Some(dir) => dir.join("rust_gateway.log"),
        None => PathBuf::from("rust_gateway.log"),
    };
    let fallback = data_dir.join("rust_gateway.log");
    if fallback == primary {
        vec![primary]
    } else {
        vec![primary, fallback]
    }
}

fn init_logging(config_path: &Path) {
    // v0.2.676：配置目录写不了日志时回退数据目录，避免 GUI 子系统下日志直接丢失到不可见的标准输出。
    let data_dir = default_data_dir();
    let mut file = None;
    for (i, log_path) in log_file_candidates(config_path, &data_dir)
        .into_iter()
        .enumerate()
    {
        if i > 0 {
            let _ = std::fs::create_dir_all(&data_dir);
        }
        if let Ok(f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
        {
            file = Some(f);
            break;
        }
    }
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "info,hyper=warn,reqwest=warn".into());
    if let Some(f) = file {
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

/// 日志落盘器：正常写文件；写失败时退回同源备用句柄，不 panic。
struct FileOrConsole {
    file: Option<std::fs::File>,
    fallback: std::fs::File,
}

impl std::io::Write for FileOrConsole {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self.file.as_mut() {
            Some(f) => match f.write(buf) {
                Ok(n) => Ok(n),
                Err(_) => self.fallback.write(buf),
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

pub(crate) fn open_external(url: &str) -> Result<(), String> {
    let u = url.trim();
    if !(u.starts_with("http://") || u.starts_with("https://")) {
        return Err("仅支持 http/https 链接".into());
    }
    #[cfg(windows)]
    {
        // v0.2.637：不再用 explorer.exe 传 URL（本机实测：explorer.exe <url> 只会聚焦/弹出
        // 文件资源管理器窗口，不会打开默认浏览器，导致点「登录」「打开验证页」「打开 Web 面板」
        // 打开的是文件管理器）。改为直接调 ShellExecuteW 走系统 URL 协议关联（UserChoice
        // ProgId），URL 原样作为 lpFile 传入，不经过 cmd 解析，`&` 与 `%` 都不会被截断。
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let wide = |s: &str| -> Vec<u16> {
            s.encode_utf16().chain(std::iter::once(0)).collect()
        };
        let verb = wide("open");
        let file = wide(u);
        let r = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if (r as isize) <= 32 {
            return Err(format!("无法打开默认浏览器（ShellExecuteW 返回 {}）", r as isize));
        }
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

pub(crate) fn open_config_dir(config_path: &Path) {
    let dir = config_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
    }
}

/// v0.2.675：单个等待参数的 pid 解析 —— 裁剪首尾空白、拒绝 0（非法父进程），抽成纯函数供
/// 分离形式与等号形式共用；非 UTF-8 / 非数字 / 溢出值一律返回 None。
fn parse_restart_wait_pid(raw: &std::ffi::OsStr) -> Option<u32> {
    raw.to_str()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|&p| p != 0)
}

/// v0.2.673：启动参数解析纯函数 —— 取出 `--restart-wait-pid <pid>` / `--restart-wait-pid=<pid>`
/// （原地重启时由父进程注入），并把其余参数原样保留给后续逻辑 / 下一次重启。
/// 非法 / 缺失的 pid 视作普通位置参数保留，不影响既有 `--config` / `--hidden` 解析。
fn split_restart_wait_arg(args: Vec<OsString>) -> (Option<u32>, Vec<OsString>) {
    let mut wait = None;
    let mut rest = Vec::with_capacity(args.len());
    let mut it = args.into_iter().peekable();
    while let Some(a) = it.next() {
        if a == RESTART_WAIT_PID_ARG {
            // v0.2.675：只有紧随其后的参数本身是合法 pid 时才消费它；非法值 / 另一个等待标记 /
            // 缺失值都不吞掉后续参数，而是留给循环按普通参数继续处理。这样连续重复写标记
            // （如 `--restart-wait-pid --restart-wait-pid 4321`）时后一个合法值仍能被识别，
            // 不再把第二个标记误当成非法 pid 值塞进剩余参数。
            if let Some(pid) = it.peek().and_then(|v| parse_restart_wait_pid(v)) {
                it.next();
                wait = Some(pid);
            }
            continue;
        }
        if let Some(s) = a.to_str() {
            if let Some(raw) = s.strip_prefix("--restart-wait-pid=") {
                if let Some(pid) = parse_restart_wait_pid(std::ffi::OsStr::new(raw)) {
                    wait = Some(pid);
                    continue;
                }
            }
        }
        rest.push(a);
    }
    (wait, rest)
}

/// v0.2.673：原地重启时构造子进程参数：先等父进程退出，再带原参数启动，
/// 避免子进程先于父进程释放单实例互斥导致新实例误判「已有实例」并直接退出。
fn restart_child_args(parent_pid: u32, original: &[OsString]) -> Vec<OsString> {
    let mut out = Vec::with_capacity(original.len() + 2);
    out.push(OsString::from(RESTART_WAIT_PID_ARG));
    out.push(OsString::from(parent_pid.to_string()));
    out.extend(original.iter().cloned());
    out
}

/// v0.2.674：真正需要等待的父进程 pid —— 拒绝 0（非法 / 无进程）与自身 pid
/// （等待自己只会白等满超时并拖慢启动）。
fn restart_wait_target(pid: Option<u32>, self_pid: u32) -> Option<u32> {
    pid.filter(|&p| p != 0 && p != self_pid)
}

/// v0.2.674：原地重启子进程拉起结果 —— 成功返回 None 让旧进程立即退出释放单实例互斥；
/// 失败返回给用户看的提示，不再静默 `exit(0)` 让应用无声消失。
fn restart_after_spawn(result: Result<(), String>) -> Option<String> {
    result.err().map(|e| {
        format!("原地重启失败：{e}\n\n请手动重新打开 {APP_TITLE}。")
    })
}

/// v0.2.674：隐藏到托盘或最小化到任务栏时都应回收空闲工作集；可见且未最小化时不回收。
fn should_trim_idle(hidden: bool, minimized: bool) -> bool {
    hidden || minimized
}

/// v0.2.675：从同名顶层窗口候选 `(进程号, 是否最小化)` 中只认属于当前进程的主窗口 ——
/// 其它进程（旧版 Tauri 壳 / 其它用户会话）的同名窗口既不能触发也不能阻止空闲裁剪；
/// 找不到本进程窗口时保守返回 false。
fn pick_own_window_iconic(candidates: &[(u32, bool)], self_pid: u32) -> bool {
    candidates
        .iter()
        .find(|(pid, _)| *pid == self_pid)
        .map(|(_, iconic)| *iconic)
        .unwrap_or(false)
}

/// v0.2.674：主窗口当前是否最小化（按窗口标题查找，与单实例唤醒同一口径）。
/// v0.2.675：改用 `FindWindowExW` 枚举同名顶层窗口并校验进程号，避免把其它进程的同名窗口
/// 误当成自己的主窗口；隐藏到托盘或尚未创建窗口时一律视为未最小化。
#[cfg(windows)]
fn main_window_minimized() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GetWindowThreadProcessId, IsIconic,
    };
    let title: Vec<u16> = format!("{APP_TITLE}\0").encode_utf16().collect();
    let self_pid = std::process::id();
    let mut candidates: Vec<(u32, bool)> = Vec::new();
    let mut after = std::ptr::null_mut();
    loop {
        let hwnd = unsafe {
            FindWindowExW(std::ptr::null_mut(), after, std::ptr::null(), title.as_ptr())
        };
        if hwnd.is_null() {
            break;
        }
        let mut pid: u32 = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        let iconic = unsafe { IsIconic(hwnd) } != 0;
        candidates.push((pid, iconic));
        if pid == self_pid {
            break;
        }
        after = hwnd;
    }
    pick_own_window_iconic(&candidates, self_pid)
}

#[cfg(not(windows))]
fn main_window_minimized() -> bool {
    false
}

/// v0.2.673：等待父进程退出（最多 `timeout`）；进程已不存在 / 打开失败立即返回。
#[cfg(windows)]
fn wait_for_pid_exit(pid: u32, timeout: Duration) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        return;
    }
    let ms = timeout.as_millis().min(u32::MAX as u128) as u32;
    let _ = unsafe { WaitForSingleObject(handle, ms) };
    let _ = unsafe { CloseHandle(handle) };
}

#[cfg(not(windows))]
fn wait_for_pid_exit(pid: u32, timeout: Duration) {
    let _ = (pid, timeout);
}

/// v0.2.673：`--hidden` 参数识别（大小写不敏感），抽成纯函数便于单测覆盖。
fn has_hidden_flag(args: &[OsString]) -> bool {
    args.iter()
        .any(|a| a.to_string_lossy().eq_ignore_ascii_case("--hidden"))
}

/// v0.2.673：默认窗口尺寸（逻辑点）按工作区收缩，但不低于最小可读尺寸。
fn default_window_size(wa: Option<(f32, f32, f32, f32)>) -> (f32, f32) {
    let mut w = DEFAULT_WIN_W;
    let mut h = DEFAULT_WIN_H;
    if let Some((_wx, _wy, ww, wh)) = wa {
        if ww.is_finite() && wh.is_finite() && ww > 0.0 && wh > 0.0 {
            w = w.min((ww - 24.0).max(MIN_WIN_W));
            h = h.min((wh - 24.0).max(MIN_WIN_H));
        }
    }
    (w, h)
}

/// v0.2.673：把恢复的窗口几何收进可见工作区（纯逻辑）。
/// 非有限宽高回退默认尺寸；定位坐标非有限则放弃定位交给窗口居中；其余边界与旧版 clamp 语义一致。
fn fit_window_geom(
    w: f32,
    h: f32,
    x: f32,
    y: f32,
    has_pos: bool,
    wa: Option<(f32, f32, f32, f32)>,
) -> (f32, f32, f32, f32, bool) {
    let mut w = if w.is_finite() { w.max(MIN_WIN_W) } else { DEFAULT_WIN_W };
    let mut h = if h.is_finite() { h.max(MIN_WIN_H) } else { DEFAULT_WIN_H };
    let mut x = x;
    let mut y = y;
    let hp = has_pos && x.is_finite() && y.is_finite();
    if let Some((wx, wy, ww, wh)) = wa {
        if wx.is_finite() && wy.is_finite() && ww.is_finite() && wh.is_finite() && ww > 0.0 && wh > 0.0 {
            w = w.min((ww - 16.0).max(MIN_WIN_W)).max(MIN_WIN_W);
            h = h.min((wh - 16.0).max(MIN_WIN_H)).max(MIN_WIN_H);
            if hp {
                x = x.clamp(wx - 60.0, (wx + ww - w).max(wx));
                y = y.clamp(wy, (wy + wh - h).max(wy));
            }
        }
    }
    if !hp {
        x = 0.0;
        y = 0.0;
    }
    (w, h, x, y, hp)
}

/// v0.2.676：解析 `pending_config.txt` 内容 —— 剥离 UTF-8 BOM、首尾空白与成对双引号（用户手改 /
/// 复制路径时常见）；剥完为空或含 NUL 返回 None，调用方保留文件并走常规配置发现，避免把 BOM /
/// 引号带进路径导致一次性配置找不到。
fn parse_pending_config_path(raw: &str) -> Option<PathBuf> {
    let s = raw.trim_start_matches('\u{feff}').trim();
    let s = match s.strip_prefix('"').and_then(|inner| inner.strip_suffix('"')) {
        Some(inner) => inner.trim(),
        None => s,
    };
    if s.is_empty() || s.contains('\0') {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

fn main() -> anyhow::Result<()> {
    // v0.2.673：先解析启动参数（取出重启等待标记），再声明 AUMID / 等待父进程退出 / 抢单实例。
    let (restart_parent, cli_args) =
        split_restart_wait_arg(std::env::args_os().skip(1).collect());
    // v0.2.666：最早处声明进程 AppUserModelID（早于单实例互斥、窗口与托盘创建）。
    set_app_user_model_id();
    tune_mimalloc();
    if let Some(pid) = restart_wait_target(restart_parent, std::process::id()) {
        wait_for_pid_exit(pid, RESTART_WAIT_TIMEOUT);
    }
    // 单实例：已有实例在跑就直接唤醒它并退出本进程。
    if !api::claim_single_instance() {
        return Ok(());
    }
    let exe_dir = base_dir();
    let data_dir = default_data_dir();
    // 顺序：一次性待生效路径 → 命令行 --config → 自动发现 → 数据目录 → 老用户弹窗手选 → 全新安装自动生成
    let pending_path = data_dir.join("pending_config.txt");
    // v0.2.676：pending_config.txt 经 parse_pending_config_path 清洗（BOM / 空白 / 成对引号）；空白内容保留文件不消费。
    let mut config_path = match std::fs::read_to_string(&pending_path)
        .ok()
        .and_then(|s| parse_pending_config_path(&s))
    {
        Some(p) => {
            let _ = std::fs::remove_file(&pending_path);
            p
        }
        None => discover_config_path(arg("config"), &exe_dir),
    };
    if !config_path.is_file() {
        let candidate = data_dir.join("gateway_config.json");
        if candidate.is_file() {
            config_path = candidate;
        }
    }
    if !config_path.is_file() {
        let returning_user = data_dir.join("last_config_path.txt").is_file();
        if returning_user {
            if let Some(picked) = pick_config_file_dialog() {
                config_path = picked;
            }
        }
    }
    if !config_path.is_file() {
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

    // v0.2.676：`--port 0` / 非法值统一回退默认端口，不再把 0 号端口写进 listen / base_url。
    let port = parse_listen_port(arg("port").as_deref(), DEFAULT_PORT);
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

    let start_hidden = has_hidden_flag(&cli_args);
    WINDOW_VISIBLE.store(!start_hidden, Ordering::Relaxed);
    #[cfg(windows)]
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
        // v0.2.674：最小化到任务栏时同样空闲（ui.rs 已停止轮询），一并回收工作集。
        let hidden = !WINDOW_VISIBLE.load(Ordering::Relaxed);
        if should_trim_idle(hidden, main_window_minimized()) {
            gw_api::app::trim_working_set();
        }
    });

    let base_url = format!("http://{listen}");
    let entry_key = ctx
        .registry
        .snapshot()
        .cfg
        .entry_key
        .clone()
        .unwrap_or_default();

    // —— 原生 egui 窗口 ——
    // v0.2.356：高分屏（如 125% DPI）下默认 1340×860 逻辑点会超出工作区导致窗口被裁切。
    // 启动前读取系统工作区（换算为 egui 逻辑点），把默认尺寸与恢复的窗口几何都收进可见区域。
    let wa = work_area_pt();
    let (def_w, def_h) = default_window_size(wa);
    let geom = ui::load_geom().map(|mut g| {
        // v0.2.673：几何清洗抽成纯函数，非有限值回退默认尺寸 / 居中，避免把 NaN/Inf 交给视口。
        let (w, h, x, y, has_pos) =
            fit_window_geom(g.w, g.h, g.x, g.y, g.has_pos, wa);
        g.w = w;
        g.h = h;
        g.x = x;
        g.y = y;
        g.has_pos = has_pos;
        g
    });
    let mut builder = egui::ViewportBuilder::default()
        .with_title(APP_TITLE)
        .with_inner_size(egui::vec2(def_w, def_h))
        .with_min_inner_size(egui::vec2(960.0, 620.0))
        .with_app_id("RelayGateway")
        .with_clamp_size_to_monitor_size(true)
        .with_decorations(false);
    if let Some(g) = geom {
        builder = builder.with_inner_size(egui::vec2(g.w, g.h));
        if g.has_pos {
            builder = builder.with_position(egui::pos2(g.x, g.y));
        }
        if g.max {
            builder = builder.with_maximized(true);
        }
    }
    if let Some(icon) = api::decode_icon(include_bytes!("../icons/icon.png")) {
        builder = builder.with_icon(Arc::new(icon));
    }
    let mut native = eframe::NativeOptions {
        viewport: builder,
        renderer: eframe::Renderer::Glow,
        centered: true,
        persist_window: false,
        system_font_fallback: false,
        ..Default::default()
    };
    if geom.map(|g| g.has_pos).unwrap_or(false) {
        native.centered = false;
    }
    let restart = Arc::new(Mutex::new(false));
    let boot = ui::Boot {
        base_url: base_url.clone(),
        listen,
        entry_key,
        config_path: config_path.clone(),
        start_hidden,
        prefs: ui::load_prefs(),
        restart: restart.clone(),
    };
    let run = eframe::run_native(
        APP_TITLE,
        native,
        Box::new(move |cc| Ok(Box::new(ui::NativeApp::new(cc, boot)))),
    );
    if let Err(e) = run {
        tracing::error!("桌面窗口运行失败：{e}");
        show_fatal(&format!("桌面窗口初始化失败：{e}\n\n可改用 Web 面板访问：{base_url}"));
        return Ok(());
    }
    if *restart.lock().unwrap() {
        // 切换配置文件后原地重启：v0.2.673 子进程先等本进程退出再抢单实例互斥，避免新实例被误判已有实例而退出。
        let child_args = restart_child_args(std::process::id(), &cli_args);
        let spawned = match std::env::current_exe() {
            Ok(exe) => std::process::Command::new(exe)
                .args(&child_args)
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        // v0.2.674：仅当子进程确实拉起后才 exit(0)；失败时给出可见提示而不是静默消失。
        if let Some(msg) = restart_after_spawn(spawned) {
            tracing::error!("{msg}");
            show_fatal(&msg);
            return Ok(());
        }
        std::process::exit(0);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v667_aumid_wide_is_nul_terminated_ascii() {
        let w = aumid_wide();
        assert_eq!(w.last().copied(), Some(0));
        assert!(!w[..w.len() - 1].contains(&0));
        assert_eq!(
            String::from_utf16(&w[..w.len() - 1]).unwrap(),
            APP_USER_MODEL_ID
        );
        assert!(APP_USER_MODEL_ID
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b'"'));
    }

    #[test]
    fn v668_aumid_fits_shell_limit_and_has_no_blank() {
        let w = aumid_wide();
        assert!(w.len() <= APP_USER_MODEL_ID_LIMIT_UTF16);
        assert_eq!(w.len(), APP_USER_MODEL_ID.encode_utf16().count() + 1);
        assert!(!APP_USER_MODEL_ID.is_empty());
        assert!(!APP_USER_MODEL_ID.chars().any(|c| c.is_whitespace() || c.is_control()));
    }

    #[test]
    fn v667_aumid_matches_tauri_identifier() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json"))
            .expect("tauri.conf.json 应为合法 JSON");
        assert_eq!(
            conf.get("identifier").and_then(|v| v.as_str()),
            Some(APP_USER_MODEL_ID)
        );
    }

    #[test]
    fn v669_aumid_limit_is_strictly_less_than_128_including_nul() {
        // 126 个可见单元 + NUL = 127：合法边界。
        let mut ok = vec![b'a' as u16; 126];
        ok.push(0);
        assert_eq!(ok.len(), APP_USER_MODEL_ID_LIMIT_UTF16 - 1);
        assert!(aumid_fits_limit(&ok));
        // 127 个可见单元 + NUL = 128：旧版 `len > 128` 会误放行，现必须拒绝。
        let mut too_long = vec![b'a' as u16; 127];
        too_long.push(0);
        assert_eq!(too_long.len(), APP_USER_MODEL_ID_LIMIT_UTF16);
        assert!(!aumid_fits_limit(&too_long));
        // 空缓冲 / 缺少结尾 NUL 一律拒绝。
        assert!(!aumid_fits_limit(&[]));
        assert!(!aumid_fits_limit(&[b'a' as u16, b'b' as u16]));
        // 当前常量对应的缓冲仍然通过。
        assert!(aumid_fits_limit(&aumid_wide()));
    }

    #[test]
    fn v670_aumid_limit_rejects_empty_and_interior_nul() {
        // v0.2.670：仅一个 NUL（空 AUMID）必须拒绝。
        assert!(!aumid_fits_limit(&[0]));
        // 可见段内嵌 NUL：Shell 会截断成前缀，必须拒绝。
        assert!(!aumid_fits_limit(&[b'a' as u16, 0, b'b' as u16, 0]));
        assert!(!aumid_fits_limit(&[0, b'a' as u16, 0]));
        // 最短合法 AUMID：1 个可见单元 + NUL。
        assert!(aumid_fits_limit(&[b'a' as u16, 0]));
        // 当前常量仍满足全部约束。
        assert!(aumid_fits_limit(&aumid_wide()));
    }

    #[test]
    fn v671_aumid_limit_rejects_spaces_and_controls() {
        // v0.2.671：空格 / 制表 / 换行 / DEL / C1 控制码：Shell 不接受，直接拒绝。
        assert!(!aumid_fits_limit(&[b'a' as u16, b' ' as u16, b'b' as u16, 0]));
        assert!(!aumid_fits_limit(&[b' ' as u16, 0]));
        assert!(!aumid_fits_limit(&[b'a' as u16, b'\t' as u16, 0]));
        assert!(!aumid_fits_limit(&[b'a' as u16, b'\n' as u16, 0]));
        assert!(!aumid_fits_limit(&[b'a' as u16, 0x7f, 0]));
        assert!(!aumid_fits_limit(&[b'a' as u16, 0x85, 0]));
        // 合法点分 ASCII AUMID 与当前常量仍通过。
        let valid: Vec<u16> = "com.relaygateway.desktop"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        assert!(aumid_fits_limit(&valid));
        assert!(aumid_fits_limit(&aumid_wide()));
    }

    #[test]
    fn v672_aumid_limit_rejects_unpaired_surrogates_and_unicode_space() {
        // v0.2.672：孤立 UTF-16 代理项（非法字符串）必须拒绝，不能交给 Shell。
        assert!(!aumid_fits_limit(&[b'a' as u16, 0xD800, 0]));
        assert!(!aumid_fits_limit(&[0xDC00, 0]));
        assert!(!aumid_fits_limit(&[b'a' as u16, 0xD800, b'b' as u16, 0]));
        // 非 ASCII 空白 / 行分隔符同样拒绝：NBSP、全角空格、行分隔符、段分隔符。
        assert!(!aumid_fits_limit(&[b'a' as u16, 0x00A0, 0]));
        assert!(!aumid_fits_limit(&[b'a' as u16, 0x3000, 0]));
        assert!(!aumid_fits_limit(&[b'a' as u16, 0x2028, 0]));
        assert!(!aumid_fits_limit(&[b'a' as u16, 0x2029, 0]));
        // 合法 CJK 与合法代理对（emoji）不属于空白 / 控制码，应继续通过。
        let cjk: Vec<u16> = "com.网关".encode_utf16().chain(std::iter::once(0)).collect();
        assert!(aumid_fits_limit(&cjk));
        let emoji: Vec<u16> = "com.😀".encode_utf16().chain(std::iter::once(0)).collect();
        assert!(aumid_fits_limit(&emoji));
        // 现有常量仍满足全部约束。
        assert!(aumid_fits_limit(&aumid_wide()));
    }

    #[test]
    fn v673_restart_wait_arg_split_and_child_roundtrip() {
        let os = |v: &[&str]| -> Vec<OsString> {
            v.iter().map(OsString::from).collect()
        };
        // 分离形式：取出父进程 pid，其余启动参数顺序不变。
        let (pid, rest) = split_restart_wait_arg(os(&[
            "--restart-wait-pid",
            "4321",
            "--config",
            "a b.json",
            "--hidden",
        ]));
        assert_eq!(pid, Some(4321));
        assert_eq!(rest, os(&["--config", "a b.json", "--hidden"]));
        // 等号形式同样识别，且允许出现在末尾。
        let (pid, rest) = split_restart_wait_arg(os(&["--hidden", "--restart-wait-pid=77"]));
        assert_eq!(pid, Some(77));
        assert_eq!(rest, os(&["--hidden"]));
        // 非法 pid / 缺失值：不 panic，不吞掉后续正常参数。
        let (pid, rest) = split_restart_wait_arg(os(&["--restart-wait-pid", "--hidden"]));
        assert_eq!(pid, None);
        assert_eq!(rest, os(&["--hidden"]));
        let (pid, rest) = split_restart_wait_arg(os(&["--restart-wait-pid=abc", "--config", "x"]));
        assert_eq!(pid, None);
        assert_eq!(rest, os(&["--restart-wait-pid=abc", "--config", "x"]));
        let (pid, rest) = split_restart_wait_arg(os(&["--restart-wait-pid"]));
        assert_eq!(pid, None);
        assert!(rest.is_empty());
        // 无标记时原样返回。
        let (pid, rest) = split_restart_wait_arg(os(&["--hidden", "--port", "9000"]));
        assert_eq!(pid, None);
        assert_eq!(rest, os(&["--hidden", "--port", "9000"]));
        // 重启参数构造：首部注入等待标记 + pid，再拼接原参数；再次解析可还原 pid 与原参数。
        let original = os(&["--hidden", "--config", "中文 路径.json"]);
        let child = restart_child_args(9876, &original);
        let (pid, rest) = split_restart_wait_arg(child.clone());
        assert_eq!(pid, Some(9876));
        assert_eq!(rest, original);
        assert_eq!(child[0], OsString::from(RESTART_WAIT_PID_ARG));
        // --hidden 识别大小写不敏感，且不会被重启标记干扰。
        assert!(has_hidden_flag(&os(&["--HIDDEN"])));
        assert!(has_hidden_flag(&os(&["x", "--hidden"])));
        assert!(!has_hidden_flag(&os(&["--hidden=1"])));
    }

    #[test]
    fn v673_default_window_size_shrinks_to_work_area() {
        assert_eq!(default_window_size(None), (1340.0, 860.0));
        // 工作区充足：保持默认尺寸。
        assert_eq!(
            default_window_size(Some((0.0, 0.0, 1920.0, 1040.0))),
            (1340.0, 860.0)
        );
        // 工作区偏小：收缩到工作区减去 24pt 留白。
        assert_eq!(
            default_window_size(Some((0.0, 0.0, 1000.0, 700.0))),
            (976.0, 676.0)
        );
        // 极小 / 非法工作区：不低于最小可读尺寸。
        assert_eq!(
            default_window_size(Some((0.0, 0.0, 500.0, 400.0))),
            (960.0, 620.0)
        );
        assert_eq!(
            default_window_size(Some((0.0, 0.0, f32::NAN, f32::INFINITY))),
            (1340.0, 860.0)
        );
    }

    #[test]
    fn v673_fit_window_geom_clamps_and_rejects_non_finite() {
        let wa = Some((0.0, 0.0, 1920.0, 1040.0));
        // 完全在工作区内：保持原值。
        assert_eq!(
            fit_window_geom(1200.0, 800.0, 100.0, 80.0, true, wa),
            (1200.0, 800.0, 100.0, 80.0, true)
        );
        // 超宽超高：收进工作区（减 16pt 留白）。
        let (w, h, x, y, hp) = fit_window_geom(5000.0, 5000.0, 100.0, 100.0, true, wa);
        assert_eq!((w, h), (1904.0, 1024.0));
        // 窗口已占满工作区，仅剩 16pt 余量：原坐标一并收进新的右 / 下边界。
        assert_eq!((x, y, hp), (16.0, 16.0, true));
        // 右上越界：x 收进右边界，y 不允许压到顶部之上。
        let (_, _, x, y, hp) = fit_window_geom(1200.0, 800.0, 1900.0, -500.0, true, wa);
        assert_eq!((x, y, hp), (720.0, 0.0, true));
        // 左上越界：x 允许保留 60pt 可见边缘，y 回收到工作区顶部。
        let (_, _, x, y, hp) = fit_window_geom(1200.0, 800.0, -900.0, 5.0, true, wa);
        assert_eq!((x, y, hp), (-60.0, 5.0, true));
        // 低于最小尺寸：提升到最小尺寸。
        let (w, h, _, _, _) = fit_window_geom(400.0, 200.0, 0.0, 0.0, false, wa);
        assert_eq!((w, h), (960.0, 620.0));
        // 非有限宽高回退默认尺寸；非有限坐标放弃定位并归零，避免 NaN 进入视口。
        let (w, h, x, y, hp) =
            fit_window_geom(f32::NAN, f32::INFINITY, f32::NAN, 10.0, true, wa);
        assert_eq!((w, h), (1340.0, 860.0));
        assert_eq!((x, y, hp), (0.0, 0.0, false));
        // 工作区非法时不做越界裁剪，但有限输入仍保持原值。
        assert_eq!(
            fit_window_geom(1200.0, 800.0, 50.0, 60.0, true, Some((0.0, 0.0, 0.0, f32::NAN))),
            (1200.0, 800.0, 50.0, 60.0, true)
        );
    }

    #[test]
    fn v674_restart_wait_rejects_zero_and_self_and_reports_spawn_failure() {
        let os = |v: &[&str]| -> Vec<OsString> {
            v.iter().map(OsString::from).collect()
        };
        // pid 0 不是合法父进程：分离形式与等号形式都不应被识别为等待目标。
        let (pid, rest) = split_restart_wait_arg(os(&["--restart-wait-pid", "0", "--hidden"]));
        assert_eq!(pid, None);
        assert_eq!(rest, os(&["0", "--hidden"]));
        let (pid, rest) = split_restart_wait_arg(os(&["--restart-wait-pid=0", "--hidden"]));
        assert_eq!(pid, None);
        assert_eq!(rest, os(&["--restart-wait-pid=0", "--hidden"]));
        // 正常 pid 仍可解析；等待目标过滤掉 0 与自身 pid，其余原样透传。
        let (pid, rest) = split_restart_wait_arg(os(&["--restart-wait-pid=4321"]));
        assert_eq!(pid, Some(4321));
        assert!(rest.is_empty());
        assert_eq!(restart_wait_target(Some(4321), 100), Some(4321));
        assert_eq!(restart_wait_target(Some(100), 100), None);
        assert_eq!(restart_wait_target(Some(0), 100), None);
        assert_eq!(restart_wait_target(None, 100), None);
        // 重启子进程拉起成功：返回 None（旧进程立即退出）；失败：返回含原因与标题的可见提示。
        assert_eq!(restart_after_spawn(Ok(())), None);
        let msg = restart_after_spawn(Err("拒绝访问 (os error 5)".into())).expect("失败应有提示");
        assert!(msg.contains("拒绝访问 (os error 5)"));
        assert!(msg.contains(APP_TITLE));
        // 隐藏到托盘 / 最小化任一成立即视为空闲回收时机；正常可见不回收。
        assert!(should_trim_idle(true, false));
        assert!(should_trim_idle(false, true));
        assert!(should_trim_idle(true, true));
        assert!(!should_trim_idle(false, false));
    }

    #[test]
    fn v675_restart_wait_skips_duplicate_flag_and_parses_pid() {
        let os = |v: &[&str]| -> Vec<OsString> { v.iter().map(OsString::from).collect() };
        // 连续重复写等待标记：第一个标记后面跟的不是合法 pid，不再把第二个标记吞进剩余参数，
        // 后一个标记携带的合法 pid 仍能被识别。
        let (pid, rest) =
            split_restart_wait_arg(os(&["--restart-wait-pid", "--restart-wait-pid", "4321", "--hidden"]));
        assert_eq!(pid, Some(4321));
        assert_eq!(rest, os(&["--hidden"]));
        // 分离形式后面直接跟等号形式：等号形式同样生效。
        let (pid, rest) = split_restart_wait_arg(os(&["--restart-wait-pid", "--restart-wait-pid=77"]));
        assert_eq!(pid, Some(77));
        assert!(rest.is_empty());
        // 非法 / 0 值不消费，交由循环原样按普通参数保留；后续合法标记仍生效。
        let (pid, rest) = split_restart_wait_arg(os(&[
            "--restart-wait-pid",
            "0",
            "--restart-wait-pid=88",
            "--config",
            "x.json",
        ]));
        assert_eq!(pid, Some(88));
        assert_eq!(rest, os(&["0", "--config", "x.json"]));
        let (pid, rest) =
            split_restart_wait_arg(os(&["--restart-wait-pid", "abc", "--hidden"]));
        assert_eq!(pid, None);
        assert_eq!(rest, os(&["abc", "--hidden"]));
        // 上次已解析到合法 pid、后面又出现非法值时保留已解析的合法值，不把参数吞掉。
        let (pid, rest) = split_restart_wait_arg(os(&[
            "--restart-wait-pid",
            "123",
            "--restart-wait-pid",
            "nope",
            "--port",
            "9000",
        ]));
        assert_eq!(pid, Some(123));
        assert_eq!(rest, os(&["nope", "--port", "9000"]));
        // 合并解析器：裁剪空白、拒绝 0 / 非数字 / 溢出 / 空值，正常 pid 原样通过。
        assert_eq!(parse_restart_wait_pid(std::ffi::OsStr::new(" 4321 ")), Some(4321));
        assert_eq!(parse_restart_wait_pid(std::ffi::OsStr::new("0")), None);
        assert_eq!(parse_restart_wait_pid(std::ffi::OsStr::new("-7")), None);
        assert_eq!(parse_restart_wait_pid(std::ffi::OsStr::new("abc")), None);
        assert_eq!(parse_restart_wait_pid(std::ffi::OsStr::new("")), None);
        assert_eq!(
            parse_restart_wait_pid(std::ffi::OsStr::new("4294967296")),
            None
        );
        assert_eq!(
            parse_restart_wait_pid(std::ffi::OsStr::new("4294967295")),
            Some(u32::MAX)
        );
    }

    #[test]
    fn v675_minimized_detection_only_trusts_own_process_window() {
        // 只有本进程的同名窗口被最小化时才算最小化。
        assert!(pick_own_window_iconic(&[(100, true)], 100));
        assert!(!pick_own_window_iconic(&[(100, false)], 100));
        // 其它进程的同名窗口无论是否最小化都不影响判断：排在本进程窗口前面也跳过。
        assert!(!pick_own_window_iconic(&[(200, true), (100, false)], 100));
        assert!(pick_own_window_iconic(&[(200, false), (100, true)], 100));
        assert!(!pick_own_window_iconic(&[(200, true)], 100));
        // 尚未创建窗口 / 没有候选：保守返回 false，不触发误裁剪。
        assert!(!pick_own_window_iconic(&[], 100));
        // 同进程出现多个同名窗口时以第一个为准（与主窗口唯一的既有假设一致）。
        assert!(pick_own_window_iconic(&[(100, true), (100, false)], 100));
    }

    #[test]
    fn v676_listen_port_rejects_zero_and_falls_back() {
        // 正常端口去首尾空白后原样采用，边界 1 / 65535 可用。
        assert_eq!(parse_listen_port(Some("8790"), DEFAULT_PORT), 8790);
        assert_eq!(parse_listen_port(Some(" 9000 "), DEFAULT_PORT), 9000);
        assert_eq!(parse_listen_port(Some("1"), DEFAULT_PORT), 1);
        assert_eq!(parse_listen_port(Some("65535"), DEFAULT_PORT), 65535);
        // 0 / 非数字 / 溢出 / 负数 / 空值：不再返回 0 号端口，统一回退默认端口。
        for bad in ["0", "000", "65536", "-1", "abc", "", "  ", "87 90"] {
            assert_eq!(
                parse_listen_port(Some(bad), DEFAULT_PORT),
                DEFAULT_PORT,
                "{bad:?}"
            );
        }
        assert_eq!(parse_listen_port(None, DEFAULT_PORT), DEFAULT_PORT);
        // 自定义 fallback 生效；fallback 自身为 0 时仍兜底到默认端口。
        assert_eq!(parse_listen_port(Some("0"), 9000), 9000);
        assert_eq!(parse_listen_port(None, 9000), 9000);
        assert_eq!(parse_listen_port(None, 0), DEFAULT_PORT);
        assert_eq!(parse_listen_port(Some("0"), 0), DEFAULT_PORT);
        assert_ne!(DEFAULT_PORT, 0);
    }

    #[test]
    fn v676_localappdata_root_rejects_blank_and_unquotes() {
        use std::ffi::OsStr;
        assert_eq!(
            localappdata_root(Some(OsStr::new(r"C:\Users\a\AppData\Local"))),
            Some(PathBuf::from(r"C:\Users\a\AppData\Local"))
        );
        // 成对双引号与首尾空白剥离，路径中间的空格保留。
        assert_eq!(
            localappdata_root(Some(OsStr::new("  \"C:\\Local AppData\"  "))),
            Some(PathBuf::from(r"C:\Local AppData"))
        );
        assert_eq!(localappdata_root(None), None);
        for blank in ["", "   ", "\"\"", " \" \" ", "\t", "\r\n"] {
            assert_eq!(localappdata_root(Some(OsStr::new(blank))), None, "{blank:?}");
        }
        // 非 ASCII 路径与末尾统一追加的 RelayGateway 子目录保持既有语义。
        let dir = localappdata_root(Some(OsStr::new("\"D:\\数据\"")))
            .unwrap()
            .join("RelayGateway");
        assert_eq!(dir, PathBuf::from(r"D:\数据").join("RelayGateway"));
    }

    #[test]
    fn v676_pending_config_path_strips_bom_quotes_and_rejects_blank() {
        assert_eq!(
            parse_pending_config_path("  D:\\cfg\\gateway_config.json \r\n"),
            Some(PathBuf::from(r"D:\cfg\gateway_config.json"))
        );
        // UTF-8 BOM + 成对双引号（Windows 复制路径常见）：还原成干净路径。
        assert_eq!(
            parse_pending_config_path("\u{feff}\"D:\\配置 目录\\gateway_config.json\"\n"),
            Some(PathBuf::from(r"D:\配置 目录\gateway_config.json"))
        );
        assert_eq!(
            parse_pending_config_path("\"  D:\\a.json  \""),
            Some(PathBuf::from(r"D:\a.json"))
        );
        // 单侧引号不配对：不误删路径首尾字符，按普通内容保留。
        assert_eq!(
            parse_pending_config_path("\"D:\\a.json"),
            Some(PathBuf::from("\"D:\\a.json"))
        );
        // 空白 / 仅 BOM / 空引号 / 含 NUL：一律 None（调用方不消费文件，走常规发现）。
        for blank in [
            "",
            "   ",
            "\r\n",
            "\u{feff}",
            "\u{feff}  ",
            "\"\"",
            "\"  \"",
            "a\0b",
        ] {
            assert_eq!(parse_pending_config_path(blank), None, "{blank:?}");
        }
    }

    #[test]
    fn v676_log_candidates_prefer_config_dir_then_data_dir() {
        let data = Path::new(r"C:\Users\a\AppData\Local\RelayGateway");
        // 配置在其它目录：首选配置同目录日志（保持既有位置），失败再回退数据目录同名日志。
        let c = log_file_candidates(Path::new(r"D:\cfg\gateway_config.json"), data);
        assert_eq!(
            c,
            vec![
                PathBuf::from(r"D:\cfg\rust_gateway.log"),
                data.join("rust_gateway.log"),
            ]
        );
        // 配置就在数据目录：两候选相同，去重后只尝试一次，不重复打开同一文件。
        let c = log_file_candidates(&data.join("gateway_config.json"), data);
        assert_eq!(c, vec![data.join("rust_gateway.log")]);
        // 无父目录的相对文件名：保留旧的相对日志名，并附数据目录回退。
        let c = log_file_candidates(Path::new("gateway_config.json"), data);
        assert_eq!(
            c,
            vec![
                PathBuf::from("rust_gateway.log"),
                data.join("rust_gateway.log"),
            ]
        );
    }
}
