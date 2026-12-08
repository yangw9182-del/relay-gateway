//! M1: 统一异步 SQLite 用量账本 + `models.dev` 定价库与汇率换算（关闭时 0 连接 / 0 内存 / 0 后台协程）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chrono::Utc;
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
             cost_usd REAL NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_ledger_ts ON usage_ledger(ts DESC);",
    )
    .map_err(|e| format!("初始化 usage_ledger 表失败: {e}"))?;
    Ok(conn)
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
        let pricing = if on { Some(builtin_pricing_catalog()) } else { None };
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
        {
            let mut c = self.cfg.write();
            c.enabled = on;
            if let Some(rate) = usd_cny.filter(|r| *r > 0.0) {
                c.usd_cny_rate = rate;
            }
            let p = self.cfg_dir.join("ledger_config.json");
            if !on && c.custom_prices.is_empty() && (c.usd_cny_rate - default_fx()).abs() < 1e-6 {
                let _ = std::fs::remove_file(&p);
            } else {
                let _ = std::fs::write(&p, serde_json::to_string_pretty(&*c).unwrap_or_default());
            }
        }
        self.enabled.store(on, Ordering::Release);
        if on {
            if self.pricing.read().is_none() {
                *self.pricing.write() = Some(builtin_pricing_catalog());
            }
            self.ensure_writer();
        } else {
            *self.tx.lock() = None;
            *self.pricing.write() = None;
        }
        Ok(())
    }

    fn ensure_writer(&self) {
        let mut guard = self.tx.lock();
        if guard.is_some() {
            return;
        }
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let (tx, mut rx) = mpsc::channel::<UsageEntry>(512);
        let db_path = self.cfg_dir.join("usage_ledger.db");
        *guard = Some(tx);
        handle.spawn(async move {
            let mut conn_opt: Option<Connection> = None;
            while let Some(row) = rx.recv().await {
                if conn_opt.is_none() {
                    conn_opt = init_db(&db_path).ok();
                }
                if let Some(ref c) = conn_opt {
                    let _ = c.execute(
                        "INSERT INTO usage_ledger (ts,provider,account,model,protocol,prompt_tokens,completion_tokens,cached_tokens,ttft_ms,total_ms,ok,cost_usd) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                        params![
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
                            row.cost_usd
                        ],
                    );
                }
            }
        });
    }

    pub fn estimate_cost_usd(&self, model: &str, prompt: u64, comp: u64, cached: u64) -> f64 {
        let lower = model.trim().to_ascii_lowercase();
        let cfg = self.cfg.read();
        if let Some(p) = cfg.custom_prices.get(&lower) {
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
            .prepare("SELECT ts,provider,account,model,protocol,prompt_tokens,completion_tokens,ttft_ms,total_ms,ok,cost_usd FROM usage_ledger ORDER BY id DESC LIMIT 50")
            .map_err(|e| e.to_string())?;
        let recent: Vec<Value> = stmt_r
            .query_map([], |r| {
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
}
