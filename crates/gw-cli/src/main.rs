//! 命令行入口：`gw-cli serve` 起网关，`gw-cli check` 校验配置。

use std::path::PathBuf;

use gw_api::{App, AppConfig};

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

/// 默认在自身目录找配置：exe 双击启动时工作目录不可靠。
fn base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn resolve(name: &str, fallback: &str) -> PathBuf {
    if let Some(p) = arg(&format!("--{name}")) {
        return PathBuf::from(p);
    }
    let cwd = PathBuf::from(fallback);
    if cwd.exists() {
        return cwd;
    }
    // exe 同目录、再上一层（target/release 或打包目录）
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

fn main() -> anyhow::Result<()> {
    let cmd = std::env::args().nth(1).unwrap_or_else(|| "serve".into());
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,hyper=warn,reqwest=warn".into()),
        )
        .try_init();

    let cfg = AppConfig {
        config_path: resolve("config", "gateway_config.json"),
        checkin_config: resolve("checkin-config", "checkin_config.json"),
        checkin_state: resolve("checkin-state", "checkin_state.json"),
        proxy_db: resolve("proxy-db", "proxy_rust.db"),
        caps_dir: resolve("caps-dir", "chat_caps.d"),
        listen: arg("listen").unwrap_or_else(|| "127.0.0.1:8788".into()),
    };

    if cmd == "roundtrip" {
        // 无损往返自检：读进来再写一次，逐字段和原文件比对。
        // 这个文件 Python 网关也在用，Rust 侧写坏一次就是生产事故。
        let raw = std::fs::read(&cfg.config_path)?;
        let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
        let orig: serde_json::Value = serde_json::from_slice(raw)?;
        let snap = gw_runtime::registry::Snapshot::load(&cfg.config_path)?;
        let back = serde_json::to_value(&snap.cfg)?;
        let mut diffs = Vec::new();
        diff_value(&orig, &back, "", &mut diffs);
        println!("往返差异 {} 处", diffs.len());
        for d in diffs.iter().take(40) {
            println!("  {d}");
        }
        return Ok(());
    }

    if cmd == "check" {
        let snap = gw_runtime::registry::Snapshot::load(&cfg.config_path)?;
        println!(
            "配置 OK：{} 组，{} 个模型名，入口密钥 {}",
            snap.groups.len(),
            snap.canonical_models.len(),
            if snap.cfg.entry_key.as_deref().is_some_and(|k| !k.trim().is_empty()) {
                "已设置"
            } else {
                "未设置（不校验）"
            }
        );
        return Ok(());
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()?;
    rt.block_on(async move {
        let listen = cfg.listen.clone();
        let ctx = App::new(cfg)?;
        gw_api::tasks::spawn_all(ctx.clone());
        let app = gw_api::router(ctx);
        let listener = tokio::net::TcpListener::bind(&listen).await?;
        println!("Rust 网关已启动：http://{listen}  （面板同址）");
        axum::serve(listener, app).await?;
        Ok::<(), anyhow::Error>(())
    })?;
    Ok(())
}

/// 递归比对 JSON，返回可读的差异描述（只在往返自检里用）。
fn diff_value(a: &serde_json::Value, b: &serde_json::Value, path: &str, out: &mut Vec<String>) {
    use serde_json::Value as V;
    match (a, b) {
        (V::Object(x), V::Object(y)) => {
            for (k, v) in x {
                let p = format!("{path}.{k}");
                match y.get(k) {
                    Some(w) => diff_value(v, w, &p, out),
                    None => out.push(format!("{p}: 丢失")),
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    out.push(format!("{path}.{k}: 多出"));
                }
            }
        }
        (V::Array(x), V::Array(y)) => {
            if x.len() != y.len() {
                out.push(format!("{path}: 数组长度 {} -> {}", x.len(), y.len()));
            }
            for (i, (v, w)) in x.iter().zip(y.iter()).enumerate() {
                diff_value(v, w, &format!("{path}[{i}]"), out);
            }
        }
        (x, y) if x != y => out.push(format!("{path}: {x} -> {y}")),
        _ => {}
    }
}
