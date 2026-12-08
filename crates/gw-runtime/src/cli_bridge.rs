//! C4: 按需 Claude Max CLI / TuiDrive 桥接器（关闭/闲置时零常驻进程与零内存）。

use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chrono::Utc;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CliSessionSummary {
    pub id: String,
    pub tool: String, // "claude" | "codex"
    pub workdir: String,
    pub created_at: u64,
    pub last_output_preview: String,
    pub running: bool,
}

pub struct CliBridgeManager {
    enabled: AtomicBool,
    sessions: Mutex<Option<HashMap<String, CliSessionSummary>>>,
}

impl CliBridgeManager {
    pub fn new_disabled() -> Arc<Self> {
        Arc::new(Self {
            enabled: AtomicBool::new(false),
            sessions: Mutex::new(None),
        })
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Release);
        let mut g = self.sessions.lock();
        if on {
            if g.is_none() {
                *g = Some(HashMap::new());
            }
        } else {
            *g = None;
        }
    }

    pub fn list_sessions(&self) -> Vec<CliSessionSummary> {
        self.sessions
            .lock()
            .as_ref()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    }

    /// 按需启动一次 `claude -p --output-format json` 或 `codex exec` 会话（同步阻塞于工作线程）。
    pub fn run_prompt_blocking(
        &self,
        tool: &str,
        prompt: &str,
        workdir: Option<&str>,
        gateway_url: &str,
        gateway_key: &str,
    ) -> Result<Value, String> {
        if !self.is_enabled() {
            return Err("CLI Bridge / TuiDrive 当前未开启，请先启用开关（开启前零内存占用）".into());
        }
        let bin = match tool {
            "claude" => "claude",
            "codex" => "codex",
            _ => return Err("仅支持 claude / codex CLI".into()),
        };
        let cwd = workdir
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(".");
        let mut cmd = Command::new(bin);
        if bin == "claude" {
            cmd.args(["-p", prompt, "--output-format", "json"]);
            cmd.env("ANTHROPIC_BASE_URL", gateway_url.trim_end_matches('/'));
            if !gateway_key.is_empty() {
                cmd.env("ANTHROPIC_AUTH_TOKEN", gateway_key);
            }
        } else {
            cmd.args(["exec", prompt]);
            cmd.env("OPENAI_BASE_URL", format!("{}/v1", gateway_url.trim_end_matches('/')));
            if !gateway_key.is_empty() {
                cmd.env("OPENAI_API_KEY", gateway_key);
            }
        }
        cmd.current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let out = cmd
            .output()
            .map_err(|e| format!("无法执行 `{bin}`（请确认本机已安装并在 PATH 中）: {e}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).to_string();
        let sid = format!("cli_{}", crate::extra_providers::uuid_v4_hyphenated());
        let summary = CliSessionSummary {
            id: sid.clone(),
            tool: bin.into(),
            workdir: cwd.into(),
            created_at: Utc::now().timestamp() as u64,
            last_output_preview: stdout.chars().take(240).collect(),
            running: false,
        };
        {
            let mut g = self.sessions.lock();
            if let Some(map) = g.as_mut() {
                if map.len() >= 32 {
                    map.clear();
                }
                map.insert(sid.clone(), summary);
            }
        }
        Ok(json!({
            "ok": out.status.success(),
            "session_id": sid,
            "code": out.status.code(),
            "stdout": stdout.chars().take(8000).collect::<String>(),
            "stderr": stderr.chars().take(2000).collect::<String>(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_bridge_zero_state_when_disabled() {
        let mgr = CliBridgeManager::new_disabled();
        assert!(!mgr.is_enabled());
        assert!(mgr.list_sessions().is_empty());
        assert!(mgr.run_prompt_blocking("claude", "hi", None, "http://127.0.0.1:8788", "").is_err());
    }
}
