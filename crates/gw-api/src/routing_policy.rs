//! 弹性路由策略插件（`M2` + `P4`）：Node 节点链、6 路由模式、伪流式断流自愈、首字超时降级与竞速对冲。
//!
//! - 默认完全遵循原始 `picker`（`strategy = "smart"`、空节点链、不额外缓存额外内存）；
//! - 仅在用户主动配置 `routing_policy.json` 且启用非默认策略/节点链时介入 `relay.rs` 上层编排。
//!
//! v0.2.541：`pin` 前缀（group/gid/provider/rev）解析改为 ASCII 大小写无关并容忍前缀/值首尾空白。
//!
//! v0.2.594：`apply_preset` 的合并模式选择 `if p.hedge_ms > 0 { "race" } else { "fallback" }`
//! 抽成纯函数 `v594_combined_mode_for_hedge`（常规与边界 0 / 1 / u64::MAX 均逐字一致）。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use parking_lot::RwLock;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteStrategy {
    #[default]
    Smart,
    Order,
    Rotate,
    Usage,
    Pace,
    Fair,
    SpeedFirst,
    /// 手动锁定：只按用户指定的目标（pin）或节点链首项，不自动降级。
    /// 对齐 AI Work `X-Aiwork-Model-Lock` 与 magpie `manual`。
    Manual,
    /// 最快首字：按实测首字延迟从低到高尝试（magpie `fastest`）。
    Fastest,
    /// 免费优先：含免费模型声明的通道/分组优先（magpie `free`）。
    Free,
    /// 权重优先：按通道/分组权重从高到低尝试（magpie `weight`）。
    Weight,
}

/// 同模型调度范围（族）：决定这个模型只走反代、只走 8787 分组，还是两边合并。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleScope {
    /// 自动（旧行为）：先试反代通道，未命中则走 8787 分组。
    #[default]
    Auto,
    /// 仅反代（订阅 provider / 插件 provider_host）。
    Reverse,
    /// 仅 8787 分组（group 池，含商汤主力组）。
    Groups,
    /// 反代 + 8787 分组合并调度（按 combined_order / combined_mode）。
    Both,
}

/// 按模型的手动调度覆盖规则。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelSchedule {
    /// 覆盖调度范围（None = 跟随全局/预设）。
    pub scope: Option<ScheduleScope>,
    /// 覆盖策略（None = 跟随全局/预设）。
    pub strategy: Option<RouteStrategy>,
    /// 该模型的 8787 分组节点链（空 = 跟随全局/预设）。
    pub nodes: Vec<String>,
    /// 该模型的反代通道顺序（空 = 跟随全局/预设）。
    pub reverse_order: Vec<String>,
    /// 该模型的 8787 分组顺序（空 = 跟随全局/预设）。
    pub group_order: Vec<String>,
    /// 手动锁定目标：`group:<gid>` 或 `provider:<id>`；空 = 不锁定。
    pub pin: String,
    /// 锁定后不跟随自动降级 / 别名改写（对齐 AI Work 模型锁）。
    pub lock: bool,
    /// 该模型单独的会话粘滞模式（空 = 跟随全局）。
    pub affinity: String,
}

/// 内置调度预设（学习自 喜鹊 magpie / AI Work 7864 / 8787 Python 网关）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SchedulePreset {
    pub id: String,
    pub name: String,
    /// `reverse` | `groups` | `both`
    pub family: String,
    /// `magpie` | `aiwork` | `8787` | `hybrid`
    pub source: String,
    pub desc: String,
    pub strategy: RouteStrategy,
    pub scope: ScheduleScope,
    pub nodes: Vec<String>,
    pub reverse_order: Vec<String>,
    pub group_order: Vec<String>,
    pub free_first: bool,
    pub affinity: String,
    pub combined_order: String,
    pub hedge_ms: u64,
}

/// 内置 12 个调度预设目录（前后端共用；`apply_preset` 按 id 套用）。
pub fn builtin_presets() -> Vec<SchedulePreset> {
    let mk = |id: &str, name: &str, family: &str, source: &str, desc: &str, strategy: RouteStrategy,
              scope: ScheduleScope, reverse_order: &[&str], group_order: &[&str], free_first: bool,
              affinity: &str, combined_order: &str, hedge_ms: u64| SchedulePreset {
        id: id.to_string(),
        name: name.to_string(),
        family: family.to_string(),
        source: source.to_string(),
        desc: desc.to_string(),
        strategy,
        scope,
        nodes: Vec::new(),
        reverse_order: reverse_order.iter().map(|s| s.to_string()).collect(),
        group_order: group_order.iter().map(|s| s.to_string()).collect(),
        free_first,
        affinity: affinity.to_string(),
        combined_order: combined_order.to_string(),
        hedge_ms,
    };
    vec![
        mk("order-main", "主备顺序", "reverse", "aiwork",
           "按通道列表从左到右，第一个健康通道用到底，失败才切下一个（对齐 AI Work 节点链 dispatch.rs）",
           RouteStrategy::Order, ScheduleScope::Reverse, &["auto"], &[], false, "", "reverse_first", 0),
        mk("smart-quota", "额度优先", "reverse", "magpie",
           "在剩余额度/积分最多、最早过期的通道与账号间挑最优（magpie smart + AI Work auto SmartKey）",
           RouteStrategy::Smart, ScheduleScope::Reverse, &[], &[], true, "", "reverse_first", 0),
        mk("rotate-turn", "轮流平摊", "reverse", "magpie",
           "每次请求轮换下一个反代通道，工具调用保持会话，避免单通道过快耗尽（magpie rotate）",
           RouteStrategy::Rotate, ScheduleScope::Reverse, &[], &[], false, "", "reverse_first", 0),
        mk("drain-until-empty", "用完再换", "reverse", "magpie",
           "当前通道用到失败/额度耗尽才切换，不主动回切（magpie drain）",
           RouteStrategy::Usage, ScheduleScope::Reverse, &[], &[], false, "", "reverse_first", 0),
        mk("expiring-free", "免费快过期先用", "reverse", "magpie",
           "优先免费通道，再按最早过期/重置的额度先用（magpie expiring + free）",
           RouteStrategy::Free, ScheduleScope::Reverse, &[], &[], true, "", "reverse_first", 0),
        mk("main-aux-order", "商汤主力 + 辅助兜底", "groups", "8787",
           "复制 8787 网关：sensenova（商汤，fast 组）为主力，存活时只在主力组内选；打满或全故障才溢出到辅助组 auto",
           RouteStrategy::Order, ScheduleScope::Groups, &[], &["sensenova", "auto"], false, "", "reverse_first", 0),
        mk("fast-ttft", "最快首字", "groups", "magpie",
           "按实测首字延迟从低到高排序尝试（magpie fastest / 8787 speed 评分）",
           RouteStrategy::Fastest, ScheduleScope::Groups, &[], &[], false, "", "reverse_first", 0),
        mk("fit-small", "小窗口优先", "groups", "magpie",
           "优先窗口最小/最轻的 8787 分组，把大额度分组留给长上下文（magpie fit）",
           RouteStrategy::Smart, ScheduleScope::Groups, &[], &[], false, "", "reverse_first", 0),
        mk("cheap-first", "权重 / 低价优先", "groups", "hybrid",
           "按 8787 分组权重（价格/额度评分）从高到低尝试（magpie cheap + weight）",
           RouteStrategy::Weight, ScheduleScope::Groups, &[], &[], false, "", "reverse_first", 0),
        mk("hybrid-pool", "联合池 · 反代 + 8787", "both", "hybrid",
           "同模型的反代通道与 8787 分组放进同一池：反代优先，失败或无通道时回退 8787 商汤主力 + 辅助",
           RouteStrategy::Order, ScheduleScope::Both, &["auto"], &["sensenova", "auto"], false, "", "reverse_first", 0),
        mk("race-hedge", "竞速对冲", "both", "aiwork",
           "首字超过阈值（默认 3s）未返回时同时请求另一侧，先成功返回者胜（AI Work hedge_threshold_ms）",
           RouteStrategy::Smart, ScheduleScope::Both, &[], &["sensenova", "auto"], false, "", "reverse_first", 3000),
        mk("pin-lock", "手动锁定 / 按模型覆盖", "both", "hybrid",
           "按模型手动指定 provider 或分组并锁定，不走自动降级（AI Work 模型锁 + magpie manual/manual）",
           RouteStrategy::Manual, ScheduleScope::Auto, &[], &[], false, "strict", "reverse_first", 0),
    ]
}

