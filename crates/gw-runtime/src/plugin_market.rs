//! 喜鹊（magpie）插件市场与插件运行时。
//!
//! - 市场索引来自 GitHub `magpie-community/plugins` 的 `registry.json`，带本地缓存；
//! - 支持安装社区全部种类插件：网关中间件（`middleware`，含 `magpie.middleware` / `magpie.gateway` /
//!   `magpie.hooks` 与 `*.hooks.mjs`）、MCP 工具（`tools`，`main` 入口导出 `{tool:{...}}`）、
//!   沙盒页面（`page`，`magpie.page.file`）、Agent 接入（`agent`，`magpie.agent`）与
//!   Provider 接入（`provider`，OpenCode 风格插件 `main`/`exports`）。包文件落盘到
//!   `<cfg_dir>/plugin_market/packages/<dir>/`，联网时按仓库 tree 列表整包抓取，离线/测试时按入口与
//!   相对 import/HTML 引用逐层抓取；
//! - 运行宿主按需启动 `node`/`bun`，用 ESM `import()` 加载中间件与工具插件：中间件按 magpie 契约调用
//!   `onRequest` / `onResponse` / `onEvent`（支持 `ctx.options`、`ctx.state`、`ctx.reject`，fail-open）；
//!   工具插件把导出的工具函数注册为 MCP 工具（`<plugin>_<tool>`），经 `/api/mcp` 的 `tools/list` /
//!   `tools/call` 调用；
//! - 未安装或未启用任何网关中间件时转发热路径只读一次 `AtomicBool`，零子进程、零分配。
//!
//! v0.2.536：`resolve_dep_candidates` 拒绝空 / `.` / 绝对路径 / 带 scheme 的 dep（避免把目录本身
//! 当模块候选）；`mime_for` 仅在最后一段文件名确实含 `.` 时取后缀（无扩展名的 `json` 文件
//! 不再被误判成 `application/json`）。
//!
//! v0.2.587：tree 计划字节累加抽成 `v587_plan_add_bytes`（`u64` 先夹取到 `usize` 再饱和加），
//! 常规输入与旧内联 `saturating_add(*size as usize)` 逐位一致。

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use futures_util::stream::{self, StreamExt};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const REGISTRY_URL: &str =
    "https://raw.githubusercontent.com/magpie-community/plugins/main/registry.json";
pub const RAW_BASE: &str = "https://raw.githubusercontent.com/magpie-community/plugins/main/packages";
/// 仓库文件树（整包下载时按目录列出全部文件，一次请求拿到页面/插件包的全部资源清单）。
pub const REPO_TREE_URL: &str =
    "https://api.github.com/repos/magpie-community/plugins/git/trees/main?recursive=1";
const MAX_TREE_FILES: usize = 700;
const MAX_TREE_BYTES: usize = 24 * 1024 * 1024;

/// 内置的开源社区插件索引快照（`magpie-community/plugins` registry.json 打包时随程序分发），
/// 首次启动或离线时也能直接看到全部插件，联网刷新后用最新索引覆盖缓存。
pub const BUNDLED_REGISTRY: &str = include_str!("../assets/magpie_registry.json");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MarketPlugin {
    pub package: String,
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub summary_zh: String,
    #[serde(default)]
    pub summary_en: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub providers: Vec<String>,
    #[serde(default)]
    pub dir: String,
    #[serde(default)]
    pub community: bool,
}

impl MarketPlugin {
    pub fn installable(&self) -> bool {
        true
    }

    pub fn to_view(&self) -> Value {
        json!({
            "package": self.package,
            "name": self.name,
            "kind": self.kind,
            "summary_zh": self.summary_zh,
            "summary_en": self.summary_en,
            "icon": self.icon,
            "providers": self.providers,
            "dir": self.dir,
            "community": self.community,
            "installable": self.installable(),
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstalledPlugin {
    pub package: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub dir: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub entry: String,
    #[serde(default)]
    pub options: Value,
    #[serde(default)]
    pub default_options: Value,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub installed_at: u64,
    #[serde(default)]
    pub source: String,
    /// 插件清单里提取的种类相关元信息（页面标题/图标、Agent 入口、工具主文件等）。
    #[serde(default)]
    pub meta: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ReqOutcome {
    Unchanged,
    Changed(Value),
    Rejected { status: u16, message: String },
}

#[derive(Debug, Clone, PartialEq)]
pub enum EventOutcome {
    Keep,
    Changed(Value),
    Drop,
}

type PendingMap = Arc<Mutex<HashMap<u64, Sender<Result<String, String>>>>>;

struct MwWorker {
    child: Child,
    stdin: Option<ChildStdin>,
    pending: PendingMap,
    reader: Option<JoinHandle<()>>,
    next_id: u64,
}

impl Drop for MwWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.stdin.take();
        if let Some(h) = self.reader.take() {
            let _ = h.join();
        }
    }
}

struct StoreState {
    installed: Vec<InstalledPlugin>,
}

pub struct PluginMarket {
    root: PathBuf,
    enabled: AtomicBool,
    state: Mutex<StoreState>,
    worker: Mutex<Option<MwWorker>>,
    last_error: Mutex<Option<String>>,
    session_seq: AtomicU64,
}

const RUNNER_MJS: &str = r#"import readline from "node:readline";
import { pathToFileURL } from "node:url";
import { statSync } from "node:fs";

console.log = (...a) => console.error(...a);
console.info = (...a) => console.error(...a);
console.warn = (...a) => console.error(...a);
console.debug = (...a) => console.error(...a);

const specs = JSON.parse(process.env.RG_MW_SPECS || "[]");
const plugins = [];
const tools = new Map();
const loadErrors = [];
for (const s of specs) {
  try {
    const mtime = statSync(s.file).mtimeMs;
    const mod = await import(pathToFileURL(s.file).href + "?t=" + mtime);
    if (s.kind === "tools") {
      for (const [fnName, fn] of Object.entries(mod)) {
        if (typeof fn !== "function") continue;
        try {
          const reg = await fn(undefined, s.options || {});
          if (reg && reg.tool && typeof reg.tool === "object") {
            for (const [toolName, def] of Object.entries(reg.tool)) {
              if (!def || typeof def !== "object") continue;
              const name = s.short + "_" + toolName;
              tools.set(name, {
                name,
                plugin: s.id,
                tool: toolName,
                description: String(def.description || ""),
                inputSchema:
                  def.args && typeof def.args === "object" && !Array.isArray(def.args)
                    ? def.args
                    : { type: "object", properties: {} },
                execute: typeof def.execute === "function" ? def.execute : null,
                options: s.options || {},
              });
            }
          }
        } catch (e) {
          loadErrors.push({ id: s.id, fn: fnName, error: String((e && e.stack) || e) });
          console.error("[rg-mw] tool " + s.id + "." + fnName + ": " + String(e));
        }
      }
    } else if (s.kind === "middleware" || !s.kind) {
      plugins.push({ id: s.id, options: s.options || {}, mod });
    }
  } catch (e) {
    loadErrors.push({ id: s.id, error: String((e && e.stack) || e) });
    console.error("[rg-mw] load " + s.id + ": " + String(e));
  }
}

const sessions = new Map();
function getSession(id) {
  let sess = sessions.get(id);
  if (sess) {
    sessions.delete(id);
    sessions.set(id, sess);
    return sess;
  }
  if (sessions.size >= 256) {
    const oldest = sessions.keys().next().value;
    if (oldest !== undefined) sessions.delete(oldest);
  }
  sess = { states: new Map() };
  sessions.set(id, sess);
  return sess;
}

function clone(v) {
  return v === undefined ? undefined : JSON.parse(JSON.stringify(v));
}

async function runHook(msg) {
  const sess = getSession(String(msg.session || "default"));
  const info = msg.info || {};
  let data = msg.payload;
  let dropped = false;
  let rejected = null;
  for (const p of plugins) {
    const hook = p.mod[msg.hook];
    if (typeof hook !== "function") continue;
    if (
      msg.hook === "onEvent" &&
      Array.isArray(p.mod.events) &&
      p.mod.events.length &&
      !p.mod.events.includes(info.eventName || "")
    ) {
      continue;
    }
    let state = sess.states.get(p.id);
    if (!state) {
      state = {};
      sess.states.set(p.id, state);
    }
    let rejectedHere = null;
    const ctx = {
      options: p.options,
      state,
      protocol: info.protocol || "chat",
      status: info.status || 0,
      eventName: info.eventName || "",
      agent: info.agent || "",
      provider: info.provider || "",
      account: info.account || "",
      reject(status, message) {
        rejectedHere = {
          status: Number(status) || 400,
          message: String(message || "rejected by plugin"),
        };
      },
    };
    try {
      const next = await hook(data, ctx);
      if (rejectedHere) {
        rejected = rejectedHere;
        break;
      }
      if (msg.hook === "onEvent") {
        if (next === null) {
          dropped = true;
          break;
        }
        if (next !== undefined) data = next;
      } else if (next !== undefined && next !== null) {
        data = next;
      }
    } catch (e) {
      console.error("[rg-mw] hook " + msg.hook + " " + p.id + ": " + String((e && e.stack) || e));
    }
  }
  return { payload: clone(data), rejected, dropped };
}

function listTools() {
  return [...tools.values()].map((t) => ({
    name: t.name,
    plugin: t.plugin,
    tool: t.tool,
    description: t.description,
    inputSchema: t.inputSchema,
  }));
}

async function callTool(msg) {
  const t = tools.get(String(msg.name || ""));
  if (!t) return { id: msg.id, ok: false, error: "未找到 MCP 工具: " + String(msg.name || "") };
  if (!t.execute) return { id: msg.id, ok: false, error: "工具 " + t.name + " 没有 execute 实现" };
  const ac = new AbortController();
  const out = await t.execute(msg.args || {}, { options: t.options, abort: ac.signal });
  const text = typeof out === "string" ? out : JSON.stringify(out === undefined ? null : out);
  return { id: msg.id, ok: true, text };
}

process.stdout.write(
  JSON.stringify({
    id: 0,
    op: "ready",
    plugins: plugins.map((p) => p.id),
    tools: [...tools.keys()],
    load_errors: loadErrors,
  }) + "\n"
);

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
for await (const line of rl) {
  if (!line.trim()) continue;
  let msg;
  try {
    msg = JSON.parse(line);
  } catch (e) {
    continue;
  }
  try {
    if (msg.op === "hook") {
      const r = await runHook(msg);
      process.stdout.write(JSON.stringify({ id: msg.id, ok: true, ...r }) + "\n");
    } else if (msg.op === "end") {
      sessions.delete(String(msg.session || "default"));
      process.stdout.write(JSON.stringify({ id: msg.id, ok: true }) + "\n");
    } else if (msg.op === "tools_list") {
      process.stdout.write(JSON.stringify({ id: msg.id, ok: true, tools: listTools() }) + "\n");
    } else if (msg.op === "tool_call") {
      const r = await callTool(msg);
      process.stdout.write(JSON.stringify(r) + "\n");
    } else {
      process.stdout.write(JSON.stringify({ id: msg.id, ok: true }) + "\n");
    }
  } catch (e) {
    process.stdout.write(
      JSON.stringify({ id: msg.id, ok: false, error: String((e && e.stack) || e) }) + "\n"
    );
  }
}
"#;

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn safe_component(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// 把 `@scope/name` 或 `name` 展开成仓库 `packages/` 下可能的目录名（去前缀名在前）。
pub fn package_dir_candidates(package: &str) -> Vec<String> {
    let short = package.trim().rsplit('/').next().unwrap_or("").trim();
    let mut out: Vec<String> = Vec::new();
    if short.is_empty() {
        return out;
    }
    let mut push = |s: &str| {
        let s = s.trim();
        if !s.is_empty() && safe_component(s) && !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
    };
    push(short);
    for prefix in [
        "middleware-",
        "gateway-",
        "hooks-",
        "tools-",
        "page-",
        "agent-",
        "provider-",
    ] {
        if let Some(rest) = short.strip_prefix(prefix) {
            push(rest);
        }
    }
    // OpenCode 接入类插件：`opencode-<core>-auth` 在仓库里目录名是 `<core>` 或 `<core>-opencode`
    // （如 gemini-acp → gemini-acp-opencode，minimax-design → minimax-design-auth）。
    if let Some(core) = short
        .strip_prefix("opencode-")
        .and_then(|s| s.strip_suffix("-auth"))
    {
        push(core);
        push(&format!("{core}-opencode"));
        push(&format!("{core}-auth"));
    }
    if let Some(rest) = short.strip_prefix("magpie-") {
        push(rest);
    }
    out
}

/// 规整包内相对路径为 `/` 分隔、无 `./` 前缀、无 `..` 的形式。
pub fn normalize_rel(path: &str) -> Option<String> {
    // v0.2.563：剥掉本地 JSON 可能带的前导 UTF-8 BOM，避免 `\u{feff}./a.js` 这类
    // 包内相对路径被当成普通文件名/带盘符前缀，且不改变任何正常路径。
    let path = path.trim_start_matches('\u{feff}');
    let p = path.trim().replace('\\', "/");
    if p.is_empty() || p.starts_with('/') || p.contains(':') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return None;
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn parent_dir(rel: &str) -> String {
    match rel.rfind('/') {
        Some(i) => rel[..i].to_string(),
        None => String::new(),
    }
}

/// 解析 `from "./lib/x.mjs"`、`import "./a.js"`、`import("./b.mjs")` 这类相对引用。
pub fn scan_relative_imports(text: &str) -> Vec<String> {
    let re = match regex::Regex::new(
        r#"(?:from\s*|import\s*\(\s*|import\s+)["'](\.\.?/[^"']+)["']"#,
    ) {
        Ok(r) => r,
        Err(_) => return Vec::new(),
    };
    let mut out: Vec<String> = Vec::new();
    for cap in re.captures_iter(text) {
        if let Some(m) = cap.get(1) {
            let s = m.as_str().to_string();
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

/// 把相对引用解析为包内候选路径（无扩展名时补 `.js` / `.mjs` / `.json` / `index.*`）。
pub fn resolve_dep_candidates(from_rel: &str, dep: &str) -> Vec<String> {
    let dep = dep.trim();
    // v0.2.536：空 dep / "." 只指向当前目录，绝对路径与带 scheme（`node:fs`、`http:`）不是包内模块。
    if dep.is_empty() || dep == "." || dep == "./" || dep.starts_with('/') || dep.contains(':') {
        return Vec::new();
    }
    let base = parent_dir(from_rel);
    let raw = if base.is_empty() {
        dep.replace('\\', "/")
    } else {
        format!("{base}/{dep}").replace('\\', "/")
    };
    // 允许 `./a/../b` 这类同包内回溯，但最终不可逃出包根
    let mut parts: Vec<&str> = Vec::new();
    for seg in raw.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Vec::new();
                }
            }
            s => parts.push(s),
        }
    }
    if parts.is_empty() {
        return Vec::new();
    }
    let norm = parts.join("/");
    let last = parts.last().copied().unwrap_or("");
    let has_ext = last.contains('.');
    let mut out = Vec::new();
    if has_ext {
        out.push(norm);
    } else {
        for ext in [".js", ".mjs", ".json", ".cjs", ".ts", ".mts", ".tsx", ".jsx"] {
            out.push(format!("{norm}{ext}"));
        }
        for ext in [".js", ".mjs", ".ts", ".tsx"] {
            out.push(format!("{norm}/index{ext}"));
        }
    }
    out
}

pub fn parse_registry(text: &str) -> Result<Vec<MarketPlugin>, String> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("registry.json 不是合法 JSON：{e}"))?;
    let arr = v
        .get("plugins")
        .and_then(Value::as_array)
        .ok_or_else(|| "registry.json 缺少 plugins 数组".to_string())?;
    let mut out: Vec<MarketPlugin> = Vec::new();
    for item in arr {
        let Some(pkg) = item
            .get("package")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(pkg)
            .to_string();
        let kind_raw = item
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        // 注册表里 66 个 OpenCode 接入类插件没有 kind 字段，统一归一为 provider。
        let kind = if kind_raw.is_empty() {
            "provider".to_string()
        } else {
            kind_raw
        };
        let summary = item.get("summary");
        let summary_en = summary
            .and_then(|s| s.get("en"))
            .and_then(Value::as_str)
            .or_else(|| summary.and_then(Value::as_str))
            .unwrap_or("")
            .to_string();
        let summary_zh = summary
            .and_then(|s| s.get("zh"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let icon = item
            .get("icon")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let providers = item
            .get("providers")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let dir = package_dir_candidates(pkg).into_iter().next().unwrap_or_default();
        out.push(MarketPlugin {
            package: pkg.to_string(),
            name,
            kind,
            summary_zh,
            summary_en,
            icon,
            providers,
            dir,
            community: item.get("community").and_then(Value::as_bool).unwrap_or(false),
        });
    }
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.package.cmp(&b.package))
    });
    Ok(out)
}

/// v0.2.679：Windows 下隐藏子进程控制台窗口，避免插件/Provider/Bun 宿主
/// 拉起 `node.exe` 时反复闪出终端窗口遮挡用户。
pub(crate) fn v679_hide_console(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

pub fn detect_runtime() -> Option<String> {
    // v0.2.679：运行时探测结果缓存，避免 UI 状态轮询反复拉起 `node --version`。
    static CACHE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    CACHE.get_or_init(detect_runtime_uncached).clone()
}

fn detect_runtime_uncached() -> Option<String> {
    for c in ["bun", "node"] {
        let mut cmd = Command::new(c);
        cmd.arg("--version");
        v679_hide_console(&mut cmd);
        if cmd.output().is_ok_and(|o| o.status.success()) {
            return Some(c.to_string());
        }
    }
    if let Some(home) = dirs::home_dir() {
        let bun_exe = home
            .join(".bun")
            .join("bin")
            .join(if cfg!(windows) { "bun.exe" } else { "bun" });
        if bun_exe.is_file() {
            return Some(bun_exe.display().to_string());
        }
    }
    None
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("relay-gateway-plugin-market/1.0")
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败：{e}"))
}

async fn fetch_text(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("请求 {url} 失败：{e}"))?;
    let st = resp.status();
    if !st.is_success() {
        return Err(format!("HTTP {} {url}", st.as_u16()));
    }
    resp.text().await.map_err(|e| format!("读取 {url} 失败：{e}"))
}

async fn fetch_bytes(client: &reqwest::Client, url: &str) -> Result<Option<Vec<u8>>, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("请求 {url} 失败：{e}"))?;
    let st = resp.status();
    if st.as_u16() == 404 {
        return Ok(None);
    }
    if !st.is_success() {
        return Err(format!("HTTP {} {url}", st.as_u16()));
    }
    resp.bytes()
        .await
        .map(|b| Some(b.to_vec()))
        .map_err(|e| format!("读取 {url} 失败：{e}"))
}

