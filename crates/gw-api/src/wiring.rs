//! 接入客户端 / Client Wiring（对齐 Magpie `internal/agent/` 与 `agent-wiring` 规范）。
//!
//! 零常驻线程、零常驻内存：仅在扫描、接入（Connect）或还原（Disconnect）时按需读写
//! 本地 CLI / IDE 原生配置，并把修改前原始内容保存到 `{cfg_dir}/client_stash.json` 以便无损退回。
//!
//! v0.2.571：`patch_gemini_files` 的 `.env` 既有行过滤抽成 `gemini_env_line_is_managed`
//! （容忍键名两侧空白与 `export ` 前缀，正常 `KEY=value` 行逐字节沿用旧口径）。
//!
//! v0.2.590：子密钥尾部展示（`...` + 末 4 个字符）抽成纯函数 `v590_wiring_subkey_tail`，
//! 空串/短串/多字节字符经 `saturating_sub` 安全截取，常规 token 与旧内联写法逐字符一致。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::app::Ctx;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClientInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub protocol: &'static str,
    pub config_path: String,
    pub installed: bool,
    pub status: String, // "connected" | "disconnected" | "drift" | "not_installed"
    pub can_auto_wire: bool,
    pub subkey_tail: Option<String>,
    pub base_url: String,
    pub note: &'static str,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct StashedFile {
    existed: bool,
    original_content: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ClientStashEntry {
    connected_at: u64,
    subkey_id: Option<String>,
    subkey_token: Option<String>,
    gateway_base: String,
    files: HashMap<String, StashedFile>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ClientStashFile {
    clients: HashMap<String, ClientStashEntry>,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn stash_path(cfg_dir: &Path) -> PathBuf {
    cfg_dir.join("client_stash.json")
}

/// v0.2.551：剥掉 Windows 记事本/编辑器写在文件开头的 UTF-8 BOM。
/// 无 BOM 时原样返回（逐位不变）；仅剥一个前导 BOM。
fn strip_utf8_bom(raw: &str) -> &str {
    raw.strip_prefix('\u{feff}').unwrap_or(raw)
}

/// 读取 `client_stash.json`：**只有「文件不存在」才算空**，解析失败必须上抛。
///
/// 旧实现 `read_to_string(..).ok()...unwrap_or_default()` 会把「文件被独占」
/// 「JSON 半截」都当成空 stash，紧接着 connect/disconnect 末尾的 `save_stash`
/// 就把它**整份覆写成空** —— 所有客户端接入前的原始备份与子密钥记录一次性
/// 丢失，且断开时再也还原不回用户的原生配置。对齐上游 `device_map_load_checked`
/// 的 fail-closed 口径：读不出来就放弃本次写入。
fn load_stash_checked(cfg_dir: &Path) -> Result<ClientStashFile, String> {
    let p = stash_path(cfg_dir);
    let raw = match std::fs::read_to_string(&p) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(ClientStashFile::default()),
        Err(e) => return Err(format!("读取 {} 失败（已放弃本次改动，原文件保留）: {e}", p.display())),
    };
    let raw = strip_utf8_bom(&raw);
    if raw.trim().is_empty() {
        return Ok(ClientStashFile::default());
    }
    serde_json::from_str(raw)
        .map_err(|e| format!("解析 {} 失败（已放弃本次改动，原文件保留）: {e}", p.display()))
}

/// 只读扫描用：失败时当作「没有备份记录」，绝不触发任何写盘。
///
/// 与 `load_stash_checked` 的分工是刻意的 —— 只读路径容忍脏数据（退回未接入
/// 视图总比整块面板报错好），**任何会落盘的路径都必须用 checked 版本**。
fn load_stash(cfg_dir: &Path) -> ClientStashFile {
    load_stash_checked(cfg_dir).unwrap_or_default()
}

fn save_stash(cfg_dir: &Path, stash: &ClientStashFile) -> Result<(), String> {
    let p = stash_path(cfg_dir);
    if stash.clients.is_empty() {
        if p.exists() {
            let _ = std::fs::remove_file(p);
        }
        return Ok(());
    }
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(stash).map_err(|e| e.to_string())?;
    // 原子替换：断电/崩溃时宁可留旧文件，也不能留半截 JSON —— 半截文件在
    // `load_stash_checked` 下会变成硬错误，之后所有客户端接入/断开都会被挡。
    gw_runtime::registry::atomic_write(&p, text.as_bytes())
        .map_err(|e| format!("保存 client_stash.json 失败: {e}"))
}

fn home_dir_resolved() -> PathBuf {
    std::env::var("GW_WIRING_HOME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn appdata_dir_resolved(home: &Path) -> PathBuf {
    std::env::var("GW_WIRING_APPDATA")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(dirs::config_dir)
        .unwrap_or_else(|| home.join(".config"))
}

fn agent_paths(id: &str, home: &Path, appdata: &Path) -> Vec<PathBuf> {
    match id {
        "claude" => vec![home.join(".claude").join("settings.json")],
        "codex" => {
            let dir = home.join(".codex");
            vec![dir.join("config.toml"), dir.join("auth.json")]
        }
        "gemini" => {
            let dir = home.join(".gemini");
            vec![dir.join(".env"), dir.join("settings.json")]
        }
        "opencode" => vec![home.join(".config").join("opencode").join("opencode.json")],
        "qwen" => vec![home.join(".qwen").join("settings.json")],
        "cline" => vec![home
            .join(".cline")
            .join("data")
            .join("settings")
            .join("providers.json")],
        "trae" => vec![appdata.join("Trae CN").join("User").join("settings.json")],
        "cursor" => vec![appdata.join("Cursor").join("User").join("settings.json")],
        _ => Vec::new(),
    }
}

fn detect_installed(id: &str, home: &Path, appdata: &Path) -> bool {
    let paths = agent_paths(id, home, appdata);
    if paths.iter().any(|p| p.exists() || p.parent().is_some_and(|d| d.exists())) {
        return true;
    }
    let bin = match id {
        "claude" => "claude",
        "codex" => "codex",
        "gemini" => "gemini",
        "opencode" => "opencode",
        "qwen" => "qwen",
        "cline" => "cline",
        _ => return false,
    };
    in_path(bin)
}

fn in_path(bin: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    for dir in std::env::split_paths(&path_var) {
        if dir.join(bin).is_file() || dir.join(format!("{bin}.exe")).is_file() || dir.join(format!("{bin}.cmd")).is_file() {
            return true;
        }
    }
    false
}

/// v0.2.652：`gateway_http_base` 去尾斜杠循环里的 `scheme_end.is_some_and(|p| end - 1 < p)`
/// 抽成纯函数：当前尾字符下标（`end - 1`）是否落在 `scheme://` 的 scheme 段内。
/// 调用点保证 `end >= 1`（`while end > 0`），纯比较不溢出。
pub fn v652_scheme_slash_guard(end: usize, scheme_end: Option<usize>) -> bool {
    scheme_end.is_some_and(|p| end - 1 < p)
}

/// v0.2.551：去掉末尾多余斜杠，避免后续 `{base}/v1` 拼出 `//v1`；
/// 同时保留 `scheme://` 自身的两个斜杠（与 sys_utils 同口径）。
pub fn gateway_http_base(listen: &str) -> String {
    let trimmed = listen.trim();
    let host_port = if let Some(port) = trimmed.strip_prefix("0.0.0.0:") {
        format!("127.0.0.1:{port}")
    } else if trimmed.starts_with("[::]:") {
        format!("127.0.0.1:{}", trimmed.trim_start_matches("[::]:"))
    } else {
        trimmed.to_string()
    };
    // §4.637：scheme 判定不区分大小写。旧写法只认小写 `http://`/`https://`，
    // 用户若把监听串写成 `HTTP://127.0.0.1:8788` 会被拼成 `http://HTTP://...`。
    let lower = host_port.to_ascii_lowercase();
    let with_scheme = if lower.starts_with("http://") || lower.starts_with("https://") {
        host_port
    } else {
        format!("http://{host_port}")
    };
    // v0.2.551：去掉末尾多余斜杠，避免后续 `{base}/v1` 拼出 `//v1`；
    // 同时保留 `scheme://` 自身的两个斜杠（与 sys_utils 同口径）。
    let scheme_end = with_scheme.find("://").map(|i| i + 3);
    let mut end = with_scheme.len();
    while end > 0 && with_scheme.as_bytes()[end - 1] == b'/' {
        // v0.2.652：scheme 内斜杠保护改走纯函数 v652_scheme_slash_guard。
        if v652_scheme_slash_guard(end, scheme_end) {
            break;
        }
        end -= 1;
    }
    with_scheme[..end].to_string()
}

/// v0.2.590：子密钥尾部展示 `...` + 末 4 个 Unicode 字符。
/// 常规 token（长度 >= 4）与旧内联写法逐字符一致；空串/短串经 `saturating_sub` 不越界，
/// 多字节字符（汉字/emoji）按字符截取不会被切半。
fn v590_wiring_subkey_tail(t: &str) -> String {
    let n = t.chars().count();
    let tail: String = t.chars().skip(n.saturating_sub(4)).collect();
    format!("...{tail}")
}

pub fn scan_clients(ctx: &Ctx) -> Vec<ClientInfo> {
    let home = home_dir_resolved();
    let appdata = appdata_dir_resolved(&home);
    let stash = load_stash(&ctx.config_dir());
    let base = gateway_http_base(&ctx.listen);

    let defs = [
        ("claude", "Claude Code", "anthropic", true, "自动注入 ANTHROPIC_BASE_URL 与专属 ck_ 子密钥"),
        ("codex", "Codex CLI / Desktop", "responses", true, "无损写入 config.toml (toml_edit) 与 auth.json"),
        ("gemini", "Gemini CLI", "gemini", true, "写入 ~/.gemini/.env 与 settings.json，退出可还原"),
        ("opencode", "OpenCode", "openai", true, "写入 ~/.config/opencode/opencode.json 中转 provider"),
        ("qwen", "Qwen Code CLI", "openai", true, "写入 ~/.qwen/settings.json 的 OPENAI 兼容配置"),
        ("cline", "Cline CLI / VS Code", "openai", true, "切换 ~/.cline/data/settings/providers.json 至网关"),
        ("trae", "Trae IDE（手动填接入）", "openai", false, "在 Trae 自定义模型里填入下方 Base URL 与 API Key"),
        ("cursor", "Cursor（手动填接入）", "openai", false, "在 Cursor Models -> Override OpenAI Base URL 填入"),
    ];

    defs.into_iter()
        .map(|(id, name, proto, can_auto, note)| {
            let paths = agent_paths(id, &home, &appdata);
            let installed = detect_installed(id, &home, &appdata);
            let primary_path = paths
                .first()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let entry = stash.clients.get(id);
            let status = if let Some(st) = entry {
                if config_matches_gateway(id, &paths, &base) {
                    "connected".to_string()
                } else {
                    let _ = st;
                    "drift".to_string()
                }
            } else if config_matches_gateway(id, &paths, &base) {
                "connected".to_string()
            } else if installed {
                "disconnected".to_string()
            } else {
                "not_installed".to_string()
            };
            // v0.2.590：尾部截取改走纯函数 v590_wiring_subkey_tail（空/短串与多字节安全）。
            let subkey_tail = entry
                .and_then(|e| e.subkey_token.as_deref())
                .map(v590_wiring_subkey_tail);
            let url = if proto == "anthropic" || proto == "gemini" {
                base.clone()
            } else {
                format!("{base}/v1")
            };
            ClientInfo {
                id,
                name,
                protocol: proto,
                config_path: primary_path,
                installed,
                status,
                can_auto_wire: can_auto,
                subkey_tail,
                base_url: url,
                note,
            }
        })
        .collect()
}

fn config_matches_gateway(id: &str, paths: &[PathBuf], base: &str) -> bool {
    let Some(p) = paths.first() else {
        return false;
    };
    let Ok(raw) = std::fs::read_to_string(p) else {
        return false;
    };
    raw.contains(base) || (id == "codex" && raw.contains("model_provider = \"relay\""))
}

/// 一键接入客户端：自动备份原始文件、签发专属 `ck_<agent>` 子密钥、改写本地原生配置。
pub fn connect_client(ctx: &Ctx, id: &str) -> Result<ClientInfo, String> {
    let home = home_dir_resolved();
    let appdata = appdata_dir_resolved(&home);
    let paths = agent_paths(id, &home, &appdata);
    if paths.is_empty() {
        return Err(format!("不支持自动接入的客户端: {id}"));
    }
    if matches!(id, "trae" | "cursor") {
        return Err(format!("{id} 请在 IDE 模型设置中手动填入网关 Base URL 与密钥"));
    }

    let cfg_dir = ctx.config_dir();
    let mut stash = load_stash_checked(&cfg_dir)?;
    let base = gateway_http_base(&ctx.listen);

    // 若尚未备份，先记录每个目标文件的修改前状态
    let entry = stash.clients.entry(id.to_string()).or_default();
    if entry.files.is_empty() {
        for p in &paths {
            let key = p.display().to_string();
            if p.is_file() {
                let raw = std::fs::read_to_string(p).map_err(|e| format!("读取 {} 失败: {e}", p.display()))?;
                entry.files.insert(
                    key,
                    StashedFile {
                        existed: true,
                        original_content: raw,
                    },
                );
            } else {
                entry.files.insert(
                    key,
                    StashedFile {
                        existed: false,
                        original_content: String::new(),
                    },
                );
            }
        }
    }

    // 复用或签发专属分级子密钥（若网关启用子密钥机制）
    let token = if let Some(tok) = entry.subkey_token.clone().filter(|t| !t.is_empty()) {
        tok
    } else {
        let (rec, tok) = ctx
            .subkeys
            .create(format!("client:{id}"), Vec::new(), Vec::new(), 0, None)
            .map_err(|e| format!("签发专属子密钥失败: {e}"))?;
        entry.subkey_id = Some(rec.id);
        entry.subkey_token = Some(tok.clone());
        tok
    };
    entry.connected_at = now_secs();
    entry.gateway_base = base.clone();

    match id {
        "claude" => patch_claude_settings(&paths[0], &base, &token)?,
        "codex" => patch_codex_files(&paths[0], &paths[1], &base, &token)?,
        "gemini" => patch_gemini_files(&paths[0], &paths[1], &base, &token)?,
        "opencode" => patch_opencode_json(&paths[0], &base, &token)?,
        "qwen" => patch_qwen_json(&paths[0], &base, &token)?,
        "cline" => patch_cline_json(&paths[0], &base, &token)?,
        _ => return Err(format!("未知客户端: {id}")),
    }

    save_stash(&cfg_dir, &stash)?;
    scan_clients(ctx)
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| "接入后状态读取失败".into())
}

/// 一键断开客户端：把备份的修改前文件无损恢复（若原文件本不存在则删除），并吊销临时子密钥。
pub fn disconnect_client(ctx: &Ctx, id: &str) -> Result<ClientInfo, String> {
    let cfg_dir = ctx.config_dir();
    let mut stash = load_stash_checked(&cfg_dir)?;
    let Some(entry) = stash.clients.remove(id) else {
        return Err(format!("客户端 {id} 尚未记录备份，无需断开"));
    };
    for (path_str, bak) in entry.files {
        let p = PathBuf::from(&path_str);
        if bak.existed {
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            // 还原用户原始客户端配置：必须原子写。直接 fs::write 半截失败就地把
            // claude/codex 的配置文件写废，而这是用户**接入前**的原始内容，
            // 没有第二份副本可退，属于不可恢复的数据丢失。
            gw_runtime::registry::atomic_write(&p, bak.original_content.as_bytes())
                .map_err(|e| format!("还原 {} 失败: {e}", p.display()))?;
        } else if p.exists() {
            let _ = std::fs::remove_file(&p);
        }
    }
    if let Some(sk_id) = entry.subkey_id {
        let _ = ctx.subkeys.delete(&sk_id);
    }
    save_stash(&cfg_dir, &stash)?;
    scan_clients(ctx)
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| "还原后状态读取失败".into())
}

