//! 持久化调用历史（商家 / 账号 / 模型 / 成本 / 失败原因 / 明细）。
//!
//! 设计目标与 `ledger.rs` 一致：**默认关闭时零连接、零内存、零后台协程**。
//! 开启后由一个常驻 tokio 任务以「微批事务」写入 `call_history.db`，
//! 内存侧只保留一个有界 channel（1024），写不动就丢弃，绝不阻塞转发热路径。
//!
//! 与账本的分工：
//! - 账本记「用量 / 成本」聚合指标；
//! - 本模块记「每一次调用」的完整明细，并补上账本没有的「商家名」。
//!
//! v0.2.571：`callhist_config.json` 入口抽成 `parse_callhist_config`，先剥前导 UTF-8 BOM
//! 并 trim 判空（带 BOM 的合法配置不再被误判为损坏/回落默认关闭）；无 BOM 逐字节沿用旧行为。
//! v0.2.592：明细查询的 `offset` 转 SQLite `i64` 抽成纯函数 `v592_offset_as_i64`（超上限饱和到 `i64::MAX`，不再回绕）。
//! v0.2.641：summary 的 `fail_attempts` 有效值 `if total_i > 0 { fail_n.max(0).min(total_i - ok_i.max(0).min(total_i)) } else { fail_n.max(0) }`
//! 抽成模块级私有纯函数 `v641_fail_attempts_eff`（与旧内联式全 i64 域逐位一致）；单测 27 → 28。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::{Mutex, RwLock};
use rusqlite::{params, Connection, ToSql};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc;

use gw_runtime::state::{now_millis, CallRecord};

/// 落盘配置（`callhist_config.json`）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CallHistConfig {
    /// 是否开启持久化（默认关闭）。
    #[serde(default)]
    pub enabled: bool,
    /// 最多保留的行数（默认 5 万；0 表示不修剪）。
    #[serde(default = "default_max_rows")]
    pub max_rows: u64,
}

fn default_max_rows() -> u64 {
    50_000
}

impl Default for CallHistConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            max_rows: default_max_rows(),
        }
    }
}

/// 一条待落盘的调用记录（含派生出的商家名与成本）。
#[derive(Clone)]
struct HistRow {
    rec: CallRecord,
    provider: String,
    cost_usd: f64,
}

pub struct CallHistStore {
    cfg_dir: PathBuf,
    enabled: AtomicBool,
    cfg: RwLock<CallHistConfig>,
    tx: Mutex<Option<mpsc::Sender<HistRow>>>,
}

/// v0.2.571：解析 `callhist_config.json` 文本。
///
/// - 先剥**一个**前导 UTF-8 BOM（Windows 记事本编辑后常见）；仅空白（含 BOM + 空白）→ `None`，
///   与旧行为一致按默认配置处理且不写损坏留证（调用方不调用 `stash_corrupt`）。
/// - 无 BOM 时逐字节沿用旧口径：仅在整体为空白时返回 `None`，否则 `serde_json::from_str`。
fn parse_callhist_config(raw: &str) -> Option<Result<CallHistConfig, String>> {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    if raw.trim().is_empty() {
        return None;
    }
    Some(serde_json::from_str::<CallHistConfig>(raw).map_err(|e| e.to_string()))
}

impl CallHistStore {
    pub fn open_lazy(cfg_dir: &Path) -> Arc<Self> {
        let cfg_path = cfg_dir.join("callhist_config.json");
        let cfg: CallHistConfig = match std::fs::read_to_string(&cfg_path) {
            Ok(raw) => match parse_callhist_config(&raw) {
                None => CallHistConfig::default(),
                Some(Ok(c)) => c,
                Some(Err(e)) => {
                    // 解析失败按默认值（关闭）启动是合理的，但必须先留证：否则用户
                    // 之后随手点一下开关，默认值就把原配置整份盖掉，无从恢复。
                    let _ = gw_runtime::registry::stash_corrupt(&cfg_path, raw.as_bytes());
                    eprintln!("[callhist] callhist_config.json 解析失败，按默认（关闭）启动: {e}");
                    CallHistConfig::default()
                }
            },
            Err(_) => CallHistConfig::default(),
        };
        let on = cfg.enabled;
        let store = Arc::new(Self {
            cfg_dir: cfg_dir.to_path_buf(),
            enabled: AtomicBool::new(on),
            cfg: RwLock::new(cfg),
            tx: Mutex::new(None),
        });
        if on {
            let s = store.clone();
            // v0.2.505：若 open_lazy 时 tokio runtime 就绪则直接建 writer（与旧行为一致）；
            // 否则（启动早于 runtime）由后台兜底线程稍后重试，避免「已开启但永远不落库」。
            if tokio::runtime::Handle::try_current().is_err() {
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(200));
                    s.ensure_writer();
                });
            } else {
                store.ensure_writer();
            }
        }
        store
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn config(&self) -> CallHistConfig {
        self.cfg.read().clone()
    }

    pub fn set_enabled(&self, on: bool, max_rows: Option<u64>) -> Result<(), String> {
        {
            let mut c = self.cfg.write();
            c.enabled = on;
            if let Some(n) = max_rows {
                c.max_rows = n;
            }
            let p = self.cfg_dir.join("callhist_config.json");
            if !on && c.max_rows == default_max_rows() {
                let _ = std::fs::remove_file(&p);
            } else {
                // 序列化失败会写出空文件 → 下次启动配置全丢，必须显式上抛。
                let txt = serde_json::to_string_pretty(&*c)
                    .map_err(|e| format!("序列化 callhist_config.json 失败: {e}"))?;
                gw_runtime::registry::atomic_write(&p, txt.as_bytes())
                    .map_err(|e| format!("写入 callhist_config.json 失败: {e}"))?;
            }
        }
        self.enabled.store(on, Ordering::Release);
        if on {
            self.ensure_writer();
        } else {
            *self.tx.lock() = None;
        }
        Ok(())
    }

    /// 热路径：把一次调用推入有界通道。未启用时立刻返回（零开销）。
    pub fn record(&self, rec: CallRecord, provider: String, cost_usd: f64) {
        if !self.is_enabled() {
            return;
        }
        // v0.2.505：若 tx 尚未建立（例如 open_lazy 时 runtime 未就绪，兜底线程还没跑到），
        // 先尝试懒建一次再投递；仍在同步上下文里就放弃这一次（保持不阻塞调用方）。
        {
            let guard = self.tx.lock();
            if guard.is_none() {
                drop(guard);
                self.ensure_writer();
            }
        }
        if let Some(tx) = self.tx.lock().as_ref() {
            let _ = tx.try_send(HistRow {
                rec,
                provider,
                cost_usd,
            });
        }
    }

    fn ensure_writer(&self) {
        let mut guard = self.tx.lock();
        if guard.is_some() {
            return;
        }
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let (tx, mut rx) = mpsc::channel::<HistRow>(1024);
        let db_path = self.cfg_dir.join("call_history.db");
        let max_rows = self.cfg.read().max_rows;
        *guard = Some(tx);
        handle.spawn(async move {
            let mut conn_opt: Option<Connection> = None;
            const BATCH: usize = 64;
            const FLUSH: Duration = Duration::from_millis(200);
            let mut buf: Vec<HistRow> = Vec::with_capacity(BATCH);
            let mut written: u64 = 0;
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
                if c.execute_batch("BEGIN IMMEDIATE").is_err() {
                    // 开事务失败（旧快照/磁盘只读等）：丢弃本批而不是在自动提交态下
                    // 裸跑 INSERT 再被 ROLLBACK 报错，保持与旧逻辑「写失败不落半截」一致。
                    buf.clear();
                    continue;
                }
                {
                    let mut stmt = match c.prepare_cached(
                        "INSERT INTO call_history (ts,gid,provider,model,account,stream,ms,ok,note,protocol,req_model,real_model,status,ttft_ms,prompt_tokens,completion_tokens,cached_tokens,client_key,proxy,attempt,err_kind,cost_usd,total_ms,gen_ms,gen_tps,recovered,site_host,site) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28)",
                    ) {
                        Ok(s) => s,
                        Err(_) => {
                            let _ = c.execute_batch("ROLLBACK");
                            buf.clear();
                            continue;
                        }
                    };
                    for row in buf.drain(..) {
                        let r = &row.rec;
                        let _ = stmt.execute(params![
                            r.ts as i64,
                            r.gid,
                            row.provider,
                            r.model,
                            r.account,
                            if r.stream { 1 } else { 0 },
                            r.ms as i64,
                            if r.ok { 1 } else { 0 },
                            r.note,
                            r.protocol,
                            r.req_model,
                            r.real_model,
                            r.status as i64,
                            r.ttft_ms as i64,
                            r.prompt_tokens as i64,
                            r.completion_tokens as i64,
                            r.cached_tokens as i64,
                            r.client_key,
                            r.proxy,
                            r.attempt as i64,
                            r.err_kind,
                            row.cost_usd,
                            r.total_ms as i64,
                            r.gen_ms as i64,
                            r.gen_tps as f64,
                            if r.recovered { 1 } else { 0 },
                            r.site_host,
                            r.site,
                        ]);
                        written += 1;
                    }
                }
                // 每写满约 512 行修剪一次，避免逐批查 MAX(id)
                if v653_should_trim_rows(max_rows, written) {
                    let _ = c.execute(
                        "DELETE FROM call_history WHERE id <= (SELECT MAX(id) FROM call_history) - ?1",
                        params![max_rows as i64],
                    );
                }
                if c.execute_batch("COMMIT").is_err() {
                    // 提交失败（只读/磁盘满/锁冲突）：回滚整批，避免事务悬挂后
                    // 下一轮 `BEGIN IMMEDIATE` 报 "cannot start a transaction within a transaction"。
                    let _ = c.execute_batch("ROLLBACK");
                }
            }
        });
    }

    fn db_path(&self) -> PathBuf {
        self.cfg_dir.join("call_history.db")
    }

    /// 分页查询（含汇总）。未启用时返回空集。
    pub fn query(&self, p: &CallHistQuery) -> Value {
        if !self.is_enabled() {
            return empty_page(false);
        }
        let db_path = self.db_path();
        if !db_path.is_file() {
            return empty_page(true);
        }
        let Ok(conn) = open_ro(&db_path) else {
            return json!({"ok": false, "error": "打开 call_history.db 失败"});
        };
        // v0.2.667：旧版 call_history.db 可能还没有 site_host/site 两列（只在写入端首次
        // init_db 时才 ALTER）。读路径必须以只读连接兼容旧库，否则 SELECT 失败会让
        // 整页明细/汇总凭空变空。
        let has_site = callhist_has_site_cols(&conn);
        let (where_sql, binds) = build_where(p, has_site);
        let args = bind_refs(&binds);

        let total: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM call_history {where_sql}"),
                args.as_slice(),
                |r| r.get(0),
            )
            .unwrap_or(0);

        let summary = {
            let sql = format!(
                "SELECT COUNT(*), COALESCE(SUM(ok),0), COALESCE(SUM(CASE WHEN ok=0 THEN 1 ELSE 0 END),0),
                        COALESCE(AVG(ms),0),
                        COALESCE(AVG(CASE WHEN ok=1 AND stream=1 AND ttft_ms>0 THEN ttft_ms END),0),
                        COALESCE(SUM(prompt_tokens),0), COALESCE(SUM(completion_tokens),0),
                        COALESCE(SUM(cached_tokens),0), COALESCE(SUM(cost_usd),0.0),
                        COALESCE(AVG(CASE WHEN ok=1 THEN ms END),0),
                        COALESCE(AVG(CASE WHEN ok=1 AND gen_tps>0 THEN gen_tps END),0),
                        COALESCE(SUM(CASE WHEN ok=1 AND recovered=1 THEN 1 ELSE 0 END),0),
                        COALESCE(AVG(CASE WHEN ok=1 AND stream=1 AND ttft_ms>0 THEN ttft_ms END),0),
                        COALESCE(AVG(CASE WHEN ttft_ms>0 THEN ttft_ms ELSE ms END),0)
                 FROM call_history {where_sql}"
            );
            conn.query_row(&sql, args.as_slice(), |r| {
                // v0.2.507：SQLite 的 AVG/SUM 浮点聚合可被外部写入的 ±Inf / NaN 污染，
                // serde_json 会把非有限值变成 null；summary 浮点列统一归一到有限数（旧有限值不变）。
                Ok(json!({
                    "total": r.get::<_, i64>(0)?,
                    "ok": r.get::<_, i64>(1)?,
                    "fail": r.get::<_, i64>(2)?,
                    "fail_attempts": r.get::<_, i64>(2)?,
                    "attempts": r.get::<_, i64>(0)?,
                    "avg_ms": finite_or_zero(r.get::<_, f64>(3)?),
                    "ttft_avg_ms": finite_or_zero(r.get::<_, f64>(4)?),
                    "prompt_tokens": r.get::<_, i64>(5)?,
                    "completion_tokens": r.get::<_, i64>(6)?,
                    "cached_tokens": r.get::<_, i64>(7)?,
                    "cost_usd": finite_or_zero(r.get::<_, f64>(8)?),
                    "ok_avg_ms": finite_or_zero(r.get::<_, f64>(9)?),
                    "gen_tps_avg": finite_or_zero(r.get::<_, f64>(10)?),
                    "recovered": r.get::<_, i64>(11)?,
                    "ttft_stream_avg_ms": finite_or_zero(r.get::<_, f64>(12)?),
                    // v0.2.500：新增 legacy 首字均值与成功率，字段与 /api/calls、/api/stats.summary 对齐。
                    "ttft_legacy_avg_ms": finite_or_zero(r.get::<_, f64>(13)?),
                }))
            })
            .unwrap_or_else(|_| empty_summary())
        };

        // v0.2.487：成功耗时（t2s）分位：只统计 ok=1 的请求，按 ms 排序后取 p50/p90/p95/p99。
        let mut summary = summary;
        let ok_where = if where_sql.is_empty() {
            "WHERE ok=1".to_string()
        } else {
            format!("{where_sql} AND ok=1")
        };
        let mut lats: Vec<u64> = Vec::new();
        // 取最近 5 万条成功样本（按自增 id 倒序），再排序取分位。
        // 旧写法 `ORDER BY ms DESC LIMIT 50000` 在超过 5 万条时只留下最慢的一批，分位会偏高。
        // v0.2.505：按 `total_ms > 0 ? total_ms : ms` 取样本（total_ms 是请求级端到端
        // 耗时，ms 只是本次尝试耗时；老库 total_ms 默认 0 自动回退到 ms，口径向后兼容）。
        if let Ok(mut stmt) = conn.prepare(&format!(
            "SELECT CASE WHEN total_ms > 0 THEN total_ms ELSE ms END AS lat FROM call_history {ok_where} ORDER BY id DESC LIMIT 50000"
        )) {
            if let Ok(it) = stmt.query_map(args.as_slice(), |r| r.get::<_, i64>(0)) {
                lats = it.flatten().filter(|v| *v > 0).map(|v| v as u64).collect();
            }
        }
        lats.sort_unstable();
        let pct_at = |p: f64| -> u64 { nearest_rank_pct(&lats, p) };
        let ok_n = lats.len() as u64;
        let t2s_p50 = pct_at(50.0);
        let t2s_p90 = pct_at(90.0);
        let t2s_p95 = pct_at(95.0);
        let recovered = summary.get("recovered").and_then(Value::as_i64).unwrap_or(0);
        let fail_n = summary.get("fail").and_then(Value::as_i64).unwrap_or(0);
        let ok_i = summary.get("ok").and_then(Value::as_i64).unwrap_or(0);
        let total_i = summary.get("total").and_then(Value::as_i64).unwrap_or(0);
        // v0.2.505：恢复率分母用饱和加，避免极端合计时 i64 相加溢出（debug 下 panic）。
        let recovery_rate = recovery_rate_pct(recovered, fail_n);
        // v0.2.511：与 ledger/admin 同口径，对外成功率/失败率基于非负计数并按 total 对齐
        // （外部写入异常行 ok>total 时不再出现 >100% 或 succeed+fail 超 100）。
        let (success_pct, fail_pct_eff) = summary_pct_pair(ok_i, fail_n, total_i);
        if let Some(o) = summary.as_object_mut() {
            // v0.2.516：fail_attempts 与 fail_pct 同源——异常库 fail 列超过 total 剩余空间时
            // 夹到 total-ok，保证 fail_attempts 与 fail_pct 口径一致；正常数据不变。
            let fail_eff = v641_fail_attempts_eff(ok_i, fail_n, total_i);
            o.insert("fail_attempts".into(), json!(fail_eff));
            o.insert("success_pct".into(), json!(success_pct));
            o.insert("fail_pct".into(), json!(fail_pct_eff));
            o.insert("t2s_p50_ms".into(), json!(t2s_p50));
            o.insert("t2s_p90_ms".into(), json!(t2s_p90));
            o.insert("t2s_p95_ms".into(), json!(t2s_p95));
            o.insert("t2s_p99_ms".into(), json!(pct_at(99.0)));
            o.insert("ok_n".into(), json!(ok_n));
            o.insert("recovery_rate_pct".into(), json!((recovery_rate * 10.0).round() / 10.0));
        }

        let limit = p.limit.clamp(1, 500) as i64;
        // usize::MAX 直接 as i64 会回绕成 -1；先饱和到 i64::MAX。
        // v0.2.592：饱和口径抽到 v592_offset_as_i64，常规值逐值不变。
        let offset = v592_offset_as_i64(p.offset);
        let rows: Vec<Value> = {
            let site_sel = callhist_site_select(has_site);
            let sql = format!(
                "SELECT id,ts,gid,provider,model,account,stream,ms,ok,note,protocol,req_model,real_model,status,ttft_ms,prompt_tokens,completion_tokens,cached_tokens,client_key,proxy,attempt,err_kind,cost_usd,total_ms,gen_ms,gen_tps,recovered,{site_sel}
                 FROM call_history {where_sql} ORDER BY id DESC LIMIT {limit} OFFSET {offset}"
            );
            match conn.prepare(&sql) {
                Ok(mut stmt) => {
                    let iter = stmt.query_map(args.as_slice(), row_to_json);
                    match iter {
                        Ok(it) => it.flatten().collect(),
                        Err(_) => Vec::new(),
                    }
                }
                Err(_) => Vec::new(),
            }
        };

        let providers = distinct_providers(&conn);

        json!({
            "ok": true,
            "enabled": true,
            "total": total,
            "summary": summary,
            "rows": rows,
            "providers": providers,
        })
    }

    /// 导出 CSV（受 `limit` 限制，默认最多 5 万行）。
    ///
    /// v0.2.504：补上 `OFFSET`（与历史分页口径一致；`offset=0` 时与旧行为逐字节一致），
    /// 避免 `offset` 参数在导出路径被静默忽略。
    pub fn export_csv(&self, p: &CallHistQuery) -> String {
        let mut out = String::from(
            "ts,time,gid,provider,model,account,stream,ms,ok,status,protocol,req_model,real_model,ttft_ms,prompt_tokens,completion_tokens,cached_tokens,client_key,proxy,attempt,err_kind,cost_usd,total_ms,gen_ms,gen_tps,recovered,note\n",
        );
        if !self.is_enabled() {
            return out;
        }
        let db_path = self.db_path();
        if !db_path.is_file() {
            return out;
        }
        let Ok(conn) = open_ro(&db_path) else {
            return out;
        };
        let has_site = callhist_has_site_cols(&conn);
        let (where_sql, binds) = build_where(p, has_site);
        let args = bind_refs(&binds);
        let limit = p.limit.clamp(1, 50_000) as i64;
        // usize::MAX 直接 as i64 会回绕成 -1；先饱和到 i64::MAX（与 query 一致）。
        // v0.2.592：复用 v592_offset_as_i64，query 与 export 同一口径。
        let offset = v592_offset_as_i64(p.offset);
        let site_sel = callhist_site_select(has_site);
        let sql = format!(
            "SELECT id,ts,gid,provider,model,account,stream,ms,ok,note,protocol,req_model,real_model,status,ttft_ms,prompt_tokens,completion_tokens,cached_tokens,client_key,proxy,attempt,err_kind,cost_usd,total_ms,gen_ms,gen_tps,recovered,{site_sel}
             FROM call_history {where_sql} ORDER BY id DESC LIMIT {limit} OFFSET {offset}"
        );
        if let Ok(mut stmt) = conn.prepare(&sql) {
            if let Ok(iter) = stmt.query_map(args.as_slice(), row_to_json) {
                for r in iter.flatten() {
                    out.push_str(&csv_line(&r));
                    out.push('\n');
                }
            }
        }
        out
    }

    /// 清空全部历史。
    pub fn clear(&self) -> Result<(), String> {
        let db_path = self.db_path();
        if !db_path.is_file() {
            return Ok(());
        }
        let conn =
            Connection::open(&db_path).map_err(|e| format!("打开 call_history.db 失败: {e}"))?;
        conn.execute("DELETE FROM call_history", [])
            .map_err(|e| format!("清空失败: {e}"))?;
        Ok(())
    }

    /// 当前已存行数（面板展示用）。
    pub fn row_count(&self) -> u64 {
        if !self.is_enabled() {
            return 0;
        }
        let db_path = self.db_path();
        if !db_path.is_file() {
            return 0;
        }
        open_ro(&db_path)
            .ok()
            .and_then(|c| {
                c.query_row("SELECT COUNT(*) FROM call_history", [], |r| r.get::<_, i64>(0))
                    .ok()
            })
            .unwrap_or(0) as u64
    }
}

