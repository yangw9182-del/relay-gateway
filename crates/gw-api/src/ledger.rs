//! M1: 统一异步 SQLite 用量账本 + `models.dev` 离线定价库与汇率换算（关闭时 0 连接 / 0 内存 / 0 后台协程）。
//!
//! - 定价来源：内置精简目录 → 叠加 `models_dev_api.json[.gz]`（`models.dev` 的 `api.json` 离线快照）
//!   → 叠加用户在 `ledger_config.json` 里写的 `custom_prices`（优先级最高）。
//! - 写入：单条后台协程 + 微批事务（≤64 行 / ≤200ms 一批），关闭时发送端直接置 `None`，热路径零开销。
//! - 记录：12 个基础列 + 一个 `extra` JSON 列（保存 req_model / real_model / 客户端键 / 代理 / 尝试次数 /
//!   错误类型 / 是否流式 / 是否主力 / 上游状态码 / 是否对冲胜出等请求级字段）。老库自动 `ALTER TABLE` 补列。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::{Datelike, Utc};
use parking_lot::{Mutex, RwLock};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelPriceEntry {
    pub id: String,
    pub provider: String,
    pub context_window: u64,
    pub input_per_1m: f64,
    pub output_per_1m: f64,
    pub cache_read_per_1m: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LedgerConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_fx")]
    pub usd_cny_rate: f64,
    #[serde(default)]
    pub custom_prices: HashMap<String, ModelPriceEntry>,
    /// 离线模型目录文件名（默认 `models_dev_api.json.gz`，也可指向未压缩的 `.json`）
    #[serde(default)]
    pub catalog_file: Option<String>,
}

fn default_fx() -> f64 {
    7.25
}

/// v0.2.510：把 SQLite 聚合结果里的 NaN / ±Inf 归零，避免 `json!` 序列化成 `null`
/// 让前端面板整块失效（与 callhist 的 finite_or_zero 同口径）。
fn finite_or_zero(v: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// v0.2.524：美元→人民币换算（成本 × 汇率），结果非有限（外部手改 ledger_config.json
/// 写入超大汇率 / NaN，或极大成本相乘溢出）时归零，保证 JSON 字段恒为有限数字。
fn cny_of(cost: f64, fx: f64) -> f64 {
    finite_or_zero(finite_or_zero(cost) * finite_or_zero(fx))
}

/// v0.2.582：单次请求美元成本 `(prompt*in + comp*out + cached*cache_read) / 1e6`。
/// 常规有限单价与旧内联式逐位一致；任一输入 NaN/±Inf 或相乘/相加/相除溢出非有限，
/// 经 `finite_or_zero` 归 0.0（不产出 NaN/Inf，JSON 恒为有限数字）。
fn v582_price_usd(prompt: u64, comp: u64, cached: u64, p: &ModelPriceEntry) -> f64 {
    finite_or_zero(
        (prompt as f64 * p.input_per_1m
            + comp as f64 * p.output_per_1m
            + cached as f64 * p.cache_read_per_1m)
            / 1_000_000.0,
    )
}

/// v0.2.524：汇率归一（读取配置时防御性处理：非有限或非正汇率回落缺省 7.25；
/// 正常有限正汇率原样返回）。
fn norm_fx(rate: f64) -> f64 {
    if rate.is_finite() && rate > 0.0 {
        rate
    } else {
        default_fx()
    }
}

/// v0.2.510：成功率百分比（0–100，保留 1 位小数），分母为 0 返回 0。
fn ok_pct_of(ok: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        ((ok as f64) * 1000.0 / (total as f64)).round() / 10.0
    }
}

impl Default for LedgerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            usd_cny_rate: default_fx(),
            custom_prices: HashMap::new(),
            catalog_file: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UsageEntry {
    pub ts: u64,
    pub provider: String,
    pub account: String,
    pub model: String,
    pub protocol: String,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cached_tokens: u64,
    pub ttft_ms: u64,
    pub total_ms: u64,
    pub ok: bool,
    pub cost_usd: f64,
    /// 请求级扩展字段（`req_model` / `real_model` / `client_key` / `proxy` / `attempt` /
    /// `err_kind` / `stream` / `is_primary` / `status` / `hedge_winner` 等），落成 JSON 存进 `extra` 列。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<Value>,
}


pub struct LedgerStore {
    cfg_dir: PathBuf,
    enabled: AtomicBool,
    cfg: RwLock<LedgerConfig>,
    pricing: RwLock<Option<HashMap<String, ModelPriceEntry>>>,
    tx: Mutex<Option<mpsc::Sender<UsageEntry>>>,
}

fn builtin_pricing_catalog() -> HashMap<String, ModelPriceEntry> {
    let entries = [
        ("gpt-4o", "openai", 128_000, 2.50, 10.00, 1.25),
        ("gpt-4o-mini", "openai", 128_000, 0.15, 0.60, 0.075),
        ("gpt-4.1", "openai", 1_047_576, 2.00, 8.00, 0.50),
        ("gpt-5", "openai", 400_000, 1.25, 10.00, 0.125),
        ("gpt-5.4", "openai", 400_000, 2.50, 15.00, 0.25),
        ("o4-mini", "openai", 200_000, 1.10, 4.40, 0.275),
        ("claude-sonnet-4-6", "anthropic", 200_000, 3.00, 15.00, 0.30),
        ("claude-opus-4-6", "anthropic", 200_000, 15.00, 75.00, 1.50),
        ("claude-haiku-4-5-20251001", "anthropic", 200_000, 0.80, 4.00, 0.08),
        ("gemini-2.5-pro", "google", 1_048_576, 1.25, 10.00, 0.31),
        ("gemini-2.5-flash", "google", 1_048_576, 0.15, 0.60, 0.0375),
        ("deepseek-chat", "deepseek", 128_000, 0.27, 1.10, 0.07),
        ("deepseek-r1", "deepseek", 128_000, 0.55, 2.19, 0.14),
        ("glm-4.7", "zhipu", 200_000, 0.50, 2.00, 0.10),
        ("qwen4-max", "qwen", 200_000, 0.80, 3.20, 0.20),
    ];
    entries
        .into_iter()
        .map(|(id, p, ctx, i, o, c)| {
            (
                id.to_string(),
                ModelPriceEntry {
                    id: id.into(),
                    provider: p.into(),
                    context_window: ctx,
                    input_per_1m: i,
                    output_per_1m: o,
                    cache_read_per_1m: c,
                },
            )
        })
        .collect()
}

fn init_db(db_path: &Path) -> Result<Connection, String> {
    let conn = Connection::open(db_path).map_err(|e| format!("打开 usage_ledger.db 失败: {e}"))?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         CREATE TABLE IF NOT EXISTS usage_ledger (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             ts INTEGER NOT NULL,
             provider TEXT NOT NULL,
             account TEXT NOT NULL,
             model TEXT NOT NULL,
             protocol TEXT NOT NULL,
             prompt_tokens INTEGER NOT NULL,
             completion_tokens INTEGER NOT NULL,
             cached_tokens INTEGER NOT NULL,
             ttft_ms INTEGER NOT NULL,
             total_ms INTEGER NOT NULL,
             ok INTEGER NOT NULL,
             cost_usd REAL NOT NULL,
             extra TEXT
         );
         CREATE INDEX IF NOT EXISTS idx_ledger_ts ON usage_ledger(ts DESC);",
    )
    .map_err(|e| format!("初始化 usage_ledger 表失败: {e}"))?;
    // 老库（12 列）平滑升级：缺 extra 列就补一列，历史行保留 NULL。
    let has_extra = conn
        .prepare("PRAGMA table_info(usage_ledger)")
        .ok()
        .and_then(|mut s| {
            s.query_map([], |r| r.get::<_, String>(1))
                .ok()
                .map(|rows| rows.flatten().any(|c| c == "extra"))
        })
        .unwrap_or(false);
    if !has_extra {
        let _ = conn.execute("ALTER TABLE usage_ledger ADD COLUMN extra TEXT", []);
    }
    Ok(conn)
}

/// 解析 `models.dev` 的 `api.json` 结构：`{ provider: { models: { id: { cost: {input,output,cache_read}, limit:{context} } } } }`。
/// 宽容处理缺字段，价格缺失（0）的模型也会进目录（成本记为 0，不做无意义估算）。
fn parse_models_dev_catalog(raw: &str) -> HashMap<String, ModelPriceEntry> {
    let mut out: HashMap<String, ModelPriceEntry> = HashMap::new();
    let Ok(root) = serde_json::from_str::<Value>(raw) else {
        return out;
    };
    let Some(providers) = root.as_object() else {
        return out;
    };
    for (provider_id, provider) in providers {
        let Some(models) = provider.get("models").and_then(Value::as_object) else {
            continue;
        };
        for (model_id, m) in models {
            // v0.2.563：模型 id 首尾空白与大小写归一；旧写法只看原始 key，`gpt-4o` 与
            // ` GPT-4O ` 会落成两条目录项，查找 `gpt-4o` 时偶然命中哪条取决于上游顺序。
            // 无空白的正常 id 结果与旧写法逐字节一致。
            let model_key = model_id.trim().to_ascii_lowercase();
            if model_key.is_empty() {
                continue;
            }
            // v0.2.529：负数 / 非有限价格归 0（当作缺失），避免「负定价」被计入成本
            // 甚至产出负费用；正常正价格与原缺字段行为不变。
            let num = |v: Option<&Value>| {
                v.and_then(Value::as_f64)
                    .filter(|x| x.is_finite() && *x > 0.0)
                    .unwrap_or(0.0)
            };
            let cost = m.get("cost");
            let input = num(cost.and_then(|c| c.get("input")));
            let output = num(cost.and_then(|c| c.get("output")));
            let cache = num(cost.and_then(|c| c.get("cache_read")));
            if input <= 0.0 && output <= 0.0 {
                continue;
            }
            let ctx = m
                .pointer("/limit/context")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let provider_name = provider
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(provider_id)
                .to_string();
            out.insert(
                model_key,
                ModelPriceEntry {
                    id: model_id.trim().to_string(),
                    provider: provider_name,
                    context_window: ctx,
                    input_per_1m: input,
                    output_per_1m: output,
                    cache_read_per_1m: cache,
                },
            );
        }
    }
    out
}

