//! 华为云码道 (`codearts_bridge.py`) 原生 Rust 零常驻适配器。
//!
//! 按需调用本机 `codearts run --format json`，平时 0 后台进程、0 内存占用；
//! 超时用 `taskkill /T /F` 清整棵进程树，防 Node 子进程泄漏 ~400MB。

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};

static CODEARTS_SEM: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);

/// 最多允许 3 个并发 CodeArts CLI 子进程（防 Node 峰值爆炸）。
pub async fn acquire_slot() -> tokio::sync::SemaphorePermit<'static> {
    CODEARTS_SEM
        .acquire()
        .await
        .expect("static codearts semaphore never closes")
}

fn user_env_creds() -> &'static Vec<(String, String)> {
    static CREDS: OnceLock<Vec<(String, String)>> = OnceLock::new();
    CREDS.get_or_init(|| {
        let mut out = Vec::new();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            for name in ["CODEARTS_CLI_AK", "CODEARTS_CLI_SK"] {
                if std::env::var_os(name).is_some() {
                    continue;
                }
                if let Ok(res) = Command::new("reg")
                    .args(["query", r"HKCU\Environment", "/v", name])
                    .creation_flags(0x0800_0000)
                    .output()
                {
                    let txt = String::from_utf8_lossy(&res.stdout);
                    for line in txt.lines() {
                        if line.contains(name) {
                            if let Some(val) = line.split_whitespace().last() {
                                if !val.is_empty() {
                                    out.push((name.to_string(), val.to_string()));
                                }
                            }
                        }
                    }
                }
            }
        }
        out
    })
}

const MODELS: &[&str] = &[
    "huaweicloud-maas/GLM-5.2",
    "huaweicloud-maas/glm-5.2-sft-harmony",
    "huaweicloud-maas/openpangu-2.0-flash",
    "huaweicloud-maas/openpangu-2.0-pro",
];

pub fn resolve_codearts_model(raw: &str) -> Option<&'static str> {
    // v0.2.548：容忍模型名末尾多写的 `/`（如 `prefix/GLM-5.2/`），避免 rsplit 取到空段后误判不支持。
    // v0.2.566：先剥一个前导 UTF-8 BOM（配置/粘贴带入），无 BOM 输入逐位不变。
    let trimmed = raw
        .strip_prefix('\u{feff}')
        .unwrap_or(raw)
        .trim()
        .trim_end_matches('/');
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
    // v0.2.555：角色名先去首尾空白并统一 ASCII 小写（`User` / ` ASSISTANT ` 等写法
    // 不再被丢弃）；正常小写角色逐字节输出不变。
    fn norm_role(m: &Value) -> Option<String> {
        let r = m
            .get("role")
            .and_then(Value::as_str)?
            .trim()
            .to_ascii_lowercase();
        matches!(r.as_str(), "user" | "assistant" | "system").then_some(r)
    }
    let turns: Vec<&Value> = messages.iter().filter(|m| norm_role(m).is_some()).collect();
    let tail_start = turns.len().saturating_sub(4);
    let mut parts = Vec::new();
    for m in &turns[tail_start..] {
        let role = norm_role(m).unwrap_or_else(|| "user".to_string());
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
            parts.push(format!("[{role}] {txt}"));
        }
    }
    let body = if parts.is_empty() {
        "你好".to_string()
    } else {
        parts.join("\n")
    };
    let full = format!("请直接回答用户的问题, 不用自我介绍, 不用询问用户想做什么, 直接给出完整答案。\n{body}");
    let total_chars = full.chars().count();
    if total_chars > 12_000 {
        full.chars().skip(total_chars - 12_000).collect()
    } else {
        full
    }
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

