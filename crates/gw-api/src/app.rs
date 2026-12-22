//! 应用状态与服务装配。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use gw_runtime::caps::CapsDb;
use gw_runtime::checkin::{Checkiner, StateStore};
use gw_runtime::proxy::ProxyPool;
use gw_runtime::registry::Registry;
use gw_runtime::state::State;
use gw_runtime::upstream::HttpPool;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;

use crate::history::HistStore;
use crate::keys::{KeyStore, SubKeyAuth};
use crate::mask::MaskStats;

#[derive(Debug, Clone, Serialize)]
pub struct BgJobState {
    pub state: String,
    pub target: Option<String>,
    pub started: u64,
    pub finished: u64,
    pub ok: Option<bool>,
    pub output: String,
}

impl Default for BgJobState {
    fn default() -> Self {
        Self {
            state: "idle".into(),
            target: None,
            started: 0,
            finished: 0,
            ok: None,
            output: String::new(),
        }
    }
}

/// 运行期共享上下文（`Arc` 克隆进每个 handler）。
pub struct App {
    pub registry: Registry,
    pub state: Arc<State>,
    pub http: Arc<HttpPool>,
    pub pool: Arc<ProxyPool>,
    pub checkin: Arc<Checkiner>,
    pub checkin_state: Arc<StateStore>,
    /// 站方能力探测快照（`chat_caps.d/`），没这个目录就整体退化为"无依据"
    pub caps: Arc<CapsDb>,
    /// 站点×模型 30 天成功率与小时级 token 统计
    pub hist: Arc<HistStore>,
    /// 分级子 Key (`ck_xxx`) 与内存态隐私脱敏开关/统计
    pub subkeys: Arc<KeyStore>,
    /// 订阅账号池（WorkBuddy / Trae / Codex / Copilot / Gemini / Claude），关闭时零内存
    pub subs: Arc<gw_runtime::subscriptions::SubStore>,
    /// 弹性路由策略（Node 链 / 6 模式 / 伪流式 / 竞速对冲），默认全走原生 picker
    pub routing_policy: Arc<crate::routing_policy::RoutingPolicyStore>,
    /// 随机错峰防风控签到调度与本地统一转发代理口（均按需开启，关闭零内存）
    pub random_checkin: Arc<gw_runtime::random_checkin::RandomCheckinStore>,
    pub local_forward: Arc<gw_runtime::local_proxy::LocalForwardProxy>,
    /// 统一 SQLite 用量账本与自签名 HTTPS/MITM 管理器（关闭零连接/零监听）
    pub ledger: Arc<crate::ledger::LedgerStore>,
    /// 调用历史持久化（默认关闭，零连接零内存）
    pub callhist: Arc<crate::callhist::CallHistStore>,
    pub https_mitm: Arc<crate::https_mitm::HttpsMitmManager>,
    /// 本地凭证保险库（DPAPI/AES-GCM，独立 `vault.bin`，绝不碰配置文件）
    pub vault: Arc<crate::vault::VaultStore>,
    /// 共享 Agent 生态（Library/FTS5 记忆/Artifacts/MCP Router）与运维/CLI 桥接/Bun JS 宿主
    pub ecosystem: Arc<crate::ecosystem::EcosystemStore>,
    pub ops_ext: Arc<crate::ops_ext::OpsExtStore>,
    pub cli_bridge: Arc<gw_runtime::cli_bridge::CliBridgeManager>,
    pub bun_host: Arc<gw_runtime::bun_host::BunPluginHost>,
    /// 喜鹊（magpie）插件市场：已安装中间件清单、配置与按需 node/bun 运行时
    pub plugin_market: Arc<gw_runtime::plugin_market::PluginMarket>,
    /// 第三方 provider 插件运行时（如 zcode）：真实登录、token 持久化与反向代理转发。
    pub provider_host: Arc<gw_runtime::provider_host::ProviderHost>,
    pub privacy_masking: AtomicBool,
    pub mask_stats: Arc<MaskStats>,
    /// 进程内的「上游单请求字节上限」记忆（§4.239 请求体拟合与拒绝后重发用）。
    ///
    /// 只记「某个站一次最多吃多少字节」这一件事，进程存活期有效；没学到上限
    /// 时读到的永远是 0，整条 body-cap 路径一次都不会触发。
    pub body_caps: Arc<gw_runtime::bodycap::BodyCaps>,
    /// Codex 会话压缩连续失败熔断（§4.244）。没有 prompt_cache_key 的请求不计数。
    pub compact_guard: Arc<gw_runtime::compactguard::CompactGuard>,
    /// §4.246：同时持有的请求体字节预算（移植 magpie body_room）。`BODY_ROOM_FREE`（1 MiB）
    /// 以上的体按自身大小占房，房间不够就先来先等，等满 100 秒回 503 且不请求上游；
    /// 内存大小未知时不设上限，小体不计量。
    pub body_room: Arc<gw_runtime::bodyroom::BodyRoom>,
    /// 占房用的请求序号：同一个请求重读体时只按最大那次记账。
    pub req_seq: AtomicU64,
    /// 后台自动抢救 / 浏览器接管任务状态
    pub failover_job: Mutex<BgJobState>,
    pub rescue_job: Mutex<BgJobState>,
    /// 最近一次自检连通性结果
    pub last_selftest: Mutex<Option<Value>>,
    /// 高频面板接口微缓存（降低 1.6 万组 / 2.8 万站重复扫描带来的 CPU 与堆抖动）
    /// 元组：`(loaded_at, 4 秒桶, 作用域 gid（空=全部）, 账号总数, 启用组数, 存活组数)`
    pub stats_totals_cache: Mutex<Option<(u64, u64, String, usize, usize, usize)>>,
    /// `/api/stats?lite=1` 的成品字节缓存（控制台 3~5 秒心跳）。
    ///
    /// 元组：`(配置代次, 2 秒桶, 序列化好的 JSON)`。命中时直接回 `Bytes`，
    /// 省掉每次重建 `Value` 树 + 序列化这两份最贵的开销；未命中才走 `stats_body`。
    pub stats_lite_cache: Mutex<Option<(u64, u64, Vec<u8>)>>,
    /// `/api/models` 的成品字节缓存（`(配置代次, 5 秒桶, 序列化好的 JSON)`）。
    ///
    /// 旧实现缓存 `Value` 并在命中时深拷贝 —— 1283 条模型、约 200KB JSON，
    /// 每次命中都要重建一棵字符串树再序列化一遍。改成字节缓存后命中路径只剩一次拷贝。
    pub models_cache: Mutex<Option<(u64, u64, Vec<u8>)>>,
    pub checkin_status_cache: Mutex<Option<(u64, bool, Value)>>,
    /// 服务端口与绑定地址（面板展示用）
    pub listen: String,
    pub started_at: u64,
}