fn read_json_obj(path: &Path) -> Result<serde_json::Map<String, Value>, String> {
    if !path.is_file() {
        return Ok(serde_json::Map::new());
    }
    let raw = std::fs::read_to_string(path).map_err(|e| format!("读取 {} 失败: {e}", path.display()))?;
    let raw = strip_utf8_bom(&raw);
    if raw.trim().is_empty() {
        return Ok(serde_json::Map::new());
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Object(m)) => Ok(m),
        Ok(_) => Err(format!("{} 根元素必须是 JSON 对象", path.display())),
        Err(e) => Err(format!("解析 {} 失败: {e}", path.display())),
    }
}

fn write_json_obj(path: &Path, obj: &serde_json::Map<String, Value>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
    }
    let text = serde_json::to_string_pretty(&Value::Object(obj.clone())).map_err(|e| e.to_string())?;
    // 这些都是用户 IDE 自己的配置文件（claude settings.json、opencode.json…），
    // 半截 JSON 会让客户端直接起不来，必须原子替换。
    gw_runtime::registry::atomic_write(path, text.as_bytes())
        .map_err(|e| format!("写入 {} 失败: {e}", path.display()))
}

fn patch_claude_settings(path: &Path, base: &str, token: &str) -> Result<(), String> {
    let mut root = read_json_obj(path)?;
    let env_val = root.entry("env").or_insert_with(|| json!({}));
    if !env_val.is_object() {
        *env_val = json!({});
    }
    if let Some(env) = env_val.as_object_mut() {
        env.insert("ANTHROPIC_BASE_URL".into(), json!(base));
        env.insert("ANTHROPIC_AUTH_TOKEN".into(), json!(token));
        env.insert("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC".into(), json!("1"));
    }
    write_json_obj(path, &root)
}

