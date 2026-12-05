//! 命令行入口：`gw-cli serve` 起网关，`gw-cli check` 校验配置。

use std::path::PathBuf;
#[cfg(feature = "memprof")]
use std::sync::Arc;

use gw_api::{App, AppConfig};

#[cfg(feature = "memprof")]
use gw_runtime::memprof;

#[cfg(feature = "memprof")]
#[global_allocator]
static ALLOC: memprof::Count = memprof::Count;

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

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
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
