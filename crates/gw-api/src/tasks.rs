//! 后台常驻任务：配置热重载、代理池维护、每日自动签到。
//!
//! 与 Python 版 `smart_gateway.py` 的后台线程一一对应，但全部跑在同一个 tokio
//! runtime 里，不需要额外进程：
//!
//! | 任务 | Python 对应 | 周期 |
//! |------|-------------|------|
//! | 配置热重载 | `maybe_reload` | 5s（mtime 变化才真读） |
//! | 代理池刷新 | `proxy_pool.refresh_loop` | 30min |
//! | 代理复测 | `proxy_pool.revalidate_loop` | 10min（scope=off 时跳过） |
//! | 每日签到 | `_daily_checkin` | 每天一次，错过则启动后补跑 |
//!
//! 设计约束：
//! - **签到一轮只跑一次**：用一个 `AtomicBool` 互斥，HTTP 手动触发和定时触发共用，
//!   避免两边同时跑把上游打爆、把状态文件写乱。
//! - **落盘串行**：`run_checkin` 内已保证（并发只用于发请求）。
//! - 所有任务出错只记日志，绝不让 tokio task panic 拖垮网关。
//!
//! v0.2.591：自动补漏的预算下限 `env.max(floor)` 抽成纯函数 `v591_at_least`
//! （常规输入逐位一致，`floor == 0` 也不下沉，`u64::MAX` 不溢出）。
//!
//! v0.2.596：能力快照补测「有客户端流量且已有快照可让路」的判定抽成纯函数
//! `v596_caps_yield`（与旧内联 `recent && fresh_any && last != 0` 逐位等价）。

use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::app::Ctx;

/// v0.2.666：自动化设置（`automation.json` 持久化，Web 可通过
/// `GET/POST /api/settings/automation` 读写）。
///
/// - `auto_checkin_enabled`：默认开启，控制 `spawn_checkin` 每日全量轮/补漏；
/// - `auto_renew_enabled`：默认开启，控制 `spawn_sub_refresh` 订阅池令牌续期；
/// - `workers`：签到全量轮并发数（夹在 1..=32）；
/// - `qps`：签到请求发车速率上限（0 = 不限速，夹在 0..=100）。
///
/// 只控制后台任务行为，不改变 `GW_CHECKIN_AUTO` / `GW_RESCUE_AUTO` 的开启判定。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutomationSettings {
    #[serde(default = "automation_default_true")]
    pub auto_checkin_enabled: bool,
    #[serde(default = "automation_default_true")]
    pub auto_renew_enabled: bool,
    #[serde(default = "automation_default_workers")]
    pub workers: usize,
    #[serde(default)]
    pub qps: f64,
}

fn automation_default_true() -> bool {
    true
}

fn automation_default_workers() -> usize {
    24
}

impl Default for AutomationSettings {
    fn default() -> Self {
        Self {
            auto_checkin_enabled: true,
            auto_renew_enabled: true,
            workers: automation_default_workers(),
            qps: 0.0,
        }
    }
}

/// v0.2.666：签到并发夹取（1..=32，纯函数；usize::MAX 也不溢出）。
pub fn v666_clamp_workers(raw: usize) -> usize {
    raw.clamp(1, 32)
}

/// v0.2.666：签到限速夹取（非有限/负数/0 → 0=不限；上限 100 qps）。
pub fn v666_clamp_qps(raw: f64) -> f64 {
    if !raw.is_finite() || raw <= 0.0 {
        0.0
    } else if raw > 100.0 {
        100.0
    } else {
        raw
    }
}

/// v0.2.666：由 qps 推出发车最小间隔毫秒（0 或非有限 → 0=不节流）。
/// v0.2.672：极小正 qps（如 1e-300）使 1000/q 溢出 +Inf 时，旧写法回落 0
/// 反而变成「不节流」；现钳到 24 小时上限，保证任何正 qps 都至少被限速。
pub fn v666_qps_interval_ms(qps: f64) -> u64 {
    const MAX_INTERVAL_MS: u64 = 86_400_000;
    let q = v666_clamp_qps(qps);
    if q <= 0.0 {
        0
    } else {
        let ms = 1000.0 / q;
        if ms.is_finite() && ms > 0.0 {
            let ceil = ms.ceil();
            if ceil >= MAX_INTERVAL_MS as f64 {
                MAX_INTERVAL_MS
            } else {
                ceil as u64
            }
        } else if ms.is_infinite() && ms > 0.0 {
            MAX_INTERVAL_MS
        } else {
            0
        }
    }
}

/// v0.2.671：`automation.json` 顶层对象逐字段容错解析：单个字段类型非法只让该字段
/// 回落默认值，保留其它合法字段，避免一个脏字段把 `auto_checkin_enabled=false` 等
/// 用户设置一并重置。顶层不是对象返回 `None`（由调用方回落整套默认）。
fn v671_automation_from_value(v: &serde_json::Value) -> Option<AutomationSettings> {
    let obj = v.as_object()?;
    let mut s = AutomationSettings::default();
    if let Some(x) = obj.get("auto_checkin_enabled") {
        if let Some(b) = x.as_bool() {
            s.auto_checkin_enabled = b;
        } else {
            tracing::warn!(field = "auto_checkin_enabled", "automation.json 字段类型非法，使用默认值");
        }
    }
    if let Some(x) = obj.get("auto_renew_enabled") {
        if let Some(b) = x.as_bool() {
            s.auto_renew_enabled = b;
        } else {
            tracing::warn!(field = "auto_renew_enabled", "automation.json 字段类型非法，使用默认值");
        }
    }
    if let Some(x) = obj.get("workers") {
        if let Some(n) = x.as_u64().and_then(|u| usize::try_from(u).ok()) {
            s.workers = n;
        } else {
            tracing::warn!(field = "workers", "automation.json 字段类型非法，使用默认值");
        }
    }
    if let Some(x) = obj.get("qps") {
        if let Some(q) = x.as_f64() {
            s.qps = q;
        } else {
            tracing::warn!(field = "qps", "automation.json 字段类型非法，使用默认值");
        }
    }
    Some(s.normalized())
}

impl AutomationSettings {
    pub fn normalized(mut self) -> Self {
        self.workers = v666_clamp_workers(self.workers);
        self.qps = v666_clamp_qps(self.qps);
        self
    }

    /// 读取 `dir/automation.json`：不存在/损坏/字段非法时回落默认值，绝不让任务 panic。
    /// v0.2.671：JSON 顶层对象内的单个非法字段不再连累其它合法字段。
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("automation.json");
        let Ok(raw) = std::fs::read(&path) else {
            return Self::default();
        };
        let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
        let value: serde_json::Value = match serde_json::from_slice(raw) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!(error = %e, path = %path.display(), "automation.json 解析失败，使用默认自动化设置");
                return Self::default();
            }
        };
        match v671_automation_from_value(&value) {
            Some(s) => s,
            None => {
                tracing::warn!(path = %path.display(), "automation.json 顶层不是对象，使用默认自动化设置");
                Self::default()
            }
        }
    }

    /// 原子写入 `dir/automation.json`。
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let path = dir.join("automation.json");
        std::fs::create_dir_all(dir).map_err(|e| format!("创建配置目录失败: {e}"))?;
        let data = serde_json::to_vec_pretty(&self.clone().normalized())
            .map_err(|e| format!("序列化自动化设置失败: {e}"))?;
        gw_runtime::registry::atomic_write(&path, &data)
            .map_err(|e| format!("写入 automation.json 失败: {e}"))
    }
}

/// v0.2.666：读取当前 `Ctx` 配置目录下的自动化设置（默认值见 [`AutomationSettings`]）。
pub fn load_automation(ctx: &Ctx) -> AutomationSettings {
    AutomationSettings::load(&ctx.config_dir())
}

/// v0.2.666：保存自动化设置到 `Ctx` 配置目录。
pub fn save_automation(ctx: &Ctx, settings: &AutomationSettings) -> Result<(), String> {
    settings.save(&ctx.config_dir())
}

/// 每日签到触发的本地小时下限（24 小时制）。可用 `GW_CHECKIN_HOUR` 覆盖。
///
/// 缺省 0 —— 与 Python `_daily_checkin` 一致：跨天后第一轮就签（不再等整点）；
/// 显式设了小时数才按该时刻之后才触发每日轮（启动补跑不受此限制）。
/// v0.2.534：环境变量数值解析统一走这里：只认纯 ASCII 数字（可带首尾空白），
/// 空串、负号、显式加号、小数、下划线、全角/Unicode 数字一律视为无效回落默认值。
/// 旧写法 `parse::<u32>()` 会接受 `"+8"`，而对异常输入缺乏统一口径。
fn parse_nonneg<T: std::str::FromStr>(raw: &str) -> Option<T> {
    let t = raw.trim();
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse::<T>().ok()
}

fn checkin_min_hour_from(raw: Option<&str>) -> u32 {
    raw.and_then(parse_nonneg::<u32>)
        .filter(|h| *h < 24)
        .unwrap_or(0)
}

fn checkin_min_hour() -> u32 {
    checkin_min_hour_from(std::env::var("GW_CHECKIN_HOUR").ok().as_deref())
}

fn hour_ok() -> bool {
    chrono::Local::now().hour() >= checkin_min_hour()
}