/// 内置的 `models.dev` 离线快照（gzip，约 700KB），随二进制编译进来，
/// 保证开箱即有上万条定价；用户放在配置目录的同名文件会覆盖它。
static EMBEDDED_CATALOG_GZ: &[u8] = include_bytes!("../../../models_dev_api.json.gz");

fn gunzip_to_string(bytes: &[u8]) -> Option<String> {
    use std::io::Read;
    let mut d = flate2::read::GzDecoder::new(bytes);
    let mut s = String::new();
    d.read_to_string(&mut s).ok().map(|_| s)
}

/// 读离线目录文件（支持 `.gz` 与明文 `.json`），失败返回空表（回退内置目录）。
fn read_catalog_file(path: &Path) -> HashMap<String, ModelPriceEntry> {
    let Ok(bytes) = std::fs::read(path) else {
        return HashMap::new();
    };
    let is_gz = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("gz"))
        .unwrap_or(false)
        || bytes.starts_with(&[0x1f, 0x8b]);
    let raw = if is_gz {
        match gunzip_to_string(&bytes) {
            Some(s) => s,
            None => return HashMap::new(),
        }
    } else {
        match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(_) => return HashMap::new(),
        }
    };
    parse_models_dev_catalog(&raw)
}

/// v0.2.551：离线目录路径归一。
///
/// `ledger_config.json` 手改后 `catalog_file` 可能带首尾空白、为空、带 `..` 的穿越段
/// 或是绝对路径；旧版直接 `cfg_dir.join(&file)` 会被绝对路径/`..` 跳出配置目录。
/// 合法情况（单个文件名或纯相对子路径）拼接行为与原实现逐位一致。
fn catalog_path(cfg_dir: &Path, catalog_file: Option<&str>) -> PathBuf {
    const DEFAULT_FILE: &str = "models_dev_api.json.gz";
    let Some(raw) = catalog_file.map(str::trim).filter(|s| !s.is_empty()) else {
        return cfg_dir.join(DEFAULT_FILE);
    };
    let p = Path::new(raw);
    // 跨平台判定：Linux 上 `C:\...` 只是普通相对路径，因此显式识别盘符与前导斜杠。
    let bytes = raw.as_bytes();
    let has_windows_prefix = bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':';
    let escapes = p.is_absolute()
        || has_windows_prefix
        || p.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        });
    if escapes {
        return cfg_dir.join(DEFAULT_FILE);
    }
    cfg_dir.join(p)
}

/// 定价目录装配：内置 → 离线 `models.dev` 快照 → 用户自定义（后者覆盖前者）。
fn build_catalog(cfg_dir: &Path, cfg: &LedgerConfig) -> HashMap<String, ModelPriceEntry> {
    let mut map = builtin_pricing_catalog();
    // 第二层：编译期内嵌的 models.dev 快照（gzip），无需用户准备任何文件
    if let Some(raw) = gunzip_to_string(EMBEDDED_CATALOG_GZ) {
        for (k, v) in parse_models_dev_catalog(&raw) {
            map.insert(k, v);
        }
    }
    let path = catalog_path(cfg_dir, cfg.catalog_file.as_deref());
    if path.is_file() {
        for (k, v) in read_catalog_file(&path) {
            map.insert(k, v);
        }
    }
    for (k, v) in &cfg.custom_prices {
        map.insert(k.to_ascii_lowercase(), v.clone());
    }
    map
}


