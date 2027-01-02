//! 订阅账号池与 OAuth 反代统一存储（纯 Rust，开启功能才占内存，关闭时零开销）。
//!
//! 覆盖 7 个订阅反代池：
//! - `workbuddy` / `workbuddy_intl`（腾讯 WorkBuddy CN / 海外版）
//! - `trae`（字节 Trae CN / SOLO `llm_utils_chat`）
//! - `codex`（OpenAI ChatGPT / Codex OAuth + Device Code）
//! - `copilot`（GitHub Copilot Device Code / `~/.config/github-copilot/`）
//! - `gemini`（Google Gemini CLI / Antigravity `cloudcode-pa`）
//! - `claude`（Claude Code `~/.claude/.credentials.json` / OAuth Setup Token）
//!
//! ## 内存占用控制
//! - 关闭状态下，`SubStore::state` 保持 `None`，`any_enabled` 为 `false`。
//! - 所有热路径（`relay.rs` 模型分发、`/v1/models` 汇总、后台刷新轮询）先读一次
//!   `AtomicBool::load(Relaxed)`：全关闭时零锁、零文件读取、零堆分配、零后台网络请求。
//!
//! v0.2.597：`set_base_url_override` 的覆盖 URL 归一（去首尾空白、去尾部 `/`、空串回落
//! `None`）抽成纯函数 `v597_sub_base_url_override`，与旧内联逐字节一致。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use futures_util::stream::{self, StreamExt};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::extra_providers::{
    self, CODEARTS_BUILTIN_MODELS, DOUBAO_BUILTIN_MODELS, QODER_BUILTIN_MODELS,
};
use crate::trae_auth::{
    self, build_pkce_challenge, parse_query_params, random_hex, url_encode, DeviceCredential,
    TRAE_IDE_VERSION,
};
use crate::upstream::HttpPool;
use crate::workbuddy::{self, WorkBuddyRegion};

pub const CODEX_CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
pub const CODEX_AUTHORIZE_URL: &str = "https://auth.openai.com/oauth/authorize";
pub const CODEX_TOKEN_URL: &str = "https://auth.openai.com/oauth/token";
pub const CODEX_DEVICE_USERCODE_URL: &str = "https://auth.openai.com/api/accounts/deviceauth/usercode";
pub const CODEX_DEVICE_TOKEN_URL: &str = "https://auth.openai.com/api/accounts/deviceauth/token";
pub const CODEX_BASE_URL: &str = "https://chatgpt.com/backend-api/codex";
pub const CODEX_SCOPES: &str = "openid profile email offline_access api.connectors.read api.connectors.invoke";

pub const COPILOT_CLIENT_ID: &str = "Iv1.b507a08c87ecfe98";
pub const COPILOT_DEVICE_CODE_URL: &str = "https://github.com/login/device/code";
pub const COPILOT_ACCESS_TOKEN_URL: &str = "https://github.com/login/oauth/access_token";
pub const COPILOT_SESSION_URL: &str = "https://api.github.com/copilot_internal/v2/token";
pub const COPILOT_BASE_URL: &str = "https://api.githubcopilot.com";

pub const GOOGLE_AUTHORIZE_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub const GOOGLE_USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v2/userinfo?alt=json";
pub const CODEASSIST_PROD: &str = "https://cloudcode-pa.googleapis.com";
pub const GEMINI_CLIENT_ID: &str = "681255809395-oo8ft2oprdrnp9e3aqf6av3hmdib135j.apps.googleusercontent.com";
pub const GEMINI_CLIENT_SECRET: &str = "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";

pub const CLAUDE_BASE_URL: &str = "https://api.anthropic.com";

/// v0.2.666：OAuth 交换 / 轮询 / 刷新统一浏览器 UA（贴近官方桌面端 Chromium）。
pub(crate) const V666_SUB_BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36";

/// v0.2.666：订阅 OAuth 交换 / Device 轮询 / token 刷新通用浏览器请求头
/// （UA / Accept / Accept-Language / Origin / Referer / Client-Hints）。
pub(crate) fn v666_sub_browser_headers(origin: &str, referer: &str) -> Vec<(&'static str, String)> {
    vec![
        ("user-agent", V666_SUB_BROWSER_UA.to_string()),
        ("accept", "application/json, text/plain, */*".to_string()),
        ("accept-language", "zh-CN,zh;q=0.9,en;q=0.8".to_string()),
        ("origin", origin.to_string()),
        ("referer", referer.to_string()),
        (
            "sec-ch-ua",
            "\"Chromium\";v=\"147\", \"Not.A/Brand\";v=\"24\", \"Google Chrome\";v=\"147\"".to_string(),
        ),
        ("sec-ch-ua-mobile", "?0".to_string()),
        ("sec-ch-ua-platform", "\"Windows\"".to_string()),
    ]
}

pub const ALL_PROVIDERS: [&str; 10] = [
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
];

#[derive(Clone, Debug, Serialize)]
pub struct ProviderMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub prefix: &'static str,
    pub description: &'static str,
    pub supports_browser_oauth: bool,
    pub supports_device_code: bool,
    pub supports_local_import: bool,
    pub models: &'static [&'static str],
}

pub fn provider_meta(id: &str) -> Option<ProviderMeta> {
    Some(match id {
        "workbuddy" => ProviderMeta {
            id: "workbuddy",
            name: "WorkBuddy CN（腾讯 CodeBuddy）",
            prefix: "wb/",
            description: "支持桌面凭证导入、浏览器扫码登录、3 铁律请求头及强 SSE 聚合",
            supports_browser_oauth: true,
            supports_device_code: false,
            supports_local_import: true,
            models: workbuddy::workbuddy_builtin_models(),
        },
        "workbuddy_intl" => ProviderMeta {
            id: "workbuddy_intl",
            name: "WorkBuddy Intl（海外版）",
            prefix: "wb-intl/",
            description: "WorkBuddy 海外节点反代（workbuddy.ai），支持 OAuth 登录与本地导入",
            supports_browser_oauth: true,
            supports_device_code: false,
            supports_local_import: true,
            models: workbuddy::workbuddy_builtin_models(),
        },
        "trae" => ProviderMeta {
            id: "trae",
            name: "Trae CN / SOLO",
            prefix: "trae/",
            description: "支持本地 storage.json tc 信封解密、P-256 DeviceProof 续期、OAuth 登录与 SOLO 对话",
            supports_browser_oauth: true,
            supports_device_code: false,
            supports_local_import: true,
            models: trae_auth::trae_builtin_models(),
        },
        "codex" => ProviderMeta {
            id: "codex",
            name: "ChatGPT / Codex OAuth",
            prefix: "codex/",
            description: "支持 PKCE 浏览器登录、Device Code 设备码与 ~/.codex/auth.json 导入",
            supports_browser_oauth: true,
            supports_device_code: true,
            supports_local_import: true,
            models: &["gpt-5.4", "gpt-5.3-codex", "gpt-5.2-codex", "gpt-5.1-codex-mini", "gpt-5"],
        },
        "copilot" => ProviderMeta {
            id: "copilot",
            name: "GitHub Copilot",
            prefix: "copilot/",
            description: "支持 GitHub Device Code 授权与本地 VS Code / Copilot CLI 凭证导入",
            supports_browser_oauth: false,
            supports_device_code: true,
            supports_local_import: true,
            models: &["claude-sonnet-4", "gpt-4.1", "gpt-5", "gemini-2.5-pro", "o4-mini"],
        },
        "gemini" => ProviderMeta {
            id: "gemini",
            name: "Google Gemini CLI / Antigravity",
            prefix: "gemini/",
            description: "支持 Google OAuth / ~/.gemini/oauth_creds.json 导入与 Code Assist envelope 转发",
            supports_browser_oauth: true,
            supports_device_code: false,
            supports_local_import: true,
            models: &["gemini-2.5-pro", "gemini-2.5-flash", "gemini-3-flash", "claude-sonnet-4-6"],
        },
        "claude" => ProviderMeta {
            id: "claude",
            name: "Claude Code Subscription",
            prefix: "claude/",
            description: "支持导入 ~/.claude/.credentials.json 或 Setup/OAuth Token（sk-ant-oat*）",
            supports_browser_oauth: false,
            supports_device_code: false,
            supports_local_import: true,
            models: &[
                "claude-sonnet-4-6",
                "claude-opus-4-6",
                "claude-haiku-4-5-20251001",
                "claude-sonnet-4-20250514",
            ],
        },
        "qoder" => ProviderMeta {
            id: "qoder",
            name: "Qoder（COSY 加密网关）",
            prefix: "qoder/",
            description: "支持 COSY 19头 RSA+AES 签名、Encode=1 三段置换、PKCE 设备流与 PAT（pt-）",
            supports_browser_oauth: true,
            supports_device_code: true,
            supports_local_import: true,
            models: QODER_BUILTIN_MODELS,
        },
        "codearts" => ProviderMeta {
            id: "codearts",
            name: "华为云码道 CodeArts",
            prefix: "codearts/",
            description: "支持 SDK-HMAC-SHA256、OAuth DPoP ES256 STS 临时票据与并发会话心跳管理",
            supports_browser_oauth: true,
            supports_device_code: false,
            supports_local_import: true,
            models: CODEARTS_BUILTIN_MODELS,
        },
        "doubao" => ProviderMeta {
            id: "doubao",
            name: "豆包 Doubao（Cookie / 签到）",
            prefix: "doubao/",
            description: "支持本地桌面端 sessionid 检测、Cookie 导入、额度查账与每日自动签到",
            supports_browser_oauth: false,
            supports_device_code: false,
            supports_local_import: true,
            models: DOUBAO_BUILTIN_MODELS,
        },
        _ => return None,
    })
}

/// v0.2.547：显式订阅 provider 前缀单表（长前缀在前：`wb-intl/` 必须先于 `wb/` 命中；
/// 两份 provider 入口 `wb-intl/` 与 `antigravity/` 分别映射到 `workbuddy_intl` 与 `gemini`）。
/// 所有条目均为纯 ASCII 小写且以 `/` 结尾；`gw-api/src/relay.rs` 的显式前缀闸门直接复用本表。
pub const EXPLICIT_SUB_PREFIXES: [(&str, &str); 11] = [
    ("wb-intl/", "workbuddy_intl"),
    ("wb/", "workbuddy"),
    ("trae/", "trae"),
    ("codex/", "codex"),
    ("copilot/", "copilot"),
    ("antigravity/", "gemini"),
    ("gemini/", "gemini"),
    ("claude/", "claude"),
    ("qoder/", "qoder"),
    ("codearts/", "codearts"),
    ("doubao/", "doubao"),
];

/// v0.2.597：订阅反代池 `base_url_override` 输入归一（纯函数）。
///
/// 与旧内联 `url.map(|s| s.trim().trim_end_matches('/').to_string()).filter(|s| !s.is_empty())`
/// 逐字节一致：先去首尾空白，再去掉尾部全部 `/`，结果为空串则回落 `None`。
/// `None` 输入原样返回 `None`。
fn v597_sub_base_url_override(url: Option<String>) -> Option<String> {
    url.map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
}

/// v0.2.547：按显式前缀拆分模型名：先去首尾空白，再按 ASCII 大小写不敏感匹配前缀，
/// 返回 `(provider id, 原始大小写的余部)`；余部可为空（如 `trae/` → `("trae", "")`）。
/// 只做 ASCII 小写折叠，切片偏移始终落在纯 ASCII 前缀字节上，不会切开多字节字符。
pub fn split_explicit_sub_prefix(model: &str) -> Option<(&'static str, &str)> {
    let trimmed = model.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    for (pfx, pid) in EXPLICIT_SUB_PREFIXES {
        if lower.starts_with(pfx) {
            return Some((pid, &trimmed[pfx.len()..]));
        }
    }
    None
}

/// v0.2.547：模型是否带显式订阅 provider 前缀（与 `split_explicit_sub_prefix` 同口径：
/// trim + ASCII 大小写不敏感 + 必须含 `/`）。
pub fn has_explicit_sub_provider_prefix(model: &str) -> bool {
    split_explicit_sub_prefix(model).is_some()
}

