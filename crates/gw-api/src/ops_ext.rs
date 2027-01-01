//! C9: 运维与可观测扩展 — Webhook 通知（Bark/飞书/钉钉/企微）、预算阈值告警、
//! 跨 CLI 统一会话查看器（~/.claude + ~/.codex + ~/.opencode）、CI/CD OIDC 换取短效 ck_ Key、OTLP 上报。
//!
//! v0.2.541：OIDC JWT 严格要求恰好三段且各段非空；`exp` 浮点越过 u64 上限时显式饱和到 `u64::MAX`。
//! v0.2.592：本机会话扫描的条数上限夹紧抽成纯函数 `v592_session_scan_limit`（0→1，超 100→100，无 panic）。
//! v0.2.639：预算告警提醒冷却判定 `now.saturating_sub(prev) < window`（仅 `Some(prev)` 分支内）
//! 抽成纯函数 `v639_budget_cooldown_active(now: u64, prev: u64, window: u64) -> bool`（全 u64 域逐位一致，含时钟回拨/饱和边界）；单测 14 → 15。
//! v0.2.642：预算告警显式冷却窗（0 回落 30 天）抽成纯函数 `v642_budget_window_or_default(cooldown_secs: u64) -> u64`
//! （旧内联 `budget_alert_window` 逐值一致，仅替换函数体比较分支）；单测 15 → 16。
//! v0.2.644：预算告警触发判定 `budget_alert_should_fire` 内联的
//! `monthly_budget_usd.is_finite() && monthly_budget_usd > 0.0 && spent_usd.is_finite() && spent_usd >= monthly_budget_usd`
//! 抽成纯函数 `v644_budget_alert_fires(budget_usd: f64, spent_usd: f64) -> bool`（全 f64 域逐位一致，
//! 含 NaN/±Inf/±0/子正规数/相邻浮点边界；原函数名保留为薄包装）；单测 16 → 17。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine as _;
use parking_lot::RwLock;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OpsNotifyConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub bark_url: String,
    #[serde(default)]
    pub feishu_webhook: String,
    #[serde(default)]
    pub dingtalk_webhook: String,
    #[serde(default)]
    pub wecom_webhook: String,
    /// 通用 Webhook（POST `{"title":..,"text":..}`，可接 PushPlus / n8n / 自建机器人）
    #[serde(default)]
    pub generic_webhook: String,
    /// Telegram Bot：`bot<token>` 或完整 `https://api.telegram.org/bot<token>`
    #[serde(default)]
    pub telegram_bot: String,
    /// Telegram 目标 chat_id
    #[serde(default)]
    pub telegram_chat_id: String,
    #[serde(default)]
    pub monthly_budget_usd: f64,
    #[serde(default)]
    pub otlp_endpoint: String,
    #[serde(default)]
    pub oidc_trusted_issuer: String,
    /// 签到结果是否推送（成功概览 + 失败/风控明细）
    #[serde(default)]
    pub notify_checkin: bool,
    /// 预算告警冷却秒数（同一自然月内只推一次为 0）
    #[serde(default)]
    pub budget_alert_cooldown_secs: u64,
}

/// v0.2.521: NaN / Inf budget or spend must never trigger an alert.
/// A non-finite budget is treated as "unset", a non-finite spend as "unknown".
fn budget_alert_should_fire(monthly_budget_usd: f64, spent_usd: f64) -> bool {
    // v0.2.644：判定式改走纯函数 v644_budget_alert_fires（逐位一致）。
    v644_budget_alert_fires(monthly_budget_usd, spent_usd)
}

/// v0.2.644：预算告警触发判定（纯函数，`budget_alert_should_fire` 内联
/// `monthly_budget_usd.is_finite() && monthly_budget_usd > 0.0 && spent_usd.is_finite()
/// && spent_usd >= monthly_budget_usd`）。
///
/// 与旧内联式全 f64 域逐位一致（比较与 `is_finite`，无算术、无溢出、无 panic）：
/// - 预算非有限（NaN / ±Inf）或 `<= 0.0`（含 `+0.0` / `-0.0` / 负数）→ `false`（视作未设预算）；
/// - 花费非有限（NaN / ±Inf）→ `false`（视作未知，不告警）；
/// - 两者均有限、预算 `> 0.0` 且 `spent_usd >= monthly_budget_usd` → `true`（恰等阈值也算超）；
/// - 负零/-0.0 预算因 `> 0.0` 为 false 而落到 `false`；子正规数预算 `> 0.0` 可正常触发。
fn v644_budget_alert_fires(budget_usd: f64, spent_usd: f64) -> bool {
    // v0.2.644：预算有限且为正、花费有限且不低于预算才触发。
    budget_usd.is_finite()
        && budget_usd > 0.0
        && spent_usd.is_finite()
        && spent_usd >= budget_usd
}

/// v0.2.521: effective alert cooldown window; explicit 0 falls back to 30 days.
fn budget_alert_window(cooldown_secs: u64) -> u64 {
    // v0.2.642：0 回落 30 天分支改走纯函数 v642_budget_window_or_default（逐值一致）。
    v642_budget_window_or_default(cooldown_secs)
}

/// v0.2.642：预算告警冷却窗口（纯函数，`budget_alert_window` 内联 `if cooldown_secs == 0`）。
///
/// 与旧内联 `if cooldown_secs == 0 { 2_592_000 } else { cooldown_secs }` 全 u64 域逐值一致：
/// - `cooldown_secs == 0` → `2_592_000`（30 天 = 2_592_000 秒）；
/// - 任意非零值（含 1、`2_592_000` 自身、`u64::MAX`）原样返回，不饱和、不溢出、无 panic。
fn v642_budget_window_or_default(cooldown_secs: u64) -> u64 {
    if cooldown_secs == 0 {
        2_592_000
    } else {
        cooldown_secs
    }
}

/// v0.2.639：预算告警提醒冷却判定（纯函数，`maybe_alert_budget` 在 `Some(prev)` 分支内联）。
///
/// 与旧内联式 `now.saturating_sub(prev) < window` 全 u64 域逐位一致：
/// - `now - prev`（saturating_sub，时钟回拨时饱和为 0）严格小于 `window` → `true`（冷却中，静默跳过）；
/// - 恰等 `window`（含 `window == 0` 的边界）或大于 `window` → `false`（允许推送）；
/// - `now = u64::MAX, prev = 0, window = u64::MAX`：差恰等 window → `false`。
/// 只有比较与饱和减，无溢出、无 panic、无非有限值路径；读写锁与 `Some(prev)` 分支语义不变。
fn v639_budget_cooldown_active(now: u64, prev: u64, window: u64) -> bool {
    // v0.2.639：距上次推送仍在冷却窗口内（含时钟回拨归零）。
    now.saturating_sub(prev) < window
}

/// v0.2.573：通知目标字段归一 —— 先去首尾空白，再仅剥一层前导 UTF-8 BOM，再 trim。
/// 常规输入结果与旧写法 `raw.trim()` 逐字节相同；双 BOM 只剥一层，第二个 BOM 保留。
fn trim_ops_target(raw: &str) -> &str {
    let t = raw.trim();
    t.strip_prefix('\u{feff}').unwrap_or(t).trim()
}