impl LedgerStore {
    pub fn open_lazy(cfg_dir: &Path) -> Arc<Self> {
        let cfg_path = cfg_dir.join("ledger_config.json");
        let cfg: LedgerConfig = match std::fs::read_to_string(&cfg_path) {
            Ok(raw) if raw.trim().is_empty() => LedgerConfig::default(),
            Ok(raw) => match serde_json::from_str(&raw) {
                Ok(c) => c,
                Err(e) => {
                    // 解析失败按默认（关闭）启动，但先留证：否则 `set_enabled` 一落盘
                    // 就把用户的汇率 / 预算等设置整份覆盖掉。
                    let _ = gw_runtime::registry::stash_corrupt(&cfg_path, raw.as_bytes());
                    eprintln!("[ledger] ledger_config.json 解析失败，按默认（关闭）启动: {e}");
                    LedgerConfig::default()
                }
            },
            Err(_) => LedgerConfig::default(),
        };
        let on = cfg.enabled;
        let pricing = if on { Some(build_catalog(cfg_dir, &cfg)) } else { None };
        let store = Arc::new(Self {
            cfg_dir: cfg_dir.to_path_buf(),
            enabled: AtomicBool::new(on),
            cfg: RwLock::new(cfg),
            pricing: RwLock::new(pricing),
            tx: Mutex::new(None),
        });
        if on {
            store.ensure_writer();
        }
        store
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn config(&self) -> LedgerConfig {
        self.cfg.read().clone()
    }

    pub fn set_enabled(&self, on: bool, usd_cny: Option<f64>) -> Result<(), String> {
        let snapshot;
        {
            let mut c = self.cfg.write();
            c.enabled = on;
            // v0.2.517：仅接受有限正数汇率（NaN / +Inf 旧版会通过 `> 0.0` 判定，
            // 导致 cost_cny / usd_cny_rate 序列化成 null，污染整个账本响应）。
            if let Some(rate) = usd_cny.filter(|r| r.is_finite() && *r > 0.0) {
                c.usd_cny_rate = rate;
            }
            let p = self.cfg_dir.join("ledger_config.json");
            if !on
                && c.custom_prices.is_empty()
                && c.catalog_file.is_none()
                && (c.usd_cny_rate - default_fx()).abs() < 1e-6
            {
                let _ = std::fs::remove_file(&p);
            } else {
                // 序列化失败会写出空文件 → 下次启动账本配置全丢，必须显式上抛。
                let txt = serde_json::to_string_pretty(&*c)
                    .map_err(|e| format!("序列化 ledger_config.json 失败: {e}"))?;
                gw_runtime::registry::atomic_write(&p, txt.as_bytes())
                    .map_err(|e| format!("写入 ledger_config.json 失败: {e}"))?;
            }
            snapshot = c.clone();
        }
        self.enabled.store(on, Ordering::Release);
        if on {
            if self.pricing.read().is_none() {
                *self.pricing.write() = Some(build_catalog(&self.cfg_dir, &snapshot));
            }
            self.ensure_writer();
        } else {
            // 关闭：断开批写协程，回收定价表，回到零内存
            *self.tx.lock() = None;
            *self.pricing.write() = None;
        }
        Ok(())
    }

    /// 重建定价目录（改了离线目录文件或自定义价格后调用）。
    pub fn reload_catalog(&self) -> Result<(), String> {
        if !self.is_enabled() {
            return Ok(());
        }
        let snapshot = self.cfg.read().clone();
        *self.pricing.write() = Some(build_catalog(&self.cfg_dir, &snapshot));
        Ok(())
    }

    /// 从 `models.dev` 拉取最新 `api.json`，压缩存为 `<配置目录>/models_dev_api.json.gz`。
    /// 只有用户显式点「更新目录」时才会联网，平时零网络零常驻。
    pub async fn update_catalog_from_network(&self) -> Result<usize, String> {
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(|e| format!("构建 HTTP 客户端失败: {e}"))?;
        let resp = client
            .get("https://models.dev/api.json")
            .header("user-agent", "relay-gateway-catalog/1.0")
            .send()
            .await
            .map_err(|e| format!("拉取 models.dev 失败: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("models.dev 返回 {}", resp.status().as_u16()));
        }
        let raw = resp
            .text()
            .await
            .map_err(|e| format!("读取 models.dev 响应失败: {e}"))?;
        let parsed = parse_models_dev_catalog(&raw);
        if parsed.is_empty() {
            return Err("models.dev 文档中没有可用定价条目".to_string());
        }
        // 压缩落盘，原子替换
        let target = self.cfg_dir.join("models_dev_api.json.gz");
        let tmp = self.cfg_dir.join("models_dev_api.json.gz.tmp");
        {
            use flate2::write::GzEncoder;
            use std::io::Write;
            let file = std::fs::File::create(&tmp).map_err(|e| format!("写入临时文件失败: {e}"))?;
            let mut enc = GzEncoder::new(file, flate2::Compression::best());
            enc.write_all(raw.as_bytes())
                .map_err(|e| format!("压缩写入失败: {e}"))?;
            enc.finish().map_err(|e| format!("压缩收尾失败: {e}"))?;
        }
        // Windows 上 rename 到已存在的目标会失败（旧版直接报错，导致第二次
        // 拉取定价目录永远失败）；与 `registry::atomic_write` 同一处理：
        // 先删目标再重命名。
        match std::fs::rename(&tmp, &target) {
            Ok(()) => {}
            Err(_) => {
                let _ = std::fs::remove_file(&target);
                std::fs::rename(&tmp, &target).map_err(|e| format!("替换目录文件失败: {e}"))?;
            }
        }
        if self.is_enabled() {
            let snapshot = self.cfg.read().clone();
            *self.pricing.write() = Some(build_catalog(&self.cfg_dir, &snapshot));
        }
        Ok(parsed.len())
    }

    /// 当前生效的定价条目数（未启用时返回内嵌目录的条目数，仅用于面板展示）
    pub fn pricing_count(&self) -> usize {
        if let Some(m) = self.pricing.read().as_ref() {
            return m.len();
        }
        static EMBEDDED_COUNT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        *EMBEDDED_COUNT.get_or_init(|| {
            gunzip_to_string(EMBEDDED_CATALOG_GZ)
                .map(|raw| builtin_pricing_catalog().len().max(parse_models_dev_catalog(&raw).len()))
                .unwrap_or_else(|| builtin_pricing_catalog().len())
        })
    }

    fn ensure_writer(&self) {
        let mut guard = self.tx.lock();
        if guard.is_some() {
            return;
        }
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let (tx, mut rx) = mpsc::channel::<UsageEntry>(1024);
        let db_path = self.cfg_dir.join("usage_ledger.db");
        *guard = Some(tx);
        handle.spawn(async move {
            let mut conn_opt: Option<Connection> = None;
            // 微批：最多攒 64 行或 200ms，一次事务提交，避免逐行 fsync。
            const BATCH: usize = 64;
            const FLUSH: Duration = Duration::from_millis(200);
            let mut buf: Vec<UsageEntry> = Vec::with_capacity(BATCH);
            loop {
                let Some(first) = rx.recv().await else { break };
                buf.push(first);
                let deadline = tokio::time::Instant::now() + FLUSH;
                while buf.len() < BATCH {
                    match tokio::time::timeout_at(deadline, rx.recv()).await {
                        Ok(Some(row)) => buf.push(row),
                        Ok(None) => break,
                        Err(_) => break,
                    }
                }
                if conn_opt.is_none() {
                    conn_opt = init_db(&db_path).ok();
                }
                let Some(c) = conn_opt.as_ref() else {
                    buf.clear();
                    continue;
                };
                let _ = c.execute_batch("BEGIN IMMEDIATE");
                {
                    let mut stmt = match c.prepare_cached(
                        "INSERT INTO usage_ledger (ts,provider,account,model,protocol,prompt_tokens,completion_tokens,cached_tokens,ttft_ms,total_ms,ok,cost_usd,extra) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
                    ) {
                        Ok(s) => s,
                        Err(_) => {
                            let _ = c.execute_batch("ROLLBACK");
                            buf.clear();
                            continue;
                        }
                    };
                    for row in buf.drain(..) {
                        let extra = row
                            .extra
                            .as_ref()
                            .map(|v| v.to_string())
                            .filter(|s| s != "null");
                        let _ = stmt.execute(params![
                            row.ts as i64,
                            row.provider,
                            row.account,
                            row.model,
                            row.protocol,
                            row.prompt_tokens as i64,
                            row.completion_tokens as i64,
                            row.cached_tokens as i64,
                            row.ttft_ms as i64,
                            row.total_ms as i64,
                            if row.ok { 1 } else { 0 },
                            row.cost_usd,
                            extra
                        ]);
                    }
                }
                let _ = c.execute_batch("COMMIT");
            }
        });
    }

    pub fn estimate_cost_usd(&self, model: &str, prompt: u64, comp: u64, cached: u64) -> f64 {
        let lower = model.trim().to_ascii_lowercase();
        if let Some(p) = self.cfg.read().custom_prices.get(&lower) {
            // v0.2.524：自定义单价可能被手改成 NaN/Inf 或极大值，估算结果统一归一为有限数。
            // v0.2.582：价格算式抽成 v582_price_usd（常规值逐位一致，非有限归 0）。
            return v582_price_usd(prompt, comp, cached, p);
        }
        let guard = self.pricing.read();
        if let Some(map) = guard.as_ref() {
            // 先精确匹配；再退化为「最长键包含」，避免 HashMap 迭代顺序随机导致
            // `gpt-4o-mini` 抽到 `gpt-4o` 的价格。
            let hit = map.get(&lower).or_else(|| {
                map.iter()
                    .filter(|(k, _)| lower.contains(k.as_str()))
                    .max_by_key(|(k, _)| k.len())
                    .map(|(_, v)| v)
            });
            if let Some(p) = hit {
                return v582_price_usd(prompt, comp, cached, p);
            }
        }
        0.0
    }

    /// 当月累计花费（美元），给预算告警用；未启用账本时返回 0 且不碰数据库。
    pub fn month_spend_usd(&self) -> f64 {
        if !self.is_enabled() {
            return 0.0;
        }
        let db_path = self.cfg_dir.join("usage_ledger.db");
        if !db_path.is_file() {
            return 0.0;
        }
        let Ok(conn) = Connection::open_with_flags(
            &db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
        ) else {
            return 0.0;
        };
        let start = Utc::now()
            .date_naive()
            .with_day(1)
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .map(|dt| dt.and_utc().timestamp())
            .unwrap_or(0);
        // v0.2.517：SUM(cost_usd) 若因外部写入含 Inf/NaN 可能得到非有限值，
        // 返回前统一归零，避免预算告警/JSON 出现 null。
        conn.query_row(
            "SELECT COALESCE(SUM(cost_usd),0.0) FROM usage_ledger WHERE ts >= ?1",
            params![start],
            |r| r.get::<_, f64>(0),
        )
        .map(finite_or_zero)
        .unwrap_or(0.0)
    }

    pub fn record(&self, mut entry: UsageEntry) {
        if !self.is_enabled() {
            return;
        }
        if entry.cost_usd == 0.0 && (entry.prompt_tokens > 0 || entry.completion_tokens > 0) {
            entry.cost_usd = self.estimate_cost_usd(
                &entry.model,
                entry.prompt_tokens,
                entry.completion_tokens,
                entry.cached_tokens,
            );
        }
        // v0.2.517：自定义价格/估算异常可能产生 NaN/Inf（旧版 `== 0.0` 判定漏掉 NaN），
        // 落库前统一归零，保证 overview/by_model/recent 的 finite_or_zero 口径一致。
        if !entry.cost_usd.is_finite() || entry.cost_usd < 0.0 {
            entry.cost_usd = 0.0;
        }
        if entry.ts == 0 {
            entry.ts = Utc::now().timestamp() as u64;
        }
        if let Some(tx) = self.tx.lock().as_ref() {
            let _ = tx.try_send(entry);
        }
    }

    /// v0.2.512：`/api/usage/ledger` 的 `recent` 明细分页上限（与 `query_analytics_paged` 内部 clamp 对齐）。
    pub const RECENT_MAX_LIMIT: usize = 500;

    pub fn query_analytics(&self) -> Result<Value, String> {
        self.query_analytics_paged(50, 0)
    }

    /// v0.2.512：加性支持 `recent` 明细分页（`limit` 钳到 `[1, 500]`，`offset` 饱和到 `i64::MAX`）。
    /// `limit=50, offset=0` 时与旧 `query_analytics` 输出逐字段一致（旧调用方语义不变）。
    pub fn query_analytics_paged(&self, limit: usize, offset: usize) -> Result<Value, String> {
        let recent_limit = limit.clamp(1, Self::RECENT_MAX_LIMIT);
        // v0.2.660：offset 夹紧改走纯函数 v660_paged_offset（逐值一致）。
        let recent_offset = v660_paged_offset(offset);
        let db_path = self.cfg_dir.join("usage_ledger.db");
        // v0.2.524：配置从手改 JSON 读入时可能带 NaN/Inf/非正汇率，先归一再参与换算/回显。
        let fx = norm_fx(self.cfg.read().usd_cny_rate);
        if !db_path.is_file() {
            let mut pricing: Vec<ModelPriceEntry> = self
                .pricing
                .read()
                .as_ref()
                .map(|m| m.values().cloned().collect::<Vec<_>>())
                .unwrap_or_else(|| builtin_pricing_catalog().into_values().collect());
            pricing.sort_by(|a, b| a.id.cmp(&b.id));
            let pricing_total = pricing.len();
            pricing.truncate(200);
            return Ok(json!({
                "enabled": self.is_enabled(),
                "usd_cny_rate": fx,
                "overview": { "requests": 0, "ok_rate": 1.0, "ok_pct": 0.0, "ok_count": 0, "fail": 0, "fail_pct": 0.0, "prompt_tokens": 0, "completion_tokens": 0, "cost_usd": 0.0, "cost_cny": 0.0, "avg_ttft_ms": 0 },
                "by_model": [],
                "by_provider": [],
                "recent": [],
                // v0.2.515：加性分页元信息（空库时与有库分支同一字段形状）。
                "recent_total": 0,
                "offset": recent_offset,
                "limit": recent_limit,
                "has_more": false,
                "pricing": pricing,
                "pricing_total": pricing_total,
            }));
        }
        let conn = init_db(&db_path)?;
        let overview = conn
            .query_row(
                "SELECT COUNT(*), COALESCE(SUM(ok),0), COALESCE(SUM(prompt_tokens),0), COALESCE(SUM(completion_tokens),0), COALESCE(SUM(cost_usd),0.0), COALESCE(AVG(ttft_ms),0.0) FROM usage_ledger",
                [],
                |r| {
                    let total: i64 = r.get(0)?;
                    let oks: i64 = r.get(1)?;
                    let pt: i64 = r.get(2)?;
                    let ct: i64 = r.get(3)?;
                    let cost: f64 = r.get(4)?;
                    let ttft: f64 = r.get(5)?;
                    // v0.2.510：旧库/外部注入可能出现 ok > total 或负数，先夹到 [0, total]；
                    // 新字段 ok_pct / ok_count / fail / fail_pct 与旧 ok_rate 并存（旧字段原样保留）。
                    let total_u = total.max(0) as u64;
                    let ok_u = (oks.max(0) as u64).min(total_u);
                    let fail_u = total_u.saturating_sub(ok_u);
                    let cost = finite_or_zero(cost);
                    Ok(json!({
                        "requests": total,
                        // v0.2.516：异常库 ok>total / 负数时旧 ok_rate 也按 clamp 后的口径算，
                        // 不再出现 >1 的成功率；正常数据（0<=oks<=total）逐位不变。
                        "ok_rate": if total_u > 0 { ok_u as f64 / total_u as f64 } else { 1.0 },
                        "ok_pct": ok_pct_of(ok_u, total_u),
                        "ok_count": ok_u,
                        "fail": fail_u,
                        "fail_pct": ok_pct_of(fail_u, total_u),
                        "prompt_tokens": pt,
                        "completion_tokens": ct,
                        "cost_usd": cost,
                        // v0.2.524：极大成本 × 汇率溢出成 +Inf 时归零，不再序列化成 null。
                        "cost_cny": cny_of(cost, fx),
                        "avg_ttft_ms": finite_or_zero(ttft).round() as i64,
                    }))
                },
            )
            .unwrap_or_else(|_| json!({}));

        let mut stmt_m = conn
            // v0.2.512：并列时按 model 升序做二级键，保证排序确定性（仅加二级键，非并列顺序不变）。
            .prepare("SELECT model, COUNT(*), SUM(prompt_tokens), SUM(completion_tokens), SUM(cost_usd), AVG(total_ms) FROM usage_ledger GROUP BY model ORDER BY SUM(cost_usd) DESC, model ASC LIMIT 40")
            .map_err(|e| e.to_string())?;
        let by_model: Vec<Value> = stmt_m
            .query_map([], |r| {
                // v0.2.510：SQLite 聚合异常值（±Inf / NaN）归零，避免输出 null。
                let cost = finite_or_zero(r.get::<_, f64>(4)?);
                Ok(json!({
                    "model": r.get::<_, String>(0)?,
                    "requests": r.get::<_, i64>(1)?,
                    "prompt_tokens": r.get::<_, i64>(2)?,
                    "completion_tokens": r.get::<_, i64>(3)?,
                    "cost_usd": cost,
                    "cost_cny": cny_of(cost, fx),
                    "avg_ms": finite_or_zero(r.get::<_, f64>(5)?).round() as i64,
                }))
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();

        let mut stmt_p = conn
            // v0.2.512：并列时按 provider 升序做二级键，保证排序确定性。
            .prepare("SELECT provider, COUNT(*), SUM(ok), SUM(cost_usd), AVG(total_ms) FROM usage_ledger GROUP BY provider ORDER BY COUNT(*) DESC, provider ASC LIMIT 40")
            .map_err(|e| e.to_string())?;
        let by_provider: Vec<Value> = stmt_p
            .query_map([], |r| {
                let req = r.get::<_, i64>(1)?;
                let ok_raw = r.get::<_, i64>(2)?;
                let req_u = req.max(0) as u64;
                let ok_u = (ok_raw.max(0) as u64).min(req_u);
                let cost = finite_or_zero(r.get::<_, f64>(3)?);
                Ok(json!({
                    "provider": r.get::<_, String>(0)?,
                    "requests": req,
                    "ok_count": ok_raw,
                    // v0.2.510 仅新增：按 provider 的成功率百分比（0–100，1 位小数）与失败数。
                    "success_pct": ok_pct_of(ok_u, req_u),
                    "fail": req_u.saturating_sub(ok_u),
                    "cost_usd": cost,
                    "cost_cny": cny_of(cost, fx),
                    "avg_ms": finite_or_zero(r.get::<_, f64>(4)?).round() as i64,
                }))
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();

        // v0.2.515：recent 明细总行数（分页元信息，独立于 overview.requests 的旧口径）。
        let recent_total: u64 = conn
            .query_row("SELECT COUNT(*) FROM usage_ledger", [], |r| r.get::<_, i64>(0))
            .map(|n| n.max(0) as u64)
            .unwrap_or(0);

        // v0.2.512：LIMIT/OFFSET 来自已钳制的 usize，拼接进 SQL 安全（非用户原串）。
        let mut stmt_r = conn
            .prepare(&format!(
                "SELECT ts,provider,account,model,protocol,prompt_tokens,completion_tokens,ttft_ms,total_ms,ok,cost_usd,extra,cached_tokens FROM usage_ledger ORDER BY id DESC LIMIT {recent_limit} OFFSET {recent_offset}"
            ))
            .map_err(|e| e.to_string())?;
        let recent: Vec<Value> = stmt_r
            .query_map([], |r| {
                let extra: Option<String> = r.get::<_, Option<String>>(11).ok().flatten();
                Ok(json!({
                    "ts": r.get::<_, i64>(0)?,
                    "provider": r.get::<_, String>(1)?,
                    "account": r.get::<_, String>(2)?,
                    "model": r.get::<_, String>(3)?,
                    "protocol": r.get::<_, String>(4)?,
                    "prompt_tokens": r.get::<_, i64>(5)?,
                    "completion_tokens": r.get::<_, i64>(6)?,
                    "ttft_ms": r.get::<_, i64>(7)?,
                    "total_ms": r.get::<_, i64>(8)?,
                    "ok": r.get::<_, i64>(9)? != 0,
                    // v0.2.514：外部写入 ±Inf / NaN 的 cost_usd 不得变成 null，统一归零（同 overview/by_model）。
                    "cost_usd": finite_or_zero(r.get::<_, f64>(10)?),
                    "cached_tokens": r.get::<_, i64>(12).unwrap_or(0),
                    "extra": extra.and_then(|s| serde_json::from_str::<Value>(&s).ok()),
                }))
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();

        // 内嵌目录有数千条，全量回传会让面板响应膨胀到几百 KB；这里只给前 200 条做展示，
        // 真实条目数由 `pricing_count` 单独返回。
        let mut pricing: Vec<ModelPriceEntry> = self
            .pricing
            .read()
            .as_ref()
            .map(|m| m.values().cloned().collect::<Vec<_>>())
            .unwrap_or_else(|| builtin_pricing_catalog().into_values().collect());
        pricing.sort_by(|a, b| a.id.cmp(&b.id));
        let pricing_total = pricing.len();
        pricing.truncate(200);

        Ok(json!({
            "enabled": self.is_enabled(),
            "usd_cny_rate": fx,
            "overview": overview,
            "by_model": by_model,
            "by_provider": by_provider,
            "recent": recent,
            // v0.2.515：加性分页元信息（旧字段不动）；has_more 与 admin 列表端点同口径。
            "recent_total": recent_total,
            "offset": recent_offset,
            "limit": recent_limit,
            "has_more": v646_paged_has_more(recent_offset, recent.len(), recent_total),
            "pricing": pricing,
            "pricing_total": pricing_total,
        }))
    }
}

/// v0.2.660：`query_analytics_paged` 的 `recent` 明细 `offset` 夹紧（纯函数，原内联
/// `offset.min(i64::MAX as usize)`）。
///
/// 与旧内联式全 usize 域逐值一致（64 位下 `i64::MAX as usize == 9_223_372_036_854_775_807`）：
/// - `offset <= i64::MAX` → 原样返回；
/// - `offset > i64::MAX`（含 `usize::MAX`）→ `i64::MAX as usize`。
/// 纯比较，不截断符号、不回绕、无 panic。
pub fn v660_paged_offset(offset: usize) -> usize {
    offset.min(i64::MAX as usize)
}

/// v0.2.646：usage_ledger 汇总的 `has_more` 分页判定抽成纯函数。
///
/// 旧内联式：
/// `u64::try_from(recent_offset).unwrap_or(u64::MAX).saturating_add(u64::try_from(recent.len()).unwrap_or(u64::MAX)) < recent_total`。
/// offset 与返回条数各自转 u64（失败回落 u64::MAX），饱和相加后严格小于总数才算还有下一页。
fn v646_paged_has_more(offset: usize, returned: usize, total: u64) -> bool {
    u64::try_from(offset)
        .unwrap_or(u64::MAX)
        .saturating_add(u64::try_from(returned).unwrap_or(u64::MAX))
        < total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ledger_zero_overhead_when_disabled_and_records_when_enabled() {
        let dir = std::env::temp_dir().join(format!("gw_ledger_{}", Utc::now().timestamp_nanos_opt().unwrap_or(0)));
        let _ = std::fs::create_dir_all(&dir);
        let store = LedgerStore::open_lazy(&dir);
        assert!(!store.is_enabled());
        assert!(store.pricing.read().is_none());
        let cost = store.estimate_cost_usd("gpt-4o", 1_000_000, 0, 0);
        assert_eq!(cost, 0.0);

        store.set_enabled(true, Some(7.3)).unwrap();
        let cost_on = store.estimate_cost_usd("gpt-4o", 1_000_000, 1_000_000, 0);
        assert!((cost_on - 12.5).abs() < 1e-6);
        store.set_enabled(false, None).unwrap();
        assert!(!store.is_enabled());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_models_dev_catalog_and_skips_priceless() {
        let raw = r#"{
            "openai": {"name": "OpenAI", "models": {
                "gpt-x": {"cost": {"input": 1.5, "output": 6.0, "cache_read": 0.75}, "limit": {"context": 128000}},
                "free-model": {"limit": {"context": 8000}}
            }},
            "acme": {"name": "Acme", "models": {"a-1": {"cost": {"input": 0.2, "output": 0.8}}}}
        }"#;
        let map = parse_models_dev_catalog(raw);
        assert_eq!(map.len(), 2);
        let g = map.get("gpt-x").expect("gpt-x");
        assert_eq!(g.provider, "OpenAI");
        assert_eq!(g.context_window, 128_000);
        assert!((g.input_per_1m - 1.5).abs() < 1e-9);
        assert!((g.cache_read_per_1m - 0.75).abs() < 1e-9);
        // 无价格模型被跳过
        assert!(map.get("free-model").is_none());
        // 缺 cache_read / context 也能进目录
        let a = map.get("a-1").expect("a-1");
        assert!((a.cache_read_per_1m).abs() < 1e-9);
        assert_eq!(a.context_window, 0);
    }

    #[test]
    fn parse_models_dev_catalog_sanitizes_negative_prices() {
        // v0.2.529：负定价归 0，不产出负成本；全负/零价模型仍被跳过。
        let raw = r#"{
            "acme": {"name": "Acme", "models": {
                "mixed": {"cost": {"input": -3.0, "output": 2.5, "cache_read": -1.0}},
                "all-neg": {"cost": {"input": -1.0, "output": -2.0}},
                "neg-cache-pos": {"cost": {"input": 1.25, "output": 4.0, "cache_read": -0.5}},
                "zero": {"cost": {"input": 0.0, "output": 0.0}}
            }}
        }"#;
        let map = parse_models_dev_catalog(raw);
        assert_eq!(map.len(), 2);
        assert!(map.get("all-neg").is_none());
        assert!(map.get("zero").is_none());
        let m = map.get("mixed").expect("mixed");
        assert_eq!(m.input_per_1m, 0.0);
        assert!((m.output_per_1m - 2.5).abs() < 1e-9);
        assert_eq!(m.cache_read_per_1m, 0.0);
        let n = map.get("neg-cache-pos").expect("neg-cache-pos");
        assert!((n.input_per_1m - 1.25).abs() < 1e-9);
        assert!((n.output_per_1m - 4.0).abs() < 1e-9);
        assert_eq!(n.cache_read_per_1m, 0.0);
    }

    #[test]
    fn embedded_catalog_is_bundled_and_parsable() {
        let raw = gunzip_to_string(EMBEDDED_CATALOG_GZ).expect("内嵌目录应可解压");
        let map = parse_models_dev_catalog(&raw);
        assert!(map.len() > 2000, "内嵌目录应覆盖数千个模型，实际 {}", map.len());
        // 典型旗舰模型必须有定价
        for probe in ["gpt-4o", "claude-sonnet-4-5", "gemini-2.5-pro", "deepseek-chat"] {
            assert!(map.contains_key(probe), "缺少定价：{probe}");
        }
    }

    #[test]
    fn build_catalog_layers_embedded_and_custom() {
        let dir = std::env::temp_dir().join(format!("gw_catalog_{}", Utc::now().timestamp_nanos_opt().unwrap_or(0)));
        let _ = std::fs::create_dir_all(&dir);
        let mut cfg = LedgerConfig::default();
        cfg.custom_prices.insert(
            "custom-model".into(),
            ModelPriceEntry {
                id: "custom-model".into(),
                provider: "local".into(),
                context_window: 4096,
                input_per_1m: 1.0,
                output_per_1m: 2.0,
                cache_read_per_1m: 0.0,
            },
        );
        let map = build_catalog(&dir, &cfg);
        assert!(map.len() > 2000, "内嵌目录应参与装配");
        let c = map.get("custom-model").expect("自定义价格应覆盖");
        assert!((c.output_per_1m - 2.0).abs() < 1e-9);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.551：catalog_file 空白/空串/绝对路径/.. 穿越归一 ----------

    #[test]
    fn v551_catalog_path_trims_and_rejects_escapes() {
        let base = Path::new("/tmp/gw_ledger_cfg");
        let def = base.join("models_dev_api.json.gz");
        // 手算：None / 空串 / 纯空白 → 默认文件名。
        assert_eq!(catalog_path(base, None), def);
        assert_eq!(catalog_path(base, Some("")), def);
        assert_eq!(catalog_path(base, Some("   \t ")), def);
        // 首尾空白被 trim 后按相对文件名拼接。
        assert_eq!(
            catalog_path(base, Some("  models_dev_api.json  ")),
            base.join("models_dev_api.json")
        );
        // 合法相对子路径保持旧拼接行为。
        assert_eq!(
            catalog_path(base, Some("custom/prices.json")),
            base.join("custom/prices.json")
        );
        // 绝对路径（Unix 风格 / 盘符前缀）不得跳出 cfg_dir。
        assert_eq!(catalog_path(base, Some("/etc/passwd")), def);
        assert_eq!(catalog_path(base, Some("C:\\Windows\\win.ini")), def);
        assert_eq!(catalog_path(base, Some("C:/Windows/win.ini")), def);
        // `..` 穿越段回退默认文件，不读取配置目录之外的内容。
        assert_eq!(catalog_path(base, Some("../secret.json")), def);
        assert_eq!(catalog_path(base, Some("a/../../b.json")), def);
        assert_eq!(catalog_path(base, Some("a/..")), def);
        // 伪造的含点普通文件名（非独立 `..` 段）不受影响。
        assert_eq!(
            catalog_path(base, Some("..hidden.json")),
            base.join("..hidden.json")
        );
        assert_eq!(
            catalog_path(base, Some("a..b.json")),
            base.join("a..b.json")
        );
    }

    #[test]
    fn analytics_pricing_total_even_without_db_file() {
        let dir = std::env::temp_dir().join(format!("gw_an_{}", Utc::now().timestamp_nanos_opt().unwrap_or(0)));
        let _ = std::fs::create_dir_all(&dir);
        let store = LedgerStore::open_lazy(&dir);
        store.set_enabled(true, None).unwrap();
        // 未产生任何请求，不存在 usage_ledger.db，但定价目录仍应完整回传计数
        let v = store.query_analytics().expect("analytics");
        let total = v["pricing_total"].as_u64().unwrap_or(0);
        assert!(total > 2000, "pricing_total 应为内嵌目录条目数，实际 {total}");
        let shown = v["pricing"].as_array().map(|a| a.len()).unwrap_or(0);
        assert!(shown <= 200, "pricing 明细应截断到 200 条，实际 {shown}");
        assert_eq!(v["overview"]["requests"], 0);
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cost_matches_longest_key_not_random_hashmap_order() {
        let dir = std::env::temp_dir().join(format!("gw_cost_{}", Utc::now().timestamp_nanos_opt().unwrap_or(0)));
        let _ = std::fs::create_dir_all(&dir);
        let store = LedgerStore::open_lazy(&dir);
        store.set_enabled(true, None).unwrap();
        // `gpt-4o` 与 `gpt-4o-mini` 都在目录里；mini 必须匹配自己的（更长）键。
        let big = store.estimate_cost_usd("gpt-4o", 1_000_000, 0, 0);
        let small = store.estimate_cost_usd("gpt-4o-mini", 1_000_000, 0, 0);
        assert!(big > 0.0 && small > 0.0, "两者都应有价：{big} / {small}");
        assert!(small < big, "gpt-4o-mini 单价应严格低于 gpt-4o：{small} vs {big}");
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.510：账本 overview 百分比口径 / 非有限聚合归零 ----------

    #[test]
    fn ledger_overview_adds_ok_pct_and_ok_count_with_legacy_fields() {
        let dir = std::env::temp_dir().join(format!(
            "gw_ledger_510_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        // 未启用时也返回同一套新字段（零值），保证前端不需要做字段存在性判断。
        let empty = {
            let store = LedgerStore::open_lazy(&dir);
            store.query_analytics().expect("analytics without db")
        };
        let eov = &empty["overview"];
        assert_eq!(eov["ok_rate"], 1.0, "旧字段 ok_rate 保持原值");
        assert_eq!(eov["ok_pct"], 0.0);
        assert_eq!(eov["ok_count"], 0);
        assert_eq!(eov["fail"], 0);
        assert_eq!(eov["fail_pct"], 0.0);

        // 造一个已存在的账本库：3 成功 / 1 失败（25% 失败）。
        let db_path = dir.join("usage_ledger.db");
        {
            let conn = init_db(&db_path).expect("init db");
            let insert = |ok: i64, provider: &str, model: &str, cost: f64, ttft: i64| {
                conn.execute(
                    "INSERT INTO usage_ledger (ts,provider,account,model,protocol,prompt_tokens,completion_tokens,cached_tokens,ttft_ms,total_ms,ok,cost_usd,extra) VALUES (1,?1,'a',?2,'chat',10,5,0,?3,100,?4,?5,NULL)",
                    params![provider, model, ttft, ok, cost],
                )
                .unwrap();
            };
            insert(1, "p1", "m1", 0.10, 200);
            insert(1, "p1", "m1", 0.20, 400);
            insert(0, "p1", "m2", 0.0, 0);
            insert(1, "p2", "m2", 0.30, 100);
        }
        let store = LedgerStore::open_lazy(&dir);
        store.set_enabled(true, Some(7.0)).unwrap();
        let v = store.query_analytics().expect("analytics");
        let ov = &v["overview"];
        assert_eq!(ov["requests"], 4);
        // 旧字段：0–1 小数原样保留。
        assert!((ov["ok_rate"].as_f64().unwrap() - 0.75).abs() < 1e-9);
        // 新字段：0–100 百分比 + 计数，1 位小数。
        assert_eq!(ov["ok_pct"], 75.0);
        assert_eq!(ov["fail_pct"], 25.0);
        assert_eq!(ov["ok_count"], 3);
        assert_eq!(ov["fail"], 1);
        let prov = v["by_provider"].as_array().unwrap();
        let p1 = prov.iter().find(|p| p["provider"] == "p1").expect("p1");
        assert_eq!(p1["requests"], 3);
        assert_eq!(p1["ok_count"], 2, "旧字段保留");
        assert_eq!(p1["success_pct"], 66.7, "按 provider 成功率百分比");
        assert_eq!(p1["fail"], 1);
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ledger_rejects_non_finite_fx_and_sanitizes_month_spend() {
        let dir = std::env::temp_dir().join(format!(
            "gw_ledger_517_fx_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let store = LedgerStore::open_lazy(&dir);
        store.set_enabled(true, None).unwrap();
        // v0.2.517：NaN / +Inf / -Inf 汇率必须被拒绝，保持缺省 7.25。
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -3.0] {
            store.set_enabled(true, Some(bad)).unwrap();
            assert!(
                (store.config().usd_cny_rate - default_fx()).abs() < 1e-9,
                "非有限/非正汇率 {bad} 不应写入配置"
            );
        }
        // 合法有限正汇率仍正常生效。
        store.set_enabled(true, Some(7.0)).unwrap();
        assert!((store.config().usd_cny_rate - 7.0).abs() < 1e-9);
        // 外部写入 Inf 成本时 month_spend_usd 归零，不返回非有限值。
        let db_path = dir.join("usage_ledger.db");
        {
            let conn = init_db(&db_path).expect("init db");
            let now_s = Utc::now().timestamp();
            conn.execute(
                "INSERT INTO usage_ledger (ts,provider,account,model,protocol,prompt_tokens,completion_tokens,cached_tokens,ttft_ms,total_ms,ok,cost_usd,extra) VALUES (?1,'p','a','m','chat',1,1,0,1,1,1,9e999,NULL)",
                params![now_s],
            )
            .unwrap();
        }
        let spent = store.month_spend_usd();
        assert!(spent.is_finite(), "month_spend_usd 必须有限，实际 {spent}");
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ledger_finite_or_zero_and_ok_pct_edge_cases() {
        assert_eq!(finite_or_zero(f64::NAN), 0.0);
        assert_eq!(finite_or_zero(f64::INFINITY), 0.0);
        assert_eq!(finite_or_zero(f64::NEG_INFINITY), 0.0);
        assert_eq!(finite_or_zero(-1.5), -1.5);
        assert_eq!(ok_pct_of(0, 0), 0.0);
        assert_eq!(ok_pct_of(1, 3), 33.3);
        assert_eq!(ok_pct_of(2, 3), 66.7);
        assert_eq!(ok_pct_of(3, 3), 100.0);
        assert_eq!(ok_pct_of(u64::MAX, u64::MAX), 100.0);
    }

    #[test]
    fn ledger_analytics_sanitizes_non_finite_sql_values_to_numbers() {
        let dir = std::env::temp_dir().join(format!(
            "gw_ledger_510_nf_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        {
            let conn = init_db(&dir.join("usage_ledger.db")).expect("init db");
            // SQLite 允许 REAL 存 Inf / -Inf / NULL；聚合 AVG(ttft_ms) 可能得到非有限值。
            conn.execute(
                "INSERT INTO usage_ledger (ts,provider,account,model,protocol,prompt_tokens,completion_tokens,cached_tokens,ttft_ms,total_ms,ok,cost_usd,extra) VALUES (1,'p','a','m','chat',1,1,0,9e999,9e999,2,9e999,NULL)",
                [],
            )
            .unwrap();
        }
        let store = LedgerStore::open_lazy(&dir);
        store.set_enabled(true, None).unwrap();
        let v = store.query_analytics().expect("analytics");
        // 任何数值字段都不得是 null（NaN/Inf 会被 serde_json 序列化成 null）。
        let ov = &v["overview"];
        for key in ["cost_usd", "cost_cny", "avg_ttft_ms", "ok_pct", "fail_pct"] {
            assert!(ov[key].is_number(), "overview.{key} 应为有限数字: {ov}");
        }
        // 异常行 ok=2 > requests=1：新字段按 clamp 口径，旧 ok_rate 原样保留。
        assert_eq!(ov["ok_pct"], 100.0);
        assert_eq!(ov["ok_count"], 1);
        assert_eq!(ov["fail"], 0);
        assert_eq!(ov["fail_pct"], 0.0);
        for row in v["by_model"].as_array().unwrap() {
            for key in ["cost_usd", "cost_cny", "avg_ms"] {
                assert!(row[key].is_number(), "by_model.{key} 应为有限数字: {row}");
            }
        }
        for row in v["by_provider"].as_array().unwrap() {
            for key in ["cost_usd", "cost_cny", "avg_ms", "success_pct"] {
                assert!(row[key].is_number(), "by_provider.{key} 应为有限数字: {row}");
            }
        }
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.512：recent 明细分页 + 同值二级键排序确定性 ----------

    #[test]
    fn ledger_analytics_paged_slices_recent_and_keeps_default_identical() {
        let dir = std::env::temp_dir().join(format!(
            "gw_ledger_512_pg_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let store = LedgerStore::open_lazy(&dir);
        // 无库时：分页版与旧版的字段形状一致（recent 为空）。
        let empty_old = store.query_analytics().expect("analytics no db");
        let empty_paged = store.query_analytics_paged(10, 5).expect("paged no db");
        // v0.2.515：加性分页元信息随参数回显（空库也带，字段形状与有库分支一致）。
        assert_eq!(empty_paged["offset"], 5);
        assert_eq!(empty_paged["limit"], 10);
        assert_eq!(empty_paged["recent_total"], 0);
        assert_eq!(empty_paged["has_more"], false);
        // 默认参数下与旧入口逐字段一致。
        assert_eq!(empty_old, store.query_analytics_paged(50, 0).expect("paged default no db"));
        assert_eq!(empty_paged["recent"].as_array().map(Vec::len), Some(0));
        {
            let conn = init_db(&dir.join("usage_ledger.db")).expect("init db");
            let insert = |provider: &str, model: &str, cost: f64| {
                conn.execute(
                    "INSERT INTO usage_ledger (ts,provider,account,model,protocol,prompt_tokens,completion_tokens,cached_tokens,ttft_ms,total_ms,ok,cost_usd,extra) VALUES (1,?1,'a',?2,'chat',10,5,0,100,200,1,?3,NULL)",
                    params![provider, model, cost],
                )
                .unwrap();
            };
            // (provider, model, cost)：制造同成本 / 同请求数的并列。
            insert("p_b", "m_b", 0.10); // id=1
            insert("p_a", "m_a", 0.10); // id=2
            insert("p_c", "m_c", 0.20); // id=3
            insert("p_a", "m_a", 0.10); // id=4（m_a 合计 0.20 与 m_c 并列；p_a 计数 2 领先）
        }
        store.set_enabled(true, Some(7.0)).unwrap();
        // 默认参数（50, 0）与旧入口逐字段一致。
        let def = store.query_analytics().expect("analytics");
        assert_eq!(def, store.query_analytics_paged(50, 0).expect("paged default"));
        // recent 按 id DESC：4,3,2,1。
        let models = |v: &Value| -> Vec<String> {
            v["recent"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["model"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(models(&def), vec!["m_a", "m_c", "m_a", "m_b"]);
        // 默认参数：offset=0/limit=50/recent_total=4/has_more=false。
        assert_eq!(def["offset"], 0);
        assert_eq!(def["limit"], 50);
        assert_eq!(def["recent_total"], 4);
        assert_eq!(def["has_more"], false);
        // 分页：offset=1, limit=2 → id 3,2；分页不影响 overview。
        let p1 = store.query_analytics_paged(2, 1).expect("page1");
        assert_eq!(models(&p1), vec!["m_c", "m_a"]);
        assert_eq!(p1["offset"], 1);
        assert_eq!(p1["limit"], 2);
        assert_eq!(p1["recent_total"], 4);
        assert_eq!(p1["has_more"], true, "offset1+返回2=3 < total4 还有下一页");
        assert_eq!(p1["overview"]["requests"], def["overview"]["requests"]);
        assert_eq!(p1["by_model"], def["by_model"]);
        // 末页：offset=2, limit=2 → 返回 2 条，恰好到末尾，has_more=false。
        let p_last = store.query_analytics_paged(2, 2).expect("page last");
        assert_eq!(models(&p_last), vec!["m_a", "m_b"]);
        assert_eq!(p_last["has_more"], false);
        // limit=0 钳到 1；limit=usize::MAX 钳到 RECENT_MAX_LIMIT。
        assert_eq!(models(&store.query_analytics_paged(0, 0).unwrap()), vec!["m_a"]);
        assert_eq!(
            store
                .query_analytics_paged(usize::MAX, 0)
                .unwrap()["recent"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        // offset=usize::MAX（饱和到 i64::MAX）→ recent 为空，不报错、不回绕。
        let far = store.query_analytics_paged(50, usize::MAX).unwrap();
        assert_eq!(far["recent"].as_array().unwrap().len(), 0);
        assert_eq!(far["overview"]["requests"], 4);
        assert_eq!(far["offset"], i64::MAX as usize);
        assert_eq!(far["recent_total"], 4);
        assert_eq!(far["has_more"], false);
        assert_eq!(
            store.query_analytics_paged(0, 0).unwrap()["limit"],
            1,
            "limit=0 钳到 1 并回显"
        );
        assert_eq!(
            store.query_analytics_paged(usize::MAX, 0).unwrap()["limit"],
            LedgerStore::RECENT_MAX_LIMIT,
            "limit=usize::MAX 钳到 RECENT_MAX_LIMIT 并回显"
        );
        // 排序确定性：by_model 同成本按 model 升序（m_a 与 m_c 均 0.20）；by_provider 同计数按 provider 升序（p_b / p_c 各 1）。
        let bm: Vec<String> = def["by_model"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["model"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(bm, vec!["m_a", "m_c", "m_b"], "{def}");
        let bp: Vec<String> = def["by_provider"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["provider"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(bp, vec!["p_a", "p_b", "p_c"], "{def}");
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ledger_recent_cost_is_sanitized_for_non_finite_db_values() {
        let dir = std::env::temp_dir().join(format!(
            "gw_ledger_514_recent_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        {
            let conn = init_db(&dir.join("usage_ledger.db")).expect("init db");
            conn.execute(
                "INSERT INTO usage_ledger (ts,provider,account,model,protocol,prompt_tokens,completion_tokens,cached_tokens,ttft_ms,total_ms,ok,cost_usd,extra) VALUES (1,'p','a','m','chat',1,1,0,10,20,1,9e999,NULL)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO usage_ledger (ts,provider,account,model,protocol,prompt_tokens,completion_tokens,cached_tokens,ttft_ms,total_ms,ok,cost_usd,extra) VALUES (2,'p','a','m2','chat',1,1,0,10,20,1,0.5,NULL)",
                [],
            )
            .unwrap();
        }
        let store = LedgerStore::open_lazy(&dir);
        store.set_enabled(true, None).unwrap();
        let v = store.query_analytics().expect("analytics");
        let recent = v["recent"].as_array().expect("recent");
        assert_eq!(recent.len(), 2);
        for row in recent {
            assert!(row["cost_usd"].is_number(), "recent.cost_usd 应为有限数字: {row}");
        }
        let inf_row = recent.iter().find(|r| r["model"] == "m").expect("m");
        assert_eq!(inf_row["cost_usd"], 0.0);
        let ok_row = recent.iter().find(|r| r["model"] == "m2").expect("m2");
        assert_eq!(ok_row["cost_usd"], 0.5);
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ledger_overview_ok_rate_is_clamped_for_anomalous_rows() {
        let dir = std::env::temp_dir().join(format!(
            "gw_ledger_516_okrate_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        {
            let conn = init_db(&dir.join("usage_ledger.db")).expect("init db");
            // 异常行：ok=3 但只有 1 条请求；另插一条 ok=-1（负数）。
            conn.execute(
                "INSERT INTO usage_ledger (ts,provider,account,model,protocol,prompt_tokens,completion_tokens,cached_tokens,ttft_ms,total_ms,ok,cost_usd,extra) VALUES (1,'p','a','m','chat',1,1,0,10,20,3,0.0,NULL)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO usage_ledger (ts,provider,account,model,protocol,prompt_tokens,completion_tokens,cached_tokens,ttft_ms,total_ms,ok,cost_usd,extra) VALUES (2,'p','a','m','chat',1,1,0,10,20,-1,0.0,NULL)",
                [],
            )
            .unwrap();
        }
        let store = LedgerStore::open_lazy(&dir);
        store.set_enabled(true, None).unwrap();
        let v = store.query_analytics().expect("analytics");
        let ov = &v["overview"];
        // total=2，SUM(ok)=2 => ok_u=2，ok_rate=2/2=1.0 且不超过 1；ok_pct=100。
        assert!((ov["ok_rate"].as_f64().unwrap() - 1.0).abs() < 1e-9, "ok_rate={}", ov["ok_rate"]);
        assert_eq!(ov["ok_pct"], 100.0);
        assert_eq!(ov["ok_count"], 2);
        assert_eq!(ov["fail"], 0);

        // 再插一条异常：ok=5、总请求=1（单独库），ok_rate 必须夹到 1.0 而不是 5.0。
        let dir2 = std::env::temp_dir().join(format!(
            "gw_ledger_516_okrate2_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir2);
        {
            let conn = init_db(&dir2.join("usage_ledger.db")).expect("init db");
            conn.execute(
                "INSERT INTO usage_ledger (ts,provider,account,model,protocol,prompt_tokens,completion_tokens,cached_tokens,ttft_ms,total_ms,ok,cost_usd,extra) VALUES (1,'p','a','m','chat',1,1,0,10,20,5,0.0,NULL)",
                [],
            )
            .unwrap();
        }
        let store2 = LedgerStore::open_lazy(&dir2);
        store2.set_enabled(true, None).unwrap();
        let v2 = store2.query_analytics().expect("analytics2");
        let ov2 = &v2["overview"];
        assert_eq!(ov2["requests"], 1);
        assert_eq!(ov2["ok_rate"], 1.0, "ok_rate 不得超过 1：{}", ov2["ok_rate"]);
        assert_eq!(ov2["ok_pct"], 100.0);
        assert_eq!(ov2["ok_count"], 1);
        assert_eq!(ov2["fail"], 0);
        store.set_enabled(false, None).unwrap();
        store2.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    // ---------- v0.2.524：账本汇率/成本换算非有限防护 ----------

    #[test]
    fn ledger_cny_and_fx_helpers_stay_finite_for_extreme_inputs() {
        // 正常有限值逐位不变。
        assert_eq!(cny_of(0.5, 7.0), 3.5);
        assert_eq!(cny_of(0.0, 7.0), 0.0);
        assert_eq!(norm_fx(7.25), 7.25);
        assert_eq!(norm_fx(7.0), 7.0);
        // 非有限 / 非正汇率回落缺省 7.25。
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.0] {
            assert_eq!(norm_fx(bad), default_fx(), "norm_fx({bad})");
        }
        // 溢出乘以 / 非有限输入归零，不把 NaN/Inf 外泄到 JSON。
        assert_eq!(cny_of(f64::MAX, 1.0e10), 0.0);
        assert_eq!(cny_of(f64::INFINITY, 7.0), 0.0);
        assert_eq!(cny_of(f64::NAN, 7.0), 0.0);
        assert_eq!(cny_of(1.0, f64::INFINITY), 0.0);
        assert!(cny_of(1.0e308, 7.25).is_finite());
    }

    #[test]
    fn ledger_analytics_sanitizes_overflowing_cost_cny_and_custom_price() {
        let dir = std::env::temp_dir().join(format!(
            "gw_ledger_524_cny_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        {
            let conn = init_db(&dir.join("usage_ledger.db")).expect("init db");
            // 外部写入极大但有限的成本：cost_usd 有限，cost_usd × 汇率 溢出为 +Inf。
            conn.execute(
                "INSERT INTO usage_ledger (ts,provider,account,model,protocol,prompt_tokens,completion_tokens,cached_tokens,ttft_ms,total_ms,ok,cost_usd,extra) VALUES (1,'p','a','m_extreme','chat',1,1,0,10,20,1,1e308,NULL)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO usage_ledger (ts,provider,account,model,protocol,prompt_tokens,completion_tokens,cached_tokens,ttft_ms,total_ms,ok,cost_usd,extra) VALUES (2,'p','a','m_normal','chat',1,1,0,10,20,1,0.25,NULL)",
                [],
            )
            .unwrap();
        }
        let store = LedgerStore::open_lazy(&dir);
        store.set_enabled(true, Some(7.0)).unwrap();
        let v = store.query_analytics().expect("analytics");
        // 汇总：单行 1e308 * 7 溢出 → 0.0，不出现 null。
        assert!(
            v["overview"]["cost_usd"].as_f64().is_some_and(|c| c > 1.0e307),
            "cost_usd 原值保留有限大数: {v}"
        );
        assert_eq!(v["overview"]["cost_cny"], 0.0, "cost_cny 溢出归零");
        assert!(v["overview"]["cost_cny"].is_number(), "cost_cny 必须是有限数字: {v}");
        let bm = v["by_model"].as_array().unwrap();
        let ext = bm.iter().find(|r| r["model"] == "m_extreme").expect("m_extreme");
        assert_eq!(ext["cost_cny"], 0.0, "溢出行 cost_cny 归零");
        assert!(bm.iter().all(|r| r["cost_cny"].is_number()), "by_model.cost_cny 均为数字: {v}");
        let bp = v["by_provider"].as_array().unwrap();
        assert!(bp.iter().all(|r| r["cost_cny"].is_number()), "by_provider.cost_cny 均为数字: {v}");
        // 自定义单价被写成 NaN / Inf / 负数溢出组合时估算归零，不污染 record。
        {
            let mut c = store.cfg.write();
            c.custom_prices.insert(
                "nan-price".into(),
                ModelPriceEntry {
                    id: "nan-price".into(),
                    provider: "local".into(),
                    context_window: 0,
                    input_per_1m: f64::NAN,
                    output_per_1m: 1.0,
                    cache_read_per_1m: 0.0,
                },
            );
            c.custom_prices.insert(
                "huge-price".into(),
                ModelPriceEntry {
                    id: "huge-price".into(),
                    provider: "local".into(),
                    context_window: 0,
                    input_per_1m: f64::MAX,
                    output_per_1m: f64::MAX,
                    cache_read_per_1m: f64::MAX,
                },
            );
        }
        assert_eq!(store.estimate_cost_usd("nan-price", 1_000_000, 0, 0), 0.0);
        let huge = store.estimate_cost_usd("huge-price", u64::MAX, u64::MAX, u64::MAX);
        assert!(huge.is_finite(), "极大单价估算必须有限，实际 {huge}");
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // v0.2.563：parse_models_dev_catalog 模型 id 首尾空白/大小写归一与空 key 守卫

    #[test]
    fn v563_parse_models_dev_catalog_trims_model_ids_and_skips_blank_keys() {
        let raw = r#"{
            "acme": {"name": "Acme", "models": {
                "  GPT-4O  ": {"cost": {"input": 2.0, "output": 8.0}, "limit": {"context": 4096}},
                "  gpt-4o  ": {"cost": {"input": 1.0, "output": 4.0}, "limit": {"context": 8192}},
                "   ": {"cost": {"input": 9.0, "output": 9.0}},
                "": {"cost": {"input": 9.0, "output": 9.0}}
            }}
        }"#;
        let map = parse_models_dev_catalog(raw);
        // `  GPT-4O  ` 与 `  gpt-4o  ` 归一成同一个 key `gpt-4o`，后者覆盖前者。
        assert_eq!(map.len(), 1);
        let m = map.get("gpt-4o").expect("gpt-4o 应归一命中");
        assert_eq!(m.id, "gpt-4o");
        assert_eq!(m.provider, "Acme");
        assert!(m.input_per_1m == 1.0);
        assert!(m.output_per_1m == 4.0);
        assert_eq!(m.context_window, 8192);
        // 纯空白 / 空串 key 直接跳过，不产出空条目。
        assert!(map.get("").is_none());
        assert!(!map.values().any(|v| v.id.is_empty()));
    }

    // ---------- v0.2.582：成本算式抽成纯函数 v582_price_usd ----------

    #[test]
    fn v582_price_usd_matches_inline_and_guards_edges() {
        use super::{v582_price_usd, ModelPriceEntry};
        let price = |i: f64, o: f64, c: f64| ModelPriceEntry {
            id: "m".into(),
            provider: "p".into(),
            context_window: 0,
            input_per_1m: i,
            output_per_1m: o,
            cache_read_per_1m: c,
        };
        // 常规有限输入：与旧内联式逐位一致。
        let p = price(2.5, 10.0, 1.25);
        for (pr, co, ca) in [
            (0u64, 0u64, 0u64),
            (1_000_000, 0, 0),
            (1_000, 2_000, 500),
            (123_456, 78_901, 4_321),
        ] {
            let old = (pr as f64 * p.input_per_1m
                + co as f64 * p.output_per_1m
                + ca as f64 * p.cache_read_per_1m)
                / 1_000_000.0;
            let got = v582_price_usd(pr, co, ca, &p);
            assert!(old.is_finite() && got.is_finite(), "pr={pr} co={co} ca={ca}");
            assert_eq!(got, old, "pr={pr} co={co} ca={ca}");
        }
        // 手算锚点：1M prompt * 2.5 = 2.5；1M output * 10 = 10；
        // 1M cached * 1.25 = 1.25；三项各 1M → (2.5+10+1.25)=13.75；
        // 0 → 0.0；1000*2.5 + 2000*10 + 500*1.25 = 2500+20000+625 = 23125 / 1e6 = 0.023125。
        assert_eq!(v582_price_usd(1_000_000, 0, 0, &p), 2.5);
        assert_eq!(v582_price_usd(0, 1_000_000, 0, &p), 10.0);
        assert_eq!(v582_price_usd(0, 0, 1_000_000, &p), 1.25);
        assert_eq!(v582_price_usd(1_000_000, 1_000_000, 1_000_000, &p), 13.75);
        assert_eq!(v582_price_usd(0, 0, 0, &p), 0.0);
        assert_eq!(v582_price_usd(1_000, 2_000, 500, &p), 0.023125);
        // 非有限单价：NaN / ±Inf 任一字段污染，结果一律 0.0。
        assert_eq!(v582_price_usd(1_000_000, 0, 0, &price(f64::NAN, 10.0, 1.25)), 0.0);
        assert_eq!(v582_price_usd(1_000_000, 0, 0, &price(f64::INFINITY, 10.0, 1.25)), 0.0);
        assert_eq!(v582_price_usd(0, 1_000_000, 0, &price(2.5, f64::NEG_INFINITY, 1.25)), 0.0);
        // 极端 u64::MAX * 极大单价 → 相乘溢出 Inf，finite_or_zero 归 0.0（有限，不回绕）。
        let huge = v582_price_usd(u64::MAX, u64::MAX, u64::MAX, &price(1e300, 1e300, 1e300));
        assert_eq!(huge, 0.0);
        let big = v582_price_usd(u64::MAX, u64::MAX, u64::MAX, &p);
        assert!(big.is_finite(), "big={big}");
    }

    // ---------- v0.2.646：has_more 分页判定纯函数 v646_paged_has_more ----------
    #[test]
    fn v646_paged_has_more_matches_inline_and_edges() {
        use super::v646_paged_has_more;
        let old = |offset: usize, returned: usize, total: u64| -> bool {
            u64::try_from(offset)
                .unwrap_or(u64::MAX)
                .saturating_add(u64::try_from(returned).unwrap_or(u64::MAX))
                < total
        };
        // 手算锚点：(0,0,0)→false；(0,1,2)→true；(1,2,4)→true；(2,2,4)→false 恰好末页。
        assert!(!v646_paged_has_more(0, 0, 0));
        assert!(v646_paged_has_more(0, 1, 2));
        assert!(v646_paged_has_more(1, 2, 4));
        assert!(!v646_paged_has_more(2, 2, 4));
        assert!(!v646_paged_has_more(4, 0, 4));
        assert!(v646_paged_has_more(1, 0, 2));
        // usize/u64 边界（Python 大整数复核）：MAX+1 饱和到 18446744073709551615 不小于 MAX → false；
        // (0, MAX, MAX) 也不小于 MAX → false；(0, 0, 1) 仍可翻页 → true。
        assert!(!v646_paged_has_more(usize::MAX, 1, u64::MAX));
        assert!(!v646_paged_has_more(usize::MAX - 1, 1, u64::MAX));
        assert!(!v646_paged_has_more(usize::MAX, 0, u64::MAX));
        assert!(!v646_paged_has_more(0, usize::MAX, u64::MAX));
        assert!(v646_paged_has_more(0, 0, 1));
        for offset in [0usize, 1, 2, 3, 4, usize::MAX - 1, usize::MAX] {
            for returned in [0usize, 1, 2, 4, usize::MAX] {
                for total in [0u64, 1, 2, 4, 10, u64::MAX - 1, u64::MAX] {
                    assert_eq!(
                        v646_paged_has_more(offset, returned, total),
                        old(offset, returned, total),
                        "offset={offset} returned={returned} total={total}"
                    );
                }
            }
        }
        // json 数值断言放进对象里取字段。
        let obj = json!({
            "recent_total": 4u64,
            "offset": 1usize,
            "returned": 2usize,
            "has_more": v646_paged_has_more(1, 2, 4),
        });
        assert_eq!(obj["has_more"], true);
        assert_eq!(obj["recent_total"], 4);
    }

    // ---------- v0.2.660：recent 明细 offset 夹紧抽成纯函数 v660_paged_offset ----------
    #[test]
    fn v660_paged_offset_matches_min_and_edges() {
        use super::v660_paged_offset;
        // 常规值原样返回。
        for offset in [0usize, 1, 50, 200, 49_999_999] {
            assert_eq!(v660_paged_offset(offset), offset);
        }
        // i64::MAX 边界（Python 实算：9_223_372_036_854_775_807）恰等保留。
        assert_eq!(i64::MAX as usize, 9_223_372_036_854_775_807);
        assert_eq!(v660_paged_offset(9_223_372_036_854_775_807), 9_223_372_036_854_775_807);
        // 超过 i64::MAX 全部饱和到 i64::MAX（含 usize::MAX 极值）。
        assert_eq!(v660_paged_offset(9_223_372_036_854_775_808), i64::MAX as usize);
        assert_eq!(v660_paged_offset(u64::MAX as usize), i64::MAX as usize);
        assert_eq!(v660_paged_offset(usize::MAX), i64::MAX as usize);
        // Python 实算：usize::MAX = 18_446_744_073_709_551_615。
        assert_eq!(usize::MAX, 18_446_744_073_709_551_615);
        // 逐项对照旧内联式 `offset.min(i64::MAX as usize)`。
        let mut clamped = 0usize;
        for offset in [
            0usize,
            1,
            500,
            i64::MAX as usize - 1,
            i64::MAX as usize,
            i64::MAX as usize + 1,
            u64::MAX as usize,
            usize::MAX,
        ] {
            let old = offset.min(i64::MAX as usize);
            assert_eq!(v660_paged_offset(offset), old, "offset={offset}");
            if v660_paged_offset(offset) != offset {
                clamped += 1;
            }
        }
        // Python 实算：8 个样本中 3 个被夹紧（i64::MAX+1、u64::MAX as usize、usize::MAX）。
        assert_eq!(clamped, 3);
    }
}