/// v0.2.548：布尔开关环境变量统一解析：去首尾空白并忽略 ASCII 大小写，只认 `1` / `true` / `on`。
fn env_flag_on(raw: Option<&str>) -> bool {
    let Some(v) = raw else {
        return false;
    };
    matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "on")
}

/// v0.2.658：自动签到 / 自动抢救后台任务改为**默认开启**（Rust 独立接管，
/// Python 8787 链停用后仍完整运行）。仅当环境变量显式设为 `0` / `false` / `off`
/// （去首尾空白、忽略 ASCII 大小写）时关闭；未设置、空白串或 `1` / `true` / `on`
/// 等其余取值一律视为开启。与 provider 赠额自动领取（`GW_PROVIDER_CLAIM`）互不影响。
fn v658_auto_default_on(raw: Option<&str>) -> bool {
    let Some(v) = raw else {
        return true;
    };
    let t = v.trim().to_ascii_lowercase();
    !matches!(t.as_str(), "0" | "false" | "off")
}

fn v658_checkin_auto_default_on(raw: Option<&str>) -> bool {
    v658_auto_default_on(raw)
}

fn v658_rescue_auto_default_on(raw: Option<&str>) -> bool {
    v658_auto_default_on(raw)
}

/// 是否启用自动签到轮：v0.2.658 起默认开；`GW_CHECKIN_AUTO=0` 可关。
/// 旧开关语义（v0.2.548 的 `1/true/on`）与新的默认开判定取并集。
fn checkin_auto_on() -> bool {
    let raw = std::env::var("GW_CHECKIN_AUTO").ok();
    let raw = raw.as_deref();
    env_flag_on(raw) || v658_checkin_auto_default_on(raw)
}

/// v0.2.580：每日签到异常重试的退避秒数 `min(1800 × 第几次, 5400)`。
/// 常规尝试次数（0 → 0、1 → 1800、2 → 3600、3 → 5400、≥3 → 5400）与旧内联式逐位一致；
/// 乘法与封顶全部饱和（极大次数饱和到 5400，不再在 debug 下溢出 panic）。
fn v580_daily_retry_wait(tries: u32) -> u64 {
    1800u64.saturating_mul(tries as u64).min(5400)
}

/// v0.2.580：自动补漏失败后的退避秒数 `1800 × 第几次`（仅 1..=2 次走这里，3 次起改 6 小时）。
/// 常规 1 → 1800、2 → 3600 与旧内联式逐位一致；极大次数饱和到 u64::MAX，不再溢出 panic。
fn v580_topup_retry_wait(tries: u32) -> u64 {
    1800u64.saturating_mul(tries as u64)
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| parse_nonneg::<u64>(&v))
        .unwrap_or(default)
}

fn env_usize(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| parse_nonneg::<usize>(&v))
        .unwrap_or(default)
}

/// v0.2.591：给环境变量解出的秒数套一个下限（旧内联 `.max(floor)` 的纯函数版）。
/// 常规输入与 `value.max(floor)` 逐位一致；`floor` 取 0 时也不会把值降成负数（u64 无负数），
/// 极大值不参与任何算术，不会溢出/回绕。
fn v591_at_least(value: u64, floor: u64) -> u64 {
    if value < floor {
        floor
    } else {
        value
    }
}

/// v0.2.647：签到全量轮并发数 `env.clamp(1, 32)`（纯函数，与旧内联式逐位一致）。
/// 0 → 1、1 → 1、32 → 32、33 → 32、极大值（含 usize::MAX）→ 32；区间恒非空，不 panic。
fn v647_checkin_workers_clamp(raw: usize) -> usize {
    raw.clamp(1, 32)
}

/// v0.2.673：调度 marker 的「今日已跑/已补漏」判定：与 `checkin::same_day`
/// 同口径（去首尾空白并剥前导 BOM），脏标记文件不再被当成昨天而重复全量轮。
fn v673_marker_is_today(raw: &str, today: &str) -> bool {
    gw_runtime::checkin::same_day(raw, today)
}

/// v0.2.673：部分覆盖续跑计数按自然日隔离（纯函数）：
/// `partial_day` 与 `today` 同日（容忍空白/BOM）保留计数，否则归零并把日期置为 `today`。
fn v673_partial_state(count: u32, partial_day: &str, today: &str) -> (u32, String) {
    if gw_runtime::checkin::same_day(partial_day, today) {
        (count, partial_day.to_string())
    } else {
        (0, today.to_string())
    }
}

/// v0.2.596：能力快照补测是否让路给客户端流量（纯函数）。
///
/// 旧内联式：`now.saturating_sub(last) < 180 && fresh_any && last != 0`。
/// 等价改写：`last == 0` 或 `!fresh_any` 直接 false；否则 `now.saturating_sub(last) < 180`。
/// `last` 在未来（时钟回拨）时 saturating_sub 为 0 → 仍让路（与旧式一致）。
fn v596_caps_yield(now: u64, last: u64, fresh_any: bool) -> bool {
    if last == 0 || !fresh_any {
        return false;
    }
    now.saturating_sub(last) < 180
}

/// 起全部后台任务。返回的句柄不用管，随 runtime 一起结束。
pub fn spawn_all(ctx: Ctx) {
    spawn_reload(ctx.clone());
    spawn_proxy(ctx.clone());
    spawn_caps(ctx.clone());
    spawn_sub_refresh(ctx.clone());
    spawn_affinity_save();
    spawn_sub_checkin_tick(ctx.clone());
    // v0.2.656：provider 插件（zcode 等）可领取赠额时自动领取；默认开，GW_PROVIDER_CLAIM=0 可关。
    // 无 provider 登录零网络调用。
    crate::provider_claim::spawn(ctx.clone());
    // v0.2.658：自动签到与自动抢救默认开启（Rust 独立接管，不依赖 Python 8787 链）。
    // 需要临时停用时分别设 GW_CHECKIN_AUTO=0 / GW_RESCUE_AUTO=0。
    if checkin_auto_on() {
        spawn_checkin(ctx.clone());
    }
    if rescue_auto_on() {
        crate::rescue::spawn_loop(ctx);
    }
}

fn rescue_auto_on() -> bool {
    let raw = std::env::var("GW_RESCUE_AUTO").ok();
    let raw = raw.as_deref();
    env_flag_on(raw) || v658_rescue_auto_default_on(raw)
}

/// 会话粘滞表落盘（§4.238）：60s 一次，只在表真的改过时写。
///
/// 为什么要有：粘滞记录决定「同一会话下一次落到哪个账号」，进程重启后如果全靠
/// 内存，用户第二天打开同一段对话就会被重新摊到别的账号上——上游缓存重建一次
/// 几十万 token，等于白扔。magpie 那边是每次写表就落盘，我们用定时任务换成
/// 「最多丢 60 秒的粘滞记录」，避免把 IO 塞进请求路径。
///
/// `save()` 内部按 mtime 判断，没改动时是纯 stat，代价可忽略。
fn spawn_affinity_save() {
    tokio::spawn(async move {
        let table = gw_runtime::affinity::global();
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // 第一次 tick 立刻返回，跳过，让它等满一个周期再写。
        tick.tick().await;
        loop {
            tick.tick().await;
            if let Err(e) = table.save() {
                tracing::debug!(error = %e, "会话粘滞表落盘失败（内存态不受影响）");
            }
        }
    });
}

/// 订阅池令牌后台续期：仅在 `ctx.subs.any_enabled()` 为 `true` 时触发，关闭状态零成本跳过。
fn spawn_sub_refresh(ctx: Ctx) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(180));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        tick.tick().await;
        loop {
            tick.tick().await;
            // v0.2.666：自动续期开关（Web 可配，默认开启）；关闭时零网络调用。
            if load_automation(&ctx).auto_renew_enabled && ctx.subs.any_enabled() {
                ctx.subs.refresh_due_accounts(&ctx.http).await;
            }
        }
    });
}

/// v0.2.634：订阅池随机签到后台循环（每 180s 一次）。
///
/// 与 `spawn_sub_refresh` 同节奏；仅当 `random_checkin.enabled` 开关打开时才会真正触发，
/// 默认关闭 = 纯空转一次布尔判断，零网络开销。与 `GW_CHECKIN_AUTO`（v0.2.658 起缺省开）互不影响。
/// 用 `AtomicBool` 互斥，避免上一轮签到网络慢时新 tick 重叠执行。
fn spawn_sub_checkin_tick(ctx: Ctx) {
    static SUB_CHECKIN_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(180));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // 第一次 tick 立刻返回，跳过，等满一个周期后再跑（不抢启动流量）。
        tick.tick().await;
        loop {
            tick.tick().await;
            if !ctx.random_checkin.is_enabled() || !ctx.subs.any_enabled() {
                continue;
            }
            if SUB_CHECKIN_RUNNING
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                continue;
            }
            let ran = crate::admin::run_sub_checkins_for_tick(&ctx).await;
            SUB_CHECKIN_RUNNING.store(false, Ordering::SeqCst);
            if ran > 0 {
                tracing::info!(ran, "订阅池随机签到 tick 完成");
            }
        }
    });
}