/// v0.2.551：Telegram Bot 发送地址归一。
///
/// - `telegram_bot` 支持三种写法：`<token>`、`bot<token>`、完整 `http(s)://...` 地址；
/// - scheme 判定忽略大小写（旧写法 `starts_with("http")` 会把 `HTTPS://...` 误当 token）；
/// - 完整地址去掉末尾多余斜杠，`scheme://` 自身斜杠保留，避免拼出 `//sendMessage`；
/// - `bot` 前缀只剥一层（旧 `trim_start_matches("bot")` 会把 `botbot...` 全剥掉）。
fn telegram_url(raw: &str) -> String {
    // v0.2.573：先走 trim_ops_target（去空白 + 仅剥一层前导 BOM），常规 token/地址逐字节不变。
    let base = trim_ops_target(raw);
    let lower = base.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let scheme_end = base.find("://").map(|i| i + 3);
        let mut end = base.len();
        while end > 0 && base.as_bytes()[end - 1] == b'/' {
            if scheme_end.is_some_and(|p| end - 1 < p) {
                break;
            }
            end -= 1;
        }
        return format!("{}/sendMessage", &base[..end]);
    }
    let token = base.strip_prefix("bot").unwrap_or(base);
    format!("https://api.telegram.org/bot{token}/sendMessage")
}

pub struct OpsExtStore {
    path: PathBuf,
    cfg: RwLock<OpsNotifyConfig>,
    /// 预算告警上次推送时间（用来做冷却，避免每笔扣费都轰炸一次）
    last_budget_alert: RwLock<Option<u64>>,
}

/// v0.2.572：`ops_ext.json` 解析前的源文本归一：去首尾空白并剥掉一个前导 UTF-8 BOM
/// （Windows 记事本写入常见）。空白 / 仅 BOM 返回 `None`（按默认配置启动，不落损坏副本）；
/// 无 BOM 的常规 JSON 文本与旧写法 `serde_json::from_str(&raw)` 逐字段同结果。
fn ops_ext_source(raw: &str) -> Option<&str> {
    let s = raw.trim();
    let s = s.strip_prefix('\u{feff}').unwrap_or(s).trim();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

impl OpsExtStore {
    pub fn open_lazy(cfg_dir: &Path) -> Arc<Self> {
        let path = cfg_dir.join("ops_ext.json");
        let cfg = match std::fs::read_to_string(&path) {
            Ok(raw) => match ops_ext_source(&raw) {
                None => OpsNotifyConfig::default(),
                Some(src) => match serde_json::from_str::<OpsNotifyConfig>(src) {
                    Ok(c) => c,
                    Err(e) => {
                        // 解析失败按默认（全关）启动，但先留证：否则之后 save() 一落盘，
                        // 用户配好的 webhook / 预算阈值就整份被默认值覆盖。
                        let _ = gw_runtime::registry::stash_corrupt(&path, raw.as_bytes());
                        eprintln!("[ops_ext] ops_ext.json 解析失败，按默认（关闭）启动: {e}");
                        OpsNotifyConfig::default()
                    }
                },
            },
            Err(_) => OpsNotifyConfig::default(),
        };
        Arc::new(Self {
            path,
            cfg: RwLock::new(cfg),
            last_budget_alert: RwLock::new(None),
        })
    }

    pub fn config(&self) -> OpsNotifyConfig {
        self.cfg.read().clone()
    }

    pub fn save(&self, cfg: OpsNotifyConfig) -> Result<(), String> {
        let is_empty = !cfg.enabled
            && cfg.bark_url.is_empty()
            && cfg.feishu_webhook.is_empty()
            && cfg.dingtalk_webhook.is_empty()
            && cfg.wecom_webhook.is_empty()
            && cfg.generic_webhook.is_empty()
            && cfg.telegram_bot.is_empty()
            && cfg.telegram_chat_id.is_empty()
            && cfg.otlp_endpoint.is_empty()
            && trim_ops_target(&cfg.oidc_trusted_issuer).is_empty()
            && !(cfg.monthly_budget_usd.is_finite() && cfg.monthly_budget_usd > 0.0);
        if is_empty {
            if self.path.exists() {
                let _ = std::fs::remove_file(&self.path);
            }
            *self.cfg.write() = OpsNotifyConfig::default();
            return Ok(());
        }
        if let Some(p) = self.path.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        // `unwrap_or_default()` 在序列化失败时会写出**空文件**，下次启动即配置丢失；
        // 改为显式报错并原子替换。
        let txt = serde_json::to_string_pretty(&cfg).map_err(|e| format!("序列化 ops_ext.json 失败: {e}"))?;
        gw_runtime::registry::atomic_write(&self.path, txt.as_bytes())
            .map_err(|e| e.to_string())?;
        *self.cfg.write() = cfg;
        Ok(())
    }

    pub async fn send_alert(&self, client: &Client, title: &str, body: &str) -> Result<Vec<Value>, String> {
        let cfg = self.config();
        let mut results = Vec::new();
        if !trim_ops_target(&cfg.bark_url).is_empty() {
            let url = format!(
                "{}/{}/{}",
                trim_ops_target(&cfg.bark_url).trim_end_matches('/'),
                gw_runtime::trae_auth::url_encode(title),
                gw_runtime::trae_auth::url_encode(body)
            );
            let ok = client.get(&url).send().await.is_ok_and(|r| r.status().is_success());
            results.push(json!({"channel": "bark", "ok": ok}));
        }
        if !trim_ops_target(&cfg.feishu_webhook).is_empty() {
            let ok = client
                .post(trim_ops_target(&cfg.feishu_webhook))
                .json(&json!({"msg_type":"text","content":{"text": format!("[{title}]\n{body}")}}))
                .send()
                .await
                .is_ok_and(|r| r.status().is_success());
            results.push(json!({"channel": "feishu", "ok": ok}));
        }
        if !trim_ops_target(&cfg.dingtalk_webhook).is_empty() {
            let ok = client
                .post(trim_ops_target(&cfg.dingtalk_webhook))
                .json(&json!({"msgtype":"text","text":{"content": format!("[{title}]\n{body}")}}))
                .send()
                .await
                .is_ok_and(|r| r.status().is_success());
            results.push(json!({"channel": "dingtalk", "ok": ok}));
        }
        if !trim_ops_target(&cfg.wecom_webhook).is_empty() {
            let ok = client
                .post(trim_ops_target(&cfg.wecom_webhook))
                .json(&json!({"msgtype":"text","text":{"content": format!("[{title}]\n{body}")}}))
                .send()
                .await
                .is_ok_and(|r| r.status().is_success());
            results.push(json!({"channel": "wecom", "ok": ok}));
        }
        if !trim_ops_target(&cfg.generic_webhook).is_empty() {
            let ok = client
                .post(trim_ops_target(&cfg.generic_webhook))
                .json(&json!({"title": title, "text": body, "body": body, "content": body}))
                .send()
                .await
                .is_ok_and(|r| r.status().is_success());
            results.push(json!({"channel": "webhook", "ok": ok}));
        }
        if !trim_ops_target(&cfg.telegram_bot).is_empty() && !trim_ops_target(&cfg.telegram_chat_id).is_empty() {
            let url = telegram_url(&cfg.telegram_bot);
            let ok = client
                .post(&url)
                .json(&json!({
                    "chat_id": trim_ops_target(&cfg.telegram_chat_id),
                    "text": format!("[{title}]\n{body}"),
                    "disable_web_page_preview": true,
                }))
                .send()
                .await
                .is_ok_and(|r| r.status().is_success());
            results.push(json!({"channel": "telegram", "ok": ok}));
        }
        Ok(results)
    }

    /// 预算阈值检查：当月账本花费超过 `monthly_budget_usd` 时推送一次（带冷却）。
    ///
    /// `spent_usd` 由调用方传入（来自 `LedgerStore::month_spend_usd()`），
    /// 这样本模块不依赖账本，单测不需要数据库。
    pub async fn maybe_alert_budget(
        &self,
        client: &Client,
        spent_usd: f64,
        now: u64,
    ) -> Option<Vec<Value>> {
        let cfg = self.config();
        if !cfg.enabled || !budget_alert_should_fire(cfg.monthly_budget_usd, spent_usd) {
            return None;
        }
        // 冷却：默认 0 表示"当月只报一次"，用 now/2_592_000（≈30 天）分桶判断
        let window = budget_alert_window(cfg.budget_alert_cooldown_secs);
        {
            let last = self.last_budget_alert.read();
            if let Some(prev) = *last {
                // v0.2.639：冷却判定走纯函数 v639_budget_cooldown_active（逐位一致）。
                if v639_budget_cooldown_active(now, prev, window) {
                    return None;
                }
            }
        }
        *self.last_budget_alert.write() = Some(now);
        let body = format!(
            "当月用量花费 ${:.4} 已超过预算 ${:.2}（汇率换算见账本面板）。",
            spent_usd, cfg.monthly_budget_usd
        );
        self.send_alert(client, "RelayGateway 预算告警", &body).await.ok()
    }

    /// 签到结果概览推送（仅在 `notify_checkin` 打开时）。
    pub async fn notify_checkin_summary(
        &self,
        client: &Client,
        provider: &str,
        success: usize,
        already: usize,
        skip: usize,
        fail: usize,
        failures: &[String],
    ) -> Option<Vec<Value>> {
        let cfg = self.config();
        if !cfg.enabled || !cfg.notify_checkin {
            return None;
        }
        let mut body = format!(
            "[{provider}] 成功 {success}，已签 {already}，跳过 {skip}，失败 {fail}"
        );
        if !failures.is_empty() {
            body.push_str("\n失败明细：\n");
            for f in failures.iter().take(10) {
                body.push_str("· ");
                body.push_str(f);
                body.push('\n');
            }
        }
        self.send_alert(client, "RelayGateway 签到结果", &body).await.ok()
    }
}

/// 按需只读扫描本机 Claude / Codex / OpenCode 最近会话索引（不常驻内存）。
pub fn scan_local_sessions(limit: usize) -> Vec<Value> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let mut items = Vec::new();
    let roots = [
        ("claude", home.join(".claude").join("projects")),
        ("codex", home.join(".codex").join("sessions")),
        ("opencode", home.join(".opencode")),
    ];
    for (agent, root) in roots {
        if !root.exists() {
            continue;
        }
        collect_jsonl(&root, agent, &mut items, 2);
    }
    items.sort_by(|a, b| {
        b.get("modified")
            .and_then(Value::as_u64)
            .cmp(&a.get("modified").and_then(Value::as_u64))
    });
    // v0.2.592：夹紧口径抽到 v592_session_scan_limit，常规输入与旧内联 clamp(1, 100) 一致。
    items.truncate(v592_session_scan_limit(limit));
    items
}

