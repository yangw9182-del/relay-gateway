//! 账号调度器：在"这个请求该用哪个账号"上做决策。
//!
//! 评分公式（与生产网关一致，可调）：
//!
//! ```text
//! score = cap(weight × speed × quota)      // 站点能力：这个站值不值钱
//!       × cong(1 / (1 + inflight))         // 最小连接数：别把并发送到同一账号
//!       × health(近 10 分钟成功率)          // 健康度：坏站自动沉底
//!       × fair(1 / (1 + 近 60 秒被选次数))  // 公平：不让权重高的站吃满
//! ```
//!
//! 排序优先级（先于分数）：
//! 1. 主力组（`tier=fast`）优先，先在本组内部换号，冷却中但未冷透的账号以垫底权重
//!    保留在候选池（`FUNNEL_SOFT`），避免突发 429 时立刻溢出到签到站拉高首字延迟。
//! 2. 组×模型熔断、账号×模型黑名单、硬冷却、限速冷却中的账号直接排除。
//! 3. 刚被 429 的账号不排除，只排到队尾（10 秒静默期内重撞成功率极低）。
//!
//! v0.2.597：`pick` 与 `explain` 两处排序共用的「非有限分数按 `f64::NEG_INFINITY` 处理」
//! 内联式抽成纯函数 `v597_picker_sort_score`，常规有限分数与 NaN/±Inf 逐位一致。
//!
//! v0.2.643：`pick` 在无候选时算「建议等待毫秒」的 `short_cool = cool_wait_ms > 0 && cool_wait_ms <= 15_000`
//! 与优先级回落 `if pace_wait > 0 { pace_wait } else if short_cool { cool_wait_ms } else { 0 }`
//! 抽成纯函数 `v643_wait_ms_or_zero(pace_wait: u64, cool_wait_ms: u64) -> u64`（定义于 `pick` 之前、
//! 调用 `pick` 内 `wait_ms` 处）：`pace_wait > 0` → `pace_wait`（含 `u64::MAX`）；否则 `cool_wait_ms`
//! 在 `1..=15_000` → `cool_wait_ms`；`cool_wait_ms == 0` 或 `>= 15_001`（含 `u64::MAX`）→ `0`；
//! 纯 `u64` 比较/传递，不参与算术、无溢出、无非有限值路径，与旧内联式逐位一致；
//! 新增单测 `v643_wait_ms_or_zero_branches_match_inline_and_edges`，测试数 20 -> 21。
//!
//! v0.2.662：对齐 8787 调度口径：
//! - 入口/主力组优先：`v662_pick_priority` 选定层级（入口组可用 → 仅入口；否则主力组可用 →
//!   仅主力；均耗尽才跨组兜底），free_first 等加权不得压过入口/主力；
//! - 跨组同名模型限制：`v662_spill_model_allowed` 仅入口组保留 model_rewrite，非入口组
//!   （默认 `spill_same_model_only=true`）只接 `same_model_name` 同名模型；
//! - gm_dead 豁免：`v662_should_skip_gm_dead` 让入口/主力组不因组×模型熔断被跳过，
//!   `v662_should_mark_gm_dead` 仅 `ErrKind::Model` 升级组×模型熔断（对齐 8787 仅 K_MODEL），
//!   401/Auth/Upstream/NoBalance 等只隔离账号；explain 同步 restrict_gid/同名门禁/gm_dead；
//! - 新增单测 `v662_pick_priority_pure_and_entry_beats_free_first`、
//!   `v662_spill_same_model_blocks_non_entry_rewrite_but_keeps_entry`、
//!   `v662_gm_dead_protects_entry_primary_but_not_others`。

use std::collections::HashSet;
use std::sync::Arc;

use gw_core::model::model_key;
use crate::state::now_millis;

use crate::caps::Caps;
use crate::pace;
use crate::registry::{GroupView, Snapshot};
use crate::state::ttl;
use crate::state::State;

/// 一次选中的结果。
#[derive(Debug, Clone)]
pub struct Pick {
    pub gid: String,
    pub acct_idx: usize,
    pub acct_name: String,
    pub real_model: String,
    /// 是否垫底项（冷却中仍被选中，调用方据此放宽重试语义）
    pub soft: bool,
    /// 该组启用了账号级节流（`pace_acct`），成败都要回写节流状态
    pub pace: bool,
    /// 该组是共享池（`pool_shared`），成功后要让出发车槽
    pub pool_shared: bool,
    /// 共享池发车槽：发请求前需要先睡这么久（毫秒，0 = 直接发）
    pub gate_wait_ms: u64,
    /// 主力/入口/tier=fast 组（路由排序与溢出用）
    pub primary: bool,
    /// v0.2.679：8787 `_is_main` 口径 = 入口组或显式 `main=true`（429 固定 2s）
    pub is_main: bool,
    /// v0.2.679：锁组（`pin_group=true`）无别组兜底，429 同样固定 2s
    pub pin_group: bool,
}

/// 选号失败的原因，直接回给客户端，不让人面对无解释的 502。
#[derive(Debug, Clone)]
pub struct PickError {
    pub message: String,
    /// true = 全池都在冷却/限速，值得让客户端稍后重试
    pub retry_later: bool,
    /// 建议等待多久再试（毫秒，0 = 立刻）。账号级节流时下层据此原地等，
    /// 而不是去把整池好号刷一遍（那会把每家的分钟桶一起打穿）。
    pub wait_ms: u64,
}

impl PickError {
    fn new(msg: impl Into<String>, retry_later: bool) -> Self {
        Self {
            message: msg.into(),
            retry_later,
            wait_ms: 0,
        }
    }

    fn wait(mut self, ms: u64) -> Self {
        self.wait_ms = ms;
        self
    }
}

/// 选号上下文：一次请求内共享的排除集与失败计数。
pub struct PickCtx {
    pub model: String,
    pub mkey: String,
    /// 本次请求已试过的 (gid, acct_idx)
    pub tried: HashSet<(String, usize)>,
    /// 本次请求内各账号失败次数（防同一死站被反复选中白烧时间）
    pub acc_fails: std::collections::HashMap<(String, usize), u32>,
    /// 仅允许这些 tier 参与（`fast` / `slow` / None=全部）
    pub pool: Option<String>,
    /// 粘滞会话键
    pub sticky_key: String,
    /// 主力组优先窗口（本次请求开始时刻 + ENTRY_BURST_SEC）
    pub prefer_primary_until: u64,
    /// 只在这一个组里选（客户端按入口前缀进组时）
    pub restrict_gid: Option<String>,
    /// 该模型的站方能力探测快照（`chat_caps.d`）：只在这些组里优先挑。
    pub caps: Option<Arc<Caps>>,
    /// 免费优先：声明了 `:free`/`-free` 模型的组加权（同模型共享免费额度）。
    pub free_first: bool,
    /// 账号级节流开关（组配置 `pace_acct`）：开启后同账号两次发车至少隔 3 秒。
    /// 商汤这类"每账号独立分钟级 tpm 桶"的站必须开，否则一个请求会把整池号
    /// 的桶一起打穿。
    pub pace_acct: bool,
    /// 共享池开关（组配置 `pool_shared`）：整组共用一个上游资源池，
    /// 换号/换 IP 都不能扩容，只能用发车槽错峰。
    pub pool_shared: bool,
    /// 本请求内各节流组已撞过的不同账号数（超过 `PACE_TRY_CAP` 就改为原地等）。
    pub pace_tries: std::collections::HashMap<String, u32>,
    /// 本次选号见到的最短"回血"时间（毫秒，0 = 没有节流账号）。
    /// 上层据此原地等一小会儿再重选，而不是去别的站乱撞。
    pub pace_wait_ms: u64,
    /// §4.238 严格模式 fork 回找出的粘滞记录（`Strict` 命中 fork 表时下发）。
    /// 优先于通用粘滞表：分叉/改名后的会话必须落回原账号，否则上游缓存全部重建。
    /// 为什么带整条 `Stick` 而不只带账号名：跨组粘滞时目标组可能排在几千个声明了同模型的站之后，
    /// 而组扫描在主段扫完就收工——拿到 `gid` 才能把它提到最前。
    pub affinity_hint: Option<crate::affinity::Stick>,
    /// §4.238 是否处于用户显式开启的会话粘滞（`session` / `strict`）。
    ///
    /// 默认配置（亲和 `off`）保持旧行为：主力组还有活号时丢弃粘滞回主力，
    /// 免得一次粘到慢站之后整条会话长期绕过主力。用户显式开了会话粘滞，
    /// 才是「会话优先于主力」，此时 primary 有活号也让粘滞胜出。
    pub affinity_session: bool,
}

impl PickCtx {
    pub fn new(model: impl Into<String>, sticky_key: impl Into<String>) -> Self {
        let model = model.into();
        let mkey = model_key(&model);
        Self {
            model,
            mkey,
            tried: HashSet::new(),
            acc_fails: Default::default(),
            pool: None,
            sticky_key: sticky_key.into(),
            prefer_primary_until: now_millis() + 6000,
            restrict_gid: None,
            caps: None,
            free_first: false,
            // 节流与共享池默认"可生效"，但真正开关在**组配置**里
            // （`pace_acct` / `pool_shared`）。一万多个签到站没有这两个键，
            // 因此行为与改动前完全一致，只有显式开启的组（目前只有商汤）走新逻辑。
            pace_acct: true,
            pool_shared: true,
            pace_tries: Default::default(),
            pace_wait_ms: 0,
            affinity_hint: None,
            affinity_session: false,
        }
    }

    fn note_fail(&mut self, gid: &str, idx: usize) {
        // v0.2.509：饱和自增，极端重复调用不回绕。
        let e = self.acc_fails.entry((gid.to_string(), idx)).or_insert(0);
        *e = e.saturating_add(1);
        self.tried.insert((gid.to_string(), idx));
    }
}

/// 无清单兜底最多纳入多少个组。
const NO_MANIFEST_CAP: usize = 400;
/// 一次选号最多收集多少候选（收集够就先排序取优，不再继续扫）。
const CAND_CAP: usize = 512;
/// 单请求内对一个节流组最多撞这么多个不同账号，之后转为原地等回血。
pub const PACE_TRY_CAP: u32 = 5;
/// 共享池组：用掉一半账号才转"原地等回血"（实测撞满一圈要 10s+ 纯墙钟）。
pub const PACE_TRY_CAP_SHARED: u32 = 8;

struct Cand {
    score: f64,
    gid: String,
    idx: usize,
    name: String,
    real_model: String,
    primary: bool,
    soft: bool,
    /// 该站"确实声明了"这个模型（无清单/通配这类宽松放行不算）
    declares: bool,
    /// 429 静默期内（排序垫后）
    rate_quiet: bool,
    /// 上次被选中的时刻（轮询公平：最久没用的优先）
    last_pick: u64,
    /// 是否允许承接主力溢出（入口组 / 实测出过字 / 清单里有该模型）
    spill: bool,
    /// 站方能力快照实测 ok（选池时最优先，延迟最短的先撞）
    caps_ok: bool,
    /// 该组启用了账号级节流
    pace: bool,
    /// 该组是共享池
    pool_shared: bool,
    /// v0.2.662：是否入口组（配置 entry_gid）
    entry: bool,
    /// v0.2.666：是否当日免费模型（免费后缀 / 当日库存清单 / 上游免费标记）
    free_today: bool,
    /// v0.2.679：是否 8787 `_is_main`（入口组 / 显式 main=true）
    is_main: bool,
    /// v0.2.679：是否锁组 `pin_group=true`
    pin_group: bool,
}

/// 挑一个账号。返回 None 表示没有可用账号，错误里带原因。
///
/// 选池顺序（与生产网关同构，逐级放宽）：
/// 1. 主力集还有活号 → 只用主力集（先在本组内换号，别急着溢出到签到站）
/// 2. 否则只用"确实声明了该模型"的站
/// 3. 否则用全部可用站
/// 最后再优先收窄到入口组，且溢出站必须是白名单（入口组/出过字/清单有）。
/// 跨站兜底时的"同模型名"判定（对齐 8787 `_same_model_name`）：
/// 忽略大小写完全相同，或剥掉版本尾巴 / 中转前缀后的归一 key 相同。
/// 不同型号（如 deepseek-flash 与 qwen-72b）不算同模型，避免把请求带着死模型名甩到别站。
fn same_model_name(real: &str, want: &str) -> bool {
    // v0.2.558：先剥首尾空白再比，带空格的模型名（配置 / 粘贴带入）按同一模型处理；
    // 纯空白等价空串。无空白的输入路径逐字节不变。
    let real = real.trim();
    let want = want.trim();
    if real.is_empty() || want.is_empty() {
        return false;
    }
    if real.eq_ignore_ascii_case(want) {
        return true;
    }
    let norm = |m: &str| {
        model_key(&gw_core::model::strip_version_tail(
            &gw_core::model::strip_relay_junk(m),
        ))
    };
    let a = norm(real);
    let b = norm(want);
    !a.is_empty() && a == b
}

/// v0.2.662：入口/主力组优先级别（0=入口组有可用候选，1=主力组有可用候选，
/// 2=入口/主力组均耗尽，才允许跨组兜底）。纯 bool 分支，无算术溢出。
fn v662_pick_priority(entry_live: bool, primary_live: bool) -> u8 {
    if entry_live {
        0
    } else if primary_live {
        1
    } else {
        2
    }
}

/// v0.2.662：跨组兜底模型门禁（对齐 8787 `_spill_same_only/_same_model_name`）。
/// 入口组保留既有改写；非入口组在开关开启时只允许同名模型，其它族改写（如
/// deepseek-flash → deepseek-v4.1-flash-free）不得成为候选。
fn v662_spill_model_allowed(
    is_entry: bool,
    spill_same_only: bool,
    real: &str,
    want: &str,
) -> bool {
    is_entry || !spill_same_only || same_model_name(real, want)
}

/// v0.2.662：组×模型熔断只跳过非入口/非主力组（对齐 8787 `gm_blocked` 只在
/// `cgid != entry_gid` 时生效；入口/主力组永不因 gm_dead 整组消失）。
fn v662_should_skip_gm_dead(protected: bool, gm_dead: bool) -> bool {
    gm_dead && !protected
}