/// 默认对冲上限：只对冲 128 KiB 以内的小包。
/// 默认对冲上限：只对冲 128 KiB 以内的小包。
pub const DEFAULT_HEDGE_MAX_BYTES: usize = 128 * 1024;
/// 默认首字降级阈值（秒）。
pub const DEFAULT_TTFT_FALLBACK_SECS: u64 = 10;
/// 默认对冲延迟（毫秒）。
pub const DEFAULT_HEDGE_DELAY_MS: u64 = 800;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutingPolicyConfig {
    pub strategy: RouteStrategy,
    /// 全局节点链（如 `["trae", "workbuddy", "sensenova", "auto"]`）
    pub nodes: Vec<String>,
    /// 逐模型节点链（精确匹配优先级高于全局链）
    pub per_model: HashMap<String, Vec<String>>,
    /// 伪流式（断流自愈）：首字超时/流内4054/EOF 时切换聚合重试再合成 SSE 下发
    pub pseudo_stream: bool,
    /// 流式首字降级阈值（秒；0 = 关闭）
    pub ttft_fallback_secs: u64,
    /// 竞速对冲上限（字节；0 = 关闭；默认 128 KiB 只对冲小包）。
    ///
    /// 小包的首字延迟几乎全是"选站+建连"的成本，双发一路能显著降低 p90；
    /// 大包双发会白烧上游额度，所以只在 128 KiB 以内启用。
    /// 账号级节流与共享池组**不参与对冲**（见 `relay.rs`）：它们的额度是紧的，
    /// 双发等于自己撞自己。
    pub hedge_max_bytes: usize,
    /// 竞速对冲延迟（毫秒）
    pub hedge_delay_ms: u64,
    /// 免费优先：含免费模型声明的组在同等条件下获得 3 倍权重。
    ///
    /// 默认开启：厂商给的免费额度会过期，不优先用等于白扔。
    /// 只看"组里确实声明了 `:free`/`-free` 模型"的组，付费组不受影响。
    pub free_first: bool,
    /// 会话粘滞强度：`""`（默认，关闭——只认 `prompt_cache_key`）、
    /// `"session"`（按会话头 / 请求体会话 id 粘滞，主代理与子代理分开键）、
    /// `"strict"`（在 session 基础上，会话被分叉/改名后沿 history 哈希找回原账号）。
    /// 语义对齐 magpie `affinity.go` 的 `mode`。
    #[serde(default)]
    pub affinity: String,
    /// 当前启用的预设 id（空 = 自定义 / 默认）。
    pub preset: String,
    /// 同模型调度范围：auto / reverse / groups / both。
    pub scope: ScheduleScope,
    /// 合并模式下的先后顺序：`reverse_first`（默认，反代优先）或 `groups_first`（8787 优先）。
    pub combined_order: String,
    /// 合并模式下的组合方式：`fallback`（默认，一侧失败回退另一侧）或 `race`（竞速对冲）。
    pub combined_mode: String,
    /// 反代通道顺序（provider id；`auto` 表示剩余自动补齐）。
    pub reverse_order: Vec<String>,
    /// 禁用的反代通道 provider id。
    pub reverse_disabled: Vec<String>,
    /// 反代通道权重（仅用于权重类策略排序）。
    pub reverse_weights: HashMap<String, f64>,
    /// 8787 分组顺序（group id；`auto` 表示剩余自动补齐；`sensenova` 即商汤主力组）。
    pub group_order: Vec<String>,
    /// 禁用的 8787 分组 id。
    pub group_disabled: Vec<String>,
    /// 8787 分组权重（仅用于权重类策略排序）。
    pub group_weights: HashMap<String, f64>,
    /// 合并竞速对冲阈值（毫秒；0 = 关闭）。
    pub hedge_threshold_ms: u64,
    /// 按模型的手动调度覆盖规则（键为模型名，精确优先，其次小写）。
    pub model_rules: HashMap<String, ModelSchedule>,
}

impl Default for RoutingPolicyConfig {
    fn default() -> Self {
        Self {
            strategy: RouteStrategy::Smart,
            nodes: Vec::new(),
            per_model: HashMap::new(),
            pseudo_stream: false,
            ttft_fallback_secs: 10,
            hedge_max_bytes: 128 * 1024,
            hedge_delay_ms: 800,
            free_first: true,
            affinity: String::new(),
            preset: String::new(),
            scope: ScheduleScope::Auto,
            combined_order: "reverse_first".to_string(),
            combined_mode: "fallback".to_string(),
            reverse_order: Vec::new(),
            reverse_disabled: Vec::new(),
            reverse_weights: HashMap::new(),
            group_order: Vec::new(),
            group_disabled: Vec::new(),
            group_weights: HashMap::new(),
            hedge_threshold_ms: 0,
            model_rules: HashMap::new(),
        }
    }
}