/// 读文本文件；**文件不存在**才算空内容，其余读取错误一律上抛。
///
/// 原先直接 `read_to_string(..).unwrap_or_default()`：权限不足、文件被独占、
/// 磁盘抖动都会悄悄当成空文本，后续整文件覆写就把用户原有的 `config.toml`
/// / `.env` 清空了 —— 属于不可恢复的配置丢失。
fn read_text_or_empty(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(strip_utf8_bom(&s).to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("读取 {} 失败（已放弃写入，原文件保留）: {e}", path.display())),
    }
}

fn patch_codex_files(config_toml: &Path, auth_json: &Path, base: &str, token: &str) -> Result<(), String> {
    if let Some(parent) = config_toml.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let raw_toml = read_text_or_empty(config_toml)?;
    // 有内容却解析不了 → 放弃写入。旧写法 `unwrap_or_else(|_| DocumentMut::new())`
    // 会拿空文档起步再整文件覆写，把用户的整份 codex 配置抹掉。
    let mut doc: toml_edit::DocumentMut = if raw_toml.trim().is_empty() {
        toml_edit::DocumentMut::new()
    } else {
        raw_toml
            .parse()
            .map_err(|e| format!("解析 {} 失败（已放弃写入，原文件保留）: {e}", config_toml.display()))?
    };    doc["model_provider"] = toml_edit::value("relay");
    if doc.get("model_providers").and_then(|v| v.as_table()).is_none() {
        doc["model_providers"] = toml_edit::Item::Table(toml_edit::Table::new());
    }
    let mut tbl = toml_edit::Table::new();
    tbl["name"] = toml_edit::value("Relay Gateway");
    tbl["base_url"] = toml_edit::value(format!("{base}/v1"));
    tbl["wire_api"] = toml_edit::value("responses");
    tbl["env_key"] = toml_edit::value("OPENAI_API_KEY");
    doc["model_providers"]["relay"] = toml_edit::Item::Table(tbl);
    gw_runtime::registry::atomic_write(config_toml, doc.to_string().as_bytes())
        .map_err(|e| format!("写入 config.toml 失败: {e}"))?;

    let mut auth = read_json_obj(auth_json)?;
    auth.insert("OPENAI_API_KEY".into(), json!(token));
    write_json_obj(auth_json, &auth)
}

