//! v0.2.666：Windows MSVC 构建时把 icons/icon.ico 编成资源对象交给链接器，
//! 让 relay-gateway.exe 自身带图标资源（任务栏 / 资源管理器不再显示默认空白图标）。
//! 仅用 std：优先调用 Windows SDK 的 rc.exe；找不到或失败时静默跳过，不阻塞构建。

use std::path::{Path, PathBuf};
use std::process::Command;

/// v0.2.668：剥掉环境变量路径首尾空白与成对引号（支持双引号 / 单引号，可多层嵌套）。
fn strip_quotes(raw: &str) -> &str {
    let mut s = raw.trim();
    loop {
        let b = s.as_bytes();
        if b.len() >= 2
            && ((b[0] == b'"' && b[b.len() - 1] == b'"')
                || (b[0] == b'\'' && b[b.len() - 1] == b'\''))
        {
            s = s[1..s.len() - 1].trim();
        } else {
            return s;
        }
    }
}

/// v0.2.670：把已确认存在的路径转成绝对路径；即使 `std::path::absolute` 失败也回退到
/// `current_dir().join(path)`，避免后续 `current_dir(OUT_DIR)` 把相对路径解析错位。
fn absolute_or_cwd(p: PathBuf) -> PathBuf {
    match std::path::absolute(&p) {
        Ok(a) => a,
        Err(_) => match std::env::current_dir() {
            Ok(d) => d.join(&p),
            Err(_) => p,
        },
    }
}

/// v0.2.668：解析 `RC_EXE`。返回绝对路径，避免后续 `Command::current_dir(OUT_DIR)`
/// 把相对路径的 rc.exe 解析到 OUT_DIR 下（旧版仅校验 build.rs 当前目录存在）。
fn resolve_rc_exe(raw: &str) -> Option<PathBuf> {
    let cleaned = strip_quotes(raw);
    if cleaned.is_empty() {
        return None;
    }
    let p = PathBuf::from(cleaned);
    if !p.is_file() {
        return None;
    }
    Some(absolute_or_cwd(p))
}

/// v0.2.672：把机器名 / Rust 目标架构统一映射为 Windows SDK bin 下的工具目录名。
/// v0.2.673：忽略首尾空白与大小写，兼容环境变量里手写的大写架构名。
fn arch_dir_for_machine(machine: &str) -> Option<&'static str> {
    let m = machine.trim().to_ascii_lowercase();
    match m.as_str() {
        "x86_64" | "x64" | "amd64" => Some("x64"),
        "i686" | "i586" | "i386" | "x86" => Some("x86"),
        "aarch64" | "arm64" => Some("arm64"),
        // v0.2.675：32 位 ARM 宿主 / 目标（arm / thumbv7a 等）映射到 Windows SDK 的 arm 工具目录，
        // 旧版漏映射会导致 ARM32 环境下宿主架构候选被跳过、回退到无法运行的 x64 / x86 rc.exe。
        "arm" | "armv7" | "armv7a" | "thumbv7a" => Some("arm"),
        _ => None,
    }
}

/// v0.2.673：把 SDK 版本目录名（如 `10.0.22621.0`）转成数值键。
/// 旧版按字符串字典序倒排，会把 `10.0.9999.0` 排在更新的 `10.0.10000.0` 前面；
/// 非纯数字版本目录返回 None，排在所有合法版本之后。
fn version_sort_key(name: &str) -> Option<Vec<u64>> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let mut key = Vec::new();
    for part in name.split('.') {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        key.push(part.parse::<u64>().ok()?);
    }
    if key.is_empty() {
        None
    } else {
        Some(key)
    }
}

/// v0.2.674：`WindowsSDKVersion`（vcvars 通常设成 `10.0.22621.0\`）转成 SDK bin 下的版本目录名。
/// 剥掉首尾空白 / 成对引号 / 末尾路径分隔符；非纯数值点分版本返回 None，交给数值倒序扫描兜底。
fn pinned_sdk_version(raw: &str) -> Option<&str> {
    let s = strip_quotes(raw)
        .trim_end_matches(['\\', '/'])
        .trim();
    if s.is_empty() {
        return None;
    }
    version_sort_key(s)?;
    Some(s)
}