/// 通知操作系统修剪已释放的空闲工作集页面，回落启动或大批量重载后的常驻内存水位。
pub fn trim_working_set() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn SetProcessWorkingSetSize(
                hProcess: isize,
                dwMinimumWorkingSetSize: usize,
                dwMaximumWorkingSetSize: usize,
            ) -> i32;
        }
        unsafe {
            let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        }
    }
}

pub type Ctx = Arc<App>;

impl App {
    pub fn new(cfg: AppConfig) -> anyhow::Result<Ctx> {
        let registry = Registry::new(&cfg.config_path)?;
        let http = Arc::new(HttpPool::new()?);
        let pool = Arc::new(ProxyPool::open(&cfg.proxy_db)?);
        if let Some(scope) = registry.snapshot().cfg.proxy_scope.clone() {
            pool.set_scope(&scope);
        }
        // 首次启动时把既有 Python 池（proxy.db）里"近 6 小时确认能出字"的出口导入。
        // 那些 IP 是真金白银的实测结果，白扔掉等于让新网关从零开始撞死代理。
        // 只在自建池为空时导入一次，之后两边各管各的，互不写对方文件。
        if pool.stats()["total"].as_u64().unwrap_or(0) == 0 {
            let py_db = cfg
                .config_path
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join("proxy.db");
            match pool.import_python_db(&py_db) {
                Ok(0) => {}
                Ok(n) => tracing::info!(count = n, path = %py_db.display(), "已从既有代理池导入可用出口"),
                Err(e) => tracing::warn!(error = %e, "导入既有代理池失败（不影响启动）"),
            }
        }
        let checkin = Arc::new(Checkiner::new(cfg.checkin_config, http.clone()));
        let checkin_state = Arc::new(StateStore::open(&cfg.checkin_state));
        let caps = Arc::new(CapsDb::new(&cfg.caps_dir));
        let hist_path = cfg
            .config_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("stats_history.json");
        let hist = Arc::new(HistStore::open(&hist_path));
        if caps.exists() {
            tracing::info!(dir = %cfg.caps_dir.display(), "已挂载站方能力探测快照目录");
        } else {
            tracing::warn!(dir = %cfg.caps_dir.display(), "未找到 chat_caps.d，冷门模型将缺少实测依据");
        }
        let cfg_dir = cfg
            .config_path
            .parent()
            .unwrap_or_else(|| Path::new("."));
        let subkeys = Arc::new(KeyStore::open(cfg_dir));
        let subs = Arc::new(gw_runtime::subscriptions::SubStore::open_lazy(cfg_dir));
        let routing_policy = Arc::new(crate::routing_policy::RoutingPolicyStore::open_lazy(cfg_dir));
        // 会话粘滞表（§4.238）：路径只在这里设定一次，`picker` 里通过
        // `gw_runtime::affinity::global()` 取用；落盘由 `tasks.rs` 的 60s 定时任务负责。
        gw_runtime::affinity::global_with(Some(cfg_dir.join("affinity.json")));
        let random_checkin = Arc::new(gw_runtime::random_checkin::RandomCheckinStore::open_lazy(cfg_dir));
        let local_forward = Arc::new(gw_runtime::local_proxy::LocalForwardProxy::new_stopped());
        let ledger = crate::ledger::LedgerStore::open_lazy(cfg_dir);
        let callhist = crate::callhist::CallHistStore::open_lazy(cfg_dir);
        let https_mitm = crate::https_mitm::HttpsMitmManager::new_stopped(cfg_dir);
        let vault = crate::vault::VaultStore::open_lazy(cfg_dir);
        let ecosystem = crate::ecosystem::EcosystemStore::open_lazy(cfg_dir);
        let ops_ext = crate::ops_ext::OpsExtStore::open_lazy(cfg_dir);
        let cli_bridge = gw_runtime::cli_bridge::CliBridgeManager::new_disabled();
        let bun_host = gw_runtime::bun_host::BunPluginHost::open_lazy(cfg_dir);
        let plugin_market = gw_runtime::plugin_market::PluginMarket::open_lazy(cfg_dir);
        let provider_host = gw_runtime::provider_host::ProviderHost::open_lazy(cfg_dir);
        let masking_on = registry
            .snapshot()
            .cfg
            .extra
            .get("privacy_masking")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let app = Arc::new(Self {
            registry,
            state: Arc::new(State::new()),
            http,
            pool,
            checkin,
            checkin_state,
            caps,
            hist,
            subkeys,
            subs,
            routing_policy,
            random_checkin,
            local_forward,
            ledger,
            callhist,
            https_mitm,
            vault,
            ecosystem,
            ops_ext,
            cli_bridge,
            bun_host,
            plugin_market,
            provider_host,
            privacy_masking: AtomicBool::new(masking_on),
            mask_stats: Arc::new(MaskStats::default()),
            body_caps: Arc::new(gw_runtime::bodycap::BodyCaps::default()),
            compact_guard: Arc::new(gw_runtime::compactguard::CompactGuard::default()),
            body_room: Arc::new(gw_runtime::bodyroom::BodyRoom::new()),
            req_seq: AtomicU64::new(1),
            failover_job: Mutex::new(BgJobState::default()),
            rescue_job: Mutex::new(BgJobState::default()),
            last_selftest: Mutex::new(None),
            stats_totals_cache: Mutex::new(None),
            stats_lite_cache: Mutex::new(None),
            models_cache: Mutex::new(None),
            checkin_status_cache: Mutex::new(None),
            listen: cfg.listen,
            started_at: gw_runtime::state::now_millis(),
        });
        trim_working_set();
        Ok(app)
    }