/// v0.2.507：把 SQLite 读出的浮点值归一为有限数（非有限 → 0.0），提升为模块级以便
/// `row_to_json` 与 `query` 的 summary 共用（旧有限值原样返回）。
fn finite_or_zero(v: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

fn row_to_json(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    // v0.2.506：f64 列来自 SQLite，可能被外部工具写入 ±Inf（serde_json 会把它变成 null，
    // 让前端拿到 null 而不是数字）。非有限值统一归零，保持字段恒为有限数字。
    // v0.2.523：外部工具/旧库可能把数值列写成 TEXT、把文本列写成 NULL（或类型不符），
    // 旧写法 `?` 会让整行读取失败并被 `flatten()` 静默丢弃。这里逐列兜底默认值：
    // 正常行逐字段不变，异常行尽量保留而不是从列表/导出里凭空消失。
    let text = |i: usize| r.get::<_, String>(i).unwrap_or_default();
    let int = |i: usize| r.get::<_, i64>(i).unwrap_or(0);
    let real = |i: usize| finite_or_zero(r.get::<_, f64>(i).unwrap_or(0.0));
    Ok(json!({
        // §4.71：`id` 是 SQLite 的 AUTOINCREMENT 主键，稳定且单调。前端表格用它
        // 当 `key`（展开行 / 已复制标记的身份），替换掉「数组下标」——
        // 下标在「最新在前」的列表里每插一条就整体后移，展开状态会跳到别的行上。
        // CSV 导出不加这一列（导出格式保持向后兼容，下游脚本按表头取列）。
        "id": int(0),
        "ts": int(1),
        "gid": text(2),
        "provider": text(3),
        "model": text(4),
        "account": text(5),
        "stream": int(6) != 0,
        "ms": int(7),
        "ok": int(8) != 0,
        "note": text(9),
        "protocol": text(10),
        "req_model": text(11),
        "real_model": text(12),
        "status": int(13),
        "ttft_ms": int(14),
        "prompt_tokens": int(15),
        "completion_tokens": int(16),
        "cached_tokens": int(17),
        "client_key": text(18),
        "proxy": text(19),
        "attempt": int(20),
        "err_kind": text(21),
        "cost_usd": real(22),
        "total_ms": int(23),
        "gen_ms": int(24),
        "gen_tps": real(25),
        "recovered": int(26) != 0,
        "site_host": text(27),
        "site": text(28),
    }))
}

/// LIKE 模式字面量转义：`%` `_` `\` 按普通字符匹配，避免搜索词里的 `%`/`_`
/// 被当成通配符（旧写法 `q=%` 会匹配所有记录）。配合 SQL 里的 `ESCAPE '\'`。
fn like_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// v0.2.667：只读连接上探测旧库是否已有 `site_host`/`site` 列（表不存在时同样 false）。
fn callhist_has_site_cols(conn: &Connection) -> bool {
    conn.prepare("SELECT site_host, site FROM call_history LIMIT 0")
        .is_ok()
}

/// v0.2.667：明细查询投影里的站点列；旧库缺列时补空串占位，保证 `row_to_json` 列下标不变。
fn callhist_site_select(has_site: bool) -> &'static str {
    if has_site {
        "site_host,site"
    } else {
        "'' AS site_host,'' AS site"
    }
}

fn build_where(p: &CallHistQuery, has_site: bool) -> (String, Vec<rusqlite::types::Value>) {
    let mut wheres: Vec<String> = Vec::new();
    let mut binds: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(v) = p.from {
        let n = binds.len() + 1;
        // 超过 i64::MAX 的 u64 直接 as i64 会变负数（反向过滤所有记录）；饱和到 i64::MAX。
        wheres.push(format!("ts >= ?{n}"));
        binds.push(rusqlite::types::Value::Integer(
            v.min(i64::MAX as u64) as i64,
        ));
    }
    if let Some(v) = p.to {
        let n = binds.len() + 1;
        wheres.push(format!("ts <= ?{n}"));
        binds.push(rusqlite::types::Value::Integer(
            v.min(i64::MAX as u64) as i64,
        ));
    }
    // v0.2.506：provider/account/model 绑定前 trim 首尾空白（trim 后为空视为不过滤）；
    // 旧写法 `" api.openai.com "` 精确匹配 provider 永远不中。
    if let Some(v) = p
        .provider
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let n = binds.len() + 1;
        wheres.push(format!("provider = ?{n}"));
        binds.push(rusqlite::types::Value::Text(v.to_string()));
    }
    if let Some(v) = p
        .account
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let n = binds.len() + 1;
        wheres.push(format!("account LIKE ?{n} ESCAPE '\\'"));
        binds.push(rusqlite::types::Value::Text(format!(
            "%{}%",
            like_escape(v)
        )));
    }
    if let Some(v) = p.model.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let n = binds.len() + 1;
        wheres.push(format!(
            "(model LIKE ?{n} ESCAPE '\\' OR req_model LIKE ?{n} ESCAPE '\\' OR real_model LIKE ?{n} ESCAPE '\\')"
        ));
        binds.push(rusqlite::types::Value::Text(format!(
            "%{}%",
            like_escape(v)
        )));
    }
    if let Some(v) = p.status {
        let n = binds.len() + 1;
        wheres.push(format!("status = ?{n}"));
        binds.push(rusqlite::types::Value::Integer(v as i64));
    }
    // v0.2.504：`/api/calls` 支持 protocol 过滤，持久化历史与导出此前漏了同一口径。
    // 大小写不敏感（SQLite LOWER 对 ASCII 协议名足够），空串视为不过滤。
    if let Some(v) = p.protocol.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let n = binds.len() + 1;
        wheres.push(format!("LOWER(protocol) = LOWER(?{n})"));
        binds.push(rusqlite::types::Value::Text(v.to_string()));
    }
    if p.only_fail {
        wheres.push("ok = 0".to_string());
    }
    if let Some(v) = p.q.clone().filter(|s| !s.trim().is_empty()) {
        let n = binds.len() + 1;
        // 判空用的是 trim 后的串，绑定也必须用 trim 后的串：旧写法绑 `% 原文 %`
        // 会把首尾空格带进 LIKE，导致搜索框" foo "永远搜不到。
        // v0.2.506：转义 LIKE 通配符（与 /api/calls 的按字面量 contains 口径一致）。
        let v = like_escape(v.trim());
        // v0.2.667：旧库缺 site_host/site 列时不把这两列写进 WHERE，避免 q 搜索整页失败。
        if has_site {
            wheres.push(format!(
                "(model LIKE ?{n} ESCAPE '\\' OR req_model LIKE ?{n} ESCAPE '\\' OR real_model LIKE ?{n} ESCAPE '\\' OR account LIKE ?{n} ESCAPE '\\' OR provider LIKE ?{n} ESCAPE '\\' OR note LIKE ?{n} ESCAPE '\\' OR gid LIKE ?{n} ESCAPE '\\' OR site LIKE ?{n} ESCAPE '\\' OR site_host LIKE ?{n} ESCAPE '\\')"
            ));
        } else {
            wheres.push(format!(
                "(model LIKE ?{n} ESCAPE '\\' OR req_model LIKE ?{n} ESCAPE '\\' OR real_model LIKE ?{n} ESCAPE '\\' OR account LIKE ?{n} ESCAPE '\\' OR provider LIKE ?{n} ESCAPE '\\' OR note LIKE ?{n} ESCAPE '\\' OR gid LIKE ?{n} ESCAPE '\\')"
            ));
        }
        binds.push(rusqlite::types::Value::Text(format!("%{v}%")));
    }
    let sql = if wheres.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", wheres.join(" AND "))
    };
    (sql, binds)
}

fn bind_refs(binds: &[rusqlite::types::Value]) -> Vec<&dyn ToSql> {
    binds.iter().map(|v| v as &dyn ToSql).collect()
}

fn distinct_providers(conn: &Connection) -> Vec<String> {
    let mut out = Vec::new();
    // v0.2.512：计数并列时按 provider 升序做二级键，避免同计数商家的顺序随 SQLite 计划漂移。
    if let Ok(mut stmt) = conn.prepare(
        "SELECT provider FROM call_history GROUP BY provider ORDER BY COUNT(*) DESC, provider ASC LIMIT 200",
    ) {
        if let Ok(it) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            out = it.flatten().collect();
        }
    }
    out
}

fn open_ro(db_path: &Path) -> Result<Connection, String> {
    Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    )
    .map_err(|e| format!("打开 call_history.db 失败: {e}"))
}

/// v0.2.592：把明细查询 / CSV 导出的 `offset` 饱和转换为 SQLite `i64`。
/// 与旧内联式 `p.offset.min(i64::MAX as usize) as i64` 逐值一致；超大值封顶 `i64::MAX`
/// 而非回绕成负数（SQLite 把负 OFFSET 当 0，会悄悄返回第一页）。
fn v592_offset_as_i64(offset: usize) -> i64 {
    offset.min(i64::MAX as usize) as i64
}

/// v0.2.641：summary 的 `fail_attempts` 有效值（纯函数）。
///
/// 与旧内联式 `if total_i > 0 { fail_n.max(0).min(total_i - ok_i.max(0).min(total_i)) } else { fail_n.max(0) }`
/// 全 i64 域逐位一致：`total_i > 0` 时 `ok_i.max(0).min(total_i)` 落在 `[0, total_i]`，故 `total_i - ...`
/// 不会下溢（无需饱和减，也不改变任何输入的结果）；`total_i <= 0` 时只取 `fail_n.max(0)`。
fn v641_fail_attempts_eff(ok_i: i64, fail_n: i64, total_i: i64) -> i64 {
    if total_i > 0 {
        fail_n.max(0).min(total_i - ok_i.max(0).min(total_i))
    } else {
        fail_n.max(0)
    }
}

/// v0.2.653：写满约 512 行时是否修剪一次历史（纯函数）。
///
/// 与旧内联式 `max_rows > 0 && written % 512 == 0` 全 u64 域逐位一致：
/// `max_rows == 0` 表示不修剪；`written` 为 0 时 `0 % 512 == 0` 成立，旧式在
/// `max_rows > 0` 时同样为真（但写入循环内 `written` 自增后才判定，实际不会为 0）。
fn v653_should_trim_rows(max_rows: u64, written: u64) -> bool {
    max_rows > 0 && written % 512 == 0
}

/// v0.2.511：调用历史 summary 的成功率/失败率百分比（0–100，1 位小数）。
/// 把异常行（ok>total / 负数）夹到 `[0, total]`，保证两者之和不超过 100，
/// 与 `ledger::ok_pct_of`、`admin::CallSummaryAcc` 口径一致。
fn summary_pct_pair(ok_i: i64, fail_n: i64, total_i: i64) -> (f64, f64) {
    let total = total_i.max(0);
    let ok = ok_i.max(0).min(total);
    let fail = fail_n.max(0).min(total.saturating_sub(ok));
    let pct = |n: i64| -> f64 {
        if total > 0 {
            (n as f64 * 1000.0 / total as f64).round() / 10.0
        } else {
            0.0
        }
    };
    (pct(ok), pct(fail))
}

