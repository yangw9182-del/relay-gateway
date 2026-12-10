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
        use std::io::Read;
        let mut d = flate2::read::GzDecoder::new(&bytes[..]);
        let mut s = String::new();
        match d.read_to_string(&mut s) {
            Ok(_) => s,
            Err(_) => return HashMap::new(),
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
        let cfg: LedgerConfig = cfg_path
            .is_file()
            .then(|| std::fs::read_to_string(&cfg_path).ok())
            .flatten()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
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
                let _ = std::fs::write(&p, serde_json::to_string_pretty(&*c).unwrap_or_default());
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

    /// 当前生效的定价条目数（未启用时返回内置目录条数，仅用于面板展示）。
    pub fn pricing_count(&self) -> usize {
        self.pricing
            .read()
            .as_ref()
            .map(|m| m.len())
            .unwrap_or_else(|| builtin_pricing_catalog().len())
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
            if let Some(p) = map
                .get(&lower)
                .or_else(|| map.iter().find(|(k, _)| lower.contains(k.as_str())).map(|(_, v)| v))
            {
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
            return Ok(json!({
                "enabled": self.is_enabled(),
                "usd_cny_rate": fx,
                "overview": { "requests": 0, "ok_rate": 1.0, "prompt_tokens": 0, "completion_tokens": 0, "cost_usd": 0.0, "cost_cny": 0.0, "avg_ttft_ms": 0 },
                "by_model": [],
                "by_provider": [],
                "recent": [],
                "pricing": builtin_pricing_catalog().into_values().collect::<Vec<_>>(),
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

        Ok(json!({
            "enabled": self.is_enabled(),
            "usd_cny_rate": fx,
            "overview": overview,
            "by_model": by_model,
            "by_provider": by_provider,
            "recent": recent,
            "pricing": self.pricing.read().as_ref().map(|m| m.values().cloned().collect::<Vec<_>>()).unwrap_or_else(|| builtin_pricing_catalog().into_values().collect()),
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
}
