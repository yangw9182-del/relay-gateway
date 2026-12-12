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

/// 在 `dir` 里跑一条 git 命令，成功才返回 stdout。
fn git(dir: &PathBuf, args: &[&str]) -> Option<String> {
    std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
}

/// 把 watch_paths 命中的文件粗分四类，决定「要不要移植」。
/// contract = 协议/接口实现，必须移植；constant = 常量与清单，核对即可；
/// docs = 文档，只作参考；test = 测试，一般不移植。
fn classify_path(path: &str) -> &'static str {
    let p = path.to_ascii_lowercase();
    if p.ends_with(".md") || p.starts_with("docs/") || p.starts_with("changelog") {
        return "docs";
    }
    let base = p.rsplit('/').next().unwrap_or(&p);
    if base.contains("_test.") || base.starts_with("test_") || p.contains("/tests/") || p.contains("/testdata/") {
        return "test";
    }
    if p.contains("/efforts") || p.contains("limits") || p.contains("pricing") || p.contains("catalog/") || p.contains("masking") {
        return "constant";
    }
    "contract"
}

/// 一条上游的漂移体检结果，`--md` 时也用它渲染报告。
#[derive(Default)]
struct Drift {
    name: String,
    repo: String,
    pin: String,
    head: String,
    tag: String,
    ahead: usize,
    log_lines: Vec<String>,
    /// (分类, 新增, 删除, 路径)
    files: Vec<(&'static str, u64, u64, String)>,
}

impl Drift {
    fn count(&self, kind: &str) -> usize {
        self.files.iter().filter(|f| f.0 == kind).count()
    }

    /// 移植结论：命中的协议文件是真要动手的地方。
    fn verdict(&self) -> &'static str {
        if self.files.is_empty() {
            "无需移植"
        } else if self.count("contract") > 0 {
            "建议移植"
        } else if self.count("constant") > 0 {
            "常量核查"
        } else {
            "仅文档参考"
        }
    }

    fn render(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("\n## {}（{}）\n\n", self.name, self.verdict()));
        out.push_str(&format!("- 仓库：{}\n", self.repo));
        out.push_str(&format!("- 基线 pin：`{}` → HEAD：`{}`", self.pin, self.head));
        if !self.tag.is_empty() {
            out.push_str(&format!("（最新 tag `{}`）", self.tag));
        }
        out.push('\n');
        out.push_str(&format!("- 新增提交：{} 条\n", self.ahead));
        out.push_str(&format!(
            "- 命中 watch：协议 {} / 常量 {} / 文档 {} / 测试 {}\n",
            self.count("contract"),
            self.count("constant"),
            self.count("docs"),
            self.count("test")
        ));
        if !self.log_lines.is_empty() {
            out.push_str("\n<details><summary>提交列表</summary>\n\n```\n");
            for l in &self.log_lines {
                out.push_str(l);
                out.push('\n');
            }
            out.push_str("```\n\n</details>\n");
        }
        if !self.files.is_empty() {
            out.push_str("\n| 分类 | 文件 | 增删 |\n| --- | --- | --- |\n");
            for (kind, add, del, path) in &self.files {
                out.push_str(&format!("| {} | `{}` | +{} / -{} |\n", kind, path, add, del));
            }
        }
        out
    }
}