/// 能力快照补测：给"真的被请求过、但快照缺失/过期"的模型重跑一次逐模型探测。
///
/// 为什么必须有：`chat_caps.d` 是选号最重要的依据（实测哪家能出字）。快照不刷新，
/// 12 小时后整体过期 → 选号退化成全池遍历 → 单个请求烧满墙钟，越慢客户端越重试。
///
/// 节流三条（与 Python 版 `caps_refresh_loop` 同思路）：
/// - 每轮只补**一个**模型，避免同时压垮上游额度
/// - 有客户端流量时让路（快照整体还没过期就不抢带宽）
/// - 签到轮在跑时也跳过（签到本身就在打上游）
fn spawn_caps(ctx: Ctx) {
    tokio::spawn(async move {
        // 启动后先等 45 秒：让配置热载、代理池导入先跑完
        tokio::time::sleep(Duration::from_secs(45)).await;
        let dir = ctx.caps.dir().to_path_buf();
        let ttl = gw_runtime::caps::CAPS_TTL;
        loop {
            // 签到在跑就先歇着
            if ctx.checkin.running.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_secs(60)).await;
                continue;
            }
            let snap = ctx.registry.snapshot();
            let now = gw_core::model::now_secs();
            // 挑一个过期/缺失的热模型
            let mut pick: Option<(u64, String)> = None;
            {
                let hot = ctx.state.hot_models.lock();
                for (m, ts) in hot.iter() {
                    if !gw_runtime::probe::needs_probe(&dir, m, ttl) {
                        continue;
                    }
                    // 越近被用过的越优先；同刻按名字定序，避免抖动
                    let score = *ts;
                    let better = match &pick {
                        None => true,
                        Some((s, pm)) => (score, m) > (*s, pm),
                    };
                    if better {
                        pick = Some((score, m.clone()));
                    }
                }
            }
            if let Some((_, model)) = pick {
                // 有客户端流量且已有快照可用时让路（别抢主力额度）
                let last = ctx.state.last_client_ts.load(Ordering::Relaxed);
                let fresh_any = gw_runtime::probe::count_snapshots(&dir) > 0;
                // v0.2.596：让路判定改走纯函数 v596_caps_yield（逐位等价）。
                if v596_caps_yield(now, last, fresh_any) {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    continue;
                }
                tracing::info!(model = %model, "开始补测模型真实可用性");
                let opts = gw_runtime::probe::ProbeOpts {
                    concurrency: 24,
                    ..Default::default()
                };
                let rep = gw_runtime::probe::probe_model(&snap, &ctx.http, &model, &opts, &dir).await;
                tracing::info!(
                    model = %rep.model,
                    probed = rep.probed,
                    ok = rep.ok,
                    ms = rep.ms,
                    path = %rep.path,
                    "补测完成"
                );
            }
            tokio::time::sleep(Duration::from_secs(5 * 60)).await;
        }
    });
}

/// 配置热重载 + 轻量内置自愈/内存回收看门狗（5 秒查变更 + 60 秒空闲回收，零额外线程）。
fn spawn_reload(ctx: Ctx) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(5));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut n_ticks: u64 = 0;
        loop {
            tick.tick().await;
            n_ticks = n_ticks.wrapping_add(1);
            ctx.subkeys.flush_if_dirty();
            // 读盘 + 解析放到 blocking 线程池，别占住 async worker
            let c = ctx.clone();
            let c2 = ctx.clone();
            if let Ok(true) = tokio::task::spawn_blocking(move || c.registry.reload_if_changed()).await {
                c2.invalidate_admin_caches();
                crate::app::trim_working_set();
            }
            // 空闲物理内存回收（替代外部常驻 watchdog 的内存自检）。
            //  1. 冷启动窗口（前 ~2 分钟，无转发流量）：配置载入 + 索引构建会把
            //     工作集撑到几十 MB，而转发计数器恒为 0，"流量停滞"分支永远不触发。
            //     此时每 5 秒标记一次可回收页面（`SetProcessWorkingSetSize` 只置标志，
            //     几乎不耗 CPU），把空载水位压回 5 MB 量级。
            //  2. 之后维持原逻辑：有过流量并转为空闲 20 秒以上，每 30 秒回收一次。
            //     回收只是给页面打可回收标记，代价近乎为零，所以宁可勤一点——
            //     面板挂机时任务管理器里看到的常驻内存能稳定压下去。
            let total = ctx.state.req_ok.load(Ordering::Relaxed)
                + ctx.state.req_fail.load(Ordering::Relaxed);
            if total == 0 {
                if n_ticks <= 24 {
                    crate::app::trim_working_set();
                }
            } else if n_ticks % 6 == 0 {
                let now_ms = gw_runtime::state::now_millis();
                let last_client = ctx.state.last_client_ts.load(Ordering::Relaxed);
                if now_ms.saturating_sub(last_client) > 20_000 {
                    crate::app::trim_working_set();
                }
            }
        }
    });
}

/// 代理池维护：定期拉源 + 复测。scope=off（用户明确不用代理）时只刷新不测速。
fn spawn_proxy(ctx: Ctx) {
    tokio::spawn(async move {
        // 启动后先等 20 秒，别和首次请求抢带宽
        tokio::time::sleep(Duration::from_secs(20)).await;
        let mut refresh_tick = tokio::time::interval(Duration::from_secs(30 * 60));
        refresh_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut verify_tick = tokio::time::interval(Duration::from_secs(10 * 60));
        verify_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut flush_tick = tokio::time::interval(Duration::from_secs(60));
        flush_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // 两个 interval 第一次都会立刻返回，这里先消费掉一个，让首轮从 30/10 分钟后开始
        refresh_tick.tick().await;
        verify_tick.tick().await;
        flush_tick.tick().await;

        loop {
            tokio::select! {
                _ = refresh_tick.tick() => {
                    let client = ctx.http.client(None);
                    match ctx.pool.refresh(&client).await {
                        Ok(n) => tracing::info!(count = n, "代理池已刷新"),
                        Err(e) => tracing::warn!(error = %e, "代理池刷新失败"),
                    }
                }
                _ = flush_tick.tick() => {
                    if let Err(e) = ctx.pool.flush_pending().await {
                        tracing::warn!(error = %e, "代理池脏条目落库失败");
                    }
                }
                _ = verify_tick.tick() => {
                    let scope = ctx.pool.scope();
                    if scope == "off" {
                        continue;
                    }
                    let (probe_url, key) = probe_target(&ctx);
                    let alive = ctx
                        .pool
                        .verify_all(ctx.http.clone(), &probe_url, &key, 120, 24)
                        .await;
                    tracing::info!(alive, "代理复测完成");
                }
            }
        }
    });
}

/// 选一个真实可达的探测目标：优先主力组的 `/models`。
/// 用 example.com 探活会"假活"—— 代理能连外网但连不上目标站，等于没用。
fn probe_target(ctx: &Ctx) -> (String, String) {
    let snap = ctx.registry.snapshot();
    let mut best: Option<(usize, String, String)> = None;
    for g in snap.groups.iter() {
        if !g.enabled {
            continue;
        }
        let Some((_, acct)) = g.enabled_accounts().next() else { continue };
        let score = g.n_enabled_accounts();
        let url = g.models_url.clone();
        if url.is_empty() {
            continue;
        }
        if best.as_ref().map(|b| score > b.0).unwrap_or(true) {
            best = Some((score, url, acct.key.clone()));
        }
    }
    best.map(|(_, u, k)| (u, k))
        .unwrap_or_else(|| ("https://api.openai.com/v1/models".to_string(), String::new()))
}