/// v0.2.571：判定 `.env` 既有行是否属于接入补丁要覆盖的 Gemini 键。
///
/// 旧写法只看 `starts_with("GOOGLE_GEMINI_BASE_URL=")` / `starts_with("GEMINI_API_KEY=")`；
/// 这里同样 trim 行首尾，并额外容忍 `export ` 前缀与 `=` 两侧空白（dotenv 常见写法），
/// 避免重复键写进 `.env`。正常 `KEY=value` 行判定与旧写法一致；其他行一律保留。
fn gemini_env_line_is_managed(line: &str) -> bool {
    let t = line.trim();
    let t = t.strip_prefix("export ").unwrap_or(t).trim_start();
    let Some((key, _)) = t.split_once('=') else {
        return false;
    };
    let key = key.trim();
    key == "GOOGLE_GEMINI_BASE_URL" || key == "GEMINI_API_KEY"
}

fn patch_gemini_files(env_path: &Path, settings_path: &Path, base: &str, token: &str) -> Result<(), String> {
    if let Some(parent) = env_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let existing = read_text_or_empty(env_path)?;
    let mut lines: Vec<String> = existing
        .lines()
        .filter(|l| !gemini_env_line_is_managed(l))
        .map(str::to_string)
        .collect();
    lines.push(format!("GOOGLE_GEMINI_BASE_URL={base}"));
    lines.push(format!("GEMINI_API_KEY={token}"));
    gw_runtime::registry::atomic_write(env_path, (lines.join("\n") + "\n").as_bytes())
        .map_err(|e| format!("写入 .env 失败: {e}"))?;

    let mut st = read_json_obj(settings_path)?;
    let sec = st.entry("security").or_insert_with(|| json!({}));
    if let Some(so) = sec.as_object_mut() {
        let auth = so.entry("auth").or_insert_with(|| json!({}));
        if let Some(ao) = auth.as_object_mut() {
            ao.insert("selectedType".into(), json!("gemini-api-key"));
        }
    }
    write_json_obj(settings_path, &st)
}