/// v0.2.592：`scan_local_sessions` 的条数上限夹紧 —— 等价于 `limit.clamp(1, 100)`。
/// 任何 `usize`（0 / 超界 / 极值）都落在 `[1, 100]`，不会 panic 也不会回绕。
fn v592_session_scan_limit(limit: usize) -> usize {
    match limit {
        0 => 1,
        n if n > 100 => 100,
        n => n,
    }
}

fn collect_jsonl(dir: &Path, agent: &str, out: &mut Vec<Value>, depth: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for ent in rd.flatten() {
        if out.len() >= 120 {
            break;
        }
        let p = ent.path();
        if p.is_dir() && depth > 0 {
            collect_jsonl(&p, agent, out, depth - 1);
        } else if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("jsonl") {
            let meta = std::fs::metadata(&p).ok();
            let modified = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let size = meta.map(|m| m.len()).unwrap_or(0);
            out.push(json!({
                "agent": agent,
                "name": p.file_name().and_then(|s| s.to_str()).unwrap_or(""),
                "path": p.display().to_string(),
                "size_bytes": size,
                "modified": modified,
            }));
        }
    }
}

/// CI/CD OIDC Token 解析并签发短时子密钥材料。
/// v0.2.574：OIDC 文本字段归一 —— 先去首尾空白，再仅剥一层前导 UTF-8 BOM，再 trim。
/// 常规输入与旧写法 `raw.trim()` 逐字节相同；双 BOM 只剥一层（第二个 U+FEFF 保留）。
fn trim_oidc_token(raw: &str) -> &str {
    let t = raw.trim();
    t.strip_prefix('\u{feff}').unwrap_or(t).trim()
}