/// 抢救恢复率（0–100，1 位小数）：`recovered` 为被前序失败救回的成功数，
/// `fail` 为最终失败数；分母 = recovered + fail（与 `admin::CallSummaryAcc`、
/// `history::RouteMetric` 的 recovery_rate_pct 同口径，饱和加避免 i64 溢出）。
fn recovery_rate_pct(recovered: i64, fail: i64) -> f64 {
    let rec = recovered.max(0) as u64;
    let den = rec.saturating_add(fail.max(0) as u64);
    if den == 0 {
        0.0
    } else {
        ((rec as f64 * 1000.0 / den as f64).round()) / 10.0
    }
}

fn empty_summary() -> Value {
    json!({
        "total": 0, "ok": 0, "fail": 0, "fail_attempts": 0, "attempts": 0, "avg_ms": 0.0, "ttft_avg_ms": 0.0,
        "prompt_tokens": 0, "completion_tokens": 0, "cached_tokens": 0, "cost_usd": 0.0,
        "ok_avg_ms": 0.0, "gen_tps_avg": 0.0, "recovered": 0, "ttft_stream_avg_ms": 0.0,
        "ttft_legacy_avg_ms": 0.0, "success_pct": 0.0, "fail_pct": 0.0,
        "t2s_p50_ms": 0, "t2s_p90_ms": 0, "t2s_p95_ms": 0, "t2s_p99_ms": 0,
        "ok_n": 0, "recovery_rate_pct": 0.0
    })
}

fn empty_page(enabled: bool) -> Value {
    json!({
        "ok": true, "enabled": enabled, "rows": [], "total": 0,
        "summary": empty_summary(), "providers": []
    })
}

/// 近邻秩百分位（`p` 取 0–100，口径同 `history::RouteMetric::percentile_sorted`）：
/// 空样本返回 0，`idx = ceil(p/100 * n) - 1` 并夹到 `n-1`，单元素返回该元素本身。
fn nearest_rank_pct(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    // v0.2.505：NaN / 负值 / 0 百分位夹到首个元素，+Inf / >=100 夹到末元素
    // （与 history::RouteMetric::percentile_sorted 同口径；旧写法 NaN as usize == 0
    // 会返回最小值看似正常，+Inf 也靠 saturating_sub 碰巧兜住，这里显式处理更稳）。
    if p.is_nan() || p <= 0.0 {
        return sorted[0];
    }
    if p >= 100.0 {
        return sorted[sorted.len() - 1];
    }
    let n = sorted.len();
    sorted[v583_nearest_rank_index(n, p)]
}

/// v0.2.583：把 nearest_rank_pct 的内联下标公式抽成纯函数并加边界守卫。
/// 有限且 0 < p < 100 时与 `((p / 100.0 * n as f64).ceil() as usize).saturating_sub(1).min(n - 1)`
/// 逐位一致；n == 0 / 非有限 / <=0 返回安全下标 0，>=100 返回末位 n - 1。
fn v583_nearest_rank_index(n: usize, p: f64) -> usize {
    if n == 0 || !p.is_finite() || p <= 0.0 {
        return 0;
    }
    if p >= 100.0 {
        return n - 1;
    }
    ((p / 100.0 * n as f64).ceil() as usize)
        .saturating_sub(1)
        .min(n - 1)
}

/// 把调用记录的毫秒时间戳格式化为本地 `YYYY-MM-DD HH:MM:SS`（CSV `time` 列用）。
fn fmt_ts_local(ts_ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ts_ms)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}

fn csv_escape(s: &str) -> String {
    // 含 CR 也必须加引号（Excel / 严格 RFC 4180 解析器会把裸 CR 当成截断）。
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// CSV 公式注入防护（OWASP）：以 `= + - @ \t \r` 开头的自由文本字段（错误信息、
/// 备注、模型名等来自上游/配置的不可信内容）在 Excel/WPS 打开会被当公式执行。
/// 仅在字段开头插入单引号；数字/布尔列不经过本函数，正常值逐字节不变。
fn csv_formula_guard(s: &str) -> String {
    // v0.2.537：OWASP 公式注入的起始字符还包含换行 `\n`（单元格内换行后接公式），
    // 一并加单引号；正常文本（不以这些字符开头）逐字节不变。
    if s.starts_with(['=', '+', '-', '@', '\t', '\r', '\n']) {
        format!("'{}", s)
    } else {
        s.to_string()
    }
}

fn csv_line(r: &Value) -> String {
    let g = |k: &str| -> String {
        r.get(k)
            .map(|v| match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .unwrap_or_default()
    };
    let ts = r.get("ts").and_then(Value::as_i64).unwrap_or(0);
    // ts 是毫秒时间戳（1_700_000_000_000 级）；旧实现当秒传给 from_timestamp 会得到空字符串。
    let time = fmt_ts_local(ts);
    let b = |k: &str| r.get(k).and_then(Value::as_bool).unwrap_or(false);
    let n = |k: &str| r.get(k).and_then(Value::as_i64).unwrap_or(0).to_string();
    // v0.2.506：非有限浮点（NaN/Inf/外部写入的 ±Inf 经 json 变成 null）导出为零，
    // 避免 Excel/WPS 把 "inf"/"NaN" 当文本或报错；有限值输出与旧版逐字节一致。
    let cost = r
        .get("cost_usd")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .unwrap_or(0.0);
    let tps = r
        .get("gen_tps")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite());
    let tps_str = match tps {
        // 走 serde_json 序列化保持与旧版 `Value::to_string()` 逐字节一致（4.0 → "4.0"）。
        Some(v) => serde_json::to_string(&v).unwrap_or_else(|_| "0.0".to_string()),
        None => "0.0".to_string(),
    };
    // 自由文本列走公式注入防护；数值/布尔列与 time 不经过它（正常数据逐字节不变）。
    let t = |k: &str| csv_formula_guard(&g(k));
    [
        ts.to_string(),
        time,
        t("gid"),
        t("provider"),
        t("model"),
        t("account"),
        b("stream").to_string(),
        n("ms"),
        b("ok").to_string(),
        n("status"),
        t("protocol"),
        t("req_model"),
        t("real_model"),
        n("ttft_ms"),
        n("prompt_tokens"),
        n("completion_tokens"),
        n("cached_tokens"),
        t("client_key"),
        t("proxy"),
        n("attempt"),
        t("err_kind"),
        format!("{:.6}", cost),
        n("total_ms"),
        n("gen_ms"),
        tps_str,
        b("recovered").to_string(),
        t("note"),
    ]
    .into_iter()
    .map(|s| csv_escape(&s))
    .collect::<Vec<_>>()
    .join(",")
}

/// 查询参数。
#[derive(Clone, Debug, Deserialize)]
pub struct CallHistQuery {
    #[serde(default)]
    pub from: Option<u64>,
    #[serde(default)]
    pub to: Option<u64>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub status: Option<u16>,
    /// v0.2.504：协议过滤（chat / responses / anthropic / gemini …，大小写不敏感）。
    #[serde(default)]
    pub protocol: Option<String>,
    #[serde(default)]
    pub only_fail: bool,
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: usize,
    #[serde(default)]
    pub offset: usize,
}

// v0.2.504：此前 `derive(Default)` 让 `CallHistQuery::default().limit == 0`，与 serde 缺省
// 的 `default_limit()`(=100) 不一致——经由 JSON 缺省 limit 会变成 1（clamp 下限）。
// 手写 Default 对齐反序列化口径（limit=100, offset=0）。
impl Default for CallHistQuery {
    fn default() -> Self {
        Self {
            from: None,
            to: None,
            provider: None,
            account: None,
            model: None,
            status: None,
            protocol: None,
            only_fail: false,
            q: None,
            limit: default_limit(),
            offset: 0,
        }
    }
}

fn default_limit() -> usize {
    100
}

fn init_db(db_path: &Path) -> Result<Connection, String> {
    let conn = Connection::open(db_path).map_err(|e| format!("打开 call_history.db 失败: {e}"))?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         CREATE TABLE IF NOT EXISTS call_history (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             ts INTEGER NOT NULL,
             gid TEXT NOT NULL,
             provider TEXT NOT NULL,
             model TEXT NOT NULL,
             account TEXT NOT NULL,
             stream INTEGER NOT NULL,
             ms INTEGER NOT NULL,
             ok INTEGER NOT NULL,
             note TEXT NOT NULL,
             protocol TEXT NOT NULL,
             req_model TEXT NOT NULL,
             real_model TEXT NOT NULL,
             status INTEGER NOT NULL,
             ttft_ms INTEGER NOT NULL,
             prompt_tokens INTEGER NOT NULL,
             completion_tokens INTEGER NOT NULL,
             cached_tokens INTEGER NOT NULL,
             client_key TEXT NOT NULL,
             proxy TEXT NOT NULL,
             attempt INTEGER NOT NULL,
             err_kind TEXT NOT NULL,
             cost_usd REAL NOT NULL,
             total_ms INTEGER NOT NULL DEFAULT 0,
             gen_ms INTEGER NOT NULL DEFAULT 0,
             gen_tps REAL NOT NULL DEFAULT 0,
             recovered INTEGER NOT NULL DEFAULT 0,
             site_host TEXT NOT NULL DEFAULT '',
             site TEXT NOT NULL DEFAULT ''
         );
         CREATE INDEX IF NOT EXISTS idx_callhist_ts ON call_history(ts DESC);
         CREATE INDEX IF NOT EXISTS idx_callhist_provider ON call_history(provider);
         CREATE INDEX IF NOT EXISTS idx_callhist_model ON call_history(model);",
    )
    .map_err(|e| format!("初始化 call_history 表失败: {e}"))?;
    // v0.2.487：老库补列（已存在时 ALTER 会报错，忽略即可）。
    for col in [
        "total_ms INTEGER NOT NULL DEFAULT 0",
        "gen_ms INTEGER NOT NULL DEFAULT 0",
        "gen_tps REAL NOT NULL DEFAULT 0",
        "recovered INTEGER NOT NULL DEFAULT 0",
        "site_host TEXT NOT NULL DEFAULT ''",
        "site TEXT NOT NULL DEFAULT ''",
    ] {
        let _ = conn.execute_batch(&format!("ALTER TABLE call_history ADD COLUMN {col};"));
    }
    Ok(conn)
}

/// v0.2.581：从 `chat_url` 提取商家主机名（纯函数，便于单测）。
///
/// 先 trim 首尾空白、空串不解析；解析失败或无主机返回 `None`；主机名先 trim 再剥 `www.`
/// 前缀，剥后为空（如 `https://www./v1`）同样返回 `None`。旧 `provider_of` 内联写法
/// 的等价抽取，常规输入返回逐字节相同的 `Some(host)`。
pub fn v581_provider_host(chat_url: Option<&str>) -> Option<String> {
    let u = chat_url.map(str::trim).filter(|s| !s.is_empty())?;
    let parsed = url::Url::parse(u).ok()?;
    let h = parsed.host_str()?;
    let host = h.trim().trim_start_matches("www.");
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

/// 由组 id 推导商家名：优先 `chat_url` 主机名，其次 gid。
pub fn provider_of(chat_url: Option<&str>, gid: &str) -> String {
    // v0.2.537：先 trim 掉空白；剥掉 `www.` 后若主机名为空（如 `https://www./v1`），
    // 回落 gid，而不是返回空商家名。
    // v0.2.581：主机名提取抽成 v581_provider_host（常规输入返回逐字节相同的主机名）。
    v581_provider_host(chat_url).unwrap_or_else(|| gid.to_string())
}

/// v0.2.666：用组信息补全调用记录的 `site_host`/`site`（已有值不覆盖）。
///
/// - `site_host` 优先取 `chat_url` 主机名，其次 `base_url` 主机名，均无则保持空串；
/// - `site` 优先组名（trim 后非空），其次组 id，无组信息时回落记录自身的 `gid`。
fn v666_apply_site(
    rec: &mut CallRecord,
    group_id: Option<&str>,
    group_name: Option<&str>,
    chat_url: Option<&str>,
    base_url: Option<&str>,
) {
    if rec.site_host.is_empty() {
        if let Some(h) = v581_provider_host(chat_url)
            .or_else(|| v581_provider_host(base_url))
        {
            rec.site_host = h;
        }
    }
    if rec.site.is_empty() {
        let name = group_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(n) = name {
            rec.site = n;
        } else if let Some(id) = group_id.map(str::trim).filter(|s| !s.is_empty()) {
            rec.site = id.to_string();
        } else {
            rec.site = rec.gid.clone();
        }
    }
}

/// 统一入口：写入内存热环（200 条）+ 可选持久化历史。
///
/// 所有 relay/sub_relay 的 `push_call` 都走这里，保证两条通道一致。
pub fn push(ctx: &crate::app::Ctx, mut rec: CallRecord) {
    if rec.site_host.is_empty() || rec.site.is_empty() {
        let snap = ctx.registry.snapshot();
        match snap.group(&rec.gid) {
            Some(g) => v666_apply_site(
                &mut rec,
                Some(&g.id),
                g.cfg.name.as_deref(),
                Some(&g.chat_url),
                g.cfg.base_url.as_deref(),
            ),
            None => v666_apply_site(&mut rec, None, None, None, None),
        }
    }
    ctx.state.push_call(rec.clone());
    if !ctx.callhist.is_enabled() {
        return;
    }
    let provider = if gw_runtime::subscriptions::ALL_PROVIDERS.contains(&rec.gid.as_str()) {
        rec.gid.clone()
    } else if let Some(g) = ctx.registry.snapshot().group(&rec.gid) {
        provider_of(Some(&g.chat_url), &rec.gid)
    } else {
        rec.gid.clone()
    };
    record_call(&ctx.callhist, &ctx.ledger, rec, provider);
}

/// 写入一次调用：补商家名、按真实模型名估算成本，再推入通道。
/// 未启用时立刻返回，调用方无需判断。
pub fn record_call(
    store: &Arc<CallHistStore>,
    ledger: &Arc<crate::ledger::LedgerStore>,
    mut rec: CallRecord,
    provider: String,
) {
    if !store.is_enabled() {
        return;
    }
    if rec.ts == 0 {
        rec.ts = now_millis();
    }
    let priced_model = if rec.real_model.is_empty() {
        rec.model.clone()
    } else {
        rec.real_model.clone()
    };
    let cost = ledger.estimate_cost_usd(
        &priced_model,
        rec.prompt_tokens,
        rec.completion_tokens,
        rec.cached_tokens,
    );
    store.record(rec, provider, cost);
}

/// v0.2.678：调用通道拆分：网关直连（8787 / 普通组）与反代（订阅池）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallChannel {
    Gateway,
    Relay,
}

/// v0.2.678：按记录 `gid` / `provider` 归类调用通道（纯函数）。
///
/// 订阅池反代记录在 `callhist::push` 写入时 `gid=provider id` 且 `provider=provider id`；
/// 任一字段（trim 后、ASCII 忽略大小写）命中 `ALL_PROVIDERS` 即视为 `Relay`，其余归
/// `Gateway`（8787 网关直连）。空串 / 非 provider 原样归网关，不 panic、无算术溢出。
pub(crate) fn v678_call_channel(gid: &str, provider: &str) -> CallChannel {
    let is_provider = |raw: &str| {
        let t = raw.trim();
        !t.is_empty()
            && gw_runtime::subscriptions::ALL_PROVIDERS
                .iter()
                .any(|p| t.eq_ignore_ascii_case(p))
    };
    // v0.2.679：第三方 provider 插件（zcode / copilot / minimax-design 等）在
    // sub_relay::try_dispatch_provider 写调用记录时 `gid` 为插件 key
    // （形如 `@scope/pkg|zcode` 或 `pkg|provider`），不在 ALL_PROVIDERS 里。
    // 其 `|` 后缀为插件 provider id，归反代通道，避免把插件调用混进 8787 统计。
    let is_plugin_key = |raw: &str| {
        let t = raw.trim();
        let Some((head, tail)) = t.rsplit_once('|') else {
            return false;
        };
        !head.trim().is_empty() && !tail.trim().is_empty()
    };
    if is_provider(gid) || is_provider(provider) || is_plugin_key(gid) || is_plugin_key(provider) {
        CallChannel::Relay
    } else {
        CallChannel::Gateway
    }
}