fn patch_opencode_json(path: &Path, base: &str, token: &str) -> Result<(), String> {
    let mut root = read_json_obj(path)?;
    let prov = root.entry("provider").or_insert_with(|| json!({}));
    if let Some(pm) = prov.as_object_mut() {
        pm.insert(
            "relay".into(),
            json!({
                "npm": "@ai-sdk/openai-compatible",
                "name": "Relay Gateway",
                "options": {
                    "baseURL": format!("{base}/v1"),
                    "apiKey": token,
                }
            }),
        );
    }
    write_json_obj(path, &root)
}

fn patch_qwen_json(path: &Path, base: &str, token: &str) -> Result<(), String> {
    let mut root = read_json_obj(path)?;
    let env = root.entry("env").or_insert_with(|| json!({}));
    if let Some(em) = env.as_object_mut() {
        em.insert("OPENAI_BASE_URL".into(), json!(format!("{base}/v1")));
        em.insert("OPENAI_API_KEY".into(), json!(token));
    }
    let sec = root.entry("security").or_insert_with(|| json!({}));
    if let Some(so) = sec.as_object_mut() {
        let auth = so.entry("auth").or_insert_with(|| json!({}));
        if let Some(ao) = auth.as_object_mut() {
            ao.insert("selectedType".into(), json!("openai"));
        }
    }
    write_json_obj(path, &root)
}

