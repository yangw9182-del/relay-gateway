//! C4: 按需 Claude Max CLI / TuiDrive 桥接器（关闭/闲置时零常驻进程与零内存）。
//!
//! v0.2.567：`normalize_cli_gateway_url` 剥完尾随 `/` 后再 `trim_end` 一次，
//! 避免 `"http:// /"` 这类斜杠后夹空白的输入把空白带进 base URL；正常地址逐字节不变。
//!
//! v0.2.589：会话摘要与返回体的按字符截断（`stdout.chars().take(N).collect()`）抽成纯函数
//! `v589_cli_truncate_chars`，按 Unicode 标量截断，不切开多字节字符。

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
        let cwd = normalize_cli_workdir(workdir);
        let gateway = normalize_cli_gateway_url(gateway_url);
        let mut cmd = Command::new(bin);
        if bin == "claude" {
            cmd.args(["-p", prompt, "--output-format", "json"]);
            cmd.env("ANTHROPIC_BASE_URL", gateway);
            if !gateway_key.is_empty() {
                cmd.env("ANTHROPIC_AUTH_TOKEN", gateway_key);
            }
        } else {
            cmd.args(["exec", prompt]);
            cmd.env("OPENAI_BASE_URL", format!("{gateway}/v1"));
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
            last_output_preview: v589_cli_truncate_chars(&stdout, 240),
            running: false,
        };
        {
            let mut g = self.sessions.lock();
            if let Some(map) = g.as_mut() {
                // v0.2.652：容量守卫改走纯函数 v652_cli_session_map_full。
                if v652_cli_session_map_full(map.len()) {
                    map.clear();
                }
                map.insert(sid.clone(), summary);
            }
        }
        Ok(json!({
            "ok": out.status.success(),
            "session_id": sid,
            "code": out.status.code(),
            "stdout": v589_cli_truncate_chars(&stdout, 8000),
            "stderr": v589_cli_truncate_chars(&stderr, 2000),
        }))
    }
}

/// v0.2.652：会话表容量守卫 `map.len() >= 32` 抽成纯函数（满 32 条即整表清空）。
pub fn v652_cli_session_map_full(len: usize) -> bool {
    len >= 32
}

/// 归一化 CLI 工作目录：去掉首尾空白，空白或缺失回落到当前目录 `.`。
/// 正常路径（无首尾空白）逐字节不变，避免把带空白的路径原样传给 `current_dir`。
fn normalize_cli_workdir(workdir: Option<&str>) -> &str {
    workdir
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(".")
}

/// v0.2.589：按 Unicode 标量（char）截取前 `max` 个字符并返回新的 `String`。
/// 与旧内联 `s.chars().take(max).collect()` 逐字符等价：`max == 0` 得空串（guard 提前返回），
/// `max >= s.chars().count()` 原样返回全文；`max = usize::MAX` 也不溢出（`take` 仅递减迭代）。
fn v589_cli_truncate_chars(s: &str, max: usize) -> String {
    if max == 0 || s.is_empty() {
        return String::new();
    }
    s.chars().take(max).collect()
}