pub fn validate_oidc_claims(oidc_jwt: &str, required_issuer: &str) -> Result<Value, String> {
    // v0.2.541：JWT 必须是恰好三段（header.payload.signature）且各段非空；
    // 旧写法只看第二段，两段/四段/空签名都会被当成合法令牌继续解析。
    // v0.2.574：先走 trim_oidc_token（去空白 + 仅剥一层前导 BOM）；常规 JWT 逐字节不变。
    let oidc = trim_oidc_token(oidc_jwt);
    let mut parts = oidc.split('.');
    let (Some(header), Some(seg), Some(signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err("无效 OIDC JWT".into());
    };
    if header.trim().is_empty() || seg.trim().is_empty() || signature.trim().is_empty() {
        return Err("无效 OIDC JWT".into());
    }
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(seg.trim_end_matches('='))
        .map_err(|e| format!("OIDC payload 解码失败: {e}"))?;
    let claims: Value = serde_json::from_slice(&bytes).map_err(|e| format!("OIDC JSON 无效: {e}"))?;
    let iss = claims.get("iss").and_then(Value::as_str).unwrap_or("");
    // v0.2.574：required_issuer 同口径归一（仅 BOM / BOM+空白视作未配置）。
    let required = trim_oidc_token(required_issuer);
    if !required.is_empty() && !iss.eq_ignore_ascii_case(required) {
        return Err(format!("OIDC issuer `{iss}` 不匹配受信配置 `{required_issuer}`"));
    }
    let exp = claims.get("exp").and_then(oidc_exp_unix);
    let now = u64::try_from(chrono::Utc::now().timestamp()).unwrap_or(0);
    if let Some(exp) = exp.filter(|e| *e > 0) {
        if exp <= now {
            return Err("OIDC 令牌已过期".into());
        }
    }
    Ok(claims)
}

/// v0.2.660：OIDC `exp` 浮点编码的饱和 / 截断判定抽成纯函数（`oidc_exp_unix` 内联
/// `!f.is_finite() || f < 0.0 → None`、`f >= u64::MAX as f64 → Some(u64::MAX)`、否则 `Some(f as u64)`）。
///
/// 与旧内联式全 f64 域逐位一致（含 NaN / ±Inf / ±0 / 子正规数 / u64 上限相邻浮点）：
/// - 非有限或严格小于 0.0（含 -1.0、-0.1）→ `None`；
/// - `-0.0` 不满足 `< 0.0`，落到 `f as u64` → `Some(0)`；
/// - `0.0 < f < 1.0`（含最小子正规数 `5e-324`、`0.999`）截断为 `Some(0)`；
/// - `0.0 <= f < u64::MAX as f64`（`u64::MAX as f64 == 2^64`）向零截断为 `Some(f as u64)`；
/// - `f >= u64::MAX as f64`（恰等或更大，含 `1e300` / `f64::MAX`）显式饱和为 `Some(u64::MAX)`。
/// 纯比较与截断，无算术溢出、无 panic。
pub fn v660_exp_unix_floor(f: f64) -> Option<u64> {
    if !f.is_finite() || f < 0.0 {
        return None;
    }
    if f >= (u64::MAX as f64) {
        return Some(u64::MAX);
    }
    Some(f as u64)
}

/// v0.2.528：`exp` 兼容整数 / 有限浮点 / 字符串数字三种编码（旧写法只认 `as_u64`，
/// 上游把 `exp` 写成字符串或带小数时会退化成 0 从而跳过过期校验），非数字 / 负数返回 None。
fn oidc_exp_unix(v: &Value) -> Option<u64> {
    if let Some(n) = v.as_u64() {
        return Some(n);
    }
    if let Some(f) = v.as_f64() {
        // v0.2.660：浮点饱和 / 截断判定改走纯函数 v660_exp_unix_floor（逐位一致）。
        return v660_exp_unix_floor(f);
    }
    // v0.2.574：字符串 exp 先走 trim_oidc_token；仅 BOM / BOM+空白 → 空串 → None（视作缺失）。
    v.as_str()
        .map(trim_oidc_token)
        .and_then(|s| s.parse::<u64>().ok())
}

#[cfg(test)]
mod tests {
    use super::{
        budget_alert_should_fire, budget_alert_window, oidc_exp_unix, ops_ext_source, telegram_url,
        trim_oidc_token, trim_ops_target, v592_session_scan_limit, validate_oidc_claims,
        OpsExtStore, OpsNotifyConfig,
    };
    use base64::Engine as _;
    use serde_json::json;

    #[test]
    fn budget_alert_ignores_non_finite_budget_and_spend() {
        assert!(!budget_alert_should_fire(f64::NAN, 100.0));
        assert!(!budget_alert_should_fire(f64::INFINITY, 100.0));
        assert!(!budget_alert_should_fire(0.0, 0.0));
        assert!(!budget_alert_should_fire(-5.0, 100.0));
        assert!(!budget_alert_should_fire(10.0, f64::NAN));
        assert!(!budget_alert_should_fire(10.0, f64::INFINITY));
        assert!(!budget_alert_should_fire(10.0, 9.999));
        assert!(budget_alert_should_fire(10.0, 10.0));
        assert!(budget_alert_should_fire(10.0, 12.5));
    }

    #[test]
    fn budget_alert_window_defaults_to_thirty_days() {
        assert_eq!(budget_alert_window(0), 2_592_000);
        assert_eq!(budget_alert_window(60), 60);
        assert_eq!(budget_alert_window(u64::MAX), u64::MAX);
    }

    #[test]
    fn ops_ext_save_keeps_oidc_issuer_only_config() {
        let dir = std::env::temp_dir().join(format!("gw_ops_ext_oidc_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = OpsExtStore::open_lazy(&dir);
        let mut cfg = OpsNotifyConfig::default();
        cfg.oidc_trusted_issuer = "https://token.actions.githubusercontent.com".into();
        store.save(cfg).unwrap();
        assert!(dir.join("ops_ext.json").is_file());
        let reopened = OpsExtStore::open_lazy(&dir);
        assert_eq!(
            reopened.config().oidc_trusted_issuer,
            "https://token.actions.githubusercontent.com"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ops_ext_save_treats_non_finite_budget_as_unset() {
        let dir = std::env::temp_dir().join(format!("gw_ops_ext_nan_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = OpsExtStore::open_lazy(&dir);
        let mut nan_cfg = OpsNotifyConfig::default();
        nan_cfg.monthly_budget_usd = f64::NAN;
        store.save(nan_cfg).unwrap();
        assert!(!dir.join("ops_ext.json").exists());
        assert_eq!(store.config().monthly_budget_usd, 0.0);
        let mut inf_cfg = OpsNotifyConfig::default();
        inf_cfg.monthly_budget_usd = f64::INFINITY;
        store.save(inf_cfg).unwrap();
        assert!(!dir.join("ops_ext.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn oidc_validate_accepts_string_and_float_exp_and_rejects_expired_forms() {
        let jwt = |payload: &str| {
            let seg = base64::engine::general_purpose::URL_SAFE_NO_PAD
                .encode(payload.as_bytes());
            format!("eyJhbGciOiJub25lIn0.{seg}.sig")
        };
        assert_eq!(oidc_exp_unix(&json!(4102444800u64)), Some(4102444800));
        assert_eq!(oidc_exp_unix(&json!(" 4102444800 ")), Some(4102444800));
        assert_eq!(oidc_exp_unix(&json!(4102444800.9f64)), Some(4102444800));
        assert_eq!(oidc_exp_unix(&json!(-1)), None);
        assert_eq!(oidc_exp_unix(&json!("not-a-number")), None);
        // 字符串形式的已过期 exp 必须被拒绝（旧写法会退化成 0 跳过校验）。
        let expired_str = jwt(r#"{"iss":"https://issuer.example","exp":"1"}"#);
        assert!(validate_oidc_claims(&expired_str, "").is_err());
        // 字符串形式的远期 exp 与浮点 exp 正常通过。
        let future_str = jwt(r#"{"iss":"https://issuer.example","exp":"4102444800"}"#);
        assert!(validate_oidc_claims(&future_str, "https://issuer.example").is_ok());
        let future_float = jwt(r#"{"iss":"https://issuer.example","exp":4102444800.5}"#);
        assert!(validate_oidc_claims(&future_float, "").is_ok());
        // 缺省 / 非数字 exp 保持旧口径不做过期拦截。
        let no_exp = jwt(r#"{"iss":"https://issuer.example"}"#);
        assert!(validate_oidc_claims(&no_exp, "").is_ok());
    }

    // ---------- v0.2.541：OIDC 三段校验与超大浮点 exp 饱和 ----------

    #[test]
    fn v541_oidc_requires_three_non_empty_segments_and_saturates_huge_float_exp() {
        let seg = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(r#"{"iss":"https://issuer.example"}"#.as_bytes());
        let good = format!("eyJhbGciOiJub25lIn0.{seg}.c2ln");
        assert!(validate_oidc_claims(&good, "").is_ok());
        // 恰好三段但前后带空白仍按 trim 后通过。
        assert!(validate_oidc_claims(&format!("  {good}  "), "").is_ok());

        // 旧实现 split('.').nth(1) 会接受两段/四段令牌；现在一律拒绝。
        assert!(validate_oidc_claims(&format!("eyJhbGciOiJub25lIn0.{seg}"), "").is_err());
        assert!(validate_oidc_claims(&format!("a.{seg}.c.d"), "").is_err());
        // 空 header / payload / signature 同样拒绝（错误文案保持“无效 OIDC JWT”）。
        assert_eq!(
            validate_oidc_claims(&format!(".{seg}.c2ln"), "").unwrap_err(),
            "无效 OIDC JWT"
        );
        assert_eq!(
            validate_oidc_claims("a..c2ln", "").unwrap_err(),
            "无效 OIDC JWT"
        );
        assert_eq!(
            validate_oidc_claims(&format!("eyJhbGciOiJub25lIn0.{seg}."), "").unwrap_err(),
            "无效 OIDC JWT"
        );
        // 仅空白段也不算非空。
        assert!(validate_oidc_claims(&format!("  .{seg}.c2ln"), "").is_err());
        assert!(validate_oidc_claims(&format!("a.{seg}.   "), "").is_err());

        // 超过 u64 上限的有限浮点显式饱和到 u64::MAX（1e20 > 2^64≈1.84e19）。
        assert_eq!(oidc_exp_unix(&json!(1e20f64)), Some(u64::MAX));
        // 略低于 2^64 的整数浮点正常转出：2^63 = 9223372036854775808。
        assert_eq!(oidc_exp_unix(&json!(9223372036854775808.0f64)), Some(9223372036854775808));
        // 0 与 0.9 仍截断为 0（validate 把 0 当未设置，不做过期拦截）。
        assert_eq!(oidc_exp_unix(&json!(0.9f64)), Some(0));
    }

    // ---------- v0.2.551：Telegram Bot 地址归一（大小写 scheme / 尾斜杠 / bot 前缀） ----------

    #[test]
    fn v551_telegram_url_normalizes_token_bot_prefix_and_full_url() {
        // 手算：裸 token 与单层 bot 前缀产生同一个标准地址。
        assert_eq!(
            telegram_url("123:ABC"),
            "https://api.telegram.org/bot123:ABC/sendMessage"
        );
        assert_eq!(
            telegram_url("bot123:ABC"),
            "https://api.telegram.org/bot123:ABC/sendMessage"
        );
        // 首尾空白先 trim；`bot` 只剥一层（旧 trim_start_matches 会把两层都剥掉）。
        assert_eq!(
            telegram_url("  bot123:ABC  "),
            "https://api.telegram.org/bot123:ABC/sendMessage"
        );
        assert_eq!(
            telegram_url("botbot123"),
            "https://api.telegram.org/botbot123/sendMessage"
        );
        // 完整地址：大写 scheme 旧版会误判为 token；现在识别为地址并仅剥尾斜杠。
        assert_eq!(
            telegram_url("https://api.telegram.org/bot123:ABC"),
            "https://api.telegram.org/bot123:ABC/sendMessage"
        );
        assert_eq!(
            telegram_url("HTTPS://api.telegram.org/bot123:ABC//"),
            "HTTPS://api.telegram.org/bot123:ABC/sendMessage"
        );
        // 自建反代地址保留路径与 scheme 大小写，只去掉末尾斜杠。
        assert_eq!(
            telegram_url("  Http://tg.internal:8080/bot123/  "),
            "Http://tg.internal:8080/bot123/sendMessage"
        );
        // 只有 scheme 的极端输入保留 scheme://，不 panic 也不拼出空路径。
        assert_eq!(telegram_url("https://"), "https:///sendMessage");
        assert_eq!(
            telegram_url("https://api.telegram.org/bot123/"),
            "https://api.telegram.org/bot123/sendMessage"
        );
    }

    // ---------- v0.2.572：ops_ext.json 源文本去 BOM 后解析 ----------

    #[test]
    fn v572_ops_ext_source_strips_single_bom_and_blank_is_none() {
        // 算式：先 trim 首尾空白，再仅剥一个前导 U+FEFF，再 trim；空则 None。
        assert_eq!(ops_ext_source(""), None);
        assert_eq!(ops_ext_source("   \t\r\n"), None);
        assert_eq!(ops_ext_source("\u{feff}"), None);
        assert_eq!(ops_ext_source("  \u{feff}  \n"), None);
        // 普通 JSON 文本（含首尾空白）去空白后原样返回。
        assert_eq!(ops_ext_source("{}"), Some("{}"));
        assert_eq!(ops_ext_source("  {\"enabled\":true}  "), Some("{\"enabled\":true}"));
        // 前导 BOM 被剥掉；JSON 内容逐字节不变。
        assert_eq!(ops_ext_source("\u{feff}{}"), Some("{}"));
        assert_eq!(ops_ext_source(" \u{feff}{\"a\":1}\n"), Some("{\"a\":1}"));
        // 只剥一个 BOM：第二个 BOM 留在源文本里，交给 serde_json 判为损坏（不静默吞）。
        assert_eq!(ops_ext_source("\u{feff}\u{feff}{}"), Some("\u{feff}{}"));
        // 值中间的 BOM 不受影响。
        assert_eq!(ops_ext_source("{\"a\":\"\u{feff}\"}"), Some("{\"a\":\"\u{feff}\"}"));
    }

    #[test]
    fn v572_open_lazy_loads_bom_prefixed_ops_ext_json() {
        let dir = std::env::temp_dir().join(format!("gw_ops_ext_v572_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("ops_ext.json");
        let body = r#"{"enabled":true,"telegram_bot":"123:ABC","telegram_chat_id":"42","monthly_budget_usd":12.5,"notify_checkin":true}"#;
        // 手算：带一个前导 BOM 的合法 JSON 在旧写法下 serde_json 失败并留 corrupt 副本；
        // 归一后应直接按正常配置载入，且不产生 corrupt 备份。
        std::fs::write(&p, format!("\u{feff}{body}")).unwrap();
        let store = OpsExtStore::open_lazy(&dir);
        let cfg = store.config();
        assert!(cfg.enabled);
        assert_eq!(cfg.telegram_bot, "123:ABC");
        assert_eq!(cfg.telegram_chat_id, "42");
        assert_eq!(cfg.monthly_budget_usd, 12.5);
        assert!(cfg.notify_checkin);
        let corrupt_count = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains("corrupt"))
            .count();
        assert_eq!(corrupt_count, 0, "BOM 文件不应被判损坏");
        // 无 BOM 同内容解析结果一致。
        std::fs::write(&p, body).unwrap();
        let plain = OpsExtStore::open_lazy(&dir).config();
        assert_eq!(plain.telegram_bot, cfg.telegram_bot);
        assert_eq!(plain.monthly_budget_usd, cfg.monthly_budget_usd);
        assert_eq!(plain.enabled, cfg.enabled);
        // 仅 BOM / 纯空白文件按默认（全关）启动，也不落 corrupt 备份。
        std::fs::write(&p, "\u{feff}").unwrap();
        let blank = OpsExtStore::open_lazy(&dir).config();
        assert!(!blank.enabled);
        assert_eq!(blank.monthly_budget_usd, 0.0);
        assert_eq!(blank.telegram_bot, "");
        // 真正损坏的 JSON 仍留证（corrupt 备份）并按默认启动。
        std::fs::write(&p, "{not-json").unwrap();
        let broken = OpsExtStore::open_lazy(&dir).config();
        assert!(!broken.enabled);
        let corrupt_after = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains("corrupt"))
            .count();
        assert_eq!(corrupt_after, 1, "损坏 JSON 仍应另存留证");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.573：通知目标字段（webhook / chat_id / telegram_bot）单 BOM 归一 ----------

    #[test]
    fn v573_trim_ops_target_strips_single_bom_and_keeps_plain_inputs() {
        // 算式：trim → strip_prefix('\u{feff}') 仅剥一层 → 再 trim。
        // 常规输入：无 BOM 时与旧写法 raw.trim() 逐字节一致。
        assert_eq!(trim_ops_target("https://open.feishu.cn/hook/x"), "https://open.feishu.cn/hook/x");
        assert_eq!(trim_ops_target("  https://open.feishu.cn/hook/x \t\n"), "https://open.feishu.cn/hook/x");
        assert_eq!(trim_ops_target("123:ABC"), "123:ABC");
        assert_eq!(trim_ops_target("  -100123  "), "-100123");
        assert_eq!(trim_ops_target(""), "");
        assert_eq!(trim_ops_target("   \t\r\n"), "");
        // 单个前导 BOM：剥掉后取到目标；被空白包住的 BOM 同样剥掉。
        assert_eq!(trim_ops_target("\u{feff}https://hook.example/a"), "https://hook.example/a");
        assert_eq!(trim_ops_target(" \u{feff} 123:ABC \n"), "123:ABC");
        // 仅 BOM / BOM+空白 → 空串（调用方按未配置处理，不发请求）。
        assert_eq!(trim_ops_target("\u{feff}"), "");
        assert_eq!(trim_ops_target("  \u{feff}\t"), "");
        // 只剥一层：双 BOM 剩一个 BOM（非空且在第二层，不静默吞掉）。
        assert_eq!(trim_ops_target("\u{feff}\u{feff}123:ABC"), "\u{feff}123:ABC");
        assert_eq!(trim_ops_target(" \u{feff} \u{feff}x "), "\u{feff}x");
        // 中间的 BOM 不属于前导，原样保留。
        assert_eq!(trim_ops_target("https://a\u{feff}b"), "https://a\u{feff}b");
        // 接线：telegram_url 先走 trim_ops_target，带 BOM 的 token 与去 BOM 后同结果。
        assert_eq!(
            telegram_url("\u{feff}bot123:ABC "),
            telegram_url("bot123:ABC")
        );
        assert_eq!(
            telegram_url("\u{feff}123:ABC"),
            "https://api.telegram.org/bot123:ABC/sendMessage"
        );
        // 双 BOM 经 telegram_url 只剩一层被剥：第二个 BOM 留在 token 里（不吞数据）。
        assert_eq!(
            telegram_url("\u{feff}\u{feff}123:ABC"),
            "https://api.telegram.org/bot\u{feff}123:ABC/sendMessage"
        );
        // 常规完整地址仍逐字节不变。
        assert_eq!(
            telegram_url("https://api.telegram.org/bot123:ABC"),
            "https://api.telegram.org/bot123:ABC/sendMessage"
        );
    }

    #[test]
    fn v573_save_treats_bom_only_oidc_issuer_as_unset() {
        // 算式：is_empty 判定中 oidc_trusted_issuer 先走 trim_ops_target；
        // 仅 BOM / BOM+空白归一为空 → 视作未配置，不落 ops_ext.json。
        let dir = std::env::temp_dir().join(format!("gw_ops_ext_v573_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = OpsExtStore::open_lazy(&dir);
        let mut cfg = OpsNotifyConfig::default();
        cfg.oidc_trusted_issuer = "\u{feff}  ".into();
        store.save(cfg).unwrap();
        assert!(!dir.join("ops_ext.json").exists());
        assert_eq!(store.config().oidc_trusted_issuer, "");
        // 真实 issuer（即使带一个前导 BOM）仍被保留并落盘。
        let mut keep = OpsNotifyConfig::default();
        keep.oidc_trusted_issuer = "\u{feff}https://token.actions.githubusercontent.com".into();
        store.save(keep).unwrap();
        assert!(dir.join("ops_ext.json").is_file());
        let reopened = OpsExtStore::open_lazy(&dir);
        assert_eq!(
            reopened.config().oidc_trusted_issuer,
            "\u{feff}https://token.actions.githubusercontent.com"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.574：OIDC JWT / issuer / 字符串 exp 单 BOM 归一 ----------

    #[test]
    fn v574_trim_oidc_token_strips_single_bom_and_keeps_plain_inputs() {
        // 算式：trim → strip_prefix('\u{feff}') 仅剥一层 → 再 trim；无 BOM 时等价 raw.trim()。
        assert_eq!(trim_oidc_token("abc"), "abc");
        assert_eq!(trim_oidc_token("  abc \t\n"), "abc");
        assert_eq!(trim_oidc_token(""), "");
        assert_eq!(trim_oidc_token("   \r\n\t"), "");
        assert_eq!(trim_oidc_token("\u{feff}abc"), "abc");
        assert_eq!(trim_oidc_token(" \u{feff} abc \n"), "abc");
        // 仅 BOM / BOM+空白 → 空串。
        assert_eq!(trim_oidc_token("\u{feff}"), "");
        assert_eq!(trim_oidc_token(" \u{feff}\t"), "");
        // 只剥一层：双 BOM 剩一个 BOM（非空，长度 = 3 + 3 = 6 字节，不静默吞）。
        assert_eq!(trim_oidc_token("\u{feff}\u{feff}abc"), "\u{feff}abc");
        assert_eq!(trim_oidc_token("\u{feff}\u{feff}abc").len(), 6);
        assert_eq!(trim_oidc_token("\u{feff}\u{feff}"), "\u{feff}");
        // 中间 BOM 不剥。
        assert_eq!(trim_oidc_token("a\u{feff}b"), "a\u{feff}b");
    }

    #[test]
    fn v574_oidc_claims_and_exp_tolerate_single_leading_bom() {
        let seg = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(r#"{"iss":"https://issuer.example","exp":"4102444800"}"#.as_bytes());
        let good = format!("eyJhbGciOiJub25lIn0.{seg}.c2ln");
        // 常规输入：带/不带空白与旧行为一致。
        assert!(validate_oidc_claims(&good, "https://issuer.example").is_ok());
        assert!(validate_oidc_claims(&format!("  {good}  "), "  HTTPS://ISSUER.EXAMPLE ").is_ok());
        // JWT 前一个 BOM：剥掉后可解析，结果与纯 JWT 相同。
        let claims = validate_oidc_claims(&format!("\u{feff}{good}"), "https://issuer.example").unwrap();
        assert_eq!(claims, validate_oidc_claims(&good, "https://issuer.example").unwrap());
        assert_eq!(claims["iss"], json!("https://issuer.example"));
        // 双 BOM：只剥一层，第二层 BOM 留在 header 段（header 不参与解码，仍三段非空）；
        // 关键是不吞第二层：trim_oidc_token 后仍以 U+FEFF 开头。
        assert!(trim_oidc_token(&format!("\u{feff}\u{feff}{good}")).starts_with('\u{feff}'));
        assert!(validate_oidc_claims(&format!("\u{feff}\u{feff}{good}"), "https://issuer.example").is_ok());

        // required_issuer：前一个 BOM（含被空白包住）剥掉后与 iss 匹配；仅 BOM 视作未配置。
        assert!(validate_oidc_claims(&good, "\u{feff}https://issuer.example").is_ok());
        assert!(validate_oidc_claims(&good, " \u{feff}https://issuer.example \n").is_ok());
        assert!(validate_oidc_claims(&good, "\u{feff}").is_ok());
        assert!(validate_oidc_claims(&good, " \u{feff} ").is_ok());
        // 双 BOM issuer：只剥一层，剩下 "\u{feff}https://..." ≠ iss → 拒绝。
        assert!(validate_oidc_claims(&good, "\u{feff}\u{feff}https://issuer.example").is_err());
        // 真不匹配的 issuer 继续拒绝。
        assert!(validate_oidc_claims(&good, "\u{feff}https://evil.example").is_err());

        // 字符串 exp：带一个前导 BOM（含被空白包住）仍解析成同一 unix 秒；双 BOM 保留第二层 → 解析失败 None。
        assert_eq!(oidc_exp_unix(&json!("4102444800")), Some(4102444800));
        assert_eq!(oidc_exp_unix(&json!("\u{feff}4102444800")), Some(4102444800));
        assert_eq!(oidc_exp_unix(&json!(" \u{feff} 4102444800 \n")), Some(4102444800));
        assert_eq!(oidc_exp_unix(&json!("\u{feff}\u{feff}4102444800")), None);
        assert_eq!(oidc_exp_unix(&json!("\u{feff}")), None);
        assert_eq!(oidc_exp_unix(&json!("  \u{feff} ")), None);
        // 数字形式 exp 不受影响。
        assert_eq!(oidc_exp_unix(&json!(4102444800u64)), Some(4102444800));
    }

    // ---------- v0.2.592：本机会话扫描条数上限夹紧 ----------
    #[test]
    fn v592_session_scan_limit_branches() {
        // 常规区间 [1, 100] 原样返回，与旧内联 `limit.clamp(1, 100)` 一致。
        assert_eq!(v592_session_scan_limit(1), 1);
        assert_eq!(v592_session_scan_limit(2), 2);
        assert_eq!(v592_session_scan_limit(50), 50);
        assert_eq!(v592_session_scan_limit(99), 99);
        assert_eq!(v592_session_scan_limit(100), 100);
        // 下界 0 → 1；上界 101 及以上 → 100。
        assert_eq!(v592_session_scan_limit(0), 1);
        assert_eq!(v592_session_scan_limit(101), 100);
        assert_eq!(v592_session_scan_limit(120), 100);
        assert_eq!(v592_session_scan_limit(1000), 100);
        // 极值：usize::MAX 不回绕、不 panic，封顶 100。
        assert_eq!(v592_session_scan_limit(usize::MAX), 100);
        // 与旧内联写法逐值一致。
        for l in [0usize, 1, 2, 99, 100, 101, 120, 9999, usize::MAX] {
            assert_eq!(v592_session_scan_limit(l), l.clamp(1, 100));
        }
    }

    // ---------- v0.2.639：预算告警冷却判定抽成纯函数 v639_budget_cooldown_active ----------
    #[test]
    fn v639_budget_cooldown_active_branches_match_inline_and_edges() {
        use super::v639_budget_cooldown_active;
        let mut cases = 0u32;
        // 手算：prev=1000, window=600 → 差 >= 600 放行，差 < 600 冷却中（时钟回拨差归 0 → 冷却中）。
        assert!(!v639_budget_cooldown_active(1600, 1000, 600));
        assert!(v639_budget_cooldown_active(1599, 1000, 600));
        assert!(v639_budget_cooldown_active(1000, 1000, 600));
        assert!(v639_budget_cooldown_active(500, 1000, 600));
        // 无上次推送（None 分支不进函数）：prev=0 是等价边界，差恰等 window 放行。
        assert!(v639_budget_cooldown_active(0, 0, 600));
        assert!(!v639_budget_cooldown_active(600, 0, 600));
        // window == 0：旧式 `x < 0` 在 u64 恒 false（含回拨饱和为 0），不再静默。
        assert!(!v639_budget_cooldown_active(0, 0, 0));
        assert!(!v639_budget_cooldown_active(1000, 1000, 0));
        assert!(!v639_budget_cooldown_active(u64::MAX, 0, 0));
        // window == 1：只有差 0（含时钟回拨）才冷却中。
        assert!(v639_budget_cooldown_active(1000, 1000, 1));
        assert!(v639_budget_cooldown_active(0, 1, 1));
        assert!(!v639_budget_cooldown_active(1001, 1000, 1));
        assert!(!v639_budget_cooldown_active(u64::MAX, u64::MAX - 1, 1));
        // u64 极值：差恰等 window 放行 / 差 window-1 冷却 / 时钟回拨归零不溢出。
        assert!(!v639_budget_cooldown_active(u64::MAX, 0, u64::MAX));
        assert!(!v639_budget_cooldown_active(u64::MAX, 0, u64::MAX - 1));
        assert!(v639_budget_cooldown_active(u64::MAX, 1, u64::MAX));
        assert!(!v639_budget_cooldown_active(u64::MAX, 1, u64::MAX - 1));
        assert!(v639_budget_cooldown_active(0, u64::MAX, u64::MAX));
        assert!(v639_budget_cooldown_active(100, u64::MAX, 600));
        assert!(!v639_budget_cooldown_active(100, u64::MAX, 0));
        assert!(v639_budget_cooldown_active(u64::MAX, u64::MAX, u64::MAX - 1));
        assert!(!v639_budget_cooldown_active(u64::MAX, u64::MAX, 0));
        assert!(v639_budget_cooldown_active(u64::MAX, u64::MAX, u64::MAX));
        // 逐组对照旧内联式：now 6 × prev 7 × window 6 = 252 组。
        for now in [0u64, 1, 599, 600, 1000, u64::MAX] {
            for prev in [0u64, 1, 400, 1000, 1001, u64::MAX - 1, u64::MAX] {
                for window in [0u64, 1, 2, 599, 600, u64::MAX] {
                    let old = now.saturating_sub(prev) < window;
                    assert_eq!(
                        v639_budget_cooldown_active(now, prev, window),
                        old,
                        "now={now} prev={prev} window={window}"
                    );
                    cases += 1;
                }
            }
        }
        assert_eq!(cases, 252);
    }

    // ---------- v0.2.642：预算告警冷却窗（0 → 30 天）抽成纯函数 v642_budget_window_or_default ----------
    #[test]
    fn v642_budget_window_or_default_branches_match_inline_and_edges() {
        use super::v642_budget_window_or_default;
        // 30 天秒数常量核对：30 * 86400 = 2_592_000。
        assert_eq!(30u64 * 86_400, 2_592_000);
        // 0 → 默认 30 天。
        assert_eq!(v642_budget_window_or_default(0), 2_592_000);
        // 非零原样返回：1、60、一天、30 天自身、30 天 ±1、超大值 u64::MAX 均不改写。
        assert_eq!(v642_budget_window_or_default(1), 1);
        assert_eq!(v642_budget_window_or_default(60), 60);
        assert_eq!(v642_budget_window_or_default(86_400), 86_400);
        assert_eq!(v642_budget_window_or_default(2_591_999), 2_591_999);
        assert_eq!(v642_budget_window_or_default(2_592_000), 2_592_000);
        assert_eq!(v642_budget_window_or_default(2_592_001), 2_592_001);
        assert_eq!(v642_budget_window_or_default(u64::MAX), u64::MAX);
        assert_eq!(v642_budget_window_or_default(1u64 << 63), 1u64 << 63);
        // 逐值对照旧内联 `if` 与预算窗口入口本身（17 个取值）。
        let vals = [
            0u64,
            1,
            2,
            59,
            60,
            3_600,
            86_400,
            2_591_999,
            2_592_000,
            2_592_001,
            2_592_000 * 2,
            1u64 << 32,
            1u64 << 63,
            u64::MAX - 1,
            u64::MAX,
        ];
        let mut cases = 0usize;
        for c in vals {
            let old = if c == 0 { 2_592_000u64 } else { c };
            assert_eq!(v642_budget_window_or_default(c), old, "c={c}");
            assert_eq!(budget_alert_window(c), old, "entry c={c}");
            cases += 1;
        }
        assert_eq!(cases, 15);
    }

    // ---------- v0.2.644：预算告警触发判定抽成纯函数 v644_budget_alert_fires ----------
    #[test]
    fn v644_budget_alert_fires_branches_match_inline_and_edges() {
        use super::{budget_alert_should_fire, v644_budget_alert_fires};
        // 逐位核对常用阈值：9.999 < 10.0 不触发；10.0 恰等触发；12.5 触发（Python struct.pack 核对位型）。
        assert_eq!(9.999f64.to_bits(), 0x4023_ff7c_ed91_6873);
        assert_eq!(10.0f64.to_bits(), 0x4024_0000_0000_0000);
        assert_eq!(12.5f64.to_bits(), 0x4029_0000_0000_0000);
        assert_eq!(0.1f64.to_bits(), 0x3fb9_9999_9999_999a);
        // 常规分支：恰等阈值触发；低于阈值不触发。
        assert!(v644_budget_alert_fires(10.0, 10.0));
        assert!(v644_budget_alert_fires(10.0, 12.5));
        assert!(!v644_budget_alert_fires(10.0, 9.999));
        assert!(v644_budget_alert_fires(0.1, 0.1));
        // 预算非法：NaN / ±Inf / +0.0 / -0.0 / 负数 → 恒 false。
        assert!(!v644_budget_alert_fires(f64::NAN, 100.0));
        assert!(!v644_budget_alert_fires(-f64::NAN, 100.0));
        assert!(!v644_budget_alert_fires(f64::INFINITY, 100.0));
        assert!(!v644_budget_alert_fires(f64::NEG_INFINITY, 100.0));
        assert!(!v644_budget_alert_fires(0.0, 0.0));
        assert!(!v644_budget_alert_fires(-0.0, 0.0));
        assert!(!v644_budget_alert_fires(-0.0, -0.0));
        assert!(!v644_budget_alert_fires(-5.0, 100.0));
        assert!(!v644_budget_alert_fires(-5.0, f64::INFINITY));
        assert!(!v644_budget_alert_fires(f64::MIN, f64::MAX));
        // 花费非法：NaN / ±Inf → 恒 false（即使预算合法）。
        assert!(!v644_budget_alert_fires(10.0, f64::NAN));
        assert!(!v644_budget_alert_fires(10.0, -f64::NAN));
        assert!(!v644_budget_alert_fires(10.0, f64::INFINITY));
        assert!(!v644_budget_alert_fires(10.0, f64::NEG_INFINITY));
        assert!(!v644_budget_alert_fires(f64::MAX, f64::NEG_INFINITY));
        // 极值：预算 f64::MAX 且花费同为 f64::MAX → true；花费取下一个更小浮点（位型 -1）→ false。
        assert!(v644_budget_alert_fires(f64::MAX, f64::MAX));
        let max_down = f64::from_bits(f64::MAX.to_bits() - 1);
        assert!(max_down < f64::MAX);
        assert!(!v644_budget_alert_fires(f64::MAX, max_down));
        // f64::MIN 是最大负有限值（-1.7976931348623157e308），作预算因 <= 0 恒不触发。
        assert!(f64::MIN < 0.0);
        assert!(!v644_budget_alert_fires(f64::MIN, f64::MAX));
        // 5e-324 是 f64 最小正子正规数（位型 0x1），> 0.0 成立。
        assert_eq!(5e-324f64.to_bits(), 0x0000_0000_0000_0001);
        assert!(5e-324f64 > 0.0);
        // 5e-324 预算下 0.0 花费不满足 spent >= budget（0.0 < 5e-324）→ 不触发；恰等 5e-324 才触发。
        assert!(!v644_budget_alert_fires(5e-324, 0.0));
        assert!(v644_budget_alert_fires(5e-324, 5e-324));
        // 相邻浮点：0.1 的下邻 < 0.1 不触发；上邻 >= 0.1 触发（0.1 与上邻的位型差 1）。
        let up = f64::from_bits(0.1f64.to_bits() + 1);
        let down = f64::from_bits(0.1f64.to_bits() - 1);
        assert!(up > 0.1);
        assert!(down < 0.1);
        assert!(v644_budget_alert_fires(0.1, up));
        assert!(!v644_budget_alert_fires(0.1, down));
        assert!(v644_budget_alert_fires(0.1, 0.1));
        // 逐值对照旧内联式：预算 19 × 花费 15 = 285 组，并同时核对薄包装入口。
        let budgets = [
            0.0f64,
            -0.0,
            -5.0,
            -1e-300,
            5e-324,
            0.1,
            1.0,
            9.999,
            10.0,
            10.000000000000002,
            12.5,
            100.0,
            1e6,
            1e300,
            f64::MIN,
            f64::MAX,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ];
        let spends = [
            0.0f64,
            -0.0,
            -1.0,
            -f64::MAX,
            5e-324,
            0.09999999999999999,
            0.1,
            9.999,
            10.0,
            12.5,
            1e6,
            1e300,
            f64::MAX,
            f64::INFINITY,
            f64::NAN,
        ];
        let mut cases = 0usize;
        let mut fires = 0usize;
        for b in budgets {
            for s in spends {
                let old = b.is_finite() && b > 0.0 && s.is_finite() && s >= b;
                let got = v644_budget_alert_fires(b, s);
                assert_eq!(got, old, "b={b} s={s}");
                assert_eq!(budget_alert_should_fire(b, s), old, "wrapper b={b} s={s}");
                if got {
                    fires += 1;
                }
                cases += 1;
            }
        }
        assert_eq!(cases, 285);
        // 手算触发数逐行核对（Python f64 实算）：合法预算行（有限且 >0，共 11 行）命中数按序：
        // 5e-324→9（15 个花费里有限且 >=5e-324 的有 5e-324,0.099...,0.1,9.999,10.0,12.5,1e6,1e300,1.79e308
        //   共 9 个；0.0 与 -0.0 小于 5e-324 不命中）；0.1→7；1.0→6；9.999→6；10.0→5；
        // 10.000000000000002→4；12.5→4；100.0→3；1e6→3；1e300→2；f64::MAX→1；
        // 负数 / -0.0 / +0.0 / f64::MIN（最大负有限值）/ NaN / ±Inf 预算均不触发，f64::MIN→0；
        // 合计 9+7+6+6+5+4+4+3+3+2+1 = 50。
        assert_eq!(fires, 50);
        // 重复调用稳定性：同输入 3 次一致。
        for _ in 0..3 {
            assert!(v644_budget_alert_fires(10.0, 10.0));
            assert!(!v644_budget_alert_fires(10.0, 9.999));
            assert!(!v644_budget_alert_fires(f64::NAN, f64::INFINITY));
        }
    }

    // ---------- v0.2.660：OIDC exp 浮点饱和 / 截断抽成纯函数 v660_exp_unix_floor ----------
    #[test]
    fn v660_exp_unix_floor_matches_inline_and_edges() {
        use super::v660_exp_unix_floor;
        // 旧内联式逐位对照（含 NaN / ±Inf / ±0 / 子正规数 / 相邻浮点边界）。
        let old = |f: f64| -> Option<u64> {
            if !f.is_finite() || f < 0.0 {
                None
            } else if f >= (u64::MAX as f64) {
                Some(u64::MAX)
            } else {
                Some(f as u64)
            }
        };
        // 非有限与负数：None。
        for f in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1.0,
            -0.1,
            f64::MIN,
            -f64::MIN_POSITIVE,
        ] {
            assert_eq!(v660_exp_unix_floor(f), None, "f={f}");
        }
        // -0.0 不小于 0.0：截断到 0。
        assert_eq!(v660_exp_unix_floor(-0.0), Some(0));
        assert_eq!(v660_exp_unix_floor(0.0), Some(0));
        // 子正规数与 (0, 1) 截断为 0（5e-324 位型 0x0000_0000_0000_0001）。
        assert_eq!(v660_exp_unix_floor(f64::from_bits(1)), Some(0));
        assert_eq!(v660_exp_unix_floor(0.999), Some(0));
        assert_eq!(v660_exp_unix_floor(1.9), Some(1));
        // 正常时间戳：向零截断。
        assert_eq!(v660_exp_unix_floor(1_798_794_286.0), Some(1_798_794_286));
        assert_eq!(v660_exp_unix_floor(1_798_794_286.75), Some(1_798_794_286));
        // u64 上限相邻浮点：2^64 以下最近可表示值 2^64 - 2048 精确截断。
        let below = f64::from_bits(0x43EF_FFFF_FFFF_FFFF);
        assert_eq!(below, 18_446_744_073_709_549_568.0);
        assert_eq!(v660_exp_unix_floor(below), Some(18_446_744_073_709_549_568));
        assert_eq!(v660_exp_unix_floor(u64::MAX as f64), Some(u64::MAX));
        assert_eq!(v660_exp_unix_floor(u64::MAX as f64 + 2048.0), Some(u64::MAX));
        assert_eq!(v660_exp_unix_floor(1e300), Some(u64::MAX));
        assert_eq!(v660_exp_unix_floor(f64::MAX), Some(u64::MAX));
        // 逐项对照旧内联式。
        let samples = [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MIN,
            f64::MAX,
            -1.0,
            -0.1,
            -0.0,
            0.0,
            0.999,
            1.0,
            1.9,
            5e-324,
            1e300,
            1_798_794_286.0,
            1_798_794_286.75,
            18_446_744_073_709_549_568.0,
            u64::MAX as f64,
        ];
        let mut some_count = 0usize;
        for f in samples {
            let got = v660_exp_unix_floor(f);
            assert_eq!(got, old(f), "f={f}");
            if got.is_some() {
                some_count += 1;
            }
        }
        // Python 实算：18 个样本中 12 个 Some（-0.0/0.0/0.999/1.0/1.9/5e-324/1e300/两时间戳/两边界/f64::MAX），6 个 None。
        assert_eq!(samples.len(), 18);
        assert_eq!(some_count, 12);
        // 重复调用稳定性。
        for _ in 0..3 {
            assert_eq!(v660_exp_unix_floor(1.9), Some(1));
            assert_eq!(v660_exp_unix_floor(u64::MAX as f64), Some(u64::MAX));
            assert_eq!(v660_exp_unix_floor(f64::NAN), None);
        }
    }
}