/// v0.2.673：按版本号数值倒序排列 SDK bin 下的版本目录（无法解析的目录排最后，路径名兜底保证稳定）。
fn sort_sdk_versions_desc(dirs: &mut [PathBuf]) {
    dirs.sort_by(|a, b| {
        let ka = a
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(version_sort_key);
        let kb = b
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(version_sort_key);
        kb.cmp(&ka).then_with(|| b.cmp(a))
    });
}

/// v0.2.672：rc.exe 是宿主工具，SDK 的 bin\<ver>\<arch>\ 子目录按宿主架构选择。
/// 交叉编译（如 x64 宿主编 aarch64 目标）时旧版按目标架构取 arm64\rc.exe 无法在 x64 上运行，
/// 导致静默跳过图标资源。这里优先宿主架构、再目标架构，最后回退 x64 / x86 通用宿主工具。
fn rc_arch_candidates(host_triple: &str, target_arch: &str) -> Vec<&'static str> {
    let host_machine = host_triple.split('-').next().unwrap_or("");
    let mut out: Vec<&'static str> = Vec::new();
    for candidate in [
        arch_dir_for_machine(host_machine),
        arch_dir_for_machine(target_arch),
        Some("x64"),
        Some("x86"),
    ]
    .into_iter()
    .flatten()
    {
        if !out.contains(&candidate) {
            out.push(candidate);
        }
    }
    out
}

/// v0.2.671：在指定 SDK 目录下按候选架构拼 rc.exe，命中后统一绝对化。
fn rc_in_dir(dir: &Path, archs: &[&str]) -> Option<PathBuf> {
    for arch in archs {
        let cand = dir.join(arch).join("rc.exe");
        if cand.is_file() {
            return Some(absolute_or_cwd(cand));
        }
    }
    None
}