fn now_epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// v0.2.550：剥掉 Windows 记事本/编辑器可能写在 JSON 文件开头的 UTF-8 BOM。
/// 无 BOM 时原样返回（逐位不变）；仅剥一个前导 BOM。
fn strip_utf8_bom(raw: &str) -> &str {
    raw.strip_prefix('\u{feff}').unwrap_or(raw)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SubAccount {
    pub id: String,
    pub label: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_at: Option<u64>,
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub enterprise_id: Option<String>,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub device: Option<DeviceCredential>,
    #[serde(default)]
    pub proxy: Option<String>,
    #[serde(default)]
    pub base_url_override: Option<String>,
    #[serde(default)]
    pub ok_count: u64,
    #[serde(default)]
    pub fail_count: u64,
    #[serde(default)]
    pub cooldown_until: u64,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// 刷新链已判定为不可恢复（refresh_token 失效/缺失等），后台扫描跳过，需重新登录或重新导入。
    #[serde(default)]
    pub needs_relogin: bool,
    /// 需要重新登录的简短原因，供控制台直接展示。
    #[serde(default)]
    pub relogin_reason: Option<String>,
    /// 连续刷新失败次数；刷新成功即清零。
    #[serde(default)]
    pub refresh_fails: u32,
    /// 上次成功续期（或兑换会话令牌）的时间戳（秒）。
    #[serde(default)]
    pub renewed_at: Option<u64>,
}

impl Default for SubAccount {
    fn default() -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            enabled: true,
            access_token: String::new(),
            refresh_token: None,
            expires_at: None,
            user_id: None,
            account_id: None,
            enterprise_id: None,
            domain: None,
            project_id: None,
            device: None,
            proxy: None,
            base_url_override: None,
            ok_count: 0,
            fail_count: 0,
            cooldown_until: 0,
            last_error: None,
            tags: Vec::new(),
            needs_relogin: false,
            relogin_reason: None,
            refresh_fails: 0,
            renewed_at: None,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SubProviderConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub base_url_override: Option<String>,
    #[serde(default)]
    pub accounts: Vec<SubAccount>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SubStoreFile {
    #[serde(default)]
    pub providers: HashMap<String, SubProviderConfig>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SubAccountView {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub user_id: Option<String>,
    pub project_id: Option<String>,
    pub has_refresh: bool,
    pub expires_at: Option<u64>,
    pub ok_count: u64,
    pub fail_count: u64,
    pub cooldown_until: u64,
    pub last_error: Option<String>,
    pub token_tail: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub needs_relogin: bool,
    pub relogin_reason: Option<String>,
    pub refresh_fails: u32,
    pub renewed_at: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SubProviderView {
    pub id: &'static str,
    pub name: &'static str,
    pub prefix: &'static str,
    pub description: &'static str,
    pub enabled: bool,
    pub account_count: usize,
    pub active_count: usize,
    pub base_url_override: Option<String>,
    pub supports_browser_oauth: bool,
    pub supports_device_code: bool,
    pub supports_local_import: bool,
    /// v0.2.634：该池是否接入官方签到/活动接口（前端按钮与 /api/subs 由后端下发，不再硬编码）。
    pub supports_checkin: bool,
    pub models: Vec<String>,
    pub accounts: Vec<SubAccountView>,
}

#[derive(Clone, Debug, Serialize)]
pub struct LoginFlowStatus {
    pub flow_id: String,
    pub provider: String,
    pub mode: String,
    pub status: String, // "pending" | "done" | "error"
    pub auth_url: Option<String>,
    pub user_code: Option<String>,
    pub verification_uri: Option<String>,
    pub error: Option<String>,
    pub account_label: Option<String>,
}

#[derive(Clone, Debug)]
enum PendingFlowKind {
    WorkBuddy {
        region: WorkBuddyRegion,
        wb_state: String,
    },
    TraeOAuth {
        verifier: String,
        device: DeviceCredential,
        /// v0.2.634：授权 URL 的 login_trace_id；回调带 state/login_trace_id 时必须匹配。
        oauth_state: String,
    },
    CodexPkce {
        verifier: String,
        redirect_uri: String,
        oauth_state: String,
    },
    CodexDevice {
        device_auth_id: String,
        user_code: String,
    },
    CopilotDevice {
        device_code: String,
        host: String,
    },
    GooglePkce {
        verifier: String,
        redirect_uri: String,
        oauth_state: String,
    },
    QoderDevice {
        nonce: String,
        verifier: String,
        machine_id: String,
    },
    CodeartsOAuth {
        verifier: String,
        dpop_key_pem: String,
        port: u16,
        ticket_id: String,
    },
}

#[derive(Clone, Debug)]
struct PendingFlow {
    status: LoginFlowStatus,
    kind: PendingFlowKind,
}

pub struct SubStore {
    path: PathBuf,
    any_enabled: AtomicBool,
    state: RwLock<Option<SubStoreFile>>,
    rr: Mutex<HashMap<String, usize>>,
    flows: Mutex<HashMap<String, PendingFlow>>,
    copilot_sessions: Mutex<HashMap<String, (String, u64, String)>>, // gh_token -> (session_tok, exp, api_base)
    /// 后台续期轮次互斥：上一轮还没跑完（网络慢）时，新 tick 直接跳过，避免重叠把上游打爆。
    refresh_guard: AtomicBool,
    /// v0.2.666：按账号粒度的异步刷新锁，串行化后台续期与请求路径 `ensure_valid_token(force)`，
    /// 避免同一账号被并发刷新导致 refresh_token 轮换互相覆盖。
    refresh_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

/// v0.2.666：账号身份归一（用于同账号合并去重）：
/// - 邮箱（含 `@`，可带 `mailto:` 前缀）：去全部空白 + 小写；
/// - 手机号（仅由数字、空格、`-`、`(`、`)`、`.`、`+` 组成且数字 >= 7 位）：只保留数字（去 `+`/空格/横线/括号）；
/// - 其他文本：去首尾空白、内部连续空白折叠为单个空格并小写。
pub(crate) fn v666_norm_identity(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let compact: String = trimmed
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    if compact.contains('@') {
        if let Some(rest) = compact.strip_prefix("mailto:") {
            return rest.to_string();
        }
        return compact;
    }
    let digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
    let phone_like = trimmed.chars().all(|c| {
        c.is_ascii_digit() || matches!(c, '+' | '-' | '(' | ')' | ' ' | '\t' | '.' | '\u{00a0}')
    });
    if phone_like && digits.len() >= 7 {
        return digits;
    }
    trimmed
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

/// v0.2.634：回环登录结果页 HTML 转义（账号名、错误摘要可能来自上游/用户输入）。
fn escape_html_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// v0.2.653：token 太短（≤ 6 个字符）时只显示 `***`、不暴露任何尾段（纯判定）。
///
/// 与旧内联式 `chars.len() <= 6` 逐位一致：7 个字符起才显示 `...` + 末 4 字符。
fn v653_token_too_short(char_len: usize) -> bool {
    char_len <= 6
}

fn token_tail(tok: &str) -> String {
    let chars: Vec<char> = tok.chars().collect();
    if v653_token_too_short(chars.len()) {
        return "***".into();
    }
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("...{tail}")
}

fn compute_any_enabled(file: &SubStoreFile) -> bool {
    file.providers
        .values()
        .any(|p| p.enabled && p.accounts.iter().any(|a| a.enabled && !a.access_token.is_empty()))
}

impl SubStore {
    /// 懒打开：若 `subscriptions.json` 不存在或全部池均未启用，**不保留任何反代状态在内存中**。
    pub fn open_lazy(cfg_dir: &Path) -> Self {
        let path = cfg_dir.join("subscriptions.json");
        let mut initial_state = None;
        let mut any = false;
        if path.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if let Ok(parsed) = serde_json::from_str::<SubStoreFile>(strip_utf8_bom(&raw)) {
                    any = compute_any_enabled(&parsed);
                    if any {
                        initial_state = Some(parsed);
                    }
                }
            }
        }
        Self {
            path,
            any_enabled: AtomicBool::new(any),
            state: RwLock::new(initial_state),
            rr: Mutex::new(HashMap::new()),
            flows: Mutex::new(HashMap::new()),
            copilot_sessions: Mutex::new(HashMap::new()),
            refresh_guard: AtomicBool::new(false),
            refresh_locks: Mutex::new(HashMap::new()),
        }
    }

    /// v0.2.666：取某账号对应的异步刷新锁（按 provider + id/uid/label/token 归一键）。
    fn account_refresh_lock(&self, provider: &str, acct: &SubAccount) -> Arc<tokio::sync::Mutex<()>> {
        let key = if !acct.id.trim().is_empty() {
            format!("{provider}:id:{}", acct.id.trim())
        } else if let Some(uid) = acct
            .user_id
            .as_deref()
            .map(v666_norm_identity)
            .filter(|s| !s.is_empty())
        {
            format!("{provider}:uid:{uid}")
        } else if !v666_norm_identity(&acct.label).is_empty() {
            format!("{provider}:label:{}", v666_norm_identity(&acct.label))
        } else {
            format!("{provider}:tok:{}", acct.access_token)
        };
        let mut map = self.refresh_locks.lock();
        // 防止长期运行/反复导入产生无限锁条目：只清理当前无人持有的旧锁。
        if map.len() > 4096 {
            map.retain(|_, v| Arc::strong_count(v) > 1);
        }
        map.entry(key)
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 热路径零锁判断：有任何已启用且含有效账号的订阅池吗？
    #[inline]
    pub fn any_enabled(&self) -> bool {
        self.any_enabled.load(Ordering::Relaxed)
    }

    fn load_or_read(&self) -> SubStoreFile {
        if let Some(s) = self.state.read().as_ref() {
            return s.clone();
        }
        if self.path.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&self.path) {
                if let Ok(parsed) = serde_json::from_str::<SubStoreFile>(strip_utf8_bom(&raw)) {
                    return parsed;
                }
            }
        }
        SubStoreFile::default()
    }

    fn save_and_sync(&self, data: SubStoreFile) -> Result<(), String> {
        let any = compute_any_enabled(&data);
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {e}"))?;
        }
        let has_anything = data
            .providers
            .values()
            .any(|p| p.enabled || !p.accounts.is_empty() || p.base_url_override.is_some());
        if has_anything {
            let text = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
            let tmp = self.path.with_extension("json.tmp");
            std::fs::write(&tmp, text).map_err(|e| format!("写入 subscriptions.json.tmp 失败: {e}"))?;
            // Windows 上「rename 到已存在文件」会直接失败 —— 旧写法导致第二次
            // 保存订阅配置永远报错。按 registry::atomic_write 的口径先删再改名。
            match std::fs::rename(&tmp, &self.path) {
                Ok(()) => {}
                Err(_) => {
                    let _ = std::fs::remove_file(&self.path);
                    std::fs::rename(&tmp, &self.path)
                        .map_err(|e| format!("提交 subscriptions.json 失败: {e}"))?;
                }
            }
        } else if self.path.exists() {
            let _ = std::fs::remove_file(&self.path);
        }
        self.any_enabled.store(any, Ordering::Release);
        let mut guard = self.state.write();
        // 关闭时主动释放内存状态（"开启功能才占内存，不开不占"）
        *guard = if any { Some(data) } else { None };
        Ok(())
    }

    pub fn list_views(&self) -> Vec<SubProviderView> {
        let data = self.load_or_read();
        let now = now_epoch_secs();
        ALL_PROVIDERS
            .iter()
            .filter_map(|&id| provider_meta(id))
            .map(|meta| {
                let pcfg = data.providers.get(meta.id);
                let enabled = pcfg.map(|p| p.enabled).unwrap_or(false);
                let base_url_override = pcfg.and_then(|p| p.base_url_override.clone());
                let accs = pcfg.map(|p| p.accounts.as_slice()).unwrap_or(&[]);
                let active_count = accs
                    .iter()
                    .filter(|a| a.enabled && a.cooldown_until <= now && !a.access_token.is_empty())
                    .count();
                let accounts = accs
                    .iter()
                    .map(|a| SubAccountView {
                        id: a.id.clone(),
                        label: a.label.clone(),
                        enabled: a.enabled,
                        user_id: a.user_id.clone(),
                        project_id: a.project_id.clone(),
                        has_refresh: a.refresh_token.as_ref().is_some_and(|s| !s.is_empty()),
                        expires_at: a.expires_at,
                        ok_count: a.ok_count,
                        fail_count: a.fail_count,
                        cooldown_until: a.cooldown_until,
                        last_error: a.last_error.clone(),
                        token_tail: token_tail(&a.access_token),
                        tags: a.tags.clone(),
                        needs_relogin: a.needs_relogin,
                        relogin_reason: a.relogin_reason.clone(),
                        refresh_fails: a.refresh_fails,
                        renewed_at: a.renewed_at,
                    })
                    .collect();
                SubProviderView {
                    id: meta.id,
                    name: meta.name,
                    prefix: meta.prefix,
                    description: meta.description,
                    enabled,
                    account_count: accs.len(),
                    active_count,
                    base_url_override,
                    supports_browser_oauth: meta.supports_browser_oauth,
                    supports_device_code: meta.supports_device_code,
                    supports_local_import: meta.supports_local_import,
                    supports_checkin: crate::sub_checkin::plugin_for(meta.id).is_some(),
                    models: meta.models.iter().map(|s| format!("{}{s}", meta.prefix)).collect(),
                    accounts,
                }
            })
            .collect()
    }

    pub fn toggle_provider(&self, provider: &str, enabled: bool) -> Result<(), String> {
        if provider_meta(provider).is_none() {
            return Err(format!("未知订阅反代池: {provider}"));
        }
        let mut data = self.load_or_read();
        data.providers.entry(provider.to_string()).or_default().enabled = enabled;
        self.save_and_sync(data)
    }

    pub fn set_base_url_override(&self, provider: &str, url: Option<String>) -> Result<(), String> {
        if provider_meta(provider).is_none() {
            return Err(format!("未知订阅反代池: {provider}"));
        }
        let mut data = self.load_or_read();
        data.providers
            .entry(provider.to_string())
            .or_default()
            .base_url_override = v597_sub_base_url_override(url);
        self.save_and_sync(data)
    }

    /// 把单条账号并入 `data`：补 id、按需开池、按 `id || 归一 user_id || 归一 label` 合并、继承计数。
    ///
    /// 抽成静态方法，是为了让 `upsert_account`（单条、每条落一次盘）和
    /// `upsert_many`（批量、整份落一次盘）**走完全相同的合并语义**。
    /// 两处各写一遍合并逻辑必然会漂移——例如一边补了 `cooldown_until` 的继承、
    /// 另一边忘了，就会出现「单条编辑保留冷却、批量导入清掉冷却」这种极难复现的差异。
    fn apply_upsert(data: &mut SubStoreFile, provider: &str, mut acct: SubAccount, auto_enable: bool) -> SubAccount {
        if acct.id.trim().is_empty() {
            acct.id = format!("{provider}_{}", random_hex(10));
        }
        let entry = data.providers.entry(provider.to_string()).or_default();
        if auto_enable {
            entry.enabled = true;
        }
        // v0.2.673：0 是无效过期时间（会让账号一登录就落入临期窗口），归一为 None 后走旧值/回落逻辑。
        acct.expires_at = v673_sanitize_expires_at(acct.expires_at);
        let new_uid = acct
            .user_id
            .as_deref()
            .map(v666_norm_identity)
            .filter(|s| !s.is_empty());
        let new_label = v666_norm_identity(&acct.label);
        let match_idx = entry.accounts.iter().position(|a| {
            if a.id == acct.id {
                return true;
            }
            let old_uid = a
                .user_id
                .as_deref()
                .map(v666_norm_identity)
                .filter(|s| !s.is_empty());
            // v0.2.666：双方都有 user_id 时只在归一后相等时合并；不相等绝不按 label 合并
            // （保持 v0.2.634 语义：两个 Google OAuth 同名 label 但 user_id 不同不能互相覆盖）。
            if old_uid.is_some() && new_uid.is_some() {
                return old_uid == new_uid;
            }
            // 至少一方无 user_id：按归一 label（邮箱/手机号/大小写/空白）去重。
            !new_label.is_empty() && new_label == v666_norm_identity(&a.label)
        });
        if let Some(idx) = match_idx {
            let existing = &mut entry.accounts[idx];
            // v0.2.634：重新登录/导入覆盖凭据时保留用户管理态（标签、代理、自定义 base 与计数）；
            // 新值非默认时以新值为准（如重置冷却/错误）。
            acct.id = existing.id.clone();
            acct.ok_count = existing.ok_count;
            acct.fail_count = existing.fail_count;
            // v0.2.670：新值未携带 refresh_token 或身份元数据（None/空白）时保留旧值，
            // 避免重新登录/局部导入（如上游未轮换 refresh_token、回调缺 account_id/device）
            // 把已有可用凭据与设备/项目信息抹掉；新值非空时仍以新值为准。
            let blank_opt = |o: &Option<String>| o.as_deref().map_or(true, |s| s.trim().is_empty());
            // v0.2.676：新值 access_token 缺失/空白时保留旧的有效 access_token，
            // 避免局部导入或空字段写回把可用凭据抹成空串（与 refresh_token 同口径）。
            if acct.access_token.trim().is_empty() && !existing.access_token.trim().is_empty() {
                acct.access_token = existing.access_token.clone();
            }
            if blank_opt(&acct.refresh_token) {
                acct.refresh_token = existing.refresh_token.clone();
            }
            if blank_opt(&acct.account_id) {
                acct.account_id = existing.account_id.clone();
            }
            if blank_opt(&acct.enterprise_id) {
                acct.enterprise_id = existing.enterprise_id.clone();
            }
            if blank_opt(&acct.domain) {
                acct.domain = existing.domain.clone();
            }
            if blank_opt(&acct.project_id) {
                acct.project_id = existing.project_id.clone();
            }
            // v0.2.671：新值未携带 device 或仅携带关键字段缺失的残缺 DeviceCredential 时保留旧设备，
            // 避免局部导入/回调把已有可用设备覆盖成无法签名的空壳（Trae 刷新依赖完整 DeviceCredential）。
            if acct
                .device
                .as_ref()
                .is_none_or(trae_auth::v666_device_credential_missing)
                && existing.device.is_some()
            {
                acct.device = existing.device.clone();
            }
            if acct.tags.is_empty() {
                acct.tags = existing.tags.clone();
            }
            if acct.proxy.is_none() {
                acct.proxy = existing.proxy.clone();
            }
            if acct.base_url_override.is_none() {
                acct.base_url_override = existing.base_url_override.clone();
            }
            // v0.2.667：新值未携带 user_id（None/空白）时保留旧 user_id，
            // 避免合并后身份丢失，导致后续同 label 但不同 user_id 的账号被误合并。
            if acct
                .user_id
                .as_deref()
                .map(v666_norm_identity)
                .filter(|s| !s.is_empty())
                .is_none()
            {
                acct.user_id = existing.user_id.clone();
            }
            // v0.2.666：同账号合并规则 ——
            // - `renewed_at` 非默认（Some）代表「登录成功 / 刷新成功」写回，允许以新状态清掉旧错误与重登标记；
            // - 否则 needs_relogin / relogin_reason / last_error / renewed_at / expires_at 仅在新值
            //   非默认时覆盖，避免重复导入或局部更新把已有续期时间、过期时间、错误/重登标记抹掉。
            if acct.renewed_at.is_none() {
                if !acct.needs_relogin {
                    acct.needs_relogin = existing.needs_relogin;
                }
                if acct.relogin_reason.is_none() {
                    acct.relogin_reason = existing.relogin_reason.clone();
                }
                if acct.last_error.is_none() {
                    acct.last_error = existing.last_error.clone();
                }
                if acct.refresh_fails == 0 {
                    acct.refresh_fails = existing.refresh_fails;
                }
                // v0.2.668：新值未携带冷却（默认 0）时保留旧冷却，避免重复导入/局部更新
                // 把请求失败写入的冷却时间抹掉（与 apply_upsert 文档的「继承 cooldown_until」一致）。
                if acct.cooldown_until == 0 {
                    acct.cooldown_until = existing.cooldown_until;
                }
                if acct.expires_at.is_none() {
                    acct.expires_at = existing.expires_at;
                }
                acct.renewed_at = existing.renewed_at;
            }
            *existing = acct.clone();
        } else {
            entry.accounts.push(acct.clone());
        }
        acct
    }

    pub fn upsert_account(&self, provider: &str, acct: SubAccount, auto_enable: bool) -> Result<SubAccount, String> {
        if provider_meta(provider).is_none() {
            return Err(format!("未知订阅反代池: {provider}"));
        }
        let mut data = self.load_or_read();
        let saved = Self::apply_upsert(&mut data, provider, acct, auto_enable);
        self.save_and_sync(data)?;
        Ok(saved)
    }

    /// 批量写入账号：整份文件**只克隆一次、只序列化一次、只写盘一次**。
    ///
    /// 原来的 `import_batch` 是「对每个账号调一次 `upsert_account`」，而
    /// `upsert_account` 每次都 `load_or_read()` + `save_and_sync()`——
    /// 也就是导入 N 个账号要做 N 次全文件 `to_string_pretty` + N 次写 tmp +
    /// N 次 rename + N 次 state 重置。导入一份几十个账号的配置时，控制台会明显
    /// 卡住，且磁盘上会留下 N 个中间态（中途失败就是「导了一半」）。
    /// 这里一次性合并完再落盘，要么全成功、要么磁盘上什么都没变。
    ///
    /// 未知 provider / 空 `access_token` 由调用方先过滤；这里再挡一次
    /// provider 校验，防止以后有别的调用方绕过过滤写出脏数据。
    fn upsert_many(&self, pairs: Vec<(String, SubAccount, bool)>) -> Result<usize, String> {
        let mut data = self.load_or_read();
        let mut count = 0usize;
        for (pid, acct, auto_enable) in pairs {
            if provider_meta(&pid).is_none() {
                continue;
            }
            Self::apply_upsert(&mut data, &pid, acct, auto_enable);
            count += 1;
        }
        if count == 0 {
            // 一条都没进来：不要写盘。否则会把「本来没有 subscriptions.json」
            // 变成「写了一个空文件」，`has_anything` 的清理分支也就白写了。
            return Ok(0);
        }
        self.save_and_sync(data)?;
        Ok(count)
    }

    pub fn delete_account(&self, provider: &str, id: &str) -> Result<bool, String> {
        let mut data = self.load_or_read();
        let Some(entry) = data.providers.get_mut(provider) else {
            return Ok(false);
        };
        let before = entry.accounts.len();
        entry.accounts.retain(|a| a.id != id);
        let removed = entry.accounts.len() != before;
        if removed {
            self.save_and_sync(data)?;
        }
        Ok(removed)
    }

    pub fn toggle_account(&self, provider: &str, id: &str, enabled: bool) -> Result<bool, String> {
        let mut data = self.load_or_read();
        let Some(entry) = data.providers.get_mut(provider) else {
            return Ok(false);
        };
        let Some(acc) = entry.accounts.iter_mut().find(|a| a.id == id) else {
            return Ok(false);
        };
        acc.enabled = enabled;
        self.save_and_sync(data)?;
        Ok(true)
    }

    pub fn set_account_tags(&self, provider: &str, id: &str, tags: Vec<String>) -> Result<bool, String> {
        let mut data = self.load_or_read();
        let Some(entry) = data.providers.get_mut(provider) else {
            return Ok(false);
        };
        let Some(acc) = entry.accounts.iter_mut().find(|a| a.id == id) else {
            return Ok(false);
        };
        acc.tags = tags
            .into_iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        self.save_and_sync(data)?;
        Ok(true)
    }

    pub fn export_snapshot(&self) -> SubStoreFile {
        self.load_or_read()
    }

    pub fn import_batch(&self, incoming: SubStoreFile, auto_enable: bool) -> Result<usize, String> {
        // 先过滤、收集，再一次性写盘（见 `upsert_many` 的 doc：
        // 逐条 upsert 会做 N 次整份序列化 + N 次写盘）。
        let mut pairs: Vec<(String, SubAccount, bool)> = Vec::new();
        for (pid, pcfg) in incoming.providers {
            if provider_meta(&pid).is_none() {
                continue;
            }
            let enable = auto_enable || pcfg.enabled;
            for acc in pcfg.accounts {
                if acc.access_token.trim().is_empty() {
                    continue;
                }
                pairs.push((pid.clone(), acc, enable));
            }
        }
        self.upsert_many(pairs)
    }

    pub fn record_outcome(&self, provider: &str, id: &str, ok: bool, err: Option<String>) {
        if !self.any_enabled() {
            return;
        }
        let mut guard = self.state.write();
        let Some(data) = guard.as_mut() else {
            return;
        };
        let Some(entry) = data.providers.get_mut(provider) else {
            return;
        };
        let Some(acc) = entry.accounts.iter_mut().find(|a| a.id == id) else {
            return;
        };
        if ok {
            acc.ok_count = acc.ok_count.saturating_add(1);
            acc.cooldown_until = 0;
            acc.last_error = None;
        } else {
            acc.fail_count = acc.fail_count.saturating_add(1);
            acc.cooldown_until = now_epoch_secs().saturating_add(45);
            acc.last_error = err;
        }
        if let Ok(text) = serde_json::to_string_pretty(data) {
            let _ = crate::registry::atomic_write(&self.path, text.as_bytes());
        }
    }

    /// 如果 `any_enabled() == true`，列出所有已启用池的模型 ID（供 `/v1/models` 合并暴露）。
    pub fn exposed_models(&self) -> Vec<(String, &'static str)> {
        if !self.any_enabled() {
            return Vec::new();
        }
        let guard = self.state.read();
        let Some(data) = guard.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for &pid in &ALL_PROVIDERS {
            let Some(p) = data.providers.get(pid) else {
                continue;
            };
            if !p.enabled || !p.accounts.iter().any(|a| a.enabled && !a.access_token.is_empty()) {
                continue;
            }
            let Some(meta) = provider_meta(pid) else {
                continue;
            };
            for &m in meta.models {
                out.push((format!("{}{m}", meta.prefix), meta.id));
                out.push((m.to_string(), meta.id));
            }
        }
        out
    }

    /// 匹配请求模型是否命中某个已启用且有可用账号的订阅反代池。
    ///
    /// v0.2.547：显式前缀表抽为模块级 `EXPLICIT_SUB_PREFIXES` + `split_explicit_sub_prefix`，
    /// gw-api `relay::has_explicit_sub_provider_prefix` 直接复用 `has_explicit_sub_provider_prefix`，
    /// 避免两处前缀集合各自漂移。
    pub fn resolve_provider_for_model(&self, model: &str) -> Option<(&'static str, String)> {
        if !self.any_enabled() {
            return None;
        }
        let guard = self.state.read();
        let data = guard.as_ref()?;
        let trimmed = model.trim();

        // 1. 显式前缀优先（wb-intl/, wb/, trae/, codex/, copilot/, antigravity/, gemini/,
        //    claude/, qoder/, codearts/, doubao/）——统一走 EXPLICIT_SUB_PREFIXES 单表，
        //    与 gw-api relay::has_explicit_sub_provider_prefix 保持同源同集合。
        if let Some((pid, rest)) = split_explicit_sub_prefix(trimmed) {
            let p = data.providers.get(pid)?;
            if p.enabled && p.accounts.iter().any(|a| a.enabled && !a.access_token.is_empty()) {
                return Some((pid, rest.to_string()));
            }
            return None;
        }

        // 2. 仅在对应订阅池已启用且有活跃账号时匹配无前缀模型名
        for &pid in &ALL_PROVIDERS {
            let Some(p) = data.providers.get(pid) else {
                continue;
            };
            if !p.enabled || !p.accounts.iter().any(|a| a.enabled && !a.access_token.is_empty()) {
                continue;
            }
            let Some(meta) = provider_meta(pid) else {
                continue;
            };
            if meta.models.iter().any(|m| m.eq_ignore_ascii_case(trimmed)) {
                return Some((meta.id, trimmed.to_string()));
            }
        }
        None
    }

    pub fn pick_account(&self, provider: &str) -> Option<(SubAccount, Option<String>)> {
        if !self.any_enabled() {
            return None;
        }
        let guard = self.state.read();
        let data = guard.as_ref()?;
        let p = data.providers.get(provider)?;
        if !p.enabled {
            return None;
        }
        let now = now_epoch_secs();
        let eligible: Vec<&SubAccount> = p
            .accounts
            .iter()
            .filter(|a| a.enabled && !a.access_token.is_empty() && a.cooldown_until <= now)
            .collect();
        let pool = if eligible.is_empty() {
            p.accounts
                .iter()
                .filter(|a| a.enabled && !a.access_token.is_empty())
                .collect::<Vec<_>>()
        } else {
            eligible
        };
        if pool.is_empty() {
            return None;
        }
        let mut rr = self.rr.lock();
        let idx = rr.entry(provider.to_string()).or_insert(0);
        let picked = pool[*idx % pool.len()].clone();
        *idx = idx.wrapping_add(1);
        Some((picked, p.base_url_override.clone()))
    }

    /// 1 键扫描导入本机已安装的 IDE / CLI 登录凭证。
    pub fn import_local(&self, provider: &str) -> Result<Vec<SubAccount>, String> {
        let mut imported = Vec::new();
        match provider {
            "workbuddy" | "workbuddy_intl" => {
                let auth = workbuddy::import_local_workbuddy()?;
                let acct = self.upsert_account(
                    provider,
                    SubAccount {
                        id: String::new(),
                        label: auth.label,
                        enabled: true,
                        access_token: auth.access_token,
                        refresh_token: auth.refresh_token,
                        expires_at: None,
                        user_id: auth.user_id,
                        account_id: None,
                        enterprise_id: auth.enterprise_id,
                        domain: auth.domain,
                        project_id: None,
                        device: None,
                        proxy: None,
                        base_url_override: None,
                        ok_count: 0,
                        fail_count: 0,
                        cooldown_until: 0,
                        last_error: None, tags: Vec::new(),
                        needs_relogin: false,
                        relogin_reason: None,
                        refresh_fails: 0,
                        renewed_at: None,
                    },
                    true,
                )?;
                imported.push(acct);
            }
            "trae" => {
                let sessions = trae_auth::scan_local_trae_sessions()?;
                for s in sessions {
                    let acct = self.upsert_account(
                        "trae",
                        SubAccount {
                            id: String::new(),
                            label: s.label,
                            enabled: true,
                            access_token: s.access_token,
                            refresh_token: s.refresh_token,
                            expires_at: None,
                            user_id: s.user_id,
                            account_id: None,
                            enterprise_id: None,
                            domain: None,
                            project_id: None,
                            device: Some(s.device),
                            proxy: None,
                            base_url_override: None,
                            ok_count: 0,
                            fail_count: 0,
                            cooldown_until: 0,
                            last_error: None, tags: Vec::new(),
                            needs_relogin: false,
                            relogin_reason: None,
                            refresh_fails: 0,
                            renewed_at: None,
                        },
                        true,
                    )?;
                    imported.push(acct);
                }
            }
            "codex" => {
                let home = dirs::home_dir().ok_or("无法解析用户主目录")?;
                let p = std::env::var("CODEX_HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| home.join(".codex"))
                    .join("auth.json");
                let raw = std::fs::read_to_string(&p)
                    .map_err(|_| format!("未找到本机 Codex 凭证 ({})", p.display()))?;
                let v: Value = serde_json::from_str(strip_utf8_bom(&raw)).map_err(|e| format!("解析 auth.json 失败: {e}"))?;
                let at = v
                    .pointer("/tokens/access_token")
                    .or_else(|| v.get("OPENAI_API_KEY"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or("Codex auth.json 中无 access_token")?
                    .to_string();
                let rt = v.pointer("/tokens/refresh_token").and_then(Value::as_str).map(str::to_string);
                let aid = v.pointer("/tokens/account_id").and_then(Value::as_str).map(str::to_string);
                let label = aid
                    .clone()
                    .map(|a| format!("Codex ({a})"))
                    .unwrap_or_else(|| "Codex Local".into());
                let acct = self.upsert_account(
                    "codex",
                    SubAccount {
                        id: String::new(),
                        label,
                        enabled: true,
                        access_token: at,
                        refresh_token: rt,
                        expires_at: None,
                        user_id: None,
                        account_id: aid,
                        enterprise_id: None,
                        domain: None,
                        project_id: None,
                        device: None,
                        proxy: None,
                        base_url_override: None,
                        ok_count: 0,
                        fail_count: 0,
                        cooldown_until: 0,
                        last_error: None, tags: Vec::new(),
                        needs_relogin: false,
                        relogin_reason: None,
                        refresh_fails: 0,
                        renewed_at: None,
                    },
                    true,
                )?;
                imported.push(acct);
            }
            "copilot" => {
                let mut candidates = Vec::new();
                if let Some(cfg) = dirs::config_dir() {
                    candidates.push(cfg.join("github-copilot").join("apps.json"));
                    candidates.push(cfg.join("github-copilot").join("hosts.json"));
                }
                if let Some(home) = dirs::home_dir() {
                    candidates.push(home.join(".config").join("github-copilot").join("apps.json"));
                    candidates.push(home.join(".config").join("github-copilot").join("hosts.json"));
                }
                for p in candidates {
                    if !p.is_file() {
                        continue;
                    }
                    let Ok(raw) = std::fs::read_to_string(&p) else {
                        continue;
                    };
                    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(strip_utf8_bom(&raw)) else {
                        continue;
                    };
                    for (host_key, item) in map {
                        let Some(tok) = item.get("oauth_token").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
                            continue;
                        };
                        let user = item
                            .get("user")
                            .and_then(Value::as_str)
                            .unwrap_or("Copilot User")
                            .to_string();
                        let host = host_key.split(':').next().unwrap_or("github.com").to_string();
                        let acct = self.upsert_account(
                            "copilot",
                            SubAccount {
                                id: String::new(),
                                label: user.clone(),
                                enabled: true,
                                access_token: tok.to_string(),
                                refresh_token: None,
                                expires_at: None,
                                user_id: Some(user),
                                account_id: None,
                                enterprise_id: None,
                                domain: (host != "github.com").then_some(host),
                                project_id: None,
                                device: None,
                                proxy: None,
                                base_url_override: None,
                                ok_count: 0,
                                fail_count: 0,
                                cooldown_until: 0,
                                last_error: None, tags: Vec::new(),
                                needs_relogin: false,
                                relogin_reason: None,
                                refresh_fails: 0,
                                renewed_at: None,
                            },
                            true,
                        )?;
                        imported.push(acct);
                    }
                }
                if imported.is_empty() {
                    return Err("本机未找到 ~/.config/github-copilot/{apps,hosts}.json 凭证".into());
                }
            }
            "gemini" => {
                let home = dirs::home_dir().ok_or("无法解析用户主目录")?;
                let p = home.join(".gemini").join("oauth_creds.json");
                let raw = std::fs::read_to_string(&p)
                    .map_err(|_| format!("未找到本机 Gemini CLI 凭证 ({})", p.display()))?;
                let v: Value = serde_json::from_str(strip_utf8_bom(&raw)).map_err(|e| format!("解析 oauth_creds.json 失败: {e}"))?;
                let at = v
                    .get("access_token")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or("oauth_creds.json 中无 access_token")?
                    .to_string();
                let rt = v.get("refresh_token").and_then(Value::as_str).map(str::to_string);
                let acct = self.upsert_account(
                    "gemini",
                    SubAccount {
                        id: String::new(),
                        label: "Gemini CLI Local".into(),
                        enabled: true,
                        access_token: at,
                        refresh_token: rt,
                        expires_at: v.get("expiry_date").and_then(Value::as_u64).map(|ms| ms / 1000),
                        user_id: None,
                        account_id: None,
                        enterprise_id: None,
                        domain: None,
                        project_id: v.get("project_id").and_then(Value::as_str).map(str::to_string),
                        device: None,
                        proxy: None,
                        base_url_override: None,
                        ok_count: 0,
                        fail_count: 0,
                        cooldown_until: 0,
                        last_error: None, tags: Vec::new(),
                        needs_relogin: false,
                        relogin_reason: None,
                        refresh_fails: 0,
                        renewed_at: None,
                    },
                    true,
                )?;
                imported.push(acct);
            }
            "claude" => {
                let home = dirs::home_dir().ok_or("无法解析用户主目录")?;
                let p = home.join(".claude").join(".credentials.json");
                let raw = std::fs::read_to_string(&p)
                    .map_err(|_| format!("未找到本机 Claude Code 凭证 ({})", p.display()))?;
                let v: Value = serde_json::from_str(strip_utf8_bom(&raw)).map_err(|e| format!("解析 .credentials.json 失败: {e}"))?;
                let oauth = v.get("claudeAiOauth").unwrap_or(&v);
                let at = oauth
                    .get("accessToken")
                    .or_else(|| oauth.get("access_token"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or("Claude .credentials.json 中无 accessToken")?
                    .to_string();
                let rt = oauth
                    .get("refreshToken")
                    .or_else(|| oauth.get("refresh_token"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let exp = oauth.get("expiresAt").and_then(Value::as_u64).map(|ms| ms / 1000);
                let acct = self.upsert_account(
                    "claude",
                    SubAccount {
                        id: String::new(),
                        label: "Claude Code Local".into(),
                        enabled: true,
                        access_token: at,
                        refresh_token: rt,
                        expires_at: exp,
                        user_id: None,
                        account_id: None,
                        enterprise_id: None,
                        domain: None,
                        project_id: None,
                        device: None,
                        proxy: None,
                        base_url_override: None,
                        ok_count: 0,
                        fail_count: 0,
                        cooldown_until: 0,
                        last_error: None, tags: Vec::new(),
                        needs_relogin: false,
                        relogin_reason: None,
                        refresh_fails: 0,
                        renewed_at: None,
                    },
                    true,
                )?;
                imported.push(acct);
            }
            "qoder" => {
                let loc = extra_providers::qoder_import_local()?;
                let acct = self.upsert_account(
                    "qoder",
                    SubAccount {
                        label: loc.label,
                        access_token: loc.access_token,
                        refresh_token: loc.refresh_token,
                        expires_at: loc.expires_at,
                        user_id: loc.user_id,
                        account_id: loc.account_id,
                        ..Default::default()
                    },
                    true,
                )?;
                imported.push(acct);
            }
            "codearts" => {
                let loc = extra_providers::codearts_import_local()?;
                let acct = self.upsert_account(
                    "codearts",
                    SubAccount {
                        label: loc.label,
                        access_token: loc.access_token,
                        refresh_token: loc.refresh_token,
                        expires_at: loc.expires_at,
                        user_id: loc.user_id,
                        account_id: loc.account_id,
                        ..Default::default()
                    },
                    true,
                )?;
                imported.push(acct);
            }
            "doubao" => {
                let loc = extra_providers::doubao_import_local()?;
                let acct = self.upsert_account(
                    "doubao",
                    SubAccount {
                        label: loc.label,
                        access_token: loc.access_token,
                        refresh_token: loc.refresh_token,
                        expires_at: loc.expires_at,
                        user_id: loc.user_id,
                        account_id: loc.account_id,
                        domain: loc.domain,
                        enabled: true,
                        ..Default::default()
                    },
                    true,
                )?;
                imported.push(acct);
            }
            _ => return Err(format!("不支持从本机导入的提供商: {provider}")),
        }
        Ok(imported)
    }

    /// 发起浏览器 OAuth / Device Code 登录流，并立即返回给前端展示（URL / 验证码）。
    pub async fn start_login_flow(
        self: &Arc<Self>,
        http: &Arc<HttpPool>,
        provider: &str,
        mode: &str,
    ) -> Result<LoginFlowStatus, String> {
        let client = http.client(None);
        let flow_id = format!("flow_{}", random_hex(12));
        match (provider, mode) {
            ("workbuddy", _) | ("workbuddy_intl", _) => {
                let region = if provider == "workbuddy_intl" {
                    WorkBuddyRegion::Intl
                } else {
                    WorkBuddyRegion::Cn
                };
                let (wb_state, auth_url) = workbuddy::start_workbuddy_oauth(&client, region).await?;
                let status = LoginFlowStatus {
                    flow_id: flow_id.clone(),
                    provider: provider.to_string(),
                    mode: "browser".into(),
                    status: "pending".into(),
                    auth_url: Some(auth_url),
                    user_code: None,
                    verification_uri: None,
                    error: None,
                    account_label: None,
                };
                self.flows.lock().insert(
                    flow_id.clone(),
                    PendingFlow {
                        status: status.clone(),
                        kind: PendingFlowKind::WorkBuddy { region, wb_state },
                    },
                );
                self.spawn_wb_poller(http.clone(), flow_id);
                Ok(status)
            }
            ("trae", _) => {
                let dev = trae_auth::generate_synthetic_device_credential(TRAE_IDE_VERSION)?;
                let (listener, port) = bind_loopback_with_preferred(trae_auth::TRAE_OAUTH_LOOPBACK_PORT).await?;
                let (url, state, verifier, _) = trae_auth::build_trae_oauth_url(&dev, port);
                let status = LoginFlowStatus {
                    flow_id: flow_id.clone(),
                    provider: "trae".into(),
                    mode: "browser".into(),
                    status: "pending".into(),
                    auth_url: Some(url),
                    user_code: None,
                    verification_uri: None,
                    error: None,
                    account_label: None,
                };
                self.flows.lock().insert(
                    flow_id.clone(),
                    PendingFlow {
                        status: status.clone(),
                        kind: PendingFlowKind::TraeOAuth {
                            verifier: verifier.clone(),
                            device: dev.clone(),
                            oauth_state: state.clone(),
                        },
                    },
                );
                self.spawn_loopback_waiter(http.clone(), flow_id, listener);
                Ok(status)
            }
            ("codex", "device") => {
                let mut req = client
                    .post(CODEX_DEVICE_USERCODE_URL)
                    .header("originator", "codex_cli_rs");
                for (k, val) in v666_sub_browser_headers(
                    "https://auth.openai.com",
                    "https://auth.openai.com/codex/device",
                ) {
                    req = req.header(k, val);
                }
                let resp = req
                    .json(&json!({ "client_id": CODEX_CLIENT_ID }))
                    .send()
                    .await
                    .map_err(|e| format!("Codex Device Code 请求失败: {e}"))?;
                let v: Value = resp.json().await.map_err(|e| format!("解析 Codex Device 响应失败: {e}"))?;
                let user_code = v
                    .get("user_code")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("缺少 user_code: {v}"))?
                    .to_string();
                let device_auth_id = v
                    .get("device_auth_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("缺少 device_auth_id: {v}"))?
                    .to_string();
                let ver_uri = "https://auth.openai.com/codex/device".to_string();
                let status = LoginFlowStatus {
                    flow_id: flow_id.clone(),
                    provider: "codex".into(),
                    mode: "device".into(),
                    status: "pending".into(),
                    auth_url: Some(ver_uri.clone()),
                    user_code: Some(user_code.clone()),
                    verification_uri: Some(ver_uri),
                    error: None,
                    account_label: None,
                };
                self.flows.lock().insert(
                    flow_id.clone(),
                    PendingFlow {
                        status: status.clone(),
                        kind: PendingFlowKind::CodexDevice {
                            device_auth_id,
                            user_code,
                        },
                    },
                );
                self.spawn_codex_device_poller(http.clone(), flow_id);
                Ok(status)
            }
            ("codex", _) => {
                let (listener, port) = bind_loopback_with_preferred(1455).await?;
                let redirect_uri = format!("http://localhost:{port}/auth/callback");
                let verifier = random_hex(64);
                let challenge = build_pkce_challenge(&verifier);
                let state = random_hex(32);
                let url = format!(
                    "{CODEX_AUTHORIZE_URL}?response_type=code&client_id={CODEX_CLIENT_ID}&redirect_uri={redir}\
                    &scope={scope}&code_challenge={challenge}&code_challenge_method=S256\
                    &id_token_add_organizations=true&codex_cli_simplified_flow=true&state={state}&originator=codex_cli_rs",
                    redir = url_encode(&redirect_uri),
                    scope = url_encode(CODEX_SCOPES),
                );
                let status = LoginFlowStatus {
                    flow_id: flow_id.clone(),
                    provider: "codex".into(),
                    mode: "browser".into(),
                    status: "pending".into(),
                    auth_url: Some(url),
                    user_code: None,
                    verification_uri: None,
                    error: None,
                    account_label: None,
                };
                self.flows.lock().insert(
                    flow_id.clone(),
                    PendingFlow {
                        status: status.clone(),
                        kind: PendingFlowKind::CodexPkce {
                            verifier,
                            redirect_uri,
                            oauth_state: state,
                        },
                    },
                );
                self.spawn_loopback_waiter(http.clone(), flow_id, listener);
                Ok(status)
            }
            ("copilot", _) => {
                let mut req = client.post(COPILOT_DEVICE_CODE_URL);
                for (k, val) in v666_sub_browser_headers(
                    "https://github.com",
                    "https://github.com/login/device",
                ) {
                    req = req.header(k, val);
                }
                let resp = req
                    .form(&[("client_id", COPILOT_CLIENT_ID), ("scope", "read:user")])
                    .send()
                    .await
                    .map_err(|e| format!("GitHub Device Code 请求失败: {e}"))?;
                let v: Value = resp.json().await.map_err(|e| format!("解析 GitHub 响应失败: {e}"))?;
                let device_code = v
                    .get("device_code")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("缺少 device_code: {v}"))?
                    .to_string();
                let user_code = v
                    .get("user_code")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("缺少 user_code: {v}"))?
                    .to_string();
                let ver_uri = v
                    .get("verification_uri")
                    .and_then(Value::as_str)
                    .unwrap_or("https://github.com/login/device")
                    .to_string();
                let status = LoginFlowStatus {
                    flow_id: flow_id.clone(),
                    provider: "copilot".into(),
                    mode: "device".into(),
                    status: "pending".into(),
                    auth_url: Some(ver_uri.clone()),
                    user_code: Some(user_code),
                    verification_uri: Some(ver_uri),
                    error: None,
                    account_label: None,
                };
                self.flows.lock().insert(
                    flow_id.clone(),
                    PendingFlow {
                        status: status.clone(),
                        kind: PendingFlowKind::CopilotDevice {
                            device_code,
                            host: "github.com".into(),
                        },
                    },
                );
                self.spawn_copilot_poller(http.clone(), flow_id);
                Ok(status)
            }
            ("gemini", _) => {
                let (listener, port) = bind_loopback_with_preferred(0).await?;
                let redirect_uri = format!("http://127.0.0.1:{port}/oauth2callback");
                let verifier = random_hex(64);
                let challenge = build_pkce_challenge(&verifier);
                let state = random_hex(24);
                let scopes = "https://www.googleapis.com/auth/cloud-platform https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/userinfo.profile";
                let url = format!(
                    "{GOOGLE_AUTHORIZE_URL}?response_type=code&client_id={GEMINI_CLIENT_ID}&redirect_uri={redir}\
                    &scope={scopes}&code_challenge={challenge}&code_challenge_method=S256&access_type=offline&prompt=consent&state={state}",
                    redir = url_encode(&redirect_uri),
                    scopes = url_encode(scopes),
                );
                let status = LoginFlowStatus {
                    flow_id: flow_id.clone(),
                    provider: "gemini".into(),
                    mode: "browser".into(),
                    status: "pending".into(),
                    auth_url: Some(url),
                    user_code: None,
                    verification_uri: None,
                    error: None,
                    account_label: None,
                };
                self.flows.lock().insert(
                    flow_id.clone(),
                    PendingFlow {
                        status: status.clone(),
                        kind: PendingFlowKind::GooglePkce {
                            verifier,
                            redirect_uri,
                            oauth_state: state,
                        },
                    },
                );
                self.spawn_loopback_waiter(http.clone(), flow_id, listener);
                Ok(status)
            }
            ("qoder", _) => {
                let q = extra_providers::qoder_start_device_flow();
                let status = LoginFlowStatus {
                    flow_id: flow_id.clone(),
                    provider: "qoder".into(),
                    // v0.2.634：Qoder 实为后台设备流轮询，mode 标回 device，前端不再显示回调粘贴框。
                    mode: "device".into(),
                    status: "pending".into(),
                    auth_url: Some(q.auth_url),
                    user_code: None,
                    verification_uri: None,
                    error: None,
                    account_label: None,
                };
                self.flows.lock().insert(
                    flow_id.clone(),
                    PendingFlow {
                        status: status.clone(),
                        kind: PendingFlowKind::QoderDevice {
                            nonce: q.nonce,
                            verifier: q.verifier,
                            machine_id: q.machine_id,
                        },
                    },
                );
                self.spawn_qoder_poller(http.clone(), flow_id);
                Ok(status)
            }
            ("codearts", _) => {
                let (listener, port) = bind_loopback_with_preferred(0).await?;
                let c = extra_providers::codearts_start_oauth(port)?;
                let status = LoginFlowStatus {
                    flow_id: flow_id.clone(),
                    provider: "codearts".into(),
                    mode: "browser".into(),
                    status: "pending".into(),
                    auth_url: Some(c.auth_url),
                    user_code: None,
                    verification_uri: None,
                    error: None,
                    account_label: None,
                };
                self.flows.lock().insert(
                    flow_id.clone(),
                    PendingFlow {
                        status: status.clone(),
                        kind: PendingFlowKind::CodeartsOAuth {
                            verifier: c.verifier,
                            dpop_key_pem: c.dpop_key_pem,
                            port,
                            ticket_id: c.ticket_id,
                        },
                    },
                );
                self.spawn_loopback_waiter(http.clone(), flow_id, listener);
                Ok(status)
            }
            ("doubao", _) => Err(
                "豆包不支持浏览器 OAuth 登录：请使用「本机一键导入」或调用 POST /api/subs/doubao/login 粘贴 Cookie（sessionid=...）"
                    .to_string(),
            ),
            _ => Err(format!("提供商 {provider} 请使用「本机一键导入」或「粘贴 Token 导入」")),
        }
    }

    pub fn flow_status(&self, flow_id: &str) -> Option<LoginFlowStatus> {
        self.flows.lock().get(flow_id).map(|f| f.status.clone())
    }

    /// 供前端粘贴回调 URL（`http://localhost:.../callback?code=...`）手动完成 PKCE 登录。
    pub async fn submit_callback_url(
        &self,
        http: &Arc<HttpPool>,
        flow_id: &str,
        callback_url: &str,
    ) -> Result<LoginFlowStatus, String> {
        let kind = {
            let guard = self.flows.lock();
            guard
                .get(flow_id)
                .map(|f| f.kind.clone())
                .ok_or_else(|| "登录会话不存在或已过期".to_string())?
        };
        let client = http.client(None);
        let acct = match kind {
            PendingFlowKind::TraeOAuth {
                verifier,
                device,
                oauth_state,
            } => {
                // v0.2.634：回调若携带 state / login_trace_id，必须与本次登录生成的
                // login_trace_id 一致；缺失或不等一律拒绝。兼容旧版可能只带 host 的回调。
                let params = parse_query_params(callback_url);
                if let Some(st) = params
                    .get("state")
                    .or_else(|| params.get("login_trace_id"))
                    .filter(|s| !s.is_empty())
                {
                    if st != &oauth_state {
                        return Err("Trae OAuth state 不匹配，已拒绝回调".into());
                    }
                }
                let (tok, rt, uid, label, exp) =
                    trae_auth::complete_trae_oauth_callback(&client, callback_url, &verifier, &device).await?;
                let now = now_epoch_secs();
                self.upsert_account(
                    "trae",
                    SubAccount {
                        id: String::new(),
                        label,
                        enabled: true,
                        access_token: tok,
                        refresh_token: rt,
                        // v0.2.666：登录完成即写入 expires_at（上游 expiresIn，缺失回落保守 3600s）。
                        expires_at: Some(expires_at_after(
                            now,
                            exp.unwrap_or(trae_auth::TRAE_DEFAULT_EXPIRES_IN),
                        )),
                        user_id: uid,
                        account_id: None,
                        enterprise_id: None,
                        domain: None,
                        project_id: None,
                        device: Some(device),
                        proxy: None,
                        base_url_override: None,
                        ok_count: 0,
                        fail_count: 0,
                        cooldown_until: 0,
                        last_error: None, tags: Vec::new(),
                        needs_relogin: false,
                        relogin_reason: None,
                        refresh_fails: 0,
                        renewed_at: Some(now),
                    },
                    true,
                )?
            }
            PendingFlowKind::CodexPkce {
                verifier,
                redirect_uri,
                oauth_state,
            } => {
                let params = parse_query_params(callback_url);
                // v0.2.634：Codex 强制要求 state 存在且相等（旧实现缺 state 时直接放行）。
                match params.get("state").filter(|s| !s.is_empty()) {
                    Some(st) if st == &oauth_state => {}
                    Some(_) => return Err("Codex OAuth state 不匹配，已拒绝回调".into()),
                    None => return Err("回调 URL 缺少 state 参数，已拒绝".into()),
                }
                let code = params
                    .get("code")
                    .filter(|s| !s.is_empty())
                    .ok_or("回调 URL 中缺少 code 参数")?;
                let mut req = client
                    .post(CODEX_TOKEN_URL)
                    .header("originator", "codex_cli_rs");
                for (k, val) in
                    v666_sub_browser_headers("https://auth.openai.com", "https://auth.openai.com/")
                {
                    req = req.header(k, val);
                }
                let resp = req
                    .form(&[
                        ("grant_type", "authorization_code"),
                        ("code", code.as_str()),
                        ("redirect_uri", redirect_uri.as_str()),
                        ("client_id", CODEX_CLIENT_ID),
                        ("code_verifier", verifier.as_str()),
                    ])
                    .send()
                    .await
                    .map_err(|e| format!("Codex OAuth 交换失败: {e}"))?;
                // v0.2.676：回调交换统一校验 HTTP 状态 / 非 JSON / 2xx 业务错误，
                // 并只接受 trim 后非空的 access_token / refresh_token。
                let status = resp.status().as_u16();
                let v: Value = resp.json().await.map_err(|e| {
                    v676_oauth_exchange_non_json(status, "Codex OAuth 交换", &e.to_string())
                })?;
                let (at, rt) = v676_oauth_exchange_result(status, "Codex OAuth 交换", &v)?;
                let aid = v
                    .get("id_token")
                    .and_then(Value::as_str)
                    .and_then(extract_chatgpt_account_id_from_jwt);
                let email = v
                    .get("id_token")
                    .and_then(Value::as_str)
                    .and_then(extract_email_from_jwt)
                    .unwrap_or_else(|| "ChatGPT OAuth".into());
                let now = now_epoch_secs();
                let exp = v666_login_expires_at(&v, now);
                self.upsert_account(
                    "codex",
                    SubAccount {
                        id: String::new(),
                        label: email,
                        enabled: true,
                        access_token: at,
                        refresh_token: if rt.is_empty() { None } else { Some(rt) },
                        expires_at: Some(exp),
                        user_id: None,
                        account_id: aid,
                        enterprise_id: None,
                        domain: None,
                        project_id: None,
                        device: None,
                        proxy: None,
                        base_url_override: None,
                        ok_count: 0,
                        fail_count: 0,
                        cooldown_until: 0,
                        last_error: None, tags: Vec::new(),
                        needs_relogin: false,
                        relogin_reason: None,
                        refresh_fails: 0,
                        renewed_at: Some(now),
                    },
                    true,
                )?
            }
            PendingFlowKind::GooglePkce {
                verifier,
                redirect_uri,
                oauth_state,
            } => {
                let params = parse_query_params(callback_url);
                // v0.2.634：Google 回调强制校验 state。
                match params.get("state").filter(|s| !s.is_empty()) {
                    Some(st) if st == &oauth_state => {}
                    Some(_) => return Err("Google OAuth state 不匹配，已拒绝回调".into()),
                    None => return Err("Google 回调 URL 缺少 state 参数，已拒绝".into()),
                }
                let code = params
                    .get("code")
                    .filter(|s| !s.is_empty())
                    .ok_or("回调 URL 中缺少 code 参数")?;
                let mut req = client.post(GOOGLE_TOKEN_URL);
                for (k, val) in v666_sub_browser_headers(
                    "https://accounts.google.com",
                    "https://accounts.google.com/",
                ) {
                    req = req.header(k, val);
                }
                let resp = req
                    .form(&[
                        ("grant_type", "authorization_code"),
                        ("code", code.as_str()),
                        ("redirect_uri", redirect_uri.as_str()),
                        ("client_id", GEMINI_CLIENT_ID),
                        ("client_secret", GEMINI_CLIENT_SECRET),
                        ("code_verifier", verifier.as_str()),
                    ])
                    .send()
                    .await
                    .map_err(|e| format!("Google OAuth 交换失败: {e}"))?;
                let v: Value = resp.json().await.map_err(|e| format!("解析 Google token 失败: {e}"))?;
                let at = v
                    .get("access_token")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("Google 未返回 access_token: {v}"))?
                    .to_string();
                let rt = v.get("refresh_token").and_then(Value::as_str).map(str::to_string);
                let now = now_epoch_secs();
                let exp = Some(v666_login_expires_at(&v, now));
                let email = fetch_google_email(&client, &at).await.unwrap_or_else(|| "Google OAuth".into());
                let project = fetch_codeassist_project(&client, &at).await;
                self.upsert_account(
                    "gemini",
                    SubAccount {
                        id: String::new(),
                        label: email,
                        enabled: true,
                        access_token: at,
                        refresh_token: rt,
                        expires_at: exp,
                        user_id: None,
                        account_id: None,
                        enterprise_id: None,
                        domain: None,
                        project_id: project,
                        device: None,
                        proxy: None,
                        base_url_override: None,
                        ok_count: 0,
                        fail_count: 0,
                        cooldown_until: 0,
                        last_error: None, tags: Vec::new(),
                        needs_relogin: false,
                        relogin_reason: None,
                        refresh_fails: 0,
                        renewed_at: Some(now),
                    },
                    true,
                )?
            }
            PendingFlowKind::CodeartsOAuth {
                verifier,
                dpop_key_pem,
                port,
                ticket_id,
            } => {
                let params = parse_query_params(callback_url);
                // v0.2.634：回调若带 ticket_id/ticket，必须与本次发起时的票据一致。
                if let Some(t) = params
                    .get("ticket_id")
                    .or_else(|| params.get("ticket"))
                    .filter(|s| !s.is_empty())
                {
                    if t != &ticket_id {
                        return Err("CodeArts 回调票据不匹配，已拒绝".into());
                    }
                }
                let code = params
                    .get("code")
                    .filter(|s| !s.is_empty())
                    .ok_or("CodeArts 回调 URL 中缺少 code 参数")?;
                let (tok, rt, exp, label) = extra_providers::codearts_exchange_code(
                    &client,
                    code,
                    &verifier,
                    &dpop_key_pem,
                    port,
                )
                .await?;
                let now = now_epoch_secs();
                self.upsert_account(
                    "codearts",
                    SubAccount {
                        label,
                        access_token: tok,
                        refresh_token: rt,
                        // v0.2.666：上游缺 expires_in 时保守回落 3600s，并记录登录续期时间。
                        expires_at: Some(exp.unwrap_or_else(|| expires_at_after(now, 3600))),
                        renewed_at: Some(now),
                        ..Default::default()
                    },
                    true,
                )?
            }
            _ => return Err("当前登录模式为后台自动轮询，无需粘贴回调 URL".into()),
        };

        let mut guard = self.flows.lock();
        if let Some(f) = guard.get_mut(flow_id) {
            f.status.status = "done".into();
            f.status.account_label = Some(acct.label.clone());
            return Ok(f.status.clone());
        }
        Err("登录会话已清理".into())
    }

    fn mark_flow_done(&self, flow_id: &str, label: String) {
        let mut guard = self.flows.lock();
        if let Some(f) = guard.get_mut(flow_id) {
            f.status.status = "done".into();
            f.status.account_label = Some(label);
        }
    }

    fn mark_flow_err(&self, flow_id: &str, err: String) {
        let mut guard = self.flows.lock();
        if let Some(f) = guard.get_mut(flow_id) {
            f.status.status = "error".into();
            f.status.error = Some(err);
        }
    }

    fn spawn_qoder_poller(self: &Arc<Self>, http: Arc<HttpPool>, flow_id: String) {
        let store = self.clone();
        tokio::spawn(async move {
            let Some((nonce, verifier, machine_id)) = ({
                let g = store.flows.lock();
                g.get(&flow_id).and_then(|f| match &f.kind {
                    PendingFlowKind::QoderDevice {
                        nonce,
                        verifier,
                        machine_id,
                    } => Some((nonce.clone(), verifier.clone(), machine_id.clone())),
                    _ => None,
                })
            }) else {
                return;
            };
            let client = http.client(None);
            let mut last_poll_err: Option<String> = None;
            for _ in 0..120 {
                tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
                if store.flow_status(&flow_id).is_some_and(|s| s.status != "pending") {
                    return;
                }
                match extra_providers::qoder_poll_device_flow(&client, &nonce, &verifier, &machine_id).await {
                    Ok(Some((tok, rt, exp, uid, label))) => {
                        let now = now_epoch_secs();
                        match store.upsert_account(
                            "qoder",
                            SubAccount {
                                label,
                                access_token: tok,
                                refresh_token: rt,
                                // v0.2.666：登录完成即写入 expires_at（上游缺失回落 3600s）+ renewed_at。
                                expires_at: Some(exp.unwrap_or_else(|| expires_at_after(now, 3600))),
                                user_id: uid,
                                account_id: Some(machine_id.clone()),
                                renewed_at: Some(now),
                                ..Default::default()
                            },
                            true,
                        ) {
                            Ok(a) => store.mark_flow_done(&flow_id, a.label),
                            Err(e) => store.mark_flow_err(&flow_id, e),
                        }
                        return;
                    }
                    Ok(None) => {}
                    Err(e) => {
                        // v0.2.670：与 WorkBuddy 轮询对齐 —— 致命错误（401/403、access_denied 等）
                        // 立即结束登录流；网络抖动/5xx/429 等可重试错误继续轮询直至超时，并保留最近错误。
                        tracing::warn!(flow_id = %flow_id, error = %e, "qoder oauth poll error");
                        if refresh_error_is_fatal(&e) {
                            store.mark_flow_err(
                                &flow_id,
                                format!("Qoder 登录失败（需重新发起登录）: {e}"),
                            );
                            return;
                        }
                        last_poll_err = Some(e);
                    }
                }
            }
            let timeout_msg = match last_poll_err {
                Some(e) => format!("Qoder 设备流授权超时（最近错误: {e}）"),
                None => "Qoder 设备流授权超时".into(),
            };
            store.mark_flow_err(&flow_id, timeout_msg);
        });
    }

    fn spawn_wb_poller(self: &Arc<Self>, http: Arc<HttpPool>, flow_id: String) {
        let store = self.clone();
        tokio::spawn(async move {
            let Some((region, wb_state)) = ({
                let g = store.flows.lock();
                g.get(&flow_id).and_then(|f| match &f.kind {
                    PendingFlowKind::WorkBuddy { region, wb_state } => Some((*region, wb_state.clone())),
                    _ => None,
                })
            }) else {
                return;
            };
            let client = http.client(None);
            let provider = if region == WorkBuddyRegion::Intl {
                "workbuddy_intl"
            } else {
                "workbuddy"
            };
            let mut last_poll_err: Option<String> = None;
            for _ in 0..90 {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                if store.flow_status(&flow_id).is_some_and(|s| s.status != "pending") {
                    return;
                }
                match workbuddy::poll_workbuddy_oauth_once(&client, region, &wb_state).await {
                    Ok(Some(auth)) => {
                        let now = now_epoch_secs();
                        let exp_in = auth
                            .expires_in
                            .unwrap_or(workbuddy::WB_DEFAULT_EXPIRES_IN);
                        match store.upsert_account(
                            provider,
                            SubAccount {
                                id: String::new(),
                                label: auth.label.clone(),
                                enabled: true,
                                access_token: auth.access_token,
                                refresh_token: auth.refresh_token,
                                // v0.2.666：登录完成即写入 expires_at（expiresIn，缺失回落 3600s）+ renewed_at。
                                expires_at: Some(expires_at_after(now, exp_in)),
                                user_id: auth.user_id,
                                account_id: None,
                                enterprise_id: auth.enterprise_id,
                                domain: auth.domain,
                                project_id: None,
                                device: None,
                                proxy: None,
                                base_url_override: None,
                                ok_count: 0,
                                fail_count: 0,
                                cooldown_until: 0,
                                last_error: None, tags: Vec::new(),
                                needs_relogin: false,
                                relogin_reason: None,
                                refresh_fails: 0,
                                renewed_at: Some(now),
                            },
                            true,
                        ) {
                            Ok(a) => store.mark_flow_done(&flow_id, a.label),
                            Err(e) => store.mark_flow_err(&flow_id, e),
                        }
                        return;
                    }
                    Ok(None) => {}
                    Err(e) => {
                        // v0.2.666：不再静默吞掉轮询错误 —— 致命/业务错误立即结束登录流并写回错误；
                        // 临时网络/5xx 错误记录最近一次，供最终超时提示带出，不会再假装仍在等待扫码。
                        tracing::warn!(flow_id = %flow_id, error = %e, "workbuddy oauth poll error");
                        if e.contains("[fatal]") || refresh_error_is_fatal(&e) {
                            store.mark_flow_err(
                                &flow_id,
                                format!("WorkBuddy 登录失败（需重新发起登录）: {e}"),
                            );
                            return;
                        }
                        last_poll_err = Some(e);
                    }
                }
            }
            let timeout_msg = match last_poll_err {
                Some(e) => format!("WorkBuddy 登录超时（3 分钟内未完成扫码授权；最近错误: {e}）"),
                None => "WorkBuddy 登录超时（3 分钟内未完成扫码授权）".into(),
            };
            store.mark_flow_err(&flow_id, timeout_msg);
        });
    }

    fn spawn_copilot_poller(self: &Arc<Self>, http: Arc<HttpPool>, flow_id: String) {
        let store = self.clone();
        tokio::spawn(async move {
            let Some((device_code, _host)) = ({
                let g = store.flows.lock();
                g.get(&flow_id).and_then(|f| match &f.kind {
                    PendingFlowKind::CopilotDevice { device_code, host } => {
                        Some((device_code.clone(), host.clone()))
                    }
                    _ => None,
                })
            }) else {
                return;
            };
            let client = http.client(None);
            for _ in 0..60 {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                // v0.2.634：flow 已结束（手动取消/超时/错误）立即停止轮询。
                if store.flow_status(&flow_id).is_some_and(|s| s.status != "pending") {
                    return;
                }
                let mut req = client.post(COPILOT_ACCESS_TOKEN_URL);
                for (k, val) in v666_sub_browser_headers(
                    "https://github.com",
                    "https://github.com/login/device",
                ) {
                    req = req.header(k, val);
                }
                let Ok(resp) = req
                    .form(&[
                        ("client_id", COPILOT_CLIENT_ID),
                        ("device_code", device_code.as_str()),
                        ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                    ])
                    .send()
                    .await
                else {
                    continue;
                };
                let Ok(v) = resp.json::<Value>().await else {
                    continue;
                };
                if let Some(tok) = v.get("access_token").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    let login = fetch_github_login(&client, tok).await.unwrap_or_else(|| "GitHub Copilot".into());
                    let now = now_epoch_secs();
                    match store.upsert_account(
                        "copilot",
                        SubAccount {
                            id: String::new(),
                            label: login.clone(),
                            enabled: true,
                            access_token: tok.to_string(),
                            refresh_token: None,
                            // v0.2.666：GitHub device token 无明确过期时间，保守回落 3600s + renewed_at。
                            expires_at: Some(expires_at_after(now, 3600)),
                            user_id: Some(login),
                            account_id: None,
                            enterprise_id: None,
                            domain: None,
                            project_id: None,
                            device: None,
                            proxy: None,
                            base_url_override: None,
                            ok_count: 0,
                            fail_count: 0,
                            cooldown_until: 0,
                            last_error: None, tags: Vec::new(),
                            needs_relogin: false,
                            relogin_reason: None,
                            refresh_fails: 0,
                            renewed_at: Some(now),
                        },
                        true,
                    ) {
                        Ok(a) => store.mark_flow_done(&flow_id, a.label),
                        Err(e) => store.mark_flow_err(&flow_id, e),
                    }
                    return;
                }
                let err = v.get("error").and_then(Value::as_str).unwrap_or("");
                if err == "access_denied" || err == "expired_token" {
                    store.mark_flow_err(&flow_id, format!("GitHub Device 授权结束: {err}"));
                    return;
                }
            }
            store.mark_flow_err(&flow_id, "GitHub Copilot 授权超时".into());
        });
    }

    fn spawn_codex_device_poller(self: &Arc<Self>, http: Arc<HttpPool>, flow_id: String) {
        let store = self.clone();
        tokio::spawn(async move {
            let Some((device_auth_id, user_code)) = ({
                let g = store.flows.lock();
                g.get(&flow_id).and_then(|f| match &f.kind {
                    PendingFlowKind::CodexDevice {
                        device_auth_id,
                        user_code,
                    } => Some((device_auth_id.clone(), user_code.clone())),
                    _ => None,
                })
            }) else {
                return;
            };
            let client = http.client(None);
            for _ in 0..60 {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                // v0.2.634：flow 已结束立即停止轮询。
                if store.flow_status(&flow_id).is_some_and(|s| s.status != "pending") {
                    return;
                }
                let mut dev_req = client
                    .post(CODEX_DEVICE_TOKEN_URL)
                    .header("originator", "codex_cli_rs");
                for (k, val) in v666_sub_browser_headers(
                    "https://auth.openai.com",
                    "https://auth.openai.com/codex/device",
                ) {
                    dev_req = dev_req.header(k, val);
                }
                let Ok(resp) = dev_req
                    .json(&json!({
                        "device_auth_id": device_auth_id,
                        "user_code": user_code,
                    }))
                    .send()
                    .await
                else {
                    continue;
                };
                if !resp.status().is_success() {
                    continue;
                }
                let Ok(v) = resp.json::<Value>().await else {
                    continue;
                };
                let Some(auth_code) = v.get("authorization_code").and_then(Value::as_str) else {
                    continue;
                };
                let verifier = v.get("code_verifier").and_then(Value::as_str).unwrap_or("");
                let mut exch_req = client
                    .post(CODEX_TOKEN_URL)
                    .header("originator", "codex_cli_rs");
                for (k, val) in v666_sub_browser_headers(
                    "https://auth.openai.com",
                    "https://auth.openai.com/deviceauth/callback",
                ) {
                    exch_req = exch_req.header(k, val);
                }
                let resp2 = match exch_req
                    .form(&[
                        ("grant_type", "authorization_code"),
                        ("code", auth_code),
                        ("redirect_uri", "https://auth.openai.com/deviceauth/callback"),
                        ("client_id", CODEX_CLIENT_ID),
                        ("code_verifier", verifier),
                    ])
                    .send()
                    .await
                {
                    Ok(r) => r,
                    Err(e) => {
                        store.mark_flow_err(&flow_id, format!("Codex Device 交换失败: {e}"));
                        return;
                    }
                };
                let Ok(tok) = resp2.json::<Value>().await else {
                    store.mark_flow_err(&flow_id, "Codex Device token 响应非 JSON".into());
                    return;
                };
                let Some(at) = tok.get("access_token").and_then(Value::as_str) else {
                    store.mark_flow_err(&flow_id, format!("Codex Device 缺少 access_token: {tok}"));
                    return;
                };
                let rt = tok.get("refresh_token").and_then(Value::as_str).map(str::to_string);
                let aid = tok
                    .get("id_token")
                    .and_then(Value::as_str)
                    .and_then(extract_chatgpt_account_id_from_jwt);
                let email = tok
                    .get("id_token")
                    .and_then(Value::as_str)
                    .and_then(extract_email_from_jwt)
                    .unwrap_or_else(|| "ChatGPT Device".into());
                let now = now_epoch_secs();
                let exp = v666_login_expires_at(&tok, now);
                match store.upsert_account(
                    "codex",
                    SubAccount {
                        id: String::new(),
                        label: email,
                        enabled: true,
                        access_token: at.to_string(),
                        refresh_token: rt,
                        expires_at: Some(exp),
                        user_id: None,
                        account_id: aid,
                        enterprise_id: None,
                        domain: None,
                        project_id: None,
                        device: None,
                        proxy: None,
                        base_url_override: None,
                        ok_count: 0,
                        fail_count: 0,
                        cooldown_until: 0,
                        last_error: None, tags: Vec::new(),
                        needs_relogin: false,
                        relogin_reason: None,
                        refresh_fails: 0,
                        renewed_at: Some(now),
                    },
                    true,
                ) {
                    Ok(a) => store.mark_flow_done(&flow_id, a.label),
                    Err(e) => store.mark_flow_err(&flow_id, e),
                }
                return;
            }
            store.mark_flow_err(&flow_id, "Codex Device 授权超时".into());
        });
    }

    fn spawn_loopback_waiter(self: &Arc<Self>, http: Arc<HttpPool>, flow_id: String, listener: tokio::net::TcpListener) {
        let store = self.clone();
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            // v0.2.634：总等待 180 秒；忽略 favicon / 探测请求（回 404 继续等真正回调）；
            // 超时或 accept 失败写回 flow 错误态，避免前端永远 pending。
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(180);
            loop {
                if store.flow_status(&flow_id).is_some_and(|s| s.status != "pending") {
                    return;
                }
                let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                if remaining.is_zero() {
                    store.mark_flow_err(&flow_id, "回调等待超时（3 分钟内未收到浏览器回调）".into());
                    return;
                }
                let accept_res = tokio::time::timeout(remaining, listener.accept()).await;
                let Ok(Ok((mut stream, _))) = accept_res else {
                    store.mark_flow_err(&flow_id, "回调监听失败或已超时，请重新发起登录".into());
                    return;
                };
                let mut buf = [0u8; 4096];
                let n = match tokio::time::timeout(
                    std::time::Duration::from_secs(5),
                    stream.read(&mut buf),
                )
                .await
                {
                    Ok(Ok(n)) => n,
                    _ => 0,
                };
                let raw_line = String::from_utf8_lossy(&buf[..n]);
                let req_line = raw_line.lines().next().unwrap_or("");
                let path_and_query = req_line.split_whitespace().nth(1).unwrap_or("/");
                if !path_and_query.starts_with('/')
                    || path_and_query == "/"
                    || path_and_query.starts_with("/favicon")
                {
                    let not_found = "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\n\r\nNotFound";
                    let _ = stream.write_all(not_found.as_bytes()).await;
                    let _ = stream.shutdown().await;
                    continue;
                }
                let res = store.submit_callback_url(&http, &flow_id, path_and_query).await;
                let html = match &res {
                    Ok(st) => format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n\
                        <html><body style='font-family:sans-serif;padding:32px'><h2>登录成功</h2>\
                        <p>账号 {} 已绑定到网关订阅池，可关闭此标签页返回控制台。</p></body></html>",
                        escape_html_text(st.account_label.as_deref().unwrap_or("OAuth"))
                    ),
                    Err(e) => {
                        store.mark_flow_err(&flow_id, e.clone());
                        format!(
                            "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n\
                            <html><body style='font-family:sans-serif;padding:32px'><h2>登录处理失败</h2><p>{}</p></body></html>",
                            escape_html_text(e)
                        )
                    }
                };
                let _ = stream.write_all(html.as_bytes()).await;
                let _ = stream.shutdown().await;
                return;
            }
        });
    }

    /// 刷新某账号（或兑换 GitHub Copilot Session Token），仅在该池已启用时按需调用。
    pub async fn ensure_valid_token(
        &self,
        http: &HttpPool,
        provider: &str,
        acct: &mut SubAccount,
        force: bool,
    ) -> Result<(), String> {
        // v0.2.666：按账号串行化刷新（后台续期与请求路径强刷共用同一把锁），
        // 防止同一账号被并发刷新导致 refresh_token 轮换互相覆盖或状态写回乱序。
        let acct_lock = self.account_refresh_lock(provider, acct);
        let _acct_guard = acct_lock.lock().await;
        // v0.2.667：等待锁期间账号可能已被其他路径刷新/更新；拿到锁后以最新快照为准，
        // 避免拿旧 refresh_token 重复刷新，或把旧凭据/错误状态写回覆盖新值。
        if !acct.id.trim().is_empty() {
            let latest = {
                let data = self.load_or_read();
                data.providers
                    .get(provider)
                    .and_then(|p| p.accounts.iter().find(|a| a.id == acct.id))
                    .cloned()
            };
            if let Some(latest) = latest {
                *acct = latest;
            }
        }
        let client = http.client(acct.proxy.as_deref());
        let now = now_epoch_secs();
        let near_exp = acct.expires_at.is_some_and(|exp| exp <= now.saturating_add(120));

        if provider == "copilot" {
            if let Some((sess_tok, exp, base)) = self.copilot_sessions.lock().get(&acct.access_token).cloned() {
                if !force && exp > now.saturating_add(60) {
                    acct.account_id = Some(sess_tok);
                    if acct.domain.is_none() && !base.is_empty() {
                        acct.domain = Some(base);
                    }
                    return Ok(());
                }
            }
            let session_url = acct
                .base_url_override
                .as_deref()
                .filter(|b| !b.trim().is_empty())
                .map(|b| format!("{}/copilot_internal/v2/token", b.trim_end_matches('/')))
                .or_else(|| {
                    acct.domain
                        .as_deref()
                        .filter(|d| !d.is_empty() && !d.contains("api.githubcopilot.com") && !d.starts_with("http"))
                        .map(|host| format!("https://api.{host}/copilot_internal/v2/token"))
                })
                .unwrap_or_else(|| COPILOT_SESSION_URL.to_string());
            let exchange: Result<(String, u64, String), String> = async {
                let resp = client
                    .get(&session_url)
                    .header("authorization", format!("token {}", acct.access_token))
                    .header("user-agent", "GitHubCopilotChat/0.68.0")
                    .header("accept", "application/json")
                    .send()
                    .await
                    .map_err(|e| format!("兑换 Copilot 会话令牌失败: {e}"))?;
                let status = resp.status();
                let v: Value = resp
                    .json()
                    .await
                    .map_err(|e| format!("解析 Copilot 会话响应失败 ({status}): {e}"))?;
                if !status.is_success() {
                    return Err(format!("Copilot 会话兑换失败 ({status}): {v}"));
                }
                let tok = v
                    .get("token")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("Copilot 未返回 session token ({status}): {v}"))?
                    .to_string();
                // v0.2.542：`expires_at` 缺失时回落口径不变；极端 now 下改为饱和加法，避免溢出。
                let exp = v
                    .get("expires_at")
                    .and_then(Value::as_u64)
                    .unwrap_or_else(|| now.saturating_add(1200));
                let api_base = v
                    .pointer("/endpoints/api")
                    .and_then(Value::as_str)
                    .unwrap_or(COPILOT_BASE_URL)
                    .to_string();
                Ok((tok, exp, api_base))
            }
            .await;
            let (tok, exp, api_base) = match exchange {
                Ok(v) => v,
                Err(e) => {
                    let _ = self.record_refresh_failure(provider, acct, &e);
                    return Err(e);
                }
            };
            self.copilot_sessions
                .lock()
                .insert(acct.access_token.clone(), (tok.clone(), exp, api_base.clone()));
            acct.account_id = Some(tok);
            acct.domain = Some(api_base);
            self.mark_refreshed(provider, acct, now);
            return Ok(());
        }

        // v0.2.678：豆包 Cookie 账号没有 OAuth refresh_token，但「强制刷新」不应当作
        // 未接入而直接标红 needs_relogin；改为本地校验/归一 Cookie 并清掉旧的失效标记。
        if provider == "doubao" && v678_doubao_is_cookie_credential(&acct.access_token) {
            match extra_providers::doubao_cookie_norm(&acct.access_token) {
                Ok(norm) => {
                    let changed = acct.access_token != norm
                        || acct.needs_relogin
                        || acct.relogin_reason.is_some()
                        || acct.last_error.is_some()
                        || acct.refresh_fails != 0
                        || acct.cooldown_until != 0
                        || (force && acct.renewed_at != Some(now));
                    acct.access_token = norm;
                    acct.needs_relogin = false;
                    acct.relogin_reason = None;
                    acct.last_error = None;
                    acct.refresh_fails = 0;
                    acct.cooldown_until = 0;
                    if force {
                        acct.renewed_at = Some(now);
                    }
                    if changed {
                        let _ = self.upsert_account(provider, acct.clone(), false);
                    }
                    return Ok(());
                }
                Err(e) => {
                    let reason = format!(
                        "豆包 Cookie 无效或已损坏，请重新登录或重新粘贴 Cookie 导入: {}",
                        extra_providers::doubao_crop_text(&e, 120)
                    );
                    acct.needs_relogin = true;
                    acct.relogin_reason = Some(reason.clone());
                    acct.last_error = Some(reason.clone());
                    acct.refresh_fails = acct.refresh_fails.saturating_add(1);
                    let _ = self.upsert_account(provider, acct.clone(), false);
                    return Err(reason);
                }
            }
        }

        // v0.2.666：不支持自动刷新的 provider 即使未临期也继续走下面的分支，
        // 以便写入显式 relogin_reason（提示用户到期需重新登录/导入）。
        if !force && !near_exp && v666_provider_has_auto_refresh(provider) {
            if provider == "gemini" && acct.project_id.is_none() {
                if let Some(proj) = fetch_codeassist_project(&client, &acct.access_token).await {
                    acct.project_id = Some(proj.clone());
                    let _ = self.upsert_account(provider, acct.clone(), false);
                }
            }
            return Ok(());
        }

        // v0.2.673：仅空白字符的 refresh_token 同样视为缺失，避免拿空令牌反复请求上游。
        // v0.2.676：实际使用的 refresh_token 先去首尾空白，避免粘贴导入带空白被原样发给上游。
        let Some(rt) = acct
            .refresh_token
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
        else {
            if force {
                acct.needs_relogin = true;
                acct.relogin_reason = Some("缺少 refresh_token，需重新登录或粘贴 Token 导入".into());
                acct.refresh_fails = acct.refresh_fails.saturating_add(1);
                let msg = "该账号未携带 refresh_token，请重新登录或导入".to_string();
                acct.last_error = Some(msg.clone());
                let _ = self.upsert_account(provider, acct.clone(), false);
                return Err(msg);
            }
            // 非强刷：不标红（可能只是导入的纯 access_token，不一定需要重新登录）。
            return Ok(());
        };

        let refreshed: Result<(), String> = match provider {
            "workbuddy" | "workbuddy_intl" => {
                let region = if provider == "workbuddy_intl" {
                    WorkBuddyRegion::Intl
                } else {
                    WorkBuddyRegion::Cn
                };
                match workbuddy::refresh_workbuddy_token(&client, region, &rt).await {
                    Ok((at, new_rt, exp)) => {
                        acct.access_token = at;
                        if let Some(r) = new_rt {
                            acct.refresh_token = Some(r);
                        }
                        // v0.2.666：按上游 expiresIn 写 expires_at（缺失回落保守 3600s），饱和加法防溢出。
                        acct.expires_at = Some(expires_at_after(
                            now,
                            exp.unwrap_or(workbuddy::WB_DEFAULT_EXPIRES_IN),
                        ));
                        Ok(())
                    }
                    Err(e) => Err(e),
                }
            }
            "trae" => {
                // v0.2.666：刷新签名必须使用登录时保存的 DeviceCredential；缺失或字段为空时
                // 返回可判定的 [fatal] 明确错误（由下面统一记账并标 needs_relogin），不再伪造设备。
                let dev_res: Result<DeviceCredential, String> = match acct.device.clone() {
                    Some(d) if !trae_auth::v666_device_credential_missing(&d) => Ok(d),
                    _ => Err(
                        "[fatal] Trae 缺少 DeviceCredential（设备凭据），无法签名刷新，请重新登录 Trae"
                            .into(),
                    ),
                };
                match dev_res {
                    Ok(dev) => match trae_auth::refresh_trae_token(&client, &rt, &dev).await {
                        Ok((at, new_rt, uid, exp)) => {
                            acct.access_token = at;
                            if let Some(r) = new_rt {
                                acct.refresh_token = Some(r);
                            }
                            if uid.is_some() {
                                acct.user_id = uid;
                            }
                            acct.device = Some(dev);
                            // v0.2.666：按上游 expiresIn 写 expires_at（缺失回落保守 3600s，不再写死 6 小时）。
                            acct.expires_at = Some(expires_at_after(
                                now,
                                exp.unwrap_or(trae_auth::TRAE_DEFAULT_EXPIRES_IN),
                            ));
                            Ok(())
                        }
                        Err(e) => Err(e),
                    },
                    Err(e) => Err(e),
                }
            }
            "codex" => refresh_codex_token(&client, acct, &rt, now).await,
            "gemini" => refresh_google_token(&client, acct, &rt, now).await,
            "qoder" => {
                // v0.2.671：空白 account_id 也视为缺失，生成 UUID 而不是把空串写进 Cosy-MachineId。
                let mid = v671_qoder_machine_id(acct.account_id.as_deref());
                match extra_providers::qoder_refresh_with_rt(&client, &rt, &mid).await {
                    Ok((at, new_rt, exp)) => {
                        acct.access_token = at;
                        if let Some(r) = new_rt {
                            acct.refresh_token = Some(r);
                        }
                        if let Some(e) = exp {
                            acct.expires_at = Some(e);
                        } else {
                            // v0.2.666：刷新响应缺过期时间时保守回落 3600s。
                            acct.expires_at = Some(expires_at_after(now, 3600));
                        }
                        // v0.2.634：把本次使用的 machine_id 回写到 account_id，后续刷新复用同一设备。
                        acct.account_id = Some(mid.clone());
                        Ok(())
                    }
                    Err(e) => Err(e),
                }
            }
            _ => {
                // claude / codearts / doubao 等暂未接入自动刷新：强刷明确报错并标记需重新登录；
                // 后台扫描遇到临期只记原因、返回 Ok 避免每轮空转。
                let reason = format!("提供商 {provider} 暂不支持自动刷新，请重新登录或导入新 Token");
                if force {
                    acct.needs_relogin = true;
                    acct.relogin_reason = Some(reason.clone());
                    acct.refresh_fails = acct.refresh_fails.saturating_add(1);
                    acct.last_error = Some(reason.clone());
                    let _ = self.upsert_account(provider, acct.clone(), false);
                    return Err(reason);
                }
                if near_exp {
                    // v0.2.634：同值不重复写盘，避免后台每轮 tick 空转。
                    let reason = "token 临期且不支持自动刷新";
                    if acct.relogin_reason.as_deref() != Some(reason) {
                        acct.relogin_reason = Some(reason.into());
                        let _ = self.upsert_account(provider, acct.clone(), false);
                    }
                } else if acct.relogin_reason.is_none() {
                    // v0.2.666：未临期也写入明确原因，提示该 provider 不支持自动刷新。
                    acct.relogin_reason = Some(format!(
                        "提供商 {provider} 暂不支持自动刷新，到期后请重新登录或导入新 Token"
                    ));
                    let _ = self.upsert_account(provider, acct.clone(), false);
                }
                return Ok(());
            }
        };

        if let Err(e) = refreshed {
            let _ = self.record_refresh_failure(provider, acct, &e);
            return Err(e);
        }

        self.mark_refreshed(provider, acct, now);
        Ok(())
    }

    /// 刷新失败统一记账（纯状态修改 + 落盘）：`refresh_fails += 1`；错误属于
    /// `invalid_grant` / `refresh_token` 失效 / 401 / 403 等不可恢复类时标记 `needs_relogin`。
    fn record_refresh_failure(&self, provider: &str, acct: &mut SubAccount, err: &str) -> String {
        apply_refresh_failure(acct, err);
        let _ = self.upsert_account(provider, acct.clone(), false);
        err.to_string()
    }

    /// 刷新成功统一收尾：清错误/冷却/失败计数，记录续期时间并落盘。
    fn mark_refreshed(&self, provider: &str, acct: &mut SubAccount, now: u64) {
        acct.renewed_at = Some(now);
        acct.refresh_fails = 0;
        acct.needs_relogin = false;
        acct.relogin_reason = None;
        acct.last_error = None;
        acct.cooldown_until = 0;
        let _ = self.upsert_account(provider, acct.clone(), false);
    }

    /// 对指定账号执行一次（强）刷新，供管理接口按 id 精确刷新。
    ///
    /// 返回 `Ok(None)` 表示未找到账号（供应商不存在或 id 不匹配）；
    /// `Ok(Some((expires_at, access_token)))` 表示刷新成功后的最新凭据；
    /// `Err(e)` 为上游/配置的真实错误信息。
    pub async fn refresh_account(
        &self,
        http: &HttpPool,
        provider: &str,
        id: &str,
        force: bool,
    ) -> Result<Option<(Option<u64>, String)>, String> {
        let data = self.load_or_read();
        let Some(mut acct) = data
            .providers
            .get(provider)
            .and_then(|p| p.accounts.iter().find(|a| a.id == id))
            .cloned()
        else {
            return Ok(None);
        };
        self.ensure_valid_token(http, provider, &mut acct, force).await?;
        Ok(Some((acct.expires_at, acct.access_token.clone())))
    }

    /// 后台维护仅在 `any_enabled() == true` 时刷新临期 token，关闭状态零成本跳过。
    ///
    /// 目标账号：
    /// - 供应商与账号均已启用，`access_token` 非空，且未标记 `needs_relogin`
    /// - `expires_at` 已临近（<= now + 300s），或者「带 refresh_token 且从未续期 / 距上次续期 >= 6h」
    ///
    /// 并发保护：通过 `refresh_guard` 原子抢占，上一轮未结束时本轮直接跳过。
    pub async fn refresh_due_accounts(&self, http: &HttpPool) {
        if !self.any_enabled() {
            return;
        }
        if self
            .refresh_guard
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            tracing::debug!("subscription refresh: previous round still running, skip this tick");
            return;
        }
        // 用内部 async 块保证任何返回路径都会释放守卫（不依赖 panic/unwind）。
        let summary = self.refresh_due_accounts_inner(http).await;
        self.refresh_guard.store(false, Ordering::Release);
        if let Some((checked, refreshed, failed)) = summary {
            if checked > 0 {
                tracing::info!(
                    checked,
                    refreshed,
                    failed,
                    "subscription refresh round finished"
                );
            }
        }
    }

    async fn refresh_due_accounts_inner(&self, http: &HttpPool) -> Option<(usize, usize, usize)> {
        let targets: Vec<(String, SubAccount)> = {
            let guard = self.state.read();
            let Some(data) = guard.as_ref() else {
                return None;
            };
            let now = now_epoch_secs();
            let mut out = Vec::new();
            for (pid, p) in &data.providers {
                if !p.enabled {
                    continue;
                }
                for a in &p.accounts {
                    if account_due_for_refresh(a, now) {
                        out.push((pid.clone(), a.clone()));
                    }
                }
            }
            out
        };
        // v0.2.666：有界并发（4）刷新目标账号；每个账号内部再由 `ensure_valid_token` 的
        // per-account 异步锁与请求路径 `ensure_valid_token(force)` 串行化，避免并发刷新竞态。
        const REFRESH_CONCURRENCY: usize = 4;
        let outcomes: Vec<(bool, bool)> = stream::iter(targets)
            .map(move |(pid, mut acct)| async move {
                let before_renewed = acct.renewed_at;
                let before_reason = acct.relogin_reason.clone();
                let before_fails = acct.refresh_fails;
                match self.ensure_valid_token(http, &pid, &mut acct, false).await {
                    Ok(()) => {
                        // 只有续期时间真的被推进才算 refreshed（不支持自动刷新的 provider 非强刷会原样返回 Ok）。
                        if acct.renewed_at != before_renewed {
                            tracing::info!(
                                provider = %pid,
                                account = %acct.id,
                                expires_at = ?acct.expires_at,
                                "subscription token refreshed"
                            );
                            (true, false)
                        } else if acct.relogin_reason != before_reason
                            || acct.refresh_fails != before_fails
                        {
                            tracing::warn!(
                                provider = %pid,
                                account = %acct.id,
                                reason = ?acct.relogin_reason,
                                "subscription token not refreshed"
                            );
                            (false, true)
                        } else {
                            tracing::debug!(
                                provider = %pid,
                                account = %acct.id,
                                "subscription token refresh skipped"
                            );
                            (false, false)
                        }
                    }
                    Err(e) => {
                        tracing::warn!(
                            provider = %pid,
                            account = %acct.id,
                            error = %e,
                            "subscription token refresh failed"
                        );
                        (false, true)
                    }
                }
            })
            .buffer_unordered(REFRESH_CONCURRENCY)
            .collect()
            .await;
        let checked = outcomes.len();
        let refreshed = outcomes.iter().filter(|(r, _)| *r).count();
        let failed = outcomes.iter().filter(|(_, f)| *f).count();
        Some((checked, refreshed, failed))
    }
}