/// 解析后的生效调度（按模型，已合并 按模型规则 > 预设/全局）。
#[derive(Clone, Debug)]
pub struct EffectiveSchedule {
    pub model: String,
    pub preset: String,
    pub scope: ScheduleScope,
    pub strategy: RouteStrategy,
    pub nodes: Vec<String>,
    pub reverse_order: Vec<String>,
    pub reverse_disabled: Vec<String>,
    pub group_order: Vec<String>,
    pub group_disabled: Vec<String>,
    pub reverse_weights: HashMap<String, f64>,
    pub group_weights: HashMap<String, f64>,
    pub pin_group: Option<String>,
    pub pin_provider: Option<String>,
    pub lock: bool,
    pub combined_order: String,
    pub combined_mode: String,
    pub hedge_threshold_ms: u64,
    pub free_first: bool,
    pub affinity: String,
}

impl EffectiveSchedule {
    /// 是否手动锁定了某一侧（锁定后不走自动降级/回退）。
    pub fn locked(&self) -> bool {
        self.lock && (self.pin_group.is_some() || self.pin_provider.is_some())
    }
}

/// v0.2.594：内置预设套用时的合并模式 —— 对冲毫秒数 `hedge_ms > 0` 取 `"race"`（竞速对冲），
/// 否则（含 `0`）取 `"fallback"`（串行回落）。与旧内联
/// `if p.hedge_ms > 0 { "race" } else { "fallback" }` 逐字一致；纯比较无算术，`u64::MAX` 不溢出。
fn v594_combined_mode_for_hedge(hedge_ms: u64) -> &'static str {
    if hedge_ms > 0 {
        "race"
    } else {
        "fallback"
    }
}

/// v0.2.541：解析 `pin` 前缀 `group:` / `gid:`（分组）与 `provider:` / `rev:`（反向通道），
/// 前缀 ASCII 大小写无关，前缀与值首尾空白忽略；空值/未知前缀返回 `(None, None)`。
fn parse_pin(raw: &str) -> (Option<String>, Option<String>) {
    // v0.2.554：先把全角冒号 U+FF1A 归一为半角 ':'（中文输入法常把 `group：x` 打成全角），
    // 再按首个 ':' 拆。值里的 Unicode 字母/符号原样保留，ASCII 路径逐位不变。
    let normalized;
    let src = if raw.contains('\u{ff1a}') {
        normalized = raw.replace('\u{ff1a}', ":");
        normalized.as_str()
    } else {
        raw
    };
    let Some((kind, value)) = src.trim().split_once(':') else {
        return (None, None);
    };
    let value = value.trim();
    if value.is_empty() {
        return (None, None);
    }
    let kind = kind.trim();
    if kind.eq_ignore_ascii_case("group") || kind.eq_ignore_ascii_case("gid") {
        (Some(value.to_string()), None)
    } else if kind.eq_ignore_ascii_case("provider") || kind.eq_ignore_ascii_case("rev") {
        (None, Some(value.to_string()))
    } else {
        (None, None)
    }
}

/// 按模型名查表：精确 → 全小写 → 大小写无关（多个命中时按 key 字典序取最小，保证确定性）。
///
/// v0.2.559：以上三步都查不到、且 `key` 首尾带空白时，按 trim 后的模型名再走一遍
/// 同样的三步（`" gpt-5 "` 视作 `"gpt-5"`，大小写无关同样生效）。无首尾空白的
/// 常规输入与原逻辑逐位一致；纯空白不会把查询归一成空串去命中空 key。
fn ci_get<'a, V>(map: &'a HashMap<String, V>, key: &str) -> Option<&'a V> {
    fn lookup<'a, V>(map: &'a HashMap<String, V>, key: &str) -> Option<&'a V> {
        if let Some(v) = map.get(key) {
            return Some(v);
        }
        let lower = key.to_ascii_lowercase();
        if let Some(v) = map.get(&lower) {
            return Some(v);
        }
        map.iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(key))
            .min_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()))
            .map(|(_, v)| v)
    }
    if let Some(v) = lookup(map, key) {
        return Some(v);
    }
    let t = key.trim();
    if t.is_empty() || t == key {
        return None;
    }
    lookup(map, t)
}

impl RoutingPolicyConfig {
    /// 是否与出厂默认不同（决定要不要落盘 `routing_policy.json`）。
    ///
    /// 这里逐字段与 `Default` 比较，而不是写死字面量——默认值本身会调整
    /// （例如把 `free_first` 打开、把对冲上限从 0 改成 128 KiB），
    /// 写死字面量会让"用户什么都没改"被误判成"用户自定义过"。
    pub fn is_non_default(&self) -> bool {
        let d = Self::default();
        self.strategy != d.strategy
            || self.nodes != d.nodes
            || self.per_model != d.per_model
            || self.pseudo_stream != d.pseudo_stream
            || self.ttft_fallback_secs != d.ttft_fallback_secs
            || self.hedge_max_bytes != d.hedge_max_bytes
            || self.hedge_delay_ms != d.hedge_delay_ms
            || self.free_first != d.free_first
            || self.affinity != d.affinity
            || self.preset != d.preset
            || self.scope != d.scope
            || self.combined_order != d.combined_order
            || self.combined_mode != d.combined_mode
            || self.reverse_order != d.reverse_order
            || self.reverse_disabled != d.reverse_disabled
            || self.reverse_weights != d.reverse_weights
            || self.group_order != d.group_order
            || self.group_disabled != d.group_disabled
            || self.group_weights != d.group_weights
            || self.hedge_threshold_ms != d.hedge_threshold_ms
            || self.model_rules != d.model_rules
    }

    /// 套用内置预设（空 id = 仅重置调度相关字段，保留伪流式/对冲等传输参数）。
    pub fn apply_preset(&mut self, id: &str) -> bool {
        let pid = id.trim();
        if pid.is_empty() {
            let d = Self::default();
            self.preset = d.preset;
            self.scope = d.scope;
            self.strategy = d.strategy;
            self.nodes = d.nodes;
            self.reverse_order = d.reverse_order;
            self.group_order = d.group_order;
            self.free_first = d.free_first;
            self.affinity = d.affinity;
            self.combined_order = d.combined_order;
            self.combined_mode = d.combined_mode;
            self.hedge_threshold_ms = d.hedge_threshold_ms;
            return true;
        }
        let Some(p) = builtin_presets().into_iter().find(|p| p.id == pid) else {
            return false;
        };
        self.preset = p.id.clone();
        self.scope = p.scope;
        self.strategy = p.strategy;
        self.nodes = p.nodes.clone();
        self.reverse_order = p.reverse_order.clone();
        self.group_order = p.group_order.clone();
        self.free_first = p.free_first;
        self.affinity = p.affinity.clone();
        self.combined_order = p.combined_order.clone();
        self.hedge_threshold_ms = p.hedge_ms;
        // v0.2.594：合并模式改走纯函数 v594_combined_mode_for_hedge（常规逐字一致）。
        self.combined_mode = v594_combined_mode_for_hedge(p.hedge_ms).to_string();
        true
    }