/// v0.2.678：单通道今日调用累计（整数累加，最后统一舍入，避免浮点累积误差）。
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CallChannelAcc {
    pub attempts: u64,
    pub ok: u64,
    pub fail: u64,
    pub ms_sum: u128,
    pub ok_ms_sum: u128,
    pub ttft_stream_ms_sum: u128,
    pub ttft_stream_n: u64,
}

impl CallChannelAcc {
    fn add_one(&mut self, ok: bool, ms: u64, stream: bool, ttft_ms: u64) {
        self.attempts = self.attempts.saturating_add(1);
        self.ms_sum = self.ms_sum.saturating_add(ms as u128);
        if ok {
            self.ok = self.ok.saturating_add(1);
            self.ok_ms_sum = self.ok_ms_sum.saturating_add(ms as u128);
            // 与 `/api/calls` summary 的 `ttft_stream_avg_ms` 同口径：
            // 只统计成功、流式、ttft_ms>0 的样本。
            if stream && ttft_ms > 0 {
                self.ttft_stream_ms_sum =
                    self.ttft_stream_ms_sum.saturating_add(ttft_ms as u128);
                self.ttft_stream_n = self.ttft_stream_n.saturating_add(1);
            }
        } else {
            self.fail = self.fail.saturating_add(1);
        }
    }

    fn merge_from(&mut self, other: &Self) {
        self.attempts = self.attempts.saturating_add(other.attempts);
        self.ok = self.ok.saturating_add(other.ok);
        self.fail = self.fail.saturating_add(other.fail);
        self.ms_sum = self.ms_sum.saturating_add(other.ms_sum);
        self.ok_ms_sum = self.ok_ms_sum.saturating_add(other.ok_ms_sum);
        self.ttft_stream_ms_sum = self
            .ttft_stream_ms_sum
            .saturating_add(other.ttft_stream_ms_sum);
        self.ttft_stream_n = self.ttft_stream_n.saturating_add(other.ttft_stream_n);
    }
}

/// v0.2.678：今日调用双通道累计（gateway/8787 与 relay 分池，不混算）。
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TodayCallAcc {
    pub gateway: CallChannelAcc,
    pub relay: CallChannelAcc,
}

impl TodayCallAcc {
    /// 加入一条调用记录；通道由 `v678_call_channel` 判定。
    pub(crate) fn add_record(
        &mut self,
        gid: &str,
        provider: &str,
        ok: bool,
        ms: u64,
        stream: bool,
        ttft_ms: u64,
    ) {
        match v678_call_channel(gid, provider) {
            CallChannel::Gateway => self.gateway.add_one(ok, ms, stream, ttft_ms),
            CallChannel::Relay => self.relay.add_one(ok, ms, stream, ttft_ms),
        }
    }

    /// 两通道合并合计（只用于 `total` 展示，不反向污染 gateway/relay 字段）。
    pub(crate) fn total(&self) -> CallChannelAcc {
        let mut all = self.gateway.clone();
        all.merge_from(&self.relay);
        all
    }

    /// 输出今日调用统计 JSON：`gateway` / `gateway_8787` 与 `relay` / `total` 分字段。
    pub(crate) fn to_json(
        &self,
        date: &str,
        day_start_ms: u64,
        now_ms: u64,
        source: &str,
    ) -> Value {
        let elapsed_secs = now_ms.saturating_sub(day_start_ms) / 1000;
        let total = self.total();
        let gateway =
            v678_channel_call_json("gateway", "gateway_8787", &self.gateway, elapsed_secs);
        let relay = v678_channel_call_json("relay", "relay", &self.relay, elapsed_secs);
        let all = v678_channel_call_json("all", "all", &total, elapsed_secs);
        json!({
            "date": date,
            "day_start_ms": day_start_ms,
            "generated_ms": now_ms,
            "elapsed_secs": elapsed_secs,
            "source": source,
            "gateway": gateway.clone(),
            "gateway_8787": gateway,
            "relay": relay.clone(),
            "total": all.clone(),
            "all": all,
        })
    }
}

