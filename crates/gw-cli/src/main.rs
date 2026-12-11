//! 命令行入口：`gw-cli serve` 起网关，`gw-cli check` 校验配置。

use std::path::PathBuf;
#[cfg(feature = "memprof")]
use std::sync::Arc;

use gw_api::app::{
    cli_arg as arg, discover_config_path, remember_config_path, resolve_sibling,
};
use gw_api::{App, AppConfig};

#[cfg(feature = "memprof")]
use gw_runtime::memprof;

#[cfg(feature = "memprof")]
#[global_allocator]
static ALLOC: memprof::Count = memprof::Count;

/// 未启用内存剖析时，用 mimalloc 替代系统分配器：
/// 高并发（大量短命连接/JSON 缓冲）下碎片更少、尾延迟更稳。
#[cfg(not(feature = "memprof"))]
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

/// 默认在自身目录找配置：exe 双击启动时工作目录不可靠。
fn base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

mod otlp;

/// 初始化日志：默认只输出到 stderr（与旧行为完全一致）；
/// 设了 `OTEL_EXPORTER_OTLP_ENDPOINT` 才额外挂 OTLP 导出层。
fn init_tracing() {
    use tracing_subscriber::prelude::*;
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "info,hyper=warn,reqwest=warn".into());
    let fmt_layer = tracing_subscriber::fmt::layer();
    match otlp::layer_from_env() {
        Some(layer) => {
            let _ = tracing_subscriber::registry()
                .with(filter)
                .with(fmt_layer)
                .with(layer)
                .try_init();
        }
        None => {
            let _ = tracing_subscriber::registry()
                .with(filter)
                .with(fmt_layer)
                .try_init();
        }
    }
}

/// mimalloc 常驻内存调优（必须在首次分配之前设置，C 库在初始化时读取）。
///
/// 默认 mimalloc 为追求吞吐会延迟归还页面、并倾向预留整块 arena：
/// - `PURGE_DELAY=0`：空闲页立即归还操作系统，常驻水位更快回落（本项目要求 ≤ 5.8MB）
/// - `ARENA_EAGER_COMMIT=0`：arena 按需提交，不再一次性占满虚拟地址对应的物理页
///
/// 只在本进程内设置，且不覆盖用户已显式指定的值（`var_os` 已存在则跳过），
/// 因此用户仍可用环境变量自行调参。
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

