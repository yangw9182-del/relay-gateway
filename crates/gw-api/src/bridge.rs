//! 华为云码道 (`codearts_bridge.py`) 原生 Rust 零常驻适配器。
//!
//! 按需调用本机 `codearts run --format json`，平时 0 后台进程、0 内存占用；
//! 超时用 `taskkill /T /F` 清整棵进程树，防 Node 子进程泄漏 ~400MB。

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const MODELS: &[&str] = &[
    "huaweicloud-maas/GLM-5.2",
    "huaweicloud-maas/glm-5.2-sft-harmony",
    "huaweicloud-maas/openpangu-2.0-flash",
    "huaweicloud-maas/openpangu-2.0-pro",
];

pub fn resolve_codearts_model(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let norm = trimmed
        .rsplit('/')
        .next()
        .unwrap_or(trimmed)
        .to_ascii_lowercase()
        .replace(['-', '_'], "");
    match norm.as_str() {
        "glm5.2" | "glm52" => Some("huaweicloud-maas/GLM-5.2"),
        "glm5.2sftharmony" | "glm5.2arktsspark" => Some("huaweicloud-maas/glm-5.2-sft-harmony"),
        "openpangu2.0flash" => Some("huaweicloud-maas/openpangu-2.0-flash"),
        "openpangu2.0pro" => Some("huaweicloud-maas/openpangu-2.0-pro"),
        _ => MODELS.iter().copied().find(|m| m.eq_ignore_ascii_case(trimmed)),
    }
}

pub fn cli_path() -> PathBuf {
    if let Some(p) = std::env::var_os("CODEARTS_CLI_PATH") {
        let pb = PathBuf::from(p);
        if pb.exists() {
            return pb;
        }
    }
    #[cfg(windows)]
    if let Some(up) = std::env::var_os("USERPROFILE") {
        return PathBuf::from(up)
            .join(".codeartsdoer")
            .join("installers")
            .join("codearts.cmd");
    }
    PathBuf::from("codearts")
}

pub fn messages_to_prompt(messages: &[Value]) -> String {
    let mut parts = Vec::new();
    for m in messages {
        let role = m.get("role").and_then(Value::as_str).unwrap_or("user");
        let txt = match m.get("content") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(arr)) => arr
                .iter()
                .filter_map(|x| x.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        };
        if !txt.trim().is_empty() {
            if role == "user" && messages.len() == 1 {
                parts.push(txt);
            } else {
                parts.push(format!("[{role}]\n{txt}"));
            }
        }
    }
    parts.join("\n\n")
}

fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    #[cfg(not(windows))]
    let _ = pid;
}

/// 阻塞式按需执行一次 `codearts run`，在 `spawn_blocking` 中调用。
pub fn call_codearts_sync(model: &str, prompt: &str, timeout_secs: u64) -> Result<String, String> {
    let target_model = resolve_codearts_model(model)
        .ok_or_else(|| format!("CodeArts CLI 暂不支持模型 {model}"))?;
    let bin = cli_path();
    if !bin.exists() && bin.is_absolute() {
        return Err(format!("未找到 CodeArts CLI：{}", bin.display()));
    }

    let mut cmd = Command::new(&bin);
    cmd.args(["run", "--format", "json", "-m", target_model, prompt])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("拉起 codearts CLI 失败：{e}"))?;
    let pid = child.id();
    let deadline = Instant::now() + Duration::from_secs(timeout_secs.max(10));

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取 codearts stdout".to_string())?;
    let reader = BufReader::new(stdout);
    let mut chunks = Vec::new();
    let mut errors = Vec::new();

    for line in reader.lines().map_while(Result::ok) {
        if Instant::now() > deadline {
            kill_tree(pid);
            return Err(format!("codearts 执行超时（>{timeout_secs}s）已清理进程树"));
        }
        let t = line.trim();
        if !t.starts_with('{') {
            continue;
        }
        if let Ok(ev) = serde_json::from_str::<Value>(t) {
            match ev.get("type").and_then(Value::as_str) {
                Some("text") => {
                    if let Some(txt) = ev.pointer("/part/text").and_then(Value::as_str) {
                        if !txt.is_empty() {
                            chunks.push(txt.to_string());
                        }
                    }
                }
                Some("error") => {
                    errors.push(ev.to_string());
                }
                _ => {}
            }
        }
    }

    let status = child.wait().map_err(|e| e.to_string())?;
    let text = chunks.join("");
    if !text.is_empty() {
        return Ok(text);
    }
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    Err(format!("codearts 退出码 {:?}，无输出", status.code()))
}

pub fn chat_response_json(model: &str, text: &str) -> Value {
    let prompt_tok = 16;
    let comp_tok = ((text.chars().count() / 3).max(1)) as u64;
    json!({
        "id": format!("chatcmpl_codearts_{}", std::process::id()),
        "object": "chat.completion",
        "model": model,
        "choices": [{
            "index": 0,
            "message": {"role": "assistant", "content": text},
            "finish_reason": "stop"
        }],
        "usage": {
            "prompt_tokens": prompt_tok,
            "completion_tokens": comp_tok,
            "total_tokens": prompt_tok + comp_tok
        }
    })
}