/// v0.2.678：求和均值保留 1 位小数；分母 0 或非有限结果回落 0.0。
pub(crate) fn v678_avg_1dp(sum: u128, n: u64) -> f64 {
    if n == 0 {
        return 0.0;
    }
    let v = ((sum as f64) / (n as f64) * 10.0).round() / 10.0;
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// v0.2.678：速率换算 `count * window_secs / elapsed_secs`，保留 2 位小数；
/// 已过秒数或窗口为 0 时回落 0.0，非有限结果回落 0.0。
pub(crate) fn v678_rate_per(count: u64, elapsed_secs: u64, window_secs: u64) -> f64 {
    if elapsed_secs == 0 || window_secs == 0 {
        return 0.0;
    }
    let v = ((count as f64) * (window_secs as f64) / (elapsed_secs as f64) * 100.0).round()
        / 100.0;
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// v0.2.678：单通道调用统计 JSON（`calls`/`attempts` 别名并存，命名与既有调用历史一致）。
pub(crate) fn v678_channel_call_json(
    scope: &str,
    label: &str,
    acc: &CallChannelAcc,
    elapsed_secs: u64,
) -> Value {
    json!({
        "scope": scope,
        "label": label,
        "calls": acc.attempts,
        "attempts": acc.attempts,
        "ok": acc.ok,
        "fail": acc.fail,
        "success_pct": crate::history::RouteMetric::pct(acc.ok, acc.attempts),
        "fail_pct": crate::history::RouteMetric::pct(acc.fail, acc.attempts),
        "avg_ms": v678_avg_1dp(acc.ms_sum, acc.attempts),
        "ok_avg_ms": v678_avg_1dp(acc.ok_ms_sum, acc.ok),
        "ttft_avg_ms": v678_avg_1dp(acc.ttft_stream_ms_sum, acc.ttft_stream_n),
        "ttft_stream_n": acc.ttft_stream_n,
        "req_per_min": v678_rate_per(acc.attempts, elapsed_secs, 60),
        "qps": v678_rate_per(acc.attempts, elapsed_secs, 1),
        "elapsed_secs": elapsed_secs,
    })
}

type TodayCallCacheEntry = (String, i64, u64, TodayCallAcc);

fn v678_today_cache() -> &'static std::sync::Mutex<Option<TodayCallCacheEntry>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<TodayCallCacheEntry>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

/// v0.2.678：只读查询 `call_history.db` 今日记录并按通道累计（2 秒微缓存）。
///
/// 旧库缺 `stream` / `ttft_ms` / `provider` 列时逐级降级到最少列，保证不因缺列整块为空。
pub(crate) fn today_call_acc_from_db(
    db_path: &Path,
    since_ms: i64,
    now_ms: u64,
) -> Option<TodayCallAcc> {
    let key_path = db_path.to_string_lossy().into_owned();
    let bucket = now_ms / 2000;
    if let Ok(g) = v678_today_cache().lock() {
        if let Some((p, s, b, acc)) = g.as_ref() {
            if *p == key_path && *s == since_ms && *b == bucket {
                return Some(acc.clone());
            }
        }
    }
    let acc = v678_read_today_call_acc(db_path, since_ms)?;
    if let Ok(mut g) = v678_today_cache().lock() {
        *g = Some((key_path, since_ms, bucket, acc.clone()));
    }
    Some(acc)
}

fn v678_read_today_call_acc(db_path: &Path, since_ms: i64) -> Option<TodayCallAcc> {
    let conn = open_ro(db_path).ok()?;
    let since = since_ms.max(0);
    let mut acc = TodayCallAcc::default();
    // 首选完整列（stream/ttft_ms 决定 ttft 口径）。
    if let Ok(mut stmt) = conn.prepare(
        "SELECT ts,gid,provider,ok,ms,stream,ttft_ms FROM call_history WHERE ts >= ?1",
    ) {
        if let Ok(rows) = stmt.query_map([since], |r| {
            Ok((
                r.get::<_, i64>(0).unwrap_or(0),
                r.get::<_, String>(1).unwrap_or_default(),
                r.get::<_, String>(2).unwrap_or_default(),
                r.get::<_, i64>(3).unwrap_or(0),
                r.get::<_, i64>(4).unwrap_or(0),
                r.get::<_, i64>(5).unwrap_or(0),
                r.get::<_, i64>(6).unwrap_or(0),
            ))
        }) {
            for (ts, gid, provider, ok, ms, stream, ttft) in rows.flatten() {
                if ts < since {
                    continue;
                }
                acc.add_record(
                    &gid,
                    &provider,
                    ok != 0,
                    if ms > 0 { ms as u64 } else { 0 },
                    stream != 0,
                    if ttft > 0 { ttft as u64 } else { 0 },
                );
            }
            return Some(acc);
        }
    }
    // 旧库兜底：仅按 ts/gid/ok/ms 聚合（无 provider 时仍可按 gid 归属反代）。
    let mut stmt = conn
        .prepare("SELECT ts,gid,ok,ms FROM call_history WHERE ts >= ?1")
        .ok()?;
    let rows = stmt
        .query_map([since], |r| {
            Ok((
                r.get::<_, i64>(0).unwrap_or(0),
                r.get::<_, String>(1).unwrap_or_default(),
                r.get::<_, i64>(2).unwrap_or(0),
                r.get::<_, i64>(3).unwrap_or(0),
            ))
        })
        .ok()?;
    for (ts, gid, ok, ms) in rows.flatten() {
        if ts < since {
            continue;
        }
        acc.add_record(
            &gid,
            "",
            ok != 0,
            if ms > 0 { ms as u64 } else { 0 },
            false,
            0,
        );
    }
    Some(acc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_derives_from_host_then_gid() {
        assert_eq!(
            provider_of(Some("https://api.openai.com/v1/chat/completions"), "g1"),
            "api.openai.com"
        );
        assert_eq!(
            provider_of(Some("https://www.example.com/v1"), "g1"),
            "example.com"
        );
        assert_eq!(provider_of(None, "g1"), "g1");
        assert_eq!(provider_of(Some("not a url"), "g1"), "g1");
    }

    #[test]
    fn disabled_store_has_zero_state() {
        let dir = std::env::temp_dir().join(format!("gwcallhist_a_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let store = CallHistStore::open_lazy(&dir);
        assert!(!store.is_enabled());
        store.record(CallRecord::default(), "x".into(), 0.0);
        let v = store.query(&CallHistQuery::default());
        assert_eq!(v["enabled"], false);
        assert_eq!(v["total"], 0);
        assert_eq!(store.row_count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ttft_stream_avg_ignores_zero_ttft_and_status_filter_works_in_query_and_export() {
        let dir = std::env::temp_dir().join(format!("gwcallhist_c_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let store = CallHistStore::open_lazy(&dir);
        store.set_enabled(true, Some(1000)).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            store.ensure_writer();
            let mk = |ts: u64, ok: bool, stream: bool, ttft_ms: u64, status: u16, model: &str| {
                let mut r = CallRecord::default();
                r.ts = ts;
                r.gid = "g1".into();
                r.model = model.into();
                r.account = "acct1".into();
                r.ok = ok;
                r.stream = stream;
                r.ms = 500;
                r.ttft_ms = ttft_ms;
                r.status = status;
                r
            };
            // 流式成功但 ttft=0 的样本不得计入 ttft_stream_avg_ms；另一条 ttft=200 的才是有效样本。
            store.record(mk(1_700_000_000_000, true, true, 0, 200, "ok-zero-ttft"), "p".into(), 0.0);
            store.record(mk(1_700_000_000_100, true, true, 200, 200, "ok-ttft"), "p".into(), 0.0);
            store.record(mk(1_700_000_000_200, false, false, 0, 429, "rate-limited"), "p".into(), 0.0);
            tokio::time::sleep(Duration::from_millis(400)).await;
        });
        let v = store.query(&CallHistQuery::default());
        assert_eq!(v["total"], 3, "{v}");
        assert_eq!(v["summary"]["ttft_stream_avg_ms"], 200.0);
        // 两条 ok 记录 ms 都是 500：分位（空/单/多元素边界由 nearest_rank_pct 单测覆盖）应为 500。
        assert_eq!(v["summary"]["ok_n"], 2);
        assert_eq!(v["summary"]["t2s_p50_ms"], 500);
        assert_eq!(v["summary"]["t2s_p99_ms"], 500);
        let q429 = CallHistQuery {
            status: Some(429),
            ..Default::default()
        };
        let v2 = store.query(&q429);
        assert_eq!(v2["total"], 1, "{v2}");
        assert_eq!(v2["rows"][0]["model"], "rate-limited");
        let csv = store.export_csv(&q429);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 2, "表头 + 1 条 status=429");
        assert!(lines[1].contains("rate-limited"));
        assert!(!lines[1].contains("ok-ttft"));
        store.clear().unwrap();
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn csv_time_column_formats_millisecond_timestamp() {
        let row = json!({
            "id": 1i64,
            "ts": 1_700_000_000_000i64,
            "gid": "g1",
            "provider": "api.openai.com",
            "model": "gpt-4o",
            "account": "acct1",
            "stream": false,
            "ms": 500,
            "ok": true,
            "note": "",
            "protocol": "chat",
            "req_model": "gpt-4o",
            "real_model": "gpt-4o",
            "status": 200,
            "ttft_ms": 0,
            "prompt_tokens": 1,
            "completion_tokens": 2,
            "cached_tokens": 0,
            "client_key": "",
            "proxy": "",
            "attempt": 1,
            "err_kind": "",
            "cost_usd": 0.0,
            "total_ms": 500,
            "gen_ms": 500,
            "gen_tps": 4.0,
            "recovered": false,
        });
        let line = csv_line(&row);
        let cols: Vec<&str> = line.split(',').collect();
        assert_eq!(cols[0], "1700000000000");
        // time 列应按毫秒解释：格式为 `YYYY-MM-DD HH:MM:SS` 而非空串。
        assert_eq!(cols[1], fmt_ts_local(1_700_000_000_000));
        assert_eq!(cols[1].len(), 19, "time 列格式不对: {}", cols[1]);
        assert!(cols[1].starts_with("2023-11-"), "{}", cols[1]);
        // 0 是合法时间戳（1970-01-01 本地时区）；超出 chrono 范围的极端值不 panic，返回空串。
        assert_eq!(fmt_ts_local(0).len(), 19);
        assert_eq!(fmt_ts_local(i64::MAX), "");
    }

    #[test]
    fn csv_escape_quotes_cr_lf_comma_and_quote() {
        assert_eq!(csv_escape("plain"), "plain");
        assert_eq!(csv_escape("a,b"), "\"a,b\"");
        assert_eq!(csv_escape("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_escape("line1\nline2"), "\"line1\nline2\"");
        assert_eq!(csv_escape("line1\rline2"), "\"line1\rline2\"");
        assert_eq!(csv_escape("crlf\r\nend"), "\"crlf\r\nend\"");
    }

    // ---------- v0.2.505 ----------

    #[test]
    fn csv_formula_guard_prefixes_dangerous_text_and_keeps_plain_byte_identical() {
        assert_eq!(csv_formula_guard("=SUM(A1:A2)"), "'=SUM(A1:A2)");
        assert_eq!(csv_formula_guard("+cmd|' /C calc'!A0"), "'+cmd|' /C calc'!A0");
        assert_eq!(csv_formula_guard("-2+3"), "'-2+3");
        assert_eq!(csv_formula_guard("@SUM(1,2)"), "'@SUM(1,2)");
        assert_eq!(csv_formula_guard("\t=1+1"), "'\t=1+1");
        assert_eq!(csv_formula_guard("\r=1+1"), "'\r=1+1");
        // 普通值逐字节不变（含中文、空串、正常模型名、负号不在首位的值）。
        for s in ["", "gpt-4o", "claude-sonnet", "中文备注", "a-b", "  =1"] {
            assert_eq!(csv_formula_guard(s), s, "{s:?}");
        }
        // 既有 26 列顺序/表头不变：普通行的 csv_line 逐字节与旧版一致。
        let row = json!({
            "ts": 1_700_000_000_000i64,
            "gid": "g1", "provider": "api.openai.com", "model": "gpt-4o", "account": "acct1",
            "stream": false, "ms": 500, "ok": true, "note": "", "protocol": "chat",
            "req_model": "gpt-4o", "real_model": "gpt-4o", "status": 200, "ttft_ms": 0,
            "prompt_tokens": 1, "completion_tokens": 2, "cached_tokens": 0,
            "client_key": "", "proxy": "direct", "attempt": 1, "err_kind": "",
            "cost_usd": 0.5, "total_ms": 500, "gen_ms": 500, "gen_tps": 4.0, "recovered": false,
        });
        let line = csv_line(&row);
        assert_eq!(line.split(',').count(), 27, "26 列 + 1（time 无逗号）: {line}");
        assert!(line.starts_with("1700000000000,"), "{line}");
        assert!(line.contains(",gpt-4o,acct1,false,500,true,200,chat,gpt-4o,gpt-4o,0,1,2,0,,direct,1,,0.500000,500,500,4.0,false,"), "{line}");
        // 公式开头的 note 加上单引号且若含逗号仍正确转义。
        let mut evil = row.clone();
        evil["note"] = json!("=HYPERLINK(\"http://x\",\"click\")");
        let e = csv_line(&evil);
        assert!(e.ends_with(",\"'=HYPERLINK(\"\"http://x\"\",\"\"click\"\")\""), "{e}");
        // 数值列负数不受影响（如 time 不经过 guard，cost_usd 固定 6 位小数）。
        let mut neg = row.clone();
        neg["ts"] = json!(-1i64);
        neg["cost_usd"] = json!(-0.25);
        let nl = csv_line(&neg);
        assert!(nl.starts_with("-1,"), "{nl}");
        assert!(nl.contains(",-0.250000,"), "{nl}");
    }

    #[test]
    fn recovery_rate_pct_saturates_and_matches_admin_shape() {
        assert_eq!(recovery_rate_pct(0, 0), 0.0);
        assert_eq!(recovery_rate_pct(0, 5), 0.0);
        assert_eq!(recovery_rate_pct(3, 1), 75.0);
        assert_eq!(recovery_rate_pct(1, 2), 33.3);
        assert_eq!(recovery_rate_pct(2, 1), 66.7);
        // 负数（防御）当 0；极大值饱和不 panic、不 NaN。
        assert_eq!(recovery_rate_pct(-9, -9), 0.0);
        assert_eq!(recovery_rate_pct(i64::MAX, i64::MAX), 50.0);
        assert_eq!(recovery_rate_pct(i64::MAX, 0), 100.0);
        // 空 summary 也带该字段且为 0。
        assert_eq!(empty_summary()["recovery_rate_pct"], 0.0);
    }

    #[test]
    fn query_p99_and_ok_n_use_total_ms_with_fallback_to_ms() {
        let dir = std::env::temp_dir().join(format!(
            "gwcallhist_505_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let store = CallHistStore::open_lazy(&dir);
        store.set_enabled(true, Some(1000)).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            store.ensure_writer();
            let mk = |ts: u64, ms: u64, total_ms: u64| {
                let mut r = CallRecord::default();
                r.ts = ts;
                r.gid = "g1".into();
                r.model = "m".into();
                r.account = "acct1".into();
                r.ok = true;
                r.status = 200;
                r.ms = ms;
                r.total_ms = total_ms;
                r
            };
            // 1) 新记录：ms(尝试耗时)=100 但 total_ms(端到端)=400，应取 400。
            store.record(mk(1_700_000_000_000, 100, 400), "p".into(), 0.0);
            // 2) 老库兼容：total_ms=0（旧 schema 默认）回退到 ms=200。
            store.record(mk(1_700_000_000_100, 200, 0), "p".into(), 0.0);
            // 3) ms=0 而 total_ms>0 也应被计入（旧逻辑按 ms>0 过滤会把它整个丢掉）。
            store.record(mk(1_700_000_000_200, 0, 800), "p".into(), 0.0);
            tokio::time::sleep(Duration::from_millis(400)).await;
        });
        let v = store.query(&CallHistQuery::default());
        assert_eq!(v["total"], 3, "{v}");
        let s = &v["summary"];
        // 样本应为 [200, 400, 800]，ok_n=3，p50=400，p99=800。
        assert_eq!(s["ok_n"], 3, "{s}");
        assert_eq!(s["t2s_p50_ms"], 400, "{s}");
        assert_eq!(s["t2s_p99_ms"], 800, "{s}");
        assert_eq!(s["success_pct"], 100.0);
        store.clear().unwrap();
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn build_where_saturates_from_to_and_query_tolerates_max_offset() {
        use rusqlite::types::Value as Sql;
        // from/to 超过 i64::MAX 不得回绕为负数：from 退化到 i64::MAX（不会匹配任何记录），
        // to 退化到 i64::MAX（覆盖全部记录），而不是反向过滤。
        let (sql, binds) = build_where(
            &CallHistQuery {
                from: Some(u64::MAX),
                to: Some(u64::MAX),
                ..Default::default()
            },
            true,
        );
        assert_eq!(sql, "WHERE ts >= ?1 AND ts <= ?2");
        assert_eq!(binds.len(), 2);
        match (&binds[0], &binds[1]) {
            (Sql::Integer(a), Sql::Integer(b)) => {
                assert_eq!(*a, i64::MAX);
                assert_eq!(*b, i64::MAX);
            }
            _ => panic!("from/to 应绑定为 INTEGER"),
        }
        // usize::MAX offset 在 query 中饱和为 i64::MAX，不应变成 -1 或报错。
        let dir = std::env::temp_dir().join(format!("gwcallhist_d_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let store = CallHistStore::open_lazy(&dir);
        store.set_enabled(true, Some(1000)).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            store.ensure_writer();
            let mut rec = CallRecord::default();
            rec.ts = 1_700_000_000_000;
            rec.gid = "g1".into();
            rec.model = "m".into();
            store.record(rec, "p".into(), 0.0);
            tokio::time::sleep(Duration::from_millis(400)).await;
        });
        let v = store.query(&CallHistQuery {
            offset: usize::MAX,
            ..Default::default()
        });
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["total"], 1, "{v}");
        assert_eq!(v["rows"].as_array().map(|a| a.len()), Some(0), "{v}");
        store.clear().unwrap();
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nearest_rank_pct_handles_empty_single_and_boundaries() {
        assert_eq!(nearest_rank_pct(&[], 50.0), 0);
        assert_eq!(nearest_rank_pct(&[], 99.0), 0);
        assert_eq!(nearest_rank_pct(&[42], 50.0), 42);
        assert_eq!(nearest_rank_pct(&[42], 90.0), 42);
        assert_eq!(nearest_rank_pct(&[42], 99.0), 42);
        let v = [10u64, 20, 30, 40, 50];
        assert_eq!(nearest_rank_pct(&v, 50.0), 30);
        assert_eq!(nearest_rank_pct(&v, 90.0), 50);
        assert_eq!(nearest_rank_pct(&v, 95.0), 50);
        assert_eq!(nearest_rank_pct(&v, 99.0), 50);
        assert_eq!(nearest_rank_pct(&v, 0.0), 10);
        assert_eq!(nearest_rank_pct(&v, 100.0), 50);
        // v0.2.505：NaN / 负 / +Inf / >100 与 history::percentile_sorted 同口径夹到端点。
        assert_eq!(nearest_rank_pct(&v, f64::NAN), 10);
        assert_eq!(nearest_rank_pct(&v, -5.0), 10);
        assert_eq!(nearest_rank_pct(&v, f64::INFINITY), 50);
        assert_eq!(nearest_rank_pct(&v, 150.0), 50);
        assert_eq!(nearest_rank_pct(&v, f64::NEG_INFINITY), 10);
    }

    #[test]
    fn callhist_query_protocol_q_trim_and_export_offset_additive() {
        let dir = std::env::temp_dir().join(format!("gwcallhist_e_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let store = CallHistStore::open_lazy(&dir);
        store.set_enabled(true, Some(1000)).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            store.ensure_writer();
            let mk = |ts: u64, protocol: &str, model: &str| {
                let mut r = CallRecord::default();
                r.ts = ts;
                r.gid = "g1".into();
                r.model = model.into();
                r.account = "acct1".into();
                r.ok = true;
                r.status = 200;
                r.protocol = protocol.into();
                r
            };
            store.record(mk(1_700_000_000_000, "chat", "gpt-4o"), "p".into(), 0.0);
            store.record(mk(1_700_000_000_100, "responses", "gpt-4o"), "p".into(), 0.0);
            store.record(mk(1_700_000_000_200, "anthropic", "claude-sonnet"), "p".into(), 0.0);
            tokio::time::sleep(Duration::from_millis(400)).await;
        });
        // protocol 过滤：精确匹配、大小写不敏感、trim；空串不过滤。
        let q_proto = CallHistQuery {
            protocol: Some("  Responses ".into()),
            ..Default::default()
        };
        let v = store.query(&q_proto);
        assert_eq!(v["total"], 1, "{v}");
        assert_eq!(v["rows"][0]["protocol"], "responses");
        assert_eq!(v["summary"]["total"], 1, "summary 也要受同样的 where 约束");
        // 导出路径同样生效（与 /api/calls 的协议过滤口径对齐）。
        let csv = store.export_csv(&q_proto);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 2, "表头 + 1 条 responses: {csv}");
        assert!(lines[1].contains("responses") && !lines[1].contains("anthropic"));
        // 空白协议名视为不过滤。
        let v_blank = store.query(&CallHistQuery {
            protocol: Some("  ".into()),
            ..Default::default()
        });
        assert_eq!(v_blank["total"], 3, "{v_blank}");
        // q 首尾空白：判定用 trim 后，绑定也必须 trim 后，否则 `" gpt "` 搜不到。
        let v_q = store.query(&CallHistQuery {
            q: Some("  claude  ".into()),
            ..Default::default()
        });
        assert_eq!(v_q["total"], 1, "{v_q}");
        assert_eq!(v_q["rows"][0]["model"], "claude-sonnet");
        // CSV 导出支持 offset（与历史分页同口径），默认 offset=0 行为不变。
        let all = store.export_csv(&CallHistQuery::default());
        assert_eq!(all.lines().count(), 4);
        let page = store.export_csv(&CallHistQuery {
            limit: 1,
            offset: 1,
            ..Default::default()
        });
        assert_eq!(page.lines().count(), 2, "表头 + 1 行: {page}");
        assert!(page.contains("responses"), "第二新的一行: {page}");
        // offset 超过行数 → 只有表头，不 panic、不回绕。
        let empty = store.export_csv(&CallHistQuery {
            offset: usize::MAX,
            ..Default::default()
        });
        assert_eq!(empty.lines().count(), 1);
        store.clear().unwrap();
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enabled_store_writes_and_queries() {
        let dir = std::env::temp_dir().join(format!("gwcallhist_b_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let store = CallHistStore::open_lazy(&dir);
        store.set_enabled(true, Some(1000)).unwrap();
        let db = dir.join("call_history.db");
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            store.ensure_writer();
            let mut rec = CallRecord::default();
            rec.ts = 1_700_000_000_000;
            rec.gid = "g1".into();
            rec.model = "gpt-4o".into();
            rec.account = "acct1".into();
            rec.ok = true;
            rec.status = 200;
            store.record(rec, "api.openai.com".into(), 0.5);
            tokio::time::sleep(Duration::from_millis(400)).await;
        });
        assert!(db.is_file(), "db 应已创建");
        let v = store.query(&CallHistQuery::default());
        assert_eq!(v["total"], 1, "应有 1 条记录: {v}");
        assert_eq!(v["rows"][0]["provider"], "api.openai.com");
        assert_eq!(v["rows"][0]["model"], "gpt-4o");
        // v0.2.500：summary 补齐成功率与 legacy 首字口径（全空库/有记录都应存在）
        assert!(v["summary"].get("success_pct").is_some());
        assert!(v["summary"].get("fail_pct").is_some());
        assert!(v["summary"].get("ttft_legacy_avg_ms").is_some());
        let empty = empty_summary();
        assert_eq!(empty["success_pct"], 0.0);
        assert_eq!(empty["fail_pct"], 0.0);
        assert_eq!(empty["ttft_legacy_avg_ms"], 0.0);
        // 与 /api/calls、/api/stats.summary 对齐的别名（空库必须为 0 且不为 null）。
        assert_eq!(empty["attempts"], 0);
        assert_eq!(empty["fail_attempts"], 0);
        assert_eq!(v["summary"]["attempts"], 1);
        assert_eq!(v["summary"]["fail_attempts"], 0);
        // CSV 导出含表头与数据行
        let csv = store.export_csv(&CallHistQuery::default());
        assert!(csv.starts_with("ts,time,"));
        assert!(csv.contains("gpt-4o"));
        store.clear().unwrap();
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.506 ----------

    #[test]
    fn like_escape_treats_wildcards_and_backslash_literally() {
        assert_eq!(like_escape("plain"), "plain");
        assert_eq!(like_escape("100%"), "100\\%");
        assert_eq!(like_escape("a_b"), "a\\_b");
        assert_eq!(like_escape("c:\\tmp"), "c:\\\\tmp");
        assert_eq!(like_escape("%_\\"), "\\%\\_\\\\");
        // 与 build_where 的绑定保持一致：q 里 trim 后转义，account/model 同样转义。
        let (sql, binds) = build_where(
            &CallHistQuery {
                q: Some("  a%b_c  ".into()),
                account: Some("x%".into()),
                model: Some("m_1".into()),
                ..Default::default()
            },
            true,
        );
        assert!(
            sql.starts_with("WHERE account LIKE ?1 ESCAPE '\\' AND (model LIKE ?2 ESCAPE '\\' OR req_model LIKE ?2 ESCAPE '\\' OR real_model LIKE ?2 ESCAPE '\\') AND (model LIKE ?3 ESCAPE '\\'"),
            "{sql}"
        );
        assert_eq!(binds.len(), 3);
        match &binds[0] {
            rusqlite::types::Value::Text(t) => assert_eq!(t, "%x\\%%"),
            other => panic!("account 应为转义后的文本: {other:?}"),
        }
        match &binds[1] {
            rusqlite::types::Value::Text(t) => assert_eq!(t, "%m\\_1%"),
            other => panic!("model 应为转义后的文本: {other:?}"),
        }
        match &binds[2] {
            rusqlite::types::Value::Text(t) => assert_eq!(t, "%a\\%b\\_c%"),
            other => panic!("q 应为 trim 并转义后的文本: {other:?}"),
        }
        // v0.2.506：provider/account/model 绑定前同样 trim 首尾空白。
        let (sql2, binds2) = build_where(
            &CallHistQuery {
                provider: Some("  api.openai.com  ".into()),
                account: Some(" acct1 ".into()),
                model: Some(" gpt-4o ".into()),
                ..Default::default()
            },
            true,
        );
        assert!(sql2.contains("provider = ?1"), "{sql2}");
        assert_eq!(binds2.len(), 3);
        match (&binds2[0], &binds2[1], &binds2[2]) {
            (
                rusqlite::types::Value::Text(pv),
                rusqlite::types::Value::Text(av),
                rusqlite::types::Value::Text(mv),
            ) => {
                assert_eq!(pv, "api.openai.com");
                assert_eq!(av, "%acct1%");
                assert_eq!(mv, "%gpt-4o%");
            }
            other => panic!("应全部为文本绑定: {other:?}"),
        }
    }

    #[test]
    fn query_q_literal_percent_and_underscore_do_not_match_everything() {
        let dir = std::env::temp_dir().join(format!(
            "gwcallhist_506_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let store = CallHistStore::open_lazy(&dir);
        store.set_enabled(true, Some(1000)).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            store.ensure_writer();
            let mk = |ts: u64, account: &str, model: &str| {
                let mut r = CallRecord::default();
                r.ts = ts;
                r.gid = "g1".into();
                r.model = model.into();
                r.account = account.into();
                r.ok = true;
                r.status = 200;
                r
            };
            store.record(mk(1_700_000_000_000, "acct_alpha", "gpt-4o"), "p".into(), 0.0);
            store.record(mk(1_700_000_000_100, "acctXalpha", "gpt-4o"), "p".into(), 0.0);
            store.record(mk(1_700_000_000_200, "100% legit", "model%v2"), "p".into(), 0.0);
            store.record(mk(1_700_000_000_300, "plain", "other"), "p".into(), 0.0);
            tokio::time::sleep(Duration::from_millis(400)).await;
        });
        // `_` 必须按字面量匹配：只命中 acct_alpha，不命中 acctXalpha。
        let v_us = store.query(&CallHistQuery {
            account: Some("acct_alpha".into()),
            ..Default::default()
        });
        assert_eq!(v_us["total"], 1, "{v_us}");
        assert_eq!(v_us["rows"][0]["account"], "acct_alpha");
        // `%` 必须按字面量匹配：只命中 100% legit，而不是全部 4 条。
        let v_pct = store.query(&CallHistQuery {
            q: Some(" 100% ".into()),
            ..Default::default()
        });
        assert_eq!(v_pct["total"], 1, "{v_pct}");
        assert_eq!(v_pct["rows"][0]["account"], "100% legit");
        // model 过滤同理：`model%v2` 只命中字面量模型名。
        let v_full = store.query(&CallHistQuery {
            model: Some("model%v2".into()),
            ..Default::default()
        });
        assert_eq!(v_full["total"], 1, "{v_full}");
        // 导出走同一套 build_where：表头 + 1 行。
        let csv = store.export_csv(&CallHistQuery {
            account: Some("acct_alpha".into()),
            ..Default::default()
        });
        assert_eq!(csv.lines().count(), 2, "{csv}");
        assert!(csv.contains("acct_alpha") && !csv.contains("acctXalpha"));
        store.clear().unwrap();
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn csv_line_sanitizes_non_finite_cost_and_gen_tps() {
        let base = json!({
            "ts": 1_700_000_000_000i64,
            "gid": "g1", "provider": "p", "model": "m", "account": "a",
            "stream": false, "ms": 500, "ok": true, "note": "", "protocol": "chat",
            "req_model": "m", "real_model": "m", "status": 200, "ttft_ms": 0,
            "prompt_tokens": 1, "completion_tokens": 2, "cached_tokens": 0,
            "client_key": "", "proxy": "", "attempt": 1, "err_kind": "",
            "cost_usd": 0.5, "total_ms": 500, "gen_ms": 500, "gen_tps": 4.0, "recovered": false,
        });
        // 有限值：gen_tps 与旧版 `Value::to_string()` 输出逐字节一致（4.0 → "4.0"）。
        let ok_line = csv_line(&base);
        assert!(ok_line.contains(",0.500000,500,500,4.0,false,"), "{ok_line}");
        // 非有限值（NaN / ±Inf）不得写成 "inf"/"NaN"/"null"：cost_usd → 0.000000，gen_tps → 0.0。
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut row = base.clone();
            row["cost_usd"] = json!(bad);
            row["gen_tps"] = json!(bad);
            // serde_json 会把非有限 f64 序列化成 null；两种形态都要兜住。
            let mut null_row = base.clone();
            null_row["cost_usd"] = Value::Null;
            null_row["gen_tps"] = Value::Null;
            for r in [row, null_row] {
                let line = csv_line(&r);
                let cols: Vec<&str> = line.split(',').collect();
                assert_eq!(cols.len(), 27, "{line}");
                assert_eq!(cols[21], "0.000000", "cost_usd 列: {line}");
                assert_eq!(cols[24], "0.0", "gen_tps 列: {line}");
            }
        }
    }

    #[test]
    fn row_floats_are_finite_for_nan_and_inf_and_db_inf_survives_query() {
        // row_to_json 的非有限防护：用真实 SQLite 行验证（含外部工具写入的 ±Inf）。
        let dir = std::env::temp_dir().join(format!(
            "gwcallhist_506_inf_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("call_history.db");
        let conn = init_db(&db).unwrap();
        conn.execute(
            "INSERT INTO call_history (ts,gid,provider,model,account,stream,ms,ok,note,protocol,req_model,real_model,status,ttft_ms,prompt_tokens,completion_tokens,cached_tokens,client_key,proxy,attempt,err_kind,cost_usd,total_ms,gen_ms,gen_tps,recovered) VALUES (1,'g','p','m','a',0,10,1,'','chat','m','m',200,0,0,0,0,'','',1,'',9e999,10,10,9e999,0)",
            [],
        )
        .unwrap();
        drop(conn);
        let store = CallHistStore::open_lazy(&dir);
        store.set_enabled(true, Some(1000)).unwrap();
        let v = store.query(&CallHistQuery::default());
        // 9e999 在 SQLite 是 REAL +Inf；查询结果必须是有限数字而不是 null。
        let row = &v["rows"][0];
        assert_eq!(row["gen_tps"], 0.0, "{row}");
        assert_eq!(row["cost_usd"], 0.0, "{row}");
        // summary 的 AVG(gen_tps) 遇 Inf 会变 Inf → JSON 序列化时变 null，这里确认字段存在；
        // 主要是行导出不输出 "inf"。
        let csv = store.export_csv(&CallHistQuery::default());
        assert_eq!(csv.lines().count(), 2);
        assert!(!csv.contains("inf") && !csv.contains("NaN") && !csv.contains("null"), "{csv}");
        drop(v);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn callhist_summary_floats_are_finite_for_db_inf() {
        // v0.2.507：外部写入 ±Inf 后，summary 的浮点聚合列不得变成 null。
        let dir = std::env::temp_dir().join(format!(
            "gwcallhist_507_sum_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("call_history.db");
        let conn = init_db(&db).unwrap();
        conn.execute(
            "INSERT INTO call_history (ts,gid,provider,model,account,stream,ms,ok,note,protocol,req_model,real_model,status,ttft_ms,prompt_tokens,completion_tokens,cached_tokens,client_key,proxy,attempt,err_kind,cost_usd,total_ms,gen_ms,gen_tps,recovered) VALUES (1,'g','p','m','a',1,10,1,'','chat','m','m',200,5,0,0,0,'','',1,'',9e999,10,10,9e999,0)",
            [],
        )
        .unwrap();
        drop(conn);
        let store = CallHistStore::open_lazy(&dir);
        store.set_enabled(true, Some(1000)).unwrap();
        let v = store.query(&CallHistQuery::default());
        let s = &v["summary"];
        for key in ["avg_ms", "ttft_avg_ms", "cost_usd", "ok_avg_ms", "gen_tps_avg", "ttft_stream_avg_ms", "ttft_legacy_avg_ms"] {
            assert!(
                s[key].as_f64().is_some_and(f64::is_finite),
                "summary.{key} 必须是有限数字: {s}"
            );
        }
        // 受 Inf 污染的两列归零；其余正常值保持原样。
        assert_eq!(s["cost_usd"], 0.0, "{s}");
        assert_eq!(s["gen_tps_avg"], 0.0, "{s}");
        assert_eq!(s["avg_ms"], 10.0, "{s}");
        assert_eq!(s["ttft_stream_avg_ms"], 5.0, "{s}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.511：summary 百分比对外口径对齐 ----------

    #[test]
    fn summary_pct_pair_clamps_anomalous_rows_and_matches_legacy_for_normal() {
        // 正常行：与旧口径逐位一致。
        assert_eq!(summary_pct_pair(3, 1, 4), (75.0, 25.0));
        assert_eq!(summary_pct_pair(1, 2, 3), (33.3, 66.7));
        assert_eq!(summary_pct_pair(2, 0, 2), (100.0, 0.0));
        // 空样本：0/0 不除零。
        assert_eq!(summary_pct_pair(0, 0, 0), (0.0, 0.0));
        // 异常行 ok>total（例如手工注入 ok=2 且仅 1 行）：夹到 100%，fail 归 0。
        assert_eq!(summary_pct_pair(2, 0, 1), (100.0, 0.0));
        // 负计数：归零，不产生负百分比。
        assert_eq!(summary_pct_pair(-3, -1, 5), (0.0, 0.0));
        assert_eq!(summary_pct_pair(0, 2, -5), (0.0, 0.0));
        // 正常但 fail 字段异常偏大：失败率不超过 100 - success。
        let (ok_p, fail_p) = summary_pct_pair(1, 99, 2);
        assert_eq!(ok_p, 50.0);
        assert_eq!(fail_p, 50.0);
        assert!(ok_p + fail_p <= 100.0);
    }

    // ---------- v0.2.512：商家列表排序确定性（同计数二级键） ----------

    #[test]
    fn distinct_providers_tie_breaks_by_provider_name_ascending() {
        let dir = std::env::temp_dir().join(format!(
            "gwcallhist_512_prov_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("call_history.db");
        let conn = init_db(&db).unwrap();
        let ins = |provider: &str, model: &str| {
            conn.execute(
                "INSERT INTO call_history (ts,gid,provider,model,account,stream,ms,ok,note,protocol,req_model,real_model,status,ttft_ms,prompt_tokens,completion_tokens,cached_tokens,client_key,proxy,attempt,err_kind,cost_usd,total_ms,gen_ms,gen_tps,recovered) VALUES (1,'g',?1,?2,'a',0,10,1,'','chat',?2,?2,200,0,0,0,0,'','',1,'',0.0,10,10,0.0,0)",
                rusqlite::params![provider, model],
            )
            .unwrap();
        };
        // alpha 2 条居首；mid / zeta 各 1 条并列，必须按名称升序输出（确定性）。
        ins("zeta", "m");
        ins("mid", "m");
        ins("alpha", "m1");
        ins("alpha", "m2");
        assert_eq!(
            distinct_providers(&conn),
            vec!["alpha".to_string(), "mid".to_string(), "zeta".to_string()]
        );
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.516：fail_attempts 与 fail_pct 同源（异常行夹到 total-ok） ----------

    #[test]
    fn query_fail_attempts_is_clamped_to_match_fail_pct_for_anomalous_rows() {
        let dir = std::env::temp_dir().join(format!(
            "gwcallhist_516_fail_eff_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let store = CallHistStore::open_lazy(&dir);
        store.set_enabled(true, Some(1000)).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            store.ensure_writer();
            // 写入 1 条正常失败记录，再手工改 ok=0 的行不影响 fail 列；
            // 这里直接构造异常：total=2, ok=1, fail=5（fail 大于 total-ok）。
            let mk = |ok: bool| {
                let mut r = CallRecord::default();
                r.ts = 1_700_000_000_000;
                r.gid = "g".into();
                r.model = "m".into();
                r.account = "a".into();
                r.ok = ok;
                r.status = if ok { 200 } else { 500 };
                r.ms = 10;
                r.total_ms = 10;
                r
            };
            store.record(mk(true), "p".into(), 0.0);
            store.record(mk(false), "p".into(), 0.0);
            tokio::time::sleep(Duration::from_millis(400)).await;
        });
        let db = dir.join("call_history.db");
        // 用 SQLite 把该行 ok 改成非 0/1 制造异常：ok=0 行改成 ok=0 不变；
        // 直接插一条 ok 非 0 非 1 的值（如 3）让 SUM(ok) 与 COUNT 不一致，
        // 并把正常失败行的 ok 改成 5（COUNT 仍为 2；SUM(ok)=1+5=6；fail 列=1）。
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute("UPDATE call_history SET ok=5 WHERE id=2", []).unwrap();
        }
        let q = CallHistQuery {
            limit: 10,
            ..Default::default()
        };
        let v = store.query(&q);
        let s = &v["summary"];
        // total=2，SUM(ok)=6 -> ok 夹到 2；fail_pct 按 clamp 后口径 = 0；
        // fail_attempts 同样夹到 total-ok = 0，与 fail_pct 同源。
        let fail_pct = s["fail_pct"].as_f64().unwrap();
        let ok_pct = s["success_pct"].as_f64().unwrap();
        assert!((ok_pct + fail_pct - 100.0).abs() < 0.2, "{s}");
        let fail_att = s["fail_attempts"].as_i64().unwrap();
        assert!(fail_att >= 0, "{s}");
        assert!(fail_att <= v["total"].as_i64().unwrap(), "{s}");
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.522：/api/logs 分页口径 + CSV 公式防护边界 ----------

    #[test]
    fn csv_formula_guard_keeps_leading_tab_or_cr_quoted_inside_csv_escape() {
        // v0.2.522：以 \t / \r 开头的文本在公式防护前加单引号，再经 csv_escape：
        // \t 无需引号（单引号开头后不再是危险字符）；\r 必须被 RFC 4180 引号包住，
        // 且结果不得以裸 \r 开头（Excel 不再按行截断）。
        let tab = csv_escape(&csv_formula_guard("\t=cmd"));
        assert_eq!(tab, "'\t=cmd");
        assert!(!tab.starts_with('\t') && tab.starts_with('\''));
        let cr = csv_escape(&csv_formula_guard("\r=cmd"));
        assert_eq!(cr, "\"'\r=cmd\"");
        assert!(!cr.starts_with('\r') && cr.starts_with("\"'"));
        // 普通值逐字节不变。
        assert_eq!(csv_escape(&csv_formula_guard("gpt-4o")), "gpt-4o");
        // 纯 \r 行尾/开头的原始字段仍会被 csv_escape 加引号。
        assert_eq!(csv_escape("\r"), "\"\r\"");
        assert_eq!(csv_escape("\t"), "\t");
    }

    // ---------- v0.2.523：异常行类型容错（NULL / TEXT 写入数值列不丢行） ----------

    #[test]
    fn row_to_json_defaults_mismatched_column_types_instead_of_dropping_row() {
        let dir = std::env::temp_dir().join(format!(
            "gwcallhist_523_row_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let store = CallHistStore::open_lazy(&dir);
        store.set_enabled(true, Some(1000)).unwrap();
        let db = dir.join("call_history.db");
        {
            let conn = init_db(&db).unwrap();
            // 正常行：所有字段与旧输出一致（JSON 行仍能被读出，id 等齐全）。
            conn.execute(
                "INSERT INTO call_history (ts,gid,provider,model,account,stream,ms,ok,note,protocol,req_model,real_model,status,ttft_ms,prompt_tokens,completion_tokens,cached_tokens,client_key,proxy,attempt,err_kind,cost_usd,total_ms,gen_ms,gen_tps,recovered) VALUES (1700000000000,'g1','p','m','a',0,10,1,'n','chat','m','m',200,0,5,6,0,'k','',1,'',0.5,10,10,4.0,0)",
                [],
            )
            .unwrap();
            // 异常行：数值列写非数字 TEXT、文本列写 BLOB（表上都是 NOT NULL，故不用 NULL）；
            // 浮点列写 9e999（SQLite 中为 REAL +Inf，与 v0.2.506 的非有限归零叠加）。
            conn.execute(
                "INSERT INTO call_history (ts,gid,provider,model,account,stream,ms,ok,note,protocol,req_model,real_model,status,ttft_ms,prompt_tokens,completion_tokens,cached_tokens,client_key,proxy,attempt,err_kind,cost_usd,total_ms,gen_ms,gen_tps,recovered) VALUES (1700000000001,x'00ff',x'00ff',x'00ff',x'00ff','oops','oops','oops',x'00ff',x'00ff',x'00ff',x'00ff','oops','oops','oops','oops','oops',x'00ff',x'00ff','oops','oops',9e999,'oops','oops','oops','oops')",
                [],
            )
            .unwrap();
        }
        let v = store.query(&CallHistQuery::default());
        let rows = v["rows"].as_array().unwrap();
        // 两条都必须出现在 rows 里；旧写法 `?` 会让异常行静默消失（只剩 1 条）。
        assert_eq!(rows.len(), 2, "异常行不应被静默丢弃: {v}");
        let abnormal = rows
            .iter()
            .find(|r| r["ts"] == 1700000000001i64)
            .unwrap_or_else(|| panic!("缺异常行: {v}"));
        assert!(abnormal["id"].as_i64().is_some(), "id 仍为整数: {v}");
        assert_eq!(abnormal["gid"], "", "NULL 文本列回落空串: {v}");
        assert_eq!(abnormal["provider"], "");
        assert_eq!(abnormal["model"], "");
        assert_eq!(abnormal["account"], "");
        assert_eq!(abnormal["note"], "");
        assert_eq!(abnormal["ms"], 0, "TEXT 数值列回落 0: {v}");
        assert_eq!(abnormal["stream"], false, "TEXT 布尔列回落 false: {v}");
        assert_eq!(abnormal["ok"], false, "TEXT 布尔列回落 false: {v}");
        assert_eq!(abnormal["status"], 0);
        assert_eq!(abnormal["prompt_tokens"], 0);
        assert_eq!(abnormal["cost_usd"], 0.0);
        assert!(abnormal["cost_usd"].is_number(), "非有限 cost 归零且为数字: {v}");
        assert_eq!(abnormal["gen_tps"], 0.0);
        assert!(abnormal["gen_tps"].is_number());
        assert_eq!(abnormal["recovered"], false);
        // 正常行逐字段保持旧输出。
        let normal = rows
            .iter()
            .find(|r| r["ts"] == 1700000000000i64)
            .unwrap_or_else(|| panic!("缺正常行: {v}"));
        assert_eq!(normal["gid"], "g1");
        assert_eq!(normal["provider"], "p");
        assert_eq!(normal["model"], "m");
        assert_eq!(normal["account"], "a");
        assert_eq!(normal["note"], "n");
        assert_eq!(normal["protocol"], "chat");
        assert_eq!(normal["ms"], 10);
        assert_eq!(normal["ok"], true);
        assert_eq!(normal["stream"], false);
        assert_eq!(normal["status"], 200);
        assert_eq!(normal["prompt_tokens"], 5);
        assert_eq!(normal["completion_tokens"], 6);
        assert_eq!(normal["attempt"], 1);
        assert_eq!(normal["client_key"], "k");
        assert_eq!(normal["cost_usd"], 0.5);
        assert_eq!(normal["gen_tps"], 4.0);
        assert_eq!(normal["total_ms"], 10);
        // 导出也必须同时包含两条数据行（表头 + 2）。
        let csv = store.export_csv(&CallHistQuery::default());
        assert_eq!(csv.lines().count(), 3, "异常行也不应从 CSV 消失: {csv}");
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.537：CSV 换行起始公式防护 + provider_of 空白/空主机回落 ----------

    #[test]
    fn csv_formula_guard_newline_prefix_and_provider_of_blank_fallback() {
        // 以 \n 开头的自由文本同样属于 OWASP 公式注入起始字符，加单引号后仍被 csv_escape 包引号。
        assert_eq!(csv_formula_guard("\n=SUM(A1)"), "'\n=SUM(A1)");
        assert_eq!(csv_escape(&csv_formula_guard("\n=SUM(A1)")), "\"'\n=SUM(A1)\"");
        // 正常文本（含内部换行而非开头）逐字节不变。
        assert_eq!(csv_formula_guard("line1\n=1"), "line1\n=1");
        assert_eq!(csv_formula_guard("plain"), "plain");

        // provider_of：首尾空白先 trim；`www.` 剥掉后主机名为空时回落 gid，不返回空串。
        assert_eq!(
            provider_of(Some("  https://api.openai.com/v1  "), "g1"),
            "api.openai.com"
        );
        assert_eq!(provider_of(Some("https://www.example.com/v1"), "g1"), "example.com");
        assert_eq!(provider_of(Some("https://www./v1"), "g_fallback"), "g_fallback");
        assert_eq!(provider_of(Some("   "), "g_blank"), "g_blank");
        assert_eq!(provider_of(Some(""), "g_empty"), "g_empty");
    }

    // ---------- v0.2.571：callhist_config.json 解析剥 BOM / 空白判空 ----------

    #[test]
    fn v571_parse_callhist_config_strips_bom_and_treats_blank_as_none() {
        // 仅空白 / 空串 / 单独 BOM（含 BOM + 空白）→ None（按默认配置，不写损坏留证）。
        assert!(parse_callhist_config("").is_none());
        assert!(parse_callhist_config("   \n\t\r\n").is_none());
        assert!(parse_callhist_config("\u{feff}").is_none());
        assert!(parse_callhist_config("\u{feff}  \n").is_none());
        // 带 BOM 的合法配置：旧实现直接 from_str 失败，现剥 BOM 后成功解析。
        let ok = parse_callhist_config("\u{feff}{\"enabled\":true,\"max_rows\":123}")
            .expect("非空带 BOM 文本应进入解析")
            .expect("剥 BOM 后应为合法配置");
        assert!(ok.enabled);
        assert_eq!(ok.max_rows, 123);
        // 无 BOM 的合法配置逐字段与旧口径一致。
        let plain = parse_callhist_config("{\"enabled\":true,\"max_rows\":50}")
            .expect("非空文本")
            .expect("合法 JSON");
        assert!(plain.enabled);
        assert_eq!(plain.max_rows, 50);
        // 缺省字段按默认值补齐（enabled=false, max_rows=50000）。
        let def = parse_callhist_config("{}").expect("非空文本").expect("空对象合法");
        assert!(!def.enabled);
        assert_eq!(def.max_rows, 50_000);
        // 坏 JSON 返回 Some(Err)（调用方据此留证并回落默认），不会误当空白。
        let bad = parse_callhist_config("\u{feff}{not json");
        assert!(matches!(bad, Some(Err(_))));
        assert!(parse_callhist_config("{").is_some_and(|r| r.is_err()));
    }

    // ---------- v0.2.581：provider_of 的主机名提取抽成纯函数 v581_provider_host ----------

    #[test]
    fn v581_provider_host_matches_provider_of_and_guards_edges() {
        use super::{provider_of, v581_provider_host};
        // 常规输入：与旧内联逻辑逐字节一致。
        assert_eq!(
            v581_provider_host(Some("https://api.openai.com/v1/chat/completions")).as_deref(),
            Some("api.openai.com")
        );
        assert_eq!(
            v581_provider_host(Some("  https://api.openai.com/v1  ")).as_deref(),
            Some("api.openai.com")
        );
        // www. 前缀剥一层（trim_start_matches 会剥完重复前缀，与旧写法一致），剥后为空返回 None。
        assert_eq!(
            v581_provider_host(Some("https://www.example.com/v1")).as_deref(),
            Some("example.com")
        );
        assert_eq!(
            v581_provider_host(Some("https://www.www.example.com/v1")).as_deref(),
            Some("example.com")
        );
        assert_eq!(v581_provider_host(Some("https://www./v1")), None);
        // 缺失 / 空串 / 纯空白 / 非 URL / 无主机 一律 None。
        assert_eq!(v581_provider_host(None), None);
        assert_eq!(v581_provider_host(Some("")), None);
        assert_eq!(v581_provider_host(Some("   \t\n")), None);
        assert_eq!(v581_provider_host(Some("not a url")), None);
        // 无主机的合法 URL（无 host 的 scheme）返回 None，不 panic。
        assert_eq!(v581_provider_host(Some("about:blank")), None);
        // 与 provider_of 的回退关系：主机名可提取时用主机名，否则回落 gid。
        for (u, g) in [
            (Some("https://api.openai.com/v1/chat/completions"), "g1"),
            (Some("https://www.example.com/v1"), "g1"),
            (Some("https://www./v1"), "g_fallback"),
            (Some("   "), "g_blank"),
            (Some(""), "g_empty"),
            (None, "g_none"),
        ] {
            let expect = v581_provider_host(u).unwrap_or_else(|| g.to_string());
            assert_eq!(provider_of(u, g), expect, "u={u:?} g={g}");
        }
        assert_eq!(provider_of(Some("https://api.openai.com/v1"), "g1"), "api.openai.com");
        assert_eq!(provider_of(Some("https://www./v1"), "g_fallback"), "g_fallback");
    }

    #[test]
    fn v583_nearest_rank_index_matches_inline_and_guards_edges() {
        // 手算：n=10, p=50 → 50/100*10=5 → ceil=5 → -1=4。
        assert_eq!(v583_nearest_rank_index(10, 50.0), 4);
        // n=4, p=25 → 0.25*4=1 → ceil=1 → -1=0。
        assert_eq!(v583_nearest_rank_index(4, 25.0), 0);
        // n=7, p=95 → 0.95*7=6.65 → ceil=7 → -1=6。
        assert_eq!(v583_nearest_rank_index(7, 95.0), 6);
        // 极小正数：ceil(正值)=1 → 0。
        assert_eq!(v583_nearest_rank_index(5, 0.1), 0);
        // 边界守卫：非有限 / <=0 / n==0 回退到 0，>=100 回退到末位。
        assert_eq!(v583_nearest_rank_index(5, f64::NAN), 0);
        assert_eq!(v583_nearest_rank_index(5, f64::NEG_INFINITY), 0);
        assert_eq!(v583_nearest_rank_index(5, 0.0), 0);
        assert_eq!(v583_nearest_rank_index(5, -3.0), 0);
        assert_eq!(v583_nearest_rank_index(5, 100.0), 4);
        // +Inf 先被非有限守卫拦下回退 0（不是 >=100 的末位分支）。
        assert_eq!(v583_nearest_rank_index(5, f64::INFINITY), 0);
        assert_eq!(v583_nearest_rank_index(0, 50.0), 0);
        assert_eq!(v583_nearest_rank_index(1, 50.0), 0);
        // 逐位对照原式：有限 (0,100) 区间内与旧公式一致。
        for n in 1usize..=64 {
            for step in 1..=999 {
                let p = step as f64 / 10.0;
                let expect = ((p / 100.0 * n as f64).ceil() as usize)
                    .saturating_sub(1)
                    .min(n - 1);
                assert_eq!(v583_nearest_rank_index(n, p), expect, "n={n} p={p}");
            }
        }
        // 与 nearest_rank_pct 的端到端关系：常规数据取到的仍是同一元素。
        let sorted = [10u64, 20, 30, 40, 50];
        assert_eq!(nearest_rank_pct(&sorted, 50.0), sorted[v583_nearest_rank_index(5, 50.0)]);
        assert_eq!(nearest_rank_pct(&sorted, 50.0), 30);
    }

    // ---------- v0.2.592：分页 / 导出 offset 饱和转 i64 ----------
    #[test]
    fn v592_offset_as_i64_branches() {
        // 常规值：0 仍是 0，正整数原样（offset=0 时 SQL 与旧行为一致）。
        assert_eq!(v592_offset_as_i64(0), 0i64);
        assert_eq!(v592_offset_as_i64(1), 1i64);
        assert_eq!(v592_offset_as_i64(100), 100i64);
        assert_eq!(v592_offset_as_i64(50_000), 50_000i64);
        // 边界：64 位下 i64::MAX 原样，MAX+1 及以上封顶 i64::MAX（绝不回绕成负）。
        if usize::BITS >= 64 {
            assert_eq!(v592_offset_as_i64(i64::MAX as usize), i64::MAX);
            assert_eq!(v592_offset_as_i64(i64::MAX as usize + 1), i64::MAX);
        }
        // 极值：usize::MAX 在 64 位直转会得 -1，这里必须饱和到 i64::MAX，恒为正。
        assert_eq!(v592_offset_as_i64(usize::MAX), i64::MAX);
        assert!(v592_offset_as_i64(usize::MAX) > 0);
        // 与旧内联式 `offset.min(i64::MAX as usize) as i64` 逐值一致。
        for o in [0usize, 1, 2, 63, 64, 1000, 1_000_000, usize::MAX] {
            assert_eq!(v592_offset_as_i64(o), o.min(i64::MAX as usize) as i64);
        }
    }

    /// v0.2.641：`v641_fail_attempts_eff` 与原内联 if 式对照（逐项期望值由 Python 大整数实算）。
    #[test]
    fn v641_fail_attempts_eff_matches_inline() {
        use super::v641_fail_attempts_eff;
        let old = |ok_i: i64, fail_n: i64, total_i: i64| -> i64 {
            if total_i > 0 {
                fail_n.max(0).min(total_i - ok_i.max(0).min(total_i))
            } else {
                fail_n.max(0)
            }
        };
        let table: [(i64, i64, i64, i64); 18] = [
            (0, 0, 0, 0),
            (0, 5, 0, 5),
            (10, -3, 5, 0),
            (0, 7, 10, 7),
            (0, 20, 10, 10),
            (30, 20, 10, 0),
            (-10, -5, -3, 0),
            (i64::MAX, i64::MAX, i64::MAX, 0),
            (i64::MAX, 0, i64::MAX, 0),
            (i64::MAX, i64::MIN, i64::MAX, 0),
            (i64::MIN, i64::MIN, i64::MIN, 0),
            (i64::MIN, 0, 10, 0),
            (i64::MIN, 10, 10, 10),
            (4, 3, 7, 3),
            (3, 4, 7, 4),
            (i64::MAX, i64::MAX, 0, i64::MAX),
            (-1, 5, 5, 5),
            (i64::MIN, i64::MAX, i64::MAX, i64::MAX),
        ];
        for (ok_i, fail_n, total_i, want) in table {
            assert_eq!(
                v641_fail_attempts_eff(ok_i, fail_n, total_i),
                want,
                "k=({ok_i},{fail_n},{total_i})"
            );
            assert_eq!(v641_fail_attempts_eff(ok_i, fail_n, total_i), old(ok_i, fail_n, total_i));
        }
    }

    /// v0.2.653：`v653_should_trim_rows` 与原内联 `max_rows > 0 && written % 512 == 0` 逐位对照
    /// （u64 边界期望值由 Python 大整数实算：u64::MAX % 512 == 511）。
    #[test]
    fn v653_should_trim_rows_matches_inline() {
        let old = |max_rows: u64, written: u64| -> bool { max_rows > 0 && written % 512 == 0 };
        let table: [(u64, u64, bool); 18] = [
            (0, 0, false),
            (0, 1, false),
            (0, 512, false),
            (0, 1024, false),
            (0, u64::MAX, false),
            (1, 0, true),
            (1, 1, false),
            (1, 511, false),
            (1, 512, true),
            (1, 513, false),
            (1, 1024, true),
            (50_000, 0, true),
            (50_000, 1023, false),
            (50_000, 1024, true),
            (50_000, u64::MAX, false),
            (u64::MAX, 511, false),
            (u64::MAX, 512, true),
            (u64::MAX, u64::MAX, false),
        ];
        for (max_rows, written, want) in table {
            assert_eq!(v653_should_trim_rows(max_rows, written), want, "m={max_rows} w={written}");
            assert_eq!(v653_should_trim_rows(max_rows, written), old(max_rows, written));
        }
        // 边界复算：u64::MAX = 512 * 36028797018963967 + 511，故不整除。
        assert_eq!(u64::MAX % 512, 511);
        for w in 0u64..=2048 {
            assert_eq!(v653_should_trim_rows(7, w), old(7, w), "w={w}");
        }
    }

    // ---------- v0.2.666：调用记录补站点/主机（site/site_host）并落库查询 ----------
    #[test]
    fn v666_apply_site_and_callhist_site_roundtrip() {
        use super::v666_apply_site;
        // 纯函数：chat_url 主机优先于 base_url；已有 site_host/site 不覆盖。
        let mut r = CallRecord::default();
        r.gid = "g1".into();
        v666_apply_site(
            &mut r,
            Some("g1"),
            Some("  站点甲  "),
            Some("https://www.api.example.com/v1"),
            Some("https://backup.example.com/v1"),
        );
        assert_eq!(r.site_host, "api.example.com");
        assert_eq!(r.site, "站点甲");
        // chat_url 不可解析 → 回落 base_url。
        let mut r = CallRecord::default();
        r.gid = "g2".into();
        v666_apply_site(&mut r, Some("g2"), None, Some("not a url"), Some("https://www.b.example.com/v1"));
        assert_eq!(r.site_host, "b.example.com");
        assert_eq!(r.site, "g2", "组名缺失回落组 id");
        // 组名空白视作缺失；无组信息 site 回落 rec.gid、site_host 保持空串。
        let mut r = CallRecord::default();
        r.gid = "g3".into();
        v666_apply_site(&mut r, Some("gid3"), Some("   "), Some("https://www./v1"), None);
        assert_eq!(r.site_host, "");
        assert_eq!(r.site, "gid3");
        let mut r = CallRecord::default();
        r.gid = "g4".into();
        v666_apply_site(&mut r, None, None, None, None);
        assert_eq!(r.site_host, "");
        assert_eq!(r.site, "g4");
        // 已有值不被覆盖（如调用方显式指定）。
        let mut r = CallRecord::default();
        r.gid = "g5".into();
        r.site_host = "keep.example.com".into();
        r.site = "保留站".into();
        v666_apply_site(&mut r, Some("g5"), Some("新站"), Some("https://new.example.com/v1"), None);
        assert_eq!(r.site_host, "keep.example.com");
        assert_eq!(r.site, "保留站");

        // 落库 + row_to_json + q 搜索 site/site_host。
        let dir = std::env::temp_dir().join(format!(
            "gwcallhist_666_site_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let store = CallHistStore::open_lazy(&dir);
        store.set_enabled(true, Some(1000)).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            store.ensure_writer();
            let mut rec = CallRecord::default();
            rec.ts = 1_700_000_000_000;
            rec.gid = "g1".into();
            rec.model = "m".into();
            rec.account = "a".into();
            rec.ok = true;
            rec.site_host = "api.example.com".into();
            rec.site = "示例站".into();
            store.record(rec, "p".into(), 0.0);
            tokio::time::sleep(Duration::from_millis(400)).await;
        });
        let v = store.query(&CallHistQuery::default());
        assert_eq!(v["total"], 1, "{v}");
        assert_eq!(v["rows"][0]["site_host"], "api.example.com", "{v}");
        assert_eq!(v["rows"][0]["site"], "示例站", "{v}");
        let vh = store.query(&CallHistQuery {
            q: Some("api.example".into()),
            ..Default::default()
        });
        assert_eq!(vh["total"], 1, "q 命中 site_host: {vh}");
        let vs = store.query(&CallHistQuery {
            q: Some("示例".into()),
            ..Default::default()
        });
        assert_eq!(vs["total"], 1, "q 命中 site: {vs}");
        // 旧 26 列手写 INSERT 仍兼容，新列默认空串。
        let db = dir.join("call_history.db");
        {
            let conn = init_db(&db).unwrap();
            conn.execute(
                "INSERT INTO call_history (ts,gid,provider,model,account,stream,ms,ok,note,protocol,req_model,real_model,status,ttft_ms,prompt_tokens,completion_tokens,cached_tokens,client_key,proxy,attempt,err_kind,cost_usd,total_ms,gen_ms,gen_tps,recovered) VALUES (1700000000001,'legacyg','p','m','a',0,10,1,'','chat','m','m',200,0,0,0,0,'','',1,'',0.0,10,10,0.0,0)",
                [],
            )
            .unwrap();
        }
        let v2 = store.query(&CallHistQuery {
            q: Some("legacyg".into()),
            ..Default::default()
        });
        assert_eq!(v2["total"], 1, "{v2}");
        assert_eq!(v2["rows"][0]["site"], "", "{v2}");
        assert_eq!(v2["rows"][0]["site_host"], "", "{v2}");
        store.clear().unwrap();
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // v0.2.667：旧库（26 列、无 site_host/site）只读查询 / q 搜索 / CSV 导出不得变空。
    #[test]
    fn v667_legacy_db_without_site_columns_still_queryable() {
        let dir = std::env::temp_dir().join(format!(
            "gwcallhist_667_legacy_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("call_history.db");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE call_history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    ts INTEGER NOT NULL, gid TEXT NOT NULL, provider TEXT NOT NULL,
                    model TEXT NOT NULL, account TEXT NOT NULL, stream INTEGER NOT NULL,
                    ms INTEGER NOT NULL, ok INTEGER NOT NULL, note TEXT NOT NULL,
                    protocol TEXT NOT NULL, req_model TEXT NOT NULL, real_model TEXT NOT NULL,
                    status INTEGER NOT NULL, ttft_ms INTEGER NOT NULL,
                    prompt_tokens INTEGER NOT NULL, completion_tokens INTEGER NOT NULL,
                    cached_tokens INTEGER NOT NULL, client_key TEXT NOT NULL, proxy TEXT NOT NULL,
                    attempt INTEGER NOT NULL, err_kind TEXT NOT NULL, cost_usd REAL NOT NULL,
                    total_ms INTEGER NOT NULL DEFAULT 0, gen_ms INTEGER NOT NULL DEFAULT 0,
                    gen_tps REAL NOT NULL DEFAULT 0, recovered INTEGER NOT NULL DEFAULT 0
                );
                INSERT INTO call_history (ts,gid,provider,model,account,stream,ms,ok,note,protocol,req_model,real_model,status,ttft_ms,prompt_tokens,completion_tokens,cached_tokens,client_key,proxy,attempt,err_kind,cost_usd,total_ms,gen_ms,gen_tps,recovered)
                VALUES (1700000000000,'legacyg','p','m','a',0,12,1,'','chat','m','m',200,0,3,4,0,'','',1,'',0.5,12,12,0.0,0);",
            )
            .unwrap();
        }
        let store = CallHistStore::open_lazy(&dir);
        store.set_enabled(true, Some(1000)).unwrap();
        let conn = open_ro(&db).unwrap();
        assert!(!callhist_has_site_cols(&conn), "测试前提：旧库没有站点列");
        drop(conn);
        // 全量查询：旧行仍可见，站点列回落空串。
        let v = store.query(&CallHistQuery::default());
        assert_eq!(v["total"], 1, "{v}");
        assert_eq!(v["rows"][0]["gid"], "legacyg", "{v}");
        assert_eq!(v["rows"][0]["site"], "", "{v}");
        assert_eq!(v["rows"][0]["site_host"], "", "{v}");
        assert_eq!(v["summary"]["ok"], 1, "{v}");
        // q 搜索命中旧列（gid），不得因缺站点列而整页失败。
        let vq = store.query(&CallHistQuery {
            q: Some("legacyg".into()),
            ..Default::default()
        });
        assert_eq!(vq["total"], 1, "{vq}");
        assert_eq!(vq["rows"][0]["gid"], "legacyg", "{vq}");
        // CSV 导出同样不因缺列变空。
        let csv = store.export_csv(&CallHistQuery::default());
        assert!(csv.contains("legacyg"), "{csv}");
        store.set_enabled(false, None).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod v678_tests {
    use super::{
        today_call_acc_from_db, v678_avg_1dp, v678_call_channel, v678_rate_per, CallChannel,
        TodayCallAcc,
    };

    #[test]
    fn v678_call_channel_splits_gateway_and_relay() {
        // 订阅池 provider 命中（含大小写/空白）归 relay。
        for p in [
            "workbuddy",
            "workbuddy_intl",
            "trae",
            "codex",
            "copilot",
            "gemini",
            "claude",
            "qoder",
            "codearts",
            "doubao",
            " TRAE ",
            "Claude",
        ] {
            assert_eq!(v678_call_channel(p, ""), CallChannel::Relay, "gid={p}");
            assert_eq!(v678_call_channel("", p), CallChannel::Relay, "provider={p}");
            assert_eq!(v678_call_channel("g1", p), CallChannel::Relay, "provider={p}");
        }
        // 普通网关组 / 空串归 gateway。
        for (gid, provider) in [
            ("sensenova", "api.openai.com"),
            ("hms_100milionseek", "openai.example.com"),
            ("", ""),
            ("  ", "  "),
            ("trae2", "not-a-provider"),
        ] {
            assert_eq!(
                v678_call_channel(gid, provider),
                CallChannel::Gateway,
                "gid={gid} provider={provider}"
            );
        }
    }

    #[test]
    fn v679_provider_plugin_keys_classify_as_relay() {
        for key in [
            "@magpie-community/opencode-zcode-auth|zcode",
            "pkg|provider",
            " PKG | minimax-design ",
        ] {
            assert_eq!(v678_call_channel(key, ""), CallChannel::Relay, "key={key}");
            assert_eq!(v678_call_channel("", key), CallChannel::Relay, "key={key}");
            assert_eq!(
                v678_call_channel(key, key),
                CallChannel::Relay,
                "key={key}"
            );
        }
        for key in ["|", "a|", "|b", "a | ", " sensenova ", "g1"] {
            assert_eq!(
                v678_call_channel(key, ""),
                CallChannel::Gateway,
                "key={key}"
            );
        }
        let mut acc = TodayCallAcc::default();
        acc.add_record("@magpie-community/opencode-zcode-auth|zcode", "", true, 320, false, 0);
        assert_eq!(acc.gateway.attempts, 0);
        assert_eq!(acc.relay.ok, 1);
        assert_eq!(acc.relay.ms_sum, 320);
    }

    #[test]
    fn v678_accumulation_keeps_channels_separate_and_saturates() {
        let mut acc = TodayCallAcc::default();
        // gateway：一条成功流式（ttft=200）+ 一条失败（ttft 不计）
        acc.add_record("sensenova", "api.example.com", true, 1000, true, 200);
        acc.add_record("sensenova", "api.example.com", false, 500, true, 100);
        // relay：一条成功非流式（ttft 不计）
        acc.add_record("trae", "trae", true, 300, false, 50);
        acc.add_record("trae", "trae", true, 700, true, 0);

        assert_eq!(acc.gateway.attempts, 2);
        assert_eq!(acc.gateway.ok, 1);
        assert_eq!(acc.gateway.fail, 1);
        assert_eq!(acc.gateway.ms_sum, 1500);
        assert_eq!(acc.gateway.ok_ms_sum, 1000);
        assert_eq!(acc.gateway.ttft_stream_n, 1);
        assert_eq!(acc.gateway.ttft_stream_ms_sum, 200);

        assert_eq!(acc.relay.attempts, 2);
        assert_eq!(acc.relay.ok, 2);
        assert_eq!(acc.relay.fail, 0);
        assert_eq!(acc.relay.ms_sum, 1000);
        assert_eq!(acc.relay.ok_ms_sum, 1000);
        assert_eq!(acc.relay.ttft_stream_n, 0);

        let total = acc.total();
        assert_eq!(total.attempts, 4);
        assert_eq!(total.ok, 3);
        assert_eq!(total.fail, 1);
        assert_eq!(total.ms_sum, 2500);
        assert_eq!(total.ttft_stream_n, 1);
        // total 不污染两通道自身。
        assert_eq!(acc.gateway.attempts, 2);
        assert_eq!(acc.relay.attempts, 2);

        // 极端累计不 panic、不回绕。
        for _ in 0..4 {
            acc.add_record("trae", "trae", true, u64::MAX, true, u64::MAX);
        }
        assert!(acc.relay.attempts >= 5);
        assert!(acc.relay.ms_sum >= (u64::MAX as u128) * 4);
        let _ = acc.total();
    }

    #[test]
    fn v678_to_json_separates_fields_and_guards_zero_denominators() {
        let acc = TodayCallAcc::default();
        let v = acc.to_json("2027-01-02", 1_000_000, 1_000_000, "sqlite");
        assert_eq!(v["source"], "sqlite");
        assert_eq!(v["elapsed_secs"], 0);
        assert_eq!(v["gateway"]["scope"], "gateway");
        assert_eq!(v["gateway"]["label"], "gateway_8787");
        assert_eq!(v["gateway_8787"]["calls"], 0);
        assert_eq!(v["relay"]["scope"], "relay");
        for ch in ["gateway", "relay", "total", "all"] {
            assert_eq!(v[ch]["calls"], 0, "{ch}");
            assert_eq!(v[ch]["success_pct"], 0.0, "{ch}");
            assert_eq!(v[ch]["avg_ms"], 0.0, "{ch}");
            assert_eq!(v[ch]["qps"], 0.0, "{ch}");
            assert!(v[ch]["success_pct"].is_number(), "{ch}");
        }

        let mut acc = TodayCallAcc::default();
        acc.add_record("g1", "api.example.com", true, 100, true, 40);
        acc.add_record("g1", "api.example.com", false, 300, false, 0);
        acc.add_record("g1", "api.example.com", true, 200, true, 0);
        acc.add_record("gemini", "gemini", true, 600, true, 100);
        // 60 秒已过：3 条 gateway / 60s = 3 rpm；1 条 relay。
        let v = acc.to_json("2027-01-02", 0, 60_000, "sqlite");
        assert_eq!(v["elapsed_secs"], 60);
        assert_eq!(v["gateway"]["calls"], 3);
        assert_eq!(v["gateway"]["ok"], 2);
        assert_eq!(v["gateway"]["fail"], 1);
        assert_eq!(v["gateway"]["success_pct"], 66.7);
        assert_eq!(v["gateway"]["fail_pct"], 33.3);
        assert_eq!(v["gateway"]["avg_ms"], 200.0);
        assert_eq!(v["gateway"]["ok_avg_ms"], 150.0);
        assert_eq!(v["gateway"]["ttft_avg_ms"], 40.0);
        assert_eq!(v["gateway"]["ttft_stream_n"], 1);
        assert_eq!(v["gateway"]["req_per_min"], 3.0);
        assert_eq!(v["gateway"]["qps"], 0.05);
        // relay 与 gateway 独立：只有 1 条且 100% 成功。
        assert_eq!(v["relay"]["calls"], 1);
        assert_eq!(v["relay"]["success_pct"], 100.0);
        assert_eq!(v["relay"]["avg_ms"], 600.0);
        assert_eq!(v["relay"]["ttft_avg_ms"], 100.0);
        // total 正确合并两通道。
        assert_eq!(v["total"]["calls"], 4);
        assert_eq!(v["total"]["ok"], 3);
        assert_eq!(v["total"]["fail"], 1);
        assert_eq!(v["all"]["calls"], 4);

        // 纯函数边界：分母 0、窗口 0、超大值。
        assert_eq!(v678_avg_1dp(0, 0), 0.0);
        assert_eq!(v678_avg_1dp(10, 2), 5.0);
        assert_eq!(v678_avg_1dp(1, 3), 0.3);
        assert_eq!(v678_rate_per(10, 0, 60), 0.0);
        assert_eq!(v678_rate_per(10, 60, 0), 0.0);
        assert_eq!(v678_rate_per(10, 30, 60), 20.0);
        assert!(v678_rate_per(u64::MAX, 1, u64::MAX).is_finite());
    }

    #[test]
    fn v678_today_acc_from_db_filters_by_day_and_falls_back_on_legacy_schema() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "gwcallhist_678_{}_{}",
            std::process::id(),
            stamp
        ));
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("call_history.db");
        {
            let conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE call_history (
                    ts INTEGER NOT NULL, gid TEXT NOT NULL, provider TEXT NOT NULL,
                    ok INTEGER NOT NULL, ms INTEGER NOT NULL, stream INTEGER NOT NULL,
                    ttft_ms INTEGER NOT NULL
                );
                INSERT INTO call_history VALUES (1000,'sensenova','api.example.com',1,100,1,20);
                INSERT INTO call_history VALUES (2000,'trae','trae',0,50,1,10);
                INSERT INTO call_history VALUES (2000,'trae','trae',1,150,1,30);
                INSERT INTO call_history VALUES (999,'sensenova','api.example.com',1,999,1,99);",
            )
            .unwrap();
        }
        let acc = today_call_acc_from_db(&db, 1000, 200_000).unwrap();
        assert_eq!(acc.gateway.attempts, 1);
        assert_eq!(acc.gateway.ok, 1);
        assert_eq!(acc.gateway.ms_sum, 100);
        assert_eq!(acc.gateway.ttft_stream_n, 1);
        assert_eq!(acc.relay.attempts, 2);
        assert_eq!(acc.relay.ok, 1);
        assert_eq!(acc.relay.fail, 1);
        assert_eq!(acc.relay.ms_sum, 200);
        assert_eq!(acc.relay.ttft_stream_n, 1);
        // 同一 db/时间桶再查走缓存，结果一致。
        let acc2 = today_call_acc_from_db(&db, 1000, 200_100).unwrap();
        assert_eq!(acc, acc2);

        // 旧库只有 ts/gid/ok/ms 也能读出，不缺整块。
        let legacy = dir.join("legacy.db");
        {
            let conn = rusqlite::Connection::open(&legacy).unwrap();
            conn.execute_batch(
                "CREATE TABLE call_history (ts INTEGER, gid TEXT, ok INTEGER, ms INTEGER);
                 INSERT INTO call_history VALUES (1000,'sensenova',1,100);
                 INSERT INTO call_history VALUES (1000,'doubao',0,30);",
            )
            .unwrap();
        }
        let lacc = today_call_acc_from_db(&legacy, 1000, 200_000).unwrap();
        assert_eq!(lacc.gateway.attempts, 1);
        assert_eq!(lacc.gateway.ok, 1);
        assert_eq!(lacc.relay.attempts, 1);
        assert_eq!(lacc.relay.fail, 1);
        // 文件不存在 → None（调用方回落热环）。
        assert!(today_call_acc_from_db(&dir.join("missing.db"), 1000, 200_000).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