pub fn pick(
    snap: &Snapshot,
    state: &State,
    ctx: &mut PickCtx,
) -> Result<Option<Pick>, PickError> {
    let now = now_millis();
    let wildcard_on = snap.cfg.wildcard_fallback.unwrap_or(true);

    // 组顺序（从"最可能有货"到"最可能白撞"）：
    //
    // 1. 实测快照里 ok 的组（延迟升序）——这是最硬的依据，站方那一刻真的出过字
    // 2. 配置/清单里**声明了**这个模型的组
    // 3. 主力组集合里的（ent 组 + tier=fast），但仅当它至少不是"纯通配无清单"
    // 4. 通配组（`model_rules` 有具体规则）
    // 5. 无清单组（上万个，时间片轮转取一段兜底）
    //
    // 曾经把主力集无条件提到最前，结果 `e_www_diyiapi_com`（tier=fast、model_rules=["*"]、
    // 账号 models=["*"]）排到了声明该模型的 1000 多个真站前面，每个全局请求第二站就撞它
    // 拿 400 "未指定模型名称"，白烧几十秒。主力优先只对"主力确实认识这个模型"成立。
    let mut group_ids: Vec<usize> = Vec::new();
    let push = |i: usize, group_ids: &mut Vec<usize>| {
        if !group_ids.contains(&i) {
            group_ids.push(i);
        }
    };
    if let Some(restrict) = ctx.restrict_gid.as_ref() {
        if let Some(g) = snap.group(restrict) {
            if let Some(i) = snap.path_index.get(&g.id) {
                group_ids.push(*i);
            }
        }
    } else {
        // 1) 实测 ok 的组
        let mut caps_ok = 0usize;
        if let Some(caps) = ctx.caps.as_ref() {
            for gid in &caps.ok_sorted {
                if let Some(i) = snap.path_index.get(gid) {
                    push(*i, &mut group_ids);
                    caps_ok += 1;
                }
            }
        }
        // 2) 声明了该模型的组
        for i in snap.candidate_groups(&ctx.model) {
            push(i, &mut group_ids);
        }
        let declarers = group_ids.len();
        // 3) 主力组里"确实认识这个模型"的（入口组永远保留在最前一段）
        for i in &snap.primary_order {
            let Some(g) = snap.group_by_idx(*i) else {
                continue;
            };
            let knows = !g.models.known_keys.is_empty() || g.inv_map(&ctx.model).is_some();
            if knows || Some(*i) == snap.entry_gid {
                push(*i, &mut group_ids);
            }
        }
        // 4) 其它主力组 + 通配组
        for i in &snap.primary_order {
            push(*i, &mut group_ids);
        }
        for i in &snap.wildcard_groups {
            push(*i, &mut group_ids);
        }
        // 5) 无清单组兜底（时间片轮转，不轮转会永远只用前几百个站）
        if !snap.no_manifest.is_empty() {
            let n = snap.no_manifest.len();
            let take = n.min(NO_MANIFEST_CAP);
            let start = (gw_core::model::now_secs() as usize / 3) % n;
            for k in 0..take {
                push(snap.no_manifest[(start + k) % n], &mut group_ids);
            }
        }
        // 至少保证入口组在列
        if let Some(e) = snap.entry_gid {
            if !group_ids.contains(&e) {
                group_ids.insert(0, e);
            }
        }
        tracing::debug!(
            model = %ctx.model,
            caps_total = ctx.caps.as_ref().map(|c| c.total()).unwrap_or(0),
            caps_ok = ctx.caps.as_ref().map(|c| c.ok_count()).unwrap_or(0),
            caps_ok_pushed = caps_ok,
            declarers,
            groups = group_ids.len(),
            head = ?group_ids.iter().take(5).filter_map(|i| snap.group_by_idx(*i).map(|g| g.id.clone())).collect::<Vec<_>>(),
            caps_head = ?ctx.caps.as_ref().map(|c| c.ok_sorted.iter().take(5).cloned().collect::<Vec<_>>()).unwrap_or_default(),
            caps_idx = ?ctx.caps.as_ref().map(|c| c.ok_sorted.iter().take(5).map(|g| (g.clone(), snap.path_index.get(g).copied())).collect::<Vec<_>>()).unwrap_or_default(),
            "候选组顺序"
        );
    }

    // §4.238 跨组粘滞目标组提前：上一轮落在哪个组，这一轮就得能把那个组的候选收进来。
    // （组扫描是有早退的：主力段一扫完就不再往上万签到站里跑了。）
    let sticky_target_idx: Option<usize> = if ctx.restrict_gid.is_some() {
        None
    } else {
        let gid = match ctx.affinity_hint.as_ref() {
            Some(h) => Some(h.gid.clone()),
            None if !ctx.sticky_key.is_empty() => crate::affinity::global()
                .get(&ctx.sticky_key, now)
                .map(|s| s.gid),
            None => None,
        };
        gid.and_then(|g| snap.path_index.get(&g).copied())
    };
    if let Some(ti) = sticky_target_idx {
        group_ids.retain(|x| *x != ti);
        group_ids.insert(0, ti);
    }
    let mut sticky_scanned = sticky_target_idx.is_none();
    let mut pri_seen = 0usize;

    let mut cands: Vec<Cand> = Vec::with_capacity(64);
    let mut seen_groups = 0usize;
    let mut rate_cooled = 0usize;
    let mut tried_cooled = 0usize;
    let mut tried_cool_wait_ms: u64 = 0;
    let pri_cnt = group_ids
        .iter()
        .filter(|i| snap.is_primary(**i))
        .count();

    // 全池无候选时，记录最短的冷却剩余时间（对齐 8787 `fallen` 最短冷却回退）：
    // ≤15 秒的短冷却直接把 wait_ms 回给上层原地等，而不是立刻报全池不可用。
    let mut cool_wait_ms: u64 = 0;
    'grp: for (pos, gi) in group_ids.iter().enumerate() {
        let gi = *gi;
        // 主力集扫完且已有候选 → 收工，不再扫上万个签到站。
        // 有跨组粘滞目标时多一个条件：目标组还没扫到就不能收工。
        let done = if sticky_target_idx.is_some() {
            pos > 0 && pri_seen >= pri_cnt && cands.iter().any(|c| c.primary) && sticky_scanned
        } else {
            pos > 0 && pos == pri_cnt && cands.iter().any(|c| c.primary)
        };
        if done {
            break;
        }
        if snap.is_primary(gi) {
            pri_seen += 1;
        }
        if Some(gi) == sticky_target_idx {
            sticky_scanned = true;
        }
        let Some(g) = snap.group_by_idx(gi) else {
            continue;
        };
        if !g.enabled {
            continue;
        }
        if let Some(pool) = ctx.pool.as_deref() {
            let tier = g.cfg.tier.as_deref().unwrap_or("");
            let slow = g.cfg.slow.unwrap_or(false) || tier.eq_ignore_ascii_case("slow");
            match pool {
                "fast" if slow || !tier.eq_ignore_ascii_case("fast") => continue,
                "slow" if !slow => continue,
                _ => {}
            }
        }
        let gs = state.group(&g.id);
        // v0.2.662：入口/主力组不因 gm_dead 跳过（对齐 8787 仅非入口组 gm_blocked）。
        // v0.2.677：配置里显式 `main=true` 的组也按 8787 `_is_main` 视为主力。
        let explicit_main = g
            .cfg
            .extra
            .get("main")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let protected_group =
            snap.is_primary(gi) || Some(gi) == snap.entry_gid || explicit_main;
        if v662_should_skip_gm_dead(protected_group, gs.is_gm_dead(&ctx.mkey)) {
            continue;
        }
        // 组级硬并发闸（组配置 `max_group_inflight`）：整站同时在飞超上限就不再往上堆。
        // 与"拥塞降权"不同，这是硬闸——降权只会让分更低，遇到全池只剩这一站时仍然会撞上去。
        let (acct_cap, group_cap) = pace::inflight_caps(&g.cfg.extra);
        if group_cap > 0 {
            let live = gs.inflight.load(std::sync::atomic::Ordering::Relaxed);
            if live >= group_cap {
                continue;
            }
        }
        // 账号级节流 / 共享池：只在组显式开启时生效，其余一万多组行为完全不变。
        let pace_on = ctx.pace_acct && pace::flag(&g.cfg.extra, "pace_acct");
        let pool_shared = ctx.pool_shared && pace::flag(&g.cfg.extra, "pool_shared");
        let pace_cap = if pool_shared {
            PACE_TRY_CAP_SHARED
        } else {
            PACE_TRY_CAP
        };
        let primary_group = protected_group;
        let is_main_group = Some(gi) == snap.entry_gid || explicit_main;
        let pin_group = pace::flag(&g.cfg.extra, "pin_group");
        let is_entry_group = Some(gi) == snap.entry_gid;
        // 溢出白名单：入口组 / 实测出过字 / 站方清单里有该模型
        let group_ok = gs.ok.load(std::sync::atomic::Ordering::Relaxed) > 0;
        let inv_hit = g.inv_map(&ctx.model).is_some();
        let spill = primary_group || group_ok || inv_hit;
        let mut group_has_alive = false;
        for (idx, acct) in g.enabled_accounts() {
            let key = (g.id.clone(), idx);
            if ctx.tried.contains(&key) {
                // v0.2.676：本轮已试过但仍处于独立限速冷却的账号，记录最早回血时间，
                // 供空候选时返回准确文案与等待毫秒，不再误报「全池没有任何可用账号」。
                if let Some(st) = state.acct_existing(&g.id, &acct.name) {
                    if st.is_rate_cooled(now) {
                        tried_cooled += 1;
                        let rem = st
                            .rate_until
                            .load(std::sync::atomic::Ordering::Relaxed)
                            .saturating_sub(now);
                        if rem > 0 && (tried_cool_wait_ms == 0 || rem < tried_cool_wait_ms) {
                            tried_cool_wait_ms = rem;
                        }
                    }
                }
                continue;
            }
            let real = match g.match_model(&ctx.model, idx, wildcard_on) {
                Some(m) => m,
                None => continue,
            };
            // 跨站兜底同模型限制（对齐 8787 `_spill_same_only/_same_model_name`）：
            // 只有入口组保留既有 model_rewrite；非入口组（含主力组）改写出的真实模型名
            // 与请求不同名时不得成为候选，避免把 deepseek-flash 换成别的模型。
            let spill_same_only = g
                .cfg
                .extra
                .get("spill_same_model_only")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true);
            if !v662_spill_model_allowed(
                is_entry_group,
                spill_same_only,
                &real,
                &ctx.model,
            ) {
                continue;
            }
            // "声明"= 站方清单命中，或账号/组清单里有该模型。
            // 无清单组的宽松放行不算声明——否则上万家什么都不写的站都被当成本事。
            let declares = inv_hit
                || g
                    .match_model(&ctx.model, idx, false)
                    .is_some_and(|_| !g.models.known_keys.is_empty());
            let st = state.acct_existing(&g.id, &acct.name);
            let mut soft = false;
            // 账号级节流（`pace_acct`）：这个号还是好的，只是刚发过车。
            // 这里**不排除**它，而是记下"最早多久回血"后跳过——真正等到点再发车
            // 的工作交给上层（一次请求内反复撞同一批号会把每家的分钟桶一起打穿，
            // 实测旧逻辑下主力成功率只有 6%）。
            if pace_on {
                let w = pace::acct_wait(&g.id, &acct.name, now);
                if w > 0 {
                    // 单请求对同一个节流组最多撞 `pace_cap` 个不同账号：
                    // 再多就是在把整组号自己的分钟桶全刷一遍，而实测命中率并不会
                    // 因此提高。撞够之后改为"原地等最早回血的那个"。
                    let n = ctx.pace_tries.entry(g.id.clone()).or_insert(0);
                    if *n >= pace_cap {
                        // 撞够上限：本组不再逐个试，交给上层"原地等最短回血"。
                        // group_has_alive 保持 false，这样不会把本组算进"有活号"。
                        break;
                    }
                    *n += 1;
                    ctx.pace_wait_ms = if ctx.pace_wait_ms == 0 {
                        w
                    } else {
                        ctx.pace_wait_ms.min(w)
                    };
                    continue;
                }
            }
            if let Some(st) = st.as_ref() {
                // 账号级硬并发闸（组配置 `max_inflight`）：这个号手上已经压满，跳过。
                if acct_cap > 0
                    && st.inflight.load(std::sync::atomic::Ordering::Relaxed) >= acct_cap
                {
                    continue;
                }
                if st.is_hard_cooled(now) {
                    // 主力组的"垫底接棒"：冷却没冷透就留着，以极低权重排队
                    let hard_until = st.cool_until.load(std::sync::atomic::Ordering::Relaxed);
                    // v0.2.679：锁组（pin_group）同样无别组兜底，保留垫底接棒资格。
                    if (primary_group || pin_group)
                        && hard_until.saturating_sub(now) <= ttl::FUNNEL_SOFT * 1000
                    {
                        soft = true;
                    } else {
                        let rem = hard_until.saturating_sub(now);
                        if rem > 0 && (cool_wait_ms == 0 || rem < cool_wait_ms) {
                            cool_wait_ms = rem;
                        }
                        continue;
                    }
                }
                if st.model_blocked(&ctx.mkey, now) {
                    continue;
                }
                if st.is_rate_cooled(now) {
                    rate_cooled += 1;
                    // 刚 429 的账号不排除，只排到队尾
                    soft = true;
                }
            }
            group_has_alive = true;

            let st_ref = st.as_ref();
            let inflight = st_ref
                .map(|s| s.inflight.load(std::sync::atomic::Ordering::Relaxed))
                .unwrap_or(0);
            let health = st_ref.map(|s| s.health_factor()).unwrap_or(0.75);
            let spd = st_ref.map(|s| s.speed_factor()).unwrap_or(1.0);
            let last_pick = st_ref
                .map(|s| s.last_pick.load(std::sync::atomic::Ordering::Relaxed))
                .unwrap_or(0);
            let rate_quiet = st_ref.map(|s| s.in_rate_quiet(now)).unwrap_or(false);

            let weight = bounded_factor(g.cfg.weight.unwrap_or(1.0), 1.0);
            let speed = bounded_factor(g.cfg.speed.unwrap_or(1.0), 1.0);
            let cap = weight * speed;
            // 账号级拥塞 × 组级拥塞。
            // 只按账号算会出现"账号看着空闲、站点其实已经被打满"的情况：
            // 同一站点有 12 个账号、同时在飞 30 个请求，每个账号 inflight 都很低，
            // 于是选择器继续往这一站堆量，最后一个 429 把整站账号一起带走。
            // 这里按站点总 inflight 再做一次整体降权（6 路为半衰点），
            // 站点越挤越倾向换别家。
            let g_inflight = gs
                .inflight
                .load(std::sync::atomic::Ordering::Relaxed) as f64;
            let cong = v577_congestion_factor(inflight as f64, g_inflight);
            let tier_f = if g.cfg.is_primary_tier() { 1.0 } else { 0.4 };
            let entry_f = if Some(gi) == snap.entry_gid { 2.0 } else { 1.0 };
            let mut score = cap * cong * health * spd * tier_f * entry_f;
            let fails = ctx.acc_fails.get(&key).copied().unwrap_or(0) as f64;
            score /= v577_fail_divisor(fails);
            // 站方能力快照：欠费只降权(0.55)，明确没这个模型/没权限重罚(0.40)，
            // 实测 ok 的组追加 1.6 倍优先（它是这一刻唯一有硬证据的站）。
            let mut caps_ok = false;
            if let Some(caps) = ctx.caps.as_ref() {
                if let Some(k) = caps.kind(&g.id) {
                    score *= k.penalty();
                    caps_ok = k.is_ok();
                    if caps_ok {
                        score *= 1.6;
                    }
                }
            }
            if soft {
                score *= 0.02;
            }
            // v0.2.666：当日免费判定（免费后缀 / 当日库存清单 / 上游免费标记）。
            let free_today =
                crate::registry::free_source_of(&real, &snap.free_today, g.has_free_models)
                    != "none";
            // 免费优先：当日免费模型显著加权，并在同层排序中作为第一排序键。
            // `model_key` 会剥掉 free 尾巴，因此同模型的免费/付费写法天然归并，
            // 这里的加权即「同一模型优先用免费额度」。
            if ctx.free_first && free_today {
                score *= 3.0;
            }
            cands.push(Cand {
                score,
                gid: g.id.clone(),
                idx,
                name: acct.name.clone(),
                real_model: real,
                primary: primary_group,
                soft,
                declares,
                rate_quiet,
                last_pick,
                spill,
                caps_ok,
                pace: pace_on,
                pool_shared,
                entry: is_entry_group,
                free_today,
                is_main: is_main_group,
                pin_group,
            });
            if cands.len() >= CAND_CAP {
                break 'grp;
            }
        }
        if group_has_alive {
            seen_groups += 1;
        }
    }

    if cands.is_empty() {
        let pace_wait = ctx.pace_wait_ms;
        // 对齐 8787：冷却剩余 ≤15 秒值得原地等；更长的冷却快速失败让调用方换模型/稍后重试。
        let short_cool = cool_wait_ms > 0 && cool_wait_ms <= 15_000;
        // v0.2.643：等待毫秒优先级回落走纯函数 v643_wait_ms_or_zero（逐位一致）。
        let mut wait_ms = v643_wait_ms_or_zero(pace_wait, cool_wait_ms);
        if wait_ms == 0 && tried_cool_wait_ms > 0 && tried_cool_wait_ms <= 15_000 {
            wait_ms = tried_cool_wait_ms;
        }
        let msg = if pace_wait > 0 {
            // 节流场景：不是"没有号"，是"号都在喘气"。
            // 这里明确告诉上层要等多久，避免它把整池号再刷一遍。
            format!(
                "主力账号均在节流窗口内，最早 {}ms 后可重试（不换号，原地等更快）",
                pace_wait
            )
        } else if short_cool {
            format!(
                "可用账号均在短冷却中，最早 {}ms 后可重试",
                wait_ms
            )
        } else if tried_cooled > 0 {
            format!(
                "本轮已尝试 {} 个可用账号，均在独立限速冷却中，最早 {}ms 后可重试",
                tried_cooled, tried_cool_wait_ms
            )
        } else if rate_cooled > 0 {
            format!(
                "已试遍可用账号：{} 个账号处于独立限速冷却，暂无可试账号",
                rate_cooled
            )
        } else if seen_groups == 0 {
            format!(
                "模型 {} 当前没有可重试的账号（未部署或本轮均已尝试/冷却中）",
                ctx.model
            )
        } else {
            "当前可用账号均限速/冷却中（按账号独立冷却），暂无可试账号".to_string()
        };
        return Err(PickError::new(msg, true).wait(wait_ms));
    }

    // §4.238 会话粘滞：命中同一会话上次的账号时直接落回，保住上游 prompt 缓存。
    //
    // 三档语义：
    // - 亲和 `off`（默认，`affinity_session == false`）：完全保持旧行为 —— 主力组
    //   还有活号时丢弃粘滞回主力，免得一次粘到慢站之后整条会话长期绕过主力。
    // - 亲和 `session` / `strict`：用户显式要会话粘滞，此时 session 优先于主力，
    //   不再看 primary_live；strict 还会通过 `affinity_hint` 下发 fork 回找的账号名。
    // - 记录自带 `gid + who`，跨组也认（旧实现只在同一组里找账号名）。
    // 入口 + 主力组集合（对齐 8787 `_entry_has_alive` / `_funnel_gids`）：
    // 任一主力组还有未冷却且支持该模型的活号，就视为"主力还有余量"，
    // 粘滞到非主力组的会话必须回主力选路（用户口径：主力还有余量不能直接走其他站）。
    let entry_set: HashSet<&str> = snap
        .entry_gid
        .iter()
        .map(|e| snap.groups[*e].id.as_str())
        .chain(
            snap.primary_order
                .iter()
                .filter_map(|i| snap.group_by_idx(*i).map(|g| g.id.as_str())),
        )
        .collect();
    let entry_live_now = cands
        .iter()
        .any(|c| !c.soft && entry_set.contains(c.gid.as_str()));
    let non_primary_stick_blocked = |gid: &str| -> bool {
        !ctx.affinity_session && entry_live_now && !entry_set.contains(gid)
    };
    let primary_live = cands.iter().any(|c| c.primary && !c.soft);
    let sticky_allowed = ctx.affinity_session || !primary_live;
    if sticky_allowed {
        if let Some(hint) = ctx.affinity_hint.clone() {
            if !non_primary_stick_blocked(&hint.gid) {
                if let Some(c) = cands
                    .iter()
                    .find(|c| c.gid == hint.gid && c.name == hint.who && !c.soft)
                {
                    return Ok(Some(take(c, state, ctx)));
                }
            }
        }
        if !ctx.sticky_key.is_empty() {
            let now = now_millis();
            if let Some(st) = crate::affinity::global().get(&ctx.sticky_key, now) {
                if !non_primary_stick_blocked(&st.gid) {
                    if let Some(c) = cands
                        .iter()
                        .find(|c| c.gid == st.gid && c.name == st.who && !c.soft)
                    {
                        return Ok(Some(take(c, state, ctx)));
                    }
                }
            }
        }
    }

    // 逐级放宽选池：入口组有可用候选 → 只用入口组；入口组耗尽后 → 只用主力组；
    // 两者都耗尽才允许跨组兜底。free_first 等分数加权只能在选定层级内比较，
    // 不能把入口/主力组压过去（对齐 8787 入口/主力优先）。
    let mut idxs: Vec<usize> = (0..cands.len()).collect();
    let entry_group_live = cands.iter().any(|c| c.entry && !c.soft);
    let primary_group_live = cands.iter().any(|c| c.primary && !c.entry && !c.soft);
    match v662_pick_priority(entry_group_live, primary_group_live) {
        0 => idxs.retain(|i| {
            let c = &cands[*i];
            c.entry && !c.soft
        }),
        1 => idxs.retain(|i| {
            let c = &cands[*i];
            c.primary && !c.entry && !c.soft
        }),
        _ => {}
    }
    if idxs.len() == cands.len() {
        // 实测 ok 的组：站方那一刻真的出过字，比任何"配置声明"都硬。
        // 冷门模型（gpt-5.6-terra 之类）有 1000+ 站声明支持、实测只有几十家能出字，
        // 不先走这条，请求会从上万个站里一个个撞到墙钟耗尽。
        let caps_live: Vec<usize> = idxs
            .iter()
            .copied()
            .filter(|i| cands[*i].caps_ok && !cands[*i].soft)
            .collect();
        let pri_alive: Vec<usize> = idxs
            .iter()
            .copied()
            .filter(|i| cands[*i].primary && cands[*i].spill)
            .collect();
        if !caps_live.is_empty() {
            idxs = caps_live;
        } else if !pri_alive.is_empty() {
            idxs = pri_alive;
        } else {
            let decl: Vec<usize> = idxs.iter().copied().filter(|i| cands[*i].declares).collect();
            if !decl.is_empty() {
                idxs = decl;
            }
        }
    }
    // 排序里把"实测 ok"提前一位：同为轮询候选时先选有硬证据的站。
    // v0.2.505：补稳定的最终 tie-break（gid、账号下标、账号名）——`slice::sort_by`
    // 本身稳定，但候选收集顺序受 HashMap/token 创建顺序影响；同分同 last_pick 时
    // 固定按 gid/idx 升序，保证同一状态重复调用选号结果确定，便于排障与单测。
    idxs.sort_by(|a, b| {
        let (ca, cb) = (&cands[*a], &cands[*b]);
        // v0.2.666：free_first 时「当日免费」为同层第一排序键（同层内先白嫖）。
        // v0.2.672：soft（限速冷却/垫底接棒）候选不得因免费标记压过健康候选，
        // 先按 soft 升序（健康在前）再按免费降序；关闭 free_first 时保持原排序。
        let free_ord = if ctx.free_first {
            ca.soft
                .cmp(&cb.soft)
                .then_with(|| cb.free_today.cmp(&ca.free_today))
        } else {
            std::cmp::Ordering::Equal
        };
        free_ord
            .then_with(|| cb.caps_ok.cmp(&ca.caps_ok))
            .then(ca.rate_quiet.cmp(&cb.rate_quiet))
            .then(ca.last_pick.cmp(&cb.last_pick))
            // v0.2.517：非有限分数按最低处理（与 `explain` 排序口径一致），
            // 避免 NaN 让 `partial_cmp` 返回 None 退化成 Equal 而无法按后续 tie-break 定序。
            .then_with(|| {
                let sa = v597_picker_sort_score(ca.score);
                let sb = v597_picker_sort_score(cb.score);
                sb.total_cmp(&sa)
            })
            .then_with(|| ca.gid.cmp(&cb.gid))
            .then_with(|| ca.idx.cmp(&cb.idx))
            .then_with(|| ca.name.cmp(&cb.name))
    });
    let chosen = &cands[idxs[0]];
    Ok(Some(take(chosen, state, ctx)))
}

