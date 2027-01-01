//! v0.2.666：Windows MSVC 构建时把 icons/icon.ico 编成资源对象交给链接器，
//! 让 relay-gateway.exe 自身带图标资源（任务栏 / 资源管理器不再显示默认空白图标）。
//! 仅用 std：优先调用 Windows SDK 的 rc.exe；找不到或失败时静默跳过，不阻塞构建。

use std::path::PathBuf;
use std::process::Command;

/// 在 PATH 与 Windows Kits 目录中查找 rc.exe（按 SDK 版本号倒序取最新）。
fn find_rc() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("RC_EXE") {
        // v0.2.667：兼容用户在 PowerShell / 环境变量里写成带双引号的路径。
        let raw = p.trim().trim_matches('"');
        if !raw.is_empty() {
            let p = PathBuf::from(raw);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Ok(out) = Command::new("where").arg("rc.exe").output() {
        if out.status.success() {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let p = PathBuf::from(line.trim());
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(sdk) = std::env::var("WindowsSdkDir") {
        roots.push(PathBuf::from(sdk).join("bin"));
    }
    for key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Ok(pf) = std::env::var(key) {
            roots.push(PathBuf::from(pf).join("Windows Kits").join("10").join("bin"));
        }
    }
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86") => "x86",
        _ => "x64",
    };
    for root in roots {
        let Ok(rd) = std::fs::read_dir(&root) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        versions.reverse();
        for v in versions {
            let cand = v.join(arch).join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-env-changed=RC_EXE");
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
    let status = Command::new(&rc)
        .current_dir(&out)
        .arg("/nologo")
        .arg("/fo")
        .arg("relay_gateway_icon.res")
        .arg("relay_gateway_icon.rc")
        .status();
    if let Ok(s) = status {
        if s.success() && res_file.is_file() {
            // link.exe 接受 .res 作为输入；cargo 将每个 link-arg 作为独立参数交给 rustc/链接器，
            // 路径含空格也无需拆分或加引号。
            let path = res_file.to_string_lossy().replace('\\', "/");
            println!("cargo:rustc-link-arg-bins={path}");
        }
    }
}