/// 工具型插件在 MCP 工具名里的短前缀：`@magpie-community/tools-calc` → `calc`。
pub fn plugin_short_name(package: &str) -> String {
    let short = package.trim().rsplit('/').next().unwrap_or("").trim();
    // v0.2.552：多层前缀连续剥离（如 `tools-gateway-x` → `x`），单层包名结果不变。
    let mut s = short.to_string();
    loop {
        let mut changed = false;
        for prefix in [
            "middleware-",
            "gateway-",
            "hooks-",
            "tools-",
            "page-",
            "agent-",
            "provider-",
            "opencode-",
            "magpie-",
        ] {
            if let Some(rest) = s.strip_prefix(prefix) {
                s = rest.to_string();
                changed = true;
                break;
            }
        }
        if !changed {
            break;
        }
    }
    if let Some(rest) = s.strip_suffix("-auth") {
        s = rest.to_string();
    }
    if s.is_empty() {
        short.to_string()
    } else {
        s
    }
}

/// 网关中间件（含 hooks）才走转发链路；工具 / 页面 / Agent / 接入类不碰热路径。
fn is_hook_kind(kind: &str) -> bool {
    kind == "middleware"
}

fn any_enabled(list: &[InstalledPlugin]) -> bool {
    list.iter().any(|p| p.enabled && is_hook_kind(&p.kind))
}

fn any_tools_enabled(list: &[InstalledPlugin]) -> bool {
    list.iter().any(|p| p.enabled && p.kind == "tools")
}

fn name_matches_package(pkg: &str, name: &str) -> bool {
    let pkg = pkg.trim();
    let name = name.trim();
    if name.is_empty() || name == pkg {
        return true;
    }
    let short = pkg.rsplit('/').next().unwrap_or(pkg);
    if name == short {
        return true;
    }
    !name.contains('/') && pkg.ends_with(&format!("/{name}"))
}

/// 整包抓取时过滤掉测试、文档、sourcemap 等运行不需要的文件。
fn tree_keep(rel: &str) -> bool {
    let low = rel.to_ascii_lowercase();
    let base = low.rsplit('/').next().unwrap_or("");
    if low.starts_with("test/")
        || low.starts_with("tests/")
        || low.starts_with("docs/")
        || low.starts_with("__tests__/")
        || low.contains("/test/")
        || low.contains("/tests/")
        || low.contains("/docs/")
        || low.contains("/__tests__/")
    {
        return false;
    }
    if base.contains(".test.") || base.contains(".spec.") {
        return false;
    }
    if low.ends_with(".md") || low.ends_with(".map") {
        return false;
    }
    !matches!(
        base,
        "license"
            | "license.txt"
            | "changelog"
            | ".gitignore"
            | ".npmignore"
            | ".editorconfig"
            | "tsconfig.json"
    )
}

fn mime_for(rel: &str) -> &'static str {
    let low = rel.to_ascii_lowercase();
    // v0.2.536：只在文件名确实带 `.` 时取后缀；无扩展名的 `json` / `html` 等文件名
    // 不能被当成扩展名命中表项（应回退 octet-stream）。前导点文件（`.html`）保持原行为。
    let base = low.rsplit(['/', '\\']).next().unwrap_or("");
    let ext = match base.rfind('.') {
        Some(i) => &base[i + 1..],
        None => "",
    };
    match ext {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" | "cjs" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn looks_text(rel: &str) -> bool {
    let low = rel.to_ascii_lowercase();
    [".js", ".mjs", ".cjs", ".ts", ".mts", ".jsx", ".tsx", ".html", ".htm", ".css", ".svg"]
        .iter()
        .any(|ext| low.ends_with(ext))
}

/// 页面 HTML/CSS 里引用的相对资源（`src=` / `href=` / `url(...)`），跳过外链与 `_magpie/` 虚拟桥。
fn scan_asset_refs(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push_ref = |raw: &str| {
        let s = raw.trim();
        if s.is_empty()
            || s.starts_with("http://")
            || s.starts_with("https://")
            || s.starts_with("//")
            || s.starts_with("data:")
            || s.starts_with("blob:")
            || s.starts_with('#')
            || s.starts_with('/')
            || s.starts_with("_magpie/")
            || s.contains("${")
        {
            return;
        }
        let s = s.split(['#', '?']).next().unwrap_or(s);
        if s.is_empty() || out.iter().any(|x| x == s) {
            return;
        }
        out.push(s.to_string());
    };
    if let Ok(re) = regex::Regex::new(r#"(?:src|href)\s*=\s*["']([^"']+)["']"#) {
        for cap in re.captures_iter(text) {
            if let Some(m) = cap.get(1) {
                push_ref(m.as_str());
            }
        }
    }
    if let Ok(re) = regex::Regex::new(r#"url\(\s*["']?([^"')]+)["']?\s*\)"#) {
        for cap in re.captures_iter(text) {
            if let Some(m) = cap.get(1) {
                push_ref(m.as_str());
            }
        }
    }
    out
}

#[derive(Debug, Clone)]
struct RepoTree {
    entries: Vec<(String, u64)>,
}

/// 解析 GitHub tree 接口响应：只保留 blob；API 错误或 `truncated=true` 视为失败，
/// 由安装流程记录原因并回落逐层抓取（不再静默吞掉错误）。
fn parse_repo_tree(text: &str) -> Result<RepoTree, String> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("tree 响应不是合法 JSON：{e}"))?;
    if let Some(msg) = v.get("message").and_then(Value::as_str) {
        return Err(format!("GitHub tree 接口返回错误：{msg}"));
    }
    let arr = v
        .get("tree")
        .and_then(Value::as_array)
        .ok_or_else(|| "tree 响应缺少 tree 数组".to_string())?;
    let truncated = v.get("truncated").and_then(Value::as_bool).unwrap_or(false);
    if truncated {
        return Err("GitHub tree 响应被截断（truncated=true）".to_string());
    }
    let mut entries: Vec<(String, u64)> = Vec::new();
    for it in arr {
        if it.get("type").and_then(Value::as_str) != Some("blob") {
            continue;
        }
        let Some(path) = it.get("path").and_then(Value::as_str) else {
            continue;
        };
        let size = it.get("size").and_then(Value::as_u64).unwrap_or(0);
        entries.push((path.to_string(), size));
    }
    Ok(RepoTree { entries })
}