    /// 解析某模型最终生效的调度：按模型规则 > 预设/全局，并展开 `per_model` / `nodes` 回退。
    pub fn effective_schedule(&self, model: &str) -> EffectiveSchedule {
        let rule = ci_get(&self.model_rules, model);
        let pin_raw = rule.map(|r| r.pin.as_str()).unwrap_or("");
        let (pin_group, pin_provider) = parse_pin(pin_raw);
        let mut nodes = Vec::new();
        if let Some(r) = rule {
            if !r.nodes.is_empty() {
                nodes = r.nodes.clone();
            }
        }
        if nodes.is_empty() {
            if let Some(chain) = ci_get(&self.per_model, model) {
                if !chain.is_empty() {
                    nodes = chain.clone();
                }
            }
        }
        if nodes.is_empty() {
            nodes = self.nodes.clone();
        }
        let reverse_order = match rule {
            Some(r) if !r.reverse_order.is_empty() => r.reverse_order.clone(),
            _ => self.reverse_order.clone(),
        };
        let group_order = match rule {
            Some(r) if !r.group_order.is_empty() => r.group_order.clone(),
            _ => self.group_order.clone(),
        };
        let affinity = match rule {
            Some(r) if !r.affinity.trim().is_empty() => r.affinity.trim().to_string(),
            _ => self.affinity.clone(),
        };
        if pin_group.is_some() || pin_provider.is_some() {
            // 兼容旧接口：pin 也写回 nodes 的首项由 relay 单独处理（不污染 nodes）
        }
        EffectiveSchedule {
            model: model.to_string(),
            preset: self.preset.clone(),
            scope: rule.and_then(|r| r.scope).unwrap_or(self.scope),
            strategy: rule.and_then(|r| r.strategy.clone()).unwrap_or_else(|| self.strategy.clone()),
            nodes,
            reverse_order,
            reverse_disabled: self.reverse_disabled.clone(),
            group_order,
            group_disabled: self.group_disabled.clone(),
            reverse_weights: self.reverse_weights.clone(),
            group_weights: self.group_weights.clone(),
            pin_group,
            pin_provider,
            lock: rule.map(|r| r.lock).unwrap_or(false),
            combined_order: self.combined_order.clone(),
            combined_mode: self.combined_mode.clone(),
            hedge_threshold_ms: self.hedge_threshold_ms,
            free_first: self.free_first,
            affinity,
        }
    }
}

pub struct RoutingPolicyStore {
    path: PathBuf,
    has_custom: AtomicBool,
    inner: RwLock<Option<RoutingPolicyConfig>>,
}

impl RoutingPolicyStore {
    pub fn open_lazy(cfg_dir: &Path) -> Self {
        let path = cfg_dir.join("routing_policy.json");
        let mut initial = None;
        let mut custom = false;
        if path.is_file() {
            match std::fs::read_to_string(&path) {
                Ok(raw) if raw.trim().is_empty() => {}
                // v0.2.565：容忍 Windows 记事本写入的 UTF-8 BOM（U+FEFF），只剥一层；
                // 无 BOM 的常规文件逐字节不变。
                Ok(raw) => match serde_json::from_str::<RoutingPolicyConfig>(
                    raw.strip_prefix('\u{feff}').unwrap_or(raw.as_str()),
                ) {
                    Ok(cfg) => {
                        if cfg.is_non_default() {
                            custom = true;
                            initial = Some(cfg);
                        }
                    }
                    Err(e) => {
                        // 解析失败按「默认策略」启动，但先留证：否则用户之后保存任意
                        // 自定义策略，默认值就把原文件整份盖掉，无从恢复。
                        let _ = gw_runtime::registry::stash_corrupt(&path, raw.as_bytes());
                        eprintln!("[routing_policy] routing_policy.json 解析失败，按默认策略启动: {e}");
                    }
                },
                Err(e) => eprintln!("[routing_policy] 读取 {} 失败: {e}", path.display()),
            }
        }
        Self {
            path,
            has_custom: AtomicBool::new(custom),
            inner: RwLock::new(initial),
        }
    }

    #[inline]
    pub fn has_custom(&self) -> bool {
        self.has_custom.load(Ordering::Relaxed)
    }

    pub fn get(&self) -> RoutingPolicyConfig {
        if let Some(c) = self.inner.read().as_ref() {
            return c.clone();
        }
        if self.path.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&self.path) {
                // v0.2.565：与 `open_lazy` 同口径剥一层 UTF-8 BOM。
                let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw.as_str());
                if let Ok(cfg) = serde_json::from_str::<RoutingPolicyConfig>(raw) {
                    return cfg;
                }
            }
        }
        RoutingPolicyConfig::default()
    }

    pub fn save(&self, cfg: RoutingPolicyConfig) -> Result<(), String> {
        let custom = cfg.is_non_default();
        if let Some(p) = self.path.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        if custom {
            let text = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
            gw_runtime::registry::atomic_write(&self.path, text.as_bytes())
                .map_err(|e| format!("保存 routing_policy.json 失败: {e}"))?;
        } else if self.path.exists() {
            let _ = std::fs::remove_file(&self.path);
        }
        self.has_custom.store(custom, Ordering::Release);
        *self.inner.write() = if custom { Some(cfg) } else { None };
        Ok(())
    }

    /// 展开当前模型应当按序尝试的节点链（未配置时返回空切片，直走原 `picker`）。
    pub fn chain_for_model(&self, model: &str) -> Vec<String> {
        if !self.has_custom() {
            return Vec::new();
        }
        let guard = self.inner.read();
        let Some(cfg) = guard.as_ref() else {
            return Vec::new();
        };
        if let Some(chain) = ci_get(&cfg.per_model, model) {
            if !chain.is_empty() {
                return chain.clone();
            }
        }
        cfg.nodes.clone()
    }
}

