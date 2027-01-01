//! C10 (WSL2 双端接管同步 / Windows 开机自启 / 系统防休眠 / 上游状态页探测) + B8 (GitHub Release 版本更新检查)。
//!
//! 全部按需执行，不启用防休眠时不改动任何系统电源状态或后台轮询。
//!
//! v0.2.588：上游状态探测的耗时从 `as_millis() as u64` 截断改为纯函数
//! `v588_millis_saturating`（超过 `u64::MAX` 毫秒时饱和而非回绕），常规耗时任逐位不变。
//!
//! v0.2.650：上游状态页探测的 `ok` 判定 `status < 500` 抽成纯函数
//! `v650_status_ok_u16`（`u16` 阈值比较），常规状态码逐值不变。

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use reqwest::Client;
use serde_json::{json, Value};

static AWAKE_GUARD: AtomicBool = AtomicBool::new(false);

pub fn is_awake_guard_enabled() -> bool {
    AWAKE_GUARD.load(Ordering::Relaxed)
}

pub fn set_awake_guard(on: bool) -> Result<bool, String> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn SetThreadExecutionState(esFlags: u32) -> u32;
        }
        const ES_CONTINUOUS: u32 = 0x8000_0000;
        const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
        let flags = if on {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        let prev = unsafe { SetThreadExecutionState(flags) };
        if prev == 0 {
            return Err("设置 Windows 防休眠执行状态失败".into());
        }
    }
    AWAKE_GUARD.store(on, Ordering::Release);
    Ok(on)
}

pub fn get_autostart_status() -> bool {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        return RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
            .and_then(|k| k.get_value::<String, _>("RelayGateway"))
            .is_ok();
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn set_autostart(on: bool) -> Result<bool, String> {
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_WRITE};
        use winreg::RegKey;
        let rk = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags("Software\\Microsoft\\Windows\\CurrentVersion\\Run", KEY_WRITE)
            .map_err(|e| format!("打开注册表 Run 键失败: {e}"))?;
        if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            // 桌面端（relay-gateway.exe）没有 `serve` 子命令，多传会被忽略；
            // 这里按可执行文件名给出各自的正确启动方式：
            // - gw-cli.exe：控制台版，必须带 `serve`
            // - relay-gateway.exe：桌面端，带 `--hidden` 静默进托盘，避免开机弹窗口
            let is_cli = exe
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("gw-cli.exe"));
            let cmd = if is_cli {
                format!("\"{}\" serve", exe.display())
            } else {
                format!("\"{}\" --hidden", exe.display())
            };
            rk.set_value("RelayGateway", &cmd).map_err(|e| e.to_string())?;
        } else {
            let _ = rk.delete_value("RelayGateway");
        }
        Ok(on)
    }
    #[cfg(not(windows))]
    {
        let _ = on;
        Err("开机自启目前仅支持 Windows 注册表写入".into())
    }
}

/// 把字符串包成 POSIX shell 单引号字面量（内部单引号写成 `'\''`）。
fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// v0.2.539：去掉 URL 首尾空白与尾斜杠，但保留 `scheme://` 自身的斜杠。
/// 旧写法 `trim_end_matches('/')` 会把 `http://` 剥成 `http:`，随后拼出 `http:/v1`。
fn trim_url_trailing_slashes(raw: &str) -> &str {
    let t = raw.trim();
    let scheme_end = t.find("://").map(|i| i + 3);
    let mut end = t.len();
    while end > 0 && t.as_bytes()[end - 1] == b'/' {
        if scheme_end.is_some_and(|p| end - 1 < p) {
            break;
        }
        end -= 1;
    }
    &t[..end]
}

