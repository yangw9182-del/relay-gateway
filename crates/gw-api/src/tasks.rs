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

use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::app::Ctx;

/// 每日签到触发的本地小时（24 小时制）。可用 `GW_CHECKIN_HOUR` 覆盖。
fn checkin_hour() -> u32 {
    std::env::var("GW_CHECKIN_HOUR")
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|h| *h < 24)
        .unwrap_or(8)
}

/// 是否启用自动签到轮。**默认关**：生产环境的签到由 Python 版负责，
/// 两个进程同时跑会对同一批站重复登录、抢状态文件。要交给 Rust 管时显式
/// 设 `GW_CHECKIN_AUTO=1`（并先停掉 Python 侧的签到线程）。
fn checkin_auto_on() -> bool {
    matches!(
        std::env::var("GW_CHECKIN_AUTO").as_deref(),
        Ok("1") | Ok("true") | Ok("on")
    )
}

/// 起全部后台任务。返回的句柄不用管，随 runtime 一起结束。
pub fn spawn_all(ctx: Ctx) {
    spawn_reload(ctx.clone());
    spawn_proxy(ctx.clone());
    spawn_caps(ctx.clone());
    spawn_sub_refresh(ctx.clone());
    spawn_affinity_save();
    if checkin_auto_on() {
        spawn_checkin(ctx.clone());
    }
    // 自动抢救循环：默认关（`GW_RESCUE_AUTO=1` 才开）。
    // 生产环境的 Python 网关仍在同目录跑 `auto_rescue.py`，两边同时跑会互相
    // 抢 `rescue_state.json` / 站方配额，所以默认让 Python 那侧负责，Rust 侧
    // 只在明确接管后用这个开关打开。
    if rescue_auto_on() {
        crate::rescue::spawn_loop(ctx);
    }
}

fn rescue_auto_on() -> bool {
    matches!(
        std::env::var("GW_RESCUE_AUTO").ok().as_deref(),
        Some("1") | Some("true") | Some("on")
    )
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
            if ctx.subs.any_enabled() {
                ctx.subs.refresh_due_accounts(&ctx.http).await;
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
                let recent = now.saturating_sub(last) < 180;
                if recent && fresh_any && last != 0 {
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

/// 每日自动签到：每天 `checkin_hour()` 点后跑一轮；启动时若今天还没跑过也补一轮。
fn spawn_checkin(ctx: Ctx) {
    tokio::spawn(async move {
        // 启动后 60 秒再跑，等配置和网络就绪（Python 版也是延迟启动）
        tokio::time::sleep(Duration::from_secs(60)).await;
        let marker = ctx
            .checkin
            .config_path
            .parent()
            .map(|p| p.join("checkin_rust_last.txt"));
        loop {
            let today = gw_runtime::checkin::today_str();
            let ran_today = marker
                .as_ref()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .map(|s| s.trim() == today)
                .unwrap_or(false);
            let hour = chrono::Local::now().hour();
            let due = !ran_today && hour >= checkin_hour();
            if due {
                // 与手动触发共用互斥：抢占失败说明已有轮次在跑，跳过
                if !ctx.checkin.running.swap(true, Ordering::SeqCst) {
                    tracing::info!("开始每日自动签到轮");
                    let out = crate::admin::run_checkin(&ctx, false, false, &[], 16).await;
                    ctx.checkin.running.store(false, Ordering::SeqCst);
                    match out {
                        Ok(v) => {
                            tracing::info!(
                                attempted = v["attempted"].as_u64().unwrap_or(0),
                                success = v["success"].as_u64().unwrap_or(0),
                                "每日签到轮完成"
                            );
                            if let Some(p) = &marker {
                                // 原子写：半截日期会让「今日已跑」判定错乱，可能重复轮或永不轮
                                let _ = gw_runtime::registry::atomic_write(p, today.as_bytes());
                            }
                        }
                        Err(e) => tracing::warn!(error = %e, "每日签到轮失败"),
                    }
                }
            }
            // 每 10 分钟检查一次"今天是否到点还没跑"
            tokio::time::sleep(Duration::from_secs(10 * 60)).await;
        }
    });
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