/// v0.2.676：`where rc.exe` 被重定向到管道时按控制台 OEM 代码页输出字节（中文系统为 GBK/CP936），
/// 旧版 `from_utf8_lossy` 会把非 ASCII 路径替换成 U+FFFD，导致位于中文等目录下的 rc.exe 校验失败被跳过。
/// Windows 宿主上用 GetOEMCP + MultiByteToWideChar 还原真实路径；纯 ASCII 走快速路径，
/// API 失败或非 Windows 宿主退回 UTF-8 有损解码，不 panic。
#[cfg(windows)]
fn decode_console_output(bytes: &[u8]) -> String {
    use std::os::windows::ffi::OsStringExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetOEMCP() -> u32;
        fn MultiByteToWideChar(
            code_page: u32,
            flags: u32,
            multi_byte_str: *const u8,
            cb_multi_byte: i32,
            wide_char_str: *mut u16,
            cch_wide_char: i32,
        ) -> i32;
    }
    if bytes.is_empty() {
        return String::new();
    }
    if bytes.is_ascii() {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let len = bytes.len().min(i32::MAX as usize) as i32;
    unsafe {
        let cp = GetOEMCP();
        let need = MultiByteToWideChar(cp, 0, bytes.as_ptr(), len, std::ptr::null_mut(), 0);
        if need > 0 {
            let mut wide = vec![0u16; need as usize];
            let n = MultiByteToWideChar(cp, 0, bytes.as_ptr(), len, wide.as_mut_ptr(), need);
            if n > 0 {
                wide.truncate(n as usize);
                return std::ffi::OsString::from_wide(&wide)
                    .to_string_lossy()
                    .into_owned();
            }
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(not(windows))]
fn decode_console_output(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// v0.2.676：把 `where` 的原始 stdout 拆成候选路径行：按 CR / LF 切分并丢弃空行，
/// 行首可能带的 UTF-8 BOM 先剥离再按控制台代码页解码，最后裁剪首尾空白。
fn where_output_lines(stdout: &[u8]) -> Vec<String> {
    stdout
        .split(|&b| b == b'\n' || b == b'\r')
        .filter(|line| !line.is_empty())
        .map(|line| {
            let line = line.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(line);
            decode_console_output(line).trim().to_string()
        })
        .filter(|line| !line.is_empty())
        .collect()
}

/// 在 PATH 与 Windows Kits 目录中查找 rc.exe（按 SDK 版本号倒序取最新）。
fn find_rc() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("RC_EXE") {
        // v0.2.667：兼容用户在 PowerShell / 环境变量里写成带双引号的路径。
        if let Some(p) = resolve_rc_exe(&p) {
            return Some(p);
        }
    }
    if let Ok(out) = Command::new("where").arg("rc.exe").output() {
        if out.status.success() {
            // v0.2.670：where 的输出同样走 resolve_rc_exe（trim / 剥引号 / 绝对化），
            // 避免相对或带引号的结果在切换工作目录后找不到文件。
            // v0.2.676：先按控制台 OEM 代码页解码，再逐行解析（中文等非 ASCII 路径不再被有损解码破坏）。
            for line in where_output_lines(&out.stdout) {
                if let Some(p) = resolve_rc_exe(&line) {
                    return Some(p);
                }
            }
        }
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(sdk) = std::env::var("WindowsSdkDir") {
        let sdk = strip_quotes(&sdk);
        if !sdk.is_empty() {
            roots.push(PathBuf::from(sdk).join("bin"));
        }
    }
    for key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Ok(pf) = std::env::var(key) {
            let pf = strip_quotes(&pf);
            if !pf.is_empty() {
                roots.push(PathBuf::from(pf).join("Windows Kits").join("10").join("bin"));
            }
        }
    }
    // v0.2.672：rc.exe 属于宿主工具，优先宿主架构（HOST），再回退目标架构与通用工具目录。
    let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let host = std::env::var("HOST").unwrap_or_default();
    let archs = rc_arch_candidates(&host, &target_arch);
    // v0.2.671：vcvars 的 WindowsSdkVerBinPath 直接指向 ...\bin\10.0.xxxxx.0\，
    // 无需再枚举版本目录；同样剥引号并返回绝对路径。
    if let Ok(ver_bin) = std::env::var("WindowsSdkVerBinPath") {
        let cleaned = strip_quotes(&ver_bin);
        if !cleaned.is_empty() {
            if let Some(p) = rc_in_dir(Path::new(cleaned), &archs) {
                return Some(p);
            }
        }
    }
    // v0.2.674：vcvars 环境会同时设置 WindowsSDKVersion；优先精确使用该版本目录，
    // 避免本机装了更新 SDK 时数值倒序扫描选到与当前编译环境不一致的 rc.exe。
    if let Ok(pinned_raw) = std::env::var("WindowsSDKVersion") {
        if let Some(ver) = pinned_sdk_version(&pinned_raw) {
            for root in &roots {
                let dir = root.join(ver);
                if dir.is_dir() {
                    if let Some(p) = rc_in_dir(&dir, &archs) {
                        return Some(p);
                    }
                }
            }
        }
    }
    for root in roots {
        let Ok(rd) = std::fs::read_dir(&root) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        // v0.2.673：按版本号数值倒序，避免字典序误选旧 SDK。
        sort_sdk_versions_desc(&mut versions);
        for v in versions {
            // v0.2.670：SDK 根目录来自环境变量，可能是相对路径，返回前同样绝对化。
            if let Some(p) = rc_in_dir(&v, &archs) {
                return Some(p);
            }
        }
    }
    None
}

/// v0.2.675：构建脚本需要监听的环境变量 —— 在原有 rc.exe / SDK 路径变量之外补齐宿主与目标三元组，
/// 交叉编译或切换工具链后不会复用上一次的 rc.exe 架构选择结果。
const RERUN_ENV_KEYS: &[&str] = &[
    "RC_EXE",
    "WindowsSdkDir",
    "WindowsSdkVerBinPath",
    "WindowsSDKVersion",
    "ProgramFiles(x86)",
    "ProgramFiles",
    "HOST",
    "CARGO_CFG_TARGET_ARCH",
    "CARGO_CFG_TARGET_OS",
    "CARGO_CFG_TARGET_ENV",
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    for key in RERUN_ENV_KEYS {
        println!("cargo:rerun-if-env-changed={key}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") else {
        return;
    };
    let manifest = PathBuf::from(manifest);
    if !manifest.join("icons").join("icon.ico").is_file() {
        return;
    }
    let Some(rc) = find_rc() else {
        return;
    };
    let Ok(out_dir) = std::env::var("OUT_DIR") else {
        return;
    };
    let out = PathBuf::from(out_dir);
    let rc_file = out.join("relay_gateway_icon.rc");
    let res_file = out.join("relay_gateway_icon.res");
    let ico_file = out.join("relay_gateway_icon.ico");
    // v0.2.667：rc.exe 对命令行 / .rc 文件里的非 ASCII 路径兼容性差（本仓库位于中文目录时 OUT_DIR
    // 本身含中文，旧版把 OUT_DIR 下的 .rc / .res 绝对路径直接交给 rc.exe 可能静默失败）。
    // 改为先把图标暂存到 OUT_DIR，再让 rc.exe 以 OUT_DIR 为工作目录、只接收纯 ASCII 相对文件名，
    // .rc 正文也只引用同目录 ASCII 文件名；最终 OUTPUT_DIR 下的 .res 路径只交给 rustc / link.exe。
    if std::fs::copy(manifest.join("icons").join("icon.ico"), &ico_file).is_err() {
        return;
    }
    if std::fs::write(&rc_file, "1 ICON \"relay_gateway_icon.ico\"\n").is_err() {
        return;
    }
    // v0.2.668：先清掉旧 .res，避免 rc.exe 未真正写出文件时误把上一次的产物交给链接器。
    let _ = std::fs::remove_file(&res_file);
    let status = Command::new(&rc)
        .current_dir(&out)
        .arg("/nologo")
        .arg("/fo")
        .arg("relay_gateway_icon.res")
        .arg("relay_gateway_icon.rc")
        .status();
    if let Ok(s) = status {
        // v0.2.671：除成功退出外还要求 .res 非空，避免 0 字节产物交给链接器导致链接失败。
        let res_ready = std::fs::metadata(&res_file)
            .map(|m| m.len() > 0)
            .unwrap_or(false);
        if s.success() && res_ready {
            // link.exe 接受 .res 作为输入；cargo 将每个 link-arg 作为独立参数交给 rustc/链接器，
            // 路径含空格也无需拆分或加引号。
            let path = res_file.to_string_lossy().replace('\\', "/");
            println!("cargo:rustc-link-arg-bins={path}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v673_sdk_versions_sort_numerically_desc() {
        // 字典序会把 10.0.9999.0 排在 10.0.10000.0 前面；数值序应选更新的大版本。
        let mut dirs: Vec<PathBuf> = [
            "C:/sdk/bin/10.0.22621.0",
            "C:/sdk/bin/10.0.10000.0",
            "C:/sdk/bin/10.0.9999.0",
            "C:/sdk/bin/not-a-version",
            "C:/sdk/bin/10.0.26100.0",
        ]
        .into_iter()
        .map(PathBuf::from)
        .collect();
        sort_sdk_versions_desc(&mut dirs);
        let names: Vec<String> = dirs
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec![
                "10.0.26100.0",
                "10.0.22621.0",
                "10.0.10000.0",
                "10.0.9999.0",
                "not-a-version",
            ]
        );
    }

    #[test]
    fn v673_version_key_and_arch_helpers() {
        assert_eq!(version_sort_key("10.0.22621.0"), Some(vec![10, 0, 22621, 0]));
        assert_eq!(version_sort_key(" 8.1 "), Some(vec![8, 1]));
        assert_eq!(version_sort_key(""), None);
        assert_eq!(version_sort_key("10..22621"), None);
        assert_eq!(version_sort_key("10.0.x.0"), None);
        assert_eq!(version_sort_key("-1"), None);

        assert_eq!(arch_dir_for_machine("x86_64"), Some("x64"));
        assert_eq!(arch_dir_for_machine("X64"), Some("x64"));
        assert_eq!(arch_dir_for_machine(" amd64 "), Some("x64"));
        assert_eq!(arch_dir_for_machine("ARM64"), Some("arm64"));
        assert_eq!(arch_dir_for_machine("x86"), Some("x86"));
        assert_eq!(arch_dir_for_machine("riscv64"), None);

        // 宿主架构优先，其次目标架构，再回退 x64 / x86，且去重。
        assert_eq!(
            rc_arch_candidates("aarch64-pc-windows-msvc", "x86_64"),
            vec!["arm64", "x64", "x86"]
        );
        assert_eq!(
            rc_arch_candidates("x86_64-pc-windows-msvc", "x86_64"),
            vec!["x64", "x86"]
        );
        assert_eq!(rc_arch_candidates("", ""), vec!["x64", "x86"]);

        // 引号剥离与路径绝对化辅助保持原有语义。
        assert_eq!(strip_quotes("  \"C:\\Program Files\\rc.exe\"  "), "C:\\Program Files\\rc.exe");
        assert_eq!(strip_quotes("'\"C:\\a\"'"), "C:\\a");
        assert_eq!(strip_quotes("plain"), "plain");
        assert!(resolve_rc_exe("   ").is_none());
        assert!(resolve_rc_exe("\"\"").is_none());
    }

    #[test]
    fn v674_pinned_sdk_version_normalizes_and_validates() {
        // vcvars 典型值带尾随反斜杠；也兼容正斜杠 / 空白 / 成对引号。
        assert_eq!(pinned_sdk_version("10.0.22621.0\\"), Some("10.0.22621.0"));
        assert_eq!(pinned_sdk_version(" 10.0.26100.0/ "), Some("10.0.26100.0"));
        assert_eq!(pinned_sdk_version("\"10.0.10000.0\""), Some("10.0.10000.0"));
        assert_eq!(pinned_sdk_version("8.1"), Some("8.1"));
        // 非纯数值版本 / 空值一律拒绝，find_rc 回退到数值倒序扫描。
        assert_eq!(pinned_sdk_version(""), None);
        assert_eq!(pinned_sdk_version("   "), None);
        assert_eq!(pinned_sdk_version("\\"), None);
        assert_eq!(pinned_sdk_version("10.0.x.0"), None);
        assert_eq!(pinned_sdk_version("latest"), None);
        assert_eq!(pinned_sdk_version("10.0.22621.0-beta"), None);
        // 固定版本本身仍是合法数值版本键，排序兜底语义不受影响。
        assert_eq!(
            version_sort_key(pinned_sdk_version("10.0.22621.0\\").unwrap()),
            Some(vec![10, 0, 22621, 0])
        );
    }

    #[test]
    fn v675_arm32_machine_maps_to_sdk_arm_dir_and_env_rerun_list() {
        // v0.2.675：ARM32 宿主 / 目标的常见三元组写法都映射到 SDK 的 arm 工具目录。
        for name in ["arm", "armv7", "armv7a", "thumbv7a", "ARM", " armv7 "] {
            assert_eq!(arch_dir_for_machine(name), Some("arm"), "{name}");
        }
        // ARM32 宿主优先选 arm，再回退目标架构与通用目录；ARM64 宿主编 ARM32 目标时先 arm64 再 arm。
        assert_eq!(
            rc_arch_candidates("arm-pc-windows-msvc", "arm"),
            vec!["arm", "x64", "x86"]
        );
        assert_eq!(
            rc_arch_candidates("thumbv7a-pc-windows-msvc", "armv7"),
            vec!["arm", "x64", "x86"]
        );
        assert_eq!(
            rc_arch_candidates("aarch64-pc-windows-msvc", "arm"),
            vec!["arm64", "arm", "x64", "x86"]
        );
        // 无法识别的机器名仍返回 None，不影响既有回退语义。
        assert_eq!(arch_dir_for_machine("mips64"), None);
        assert_eq!(arch_dir_for_machine(""), None);

        // 环境变量监听清单：保留全部既有 SDK 变量，补齐宿主 / 目标三元组，且不允许重复项。
        for key in [
            "RC_EXE",
            "WindowsSdkDir",
            "WindowsSdkVerBinPath",
            "WindowsSDKVersion",
            "ProgramFiles(x86)",
            "ProgramFiles",
        ] {
            assert!(RERUN_ENV_KEYS.contains(&key), "missing {key}");
        }
        for key in [
            "HOST",
            "CARGO_CFG_TARGET_ARCH",
            "CARGO_CFG_TARGET_OS",
            "CARGO_CFG_TARGET_ENV",
        ] {
            assert!(RERUN_ENV_KEYS.contains(&key), "missing {key}");
        }
        let mut uniq = RERUN_ENV_KEYS.to_vec();
        uniq.sort_unstable();
        uniq.dedup();
        assert_eq!(uniq.len(), RERUN_ENV_KEYS.len());
    }

    #[test]
    fn v676_where_output_lines_split_decode_and_strip_bom() {
        // CRLF / LF / CR 混用、空行与首尾空白：一律切成非空候选行，保持原有顺序。
        let raw = b"C:\\a\\rc.exe\r\nC:\\b c\\rc.exe\n\r\n  C:\\d\\rc.exe  \r";
        assert_eq!(
            where_output_lines(raw),
            vec!["C:\\a\\rc.exe", "C:\\b c\\rc.exe", "C:\\d\\rc.exe"]
        );
        // 首行 UTF-8 BOM 在解码前剥离，不进入路径。
        let with_bom = b"\xEF\xBB\xBFC:\\sdk\\bin\\rc.exe\r\n";
        assert_eq!(where_output_lines(with_bom), vec!["C:\\sdk\\bin\\rc.exe"]);
        // 空输出 / 仅空白 / 仅 BOM：不产生候选。
        assert!(where_output_lines(b"").is_empty());
        assert!(where_output_lines(b" \r\n\t\n").is_empty());
        assert!(where_output_lines(b"\xEF\xBB\xBF\r\n").is_empty());
        // 纯 ASCII 快速路径与空输入保持原样；任意非 UTF-8 字节不 panic。
        assert_eq!(decode_console_output(b"where.exe"), "where.exe");
        assert_eq!(decode_console_output(b""), "");
        let _ = decode_console_output(&[0xFF, 0xFE, 0x80]);
    }

    #[cfg(windows)]
    #[test]
    fn v676_decode_console_output_roundtrips_oem_code_page() {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetOEMCP() -> u32;
            fn WideCharToMultiByte(
                code_page: u32,
                flags: u32,
                wide_char_str: *const u16,
                cch_wide_char: i32,
                multi_byte_str: *mut u8,
                cb_multi_byte: i32,
                default_char: *const u8,
                used_default_char: *mut i32,
            ) -> i32;
        }
        // 把字符串按当前控制台 OEM 代码页编码；不可表示（会触发替换字符）时返回 None。
        let encode_oem = |s: &str| -> Option<Vec<u8>> {
            const WC_NO_BEST_FIT_CHARS: u32 = 0x0000_0400;
            let wide: Vec<u16> = std::ffi::OsStr::new(s).encode_wide().collect();
            let def: u8 = b'?';
            unsafe {
                let cp = GetOEMCP();
                let mut used_default: i32 = 0;
                let need = WideCharToMultiByte(
                    cp,
                    WC_NO_BEST_FIT_CHARS,
                    wide.as_ptr(),
                    wide.len() as i32,
                    std::ptr::null_mut(),
                    0,
                    &def,
                    &mut used_default,
                );
                if need <= 0 || used_default != 0 {
                    return None;
                }
                let mut buf = vec![0u8; need as usize];
                let mut used_default: i32 = 0;
                let n = WideCharToMultiByte(
                    cp,
                    WC_NO_BEST_FIT_CHARS,
                    wide.as_ptr(),
                    wide.len() as i32,
                    buf.as_mut_ptr(),
                    need,
                    &def,
                    &mut used_default,
                );
                if n <= 0 || used_default != 0 {
                    return None;
                }
                buf.truncate(n as usize);
                Some(buf)
            }
        };
        // 当前 OEM 代码页能表示的含非 ASCII 路径（中文系统 CP936 下的中文目录）：
        // 解码后必须原样还原，而不是被 from_utf8_lossy 换成 U+FFFD。
        let sample = "C:\\工具\\rc.exe";
        if let Some(bytes) = encode_oem(sample) {
            assert_eq!(decode_console_output(&bytes), sample);
            if !bytes.is_ascii() {
                // 旧实现把非 UTF-8 字节直接按 UTF-8 有损解码会得到带 U+FFFD 的错误路径；
                // 新实现经 where_output_lines 仍能准确还原原始路径。
                assert!(String::from_utf8_lossy(&bytes).contains('\u{FFFD}'));
                assert_eq!(where_output_lines(&bytes), vec![sample.to_string()]);
            }
        }
        // 带空格路径与纯 ASCII 路径在任何代码页下都保持逐字节一致。
        assert_eq!(where_output_lines(b"C:\\b c\\rc.exe\r\n"), vec!["C:\\b c\\rc.exe"]);
    }
}