async fn fetch_repo_tree(client: &reqwest::Client) -> Result<RepoTree, String> {
    let resp = client
        .get(REPO_TREE_URL)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|e| format!("请求 GitHub tree 失败：{e}"))?;
    let st = resp.status();
    let code = st.as_u16();
    if code == 403 || code == 429 {
        let rem = resp
            .headers()
            .get("x-ratelimit-remaining")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("?");
        let reset = resp
            .headers()
            .get("x-ratelimit-reset")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("?");
        let retry = resp
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("-");
        return Err(format!(
            "GitHub tree 接口限流或拒绝（HTTP {code}，remaining={rem}，reset={reset}，retry-after={retry}）"
        ));
    }
    if !st.is_success() {
        return Err(format!("GitHub tree 请求失败：HTTP {code}"));
    }
    let text = resp
        .text()
        .await
        .map_err(|e| format!("读取 GitHub tree 响应失败：{e}"))?;
    parse_repo_tree(&text)
}

/// v0.2.587：tree 计划字节累加（纯函数）。
///
/// 先把 `u64` 文件大小夹取到 `usize` 上限（32 位平台不截断回绕），再与已计划字节饱和相加；
/// 在 64 位平台（`usize::MAX == u64::MAX`）且不溢出的常规输入下与旧内联
/// `planned_bytes.saturating_add(*size as usize)` 逐位一致。
fn v587_plan_add_bytes(planned: usize, size: u64) -> usize {
    planned.saturating_add(usize::try_from(size).unwrap_or(usize::MAX))
}

/// v0.2.649：中间件 onRequest 拒绝时的 HTTP 状态码（缺省 400，夹取到 400..=599 再转 u16）。
///
/// 与原内联 `raw.unwrap_or(400).clamp(400, 599) as u16` 逐位等价；夹取后 <= 599 不截断。
fn v649_reject_status_u16(raw: Option<u64>) -> u16 {
    raw.unwrap_or(400).clamp(400, 599) as u16
}

/// 按包目录规划 tree 整包下载清单：去掉已抓取的 `package.json`，去重并做数量/字节上限检查。
fn plan_tree_files(
    entries: &[(String, u64)],
    dir: &str,
    base_bytes: usize,
) -> Result<Vec<String>, String> {
    let prefix = format!("packages/{dir}/");
    let mut wanted: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut planned_bytes = base_bytes;
    for (path, size) in entries {
        let Some(rel) = path.strip_prefix(&prefix) else {
            continue;
        };
        if rel.is_empty() || rel == "package.json" || !tree_keep(rel) {
            continue;
        }
        let Some(norm) = normalize_rel(rel) else {
            continue;
        };
        if !seen.insert(norm.clone()) {
            continue;
        }
        wanted.push(norm);
        planned_bytes = v587_plan_add_bytes(planned_bytes, *size);
    }
    if wanted.is_empty() {
        return Err("tree 中该包没有可下载文件".to_string());
    }
    if wanted.len() > MAX_TREE_FILES {
        return Err(format!(
            "该包需要下载 {} 个文件，超过 tree 上限 {MAX_TREE_FILES}",
            wanted.len()
        ));
    }
    if planned_bytes > MAX_TREE_BYTES {
        return Err(format!(
            "该包预计 {planned_bytes} 字节，超过 tree 上限 {MAX_TREE_BYTES}"
        ));
    }
    Ok(wanted)
}

impl PluginMarket {
    pub fn open_lazy(cfg_dir: &Path) -> Arc<Self> {
        let root = cfg_dir.join("plugin_market");
        let p = root.join("installed.json");
        let mut installed: Vec<InstalledPlugin> = Vec::new();
        if p.is_file() {
            match std::fs::read_to_string(&p) {
                Ok(raw) if raw.trim().is_empty() => {}
                Ok(raw) => match serde_json::from_str::<Vec<InstalledPlugin>>(
                    raw.trim_start_matches('\u{feff}'),
                ) {
                    Ok(mut list) => {
                        list.retain(|x| !x.package.trim().is_empty());
                        installed = list;
                    }
                    Err(e) => {
                        let _ = crate::registry::stash_corrupt(&p, raw.as_bytes());
                        eprintln!("[plugin_market] installed.json 解析失败，按空清单启动：{e}");
                    }
                },
                Err(e) => eprintln!("[plugin_market] 读取 {} 失败：{e}", p.display()),
            }
        }
        let on = any_enabled(&installed);
        Arc::new(Self {
            root,
            enabled: AtomicBool::new(on),
            state: Mutex::new(StoreState { installed }),
            worker: Mutex::new(None),
            last_error: Mutex::new(None),
            session_seq: AtomicU64::new(1),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn has_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn installed(&self) -> Vec<InstalledPlugin> {
        self.state.lock().installed.clone()
    }

    pub fn status(&self) -> Value {
        let list = self.installed();
        let enabled_count = list.iter().filter(|p| p.enabled).count();
        let worker_alive = self.worker.lock().is_some();
        let tools_enabled = list
            .iter()
            .filter(|p| p.enabled && p.kind == "tools")
            .count();
        let pages = list
            .iter()
            .filter(|p| p.enabled && p.kind == "page")
            .count();
        json!({
            "enabled": self.has_enabled(),
            "worker_alive": worker_alive,
            "installed_count": list.len(),
            "enabled_count": enabled_count,
            "tools_enabled": tools_enabled,
            "pages_enabled": pages,
            "runtime": detect_runtime(),
            "last_error": self.last_error.lock().clone(),
            "root": self.root.display().to_string(),
        })
    }

    pub fn new_session(&self) -> String {
        let n = self.session_seq.fetch_add(1, Ordering::Relaxed);
        format!("s{}-{n}", crate::state::now_millis())
    }

    fn persist(&self, list: &[InstalledPlugin]) -> Result<(), String> {
        std::fs::create_dir_all(&self.root).map_err(|e| format!("创建插件目录失败：{e}"))?;
        let text = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
        crate::registry::atomic_write(&self.root.join("installed.json"), text.as_bytes())
            .map_err(|e| format!("写入 installed.json 失败：{e}"))
    }

    fn reset_worker(&self) {
        *self.worker.lock() = None;
    }

    fn set_flag(&self, list: &[InstalledPlugin]) -> bool {
        let on = any_enabled(list);
        self.enabled.store(on, Ordering::Release);
        on
    }

    pub fn set_enabled(&self, package: &str, enabled: bool) -> Result<InstalledPlugin, String> {
        let pkg = package.trim();
        let mut st = self.state.lock();
        let pos = st
            .installed
            .iter()
            .position(|p| p.package == pkg)
            .ok_or_else(|| format!("插件未安装：{pkg}"))?;
        st.installed[pos].enabled = enabled;
        let rec = st.installed[pos].clone();
        let list = st.installed.clone();
        drop(st);
        self.reset_worker();
        self.persist(&list)?;
        self.set_flag(&list);
        Ok(rec)
    }

    pub fn set_options(&self, package: &str, options: Value) -> Result<InstalledPlugin, String> {
        let pkg = package.trim();
        if !options.is_object() {
            return Err("插件选项必须是 JSON 对象".into());
        }
        let mut st = self.state.lock();
        let pos = st
            .installed
            .iter()
            .position(|p| p.package == pkg)
            .ok_or_else(|| format!("插件未安装：{pkg}"))?;
        st.installed[pos].options = options;
        let rec = st.installed[pos].clone();
        let list = st.installed.clone();
        drop(st);
        self.reset_worker();
        self.persist(&list)?;
        Ok(rec)
    }

    pub fn uninstall(&self, package: &str) -> Result<InstalledPlugin, String> {
        let pkg = package.trim();
        let mut st = self.state.lock();
        let pos = st
            .installed
            .iter()
            .position(|p| p.package == pkg)
            .ok_or_else(|| format!("插件未安装：{pkg}"))?;
        let rec = st.installed.remove(pos);
        let list = st.installed.clone();
        drop(st);
        self.reset_worker();
        self.persist(&list)?;
        self.set_flag(&list);
        let dir_name = if safe_component(&rec.dir) {
            rec.dir.clone()
        } else {
            package_dir_candidates(pkg).into_iter().next().unwrap_or_default()
        };
        if safe_component(&dir_name) {
            let dir = self.root.join("packages").join(&dir_name);
            if dir.is_dir() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
        Ok(rec)
    }

    async fn fetch_registry(&self) -> Result<String, String> {
        let client = http_client()?;
        fetch_text(&client, REGISTRY_URL).await
    }

    fn load_registry_cache(&self) -> Option<(Vec<MarketPlugin>, u64)> {
        let raw = std::fs::read_to_string(self.root.join("registry_cache.json")).ok()?;
        let v: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
        let fetched_at = v.get("fetched_at").and_then(Value::as_u64).unwrap_or(0);
        let plugins: Vec<MarketPlugin> = serde_json::from_value(v.get("plugins")?.clone()).ok()?;
        Some((plugins, fetched_at))
    }

    /// 市场列表视图：`plugins` + `installed` + `status` + 数据来源与错误信息。
    pub async fn market_view(&self, refresh: bool) -> Value {
        let cache_path = self.root.join("registry_cache.json");
        let mut plugins: Vec<MarketPlugin> = Vec::new();
        let mut source = "cache";
        let mut fetched_at = 0u64;
        let mut error: Option<String> = None;
        // 磁盘缓存 → 内置快照：保证哪怕从没联网也能把社区插件全量列出来。
        if !cache_path.is_file() {
            if let Ok(ps) = parse_registry(BUNDLED_REGISTRY) {
                plugins = ps;
                source = "bundled";
            }
        }
        let want_net = refresh;
        let mut net_ok = false;
        if want_net {
            match self.fetch_registry().await {
                Ok(text) => match parse_registry(&text) {
                    Ok(ps) => {
                        let now = now_unix();
                        let cache = json!({ "fetched_at": now, "plugins": ps });
                        let _ = std::fs::create_dir_all(&self.root);
                        let _ = crate::registry::atomic_write(&cache_path, cache.to_string().as_bytes());
                        plugins = ps;
                        fetched_at = now;
                        source = "live";
                        net_ok = true;
                    }
                    Err(e) => error = Some(format!("解析插件市场索引失败：{e}")),
                },
                Err(e) => error = Some(format!("拉取插件市场失败：{e}")),
            }
        }
        if !net_ok && !plugins.is_empty() && error.is_none() {
            error = None;
        }
        if !net_ok {
            if let Some((ps, ts)) = self.load_registry_cache() {
                plugins = ps;
                fetched_at = ts;
                if want_net && error.is_some() {
                    source = "cache-fallback";
                }
            } else if plugins.is_empty() {
                if error.is_none() {
                    error = Some("插件市场缓存不存在，请联网后点击刷新".to_string());
                }
            } else if want_net && error.is_some() {
                source = "bundled-fallback";
            }
        }
        let views: Vec<Value> = plugins.iter().map(|p| p.to_view()).collect();
        json!({
            "plugins": views,
            "installed": self.installed(),
            "status": self.status(),
            "source": source,
            "fetched_at": fetched_at,
            "error": error,
        })
    }

    fn spawn_worker(&self) -> Result<MwWorker, String> {
        let runtime = detect_runtime().ok_or_else(|| {
            "未找到 `bun` 或 `node` 运行时，无法运行插件（请安装 Node.js 20+ 或 Bun）".to_string()
        })?;
        let list = self.installed();
        let mut specs: Vec<Value> = Vec::new();
        for p in list.iter().filter(|p| p.enabled) {
            let kind = if p.kind.is_empty() {
                "middleware"
            } else {
                p.kind.as_str()
            };
            if kind != "middleware" && kind != "tools" {
                continue;
            }
            let dir_name = if safe_component(&p.dir) {
                p.dir.clone()
            } else {
                package_dir_candidates(&p.package)
                    .into_iter()
                    .next()
                    .unwrap_or_default()
            };
            if !safe_component(&dir_name) {
                continue;
            }
            let entry = match normalize_rel(&p.entry) {
                Some(e) => e,
                None => continue,
            };
            let abs = self
                .root
                .join("packages")
                .join(&dir_name)
                .join(entry.replace('/', std::path::MAIN_SEPARATOR_STR));
            if abs.is_file() {
                specs.push(json!({
                    "id": p.package,
                    "kind": kind,
                    "short": plugin_short_name(&p.package),
                    "file": abs.display().to_string(),
                    "options": p.options,
                }));
            }
        }
        if specs.is_empty() {
            return Err("没有可运行的已启用插件（插件文件缺失或未启用）".into());
        }
        std::fs::create_dir_all(&self.root).map_err(|e| e.to_string())?;
        let runner = self.root.join("mw_runner.mjs");
        crate::registry::atomic_write(&runner, RUNNER_MJS.as_bytes())
            .map_err(|e| format!("写入 mw_runner.mjs 失败：{e}"))?;
        let specs_json = serde_json::to_string(&specs).map_err(|e| e.to_string())?;
        let mut cmd = Command::new(&runtime);
        cmd.arg(&runner)
            .env("RG_MW_SPECS", specs_json)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        v679_hide_console(&mut cmd);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("启动插件运行时 {runtime} 失败：{e}"))?;
        let stdin = child.stdin.take();
        let stdout: ChildStdout = child
            .stdout
            .take()
            .ok_or_else(|| "插件运行时 stdout 不可用".to_string())?;
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let pending_reader = pending.clone();
        let handle = std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                let Ok(v) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let Some(id) = v.get("id").and_then(Value::as_u64) else {
                    continue;
                };
                if let Some(tx) = pending_reader.lock().remove(&id) {
                    let _ = tx.send(Ok(line));
                }
            }
            let mut map = pending_reader.lock();
            for (_, tx) in map.drain() {
                let _ = tx.send(Err("插件运行时已退出".to_string()));
            }
        });
        Ok(MwWorker {
            child,
            stdin,
            pending,
            reader: Some(handle),
            next_id: 1,
        })
    }