/// 阻塞式按需执行一次 `codearts run`，在 `spawn_blocking` 中调用（带后台硬超时杀树线程防挂死）。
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
    for (k, v) in user_env_creds() {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("拉起 codearts CLI 失败：{e}"))?;
    let pid = child.id();
    let timeout = Duration::from_secs(v658_bridge_timeout_secs(timeout_secs));
    let done = Arc::new(AtomicBool::new(false));
    let timed_out = Arc::new(AtomicBool::new(false));
    let done_w = done.clone();
    let to_w = timed_out.clone();
    // 异步看门狗线程：即使 stdout 彻底无输出阻塞 read()，到期也立即强杀整棵进程树唤醒
    std::thread::spawn(move || {
        let start = std::time::Instant::now();
        while start.elapsed() < timeout {
            if done_w.load(Ordering::Acquire) {
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        if !done_w.load(Ordering::Acquire) {
            to_w.store(true, Ordering::Release);
            kill_tree(pid);
        }
    });

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| {
            done.store(true, Ordering::Release);
            kill_tree(pid);
            "无法读取 codearts stdout".to_string()
        })?;
    let reader = BufReader::new(stdout);
    let mut chunks = Vec::new();
    let mut errors = Vec::new();

    for line in reader.lines().map_while(Result::ok) {
        if timed_out.load(Ordering::Acquire) {
            break;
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
                Some("error") | Some("error_warning") => {
                    errors.push(ev.to_string());
                }
                _ => {}
            }
        }
    }

    done.store(true, Ordering::Release);
    if timed_out.load(Ordering::Acquire) {
        let _ = child.wait();
        return Err(format!("codearts 执行超时（>{timeout_secs}s）已清理进程树"));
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

/// v0.2.584：把 completion_tokens 估算公式抽成纯函数（正常输入与原内联式逐位一致）。
///
/// - `chars` 为 0 时退化守卫按 1 字符算（≥1 / 3 → 0，再 `.max(1)` → 1）；
/// - `chars / 3` 饱和转 u64（32 位目标上 usize::MAX 不截断）；
/// - 最终至少 1 token。
fn v584_completion_tokens(chars: usize) -> u64 {
    let n = chars.max(1);
    u64::try_from(n / 3).unwrap_or(u64::MAX).max(1)
}

/// v0.2.646：chat_response_json 的 `total_tokens` 饱和求和抽成纯函数。
///
/// 与旧内联式 `prompt_tok.saturating_add(comp_tok)` 全 u64 域逐位一致：
/// 常规输入直接相加；和溢出 u64 时饱和到 `u64::MAX`，不回绕。
fn v646_chat_total_tokens(prompt_tok: u64, comp_tok: u64) -> u64 {
    prompt_tok.saturating_add(comp_tok)
}

/// v0.2.658：codearts CLI 看门狗超时秒数下限（纯函数）—— `timeout_secs.max(10)`。
///
/// 与旧内联式 `Duration::from_secs(timeout_secs.max(10))` 逐值一致：
/// 0..=9 抬到 10；10 及以上（含 `u64::MAX`）原样返回。纯整数比较，无算术溢出。
pub fn v658_bridge_timeout_secs(timeout_secs: u64) -> u64 {
    timeout_secs.max(10)
}

pub fn chat_response_json(model: &str, text: &str) -> Value {
    let prompt_tok: u64 = 16;
    // v0.2.533：`chars().count()` 是 usize，32 位目标上超大文本直接 `as u64` 只做零扩展，
    // 这里显式饱和转 u64；`total_tokens` 用 `saturating_add` 防止极端长度下溢出。
    // v0.2.584：估算公式收口到 v584_completion_tokens（加退化守卫，常规输入逐位一致）。
    let comp_tok: u64 = v584_completion_tokens(text.chars().count());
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
            "total_tokens": v646_chat_total_tokens(prompt_tok, comp_tok)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- §4.533：bridge.rs 纯逻辑直测 resolve_codearts_model / messages_to_prompt / chat_response_json 的边界（无文件/网络依赖） ----
    #[test]
    fn codearts_model_prompt_and_usage_edges() {
        assert_eq!(resolve_codearts_model(""), None);
        assert_eq!(resolve_codearts_model("   "), None);
        assert_eq!(resolve_codearts_model("unknown/model"), None);
        assert_eq!(
            resolve_codearts_model("glm-5.2"),
            Some("huaweicloud-maas/GLM-5.2")
        );
        assert_eq!(
            resolve_codearts_model("huaweicloud-maas/GLM_5.2"),
            Some("huaweicloud-maas/GLM-5.2")
        );
        assert_eq!(
            resolve_codearts_model("huaweicloud-maas/GLM-5.2-SFT_HARMONY"),
            Some("huaweicloud-maas/glm-5.2-sft-harmony")
        );
        assert_eq!(
            resolve_codearts_model("openpangu_2.0_flash"),
            Some("huaweicloud-maas/openpangu-2.0-flash")
        );
        assert_eq!(
            resolve_codearts_model("prefix/OpenPangu-2.0-Pro"),
            Some("huaweicloud-maas/openpangu-2.0-pro")
        );
        assert_eq!(resolve_codearts_model("/"), None);

        assert_eq!(
            messages_to_prompt(&[]),
            "请直接回答用户的问题, 不用自我介绍, 不用询问用户想做什么, 直接给出完整答案。\n你好"
        );
        assert_eq!(
            messages_to_prompt(&[json!({"role": "user", "content": "   "})]),
            "请直接回答用户的问题, 不用自我介绍, 不用询问用户想做什么, 直接给出完整答案。\n你好"
        );
        let mixed = vec![
            json!({"role": "tool", "content": "ignored"}),
            json!({"role": "system", "content": "sys"}),
            json!({"role": "user", "content": "u1"}),
            json!({"role": "assistant", "content": "a1"}),
            json!({"role": "user", "content": "u2"}),
            json!({"role": "assistant", "content": "a2"}),
            json!({"role": "user", "content": "u3"}),
        ];
        let prompt = messages_to_prompt(&mixed);
        assert!(!prompt.contains("ignored"), "{prompt}");
        // 只保留最近 4 条合法角色轮次（system/u1 被裁掉），tool 角色不进入轮次
        assert!(!prompt.contains("sys"), "{prompt}");
        assert!(!prompt.contains("u1"), "{prompt}");
        assert!(prompt.contains("[assistant] a1"), "{prompt}");
        assert!(prompt.contains("[user] u2"), "{prompt}");
        assert!(prompt.contains("[assistant] a2"), "{prompt}");
        assert!(prompt.contains("[user] u3"), "{prompt}");

        let arr_prompt = messages_to_prompt(&[json!({
            "role": "user",
            "content": [{"text": "part1"}, {"text": 5}, {"text": "part2"}]
        })]);
        assert!(arr_prompt.ends_with("[user] part1\npart2"), "{arr_prompt}");
        let numeric_only = messages_to_prompt(&[json!({"role": "assistant", "content": 7})]);
        assert!(numeric_only.ends_with("\n你好"), "{numeric_only}");

        let long = "汉".repeat(12_001);
        let cut = messages_to_prompt(&[json!({"role": "user", "content": long})]);
        assert_eq!(cut.chars().count(), 12_000);
        assert!(cut.chars().all(|c| c == '汉'), "{}", &cut[..12]);

        let empty = chat_response_json("m", "");
        assert_eq!(empty["model"], "m");
        assert_eq!(empty["usage"]["prompt_tokens"], 16);
        assert_eq!(empty["usage"]["completion_tokens"], 1);
        assert_eq!(empty["usage"]["total_tokens"], 17);
        let multi = chat_response_json("m", "abcdef");
        assert_eq!(multi["usage"]["completion_tokens"], 2);
        assert_eq!(multi["usage"]["total_tokens"], 18);
        assert_eq!(multi["choices"][0]["message"]["content"], "abcdef");
        assert_eq!(multi["choices"][0]["finish_reason"], "stop");
    }

    #[test]
    fn v548_resolve_codearts_model_tolerates_trailing_slash() {
        // 算法：raw.trim() → 去掉末尾连续 '/' → 空则 None；
        // 否则取最后一个 '/' 后的段，转小写并删去 '-'/'_' 后查表。
        // "prefix/GLM-5.2/" 去尾斜杠后末段为 "glm-5.2" → 归一 "glm5.2" → GLM-5.2。
        assert_eq!(
            resolve_codearts_model("prefix/GLM-5.2/"),
            Some("huaweicloud-maas/GLM-5.2")
        );
        // 多个尾斜杠同样被剥掉；前导空白先被 trim。
        assert_eq!(
            resolve_codearts_model("  huaweicloud-maas/openpangu-2.0-pro//  "),
            Some("huaweicloud-maas/openpangu-2.0-pro")
        );
        assert_eq!(
            resolve_codearts_model("glm-5.2///"),
            Some("huaweicloud-maas/GLM-5.2")
        );
        // 只有空白/斜杠的输入剥完为空 → None。
        assert_eq!(resolve_codearts_model(" / "), None);
        assert_eq!(resolve_codearts_model("///"), None);
        // 原有正常输入不受影响。
        assert_eq!(
            resolve_codearts_model("glm-5.2"),
            Some("huaweicloud-maas/GLM-5.2")
        );
    }

    #[test]
    fn v566_resolve_codearts_model_strips_leading_bom() {
        // 手算：BOM 剥掉后与无 BOM 同串同结果；原逻辑 trim/去尾斜杠/归一查表不变。
        assert_eq!(
            resolve_codearts_model("\u{feff}GLM-5.2"),
            Some("huaweicloud-maas/GLM-5.2")
        );
        assert_eq!(
            resolve_codearts_model("\u{feff} prefix/openpangu-2.0-flash/ "),
            Some("huaweicloud-maas/openpangu-2.0-flash")
        );
        // 仅一个 BOM：剥完为空 → None；双 BOM 不吞第二个（残留非表内名 → None）。
        assert_eq!(resolve_codearts_model("\u{feff}"), None);
        assert_eq!(resolve_codearts_model("\u{feff}\u{feff}glm-5.2"), None);
        // 无 BOM 常规输入逐位保持。
        assert_eq!(resolve_codearts_model("   "), None);
        assert_eq!(resolve_codearts_model("unknown-model"), None);
    }

    // ---- v0.2.555：messages_to_prompt 角色大小写/空白归一 ----
    #[test]
    fn v555_messages_to_prompt_normalizes_role_case_and_whitespace() {
        // 手算：输入 4 条消息，角色分别归一为 user / assistant / system，tool 仍被过滤。
        // 全部进入最近 4 条，按 [role] content 用换行连接后拼在固定前缀之后。
        let msgs = vec![
            json!({"role": " USER ", "content": "hi"}),
            json!({"role": "Assistant", "content": [{"text": "ok"}]}),
            json!({"role": "SYSTEM", "content": "sys"}),
            json!({"role": "TOOL", "content": "ignored"}),
        ];
        let prompt = messages_to_prompt(&msgs);
        let want = "请直接回答用户的问题, 不用自我介绍, 不用询问用户想做什么, 直接给出完整答案。\n[user] hi\n[assistant] ok\n[system] sys";
        assert_eq!(prompt, want);
        assert!(!prompt.contains("ignored"), "{prompt}");

        // 仅大小写不同的 5 条合法轮次仍只保留最近 4 条：首条 `USER one` 被裁掉。
        let many = vec![
            json!({"role": "USER", "content": "one"}),
            json!({"role": "User", "content": "two"}),
            json!({"role": "user", "content": "three"}),
            json!({"role": "ASSISTANT", "content": "four"}),
            json!({"role": "System", "content": "five"}),
        ];
        let p2 = messages_to_prompt(&many);
        assert!(!p2.contains("one"), "{p2}");
        assert!(p2.ends_with("[user] two\n[user] three\n[assistant] four\n[system] five"), "{p2}");

        // 只有空白/非法角色时仍回落到默认问候。
        let none = vec![json!({"role": " TOOL ", "content": "x"})];
        assert!(messages_to_prompt(&none).ends_with("\n你好"));
    }

    // ---- v0.2.584：completion_tokens 估算公式纯函数（逐条手算） ----
    #[test]
    fn v584_completion_tokens_matches_inline_and_guards_edges() {
        // 0 字符：退化守卫先按 1 字符 → 0/3=0 → max(1)=1。
        assert_eq!(v584_completion_tokens(0), 1);
        // 1..=5：整除截断为 0 或 1，低位保底 1。
        assert_eq!(v584_completion_tokens(1), 1);
        assert_eq!(v584_completion_tokens(2), 1);
        assert_eq!(v584_completion_tokens(3), 1);
        assert_eq!(v584_completion_tokens(5), 1);
        // 6/3=2，8/3=2（截断），9/3=3，100/3=33。
        assert_eq!(v584_completion_tokens(6), 2);
        assert_eq!(v584_completion_tokens(8), 2);
        assert_eq!(v584_completion_tokens(9), 3);
        assert_eq!(v584_completion_tokens(100), 33);
        // usize::MAX / 3 = 6148914691236517205（floor），在 u64 范围内不饱和。
        assert_eq!(v584_completion_tokens(usize::MAX), 6_148_914_691_236_517_205);
        // 与 chat_response_json 端到端一致：空文本 16+1=17。
        let v = chat_response_json("m", "");
        assert_eq!(v["usage"]["completion_tokens"], 1);
        assert_eq!(v["usage"]["total_tokens"], 17);
    }

    // ---------- v0.2.646：chat total_tokens 饱和求和纯函数 v646_chat_total_tokens ----------
    #[test]
    fn v646_chat_total_tokens_matches_inline_and_edges() {
        use super::v646_chat_total_tokens;
        // 常规与手算锚点：16+1=17、0+0=0、100+200=300。
        assert_eq!(v646_chat_total_tokens(16, 1), 17);
        assert_eq!(v646_chat_total_tokens(0, 0), 0);
        assert_eq!(v646_chat_total_tokens(100, 200), 300);
        // u64 边界：MAX+0 / (MAX-1)+1 恰为 MAX；MAX+1 与 MAX+MAX 饱和不回绕。
        assert_eq!(v646_chat_total_tokens(u64::MAX, 0), 18_446_744_073_709_551_615);
        assert_eq!(v646_chat_total_tokens(u64::MAX - 1, 1), 18_446_744_073_709_551_615);
        assert_eq!(v646_chat_total_tokens(u64::MAX - 16, 16), 18_446_744_073_709_551_615);
        assert_eq!(v646_chat_total_tokens(u64::MAX, 1), 18_446_744_073_709_551_615);
        assert_eq!(v646_chat_total_tokens(u64::MAX - 16, 17), 18_446_744_073_709_551_615);
        assert_eq!(v646_chat_total_tokens(5, u64::MAX), 18_446_744_073_709_551_615);
        assert_eq!(v646_chat_total_tokens(u64::MAX, u64::MAX), 18_446_744_073_709_551_615);
        // 逐组对照旧内联式。
        for a in [0u64, 1, 5, 16, 179, 1_000_000, u64::MAX - 16, u64::MAX - 1, u64::MAX] {
            for b in [0u64, 1, 2, 16, 17, 33, 900, u64::MAX - 16, u64::MAX] {
                let old = a.saturating_add(b);
                assert_eq!(v646_chat_total_tokens(a, b), old, "a={a} b={b}");
            }
        }
        // 端到端：json 数值放进对象里取字段，空文本 16+1=17。
        let v = chat_response_json("m", "");
        assert_eq!(v["usage"]["prompt_tokens"], 16);
        assert_eq!(v["usage"]["completion_tokens"], 1);
        assert_eq!(v["usage"]["total_tokens"], 17);
    }

    // ---------- v0.2.658：v658_bridge_timeout_secs（timeout_secs.max(10)） ----------
    #[test]
    fn v658_bridge_timeout_secs_matches_inline_max10() {
        let vals = [
            0u64,
            1,
            5,
            9,
            10,
            11,
            30,
            120,
            900,
            9_007_199_254_740_991,
            u64::MAX - 1,
            u64::MAX,
        ];
        let mut clamped = 0usize;
        let mut unchanged = 0usize;
        for v in vals {
            let old = v.max(10);
            assert_eq!(v658_bridge_timeout_secs(v), old, "v={v}");
            assert_eq!(v658_bridge_timeout_secs(v), old.max(10), "v={v}");
            if old != v {
                clamped += 1;
            } else {
                unchanged += 1;
            }
        }
        // Python 逐值实算：12 个样本中 0/1/5/9 共 4 个被抬到 10，其余 8 个原样（含 u64::MAX）。
        assert_eq!(vals.len(), 12);
        assert_eq!(clamped, 4);
        assert_eq!(unchanged, 8);
        // 单点边界：9 → 10、10 → 10、11 → 11、u64::MAX 不回绕。
        assert_eq!(v658_bridge_timeout_secs(9), 10);
        assert_eq!(v658_bridge_timeout_secs(10), 10);
        assert_eq!(v658_bridge_timeout_secs(11), 11);
        assert_eq!(v658_bridge_timeout_secs(u64::MAX), u64::MAX);
        // 与 Duration::from_secs 组合同旧内联。
        assert_eq!(
            std::time::Duration::from_secs(v658_bridge_timeout_secs(3)),
            std::time::Duration::from_secs((3u64).max(10))
        );
        assert_eq!(
            std::time::Duration::from_secs(v658_bridge_timeout_secs(45)),
            std::time::Duration::from_secs((45u64).max(10))
        );
        // json 数值放进对象里取字段。
        let obj = serde_json::json!({
            "low": v658_bridge_timeout_secs(0),
            "mid": v658_bridge_timeout_secs(10),
            "high": v658_bridge_timeout_secs(u64::MAX),
        });
        assert_eq!(obj["low"].as_u64(), Some(10));
        assert_eq!(obj["mid"].as_u64(), Some(10));
        assert_eq!(obj["high"].as_u64(), Some(u64::MAX));
    }
}
