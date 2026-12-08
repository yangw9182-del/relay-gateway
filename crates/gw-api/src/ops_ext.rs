//! C9: 运维与可观测扩展 — Webhook 通知（Bark/飞书/钉钉/企微）、预算阈值告警、
//! 跨 CLI 统一会话查看器（~/.claude + ~/.codex + ~/.opencode）、CI/CD OIDC 换取短效 ck_ Key、OTLP 上报。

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
    #[serde(default)]
    pub monthly_budget_usd: f64,
    #[serde(default)]
    pub otlp_endpoint: String,
    #[serde(default)]
    pub oidc_trusted_issuer: String,
}

pub struct OpsExtStore {
    path: PathBuf,
    cfg: RwLock<OpsNotifyConfig>,
}

impl OpsExtStore {
    pub fn open_lazy(cfg_dir: &Path) -> Arc<Self> {
        let path = cfg_dir.join("ops_ext.json");
        let cfg = path
            .is_file()
            .then(|| std::fs::read_to_string(&path).ok())
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Arc::new(Self {
            path,
            cfg: RwLock::new(cfg),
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
            && cfg.otlp_endpoint.is_empty()
            && cfg.monthly_budget_usd <= 0.0;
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
        std::fs::write(&self.path, serde_json::to_string_pretty(&cfg).unwrap_or_default())
            .map_err(|e| e.to_string())?;
        *self.cfg.write() = cfg;
        Ok(())
    }

    pub async fn send_alert(&self, client: &Client, title: &str, body: &str) -> Result<Vec<Value>, String> {
        let cfg = self.config();
        let mut results = Vec::new();
        if !cfg.bark_url.trim().is_empty() {
            let url = format!(
                "{}/{}/{}",
                cfg.bark_url.trim().trim_end_matches('/'),
                gw_runtime::trae_auth::url_encode(title),
                gw_runtime::trae_auth::url_encode(body)
            );
            let ok = client.get(&url).send().await.is_ok_and(|r| r.status().is_success());
            results.push(json!({"channel": "bark", "ok": ok}));
        }
        if !cfg.feishu_webhook.trim().is_empty() {
            let ok = client
                .post(cfg.feishu_webhook.trim())
                .json(&json!({"msg_type":"text","content":{"text": format!("[{title}]\n{body}")}}))
                .send()
                .await
                .is_ok_and(|r| r.status().is_success());
            results.push(json!({"channel": "feishu", "ok": ok}));
        }
        if !cfg.dingtalk_webhook.trim().is_empty() {
            let ok = client
                .post(cfg.dingtalk_webhook.trim())
                .json(&json!({"msgtype":"text","text":{"content": format!("[{title}]\n{body}")}}))
                .send()
                .await
                .is_ok_and(|r| r.status().is_success());
            results.push(json!({"channel": "dingtalk", "ok": ok}));
        }
        if !cfg.wecom_webhook.trim().is_empty() {
            let ok = client
                .post(cfg.wecom_webhook.trim())
                .json(&json!({"msgtype":"text","text":{"content": format!("[{title}]\n{body}")}}))
                .send()
                .await
                .is_ok_and(|r| r.status().is_success());
            results.push(json!({"channel": "wecom", "ok": ok}));
        }
        Ok(results)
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
    items.truncate(limit.clamp(1, 100));
    items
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
pub fn validate_oidc_claims(oidc_jwt: &str, required_issuer: &str) -> Result<Value, String> {
    let seg = oidc_jwt.trim().split('.').nth(1).ok_or("无效 OIDC JWT")?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(seg.trim_end_matches('='))
        .map_err(|e| format!("OIDC payload 解码失败: {e}"))?;
    let claims: Value = serde_json::from_slice(&bytes).map_err(|e| format!("OIDC JSON 无效: {e}"))?;
    let iss = claims.get("iss").and_then(Value::as_str).unwrap_or("");
    if !required_issuer.trim().is_empty() && !iss.eq_ignore_ascii_case(required_issuer.trim()) {
        return Err(format!("OIDC issuer `{iss}` 不匹配受信配置 `{required_issuer}`"));
    }
    let exp = claims.get("exp").and_then(Value::as_u64).unwrap_or(0);
    let now = chrono::Utc::now().timestamp() as u64;
    if exp > 0 && exp <= now {
        return Err("OIDC 令牌已过期".into());
    }
    Ok(claims)
}