/// 构造 WSL2 双端接线脚本（URL 去首尾空白与尾斜杠，内容经 JSON 与 shell 双重转义）。
fn wsl_sync_script(gateway_url: &str, api_key: &str) -> String {
    let url = trim_url_trailing_slashes(gateway_url);
    let key = api_key.trim();
    let claude = json!({
        "env": {
            "ANTHROPIC_BASE_URL": url,
            "ANTHROPIC_AUTH_TOKEN": key,
        }
    })
    .to_string();
    let codex = format!(
        "model_provider = \"relay_gateway\"\n[model_providers.relay_gateway]\nname = \"RelayGateway\"\nbase_url = {}\nwire_api = \"responses\"",
        json!(format!("{url}/v1"))
    );
    format!(
        "mkdir -p ~/.claude ~/.codex && printf '%s\\n' {} > ~/.claude/settings.relay.json && printf '%s\\n' {} > ~/.codex/config.relay.toml",
        shell_single_quote(&claude),
        shell_single_quote(&codex),
    )
}

/// 将主机侧 Codex/Claude 接线配置双端同步到 WSL2 发行版 `~`。
pub fn sync_wiring_to_wsl2(gateway_url: &str, api_key: &str) -> Result<Value, String> {
    let list_out = Command::new("wsl.exe")
        .args(["-l", "-q"])
        .output()
        .map_err(|e| format!("未检测到 WSL2 (`wsl.exe`): {e}"))?;
    if !list_out.status.success() {
        return Err("未检测到已安装的 WSL2 发行版".into());
    }
    let raw = String::from_utf16_lossy(
        &list_out
            .stdout
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect::<Vec<_>>(),
    );
    let distros: Vec<String> = raw
        .lines()
        .map(|s| s.trim_matches('\0').trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if distros.is_empty() {
        return Err("WSL2 发行版列表为空".into());
    }

    let script = wsl_sync_script(gateway_url, api_key);

    let mut results = Vec::new();
    for d in &distros {
        let res = Command::new("wsl.exe")
            .args(["-d", d, "--", "sh", "-c", &script])
            .output();
        match res {
            Ok(o) => results.push(json!({"distro": d, "ok": o.status.success()})),
            Err(e) => results.push(json!({"distro": d, "ok": false, "err": e.to_string()})),
        }
    }
    Ok(json!({ "ok": true, "distros": results }))
}

/// v0.2.588：`Duration` 换算为整毫秒 `u64`，超过 `u64::MAX` 时饱和到 `u64::MAX`
/// （旧写法 `as_millis() as u64` 会把 u128 截断回绕）；常规时长逐位一致。
fn v588_millis_saturating(d: std::time::Duration) -> u64 {
    d.as_millis().min(u128::from(u64::MAX)) as u64
}

/// v0.2.650：上游状态页探测的 `ok` 判定 —— `code < 500` 抽成纯函数（`u16` 阈值 500）。
/// 与旧内联式 `r.status().as_u16() < 500` 逐值一致：0..=499 为 true，500..=u16::MAX 为 false。
pub fn v650_status_ok_u16(code: u16) -> bool {
    code < 500
}

/// 并发探测各上游公共服务可达性与响应延时。
pub async fn probe_upstream_statuses(client: &Client) -> Vec<Value> {
    let targets = [
        ("OpenAI Status", "https://status.openai.com/api/v2/status.json"),
        ("Anthropic Status", "https://status.anthropic.com/api/v2/status.json"),
        ("WorkBuddy CN", "https://www.codebuddy.cn"),
        ("Qoder Gateway", "https://gateway.qoder.com.cn"),
        ("CodeArts Huawei", "https://snap-access.cn-north-4.myhuaweicloud.com"),
    ];
    let futs = targets.into_iter().map(|(name, url)| {
        let c = client.clone();
        async move {
            let t0 = std::time::Instant::now();
            match tokio::time::timeout(std::time::Duration::from_secs(6), c.get(url).send()).await {
                Ok(Ok(r)) => json!({
                    "name": name,
                    "url": url,
                    "ok": v650_status_ok_u16(r.status().as_u16()),
                    "status": r.status().as_u16(),
                    "ms": v588_millis_saturating(t0.elapsed()),
                }),
                Ok(Err(e)) => json!({
                    "name": name,
                    "url": url,
                    "ok": false,
                    "error": e.to_string(),
                    "ms": v588_millis_saturating(t0.elapsed()),
                }),
                Err(_) => json!({
                    "name": name,
                    "url": url,
                    "ok": false,
                    "error": "timeout (6s)",
                    "ms": 6000,
                }),
            }
        }
    });
    futures_util::future::join_all(futs).await
}

/// v0.2.568：剥掉单个首部 UTF-8 BOM（`\u{feff}`）；无 BOM 的常规输入逐字节原样返回。
fn strip_utf8_bom(s: &str) -> &str {
    s.strip_prefix('\u{feff}').unwrap_or(s)
}

/// B8: 检查 GitHub Release 最新版本（`yangw9182-del/relay-gateway`）。
pub async fn check_github_update(client: &Client) -> Result<Value, String> {
    let current = env!("CARGO_PKG_VERSION");
    let resp = client
        .get("https://api.github.com/repos/yangw9182-del/relay-gateway/releases/latest")
        .header("user-agent", "RelayGateway-Updater")
        .send()
        .await
        .map_err(|e| format!("检查 GitHub Release 失败: {e}"))?;
    let st = resp.status();
    let v: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 Release 响应失败 ({st}): {e}"))?;
    // v0.2.568：tag 先剥首部 BOM 再 trim（常规 tag 无 BOM 时逐字节不变）。
    let latest_tag = strip_utf8_bom(v.get("tag_name").and_then(Value::as_str).unwrap_or(current))
        .trim()
        .to_string();
    let clean_latest = latest_tag.trim_start_matches(['v', 'V']);
    // 版本号比较：逐段数值比较，避免 `0.2.2` 与 `0.2.10` 这种直接把 0.2.10 判成旧版；预发布后缀低于正式版。
    let has_update = !clean_latest.is_empty()
        && clean_latest != current
        && version_gt(clean_latest, current);
    // 把 release 的资源列出来，桌面端才能一键下载安装包（而不是让用户自己去网页找）。
    let assets: Vec<Value> = v
        .get("assets")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let name = a.get("name")?.as_str()?;
                    let url = a.get("browser_download_url")?.as_str()?;
                    Some(json!({
                        "name": name,
                        "size": a.get("size").and_then(Value::as_u64).unwrap_or(0),
                        "url": url,
                    }))
                })
                .collect()
        })
        .unwrap_or_default();
    // 优先挑 NSIS 安装包；CI 里改名为 `RelayGateway-<ver>-Setup.exe`。
    let setup_url = assets
        .iter()
        .find(|a| {
            a.get("name")
                .and_then(Value::as_str)
                .map(|n| n.to_ascii_lowercase().ends_with("setup.exe"))
                .unwrap_or(false)
        })
        .and_then(|a| a.get("url").and_then(Value::as_str))
        .map(|s| s.to_string());
    Ok(json!({
        "ok": true,
        "current_version": current,
        "latest_tag": latest_tag,
        "has_update": has_update,
        "html_url": v.get("html_url").cloned().unwrap_or(Value::Null),
        "setup_url": setup_url,
        "assets": assets,
        "body": v.get("body").and_then(Value::as_str).unwrap_or("").chars().take(1200).collect::<String>(),
    }))
}