/// v0.2.597：选号/解释排序用的分数归一 —— 非有限分数（NaN / ±Inf）一律按
/// `f64::NEG_INFINITY` 处理（排最低），有限分数原样返回（逐位不变，保留 -0.0 符号位）。
fn v597_picker_sort_score(score: f64) -> f64 {
    if score.is_finite() {
        score
    } else {
        f64::NEG_INFINITY
    }
}

/// v0.2.643：`pick` 在候选为空时求「建议等待毫秒」的优先级回落（纯函数）：
/// `pace_wait > 0` → `pace_wait`（节流等待优先，含 `u64::MAX`）；否则 `cool_wait_ms`
/// 在 `1..=15_000`（短冷却，含恰等 15_000）→ `cool_wait_ms`；`cool_wait_ms == 0` 或
/// `>= 15_001`（含 `u64::MAX`）→ `0`（快速失败等待）。
/// 调用点：`pick` 无候选分支的 `wait_ms`（`short_cool` 文案分支仍用原有布尔判定，口径不变）。
/// 测试：`v643_wait_ms_or_zero_branches_match_inline_and_edges`。
/// 与旧内联式 `short_cool = cool_wait_ms > 0 && cool_wait_ms <= 15_000` 及
/// `if pace_wait > 0 { pace_wait } else if short_cool { cool_wait_ms } else { 0 }` 逐位一致；
/// 纯 `u64` 比较/传递，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径。
fn v643_wait_ms_or_zero(pace_wait: u64, cool_wait_ms: u64) -> u64 {
    // v0.2.643：节流等待优先；否则仅 1..=15_000 的短冷却值得原地等。
    if pace_wait > 0 {
        pace_wait
    } else if cool_wait_ms > 0 && cool_wait_ms <= 15_000 {
        cool_wait_ms
    } else {
        0
    }
}

/// v0.2.521: clamp a config weight/speed into `[0.05, 5.0]`, falling back to
/// the default when NaN / Inf would otherwise poison the picker score.
fn bounded_factor(v: f64, default: f64) -> f64 {
    let v = if v.is_finite() { v } else { default };
    v.clamp(0.05, 5.0)
}

/// v0.2.577：账号级拥塞 × 组级拥塞（组 6 路为半衰点）。
/// 非有限或负值按 0 处理；正常非负有限输入与旧内联式逐位一致。
fn v577_congestion_factor(inflight: f64, g_inflight: f64) -> f64 {
    let a = if inflight.is_finite() && inflight > 0.0 {
        inflight
    } else {
        0.0
    };
    let g = if g_inflight.is_finite() && g_inflight > 0.0 {
        g_inflight
    } else {
        0.0
    };
    (1.0 / (1.0 + a)) * (1.0 / (1.0 + g / 6.0))
}

/// v0.2.577：本次请求内失败次数的降权除子（1 + 2×失败数）。
/// 非有限或负值按 0 次处理（除子 1.0）；极大有限值乘积溢出时封顶 f64::MAX。
fn v577_fail_divisor(fails: f64) -> f64 {
    if !fails.is_finite() || fails <= 0.0 {
        return 1.0;
    }
    let d = 1.0 + fails * 2.0;
    if d.is_finite() {
        d
    } else {
        f64::MAX
    }
}

fn take(c: &Cand, state: &State, ctx: &mut PickCtx) -> Pick {
    let st = state.acct(&c.gid, &c.name);
    // v0.2.505：饱和自增，长期运行/极端注入不回绕成 0（并发上限判断依赖 inflight）。
    saturating_inc(&st.inflight);
    // v0.2.509：picks 走饱和自增，u64::MAX 后不回绕成 0（与 state 其余计数口径一致）。
    saturating_inc_u64(&st.picks);
    st.last_pick
        .store(now_millis(), std::sync::atomic::Ordering::Relaxed);
    let gs = state.group(&c.gid);
    saturating_inc(&gs.inflight);
    // 节流登记必须在**发请求之前**：流式请求可能跑几十秒，
    // 等 report_ok 回来再登记，这个窗口里同一号已经被别的请求复用了。
    if c.pace {
        pace::note_pick(&c.gid, &c.name, now_millis());
    }
    // 共享池：整组共用一个上游资源池，换号/换 IP 都不能扩容（实测 16 号并发
    // 1/16 命中、换 6 个出口 IP 0/8）。唯一有效的办法是把发车错开——
    // 每笔请求只排一次队，拿到自己那一格再打。
    let gate_wait_ms = if c.pool_shared {
        pace::reserve(&c.gid, now_millis())
    } else {
        0
    };
    if !ctx.sticky_key.is_empty() {
        // §4.238 落表：带上 gid 与真实模型，供下一次同会话请求落回同一账号。
        crate::affinity::global().put(
            &ctx.sticky_key,
            crate::affinity::Stick::new(&c.gid, &c.name, &c.real_model, now_millis()),
        );
    }
    Pick {
        gid: c.gid.clone(),
        acct_idx: c.idx,
        acct_name: c.name.clone(),
        real_model: c.real_model.clone(),
        soft: c.soft,
        pace: c.pace,
        pool_shared: c.pool_shared,
        gate_wait_ms,
        primary: c.primary,
        is_main: c.is_main,
        pin_group: c.pin_group,
    }
}

/// 释放一次占用（无论成功失败都要调，否则 inflight 永远涨）。
pub fn release(state: &State, gid: &str, acct_name: &str) {
    // v0.2.504：用饱和自减，防止重复 release（Drop 守卫 + 显式释放叠加等）把
    // AtomicU32 从 0 回绕成 4_294_967_295，进而永久触发组级/账号级硬并发闸。
    let st = state.acct(gid, acct_name);
    saturating_dec(&st.inflight);
    saturating_dec(&state.group(gid).inflight);
}

fn saturating_inc(c: &std::sync::atomic::AtomicU32) {
    let _ = c.try_update(
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
        |v| Some(v.saturating_add(1)),
    );
}

/// v0.2.509：u64 原子计数饱和自增（`picks` 长期运行 / 极端注入不因回绕归零）。
fn saturating_inc_u64(c: &std::sync::atomic::AtomicU64) {
    let _ = c.try_update(
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
        |v| Some(v.saturating_add(1)),
    );
}

fn saturating_dec(c: &std::sync::atomic::AtomicU32) {
    let _ = c.try_update(
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
        |v| Some(v.saturating_sub(1)),
    );
}

/// v0.2.662：是否把 (组, 模型) 整体标记 gm_dead。
/// 对齐 8787：仅明确 `ErrKind::Model`（两账号明确 model-unavailable）才升级为
/// 组×模型熔断；单账号 401/Auth、Upstream/NoBalance 等隔离/摘除不得把整组×模型拉黑。
fn v662_should_mark_gm_dead(kind: gw_core::ErrKind, _quarantined: bool) -> bool {
    matches!(kind, gw_core::ErrKind::Model)
}

/// v0.2.677：429 文案是否为池级（整组共享资源池被打穿），对齐 8787：
/// 实例级 = `instance`（排除含 `resource pool` 的文案）或 `EndpointTPMExceeded` /
/// `EndpointRPMExceeded` / `rpm exhausted` / `rps exhausted`；其余带文案的 429 视为池级。
/// 无文案时按账号实例级处理，避免一条不明 429 把整组闸门抬起来。
fn v677_pool_level_429(err_msg: Option<&str>) -> bool {
    let Some(msg) = err_msg else {
        return false;
    };
    if msg.trim().is_empty() {
        return false;
    }
    let l = msg.to_ascii_lowercase();
    let instance_level = (l.contains("instance") && !l.contains("resource pool"))
        || l.contains("endpointtpmexceeded")
        || l.contains("endpointrpmexceeded")
        || l.contains("rpm exhausted")
        || l.contains("rps exhausted");
    !instance_level
}

/// 记录一次失败并施加冷却。
pub fn report_fail(state: &State, ctx: &mut PickCtx, pick: &Pick, kind: gw_core::ErrKind) {
    report_fail_msg(state, ctx, pick, kind, None);
}