/// 上游漂移检查：`gw-cli upstream-check [--dir <dir>] [--pins <PINS.json>] [--fetch] [--md <path>]`
///
/// 输出按「协议 / 常量 / 文档 / 测试」分类，并给出结论：
/// - **建议移植**：命中 contract 类文件，需要按契约改动我们的实现；
/// - **常量核查**：只有常量/清单变化，对表即可；
/// - **仅文档参考**：只剩文档与测试，可以先不动；
/// - **无需移植**：watch_paths 完全没有变化，直接更新 PINS 的 commit 即可。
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
    let want_md = std::env::args().any(|a| a == "--md");

    let map = v
        .get("upstreams")
        .and_then(|x| x.as_object())
        .ok_or_else(|| anyhow::anyhow!("PINS.json 缺少 upstreams 对象"))?;

    println!("上游基线文件: {} (updated_at: {})", pins_path.display(), v["updated_at"].as_str().unwrap_or("-"));
    println!("上游克隆目录: {}", up_dir.display());
    println!();

    let mut drifts: Vec<Drift> = Vec::new();
    let mut missing: Vec<(String, String)> = Vec::new();

    for (name, info) in map {
        let local_name = if name == "trae_work_assistant" { "TraeWorkAssistant" } else { name.as_str() };
        let repo_dir = up_dir.join(local_name);
        let repo = info["repo"].as_str().unwrap_or("").to_string();
        let pin = info["commit"].as_str().unwrap_or("").trim().to_string();
        let branch = info["branch"].as_str().unwrap_or("main");
        let watch: Vec<&str> = info["watch_paths"]
            .as_array()
            .map(|arr| arr.iter().filter_map(|s| s.as_str()).collect())
            .unwrap_or_default();

        println!("== {name} (pin={pin}, branch={branch}) ==");
        if !repo_dir.join(".git").exists() {
            println!("  [未克隆] 可执行: git clone --depth=50 {repo} \"{}\"", repo_dir.display());
            missing.push((name.clone(), repo.clone()));
            continue;
        }
        if do_fetch {
            let _ = git(&repo_dir, &["fetch", "--quiet", "origin", branch, "--depth=100"]);
        }
        // `--fetch` 时以远端分支为准，否则本地 HEAD 会永远等于 pin（浅克隆不跟手），
        // 报告里写「pin → HEAD」就会误导成「没有漂移」。
        let refname = if do_fetch { format!("origin/{branch}") } else { "HEAD".to_string() };
        let head = git(&repo_dir, &["rev-parse", "--short", &refname]).unwrap_or_default();
        let head = head.trim().to_string();
        println!("  HEAD={head}");
        if head.is_empty() {
            continue;
        }

        let mut d = Drift {
            name: name.clone(),
            repo: repo.clone(),
            pin: pin.clone(),
            head: head.clone(),
            ..Default::default()
        };
        d.tag = git(&repo_dir, &["describe", "--tags", "--abbrev=0", &refname])
            .map(|s| s.trim().to_string())
            .unwrap_or_default();

        if pin.is_empty() || git(&repo_dir, &["rev-parse", "--verify", &format!("{pin}^{{commit}}")]).is_none() {
            println!("  ⚠ 基线 commit `{pin}` 不在本地仓库（浅克隆？），跳过 diff；可 `--fetch --dir` 重跑或手加 depth。");
            drifts.push(d);
            continue;
        }

        let range = if do_fetch { format!("{pin}..origin/{branch}") } else { format!("{pin}..HEAD") };
        let ahead = git(&repo_dir, &["rev-list", "--count", &range])
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(0);
        d.ahead = ahead;
        d.log_lines = git(&repo_dir, &["log", "--oneline", "-n", "20", &range])
            .map(|s| s.lines().filter(|l| !l.trim().is_empty()).map(|l| l.to_string()).collect())
            .unwrap_or_default();

        if ahead == 0 {
            println!("  无新增上游提交。");
            drifts.push(d);
            continue;
        }
        println!("  新提交 {ahead} 条：");
        for c in d.log_lines.iter().take(8) {
            println!("    {c}");
        }
        if d.log_lines.len() > 8 {
            println!("    …… 余下见 --md 报告");
        }

        if !watch.is_empty() {
            let mut cmd = std::process::Command::new("git");
            cmd.arg("-C").arg(&repo_dir).args(["diff", "--numstat", &range, "--"]);
            for w in &watch {
                cmd.arg(w);
            }
            let out = cmd.output()?;
            let txt = String::from_utf8_lossy(&out.stdout);
            for line in txt.lines() {
                let mut it = line.splitn(3, '\t');
                let (a, b, path) = match (it.next(), it.next(), it.next()) {
                    (Some(a), Some(b), Some(p)) => (a, b, p),
                    _ => continue,
                };
                let add = a.parse::<u64>().unwrap_or(0);
                let del = b.parse::<u64>().unwrap_or(0);
                d.files.push((classify_path(path), add, del, path.to_string()));
            }
            d.files.sort_by(|x, y| {
                let rank = |k: &str| match k {
                    "contract" => 0,
                    "constant" => 1,
                    "docs" => 2,
                    _ => 3,
                };
                rank(x.0)
                    .cmp(&rank(y.0))
                    .then_with(|| (y.1 + y.2).cmp(&(x.1 + x.2)))
                    .then_with(|| x.3.cmp(&y.3))
            });
            if d.files.is_empty() {
                println!("  watch_paths 无变更 → 无需移植，直接更新 PINS 的 commit 即可。");
            } else {
                println!(
                    "  命中：协议 {} / 常量 {} / 文档 {} / 测试 {} → **{}**",
                    d.count("contract"),
                    d.count("constant"),
                    d.count("docs"),
                    d.count("test"),
                    d.verdict()
                );
                for (kind, add, del, path) in d.files.iter().take(12) {
                    println!("    [{kind}] {path} +{add}/-{del}");
                }
                if d.files.len() > 12 {
                    println!("    …… 余下 {} 个文件见 --md 报告", d.files.len() - 12);
                }
            }
        }
        println!();
        drifts.push(d);
    }

    println!("=== 汇总 ===");
    for d in &drifts {
        println!("  {:<22} {}  (ahead {})", d.name, d.verdict(), d.ahead);
    }
    for (n, r) in &missing {
        println!("  {n:<22} 未克隆：git clone --depth=50 {r}");
    }

    if want_md {
        // `--md 路径` 才算自定义输出；单独 `--md`（后面紧跟别的选项）走默认文件名
        let md_path = arg("md")
            .filter(|s| !s.starts_with('-'))
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let day = chrono_like_now().chars().take(10).collect::<String>();
                PathBuf::from("upstream/notes").join(format!("drift-{day}.md"))
            });
        if let Some(parent) = md_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut md = String::new();
        md.push_str(&format!(
            "# 上游漂移报告\n\n- 生成时间：{}\n- 基线文件：`{}`（updated_at {}）\n- 受检仓库：{} 个\n\n> 由 `gw-cli upstream-check --md` 生成。**建议移植**=命中协议实现，需按契约改我们的代码；**常量核查**=只需对表；**仅文档参考**=可以先不动；**无需移植**=watch 无变化，直接前进 PINS 的 commit。\n",
            chrono_like_now(),
            pins_path.display(),
            v["updated_at"].as_str().unwrap_or("-"),
            drifts.len()
        ));
        for d in &drifts {
            md.push_str(&d.render());
        }
        for (n, r) in &missing {
            md.push_str(&format!("\n## {n}\n\n未克隆，可执行 `git clone --depth=50 {r}` 后重跑。\n"));
        }
        gw_runtime::registry::atomic_write(&md_path, md.as_bytes())?;
        println!("\n报告已写入: {}", md_path.display());
    }
    Ok(())
}

/// 不引入 chrono 依赖：用系统时间粗略格式化成本地日期时间字符串。
fn chrono_like_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // UTC 时间，够用；报告只需要一个可读时间戳
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // 1970-01-01 起算的民用历换算
    let mut y = 1970i64;
    let mut d_left = days as i64;
    loop {
        let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        let yd = if leap { 366 } else { 365 };
        if d_left < yd {
            break;
        }
        d_left -= yd;
        y += 1;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let months = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut m = 0usize;
    while m < 12 && d_left >= months[m] as i64 {
        d_left -= months[m] as i64;
        m += 1;
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
        y,
        m + 1,
        d_left + 1,
        h,
        mi,
        s
    )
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
