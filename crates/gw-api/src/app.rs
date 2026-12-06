//! 应用状态与服务装配。

use std::path::{Path, PathBuf};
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
    /// 后台自动抢救 / 浏览器接管任务状态
    pub failover_job: Mutex<BgJobState>,
    pub rescue_job: Mutex<BgJobState>,
    /// 最近一次自检连通性结果
    pub last_selftest: Mutex<Option<Value>>,
    /// 高频面板接口微缓存（降低 1.6 万组 / 2.8 万站重复扫描带来的 CPU 与堆抖动）
    pub stats_totals_cache: Mutex<Option<(u64, u64, usize, usize, usize)>>,
    pub models_cache: Mutex<Option<(u64, u64, Value)>>,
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
        let app = Arc::new(Self {
            registry,
            state: Arc::new(State::new()),
            http,
            pool,
            checkin,
            checkin_state,
            caps,
            hist,
            failover_job: Mutex::new(BgJobState::default()),
            rescue_job: Mutex::new(BgJobState::default()),
            last_selftest: Mutex::new(None),
            stats_totals_cache: Mutex::new(None),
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

    /// 入口密钥校验：空则不校验；等于入口密钥或任一账号密钥都算过。
    pub fn authorize(&self, bearer: &str) -> bool {
        let snap = self.registry.snapshot();
        let key = match snap
            .cfg
            .entry_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            None => return true,
            Some(k) => k,
        };
        let b = bearer.trim();
        if b == key {
            return true;
        }
        if snap.groups.iter().any(|g| {
            g.cfg.accounts
                .iter()
                .any(|a| a.key.trim() == b && !b.is_empty())
        }) {
            return true;
        }
        false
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