/// v0.2.677：带上游错误文案的失败上报；429 时用于区分实例级与共享池池级，
/// 只有池级 429 才抬组闸门。旧调用方仍走 `report_fail`（默认实例级）。
pub fn report_fail_msg(
    state: &State,
    ctx: &mut PickCtx,
    pick: &Pick,
    kind: gw_core::ErrKind,
    err_msg: Option<&str>,
) {
    let st = state.acct(&pick.gid, &pick.acct_name);
    st.record_fail();
    let quarantined = st.apply_penalty(kind);
    if matches!(kind, gw_core::ErrKind::Model) {
        st.mark_model_bad(&ctx.model);
    }
    if matches!(kind, gw_core::ErrKind::Rate) {
        state.group(&pick.gid).note_rate();
        // v0.2.679：对齐 8787 冷却 2s 的准确口径：`_paced`（pace_acct）、
        // `_is_main`（入口组或显式 main=true）、锁组 pin_group 三类才固定 2 秒；
        // 普通 tier=fast 非入口组不再被误算作主力，仍走 15s 递增（封顶 300s）。
        if pick.pace || pick.is_main || pick.pin_group {
            st.cap_rate_cooldown_ms(ttl::RATE_COOL_SHORT.saturating_mul(1000));
        }
        // 节流状态与冷却语义分开记：429 之后这个号的问题不是"坏了"，
        // 而是"这一分钟的桶被打穿了"，需要 15~30 秒才回血。
        // 共享池：仅池级 429 才抬整组闸门；单账号实例级 429 只冷却该账号（2s），
        // 不再让整个商汤组跟着冷却/排队。
        let pool_level = pick.pool_shared && v677_pool_level_429(err_msg);
        let now = crate::state::now_ms();
        if pick.pace {
            pace::note_rate(&pick.gid, &pick.acct_name, now, pool_level);
        } else if pool_level {
            pace::gate_rate(&pick.gid, now);
        }
    }
    let gs = state.group(&pick.gid);
    // v0.2.506：饱和自增，极端计数下 u64 不回绕。
    let _ = gs.fail.try_update(
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
        |v| Some(v.saturating_add(1)),
    );
    // 组 × 模型熔断：账号被隔离（连续失败 5/8 次）或明确"没有该模型"时，
    // 把这个 (组, 模型) 组合整体摘掉一段时间，避免其余账号继续逐个撞墙。
    // 成功路径 report_ok 里的 clear_gm_dead 负责提前解除。
    // v0.2.662：401/Auth 只隔离账号本身，不升级为组×模型 2h 熔断。
    if v662_should_mark_gm_dead(kind, quarantined) {
        let ttl = if matches!(kind, gw_core::ErrKind::Model) {
            ttl::MODEL_BAD
        } else {
            ttl::QUARANTINE_MID
        };
        gs.mark_gm_dead(&ctx.model, ttl);
    }
    ctx.note_fail(&pick.gid, pick.acct_idx);
}

/// 记录一次成功。成功后清掉组×模型熔断，让该模型重新进池。
pub fn report_ok(state: &State, ctx: &PickCtx, pick: &Pick, ms: u64) {
    let st = state.acct(&pick.gid, &pick.acct_name);
    st.record_ok_ms(ms);
    let gs = state.group(&pick.gid);
    // v0.2.506：饱和自增，极端计数下 u64 不回绕。
    let _ = gs.ok.try_update(
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
        |v| Some(v.saturating_add(1)),
    );
    gs.clear_gm_dead(&ctx.model);
    if pick.pace {
        pace::note_ok(&pick.gid, &pick.acct_name, crate::state::now_ms());
    }
    if pick.pool_shared {
        // 共享池成功（对齐 8787 z129_pool_feedback ok 档）：清零连续 429 计数，
        // 把本次耗时记为 RTT 样本（槽宽自适应），并把闸门至少再哑 40ms。
        pace::gate_ok_ms(&pick.gid, crate::state::now_ms(), ms);
    }
    state.record_route(&ctx.model, &pick.gid, true);
}

/// 打分组级拥塞：这里额外暴露"这个组现在还要不要排队/要不要等回血"。
pub fn group_gate_wait(gid: &str) -> u64 {
    pace::gate_wait(gid, crate::state::now_ms())
}

/// 当前还有多少毫秒才能再对某个账号发车（0 = 立即可发）。
pub fn acct_pace_wait(gid: &str, acct: &str) -> u64 {
    pace::acct_wait(gid, acct, crate::state::now_ms())
}

/// 统计一个组当前的可用账号数（面板用）。
pub fn alive_accounts(snap: &Snapshot, state: &State, gid: &str, model: &str) -> usize {
    let Some(g) = snap.group(gid) else { return 0 };
    let wildcard_on = snap.cfg.wildcard_fallback.unwrap_or(true);
    let now = now_millis();
    let mkey = model_key(model);
    g.enabled_accounts()
        .filter(|(idx, acct)| {
            if g.match_model(model, *idx, wildcard_on).is_none() {
                return false;
            }
            match state.acct_existing(gid, &acct.name) {
                Some(st) => !st.is_hard_cooled(now) && !st.model_blocked(&mkey, now),
                None => true,
            }
        })
        .count()
}

/// 统计一个组当前的可用账号数（面板用，**不指定模型**的快路径）。
///
/// 与 `alive_accounts(.., "")` 语义等价，但完全跳过 `match_model` 的多级正则匹配，
/// 只做「硬冷却 / 模型黑名单」两项判断。面板每 4 秒对 1.6 万组各算一次时，
/// 这是 `stats_body` 最大的一块 CPU 开销来源。
pub fn alive_count_fast(snap: &Snapshot, state: &State, gid: &str) -> usize {
    let Some(g) = snap.group(gid) else { return 0 };
    let now = now_millis();
    g.enabled_accounts()
        .filter(|(_, acct)| match state.acct_existing(gid, &acct.name) {
            Some(st) => !st.is_hard_cooled(now),
            None => true,
        })
        .count()
}

/// `/api/routing/explain` 的单条打分解释。
///
/// 只读：不写 `inflight`/`picks`/粘滞，不改变任何调度状态，可以随便点。
/// 一次性算出**每个组**的存活账号数（结果按 `snap.groups` 下标对齐）。
///
/// 与逐组调用 `alive_count_fast` 语义完全一致（硬冷却即不算存活，无状态记录视为存活），
/// 但对全局账号表**只加一次锁**、且不为每次查询拼 `gid\u{1}name` 字符串：
/// 先把「已硬冷却」的 `(gid, name)` 收成两级索引（键借用原字符串，零分配），
/// 再扫一遍组的启用账号表查这个集合。
///
/// 控制台每 5 秒会打 `/api/stats?lite=1`，`/api/groups` 与 `/api/models` 也都要
/// 这个数；旧写法对 1.6 万组 × 26 账号 = 40 万次 `acct_existing`（每次拼 key + 抢锁），
/// 是全站 CPU 尖峰最大的来源。
pub fn alive_counts_bulk(snap: &Snapshot, state: &State) -> Vec<usize> {
    let now = now_millis();
    // 只在读账号表这段时间持锁，且只复制「已硬冷却」的组名/账号名——
    // 冷却中的账号通常只占极小比例，不会成为分配热点；随后立刻放锁，
    // 避免转发主路径被统计查询长时间阻塞。
    let mut cooled: std::collections::HashMap<String, std::collections::HashSet<String>> =
        std::collections::HashMap::new();
    {
        let guard = state.accounts.lock();
        for (k, st) in guard.iter() {
            if !st.is_hard_cooled(now) {
                continue;
            }
            if let Some((gid, name)) = k.split_once('\u{1}') {
                cooled
                    .entry(gid.to_string())
                    .or_default()
                    .insert(name.to_string());
            }
        }
    }
    let mut out = Vec::with_capacity(snap.groups.len());
    for g in &snap.groups {
        let cold = cooled.get(g.id.as_str());
        let mut alive = 0usize;
        for (_, a) in g.enabled_accounts() {
            if cold.is_none_or(|c| !c.contains(a.name.as_str())) {
                alive += 1;
            }
        }
        out.push(alive);
    }
    out
}

#[derive(Debug, Clone, Default)]
pub struct ExplainRow {
    pub gid: String,
    pub acct: String,
    pub real_model: String,
    pub score: f64,
    pub primary: bool,
    pub soft: bool,
    pub declares: bool,
    pub caps_ok: bool,
    /// v0.2.666：是否当日免费模型
    pub free_today: bool,
    /// v0.2.666：免费来源 `suffix` / `inventory_today` / `upstream` / `none`
    pub free_source: &'static str,
    /// 各因子乘数，按相乘顺序排列，便于前端展开"为什么是它"
    pub factors: Vec<(&'static str, f64)>,
    /// 人话说明（命中/排除原因）
    pub notes: Vec<String>,
}

/// 解释一次选号：复用 `pick` 的评分公式，但不占用账号，只回前 `limit` 名。
///
/// 组顺序取"实测 ok → 声明该模型 → 主力 → 入口"，与 `pick` 的前半段一致；
/// 之后的排序/收窄由调用方自己看 `score`，因为那是"最后一次决定"，不适合解释。
pub fn explain(
    snap: &Snapshot,
    state: &State,
    ctx: &mut PickCtx,
    limit: usize,
) -> Vec<ExplainRow> {
    let now = now_millis();
    let wildcard_on = snap.cfg.wildcard_fallback.unwrap_or(true);

    let mut order: Vec<usize> = Vec::new();
    let push = |i: usize, order: &mut Vec<usize>| {
        if !order.contains(&i) {
            order.push(i);
        }
    };
    // v0.2.662：与 pick 的 restrict_gid 口径一致，只解释被限制的那一组。
    if let Some(restrict) = ctx.restrict_gid.as_ref() {
        if let Some(g) = snap.group(restrict) {
            if let Some(i) = snap.path_index.get(&g.id) {
                order.push(*i);
            }
        }
    } else {
        if let Some(caps) = ctx.caps.as_ref() {
            for gid in &caps.ok_sorted {
                if let Some(i) = snap.path_index.get(gid) {
                    push(*i, &mut order);
                }
            }
        }
        for i in snap.candidate_groups(&ctx.model) {
            push(i, &mut order);
        }
        for i in &snap.primary_order {
            push(*i, &mut order);
        }
        if let Some(e) = snap.entry_gid {
            push(e, &mut order);
        }
    }

    let mut rows: Vec<ExplainRow> = Vec::new();
    for gi in order {
        let Some(g) = snap.group_by_idx(gi) else {
            continue;
        };
        if !g.enabled {
            continue;
        }
        let gs = state.group(&g.id);
        // v0.2.662：explain 与 pick 同步，入口/主力组不因 gm_dead 消失。
        let explicit_main = g
            .cfg
            .extra
            .get("main")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let protected_group =
            snap.is_primary(gi) || Some(gi) == snap.entry_gid || explicit_main;
        if v662_should_skip_gm_dead(protected_group, gs.is_gm_dead(&ctx.mkey)) {
            continue;
        }
        let primary_group = protected_group;
        let inv_hit = g.inv_map(&ctx.model).is_some();
        let (acct_cap, group_cap) = pace::inflight_caps(&g.cfg.extra);
        for (idx, acct) in g.enabled_accounts() {
            if ctx.tried.contains(&(g.id.clone(), idx)) {
                continue;
            }
            let Some(real) = g.match_model(&ctx.model, idx, wildcard_on) else {
                continue;
            };
            // v0.2.662：explain 与 pick 同步跨组同名模型门禁（入口组保留改写）。
            let is_entry_group = Some(gi) == snap.entry_gid;
            let spill_same_only = g
                .cfg
                .extra
                .get("spill_same_model_only")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true);
            if !v662_spill_model_allowed(
                is_entry_group,
                spill_same_only,
                &real,
                &ctx.model,
            ) {
                continue;
            }
            let declares = inv_hit
                || g.match_model(&ctx.model, idx, false)
                    .is_some_and(|_| !g.models.known_keys.is_empty());
            let st = state.acct_existing(&g.id, &acct.name);
            let mut notes: Vec<String> = Vec::new();
            let mut soft = false;
            // 账号级节流：这个号是好的，只是刚发过车。选号时会被跳过，
            // 面板必须给出同样解释，否则用户会以为"这个号不见了"。
            let pace_on = ctx.pace_acct && pace::flag(&g.cfg.extra, "pace_acct");
            if pace_on {
                let w = pace::acct_wait(&g.id, &acct.name, now);
                if w > 0 {
                    notes.push(format!(
                        "账号级节流中，还需 ~{:.1}s 才可发车（不换号，原地等更快）",
                        w as f64 / 1000.0
                    ));
                }
            }
            if let Some(st) = st.as_ref() {
                if st.is_hard_cooled(now) {
                    let hard_until = st.cool_until.load(std::sync::atomic::Ordering::Relaxed);
                    // v0.2.679：explain 与 pick 同步，pin_group 锁组也享受垫底接棒说明。
                    let pin_group_x = pace::flag(&g.cfg.extra, "pin_group");
                    if (primary_group || pin_group_x)
                        && hard_until.saturating_sub(now) <= ttl::FUNNEL_SOFT * 1000
                    {
                        soft = true;
                        notes.push("硬冷却未冷透，主力垫底接棒".into());
                    } else {
                        continue;
                    }
                }
                if st.model_blocked(&ctx.mkey, now) {
                    continue;
                }
                if st.is_rate_cooled(now) {
                    soft = true;
                    notes.push("刚被限速，排到队尾".into());
                }
            }
            let st_ref = st.as_ref();
            let inflight = st_ref
                .map(|s| s.inflight.load(std::sync::atomic::Ordering::Relaxed))
                .unwrap_or(0);
            let health = st_ref.map(|s| s.health_factor()).unwrap_or(0.75);
            let spd = st_ref.map(|s| s.speed_factor()).unwrap_or(1.0);

            let weight = bounded_factor(g.cfg.weight.unwrap_or(1.0), 1.0);
            let speed = bounded_factor(g.cfg.speed.unwrap_or(1.0), 1.0);
            let cap = weight * speed;
            // 账号级拥塞 × 组级拥塞。
            // 只按账号算会出现"账号看着空闲、站点其实已经被打满"的情况：
            // 同一站点有 12 个账号、同时在飞 30 个请求，每个账号 inflight 都很低，
            // 于是选择器继续往这一站堆量，最后一个 429 把整站账号一起带走。
            // 这里按站点总 inflight 再做一次整体降权（6 路为半衰点），
            // 站点越挤越倾向换别家。
            let g_inflight = gs
                .inflight
                .load(std::sync::atomic::Ordering::Relaxed) as f64;
            let cong = v577_congestion_factor(inflight as f64, g_inflight);
            let tier_f = if g.cfg.is_primary_tier() { 1.0 } else { 0.4 };
            let entry_f = if Some(gi) == snap.entry_gid { 2.0 } else { 1.0 };
            let mut factors: Vec<(&'static str, f64)> = vec![
                ("cap", cap),
                ("cong", cong),
                ("health", health),
                ("spd", spd),
                ("tier", tier_f),
                ("entry", entry_f),
            ];
            let mut score = cap * cong * health * spd * tier_f * entry_f;
            let fails = ctx
                .acc_fails
                .get(&(g.id.clone(), idx))
                .copied()
                .unwrap_or(0) as f64;
            if fails > 0.0 {
                let d = v577_fail_divisor(fails);
                score /= d;
                factors.push(("fails", 1.0 / d));
                notes.push(format!("本次请求内已失败 {fails} 次"));
            }
            let mut caps_ok = false;
            if let Some(caps) = ctx.caps.as_ref() {
                if let Some(k) = caps.kind(&g.id) {
                    let p = k.penalty();
                    score *= p;
                    caps_ok = k.is_ok();
                    factors.push(("caps", p));
                    if caps_ok {
                        score *= 1.6;
                        factors.push(("caps_ok", 1.6));
                    }
                }
            }
            if soft {
                score *= 0.02;
                factors.push(("soft", 0.02));
            }
            // v0.2.666：与 pick 同步的当日免费判定。
            let free_source =
                crate::registry::free_source_of(&real, &snap.free_today, g.has_free_models);
            let free_today = free_source != "none";
            if ctx.free_first && free_today {
                score *= 3.0;
                factors.push(("free", 3.0));
                let why = match free_source {
                    "suffix" => "模型名自带免费标记",
                    "inventory_today" => "当日库存清单标记为免费",
                    _ => "该组声明了免费模型",
                };
                notes.push(format!("{why}，同模型优先白嫖"));
            }
            if pace_on {
                let gw = pace::gate_wait(&g.id, now);
                if gw > 0 {
                    notes.push(format!(
                        "共享池发车槽，还需 ~{:.0}ms 才轮到本笔",
                        gw
                    ));
                }
                if group_cap > 0 {
                    let live = gs.inflight.load(std::sync::atomic::Ordering::Relaxed);
                    if live >= group_cap {
                        notes.push(format!("组级硬并发闸已满（{live}/{group_cap}）"));
                    }
                }
            }
            if acct_cap > 0 && inflight >= acct_cap {
                notes.push(format!("账号级硬并发闸已满（{inflight}/{acct_cap}）"));
            }
            if declares {
                notes.push("站方清单声明支持该模型".into());
            }
            {
                let g_in = gs
                    .inflight
                    .load(std::sync::atomic::Ordering::Relaxed);
                if g_in > 0 {
                    notes.push(format!(
                        "该站点当前在飞 {g_in} 路，站点级拥塞系数 {:.2}",
                        1.0 / (1.0 + g_in as f64 / 6.0)
                    ));
                }
            }
            rows.push(ExplainRow {
                gid: g.id.clone(),
                acct: acct.name.clone(),
                real_model: real,
                score,
                primary: primary_group,
                soft,
                declares,
                caps_ok,
                free_today,
                free_source,
                factors,
                notes,
            });
        }
        // v0.2.513：limit 极大（如 usize::MAX）时 `limit * 8` 会溢出 panic，改为饱和乘。
        // v0.2.660：提前收工判定改走纯函数 v660_rows_reach_cap（逐位一致）。
        if v660_rows_reach_cap(rows.len(), limit) {
            break;
        }
    }
    // v0.2.513：总分降序；非有限分数按最低处理（避免 `partial_cmp` 返回 None 导致
    // 排序不确定），同分按 (gid, acct, real_model) 升序固定次序，保证解释结果可复现。
    rows.sort_by(|a, b| {
        let sa = v597_picker_sort_score(a.score);
        let sb = v597_picker_sort_score(b.score);
        // v0.2.666：free_first 时当日免费为第一排序键（与 pick 同口径）。
        // v0.2.672：与 pick 同步，soft 候选排在健康候选之后再比较免费标记。
        let free_ord = if ctx.free_first {
            a.soft
                .cmp(&b.soft)
                .then_with(|| b.free_today.cmp(&a.free_today))
        } else {
            std::cmp::Ordering::Equal
        };
        free_ord
            .then_with(|| sb.total_cmp(&sa))
            .then_with(|| a.gid.cmp(&b.gid))
            .then_with(|| a.acct.cmp(&b.acct))
            .then_with(|| a.real_model.cmp(&b.real_model))
    });
    rows.truncate(limit);
    rows
}