    pub fn invalidate_admin_caches(&self) {
        *self.stats_totals_cache.lock() = None;
        *self.stats_lite_cache.lock() = None;
        *self.models_cache.lock() = None;
        *self.checkin_status_cache.lock() = None;
    }

    pub fn config_dir(&self) -> PathBuf {
        self.registry
            .path()
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf()
    }

    /// 入口密钥校验：空则不校验；等于入口密钥或任一账号密钥或合法子 Key (`ck_xxx`) 都算过（不扣减配额）。
    pub fn authorize(&self, bearer: &str) -> bool {
        !matches!(
            self.authorize_readonly(bearer),
            SubKeyAuth::Invalid | SubKeyAuth::Expired | SubKeyAuth::QuotaExceeded { .. }
        )
    }

    pub fn authorize_readonly(&self, bearer: &str) -> SubKeyAuth {
        let b = bearer.trim();
        if b.starts_with("ck_") {
            return self.subkeys.verify_only(b);
        }
        self.authorize_root_only(b)
    }

    pub fn authorize_scoped(&self, bearer: &str) -> SubKeyAuth {
        let b = bearer.trim();
        if b.starts_with("ck_") {
            return self.subkeys.authenticate(b);
        }
        self.authorize_root_only(b)
    }

    fn authorize_root_only(&self, b: &str) -> SubKeyAuth {
        let snap = self.registry.snapshot();
        let key = match snap
            .cfg
            .entry_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            None => return SubKeyAuth::Root,
            Some(k) => k,
        };
        if b == key {
            return SubKeyAuth::Root;
        }
        if snap.groups.iter().any(|g| {
            g.cfg.accounts
                .iter()
                .any(|a| a.key.trim() == b && !b.is_empty())
        }) {
            return SubKeyAuth::Root;
        }
        SubKeyAuth::Invalid
    }

    pub fn masking_enabled(&self) -> bool {
        self.privacy_masking.load(Ordering::Relaxed)
    }
}