/// 简易语义版本比较：`a > b` 返回 true。
///
/// 数字段按数值比较（`0.2.10 > 0.2.2`）；同位置数字段优先于非数字的预发布后缀；
/// 一方已经结束时，对方的非数字后缀视为预发布（`1.0.0-rc1 < 1.0.0`），多出的数字段仍按与 0 比较处理。
/// 输入两端的空白与可选的 `v`/`V` 前缀会被忽略。
pub(crate) fn version_gt(a: &str, b: &str) -> bool {
    // v0.2.519：纯数字段按「去前导零后的长度 + 字典序」比较，不再 parse::<u64>。
    // 旧写法把超过 u64::MAX 的数字段当成「非数字」：`version_gt("0.2.518",
    // "99999999999999999999")` 会因 (Ok, Err) 误判为 true。任意长度数字段现在都按数值比较。
    fn is_num(s: &str) -> bool {
        !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
    }
    fn num_is_zero(s: &str) -> bool {
        s.bytes().all(|b| b == b'0')
    }
    fn cmp_num(x: &str, y: &str) -> std::cmp::Ordering {
        let xs = x.trim_start_matches('0');
        let ys = y.trim_start_matches('0');
        xs.len().cmp(&ys.len()).then_with(|| xs.cmp(ys))
    }
    // v0.2.522：把预发布标识按「数字段 / 非数字段」切分后逐段比较：
    // 数字段按数值（去前导零后长度 + 字典序），非数字段按字节字典序；缺少的段视为更小
    // （`rc1` > `rc`、`alpha.1` 中 `1` 由外层数字段规则处理）。
    // v0.2.523：按 `char` 边界切分数字/非数字段（多字节 UTF-8 字符整体归入非数字段），
    // 语义与原按字节扫描一致，但不依赖「续字节恰好都不是 ASCII 数字」这一隐式前提。
    fn cmp_ident(x: &str, y: &str) -> std::cmp::Ordering {
        fn runs(s: &str) -> Vec<&str> {
            let mut out = Vec::new();
            let mut start = 0usize;
            let mut prev_digit: Option<bool> = None;
            for (i, c) in s.char_indices() {
                let is_digit = c.is_ascii_digit();
                if let Some(p) = prev_digit {
                    if p != is_digit {
                        out.push(&s[start..i]);
                        start = i;
                    }
                }
                prev_digit = Some(is_digit);
            }
            if start < s.len() {
                out.push(&s[start..]);
            }
            out
        }
        let rx = runs(x);
        let ry = runs(y);
        for i in 0..rx.len().max(ry.len()) {
            match (rx.get(i).copied(), ry.get(i).copied()) {
                (Some(a), Some(b)) => {
                    let da = a.as_bytes()[0].is_ascii_digit();
                    let db = b.as_bytes()[0].is_ascii_digit();
                    let ord = match (da, db) {
                        (true, true) => cmp_num(a, b),
                        // 同位置数字段低于非数字段（semver 预发布标识口径）。
                        (true, false) => std::cmp::Ordering::Less,
                        (false, true) => std::cmp::Ordering::Greater,
                        (false, false) => a.cmp(b),
                    };
                    if ord != std::cmp::Ordering::Equal {
                        return ord;
                    }
                }
                (Some(_), None) => return std::cmp::Ordering::Greater,
                (None, Some(_)) => return std::cmp::Ordering::Less,
                (None, None) => break,
            }
        }
        std::cmp::Ordering::Equal
    }
    // v0.2.568：先剥首部 BOM 再 trim（常规输入与旧写法逐字节一致）。
    let strip = |s: &str| strip_utf8_bom(s.trim()).trim_start_matches(['v', 'V']).to_string();
    let sa = strip(a);
    let sb = strip(b);
    let pa: Vec<&str> = sa.split(['.', '-', '+']).collect();
    let pb: Vec<&str> = sb.split(['.', '-', '+']).collect();
    for i in 0..pa.len().max(pb.len()) {
        match (pa.get(i).copied(), pb.get(i).copied()) {
            (Some(x), Some(y)) => match (is_num(x), is_num(y)) {
                (true, true) => {
                    if cmp_num(x, y) != std::cmp::Ordering::Equal {
                        return cmp_num(x, y) == std::cmp::Ordering::Greater;
                    }
                }
                (true, false) => return true,
                (false, true) => return false,
                (false, false) => {
                    if x != y {
                        // v0.2.522：预发布标识内嵌数字段（rc2 / rc10、alpha2 / alpha10）按数值比较，
                        // 不再纯字典序（旧写法 `rc10 > rc2` 会误判为 false）。纯字母标识结果不变。
                        let ord = cmp_ident(x, y);
                        if ord != std::cmp::Ordering::Equal {
                            return ord == std::cmp::Ordering::Greater;
                        }
                    }
                }
            },
            // b 已结束：a 多出的数字段与隐含 0 比较；非数字段说明 a 是预发布版，低于 b。
            (Some(x), None) => {
                if is_num(x) {
                    if !num_is_zero(x) {
                        return true;
                    }
                } else {
                    return false;
                }
            }
            // a 已结束：b 多出的数字段与隐含 0 比较；b 带预发布后缀则 a 更高。
            (None, Some(y)) => {
                if is_num(y) {
                    if !num_is_zero(y) {
                        return false;
                    }
                } else {
                    return true;
                }
            }
            (None, None) => break,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wsl_sync_script_normalizes_url_and_escapes_shell_quotes() {
        assert_eq!(shell_single_quote("plain"), "'plain'");
        assert_eq!(shell_single_quote("a'b"), "'a'\\''b'");

        let script = wsl_sync_script(" https://example.com:8443/ ", "tok'en");
        assert!(script.contains("https://example.com:8443/v1"), "{script}");
        assert!(!script.contains("https://example.com:8443//v1"), "{script}");
        assert!(script.contains("'\\''"), "单引号必须经 shell 转义: {script}");
        assert!(script.contains("tok"), "密钥应保留在脚本中");
        assert!(script.contains("settings.relay.json"));
        assert!(script.contains("config.relay.toml"));
    }

    // ---------- v0.2.539：URL 尾斜杠剥离保留 scheme:// 自身斜杠 ----------

    #[test]
    fn v539_trim_url_trailing_slashes_keeps_scheme_separator() {
        assert_eq!(trim_url_trailing_slashes("https://example.com/"), "https://example.com");
        assert_eq!(trim_url_trailing_slashes("  https://example.com///  "), "https://example.com");
        assert_eq!(trim_url_trailing_slashes("http://"), "http://");
        assert_eq!(trim_url_trailing_slashes("http:///"), "http://");
        assert_eq!(trim_url_trailing_slashes("https://example.com:8443/"), "https://example.com:8443");
        // 没有 scheme 的路径串维持旧口径：尾斜杠剥到底。
        assert_eq!(trim_url_trailing_slashes("/relay///"), "/relay");
        assert_eq!(trim_url_trailing_slashes(""), "");
        assert_eq!(trim_url_trailing_slashes("   "), "");
    }

    #[test]
    fn v539_wsl_sync_script_does_not_break_scheme_only_url() {
        // 仅有 scheme 的输入：旧版会剥成 `http:` 再拼出 `http:/v1`；新版保留 `http://`。
        let script = wsl_sync_script("http://", "tok");
        assert!(script.contains("http:///v1"), "{script}");
        assert!(!script.contains("\"http://v1\""), "{script}");
        let normal = wsl_sync_script("https://example.com/", "tok");
        assert!(normal.contains("https://example.com/v1"), "{normal}");
        assert!(!normal.contains("https://example.com//v1"), "{normal}");
    }

    #[test]
    fn version_gt_compares_numeric_segments_not_lexicographic() {
        assert!(version_gt("0.2.10", "0.2.2"));
        assert!(!version_gt("0.2.2", "0.2.10"));
        assert!(version_gt("0.2.518", "0.2.517"));
        assert!(version_gt("1.0", "0.9.9"));
        assert!(version_gt("1.0.0.1", "1.0.0"));
        assert!(!version_gt("1.0.0", "1.0.0.0"));
        assert!(!version_gt("0.2.518", "0.2.518"));
    }

    #[test]
    fn version_gt_handles_prerelease_whitespace_and_v_prefix() {
        assert!(version_gt("0.2.518", "0.2.518-rc1"), "正式版应高于同号预发布版");
        assert!(!version_gt("0.2.518-rc1", "0.2.518"));
        assert!(version_gt("1.2.3-rc2", "1.2.3-rc1"));
        assert!(!version_gt("0.2.518", "v0.2.518"), "v 前缀不应影响相等判断");
        assert!(!version_gt("v0.2.518", "0.2.518"));
        assert!(version_gt(" 0.2.519 ", "v0.2.518"));
        assert!(version_gt("v0.2.518", "0.2.518-rc1"), "v 前缀的正式版同样高于预发布版");
    }

    #[test]
    fn version_gt_compares_digit_segments_beyond_u64_range() {
        // v0.2.519：超过 u64::MAX 的数字段仍按数值比较，不能被当成非数字后缀。
        let huge = "99999999999999999999999999999999";
        assert!(version_gt(huge, "1.0.0"));
        assert!(!version_gt("1.0.0", huge));
        assert!(!version_gt("0.2.518", "0.2.99999999999999999999999999"));
        assert!(version_gt("0.2.99999999999999999999999999", "0.2.518"));
        // u64::MAX 与 u64::MAX+1 的边界（旧写法后者 parse 失败）。
        assert!(version_gt("18446744073709551616", "18446744073709551615"));
        assert!(!version_gt("18446744073709551615", "18446744073709551616"));
        // 取消前导零后相等，不误判大小；多出的超长零段与隐含 0 相等。
        assert!(!version_gt("1.002.3", "1.2.3"));
        assert!(!version_gt("1.2.3", "1.002.3"));
        let zeros = format!("1.0.0.{}", "0".repeat(40));
        let tiny = format!("1.0.0.{}1", "0".repeat(40));
        assert!(!version_gt("1.0.0", &zeros));
        assert!(version_gt(&tiny, "1.0.0"));
    }

    #[test]
    fn version_gt_compares_numeric_runs_inside_prerelease_identifiers() {
        // v0.2.522：预发布标识内嵌数字段按数值比较（旧纯字典序 rc2 > rc10 误判）。
        assert!(version_gt("0.2.522-rc10", "0.2.522-rc2"));
        assert!(!version_gt("0.2.522-rc2", "0.2.522-rc10"));
        assert!(version_gt("1.0.0-alpha10", "1.0.0-alpha2"));
        assert!(!version_gt("1.0.0-alpha2", "1.0.0-alpha10"));
        assert!(version_gt("1.0.0-beta10", "1.0.0-alpha99"));
        // 纯字母标识与无数字后缀结果不变。
        assert!(version_gt("1.0.0-beta", "1.0.0-alpha"));
        assert!(!version_gt("1.0.0-alpha", "1.0.0-beta"));
        assert!(version_gt("1.0.0-rc1", "1.0.0-rc"));
        assert!(!version_gt("1.0.0-rc", "1.0.0-rc1"));
        // 同标识相等仍返回 false；内嵌超长数字段不溢出。
        assert!(!version_gt("1.0.0-rc2", "1.0.0-rc2"));
        assert!(version_gt(
            "1.0.0-rc99999999999999999999999999999999",
            "1.0.0-rc99999999999999999999999999999998"
        ));
        assert!(!version_gt(
            "1.0.0-rc99999999999999999999999999999998",
            "1.0.0-rc99999999999999999999999999999999"
        ));
    }

    #[test]
    fn version_gt_handles_multibyte_tail_and_non_ascii_prerelease_without_panic() {
        // v0.2.523：预发布标识含多字节 UTF-8（中文等）时，cmp_ident 按 char 边界切分，
        // 必须安全返回 bool 且结果确定；ASCII 数字段仍按数值比较。
        assert!(!version_gt("1.0.0-中文", "1.0.0"));
        assert!(version_gt("1.0.0", "1.0.0-中文"));
        assert!(!version_gt("1.0.0-中文", "1.0.0-中文"));
        assert!(!version_gt("1.0.0-rc2中", "1.0.0-rc10中"));
        assert!(version_gt("1.0.0-rc10中", "1.0.0-rc2中"));
        // 预发布标识里纯字母前缀相同、数字段相邻多字节字符，仍按数值判大小。
        assert!(version_gt("1.0.0-alpha10版本", "1.0.0-alpha2版本"));
        assert!(!version_gt("1.0.0-alpha2版本", "1.0.0-alpha10版本"));
        // 尾段为数字 + 多字节（如 `1.0.0.1中`）同样不 panic，按非数字段处理。
        let _ = version_gt("1.0.0.1中", "1.0.0");
        let _ = version_gt("v0.2.523-发布版", "v0.2.522-发布版");
        assert!(version_gt("v0.2.523-发布版", "v0.2.522-发布版"));
    }

    // ---- v0.2.568：strip_utf8_bom 只剥单个首部 BOM，version_gt 容忍 tag 首部 BOM ----
    #[test]
    fn v568_strip_utf8_bom_only_leading_single_bom() {
        // 手算：无 BOM 的常规输入逐位原样返回。
        assert_eq!(strip_utf8_bom(""), "");
        assert_eq!(strip_utf8_bom("v0.2.568"), "v0.2.568");
        assert_eq!(strip_utf8_bom("0.2.568 "), "0.2.568 ");
        // 只剥「一个」首部 BOM，第二个 BOM 保留。
        assert_eq!(strip_utf8_bom("\u{feff}v0.2.568"), "v0.2.568");
        assert_eq!(strip_utf8_bom("\u{feff}"), "");
        assert_eq!(strip_utf8_bom("\u{feff}\u{feff}x"), "\u{feff}x");
        // 非首位 BOM 不剥。
        assert_eq!(strip_utf8_bom("x\u{feff}"), "x\u{feff}");
        assert_eq!(strip_utf8_bom(" \u{feff}x"), " \u{feff}x");

        // version_gt：旧写法不剥 BOM，"\u{feff}0.2.568" 首段被当非数字而误判；新写法先剥 BOM。
        assert!(version_gt("\u{feff}0.2.568", "0.2.567"));
        assert!(version_gt("\u{feff}v0.2.568", "v0.2.567"));
        assert!(!version_gt("\u{feff}0.2.567", "0.2.568"));
        assert!(!version_gt("\u{feff}0.2.568", "0.2.568"));
        // 常规输入结果不变。
        assert!(version_gt("0.2.568", "0.2.567"));
        assert!(!version_gt("0.2.567", "0.2.568"));
    }

    // ---- v0.2.588：v588_millis_saturating 常规时长逐位一致、超长饱和不回绕 ----
    #[test]
    fn v588_millis_saturating_matches_truncation_and_saturates() {
        use std::time::Duration;
        // 手算：`.as_millis()` 向下取整到整毫秒。
        assert_eq!(v588_millis_saturating(Duration::from_millis(0)), 0);
        assert_eq!(v588_millis_saturating(Duration::from_millis(6000)), 6000);
        // 999_999 ns = 0.999999 ms -> 0；1_000_000 ns = 1 ms -> 1。
        assert_eq!(v588_millis_saturating(Duration::from_nanos(999_999)), 0);
        assert_eq!(v588_millis_saturating(Duration::from_nanos(1_000_000)), 1);
        assert_eq!(
            v588_millis_saturating(Duration::from_nanos(1_000_000_001)),
            1000
        );
        // u64::MAX 毫秒（18446744073709551615）恰好不饱和。
        assert_eq!(
            v588_millis_saturating(Duration::from_millis(u64::MAX)),
            u64::MAX
        );
        // 常规范围与旧写法 `as_millis() as u64` 逐位一致。
        for ms in [0u64, 1, 999, 1023, 1024, 65_536, 6_000, 86_400_000, u64::MAX] {
            let d = Duration::from_millis(ms);
            assert_eq!(
                v588_millis_saturating(d),
                d.as_millis() as u64,
                "ms={ms} 必须与截断写法一致"
            );
        }
        // 超出 u64::MAX 毫秒的部分：Duration::MAX 与 2^64 毫秒都饱和到 u64::MAX，
        // 旧写法 `as_millis() as u64` 会把 2^64 回绕成 0。
        assert_eq!(v588_millis_saturating(Duration::MAX), u64::MAX);
        // u64::MAX 毫秒 + 1ns 仍只有 u64::MAX 整毫秒（小数部分被截掉），等于 u64::MAX。
        assert_eq!(
            v588_millis_saturating(Duration::from_millis(u64::MAX) + Duration::from_nanos(1)),
            u64::MAX
        );
        // 回绕反例：u64::MAX 毫秒 = secs 18_446_744_073_709_551 + nanos 615_000_000，
        // 再加 1ms 恰好是 secs 18_446_744_073_709_551 + nanos 616_000_000 = 18446744073709551616 = 2^64 毫秒；
        // 旧写法 `as_millis() as u64` 把它截断成 0，新函数饱和为 u64::MAX。
        let wrap = Duration::from_millis(u64::MAX) + Duration::from_millis(1);
        assert_eq!(wrap.as_secs(), 18_446_744_073_709_551);
        assert_eq!(wrap.subsec_nanos(), 616_000_000);
        assert_eq!(wrap.as_millis(), 18_446_744_073_709_551_616u128);
        assert_eq!(wrap.as_millis() as u64, 0);
        assert_eq!(v588_millis_saturating(wrap), u64::MAX);
        assert_eq!(v588_millis_saturating(wrap), 18_446_744_073_709_551_615u64);
    }

    // ---------- v0.2.650：上游状态页 ok 判定 status < 500 抽成纯函数 v650_status_ok_u16 ----------
    #[test]
    fn v650_status_ok_u16_matches_inline_and_edges() {
        use super::v650_status_ok_u16;
        // 旧内联式 `code < 500` 对照：浅常量逐值一致。
        for code in [0u16, 1, 99, 100, 101, 199, 200, 201, 204, 299, 300, 301, 399, 400, 401, 403, 404, 429, 499, 500, 501, 502, 503, 599, 600, 1000] {
            assert_eq!(v650_status_ok_u16(code), code < 500, "code={code}");
        }
        // 阈值两侧：499 为 true，500 为 false。
        let ok_side: u16 = 499;
        let fail_side: u16 = 500;
        assert!(v650_status_ok_u16(ok_side));
        assert!(!v650_status_ok_u16(fail_side));
        // 循环范围断言：0..=499 步长 37 全 true；500..=599 步长 7 全 false。
        for code in (0u16..=499).step_by(37) {
            assert!(v650_status_ok_u16(code), "code={code}");
        }
        for code in (500u16..=599).step_by(7) {
            assert!(!v650_status_ok_u16(code), "code={code}");
        }
        // 深常量：u16::MAX 与 u16::MAX - 1 均为 false（65535 / 65534）。
        let max = u16::MAX;
        assert!(!v650_status_ok_u16(max));
        assert!(!v650_status_ok_u16(max - 1));
        assert_eq!(u16::MAX, 65_535u16);
        assert_eq!(u16::MAX - 1, 65_534u16);
        assert_eq!(v650_status_ok_u16(max), max < 500);
        assert_eq!(v650_status_ok_u16(max - 1), (max - 1) < 500);
        // json 侧验证：数值/布尔放入对象后按字段断言。
        let obj = serde_json::json!({
            "below": v650_status_ok_u16(ok_side),
            "at": v650_status_ok_u16(fail_side),
            "max": v650_status_ok_u16(max),
            "code": u32::from(max),
        });
        assert_eq!(obj["below"].as_bool(), Some(true));
        assert_eq!(obj["at"].as_bool(), Some(false));
        assert_eq!(obj["max"].as_bool(), Some(false));
        assert_eq!(obj["code"].as_u64(), Some(65_535));
    }
}