/// v0.2.660：`explain` 每轮「已凑够 8×limit 行就提前收工」的判定抽成纯函数
/// （原内联 `rows.len() >= limit.saturating_mul(8)`，len 为 usize、比较在 usize 域）。
///
/// 与旧内联式全 (usize, usize) 域逐位一致：
/// - 饱和乘：`limit.saturating_mul(8)`，`limit <= usize::MAX / 8` 时精确为 `8*limit`，
///   更大（含 `usize::MAX`）封顶 `usize::MAX` 不回绕；
/// - `rows_len >= cap` → `true`（`limit == 0` 时 cap 为 0，任何 len 含 0 都 true）；
/// - 否则 `false`。
/// 纯比较与饱和乘，无溢出 panic。
pub fn v660_rows_reach_cap(rows_len: usize, limit: usize) -> bool {
    rows_len >= limit.saturating_mul(8)
}

/// 合并同模型多写法：把声明了同一归一 key 的组归并（供 /v1/models 友好输出）。
pub fn canonical_of(snap: &Snapshot, model: &str) -> String {
    let k = model_key(model);
    if k.is_empty() {
        return model.to_string();
    }
    for g in &snap.groups {
        if !g.enabled {
            continue;
        }
        if g.models.known_keys.contains(&k) {
            if let Some(name) = g
                .models
                .model_names
                .iter()
                .find(|m| model_key(m) == k && !gw_core::model::is_pseudo_model(m))
            {
                return name.clone();
            }
        }
    }
    model.to_string()
}

