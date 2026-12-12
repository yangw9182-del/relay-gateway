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
            let num = |v: Option<&Value>| v.and_then(Value::as_f64).unwrap_or(0.0);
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
                model_id.to_ascii_lowercase(),
                ModelPriceEntry {
                    id: model_id.clone(),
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

/// 定价目录装配：内置 → 离线 `models.dev` 快照 → 用户自定义（后者覆盖前者）。
fn build_catalog(cfg_dir: &Path, cfg: &LedgerConfig) -> HashMap<String, ModelPriceEntry> {
    let mut map = builtin_pricing_catalog();
    // 第二层：编译期内嵌的 models.dev 快照（gzip），无需用户准备任何文件
    if let Some(raw) = gunzip_to_string(EMBEDDED_CATALOG_GZ) {
        for (k, v) in parse_models_dev_catalog(&raw) {
            map.insert(k, v);
        }
    }
    let file = cfg
        .catalog_file
        .clone()
        .unwrap_or_else(|| "models_dev_api.json.gz".to_string());
    let path = cfg_dir.join(&file);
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
            if let Some(rate) = usd_cny.filter(|r| *r > 0.0) {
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
            return (prompt as f64 * p.input_per_1m
                + comp as f64 * p.output_per_1m
                + cached as f64 * p.cache_read_per_1m)
                / 1_000_000.0;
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
                return (prompt as f64 * p.input_per_1m
                    + comp as f64 * p.output_per_1m
                    + cached as f64 * p.cache_read_per_1m)
                    / 1_000_000.0;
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
        conn.query_row(
            "SELECT COALESCE(SUM(cost_usd),0.0) FROM usage_ledger WHERE ts >= ?1",
            params![start],
            |r| r.get::<_, f64>(0),
        )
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
        if entry.ts == 0 {
            entry.ts = Utc::now().timestamp() as u64;
        }
        if let Some(tx) = self.tx.lock().as_ref() {
            let _ = tx.try_send(entry);
        }
    }

    pub fn query_analytics(&self) -> Result<Value, String> {
        let db_path = self.cfg_dir.join("usage_ledger.db");
        let fx = self.cfg.read().usd_cny_rate;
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
                "overview": { "requests": 0, "ok_rate": 1.0, "prompt_tokens": 0, "completion_tokens": 0, "cost_usd": 0.0, "cost_cny": 0.0, "avg_ttft_ms": 0 },
                "by_model": [],
                "by_provider": [],
                "recent": [],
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
                    Ok(json!({
                        "requests": total,
                        "ok_rate": if total > 0 { oks as f64 / total as f64 } else { 1.0 },
                        "prompt_tokens": pt,
                        "completion_tokens": ct,
                        "cost_usd": cost,
                        "cost_cny": cost * fx,
                        "avg_ttft_ms": ttft.round() as i64,
                    }))
                },
            )
            .unwrap_or_else(|_| json!({}));

        let mut stmt_m = conn
            .prepare("SELECT model, COUNT(*), SUM(prompt_tokens), SUM(completion_tokens), SUM(cost_usd), AVG(total_ms) FROM usage_ledger GROUP BY model ORDER BY SUM(cost_usd) DESC LIMIT 40")
            .map_err(|e| e.to_string())?;
        let by_model: Vec<Value> = stmt_m
            .query_map([], |r| {
                let cost: f64 = r.get(4)?;
                Ok(json!({
                    "model": r.get::<_, String>(0)?,
                    "requests": r.get::<_, i64>(1)?,
                    "prompt_tokens": r.get::<_, i64>(2)?,
                    "completion_tokens": r.get::<_, i64>(3)?,
                    "cost_usd": cost,
                    "cost_cny": cost * fx,
                    "avg_ms": r.get::<_, f64>(5)?.round() as i64,
                }))
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();

        let mut stmt_p = conn
            .prepare("SELECT provider, COUNT(*), SUM(ok), SUM(cost_usd), AVG(total_ms) FROM usage_ledger GROUP BY provider ORDER BY COUNT(*) DESC LIMIT 40")
            .map_err(|e| e.to_string())?;
        let by_provider: Vec<Value> = stmt_p
            .query_map([], |r| {
                let cost: f64 = r.get(3)?;
                Ok(json!({
                    "provider": r.get::<_, String>(0)?,
                    "requests": r.get::<_, i64>(1)?,
                    "ok_count": r.get::<_, i64>(2)?,
                    "cost_usd": cost,
                    "cost_cny": cost * fx,
                    "avg_ms": r.get::<_, f64>(4)?.round() as i64,
                }))
            })
            .map_err(|e| e.to_string())?
            .flatten()
            .collect();

        let mut stmt_r = conn
            .prepare("SELECT ts,provider,account,model,protocol,prompt_tokens,completion_tokens,ttft_ms,total_ms,ok,cost_usd,extra,cached_tokens FROM usage_ledger ORDER BY id DESC LIMIT 50")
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
                    "cost_usd": r.get::<_, f64>(10)?,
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
            "pricing": pricing,
            "pricing_total": pricing_total,
        }))
    }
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
}