/// 归一化网关地址：去掉首尾空白与尾随 `/`，避免环境变量带上空白或双斜杠。
///
/// v0.2.537：保留 `scheme://` 自身的斜杠，`http://` 不再被剥成 `http:`。
fn normalize_cli_gateway_url(gateway_url: &str) -> &str {
    let t = gateway_url.trim();
    let floor = t.find("://").map(|i| i + 3).unwrap_or(0);
    let mut end = t.len();
    while end > floor && t.as_bytes()[end - 1] == b'/' {
        end -= 1;
    }
    // v0.2.567：剥完尾随 `/` 后可能露出一段空白（如 `"http:// /"`），再收一次尾空白。
    t[..end].trim_end()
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

    // ---- §4.426：cli_bridge.rs 三个纯测试：默认关闭/set_enabled 会话表与 Serde 边角、关闭态 run_prompt_blocking 全工具拒绝、启用态不支持工具守卫与会话表保留 ----
    fn summary(
        id: &str,
        tool: &str,
        workdir: &str,
        created: u64,
        preview: &str,
        running: bool,
    ) -> CliSessionSummary {
        CliSessionSummary {
            id: id.to_string(),
            tool: tool.to_string(),
            workdir: workdir.to_string(),
            created_at: created,
            last_output_preview: preview.to_string(),
            running,
        }
    }

    #[test]
    fn cli_bridge_disabled_state_toggle_and_summary_serde_edges() {
        let mgr = CliBridgeManager::new_disabled();
        assert!(!mgr.is_enabled());
        assert!(mgr.list_sessions().is_empty());
        assert!(mgr.sessions.lock().is_none());

        mgr.set_enabled(true);
        assert!(mgr.is_enabled());
        assert!(mgr.list_sessions().is_empty());
        assert!(mgr.sessions.lock().is_some());

        {
            let mut g = mgr.sessions.lock();
            let map = g.as_mut().unwrap();
            map.insert(
                "a".into(),
                summary("a", "claude", "/w1", 111, "preview-a", true),
            );
            map.insert(
                "b".into(),
                summary("b", "codex", ".", 222, "preview-b", false),
            );
        }
        mgr.set_enabled(true);
        let mut list = mgr.list_sessions();
        list.sort_by(|x, y| x.id.cmp(&y.id));
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, "a");
        assert_eq!(list[0].tool, "claude");
        assert_eq!(list[0].workdir, "/w1");
        assert_eq!(list[0].created_at, 111);
        assert_eq!(list[0].last_output_preview, "preview-a");
        assert!(list[0].running);
        assert_eq!(list[1].id, "b");
        assert_eq!(list[1].tool, "codex");
        assert_eq!(list[1].workdir, ".");
        assert_eq!(list[1].created_at, 222);
        assert_eq!(list[1].last_output_preview, "preview-b");
        assert!(!list[1].running);

        let shared = Arc::clone(&mgr);
        shared.set_enabled(false);
        assert!(!mgr.is_enabled());
        assert!(mgr.sessions.lock().is_none());
        assert!(mgr.list_sessions().is_empty());
        shared.set_enabled(true);
        assert!(mgr.is_enabled());
        assert!(mgr.list_sessions().is_empty());

        {
            let mut g = mgr.sessions.lock();
            let map = g.as_mut().unwrap();
            for i in 0..33 {
                let id = format!("s{i:02}");
                map.insert(id.clone(), summary(&id, "claude", ".", i, "", false));
            }
        }
        assert_eq!(mgr.list_sessions().len(), 33);
        {
            let mut g = mgr.sessions.lock();
            g.as_mut().unwrap().insert(
                "s00".into(),
                summary("s00", "codex", "/new", 999, "x", true),
            );
        }
        let s0 = mgr
            .list_sessions()
            .into_iter()
            .find(|s| s.id == "s00")
            .unwrap();
        assert_eq!(s0.tool, "codex");
        assert_eq!(s0.workdir, "/new");
        assert_eq!(s0.created_at, 999);
        assert_eq!(s0.last_output_preview, "x");
        assert!(s0.running);

        let v = serde_json::to_value(summary("id-1", "codex", "D:/w", 42, "hello", true)).unwrap();
        assert_eq!(
            v,
            json!({
                "id": "id-1",
                "tool": "codex",
                "workdir": "D:/w",
                "created_at": 42,
                "last_output_preview": "hello",
                "running": true
            })
        );
        let back: CliSessionSummary = serde_json::from_value(v).unwrap();
        assert_eq!(back.id, "id-1");
        assert_eq!(back.tool, "codex");
        assert_eq!(back.workdir, "D:/w");
        assert_eq!(back.created_at, 42);
        assert_eq!(back.last_output_preview, "hello");
        assert!(back.running);
        let cloned = back.clone();
        assert_eq!(cloned.id, back.id);
        assert!(!format!("{back:?}").is_empty());
        let missing = serde_json::from_value::<CliSessionSummary>(json!({"id": "x"}));
        assert!(missing.is_err());
    }

    #[test]
    fn cli_bridge_disabled_run_prompt_blocking_rejects_every_tool() {
        let mgr = CliBridgeManager::new_disabled();
        let want = "CLI Bridge / TuiDrive 当前未开启，请先启用开关（开启前零内存占用）";
        for (tool, prompt, wd) in [
            ("claude", "hi", None),
            ("codex", "hi", Some(".")),
            ("bogus", "hi", None),
            ("", "", None),
            ("Claude", "x", Some("  ")),
        ] {
            let err = mgr
                .run_prompt_blocking(tool, prompt, wd, "http://127.0.0.1:8788", "key")
                .unwrap_err();
            assert_eq!(err, want, "tool={tool}");
        }
        assert!(!mgr.is_enabled());
        assert!(mgr.sessions.lock().is_none());
        assert!(mgr.list_sessions().is_empty());

        mgr.set_enabled(false);
        assert!(mgr.sessions.lock().is_none());
        assert_eq!(
            mgr.run_prompt_blocking("claude", "p", None, "", "")
                .unwrap_err(),
            want
        );
    }

    #[test]
    fn cli_bridge_enabled_unsupported_tool_guard_preserves_sessions() {
        let mgr = CliBridgeManager::new_disabled();
        mgr.set_enabled(true);
        assert!(mgr.is_enabled());
        assert!(mgr.list_sessions().is_empty());
        let want = "仅支持 claude / codex CLI";
        for tool in [
            "",
            "bogus",
            "Claude",
            "CODEX",
            " claude",
            "claude ",
            "shell",
            "codex-cli",
        ] {
            let err = mgr
                .run_prompt_blocking(tool, "prompt", Some("/tmp"), "http://127.0.0.1:8788", "k")
                .unwrap_err();
            assert_eq!(err, want, "tool={tool:?}");
        }
        assert!(mgr.list_sessions().is_empty());
        assert!(mgr.sessions.lock().as_ref().unwrap().is_empty());

        {
            let mut g = mgr.sessions.lock();
            g.as_mut().unwrap().insert(
                "keep".into(),
                summary("keep", "claude", "/w", 7, "p", false),
            );
        }
        assert_eq!(
            mgr.run_prompt_blocking("Bogus", "p", None, "http://127.0.0.1:8788", "k")
                .unwrap_err(),
            want
        );
        let list = mgr.list_sessions();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "keep");
        assert_eq!(list[0].workdir, "/w");
        assert!(!list[0].running);

        mgr.set_enabled(false);
        assert!(!mgr.is_enabled());
        assert!(mgr.sessions.lock().is_none());
        assert!(mgr.list_sessions().is_empty());
    }

    #[test]
    fn cli_bridge_normalizes_workdir_whitespace_and_empty_fallback() {
        assert_eq!(normalize_cli_workdir(None), ".");
        assert_eq!(normalize_cli_workdir(Some("")), ".");
        assert_eq!(normalize_cli_workdir(Some("   ")), ".");
        assert_eq!(normalize_cli_workdir(Some("\t\r\n")), ".");
        // 正常路径保持逐字节不变。
        assert_eq!(normalize_cli_workdir(Some(".")), ".");
        assert_eq!(normalize_cli_workdir(Some("/w")), "/w");
        assert_eq!(normalize_cli_workdir(Some("D:/work dir")), "D:/work dir");
        // 带首尾空白的路径被剥净，而不是把空白带进 current_dir。
        assert_eq!(normalize_cli_workdir(Some("  /w/path  ")), "/w/path");
        assert_eq!(normalize_cli_workdir(Some("\tD:/w\n")), "D:/w");
    }

    #[test]
    fn cli_bridge_normalizes_gateway_url_whitespace_and_trailing_slash() {
        assert_eq!(
            normalize_cli_gateway_url("http://127.0.0.1:8788"),
            "http://127.0.0.1:8788"
        );
        // 尾随 '/' 与首尾空白一并剥净；正常地址不变。
        assert_eq!(
            normalize_cli_gateway_url("http://127.0.0.1:8788/"),
            "http://127.0.0.1:8788"
        );
        assert_eq!(
            normalize_cli_gateway_url("  http://127.0.0.1:8788///  "),
            "http://127.0.0.1:8788"
        );
        assert_eq!(
            normalize_cli_gateway_url("\thttps://gw.example.com/base/\n"),
            "https://gw.example.com/base"
        );
        assert_eq!(normalize_cli_gateway_url(""), "");
        assert_eq!(normalize_cli_gateway_url("   "), "");
    }

    // v0.2.537：`scheme://` 自身的斜杠不再被当作尾随 `/` 剥掉。
    #[test]
    fn cli_bridge_gateway_url_preserves_scheme_slashes() {
        assert_eq!(normalize_cli_gateway_url("http://"), "http://");
        assert_eq!(normalize_cli_gateway_url("https://"), "https://");
        assert_eq!(normalize_cli_gateway_url("http:///"), "http://");
        assert_eq!(normalize_cli_gateway_url("  http://  "), "http://");
        assert_eq!(
            normalize_cli_gateway_url("http://127.0.0.1:8788///"),
            "http://127.0.0.1:8788"
        );
        assert_eq!(
            normalize_cli_gateway_url("http://127.0.0.1:8788/base//"),
            "http://127.0.0.1:8788/base"
        );
        // 没有 scheme 的纯斜杠串仍全部剥成空串（旧行为不变）。
        assert_eq!(normalize_cli_gateway_url("/"), "");
        assert_eq!(normalize_cli_gateway_url("///"), "");
    }

    // v0.2.567：剥完尾随 `/` 后露出的尾巴空白也一并收掉，常规地址仍逐字节不变。
    #[test]
    fn cli_bridge_v567_gateway_url_trims_whitespace_exposed_after_slashes() {
        // 常规输入（无空白 / 仅首尾空白 / 仅尾斜杠）对比旧行为不变。
        assert_eq!(
            normalize_cli_gateway_url("http://127.0.0.1:8788"),
            "http://127.0.0.1:8788"
        );
        assert_eq!(
            normalize_cli_gateway_url("  http://127.0.0.1:8788/  "),
            "http://127.0.0.1:8788"
        );
        assert_eq!(normalize_cli_gateway_url("http://"), "http://");
        assert_eq!(normalize_cli_gateway_url("http:///"), "http://");
        // 新增：斜杠后夹着空白时，收尾不再留空白。
        assert_eq!(normalize_cli_gateway_url("http:// /"), "http://");
        assert_eq!(normalize_cli_gateway_url("http://127.0.0.1:8788/ "), "http://127.0.0.1:8788");
        assert_eq!(normalize_cli_gateway_url("http:// / "), "http://");
        assert_eq!(normalize_cli_gateway_url("https:// /"), "https://");
        // 没有 scheme 的纯斜杠 / 空白仍退化为空串。
        assert_eq!(normalize_cli_gateway_url(" / "), "");
        assert_eq!(normalize_cli_gateway_url("   "), "");
    }

    // v0.2.589：按字符（Unicode 标量）截断纯函数，与原内联 `chars().take(N).collect()` 同口径。
    #[test]
    fn v589_cli_truncate_chars_keeps_exact_scalar_prefix() {
        // 手算：取前 max 个 char；max == 0 → 空串；max >= 字符数 → 全文（含空串）。
        assert_eq!(v589_cli_truncate_chars("", 0), "");
        assert_eq!(v589_cli_truncate_chars("", 240), "");
        assert_eq!(v589_cli_truncate_chars("abcdef", 0), "");
        assert_eq!(v589_cli_truncate_chars("abcdef", 3), "abc");
        assert_eq!(v589_cli_truncate_chars("abcdef", 6), "abcdef");
        assert_eq!(v589_cli_truncate_chars("abcdef", 100), "abcdef");
        // 多字节字符按标量计 1 个，不按字节截断、不 panic。
        assert_eq!(v589_cli_truncate_chars("中文abc", 2), "中文");
        assert_eq!(v589_cli_truncate_chars("中文abc", 3), "中文a");
        assert_eq!(v589_cli_truncate_chars("中文abc", 5), "中文abc");
        // 4 字节标量（emoji）同样按 1 个字符计。
        assert_eq!(v589_cli_truncate_chars("a😀b", 2), "a😀");
        assert_eq!(v589_cli_truncate_chars("a😀b", 1), "a");
        // 大上限不溢出、原样返回。
        assert_eq!(v589_cli_truncate_chars("tail\n", usize::MAX), "tail\n");
        // 与旧内联写法逐字符等价抽查。
        let s = "网关gateway_x";
        for n in [0usize, 1, 4, 7, 12, 50] {
            assert_eq!(v589_cli_truncate_chars(s, n), s.chars().take(n).collect::<String>());
        }
    }

    // ---------- v0.2.652：会话表容量守卫纯函数 ----------
    #[test]
    fn v652_cli_session_map_full_matches_inline_and_edges() {
        use super::v652_cli_session_map_full;
        assert!(!v652_cli_session_map_full(0));
        assert!(!v652_cli_session_map_full(1));
        assert!(!v652_cli_session_map_full(31));
        assert!(v652_cli_session_map_full(32));
        assert!(v652_cli_session_map_full(33));
        assert!(v652_cli_session_map_full(usize::MAX));
        // 与旧内联 `len >= 32` 逐值一致。
        for n in [0usize, 1, 2, 15, 30, 31, 32, 33, 63, 64, 1024, usize::MAX] {
            let old = n >= 32;
            assert_eq!(v652_cli_session_map_full(n), old, "n={n}");
        }
        // json 布尔放进对象里取字段。
        let obj = json!({
            "at31": v652_cli_session_map_full(31),
            "at32": v652_cli_session_map_full(32)
        });
        assert_eq!(obj["at31"].as_bool(), Some(false));
        assert_eq!(obj["at32"].as_bool(), Some(true));
    }
}