/// 供后台探测使用的组列表（启用且有账号）。
pub fn active_groups(snap: &Snapshot) -> Vec<Arc<GroupView>> {
    snap.groups
        .iter()
        .filter(|g| g.enabled && g.n_enabled_accounts() > 0)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// 每个用例必须用互不相同的临时目录；`affinity::global()` 是**进程级单表**，
    /// 所以粘滞键也各自加前缀，避免用例之间互相串味。
    static DIR_SEQ: AtomicU32 = AtomicU32::new(0);

    /// 最小可路由配置：一个入口主力组（`tier=fast`，同时也是 `entry_gid`）+ 一个慢站。
    /// 用 `sensenova` 当键名是为了让 `entry_gid` 可预测（`build_snapshot` 优先认它）。
    const CFG: &str = r#"{
      "wildcard_fallback": false,
      "groups": {
        "sensenova": {
          "path": "/sen",
          "tier": "fast",
          "base_url": "http://127.0.0.1:1",
          "accounts": [
            {"name": "a1", "key": "k1", "models": ["m1"]},
            {"name": "a2", "key": "k2", "models": ["m1"]}
          ]
        },
        "zz_slow": {
          "path": "/zz",
          "tier": "slow",
          "base_url": "http://127.0.0.1:1",
          "accounts": [
            {"name": "b1", "key": "k3", "models": ["m1", "m2"]}
          ]
        }
      }
    }"#;

    fn snapshot_for(tag: &str) -> (std::path::PathBuf, Snapshot) {
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "gw_picker_4238_{}_{}_{tag}",
            std::process::id(),
            DIR_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let path = dir.join("gateway_config.json");
        std::fs::write(&path, CFG).expect("写测试配置");
        let snap = Snapshot::load(&path).expect("快照应可加载");
        (dir, snap)
    }

    fn preseed(key: &str, gid: &str, who: &str, model: &str) {
        crate::affinity::global().put(
            key,
            crate::affinity::Stick::new(gid, who, model, crate::state::now_ms()),
        );
    }

    /// 亲和 `session`：主力组还有活号时，粘滞依然胜出（这是与旧行为的唯一分界点）。
    #[test]
    fn session_mode_keeps_stick_even_when_primary_is_live() {
        let (dir, snap) = snapshot_for("session");
        let state = State::new();
        let key = "t238|session|primary-live";
        preseed(key, "zz_slow", "b1", "m1");
        let mut ctx = PickCtx::new("m1", key);
        ctx.affinity_session = true;
        let picked = pick(&snap, &state, &mut ctx)
            .expect("应能选号")
            .expect("应有候选");
        assert_eq!(picked.gid, "zz_slow");
        assert_eq!(picked.acct_name, "b1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 亲和 `off`（默认）：完全保持旧行为 —— 主力有活号就丢弃粘滞回主力。
    /// 这条是回归保护：默认配置升级后选号结果不许变。
    #[test]
    fn off_mode_drops_stick_when_primary_is_live() {
        let (dir, snap) = snapshot_for("off");
        let state = State::new();
        let key = "t238|off|primary-live";
        preseed(key, "zz_slow", "b1", "m1");
        let mut ctx = PickCtx::new("m1", key);
        assert!(!ctx.affinity_session, "默认必须是 off");
        let picked = pick(&snap, &state, &mut ctx)
            .expect("应能选号")
            .expect("应有候选");
        assert_eq!(picked.gid, "sensenova", "off 模式应回主力组");
        assert_ne!(picked.acct_name, "b1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `off` 但主力没有活号时仍然吃粘滞（旧行为本来就允许），跨组也认。
    #[test]
    fn off_mode_still_honours_stick_without_primary_candidates() {
        let (dir, snap) = snapshot_for("off-noprimary");
        let state = State::new();
        // m2 只有慢站声明 → 主力组一个候选都没有 → primary_live == false
        let key = "t238|off|no-primary";
        preseed(key, "zz_slow", "b1", "m2");
        let mut ctx = PickCtx::new("m2", key);
        let picked = pick(&snap, &state, &mut ctx)
            .expect("应能选号")
            .expect("应有候选");
        assert_eq!(picked.gid, "zz_slow");
        assert_eq!(picked.acct_name, "b1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 严格模式的 fork 回找：上层通过 `affinity_hint` 下发账号名，优先于通用表。
    #[test]
    fn affinity_hint_wins_over_primary_group() {
        let (dir, snap) = snapshot_for("hint");
        let state = State::new();
        let mut ctx = PickCtx::new("m1", "t238|strict|fork");
        ctx.affinity_session = true;
        ctx.affinity_hint = Some(crate::affinity::Stick::new(
            "zz_slow",
            "b1",
            "m1",
            crate::state::now_ms(),
        ));
        let picked = pick(&snap, &state, &mut ctx)
            .expect("应能选号")
            .expect("应有候选");
        assert_eq!(picked.gid, "zz_slow");
        assert_eq!(picked.acct_name, "b1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// hint 指向的账号已被摘除/不在候选里时必须安全退让，不能选空。
    #[test]
    fn stale_affinity_hint_falls_back_to_normal_pick() {
        let (dir, snap) = snapshot_for("stale-hint");
        let state = State::new();
        let mut ctx = PickCtx::new("m1", "t238|strict|stale");
        ctx.affinity_session = true;
        ctx.affinity_hint = Some(crate::affinity::Stick::new(
            "zz_slow",
            "no-such-account",
            "m1",
            crate::state::now_ms(),
        ));
        let picked = pick(&snap, &state, &mut ctx)
            .expect("应能选号")
            .expect("应有候选");
        assert_eq!(picked.gid, "sensenova");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `take()` 必须把选中结果写回全局表，下一次同会话请求才能落回同一个号。
    #[test]
    fn take_writes_stick_back_to_global_table() {
        let (dir, snap) = snapshot_for("put");
        let state = State::new();
        let key = "t238|session|put-back";
        assert!(
            crate::affinity::global()
                .get(key, crate::state::now_ms())
                .is_none(),
            "测试起点必须没有粘滞记录"
        );
        let mut ctx = PickCtx::new("m1", key);
        ctx.affinity_session = true;
        let picked = pick(&snap, &state, &mut ctx)
            .expect("应能选号")
            .expect("应有候选");
        let st = crate::affinity::global()
            .get(key, crate::state::now_ms())
            .expect("选号后应落表");
        assert_eq!(st.who, picked.acct_name);
        assert_eq!(st.gid, picked.gid);
        assert_eq!(st.model, "m1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 空粘滞键（亲和 off 且客户端没带 `prompt_cache_key`）时绝不能落表，
    /// 否则所有匿名请求会被塞进同一条键、互相踩。
    #[test]
    fn empty_sticky_key_writes_nothing() {
        let (dir, snap) = snapshot_for("empty-key");
        let state = State::new();
        let mut ctx = PickCtx::new("m1", "");
        let picked = pick(&snap, &state, &mut ctx)
            .expect("应能选号")
            .expect("应有候选");
        assert_eq!(picked.gid, "sensenova");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn same_model_name_matches_case_version_and_rejects_other_family() {
        assert!(same_model_name("m1", "m1"));
        assert!(same_model_name("DeepSeek-Flash", "deepseek-flash"));
        assert!(same_model_name("deepseek-flash-20260101", "deepseek-flash"));
        assert!(!same_model_name("m1", "m2"));
        assert!(!same_model_name("deepseek-flash", "qwen-72b"));
        assert!(!same_model_name("", ""));
    }

    // ---- v0.2.558：same_model_name 先剥首尾空白；纯空白等价空串 ----
    #[test]
    fn v558_same_model_name_trims_surrounding_whitespace() {
        assert!(same_model_name("  m1  ", "\tm1\n"));
        assert!(same_model_name(" DeepSeek-Flash ", "deepseek-flash"));
        assert!(same_model_name("deepseek-flash-20260101 ", " deepseek-flash"));
        assert!(!same_model_name("   ", "m1"));
        assert!(!same_model_name("m1", "   "));
        assert!(!same_model_name(" ", " "));
        // 无空白常规输入逐字节不变。
        assert!(same_model_name("DeepSeek-Flash", "deepseek-flash"));
        assert!(!same_model_name("deepseek-flash", "qwen-72b"));
    }

    #[test]
    fn entry_set_includes_main_groups_and_stick_returns_to_primary() {
        // 入口 sensenova(a1/a2) + 另一主力组 hms_100milionseek(c1, tier=fast) + 慢站 zz_slow(b1)。
        // a1/a2 都处于限速冷却(soft) 时，主力集 hms 仍有活号 → 不能溢出到 zz_slow，也不能粘滞到慢站。
        const CFG3: &str = r#"{
          "wildcard_fallback": false,
          "groups": {
            "sensenova": {
              "path": "/sen", "tier": "fast", "base_url": "http://127.0.0.1:1",
              "accounts": [
                {"name": "a1", "key": "k1", "models": ["m1"]},
                {"name": "a2", "key": "k2", "models": ["m1"]}
              ]
            },
            "hms_100milionseek": {
              "path": "/hms", "tier": "fast", "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "c1", "key": "k3", "models": ["m1"]}]
            },
            "zz_slow": {
              "path": "/zz", "tier": "slow", "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "b1", "key": "k4", "models": ["m1"]}]
            }
          }
        }"#;
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "gw_picker_496_{}_{}_entryset",
            std::process::id(),
            DIR_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let path = dir.join("gateway_config.json");
        std::fs::write(&path, CFG3).expect("写测试配置");
        let snap = Snapshot::load(&path).expect("快照应可加载");
        let state = State::new();
        let key = "t496|entryset|stick-slow";
        preseed(key, "zz_slow", "b1", "m1");
        let mut ctx = PickCtx::new("m1", key);
        let p = pick(&snap, &state, &mut ctx).expect("选号").expect("有候选");
        assert_eq!(p.gid, "sensenova", "主力有活号时粘滞到慢站必须被丢弃");
        // 让入口两个号都进入限速冷却（只标记 rate_until，不算软冷却以外的硬冷却）。
        let now = now_millis();
        for who in ["a1", "a2"] {
            let st = state.acct("sensenova", who);
            st.rate_until
                .store(now + ttl::RATE_COOL * 1000, std::sync::atomic::Ordering::Relaxed);
        }
        let mut ctx2 = PickCtx::new("m1", key);
        let p2 = pick(&snap, &state, &mut ctx2).expect("选号").expect("有候选");
        assert_eq!(p2.gid, "hms_100milionseek", "入口冷却后应在主力集内换站，而不是溢出慢站");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn short_cooldown_returns_wait_ms_for_retry() {
        let (dir, snap) = snapshot_for("coolwait");
        let state = State::new();
        let now = now_millis();
        for who in ["a1", "a2"] {
            let st = state.acct("sensenova", who);
            // 12 秒 > FUNNEL_SOFT(10s) 垫底窗口，全部硬冷却排除；又 ≤15 秒属于"值得原地等"的短冷却。
            st.cool_until.store(now + 12_000, std::sync::atomic::Ordering::Relaxed);
        }
        // 只允许入口组（restrict_gid），形成"全池只剩短冷却"。
        let mut ctx = PickCtx::new("m1", "t496|coolwait");
        ctx.restrict_gid = Some("sensenova".to_string());
        let err = pick(&snap, &state, &mut ctx).expect_err("应返回等待而不是 Ok");
        assert!(err.retry_later, "短冷却应可稍后重试");
        assert!(
            err.wait_ms > 8_000 && err.wait_ms <= 12_000,
            "短冷却 wait_ms 应在剩余冷却范围内: {}",
            err.wait_ms
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn release_decrements_inflight_and_saturates_at_zero() {
        let (dir, snap) = snapshot_for("release-sat");
        let state = State::new();
        let mut ctx = PickCtx::new("m1", "t504|release-sat");
        let picked = pick(&snap, &state, &mut ctx)
            .expect("应能选号")
            .expect("应有候选");
        let acct = state.acct(&picked.gid, &picked.acct_name);
        let grp = state.group(&picked.gid);
        assert_eq!(acct.inflight.load(Ordering::Relaxed), 1);
        assert_eq!(grp.inflight.load(Ordering::Relaxed), 1);
        release(&state, &picked.gid, &picked.acct_name);
        assert_eq!(acct.inflight.load(Ordering::Relaxed), 0);
        assert_eq!(grp.inflight.load(Ordering::Relaxed), 0);
        // 重复 release（Drop 守卫叠加等）：饱和在 0，绝不回绕成 u32::MAX。
        release(&state, &picked.gid, &picked.acct_name);
        release(&state, &picked.gid, &picked.acct_name);
        assert_eq!(acct.inflight.load(Ordering::Relaxed), 0, "账号 inflight 不得下溢");
        assert_eq!(grp.inflight.load(Ordering::Relaxed), 0, "组 inflight 不得下溢");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.505：饱和自增与确定性 tie-break ----------

    #[test]
    fn take_saturates_inflight_and_tie_break_is_deterministic() {
        let (dir, snap) = snapshot_for("sat-inc");
        let state = State::new();
        // 先把两个候选账号的 inflight 拉到 u32::MAX，选号后必须停在 MAX（不回绕成 0）。
        let a1 = state.acct("sensenova", "a1");
        let a2 = state.acct("sensenova", "a2");
        a1.inflight.store(u32::MAX, Ordering::Relaxed);
        a2.inflight.store(u32::MAX, Ordering::Relaxed);
        state.group("sensenova").inflight.store(u32::MAX, Ordering::Relaxed);
        let mut ctx = PickCtx::new("m1", "t505|sat-inc");
        let picked = pick(&snap, &state, &mut ctx)
            .expect("应能选号")
            .expect("应有候选");
        assert_eq!(picked.gid, "sensenova");
        let st = state.acct(&picked.gid, &picked.acct_name);
        assert_eq!(st.inflight.load(Ordering::Relaxed), u32::MAX, "inflight 饱和不回绕");
        assert_eq!(
            state.group("sensenova").inflight.load(Ordering::Relaxed),
            u32::MAX,
            "组 inflight 饱和不回绕"
        );
        let _ = std::fs::remove_dir_all(&dir);

        // 确定性：同分同 last_pick 的两个账号，多次 pick 的结果必须按 (gid, idx, name) 固定。
        let (dir2, snap2) = snapshot_for("tie");
        let state2 = State::new();
        let mut first: Option<(String, usize, String)> = None;
        for _ in 0..8 {
            // 每次把两个账号恢复到完全同分同 last_pick 的状态，再选号。
            for who in ["a1", "a2"] {
                let s = state2.acct("sensenova", who);
                s.inflight.store(1, Ordering::Relaxed);
                s.last_pick.store(42, Ordering::Relaxed);
            }
            state2.group("sensenova").inflight.store(1, Ordering::Relaxed);
            let mut c = PickCtx::new("m1", "t505|tie");
            c.restrict_gid = Some("sensenova".to_string());
            let p = pick(&snap2, &state2, &mut c).expect("选号").expect("有候选");
            let key = (p.gid, p.acct_idx, p.acct_name);
            if let Some(prev) = &first {
                assert_eq!(prev, &key, "相同状态下重复 pick 结果必须一致");
            } else {
                first = Some(key);
            }
        }
        let chosen = first.unwrap();
        assert_eq!(chosen.2, "a1", "同分同 last_pick 时按 (gid, idx, name) 升序取 a1");
        let _ = std::fs::remove_dir_all(&dir2);
    }

    // ---------- v0.2.506：report_ok / report_fail 组级计数饱和 ----------

    #[test]
    fn report_ok_and_fail_saturate_group_counters() {
        let (dir, snap) = snapshot_for("grp-sat");
        let state = State::new();
        let mut ctx = PickCtx::new("m1", "t506|grp-sat");
        let picked = pick(&snap, &state, &mut ctx)
            .expect("应能选号")
            .expect("应有候选");
        let gs = state.group(&picked.gid);
        gs.ok.store(u64::MAX, Ordering::Relaxed);
        gs.fail.store(u64::MAX, Ordering::Relaxed);
        report_ok(&state, &ctx, &picked, 120);
        assert_eq!(gs.ok.load(Ordering::Relaxed), u64::MAX, "组 ok 饱和不回绕");
        report_fail(&state, &mut ctx, &picked, gw_core::ErrKind::Upstream);
        assert_eq!(gs.fail.load(Ordering::Relaxed), u64::MAX, "组 fail 饱和不回绕");
        assert_eq!(
            state.acct(&picked.gid, &picked.acct_name).fail.load(Ordering::Relaxed),
            1,
            "账号级 fail 仍正常累加"
        );
        release(&state, &picked.gid, &picked.acct_name);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.509：picks / acc_fails 饱和 ----------

    #[test]
    fn take_saturates_picks_and_note_fail_saturates() {
        let (dir, snap) = snapshot_for("picks-sat");
        let state = State::new();
        let a1 = state.acct("sensenova", "a1");
        let a2 = state.acct("sensenova", "a2");
        a1.picks.store(u64::MAX, Ordering::Relaxed);
        a2.picks.store(u64::MAX - 1, Ordering::Relaxed);
        let mut ctx = PickCtx::new("m1", "t509|picks-sat");
        ctx.restrict_gid = Some("sensenova".to_string());
        let picked = pick(&snap, &state, &mut ctx)
            .expect("应能选号")
            .expect("应有候选");
        let st = state.acct(&picked.gid, &picked.acct_name);
        assert_eq!(st.picks.load(Ordering::Relaxed), u64::MAX, "picks 饱和不回绕为 0");
        let _ = std::fs::remove_dir_all(&dir);

        // acc_fails 饱和：u32::MAX 后 note_fail 不回绕成 0。
        let mut c = PickCtx::new("m1", "t509|note-fail-sat");
        c.acc_fails.insert(("sensenova".to_string(), 0), u32::MAX);
        c.note_fail("sensenova", 0);
        assert_eq!(c.acc_fails.get(&("sensenova".to_string(), 0)).copied(), Some(u32::MAX));
        assert!(c.tried.contains(&("sensenova".to_string(), 0)));
        // 未满的新条目从 1 起算（普通路径不受影响）。
        c.note_fail("sensenova", 1);
        assert_eq!(c.acc_fails.get(&("sensenova".to_string(), 1)).copied(), Some(1));
        assert!(c.tried.contains(&("sensenova".to_string(), 1)));
    }

    // ---------- v0.2.513：explain 确定性排序 + 极大 limit 不溢出 ----------

    #[test]
    fn explain_orders_ties_deterministically_and_saturates_limit() {
        let (dir, snap) = snapshot_for("explain-det");
        let state = State::new();
        let mut ctx = PickCtx::new("m1", "t513|explain-det");
        let rows = explain(&snap, &state, &mut ctx, 10);
        // sensenova 的 a1/a2 同分：按 (gid, acct, real_model) 升序，a1 在 a2 前。
        let pair: Vec<(&str, &str)> = rows
            .iter()
            .filter(|r| r.gid == "sensenova")
            .map(|r| (r.gid.as_str(), r.acct.as_str()))
            .collect();
        assert_eq!(pair, vec![("sensenova", "a1"), ("sensenova", "a2")]);
        // 重复调用结果一致（不随 HashMap/非稳定排序漂移）。
        let again = explain(&snap, &state, &mut ctx, 10);
        let ids = |v: &[ExplainRow]| -> Vec<(String, String, String)> {
            v.iter()
                .map(|r| (r.gid.clone(), r.acct.clone(), r.real_model.clone()))
                .collect()
        };
        assert_eq!(ids(&rows), ids(&again));
        // 排序后分数单调不增。
        assert!(rows.windows(2).all(|w| w[0].score >= w[1].score));
        // limit=usize::MAX 不再因 `limit * 8` 溢出 panic，返回全部候选。
        let all = explain(&snap, &state, &mut ctx, usize::MAX);
        assert_eq!(all.len(), 3, "sen a1/a2 + zz_slow b1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn picker_weight_and_speed_are_finite_and_bounded() {
        // v0.2.521: NaN / Inf / out-of-range group weight and speed never poison
        // the score; they fall back to 1.0 and clamp into [0.05, 5.0].
        assert_eq!(bounded_factor(f64::NAN, 1.0), 1.0);
        assert_eq!(bounded_factor(f64::INFINITY, 1.0), 1.0);
        assert_eq!(bounded_factor(f64::NEG_INFINITY, 1.0), 1.0);
        assert_eq!(bounded_factor(100.0, 1.0), 5.0);
        assert_eq!(bounded_factor(-3.0, 1.0), 0.05);
        assert_eq!(bounded_factor(0.6, 1.0), 0.6);
    }

    #[test]
    fn v577_congestion_factor_matches_inline_formula_and_guards_non_finite() {
        // 正常值：与旧内联式 `(1/(1+a)) * (1/(1+g/6))` 逐位一致。
        assert_eq!(v577_congestion_factor(0.0, 0.0), 1.0);
        assert_eq!(v577_congestion_factor(1.0, 0.0), 0.5);
        assert_eq!(v577_congestion_factor(0.0, 6.0), 0.5);
        assert_eq!(v577_congestion_factor(1.0, 6.0), 0.25);
        assert_eq!(
            v577_congestion_factor(3.0, 12.0),
            (1.0 / 4.0) * (1.0 / 3.0)
        );
        assert_eq!(
            v577_congestion_factor(2.0, 3.0),
            (1.0 / 3.0) * (1.0 / (1.0 + 0.5))
        );
        // 极大 u32 计数仍为有限小正数，不溢出、不出 NaN。
        let m = u32::MAX as f64;
        let big = v577_congestion_factor(m, m);
        assert_eq!(big, (1.0 / (1.0 + m)) * (1.0 / (1.0 + m / 6.0)));
        assert!(big.is_finite() && big > 0.0);
        // 非有限与负值一律按 0 处理（返回 1.0 或半衰/单侧值），不产生 NaN/Inf。
        assert_eq!(v577_congestion_factor(f64::NAN, 0.0), 1.0);
        assert_eq!(v577_congestion_factor(0.0, f64::NAN), 1.0);
        assert_eq!(v577_congestion_factor(f64::INFINITY, 0.0), 1.0);
        assert_eq!(v577_congestion_factor(0.0, f64::INFINITY), 1.0);
        assert_eq!(v577_congestion_factor(f64::NEG_INFINITY, 0.0), 1.0);
        assert_eq!(v577_congestion_factor(0.0, f64::NEG_INFINITY), 1.0);
        assert_eq!(v577_congestion_factor(-1.0, 0.0), 1.0);
        assert_eq!(v577_congestion_factor(0.0, -6.0), 1.0);
        assert_eq!(v577_congestion_factor(-2.0, -12.0), 1.0);
    }

    #[test]
    fn v577_fail_divisor_handles_normal_non_finite_and_extreme_fails() {
        // 正常值：1 + 2×失败数，与旧算式一致。
        assert_eq!(v577_fail_divisor(0.0), 1.0);
        assert_eq!(v577_fail_divisor(0.5), 2.0);
        assert_eq!(v577_fail_divisor(1.0), 3.0);
        assert_eq!(v577_fail_divisor(2.0), 5.0);
        assert_eq!(v577_fail_divisor(3.0), 7.0);
        assert_eq!(v577_fail_divisor(u32::MAX as f64), 1.0 + 2.0 * u32::MAX as f64);
        // 非有限与负值按 0 次处理，除子归 1.0。
        assert_eq!(v577_fail_divisor(f64::NAN), 1.0);
        assert_eq!(v577_fail_divisor(f64::INFINITY), 1.0);
        assert_eq!(v577_fail_divisor(f64::NEG_INFINITY), 1.0);
        assert_eq!(v577_fail_divisor(-1.0), 1.0);
        assert_eq!(v577_fail_divisor(-1.0e300), 1.0);
        // 极大有限值乘 2 溢出 +Inf 时封顶 f64::MAX，仍保持有限。
        // 9.0e307 在计算 1.0 + 2×fails 时已超过 f64::MAX；f64::MAX 同理。
        assert_eq!(v577_fail_divisor(f64::MAX), f64::MAX);
        assert_eq!(v577_fail_divisor(9.0e307), f64::MAX);
        assert!(v577_fail_divisor(9.0e307).is_finite());
    }

    // ---------- v0.2.597：排序分数归一抽成纯函数 v597_picker_sort_score ----------
    #[test]
    fn v597_picker_sort_score_matches_inline_and_guards_non_finite() {
        use super::v597_picker_sort_score;
        // 常规有限分数：与旧内联式 if score.is_finite() { score } else { f64::NEG_INFINITY } 逐位一致。
        for s in [0.0_f64, -0.0, 1.5, -2.25, 1.0, 0.05, 12.345, f64::MAX, f64::MIN, f64::MIN_POSITIVE] {
            let old = if s.is_finite() { s } else { f64::NEG_INFINITY };
            assert_eq!(v597_picker_sort_score(s).to_bits(), old.to_bits(), "s={s}");
        }
        // 手算位模式：
        // 0.0 → 0x0000_0000_0000_0000；-0.0 保留符号位 → 0x8000_0000_0000_0000；
        // 1.5 → 0x3FF8_0000_0000_0000；-2.25 → 0xC002_0000_0000_0000；
        // f64::MAX → 0x7FEF_FFFF_FFFF_FFFF；f64::MIN → 0xFFEF_FFFF_FFFF_FFFF。
        assert_eq!(v597_picker_sort_score(0.0).to_bits(), 0x0000_0000_0000_0000);
        assert_eq!(v597_picker_sort_score(-0.0).to_bits(), 0x8000_0000_0000_0000);
        assert_eq!(v597_picker_sort_score(1.5).to_bits(), 0x3FF8_0000_0000_0000);
        assert_eq!(v597_picker_sort_score(-2.25).to_bits(), 0xC002_0000_0000_0000);
        assert_eq!(v597_picker_sort_score(f64::MAX).to_bits(), 0x7FEF_FFFF_FFFF_FFFF);
        assert_eq!(v597_picker_sort_score(f64::MIN).to_bits(), 0xFFEF_FFFF_FFFF_FFFF);
        // 非有限（NaN / +Inf / -Inf）一律回落 f64::NEG_INFINITY = 0xFFF0_0000_0000_0000。
        for s in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -f64::NAN] {
            assert_eq!(
                v597_picker_sort_score(s).to_bits(),
                f64::NEG_INFINITY.to_bits(),
                "s={s}"
            );
            assert_eq!(
                v597_picker_sort_score(s).to_bits(),
                0xFFF0_0000_0000_0000
            );
        }
        // 排序方向：非有限按最低处理，因此有限正分应排在 NaN 之前（降序 total_cmp）。
        assert!(v597_picker_sort_score(1.5) > v597_picker_sort_score(f64::NAN));
        assert!(v597_picker_sort_score(f64::NAN) < v597_picker_sort_score(0.0));
        assert_eq!(v597_picker_sort_score(-0.0), v597_picker_sort_score(0.0));
    }

    // ---- v0.2.643：pick 无候选等待毫秒优先级回落抽离 v643_wait_ms_or_zero ----
    #[test]
    fn v643_wait_ms_or_zero_branches_match_inline_and_edges() {
        use super::v643_wait_ms_or_zero;
        // 手算：节流等待 > 0 时恒优先（无视冷却剩余多少）。
        assert_eq!(v643_wait_ms_or_zero(1, 0), 1);
        assert_eq!(v643_wait_ms_or_zero(1, 15_000), 1);
        assert_eq!(v643_wait_ms_or_zero(8_000, 15_000), 8_000);
        assert_eq!(v643_wait_ms_or_zero(u64::MAX, 15_000), u64::MAX);
        assert_eq!(v643_wait_ms_or_zero(u64::MAX, 15_001), u64::MAX);
        // 节流等待为 0：短冷却 1..=15_000 原样返回，0 / >= 15_001 回落 0。
        assert_eq!(v643_wait_ms_or_zero(0, 0), 0);
        assert_eq!(v643_wait_ms_or_zero(0, 1), 1);
        assert_eq!(v643_wait_ms_or_zero(0, 7_000), 7_000);
        assert_eq!(v643_wait_ms_or_zero(0, 14_999), 14_999);
        assert_eq!(v643_wait_ms_or_zero(0, 15_000), 15_000);
        assert_eq!(v643_wait_ms_or_zero(0, 15_001), 0);
        assert_eq!(v643_wait_ms_or_zero(0, u64::MAX), 0);
        assert_eq!(v643_wait_ms_or_zero(0, u64::MAX - 1), 0);
        // 逐例对照旧内联式（short_cool + if/else 链）。
        let cases_in = [
            (0u64, 0u64),
            (0, 1),
            (0, 14_999),
            (0, 15_000),
            (0, 15_001),
            (0, 15_002),
            (0, u64::MAX - 1),
            (0, u64::MAX),
            (1, 0),
            (1, 5),
            (1, 15_000),
            (1, 15_001),
            (5, 5),
            (8_000, 15_000),
            (8_000, 15_001),
            (15_000, 15_000),
            (15_001, 15_000),
            (u64::MAX, 0),
            (u64::MAX, 15_000),
            (u64::MAX, 15_001),
            (u64::MAX, u64::MAX),
        ];
        let mut cases = 0usize;
        for &(pace_wait, cool_wait_ms) in &cases_in {
            let short_cool = cool_wait_ms > 0 && cool_wait_ms <= 15_000;
            let old = if pace_wait > 0 {
                pace_wait
            } else if short_cool {
                cool_wait_ms
            } else {
                0
            };
            assert_eq!(
                v643_wait_ms_or_zero(pace_wait, cool_wait_ms),
                old,
                "pace_wait={pace_wait} cool_wait_ms={cool_wait_ms}"
            );
            cases += 1;
        }
        assert_eq!(cases, 21);
        // 旧内联循环对照：按 1ms 步长扫边界附近，结果与旧式逐一一致。
        let mut matched = 0usize;
        for cool in [0u64, 1, 2, 14_998, 14_999, 15_000, 15_001, 15_002] {
            for pace in [0u64, 1, 2, 15_000, 15_001] {
                let short_cool = cool > 0 && cool <= 15_000;
                let old = if pace > 0 {
                    pace
                } else if short_cool {
                    cool
                } else {
                    0
                };
                assert_eq!(v643_wait_ms_or_zero(pace, cool), old, "pace={pace} cool={cool}");
                matched += 1;
            }
        }
        assert_eq!(matched, 8 * 5);
    }

    // ---------- v0.2.660：explain 8×limit 提前收工判定抽成纯函数 v660_rows_reach_cap ----------
    #[test]
    fn v660_rows_reach_cap_matches_inline_and_edges() {
        use super::v660_rows_reach_cap;
        // limit=0：cap=0，任何行数（含 0）都立即收工。
        assert!(v660_rows_reach_cap(0, 0));
        assert!(v660_rows_reach_cap(1, 0));
        assert!(v660_rows_reach_cap(usize::MAX, 0));
        // limit=1：cap=8，7 行不够、8 行恰够、9 行超过。
        assert!(!v660_rows_reach_cap(0, 1));
        assert!(!v660_rows_reach_cap(7, 1));
        assert!(v660_rows_reach_cap(8, 1));
        assert!(v660_rows_reach_cap(9, 1));
        // limit=10：cap=80。
        assert!(!v660_rows_reach_cap(79, 10));
        assert!(v660_rows_reach_cap(80, 10));
        assert!(v660_rows_reach_cap(81, 10));
        // usize::MAX / 8 = 2305843009213693951，×8 = 18446744073709551608（Python 实算）。
        assert_eq!(usize::MAX / 8, 2_305_843_009_213_693_951);
        assert_eq!((usize::MAX / 8) * 8, 18_446_744_073_709_551_608);
        assert_eq!(usize::MAX - 7, 18_446_744_073_709_551_608);
        assert!(!v660_rows_reach_cap(usize::MAX - 8, usize::MAX / 8));
        assert!(v660_rows_reach_cap(usize::MAX - 7, usize::MAX / 8));
        // usize::MAX / 8 + 1 起饱和到 usize::MAX：差 1 不够、恰等足够。
        assert_eq!(
            (usize::MAX / 8 + 1).saturating_mul(8),
            usize::MAX
        );
        assert!(!v660_rows_reach_cap(usize::MAX - 1, usize::MAX / 8 + 1));
        assert!(v660_rows_reach_cap(usize::MAX, usize::MAX / 8 + 1));
        assert!(v660_rows_reach_cap(usize::MAX, usize::MAX));
        assert!(!v660_rows_reach_cap(usize::MAX - 1, usize::MAX));
        // 逐项对照旧内联式 `rows_len >= limit.saturating_mul(8)`。
        let lens = [0usize, 7, 8, 9, 80, usize::MAX - 8, usize::MAX - 1, usize::MAX];
        let limits = [0usize, 1, 10, usize::MAX / 8, usize::MAX / 8 + 1, usize::MAX];
        let mut hits = 0usize;
        for &rows_len in &lens {
            for &limit in &limits {
                let old = rows_len >= limit.saturating_mul(8);
                assert_eq!(
                    v660_rows_reach_cap(rows_len, limit),
                    old,
                    "rows_len={rows_len} limit={limit}"
                );
                if old {
                    hits += 1;
                }
            }
        }
        // Python 实算：8 × 6 = 48 组中 true 22 组、false 26 组。
        assert_eq!(lens.len() * limits.len(), 48);
        assert_eq!(hits, 22);
    }

    // ---------- v0.2.662：explain 尊重 restrict_gid + Auth 不触发组×模型熔断 ----------
    #[test]
    fn v662_explain_respects_restrict_gid() {
        let (dir, snap) = snapshot_for("v662-explain-restrict");
        let state = State::new();
        let mut ctx = PickCtx::new("m1", "t662|explain-restrict");
        ctx.restrict_gid = Some("sensenova".to_string());
        let rows = explain(&snap, &state, &mut ctx, 10);
        assert!(!rows.is_empty(), "入口组应有可解释候选");
        assert!(
            rows.iter().all(|r| r.gid == "sensenova"),
            "restrict_gid 下 explain 不得混入其它组, got={:?}",
            rows.iter().map(|r| r.gid.as_str()).collect::<Vec<_>>()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v662_auth_quarantine_does_not_mark_group_model_dead() {
        use super::v662_should_mark_gm_dead;
        // 纯函数真值表：仅 Model 为真；Auth/Upstream/NoBalance 即使 quarantined 也为假。
        assert!(v662_should_mark_gm_dead(gw_core::ErrKind::Model, false));
        assert!(v662_should_mark_gm_dead(gw_core::ErrKind::Model, true));
        assert!(!v662_should_mark_gm_dead(gw_core::ErrKind::Auth, false));
        assert!(!v662_should_mark_gm_dead(gw_core::ErrKind::Auth, true));
        assert!(!v662_should_mark_gm_dead(gw_core::ErrKind::Upstream, false));
        assert!(!v662_should_mark_gm_dead(gw_core::ErrKind::Upstream, true));
        assert!(!v662_should_mark_gm_dead(gw_core::ErrKind::NoBalance, true));
        assert!(!v662_should_mark_gm_dead(gw_core::ErrKind::Rate, true));
        assert!(!v662_should_mark_gm_dead(gw_core::ErrKind::FakeSuccess, true));

        let (dir, snap) = snapshot_for("v662-auth-gm");
        let state = State::new();
        let mut ctx = PickCtx::new("m1", "t662|auth-gm");
        ctx.restrict_gid = Some("sensenova".to_string());
        let picked = pick(&snap, &state, &mut ctx)
            .expect("应能选号")
            .expect("应有候选");
        // 连续 401 直到该账号被隔离（quarantined=true），组×模型仍不得 gm_dead。
        for _ in 0..8 {
            report_fail(&state, &mut ctx, &picked, gw_core::ErrKind::Auth);
        }
        assert!(
            !state.group(&picked.gid).is_gm_dead(&ctx.mkey),
            "401/Auth 只隔离账号，不得把整组×模型标 2h gm_dead"
        );
        // Upstream/NoBalance 即使账号已被隔离，也不得升级 gm_dead（对齐 8787 仅 Model）。
        report_fail(&state, &mut ctx, &picked, gw_core::ErrKind::Upstream);
        report_fail(&state, &mut ctx, &picked, gw_core::ErrKind::NoBalance);
        assert!(
            !state.group(&picked.gid).is_gm_dead(&ctx.mkey),
            "Upstream/NoBalance 隔离不得把整组×模型标 gm_dead"
        );
        // Model 类明确无模型时仍应标记 gm_dead。
        report_fail(&state, &mut ctx, &picked, gw_core::ErrKind::Model);
        assert!(
            state.group(&picked.gid).is_gm_dead(&ctx.mkey),
            "Model 类失败应触发组×模型熔断"
        );
        release(&state, &picked.gid, &picked.acct_name);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.662：入口/主力优先 + 跨组同名模型限制 + gm_dead 豁免 ----------
    #[test]
    fn v662_pick_priority_pure_and_entry_beats_free_first() {
        use super::v662_pick_priority;
        assert_eq!(v662_pick_priority(true, true), 0);
        assert_eq!(v662_pick_priority(true, false), 0);
        assert_eq!(v662_pick_priority(false, true), 1);
        assert_eq!(v662_pick_priority(false, false), 2);

        const CFG_FREE: &str = r#"{
          "wildcard_fallback": false,
          "groups": {
            "sensenova": {
              "path": "/sen", "tier": "fast", "weight": 0.1, "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "a1", "key": "k1", "models": ["m1"]}]
            },
            "hms_100milionseek": {
              "path": "/hms", "tier": "fast", "weight": 5.0, "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "c1", "key": "k2", "models": ["m1-free"]}]
            },
            "zz_slow": {
              "path": "/zz", "tier": "slow", "weight": 5.0, "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "b1", "key": "k3", "models": ["m1-free"]}]
            }
          }
        }"#;
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "gw_picker_v662_free_{}_{}",
            std::process::id(),
            DIR_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("gateway_config.json");
        std::fs::write(&path, CFG_FREE).unwrap();
        let snap = Snapshot::load(&path).expect("快照应可加载");
        let state = State::new();
        let mut ctx = PickCtx::new("m1", "t662|free-first");
        ctx.free_first = true;
        let p1 = pick(&snap, &state, &mut ctx).unwrap().unwrap();
        assert_eq!(p1.gid, "sensenova", "入口组有活号时不得被免费主力组压过");
        release(&state, &p1.gid, &p1.acct_name);

        // 入口组耗尽 → 只允许免费主力组，不得直接落慢站。
        let mut ctx2 = PickCtx::new("m1", "t662|primary");
        ctx2.free_first = true;
        ctx2.tried.insert(("sensenova".to_string(), 0));
        let p2 = pick(&snap, &state, &mut ctx2).unwrap().unwrap();
        assert_eq!(p2.gid, "hms_100milionseek", "入口耗尽后应先走主力组");
        release(&state, &p2.gid, &p2.acct_name);

        // 入口与主力均耗尽 → 才允许跨组兜底到慢站。
        let mut ctx3 = PickCtx::new("m1", "t662|fallback");
        ctx3.free_first = true;
        ctx3.tried.insert(("sensenova".to_string(), 0));
        ctx3.tried.insert(("hms_100milionseek".to_string(), 0));
        let p3 = pick(&snap, &state, &mut ctx3).unwrap().unwrap();
        assert_eq!(p3.gid, "zz_slow", "仅入口/主力都耗尽后才跨组兜底");
        release(&state, &p3.gid, &p3.acct_name);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v662_spill_same_model_blocks_non_entry_rewrite_but_keeps_entry() {
        use super::v662_spill_model_allowed;
        // 入口组保留改写；非入口组默认只允许同名，开关关闭才放行。
        assert!(v662_spill_model_allowed(true, true, "deepseek-v4.1-flash-free", "deepseek-flash"));
        assert!(!v662_spill_model_allowed(false, true, "deepseek-v4.1-flash-free", "deepseek-flash"));
        assert!(v662_spill_model_allowed(false, false, "deepseek-v4.1-flash-free", "deepseek-flash"));
        assert!(v662_spill_model_allowed(false, true, "deepseek-flash-0731", "deepseek-flash"));
        assert!(v662_spill_model_allowed(false, true, "DeepSeek-Flash", "deepseek-flash"));

        const CFG_REWRITE: &str = r#"{
          "wildcard_fallback": false,
          "groups": {
            "sensenova": {
              "path": "/sen", "tier": "fast", "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "a1", "key": "k1"}],
              "model_rewrite": {"entry-alias": "sensenova-real"}
            },
            "hms_100milionseek": {
              "path": "/hms", "tier": "fast", "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "c1", "key": "k2"}],
              "model_rewrite": {"deepseek-flash": "deepseek-v4.1-flash-free"}
            },
            "good_same": {
              "path": "/good", "tier": "slow", "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "g1", "key": "k3", "models": ["deepseek-flash"]}]
            }
          }
        }"#;
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "gw_picker_v662_spill_{}_{}",
            std::process::id(),
            DIR_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("gateway_config.json");
        std::fs::write(&path, CFG_REWRITE).unwrap();
        let snap = Snapshot::load(&path).expect("快照应可加载");
        let state = State::new();

        let mut ctx_e = PickCtx::new("entry-alias", "t662|entry-rewrite");
        let pe = pick(&snap, &state, &mut ctx_e).unwrap().unwrap();
        assert_eq!(pe.gid, "sensenova", "入口组保持既有改写");
        assert_eq!(pe.real_model, "sensenova-real");
        release(&state, &pe.gid, &pe.acct_name);

        let mut ctx = PickCtx::new("deepseek-flash", "t662|spill-same");
        let p = pick(&snap, &state, &mut ctx).unwrap().unwrap();
        assert_eq!(p.gid, "good_same", "非入口组的异族改写不得作为候选");
        assert_eq!(p.real_model, "deepseek-flash");
        release(&state, &p.gid, &p.acct_name);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v662_gm_dead_protects_entry_primary_but_not_others() {
        use super::v662_should_skip_gm_dead;
        assert!(!v662_should_skip_gm_dead(true, true));
        assert!(!v662_should_skip_gm_dead(true, false));
        assert!(v662_should_skip_gm_dead(false, true));
        assert!(!v662_should_skip_gm_dead(false, false));

        let (dir, snap) = snapshot_for("v662-gm-protect");
        let state = State::new();
        state.group("sensenova").mark_gm_dead("m1", 3600);
        let mut ctx = PickCtx::new("m1", "t662|gm-entry");
        let p = pick(&snap, &state, &mut ctx).unwrap().unwrap();
        assert_eq!(p.gid, "sensenova", "入口/主力组不得因 gm_dead 整组消失");
        release(&state, &p.gid, &p.acct_name);
        let explain_ctx = &mut PickCtx::new("m1", "t662|gm-explain");
        assert!(
            explain(&snap, &state, explain_ctx, 10)
                .iter()
                .any(|r| r.gid == "sensenova"),
            "explain 同步保留入口组"
        );

        // 非主力/非入口组仍按 gm_dead 跳过。
        state.group("zz_slow").mark_gm_dead("m2", 3600);
        let mut ctx2 = PickCtx::new("m2", "t662|gm-other");
        assert!(pick(&snap, &state, &mut ctx2).is_err(), "非主力组 gm_dead 仍跳过");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- v0.2.666：free_first 同层第一排序键 + explain free_source ----
    #[test]
    fn v666_free_first_orders_within_layer_and_explain_reports_source() {
        const CFG_FREE: &str = r#"{
          "wildcard_fallback": false,
          "groups": {
            "sensenova": {
              "path": "/sen",
              "tier": "fast",
              "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "a1", "key": "k1", "models": ["m1"]}]
            },
            "ga": {
              "path": "/ga",
              "tier": "fast",
              "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "a1", "key": "k2", "models": ["m1"]}]
            },
            "gb": {
              "path": "/gb",
              "tier": "fast",
              "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "b1", "key": "k3", "models": ["m1:free"]}]
            }
          }
        }"#;
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "gw_picker_v666_{}_{}",
            std::process::id(),
            DIR_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let path = dir.join("gateway_config.json");
        std::fs::write(&path, CFG_FREE).expect("写测试配置");
        let snap = Snapshot::load(&path).expect("快照应可加载");

        // 入口组账号刚被限速（soft），让同层候选落在 ga/gb 两个主力组。
        let make_state = || {
            let st = State::new();
            let a = st.acct("sensenova", "a1");
            a.apply_penalty(gw_core::ErrKind::Rate);
            st
        };

        // 关闭 free_first：同分同 last_pick 按 gid 升序 → ga 胜出。
        let state_off = make_state();
        let mut ctx_off = PickCtx::new("m1", "t666|free-off");
        ctx_off.free_first = false;
        let p_off = pick(&snap, &state_off, &mut ctx_off).unwrap().unwrap();
        assert_eq!(p_off.gid, "ga");
        release(&state_off, &p_off.gid, &p_off.acct_name);

        // 打开 free_first：gb 声明了 m1:free → 当日免费第一排序键，胜过同层 ga。
        let state_on = make_state();
        let mut ctx_on = PickCtx::new("m1", "t666|free-on");
        ctx_on.free_first = true;
        let p_on = pick(&snap, &state_on, &mut ctx_on).unwrap().unwrap();
        assert_eq!(p_on.gid, "gb", "free_first 应让当日免费组成为同层第一");
        assert_eq!(p_on.real_model, "m1:free");
        release(&state_on, &p_on.gid, &p_on.acct_name);

        // explain 同步：free_source 透出，且 free_first 时免费行排最前。
        let state_ex = make_state();
        let mut ctx_ex = PickCtx::new("m1", "t666|free-explain");
        ctx_ex.free_first = true;
        let rows = explain(&snap, &state_ex, &mut ctx_ex, 10);
        assert!(!rows.is_empty());
        assert_eq!(rows[0].gid, "gb", "explain 首行应为当日免费组");
        assert!(rows[0].free_today);
        assert_eq!(rows[0].free_source, "suffix");
        let ga_row = rows.iter().find(|r| r.gid == "ga").expect("ga 行应存在");
        assert!(!ga_row.free_today);
        assert_eq!(ga_row.free_source, "none");
        // 关闭 free_first 时 explain 不强制免费置顶（排序按分数）。
        let mut ctx_ex_off = PickCtx::new("m1", "t666|free-explain-off");
        ctx_ex_off.free_first = false;
        let rows_off = explain(&snap, &state_ex, &mut ctx_ex_off, 10);
        let ga_off = rows_off.iter().find(|r| r.gid == "ga").expect("ga 行应存在");
        assert_eq!(ga_off.free_source, "none");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- v0.2.672：free_first 下 soft 候选不得因免费标记压过健康候选 ----
    #[test]
    fn v672_free_first_keeps_soft_candidate_behind_healthy() {
        const CFG_SOFT_FREE: &str = r#"{
          "wildcard_fallback": false,
          "groups": {
            "sensenova": {
              "path": "/sen",
              "tier": "fast",
              "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "a1", "key": "k1", "models": ["other"]}]
            },
            "g_soft": {
              "path": "/soft",
              "tier": "slow",
              "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "s1", "key": "k2", "models": ["m1:free"]}]
            },
            "ga": {
              "path": "/ga",
              "tier": "slow",
              "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "g1", "key": "k3", "models": ["m1"]}]
            }
          }
        }"#;
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "gw_picker_v672_{}_{}",
            std::process::id(),
            DIR_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let path = dir.join("gateway_config.json");
        std::fs::write(&path, CFG_SOFT_FREE).expect("写测试配置");
        let snap = Snapshot::load(&path).expect("快照应可加载");
        let state = State::new();
        // 非主力免费组账号被限速（soft）；入口组无 m1 候选，ga 是唯一健康候选。
        state
            .acct("g_soft", "s1")
            .apply_penalty(gw_core::ErrKind::Rate);

        let mut ctx = PickCtx::new("m1", "t672|soft-free");
        ctx.free_first = true;
        let picked = pick(&snap, &state, &mut ctx)
            .expect("应可选号")
            .expect("应有候选");
        assert_eq!(
            picked.gid, "ga",
            "soft 的免费候选不得压过健康非免费候选"
        );
        assert_eq!(picked.real_model, "m1");
        release(&state, &picked.gid, &picked.acct_name);

        let mut ctx_ex = PickCtx::new("m1", "t672|soft-free-explain");
        ctx_ex.free_first = true;
        let rows = explain(&snap, &state, &mut ctx_ex, 10);
        assert!(rows.len() >= 2, "explain 应包含两个候选");
        assert_eq!(rows[0].gid, "ga", "explain 首行应为健康候选");
        let sen = rows
            .iter()
            .find(|r| r.gid == "g_soft")
            .expect("g_soft 行应存在");
        assert!(sen.soft && sen.free_today, "g_soft 应为 soft 免费行");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v676_rate_cooldown_cap_and_tried_cooling_message() {
        // 独立短冷却：429 后 pool_shared/pace 账号压到 2s，仍在冷却但 wait_ms 很短。
        let state = State::default();
        let a = state.acct("gs", "acct-a");
        a.apply_penalty(gw_core::ErrKind::Rate);
        a.cap_rate_cooldown_ms(2_000);
        let now = now_millis();
        assert!(a.is_rate_cooled(now));
        let rem = a
            .rate_until
            .load(std::sync::atomic::Ordering::Relaxed)
            .saturating_sub(now);
        assert!(rem <= 2_100, "rem={rem}");
    }

    // ---------- v0.2.677：429 递增冷却 / 账号独立 / 共享池仅池级抬闸门 ----------
    #[test]
    fn v677_pool_level_429_classifier_matches_8787() {
        assert!(!v677_pool_level_429(None));
        assert!(!v677_pool_level_429(Some("")));
        // 实例级：instance（不含 resource pool）/ EndpointTPM/RPM / rpm/rps exhausted
        assert!(!v677_pool_level_429(Some("instance tpm exhausted")));
        assert!(!v677_pool_level_429(Some("EndpointTPMExceeded")));
        assert!(!v677_pool_level_429(Some("EndpointRPMExceeded")));
        assert!(!v677_pool_level_429(Some("rpm exhausted")));
        assert!(!v677_pool_level_429(Some("RPS EXHAUSTED")));
        // 池级：resource pool + instance 互斥 resource pool；或普通池级文案
        assert!(v677_pool_level_429(Some(
            "resource pool instance tpm exhausted"
        )));
        assert!(v677_pool_level_429(Some("resource pool exhausted")));
        assert!(v677_pool_level_429(Some("pool quota exhausted")));
    }

    #[test]
    fn v677_main_group_429_is_short_2s_and_account_independent() {
        let (dir, snap) = snapshot_for("v677-main");
        let state = State::new();
        let mut ctx = PickCtx::new("m1", "t677|main-429");
        ctx.restrict_gid = Some("sensenova".to_string());
        let first = pick(&snap, &state, &mut ctx).unwrap().unwrap();
        assert!(first.primary, "入口/主力组应标记 primary");
        report_fail(&state, &mut ctx, &first, gw_core::ErrKind::Rate);
        let a = state.acct(&first.gid, &first.acct_name);
        let now = now_millis();
        assert_eq!(a.rate_hits(), 1);
        let rem = a.rate_wait_ms(now);
        assert!(rem > 0 && rem <= 2_100, "主力组 429 固定 2s: rem={rem}");
        assert!(a.is_rate_cooled(now));
        assert_eq!(a.cool_until.load(Ordering::Relaxed), 0, "429 不硬冷却");
        // 同组另一账号完全不受影响，下一次选号应落到健康账号而不是继续用刚 429 的号。
        let other = if first.acct_name == "a1" { "a2" } else { "a1" };
        let b = state.acct(&first.gid, other);
        assert_eq!(b.rate_hits(), 0);
        assert_eq!(b.rate_wait_ms(now), 0);
        assert!(!b.is_rate_cooled(now));
        let mut ctx2 = PickCtx::new("m1", "t677|main-429-next");
        ctx2.restrict_gid = Some("sensenova".to_string());
        let next = pick(&snap, &state, &mut ctx2).unwrap().unwrap();
        assert_eq!(next.acct_name, other, "一个账号 429 不得让同组好号一起冷却");
        // 连续 429 仍固定 2s，不递增。
        report_fail(&state, &mut ctx, &first, gw_core::ErrKind::Rate);
        let rem2 = a.rate_wait_ms(now_millis());
        assert!(rem2 > 0 && rem2 <= 2_100, "连续 429 仍 2s: rem2={rem2}");
        release(&state, &first.gid, &first.acct_name);
        release(&state, &next.gid, &next.acct_name);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v677_non_main_group_429_escalates_15s_30s_capped_300s() {
        let (dir, snap) = snapshot_for("v677-slow");
        let state = State::new();
        let mut ctx = PickCtx::new("m1", "t677|slow-429");
        ctx.restrict_gid = Some("zz_slow".to_string());
        let p = pick(&snap, &state, &mut ctx).unwrap().unwrap();
        assert_eq!(p.gid, "zz_slow");
        assert!(!p.primary && !p.pace && !p.pool_shared);
        let st = state.acct("zz_slow", &p.acct_name);
        report_fail(&state, &mut ctx, &p, gw_core::ErrKind::Rate);
        let now = now_millis();
        let w1 = st.rate_wait_ms(now);
        assert!(w1 > 14_000 && w1 <= 15_000, "第 1 次 429 = 15s: {w1}");
        report_fail(&state, &mut ctx, &p, gw_core::ErrKind::Rate);
        let w2 = st.rate_wait_ms(now_millis());
        assert!(w2 > 29_000 && w2 <= 30_000, "第 2 次 429 = 30s: {w2}");
        for _ in 0..18 {
            report_fail(&state, &mut ctx, &p, gw_core::ErrKind::Rate);
        }
        let w20 = st.rate_wait_ms(now_millis());
        assert!(w20 > 299_000 && w20 <= 300_000, "封顶 300s: {w20}");
        assert_eq!(st.cool_until.load(Ordering::Relaxed), 0, "429 不触发摘除");
        // 成功清零后回到 15s。
        st.record_ok(0);
        assert_eq!(st.rate_hits(), 0);
        report_fail(&state, &mut ctx, &p, gw_core::ErrKind::Rate);
        let wr = st.rate_wait_ms(now_millis());
        assert!(wr > 14_000 && wr <= 15_000, "成功后重新 15s: {wr}");
        release(&state, &p.gid, &p.acct_name);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v677_pool_shared_instance_429_does_not_gate_group_but_pool_429_does() {
        const CFG_POOL: &str = r#"{
          "wildcard_fallback": false,
          "groups": {
            "v677_pool_shared": {
              "path": "/pl", "tier": "fast", "base_url": "http://127.0.0.1:1",
              "pace_acct": true, "pool_shared": true,
              "accounts": [
                {"name": "p1", "key": "k1", "models": ["m1"]},
                {"name": "p2", "key": "k2", "models": ["m1"]}
              ]
            }
          }
        }"#;
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "gw_picker_v677_pool_{}_{}",
            std::process::id(),
            DIR_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let path = dir.join("gateway_config.json");
        std::fs::write(&path, CFG_POOL).expect("写测试配置");
        let snap = Snapshot::load(&path).expect("快照应可加载");
        let state = State::new();
        let mut ctx = PickCtx::new("m1", "t677|pool-429");
        let p = pick(&snap, &state, &mut ctx).unwrap().unwrap();
        assert_eq!(p.gid, "v677_pool_shared");
        assert!(p.pace && p.pool_shared);

        // 账号实例级 429：只冷却该账号 2s，不抬组闸门。
        report_fail_msg(
            &state,
            &mut ctx,
            &p,
            gw_core::ErrKind::Rate,
            Some("EndpointTPMExceeded: instance tpm"),
        );
        let st = state.acct(&p.gid, &p.acct_name);
        let rem = st.rate_wait_ms(now_millis());
        assert!(rem > 0 && rem <= 2_100, "池组账号 429 仍固定 2s: {rem}");
        let gw_inst = group_gate_wait(&p.gid);
        assert!(
            gw_inst < 100,
            "实例级 429 不得把整个共享池组闸门抬起来（仅剩 reserve 槽宽）: {gw_inst}"
        );
        // 另一账号仍无冷却计数。
        let other = state.acct(&p.gid, "p2");
        assert_eq!(other.rate_hits(), 0);

        // resource pool 文案按池级处理：抬组闸门（约 1.1s 起），并仍只压该账号。
        report_fail_msg(
            &state,
            &mut ctx,
            &p,
            gw_core::ErrKind::Rate,
            Some("resource pool instance tpm exhausted"),
        );
        let gw_pool = group_gate_wait(&p.gid);
        assert!(
            gw_pool > 900,
            "池级 429 应抬共享池组闸门（约 1.1s 起）: {gw_pool}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.679：429 短冷却 2s 精确对齐 8787（_is_main / pin_group / pace_acct） ----------
    #[test]
    fn v679_rate_short_cooldown_matches_8787_main_pin_pace_classes() {
        const CFG_CLASSES: &str = r#"{
          "wildcard_fallback": false,
          "groups": {
            "sensenova": {
              "path": "/sen", "tier": "fast", "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "a1", "key": "k1", "models": ["m1"]}]
            },
            "fast_other": {
              "path": "/fo", "tier": "fast", "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "f1", "key": "k2", "models": ["m1"]}]
            },
            "main_slow": {
              "path": "/ms", "tier": "slow", "base_url": "http://127.0.0.1:1", "main": true,
              "accounts": [{"name": "m1a", "key": "k3", "models": ["m1"]}]
            },
            "pin_slow": {
              "path": "/ps", "tier": "slow", "base_url": "http://127.0.0.1:1", "pin_group": true,
              "accounts": [{"name": "p1a", "key": "k4", "models": ["m1"]}]
            },
            "plain_slow": {
              "path": "/pl", "tier": "slow", "base_url": "http://127.0.0.1:1",
              "accounts": [{"name": "q1", "key": "k5", "models": ["m1"]}]
            },
            "pool_no_pace": {
              "path": "/pnp", "tier": "slow", "base_url": "http://127.0.0.1:1",
              "pool_shared": true,
              "accounts": [{"name": "n1", "key": "k6", "models": ["m1"]}]
            }
          }
        }"#;
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "gw_picker_v679_classes_{}_{}",
            std::process::id(),
            DIR_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let path = dir.join("gateway_config.json");
        std::fs::write(&path, CFG_CLASSES).expect("写测试配置");
        let snap = Snapshot::load(&path).expect("快照应可加载");

        let check = |gid: &str, expect_short: bool| {
            let state = State::new();
            let mut ctx = PickCtx::new("m1", &format!("t679|{gid}"));
            ctx.restrict_gid = Some(gid.to_string());
            let p = pick(&snap, &state, &mut ctx).unwrap().unwrap();
            assert_eq!(p.gid, gid);
            report_fail(&state, &mut ctx, &p, gw_core::ErrKind::Rate);
            let st = state.acct(gid, &p.acct_name);
            let rem = st.rate_wait_ms(now_millis());
            if expect_short {
                assert!(rem > 0 && rem <= 2_100, "{gid} 应固定 2s 短冷却: {rem}");
            } else {
                assert!(rem > 14_000 && rem <= 15_000, "{gid} 应走 15s 递增冷却: {rem}");
            }
            release(&state, gid, &p.acct_name);
        };

        // 入口组（sensenova）、显式 main=true、pin_group=true 均 2s。
        check("sensenova", true);
        check("main_slow", true);
        check("pin_slow", true);
        // tier=fast 但既非入口也非 main 的组、普通 slow 组、裸 pool_shared（未 pace）不再误吃 2s。
        check("fast_other", false);
        check("plain_slow", false);
        check("pool_no_pace", false);
        // 裸 pool_shared 组确认确实没有 pace/main/pin 标记。
        {
            let state = State::new();
            let mut ctx = PickCtx::new("m1", "t679|pool-no-pace");
            ctx.restrict_gid = Some("pool_no_pace".to_string());
            let p = pick(&snap, &state, &mut ctx).unwrap().unwrap();
            assert!(p.pool_shared && !p.pace && !p.is_main && !p.pin_group && !p.primary);
            release(&state, &p.gid, &p.acct_name);
        }

        // pin_group 组连续 429 仍固定 2s，不随 rate_hits 递增。
        let state = State::new();
        let mut ctx = PickCtx::new("m1", "t679|pin-repeat");
        ctx.restrict_gid = Some("pin_slow".to_string());
        let p = pick(&snap, &state, &mut ctx).unwrap().unwrap();
        for _ in 0..3 {
            report_fail(&state, &mut ctx, &p, gw_core::ErrKind::Rate);
        }
        let st_pin = state.acct(&p.gid, &p.acct_name);
        let rem = st_pin.rate_wait_ms(now_millis());
        assert!(rem > 0 && rem <= 2_100, "pin_group 连续 429 仍 2s: {rem}");
        assert_eq!(st_pin.rate_hits(), 3);
        // 成功一次即清零 rate_hits，下一次 429 仍从 2s 起。
        st_pin.record_ok(0);
        assert_eq!(st_pin.rate_hits(), 0);
        report_fail(&state, &mut ctx, &p, gw_core::ErrKind::Rate);
        let rem_after_ok = st_pin.rate_wait_ms(now_millis());
        assert!(rem_after_ok > 0 && rem_after_ok <= 2_100);
        release(&state, &p.gid, &p.acct_name);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