    fn call_worker(&self, msg: &Value, timeout: Duration) -> Result<Value, String> {
        let mut wg = self.worker.lock();
        if wg.is_none() {
            match self.spawn_worker() {
                Ok(w) => {
                    *wg = Some(w);
                    *self.last_error.lock() = None;
                }
                Err(e) => {
                    *self.last_error.lock() = Some(e.clone());
                    return Err(e);
                }
            }
        }
        let w = wg.as_mut().expect("worker must exist");
        let id = w.next_id;
        w.next_id = w.next_id.wrapping_add(1);
        let mut out = msg.clone();
        if let Some(o) = out.as_object_mut() {
            o.insert("id".to_string(), json!(id));
        }
        let line = format!("{out}\n");
        if let Some(si) = w.stdin.as_mut() {
            if let Err(e) = si.write_all(line.as_bytes()).and_then(|_| si.flush()) {
                *wg = None;
                let m = format!("写入插件运行时失败：{e}");
                *self.last_error.lock() = Some(m.clone());
                return Err(m);
            }
        } else {
            *wg = None;
            return Err("插件运行时 stdin 不可用".into());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        w.pending.lock().insert(id, tx);
        match rx.recv_timeout(timeout) {
            Ok(Ok(line)) => {
                let v: Value = serde_json::from_str(&line)
                    .map_err(|e| format!("插件运行时返回非法 JSON：{e}"))?;
                if v.get("ok").and_then(Value::as_bool) == Some(true) {
                    Ok(v)
                } else {
                    let e = v
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("插件执行失败")
                        .to_string();
                    *self.last_error.lock() = Some(e.clone());
                    Err(e)
                }
            }
            Ok(Err(e)) => {
                *wg = None;
                *self.last_error.lock() = Some(e.clone());
                Err(e)
            }
            Err(_) => {
                *wg = None;
                let m = format!(
                    "插件执行超时（{} ms），已重启运行时",
                    timeout.as_millis()
                );
                *self.last_error.lock() = Some(m.clone());
                Err(m)
            }
        }
    }

    pub fn on_request(&self, session: &str, protocol: &str, payload: &Value) -> ReqOutcome {
        if !self.has_enabled() {
            return ReqOutcome::Unchanged;
        }
        let msg = json!({
            "op": "hook",
            "session": session,
            "hook": "onRequest",
            "payload": payload,
            "info": { "protocol": protocol },
        });
        match self.call_worker(&msg, Duration::from_millis(8000)) {
            Ok(v) => {
                if let Some(rej) = v.get("rejected").filter(|r| !r.is_null()) {
                    let status = v649_reject_status_u16(rej.get("status").and_then(Value::as_u64));
                    let message = rej
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("请求被中间件插件拒绝")
                        .to_string();
                    return ReqOutcome::Rejected { status, message };
                }
                match v.get("payload") {
                    Some(next) if next != payload => ReqOutcome::Changed(next.clone()),
                    _ => ReqOutcome::Unchanged,
                }
            }
            Err(_) => ReqOutcome::Unchanged,
        }
    }

    pub fn on_response(
        &self,
        session: &str,
        protocol: &str,
        status: u16,
        payload: &Value,
    ) -> Option<Value> {
        if !self.has_enabled() {
            return None;
        }
        let msg = json!({
            "op": "hook",
            "session": session,
            "hook": "onResponse",
            "payload": payload,
            "info": { "protocol": protocol, "status": status },
        });
        match self.call_worker(&msg, Duration::from_millis(8000)) {
            Ok(v) => match v.get("payload") {
                Some(next) if next != payload => Some(next.clone()),
                _ => None,
            },
            Err(_) => None,
        }
    }

    pub fn on_event(
        &self,
        session: &str,
        protocol: &str,
        event_name: &str,
        ev: &Value,
    ) -> EventOutcome {
        if !self.has_enabled() {
            return EventOutcome::Keep;
        }
        let msg = json!({
            "op": "hook",
            "session": session,
            "hook": "onEvent",
            "payload": ev,
            "info": { "protocol": protocol, "eventName": event_name },
        });
        match self.call_worker(&msg, Duration::from_millis(1500)) {
            Ok(v) => {
                if v.get("dropped").and_then(Value::as_bool) == Some(true) {
                    return EventOutcome::Drop;
                }
                match v.get("payload") {
                    Some(next) if next != ev => EventOutcome::Changed(next.clone()),
                    _ => EventOutcome::Keep,
                }
            }
            Err(_) => EventOutcome::Keep,
        }
    }

    pub fn end_session(&self, session: &str) {
        if !self.has_enabled() {
            return;
        }
        let msg = json!({ "op": "end", "session": session });
        let _ = self.call_worker(&msg, Duration::from_millis(500));
    }

    /// 是否有已启用的工具（tools）类插件（可经 MCP 调用）。
    pub fn has_enabled_tools(&self) -> bool {
        any_tools_enabled(&self.installed())
    }

    /// 列出已启用工具插件注册的 MCP 工具（`[{name, plugin, tool, description, inputSchema}]`）。
    pub fn mcp_tools(&self) -> Vec<Value> {
        if !self.has_enabled_tools() {
            return Vec::new();
        }
        let msg = json!({ "op": "tools_list" });
        match self.call_worker(&msg, Duration::from_millis(12000)) {
            Ok(v) => v
                .get("tools")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    }

    pub fn mcp_has_tool(&self, name: &str) -> bool {
        self.mcp_tools()
            .iter()
            .any(|t| t.get("name").and_then(Value::as_str) == Some(name))
    }

    /// 调用一个已启用工具插件注册的 MCP 工具，返回文本结果。
    pub fn mcp_call(&self, name: &str, args: &Value) -> Result<String, String> {
        if !self.has_enabled_tools() {
            return Err(format!("未知 MCP 工具: {name}"));
        }
        let msg = json!({ "op": "tool_call", "name": name, "args": args });
        match self.call_worker(&msg, Duration::from_millis(30000)) {
            Ok(v) => Ok(v
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()),
            Err(e) => Err(e),
        }
    }

    /// 已安装页面类插件的 `(package, 入口相对路径)` 列表（供页面资源通配路由匹配前缀）。
    pub fn installed_pages(&self) -> Vec<(String, String)> {
        self.installed()
            .into_iter()
            .filter(|p| p.kind == "page")
            .filter_map(|p| normalize_rel(&p.entry).map(|e| (p.package, e)))
            .collect()
    }

    fn installed_page(&self, package: &str) -> Option<InstalledPlugin> {
        let pkg = package.trim();
        self.installed()
            .into_iter()
            .find(|p| p.package == pkg && p.kind == "page")
    }

    /// 已安装页面插件的入口相对路径（如 `page/index.html`）。
    pub fn page_entry(&self, package: &str) -> Option<String> {
        let rec = self.installed_page(package)?;
        normalize_rel(&rec.entry)
    }

    /// 读取已安装页面插件包内的一个文件（`rel` 为空时返回页面入口文件），返回字节与 MIME。
    pub fn page_file(&self, package: &str, rel: &str) -> Option<(Vec<u8>, String)> {
        let rec = self.installed_page(package)?;
        let raw_rel = if rel.trim().is_empty() {
            rec.entry.clone()
        } else {
            rel.to_string()
        };
        let rel = normalize_rel(&raw_rel)?;
        let dir_name = if safe_component(&rec.dir) {
            rec.dir.clone()
        } else {
            package_dir_candidates(&rec.package)
                .into_iter()
                .next()
                .unwrap_or_default()
        };
        if !safe_component(&dir_name) {
            return None;
        }
        let base = self.root.join("packages").join(&dir_name);
        let mut path = base.clone();
        for comp in Path::new(&rel.replace('/', std::path::MAIN_SEPARATOR_STR)).components() {
            if let Component::Normal(part) = comp {
                path.push(part);
            }
        }
        if !path.starts_with(&base) {
            return None;
        }
        let bytes = std::fs::read(&path).ok()?;
        Some((bytes, mime_for(&rel).to_string()))
    }

    /// 调试用：对一段 Chat 形状请求跑 onRequest 并返回动作（不写回任何请求）。
    pub fn run_test(&self, payload: &Value) -> Value {
        let sess = self.new_session();
        let out = match self.on_request(&sess, "chat", payload) {
            ReqOutcome::Changed(v) => json!({ "action": "changed", "payload": v }),
            ReqOutcome::Unchanged => json!({ "action": "unchanged", "payload": payload }),
            ReqOutcome::Rejected { status, message } => {
                json!({ "action": "rejected", "status": status, "message": message })
            }
        };
        self.end_session(&sess);
        out
    }

    /// 安装/更新一个喜鹊社区插件（从 GitHub 拉取包文件到本地）。
    pub async fn install(&self, package: &str) -> Result<InstalledPlugin, String> {
        self.install_from(RAW_BASE, package).await
    }

    async fn install_from(&self, raw_base: &str, package: &str) -> Result<InstalledPlugin, String> {
        let pkg = package.trim();
        if pkg.is_empty()
            || !pkg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '/' | '-' | '_' | '.'))
        {
            return Err("非法插件包名".into());
        }
        let client = http_client()?;
        let mut found: Option<(String, Value)> = None;
        let mut last_err = String::new();
        for cand in package_dir_candidates(pkg) {
            let url = format!("{raw_base}/{cand}/package.json");
            match fetch_text(&client, &url).await {
                Ok(text) => match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
                    Ok(v) if v.is_object() => {
                        let name = v.get("name").and_then(Value::as_str).unwrap_or("");
                        if name_matches_package(pkg, name) {
                            found = Some((cand, v));
                            break;
                        }
                        last_err = format!("目录 {cand} 的包名是 {name}，与 {pkg} 不匹配");
                    }
                    Ok(_) => last_err = format!("{cand}/package.json 不是 JSON 对象"),
                    Err(e) => last_err = format!("{cand}/package.json 解析失败：{e}"),
                },
                Err(e) => last_err = e,
            }
        }
        let Some((dir, pkg_json)) = found else {
            return Err(format!(
                "在 magpie-community/plugins 找不到包目录（{last_err}）"
            ));
        };
        let magpie = pkg_json.get("magpie").cloned().unwrap_or(Value::Null);
        let magpie = if magpie.is_object() {
            magpie
        } else {
            json!({})
        };
        let pick_str = |v: Option<&Value>| -> Option<String> {
            v.and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let files_arr: Vec<String> = pkg_json
            .get("files")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let short = pkg
            .rsplit('/')
            .next()
            .unwrap_or(pkg)
            .to_ascii_lowercase();
        let main_entry = pick_str(pkg_json.get("main"));
        let exports_entry = match pkg_json.get("exports") {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Object(m)) => m.get(".").and_then(|d| match d {
                Value::String(s) => Some(s.clone()),
                Value::Object(o) => pick_str(o.get("import")).or_else(|| pick_str(o.get("default"))),
                _ => None,
            }),
            _ => None,
        };
        let scan_files = |suffixes: &[&str]| -> Option<String> {
            files_arr.iter().find_map(|f| {
                let lf = f.to_ascii_lowercase();
                if suffixes.iter().any(|s| lf.ends_with(s)) {
                    Some(f.clone())
                } else {
                    None
                }
            })
        };
        let explicit_mw =
            pick_str(magpie.get("middleware")).or_else(|| pick_str(magpie.get("gateway")));
        let hooks_def = pick_str(magpie.get("hooks"));
        let agent_def = pick_str(magpie.get("agent"));
        let page_def = magpie.get("page").filter(|v| v.is_object());
        let page_file = page_def
            .and_then(|p| pick_str(p.get("file")))
            .or_else(|| scan_files(&["page/index.html", "index.html"]));