/// 每日自动签到（与 Python `smart_gateway.py::_daily_checkin` 同口径）。
///
/// 调度状态机（全部在 tokio 里跑，不需要子进程）：
/// - **启动轮**：进程启动 60 秒后，若今日全量完成标记不是今天（Rust 自己的
///   `checkin_rust_last.txt`，或 Python 已写的 `checkin_daily_last.txt`），
///   立刻补一轮；否则跳过。
/// - **每日轮**：跨天后第一轮（`GW_CHECKIN_HOUR` 可设定小时下限，缺省 0 点后
///   即触发），分片推进：每片 `GW_CHECKIN_SHARD`（缺省 260）站、整轮预算
///   `GW_CHECKIN_BUDGET`（缺省 12000s）。只有真正覆盖全部可跑站才写完成标记；
///   被预算/超时截断 → 记为"部分覆盖"，600 秒后继续下一轮，最多 8 轮。
///   忙碌锁被其它轮次占用 → 600 秒后重试，不计失败。
///   异常 → 退避 30/60/90 分钟，同日最多 3 次。
/// - **补漏看门狗**：全量完成后，若今日补漏标记（`checkin_rust_topup_last.txt` /
///   Python `checkin_topup_last.txt`）不是今天，自动补签"昨日成功、今日尚无
///   结果"的站 + 新站 + 账号级部分失败站（见 `_auto_topup.py` 口径）；
///   失败按 30/60 分钟退避，连续 3 次降到 6 小时。
///
/// 独立接管（v0.2.658）：自动签到缺省开启，不依赖 Python 8787 链即可完整调度；
/// 仍可用 `GW_CHECKIN_AUTO=0` 临时停用。兼容读取旧标记，只写自己的 `checkin_rust_*`
/// 标记，绝不改旧 marker / 脚本。
fn spawn_checkin(ctx: Ctx) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(60)).await;
        let root = ctx
            .checkin
            .config_path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let mk = root.join("checkin_rust_last.txt");
        let tpk = root.join("checkin_rust_topup_last.txt");
        let py_dm = root.join("checkin_daily_last.txt");
        let py_tp = root.join("checkin_topup_last.txt");
        let marker_read = |p: &std::path::Path| -> String {
            std::fs::read_to_string(p)
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        };
        // v0.2.673：marker 同日判定统一走 same_day（去首尾空白 + 剥前导 BOM），
        // 脏标记文件（Windows 记事本 BOM 等）不再导致每日轮重复跑。
        let day_done = |today: &str| {
            v673_marker_is_today(&marker_read(&mk), today)
                || v673_marker_is_today(&marker_read(&py_dm), today)
        };
        let topup_done = |today: &str| {
            v673_marker_is_today(&marker_read(&tpk), today)
                || v673_marker_is_today(&marker_read(&py_tp), today)
        };
        let mark = |p: &std::path::Path, today: &str| {
            // 原子写：半截日期会让「今日已跑」判定错乱，可能重复轮或永不轮
            let _ = gw_runtime::registry::atomic_write(p, today.as_bytes());
        };

        // ---- 启动轮 ----
        let today0 = gw_runtime::checkin::today_str();
        let mut start_partial = false;
        if day_done(&today0) {
            tracing::info!("启动签到今日已跑过，跳过（防每次重启全量重跑）");
            if !v673_marker_is_today(&marker_read(&mk), &today0) {
                mark(&mk, &today0);
            }
        } else if !load_automation(&ctx).auto_checkin_enabled {
            // v0.2.666：Web 关闭自动签到 → 启动轮跳过，主循环里仍会周期性检查以便热开启。
            tracing::info!("自动签到已在 automation.json 中关闭，跳过启动轮");
        } else {
            tracing::info!("启动签到开始（已签站点由 run_all 逐站跳过）");
            match run_full_round(&ctx).await {
                Ok(RoundOutcome::Complete) => {
                    tracing::info!("启动签到完成（今日全覆盖）");
                    mark(&mk, &today0);
                }
                Ok(RoundOutcome::Partial) => {
                    start_partial = true;
                    tracing::info!("启动签到仅部分覆盖（仍有待跑站），不落完成标记，待每日轮继续");
                }
                Ok(RoundOutcome::Busy) => {
                    start_partial = true;
                    tracing::info!("启动签到: 已有签到在跑，稍后重试");
                }
                Err(e) => tracing::warn!(error = %e, "启动签到异常（将自动重试）"),
            }
        }

        // ---- 主循环状态（与 Python `_daily_checkin` 的循环变量一一对应）----
        // v0.2.676：尝试日先用启动日初始化；旧实现留空串，主循环首轮
        // `daily_try_day != today` 必定成立并把启动轮 Partial/Busy 设置的 600s
        // 续跑延迟覆盖回 now，启动轮失败后会立刻重跑。
        let (daily_try_day_init, tp_try_day_init) = v676_try_days_init(&today0);
        let mut last_day = String::new();
        let mut daily_try_day = daily_try_day_init;
        let mut daily_try_count = 0u32;
        let mut daily_next_try: tokio::time::Instant = if start_partial {
            tokio::time::Instant::now() + Duration::from_secs(600)
        } else {
            tokio::time::Instant::now()
        };
        let mut partial_count = 0u32;
        let mut partial_day = String::new();
        let mut tp_try_day = tp_try_day_init;
        let mut tp_try = 0u32;
        let mut tp_next = tokio::time::Instant::now();
        loop {
            let today = gw_runtime::checkin::today_str();
            // v0.2.673：部分覆盖续跑计数按自然日隔离——昨天用满 8 次额度后
            // 今天首片 Partial 不得沿用旧计数直接放弃。
            let (pc, pd) = v673_partial_state(partial_count, &partial_day, &today);
            partial_count = pc;
            partial_day = pd;
            if daily_try_day != today {
                daily_try_day = today.clone();
                daily_try_count = 0;
                daily_next_try = tokio::time::Instant::now();
            }
            if tp_try_day != today {
                tp_try_day = today.clone();
                tp_try = 0;
                tp_next = tokio::time::Instant::now();
            }
            // v0.2.666：Web 关闭自动签到后整轮跳过（保留循环以便热开启），
            // 同时不推进 `last_day`，重新开启后当天仍会补跑。
            if !load_automation(&ctx).auto_checkin_enabled {
                tokio::time::sleep(Duration::from_secs(300)).await;
                continue;
            }
            let now_i = tokio::time::Instant::now();
            if last_day != today && now_i >= daily_next_try && hour_ok() {
                if day_done(&today) {
                    last_day = today.clone();
                    daily_try_count = 0;
                    tracing::info!("每日签到今日已完成，跳过（防重启重复全量）");
                } else {
                    tracing::info!("每日签到开始（跨日自动）");
                    match run_full_round(&ctx).await {
                        Ok(RoundOutcome::Complete) => {
                            mark(&mk, &today);
                            last_day = today.clone();
                            daily_try_count = 0;
                            partial_count = 0;
                            tracing::info!("每日签到完成（今日全覆盖）");
                        }
                        Ok(RoundOutcome::Partial) => {
                            partial_count += 1;
                            daily_next_try =
                                tokio::time::Instant::now() + Duration::from_secs(600);
                            if partial_count <= 8 {
                                tracing::info!(
                                    partial_count,
                                    "每日签到仅部分覆盖（仍有待跑站），10 分钟后继续"
                                );
                            } else {
                                last_day = today.clone();
                                tracing::warn!(
                                    "每日签到部分覆盖已续跑 8 轮，今日不再补跑（剩余为反复失败站）"
                                );
                            }
                        }
                        Ok(RoundOutcome::Busy) => {
                            daily_next_try =
                                tokio::time::Instant::now() + Duration::from_secs(600);
                            tracing::info!("每日签到: 已有签到在跑，10 分钟后重试");
                        }
                        Err(e) => {
                            daily_try_count += 1;
                            // v0.2.580：退避秒数改走 v580_daily_retry_wait（常规值逐位不变，乘法饱和）。
                            let wait = v580_daily_retry_wait(daily_try_count);
                            daily_next_try =
                                tokio::time::Instant::now() + Duration::from_secs(wait);
                            if daily_try_count >= 3 {
                                last_day = today.clone();
                                tracing::warn!(error = %e, "每日签到连续失败 3 次，今日停止重试，明天继续");
                            } else {
                                tracing::warn!(
                                    error = %e,
                                    attempt = daily_try_count,
                                    wait_secs = wait,
                                    "每日签到异常，稍后重试"
                                );
                            }
                        }
                    }
                }
            }
            // 补漏看门狗：全量已完成 / 今日标记已存在但补漏未成功时自动补跑。
            if last_day == today && tokio::time::Instant::now() >= tp_next {
                if !topup_done(&today) {
                    if run_topup(&ctx).await {
                        // v0.2.674：补漏成功后落今日标记，避免完成后仍反复空跑。
                        v674_topup_mark(&today, &tpk, true);
                        tp_try = 0;
                        tp_next = tokio::time::Instant::now();
                    } else {
                        tp_try += 1;
                        if tp_try >= 3 {
                            tp_next =
                                tokio::time::Instant::now() + Duration::from_secs(6 * 3600);
                            tracing::warn!("自动补漏连续失败 3 次，今日降低重试频率");
                        } else {
                            tp_next = tokio::time::Instant::now()
                                + Duration::from_secs(v580_topup_retry_wait(tp_try));
                            tracing::warn!(attempt = tp_try, "自动补漏未完成，稍后重试");
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(300)).await;
        }
    });
}

/// v0.2.676：主循环两个尝试日（`daily_try_day` / `tp_try_day`）的初值（纯函数）。
///
/// 启动轮已取得 `today0`；若初值留空串，主循环首轮 `*_try_day != today` 必然成立，
/// 会把 `start_partial` 时设置的 `daily_next_try = now + 600s` 覆盖回 `now`，
/// 令启动轮 Partial/Busy 的 10 分钟续跑延迟失效。用启动日初始化后首轮不触发
/// 跨日重置，次日（today != today0）仍按原逻辑归零计数并重置下一轮时间。
fn v676_try_days_init(today0: &str) -> (String, String) {
    (today0.to_string(), today0.to_string())
}

/// 全量轮结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RoundOutcome {
    /// 今日所有可跑站都覆盖了（或本轮有结果且已跑空），可以写完成标记。
    Complete,
    /// 预算 / 超时耗尽，还有站没跑到 —— 不写完成标记，稍后续跑。
    Partial,
    /// 已有别的签到轮 / 进程占着忙碌锁。
    Busy,
}