/// 合并同一批节点去重并展开 `auto` 兜底标记。
pub fn expand_node_order(chain: &[String], available: &[String]) -> Vec<String> {
    if chain.is_empty() {
        return available.to_vec();
    }
    let avail_set: HashSet<&str> = available.iter().map(String::as_str).collect();
    let mut out = Vec::with_capacity(available.len());
    let mut seen = HashSet::new();
    let mut auto_idx: Option<usize> = None;
    for node in chain {
        if node.eq_ignore_ascii_case("auto") {
            if auto_idx.is_none() {
                auto_idx = Some(out.len());
            }
            continue;
        }
        if avail_set.contains(node.as_str()) && seen.insert(node.clone()) {
            out.push(node.clone());
        }
    }
    if let Some(pos) = auto_idx {
        // `available` 来自外部清单，可能带重复项；补进 `auto` 位置时也按原顺序去重。
        let mut rest_seen: HashSet<&str> = HashSet::new();
        let mut rest: Vec<String> = Vec::new();
        for a in available {
            let s = a.as_str();
            if !seen.contains(s) && rest_seen.insert(s) {
                rest.push(a.clone());
            }
        }
        out.splice(pos..pos, rest);
    }
    out
}

fn re_antml_invoke() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r#"(?s)<(?:antml:)?invoke\s+name=["']([^"']+)["'][^>]*>(.*?)</(?:antml:)?invoke>"#)
            .expect("antml invoke regex")
    })
}

fn re_antml_param() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r#"(?s)<parameter\s+name=["']([^"']+)["'][^>]*>(.*?)</parameter>"#)
            .expect("antml param regex")
    })
}

/// v0.2.652：`rescue_antml_text_tool_calls` 的正文早退条件
/// `!text.contains("<invoke") && !text.contains("<antml:invoke")` 抽成纯函数。
/// 任一 ASCII 子串（区分大小写）出现即返回 false；空串/无标记文本返回 true。
pub fn v652_antml_text_missing_invoke(text: &str) -> bool {
    !text.contains("<invoke") && !text.contains("<antml:invoke")
}