        let (kind, entry_raw): (&str, Option<String>) = if let Some(e) = explicit_mw.clone() {
            ("middleware", Some(e))
        } else if short.starts_with("tools-") {
            (
                "tools",
                main_entry
                    .clone()
                    .or(exports_entry.clone())
                    .or_else(|| scan_files(&["index.mjs", "index.js"])),
            )
        } else if short.starts_with("page-") {
            (
                "page",
                page_file.or_else(|| Some("page/index.html".to_string())),
            )
        } else if short.starts_with("agent-") {
            (
                "agent",
                agent_def.or_else(|| scan_files(&[".agent.js", ".agent.mjs"])),
            )
        } else if short.starts_with("opencode-")
            || short.starts_with("magpie-")
            || exports_entry.is_some()
            || main_entry
                .as_deref()
                .map(|m| m.contains("opencode"))
                .unwrap_or(false)
        {
            (
                "provider",
                exports_entry
                    .clone()
                    .or(main_entry.clone())
                    .or_else(|| scan_files(&["opencode.mjs", "opencode.js", "index.mjs"])),
            )
        } else if let Some(e) = hooks_def.clone() {
            ("middleware", Some(e))
        } else if page_def.is_some() {
            (
                "page",
                page_file.or_else(|| Some("page/index.html".to_string())),
            )
        } else if let Some(e) = agent_def.clone() {
            ("agent", Some(e))
        } else if let Some(m) = main_entry.clone() {
            (
                "middleware",
                Some(m).or_else(|| {
                    scan_files(&[
                        ".middleware.js",
                        ".gateway.js",
                        ".middleware.mjs",
                        ".gateway.mjs",
                        ".hooks.mjs",
                        ".hooks.js",
                    ])
                }),
            )
        } else {
            (
                "middleware",
                scan_files(&[
                    ".middleware.js",
                    ".gateway.js",
                    ".middleware.mjs",
                    ".gateway.mjs",
                    ".hooks.mjs",
                    ".hooks.js",
                ]),
            )
        };
        let Some(entry_raw) = entry_raw else {
            return Err(format!(
                "这个插件没有可识别的入口（package.json 缺 main / magpie.page / magpie.agent / magpie.hooks / magpie.middleware）"
            ));
        };
        let entry = normalize_rel(&entry_raw).ok_or_else(|| "插件入口路径非法".to_string())?;
        let default_options = magpie
            .get("options")
            .filter(|v| v.is_object())
            .cloned()
            .unwrap_or_else(|| json!({}));

        let pkg_text = serde_json::to_string_pretty(&pkg_json).unwrap_or_else(|_| "{}".into());
        let mut files: HashMap<String, Vec<u8>> = HashMap::new();
        files.insert("package.json".to_string(), pkg_text.into_bytes());
        let mut total_bytes: usize = files["package.json"].len();
        let mut fetched: HashSet<String> = HashSet::new();
        fetched.insert("package.json".to_string());

        // 首选：联网拉 GitHub 仓库 tree，把该包目录下运行需要的全部文件一次抓全（页面/接入类必需）。
        let mut done_by_tree = false;
        let mut tree_note: Option<String> = None;
        let tree_allowed = raw_base == RAW_BASE;
        if tree_allowed {
            match fetch_repo_tree(&client).await {
                Ok(tree) => match plan_tree_files(&tree.entries, &dir, total_bytes) {
                    Ok(wanted) => {
                        let results: Vec<(String, Result<Option<Vec<u8>>, String>)> =
                            stream::iter(wanted.into_iter().map(|rel| {
                                let client = client.clone();
                                let url = format!("{raw_base}/{dir}/{rel}");
                                async move {
                                    let res = fetch_bytes(&client, &url).await;
                                    (rel, res)
                                }
                            }))
                            .buffer_unordered(8)
                            .collect()
                            .await;
                        for (rel, res) in results {
                            match res {
                                Ok(Some(bytes)) => {
                                    total_bytes += bytes.len();
                                    if total_bytes > MAX_TREE_BYTES {
                                        return Err("插件文件过多或过大，已中止安装".into());
                                    }
                                    files.insert(rel, bytes);
                                }
                                Ok(None) => {}
                                Err(e) => {
                                    tree_note = Some(format!("tree 下载 {rel}：{e}"));
                                }
                            }
                        }
                        done_by_tree = files.contains_key(&entry);
                        if !done_by_tree {
                            tree_note = Some(format!(
                                "tree 未包含入口 {entry} 或入口下载失败（{}）",
                                tree_note.unwrap_or_else(|| "HTTP 404".to_string())
                            ));
                        }
                    }
                    Err(e) => {
                        tree_note = Some(e);
                    }
                },
                Err(e) => {
                    tree_note = Some(e);
                }
            }
        }

        // 兜底：按入口 + 相对 import / 页面资源引用逐层抓取（离线 mock、tree 不可用时）。
        if !done_by_tree {
            let max_files = if kind == "middleware" { 80 } else { 260 };
            let max_bytes = if kind == "middleware" {
                4 * 1024 * 1024
            } else {
                16 * 1024 * 1024
            };
            let mut queue: VecDeque<String> = VecDeque::new();
            let mut queued: HashSet<String> = HashSet::new();
            queue.push_back(entry.clone());
            queued.insert(entry.clone());
            if kind == "page" {
                // magpie.page.icon 是相对包根的路径（如 page/icon.svg）
                if let Some(icon) = page_def.and_then(|p| pick_str(p.get("icon"))) {
                    if let Some(norm) = normalize_rel(&icon) {
                        if queued.insert(norm.clone()) {
                            queue.push_back(norm);
                        }
                    }
                }
            }
            while let Some(rel) = queue.pop_front() {
                if files.len() >= max_files || total_bytes > max_bytes {
                    return Err("插件文件过多或过大，已中止安装".into());
                }
                if fetched.contains(&rel) {
                    continue;
                }
                let url = format!("{raw_base}/{dir}/{rel}");
                let bytes = match fetch_bytes(&client, &url).await {
                    Ok(Some(b)) => b,
                    Ok(None) => {
                        if rel == entry {
                            return Err(match &tree_note {
                                Some(note) => format!("下载入口 {rel} 失败：HTTP 404（{note}）"),
                                None => format!("下载入口 {rel} 失败：HTTP 404"),
                            });
                        }
                        continue;
                    }
                    Err(e) => {
                        if rel == entry {
                            return Err(match &tree_note {
                                Some(note) => format!("下载入口 {rel} 失败：{e}（{note}）"),
                                None => format!("下载入口 {rel} 失败：{e}"),
                            });
                        }
                        continue;
                    }
                };
                total_bytes += bytes.len();
                fetched.insert(rel.clone());
                if looks_text(&rel) {
                    let text = String::from_utf8_lossy(&bytes);
                    let refs: Vec<String> = if rel.to_ascii_lowercase().ends_with(".html")
                        || rel.to_ascii_lowercase().ends_with(".htm")
                        || rel.to_ascii_lowercase().ends_with(".css")
                    {
                        scan_asset_refs(&text)
                    } else {
                        Vec::new()
                    };
                    for dep in scan_relative_imports(&text)
                        .into_iter()
                        .chain(refs.into_iter().map(|r| format!("./{r}")))
                    {
                        for cand in resolve_dep_candidates(&rel, &dep) {
                            if !fetched.contains(&cand)
                                && queued.insert(cand.clone())
                                && queued.len() < max_files * 3
                            {
                                queue.push_back(cand);
                            }
                        }
                    }
                }
                files.insert(rel, bytes);
            }
            if !files.contains_key(&entry) {
                return Err(match tree_note {
                    Some(note) => format!("下载入口 {entry} 失败（{note}）"),
                    None => format!("下载入口 {entry} 失败"),
                });
            }
        }

        let meta = match kind {
            "page" => {
                let p = page_def.cloned().unwrap_or_else(|| json!({}));
                json!({
                    "page": {
                        "title": p.get("title").cloned().unwrap_or(Value::Null),
                        "titles": p.get("titles").cloned().unwrap_or(Value::Null),
                        "icon": p.get("icon").cloned().unwrap_or(Value::Null),
                        "file": entry,
                    },
                    "permissions": magpie.get("permissions").cloned().unwrap_or_else(|| json!([])),
                })
            }
            "agent" => json!({ "agent": entry, "main": main_entry }),
            "tools" => json!({ "main": entry, "short": plugin_short_name(pkg) }),
            "provider" => json!({ "main": entry, "exports": exports_entry }),
            _ => json!({ "hooks": hooks_def, "main": main_entry, "middleware": explicit_mw }),
        };