/// 分片推进全量轮（Rust 版 `_checkin_round.py` + `_run_full_round` 的合并）。
///
/// 每片 `shard` 站（按最久未跑优先），整轮预算 `budget` 秒；某片被
/// `_ROUND_TIMEOUT`(1500s) 截断时下一片保持同尺寸继续，只有真正跑空才收尾。
async fn run_full_round(ctx: &Ctx) -> Result<RoundOutcome, String> {
    // v0.2.666：并发优先取 automation.json（Web 可配，默认 24），环境变量仍可覆盖。
    let settings = load_automation(ctx);
    let env_workers = std::env::var("GW_CHECKIN_WORKERS")
        .ok()
        .and_then(|v| parse_nonneg::<usize>(&v));
    let workers = v647_checkin_workers_clamp(env_workers.unwrap_or(settings.workers));
    let shard = env_usize("GW_CHECKIN_SHARD", 260).max(1);
    let budget = env_u64("GW_CHECKIN_BUDGET", 12000);
    let t0 = tokio::time::Instant::now();
    let mut total_checked = 0usize;
    let mut rounds = 0usize;
    loop {
        rounds += 1;
        if ctx
            .checkin
            .running
            .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            return Ok(RoundOutcome::Busy);
        }
        let out = crate::admin::run_checkin_limited(ctx, false, false, &[], workers, Some(shard))
            .await;
        ctx.checkin
            .running
            .store(false, std::sync::atomic::Ordering::SeqCst);
        let v = match out {
            Ok(v) => v,
            Err(e) => return Err(format!("{e}")),
        };
        if v["busy_skip"].as_bool() == Some(true) {
            return Ok(RoundOutcome::Busy);
        }
        let attempted = v["attempted"].as_u64().unwrap_or(0) as usize;
        let completed = v["results"].as_array().map(|a| a.len()).unwrap_or(attempted);
        let truncated = v["truncated"].as_bool().unwrap_or(false);
        total_checked += completed;
        tracing::info!(
            shard = rounds,
            shard_size = shard,
            checked = completed,
            total = total_checked,
            truncated,
            elapsed = t0.elapsed().as_secs(),
            "签到分片完成"
        );
        if attempted == 0 {
            // 本轮之前已经有站跑完结果，且这轮没有待跑站 → 真的跑空了；
            // 从头到尾 0 结果 → 不算完成（Python 的 "nothing to do" 硬闸）。
            return Ok(if total_checked > 0 && !truncated {
                RoundOutcome::Complete
            } else {
                RoundOutcome::Partial
            });
        }
        if completed == 0 {
            // 有目标但一个都没完成（全被超时截断）→ 不算覆盖，交给下一轮。
            return Ok(RoundOutcome::Partial);
        }
        // 固定分片大小 260（与 Python `CK_SHARD` 一致）：已完成的站下一片会被
        // "今日已成功" 逐站跳过，队列自然前移；`completed < shard` 且未被截断
        // 说明整轮真的跑空了。
        if !truncated && completed < shard {
            return Ok(RoundOutcome::Complete);
        }
        if truncated {
            tracing::info!("签到分片被超时截断，继续下一片");
        }
        if t0.elapsed().as_secs() > budget {
            tracing::warn!("签到轮预算耗尽（{budget}s），仍有待跑站，稍后继续");
            return Ok(RoundOutcome::Partial);
        }
    }
}

/// 读今日状态里还没覆盖到的名字（`_auto_topup.py::_remaining`）。
fn topup_remaining(ctx: &Ctx, names: &[String], today: &str) -> Vec<String> {
    let st = ctx.checkin_state.snapshot();
    names
        .iter()
        .filter(|n| {
            !matches!(st.sites.get(n.as_str()), Some(v) if gw_runtime::checkin::same_day(v.day.as_str(), today))
        })
        .cloned()
        .collect()
}

/// 逐块 force 签到（`_auto_topup.py::_run_chunks` 的 Rust 版）。
///
/// 每块用 `run_checkin(force=true, only=chunk, workers)`，单块硬超时
/// `chunk_timeout` 秒；到墙钟 `deadline` 就停，剩余站留给下一轮。返回实际
/// 跑过的块数（仅日志用）。
async fn run_topup_chunks(
    ctx: &Ctx,
    names: &[String],
    chunk_size: usize,
    workers: usize,
    chunk_timeout: u64,
    deadline: tokio::time::Instant,
    tag: &str,
) -> usize {
    if names.is_empty() || chunk_size == 0 {
        return 0;
    }
    let chunks: Vec<Vec<String>> = names.chunks(chunk_size).map(|c| c.to_vec()).collect();
    let mut ran = 0usize;
    for (idx, chunk) in chunks.iter().enumerate() {
        if tokio::time::Instant::now() >= deadline {
            tracing::warn!(tag, idx, total = chunks.len(), "自动补漏预算耗尽，剩余块留给下一轮");
            break;
        }
        if ctx
            .checkin
            .running
            .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            tracing::warn!(tag, idx, "自动补漏: 已有签到在跑，结束补漏待重试");
            break;
        }
        tracing::info!(tag, idx = idx + 1, total = chunks.len(), sites = chunk.len(), "补漏块开始");
        let fut = crate::admin::run_checkin(ctx, false, true, chunk, workers);
        let r = tokio::time::timeout(Duration::from_secs(chunk_timeout), fut).await;
        ctx.checkin
            .running
            .store(false, std::sync::atomic::Ordering::SeqCst);
        match r {
            Ok(Ok(v)) => {
                if v["busy_skip"].as_bool() == Some(true) {
                    tracing::warn!(tag, idx, "自动补漏: 忙碌锁被占，等待下轮重试");
                    break;
                }
                ran += 1;
                tracing::info!(
                    tag,
                    idx = idx + 1,
                    ok = v["success"].as_u64().unwrap_or(0),
                    attempted = v["attempted"].as_u64().unwrap_or(0),
                    "补漏块完成"
                );
            }
            Ok(Err(e)) => tracing::warn!(tag, idx, error = %e, "补漏块失败"),
            Err(_) => tracing::warn!(tag, idx, timeout = chunk_timeout, "补漏块超时，继续下一块"),
        }
    }
    ran
}

/// v0.2.674：自动补漏成功后写 `checkin_rust_topup_last.txt` 今日标记（仅 `ok` 时写）。
/// 旧实现只读不写该标记，导致补漏完成后看门狗仍每 5 分钟重新跑 `run_topup`
/// 做一遍空的 `topup_plan`；写入后 `topup_done` 当天即命中，与每日轮 marker 同口径。
fn v674_topup_mark(today: &str, path: &Path, ok: bool) -> bool {
    if !ok {
        return false;
    }
    gw_runtime::registry::atomic_write(path, today.as_bytes()).is_ok()
}

/// v0.2.675：自动补漏轮结束是否可写今日补漏标记（纯函数）。
///
/// - 站点级：`names` 非空且 `left >= names`（一个都没补齐）→ `false`（忙碌/超时无进展）；
/// - 账号级：`names` 为空（本轮只剩账号级补口）且 `partial` 非空、补口后未减少
///   （`partial_left >= partial_len`）→ `false`，避免部分账号持续失败时仍写今日标记
///   导致看门狗当天不再重试；
/// - 其余（无事可做 / 全部补完 / 站点级有进展等旧口径）→ `true`，与旧行为逐位一致。
fn v675_topup_can_mark(
    names_len: usize,
    left_len: usize,
    partial_len: usize,
    partial_left: usize,
) -> bool {
    if names_len > 0 && left_len >= names_len {
        return false;
    }
    if names_len == 0 && partial_len > 0 && partial_left >= partial_len {
        return false;
    }
    true
}