/// P4 边角修复（对齐 `responses_compat.py`）：当少数中转站在回复正文里吐出文本态 `<invoke>` 标签时，
/// 转换为标准 OpenAI `message.tool_calls` 并清空冗余 XML 块，避免 Codex / Claude 客户端丢工具调用。
pub fn rescue_antml_text_tool_calls(chat_resp: &mut Value) -> bool {
    let Some(msg) = chat_resp.pointer_mut("/choices/0/message") else {
        return false;
    };
    if msg
        .get("tool_calls")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
    {
        return false;
    }
    let Some(text) = msg.get("content").and_then(Value::as_str).map(str::to_string) else {
        return false;
    };
    // v0.2.652：早退判定改走纯函数 v652_antml_text_missing_invoke。
    if v652_antml_text_missing_invoke(&text) {
        return false;
    }
    let mut tool_calls = Vec::new();
    for (idx, caps) in re_antml_invoke().captures_iter(&text).enumerate() {
        let name = caps[1].trim();
        // v0.2.554：模型偶尔在函数名两侧套反引号/引号，如 name="`read_file`"；
        // 去掉一层成对包裹（剥完为空仍走下方跳过），普通名字逐位不变。
        let name = ["`", "\"", "'"]
            .iter()
            .copied()
            .find_map(|q| name.strip_prefix(q).and_then(|r| r.strip_suffix(q)))
            .unwrap_or(name);
        // 正则 `[^"']+` 允许纯空白名字（如 `name=" "`）；空函数名会被上游 400 拒绝，
        // 跳过而不是塞进 tool_calls。
        if name.is_empty() {
            continue;
        }
        let inner = &caps[2];
        let mut params = serde_json::Map::new();
        for pc in re_antml_param().captures_iter(inner) {
            let k = pc[1].trim().to_string();
            let raw_v = pc[2].trim();
            let v = serde_json::from_str::<Value>(raw_v).unwrap_or_else(|_| Value::String(raw_v.to_string()));
            params.insert(k, v);
        }
        let args_val = if params.len() == 1 && params.contains_key("json") {
            params.get("json").cloned().unwrap_or(Value::Object(params))
        } else {
            Value::Object(params)
        };
        let args_str = match args_val {
            Value::String(s) => s,
            other => other.to_string(),
        };
        tool_calls.push(json!({
            "id": format!("call_antml_{idx}"),
            "type": "function",
            "function": {
                "name": name,
                "arguments": args_str,
            }
        }));
    }
    if tool_calls.is_empty() {
        return false;
    }
    let stripped = re_antml_invoke().replace_all(&text, "").trim().to_string();
    msg["tool_calls"] = Value::Array(tool_calls);
    msg["content"] = if stripped.is_empty() {
        Value::Null
    } else {
        Value::String(stripped)
    };
    if let Some(choice) = chat_resp.pointer_mut("/choices/0") {
        choice["finish_reason"] = json!("tool_calls");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazy_routing_policy_defaults_to_none_until_customized() {
        let dir = std::env::temp_dir().join("gw_rp_test_lazy");
        let _ = std::fs::remove_dir_all(&dir);
        let store = RoutingPolicyStore::open_lazy(&dir);
        assert!(!store.has_custom());
        assert!(store.inner.read().is_none());

        let mut cfg = RoutingPolicyConfig::default();
        cfg.nodes = vec!["trae".into(), "auto".into(), "workbuddy".into()];
        store.save(cfg).unwrap();
        assert!(store.has_custom());
        let expanded = expand_node_order(&store.chain_for_model("m"), &["wb2".into(), "trae".into(), "workbuddy".into()]);
        assert_eq!(expanded, vec!["trae", "wb2", "workbuddy"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_routing_policy_is_stashed_before_defaulting() {
        let dir = std::env::temp_dir().join("gw_rp_test_corrupt");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("routing_policy.json");
        let broken = br#"{"nodes": ["trae", "#;
        std::fs::write(&path, broken).unwrap();

        let store = RoutingPolicyStore::open_lazy(&dir);
        // 读侧仍按默认策略工作（不能因为一个坏文件就起不来）
        assert!(!store.has_custom());

        // 但原件必须留证：否则之后 save() 会把默认值盖上去，用户无从恢复
        let stashed: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("corrupt"))
            .collect();
        assert_eq!(stashed.len(), 1, "必须留一份 corrupt 副本");
        assert_eq!(std::fs::read(stashed[0].path()).unwrap(), broken);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rescue_antml_parses_invoke_blocks() {
        let mut resp = json!({
            "choices": [{
                "finish_reason": "stop",
                "message": {
                    "role": "assistant",
                    "content": "thinking...\n<antml:invoke name=\"read_file\"><parameter name=\"path\">/tmp/a</parameter></antml:invoke>"
                }
            }]
        });
        assert!(rescue_antml_text_tool_calls(&mut resp));
        assert_eq!(resp["choices"][0]["finish_reason"], "tool_calls");
        assert_eq!(
            resp["choices"][0]["message"]["tool_calls"][0]["function"]["name"],
            "read_file"
        );
    }

    #[test]
    fn rescue_antml_text_skips_blank_function_names() {
        // 只有空白名字：不产生 tool_calls，也不改正文 / finish_reason。
        let mut blank = json!({
            "choices": [{
                "finish_reason": "stop",
                "message": {
                    "role": "assistant",
                    "content": "x <invoke name=\"  \"></invoke>"
                }
            }]
        });
        assert!(!rescue_antml_text_tool_calls(&mut blank));
        assert_eq!(blank["choices"][0]["finish_reason"], "stop");
        assert!(blank["choices"][0]["message"].get("tool_calls").is_none());

        // 空白名字与合法名字混在一起：只保留合法的那一条。
        let mut mixed = json!({
            "choices": [{
                "finish_reason": "stop",
                "message": {
                    "role": "assistant",
                    "content": "<invoke name=\" \"></invoke> <invoke name=\"read_file\"><parameter name=\"path\">/tmp/a</parameter></invoke>"
                }
            }]
        });
        assert!(rescue_antml_text_tool_calls(&mut mixed));
        let calls = mixed["choices"][0]["message"]["tool_calls"]
            .as_array()
            .expect("tool_calls");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0]["function"]["name"], "read_file");
    }

    #[test]
    fn model_rules_and_chains_match_mixed_case_keys_deterministically() {
        let mut cfg = RoutingPolicyConfig::default();
        let mut rule = ModelSchedule::default();
        rule.nodes = vec!["from-mixed".to_string()];
        rule.pin = "group:G-Mixed".to_string();
        cfg.model_rules.insert("GPT-5".to_string(), rule);
        let eff = cfg.effective_schedule("gpt-5");
        assert_eq!(eff.nodes, vec!["from-mixed".to_string()]);
        assert_eq!(eff.pin_group.as_deref(), Some("G-Mixed"));

        cfg.per_model
            .insert("Claude-Sonnet".to_string(), vec!["n1".to_string()]);
        let eff2 = cfg.effective_schedule("claude-sonnet");
        assert_eq!(eff2.nodes, vec!["n1".to_string()]);

        // 两个 key 仅大小写不同、查询串与两者都不精确相等且不是全小写：
        // 回退到大小写无关匹配，并按 key 字典序稳定取最小（"FOO-BAR" < "Foo-Bar"）。
        let mut cfg2 = RoutingPolicyConfig::default();
        cfg2.model_rules.insert(
            "Foo-Bar".to_string(),
            ModelSchedule { affinity: "mixed-key".to_string(), ..Default::default() },
        );
        cfg2.model_rules.insert(
            "FOO-BAR".to_string(),
            ModelSchedule { affinity: "all-caps-key".to_string(), ..Default::default() },
        );
        let eff3 = cfg2.effective_schedule("foo-bar");
        assert_eq!(eff3.affinity, "all-caps-key");

        // 精确命中永远优先于大小写无关回退。
        let eff4 = cfg2.effective_schedule("Foo-Bar");
        assert_eq!(eff4.affinity, "mixed-key");
    }

    #[test]
    fn expand_node_order_dedups_available_when_splicing_auto() {
        let chain = vec!["auto".to_string(), "b".to_string()];
        let avail = vec![
            "a".to_string(),
            "a".to_string(),
            "b".to_string(),
            "c".to_string(),
            "c".to_string(),
        ];
        let out = expand_node_order(&chain, &avail);
        assert_eq!(out, vec!["a", "c", "b"]);
        // 没有 auto 时保持原语义：只留链里且 available 中存在的项，去重且保持链顺序。
        let out2 = expand_node_order(&["b".into(), "b".into(), "x".into()], &avail);
        assert_eq!(out2, vec!["b"]);
    }

    // ---------- v0.2.541：pin 前缀大小写无关与空白容忍 ----------

    #[test]
    fn v541_pin_prefix_is_ascii_case_insensitive_and_trims_whitespace() {
        // 原有小写写法结果逐字节不变。
        assert_eq!(
            parse_pin("group:G-Mixed"),
            (Some("G-Mixed".to_string()), None)
        );
        assert_eq!(parse_pin("gid:g3"), (Some("g3".to_string()), None));
        assert_eq!(parse_pin("provider:P1"), (None, Some("P1".to_string())));
        assert_eq!(parse_pin("rev:p2"), (None, Some("p2".to_string())));

        // 大写/混合大小写前缀与值两侧空白均归一化，值本身大小写保存。
        assert_eq!(
            parse_pin("  GROUP :  G-WS  "),
            (Some("G-WS".to_string()), None)
        );
        assert_eq!(parse_pin("GiD:g4"), (Some("g4".to_string()), None));
        assert_eq!(
            parse_pin("\tProvider:\tP-9  "),
            (None, Some("P-9".to_string()))
        );
        assert_eq!(parse_pin("REV: p2"), (None, Some("p2".to_string())));

        // 空值 / 未知前缀 / 无冒号一律不锁定，且不会泄漏半截值。
        assert_eq!(parse_pin(""), (None, None));
        assert_eq!(parse_pin("   "), (None, None));
        assert_eq!(parse_pin("group:"), (None, None));
        assert_eq!(parse_pin("GID:   "), (None, None));
        assert_eq!(parse_pin("provider: \t "), (None, None));
        assert_eq!(parse_pin("groupx:G"), (None, None));
        assert_eq!(parse_pin("Group"), (None, None));
        assert_eq!(parse_pin("other:G"), (None, None));
        // 值里出现的冒号保留（只按首个 ':' 切前缀）。
        assert_eq!(
            parse_pin("group:a:b"),
            (Some("a:b".to_string()), None)
        );

        // 走 effective_schedule 全链路：大写前缀 + 空白 → 锁定目标正确，locked() 为 true。
        let mut cfg = RoutingPolicyConfig::default();
        cfg.model_rules.insert(
            "M-Pin".to_string(),
            ModelSchedule {
                pin: "  GROUP : G-Pin  ".to_string(),
                lock: true,
                ..Default::default()
            },
        );
        let eff = cfg.effective_schedule("m-pin");
        assert_eq!(eff.pin_group.as_deref(), Some("G-Pin"));
        assert_eq!(eff.pin_provider, None);
        assert!(eff.locked());

        cfg.model_rules.insert(
            "M-Pin".to_string(),
            ModelSchedule {
                pin: "REV: Provider-X".to_string(),
                lock: true,
                ..Default::default()
            },
        );
        let eff2 = cfg.effective_schedule("m-pin");
        assert_eq!(eff2.pin_group, None);
        assert_eq!(eff2.pin_provider.as_deref(), Some("Provider-X"));
        assert!(eff2.locked());
    }
    // ---------- v0.2.554：parse_pin 全角冒号归一 + antml 函数名引号/反引号剥壳 ----------

    #[test]
    fn v554_parse_pin_normalizes_fullwidth_colon_and_keeps_ascii() {
        // 全角冒号 U+FF1A 视作 ':'，其余值原样。
        assert_eq!(
            parse_pin("group\u{ff1a}G-Quan"),
            (Some("G-Quan".to_string()), None)
        );
        assert_eq!(
            parse_pin("  REV \u{ff1a} Provider-X  "),
            (None, Some("Provider-X".to_string()))
        );
        // 原本能解析的 ASCII 输入结果逐位不变。
        assert_eq!(
            parse_pin("group:G-Mixed"),
            (Some("G-Mixed".to_string()), None)
        );
        // 不含冒号（含全角以外的字符）仍返回空。
        assert_eq!(parse_pin("group\u{3002}G"), (None, None));
        assert_eq!(parse_pin("\u{ff1a}"), (None, None));
    }

    #[test]
    fn v554_rescue_antml_strips_wrapping_quotes_from_function_name() {
        let mut resp = json!({
            "choices": [{
                "finish_reason": "stop",
                "message": {
                    "role": "assistant",
                    "content": "<invoke name=\"`read_file`\"><parameter name=\"path\">/tmp/a</parameter></invoke>"
                }
            }]
        });
        assert!(rescue_antml_text_tool_calls(&mut resp));
        assert_eq!(
            resp["choices"][0]["message"]["tool_calls"][0]["function"]["name"],
            "read_file"
        );
        // 普通名字不受影响。
        let mut plain = json!({
            "choices": [{
                "finish_reason": "stop",
                "message": {
                    "role": "assistant",
                    "content": "<invoke name=\"read_file\"><parameter name=\"path\">/tmp/b</parameter></invoke>"
                }
            }]
        });
        assert!(rescue_antml_text_tool_calls(&mut plain));
        assert_eq!(
            plain["choices"][0]["message"]["tool_calls"][0]["function"]["name"],
            "read_file"
        );
        // 只剥一层；`""` 或成对反引号剥完为空被跳过。
        let mut empty = json!({
            "choices": [{
                "finish_reason": "stop",
                "message": {
                    "role": "assistant",
                    "content": "<invoke name=\"``\"></invoke>"
                }
            }]
        });
        assert!(!rescue_antml_text_tool_calls(&mut empty));
    }

    // ---------- v0.2.559：ci_get（模型规则 / per_model 查表）对模型名首尾空白做加性归一 ----------

    #[test]
    fn v559_ci_get_trims_model_whitespace_on_miss_and_keeps_exact_match() {
        let mut map: HashMap<String, &'static str> = HashMap::new();
        map.insert("gpt-5".to_string(), "exact-lower");
        map.insert("Claude-Sonnet".to_string(), "mixed-case");
        map.insert(" x ".to_string(), "padded-key");

        // 常规输入（无首尾空白）：精确 → 全小写 → 大小写无关三步口径与改动前逐字节一致。
        assert_eq!(ci_get(&map, "gpt-5"), Some(&"exact-lower"));
        assert_eq!(ci_get(&map, "GPT-5"), Some(&"exact-lower"));
        assert_eq!(ci_get(&map, "claude-sonnet"), Some(&"mixed-case"));
        assert_eq!(ci_get(&map, "CLAUDE-SONNET"), Some(&"mixed-case"));
        assert_eq!(ci_get(&map, "missing"), None);
        assert_eq!(ci_get(&map, ""), None);
        // 新增：首尾空白 / 制表符 / 换行在前三步查不到时按 trim 后模型名归一。
        assert_eq!(ci_get(&map, " gpt-5 "), Some(&"exact-lower"));
        assert_eq!(ci_get(&map, "\tgpt-5\n"), Some(&"exact-lower"));
        assert_eq!(ci_get(&map, "  Claude-Sonnet  "), Some(&"mixed-case"));
        assert_eq!(ci_get(&map, "  CLAUDE-SONNET "), Some(&"mixed-case"));
        // 精确命中优先：带空白的 key 自身存在时原样命中，绝不被 trim 后的同名 key 抢走。
        assert_eq!(ci_get(&map, " x "), Some(&"padded-key"));
        // 纯空白视作缺失，不会 trim 成空串误命中；查不到的名字也不因空白变成别的 key。
        for blank in [" ", "   ", "\t", "\r\n"] {
            assert_eq!(ci_get(&map, blank), None, "{blank:?}");
        }
        assert_eq!(ci_get(&map, "  missing  "), None);

        // 走 effective_schedule 全链路：带首尾空白的模型名同样命中规则里的 nodes / pin。
        let mut cfg = RoutingPolicyConfig::default();
        let mut rule = ModelSchedule::default();
        rule.nodes = vec!["from-mixed".to_string()];
        rule.pin = "group:G-Mixed".to_string();
        rule.lock = true;
        cfg.model_rules.insert("GPT-5".to_string(), rule);
        cfg.per_model.insert("Claude-Sonnet".to_string(), vec!["n1".to_string()]);
        let eff = cfg.effective_schedule("  gpt-5  ");
        assert_eq!(eff.nodes, vec!["from-mixed".to_string()]);
        assert_eq!(eff.pin_group.as_deref(), Some("G-Mixed"));
        let eff2 = cfg.effective_schedule("  claude-sonnet \t");
        assert_eq!(eff2.nodes, vec!["n1".to_string()]);
        // 正常无空白写法仍然逐位一致。
        let eff3 = cfg.effective_schedule("gpt-5");
        assert_eq!(eff3.nodes, vec!["from-mixed".to_string()]);
        assert_eq!(eff3.pin_group.as_deref(), Some("G-Mixed"));
    }

    // ---------- v0.2.565：routing_policy.json 读取容忍 UTF-8 BOM（open_lazy / get） ----------

    #[test]
    fn v565_routing_policy_store_strips_utf8_bom_for_open_lazy_and_get() {
        let dir = std::env::temp_dir().join(format!("gw_rp_v565_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("routing_policy.json");
        let body = r#"{"nodes":["trae","auto"]}"#;

        // 带 U+FEFF 的合法 JSON：旧实现解析失败并落 corrupt 副本；现在识别为自定义配置。
        std::fs::write(&path, format!("\u{feff}{body}")).unwrap();
        let store = RoutingPolicyStore::open_lazy(&dir);
        assert!(store.has_custom());
        assert_eq!(
            store.chain_for_model("m"),
            vec!["trae".to_string(), "auto".to_string()]
        );
        let expanded = expand_node_order(
            &store.chain_for_model("m"),
            &["wb2".into(), "trae".into(), "workbuddy".into()],
        );
        assert_eq!(expanded, vec!["trae", "wb2", "workbuddy"]);
        let corrupt = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("corrupt"))
            .count();
        assert_eq!(corrupt, 0, "BOM 文件不应再被当作损坏文件另存");

        // 无 BOM 的常规文件与改动前逐字节一致。
        std::fs::write(&path, body).unwrap();
        let plain = RoutingPolicyStore::open_lazy(&dir);
        assert!(plain.has_custom());
        assert_eq!(
            plain.chain_for_model("m"),
            vec!["trae".to_string(), "auto".to_string()]
        );

        // `get` 读路径（无缓存）同样剥一层 BOM：无 BOM / 带 BOM 结果一致。
        let core = RoutingPolicyStore {
            path: path.clone(),
            has_custom: AtomicBool::new(false),
            inner: RwLock::new(None),
        };
        assert_eq!(
            core.get().nodes,
            vec!["trae".to_string(), "auto".to_string()]
        );
        std::fs::write(&path, format!("\u{feff}{body}")).unwrap();
        assert_eq!(
            core.get().nodes,
            vec!["trae".to_string(), "auto".to_string()]
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.594：apply_preset 合并模式抽成纯函数 v594_combined_mode_for_hedge ----------

    #[test]
    fn v594_combined_mode_for_hedge_branches() {
        // 手算：hedge_ms > 0 → "race"；hedge_ms == 0 → "fallback"。
        assert_eq!(v594_combined_mode_for_hedge(0), "fallback");
        assert_eq!(v594_combined_mode_for_hedge(1), "race");
        assert_eq!(v594_combined_mode_for_hedge(800), "race");
        assert_eq!(v594_combined_mode_for_hedge(3000), "race");
        // 与旧内联式 `if h > 0 { "race" } else { "fallback" }` 逐值一致。
        for h in [0u64, 1, 2, 799, 800, 2999, 3000, 60_000] {
            let old = if h > 0 { "race" } else { "fallback" };
            assert_eq!(v594_combined_mode_for_hedge(h), old);
        }
        // 退化边界：u64::MAX 仍判为对冲开启（"race"），纯比较不溢出。
        assert_eq!(v594_combined_mode_for_hedge(u64::MAX), "race");
    }

    // ---------- v0.2.652：antml 正文早退条件纯函数 ----------
    #[test]
    fn v652_antml_text_missing_invoke_matches_inline_and_edges() {
        use super::v652_antml_text_missing_invoke;
        // 空串 / 普通文本：无标记，返回 true。
        assert!(v652_antml_text_missing_invoke(""));
        assert!(v652_antml_text_missing_invoke("plain text"));
        // 任一标记出现（含前缀不全串）即 false。
        assert!(!v652_antml_text_missing_invoke("<invoke"));
        assert!(!v652_antml_text_missing_invoke("<invoke name=\"x\">"));
        assert!(!v652_antml_text_missing_invoke("<antml:invoke name=\"x\">"));
        assert!(!v652_antml_text_missing_invoke("a<invoke b<antml:invoke"));
        assert!(!v652_antml_text_missing_invoke("<antml:invokex"));
        // 大小写敏感、拼写残缺、非开标签均不算。
        assert!(v652_antml_text_missing_invoke("<invok"));
        assert!(v652_antml_text_missing_invoke("<INVOKE"));
        assert!(v652_antml_text_missing_invoke("< invoke"));
        assert!(v652_antml_text_missing_invoke("x</invoke>"));
        assert!(v652_antml_text_missing_invoke("<antml:invo"));
        // 与旧内联表达式逐值一致。
        let cases = [
            "",
            "plain",
            "<invoke",
            "<invoke name=\"x\">",
            "<antml:invoke>",
            "<invok",
            "<INVOKE",
            "x</invoke>",
            "<antml:invo",
            "a<invoke b<antml:invoke",
        ];
        for t in cases {
            let old = !t.contains("<invoke") && !t.contains("<antml:invoke");
            assert_eq!(v652_antml_text_missing_invoke(t), old, "t={t}");
        }
        // json 数值/布尔放进对象里取字段。
        let obj = json!({
            "none": v652_antml_text_missing_invoke(""),
            "has": v652_antml_text_missing_invoke("<invoke>")
        });
        assert_eq!(obj["none"].as_bool(), Some(true));
        assert_eq!(obj["has"].as_bool(), Some(false));
    }
}

#[cfg(test)]
mod v666_tests {
    use super::*;

    // ---- v0.2.666：free_first 默认开启 / 预设 / 模型覆盖 / effective_schedule 透传 ----
    #[test]
    fn v666_free_first_default_preset_and_effective_schedule() {
        // 默认开启，且不算"非默认自定义"。
        let d = RoutingPolicyConfig::default();
        assert!(d.free_first);
        assert!(!d.is_non_default());

        // 关闭 free_first 视为非默认，并能在 JSON 往返中保留。
        let mut off = RoutingPolicyConfig::default();
        off.free_first = false;
        assert!(off.is_non_default());
        let raw = serde_json::to_string(&off).unwrap();
        let back: RoutingPolicyConfig = serde_json::from_str(&raw).unwrap();
        assert!(!back.free_first);

        // 空预设重置回默认（free_first=true）。
        let mut cfg = RoutingPolicyConfig::default();
        cfg.free_first = false;
        assert!(cfg.apply_preset(""));
        assert!(cfg.free_first, "空预设重置应恢复 free_first 默认 true");

        // 内置预设：记录各预设的 free_first 值，并验证套用后生效。
        let presets = builtin_presets();
        assert!(!presets.is_empty());
        for p in &presets {
            let mut c = RoutingPolicyConfig::default();
            c.free_first = !p.free_first;
            assert!(c.apply_preset(&p.id), "预设 {} 应可套用", p.id);
            assert_eq!(c.free_first, p.free_first, "预设 {} free_first", p.id);
            assert_eq!(c.preset, p.id);
        }

        // effective_schedule 原样透传 free_first（含模型级覆盖不改该字段）。
        let mut pol = RoutingPolicyConfig::default();
        pol.free_first = false;
        let eff = pol.effective_schedule("gpt-4o");
        assert!(!eff.free_first);
        pol.free_first = true;
        let eff2 = pol.effective_schedule("gpt-4o");
        assert!(eff2.free_first);
    }
}