        let pkg_root = self.root.join("packages").join(&dir);
        if pkg_root.is_dir() {
            std::fs::remove_dir_all(&pkg_root)
                .map_err(|e| format!("清理旧插件目录失败：{e}"))?;
        }
        for (rel, bytes) in &files {
            let safe_rel = normalize_rel(rel).ok_or_else(|| "插件文件路径非法".to_string())?;
            let mut out_path = pkg_root.clone();
            for comp in Path::new(&safe_rel.replace('/', std::path::MAIN_SEPARATOR_STR)).components() {
                if let Component::Normal(part) = comp {
                    out_path.push(part);
                }
            }
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("创建插件目录失败：{e}"))?;
            }
            std::fs::write(&out_path, bytes).map_err(|e| format!("写入插件文件失败：{e}"))?;
        }

        let mut file_list: Vec<String> = files.keys().cloned().collect();
        file_list.sort();
        let mut st = self.state.lock();
        let existing = st.installed.iter().find(|p| p.package == pkg).cloned();
        let rec = InstalledPlugin {
            package: pkg.to_string(),
            name: pkg_json
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| pkg.to_string()),
            kind: kind.to_string(),
            dir: dir.clone(),
            version: pkg_json
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            description: pkg_json
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            enabled: existing.as_ref().map(|p| p.enabled).unwrap_or(true),
            entry: entry.clone(),
            options: existing
                .as_ref()
                .map(|p| p.options.clone())
                .unwrap_or_else(|| default_options.clone()),
            default_options,
            files: file_list,
            installed_at: now_unix(),
            source: "magpie-community/plugins".to_string(),
            meta,
        };
        if let Some(pos) = st.installed.iter().position(|p| p.package == pkg) {
            st.installed[pos] = rec.clone();
        } else {
            st.installed.push(rec.clone());
        }
        let list = st.installed.clone();
        drop(st);
        self.persist(&list)?;
        self.reset_worker();
        self.set_flag(&list);
        Ok(rec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gw_mw_{tag}_{}_{}",
            std::process::id(),
            crate::state::now_millis()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn cleanup(dir: &Path) {
        for _ in 0..20 {
            if std::fs::remove_dir_all(dir).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bundled_registry_snapshot_parses_with_middleware_entries() {
        let ps = parse_registry(BUNDLED_REGISTRY).expect("bundled registry should parse");
        assert!(ps.len() >= 100, "bundled snapshot too small: {}", ps.len());
        let mw = ps.iter().filter(|p| p.kind == "middleware").count();
        assert!(mw >= 20, "bundled middleware count too small: {mw}");
        assert!(ps.iter().all(|p| p.installable()));
        assert_eq!(ps.iter().filter(|p| p.kind == "provider").count(), 66);
        assert_eq!(ps.iter().filter(|p| p.kind == "tools").count(), 11);
        assert_eq!(ps.iter().filter(|p| p.kind == "page").count(), 22);
        assert_eq!(ps.iter().filter(|p| p.kind == "agent").count(), 33);
        let mm = ps
            .iter()
            .find(|p| p.package == "@magpie-community/middleware-model-map")
            .expect("model-map should be in bundled snapshot");
        assert_eq!(mm.name, "Model Map");
        assert!(mm.installable());
        assert!(!mm.summary_zh.is_empty() || !mm.summary_en.is_empty());
    }

    #[test]
    fn parse_registry_reads_kinds_summaries_and_dirs() {
        let sample = r#"{
          "plugins": [
            {"package":"@magpie-community/middleware-model-map","name":"Model Map","kind":"middleware","community":true,
             "summary":{"en":"Map models","zh":"模型重定向"}},
            {"package":"@magpie-community/gateway-hindsight","name":"Hindsight Memory","kind":"middleware","community":true,
             "summary":{"en":"Memory","zh":"长期记忆"},"providers":["hindsight"]},
            {"package":"@magpie-community/grok","name":"Grok","kind":"","summary":"plain summary"},
            {"package":"@magpie-community/middleware-empty","name":"","kind":"Middleware","icon":"x"}
          ]
        }"#;
        let ps = parse_registry(sample).expect("parse");
        assert_eq!(ps.len(), 4);
        let mm = ps.iter().find(|p| p.package.ends_with("model-map")).unwrap();
        assert_eq!(mm.name, "Model Map");
        assert_eq!(mm.kind, "middleware");
        assert_eq!(mm.summary_zh, "模型重定向");
        assert_eq!(mm.summary_en, "Map models");
        assert_eq!(mm.dir, "middleware-model-map");
        assert!(mm.installable());
        assert!(mm.to_view()["installable"].as_bool().unwrap());
        let hs = ps.iter().find(|p| p.package.ends_with("hindsight")).unwrap();
        assert_eq!(hs.dir, "gateway-hindsight");
        assert_eq!(hs.providers, vec!["hindsight".to_string()]);
        let grok = ps.iter().find(|p| p.package.ends_with("grok")).unwrap();
        assert_eq!(grok.kind, "provider");
        assert_eq!(grok.summary_en, "plain summary");
        assert!(grok.installable());
        let empty = ps.iter().find(|p| p.package.ends_with("middleware-empty")).unwrap();
        assert_eq!(empty.name, "@magpie-community/middleware-empty");
        assert_eq!(empty.kind, "middleware");
        assert_eq!(empty.icon.as_deref(), Some("x"));
        // 排序按名称不区分大小写
        let names: Vec<&str> = ps.iter().map(|p| p.name.as_str()).collect();
        let mut sorted = names.clone();
        sorted.sort_by_key(|s| s.to_lowercase());
        assert_eq!(names, sorted);
        assert!(parse_registry("not json").is_err());
        assert!(parse_registry("{}").is_err());
        let bom = format!("\u{feff}{sample}");
        assert_eq!(parse_registry(&bom).unwrap().len(), 4);
    }

    #[test]
    fn scan_asset_refs_edges() {
        let html = r#"<!doctype html><html><head><link rel="stylesheet" href="style.css"><script src="app.js"></script><a href="https://x.test/y">x</a><img src="_magpie/bridge.js"></head></html>"#;
        assert_eq!(
            scan_asset_refs(html),
            vec!["style.css".to_string(), "app.js".to_string()]
        );
        let css = r#"body{background:url(./img/bg.png)} @import "./a.css";"#;
        let refs = scan_asset_refs(css);
        assert_eq!(refs, vec!["./img/bg.png".to_string()]);
    }

    #[test]
    fn dir_candidates_paths_and_import_scanning_edges() {
        assert_eq!(
            package_dir_candidates("@magpie-community/middleware-model-map"),
            vec!["middleware-model-map".to_string(), "model-map".to_string()]
        );
        assert_eq!(
            package_dir_candidates("@magpie-community/gateway-hindsight"),
            vec!["gateway-hindsight".to_string(), "hindsight".to_string()]
        );
        assert_eq!(
            package_dir_candidates("@magpie-community/hooks-mail-watch"),
            vec!["hooks-mail-watch".to_string(), "mail-watch".to_string()]
        );
        assert_eq!(package_dir_candidates("plain"), vec!["plain".to_string()]);
        assert!(package_dir_candidates("").is_empty());
        assert_eq!(package_dir_candidates("../evil"), vec!["evil".to_string()]);
        assert!(package_dir_candidates("@magpie-community/").is_empty());
        assert!(package_dir_candidates("@magpie-community/..").is_empty());
        // OpenCode 接入类：去 opencode- 前缀与 -auth 后缀，另补 -opencode / -auth 目录
        assert_eq!(
            package_dir_candidates("@magpie-community/opencode-copilot-auth"),
            vec![
                "opencode-copilot-auth".to_string(),
                "copilot".to_string(),
                "copilot-opencode".to_string(),
                "copilot-auth".to_string()
            ]
        );
        assert_eq!(
            package_dir_candidates("@magpie-community/opencode-gemini-acp-auth"),
            vec![
                "opencode-gemini-acp-auth".to_string(),
                "gemini-acp".to_string(),
                "gemini-acp-opencode".to_string(),
                "gemini-acp-auth".to_string()
            ]
        );
        assert_eq!(
            package_dir_candidates("@magpie-community/magpie-magnific-api"),
            vec![
                "magpie-magnific-api".to_string(),
                "magnific-api".to_string()
            ]
        );
        assert_eq!(plugin_short_name("@magpie-community/tools-calc"), "calc");
        assert_eq!(plugin_short_name("@magpie-community/opencode-copilot-auth"), "copilot");
        // 相对依赖补全支持 TypeScript 源码（如 search1api 的 index.mjs 再导出 ./src/index.ts）
        let ts = resolve_dep_candidates("index.mjs", "./src/index");
        assert!(ts.contains(&"src/index.ts".to_string()), "{ts:?}");
        assert!(ts.contains(&"src/index.mjs".to_string()), "{ts:?}");

        assert_eq!(normalize_rel("./a/b.js").as_deref(), Some("a/b.js"));
        assert_eq!(normalize_rel("a\\b.js").as_deref(), Some("a/b.js"));
        assert!(normalize_rel("../x.js").is_none());
        assert!(normalize_rel("/etc/passwd").is_none());
        assert!(normalize_rel("C:foo.js").is_none());
        assert!(normalize_rel(".").is_none());

        let src = r#"
            import { a } from "./lib/a.mjs";
            import "./side.js";
            export { b } from './lib/b.js';
            const c = await import("./c.mjs");
            import fs from "node:fs";
        "#;
        let imps = scan_relative_imports(src);
        assert_eq!(
            imps,
            vec!["./lib/a.mjs", "./side.js", "./lib/b.js", "./c.mjs"]
        );
        assert!(scan_relative_imports("import x from 'pkg/name'").is_empty());

        let cands = resolve_dep_candidates("src/entry.mjs", "./lib/util");
        assert_eq!(cands[0], "src/lib/util.js");
        assert!(cands.contains(&"src/lib/util.mjs".to_string()));
        assert!(cands.contains(&"src/lib/util/index.js".to_string()));
        let exact = resolve_dep_candidates("entry.mjs", "./x.json");
        assert_eq!(exact, vec!["x.json".to_string()]);
        // 同包内向上回溯允许，逃出包根拒绝
        assert_eq!(
            resolve_dep_candidates("a/b/c.js", "../d.js"),
            vec!["a/d.js".to_string()]
        );
        assert!(resolve_dep_candidates("a.js", "../../escape.js").is_empty());
        let _ = parent_dir("a/b/c.js");
        assert_eq!(parent_dir("a/b/c.js"), "a/b");
        assert_eq!(parent_dir("c.js"), "");
        assert!(safe_component("model-map"));
        assert!(!safe_component("../x"));
        assert!(!safe_component(""));
    }

    #[test]
    fn installed_store_toggle_options_uninstall_and_corrupt_stash() {
        let dir = temp_root("store");
        let cfg = dir.join("cfg");
        std::fs::create_dir_all(cfg.join("plugin_market").join("packages").join("model-map"))
            .unwrap();
        let mw = cfg
            .join("plugin_market")
            .join("packages")
            .join("model-map")
            .join("model-map.middleware.js");
        std::fs::write(&mw, "export function onRequest(body){ return body; }\n").unwrap();
        let seed = json!([{
            "package": "@magpie-community/middleware-model-map",
            "name": "@magpie-community/middleware-model-map",
            "kind": "middleware",
            "dir": "model-map",
            "version": "0.1.2",
            "description": "model mapping",
            "enabled": false,
            "entry": "model-map.middleware.js",
            "options": {"mapping": {"fast": "deepseek-chat"}},
            "default_options": {"mapping": {}},
            "files": ["package.json", "model-map.middleware.js"],
            "installed_at": 1,
            "source": "magpie-community/plugins"
        }]);
        std::fs::write(
            cfg.join("plugin_market").join("installed.json"),
            serde_json::to_string_pretty(&seed).unwrap(),
        )
        .unwrap();

        let market = PluginMarket::open_lazy(&cfg);
        assert!(!market.has_enabled());
        let list = market.installed();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].options["mapping"]["fast"], "deepseek-chat");
        assert!(market.status()["enabled_count"].as_u64().unwrap() == 0);

        // 启用/停用
        let rec = market
            .set_enabled("@magpie-community/middleware-model-map", true)
            .unwrap();
        assert!(rec.enabled);
        assert!(market.has_enabled());
        assert_eq!(market.status()["enabled_count"].as_u64(), Some(1));
        // 落盘后再读一致
        let market2 = PluginMarket::open_lazy(&cfg);
        assert!(market2.has_enabled());
        assert!(market2.installed()[0].enabled);
        // 未安装包报错
        assert!(market.set_enabled("nope", true).is_err());
        assert!(market.set_options("nope", json!({})).is_err());
        assert!(market.uninstall("nope").is_err());
        // 选项必须为对象
        assert!(market
            .set_options("@magpie-community/middleware-model-map", json!([1, 2]))
            .is_err());
        let rec = market
            .set_options(
                "@magpie-community/middleware-model-map",
                json!({"mapping": {"fast": "glm-4"}, "keep_upstream_name": true}),
            )
            .unwrap();
        assert_eq!(rec.options["mapping"]["fast"], "glm-4");
        assert_eq!(market.installed()[0].options["keep_upstream_name"], json!(true));

        // 卸载：记录与包目录都清掉
        let removed = market
            .uninstall("@magpie-community/middleware-model-map")
            .unwrap();
        assert_eq!(removed.dir, "model-map");
        assert!(market.installed().is_empty());
        assert!(!market.has_enabled());
        assert!(!cfg
            .join("plugin_market")
            .join("packages")
            .join("model-map")
            .exists());

        // 损坏的 installed.json 会被留证并视为空清单
        std::fs::write(cfg.join("plugin_market").join("installed.json"), b"{broken").unwrap();
        let market3 = PluginMarket::open_lazy(&cfg);
        assert!(market3.installed().is_empty());
        let has_stash = std::fs::read_dir(cfg.join("plugin_market"))
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.starts_with("installed.corrupt.")
            });
        assert!(has_stash, "损坏的 installed.json 应落一份 *.corrupt.* 备份");

        drop(market);
        drop(market2);
        drop(market3);
        cleanup(&dir);
    }

    #[test]
    fn esm_runner_maps_restores_rejects_and_reports_missing_runtime_gently() {
        let dir = temp_root("runner");
        let cfg = dir.join("cfg");
        let pkg_dir = cfg.join("plugin_market").join("packages").join("demo");
        std::fs::create_dir_all(&pkg_dir).unwrap();
        let plugin_js = r#"
export function onRequest(body, ctx) {
  if (body.model === "blocked") { ctx.reject(451, "blocked by demo"); return; }
  if (typeof body.model === "string") { ctx.state.asked = body.model; body.model = "mapped-" + body.model; return body; }
}
export function onResponse(body, ctx) {
  if (ctx.state.asked && typeof body.model === "string") { body.model = ctx.state.asked; return body; }
}
"#;
        std::fs::write(pkg_dir.join("demo.middleware.js"), plugin_js).unwrap();
        let seed = json!([{
            "package": "@magpie-community/middleware-demo",
            "name": "@magpie-community/middleware-demo",
            "kind": "middleware",
            "dir": "demo",
            "version": "1.0.0",
            "description": "demo",
            "enabled": true,
            "entry": "demo.middleware.js",
            "options": {},
            "default_options": {},
            "files": ["demo.middleware.js"],
            "installed_at": 1,
            "source": "magpie-community/plugins"
        }]);
        std::fs::write(
            cfg.join("plugin_market").join("installed.json"),
            serde_json::to_string_pretty(&seed).unwrap(),
        )
        .unwrap();
        let market = PluginMarket::open_lazy(&cfg);
        assert!(market.has_enabled());
        if detect_runtime().is_none() {
            // 没有 node/bun 时：请求透传（fail-open），并把错误记到 last_error
            let payload = json!({"model": "fast", "messages": []});
            assert_eq!(market.on_request("s1", "chat", &payload), ReqOutcome::Unchanged);
            assert!(market.status()["last_error"].is_string());
        } else {
            let payload = json!({"model": "fast", "messages": []});
            let out = market.on_request("s1", "chat", &payload);
            match out {
                ReqOutcome::Changed(v) => assert_eq!(v["model"], "mapped-fast"),
                other => panic!("unexpected onRequest outcome: {other:?}"),
            }
            let resp = json!({"id": "x", "model": "mapped-fast", "choices": []});
            let mapped = market
                .on_response("s1", "chat", 200, &resp)
                .expect("onResponse should rewrite model");
            assert_eq!(mapped["model"], "fast");
            // 同一会话第二次拒绝：ctx.reject 触发 451
            let blocked = json!({"model": "blocked", "messages": []});
            match market.on_request("s2", "chat", &blocked) {
                ReqOutcome::Rejected { status, message } => {
                    assert_eq!(status, 451);
                    assert!(message.contains("blocked by demo"), "{message}");
                }
                other => panic!("unexpected reject outcome: {other:?}"),
            }
            // 未导出 onEvent 的插件保持原事件
            assert_eq!(
                market.on_event("s1", "chat", "delta", &json!({"a": 1})),
                EventOutcome::Keep
            );
            // 调试入口：动作与真实链路一致
            let t = market.run_test(&payload);
            assert_eq!(t["action"], "changed");
            assert_eq!(t["payload"]["model"], "mapped-fast");
            assert_eq!(market.on_request("s1", "chat", &payload), ReqOutcome::Changed(json!({"model": "mapped-fast", "messages": []})));
            market.end_session("s1");
            market.end_session("s2");
        }
        // 停用后热路径直接短路
        market
            .set_enabled("@magpie-community/middleware-demo", false)
            .unwrap();
        assert!(!market.has_enabled());
        assert_eq!(
            market.on_request("s3", "chat", &json!({"model": "fast"})),
            ReqOutcome::Unchanged
        );
        drop(market);
        cleanup(&dir);
    }

    #[test]
    fn install_from_mock_raw_serves_package_entry_and_relative_imports() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;
        use std::sync::atomic::AtomicBool;

        let dir = temp_root("install");
        let cfg = dir.join("cfg");
        let files: HashMap<&'static str, &'static str> = HashMap::from([
            (
                "/raw/demo/package.json",
                r#"{"name":"@magpie-community/middleware-demo","version":"2.1.0","description":"mock demo","type":"module","magpie":{"middleware":"./demo.middleware.js","options":{"flag":true}}}"#,
            ),
            (
                "/raw/demo/demo.middleware.js",
                "import { helper } from \"./lib/helper.mjs\";\nexport function onRequest(body){ body.model = helper(body.model); return body; }\n",
            ),
            (
                "/raw/demo/lib/helper.mjs",
                "import { suffix } from './util';\nexport function helper(m){ return String(m) + suffix; }\n",
            ),
            ("/raw/demo/lib/util.js", "export const suffix = '-imported';\n"),
            (
                "/raw/calc/package.json",
                r#"{"name":"@magpie-community/tools-calc","version":"0.3.0","type":"module","main":"./index.mjs","files":["index.mjs","calc.mjs"]}"#,
            ),
            (
                "/raw/calc/index.mjs",
                "import { add } from './calc.mjs';\nexport const CalcTools = async () => ({ tool: { add: { description: '加法', args: { type: 'object', properties: { a: { type: 'number' }, b: { type: 'number' } }, required: ['a', 'b'] }, async execute(args) { return String(add(args.a, args.b)); } } } });\n",
            ),
            ("/raw/calc/calc.mjs", "export function add(a, b) { return a + b; }\n"),
            (
                "/raw/usage/package.json",
                r#"{"name":"@magpie-community/page-usage","version":"0.1.2","files":["page"],"magpie":{"page":{"title":"Usage glance","titles":{"zh":"用量速览"},"file":"page/index.html","icon":"page/icon.svg"},"permissions":["usage:summary"],"options":{"period":"today"}}}"#,
            ),
            (
                "/raw/usage/page/index.html",
                "<!doctype html><html><head><link rel=\"stylesheet\" href=\"style.css\"><script src=\"app.js\"></script></head><body><h1>Usage</h1></body></html>\n",
            ),
            ("/raw/usage/page/style.css", "body{color:red}\n"),
            ("/raw/usage/page/app.js", "console.log('usage');\n"),
            (
                "/raw/usage/page/icon.svg",
                "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>\n",
            ),
            (
                "/raw/copilot/package.json",
                r#"{"name":"@magpie-community/opencode-copilot-auth","version":"1.0.0","type":"module","main":"./opencode.mjs","exports":{".":"./opencode2.mjs"},"files":["opencode.mjs","opencode2.mjs","index.mjs"]}"#,
            ),
            ("/raw/copilot/opencode.mjs", "export { CopilotAuthPlugin } from './index.mjs';\n"),
            ("/raw/copilot/opencode2.mjs", "export { CopilotAuthPlugin } from './index.mjs';\n"),
            ("/raw/copilot/index.mjs", "export async function CopilotAuthPlugin() { return {}; }\n"),
            (
                "/raw/minimax-design/package.json",
                r#"{"name":"@magpie-community/agent-minimax-design","version":"1.0.0","magpie":{"agent":"./minimax.agent.js"}}"#,
            ),
            (
                "/raw/minimax-design/minimax.agent.js",
                "export const agent = { id: 'minimax', name: 'MiniMax' };\n",
            ),
            (
                "/raw/minimax-design-auth/package.json",
                r#"{"name":"@magpie-community/opencode-minimax-design-auth","version":"1.0.0","type":"module","main":"./opencode.mjs"}"#,
            ),
            ("/raw/minimax-design-auth/opencode.mjs", "export default async function plugin() { return {}; }\n"),
        ]);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = stop.clone();
        let srv = std::thread::spawn(move || {
            listener.set_nonblocking(true).unwrap();
            loop {
                if stop_srv.load(Ordering::Relaxed) {
                    break;
                }
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let mut buf = [0u8; 2048];
                        let mut n = 0usize;
                        for _ in 0..500 {
                            match stream.read(&mut buf) {
                                Ok(0) => break,
                                Ok(k) => {
                                    n = k;
                                    break;
                                }
                                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                    std::thread::sleep(Duration::from_millis(1));
                                }
                                Err(_) => break,
                            }
                        }
                        let req = String::from_utf8_lossy(&buf[..n]).to_string();
                        let path = req
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("/")
                            .split('?')
                            .next()
                            .unwrap_or("/");
                        let (status, body) = match files.get(path) {
                            Some(b) => ("200 OK", b.to_string()),
                            None => ("404 Not Found", "not found".to_string()),
                        };
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        let base = format!("http://127.0.0.1:{port}/raw");
        let market = PluginMarket::open_lazy(&cfg);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let rec = rt
            .block_on(market.install_from(&base, "@magpie-community/middleware-demo"))
            .expect("mock install should succeed");
        assert_eq!(rec.dir, "demo");
        assert_eq!(rec.version, "2.1.0");
        assert_eq!(rec.entry, "demo.middleware.js");
        assert!(rec.enabled);
        assert_eq!(rec.default_options["flag"], json!(true));
        assert_eq!(rec.options["flag"], json!(true));
        assert!(rec.files.iter().any(|f| f == "lib/helper.mjs"), "{:?}", rec.files);
        assert!(rec.files.iter().any(|f| f == "lib/util.js"), "{:?}", rec.files);
        assert!(!rec.files.iter().any(|f| f == "lib/helper.js"));
        let on_disk = cfg
            .join("plugin_market")
            .join("packages")
            .join("demo")
            .join("lib")
            .join("util.js");
        assert!(on_disk.is_file(), "transitive relative import should be saved");
        assert!(market.has_enabled());
        // 找不到包 → 明确报错，不落半截状态
        let err = rt
            .block_on(market.install_from(&base, "@magpie-community/middleware-missing"))
            .expect_err("missing package must error");
        assert!(err.contains("找不到包目录"), "{err}");
        // 工具类：main 入口 + 相对 import，安装后经运行时注册为 MCP 工具并可调用
        let calc = rt
            .block_on(market.install_from(&base, "@magpie-community/tools-calc"))
            .expect("tools install should succeed");
        assert_eq!(calc.kind, "tools");
        assert_eq!(calc.entry, "index.mjs");
        assert!(calc.files.iter().any(|f| f == "calc.mjs"), "{:?}", calc.files);
        // 页面类：magpie.page.file 入口 + HTML/CSS 引用的资源全部抓到
        let page = rt
            .block_on(market.install_from(&base, "@magpie-community/page-usage"))
            .expect("page install should succeed");
        assert_eq!(page.kind, "page");
        assert_eq!(page.entry, "page/index.html");
        assert_eq!(page.meta["page"]["titles"]["zh"], "用量速览");
        for f in ["page/index.html", "page/style.css", "page/app.js", "page/icon.svg"] {
            assert!(page.files.iter().any(|x| x == f), "missing {f}: {:?}", page.files);
        }
        let (html, mime) = market.page_file("@magpie-community/page-usage", "").expect("page entry");
        assert!(mime.starts_with("text/html"), "{mime}");
        assert!(String::from_utf8_lossy(&html).contains("Usage"));
        assert!(market.page_file("@magpie-community/page-usage", "../package.json").is_none());
        let (css, mime) = market
            .page_file("@magpie-community/page-usage", "page/style.css")
            .expect("css asset");
        assert!(mime.starts_with("text/css"), "{mime}");
        assert!(String::from_utf8_lossy(&css).contains("color:red"));
        // 接入类（注册表里是空 kind）：opencode-<core>-auth 剥前缀找目录，exports["."] 作为入口
        let cop = rt
            .block_on(market.install_from(&base, "@magpie-community/opencode-copilot-auth"))
            .expect("provider install should succeed");
        assert_eq!(cop.kind, "provider");
        assert_eq!(cop.dir, "copilot");
        assert_eq!(cop.entry, "opencode2.mjs");
        assert!(cop.files.iter().any(|f| f == "index.mjs"), "{:?}", cop.files);
        // 同名候选先命中别的包（agent-minimax-design）时不误装，按包名匹配继续找真实目录
        let mm = rt
            .block_on(market.install_from(&base, "@magpie-community/opencode-minimax-design-auth"))
            .expect("provider install should pick the matching dir");
        assert_eq!(mm.dir, "minimax-design-auth");
        assert_eq!(mm.kind, "provider");
        // 工具运行时（只有工具插件启用时，has_enabled() 仍为 false 不碰转发链）
        assert!(market.has_enabled()); // 仅 demo 中间件计入转发链，工具插件不触发
        assert!(market.has_enabled_tools());
        if detect_runtime().is_some() {
            let tools = market.mcp_tools();
            let add = tools
                .iter()
                .find(|t| t["name"] == "calc_add")
                .unwrap_or_else(|| panic!("calc_add should be registered: {tools:?}"));
            assert_eq!(add["plugin"], "@magpie-community/tools-calc");
            assert_eq!(add["inputSchema"]["required"][0], "a");
            let out = market.mcp_call("calc_add", &json!({"a": 2, "b": 3.5})).unwrap();
            assert_eq!(out, "5.5");
            let err = market.mcp_call("calc_nope", &json!({})).unwrap_err();
            assert!(err.contains("未找到 MCP 工具"), "{err}");
        }
        drop(rt);
        stop.store(true, Ordering::Relaxed);
        let _ = srv.join();
        drop(market);
        cleanup(&dir);
    }

    // ---------- v0.2.536：依赖解析拒绝目录/scheme / MIME 仅按真实扩展名 ----------

    #[test]
    fn resolve_dep_candidates_rejects_empty_and_scheme_and_mime_requires_real_ext() {
        assert!(resolve_dep_candidates("src/a.js", "").is_empty());
        assert!(resolve_dep_candidates("src/a.js", "  ").is_empty());
        assert!(resolve_dep_candidates("src/a.js", ".").is_empty());
        assert!(resolve_dep_candidates("src/a.js", "./").is_empty());
        assert!(resolve_dep_candidates("src/a.js", "/abs/path.js").is_empty());
        assert!(resolve_dep_candidates("src/a.js", "node:fs").is_empty());
        assert!(resolve_dep_candidates("src/a.js", "https://x.test/a.js").is_empty());
        // 正常相对/裸模块名不受影响。
        assert_eq!(
            resolve_dep_candidates("src/a.js", "./lib/x.json"),
            vec!["src/lib/x.json".to_string()]
        );
        assert_eq!(
            resolve_dep_candidates("src/a.js", "pkg/helper.js"),
            vec!["src/pkg/helper.js".to_string()]
        );

        // 扩展名判定：无点文件名即使叫 json/html 也不命中；真正带后缀的保持不变。
        assert_eq!(mime_for("json"), "application/octet-stream");
        assert_eq!(mime_for("html"), "application/octet-stream");
        assert_eq!(mime_for("CSS"), "application/octet-stream");
        assert_eq!(mime_for("data.JSON"), "application/json; charset=utf-8");
        assert_eq!(mime_for("page/index.HTML"), "text/html; charset=utf-8");
        assert_eq!(mime_for("a/b/style.css"), "text/css; charset=utf-8");
        assert_eq!(mime_for("a/b/noext"), "application/octet-stream");
        assert_eq!(mime_for("a.b/noext"), "application/octet-stream");
        // 前导点文件沿用旧行为（`rsplit('.').next()` 即点后部分）。
        assert_eq!(mime_for(".html"), "text/html; charset=utf-8");
    }

    #[test]
    fn v549_tree_keep_filters_root_tests_and_nested_docs() {
        // 手算：入口与普通源码保留；根/嵌套 tests、docs 目录与测试文件名过滤。
        assert!(tree_keep("src/index.js"));
        assert!(tree_keep("package.json"));
        assert!(!tree_keep("__tests__/util.js"));
        assert!(!tree_keep("src/__tests__/util.js"));
        assert!(!tree_keep("src/docs/guide.js"));
        assert!(!tree_keep("src/tests/case.js"));
        assert!(!tree_keep("src/app.test.js"));
        assert!(!tree_keep("README.md"));
        assert!(!tree_keep("tsconfig.json"));
    }

    // ---------- v0.2.550：tree 解析/限流/截断可诊断 + 清单规划边界 ----------

    #[test]
    fn v550_parse_repo_tree_handles_blobs_error_and_truncated() {
        // 手算：只保留 blob，跳过 tree/commit；缺 size 记 0；BOM 可解析。
        let ok = r#"{"sha":"x","truncated":false,"tree":[
            {"path":"packages/demo/package.json","type":"blob","size":120},
            {"path":"packages/demo/page","type":"tree"},
            {"path":"packages/demo/page/index.html","type":"blob","size":50},
            {"path":"packages/demo/page/no-size.js","type":"blob"},
            {"path":"packages/demo/sub","type":"commit","size":9}
        ]}"#;
        let tree = parse_repo_tree(&format!("\u{feff}{ok}")).expect("valid tree");
        assert_eq!(
            tree.entries,
            vec![
                ("packages/demo/package.json".to_string(), 120),
                ("packages/demo/page/index.html".to_string(), 50),
                ("packages/demo/page/no-size.js".to_string(), 0),
            ]
        );
        // 截断必须判失败（避免只抓到半包还误以为完整）。
        let err = parse_repo_tree(r#"{"truncated":true,"tree":[]}"#).unwrap_err();
        assert!(err.contains("truncated=true"), "{err}");
        // GitHub API 错误对象（限流/不存在）给出 message。
        let err = parse_repo_tree(
            r#"{"message":"API rate limit exceeded for 1.2.3.4","documentation_url":"https://docs.github.com"}"#,
        )
        .unwrap_err();
        assert!(err.contains("API rate limit exceeded"), "{err}");
        // 缺 tree 数组 / 非 JSON。
        let err = parse_repo_tree(r#"{"sha":"x"}"#).unwrap_err();
        assert!(err.contains("缺少 tree 数组"), "{err}");
        let err = parse_repo_tree("<html>bad gateway</html>").unwrap_err();
        assert!(err.contains("不是合法 JSON"), "{err}");
        // truncated 缺省视为 false。
        let tree = parse_repo_tree(r#"{"tree":[{"path":"a","type":"blob","size":1}]}"#).unwrap();
        assert_eq!(tree.entries, vec![("a".to_string(), 1)]);
    }

    #[test]
    fn v550_plan_tree_files_skips_package_json_dedups_and_enforces_limits() {
        // 手算：仅匹配 packages/<dir>/；package.json 不重复下载；过滤测试/文档；
        // 规范化后去重；计划字节含已抓取的 package.json 基线。
        let entries = vec![
            ("packages/demo/package.json".to_string(), 100),
            ("packages/demo/index.js".to_string(), 10),
            ("packages/demo/./index.js".to_string(), 10), // 规范化后与上一条重复
            ("packages/demo/README.md".to_string(), 999),
            ("packages/demo/src/app.test.js".to_string(), 5),
            ("packages/demo/src/util.js".to_string(), 20),
            ("packages/other/index.js".to_string(), 30),
            ("packages/demo2/index.js".to_string(), 30), // 前缀 packages/demo/ 不匹配
        ];
        let wanted = plan_tree_files(&entries, "demo", 0).expect("plan should succeed");
        assert_eq!(wanted, vec!["index.js".to_string(), "src/util.js".to_string()]);

        // 基线字节已超限：即便文件总数很小也要判定超限。
        let err = plan_tree_files(&entries, "demo", MAX_TREE_BYTES).unwrap_err();
        assert!(err.contains("超过 tree 上限"), "{err}");
        // 文件数量超限：wanted.len() == MAX_TREE_FILES + 1。
        let mut many: Vec<(String, u64)> = (0..=MAX_TREE_FILES)
            .map(|i| (format!("packages/many/f{i}.js"), 0))
            .collect();
        let err = plan_tree_files(&many, "many", 0).unwrap_err();
        assert!(err.contains("超过 tree 上限"), "{err}");
        many.truncate(MAX_TREE_FILES);
        let ok = plan_tree_files(&many, "many", 0).expect("exactly MAX_TREE_FILES is allowed");
        assert_eq!(ok.len(), MAX_TREE_FILES);
        // 空清单（全是被过滤文件）明确报错，触发逐层抓取。
        let only_docs = vec![("packages/demo/README.md".to_string(), 1)];
        let err = plan_tree_files(&only_docs, "demo", 0).unwrap_err();
        assert!(err.contains("没有可下载文件"), "{err}");
    }

    #[test]
    fn v552_plugin_short_name_strips_repeated_prefixes() {
        // 手算：按固定顺序循环剥离前缀，再剥一次 `-auth` 后缀；全剥空回落原始短名。
        assert_eq!(plugin_short_name("@scope/tools-tools-calc"), "calc");
        assert_eq!(plugin_short_name("@scope/tools-gateway-x"), "x");
        assert_eq!(plugin_short_name("@scope/gateway-middleware-foo"), "foo");
        assert_eq!(plugin_short_name("@scope/magpie-opencode-copilot-auth"), "copilot");
        assert_eq!(plugin_short_name("@scope/tools-agent-runner"), "runner");
        assert_eq!(plugin_short_name("@scope/tools-gateway-x-auth"), "x");
        // 单层 / 无前缀 / 剥空回落均保持原语义。
        assert_eq!(plugin_short_name("@magpie-community/tools-calc"), "calc");
        assert_eq!(plugin_short_name("@scope/plain"), "plain");
        assert_eq!(plugin_short_name("@scope/tools-"), "tools-");
        assert_eq!(plugin_short_name("  @scope/magpie-agent-  "), "magpie-agent-");
    }

    // 手算：pkg=" @scope/tools-calc " 先 trim → "@scope/tools-calc"，short="tools-calc"。
    #[test]
    fn v556_name_matches_package_trims_pkg_whitespace() {
        assert!(name_matches_package(" @scope/tools-calc ", "@scope/tools-calc"));
        assert!(name_matches_package(" @scope/tools-calc ", "tools-calc"));
        assert!(name_matches_package(" @scope/tools-calc ", ""));
        assert!(name_matches_package(" @scope/tools-calc ", "  @scope/tools-calc  "));
        assert!(name_matches_package(" @scope/tools-calc ", "  tools-calc  "));
        assert!(!name_matches_package(" @scope/tools-calc ", "other"));
        // 未命中时不因 pkg 带空白而误判命中。
        assert!(!name_matches_package(" @scope/tools-calc ", "calc"));
        // 正常输入逐位不变。
        assert!(name_matches_package("@scope/tools-calc", "@scope/tools-calc"));
        assert!(!name_matches_package("@scope/tools-calc", "@scope/other"));
        assert!(!name_matches_package("@scope/tools-calc", "scope/tools-calc"));
    }

    // v0.2.563：normalize_rel 剥前导 UTF-8 BOM，普通路径不变

    #[test]
    fn v563_normalize_rel_strips_leading_utf8_bom() {
        assert_eq!(normalize_rel("\u{feff}./a/b.js").as_deref(), Some("a/b.js"));
        assert_eq!(normalize_rel("\u{feff}a\\b.js").as_deref(), Some("a/b.js"));
        // BOM 只在最前导时剥离（先剥 BOM 再 trim）：前导空白后面的 BOM 不剥离，保留为路径段首字符。
        assert_eq!(normalize_rel("  \u{feff}a/b.js  ").as_deref(), Some("\u{feff}a/b.js"));
        assert_eq!(normalize_rel("a/b.js").as_deref(), Some("a/b.js"));
        assert!(normalize_rel("\u{feff}../x.js").is_none());
        assert!(normalize_rel("\u{feff}").is_none());
    }

    // v0.2.587：tree 字节累加夹取 u64→usize 后饱和，常规值与旧内联写法逐位一致。
    #[test]
    fn v587_plan_add_bytes_clamps_and_saturates() {
        assert_eq!(v587_plan_add_bytes(0, 0), 0);
        assert_eq!(v587_plan_add_bytes(0, 1), 1);
        assert_eq!(v587_plan_add_bytes(100, 10), 110);
        assert_eq!(v587_plan_add_bytes(MAX_TREE_BYTES, 0), MAX_TREE_BYTES);
        // 恰好到达 usize::MAX 不饱和截短。
        assert_eq!(
            v587_plan_add_bytes(usize::MAX - 5, 5),
            usize::MAX
        );
        // 超出 usize::MAX：饱和到上限，回绕不会发生。
        assert_eq!(v587_plan_add_bytes(usize::MAX, 1), usize::MAX);
        assert_eq!(v587_plan_add_bytes(usize::MAX - 1, 2), usize::MAX);
        // u64 超过 usize 可表示范围（64 位平台 usize::MAX == u64::MAX，此处仅取 u64::MAX）。
        assert_eq!(v587_plan_add_bytes(0, u64::MAX), usize::MAX);
        assert_eq!(v587_plan_add_bytes(1, u64::MAX), usize::MAX);
    }

    // v0.2.649：中间件拒绝状态码缺省 400 + clamp(400, 599) as u16 抽成纯函数。
    #[test]
    fn v649_reject_status_u16_matches_inline_and_edges() {
        use super::v649_reject_status_u16;
        // 先复算旧内联公式对照（若干真实入参）。
        for raw in [
            None,
            Some(0u64),
            Some(200),
            Some(399),
            Some(400),
            Some(403),
            Some(599),
            Some(600),
            Some(1000),
            Some(u64::MAX - 1),
            Some(u64::MAX),
        ] {
            let old = raw.unwrap_or(400).clamp(400, 599) as u16;
            assert_eq!(v649_reject_status_u16(raw), old, "{raw:?}");
        }
        // 边界：None 缺省 400；低于 400 抬到 400；高于 599 压到 599；区间内原样。
        assert_eq!(v649_reject_status_u16(None), 400);
        assert_eq!(v649_reject_status_u16(Some(0)), 400);
        assert_eq!(v649_reject_status_u16(Some(399)), 400);
        assert_eq!(v649_reject_status_u16(Some(400)), 400);
        assert_eq!(v649_reject_status_u16(Some(429)), 429);
        assert_eq!(v649_reject_status_u16(Some(599)), 599);
        assert_eq!(v649_reject_status_u16(Some(600)), 599);
        // 极大值 u64::MAX 夹取后为 599，转 u16 不截断。
        assert_eq!(v649_reject_status_u16(Some(u64::MAX)), 599);
        assert_eq!(v649_reject_status_u16(Some(u64::MAX - 1)), 599);
        // JSON 对象里取字段断言数值结果。
        let obj = serde_json::json!({
            "missing": v649_reject_status_u16(None),
            "low": v649_reject_status_u16(Some(399)),
            "mid": v649_reject_status_u16(Some(429)),
            "high": v649_reject_status_u16(Some(600)),
            "max": v649_reject_status_u16(Some(u64::MAX)),
        });
        assert_eq!(obj["missing"].as_u64(), Some(400));
        assert_eq!(obj["low"].as_u64(), Some(400));
        assert_eq!(obj["mid"].as_u64(), Some(429));
        assert_eq!(obj["high"].as_u64(), Some(599));
        assert_eq!(obj["max"].as_u64(), Some(599));
    }
}