/// 自动补漏（`_auto_topup.py` + 网关 `_auto_topup` 的 Rust 版）。
///
/// 返回 `true` = 可以写今日补漏标记（全部补完或无事可做 / 有进展）；
/// `false` = 忙碌等待超时 / 完全没有进展，交给看门狗按 30/60 分钟退避重试。
async fn run_topup(ctx: &Ctx) -> bool {
    let root = ctx
        .checkin
        .config_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let today = gw_runtime::checkin::today_str();
    let cfg = match ctx.checkin.load_config() {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!(error = %e, "自动补漏读取配置失败");
            return false;
        }
    };
    let now = gw_runtime::checkin::now_secs();
    let aux = gw_runtime::checkin::SkipAux::load(&root);
    let st = ctx.checkin_state.snapshot();
    let (names, mut partial) = gw_runtime::checkin::topup_plan(&st, &cfg.sites, &aux, &today, now);
    tracing::info!(
        targets = names.len(),
        partial = partial.len(),
        "自动补漏开始"
    );
    if names.is_empty() && partial.is_empty() {
        return true;
    }
    // 忙碌锁等待：Python 最长可持锁 5400s；等待上限可用 CK_TOPUP_LOCK_WAIT 覆盖。
    if gw_runtime::checkin::busy_lock_live(&root) {
        // v0.2.591：下限改用 v591_at_least（常规值逐位不变，边界显式判定）。
        let wait = v591_at_least(env_u64("GW_CHECKIN_TOPUP_LOCK_WAIT", 1800), 60);
        let t0 = tokio::time::Instant::now();
        tracing::info!(wait_secs = wait, "自动补漏等待忙碌锁释放");
        while gw_runtime::checkin::busy_lock_live(&root)
            && t0.elapsed().as_secs() < wait
        {
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        if gw_runtime::checkin::busy_lock_live(&root) {
            tracing::warn!("自动补漏等待忙碌锁超时，稍后重试");
            return false;
        }
    }
    let t0 = tokio::time::Instant::now();
    // v0.2.591：预算下限同样走 v591_at_least（常规 900/120 逐位不变）。
    let budget = v591_at_least(env_u64("GW_CHECKIN_TOPUP_BUDGET", 900), 120);
    let deadline = t0 + Duration::from_secs(budget);
    if !names.is_empty() {
        // 第一遍: 5 站/块，4 并发，单块 300s 硬超时（慢站按块隔离）。
        run_topup_chunks(ctx, &names, 5, 4, 300, deadline, "chunk").await;
        // 第二遍: 仍没有今日结果的站，4 站/块、2 并发，最多 20 站。
        let left = topup_remaining(ctx, &names, &today);
        if !left.is_empty() {
            let take = left.len().min(20);
            tracing::info!(left = left.len(), take, "自动补漏重试");
            run_topup_chunks(ctx, &left[..take], 4, 2, 150, deadline, "retry").await;
        }
        // 第三遍: 只剩 1-3 个硬慢站时单并发顺序跑，300s 硬超时。
        let left = topup_remaining(ctx, &names, &today);
        if !left.is_empty() && left.len() <= 3 {
            tracing::info!(slow = left.len(), "自动补漏慢站单并发");
            run_topup_chunks(ctx, &left, left.len(), 1, 300, deadline, "slow").await;
        }
    }
    // 账号级补口：站点已成功、个别账号因会话/网络失败；主补漏超过 10 分钟则跳过。
    let mut partial_left = 0usize;
    if t0.elapsed().as_secs() < 600 {
        let st_mid = ctx.checkin_state.snapshot();
        let (_, p2) =
            gw_runtime::checkin::topup_plan(&st_mid, &cfg.sites, &aux, &today, now);
        partial = p2;
        if !partial.is_empty() {
            tracing::info!(partial = partial.len(), "自动补漏账号级补口");
            run_topup_chunks(ctx, &partial, 4, 2, 150, deadline, "partial").await;
            // v0.2.675：回查原 partial 名单中仍待补口的站数，用于判断本轮是否有进展。
            let st_after = ctx.checkin_state.snapshot();
            let (_, p3) =
                gw_runtime::checkin::topup_plan(&st_after, &cfg.sites, &aux, &today, now);
            partial_left = p3
                .iter()
                .filter(|n| partial.iter().any(|x| x == *n))
                .count();
        }
    }
    let left = topup_remaining(ctx, &names, &today);
    let st2 = ctx.checkin_state.snapshot();
    let revived = names
        .iter()
        .filter(|n| {
            matches!(st2.sites.get(n.as_str()), Some(v) if gw_runtime::checkin::same_day(v.day.as_str(), &today) && v.ok)
        })
        .count();
    tracing::info!(
        targets = names.len(),
        revived,
        left = left.len(),
        partial_left,
        "自动补漏结束"
    );
    if !v675_topup_can_mark(names.len(), left.len(), partial.len(), partial_left) {
        tracing::warn!("自动补漏无进展（忙碌/超时），稍后重试");
        return false;
    }
    true
}

/// `chrono::Timelike::hour` 的小包装，避免到处 use。
trait HourOfDay {
    fn hour(&self) -> u32;
}