/// v0.2.671：Qoder 刷新使用的 machine_id 归一（纯函数）。
/// 复用已有非空白 account_id（去首尾空白）；缺失/空白时生成新的 UUID，
/// 避免把空字符串写进 `Cosy-MachineId` 并回写成空 account_id。
pub(crate) fn v671_qoder_machine_id(existing: Option<&str>) -> String {
    existing
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(extra_providers::uuid_v4_hyphenated)
}

/// v0.2.666：该 provider 是否已接入自动刷新（供 `ensure_valid_token` 区分不支持自动刷新的池）。
pub(crate) fn v666_provider_has_auto_refresh(provider: &str) -> bool {
    matches!(
        provider,
        "workbuddy" | "workbuddy_intl" | "trae" | "codex" | "gemini" | "qoder" | "copilot"
    )
}

/// v0.2.678：判断豆包账号凭据是否为 Cookie 会话（含 sessionid/sessionid_ss 或分号多字段）。
/// 裸 token（旧版 `tok-...` 测试样本）不算 Cookie，仍走「不支持自动刷新」旧分支保持兼容。
pub(crate) fn v678_doubao_is_cookie_credential(token: &str) -> bool {
    let t = token.trim();
    if t.is_empty() {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    let body = lower
        .strip_prefix("cookie:")
        .map(str::trim)
        .unwrap_or(lower.as_str());
    if body.contains("sessionid=") || body.contains("sessionid_ss=") || body.split(';').count() > 1 {
        return true;
    }
    body.split(';').any(|seg| {
        seg.trim()
            .split_once('=')
            .is_some_and(|(k, _)| {
                let k = k.trim();
                k == "sessionid" || k == "sessionid_ss"
            })
    })
}

/// 后台续期目标判定（纯函数，便于单测）：
/// 已启用、access_token 非空、未标记 needs_relogin，并且满足以下之一：
/// - `expires_at` 已进入 300s 窗口；
/// - 带 `refresh_token` 且从未续期（`renewed_at == None`）或距上次续期已满 6 小时。
pub(crate) fn account_due_for_refresh(a: &SubAccount, now: u64) -> bool {
    // v0.2.676：仅空白字符的 access_token 同样视为缺失，避免为空凭据反复触发刷新。
    if !a.enabled || a.access_token.trim().is_empty() || a.needs_relogin {
        return false;
    }
    // v0.2.634：已标记「临期且不支持自动刷新」的账号不再每轮重复扫描。
    if a.relogin_reason.as_deref() == Some("token 临期且不支持自动刷新") {
        return false;
    }
    if a.expires_at.is_some_and(|exp| exp <= now.saturating_add(300)) {
        return true;
    }
    let has_rt = a.refresh_token.as_ref().is_some_and(|s| !s.trim().is_empty());
    if has_rt && a.renewed_at.is_none_or(|t| now.saturating_sub(t) >= 6 * 3600) {
        return true;
    }
    false
}

/// v0.2.666：按词边界匹配 ASCII token（前后不能是 ASCII 字母/数字/下划线）。
/// 用于避免把 `401` 误匹配进 `1401`、或把 `expired` 误匹配进无关短语。
fn v666_has_word_token(lower: &str, token: &str) -> bool {
    let bytes = lower.as_bytes();
    let tb = token.as_bytes();
    if tb.is_empty() {
        return false;
    }
    let mut start = 0usize;
    while start + tb.len() <= lower.len() {
        let Some(rel) = lower[start..].find(token) else {
            break;
        };
        let i = start + rel;
        let before_ok = i == 0 || {
            let b = bytes[i - 1];
            !(b.is_ascii_alphanumeric() || b == b'_')
        };
        let after_ok = i + tb.len() >= lower.len() || {
            let b = bytes[i + tb.len()];
            !(b.is_ascii_alphanumeric() || b == b'_')
        };
        if before_ok && after_ok {
            return true;
        }
        // 前进一个完整 UTF-8 字符，保证后续切片始终落在字符边界上。
        start = i + lower[i..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

/// 刷新失败是否属于「refresh_token 已失效、必须重新登录」类不可恢复错误（纯函数）。
///
/// v0.2.666：优先识别结构化标记 `[fatal]` / `[retryable]`（由 WorkBuddy/Trae 刷新器产出），
/// 其余按短语/词边界匹配；**移除了危险的裸 `expired` 与裸 `401` 子串匹配**。
pub(crate) fn refresh_error_is_fatal(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    if lower.contains("[fatal]") {
        return true;
    }
    if lower.contains("[retryable]") {
        return false;
    }
    const FATAL_PHRASES: [&str; 22] = [
        "invalid_grant",
        "invalid_token",
        "expired_token",
        "token_expired",
        "refresh token invalid",
        "refresh_token invalid",
        "invalid refresh token",
        "refresh token expired",
        "refresh_token expired",
        "refresh_token_expired",
        "access_denied",
        // v0.2.671：与 WorkBuddy / Trae / Qoder 致命词表对齐。
        "invalid token",
        "token invalid",
        "已被撤销",
        "设备凭据",
        "refresh_token 已失效",
        "refresh token 已失效",
        "refresh_token 已过期",
        "refresh token 已过期",
        "刷新令牌已失效",
        "缺少 refresh_token",
        "未携带 refresh_token",
    ];
    if FATAL_PHRASES.iter().any(|p| lower.contains(p)) {
        return true;
    }
    const FATAL_WORDS: [&str; 9] = [
        "unauthorized",
        "revoked",
        "12153",
        "20101",
        "401",
        "403",
        "devicecredential",
        "device_credential",
        "device credential",
    ];
    FATAL_WORDS
        .iter()
        .any(|w| v666_has_word_token(&lower, w))
}

/// 从上游错误文本提炼一条简短、可直接展示给用户的重新登录原因（纯函数）。
pub(crate) fn short_relogin_reason(err: &str) -> String {
    let lower = err.to_ascii_lowercase();
    if lower.contains("invalid_grant") {
        return "refresh_token 已失效（invalid_grant），请重新登录".into();
    }
    if v666_has_word_token(&lower, "12153") {
        return "WorkBuddy refresh_token 已失效（12153），请重新登录".into();
    }
    if v666_has_word_token(&lower, "20101") {
        return "Trae refresh_token 已失效（20101），请重新登录".into();
    }
    if v666_has_word_token(&lower, "401") || lower.contains("unauthorized") {
        return "refresh_token 未授权（401），请重新登录".into();
    }
    if v666_has_word_token(&lower, "403") {
        return "refresh_token 被拒绝（403），请重新登录".into();
    }
    if lower.contains("devicecredential")
        || lower.contains("device_credential")
        || lower.contains("device credential")
        || lower.contains("设备凭据")
    {
        return "缺少设备凭据（DeviceCredential），请重新登录".into();
    }
    if lower.contains("revoked") {
        return "refresh_token 已被撤销（revoked），请重新登录".into();
    }
    if lower.contains("invalid_token")
        || lower.contains("expired_token")
        || lower.contains("token_expired")
        || lower.contains("refresh_token")
        || lower.contains("refresh token")
    {
        return "refresh_token 已失效，请重新登录".into();
    }
    let prefix = "刷新失败，请重新登录：";
    let clipped: String = err
        .chars()
        .take(120usize.saturating_sub(prefix.chars().count()))
        .collect();
    format!("{prefix}{clipped}")
}

/// 刷新失败统一记账（纯状态修改）：累加 `refresh_fails`、记录 `last_error`，
/// 错误属于不可恢复类时置 `needs_relogin` + `relogin_reason`。不触碰 IO，绝不 panic。
pub(crate) fn apply_refresh_failure(acct: &mut SubAccount, err: &str) {
    acct.refresh_fails = acct.refresh_fails.saturating_add(1);
    acct.last_error = Some(err.to_string());
    if refresh_error_is_fatal(err) {
        acct.needs_relogin = true;
        acct.relogin_reason = Some(short_relogin_reason(err));
    }
}

/// `now + expires_in` 的饱和版本（epoch 秒）。
///
/// v0.2.542：旧写法在多处 `now + expires_in`（`expires_in` 来自上游 JSON，理论上
/// 可被写成 u64::MAX；或 now 异常极大）会溢出 panic / 回绕到过去导致 token 立刻
/// 被判过期反复刷新。正常时间戳下返回值与 `now + expires_in` 逐位相同。
pub(crate) fn expires_at_after(now: u64, expires_in: u64) -> u64 {
    now.saturating_add(expires_in)
}

/// v0.2.550：OAuth/Device 回调响应体的 `expires_in` 统一经 `expires_at_after` 饱和加法，
/// 避免极端 `expires_in`（如 u64::MAX）在 `now + s` 处溢出 panic / 回绕到过去；
/// 常规值下与旧写法逐位相同；字段缺失/非 u64 仍返回 None。
fn oauth_expires_at(v: &Value, now: u64) -> Option<u64> {
    v.get("expires_in")
        .and_then(Value::as_u64)
        .map(|s| expires_at_after(now, s))
}

/// v0.2.666：登录/刷新完成后的 `expires_at` 统一计算：
/// 解析上游 `expires_in` / `expiresIn`（正整数或纯数字字符串，仅接受 > 0）；
/// 缺失 / 0 / 非法时保守回落 3600 秒（位于 1800–3600s 区间），并统一走饱和加法防溢出。
pub(crate) fn v666_login_expires_at(v: &Value, now: u64) -> u64 {
    const FALLBACK_IN: u64 = 3600;
    for key in ["expires_in", "expiresIn", "ExpiresIn", "expires_in_seconds"] {
        let Some(raw) = v.get(key) else {
            continue;
        };
        let parsed = raw.as_u64().or_else(|| {
            raw.as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|s| s.parse::<u64>().ok())
        });
        if let Some(n) = parsed.filter(|n| *n > 0) {
            return expires_at_after(now, n);
        }
    }
    expires_at_after(now, FALLBACK_IN)
}

/// v0.2.673：从 JSON 提取非空字符串（trim 后非空）。用于 refresh_token / access_token 等凭据字段，
/// 空白值一律视为缺失，避免写入空令牌或覆盖已有可用令牌。
pub(crate) fn v673_pick_nonempty_str(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// v0.2.673：OAuth 刷新响应解析失败（非 JSON）时的结构化错误。
/// 401/403 标 `[fatal]`，其余（网络抖动/5xx/HTML 错误页等）标 `[retryable]`；保留状态码并裁剪细节。
pub(crate) fn v673_oauth_refresh_parse_error(status: u16, op: &str, err: &str) -> String {
    let tag = if status == 401 || status == 403 {
        "fatal"
    } else {
        "retryable"
    };
    let clipped: String = err.trim().chars().take(160).collect();
    format!("{op} refresh 响应非 JSON ({status}, [{tag}]): {clipped}")
}

/// v0.2.673：过期时间归一 —— `Some(0)` 是无效值（会导致登录后立即临期），归一为 None。
/// 其余值原样保留，不改变既有过期判定语义。
pub(crate) fn v673_sanitize_expires_at(exp: Option<u64>) -> Option<u64> {
    exp.filter(|e| *e > 0)
}

/// v0.2.674：Codex / Google OAuth 刷新收到非 2xx JSON 响应时的结构化错误。
/// 0 / 429 / 5xx 一律 `[retryable]`（即使正文回显 invalid_grant 也不误标需重登）；
/// 401/403 或正文含 refresh token 失效关键词时 `[fatal]`；正文裁剪到 200 字符。
pub(crate) fn v674_oauth_refresh_http_error(status: u16, op: &str, v: &Value) -> String {
    let body = v.to_string();
    let lower = body.to_ascii_lowercase();
    const FATAL_PHRASES: [&str; 24] = [
        "invalid_grant",
        "invalid_token",
        "expired_token",
        "token_expired",
        "refresh_token_expired",
        "invalid token",
        "token invalid",
        "invalid refresh token",
        "refresh token invalid",
        "refresh_token invalid",
        "refresh token expired",
        "refresh_token expired",
        "revoked",
        "access_denied",
        "unauthorized",
        "已失效",
        "已过期",
        "已被撤销",
        "设备凭据",
        "devicecredential",
        "device_credential",
        "device credential",
        "缺少 refresh_token",
        "未携带 refresh_token",
    ];
    let transient = status == 0 || status == 429 || (500..600).contains(&status);
    let fatal = !transient
        && (status == 401 || status == 403 || FATAL_PHRASES.iter().any(|p| lower.contains(p)));
    let tag = if fatal { "fatal" } else { "retryable" };
    let clipped: String = body.trim().chars().take(200).collect();
    format!("{op} refresh 被拒绝 ({status}, [{tag}]): {clipped}")
}

/// v0.2.675：Codex / Google OAuth 刷新收到 2xx JSON 响应时的统一解析（纯函数）。
/// - 响应带显式 `error` / `error_description` 字段（即使残留 access_token）时不当成功，
///   复用 `v674_oauth_refresh_http_error` 的致命词分类：命中致命词 `[fatal]`，其余 `[retryable]`；
/// - 缺少 access_token（缺失 / 空白 / 非字符串）时返回带 `[retryable]` 的结构化错误并裁剪正文；
/// - 正常返回 trim 后的 access_token。
pub(crate) fn v675_oauth_refresh_success_token(status: u16, op: &str, v: &Value) -> Result<String, String> {
    let err_present = ["error", "error_description"].iter().any(|k| match v.get(*k) {
        Some(Value::String(s)) => !s.trim().is_empty(),
        Some(Value::Object(m)) => !m.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        _ => false,
    });
    if err_present {
        return Err(v674_oauth_refresh_http_error(status, op, v));
    }
    v673_pick_nonempty_str(v, "access_token").ok_or_else(|| {
        let body = v.to_string();
        let clipped: String = body.trim().chars().take(200).collect();
        format!("{op} refresh 未返回 access_token ({status}, [retryable]): {clipped}")
    })
}

/// v0.2.676：OAuth 登录回调交换收到非 JSON 响应时的结构化错误（保留状态码与致命性标签）。
pub(crate) fn v676_oauth_exchange_non_json(status: u16, op: &str, err: &str) -> String {
    let body = Value::String(err.to_string());
    v674_oauth_refresh_http_error(status, op, &body)
}

/// v0.2.676：OAuth 登录回调交换结果的统一校验（纯函数）：
/// 非 2xx 按 HTTP 业务错误分类；2xx 带 error 字段不当成功；access_token 必须 trim 后非空；
/// 返回 `(access_token, refresh_token)`，缺省 refresh_token 时返回空字符串。
pub(crate) fn v676_oauth_exchange_result(
    status: u16,
    op: &str,
    v: &Value,
) -> Result<(String, String), String> {
    if !(200..300).contains(&status) {
        return Err(v674_oauth_refresh_http_error(status, op, v));
    }
    let at = v675_oauth_refresh_success_token(status, op, v)?;
    let rt = v673_pick_nonempty_str(v, "refresh_token").unwrap_or_default();
    Ok((at, rt))
}

/// Codex OAuth refresh_token 换新 access_token。
async fn refresh_codex_token(
    client: &reqwest::Client,
    acct: &mut SubAccount,
    rt: &str,
    now: u64,
) -> Result<(), String> {
    let mut req = client
        .post(CODEX_TOKEN_URL)
        .header("originator", "codex_cli_rs");
    for (k, val) in
        v666_sub_browser_headers("https://auth.openai.com", "https://auth.openai.com/")
    {
        req = req.header(k, val);
    }
    let resp = req
        .json(&json!({
            "client_id": CODEX_CLIENT_ID,
            "grant_type": "refresh_token",
            "refresh_token": rt,
            "scope": "openid profile email",
        }))
        .send()
        .await
        .map_err(|e| format!("Codex refresh 失败: {e}"))?;
    let status = resp.status();
    // v0.2.673：非 JSON 响应（如 401/403 HTML 错误页）保留状态码并标注 [fatal]/[retryable]，
    // 避免 401 被当成可重试错误无限重试。
    let v: Value = resp.json().await.map_err(|e| {
        v673_oauth_refresh_parse_error(status.as_u16(), "Codex", &e.to_string())
    })?;
    if !status.is_success() {
        return Err(v674_oauth_refresh_http_error(status.as_u16(), "Codex", &v));
    }
    // v0.2.675：2xx 带显式 error 字段或缺失 access_token 时统一结构化报错并裁剪正文。
    acct.access_token = v675_oauth_refresh_success_token(status.as_u16(), "Codex", &v)?;
    // v0.2.673：空/空白 refresh_token 不覆盖已有值，避免把可用轮换令牌抹成空串。
    if let Some(nr) = v673_pick_nonempty_str(&v, "refresh_token") {
        acct.refresh_token = Some(nr);
    }
    // v0.2.666：`expires_in` / `expiresIn` 统一解析（缺失按 3600s 兜底，饱和加法）。
    acct.expires_at = Some(v666_login_expires_at(&v, now));
    Ok(())
}

/// Google OAuth refresh_token 换新 access_token（Gemini CLI 订阅）。
async fn refresh_google_token(
    client: &reqwest::Client,
    acct: &mut SubAccount,
    rt: &str,
    now: u64,
) -> Result<(), String> {
    let mut req = client.post(GOOGLE_TOKEN_URL);
    for (k, val) in
        v666_sub_browser_headers("https://accounts.google.com", "https://accounts.google.com/")
    {
        req = req.header(k, val);
    }
    let resp = req
        .form(&[
            ("client_id", GEMINI_CLIENT_ID),
            ("client_secret", GEMINI_CLIENT_SECRET),
            ("grant_type", "refresh_token"),
            ("refresh_token", rt),
        ])
        .send()
        .await
        .map_err(|e| format!("Google refresh 失败: {e}"))?;
    let status = resp.status();
    // v0.2.673：同 Codex 分支，非 JSON 响应保留状态码并做 fatal/retryable 分类。
    let v: Value = resp.json().await.map_err(|e| {
        v673_oauth_refresh_parse_error(status.as_u16(), "Google", &e.to_string())
    })?;
    if !status.is_success() {
        return Err(v674_oauth_refresh_http_error(status.as_u16(), "Google", &v));
    }
    // v0.2.675：同 Codex 分支，2xx 业务错误 / 缺 token 统一结构化分类。
    acct.access_token = v675_oauth_refresh_success_token(status.as_u16(), "Google", &v)?;
    // v0.2.673：上游若轮换 refresh_token 则保留新值；缺失/空白时保持旧值。
    if let Some(nr) = v673_pick_nonempty_str(&v, "refresh_token") {
        acct.refresh_token = Some(nr);
    }
    // v0.2.666：同 Codex 分支，统一解析 expires_in / expiresIn（缺失 3600s 兜底）。
    acct.expires_at = Some(v666_login_expires_at(&v, now));
    if acct.project_id.is_none() {
        acct.project_id = fetch_codeassist_project(client, &acct.access_token).await;
    }
    Ok(())
}

async fn bind_loopback_with_preferred(preferred: u16) -> Result<(tokio::net::TcpListener, u16), String> {
    if preferred != 0 {
        if let Ok(l) = tokio::net::TcpListener::bind(("127.0.0.1", preferred)).await {
            if let Ok(addr) = l.local_addr() {
                return Ok((l, addr.port()));
            }
        }
    }
    let l = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| format!("绑定本地回调端口失败: {e}"))?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    Ok((l, port))
}

async fn fetch_github_login(client: &reqwest::Client, tok: &str) -> Option<String> {
    let resp = client
        .get("https://api.github.com/user")
        .header("authorization", format!("token {tok}"))
        .header("user-agent", "RelayGateway/1.0")
        .send()
        .await
        .ok()?;
    let v: Value = resp.json().await.ok()?;
    v.get("login").and_then(Value::as_str).map(str::to_string)
}

async fn fetch_google_email(client: &reqwest::Client, tok: &str) -> Option<String> {
    let resp = client
        .get(GOOGLE_USERINFO_URL)
        .header("authorization", format!("Bearer {tok}"))
        .send()
        .await
        .ok()?;
    let v: Value = resp.json().await.ok()?;
    v.get("email").and_then(Value::as_str).map(str::to_string)
}

pub async fn fetch_codeassist_project(client: &reqwest::Client, tok: &str) -> Option<String> {
    let resp = client
        .post(format!("{CODEASSIST_PROD}/v1internal:loadCodeAssist"))
        .header("authorization", format!("Bearer {tok}"))
        .header("user-agent", "GeminiCLI/0.19.0 google-api-nodejs-client/10.3.0")
        .json(&json!({
            "metadata": {
                "ideType": "IDE_UNSPECIFIED",
                "platform": "PLATFORM_UNSPECIFIED",
                "pluginType": "GEMINI"
            }
        }))
        .send()
        .await
        .ok()?;
    let v: Value = resp.json().await.ok()?;
    v.get("cloudaicompanionProject")
        .and_then(Value::as_str)
        .or_else(|| v.pointer("/cloudaicompanionProject/id").and_then(Value::as_str))
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn decode_jwt_claims(jwt: &str) -> Option<Value> {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;
    let seg = jwt.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD
        .decode(seg)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(seg))
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn extract_chatgpt_account_id_from_jwt(jwt: &str) -> Option<String> {
    let c = decode_jwt_claims(jwt)?;
    c.pointer("/https:~1~1api.openai.com~1auth/chatgpt_account_id")
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn extract_email_from_jwt(jwt: &str) -> Option<String> {
    let c = decode_jwt_claims(jwt)?;
    c.get("email")
        .or_else(|| c.get("name"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// 将 Codex ChatGPT `/backend-api/codex/responses` 所需的 Chat -> Responses 请求转换出来。
pub fn build_codex_responses_body(openai_body: &Value, model: &str) -> Value {
    let mut input = Vec::new();
    let mut instructions = String::new();
    if let Some(Value::Array(msgs)) = openai_body.get("messages") {
        for m in msgs {
            let role = m.get("role").and_then(Value::as_str).unwrap_or("user");
            let text = match m.get("content") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Array(arr)) => arr
                    .iter()
                    .filter_map(|b| b.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => String::new(),
            };
            if role == "system" || role == "developer" {
                if !instructions.is_empty() {
                    instructions.push('\n');
                }
                instructions.push_str(&text);
            } else {
                input.push(json!({
                    "role": role,
                    "content": [{ "type": if role == "assistant" { "output_text" } else { "input_text" }, "text": text }]
                }));
            }
        }
    }
    json!({
        "model": model,
        "instructions": if instructions.is_empty() { "You are a helpful coding assistant.".to_string() } else { instructions },
        "input": input,
        "stream": true,
        "store": false,
    })
}

/// 将 Gemini / Code Assist request 打包为 `{model, project, request}` 信封。
pub fn build_codeassist_envelope(openai_body: &Value, model: &str, project_id: &str) -> Value {
    let mut system_parts = Vec::new();
    let mut contents = Vec::new();
    if let Some(Value::Array(msgs)) = openai_body.get("messages") {
        for m in msgs {
            let role = m.get("role").and_then(Value::as_str).unwrap_or("user");
            let text = match m.get("content") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Array(arr)) => arr
                    .iter()
                    .filter_map(|b| b.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => String::new(),
            };
            if role == "system" || role == "developer" {
                system_parts.push(json!({ "text": text }));
            } else {
                let g_role = if role == "assistant" { "model" } else { "user" };
                contents.push(json!({
                    "role": g_role,
                    "parts": [{ "text": text }]
                }));
            }
        }
    }
    let mut req = json!({ "contents": contents });
    if !system_parts.is_empty() {
        req["systemInstruction"] = json!({ "role": "user", "parts": system_parts });
    }
    if let Some(max_tok) = openai_body.get("max_tokens").and_then(Value::as_u64) {
        req["generationConfig"] = json!({ "maxOutputTokens": max_tok });
    }
    json!({
        "model": model,
        "project": project_id,
        "request": req,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazy_store_zero_memory_when_disabled() {
        let dir = std::env::temp_dir().join(format!("gw_sub_test_{}", random_hex(8)));
        let _ = std::fs::create_dir_all(&dir);
        let store = SubStore::open_lazy(&dir);
        assert!(!store.any_enabled());
        assert!(store.state.read().is_none());
        assert!(store.exposed_models().is_empty());
        assert!(store.resolve_provider_for_model("wb/glm-4.7").is_none());

        store
            .upsert_account(
                "workbuddy",
                SubAccount {
                    id: String::new(),
                    label: "wb_test".into(),
                    enabled: true,
                    access_token: "tok_1234567890".into(),
                    refresh_token: None,
                    expires_at: None,
                    user_id: None,
                    account_id: None,
                    enterprise_id: None,
                    domain: None,
                    project_id: None,
                    device: None,
                    proxy: None,
                    base_url_override: None,
                    ok_count: 0,
                    fail_count: 0,
                    cooldown_until: 0,
                    last_error: None, tags: Vec::new(),
                    needs_relogin: false,
                    relogin_reason: None,
                    refresh_fails: 0,
                    renewed_at: None,
                },
                true,
            )
            .unwrap();
        assert!(store.any_enabled());
        assert!(store.state.read().is_some());
        assert_eq!(
            store.resolve_provider_for_model("wb/glm-4.7"),
            Some(("workbuddy", "glm-4.7".into()))
        );

        // 关掉后内存立即释放回 None
        store.toggle_provider("workbuddy", false).unwrap();
        assert!(!store.any_enabled());
        assert!(store.state.read().is_none());
        assert!(store.resolve_provider_for_model("wb/glm-4.7").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn acct(label: &str, token: &str) -> SubAccount {
        SubAccount {
            label: label.into(),
            access_token: token.into(),
            ..SubAccount::default()
        }
    }

    #[test]
    fn import_batch_writes_once_and_merges() {
        let dir = std::env::temp_dir().join(format!("gw_sub_imp_{}", random_hex(8)));
        let _ = std::fs::create_dir_all(&dir);
        let store = SubStore::open_lazy(&dir);
        let file = dir.join("subscriptions.json");
        // 冷启动：关闭状态下连文件都不该存在
        assert!(!file.exists());

        let mut incoming = SubStoreFile::default();
        let cfg = incoming.providers.entry("workbuddy".into()).or_default();
        cfg.enabled = true;
        cfg.accounts = vec![
            acct("wb_a", "tok_a_1234567890"),
            acct("wb_b", "tok_b_1234567890"),
            // 空 token 必须被过滤掉（这是导入脏数据的常见形态）
            acct("wb_empty", "   "),
        ];
        // 未知 provider 整块跳过
        incoming
            .providers
            .entry("no_such_pool".into())
            .or_default()
            .accounts
            .push(acct("bad", "tok_bad_1234567890"));

        let n = store.import_batch(incoming.clone(), true).unwrap();
        assert_eq!(n, 2, "只应导入 2 条有效账号");
        assert!(store.any_enabled(), "auto_enable 应把池打开");
        // 一条命令之后磁盘上就该有内容（而不是 N 个中间态）
        let text = std::fs::read_to_string(&file).unwrap();
        let saved: SubStoreFile = serde_json::from_str(&text).unwrap();
        assert_eq!(saved.providers["workbuddy"].accounts.len(), 2);
        assert!(saved.providers["workbuddy"].enabled);
        assert!(!saved.providers.contains_key("no_such_pool"));

        // 同一个文件再导入一次：按 label 合并，不能变成 4 条
        let n2 = store.import_batch(incoming, true).unwrap();
        assert_eq!(n2, 2);
        let saved: SubStoreFile =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(
            saved.providers["workbuddy"].accounts.len(),
            2,
            "重复导入必须按 label 合并而不是累加"
        );

        // 全空条目：不写盘、不报错。上面已有关掉池的清理分支，
        // 这里只是确认 count == 0 时不会把文件写成空壳。
        let empty = SubStoreFile::default();
        assert_eq!(store.import_batch(empty, false).unwrap(), 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- §4.427：subscriptions.rs 三个纯测试直测 provider 常量/meta/token_tail/SubAccount serde、SubStore 懒加载/落盘/账号维护、exposed_models/resolve/pick/record_outcome 与 JWT/Codex/CodeAssist 构造 ----
    fn sub_tmp_dir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "gw_sub_4427_{}_{}_{}",
            tag,
            std::process::id(),
            random_hex(8)
        ))
    }

    fn sub_full(id: &str, label: &str, token: &str) -> SubAccount {
        SubAccount {
            id: id.to_string(),
            label: label.to_string(),
            access_token: token.to_string(),
            ..SubAccount::default()
        }
    }

    fn sub_jwt(claims: &Value) -> String {
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use base64::Engine as _;
        format!(
            "{}.{}.sig",
            URL_SAFE_NO_PAD.encode(b"{\"alg\":\"none\"}"),
            URL_SAFE_NO_PAD.encode(claims.to_string().as_bytes())
        )
    }

    #[test]
    fn provider_constants_meta_token_tail_and_subaccount_serde_edges() {
        assert_eq!(CODEX_CLIENT_ID, "app_EMoamEEZ73f0CkXaXp7hrann");
        assert_eq!(
            CODEX_AUTHORIZE_URL,
            "https://auth.openai.com/oauth/authorize"
        );
        assert_eq!(CODEX_TOKEN_URL, "https://auth.openai.com/oauth/token");
        assert_eq!(
            CODEX_DEVICE_USERCODE_URL,
            "https://auth.openai.com/api/accounts/deviceauth/usercode"
        );
        assert_eq!(
            CODEX_DEVICE_TOKEN_URL,
            "https://auth.openai.com/api/accounts/deviceauth/token"
        );
        assert_eq!(CODEX_BASE_URL, "https://chatgpt.com/backend-api/codex");
        assert_eq!(
            CODEX_SCOPES,
            "openid profile email offline_access api.connectors.read api.connectors.invoke"
        );
        assert_eq!(COPILOT_CLIENT_ID, "Iv1.b507a08c87ecfe98");
        assert_eq!(
            COPILOT_DEVICE_CODE_URL,
            "https://github.com/login/device/code"
        );
        assert_eq!(
            COPILOT_ACCESS_TOKEN_URL,
            "https://github.com/login/oauth/access_token"
        );
        assert_eq!(
            COPILOT_SESSION_URL,
            "https://api.github.com/copilot_internal/v2/token"
        );
        assert_eq!(COPILOT_BASE_URL, "https://api.githubcopilot.com");
        assert_eq!(
            GOOGLE_AUTHORIZE_URL,
            "https://accounts.google.com/o/oauth2/v2/auth"
        );
        assert_eq!(GOOGLE_TOKEN_URL, "https://oauth2.googleapis.com/token");
        assert_eq!(
            GOOGLE_USERINFO_URL,
            "https://www.googleapis.com/oauth2/v2/userinfo?alt=json"
        );
        assert_eq!(CODEASSIST_PROD, "https://cloudcode-pa.googleapis.com");
        assert_eq!(
            GEMINI_CLIENT_ID,
            "681255809395-oo8ft2oprdrnp9e3aqf6av3hmdib135j.apps.googleusercontent.com"
        );
        assert_eq!(GEMINI_CLIENT_SECRET, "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");
        assert_eq!(CLAUDE_BASE_URL, "https://api.anthropic.com");

        assert_eq!(
            ALL_PROVIDERS,
            [
                "workbuddy",
                "workbuddy_intl",
                "trae",
                "codex",
                "copilot",
                "gemini",
                "claude",
                "qoder",
                "codearts",
                "doubao"
            ]
        );
        for (i, name) in ALL_PROVIDERS.iter().enumerate() {
            for other in ALL_PROVIDERS.iter().skip(i + 1) {
                assert_ne!(name, other);
            }
        }

        let expected: [(&str, &str, &str, bool, bool, bool); 10] = [
            (
                "workbuddy",
                "WorkBuddy CN（腾讯 CodeBuddy）",
                "wb/",
                true,
                false,
                true,
            ),
            (
                "workbuddy_intl",
                "WorkBuddy Intl（海外版）",
                "wb-intl/",
                true,
                false,
                true,
            ),
            ("trae", "Trae CN / SOLO", "trae/", true, false, true),
            ("codex", "ChatGPT / Codex OAuth", "codex/", true, true, true),
            ("copilot", "GitHub Copilot", "copilot/", false, true, true),
            (
                "gemini",
                "Google Gemini CLI / Antigravity",
                "gemini/",
                true,
                false,
                true,
            ),
            (
                "claude",
                "Claude Code Subscription",
                "claude/",
                false,
                false,
                true,
            ),
            (
                "qoder",
                "Qoder（COSY 加密网关）",
                "qoder/",
                true,
                true,
                true,
            ),
            (
                "codearts",
                "华为云码道 CodeArts",
                "codearts/",
                true,
                false,
                true,
            ),
            (
                "doubao",
                "豆包 Doubao（Cookie / 签到）",
                "doubao/",
                false,
                false,
                true,
            ),
        ];
        for (id, name, prefix, browser, device, local) in expected {
            let m = provider_meta(id).unwrap();
            assert_eq!(m.id, id);
            assert_eq!(m.name, name, "{id}");
            assert_eq!(m.prefix, prefix, "{id}");
            assert_eq!(m.supports_browser_oauth, browser, "{id}");
            assert_eq!(m.supports_device_code, device, "{id}");
            assert_eq!(m.supports_local_import, local, "{id}");
            assert!(!m.description.is_empty(), "{id}");
            assert!(!m.models.is_empty(), "{id}");
            let v = serde_json::to_value(&m).unwrap();
            assert_eq!(v["id"], id);
            assert_eq!(v["name"], name);
            assert_eq!(v["prefix"], prefix);
            assert_eq!(v["supports_browser_oauth"], browser);
            assert_eq!(v["supports_device_code"], device);
            assert_eq!(v["supports_local_import"], local);
            assert_eq!(v["models"].as_array().unwrap().len(), m.models.len());
        }
        assert_eq!(
            provider_meta("workbuddy").unwrap().models,
            workbuddy::workbuddy_builtin_models()
        );
        assert_eq!(
            provider_meta("workbuddy_intl").unwrap().models,
            workbuddy::workbuddy_builtin_models()
        );
        assert_eq!(
            provider_meta("trae").unwrap().models,
            trae_auth::trae_builtin_models()
        );
        assert_eq!(
            provider_meta("codex").unwrap().models,
            &[
                "gpt-5.4",
                "gpt-5.3-codex",
                "gpt-5.2-codex",
                "gpt-5.1-codex-mini",
                "gpt-5"
            ]
        );
        assert_eq!(
            provider_meta("copilot").unwrap().models,
            &[
                "claude-sonnet-4",
                "gpt-4.1",
                "gpt-5",
                "gemini-2.5-pro",
                "o4-mini"
            ]
        );
        assert_eq!(
            provider_meta("gemini").unwrap().models,
            &[
                "gemini-2.5-pro",
                "gemini-2.5-flash",
                "gemini-3-flash",
                "claude-sonnet-4-6"
            ]
        );
        assert_eq!(
            provider_meta("claude").unwrap().models,
            &[
                "claude-sonnet-4-6",
                "claude-opus-4-6",
                "claude-haiku-4-5-20251001",
                "claude-sonnet-4-20250514"
            ]
        );
        assert_eq!(provider_meta("qoder").unwrap().models, QODER_BUILTIN_MODELS);
        assert_eq!(
            provider_meta("codearts").unwrap().models,
            CODEARTS_BUILTIN_MODELS
        );
        assert_eq!(
            provider_meta("doubao").unwrap().models,
            DOUBAO_BUILTIN_MODELS
        );
        assert!(provider_meta("unknown").is_none());
        assert!(provider_meta("WorkBuddy").is_none());
        assert!(provider_meta("").is_none());

        assert_eq!(token_tail(""), "***");
        assert_eq!(token_tail("123456"), "***");
        assert_eq!(token_tail("1234567"), "...4567");
        assert_eq!(token_tail("abcdefghij"), "...ghij");
        assert_eq!(token_tail("一二三四五六"), "***");
        assert_eq!(token_tail("一二三四五六七"), "...四五六七");
        assert!(!token_tail("sk-secret-987654321").contains("secret"));

        let empty = SubStoreFile::default();
        assert!(empty.providers.is_empty());
        assert!(!compute_any_enabled(&empty));
        let mut f = SubStoreFile::default();
        f.providers.insert(
            "workbuddy".into(),
            SubProviderConfig {
                enabled: true,
                base_url_override: None,
                accounts: vec![SubAccount::default()],
            },
        );
        assert!(!compute_any_enabled(&f), "empty token is not active");
        f.providers.get_mut("workbuddy").unwrap().accounts[0].access_token = "t".into();
        assert!(compute_any_enabled(&f));
        f.providers.get_mut("workbuddy").unwrap().accounts[0].enabled = false;
        assert!(!compute_any_enabled(&f), "disabled account is not active");
        f.providers.get_mut("workbuddy").unwrap().accounts[0].enabled = true;
        f.providers.get_mut("workbuddy").unwrap().enabled = false;
        assert!(!compute_any_enabled(&f), "disabled provider is not active");
        f.providers.insert(
            "codex".into(),
            SubProviderConfig {
                enabled: true,
                base_url_override: Some("https://x".into()),
                accounts: vec![SubAccount::default()],
            },
        );
        assert!(!compute_any_enabled(&f));
        f.providers.get_mut("codex").unwrap().accounts[0].access_token = "tok".into();
        assert!(compute_any_enabled(&f));

        let d = SubAccount::default();
        assert_eq!(d.id, "");
        assert_eq!(d.label, "");
        assert!(d.enabled);
        assert_eq!(d.access_token, "");
        assert!(d.refresh_token.is_none());
        assert!(d.expires_at.is_none());
        assert!(d.user_id.is_none());
        assert!(d.account_id.is_none());
        assert!(d.enterprise_id.is_none());
        assert!(d.domain.is_none());
        assert!(d.project_id.is_none());
        assert!(d.device.is_none());
        assert!(d.proxy.is_none());
        assert!(d.base_url_override.is_none());
        assert_eq!(d.ok_count, 0);
        assert_eq!(d.fail_count, 0);
        assert_eq!(d.cooldown_until, 0);
        assert!(d.last_error.is_none());
        assert!(d.tags.is_empty());
        let dv = serde_json::to_value(&d).unwrap();
        assert_eq!(dv["enabled"], true);
        assert_eq!(dv["id"], "");
        assert!(dv["refresh_token"].is_null());
        assert_eq!(dv["tags"], json!([]));
        let minimal: SubAccount =
            serde_json::from_value(json!({"id": "a", "label": "l", "access_token": "t"})).unwrap();
        assert!(minimal.enabled);
        assert!(minimal.refresh_token.is_none());
        assert_eq!(minimal.ok_count, 0);
        let off: SubAccount = serde_json::from_value(
            json!({"id": "a", "label": "l", "access_token": "t", "enabled": false}),
        )
        .unwrap();
        assert!(!off.enabled);
        assert!(serde_json::from_value::<SubAccount>(json!({})).is_err());
        assert!(serde_json::from_value::<SubAccount>(json!({"id": "a"})).is_err());
        let full = SubAccount {
            id: "id".into(),
            label: "lb".into(),
            enabled: false,
            access_token: "tok".into(),
            refresh_token: Some("rt".into()),
            expires_at: Some(77),
            user_id: Some("u".into()),
            account_id: Some("ac".into()),
            enterprise_id: Some("en".into()),
            domain: Some("d".into()),
            project_id: Some("p".into()),
            device: None,
            proxy: Some("http://p".into()),
            base_url_override: Some("https://b".into()),
            ok_count: 3,
            fail_count: 2,
            cooldown_until: 99,
            last_error: Some("err".into()),
            tags: vec!["x".into(), "y".into()],
            needs_relogin: false,
            relogin_reason: None,
            refresh_fails: 0,
            renewed_at: None,
        };
        let back: SubAccount =
            serde_json::from_str(&serde_json::to_string(&full).unwrap()).unwrap();
        assert_eq!(back.id, "id");
        assert_eq!(back.label, "lb");
        assert!(!back.enabled);
        assert_eq!(back.access_token, "tok");
        assert_eq!(back.refresh_token.as_deref(), Some("rt"));
        assert_eq!(back.expires_at, Some(77));
        assert_eq!(back.user_id.as_deref(), Some("u"));
        assert_eq!(back.account_id.as_deref(), Some("ac"));
        assert_eq!(back.enterprise_id.as_deref(), Some("en"));
        assert_eq!(back.domain.as_deref(), Some("d"));
        assert_eq!(back.project_id.as_deref(), Some("p"));
        assert!(back.device.is_none());
        assert_eq!(back.proxy.as_deref(), Some("http://p"));
        assert_eq!(back.base_url_override.as_deref(), Some("https://b"));
        assert_eq!(back.ok_count, 3);
        assert_eq!(back.fail_count, 2);
        assert_eq!(back.cooldown_until, 99);
        assert_eq!(back.last_error.as_deref(), Some("err"));
        assert_eq!(back.tags, vec!["x".to_string(), "y".to_string()]);

        let cfg: SubProviderConfig = serde_json::from_value(json!({})).unwrap();
        assert!(!cfg.enabled);
        assert!(cfg.base_url_override.is_none());
        assert!(cfg.accounts.is_empty());
        let sf: SubStoreFile = serde_json::from_value(json!({})).unwrap();
        assert!(sf.providers.is_empty());
        let sf2: SubStoreFile = serde_json::from_value(json!({
            "providers": {
                "workbuddy": {
                    "enabled": true,
                    "accounts": [{"id": "a", "label": "l", "access_token": "t"}]
                }
            }
        }))
        .unwrap();
        assert!(sf2.providers["workbuddy"].enabled);
        assert_eq!(sf2.providers["workbuddy"].accounts.len(), 1);
        assert!(sf2.providers["workbuddy"].accounts[0].enabled);
    }

    #[test]
    fn substore_open_save_views_upsert_delete_tags_and_import_edges() {
        let dir = sub_tmp_dir("store");
        let store = SubStore::open_lazy(&dir);
        let file = dir.join("subscriptions.json");
        assert_eq!(store.path(), file.as_path());
        assert!(!store.any_enabled());
        assert!(store.state.read().is_none());
        assert!(!file.exists());
        assert!(store.export_snapshot().providers.is_empty());

        let views = store.list_views();
        assert_eq!(views.len(), 10);
        for (v, want_id) in views.iter().zip(ALL_PROVIDERS.iter()) {
            assert_eq!(v.id, *want_id);
            assert!(!v.enabled);
            assert_eq!(v.account_count, 0);
            assert_eq!(v.active_count, 0);
            assert!(v.base_url_override.is_none());
            assert!(v.accounts.is_empty());
            let meta = provider_meta(want_id).unwrap();
            assert_eq!(v.name, meta.name);
            assert_eq!(v.prefix, meta.prefix);
            assert_eq!(v.description, meta.description);
            assert_eq!(v.supports_browser_oauth, meta.supports_browser_oauth);
            assert_eq!(v.supports_device_code, meta.supports_device_code);
            assert_eq!(v.supports_local_import, meta.supports_local_import);
            assert_eq!(v.models.len(), meta.models.len());
            for (m, raw) in v.models.iter().zip(meta.models.iter()) {
                assert_eq!(*m, format!("{}{raw}", meta.prefix));
            }
        }

        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, "not-json").unwrap();
        let s_bad = SubStore::open_lazy(&dir);
        assert!(!s_bad.any_enabled());
        assert!(s_bad.state.read().is_none());
        std::fs::write(
            &file,
            r#"{"providers":{"workbuddy":{"enabled":true,"accounts":[]}}}"#,
        )
        .unwrap();
        let s_none = SubStore::open_lazy(&dir);
        assert!(!s_none.any_enabled());
        assert!(s_none.state.read().is_none());
        std::fs::write(
            &file,
            r#"{"providers":{"workbuddy":{"enabled":true,"accounts":[{"id":"a","label":"l","access_token":""}]}}}"#,
        )
        .unwrap();
        let s_blank = SubStore::open_lazy(&dir);
        assert!(!s_blank.any_enabled());
        assert!(s_blank.state.read().is_none());
        assert_eq!(s_blank.list_views()[0].account_count, 1);
        assert_eq!(s_blank.list_views()[0].active_count, 0);
        std::fs::write(
            &file,
            r#"{"providers":{"codex":{"enabled":true,"accounts":[{"id":"c","label":"l","access_token":"tok1234567"}]}}}"#,
        )
        .unwrap();
        let s_live = SubStore::open_lazy(&dir);
        assert!(s_live.any_enabled());
        assert!(s_live.state.read().is_some());
        let lv = s_live.list_views();
        let cx = lv.iter().find(|v| v.id == "codex").unwrap();
        assert!(cx.enabled);
        assert_eq!(cx.account_count, 1);
        assert_eq!(cx.active_count, 1);
        assert_eq!(cx.accounts[0].id, "c");
        assert_eq!(cx.accounts[0].token_tail, "...4567");
        std::fs::remove_file(&file).unwrap();

        assert_eq!(
            store.toggle_provider("nope", true).unwrap_err(),
            "未知订阅反代池: nope"
        );
        assert_eq!(
            store
                .set_base_url_override("nope", Some("x".into()))
                .unwrap_err(),
            "未知订阅反代池: nope"
        );
        store.toggle_provider("workbuddy", true).unwrap();
        assert!(!store.any_enabled());
        assert!(
            store.state.read().is_none(),
            "enabled pool without accounts keeps zero memory"
        );
        assert!(file.exists());
        let disk: SubStoreFile =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert!(disk.providers["workbuddy"].enabled);
        assert!(store.list_views()[0].enabled);
        store.toggle_provider("workbuddy", false).unwrap();
        assert!(!file.exists());
        assert!(store.state.read().is_none());

        assert_eq!(
            store
                .upsert_account("nope", SubAccount::default(), true)
                .unwrap_err(),
            "未知订阅反代池: nope"
        );
        let a1 = store
            .upsert_account("workbuddy", acct("wb_a", "tok_a_1234567890"), true)
            .unwrap();
        assert!(a1.id.starts_with("workbuddy_"));
        assert_eq!(a1.id.len(), "workbuddy_".len() + 10);
        assert!(a1.id["workbuddy_".len()..]
            .bytes()
            .all(|b| b.is_ascii_hexdigit()));
        assert!(store.any_enabled());
        assert!(store.state.read().is_some());
        assert!(file.exists());
        let disk_text = std::fs::read_to_string(&file).unwrap();
        assert!(disk_text.contains("\n  \"providers\""));
        assert!(!dir.join("subscriptions.json.tmp").exists());

        let views = store.list_views();
        let wb = views.iter().find(|v| v.id == "workbuddy").unwrap();
        assert!(wb.enabled);
        assert_eq!(wb.account_count, 1);
        assert_eq!(wb.active_count, 1);
        assert_eq!(wb.accounts.len(), 1);
        let av = &wb.accounts[0];
        assert_eq!(av.id, a1.id);
        assert_eq!(av.label, "wb_a");
        assert!(av.enabled);
        assert_eq!(av.token_tail, "...7890");
        assert!(!av.has_refresh);
        assert_eq!(av.ok_count, 0);
        assert_eq!(av.fail_count, 0);
        assert_eq!(av.cooldown_until, 0);
        assert!(av.last_error.is_none());
        assert!(av.tags.is_empty());
        assert!(av.expires_at.is_none());
        assert!(av.user_id.is_none());
        assert!(av.project_id.is_none());

        store.record_outcome("workbuddy", &a1.id, true, Some("should-clear".into()));
        let st = store.state.read().clone().unwrap();
        let acc = &st.providers["workbuddy"].accounts[0];
        assert_eq!(acc.ok_count, 1);
        assert_eq!(acc.fail_count, 0);
        assert!(acc.last_error.is_none());
        assert_eq!(acc.cooldown_until, 0);
        let t0 = now_epoch_secs();
        store.record_outcome("workbuddy", &a1.id, false, Some("boom".into()));
        let t1 = now_epoch_secs();
        let st = store.state.read().clone().unwrap();
        let acc = &st.providers["workbuddy"].accounts[0];
        assert_eq!(acc.ok_count, 1);
        assert_eq!(acc.fail_count, 1);
        assert_eq!(acc.last_error.as_deref(), Some("boom"));
        assert!(acc.cooldown_until >= t0 + 45 && acc.cooldown_until <= t1 + 45);
        let before = serde_json::to_value(store.state.read().clone().unwrap()).unwrap();
        store.record_outcome("workbuddy", "missing", false, Some("x".into()));
        store.record_outcome("nope", &a1.id, false, Some("x".into()));
        let after = serde_json::to_value(store.state.read().clone().unwrap()).unwrap();
        assert_eq!(before, after);

        let mut repl = acct("wb_a", "tok_a_new_000000");
        repl.id = "ignored".into();
        repl.ok_count = 9;
        repl.fail_count = 9;
        repl.cooldown_until = 12345;
        repl.last_error = Some("old".into());
        let saved = store.upsert_account("workbuddy", repl, false).unwrap();
        assert_eq!(saved.id, a1.id);
        assert_eq!(saved.ok_count, 1);
        assert_eq!(saved.fail_count, 1);
        assert_eq!(saved.access_token, "tok_a_new_000000");
        assert_eq!(saved.cooldown_until, 12345);
        assert_eq!(saved.last_error.as_deref(), Some("old"));
        assert_eq!(store.list_views()[0].account_count, 1);

        let mut u1 = acct("wb_u1", "tok_u1_1234567");
        u1.id = "uid-one".into();
        u1.user_id = Some("u-9".into());
        let su1 = store.upsert_account("workbuddy", u1, false).unwrap();
        assert_eq!(su1.id, "uid-one");
        let mut u2 = acct("wb_u2", "tok_u2_1234567");
        u2.user_id = Some("u-9".into());
        let su2 = store.upsert_account("workbuddy", u2, false).unwrap();
        assert_eq!(su2.id, "uid-one");
        assert_eq!(su2.label, "wb_u2");
        assert_eq!(store.list_views()[0].account_count, 2);

        assert!(!store.set_account_tags("nope", "x", vec![]).unwrap());
        assert!(!store
            .set_account_tags("workbuddy", "missing", vec![])
            .unwrap());
        assert!(store
            .set_account_tags(
                "workbuddy",
                "uid-one",
                vec!["  a ".into(), "".into(), "   ".into(), "b".into()],
            )
            .unwrap());
        let views = store.list_views();
        let tags = views[0]
            .accounts
            .iter()
            .find(|a| a.id == "uid-one")
            .unwrap()
            .tags
            .clone();
        assert_eq!(tags, vec!["a".to_string(), "b".to_string()]);

        assert!(!store.toggle_account("nope", "x", false).unwrap());
        assert!(!store.toggle_account("workbuddy", "missing", false).unwrap());
        assert!(store.toggle_account("workbuddy", "uid-one", false).unwrap());
        let views = store.list_views();
        assert!(
            !views[0]
                .accounts
                .iter()
                .find(|a| a.id == "uid-one")
                .unwrap()
                .enabled
        );
        assert!(
            views[0]
                .accounts
                .iter()
                .find(|a| a.id == a1.id)
                .unwrap()
                .enabled
        );
        assert_eq!(views[0].active_count, 1);
        assert!(store.toggle_account("workbuddy", &a1.id, false).unwrap());
        assert!(!store.any_enabled());
        assert!(store.state.read().is_none());
        assert!(file.exists(), "accounts kept on disk while all disabled");
        let views = store.list_views();
        assert!(views[0].enabled);
        assert_eq!(views[0].account_count, 2);
        assert_eq!(views[0].active_count, 0);
        assert!(store.toggle_account("workbuddy", &a1.id, true).unwrap());
        assert!(store.any_enabled());
        assert!(store.state.read().is_some());
        assert_eq!(store.list_views()[0].active_count, 1);

        store
            .set_base_url_override("workbuddy", Some("  https://ov.example///  ".into()))
            .unwrap();
        assert_eq!(
            store.list_views()[0].base_url_override.as_deref(),
            Some("https://ov.example")
        );
        store
            .set_base_url_override("workbuddy", Some("   ".into()))
            .unwrap();
        assert!(store.list_views()[0].base_url_override.is_none());
        store
            .set_base_url_override("workbuddy", Some("http://a/b/".into()))
            .unwrap();
        assert_eq!(
            store.list_views()[0].base_url_override.as_deref(),
            Some("http://a/b")
        );
        store.set_base_url_override("workbuddy", None).unwrap();
        assert!(store.list_views()[0].base_url_override.is_none());

        store.toggle_provider("workbuddy", false).unwrap();
        assert!(!store.any_enabled());
        assert!(store.state.read().is_none());
        assert!(file.exists(), "accounts still kept on disk");
        let views = store.list_views();
        assert!(!views[0].enabled);
        assert_eq!(views[0].account_count, 2);
        assert_eq!(views[0].active_count, 1);
        store.toggle_provider("workbuddy", true).unwrap();
        assert!(store.any_enabled());
        assert!(store.state.read().is_some());

        assert!(!store.delete_account("nope", "x").unwrap());
        assert!(!store.delete_account("workbuddy", "missing").unwrap());
        assert!(store.delete_account("workbuddy", "uid-one").unwrap());
        assert_eq!(store.list_views()[0].account_count, 1);
        assert!(store.delete_account("workbuddy", a1.id.as_str()).unwrap());
        assert!(!store.any_enabled());
        assert!(store.state.read().is_none());
        assert!(file.exists(), "enabled provider keeps empty shell");
        assert_eq!(store.list_views()[0].account_count, 0);
        store.toggle_provider("workbuddy", false).unwrap();
        assert!(!file.exists(), "nothing left => file removed");

        let mut only_bad = SubStoreFile::default();
        only_bad
            .providers
            .entry("nope".into())
            .or_default()
            .accounts
            .push(acct("x", "tok_x_1234567"));
        assert_eq!(store.import_batch(only_bad, true).unwrap(), 0);
        assert!(!file.exists());
        let mut only_blank = SubStoreFile::default();
        only_blank
            .providers
            .entry("codex".into())
            .or_default()
            .accounts
            .push(acct("blank", "   "));
        assert_eq!(store.import_batch(only_blank, true).unwrap(), 0);
        assert!(!file.exists());

        let mut batch = SubStoreFile::default();
        batch.providers.insert(
            "codex".into(),
            SubProviderConfig {
                enabled: false,
                base_url_override: None,
                accounts: vec![
                    acct("c1", "tok_c1_1234567"),
                    acct("c2", "tok_c2_1234567"),
                    acct("c3", ""),
                ],
            },
        );
        batch.providers.insert(
            "ghost".into(),
            SubProviderConfig {
                enabled: true,
                base_url_override: None,
                accounts: vec![acct("g", "tok_g_1234567")],
            },
        );
        let n = store.import_batch(batch, false).unwrap();
        assert_eq!(n, 2);
        assert!(!store.any_enabled());
        assert!(file.exists());
        let lv = store.list_views();
        let cxv = lv.iter().find(|v| v.id == "codex").unwrap();
        assert!(!cxv.enabled);
        assert_eq!(cxv.account_count, 2);
        assert_eq!(cxv.active_count, 2);
        assert!(!lv.iter().any(|v| v.id == "ghost"));
        let mut en = SubStoreFile::default();
        en.providers
            .entry("codex".into())
            .or_default()
            .accounts
            .push(acct("c1", "tok_c1_new_0000"));
        assert_eq!(store.import_batch(en, true).unwrap(), 1);
        assert!(store.any_enabled());
        let lv = store.list_views();
        let cxv = lv.iter().find(|v| v.id == "codex").unwrap();
        assert!(cxv.enabled);
        assert_eq!(cxv.account_count, 2);
        assert_eq!(
            cxv.accounts
                .iter()
                .find(|a| a.label == "c1")
                .unwrap()
                .token_tail,
            "...0000"
        );

        let reopened = SubStore::open_lazy(&dir);
        assert!(reopened.any_enabled());
        assert!(reopened.state.read().is_some());
        assert_eq!(
            reopened.export_snapshot().providers["codex"].accounts.len(),
            2
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn substore_resolve_exposed_pick_outcome_and_jwt_codex_codeassist_edges() {
        let dir = sub_tmp_dir("ops");
        let store = SubStore::open_lazy(&dir);
        let file = dir.join("subscriptions.json");
        assert!(store.exposed_models().is_empty());
        assert!(store.resolve_provider_for_model("wb/glm-4.7").is_none());
        assert!(store.pick_account("workbuddy").is_none());
        store.record_outcome("workbuddy", "a1", true, None);
        assert!(!file.exists());

        let mut a1 = sub_full("a1", "wb1", "tok_wb1_123456");
        a1.refresh_token = Some("rt1".into());
        let mut a2 = sub_full("a2", "wb2", "tok_wb2_123456");
        a2.refresh_token = Some(String::new());
        store.upsert_account("workbuddy", a1, true).unwrap();
        store.upsert_account("workbuddy", a2, false).unwrap();
        store
            .upsert_account("codex", sub_full("c1", "cx1", "tok_codex_12345"), true)
            .unwrap();
        let cp = sub_full("cp1", "cp", "tok_cp_1234567");
        store.upsert_account("copilot", cp, false).unwrap();
        store.toggle_provider("gemini", true).unwrap();

        let lv = store.list_views();
        let wb = lv.iter().find(|v| v.id == "workbuddy").unwrap();
        assert!(wb.enabled);
        assert_eq!(wb.account_count, 2);
        assert_eq!(wb.active_count, 2);
        let va1 = wb.accounts.iter().find(|a| a.id == "a1").unwrap();
        assert!(va1.has_refresh);
        assert_eq!(va1.token_tail, "...3456");
        let va2 = wb.accounts.iter().find(|a| a.id == "a2").unwrap();
        assert!(!va2.has_refresh);
        let cpv = lv.iter().find(|v| v.id == "copilot").unwrap();
        assert!(!cpv.enabled);
        assert_eq!(cpv.account_count, 1);
        assert_eq!(cpv.active_count, 1);
        assert!(lv.iter().find(|v| v.id == "gemini").unwrap().enabled);

        let exposed = store.exposed_models();
        assert_eq!(exposed.len(), 24);
        assert_eq!(exposed[0], ("wb/glm-4.7".to_string(), "workbuddy"));
        assert_eq!(exposed[1], ("glm-4.7".to_string(), "workbuddy"));
        assert_eq!(
            exposed[2],
            ("wb/glm-5.0-turbo-ioa".to_string(), "workbuddy")
        );
        assert_eq!(exposed[3], ("glm-5.0-turbo-ioa".to_string(), "workbuddy"));
        assert_eq!(exposed[12], ("wb/claude-sonnet-4".to_string(), "workbuddy"));
        assert_eq!(exposed[13], ("claude-sonnet-4".to_string(), "workbuddy"));
        assert_eq!(exposed[14], ("codex/gpt-5.4".to_string(), "codex"));
        assert_eq!(exposed[15], ("gpt-5.4".to_string(), "codex"));
        assert_eq!(exposed[22], ("codex/gpt-5".to_string(), "codex"));
        assert_eq!(exposed[23], ("gpt-5".to_string(), "codex"));
        assert!(!exposed
            .iter()
            .any(|(_, pid)| *pid == "copilot" || *pid == "gemini"));

        assert_eq!(
            store.resolve_provider_for_model("wb/glm-4.7"),
            Some(("workbuddy", "glm-4.7".to_string()))
        );
        assert_eq!(
            store.resolve_provider_for_model("  wb/glm-4.7  "),
            Some(("workbuddy", "glm-4.7".to_string()))
        );
        assert_eq!(
            store.resolve_provider_for_model("WB/GLM-4.7"),
            Some(("workbuddy", "GLM-4.7".to_string()))
        );
        assert_eq!(store.resolve_provider_for_model("wb-intl/glm-4.7"), None);
        assert_eq!(store.resolve_provider_for_model("trae/foo"), None);
        assert_eq!(
            store.resolve_provider_for_model("codex/gpt-5.4"),
            Some(("codex", "gpt-5.4".to_string()))
        );
        assert_eq!(
            store.resolve_provider_for_model("codex/"),
            Some(("codex", String::new()))
        );
        assert_eq!(store.resolve_provider_for_model("copilot/gpt-4.1"), None);
        assert_eq!(
            store.resolve_provider_for_model("gemini/gemini-2.5-pro"),
            None
        );
        assert_eq!(
            store.resolve_provider_for_model("claude/claude-sonnet-4"),
            None
        );
        assert_eq!(
            store.resolve_provider_for_model("gpt-5.4"),
            Some(("codex", "gpt-5.4".to_string()))
        );
        assert_eq!(
            store.resolve_provider_for_model("GPT-5"),
            Some(("codex", "GPT-5".to_string()))
        );
        assert_eq!(
            store.resolve_provider_for_model("glm-4.7"),
            Some(("workbuddy", "glm-4.7".to_string()))
        );
        assert_eq!(
            store.resolve_provider_for_model("claude-sonnet-4"),
            Some(("workbuddy", "claude-sonnet-4".to_string()))
        );
        assert_eq!(store.resolve_provider_for_model("no-such-model"), None);

        let p1 = store.pick_account("workbuddy").unwrap();
        assert_eq!(p1.0.id, "a1");
        assert!(p1.1.is_none());
        let p2 = store.pick_account("workbuddy").unwrap();
        assert_eq!(p2.0.id, "a2");
        let p3 = store.pick_account("workbuddy").unwrap();
        assert_eq!(p3.0.id, "a1");
        assert!(store.pick_account("nope").is_none());
        assert!(store.pick_account("copilot").is_none());
        assert!(store.pick_account("gemini").is_none());

        store
            .set_base_url_override("workbuddy", Some("https://ov.example/".into()))
            .unwrap();
        let p4 = store.pick_account("workbuddy").unwrap();
        assert_eq!(p4.0.id, "a2");
        assert_eq!(p4.1.as_deref(), Some("https://ov.example"));

        let now0 = now_epoch_secs();
        let mut cool1 = sub_full("a1", "wb1", "tok_wb1_123456");
        cool1.cooldown_until = now0 + 3600;
        store.upsert_account("workbuddy", cool1, false).unwrap();
        for _ in 0..2 {
            let p = store.pick_account("workbuddy").unwrap();
            assert_eq!(p.0.id, "a2");
        }
        let mut cool2 = sub_full("a2", "wb2", "tok_wb2_123456");
        cool2.cooldown_until = now0 + 3600;
        store.upsert_account("workbuddy", cool2, false).unwrap();
        let fallback = store.pick_account("workbuddy").unwrap();
        assert!(fallback.0.id == "a1" || fallback.0.id == "a2");
        assert!(fallback.0.cooldown_until > now0);
        let mut off2 = sub_full("a2", "wb2", "tok_wb2_123456");
        off2.enabled = false;
        off2.cooldown_until = now0 + 3600;
        store.upsert_account("workbuddy", off2, false).unwrap();
        let only1 = store.pick_account("workbuddy").unwrap();
        assert_eq!(only1.0.id, "a1");

        store.record_outcome("workbuddy", "a1", true, Some("ignored".into()));
        let snap = store.state.read().clone().unwrap();
        let acc1 = snap.providers["workbuddy"]
            .accounts
            .iter()
            .find(|a| a.id == "a1")
            .unwrap();
        assert_eq!(acc1.ok_count, 1);
        assert_eq!(acc1.cooldown_until, 0);
        assert!(acc1.last_error.is_none());
        let t0 = now_epoch_secs();
        store.record_outcome("workbuddy", "a1", false, Some("down".into()));
        let t1 = now_epoch_secs();
        let snap = store.state.read().clone().unwrap();
        let acc1 = snap.providers["workbuddy"]
            .accounts
            .iter()
            .find(|a| a.id == "a1")
            .unwrap();
        assert_eq!(acc1.ok_count, 1);
        assert_eq!(acc1.fail_count, 1);
        assert_eq!(acc1.last_error.as_deref(), Some("down"));
        assert!(acc1.cooldown_until >= t0 + 45 && acc1.cooldown_until <= t1 + 45);

        let reopened = SubStore::open_lazy(&dir);
        let snap2 = reopened.export_snapshot();
        let acc1b = snap2.providers["workbuddy"]
            .accounts
            .iter()
            .find(|a| a.id == "a1")
            .unwrap();
        assert_eq!(acc1b.ok_count, 1);
        assert_eq!(acc1b.fail_count, 1);
        assert_eq!(acc1b.last_error.as_deref(), Some("down"));

        store.toggle_provider("workbuddy", false).unwrap();
        assert!(store.any_enabled());
        assert!(store.pick_account("workbuddy").is_none());
        store.toggle_provider("codex", false).unwrap();
        assert!(!store.any_enabled());
        assert!(store.exposed_models().is_empty());
        assert!(store.resolve_provider_for_model("codex/gpt-5.4").is_none());

        let b0 = build_codex_responses_body(&json!({}), "gpt-5.4");
        assert_eq!(b0["model"], "gpt-5.4");
        assert_eq!(b0["instructions"], "You are a helpful coding assistant.");
        assert_eq!(b0["input"], json!([]));
        assert_eq!(b0["stream"], true);
        assert_eq!(b0["store"], false);
        assert_eq!(b0.as_object().unwrap().len(), 5);

        let inb = json!({
            "messages": [
                {"role": "system", "content": "S1"},
                {"role": "developer", "content": [{"type": "text", "text": "S2a"}, {"type": "text", "text": "S2b"}]},
                {"role": "user", "content": "hello"},
                {"role": "assistant", "content": "hi"},
                {"role": "user", "content": [{"type": "text", "text": "a"}, {"type": "image_url"}, {"type": "text", "text": "b"}]},
                {"content": "no-role"},
                {"role": 7, "content": 5}
            ],
            "max_tokens": 9
        });
        let b1 = build_codex_responses_body(&inb, "codex-m");
        assert_eq!(b1["model"], "codex-m");
        assert_eq!(b1["instructions"], "S1\nS2a\nS2b");
        assert_eq!(
            b1["input"],
            json!([
                {"role": "user", "content": [{"type": "input_text", "text": "hello"}]},
                {"role": "assistant", "content": [{"type": "output_text", "text": "hi"}]},
                {"role": "user", "content": [{"type": "input_text", "text": "a\nb"}]},
                {"role": "user", "content": [{"type": "input_text", "text": "no-role"}]},
                {"role": "user", "content": [{"type": "input_text", "text": ""}]}
            ])
        );
        assert_eq!(b1["stream"], true);
        assert_eq!(b1["store"], false);
        assert_eq!(b1.as_object().unwrap().len(), 5);

        let e0 = build_codeassist_envelope(&json!({}), "gem-model", "proj-1");
        assert_eq!(e0["model"], "gem-model");
        assert_eq!(e0["project"], "proj-1");
        assert_eq!(e0["request"], json!({"contents": []}));
        assert_eq!(e0.as_object().unwrap().len(), 3);
        assert!(e0["request"].get("systemInstruction").is_none());
        assert!(e0["request"].get("generationConfig").is_none());

        let e1 = build_codeassist_envelope(&inb, "gemini-2.5-pro", "proj-2");
        assert_eq!(e1["model"], "gemini-2.5-pro");
        assert_eq!(e1["project"], "proj-2");
        let req = &e1["request"];
        assert_eq!(req["contents"].as_array().unwrap().len(), 5);
        assert_eq!(
            req["contents"][0],
            json!({"role": "user", "parts": [{"text": "hello"}]})
        );
        assert_eq!(
            req["contents"][1],
            json!({"role": "model", "parts": [{"text": "hi"}]})
        );
        assert_eq!(
            req["contents"][2],
            json!({"role": "user", "parts": [{"text": "a\nb"}]})
        );
        assert_eq!(
            req["contents"][3],
            json!({"role": "user", "parts": [{"text": "no-role"}]})
        );
        assert_eq!(
            req["contents"][4],
            json!({"role": "user", "parts": [{"text": ""}]})
        );
        assert_eq!(
            req["systemInstruction"],
            json!({"role": "user", "parts": [{"text": "S1"}, {"text": "S2a\nS2b"}]})
        );
        assert_eq!(req["generationConfig"], json!({"maxOutputTokens": 9}));
        let e_str =
            build_codeassist_envelope(&json!({"messages": [], "max_tokens": "10"}), "m", "p");
        assert!(e_str["request"].get("generationConfig").is_none());
        let e_zero = build_codeassist_envelope(&json!({"max_tokens": 0}), "m", "p");
        assert_eq!(
            e_zero["request"]["generationConfig"],
            json!({"maxOutputTokens": 0})
        );
        let e_multi_sys = build_codeassist_envelope(
            &json!({"messages": [{"role": "system", "content": "A"}, {"role": "developer", "content": "B"}]}),
            "m",
            "p",
        );
        assert_eq!(
            e_multi_sys["request"]["systemInstruction"],
            json!({"role": "user", "parts": [{"text": "A"}, {"text": "B"}]})
        );

        let tok = sub_jwt(&json!({
            "email": "user@example.com",
            "name": "Nick",
            "https://api.openai.com/auth": {"chatgpt_account_id": "acct-123"}
        }));
        let claims = decode_jwt_claims(&tok).unwrap();
        assert_eq!(claims["email"], "user@example.com");
        assert_eq!(
            extract_chatgpt_account_id_from_jwt(&tok).as_deref(),
            Some("acct-123")
        );
        assert_eq!(
            extract_email_from_jwt(&tok).as_deref(),
            Some("user@example.com")
        );
        let tok2 = sub_jwt(&json!({"name": "OnlyName"}));
        assert_eq!(extract_email_from_jwt(&tok2).as_deref(), Some("OnlyName"));
        assert!(extract_chatgpt_account_id_from_jwt(&tok2).is_none());
        let tok3 = sub_jwt(&json!({"email": 5, "name": "N"}));
        assert!(extract_email_from_jwt(&tok3).is_none());
        let tok4 = sub_jwt(&json!({"https://api.openai.com/auth": {"chatgpt_account_id": 7}}));
        assert!(extract_chatgpt_account_id_from_jwt(&tok4).is_none());
        let tok5 = sub_jwt(&json!({"email": "", "name": "N"}));
        assert_eq!(extract_email_from_jwt(&tok5).as_deref(), Some(""));
        assert!(decode_jwt_claims("nodots").is_none());
        assert!(decode_jwt_claims("a.!!!.c").is_none());
        let not_json = {
            use base64::engine::general_purpose::URL_SAFE_NO_PAD;
            use base64::Engine as _;
            format!("a.{}.c", URL_SAFE_NO_PAD.encode(b"not json"))
        };
        assert!(decode_jwt_claims(&not_json).is_none());
        let padded_tok = {
            use base64::engine::general_purpose::URL_SAFE;
            use base64::Engine as _;
            format!("a.{}.c", URL_SAFE.encode(br#"{"name":"Pad"}"#))
        };
        assert_eq!(decode_jwt_claims(&padded_tok).unwrap()["name"], "Pad");

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temp_sub_store(tag: &str) -> (SubStore, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("gw_sub_refresh_{tag}_{}", random_hex(8)));
        let _ = std::fs::create_dir_all(&dir);
        (SubStore::open_lazy(&dir), dir)
    }

    #[tokio::test]
    async fn ensure_valid_token_missing_refresh_force_flags_relogin_and_persists() {
        let (store, dir) = temp_sub_store("nort");
        let saved = store
            .upsert_account(
                "claude",
                SubAccount {
                    label: "claude no refresh".into(),
                    access_token: "sk-ant-oat-123456".into(),
                    enabled: true,
                    ..Default::default()
                },
                true,
            )
            .unwrap();
        let http = HttpPool::new().unwrap();

        // 非强刷：保持成功且不打标
        let mut acct = saved.clone();
        assert!(store.ensure_valid_token(&http, "claude", &mut acct, false).await.is_ok());
        assert!(!acct.needs_relogin);
        assert!(acct.relogin_reason.is_none());

        // 强刷：缺少 refresh_token → Err + needs_relogin + 落盘
        let mut acct = saved.clone();
        let err = store
            .ensure_valid_token(&http, "claude", &mut acct, true)
            .await
            .expect_err("force refresh without refresh_token must fail");
        assert!(err.contains("refresh_token"), "unexpected err: {err}");
        assert!(acct.needs_relogin);
        assert!(acct
            .relogin_reason
            .as_deref()
            .is_some_and(|r| r.contains("缺少 refresh_token")));
        assert_eq!(acct.refresh_fails, 1);

        // 重新读盘：标记已持久化，视图也能看到
        let reopened = SubStore::open_lazy(&dir);
        let view = reopened.list_views();
        let acc_view = view
            .iter()
            .find(|p| p.id == "claude")
            .and_then(|p| p.accounts.iter().find(|a| a.id == saved.id))
            .expect("account view must exist");
        assert!(acc_view.needs_relogin);
        assert!(acc_view.relogin_reason.as_deref().is_some_and(|r| r.contains("refresh_token")));
        assert_eq!(acc_view.refresh_fails, 1);
        assert!(acc_view.renewed_at.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn ensure_valid_token_unsupported_provider_force_errors_and_marks() {
        let (store, dir) = temp_sub_store("unsup");
        let saved = store
            .upsert_account(
                "doubao",
                SubAccount {
                    label: "doubao acct".into(),
                    access_token: "tok-doubao-123456".into(),
                    refresh_token: Some("rt-doubao".into()),
                    expires_at: Some(now_epoch_secs() + 10),
                    enabled: true,
                    ..Default::default()
                },
                true,
            )
            .unwrap();
        let http = HttpPool::new().unwrap();

        // 非强刷且临期：不报错，只记原因（后台循环不空转）
        let mut acct = saved.clone();
        store.ensure_valid_token(&http, "doubao", &mut acct, false).await.unwrap();
        assert!(!acct.needs_relogin);
        assert_eq!(acct.relogin_reason.as_deref(), Some("token 临期且不支持自动刷新"));

        // v0.2.634：已记「临期且不支持自动刷新」的账号不再被后台每轮重复选中。
        assert!(!account_due_for_refresh(&acct, now_epoch_secs()));

        // 强刷：必须 Err 并标记需要重新登录
        let mut acct = saved.clone();
        let err = store
            .ensure_valid_token(&http, "doubao", &mut acct, true)
            .await
            .expect_err("force refresh on unsupported provider must fail");
        assert!(err.contains("暂不支持自动刷新"), "unexpected err: {err}");
        assert!(acct.needs_relogin);
        assert!(acct.relogin_reason.as_deref().is_some_and(|r| r.contains("暂不支持自动刷新")));
        assert_eq!(acct.refresh_fails, 1);
        let reopened = SubStore::open_lazy(&dir);
        let acc_view = reopened
            .list_views()
            .into_iter()
            .find(|p| p.id == "doubao")
            .and_then(|p| p.accounts.into_iter().find(|a| a.id == saved.id))
            .unwrap();
        assert!(acc_view.needs_relogin);
        assert_eq!(acc_view.refresh_fails, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_refresh_failure_increments_and_flags_fatal_only() {
        let mut acct = SubAccount::default();
        apply_refresh_failure(&mut acct, "temporary network timeout");
        assert_eq!(acct.refresh_fails, 1);
        assert!(!acct.needs_relogin);
        assert!(acct.relogin_reason.is_none());
        assert_eq!(acct.last_error.as_deref(), Some("temporary network timeout"));

        // 一次致命错误（invalid_grant）→ needs_relogin + 简短原因
        apply_refresh_failure(&mut acct, "Google refresh 被拒绝 (400): {\"error\":\"invalid_grant\"}");
        assert_eq!(acct.refresh_fails, 2);
        assert!(acct.needs_relogin);
        let reason = acct.relogin_reason.clone().unwrap();
        assert!(reason.contains("invalid_grant"), "reason: {reason}");
        assert!(reason.chars().count() <= 120);

        // 其他不可恢复类：401 / 403 / invalid_token / unauthorized
        for msg in [
            "Google refresh 被拒绝 (401): unauthorized",
            "Codex refresh 被拒绝 (403 Forbidden)",
            "refresh_token invalid_token",
        ] {
            let mut a = SubAccount::default();
            apply_refresh_failure(&mut a, msg);
            assert!(a.needs_relogin, "should flag relogin for: {msg}");
            assert_eq!(a.refresh_fails, 1);
        }
        assert!(!refresh_error_is_fatal("connection reset by peer"));
        assert!(!refresh_error_is_fatal("operating system timed out"));
    }

    #[test]
    fn refresh_success_fields_and_due_predicate() {
        let (store, dir) = temp_sub_store("due");
        let now = now_epoch_secs();
        let mut acct = SubAccount {
            id: "a1".into(),
            label: "L".into(),
            access_token: "tok".into(),
            refresh_token: Some("rt".into()),
            enabled: true,
            needs_relogin: true,
            relogin_reason: Some("old".into()),
            refresh_fails: 3,
            last_error: Some("boom".into()),
            cooldown_until: 999,
            ..Default::default()
        };
        store.mark_refreshed("workbuddy", &mut acct, now);
        assert_eq!(acct.renewed_at, Some(now));
        assert_eq!(acct.refresh_fails, 0);
        assert!(!acct.needs_relogin);
        assert!(acct.relogin_reason.is_none());
        assert!(acct.last_error.is_none());
        assert_eq!(acct.cooldown_until, 0);

        let base = SubAccount {
            access_token: "tok".into(),
            refresh_token: Some("rt".into()),
            enabled: true,
            ..Default::default()
        };
        // 有 refresh_token 且从未续期 → 到期（即使没有 expires_at）
        assert!(account_due_for_refresh(&base, now));
        // 刚续期过且未临期 → 不重复刷
        let recent = SubAccount {
            renewed_at: Some(now - 60),
            expires_at: Some(now + 3600),
            ..base.clone()
        };
        assert!(!account_due_for_refresh(&recent, now));
        // 续期已满 6 小时 → 到期
        let stale = SubAccount {
            renewed_at: Some(now - 6 * 3600),
            expires_at: Some(now + 3600),
            ..base.clone()
        };
        assert!(account_due_for_refresh(&stale, now));
        // 临期窗口（<= now + 300）→ 到期
        let near = SubAccount {
            renewed_at: Some(now - 60),
            expires_at: Some(now + 200),
            ..base.clone()
        };
        assert!(account_due_for_refresh(&near, now));
        // needs_relogin / 空 token / 停用 → 跳过
        assert!(!account_due_for_refresh(
            &SubAccount { needs_relogin: true, ..base.clone() },
            now
        ));
        assert!(!account_due_for_refresh(
            &SubAccount { access_token: String::new(), ..base.clone() },
            now
        ));
        assert!(!account_due_for_refresh(
            &SubAccount { enabled: false, ..base.clone() },
            now
        ));
        // 无 refresh_token 且无 expires_at → 不需要后台刷
        assert!(!account_due_for_refresh(
            &SubAccount { refresh_token: None, ..base.clone() },
            now
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn refresh_account_by_id_returns_none_when_missing_and_err_for_unrefreshable() {
        let (store, dir) = temp_sub_store("byid");
        let saved = store
            .upsert_account(
                "codearts",
                SubAccount {
                    label: "codearts acct".into(),
                    access_token: "tok-codearts-123456".into(),
                    refresh_token: Some("rt-x".into()),
                    enabled: true,
                    ..Default::default()
                },
                true,
            )
            .unwrap();
        let http = HttpPool::new().unwrap();
        assert!(store
            .refresh_account(&http, "codearts", "does-not-exist", true)
            .await
            .unwrap()
            .is_none());
        assert!(store
            .refresh_account(&http, "no_such_provider", &saved.id, true)
            .await
            .unwrap()
            .is_none());

        let err = store
            .refresh_account(&http, "codearts", &saved.id, true)
            .await
            .expect_err("unsupported provider force refresh must Err");
        assert!(err.contains("暂不支持自动刷新"), "unexpected err: {err}");
        let view = store
            .list_views()
            .into_iter()
            .find(|p| p.id == "codearts")
            .and_then(|p| p.accounts.into_iter().find(|a| a.id == saved.id))
            .unwrap();
        assert!(view.needs_relogin);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn refresh_due_accounts_skips_relogin_and_releases_guard() {
        let (store, dir) = temp_sub_store("guard");
        let http = HttpPool::new().unwrap();
        store
            .upsert_account(
                "claude",
                SubAccount {
                    label: "flagged".into(),
                    access_token: "tok-flagged".into(),
                    needs_relogin: true,
                    relogin_reason: Some("old".into()),
                    ..Default::default()
                },
                true,
            )
            .unwrap();
        // 不应命中任何网络：needs_relogin 账号直接跳过，且守卫用完释放
        store.refresh_due_accounts(&http).await;
        assert!(!store.refresh_guard.load(Ordering::SeqCst));

        // 手工占住守卫 → 本轮直接跳过并立即返回，不改变守卫状态
        store.refresh_guard.store(true, Ordering::SeqCst);
        store.refresh_due_accounts(&http).await;
        assert!(store.refresh_guard.load(Ordering::SeqCst));
        store.refresh_guard.store(false, Ordering::SeqCst);

        let view = store
            .list_views()
            .into_iter()
            .find(|p| p.id == "claude")
            .and_then(|p| p.accounts.into_iter().next())
            .unwrap();
        assert!(view.needs_relogin);
        assert_eq!(view.relogin_reason.as_deref(), Some("old"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v547_explicit_sub_prefix_table_is_unique_lowercase_and_longest_first() {
        // 手算：11 条前缀，全部小写、以 / 结尾、互不重复；wb-intl/ 排在 wb/ 之前。
        assert_eq!(EXPLICIT_SUB_PREFIXES.len(), 11);
        for (i, (pfx, pid)) in EXPLICIT_SUB_PREFIXES.iter().enumerate() {
            assert!(pfx.ends_with('/'), "{pfx} 必须以 / 结尾");
            assert_eq!(*pfx, pfx.to_ascii_lowercase(), "{pfx} 必须小写");
            assert!(provider_meta(pid).is_some(), "{pid} 必须是已知订阅池");
            for (pfx2, _) in EXPLICIT_SUB_PREFIXES.iter().skip(i + 1) {
                assert_ne!(pfx, pfx2);
            }
        }
        let pos_intl = EXPLICIT_SUB_PREFIXES
            .iter()
            .position(|(p, _)| *p == "wb-intl/")
            .unwrap();
        let pos_wb = EXPLICIT_SUB_PREFIXES
            .iter()
            .position(|(p, _)| *p == "wb/")
            .unwrap();
        assert!(pos_intl < pos_wb, "wb-intl/ 必须先于 wb/ 命中");
        // 手算拆分：wb-intl/x → (workbuddy_intl, x)；WB/x → (workbuddy, x)；
        // wb-intl/x 不会被 wb/ 误吃成 ("workbuddy", "intl/x")。
        assert_eq!(
            split_explicit_sub_prefix("wb-intl/x"),
            Some(("workbuddy_intl", "x"))
        );
        assert_eq!(
            split_explicit_sub_prefix("WB/x"),
            Some(("workbuddy", "x"))
        );
        assert_eq!(
            split_explicit_sub_prefix("  Doubao/M  "),
            Some(("doubao", "M"))
        );
        assert_eq!(split_explicit_sub_prefix("wb-intl"), None);
        assert_eq!(split_explicit_sub_prefix(""), None);
        assert!(has_explicit_sub_provider_prefix("WB-INTL/glm"));
        assert!(!has_explicit_sub_provider_prefix("workbuddy/glm"));
    }

    #[test]
    fn v542_expires_at_after_saturates_and_keeps_normal_values() {
        // 正常口径与 `now + expires_in` 逐位相同。
        assert_eq!(expires_at_after(1_795_615_137, 3600), 1_795_618_737);
        assert_eq!(expires_at_after(1_795_615_137, 1200), 1_795_616_337);
        assert_eq!(expires_at_after(1_795_615_137, 6 * 3600), 1_795_636_737);
        assert_eq!(expires_at_after(0, 0), 0);
        // 极端值饱和到 u64::MAX，不回绕到过去（旧写法 u64::MAX + 3600 = 3599）。
        assert_eq!(expires_at_after(u64::MAX, 3600), u64::MAX);
        assert_eq!(expires_at_after(u64::MAX - 100, 3600), u64::MAX);
        assert_eq!(expires_at_after(1, u64::MAX), u64::MAX);
        // 边界：恰好加到 u64::MAX 不丢 1。
        assert_eq!(expires_at_after(u64::MAX - 3600, 3600), u64::MAX);
        assert_eq!(expires_at_after(u64::MAX - 3600 - 1, 3600), u64::MAX - 1);
    }

    #[test]
    fn v550_strip_utf8_bom_keeps_plain_json_bytewise() {
        // 手算：剥掉多个前导 BOM 之一（旧 SubStore::open_lazy / 本地导入直接 from_str 会报错）。
        let raw = "\u{feff}{\"providers\":{\"codex\":{\"enabled\":true,\"accounts\":[{\"id\":\"c\",\"label\":\"l\",\"access_token\":\"tok1234567\"}]}}}";
        assert!(serde_json::from_str::<SubStoreFile>(raw).is_err());
        let parsed: SubStoreFile = serde_json::from_str(strip_utf8_bom(raw)).unwrap();
        let cx = parsed.providers.get("codex").unwrap();
        assert!(cx.enabled);
        assert_eq!(cx.accounts.len(), 1);
        assert_eq!(cx.accounts[0].access_token, "tok1234567");
        // 常规输入逐位不变；空串不变；只剥一个 BOM。
        let plain = "{\"providers\":{}}";
        assert_eq!(strip_utf8_bom(plain), plain);
        assert_eq!(strip_utf8_bom(""), "");
        assert_eq!(strip_utf8_bom("\u{feff}\u{feff}x"), "\u{feff}x");
    }

    #[test]
    fn v550_oauth_expires_at_saturates_and_keeps_normal_values() {
        // 手算：正常 expires_in 与 now + s 逐位相同。
        let now = 1_795_615_137u64;
        assert_eq!(
            oauth_expires_at(&json!({"expires_in": 3600}), now),
            Some(1_795_615_137 + 3600)
        );
        assert_eq!(
            oauth_expires_at(&json!({"expires_in": 0}), now),
            Some(now)
        );
        // 极端值饱和到 u64::MAX（旧写法 u64::MAX + 3600 会回绕 / debug panic）。
        assert_eq!(
            oauth_expires_at(&json!({"expires_in": u64::MAX}), now),
            Some(u64::MAX)
        );
        assert_eq!(
            oauth_expires_at(&json!({"expires_in": 120}), u64::MAX),
            Some(u64::MAX)
        );
        // 字段缺失 / 非 u64 / 负数仍返回 None（与原 as_u64 语义一致）。
        assert_eq!(oauth_expires_at(&json!({}), now), None);
        assert_eq!(oauth_expires_at(&json!({"expires_in": -1}), now), None);
        assert_eq!(oauth_expires_at(&json!({"expires_in": "3600"}), now), None);
        assert_eq!(oauth_expires_at(&json!({"expires_in": null}), now), None);
        // 与 v542 统一口径：结果完全由 expires_at_after 决定。
        for (n, s) in [(now, 3600), (0, 0), (u64::MAX, 3600), (u64::MAX - 10, 120)] {
            assert_eq!(
                oauth_expires_at(&json!({"expires_in": s}), n),
                Some(expires_at_after(n, s))
            );
        }
    }

    #[test]
    fn v597_sub_base_url_override_matches_inline_and_trims() {
        // 常规输入：与旧内联 url.map(|s| s.trim().trim_end_matches('/').to_string()).filter(|s| !s.is_empty()) 一致。
        let old = |u: Option<&str>| {
            u.map(|s| s.trim().trim_end_matches('/').to_string())
                .filter(|s| !s.is_empty())
        };
        for u in [
            None,
            Some(""),
            Some("   "),
            Some("/"),
            Some("///"),
            Some(" https://api.example.com/ "),
            Some("https://api.example.com///"),
            Some("https://api.example.com/ /"),
            Some("http://a/b//"),
            Some("http://a/b/ / "),
            Some(" x "),
            Some("x/"),
        ] {
            assert_eq!(
                v597_sub_base_url_override(u.map(|s| s.to_string())),
                old(u),
                "u={u:?}"
            );
        }
        // 手算样例：
        // " https://api.example.com/ " → trim 得 "https://api.example.com/" → 去尾 / 得 "https://api.example.com"；
        // "https://api.example.com///" → 去全部尾 / → "https://api.example.com"；
        // "/" / "///" / "" / "   " → 归一后为空串 → None；
        // "https://api.example.com/ /" → trim 后尾部是 "/"，去掉后剩下 "https://api.example.com/ "（内部空格保留）。
        assert_eq!(
            v597_sub_base_url_override(Some(" https://api.example.com/ ".to_string())),
            Some("https://api.example.com".to_string())
        );
        assert_eq!(
            v597_sub_base_url_override(Some("https://api.example.com///".to_string())),
            Some("https://api.example.com".to_string())
        );
        assert_eq!(v597_sub_base_url_override(Some("/".to_string())), None);
        assert_eq!(v597_sub_base_url_override(Some("///".to_string())), None);
        assert_eq!(v597_sub_base_url_override(Some("".to_string())), None);
        assert_eq!(v597_sub_base_url_override(Some("   ".to_string())), None);
        assert_eq!(v597_sub_base_url_override(None), None);
        assert_eq!(
            v597_sub_base_url_override(Some("https://api.example.com/ /".to_string())),
            Some("https://api.example.com/ ".to_string())
        );
        // json! 侧验证同函数结果可序列化为预期值。
        let v = json!({"base_url": v597_sub_base_url_override(Some(" https://api.example.com/ ".to_string()))});
        assert_eq!(v["base_url"].as_str(), Some("https://api.example.com"));
        let v2 = json!({"base_url": v597_sub_base_url_override(Some("   ".to_string()))});
        assert!(v2["base_url"].is_null());
    }

    // ---- v0.2.634：登录反代修复（HTML 转义 / state 字段 / upsert 合并保标签 / supports_checkin） ----
    #[test]
    fn v634_html_escape_and_views_and_upsert_keep_tags() {
        assert_eq!(escape_html_text("<a href=\"x\">'&'</a>"), "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;");
        assert_eq!(escape_html_text("正常账号"), "正常账号");

        let dir = sub_tmp_dir("v634");
        let store = SubStore::open_lazy(&dir);
        let views = store.list_views();
        let ck: Vec<&str> = views.iter().filter(|v| v.supports_checkin).map(|v| v.id).collect();
        assert_eq!(ck, vec!["workbuddy", "workbuddy_intl", "trae", "qoder", "codearts", "doubao"]);

        let a1 = store
            .upsert_account("workbuddy", acct("wb_tag", "tok_tag_123456"), true)
            .unwrap();
        store.set_account_tags("workbuddy", &a1.id, vec!["vip".into()]).unwrap();
        let mut relog = acct("wb_tag", "tok_tag_relogin_0000");
        relog.tags = vec![];
        let saved = store.upsert_account("workbuddy", relog, false).unwrap();
        assert_eq!(saved.id, a1.id);
        assert_eq!(saved.tags, vec!["vip".to_string()]);

        // 不同 user_id 的同名 label 不再互相覆盖。
        let mut d1 = acct("same-label", "tok_d1_123456789");
        d1.user_id = Some("u-a".into());
        let sd1 = store.upsert_account("workbuddy", d1, false).unwrap();
        let mut d2 = acct("same-label", "tok_d2_123456789");
        d2.user_id = Some("u-b".into());
        let sd2 = store.upsert_account("workbuddy", d2, false).unwrap();
        assert_ne!(sd1.id, sd2.id);
        assert_eq!(store.list_views()[0].account_count, 3);
    }

    // ---- v0.2.634：回调 state 严格校验（Codex 缺 state / Google 不等 / Trae 不等均拒绝） ----
    #[tokio::test]
    async fn v634_callback_state_checks_reject_mismatch_and_missing() {
        let dir = sub_tmp_dir("v634cb");
        let store = Arc::new(SubStore::open_lazy(&dir));
        let http = Arc::new(HttpPool::new().unwrap());
        let mk = |kind: PendingFlowKind| {
            let fid = format!("flow_{}", random_hex(8));
            store.flows.lock().insert(
                fid.clone(),
                PendingFlow {
                    status: LoginFlowStatus {
                        flow_id: fid.clone(),
                        provider: "codex".into(),
                        mode: "browser".into(),
                        status: "pending".into(),
                        auth_url: None,
                        user_code: None,
                        verification_uri: None,
                        error: None,
                        account_label: None,
                    },
                    kind,
                },
            );
            fid
        };
        let fid = mk(PendingFlowKind::CodexPkce {
            verifier: "v".into(),
            redirect_uri: "http://localhost:1455/auth/callback".into(),
            oauth_state: "st-ok".into(),
        });
        let err = store
            .submit_callback_url(&http, &fid, "http://localhost:1455/auth/callback?code=abc")
            .await
            .unwrap_err();
        assert!(err.contains("缺少 state"), "{err}");
        let err = store
            .submit_callback_url(&http, &fid, "http://localhost:1455/auth/callback?code=abc&state=bad")
            .await
            .unwrap_err();
        assert!(err.contains("state 不匹配"), "{err}");

        let fid = mk(PendingFlowKind::GooglePkce {
            verifier: "v".into(),
            redirect_uri: "http://127.0.0.1:1456/oauth2callback".into(),
            oauth_state: "g-ok".into(),
        });
        let err = store
            .submit_callback_url(&http, &fid, "http://127.0.0.1:1456/oauth2callback?code=abc&state=bad")
            .await
            .unwrap_err();
        assert!(err.contains("Google OAuth state 不匹配"), "{err}");

        let fid = mk(PendingFlowKind::TraeOAuth {
            verifier: "v".into(),
            device: DeviceCredential {
                device_id: "700000000000001".into(),
                private_key_pem: String::new(),
                machine_id: "m".into(),
                app_version: "0.1.45".into(),
                source_app: "test".into(),
            },
            oauth_state: "t-ok".into(),
        });
        let err = store
            .submit_callback_url(&http, &fid, "http://127.0.0.1:17388/authorize?code=abc&login_trace_id=bad")
            .await
            .unwrap_err();
        assert!(err.contains("Trae OAuth state 不匹配"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- v0.2.653：token 尾段长度阈值 `chars.len() <= 6` 抽成纯函数 v653_token_too_short ----
    #[test]
    fn v653_token_too_short_thresholds() {
        // 手算：长度 0..=6 视为过短（`***`），7 起才保留尾段。
        for n in 0usize..=6 {
            assert!(v653_token_too_short(n), "n={n}");
        }
        for n in [7usize, 8, 10, 100, usize::MAX] {
            assert!(!v653_token_too_short(n), "n={n}");
        }
        // 与 token_tail 集成口径一致（多字节字符按 char 计数）。
        assert_eq!(token_tail(""), "***");
        assert_eq!(token_tail("123456"), "***");
        assert_eq!(token_tail("1234567"), "...4567");
        assert_eq!(token_tail("abcdefgh"), "...efgh");
        // 6 个汉字 → 过短；7 个汉字 → 保留末 4 个（按 char 计数，不按字节）。
        assert_eq!(token_tail("中文六个字符"), "***");
        assert_eq!(token_tail("中文六个字符测"), "...个字符测");
        assert_eq!(token_tail("中文六个字符测试"), "...字符测试");
        for tok in ["", "a", "123456", "1234567", "abcdefgh", "中文六个字符测试"] {
            let n = tok.chars().count();
            assert_eq!(
                token_tail(tok) == "***",
                v653_token_too_short(n),
                "tok={tok:?} n={n}"
            );
        }
        // json 数值放进对象里取字段。
        let v = json!({ "short6": v653_token_too_short(6), "short7": v653_token_too_short(7) });
        assert_eq!(v["short6"], true);
        assert_eq!(v["short7"], false);
    }

    // ---- v0.2.666：登录/刷新 P0 修复（同账号合并、结构化错误分类、expires_at、并发锁、统一浏览器头） ----
    #[test]
    fn v666_norm_identity_email_phone_case_and_whitespace() {
        // 邮箱：去空白 + 小写 + 兼容 mailto: 前缀。
        assert_eq!(v666_norm_identity("  User@Example.COM "), "user@example.com");
        assert_eq!(v666_norm_identity("mailto:Foo.Bar @Baz.com"), "foo.bar@baz.com");
        // 手机号：仅数字、空格、+-().，且 >= 7 位数字 → 仅保留数字（+86 与 86 视为同一号码）。
        assert_eq!(v666_norm_identity("+86 138-0013-8000"), "8613800138000");
        assert_eq!(v666_norm_identity("(86) 138 0013 8000"), "8613800138000");
        assert_eq!(v666_norm_identity("138.0013.8000"), "13800138000");
        // 普通文本：折叠空白 + 小写；短数字（<7 位）不按手机处理，仅折叠空白。
        assert_eq!(v666_norm_identity("  Claude   Code Local "), "claude code local");
        assert_eq!(v666_norm_identity("12345"), "12345");
        assert_eq!(v666_norm_identity(""), "");
        assert_eq!(v666_norm_identity("   \t\n "), "");
    }

    #[test]
    fn v666_apply_upsert_merges_same_account_and_keeps_non_default_fields() {
        let mut data = SubStoreFile::default();
        let first = SubAccount {
            id: "acc1".into(),
            label: "User@Example.com".into(),
            access_token: "tok1".into(),
            refresh_token: Some("rt1".into()),
            expires_at: Some(1000),
            renewed_at: Some(900),
            last_error: Some("olderr".into()),
            needs_relogin: true,
            relogin_reason: Some("oldreason".into()),
            refresh_fails: 2,
            ok_count: 5,
            fail_count: 3,
            tags: vec!["vip".into()],
            ..Default::default()
        };
        let saved1 = SubStore::apply_upsert(&mut data, "gemini", first, true);
        assert_eq!(saved1.id, "acc1");

        // 同邮箱（大小写/空白不同）+ 新值全为默认：合并进 acc1，旧计数/标签/错误/续期/过期时间全部保留。
        let mut second = SubAccount {
            label: "  user@example.com ".into(),
            access_token: "tok2".into(),
            refresh_token: Some("rt2".into()),
            ..Default::default()
        };
        second.ok_count = 0;
        second.fail_count = 0;
        let saved2 = SubStore::apply_upsert(&mut data, "gemini", second, false);
        assert_eq!(saved2.id, "acc1");
        assert_eq!(saved2.access_token, "tok2");
        assert_eq!(saved2.refresh_token.as_deref(), Some("rt2"));
        assert_eq!(saved2.ok_count, 5);
        assert_eq!(saved2.fail_count, 3);
        assert_eq!(saved2.tags, vec!["vip".to_string()]);
        assert_eq!(saved2.last_error.as_deref(), Some("olderr"));
        assert!(saved2.needs_relogin);
        assert_eq!(saved2.relogin_reason.as_deref(), Some("oldreason"));
        assert_eq!(saved2.refresh_fails, 2);
        assert_eq!(saved2.expires_at, Some(1000));
        assert_eq!(saved2.renewed_at, Some(900));
        assert_eq!(data.providers["gemini"].accounts.len(), 1);
        // 新标签非默认（非空）时以新值为准（保留旧 id 与计数/标签）。
        assert_eq!(saved2.label, "  user@example.com ");

        // 登录/刷新成功写回（renewed_at + expires_at 非默认）：清掉旧错误与重登标记，仍保计数/标签/旧 id。
        let third = SubAccount {
            label: "USER@EXAMPLE.COM".into(),
            access_token: "tok3".into(),
            refresh_token: Some("rt3".into()),
            expires_at: Some(5600),
            renewed_at: Some(2000),
            ..Default::default()
        };
        let saved3 = SubStore::apply_upsert(&mut data, "gemini", third, false);
        assert_eq!(saved3.id, "acc1");
        assert_eq!(saved3.access_token, "tok3");
        assert_eq!(saved3.ok_count, 5);
        assert_eq!(saved3.fail_count, 3);
        assert_eq!(saved3.tags, vec!["vip".to_string()]);
        assert!(!saved3.needs_relogin);
        assert!(saved3.relogin_reason.is_none());
        assert!(saved3.last_error.is_none());
        assert_eq!(saved3.refresh_fails, 0);
        assert_eq!(saved3.expires_at, Some(5600));
        assert_eq!(saved3.renewed_at, Some(2000));
        assert_eq!(data.providers["gemini"].accounts.len(), 1);

        // 手机号含 +/空格/横线 与纯数字（无国家码前缀差异）合并；归一 user_id 合并。
        let ph1 = SubAccount {
            label: "+86 138-0013-8000".into(),
            access_token: "ph1".into(),
            ..Default::default()
        };
        let s_ph1 = SubStore::apply_upsert(&mut data, "gemini", ph1, false);
        let ph2 = SubAccount {
            label: "8613800138000".into(),
            access_token: "ph2".into(),
            ..Default::default()
        };
        let s_ph2 = SubStore::apply_upsert(&mut data, "gemini", ph2, false);
        assert_eq!(s_ph1.id, s_ph2.id);
        let uid1 = SubAccount {
            label: "label-a".into(),
            user_id: Some("UID-ABC".into()),
            access_token: "u1".into(),
            ..Default::default()
        };
        let suid1 = SubStore::apply_upsert(&mut data, "gemini", uid1, false);
        let uid2 = SubAccount {
            label: "label-b".into(),
            user_id: Some("  uid-abc ".into()),
            access_token: "u2".into(),
            ..Default::default()
        };
        let suid2 = SubStore::apply_upsert(&mut data, "gemini", uid2, false);
        assert_eq!(suid1.id, suid2.id);
        // 双方 user_id 不同：即使 label 归一后相同也绝不合并。
        let d1 = SubAccount {
            label: "same@example.com".into(),
            user_id: Some("u-a".into()),
            access_token: "d1".into(),
            ..Default::default()
        };
        let sd1 = SubStore::apply_upsert(&mut data, "gemini", d1, false);
        let d2 = SubAccount {
            label: " SAME@example.com ".into(),
            user_id: Some("u-b".into()),
            access_token: "d2".into(),
            ..Default::default()
        };
        let sd2 = SubStore::apply_upsert(&mut data, "gemini", d2, false);
        assert_ne!(sd1.id, sd2.id);
        // 空 label 不应把互不相关的账号合并到一起。
        let before = data.providers["gemini"].accounts.len();
        let e1 = SubAccount {
            access_token: "e1".into(),
            ..Default::default()
        };
        let e2 = SubAccount {
            access_token: "e2".into(),
            ..Default::default()
        };
        SubStore::apply_upsert(&mut data, "gemini", e1, false);
        SubStore::apply_upsert(&mut data, "gemini", e2, false);
        assert_eq!(data.providers["gemini"].accounts.len(), before + 2);
    }

    #[test]
    fn v666_refresh_error_is_fatal_structured_and_word_boundary() {
        for msg in [
            "[fatal] anything at all",
            "WorkBuddy 刷新失败 (200, [fatal], code=12153): token gone",
            "Trae refresh 失败 (200, [fatal], code=20101, standard_code=none): refresh token invalid",
            "Google refresh 被拒绝 (400): {\"error\":\"invalid_grant\"}",
            "Google refresh 被拒绝 (401): unauthorized",
            "Codex refresh 被拒绝 (403 Forbidden)",
            "refresh_token invalid_token",
            "token revoked by server",
            "HTTP 401",
            "status=403",
            "err 12153",
            "code 20101",
            "devicecredential missing",
            "Trae 缺少 DeviceCredential（设备凭据）",
            "refresh_token 已失效，请重新登录",
            "access_denied",
        ] {
            assert!(refresh_error_is_fatal(msg), "expected fatal: {msg}");
        }
        for msg in [
            "temporary network timeout",
            "connection reset by peer",
            "operating system timed out",
            // 结构化 [retryable] 优先：即使正文里带 20101 / invalid_grant 也不判 fatal。
            "[retryable] Trae refresh 失败 (502, [retryable], code=20101): invalid_grant",
            "[retryable] WorkBuddy 刷新令牌网络错误: connection reset",
            // 裸 expired 不再 fatal（旧实现误判）。
            "access token expired",
            "certificate expired",
            // 裸 401/403 子串不再误匹配（1401/1403/x401y/4030ms 均非 fatal）。
            "error 1401",
            "error 1403",
            "x401y",
            "4010 invalid",
            "timeout after 4030ms",
            "refresh_tokenization failed",
        ] {
            assert!(!refresh_error_is_fatal(msg), "expected non-fatal: {msg}");
        }
        // 应用记账：fatal 置 needs_relogin + 短原因；非 fatal 只记 last_error。
        let mut acct = SubAccount::default();
        apply_refresh_failure(&mut acct, "access token expired");
        assert!(!acct.needs_relogin);
        assert_eq!(acct.refresh_fails, 1);
        apply_refresh_failure(&mut acct, "error 1401");
        assert!(!acct.needs_relogin);
        apply_refresh_failure(&mut acct, "WorkBuddy 刷新失败 (200, [fatal], code=12153): x");
        assert!(acct.needs_relogin);
        assert_eq!(acct.refresh_fails, 3);
        assert!(acct
            .relogin_reason
            .as_deref()
            .is_some_and(|r| r.contains("12153")));
    }

    #[test]
    fn v666_short_relogin_reason_variants_and_clip() {
        let cases = [
            ("invalid_grant", "invalid_grant"),
            ("[fatal] code=12153 revoked", "12153"),
            ("[fatal] code=20101 refresh token invalid", "20101"),
            ("Google (401): unauthorized", "401"),
            ("Codex (403 Forbidden)", "403"),
            ("Trae 缺少 DeviceCredential（设备凭据）", "DeviceCredential"),
            ("token revoked", "revoked"),
            ("refresh_token invalid_token", "refresh_token"),
        ];
        for (err, needle) in cases {
            let r = short_relogin_reason(err);
            assert!(r.contains(needle), "err={err} reason={r}");
            assert!(r.chars().count() <= 120, "err={err} len={}", r.chars().count());
        }
        // 未知长错误：总长度也裁剪到 <= 120 字符。
        let long = "x".repeat(300);
        let r = short_relogin_reason(&long);
        assert!(r.starts_with("刷新失败，请重新登录："));
        assert_eq!(r.chars().count(), 120);
    }

    #[test]
    fn v666_login_expires_at_parses_and_falls_back() {
        let now = 1_800_000_000u64;
        assert_eq!(v666_login_expires_at(&json!({"expires_in": 3600}), now), now + 3600);
        assert_eq!(v666_login_expires_at(&json!({"expiresIn": 1800}), now), now + 1800);
        assert_eq!(v666_login_expires_at(&json!({"expires_in": " 900 "}), now), now + 900);
        assert_eq!(v666_login_expires_at(&json!({"ExpiresIn": 7200}), now), now + 7200);
        // 缺失 / 0 / 负数 / 非数字 / null → 保守回落 3600s（1800..=3600 区间）。
        for v in [
            json!({}),
            json!({"expires_in": 0}),
            json!({"expires_in": -1}),
            json!({"expires_in": "0"}),
            json!({"expires_in": "abc"}),
            json!({"expires_in": null}),
            json!({"expires_in": 12.5}),
        ] {
            let got = v666_login_expires_at(&v, now);
            assert_eq!(got, now + 3600, "v={v}");
            assert!((now + 1800..=now + 3600).contains(&got));
        }
        // 极端值走饱和加法不回绕。
        assert_eq!(
            v666_login_expires_at(&json!({"expires_in": u64::MAX}), now),
            u64::MAX
        );
        assert_eq!(v666_login_expires_at(&json!({"expires_in": 60}), u64::MAX), u64::MAX);
    }

    #[test]
    fn v666_sub_browser_headers_unified_and_safe() {
        let hs = v666_sub_browser_headers("https://auth.openai.com", "https://auth.openai.com/");
        // 手算：8 个键（UA / Accept / Accept-Language / Origin / Referer / 3 个 Client-Hint）。
        assert_eq!(hs.len(), 8);
        let kv = |k: &str| hs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        assert_eq!(kv("user-agent"), Some(V666_SUB_BROWSER_UA));
        assert!(kv("user-agent").unwrap().contains("Chrome/147"));
        assert_eq!(kv("origin"), Some("https://auth.openai.com"));
        assert_eq!(kv("referer"), Some("https://auth.openai.com/"));
        assert_eq!(kv("sec-ch-ua-mobile"), Some("?0"));
        assert_eq!(kv("sec-ch-ua-platform"), Some("\"Windows\""));
        assert!(kv("sec-ch-ua").unwrap().contains("Chromium"));
        assert!(kv("accept").unwrap().contains("application/json"));
        assert!(!hs
            .iter()
            .any(|(k, _)| *k == "authorization" || k.contains("cookie") || k.contains("refresh")));
    }

    #[test]
    fn v666_provider_has_auto_refresh_table() {
        for p in ["workbuddy", "workbuddy_intl", "trae", "codex", "gemini", "qoder", "copilot"] {
            assert!(v666_provider_has_auto_refresh(p), "{p}");
        }
        for p in ["claude", "codearts", "doubao", "", "unknown"] {
            assert!(!v666_provider_has_auto_refresh(p), "{p}");
        }
    }

    #[tokio::test]
    async fn v666_ensure_valid_token_per_account_lock_and_unsupported_reason() {
        let (store, dir) = temp_sub_store("v666lock");
        let http = Arc::new(HttpPool::new().unwrap());
        let now = now_epoch_secs();
        let saved = store
            .upsert_account(
                "claude",
                SubAccount {
                    id: "claude-acc-1".into(),
                    label: "claude non-near".into(),
                    access_token: "tok-claude-123456".into(),
                    refresh_token: Some("rt-claude".into()),
                    expires_at: Some(now + 3600),
                    enabled: true,
                    ..Default::default()
                },
                true,
            )
            .unwrap();

        // 锁键：同 provider + 同 id 返回同一把 Arc；不同 id 不同 Arc。
        let l1 = store.account_refresh_lock("claude", &saved);
        let l2 = store.account_refresh_lock("claude", &saved);
        assert!(Arc::ptr_eq(&l1, &l2));
        let mut other = saved.clone();
        other.id = "claude-acc-2".into();
        let l3 = store.account_refresh_lock("claude", &other);
        assert!(!Arc::ptr_eq(&l1, &l3));
        // id 为空时按归一 user_id / label 回退建键：大小写空白不同仍同一把锁。
        let mut a = SubAccount::default();
        a.user_id = Some("UID-XYZ".into());
        let mut b = SubAccount::default();
        b.user_id = Some(" uid-xyz ".into());
        assert!(Arc::ptr_eq(
            &store.account_refresh_lock("workbuddy", &a),
            &store.account_refresh_lock("workbuddy", &b)
        ));

        // 不支持自动刷新的 provider（claude 有 rt 且未临期）：非强刷也要写入明确 relogin_reason，
        // 但不置 needs_relogin（不误标红）。
        let mut check = saved.clone();
        store
            .ensure_valid_token(&http, "claude", &mut check, false)
            .await
            .unwrap();
        assert!(!check.needs_relogin);
        let reason = check.relogin_reason.clone().expect("explicit relogin_reason");
        assert!(reason.contains("暂不支持自动刷新"), "{reason}");

        // 同账号串行化：手工占住 claude-acc-1 的异步锁期间，ensure_valid_token 必须等待；
        // 不同账号（claude-acc-2）不被阻塞。
        let store = Arc::new(store);
        let lock = store.account_refresh_lock("claude", &saved);
        let guard = lock.lock().await;
        let handle = {
            let store = store.clone();
            let http = http.clone();
            let mut acct = saved.clone();
            tokio::spawn(async move {
                store.ensure_valid_token(&http, "claude", &mut acct, false).await
            })
        };
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(
            !handle.is_finished(),
            "same-account refresh must wait on the per-account lock"
        );
        let mut other_acct = saved.clone();
        other_acct.id = "claude-acc-2".into();
        let other_res = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            store.ensure_valid_token(&http, "claude", &mut other_acct, false),
        )
        .await
        .expect("different account must not be blocked by another account's lock");
        assert!(other_res.is_ok());
        drop(guard);
        let res = tokio::time::timeout(std::time::Duration::from_secs(1), handle)
            .await
            .expect("same-account refresh should finish after lock release")
            .unwrap();
        assert!(res.is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v667_apply_upsert_preserves_user_id_when_incoming_missing() {
        let mut data = SubStoreFile::default();
        let first = SubAccount {
            id: "acc-uid".into(),
            label: "same@example.com".into(),
            user_id: Some("UID-A".into()),
            access_token: "t1".into(),
            ..Default::default()
        };
        let saved1 = SubStore::apply_upsert(&mut data, "gemini", first, true);
        assert_eq!(saved1.id, "acc-uid");

        // 新值无 user_id（None）：按 label 合并，但必须保留旧 user_id。
        let reimport = SubAccount {
            label: " SAME@example.com ".into(),
            access_token: "t2".into(),
            ..Default::default()
        };
        let saved2 = SubStore::apply_upsert(&mut data, "gemini", reimport, false);
        assert_eq!(saved2.id, "acc-uid");
        assert_eq!(saved2.access_token, "t2");
        assert_eq!(saved2.user_id.as_deref(), Some("UID-A"));

        // 空白 user_id 同样视为缺失并保留旧值。
        let reimport_blank = SubAccount {
            label: "same@example.com".into(),
            user_id: Some("   ".into()),
            access_token: "t3".into(),
            ..Default::default()
        };
        let saved3 = SubStore::apply_upsert(&mut data, "gemini", reimport_blank, false);
        assert_eq!(saved3.id, "acc-uid");
        assert_eq!(saved3.user_id.as_deref(), Some("UID-A"));

        // 身份保留后，同 label 但不同 user_id 的账号绝不能再被误合并。
        let other = SubAccount {
            label: "same@example.com".into(),
            user_id: Some("uid-b".into()),
            access_token: "t4".into(),
            ..Default::default()
        };
        let saved4 = SubStore::apply_upsert(&mut data, "gemini", other, false);
        assert_ne!(saved4.id, "acc-uid");
        assert_eq!(data.providers["gemini"].accounts.len(), 2);
    }

    #[tokio::test]
    async fn v667_ensure_valid_token_reloads_latest_snapshot_after_lock() {
        let (store, dir) = temp_sub_store("v667reload");
        let http = Arc::new(HttpPool::new().unwrap());
        let now = now_epoch_secs();
        let fresh_exp = now.saturating_add(3600);
        store
            .upsert_account(
                "workbuddy",
                SubAccount {
                    id: "wb-acc-1".into(),
                    label: "User@Example.com".into(),
                    access_token: "new-tok-123456".into(),
                    refresh_token: None,
                    expires_at: Some(fresh_exp),
                    enabled: true,
                    renewed_at: Some(now),
                    ..Default::default()
                },
                true,
            )
            .unwrap();
        // 模拟后台续期持有的旧快照：过期时间已临期、token 仍是旧的。
        let mut stale = SubAccount {
            id: "wb-acc-1".into(),
            label: "User@Example.com".into(),
            access_token: "old-tok-123456".into(),
            refresh_token: None,
            expires_at: Some(now.saturating_sub(10)),
            enabled: true,
            ..Default::default()
        };
        store
            .ensure_valid_token(&http, "workbuddy", &mut stale, false)
            .await
            .unwrap();
        // 拿到锁后必须采用最新快照：不应停留在旧 token / 旧过期时间。
        assert_eq!(stale.access_token, "new-tok-123456");
        assert_eq!(stale.expires_at, Some(fresh_exp));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v668_apply_upsert_preserves_cooldown_on_partial_merge_but_clears_on_login() {
        let mut data = SubStoreFile::default();
        let first = SubAccount {
            id: "acc-cool".into(),
            label: "cool@example.com".into(),
            user_id: Some("UID-COOL".into()),
            access_token: "t1".into(),
            cooldown_until: 12_345,
            needs_relogin: true,
            relogin_reason: Some("old".into()),
            refresh_fails: 2,
            ..Default::default()
        };
        SubStore::apply_upsert(&mut data, "gemini", first, true);

        // 局部更新（renewed_at 缺省、cooldown_until 默认 0）：保留旧冷却与错误态。
        let partial = SubAccount {
            label: "cool@example.com".into(),
            access_token: "t2".into(),
            ..Default::default()
        };
        let merged = SubStore::apply_upsert(&mut data, "gemini", partial, false);
        assert_eq!(merged.id, "acc-cool");
        assert_eq!(merged.cooldown_until, 12_345);
        assert!(merged.needs_relogin);
        assert_eq!(merged.refresh_fails, 2);
        assert_eq!(merged.user_id.as_deref(), Some("UID-COOL"));

        // 非默认冷却显式传入时仍以新值为准。
        let override_cool = SubAccount {
            label: "cool@example.com".into(),
            access_token: "t2b".into(),
            cooldown_until: 99_999,
            ..Default::default()
        };
        let merged2 = SubStore::apply_upsert(&mut data, "gemini", override_cool, false);
        assert_eq!(merged2.cooldown_until, 99_999);

        // 登录/刷新成功写回（renewed_at 非默认）：清掉旧冷却与重登标记。
        let relogin = SubAccount {
            label: "cool@example.com".into(),
            access_token: "t3".into(),
            renewed_at: Some(2_000),
            expires_at: Some(5_600),
            ..Default::default()
        };
        let merged3 = SubStore::apply_upsert(&mut data, "gemini", relogin, false);
        assert_eq!(merged3.id, "acc-cool");
        assert_eq!(merged3.cooldown_until, 0);
        assert!(!merged3.needs_relogin);
        assert!(merged3.relogin_reason.is_none());
        assert_eq!(merged3.refresh_fails, 0);
        assert_eq!(merged3.user_id.as_deref(), Some("UID-COOL"));
        assert_eq!(data.providers["gemini"].accounts.len(), 1);
    }

    #[test]
    fn v670_apply_upsert_preserves_refresh_token_and_identity_metadata() {
        let mut data = SubStoreFile::default();
        let dev = DeviceCredential {
            device_id: "dev-1".into(),
            machine_id: "mach-1".into(),
            private_key_pem: "pem-1".into(),
            app_version: "1.0.0".into(),
            source_app: "Trae".into(),
        };
        let first = SubAccount {
            id: "acc-meta".into(),
            label: "meta@example.com".into(),
            user_id: Some("UID-META".into()),
            access_token: "at1".into(),
            refresh_token: Some("rt-old".into()),
            account_id: Some("acct-1".into()),
            enterprise_id: Some("ent-1".into()),
            domain: Some("corp.example.com".into()),
            project_id: Some("proj-1".into()),
            device: Some(dev.clone()),
            renewed_at: Some(100),
            ..Default::default()
        };
        SubStore::apply_upsert(&mut data, "trae", first, true);

        // 重新登录写回（renewed_at 非默认）但未带 refresh_token 与身份元数据：旧值必须保留。
        let relogin = SubAccount {
            label: " META@example.com ".into(),
            access_token: "at2".into(),
            expires_at: Some(5000),
            renewed_at: Some(200),
            ..Default::default()
        };
        let merged = SubStore::apply_upsert(&mut data, "trae", relogin, false);
        assert_eq!(merged.id, "acc-meta");
        assert_eq!(merged.access_token, "at2");
        assert_eq!(merged.refresh_token.as_deref(), Some("rt-old"));
        assert_eq!(merged.account_id.as_deref(), Some("acct-1"));
        assert_eq!(merged.enterprise_id.as_deref(), Some("ent-1"));
        assert_eq!(merged.domain.as_deref(), Some("corp.example.com"));
        assert_eq!(merged.project_id.as_deref(), Some("proj-1"));
        assert_eq!(merged.device.as_ref().map(|d| d.device_id.as_str()), Some("dev-1"));
        assert_eq!(merged.user_id.as_deref(), Some("UID-META"));

        // 空白 refresh_token 同样视为缺失并保留旧值。
        let blank = SubAccount {
            label: "meta@example.com".into(),
            access_token: "at3".into(),
            refresh_token: Some("   ".into()),
            ..Default::default()
        };
        let merged_blank = SubStore::apply_upsert(&mut data, "trae", blank, false);
        assert_eq!(merged_blank.refresh_token.as_deref(), Some("rt-old"));

        // 新值非空时以新值为准（轮换 refresh_token / 更新设备与元数据）。
        let dev2 = DeviceCredential {
            device_id: "dev-2".into(),
            ..dev.clone()
        };
        let rotated = SubAccount {
            label: "meta@example.com".into(),
            access_token: "at4".into(),
            refresh_token: Some("rt-new".into()),
            account_id: Some("acct-2".into()),
            enterprise_id: Some("ent-2".into()),
            domain: Some("new.example.com".into()),
            project_id: Some("proj-2".into()),
            device: Some(dev2),
            renewed_at: Some(300),
            ..Default::default()
        };
        let merged_rot = SubStore::apply_upsert(&mut data, "trae", rotated, false);
        assert_eq!(merged_rot.refresh_token.as_deref(), Some("rt-new"));
        assert_eq!(merged_rot.account_id.as_deref(), Some("acct-2"));
        assert_eq!(merged_rot.enterprise_id.as_deref(), Some("ent-2"));
        assert_eq!(merged_rot.domain.as_deref(), Some("new.example.com"));
        assert_eq!(merged_rot.project_id.as_deref(), Some("proj-2"));
        assert_eq!(merged_rot.device.as_ref().map(|d| d.device_id.as_str()), Some("dev-2"));
        assert_eq!(data.providers["trae"].accounts.len(), 1);
    }

    #[test]
    fn v670_qoder_poll_errors_classified_for_fatal_and_retryable() {
        // 致命：401/403、4xx 的 access_denied / expired_token 变体 -> 轮询立即终止并标需重登。
        for (st, body) in [
            (401u16, "unauthorized"),
            (403, "forbidden"),
            (400, "{\"error\":\"access_denied\"}"),
            (400, "{\"error\":\"expired_token\"}"),
            (400, "token_expired"),
            (400, "refresh_token_expired"),
            (400, "invalid token"),
            (400, "token invalid"),
            (400, "{\"error\":\"invalid_grant\"}"),
        ] {
            let e = extra_providers::v668_qoder_refresh_error(st, "轮询", body);
            assert!(e.contains("[fatal]"), "st={st} e={e}");
            assert!(refresh_error_is_fatal(&e), "st={st} e={e}");
        }
        // 可重试：网络错误(status=0)、429、5xx、200 缺 token（如 pending 回包）-> 继续轮询。
        for (st, body) in [
            (0u16, "connection reset"),
            (429, "too many requests"),
            (502, "bad gateway"),
            (500, "expired_token"),
            (200, "响应缺少 token: {\"error\":\"authorization_pending\"}"),
        ] {
            let e = extra_providers::v668_qoder_refresh_error(st, "轮询", body);
            assert!(e.contains("[retryable]"), "st={st} e={e}");
            assert!(!refresh_error_is_fatal(&e), "st={st} e={e}");
        }
    }

    #[test]
    fn v671_apply_upsert_preserves_device_when_incoming_incomplete() {
        let mut data = SubStoreFile::default();
        let dev = DeviceCredential {
            device_id: "dev-1".into(),
            machine_id: "mach-1".into(),
            private_key_pem: "pem-1".into(),
            app_version: "1.0.0".into(),
            source_app: "Trae".into(),
        };
        let first = SubAccount {
            id: "acc-dev".into(),
            label: "dev@example.com".into(),
            access_token: "at1".into(),
            device: Some(dev.clone()),
            renewed_at: Some(100),
            ..Default::default()
        };
        SubStore::apply_upsert(&mut data, "trae", first, true);

        // 新值携带残缺 DeviceCredential（任一关键字段空白）时保留旧的有效设备。
        for bad in [
            DeviceCredential { device_id: "  ".into(), ..dev.clone() },
            DeviceCredential { machine_id: String::new(), ..dev.clone() },
            DeviceCredential { private_key_pem: String::new(), ..dev.clone() },
        ] {
            let relogin = SubAccount {
                label: "dev@example.com".into(),
                access_token: "at2".into(),
                device: Some(bad),
                renewed_at: Some(200),
                ..Default::default()
            };
            let merged = SubStore::apply_upsert(&mut data, "trae", relogin, false);
            assert_eq!(merged.id, "acc-dev");
            assert_eq!(merged.device.as_ref().map(|d| d.device_id.as_str()), Some("dev-1"));
            assert_eq!(merged.device.as_ref().map(|d| d.machine_id.as_str()), Some("mach-1"));
            assert_eq!(merged.device.as_ref().map(|d| d.private_key_pem.as_str()), Some("pem-1"));
        }

        // 完整新设备仍以新值为准。
        let dev2 = DeviceCredential { device_id: "dev-2".into(), ..dev.clone() };
        let relogin2 = SubAccount {
            label: "dev@example.com".into(),
            access_token: "at3".into(),
            device: Some(dev2),
            renewed_at: Some(300),
            ..Default::default()
        };
        let merged2 = SubStore::apply_upsert(&mut data, "trae", relogin2, false);
        assert_eq!(merged2.device.as_ref().map(|d| d.device_id.as_str()), Some("dev-2"));
        assert_eq!(data.providers["trae"].accounts.len(), 1);
    }

    #[test]
    fn v671_qoder_machine_id_and_fatal_keywords_aligned() {
        // 非空白 account_id 去首尾空白后复用。
        assert_eq!(v671_qoder_machine_id(Some("  abc-123 ")), "abc-123");
        // 缺失 / 空白时生成合法 UUID，不再把空串写进 Cosy-MachineId。
        for raw in [None, Some(""), Some("   ")] {
            let id = v671_qoder_machine_id(raw);
            assert_eq!(id.len(), 36, "raw={raw:?} id={id}");
            assert_eq!(id.chars().filter(|c| *c == '-').count(), 4, "id={id}");
            assert!(id.chars().all(|c| c.is_ascii_hexdigit() || c == '-'), "id={id}");
        }
        assert_ne!(v671_qoder_machine_id(None), v671_qoder_machine_id(None));
        // 致命词表补齐 invalid token / token invalid / 已被撤销；[retryable] 与裸 expired 不回退。
        for msg in ["invalid token", "token invalid", "token 已被撤销", "access_denied"] {
            assert!(refresh_error_is_fatal(msg), "msg={msg}");
        }
        for msg in ["access token expired", "[retryable] invalid token", "connection reset"] {
            assert!(!refresh_error_is_fatal(msg), "msg={msg}");
        }
    }

    #[test]
    fn v673_oauth_refresh_parse_error_and_nonempty_token_helpers() {
        // 401/403 的非 JSON 响应必须标 fatal，避免被当成可重试错误无限重试。
        for st in [401u16, 403] {
            let e = v673_oauth_refresh_parse_error(st, "Codex", "unexpected EOF");
            assert!(e.contains("[fatal]"), "st={st} e={e}");
            assert!(e.contains(&st.to_string()), "st={st} e={e}");
            assert!(e.contains("Codex refresh"), "e={e}");
            assert!(refresh_error_is_fatal(&e), "st={st} e={e}");
        }
        // 其余状态（网络错误 0、429、5xx、普通 4xx）标 retryable；超长细节裁剪。
        for st in [0u16, 400, 429, 500, 502] {
            let e = v673_oauth_refresh_parse_error(st, "Google", &"x".repeat(500));
            assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "st={st} e={e}");
            assert!(!refresh_error_is_fatal(&e), "st={st} e={e}");
            assert!(e.chars().count() < 260, "len={}", e.chars().count());
        }
        // 凭据提取：trim 后非空才返回；空白/非字符串/缺失一律 None。
        let v = json!({"refresh_token": "  rt_new  ", "access_token": "   ", "token": 123});
        assert_eq!(v673_pick_nonempty_str(&v, "refresh_token").as_deref(), Some("rt_new"));
        assert_eq!(v673_pick_nonempty_str(&v, "access_token"), None);
        assert_eq!(v673_pick_nonempty_str(&v, "token"), None);
        assert_eq!(v673_pick_nonempty_str(&v, "missing"), None);
        // 过期时间：0 视为无效归一为 None，正常值与 None 不变。
        assert_eq!(v673_sanitize_expires_at(Some(0)), None);
        assert_eq!(v673_sanitize_expires_at(None), None);
        assert_eq!(v673_sanitize_expires_at(Some(1_700_000_000)), Some(1_700_000_000));
        // apply_upsert：incoming expires_at=Some(0) 不覆盖旧的有效过期时间。
        let mut data = SubStoreFile::default();
        let first = SubAccount {
            id: "acc-exp".into(),
            label: "exp@example.com".into(),
            access_token: "t1".into(),
            expires_at: Some(9_999),
            ..Default::default()
        };
        SubStore::apply_upsert(&mut data, "codex", first, true);
        let partial = SubAccount {
            label: "exp@example.com".into(),
            access_token: "t2".into(),
            expires_at: Some(0),
            ..Default::default()
        };
        let merged = SubStore::apply_upsert(&mut data, "codex", partial, false);
        assert_eq!(merged.id, "acc-exp");
        assert_eq!(merged.expires_at, Some(9_999));
        // 新账号 Some(0) 归一为 None，而不是写入 0。
        let fresh = SubAccount {
            label: "new@example.com".into(),
            access_token: "t3".into(),
            expires_at: Some(0),
            ..Default::default()
        };
        let saved = SubStore::apply_upsert(&mut data, "codex", fresh, false);
        assert_eq!(saved.expires_at, None);
    }

    #[test]
    fn v674_oauth_refresh_http_error_classifies_and_clips() {
        // 401/403 与 4xx 致命关键词 -> [fatal]。
        for (st, body) in [
            (401u16, json!({})),
            (403, json!({"error": "forbidden"})),
            (400, json!({"error": "invalid_grant"})),
            (400, json!({"error": "expired_token"})),
            (200, json!({"error": "access_denied"})),
        ] {
            let e = v674_oauth_refresh_http_error(st, "Google", &body);
            assert!(e.contains("[fatal]"), "st={st} e={e}");
            assert!(refresh_error_is_fatal(&e), "st={st} e={e}");
            assert!(e.contains("Google refresh 被拒绝"), "e={e}");
        }
        // 0 / 429 / 5xx 与普通 4xx -> [retryable]，即使正文回显 invalid_grant。
        for (st, body) in [
            (0u16, json!({"error": "invalid_grant"})),
            (429, json!({"error": "invalid_token"})),
            (500, json!({"error": "invalid_grant"})),
            (502, json!({"error": "invalid_token"})),
            (400, json!({"error": "invalid_request"})),
        ] {
            let e = v674_oauth_refresh_http_error(st, "Codex", &body);
            assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "st={st} e={e}");
            assert!(!refresh_error_is_fatal(&e), "st={st} e={e}");
        }
        // 超长正文裁剪，错误文本长度受控。
        let big = json!({"error": "invalid_request", "detail": "x".repeat(1000)});
        let e = v674_oauth_refresh_http_error(400, "Codex", &big);
        assert!(e.chars().count() < 280, "len={}", e.chars().count());
    }

    #[test]
    fn v675_oauth_refresh_success_token_handles_2xx_business_error_and_missing_token() {
        // 正常 2xx：返回 trim 后的 access_token，error: null / "" 不误判。
        assert_eq!(
            v675_oauth_refresh_success_token(
                200,
                "Codex",
                &json!({"access_token": "  at_new  ", "error": null, "error_description": ""})
            )
            .unwrap(),
            "at_new"
        );
        assert_eq!(
            v675_oauth_refresh_success_token(200, "Google", &json!({"access_token": "g_at", "error": ""}))
                .unwrap(),
            "g_at"
        );
        // 2xx 带残留 token 但显式致命 error 字段 -> [fatal]。
        for (op, v) in [
            ("Google", json!({"error": "invalid_grant", "access_token": "stale"})),
            ("Codex", json!({"error": "access_denied", "access_token": "stale"})),
            ("Google", json!({"error_description": "refresh_token expired", "access_token": "stale"})),
        ] {
            let e = v675_oauth_refresh_success_token(200, op, &v).unwrap_err();
            assert!(e.contains("[fatal]"), "op={op} v={v} e={e}");
            assert!(refresh_error_is_fatal(&e), "op={op} v={v} e={e}");
            assert!(e.contains(op), "e={e}");
        }
        // 2xx 带残留 token 但非致命 error 字段 -> [retryable]，不当成功也不误标重登。
        for v in [
            json!({"error": "server_error", "access_token": "stale"}),
            json!({"error": {"code": "temporarily_unavailable"}, "access_token": "stale"}),
        ] {
            let e = v675_oauth_refresh_success_token(200, "Codex", &v).unwrap_err();
            assert!(e.contains("[retryable]") && !e.contains("[fatal]"), "v={v} e={e}");
            assert!(!refresh_error_is_fatal(&e), "v={v} e={e}");
        }
        // 2xx 缺失 / 空白 / 非字符串 access_token -> 结构化 [retryable]，不再裸拼整段 JSON。
        for v in [
            json!({}),
            json!({"access_token": ""}),
            json!({"access_token": "   "}),
            json!({"access_token": 123}),
        ] {
            let e = v675_oauth_refresh_success_token(200, "Google", &v).unwrap_err();
            assert!(e.contains("[retryable]") && e.contains("未返回 access_token"), "v={v} e={e}");
            assert!(!refresh_error_is_fatal(&e), "v={v} e={e}");
            assert!(e.chars().count() < 260, "v={v} len={}", e.chars().count());
        }
        // 超长正文裁剪，错误文本长度受控。
        let big = json!({"access_token": "", "padding": "x".repeat(2000)});
        let e = v675_oauth_refresh_success_token(200, "Codex", &big).unwrap_err();
        assert!(e.chars().count() < 260, "len={}", e.chars().count());
    }

    // ---- v0.2.678：豆包 Cookie 账号强制刷新不再被当成「暂未接入」，损坏 Cookie 明确标重登 ----
    #[test]
    fn v678_doubao_cookie_credential_detection() {
        for good in [
            "sessionid=abc",
            "Cookie: sessionid=abc",
            "cookie: sessionid_ss=abc; sid_guard=xyz",
            "sid_guard=x; sessionid=abc",
            "sessionid = abc",
        ] {
            assert!(v678_doubao_is_cookie_credential(good), "good={good}");
        }
        for bad in ["", "   ", "tok-doubao-123456", "plain-token"] {
            assert!(!v678_doubao_is_cookie_credential(bad), "bad={bad}");
        }
    }

    #[tokio::test]
    async fn v678_doubao_cookie_force_refresh_validates_and_clears_relogin() {
        let (store, dir) = temp_sub_store("v678doubao");
        let http = HttpPool::new().unwrap();
        let saved = store
            .upsert_account(
                "doubao",
                SubAccount {
                    id: "doubao-cookie-1".into(),
                    label: "豆包 Cookie".into(),
                    access_token: "Cookie: sessionid=abc; sid_guard=xyz".into(),
                    refresh_token: None,
                    enabled: true,
                    needs_relogin: true,
                    relogin_reason: Some("旧错误".into()),
                    last_error: Some("旧错误".into()),
                    refresh_fails: 2,
                    ..Default::default()
                },
                true,
            )
            .unwrap();
        let mut acct = saved.clone();
        store
            .ensure_valid_token(&http, "doubao", &mut acct, true)
            .await
            .expect("valid doubao cookie force refresh should succeed");
        assert_eq!(acct.access_token, "sessionid=abc; sid_guard=xyz");
        assert!(!acct.needs_relogin);
        assert!(acct.relogin_reason.is_none());
        assert!(acct.last_error.is_none());
        assert_eq!(acct.refresh_fails, 0);
        assert!(acct.renewed_at.is_some());
        let reopened = SubStore::open_lazy(&dir);
        let view = reopened
            .list_views()
            .into_iter()
            .find(|p| p.id == "doubao")
            .and_then(|p| p.accounts.into_iter().find(|a| a.id == saved.id))
            .unwrap();
        assert!(!view.needs_relogin);
        assert!(view.relogin_reason.is_none());
        assert_eq!(view.refresh_fails, 0);
        assert!(view.renewed_at.is_some());

        // 损坏 Cookie（空 sessionid）强制刷新：Err + needs_relogin，且错误不回显/不泄露原值。
        let bad = store
            .upsert_account(
                "doubao",
                SubAccount {
                    id: "doubao-cookie-2".into(),
                    label: "豆包坏 Cookie".into(),
                    access_token: "sessionid=SECRETVALUE".into(),
                    enabled: true,
                    ..Default::default()
                },
                true,
            )
            .unwrap();
        let mut acct_bad = bad.clone();
        // 先正常强制刷新应成功（合法 cookie）。
        store
            .ensure_valid_token(&http, "doubao", &mut acct_bad, true)
            .await
            .unwrap();
        assert_eq!(acct_bad.access_token, "sessionid=SECRETVALUE");

        // 写入真正损坏的 Cookie 后再强刷。
        let mut broken = bad.clone();
        broken.access_token = "sessionid=bad value".into();
        let mut broken = store.upsert_account("doubao", broken, true).unwrap();
        let err = store
            .ensure_valid_token(&http, "doubao", &mut broken, true)
            .await
            .expect_err("broken cookie must fail refresh");
        assert!(err.contains("Cookie"), "{err}");
        assert!(!err.contains("bad value"), "error leaked raw cookie: {err}");
        assert!(broken.needs_relogin);
        assert!(broken
            .relogin_reason
            .as_deref()
            .is_some_and(|r| r.contains("Cookie")));
        assert_eq!(broken.refresh_fails, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