fn patch_cline_json(path: &Path, base: &str, token: &str) -> Result<(), String> {
    let mut root = read_json_obj(path)?;
    root.insert("lastUsedProvider".into(), json!("openai-compatible"));
    let provs = root.entry("providers").or_insert_with(|| json!({}));
    if let Some(pm) = provs.as_object_mut() {
        pm.insert(
            "openai-compatible".into(),
            json!({
                "settings": {
                    "provider": "openai-compatible",
                    "baseUrl": format!("{base}/v1"),
                    "apiKey": token,
                    "model": "claude-sonnet-4-6"
                },
                "tokenSource": "manual"
            }),
        );
    }
    write_json_obj(path, &root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn claude_and_codex_wiring_stash_and_restore_roundtrip() {
        let _g = ENV_LOCK.lock().unwrap();
        let tmp = std::env::temp_dir().join(format!(
            "gw_wire_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let home = tmp.join("home");
        let cfg_dir = tmp.join("cfg");
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        std::fs::create_dir_all(&cfg_dir).unwrap();

        let orig_claude = "{\n  \"theme\": \"dark\",\n  \"env\": {\n    \"FOO\": \"bar\"\n  }\n}";
        let orig_codex_toml = "# keep comment\nmodel = \"gpt-5\"\n";
        std::fs::write(home.join(".claude/settings.json"), orig_claude).unwrap();
        std::fs::write(home.join(".codex/config.toml"), orig_codex_toml).unwrap();

        let cfg_file = cfg_dir.join("gateway_config.json");
        std::fs::write(&cfg_file, "{\"listen\":\"127.0.0.1:8788\",\"groups\":{}}").unwrap();

        std::env::set_var("GW_WIRING_HOME", &home);
        let ctx = crate::app::App::new(crate::app::AppConfig {
            config_path: cfg_file,
            checkin_config: cfg_dir.join("checkin_config.json"),
            checkin_state: cfg_dir.join("checkin_state.json"),
            proxy_db: cfg_dir.join("proxy.db"),
            caps_dir: cfg_dir.join("caps"),
            listen: "127.0.0.1:8788".into(),
        })
        .unwrap();

        let c1 = connect_client(&ctx, "claude").unwrap();
        assert_eq!(c1.status, "connected");
        let patched_claude = std::fs::read_to_string(home.join(".claude/settings.json")).unwrap();
        assert!(patched_claude.contains("http://127.0.0.1:8788"));
        assert!(patched_claude.contains("ck_"));
        assert!(patched_claude.contains("\"FOO\": \"bar\""));

        let c2 = connect_client(&ctx, "codex").unwrap();
        assert_eq!(c2.status, "connected");
        let patched_toml = std::fs::read_to_string(home.join(".codex/config.toml")).unwrap();
        assert!(patched_toml.contains("# keep comment"));
        assert!(patched_toml.contains("model_provider = \"relay\""));
        assert!(patched_toml.contains("http://127.0.0.1:8788/v1"));

        let d1 = disconnect_client(&ctx, "claude").unwrap();
        assert_eq!(d1.status, "disconnected");
        assert_eq!(
            std::fs::read_to_string(home.join(".claude/settings.json")).unwrap(),
            orig_claude
        );

        let d2 = disconnect_client(&ctx, "codex").unwrap();
        assert_eq!(d2.status, "disconnected");
        assert_eq!(
            std::fs::read_to_string(home.join(".codex/config.toml")).unwrap(),
            orig_codex_toml
        );
        assert!(!home.join(".codex/auth.json").exists());

        std::env::remove_var("GW_WIRING_HOME");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// 原文件不可解析时必须**放弃写入并保留原文件**，绝不能拿空文档覆写。
    #[test]
    fn codex_patch_refuses_to_clobber_unparsable_toml() {
        let _g = ENV_LOCK.lock().unwrap();
        let tmp = std::env::temp_dir().join(format!(
            "gw_wire_badtoml_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let cfg = tmp.join("config.toml");
        let bad = "this is [ not valid toml\n\x01\n";
        std::fs::write(&cfg, bad).unwrap();

        let err = patch_codex_files(&cfg, &tmp.join("auth.json"), "http://127.0.0.1:8788", "sk-x");
        assert!(err.is_err(), "解析失败必须报错，而不是写回空文档");
        assert_eq!(
            std::fs::read_to_string(&cfg).unwrap(),
            bad,
            "原文件必须原样保留"
        );
        assert!(!tmp.join("auth.json").exists(), "失败时不得写 auth.json");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// `.env` 缺失属正常（首次接入），但要能正常创建并写入两行。
    #[test]
    fn gemini_env_missing_file_is_not_an_error() {
        let _g = ENV_LOCK.lock().unwrap();
        let tmp = std::env::temp_dir().join(format!(
            "gw_wire_env_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let env_path = tmp.join(".env");
        let st = tmp.join("settings.json");

        patch_gemini_files(&env_path, &st, "http://127.0.0.1:8788", "k1").unwrap();
        let text = std::fs::read_to_string(&env_path).unwrap();
        assert!(text.contains("GOOGLE_GEMINI_BASE_URL=http://127.0.0.1:8788"));
        assert!(text.contains("GEMINI_API_KEY=k1"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    // ---- §4.637：gateway_http_base 监听串归一化边界（通配地址 / 空白 / 大小写 scheme）----
    #[test]
    fn gateway_http_base_normalizes_wildcard_and_scheme_edges() {
        assert_eq!(gateway_http_base("127.0.0.1:8788"), "http://127.0.0.1:8788");
        assert_eq!(gateway_http_base("  127.0.0.1:8788  "), "http://127.0.0.1:8788");
        assert_eq!(gateway_http_base("0.0.0.0:8788"), "http://127.0.0.1:8788");
        assert_eq!(gateway_http_base(" [::]:8788 "), "http://127.0.0.1:8788");
        assert_eq!(gateway_http_base("[::1]:8788"), "http://[::1]:8788");
        assert_eq!(
            gateway_http_base("https://gw.example.com"),
            "https://gw.example.com"
        );
        // 大写 scheme 不能被重复拼成 http://HTTP://...
        assert_eq!(
            gateway_http_base("HTTP://127.0.0.1:8788"),
            "HTTP://127.0.0.1:8788"
        );
        assert_eq!(
            gateway_http_base(" HtTpS://gw.example.com/base "),
            "HtTpS://gw.example.com/base"
        );
    }

    // ---------- v0.2.551：wiring.rs BOM 容错 + gateway_http_base 尾斜杠归一 ----------

    #[test]
    fn v551_strip_utf8_bom_keeps_plain_text_bytewise() {
        // 手算：只剥一个前导 U+FEFF；无 BOM / 空串 / 双 BOM 语义逐位明确。
        assert_eq!(strip_utf8_bom("\u{feff}{\"a\":1}"), "{\"a\":1}");
        assert_eq!(strip_utf8_bom("{\"a\":1}"), "{\"a\":1}");
        assert_eq!(strip_utf8_bom(""), "");
        assert_eq!(strip_utf8_bom("\u{feff}"), "");
        assert_eq!(strip_utf8_bom("\u{feff}\u{feff}x"), "\u{feff}x");
        assert_eq!(strip_utf8_bom("a\u{feff}b"), "a\u{feff}b");
    }

    #[test]
    fn v551_wiring_bom_stash_json_toml_and_env_are_parsed_after_strip() {
        let _g = ENV_LOCK.lock().unwrap();
        let tmp = std::env::temp_dir().join(format!(
            "gw_wire_551_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        // 1) client_stash.json 带 BOM（Windows 记事本改写场景）：旧版 from_str 失败会
        // 以「文件损坏」阻止 connect/disconnect，剥 BOM 后按正常 JSON 解析。
        std::fs::write(
            tmp.join("client_stash.json"),
            "\u{feff}{\"clients\":{\"claude\":{\"connected_at\":7,\"gateway_base\":\"http://x\",\"files\":{}}}}",
        )
        .unwrap();
        let st = load_stash_checked(&tmp).unwrap();
        assert_eq!(st.clients.len(), 1);
        assert_eq!(st.clients["claude"].connected_at, 7);

        // 2) 用户 IDE 的 settings.json 带 BOM：read_json_obj 剥 BOM 后保留旧字段。
        let settings = tmp.join("settings.json");
        std::fs::write(&settings, "\u{feff}{\"theme\":\"dark\"}").unwrap();
        let obj = read_json_obj(&settings).unwrap();
        assert_eq!(obj.get("theme").and_then(Value::as_str), Some("dark"));

        // 3) codex config.toml 带 BOM：剥 BOM 后 toml 解析成功并写入 relay provider。
        let codex_dir = tmp.join("codex");
        let toml_path = codex_dir.join("config.toml");
        let auth_path = codex_dir.join("auth.json");
        std::fs::create_dir_all(&codex_dir).unwrap();
        std::fs::write(&toml_path, "\u{feff}model = \"gpt-5\"\n").unwrap();
        patch_codex_files(&toml_path, &auth_path, "http://127.0.0.1:8788", "sk-x").unwrap();
        let patched = std::fs::read_to_string(&toml_path).unwrap();
        assert!(patched.contains("model_provider = \"relay\""), "{patched}");
        assert!(patched.contains("http://127.0.0.1:8788/v1"), "{patched}");
        let auth: Value = serde_json::from_str(&std::fs::read_to_string(&auth_path).unwrap()).unwrap();
        assert_eq!(auth["OPENAI_API_KEY"], "sk-x");

        // 4) gemini .env 带 BOM：某些 shell 会把 BOM 当键名一部分导致首行变量失效；
        // 剥 BOM 后旧键仍被正常过滤并重写为新值。
        let env_path = tmp.join(".env");
        let gem_st = tmp.join("gemini_settings.json");
        std::fs::write(&env_path, "\u{feff}OLD=1\nGOOGLE_GEMINI_BASE_URL=http://old\n").unwrap();
        patch_gemini_files(&env_path, &gem_st, "http://127.0.0.1:8788", "k1").unwrap();
        let env_txt = std::fs::read_to_string(&env_path).unwrap();
        assert!(!env_txt.contains('\u{feff}'), "BOM 不得写回 .env");
        assert!(env_txt.starts_with("OLD=1\n"), "{env_txt}");
        assert_eq!(env_txt.matches("GOOGLE_GEMINI_BASE_URL=").count(), 1);
        assert!(env_txt.contains("GOOGLE_GEMINI_BASE_URL=http://127.0.0.1:8788"));
        assert!(env_txt.contains("GEMINI_API_KEY=k1"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v551_gateway_http_base_strips_trailing_slashes_but_keeps_scheme() {
        // 手算：尾斜杠全剥；`scheme://` 自身两个斜杠保留；内部路径斜杠不受影响。
        assert_eq!(gateway_http_base("127.0.0.1:8788/"), "http://127.0.0.1:8788");
        assert_eq!(gateway_http_base("127.0.0.1:8788///"), "http://127.0.0.1:8788");
        assert_eq!(
            gateway_http_base("  https://gw.example.com/base/  "),
            "https://gw.example.com/base"
        );
        assert_eq!(
            gateway_http_base("HTTPS://gw.example.com///"),
            "HTTPS://gw.example.com"
        );
        // 拼接行为：base 末尾不再出现 `//v1`。
        assert_eq!(
            format!("{}/v1", gateway_http_base("https://gw.example.com/")),
            "https://gw.example.com/v1"
        );
        // 只有 scheme 的极端串保留 scheme://（与 sys_utils 的 v539 同口径）。
        assert_eq!(gateway_http_base("http://"), "http://");
        assert_eq!(gateway_http_base("http:///"), "http://");
        // 通配地址剥斜杠后仍替换为回环。
        assert_eq!(gateway_http_base(" 0.0.0.0:8788/ "), "http://127.0.0.1:8788");
    }

    #[test]
    fn v556_wiring_env_dir_paths_are_trimmed() {
        let _g = ENV_LOCK.lock().unwrap();
        std::env::set_var("GW_WIRING_HOME", "  /tmp/gw home  ");
        assert_eq!(home_dir_resolved(), PathBuf::from("/tmp/gw home"));
        std::env::set_var("GW_WIRING_HOME", "\t\n/tmp/other\r ");
        assert_eq!(home_dir_resolved(), PathBuf::from("/tmp/other"));
        let home = PathBuf::from("/fallback/home");
        std::env::set_var("GW_WIRING_APPDATA", "  /tmp/gw appdata  ");
        assert_eq!(appdata_dir_resolved(&home), PathBuf::from("/tmp/gw appdata"));
        // 正常无空白路径逐字节不变。
        std::env::set_var("GW_WIRING_HOME", "/tmp/plain");
        assert_eq!(home_dir_resolved(), PathBuf::from("/tmp/plain"));
        std::env::set_var("GW_WIRING_APPDATA", "/tmp/plaincfg");
        assert_eq!(appdata_dir_resolved(&home), PathBuf::from("/tmp/plaincfg"));
        // 空白-only 视为未设置：回退默认目录（不返回一个名为空白的相对路径）。
        std::env::set_var("GW_WIRING_HOME", "   ");
        let h = home_dir_resolved();
        assert_eq!(h, dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")));
        std::env::set_var("GW_WIRING_APPDATA", "   ");
        let a = appdata_dir_resolved(&home);
        assert_eq!(a, dirs::config_dir().unwrap_or_else(|| home.join(".config")));
        std::env::remove_var("GW_WIRING_HOME");
        std::env::remove_var("GW_WIRING_APPDATA");
    }

    // ---------- v0.2.571：gemini .env 受管键行判定 ----------

    #[test]
    fn v571_gemini_env_line_is_managed_tolerates_spacing_and_export() {
        // 正常 KEY=value：受管，与旧 starts_with 判定一致。
        assert!(gemini_env_line_is_managed("GOOGLE_GEMINI_BASE_URL=http://old"));
        assert!(gemini_env_line_is_managed("GEMINI_API_KEY=k1"));
        // 行首尾空白 / 键名与等号周围空白 / export 前缀：边界更宽容，同样视为受管。
        assert!(gemini_env_line_is_managed("  GEMINI_API_KEY = k1  "));
        assert!(gemini_env_line_is_managed("\tGOOGLE_GEMINI_BASE_URL\t=\thttp://x\r"));
        assert!(gemini_env_line_is_managed("export GEMINI_API_KEY=k1"));
        assert!(gemini_env_line_is_managed("export   GOOGLE_GEMINI_BASE_URL=http://x"));
        // 非受管行必须保留：其它键、注释、无等号、键名仅前缀相同。
        assert!(!gemini_env_line_is_managed("OLD=1"));
        assert!(!gemini_env_line_is_managed("GEMINI_API_KEY"));
        assert!(!gemini_env_line_is_managed(""));
        assert!(!gemini_env_line_is_managed("   "));
        assert!(!gemini_env_line_is_managed("# GEMINI_API_KEY=k1"));
        assert!(!gemini_env_line_is_managed("GOOGLE_GEMINI_BASE_URL_EXTRA=1"));
        assert!(!gemini_env_line_is_managed("EXPORT GEMINI_API_KEY=k1"));
        assert!(!gemini_env_line_is_managed("export OLD=1"));
    }

    // ---------- v0.2.590：子密钥尾部展示抽成纯函数 v590_wiring_subkey_tail ----------

    #[test]
    fn v590_wiring_subkey_tail_branches() {
        // 常规 token：取末 4 个字符并加 `...` 前缀。
        assert_eq!(v590_wiring_subkey_tail("ck_abcdef1234"), "...1234");
        assert_eq!(v590_wiring_subkey_tail("abcd"), "...abcd");
        // 短串 / 空串：saturating_sub(4) 归零后整串保留，不越界 panic。
        assert_eq!(v590_wiring_subkey_tail("abc"), "...abc");
        assert_eq!(v590_wiring_subkey_tail(""), "...");
        // Unicode：按字符而非字节截取，汉字不被切开。
        assert_eq!(v590_wiring_subkey_tail("密钥甲"), "...密钥甲");
        assert_eq!(v590_wiring_subkey_tail("a密钥甲乙丙丁"), "...甲乙丙丁");
        // emoji（4 字节 UTF-8，5 个字符）：保留末 4 个完整 emoji。
        assert_eq!(v590_wiring_subkey_tail("🔑🔒🔐🔓🔔"), "...🔒🔐🔓🔔");
        // 与旧内联写法逐字符一致。
        for t in ["", "a", "abc", "abcd", "abcde", "ck_1234567890", "密钥甲乙丙丁戊"] {
            let n = t.chars().count();
            let old: String = t.chars().skip(n.saturating_sub(4)).collect();
            assert_eq!(v590_wiring_subkey_tail(t), format!("...{old}"), "t={t}");
        }
    }

    // ---------- v0.2.652：gateway_http_base 尾斜杠循环的 scheme 保护 ----------
    #[test]
    fn v652_scheme_slash_guard_matches_inline_and_edges() {
        use super::v652_scheme_slash_guard;
        // scheme 末位（p=5，如 http: 的 4 个字符 + ':' 后位置 5）之前全算保护。
        assert!(v652_scheme_slash_guard(1, Some(5)));
        assert!(v652_scheme_slash_guard(5, Some(5)));
        assert!(!v652_scheme_slash_guard(6, Some(5)));
        assert!(!v652_scheme_slash_guard(10, Some(5)));
        // scheme_end == Some(0)：任何 end >= 1 都不保护。
        assert!(!v652_scheme_slash_guard(1, Some(0)));
        assert!(!v652_scheme_slash_guard(4, Some(0)));
        // scheme_end == None：不保护（end == 0 由短路避免下溢）。
        assert!(!v652_scheme_slash_guard(0, None));
        assert!(!v652_scheme_slash_guard(3, None));
        // end == 1 且 Some(1)：0 < 1 命中；Some(0) 不命中。
        assert!(v652_scheme_slash_guard(1, Some(1)));
        assert!(!v652_scheme_slash_guard(1, Some(0)));
        // 极大 end / scheme_end 纯比较不溢出。
        assert!(v652_scheme_slash_guard(usize::MAX, Some(usize::MAX)));
        assert!(!v652_scheme_slash_guard(usize::MAX, Some(usize::MAX - 1)));
        assert!(!v652_scheme_slash_guard(usize::MAX, Some(5)));
        // 与旧内联表达式逐值一致（调用点 while end > 0 保证 end >= 1）。
        for se in [None, Some(0), Some(1), Some(4), Some(5), Some(7), Some(usize::MAX)] {
            for end in [1usize, 2, 3, 4, 5, 6, 7, 8, 10, 64] {
                let old = se.is_some_and(|p| end - 1 < p);
                assert_eq!(v652_scheme_slash_guard(end, se), old, "end={end} se={se:?}");
            }
        }
        // json 布尔放进对象里取字段。
        let obj = json!({
            "keep": v652_scheme_slash_guard(5, Some(5)),
            "cut": v652_scheme_slash_guard(6, Some(5))
        });
        assert_eq!(obj["keep"].as_bool(), Some(true));
        assert_eq!(obj["cut"].as_bool(), Some(false));
    }
}