impl HourOfDay for chrono::DateTime<chrono::Local> {
    fn hour(&self) -> u32 {
        use chrono::Timelike;
        Timelike::hour(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_nonneg_and_checkin_hour_env_edges() {
        // 正常十进制（含首尾空白）照旧。
        assert_eq!(parse_nonneg::<u64>("0"), Some(0));
        assert_eq!(parse_nonneg::<u64>(" 42 "), Some(42));
        assert_eq!(parse_nonneg::<usize>("\t260\n"), Some(260));
        assert_eq!(parse_nonneg::<u64>(&u64::MAX.to_string()), Some(u64::MAX));
        // 旧写法能过的 `+8` 现在视为无效，避免 + 号被静默接受。
        assert_eq!(parse_nonneg::<u64>("+8"), None);
        // 空串、负号、小数、下划线分隔、十六进制、单位、全角数字一律回落 None。
        assert_eq!(parse_nonneg::<u64>(""), None);
        assert_eq!(parse_nonneg::<u64>("   "), None);
        assert_eq!(parse_nonneg::<u64>("-1"), None);
        assert_eq!(parse_nonneg::<u64>("1.5"), None);
        assert_eq!(parse_nonneg::<u64>("1_000"), None);
        assert_eq!(parse_nonneg::<u64>("0x10"), None);
        assert_eq!(parse_nonneg::<u64>("10s"), None);
        assert_eq!(parse_nonneg::<u64>("８"), None);
        // 溢出按目标类型回落 None，不 panic。
        assert_eq!(parse_nonneg::<u64>("99999999999999999999999999"), None);
        assert_eq!(parse_nonneg::<u32>("4294967296"), None);

        // checkin_min_hour：缺省/无效/越界 → 0；1..=23 合法；24 起被 filter 掉。
        assert_eq!(checkin_min_hour_from(None), 0);
        assert_eq!(checkin_min_hour_from(Some("")), 0);
        assert_eq!(checkin_min_hour_from(Some("-3")), 0);
        assert_eq!(checkin_min_hour_from(Some("+8")), 0);
        assert_eq!(checkin_min_hour_from(Some("24")), 0);
        assert_eq!(checkin_min_hour_from(Some("99")), 0);
        assert_eq!(checkin_min_hour_from(Some("abc")), 0);
        assert_eq!(checkin_min_hour_from(Some("0")), 0);
        assert_eq!(checkin_min_hour_from(Some(" 8 ")), 8);
        assert_eq!(checkin_min_hour_from(Some("23")), 23);
    }

    #[test]
    fn v548_env_flag_on_trims_and_ignores_ascii_case() {
        // 算法：None → false；Some(raw) 先 trim 再去首尾后转 ASCII 小写，
        // 仅 "1" / "true" / "on" 为 true，其余一律 false。
        assert!(!env_flag_on(None));
        assert!(!env_flag_on(Some("")));
        assert!(!env_flag_on(Some("   ")));
        assert!(env_flag_on(Some("1")));
        assert!(env_flag_on(Some(" 1 ")));
        assert!(env_flag_on(Some("true")));
        assert!(env_flag_on(Some("TRUE")));
        assert!(env_flag_on(Some(" On ")));
        assert!(!env_flag_on(Some("0")));
        assert!(!env_flag_on(Some("false")));
        assert!(!env_flag_on(Some("off")));
        assert!(!env_flag_on(Some("yes")));
        assert!(!env_flag_on(Some("2")));
        // 全角数字不是 ASCII '1'，保持 false。
        assert!(!env_flag_on(Some("\u{ff11}")));
    }

    // ---------- v0.2.580：签到 / 补漏退避秒数抽成纯函数 v580_daily_retry_wait / v580_topup_retry_wait ----------
    #[test]
    fn v580_daily_and_topup_retry_wait_match_inline_formula() {
        // 每日轮：与旧内联式 (1800 * n as u64).min(5400) 逐位一致。
        for n in [0u32, 1, 2, 3, 4, 10, 1000] {
            let old = (1800u64 * n as u64).min(5400);
            assert_eq!(v580_daily_retry_wait(n), old, "tries={n}");
        }
        // 手算：0 次 → 0；1 次 → 1800（30 分钟）；2 次 → 3600（60 分钟）；3 次 → 5400（封顶 90 分钟）；
        // 4 次起仍封顶 5400（调用方 3 次即停止，这里只验证纯函数）。
        assert_eq!(v580_daily_retry_wait(0), 0);
        assert_eq!(v580_daily_retry_wait(1), 1800);
        assert_eq!(v580_daily_retry_wait(2), 3600);
        assert_eq!(v580_daily_retry_wait(3), 5400);
        assert_eq!(v580_daily_retry_wait(4), 5400);
        // 饱和：u32::MAX 次乘法饱和后封顶 5400，不溢出 panic。
        assert_eq!(v580_daily_retry_wait(u32::MAX), 5400);

        // 补漏轮：与旧内联式 1800 * n as u64 逐位一致（常规 1/2 次）。
        for n in [0u32, 1, 2, 3, 10] {
            let old = 1800u64 * n as u64;
            assert_eq!(v580_topup_retry_wait(n), old, "tries={n}");
        }
        assert_eq!(v580_topup_retry_wait(0), 0);
        assert_eq!(v580_topup_retry_wait(1), 1800);
        assert_eq!(v580_topup_retry_wait(2), 3600);
        assert_eq!(v580_topup_retry_wait(3), 5400);
        // 饱和：u32::MAX × 1800 ≈ 7.7e12 仍在 u64 内；取 u64 上限量级验证饱和不 panic。
        assert_eq!(v580_topup_retry_wait(u32::MAX), 1800u64 * u32::MAX as u64);
        assert_eq!(v580_topup_retry_wait(u32::MAX), 7_730_941_131_000);
    }

    // ---------- v0.2.591：自动补漏秒数下限纯函数 v591_at_least ----------
    #[test]
    fn v591_at_least_branches() {
        // 常规：与旧内联 value.max(floor) 逐位一致。
        assert_eq!(v591_at_least(1800, 60), 1800);
        assert_eq!(v591_at_least(900, 120), 900);
        assert_eq!(v591_at_least(60, 60), 60);
        // 低于下限被抬到下限（env 被写成 0 / 1 / 59）。
        assert_eq!(v591_at_least(0, 60), 60);
        assert_eq!(v591_at_least(59, 60), 60);
        assert_eq!(v591_at_least(0, 120), 120);
        // 下限为 0：任何值原样返回（含 0）。
        assert_eq!(v591_at_least(0, 0), 0);
        assert_eq!(v591_at_least(7, 0), 7);
        // 边界：floor == value±1、floor == u64::MAX、value == u64::MAX。
        assert_eq!(v591_at_least(1, 2), 2);
        assert_eq!(v591_at_least(2, 2), 2);
        assert_eq!(v591_at_least(3, 2), 3);
        assert_eq!(v591_at_least(0, u64::MAX), u64::MAX);
        assert_eq!(v591_at_least(u64::MAX - 1, u64::MAX), u64::MAX);
        assert_eq!(v591_at_least(u64::MAX, u64::MAX), u64::MAX);
        assert_eq!(v591_at_least(u64::MAX, 60), u64::MAX);
        assert_eq!(v591_at_least(u64::MAX, 0), u64::MAX);
    }

    // ---------- v0.2.596：能力快照补测让路判定纯函数 v596_caps_yield ----------
    #[test]
    fn v596_caps_yield_branches() {
        // 无客户端流量（last == 0）：即便 now - last 很小也绝不认作「有流量」。
        assert!(!v596_caps_yield(1000, 0, true));
        assert!(!v596_caps_yield(0, 0, false));
        // 无快照（fresh_any == false）：绝不认作「有可用快照」。
        assert!(!v596_caps_yield(1000, 900, false));
        // 让路边界：now - last = 179 (<180) → true；180 恰好等于阈值 → false。
        assert!(v596_caps_yield(1000, 900, true));
        assert!(v596_caps_yield(1000, 821, true));
        assert!(!v596_caps_yield(1000, 820, true));
        // 时钟回拨（last 在 now 之后）：saturating_sub 归 0，仍让路（与旧式一致）。
        assert!(v596_caps_yield(500, 900, true));
        // 极值不溢出：u64::MAX - 179 = 18446744073709551436 → 差 179 仍让路；
        // u64::MAX - 180 → 差 180 不再让路。
        assert!(v596_caps_yield(u64::MAX, u64::MAX - 179, true));
        assert!(!v596_caps_yield(u64::MAX, u64::MAX - 180, true));
        assert_eq!(u64::MAX - 179, 18_446_744_073_709_551_436);
        // 逐项对照旧内联式（now、last 均非 0 且区间有限）。
        for now in [0u64, 10, 179, 180, 1000, u64::MAX] {
            for last in [0u64, 1, 7, 100, 900, u64::MAX - 179, u64::MAX] {
                for fresh in [false, true] {
                    let old = now.saturating_sub(last) < 180 && fresh && last != 0;
                    assert_eq!(
                        v596_caps_yield(now, last, fresh),
                        old,
                        "now={now} last={last} fresh={fresh}"
                    );
                }
            }
        }
    }

    // ---------- v0.2.658：自动签到 / 自动抢救默认开启判定 v658_*_auto_default_on ----------
    #[test]
    fn v658_auto_default_on_branches() {
        // 未设置 / 空白：默认开启。
        assert!(v658_checkin_auto_default_on(None));
        assert!(v658_rescue_auto_default_on(None));
        assert!(v658_checkin_auto_default_on(Some("")));
        assert!(v658_rescue_auto_default_on(Some("   ")));
        // 显式关闭（去首尾空白、忽略 ASCII 大小写）。
        for raw in ["0", " 0 ", "false", "FALSE", " False ", "off", "OFF", " off"] {
            assert!(!v658_checkin_auto_default_on(Some(raw)), "raw={raw:?}");
            assert!(!v658_rescue_auto_default_on(Some(raw)), "raw={raw:?}");
        }
        // 显式开启与其它取值：一律开启。
        for raw in ["1", " 1 ", "true", "TRUE", " On ", "yes", "2"] {
            assert!(v658_checkin_auto_default_on(Some(raw)), "raw={raw:?}");
            assert!(v658_rescue_auto_default_on(Some(raw)), "raw={raw:?}");
        }
        // 全角数字与带符号写法不是 ASCII 0/false/off，保持开启。
        assert!(v658_checkin_auto_default_on(Some("\u{ff10}")));
        assert!(v658_rescue_auto_default_on(Some("-0")));
        // 两入口逐项等价。
        for raw in [None, Some(""), Some("0"), Some("off"), Some("1"), Some("yes")] {
            assert_eq!(
                v658_checkin_auto_default_on(raw),
                v658_rescue_auto_default_on(raw),
                "raw={raw:?}"
            );
        }
    }

    // ---------- v0.2.647：全量轮并发数夹取纯函数 v647_checkin_workers_clamp ----------
    #[test]
    fn v647_checkin_workers_clamp_branches_match_inline_and_edges() {
        use super::v647_checkin_workers_clamp;
        // 常规：默认 24、上限 32、下限 1 逐位不变。
        assert_eq!(v647_checkin_workers_clamp(0), 1);
        assert_eq!(v647_checkin_workers_clamp(1), 1);
        assert_eq!(v647_checkin_workers_clamp(2), 2);
        assert_eq!(v647_checkin_workers_clamp(24), 24);
        assert_eq!(v647_checkin_workers_clamp(31), 31);
        assert_eq!(v647_checkin_workers_clamp(32), 32);
        assert_eq!(v647_checkin_workers_clamp(33), 32);
        assert_eq!(v647_checkin_workers_clamp(100), 32);
        // 极值：usize::MAX 钳到 32，不溢出。
        assert_eq!(v647_checkin_workers_clamp(usize::MAX), 32);
        for raw in [0usize, 1, 2, 24, 31, 32, 33, 100, 4096, usize::MAX] {
            assert_eq!(
                v647_checkin_workers_clamp(raw),
                raw.clamp(1, 32),
                "raw={raw}"
            );
        }
    }

    // ---------- v0.2.666：自动化设置默认值 / 钳位 / 持久化 ----------
    #[test]
    fn v666_automation_settings_defaults_clamp_and_roundtrip() {
        use super::{
            v666_clamp_qps, v666_clamp_workers, v666_qps_interval_ms, AutomationSettings,
        };
        let d = AutomationSettings::default();
        assert!(d.auto_checkin_enabled);
        assert!(d.auto_renew_enabled);
        assert_eq!(d.workers, 24);
        assert_eq!(d.qps, 0.0);

        // 部分 JSON：缺省字段补默认值（签到/续期仍默认开启）。
        let p: AutomationSettings = serde_json::from_str(r#"{"auto_checkin_enabled":false}"#).unwrap();
        assert!(!p.auto_checkin_enabled);
        assert!(p.auto_renew_enabled);
        assert_eq!(p.workers, 24);
        assert_eq!(p.qps, 0.0);

        // 并发钳位：0→1，32→32，33→32，usize::MAX→32。
        assert_eq!(v666_clamp_workers(0), 1);
        assert_eq!(v666_clamp_workers(1), 1);
        assert_eq!(v666_clamp_workers(24), 24);
        assert_eq!(v666_clamp_workers(32), 32);
        assert_eq!(v666_clamp_workers(33), 32);
        assert_eq!(v666_clamp_workers(usize::MAX), 32);

        // 限速钳位：NaN/±Inf/负数/0 → 0；上限 100；常规保留。
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0] {
            assert_eq!(v666_clamp_qps(bad), 0.0, "bad={bad}");
        }
        assert_eq!(v666_clamp_qps(0.5), 0.5);
        assert_eq!(v666_clamp_qps(8.0), 8.0);
        assert_eq!(v666_clamp_qps(100.0), 100.0);
        assert_eq!(v666_clamp_qps(150.0), 100.0);

        // 发车间隔毫秒：0 → 0；4 qps → 250ms；3 qps → ceil(333.333)=334ms；
        // 100 qps → 10ms；0.5 qps → 2000ms。
        assert_eq!(v666_qps_interval_ms(0.0), 0);
        assert_eq!(v666_qps_interval_ms(f64::NAN), 0);
        assert_eq!(v666_qps_interval_ms(4.0), 250);
        assert_eq!(v666_qps_interval_ms(3.0), 334);
        assert_eq!(v666_qps_interval_ms(100.0), 10);
        assert_eq!(v666_qps_interval_ms(0.5), 2000);

        // 持久化往返：越界值写入时被归一，读回一致；损坏文件回落默认。
        let dir = std::env::temp_dir().join(format!(
            "gw_tasks_automation_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let saved = AutomationSettings {
            auto_checkin_enabled: false,
            auto_renew_enabled: false,
            workers: 999,
            qps: 250.0,
        };
        saved.save(&dir).expect("save automation.json");
        let back = AutomationSettings::load(&dir);
        assert!(!back.auto_checkin_enabled);
        assert!(!back.auto_renew_enabled);
        assert_eq!(back.workers, 32);
        assert_eq!(back.qps, 100.0);
        // 落盘内容本身也应是归一后的值。
        let raw = std::fs::read_to_string(dir.join("automation.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["workers"], 32);
        assert_eq!(v["qps"], 100.0);

        // 损坏 JSON → 默认值。
        std::fs::write(dir.join("automation.json"), b"{not json").unwrap();
        let fallback = AutomationSettings::load(&dir);
        assert_eq!(fallback, AutomationSettings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.671：automation.json 单字段非法不连累其它字段 ----------
    #[test]
    fn v671_automation_settings_load_tolerates_bad_fields() {
        use super::AutomationSettings;
        let dir = std::env::temp_dir().join(format!(
            "gw_tasks_automation_v671_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("automation.json");

        // workers 类型非法 → 仅 workers 回落默认 24，其它合法字段保留。
        std::fs::write(
            &path,
            r#"{"auto_checkin_enabled":false,"auto_renew_enabled":false,"workers":"many","qps":8}"#,
        )
        .unwrap();
        let s = AutomationSettings::load(&dir);
        assert!(!s.auto_checkin_enabled);
        assert!(!s.auto_renew_enabled);
        assert_eq!(s.workers, 24);
        assert_eq!(s.qps, 8.0);

        // auto_renew_enabled/qps 非法 → 各自回落默认；合法 workers 仍归一（999→32）。
        std::fs::write(
            &path,
            r#"{"auto_checkin_enabled":false,"auto_renew_enabled":"oops","workers":999,"qps":"fast"}"#,
        )
        .unwrap();
        let s = AutomationSettings::load(&dir);
        assert!(!s.auto_checkin_enabled);
        assert!(s.auto_renew_enabled);
        assert_eq!(s.workers, 32);
        assert_eq!(s.qps, 0.0);

        // 非 bool/非数字/非对象顶层：非法字段按默认，顶层非对象整套默认。
        std::fs::write(
            &path,
            r#"{"auto_checkin_enabled":0,"auto_renew_enabled":false,"workers":-3,"qps":-2}"#,
        )
        .unwrap();
        let s = AutomationSettings::load(&dir);
        assert!(s.auto_checkin_enabled);
        assert!(!s.auto_renew_enabled);
        assert_eq!(s.workers, 24);
        assert_eq!(s.qps, 0.0);

        std::fs::write(&path, b"[1,2,3]").unwrap();
        assert_eq!(AutomationSettings::load(&dir), AutomationSettings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.672：极小正 qps 不得因 1000/q 溢出回落成「不节流」 ----------
    #[test]
    fn v672_qps_interval_caps_tiny_positive_qps() {
        use super::v666_qps_interval_ms;
        const CAP: u64 = 86_400_000;
        // 常规值逐位不变。
        assert_eq!(v666_qps_interval_ms(4.0), 250);
        assert_eq!(v666_qps_interval_ms(3.0), 334);
        assert_eq!(v666_qps_interval_ms(0.5), 2000);
        // 0 / 非有限仍为 0=不节流。
        assert_eq!(v666_qps_interval_ms(0.0), 0);
        assert_eq!(v666_qps_interval_ms(f64::NAN), 0);
        assert_eq!(v666_qps_interval_ms(f64::NEG_INFINITY), 0);
        // 极小正 qps：1000/q 溢出 +Inf 或超上限，一律钳到 24h 上限而不是 0。
        for q in [1e-300, f64::MIN_POSITIVE, 1e-12] {
            let ms = v666_qps_interval_ms(q);
            assert_eq!(ms, CAP, "q={q}");
            assert!(ms > 0, "正 qps 不得被当作不节流: q={q}");
        }
        // 恰在边界附近：1000/1e-5 = 1e8 > CAP → CAP；1000/0.01 = 100000 原样。
        assert_eq!(v666_qps_interval_ms(1e-5), CAP);
        assert_eq!(v666_qps_interval_ms(0.01), 100_000);
    }

    // ---------- v0.2.673：调度 marker 脏日期归一 + 部分覆盖计数跨日重置 ----------
    #[test]
    fn v673_marker_day_and_partial_count_reset_across_days() {
        use super::{v673_marker_is_today, v673_partial_state};
        let today = "2027-01-02";
        // 干净日期、带首尾空白、带前导 BOM 均判为今天。
        assert!(v673_marker_is_today(today, today));
        assert!(v673_marker_is_today(" 2027-01-02 \n", today));
        assert!(v673_marker_is_today("\u{feff}2027-01-02", today));
        // 昨天 / 空串 / 只有空白或 BOM / 非法日期均不是今天。
        assert!(!v673_marker_is_today("2027-01-01", today));
        assert!(!v673_marker_is_today("", today));
        assert!(!v673_marker_is_today("   ", today));
        assert!(!v673_marker_is_today("\u{feff}", today));
        assert!(!v673_marker_is_today("2027-01-02 09:00:00", today));
        assert!(!v673_marker_is_today(today, ""));

        // 同日（含脏日期）保留计数；跨日/空日期归零并把日期归一为今天。
        assert_eq!(
            v673_partial_state(5, "2027-01-02", today),
            (5, today.to_string())
        );
        assert_eq!(
            v673_partial_state(8, " \u{feff}2027-01-02 ", today),
            (8, " \u{feff}2027-01-02 ".to_string())
        );
        assert_eq!(
            v673_partial_state(9, "2027-01-01", today),
            (0, today.to_string()),
            "跨日必须清零，昨天用满 8 次不得影响今天"
        );
        assert_eq!(
            v673_partial_state(3, "", today),
            (0, today.to_string())
        );
        assert_eq!(
            v673_partial_state(3, "2027-01-02", ""),
            (0, String::new())
        );
    }

    // ---------- v0.2.674：自动补漏成功写今日标记 ----------
    #[test]
    fn v674_topup_mark_writes_today_only_on_success() {
        use super::{v673_marker_is_today, v674_topup_mark};
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "gw_tasks_v674_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let marker = dir.join("checkin_rust_topup_last.txt");
        let today = "2027-01-02";

        // 未成功不得写标记文件。
        assert!(!v674_topup_mark(today, &marker, false));
        assert!(!marker.exists(), "失败分支不得创建补漏标记");

        // 成功：原子写入今日日期，topup_done 的同口径判定命中。
        assert!(v674_topup_mark(today, &marker, true));
        let text = std::fs::read_to_string(&marker).expect("应写入标记");
        assert_eq!(text, today);
        assert!(v673_marker_is_today(&text, today));
        assert!(!v673_marker_is_today(&text, "2027-01-03"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.675：账号级补口全失败不得写今日补漏标记 ----------
    #[test]
    fn v675_topup_can_mark_blocks_partial_only_no_progress() {
        use super::v675_topup_can_mark;
        // 无事可做：names/partial 均为空 → true。
        assert!(v675_topup_can_mark(0, 0, 0, 0));
        // 站点级：全部补齐（left=0）或有进展（left<names）→ true；一个没补齐 → false。
        assert!(v675_topup_can_mark(3, 0, 0, 0));
        assert!(v675_topup_can_mark(3, 1, 0, 0));
        assert!(v675_topup_can_mark(3, 2, 0, 0));
        assert!(!v675_topup_can_mark(3, 3, 0, 0));
        assert!(!v675_topup_can_mark(3, 4, 0, 0));
        // 账号级独有（names 为空）：partial 全失败无进展 → false（旧实现误判 true）；
        // 有任一账号级补口成功（partial_left < partial_len）→ true。
        assert!(!v675_topup_can_mark(0, 0, 2, 2));
        assert!(!v675_topup_can_mark(0, 0, 2, 3));
        assert!(!v675_topup_can_mark(0, 0, 1, 1));
        assert!(v675_topup_can_mark(0, 0, 2, 1));
        assert!(v675_topup_can_mark(0, 0, 2, 0));
        // 旧口径保留：站点级有进展时即使 partial 未减少仍可写标记。
        assert!(v675_topup_can_mark(3, 2, 2, 2));
        // 站点级无进展时即使 partial 有进展也仍按旧口径 false。
        assert!(!v675_topup_can_mark(3, 3, 2, 0));
        // 极值不溢出：usize::MAX 边界照常比较。
        assert!(!v675_topup_can_mark(usize::MAX, usize::MAX, 0, 0));
        assert!(v675_topup_can_mark(usize::MAX, usize::MAX - 1, 0, 0));
        assert!(!v675_topup_can_mark(0, 0, usize::MAX, usize::MAX));
        assert!(v675_topup_can_mark(0, 0, usize::MAX, usize::MAX - 1));
    }

    // ---------- v0.2.676：启动轮续跑延迟不被主循环首轮尝试日初始化覆盖 ----------
    #[test]
    fn v676_try_days_init_preserves_startup_partial_delay() {
        use super::v676_try_days_init;
        let today0 = "2027-01-02";
        let (d, t) = v676_try_days_init(today0);
        assert_eq!(d, today0);
        assert_eq!(t, today0);
        // 模拟主循环首轮：新初值与今日相同，不触发跨日重置
        // （旧空串初值会触发并把 start_partial 的 600s 延迟覆盖成 now）。
        assert!(d == today0, "daily_try_day 不得触发首轮重置");
        assert!(t == today0, "tp_try_day 不得触发首轮重置");
        assert!(String::new() != today0, "旧空串初值首轮必然触发重置");
        // 跨日（次日）仍必须触发重置。
        assert!(d != "2027-01-03");
        assert!(t != "2027-01-03");
        // 空 today0 透传，不 panic。
        let (ed, et) = v676_try_days_init("");
        assert_eq!((ed.as_str(), et.as_str()), ("", ""));
    }
}