/// 启动参数（来自命令行/环境变量）。
pub struct AppConfig {
    pub config_path: std::path::PathBuf,
    pub checkin_config: std::path::PathBuf,
    pub checkin_state: std::path::PathBuf,
    pub proxy_db: std::path::PathBuf,
    /// 站方能力探测快照目录（与 Python 版共用 `chat_caps.d`）
    pub caps_dir: std::path::PathBuf,
    pub listen: String,
}

/// 解析命令行参数（支持 `--name val` 与 `--name=val`）。
pub fn cli_arg(name: &str) -> Option<String> {
    let want = name.trim_start_matches('-');
    let args: Vec<String> = std::env::args().collect();
    let mut i = 0;
    while i < args.len() {
        let cur = args[i].trim_start_matches('-');
        if let Some(v) = cur.strip_prefix(&format!("{want}=")) {
            return Some(v.to_string());
        }
        if cur == want {
            if let Some(v) = args.get(i + 1) {
                return Some(v.clone());
            }
        }
        i += 1;
    }
    None
}

fn last_config_marker() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return Some(PathBuf::from(local).join("RelayGateway").join("last_config_path.txt"));
        }
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".relay_gateway_last_config"))
}

/// 记录最近成功使用的配置文件路径，便于下次从任意目录双击 exe 直接启动。
pub fn remember_config_path(path: &Path) {
    if !path.is_file() {
        return;
    }
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // Windows canonicalize 会有 `\\?\` 前缀，去掉以免写入脚本/UI 难看
    let text = abs.to_string_lossy();
    let clean = text.strip_prefix(r"\\?\").unwrap_or(&text);
    if let Some(marker) = last_config_marker() {
        if let Some(parent) = marker.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = gw_runtime::registry::atomic_write(&marker, clean.as_bytes());
    }
}

#[cfg(windows)]
fn windows_desktop_dir() -> Option<PathBuf> {
    #[link(name = "shell32")]
    extern "system" {
        fn SHGetFolderPathW(
            hwnd: isize,
            csidl: i32,
            h_token: isize,
            dw_flags: u32,
            psz_path: *mut u16,
        ) -> i32;
    }
    const CSIDL_DESKTOPDIRECTORY: i32 = 0x0010;
    let mut buf = [0u16; 260];
    let hr = unsafe { SHGetFolderPathW(0, CSIDL_DESKTOPDIRECTORY, 0, 0, buf.as_mut_ptr()) };
    if hr == 0 {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        if len > 0 {
            return Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])));
        }
    }
    std::env::var_os("USERPROFILE").map(|u| PathBuf::from(u).join("Desktop"))
}

#[cfg(not(windows))]
fn windows_desktop_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Desktop"))
}

fn is_backup_dir_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    name.contains("备份") || lower.contains("backup") || lower.contains(".bak")
}

/// 在一组目录（含各自 1 层子目录）中挑出最佳 `gateway_config.json`（优先非备份目录，再按修改时间/文件大小）。
pub fn pick_best_config_in_roots(roots: &[PathBuf]) -> Option<PathBuf> {
    let mut primary: Vec<(std::time::SystemTime, u64, PathBuf)> = Vec::new();
    let mut fallback: Vec<(std::time::SystemTime, u64, PathBuf)> = Vec::new();

    let push_cand = |p: PathBuf, is_backup: bool, prim: &mut Vec<_>, fall: &mut Vec<_>| {
        if let Ok(meta) = std::fs::metadata(&p) {
            if meta.is_file() {
                let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                let sz = meta.len();
                if is_backup {
                    fall.push((mtime, sz, p));
                } else {
                    prim.push((mtime, sz, p));
                }
            }
        }
    };

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        push_cand(root.join("gateway_config.json"), false, &mut primary, &mut fallback);
        if let Ok(rd) = std::fs::read_dir(root) {
            for ent in rd.flatten() {
                let p = ent.path();
                if !p.is_dir() {
                    continue;
                }
                let fname = ent.file_name();
                let dname = fname.to_string_lossy();
                let bak = is_backup_dir_name(&dname);
                push_cand(p.join("gateway_config.json"), bak, &mut primary, &mut fallback);
            }
        }
    }

    let mut chosen = if !primary.is_empty() { primary } else { fallback };
    chosen.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    chosen.into_iter().next().map(|x| x.2)
}