fn main() -> anyhow::Result<()> {
    tune_mimalloc();
    let cmd = std::env::args().nth(1).unwrap_or_else(|| "serve".into());
    init_tracing();

    if cmd == "upstream-check" {
        return run_upstream_check();
    }
    if cmd == "watchdog" {
        return run_watchdog();
    }
    if cmd == "statusline" {
        return run_statusline();
    }

    let exe_dir = base_dir();
    let config_path = discover_config_path(arg("config"), &exe_dir);
    if config_path.is_file() {
        remember_config_path(&config_path);
    }

    let cfg = AppConfig {
        checkin_config: resolve_sibling(&config_path, &exe_dir, arg("checkin-config"), "checkin_config.json", false),
        checkin_state: resolve_sibling(&config_path, &exe_dir, arg("checkin-state"), "checkin_state.json", false),
        proxy_db: resolve_sibling(&config_path, &exe_dir, arg("proxy-db"), "proxy_rust.db", true),
        caps_dir: resolve_sibling(&config_path, &exe_dir, arg("caps-dir"), "chat_caps.d", false),
        config_path,
        listen: arg("listen").unwrap_or_else(|| "127.0.0.1:8788".into()),
    };

    if cmd == "roundtrip" {
        // 无损往返自检：读进来再写一次，逐字段和原文件比对。
        // 这个文件 Python 网关也在用，Rust 侧写坏一次就是生产事故。
        let raw = std::fs::read(&cfg.config_path)?;
        let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
        let orig: serde_json::Value = serde_json::from_slice(raw)?;
        let snap = gw_runtime::registry::Snapshot::load(&cfg.config_path)?;
        let back = serde_json::to_value(snap.to_config())?;
        let mut diffs = Vec::new();
        diff_value(&orig, &back, "", &mut diffs);
        println!("往返差异 {} 处", diffs.len());
        for d in diffs.iter().take(40) {
            println!("  {d}");
        }
        return Ok(());
    }

    if cmd == "mem" {
        // 诊断命令：把"读配置 → 建索引"分阶段计量，回答内存花在哪。
        #[cfg(feature = "memprof")]
        {
            use gw_runtime::registry::Snapshot;
            memprof::mark("启动基线");
            let raw = std::fs::read(&cfg.config_path)?;
            println!("  配置文件 {:.1} MB", raw.len() as f64 / 1048576.0);
            memprof::mark("读文件后");
            let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
            let v: serde_json::Value = serde_json::from_slice(raw)?;
            memprof::mark("Value 树");
            drop(v);
            memprof::mark("丢掉 Value 树");
            let snap = Snapshot::load(&cfg.config_path)?;
            memprof::mark("Snapshot 建好");
            println!("  {} 组", snap.groups.len());
            let models = snap.canonical_models.len();
            let n_known = snap.known_models.len();
            memprof::mark("读完索引字段");
            println!("  对外模型名 {models} 个，known_models {n_known} 个");
            // 逐结构统计"条目数 × 估算字节"，定位热量分布
            let (mut kn, mut kn_b) = (0usize, 0usize);
            let (mut mn, mut mn_b) = (0usize, 0usize);
            let (mut ik, mut ik_b) = (0usize, 0usize);
            let (mut rk, mut rk_b) = (0usize, 0usize);
            for g in &snap.groups {
                kn += g.models.known_keys.len();
                kn_b += g.models.known_keys.len() * 40;
                for k in &g.models.known_keys {
                    kn_b += k.len() + 24;
                }
                mn += g.models.model_names.len();
                for m in &g.models.model_names {
                    mn_b += m.capacity() + 24;
                }
                ik += g.models.inv_keys.len();
                ik_b += g.models.inv_keys.len() * 48;
                for (a, b) in &g.models.inv_keys {
                    ik_b += a.capacity() + b.capacity();
                }
                rk += g.models.rewrite_keys.len();
                rk_b += g.models.rewrite_keys.len() * 48;
                for (a, b) in &g.models.rewrite_keys {
                    rk_b += a.capacity() + b.capacity();
                }
            }
            let mb = |n: usize| n as f64 / 1048576.0;
            println!("  known_keys   {kn:>8} 条 ≈ {:>6.1} MB", mb(kn_b));
            println!("  model_names  {mn:>8} 条 ≈ {:>6.1} MB", mb(mn_b));
            println!("  inv_keys     {ik:>8} 条 ≈ {:>6.1} MB", mb(ik_b));
            println!("  rewrite_keys {rk:>8} 条 ≈ {:>6.1} MB", mb(rk_b));
            println!(
                "  组结构体 {} × {} B ≈ {:.1} MB",
                snap.groups.len(),
                std::mem::size_of::<gw_runtime::registry::GroupView>(),
                mb(snap.groups.len() * std::mem::size_of::<gw_runtime::registry::GroupView>())
            );
            // 索引本身也占地方：`model_index` 是 key → 组索引列表，条目数×Vec 开销
            let mi = snap.model_index_len();
            let mi_cap: usize = snap.model_index_capacity();
            println!(
                "  model_index  {mi:>8} 键 / {mi_cap:>8} 条 ≈ {:>6.1} MB",
                mb(mi_cap * 8 + mi * 56)
            );
            // 消融测量：逐块换成空值再丢弃，看真实回收了多少（估算会高估，这里要实数）
            let mut snap = snap;
            {
                let mut seen: Vec<Arc<gw_runtime::registry::GroupModels>> = Vec::new();
                let empty_models = Arc::new(gw_runtime::registry::GroupModels::default());
                for g in snap.groups.iter_mut() {
                    let m = std::mem::replace(&mut Arc::get_mut(g).unwrap().models, empty_models.clone());
                    seen.push(m);
                }
                let total = seen.len();
                seen.sort_by_key(|a| Arc::as_ptr(a) as usize);
                seen.dedup_by_key(|a| Arc::as_ptr(a) as usize);
                println!("  models 池：{total} 组 → {} 份不同清单", seen.len());
                memprof::mark("弃 models 池（已计入 distinct 之前）");
                drop(seen);
                memprof::mark("弃 models 池");
                // 组上的三个 URL 字符串：多数是从同一个基址拼出来的
                for g in snap.groups.iter_mut() {
                    let v = Arc::get_mut(g).unwrap();
                    v.chat_url = String::new();
                    v.models_url = String::new();
                    v.path = None;
                }
                memprof::mark("弃 URL 串");
                let gs = snap.groups.len();
                let mut ex = 0usize;
                for g in snap.groups.iter_mut() {
                    let v = Arc::get_mut(g).unwrap();
                    ex += std::mem::take(&mut v.cfg.extra).len();
                }
                memprof::mark("弃组 extra");
                println!("  {gs} 组 / extra {ex} 字段");
                let mut n = 0usize;
                let mut acct_extra = 0usize;
                for g in snap.groups.iter_mut() {
                    let v = Arc::get_mut(g).unwrap();
                    for a in v.cfg.accounts.iter_mut() {
                        acct_extra += a.extra.len();
                    }
                    n += v.cfg.accounts.len();
                }
                memprof::mark("弃账号 extra");
                println!("  账号 {n} 个 / 账号级 extra {acct_extra} 字段");
                for g in snap.groups.iter_mut() {
                    let v = Arc::get_mut(g).unwrap();
                    for a in v.cfg.accounts.iter_mut() {
                        a.extra = Default::default();
                    }
                }
                memprof::mark("清空账号 extra（保留 key）");
            }
            let ser = serde_json::to_vec(&snap.to_config())?;
            println!("  写盘序列化 {:.1} MB", ser.len() as f64 / 1048576.0);
            memprof::mark("to_config 序列化");
            drop(ser);
            drop(snap);
            memprof::mark("释放快照后");
        }
        #[cfg(not(feature = "memprof"))]
        println!("需要 --features memprof 编译才有计量");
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

    if cmd == "wire" {
        let sub = std::env::args().nth(2).unwrap_or_else(|| "list".into());
        let ctx = App::new(cfg)?;
        match sub.as_str() {
            "connect" => {
                let id = std::env::args()
                    .nth(3)
                    .ok_or_else(|| anyhow::anyhow!("用法: gw-cli wire connect <claude|codex|gemini|opencode|qwen|cline>"))?;
                let c = gw_api::wiring::connect_client(&ctx, &id).map_err(|e| anyhow::anyhow!(e))?;
                println!("已接入 {} ({}) -> {}", c.name, c.status, c.config_path);
            }
            "disconnect" => {
                let id = std::env::args()
                    .nth(3)
                    .ok_or_else(|| anyhow::anyhow!("用法: gw-cli wire disconnect <id>"))?;
                let c = gw_api::wiring::disconnect_client(&ctx, &id).map_err(|e| anyhow::anyhow!(e))?;
                println!("已断开并无损还原 {} ({})", c.name, c.config_path);
            }
            _ => {
                for c in gw_api::wiring::scan_clients(&ctx) {
                    println!(
                        "{:<10} {:<22} [{:<13}] {} ({})",
                        c.id,
                        c.name,
                        c.status,
                        c.base_url,
                        if c.installed { "installed" } else { "missing" }
                    );
                }
            }
        }
        return Ok(());
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(worker_threads(4))
        .enable_all()
        .build()?;
    rt.block_on(async move {
        let listen = cfg.listen.clone();
        let ctx = App::new(cfg)?;
        #[cfg(feature = "memprof")]
        {
            memprof::mark("App::new 之后");
            tokio::spawn(async {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                    memprof::mark("serve 稳态");
                }
            });
        }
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
                    // 原值是 JSON `null`、写回时被 `skip_serializing_if` 省掉：
                    // Python 侧 `cfg.get(k)` 读到的都是 None，语义没变，不算差异。
                    None if v.is_null() => {}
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
        // 整数 `1` 与浮点 `1.0` 在 JSON 里是两个值，但 `weight`/`speed`
        // 都是 `Option<f64>`：Python 侧写 `1`，Rust 写回 `1.0`，语义完全一样。
        // 不加这条白名单，一次往返就会报 479 处"差异"，把真正的差异淹掉。
        (V::Number(x), V::Number(y)) if x.as_f64() == y.as_f64() => {}
        (x, y) if x != y => out.push(format!("{path}: {x} -> {y}")),
        _ => {}
    }
}

/// 数值等价（整数/浮点同一值），供 `diff_value` 判定。
#[allow(dead_code)]
fn same_number(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// 上游漂移检查：`gw-cli upstream-check [--dir <upstream_dir>] [--pins <PINS.json>] [--fetch]`
fn run_upstream_check() -> anyhow::Result<()> {
    let exe_dir = base_dir();
    let pins_path = [
        arg("pins").map(PathBuf::from),
        Some(PathBuf::from("upstream/PINS.json")),
        Some(PathBuf::from("rust_gateway/upstream/PINS.json")),
        Some(exe_dir.join("upstream/PINS.json")),
    ]
    .into_iter()
    .flatten()
    .find(|p| p.is_file())
    .ok_or_else(|| anyhow::anyhow!("未找到 upstream/PINS.json（可用 --pins 指定路径）"))?;

    let raw = std::fs::read_to_string(&pins_path)?;
    let v: serde_json::Value = serde_json::from_str(&raw)?;
    let up_dir = PathBuf::from(arg("dir").unwrap_or_else(|| "D:\\tmp\\upstream_inspect".into()));
    let do_fetch = std::env::args().any(|a| a == "--fetch");

    let map = v
        .get("upstreams")
        .and_then(|x| x.as_object())
        .ok_or_else(|| anyhow::anyhow!("PINS.json 缺少 upstreams 对象"))?;

    println!("上游基线文件: {} (updated_at: {})", pins_path.display(), v["updated_at"].as_str().unwrap_or("-"));
    println!("上游克隆目录: {}", up_dir.display());
    println!();

    for (name, info) in map {
        let local_name = if name == "trae_work_assistant" { "TraeWorkAssistant" } else { name.as_str() };
        let repo_dir = up_dir.join(local_name);
        let pin = info["commit"].as_str().unwrap_or("").trim();
        let branch = info["branch"].as_str().unwrap_or("main");
        let watch: Vec<&str> = info["watch_paths"]
            .as_array()
            .map(|arr| arr.iter().filter_map(|s| s.as_str()).collect())
            .unwrap_or_default();

        println!("== {name} (pin={pin}, branch={branch}) ==");
        if !repo_dir.join(".git").exists() {
            println!("  [未克隆] 可执行: git clone --depth=20 {} \"{}\"", info["repo"].as_str().unwrap_or(""), repo_dir.display());
            continue;
        }
        if do_fetch {
            let _ = std::process::Command::new("git")
                .arg("-C")
                .arg(&repo_dir)
                .args(["fetch", "origin", branch, "--depth=20"])
                .status();
        }
        let head = std::process::Command::new("git")
            .arg("-C")
            .arg(&repo_dir)
            .args(["rev-parse", "--short", "HEAD"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        println!("  HEAD={head}");

        if pin.is_empty() || head.is_empty() {
            continue;
        }
        let range = if do_fetch {
            format!("{pin}..origin/{branch}")
        } else {
            format!("{pin}..HEAD")
        };
        let log_out = std::process::Command::new("git")
            .arg("-C")
            .arg(&repo_dir)
            .args(["log", "--oneline", "-n", "20", &range])
            .output()?;
        let log_txt = String::from_utf8_lossy(&log_out.stdout);
        let commits: Vec<&str> = log_txt.lines().filter(|l| !l.trim().is_empty()).collect();
        if commits.is_empty() {
            println!("  无新增上游提交。");
            continue;
        }
        println!("  新提交 ({} 条):", commits.len());
        for c in &commits {
            println!("    {c}");
        }
        if !watch.is_empty() {
            let mut cmd = std::process::Command::new("git");
            cmd.arg("-C").arg(&repo_dir).args(["diff", "--stat", &range, "--"]);
            for w in &watch {
                cmd.arg(w);
            }
            let diff_out = cmd.output()?;
            let diff_txt = String::from_utf8_lossy(&diff_out.stdout);
            if diff_txt.trim().is_empty() {
                println!("  watch_paths 无变更（可安心更新 PINS commit）。");
            } else {
                println!("  watch_paths 命中变更:");
                for l in diff_txt.lines() {
                    println!("    {l}");
                }
            }
        }
        println!();
    }
    Ok(())
}

/// 轻量自愈看门狗：`gw-cli watchdog [--listen 127.0.0.1:8788] [--interval 30] [--max-fails 3] [--restart-cmd <path>]`
fn run_watchdog() -> anyhow::Result<()> {
    let listen = arg("listen").unwrap_or_else(|| "127.0.0.1:8788".into());
    let interval_s: u64 = arg("interval").and_then(|s| s.parse().ok()).unwrap_or(30).max(5);
    let max_fails: u32 = arg("max-fails").and_then(|s| s.parse().ok()).unwrap_or(3).max(1);
    let restart_cmd = arg("restart-cmd");

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::time::{sleep, timeout, Duration};

        println!("轻量 Watchdog 启动: target=http://{listen}/api/health interval={interval_s}s max_fails={max_fails}");
        let mut fails: u32 = 0;
        loop {
            sleep(Duration::from_secs(interval_s)).await;
            let probe = timeout(Duration::from_secs(5), async {
                let mut stream = tokio::net::TcpStream::connect(&listen).await?;
                stream
                    .write_all(
                        format!("GET /api/health HTTP/1.1\r\nHost: {listen}\r\nConnection: close\r\n\r\n")
                            .as_bytes(),
                    )
                    .await?;
                let mut buf = [0u8; 256];
                let n = stream.read(&mut buf).await?;
                let head = String::from_utf8_lossy(&buf[..n]);
                Ok::<bool, std::io::Error>(head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200"))
            })
            .await;

            match probe {
                Ok(Ok(true)) => {
                    if fails > 0 {
                        println!("[watchdog] 网关恢复健康 (此前连续异常 {fails} 次)");
                    }
                    fails = 0;
                }
                Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                    fails += 1;
                    println!("[watchdog] 端口未就绪 ({fails}/{max_fails}): {e}");
                    if restart_cmd.is_none() && fails >= max_fails {
                        println!("[watchdog] 网关已停止监听且未配置 --restart-cmd，随网关优雅退出");
                        break;
                    }
                }
                other => {
                    fails += 1;
                    println!("[watchdog] 健康探测异常 ({fails}/{max_fails}): {other:?}");
                }
            }

            if fails >= max_fails {
                if let Some(ref exe) = restart_cmd {
                    // 精确复用 gateway_watchdog.py 语义：先杀占用监听端口的假死进程再拉新实例，防 10048
                    if let Some(port) = listen.rsplit(':').next() {
                        if let Ok(out) = std::process::Command::new("netstat").args(["-ano"]).output() {
                            let needle = format!(":{port}");
                            let self_pid = std::process::id().to_string();
                            let mut killed = std::collections::HashSet::new();
                            for line in String::from_utf8_lossy(&out.stdout).lines() {
                                if line.contains(&needle) && line.contains("LISTENING") {
                                    if let Some(pid) = line.split_whitespace().last() {
                                        if pid != self_pid && pid != "0" && killed.insert(pid.to_string()) {
                                            println!("[watchdog] 清理端口 {port} 假死占用 PID={pid}");
                                            let _ = std::process::Command::new("taskkill")
                                                .args(["/F", "/PID", pid])
                                                .output();
                                        }
                                    }
                                }
                            }
                        }
                    }
                    println!("[watchdog] 达到阈值，拉起恢复命令: {exe}");
                    let mut child = std::process::Command::new(exe);
                    child.args(["serve", "--listen", &listen]);
                    if let Err(e) = child.spawn() {
                        eprintln!("[watchdog] 拉起失败: {e}");
                    }
                    fails = 0;
                }
            }
        }
        Ok::<(), anyhow::Error>(())
    })
}

/// 终端提示栏单行状态探针 (`gw-cli statusline --listen 127.0.0.1:8788`)。
fn run_statusline() -> anyhow::Result<()> {
    let listen = arg("listen").unwrap_or_else(|| "127.0.0.1:8788".into());
    let json_mode = std::env::args().any(|a| a == "--json");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (ok, body) = rt.block_on(async {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let Ok(mut stream) = tokio::net::TcpStream::connect(&listen).await else {
            return (false, String::new());
        };
        let req = format!("GET /api/health HTTP/1.1\r\nHost: {listen}\r\nConnection: close\r\n\r\n");
        if stream.write_all(req.as_bytes()).await.is_err() {
            return (false, String::new());
        }
        let mut buf = Vec::with_capacity(1024);
        let _ = stream.read_to_end(&mut buf).await;
        let text = String::from_utf8_lossy(&buf).to_string();
        let json_part = text.split("\r\n\r\n").nth(1).unwrap_or("").trim().to_string();
        (text.starts_with("HTTP/1.1 200") || text.starts_with("HTTP/1.0 200"), json_part)
    });
    if json_mode {
        if ok && !body.is_empty() {
            println!("{body}");
        } else {
            println!("{{\"ok\":false,\"listen\":\"{listen}\"}}");
        }
    } else if ok {
        let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
        let ver = v.get("version").and_then(|x| x.as_str()).unwrap_or(env!("CARGO_PKG_VERSION"));
        println!("● RG v{ver} [{listen}] OK");
    } else {
        println!("○ RG [{listen}] OFFLINE");
    }
    Ok(())
}