/// 自动发现 `gateway_config.json`：CLI `--config` > 环境变量 > CWD > exe 向上 6 层 > 上次记忆路径 > 桌面/文档子目录。
pub fn discover_config_path(explicit: Option<String>, exe_dir: &Path) -> PathBuf {
    if let Some(p) = explicit {
        let pb = PathBuf::from(&p);
        if pb.exists() {
            return pb;
        }
        let alt = exe_dir.join(&pb);
        return if alt.exists() { alt } else { pb };
    }
    if let Ok(env_p) = std::env::var("RELAY_GATEWAY_CONFIG") {
        let pb = PathBuf::from(env_p.trim());
        if pb.is_file() {
            return pb;
        }
    }
    let cwd = PathBuf::from("gateway_config.json");
    if cwd.is_file() {
        return cwd;
    }
    let mut dir = exe_dir.to_path_buf();
    for _ in 0..6 {
        let p = dir.join("gateway_config.json");
        if p.is_file() {
            return p;
        }
        if !dir.pop() {
            break;
        }
    }
    if let Some(marker) = last_config_marker() {
        if let Ok(raw) = std::fs::read_to_string(marker) {
            let pb = PathBuf::from(raw.trim());
            if pb.is_file() {
                return pb;
            }
        }
    }
    let mut roots = Vec::new();
    if let Some(d) = windows_desktop_dir() {
        roots.push(d);
    }
    if let Some(up) = std::env::var_os("USERPROFILE") {
        let up = PathBuf::from(up);
        roots.push(up.join("Desktop"));
        roots.push(up.join("Documents"));
    }
    if let Some(found) = pick_best_config_in_roots(&roots) {
        return found;
    }
    cwd
}

/// 解析与 `gateway_config.json` 同目录的附属配置/状态文件路径。
pub fn resolve_sibling(
    config_path: &Path,
    exe_dir: &Path,
    explicit: Option<String>,
    name: &str,
    prefer_config_dir_even_if_missing: bool,
) -> PathBuf {
    if let Some(p) = explicit {
        let pb = PathBuf::from(&p);
        if pb.exists() {
            return pb;
        }
        let alt = exe_dir.join(&pb);
        return if alt.exists() { alt } else { pb };
    }
    if let Some(cfg_dir) = config_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let sib = cfg_dir.join(name);
        if sib.exists() || prefer_config_dir_even_if_missing {
            return sib;
        }
    }
    let cwd = PathBuf::from(name);
    if cwd.exists() {
        return cwd;
    }
    let mut dir = exe_dir.to_path_buf();
    for _ in 0..6 {
        let p = dir.join(name);
        if p.exists() {
            return p;
        }
        if !dir.pop() {
            break;
        }
    }
    cwd
}

#[cfg(test)]
mod tests {
    use super::{pick_best_config_in_roots, resolve_sibling};
    use std::path::Path;

    #[test]
    fn prefers_non_backup_dir_on_discovery() {
        let base = std::env::temp_dir().join(format!("rg_disc_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let bak = base.join("代理IP工具_备份_20260904");
        let main = base.join("代理IP工具");
        std::fs::create_dir_all(&bak).unwrap();
        std::fs::create_dir_all(&main).unwrap();
        std::fs::write(bak.join("gateway_config.json"), b"{}").unwrap();
        std::fs::write(main.join("gateway_config.json"), b"{\"groups\":{}}").unwrap();

        let picked = pick_best_config_in_roots(&[base.clone()]).expect("found config");
        assert_eq!(picked, main.join("gateway_config.json"));

        let sib = resolve_sibling(&picked, Path::new("."), None, "proxy_rust.db", true);
        assert_eq!(sib, main.join("proxy_rust.db"));

        let _ = std::fs::remove_dir_all(&base);
    }
}
