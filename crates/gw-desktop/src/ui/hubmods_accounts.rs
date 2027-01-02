//! v0.2.679：账号 / 冷却 / 签到 / 运维类自包含 egui 模块库（供 `ui.rs` 声明 `mod hubmods_accounts;` 后调用）。
//!
//! 设计约束：
//! - 只读渲染：不直接发网络请求、不写配置、不触碰后端状态；常用运维交互只通过 `HmRenderOut.action`
//!   把调用方需要执行的动作交还给上层。
//! - 全量数据先由 `hmacct_build_input`（或调用方自行构造 `HmAccountInput`）归一，模块渲染只消费结构体；
//!   `8787` 网关账号与反代账号、普通签到与反代签到、gateway 今日调用与 relay 今日调用严格分池，不混算。
//! - 四种尺寸 `HmSize::{S, M, L, XL}` 各自独立排版（不同字号 / 内边距 / 列数 / 信息层级），并按可用宽度
//!   自适应收窄（降低 KPI 列数、缩进内边距、隐藏次要列并用省略号截断）。
//! - 所有交互 Id 通过 `push_id("hmacct_…")` 与 `("hmacct_…", idx)` 生成稳定前缀；不调用 `request_repaint`，
//!   不使用动画缓动，因此空闲时不会引入新的常驻重绘。
//! - 配色全部来自 `Colors` 语义色与 `pt::mix / pt::a / col.dark` 分支，浅色 / 深色主题自洽。

use super::*;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use serde_json::Value;

/// 本模块所有 egui Id 的统一前缀。
pub const HMACCT_ID_PREFIX: &str = "hmacct_";

// ============================================================================
// 尺寸 / 布局（纯函数）
// ============================================================================

/// 模块展示尺寸档位。每个模块按 S / M / L / XL 采用不同排版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HmSize {
    S,
    M,
    L,
    XL,
}

impl HmSize {
    pub const ALL: [HmSize; 4] = [HmSize::S, HmSize::M, HmSize::L, HmSize::XL];

    pub fn key(self) -> &'static str {
        match self {
            HmSize::S => "S",
            HmSize::M => "M",
            HmSize::L => "L",
            HmSize::XL => "XL",
        }
    }

    /// 按可用宽度推荐档位（非有限 / 极窄归 S）。
    pub fn from_width(w: f32) -> HmSize {
        if !w.is_finite() || w < 280.0 {
            HmSize::S
        } else if w < 480.0 {
            HmSize::M
        } else if w < 780.0 {
            HmSize::L
        } else {
            HmSize::XL
        }
    }
}

/// 单个模块本次渲染的布局尺寸（由 `HmSize` 与可用宽度共同决定）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HmLayout {
    pub size: HmSize,
    /// 实际可用宽度（非有限归 0）。
    pub width: f32,
    /// 窄宽模式：收紧内边距、KPI 列数、行数并隐藏次要列。
    pub narrow: bool,
    pub pad: f32,
    pub gap: f32,
    pub title_sz: f32,
    pub body_sz: f32,
    pub small_sz: f32,
    pub kpi_sz: f32,
    pub cols: usize,
    pub row_h: f32,
    pub show_secondary: bool,
    pub max_rows: usize,
}

/// 按档位与可用宽度计算布局。S/M/L/XL 各自不同；宽度不足时自动降级为窄宽排版。
pub fn hmacct_layout(size: HmSize, available_width: f32) -> HmLayout {
    let width = if available_width.is_finite() {
        available_width.max(0.0)
    } else {
        0.0
    };
    let (mut pad, mut gap, title_sz, body_sz, small_sz, kpi_sz, mut cols, row_h, secondary, mut max_rows): (
        f32, f32, f32, f32, f32, f32, usize, f32, bool, usize,
    ) = match size {
            HmSize::S => (10.0, 6.0, 12.5, 11.5, 10.0, 17.0, 2usize, 24.0, false, 3usize),
            HmSize::M => (12.0, 8.0, 14.0, 12.0, 10.5, 20.0, 4usize, 28.0, true, 5usize),
            HmSize::L => (16.0, 10.0, 15.5, 12.5, 11.0, 24.0, 6usize, 32.0, true, 7usize),
            HmSize::XL => (20.0, 12.0, 17.5, 13.5, 11.5, 28.0, 8usize, 36.0, true, 10usize),
        };
    let mut narrow = width < 380.0;
    if narrow {
        pad = (pad * 0.68).max(6.0);
        gap = (gap * 0.75).max(4.0);
        cols = 2;
        max_rows = max_rows.min(4);
    }
    if width < 230.0 {
        narrow = true;
        cols = 1;
        pad = pad.min(7.0);
        max_rows = max_rows.min(3);
    }
    let show_secondary = secondary && !narrow && width >= 420.0;
    HmLayout {
        size,
        width,
        narrow,
        pad,
        gap,
        title_sz,
        body_sz,
        small_sz,
        kpi_sz,
        cols: cols.max(1),
        row_h,
        show_secondary,
        max_rows: max_rows.max(1),
    }
}

// ============================================================================
// 通用纯函数：百分比 / 冷却 / 脱敏 / 金额 / 文本截断
// ============================================================================

/// 占比百分比：分母为 0 / 非有限或结果非有限归 0，夹到 [0, 100]。
pub fn hmacct_pct(part: u64, total: u64) -> f64 {
    if total == 0 {
        return 0.0;
    }
    let p = (part.min(total) as f64) * 100.0 / (total as f64);
    if p.is_finite() {
        p.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

/// 冷却秒数清洗：非有限或 ≤ 0 归 0，其余保持有限正值。
pub fn hmacct_sanitize_secs(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        0.0
    }
}

/// 按快照时间扣减后的剩余冷却秒数。快照时间与当前时间均有限且当前更晚时扣减经过秒数，夹到 ≥ 0。
pub fn hmacct_effective_cool(raw: f64, snapshot_s: Option<f64>, now_s: f64) -> f64 {
    let s = hmacct_sanitize_secs(raw);
    if s <= 0.0 {
        return 0.0;
    }
    if let Some(snap) = snapshot_s {
        if snap.is_finite() && now_s.is_finite() && now_s > snap {
            let elapsed = now_s - snap;
            if elapsed.is_finite() && elapsed > 0.0 {
                return (s - elapsed).max(0.0);
            }
        }
    }
    s
}

/// 冷却倒计时文案（纯逻辑）：
/// - ≤ 2s 按 0.1s 精度（正数至少显示 `0.1s`）；
/// - 2s < s ≤ 9999s 按整数秒；
/// - > 9999s 显示 `>9999s`；
/// - 非有限 / ≤ 0 显示 `0s`。
pub fn hmacct_fmt_cooldown(secs: f64) -> String {
    let s = hmacct_sanitize_secs(secs);
    if s <= 0.0 {
        return "0s".to_string();
    }
    if s <= 2.0 {
        let r = (s * 10.0).round() / 10.0;
        if !r.is_finite() || r < 0.1 {
            "0.1s".to_string()
        } else {
            format!("{r:.1}s")
        }
    } else if s <= 9999.0 {
        format!("{s:.0}s")
    } else {
        ">9999s".to_string()
    }
}

/// 2s 递增冷却标识：≤ 2s 的正冷却展示「2s 递增」提示（0.1s 步进），其余按秒级 / 超长 / 无冷却区分。
pub fn hmacct_short_cooldown_tag(secs: f64) -> &'static str {
    let s = hmacct_sanitize_secs(secs);
    if s <= 0.0 {
        "—"
    } else if s <= 2.0 {
        "2s 递增"
    } else if s <= 9999.0 {
        "秒级"
    } else {
        "超长"
    }
}

/// 商汤 / sensenova 识别：大小写不敏感匹配 sensenova，或包含中文「商汤」。
pub fn hmacct_is_sensenova(text: &str) -> bool {
    if text.contains("商汤") {
        return true;
    }
    text.to_lowercase().contains("sensenova")
}

/// 账号名脱敏（按 Unicode 字符切分，中文 / emoji 安全），空串回落「—」。
pub fn hmacct_mask_name(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() {
        return "—".to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    if n <= 2 {
        return format!("{}***", chars[0]);
    }
    if n <= 5 {
        return format!("{}***{}", chars[0], chars[n - 1]);
    }
    let keep = if n <= 10 { 2 } else { 3 };
    let head: String = chars[..keep].iter().collect();
    let tail: String = chars[n - keep..].iter().collect();
    format!("{head}***{tail}")
}

/// 按 Unicode 字符数截断，超长补「…」；空串保持空串。
pub fn hmacct_trunc(s: &str, max_chars: usize) -> String {
    let n = s.chars().count();
    if n <= max_chars {
        return s.to_string();
    }
    if max_chars == 0 {
        return String::new();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn hm_group_whole(mut whole: i64) -> String {
    let neg = whole < 0;
    if neg {
        whole = -whole;
    }
    let digits = whole.to_string();
    let mut out = String::with_capacity(digits.len() + 4);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if neg {
        format!("-{out}")
    } else {
        out
    }
}

/// 金额格式化（保留 2 位小数 + 千分位）；非有限或超出 i64 安全范围回落「—」。
pub fn hmacct_fmt_money(v: f64, plus: bool) -> String {
    const LIMIT: f64 = 9_223_372_036_854_775_808.0;
    if !v.is_finite() || v.abs() >= LIMIT {
        return "—".to_string();
    }
    let neg = v < 0.0;
    let a = v.abs();
    let mut whole = a.floor() as i64;
    let mut frac = ((a - whole as f64) * 100.0).round() as i64;
    if frac >= 100 {
        whole += 1;
        frac = 0;
    }
    let sign = if neg {
        "-"
    } else if plus {
        "+"
    } else {
        ""
    };
    format!("{sign}{}.{:02}", hm_group_whole(whole), frac)
}

/// 是否反代调用（与现有 `v678_is_reverse_call` 同口径）：反代 provider gid 或显式反代模型前缀。
pub fn hmacct_is_reverse_call(gid: &str, model: &str) -> bool {
    const SUB_GIDS: [&str; 10] = [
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
    let g = gid.trim().to_ascii_lowercase();
    if SUB_GIDS.contains(&g.as_str()) {
        return true;
    }
    let m = model.trim().to_ascii_lowercase();
    const PFX: [&str; 11] = [
        "wb/",
        "wb-intl/",
        "trae/",
        "codex/",
        "copilot/",
        "antigravity/",
        "gemini/",
        "claude/",
        "qoder/",
        "codearts/",
        "doubao/",
    ];
    PFX.iter().any(|p| m.starts_with(*p))
}

/// 时间戳归一为毫秒（>= 1e11 视为毫秒，否则秒级 ×1000；非正归 0）。
pub fn hmacct_ts_ms(ts: i64) -> u64 {
    if ts <= 0 {
        return 0;
    }
    let t = ts as u64;
    if t >= 100_000_000_000 {
        t
    } else {
        t.saturating_mul(1000)
    }
}

/// 双口径（成 / 败 / 成功率 / 速率 / 均耗）单行格式化；仅供单一口径调用，不混合 8787 与反代。
pub fn hmacct_calls_line(p: &HmCallPart) -> String {
    if !p.loaded {
        return "今日调用加载中…".to_string();
    }
    let sp = if p.success_pct.is_finite() {
        p.success_pct.clamp(0.0, 100.0)
    } else {
        0.0
    };
    let rpm = if p.req_per_min.is_finite() && p.req_per_min > 0.0 {
        p.req_per_min
    } else {
        0.0
    };
    let avg = if p.avg_ms.is_finite() && p.avg_ms > 0.0 {
        p.avg_ms
    } else {
        0.0
    };
    format!(
        "成{} 败{} 成功率{:.0}% 速率{:.1}/分 均{:.0}ms",
        fmt_int(p.ok as i64),
        fmt_int(p.fail as i64),
        sp,
        rpm,
        avg
    )
}

// ============================================================================
// 数据模型
// ============================================================================

/// 双口径作用域：8787 网关 / 反代。两者独立统计、绝不混算。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HmScope {
    Gateway,
    Relay,
}

impl HmScope {
    pub fn key(self) -> &'static str {
        match self {
            HmScope::Gateway => "gateway",
            HmScope::Relay => "relay",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HmScope::Gateway => "8787 网关",
            HmScope::Relay => "反代",
        }
    }
}

/// 归一后的账号健康行（来源：`account_health.accounts[]`）。
#[derive(Clone, Debug, PartialEq)]
pub struct HmAccount {
    pub scope: HmScope,
    pub gid: String,
    pub provider: String,
    pub name: String,
    pub enabled: bool,
    pub ok: u64,
    pub fail: u64,
    pub calls: u64,
    pub attempts: u64,
    pub last_ms: f64,
    pub inflight: u64,
    pub consec_fail: u64,
    pub cool_left_s: f64,
    pub rate_left_s: f64,
    pub rate_hits: u64,
    pub cooling: bool,
    pub rate_limited: bool,
    pub needs_relogin: bool,
    pub last_error: String,
    pub pinned: bool,
}

impl Default for HmAccount {
    fn default() -> Self {
        Self {
            scope: HmScope::Gateway,
            gid: String::new(),
            provider: String::new(),
            name: String::new(),
            enabled: true,
            ok: 0,
            fail: 0,
            calls: 0,
            attempts: 0,
            last_ms: 0.0,
            inflight: 0,
            consec_fail: 0,
            cool_left_s: 0.0,
            rate_left_s: 0.0,
            rate_hits: 0,
            cooling: false,
            rate_limited: false,
            needs_relogin: false,
            last_error: String::new(),
            pinned: false,
        }
    }
}

impl HmAccount {
    /// 有效展示名称（空名回落 gid / provider / 「—」）。
    pub fn display_name(&self) -> String {
        let n = self.name.trim();
        if !n.is_empty() {
            return n.to_string();
        }
        let g = self.gid.trim();
        if !g.is_empty() {
            return g.to_string();
        }
        let p = self.provider.trim();
        if !p.is_empty() {
            return p.to_string();
        }
        "—".to_string()
    }

    pub fn is_sensenova(&self) -> bool {
        hmacct_is_sensenova(&self.name)
            || hmacct_is_sensenova(&self.provider)
            || hmacct_is_sensenova(&self.gid)
    }

    pub fn effective_cool(&self) -> f64 {
        hmacct_sanitize_secs(self.cool_left_s)
    }

    pub fn effective_rate(&self) -> f64 {
        hmacct_sanitize_secs(self.rate_left_s)
    }

    pub fn is_hard_cooled(&self) -> bool {
        self.effective_cool() > 0.0
    }

    pub fn is_rate_limited(&self) -> bool {
        self.effective_rate() > 0.0
    }

    pub fn is_failing(&self) -> bool {
        self.enabled && (self.consec_fail > 0 || (self.fail > 0 && self.fail >= self.ok))
    }
}

/// 单口径 / 全量账号统计（由 `hmacct_account_stats` 实算，避免不同来源口径漂移）。
#[derive(Clone, Debug, PartialEq)]
pub struct HmAccountStats {
    pub total: u64,
    pub gateway: u64,
    pub relay: u64,
    pub enabled: u64,
    pub ok: u64,
    pub fail: u64,
    pub calls: u64,
    pub attempts: u64,
    pub inflight: u64,
    pub cooling: u64,
    pub hard_cooled: u64,
    pub rate_limited: u64,
    pub needs_relogin: u64,
    pub failing: u64,
    pub pinned: u64,
    pub success_pct: f64,
    pub avg_ms: f64,
}

impl Default for HmAccountStats {
    fn default() -> Self {
        Self {
            total: 0,
            gateway: 0,
            relay: 0,
            enabled: 0,
            ok: 0,
            fail: 0,
            calls: 0,
            attempts: 0,
            inflight: 0,
            cooling: 0,
            hard_cooled: 0,
            rate_limited: 0,
            needs_relogin: 0,
            failing: 0,
            pinned: 0,
            success_pct: 0.0,
            avg_ms: 0.0,
        }
    }
}

/// 签到汇总（普通站点签到 / 反代签到各自独立实例）。
#[derive(Clone, Debug, PartialEq)]
pub struct HmCheckinSummary {
    pub label: String,
    pub total: u64,
    pub ok: u64,
    pub failed: u64,
    pub pending: u64,
    pub risk_skip: u64,
    pub failing: u64,
    pub success_pct: f64,
    pub today_in: Option<f64>,
    pub loaded: bool,
}

impl Default for HmCheckinSummary {
    fn default() -> Self {
        Self {
            label: String::new(),
            total: 0,
            ok: 0,
            failed: 0,
            pending: 0,
            risk_skip: 0,
            failing: 0,
            success_pct: 0.0,
            today_in: None,
            loaded: false,
        }
    }
}

impl HmCheckinSummary {
    pub fn success(&self) -> f64 {
        if self.success_pct.is_finite() {
            self.success_pct.clamp(0.0, 100.0)
        } else {
            0.0
        }
    }
}

/// 普通签到与反代签到双池。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HmCheckinDay {
    pub normal: HmCheckinSummary,
    pub relay: HmCheckinSummary,
}

/// 今日调用单口径分池（gateway 与 relay 各自一份，绝不合并）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HmCallPart {
    pub ok: u64,
    pub fail: u64,
    pub success_pct: f64,
    pub req_per_min: f64,
    pub avg_ms: f64,
    pub loaded: bool,
}

impl HmCallPart {
    pub fn total(&self) -> u64 {
        self.ok.saturating_add(self.fail)
    }
}

/// 今日调用双口径（8787 / 反代）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HmTodayCalls {
    pub gateway: HmCallPart,
    pub relay: HmCallPart,
}

/// 最近调用行。
#[derive(Clone, Debug, PartialEq)]
pub struct HmRecentCall {
    pub ts_ms: u64,
    pub gid: String,
    pub model: String,
    pub provider: String,
    pub account: String,
    pub ok: bool,
    pub status: u16,
    pub ms: f64,
    pub scope: HmScope,
    pub detail: String,
}

impl Default for HmRecentCall {
    fn default() -> Self {
        Self {
            ts_ms: 0,
            gid: String::new(),
            model: String::new(),
            provider: String::new(),
            account: String::new(),
            ok: true,
            status: 0,
            ms: 0.0,
            scope: HmScope::Gateway,
            detail: String::new(),
        }
    }
}

/// 告警类型：重登优先级最高，其次连续失败，再次一般错误。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HmAlertKind {
    NeedsRelogin,
    ConsecutiveFail,
    LastError,
}

impl HmAlertKind {
    pub fn label(self) -> &'static str {
        match self {
            HmAlertKind::NeedsRelogin => "需重登",
            HmAlertKind::ConsecutiveFail => "连续失败",
            HmAlertKind::LastError => "调用错误",
        }
    }
}

/// 账号失败 / 重登告警行。
#[derive(Clone, Debug, PartialEq)]
pub struct HmAlert {
    pub kind: HmAlertKind,
    pub scope: HmScope,
    pub name: String,
    pub gid: String,
    pub detail: String,
    pub consec_fail: u64,
    pub cool_left_s: f64,
    pub severity: u8,
}

/// 模型 / 分组并发负载行。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HmLoadKind {
    Group,
    Model,
}

impl HmLoadKind {
    pub fn label(self) -> &'static str {
        match self {
            HmLoadKind::Group => "分组",
            HmLoadKind::Model => "模型",
        }
    }
}

/// 模型 / 分组并发负载行（来源：`groups[]` / 模型调度统计）。
#[derive(Clone, Debug, PartialEq)]
pub struct HmLoadRow {
    pub kind: HmLoadKind,
    pub id: String,
    pub label: String,
    pub alive_accounts: u64,
    pub enabled_accounts: u64,
    pub inflight: u64,
    pub capacity: u64,
    pub cooling: u64,
    pub rate_hits: u64,
    pub default_model: String,
    pub tier: String,
}

impl Default for HmLoadRow {
    fn default() -> Self {
        Self {
            kind: HmLoadKind::Group,
            id: String::new(),
            label: String::new(),
            alive_accounts: 0,
            enabled_accounts: 0,
            inflight: 0,
            capacity: 0,
            cooling: 0,
            rate_hits: 0,
            default_model: String::new(),
            tier: String::new(),
        }
    }
}

/// 模型 / 分组并发摘要。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HmConcurrencySummary {
    pub groups: u64,
    pub models: u64,
    pub active: u64,
    pub inflight: u64,
    pub capacity: u64,
    pub alive_accounts: u64,
    pub enabled_accounts: u64,
    pub utilization_pct: f64,
    pub top_groups: Vec<HmLoadRow>,
    pub top_models: Vec<HmLoadRow>,
}

/// 今日入账视图（只取普通站点签到入账口径，反代签到不并入金额）。
#[derive(Clone, Debug, PartialEq)]
pub struct HmIncomeView {
    pub today_in: Option<f64>,
    pub normal_balance: Option<f64>,
    pub big_balance: Option<f64>,
    pub normal_tokens: u64,
    pub big_tokens: u64,
    pub big_count: u64,
    pub date: String,
    pub source_label: String,
    pub loaded: bool,
}

impl Default for HmIncomeView {
    fn default() -> Self {
        Self {
            today_in: None,
            normal_balance: None,
            big_balance: None,
            normal_tokens: 0,
            big_tokens: 0,
            big_count: 0,
            date: String::new(),
            source_label: "普通站点签到".to_string(),
            loaded: false,
        }
    }
}

/// 常用运维动作（只作为 `HmRenderOut.action` 回传，由上层执行）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HmOpsAction {
    RefreshAccounts,
    ReloginFailed,
    ClearRelayCooldown,
    RunNormalCheckin,
    RunRelayCheckin,
    OpenLogs,
}

impl HmOpsAction {
    pub fn key(self) -> &'static str {
        match self {
            HmOpsAction::RefreshAccounts => "refresh_accounts",
            HmOpsAction::ReloginFailed => "relogin_failed",
            HmOpsAction::ClearRelayCooldown => "clear_relay_cooldown",
            HmOpsAction::RunNormalCheckin => "run_normal_checkin",
            HmOpsAction::RunRelayCheckin => "run_relay_checkin",
            HmOpsAction::OpenLogs => "open_logs",
        }
    }
}

/// 运维按钮项。
#[derive(Clone, Debug, PartialEq)]
pub struct HmOpsItem {
    pub action: HmOpsAction,
    pub label: String,
    pub hint: String,
    pub enabled: bool,
    pub danger: bool,
}

/// 模块输入集合。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HmAccountInput {
    pub accounts: Vec<HmAccount>,
    pub checkin: HmCheckinDay,
    pub calls: HmTodayCalls,
    pub recent: Vec<HmRecentCall>,
    pub groups: Vec<HmLoadRow>,
    pub models: Vec<HmLoadRow>,
    pub income: HmIncomeView,
    pub loaded_accounts: bool,
    pub loaded_checkin: bool,
    pub loaded_calls: bool,
    pub loaded_recent: bool,
    pub loaded_groups: bool,
    pub loaded_income: bool,
}

/// 统一渲染返回：主响应 + 可选运维动作 + 可选点击行下标。
#[derive(Clone, Debug)]
pub struct HmRenderOut {
    pub response: egui::Response,
    pub action: Option<HmOpsAction>,
    pub clicked_index: Option<usize>,
}

impl HmRenderOut {
    pub fn new(response: egui::Response) -> Self {
        Self {
            response,
            action: None,
            clicked_index: None,
        }
    }
}

// ============================================================================
// JSON 解析辅助
// ============================================================================

fn hm_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|x| x.is_finite()),
        _ => None,
    }
}

fn hm_u64(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n
            .as_u64()
            .or_else(|| n.as_i64().filter(|x| *x >= 0).map(|x| x as u64))
            .or_else(|| n.as_f64().filter(|x| x.is_finite() && *x >= 0.0).map(|x| x.floor() as u64)),
        Value::String(s) => s
            .trim()
            .parse::<u64>()
            .ok()
            .or_else(|| s.trim().parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.0).map(|x| x.floor() as u64)),
        _ => None,
    }
}

fn hm_bool(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => n.as_i64().map(|x| x != 0),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Some(true),
            "false" | "0" | "no" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn hm_str(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn hm_get_f64(obj: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|k| obj.get(*k).and_then(hm_f64))
}

fn hm_get_u64(obj: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter().find_map(|k| obj.get(*k).and_then(hm_u64))
}

fn hm_get_bool(obj: &Value, keys: &[&str]) -> Option<bool> {
    keys.iter().find_map(|k| obj.get(*k).and_then(hm_bool))
}

fn hm_get_str(obj: &Value, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|k| obj.get(*k).and_then(hm_str))
        .unwrap_or_default()
}

// ============================================================================
// 解析器（纯函数）
// ============================================================================

/// 解析账号健康行：支持 `account_health.accounts[]`、`stats.account_health.accounts[]` 或直接数组。
pub fn hmacct_parse_accounts(v: &Value) -> Vec<HmAccount> {
    let root = if v.get("account_health").is_some() {
        &v["account_health"]
    } else if v.get("stats").and_then(|s| s.get("account_health")).is_some() {
        &v["stats"]["account_health"]
    } else {
        v
    };
    let arr = if let Some(a) = root.as_array() {
        Some(a)
    } else {
        root.get("accounts").and_then(|x| x.as_array())
    };
    let Some(arr) = arr else {
        return Vec::new();
    };
    arr.iter()
        .filter(|r| r.is_object())
        .map(|r| {
            let scope = if hm_get_str(r, &["scope"]).trim().eq_ignore_ascii_case("relay") {
                HmScope::Relay
            } else {
                HmScope::Gateway
            };
            let ok = hm_get_u64(r, &["ok"]).unwrap_or(0);
            let fail = hm_get_u64(r, &["fail"]).unwrap_or(0);
            let calls = hm_get_u64(r, &["calls"]).unwrap_or(ok.saturating_add(fail));
            let attempts = hm_get_u64(r, &["attempts"]).unwrap_or(calls);
            let cool = hmacct_sanitize_secs(hm_get_f64(r, &["cool_left_s"]).unwrap_or(0.0));
            let rate = hmacct_sanitize_secs(hm_get_f64(r, &["rate_left_s"]).unwrap_or(0.0));
            let cooling = hm_get_bool(r, &["cooling"]).unwrap_or(cool > 0.0) || cool > 0.0;
            let rate_limited =
                hm_get_bool(r, &["rate_limited"]).unwrap_or(rate > 0.0) || rate > 0.0;
            let name = {
                let s = hm_get_str(r, &["name", "account", "account_raw"]);
                if s.trim().is_empty() {
                    hm_get_str(r, &["gid", "group_id", "provider"])
                } else {
                    s
                }
            };
            HmAccount {
                scope,
                gid: hm_get_str(r, &["gid", "group_id"]),
                provider: hm_get_str(r, &["provider", "provider_id"]),
                name,
                enabled: hm_get_bool(r, &["enabled"]).unwrap_or(true),
                ok,
                fail,
                calls,
                attempts,
                last_ms: hmacct_sanitize_secs(hm_get_f64(r, &["last_ms"]).unwrap_or(0.0)),
                inflight: hm_get_u64(r, &["inflight"]).unwrap_or(0),
                consec_fail: hm_get_u64(r, &["consec_fail"]).unwrap_or(0),
                cool_left_s: cool,
                rate_left_s: rate,
                rate_hits: hm_get_u64(r, &["rate_hits"]).unwrap_or(0),
                cooling,
                rate_limited,
                needs_relogin: hm_get_bool(r, &["needs_relogin"]).unwrap_or(false),
                last_error: hm_get_str(r, &["last_error", "error"]),
                pinned: hm_get_bool(r, &["pinned"]).unwrap_or(false),
            }
        })
        .collect()
}

/// 签到待签数：总数 − 已签 − 失败 − 风险跳过，饱和到 ≥ 0。
pub fn hmacct_checkin_pending(total: u64, ok: u64, failed: u64, risk_skip: u64) -> u64 {
    total.saturating_sub(ok).saturating_sub(failed).saturating_sub(risk_skip)
}

/// 解析今日签到双池：`checkin_usage.checkin_today.normal/relay`，兼容旧 `relay_checkin` / `subs` 与 `checkin_status`。
pub fn hmacct_parse_checkin(v: &Value) -> HmCheckinDay {
    let usage = v.get("checkin_usage").unwrap_or(v);
    let today = usage
        .get("checkin_today")
        .or_else(|| v.get("checkin_today"));
    let normal_obj = today.and_then(|t| t.get("normal")).filter(|x| x.is_object());
    let relay_obj = today
        .and_then(|t| t.get("relay"))
        .filter(|x| x.is_object())
        .or_else(|| usage.get("relay_checkin").filter(|x| x.is_object()))
        .or_else(|| usage.get("subs").filter(|x| x.is_object()))
        .or_else(|| v.get("relay_checkin").filter(|x| x.is_object()))
        .or_else(|| v.get("subs").filter(|x| x.is_object()));
    let status = usage
        .get("checkin_status")
        .filter(|x| x.is_object())
        .or_else(|| v.get("checkin_status").filter(|x| x.is_object()));
    let mut out = HmCheckinDay::default();

    if let Some(n) = normal_obj {
        let total = hm_get_u64(n, &["total", "sites", "accounts_total"])
            .or_else(|| hm_get_u64(n, &["ok", "ok_today"]).map(|x| x.saturating_add(hm_get_u64(n, &["pending"]).unwrap_or(0))))
            .unwrap_or(0);
        let ok = hm_get_u64(n, &["ok", "ok_today"]).unwrap_or(0);
        let failed = hm_get_u64(n, &["failed", "failed_today"]).unwrap_or(0);
        let risk = hm_get_u64(n, &["risk_skip", "risk_today"]).unwrap_or(0);
        let pending = hm_get_u64(n, &["pending", "pending_today"])
            .unwrap_or_else(|| hmacct_checkin_pending(total, ok, failed, risk));
        let sp = hm_get_f64(n, &["success_pct"])
            .map(|x| x.clamp(0.0, 100.0))
            .unwrap_or_else(|| hmacct_pct(ok, ok.saturating_add(failed)));
        let today_in = hm_get_f64(n, &["today_in"]);
        out.normal = HmCheckinSummary {
            label: {
                let s = hm_get_str(n, &["label"]);
                if s.trim().is_empty() { "普通签到".to_string() } else { s }
            },
            total,
            ok,
            failed,
            pending,
            risk_skip: risk,
            failing: hm_get_u64(n, &["failing"]).unwrap_or(failed),
            success_pct: sp,
            today_in,
            loaded: true,
        };
    } else if let Some(s) = status {
        if let Some(total) = hm_get_u64(s, &["sites", "total"]) {
            let ok = hm_get_u64(s, &["ok_today", "ok"]).unwrap_or(0);
            let failed = hm_get_u64(s, &["failed_today", "failed"]).unwrap_or(0);
            out.normal = HmCheckinSummary {
                label: "普通签到".to_string(),
                total,
                ok,
                failed,
                pending: hm_get_u64(s, &["pending_today", "pending"])
                    .unwrap_or_else(|| hmacct_checkin_pending(total, ok, failed, 0)),
                risk_skip: hm_get_u64(s, &["risk_today", "risk_skip"]).unwrap_or(0),
                failing: hm_get_u64(s, &["failing"]).unwrap_or(failed),
                success_pct: hm_get_f64(s, &["success_pct"])
                    .map(|x| x.clamp(0.0, 100.0))
                    .unwrap_or_else(|| hmacct_pct(ok, ok.saturating_add(failed))),
                today_in: hm_get_f64(s, &["today_in"]),
                loaded: true,
            };
        }
    }

    if let Some(r) = relay_obj {
        let is_subs = usage.get("subs").map(|x| x.is_object()).unwrap_or(false)
            || v.get("subs").map(|x| x.is_object()).unwrap_or(false);
        let total = hm_get_u64(r, &["accounts_total", "accounts", "enabled", "total", "checked"])
            .unwrap_or(0);
        let ok = hm_get_u64(r, &["ok_today", "ok"]).unwrap_or(0);
        let failed = hm_get_u64(r, &["failed_today", "failed"]).unwrap_or(0);
        let risk = hm_get_u64(r, &["risk_today", "risk_skip", "risk"]).unwrap_or(0);
        let pending = hm_get_u64(r, &["pending_today", "pending"])
            .unwrap_or_else(|| hmacct_checkin_pending(total, ok, failed, risk));
        let sp = hm_get_f64(r, &["success_pct"])
            .map(|x| x.clamp(0.0, 100.0))
            .unwrap_or_else(|| hmacct_pct(ok, ok.saturating_add(failed)));
        let label = {
            let s = hm_get_str(r, &["label"]);
            if s.trim().is_empty() {
                if is_subs { "反代签到".to_string() } else { "反代签到".to_string() }
            } else {
                s
            }
        };
        out.relay = HmCheckinSummary {
            label,
            total,
            ok,
            failed,
            pending,
            risk_skip: risk,
            failing: hm_get_u64(r, &["failing"]).unwrap_or(failed),
            success_pct: sp,
            today_in: hm_get_f64(r, &["today_in"]),
            loaded: true,
        };
    }
    out
}

fn hm_parse_call_part(obj: Option<&Value>, elapsed_secs: f64) -> HmCallPart {
    let Some(o) = obj.filter(|x| x.is_object()) else {
        return HmCallPart::default();
    };
    let ok = hm_get_u64(o, &["ok"]).unwrap_or(0);
    let fail = hm_get_u64(o, &["fail"]).unwrap_or(0);
    let total = ok.saturating_add(fail);
    let success_pct = hm_get_f64(o, &["success_pct"])
        .map(|x| x.clamp(0.0, 100.0))
        .unwrap_or_else(|| hmacct_pct(ok, total));
    let req_per_min = hm_get_f64(o, &["req_per_min", "rate_per_min", "rpm"])
        .filter(|x| *x > 0.0)
        .or_else(|| {
            if elapsed_secs.is_finite() && elapsed_secs > 0.0 {
                let r = (total as f64) * 60.0 / elapsed_secs;
                if r.is_finite() && r > 0.0 { Some(r) } else { None }
            } else {
                None
            }
        })
        .unwrap_or(0.0);
    let avg_ms = hmacct_sanitize_secs(hm_get_f64(o, &["avg_ms", "avg_latency_ms"]).unwrap_or(0.0));
    HmCallPart {
        ok,
        fail,
        success_pct,
        req_per_min,
        avg_ms,
        loaded: true,
    }
}

/// 解析今日调用双池（gateway / relay 独立，不互相回退）。
pub fn hmacct_parse_today_calls(v: &Value) -> HmTodayCalls {
    let root = v.get("today_calls").filter(|x| x.is_object()).unwrap_or(v);
    let elapsed = hm_get_f64(root, &["elapsed_secs"]).unwrap_or(0.0);
    let gw = root
        .get("gateway")
        .filter(|x| x.is_object())
        .or_else(|| root.get("gateway_8787").filter(|x| x.is_object()));
    let rl = root.get("relay").filter(|x| x.is_object());
    HmTodayCalls {
        gateway: hm_parse_call_part(gw, elapsed),
        relay: hm_parse_call_part(rl, elapsed),
    }
}

/// 解析最近调用：支持数组或 `calls / recent_calls / items / rows / data / list` 包装。
pub fn hmacct_parse_recent(v: &Value) -> Vec<HmRecentCall> {
    let base = v.get("recent_calls").unwrap_or(v);
    let arr = if let Some(a) = base.as_array() {
        Some(a)
    } else if let Some(a) = v.as_array() {
        Some(a)
    } else {
        ["calls", "recent_calls", "items", "rows", "data", "list"]
            .iter()
            .find_map(|k| base.get(*k).and_then(|x| x.as_array()).or_else(|| v.get(*k).and_then(|x| x.as_array())))
    };
    let Some(arr) = arr else {
        return Vec::new();
    };
    const RECENT_KEYS: [&str; 16] = [
        "ts",
        "ts_ms",
        "time",
        "timestamp",
        "created_at",
        "gid",
        "group_id",
        "group",
        "model",
        "provider",
        "status",
        "status_code",
        "ok",
        "success",
        "account",
        "account_name",
    ];
    arr.iter()
        .filter(|r| r.is_object() && RECENT_KEYS.iter().any(|k| r.get(*k).is_some()))
        .map(|r| {
            let ts_raw = hm_get_f64(r, &["ts_ms", "ts", "time", "timestamp", "created_at"])
                .unwrap_or(0.0);
            let ts_ms = if ts_raw.is_finite() && ts_raw > 0.0 {
                hmacct_ts_ms(ts_raw as i64)
            } else {
                0
            };
            let status = hm_get_u64(r, &["status", "status_code", "code"]).unwrap_or(0).min(u16::MAX as u64) as u16;
            let ok = hm_get_bool(r, &["ok", "success"])
                .unwrap_or(status == 0 || (200..300).contains(&status));
            let gid = hm_get_str(r, &["gid", "group_id", "group"]);
            let model = hm_get_str(r, &["model"]);
            let provider = hm_get_str(r, &["provider", "provider_id"]);
            let account = {
                let s = hm_get_str(r, &["account", "account_name", "acc", "account_raw"]);
                if s.trim().is_empty() { hm_get_str(r, &["key", "key_name"]) } else { s }
            };
            let scope_raw = hm_get_str(r, &["scope", "channel", "pool"]).trim().to_ascii_lowercase();
            let scope = if scope_raw == "relay" || scope_raw == "reverse" || scope_raw == "sub" {
                HmScope::Relay
            } else if scope_raw == "gateway" || scope_raw == "gateway_8787" || scope_raw == "8787" {
                HmScope::Gateway
            } else if hmacct_is_reverse_call(&gid, &model) {
                HmScope::Relay
            } else {
                HmScope::Gateway
            };
            HmRecentCall {
                ts_ms,
                gid,
                model,
                provider,
                account,
                ok,
                status,
                ms: hmacct_sanitize_secs(hm_get_f64(r, &["ms", "latency_ms", "dur_ms", "elapsed_ms", "duration_ms"]).unwrap_or(0.0)),
                scope,
                detail: hm_get_str(r, &["error", "err", "detail", "message", "msg"]),
            }
        })
        .collect()
}

fn hm_parse_load_row(r: &Value, kind: HmLoadKind) -> Option<HmLoadRow> {
    if !r.is_object() {
        return None;
    }
    let id = match kind {
        HmLoadKind::Group => hm_get_str(r, &["id", "gid", "group_id", "key", "model", "name"]),
        HmLoadKind::Model => hm_get_str(r, &["model", "id", "name", "key", "gid", "group_id"]),
    };
    let label = {
        let s = hm_get_str(r, &["label", "name", "title", "model"]);
        if s.trim().is_empty() { id.clone() } else { s }
    };
    if id.trim().is_empty() && label.trim().is_empty() {
        return None;
    }
    let enabled = hm_get_u64(r, &["enabled_accounts", "enabled", "accounts_enabled", "accounts"])
        .unwrap_or(0);
    let alive = hm_get_u64(r, &["alive_accounts", "alive", "accounts_alive", "available"])
        .unwrap_or(enabled);
    let capacity = hm_get_u64(r, &["capacity", "max_concurrency", "concurrency", "limit", "max_inflight"])
        .filter(|x| *x > 0)
        .unwrap_or(enabled);
    Some(HmLoadRow {
        kind,
        id: if id.trim().is_empty() { label.clone() } else { id },
        label,
        alive_accounts: alive,
        enabled_accounts: enabled.max(alive),
        inflight: hm_get_u64(r, &["inflight", "active", "inflight_now", "active_requests", "running"])
            .unwrap_or(0),
        capacity,
        cooling: hm_get_u64(r, &["cooling", "cooled", "cooling_accounts"]).unwrap_or(0),
        rate_hits: hm_get_u64(r, &["rate_hits", "rate_limited"]).unwrap_or(0),
        default_model: hm_get_str(r, &["default_model", "model"]),
        tier: hm_get_str(r, &["tier"]),
    })
}

fn hm_find_array<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a Vec<Value>> {
    for k in keys {
        if let Some(a) = v.get(*k).and_then(|x| x.as_array()) {
            return Some(a);
        }
    }
    if let Some(s) = v.get("stats") {
        for k in keys {
            if let Some(a) = s.get(*k).and_then(|x| x.as_array()) {
                return Some(a);
            }
        }
    }
    if let Some(d) = v.get("data") {
        for k in keys {
            if let Some(a) = d.get(*k).and_then(|x| x.as_array()) {
                return Some(a);
            }
        }
    }
    None
}

/// 解析分组并发行（`groups[]` 或 `stats.groups[]`）。
pub fn hmacct_parse_groups(v: &Value) -> Vec<HmLoadRow> {
    hm_find_array(v, &["groups", "group_stats"])
        .map(|arr| arr.iter().filter_map(|r| hm_parse_load_row(r, HmLoadKind::Group)).collect())
        .unwrap_or_default()
}

/// 解析模型并发行（`models[]` / `stats.models[]` / `scheduler.models[]`）。
pub fn hmacct_parse_model_loads(v: &Value) -> Vec<HmLoadRow> {
    let arr = hm_find_array(v, &["models", "model_stats", "model_load"])
        .or_else(|| v.get("scheduler").and_then(|s| s.get("models")).and_then(|x| x.as_array()))
        .or_else(|| v.get("stats").and_then(|s| s.get("scheduler")).and_then(|s| s.get("models")).and_then(|x| x.as_array()));
    arr.map(|arr| arr.iter().filter_map(|r| hm_parse_load_row(r, HmLoadKind::Model)).collect())
        .unwrap_or_default()
}

/// 解析今日入账视图（只读取 `checkin_status` / 普通签到口径，不并入反代签到）。
pub fn hmacct_parse_income(v: &Value) -> HmIncomeView {
    let usage = v.get("checkin_usage").unwrap_or(v);
    let status = v
        .get("checkin_status")
        .filter(|x| x.is_object())
        .or_else(|| usage.get("checkin_status").filter(|x| x.is_object()))
        .or_else(|| {
            if v.get("today_in").is_some() || v.get("normal_balance").is_some() || v.get("sites").is_some() {
                Some(v)
            } else {
                None
            }
        });
    let normal_today = usage
        .get("checkin_today")
        .and_then(|t| t.get("normal"))
        .filter(|x| x.is_object())
        .or_else(|| v.get("checkin_today").and_then(|t| t.get("normal")).filter(|x| x.is_object()));
    let mut out = HmIncomeView::default();
    if let Some(s) = status {
        out.loaded = true;
        out.today_in = hm_get_f64(s, &["today_in"]);
        out.normal_balance = hm_get_f64(s, &["normal_balance"]);
        out.big_balance = hm_get_f64(s, &["big_balance"]);
        out.normal_tokens = hm_get_u64(s, &["normal_tokens"]).unwrap_or(0);
        out.big_tokens = hm_get_u64(s, &["big_tokens"]).unwrap_or(0);
        out.big_count = hm_get_u64(s, &["big_count"]).unwrap_or(0);
        out.date = hm_get_str(s, &["date"]);
    }
    if let Some(n) = normal_today {
        if out.today_in.is_none() {
            out.today_in = hm_get_f64(n, &["today_in"]);
        }
        if out.date.is_empty() {
            out.date = hm_get_str(n, &["date"]);
        }
        if out.today_in.is_some() {
            out.loaded = true;
        }
    }
    if out.date.is_empty() {
        out.date = hm_get_str(usage, &["date"]);
        if out.date.is_empty() {
            out.date = hm_get_str(v, &["date"]);
        }
    }
    out
}

/// `hmacct_parse_income` 的语义别名。
pub fn hmacct_income_view(v: &Value) -> HmIncomeView {
    hmacct_parse_income(v)
}

/// 从多份接口返回拼装模块输入；缺失 / null 对应分区标为未加载，渲染时显示加载中占位。
pub fn hmacct_build_input(
    stats: &Value,
    checkin_usage: &Value,
    checkin_status: &Value,
    today_calls: &Value,
    recent_calls: &Value,
    groups: &Value,
) -> HmAccountInput {
    let loaded_accounts = stats.get("account_health").is_some()
        || stats.get("stats").and_then(|s| s.get("account_health")).is_some()
        || stats.as_array().is_some();
    let accounts = hmacct_parse_accounts(stats);
    let mut checkin = hmacct_parse_checkin(checkin_usage);
    if !checkin.normal.loaded {
        let fallback_status = hmacct_parse_checkin(checkin_status);
        checkin.normal = fallback_status.normal;
    }
    let mut income = hmacct_parse_income(checkin_status);
    if !income.loaded {
        income = hmacct_parse_income(checkin_usage);
    }
    let loaded_checkin = checkin.normal.loaded || checkin.relay.loaded;
    let calls = hmacct_parse_today_calls(today_calls);
    let loaded_calls = calls.gateway.loaded || calls.relay.loaded;
    let recent = hmacct_parse_recent(recent_calls);
    let loaded_recent = recent_calls.is_array()
        || recent_calls.get("calls").is_some()
        || recent_calls.get("recent_calls").is_some()
        || recent_calls.get("items").is_some()
        || recent_calls.get("rows").is_some();
    let group_rows = hmacct_parse_groups(groups);
    let model_rows = hmacct_parse_model_loads(stats);
    let loaded_groups = !group_rows.is_empty() || !model_rows.is_empty() || groups.get("groups").is_some() || stats.get("groups").is_some();
    let loaded_income = income.loaded;
    HmAccountInput {
        accounts,
        checkin,
        calls,
        recent,
        groups: group_rows,
        models: model_rows,
        income,
        loaded_accounts,
        loaded_checkin,
        loaded_calls,
        loaded_recent,
        loaded_groups,
        loaded_income,
    }
}

// ============================================================================
// 纯聚合：统计 / 冷却清单 / 告警 / 运维 / 并发 / 入账
// ============================================================================

/// 账号统计：`scope=None` 统计全量并分列 gateway / relay；`Some(scope)` 只统计该口径，不混算另一池。
pub fn hmacct_account_stats(rows: &[HmAccount], scope: Option<HmScope>) -> HmAccountStats {
    let mut st = HmAccountStats::default();
    let mut last_ms_sum = 0.0f64;
    let mut last_ms_n = 0u64;
    for a in rows {
        if a.scope == HmScope::Gateway {
            st.gateway = st.gateway.saturating_add(1);
        } else {
            st.relay = st.relay.saturating_add(1);
        }
        if let Some(sc) = scope {
            if a.scope != sc {
                continue;
            }
        }
        st.total = st.total.saturating_add(1);
        if a.enabled {
            st.enabled = st.enabled.saturating_add(1);
        }
        st.ok = st.ok.saturating_add(a.ok);
        st.fail = st.fail.saturating_add(a.fail);
        st.calls = st.calls.saturating_add(a.calls);
        st.attempts = st.attempts.saturating_add(a.attempts);
        st.inflight = st.inflight.saturating_add(a.inflight);
        if a.is_hard_cooled() || a.is_rate_limited() || a.cooling || a.rate_limited {
            st.cooling = st.cooling.saturating_add(1);
        }
        if a.is_hard_cooled() {
            st.hard_cooled = st.hard_cooled.saturating_add(1);
        }
        if a.is_rate_limited() || a.rate_limited {
            st.rate_limited = st.rate_limited.saturating_add(1);
        }
        if a.needs_relogin {
            st.needs_relogin = st.needs_relogin.saturating_add(1);
        }
        if a.is_failing() {
            st.failing = st.failing.saturating_add(1);
        }
        if a.pinned {
            st.pinned = st.pinned.saturating_add(1);
        }
        let ms = hmacct_sanitize_secs(a.last_ms);
        if ms > 0.0 {
            last_ms_sum += ms;
            last_ms_n = last_ms_n.saturating_add(1);
        }
    }
    st.success_pct = hmacct_pct(st.ok, st.ok.saturating_add(st.fail));
    st.avg_ms = if last_ms_n > 0 {
        let v = last_ms_sum / last_ms_n as f64;
        if v.is_finite() && v > 0.0 { v } else { 0.0 }
    } else {
        0.0
    };
    st
}

/// 冷却 / 限速账号清单（只取指定口径）：商汤置顶，其次 pinned，其后按剩余冷却（硬冷却优先于限速）降序。
pub fn hmacct_cooldown_rows(rows: &[HmAccount], scope: HmScope) -> Vec<HmAccount> {
    let mut out: Vec<HmAccount> = rows
        .iter()
        .filter(|a| {
            a.scope == scope
                && (a.is_hard_cooled() || a.is_rate_limited() || a.cooling || a.rate_limited)
        })
        .cloned()
        .collect();
    out.sort_by(|a, b| {
        let sa = a.is_sensenova();
        let sb = b.is_sensenova();
        sb.cmp(&sa)
            .then_with(|| b.pinned.cmp(&a.pinned))
            .then_with(|| {
                let ca = if a.is_hard_cooled() { 0 } else { 1 };
                let cb = if b.is_hard_cooled() { 0 } else { 1 };
                ca.cmp(&cb)
            })
            .then_with(|| {
                let ka = if a.is_hard_cooled() { a.effective_cool() } else { a.effective_rate() };
                let kb = if b.is_hard_cooled() { b.effective_cool() } else { b.effective_rate() };
                kb.partial_cmp(&ka).unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.display_name().cmp(&b.display_name()))
            .then_with(|| a.gid.cmp(&b.gid))
    });
    out
}

/// 冷却列文案：有硬冷却显示倒计时；仅限速显示 `限…`；否则「—」。
pub fn hmacct_row_cool_text(row: &HmAccount) -> String {
    if row.is_hard_cooled() {
        hmacct_fmt_cooldown(row.effective_cool())
    } else if row.is_rate_limited() {
        format!("限{}", hmacct_fmt_cooldown(row.effective_rate()))
    } else {
        "—".to_string()
    }
}

/// 生成账号失败 / 重登告警并按优先级排序（重登 > 连续失败 > 一般错误，再按连败次数降序）。
pub fn hmacct_alerts(rows: &[HmAccount]) -> Vec<HmAlert> {
    let mut out: Vec<HmAlert> = Vec::new();
    for a in rows {
        let name = a.display_name();
        let err = a.last_error.trim();
        if a.needs_relogin {
            out.push(HmAlert {
                kind: HmAlertKind::NeedsRelogin,
                scope: a.scope,
                name,
                gid: a.gid.clone(),
                detail: if err.is_empty() {
                    "凭证失效，需要重新登录".to_string()
                } else {
                    err.to_string()
                },
                consec_fail: a.consec_fail,
                cool_left_s: a.effective_cool(),
                severity: 3,
            });
        } else if a.is_failing() {
            out.push(HmAlert {
                kind: HmAlertKind::ConsecutiveFail,
                scope: a.scope,
                name,
                gid: a.gid.clone(),
                detail: if err.is_empty() {
                    format!(
                        "连续失败 {} 次 · 成{} / 败{}",
                        a.consec_fail,
                        fmt_int(a.ok as i64),
                        fmt_int(a.fail as i64)
                    )
                } else {
                    err.to_string()
                },
                consec_fail: a.consec_fail,
                cool_left_s: a.effective_cool(),
                severity: 2,
            });
        } else if !err.is_empty() {
            out.push(HmAlert {
                kind: HmAlertKind::LastError,
                scope: a.scope,
                name,
                gid: a.gid.clone(),
                detail: err.to_string(),
                consec_fail: a.consec_fail,
                cool_left_s: a.effective_cool(),
                severity: 1,
            });
        }
    }
    out.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| b.consec_fail.cmp(&a.consec_fail))
            .then_with(|| {
                let ra = if a.scope == HmScope::Gateway { 0 } else { 1 };
                let rb = if b.scope == HmScope::Gateway { 0 } else { 1 };
                ra.cmp(&rb)
            })
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.gid.cmp(&b.gid))
    });
    out
}

/// 常用运维项：数据未加载或无目标时禁用相应按钮，仅回传动作而不直接执行。
pub fn hmacct_ops_items(
    loaded: bool,
    cooling: u64,
    alerts: u64,
    relay_cooling: u64,
) -> Vec<HmOpsItem> {
    vec![
        HmOpsItem {
            action: HmOpsAction::RefreshAccounts,
            label: "刷新账号状态".to_string(),
            hint: "重新拉取账号健康快照".to_string(),
            enabled: true,
            danger: false,
        },
        HmOpsItem {
            action: HmOpsAction::ReloginFailed,
            label: "失败账号重登".to_string(),
            hint: if alerts == 0 {
                "当前没有需要重登的异常账号".to_string()
            } else {
                format!("对 {alerts} 个异常账号发起重登（冷却 {} 个）", cooling)
            },
            enabled: loaded && alerts > 0,
            danger: true,
        },
        HmOpsItem {
            action: HmOpsAction::ClearRelayCooldown,
            label: "清理反代冷却".to_string(),
            hint: if relay_cooling == 0 {
                "当前没有处于冷却 / 限速的反代账号".to_string()
            } else {
                format!("清理 {relay_cooling} 个反代账号的冷却状态")
            },
            enabled: loaded && relay_cooling > 0,
            danger: true,
        },
        HmOpsItem {
            action: HmOpsAction::RunNormalCheckin,
            label: "普通签到".to_string(),
            hint: if loaded {
                "运行普通站点今日签到".to_string()
            } else {
                "签到数据加载中，暂不可操作".to_string()
            },
            enabled: loaded,
            danger: false,
        },
        HmOpsItem {
            action: HmOpsAction::RunRelayCheckin,
            label: "反代签到".to_string(),
            hint: if loaded {
                "运行反代账号独立签到".to_string()
            } else {
                "签到数据加载中，暂不可操作".to_string()
            },
            enabled: loaded,
            danger: false,
        },
        HmOpsItem {
            action: HmOpsAction::OpenLogs,
            label: "查看调用流水".to_string(),
            hint: "打开最近调用日志".to_string(),
            enabled: loaded,
            danger: false,
        },
    ]
}

fn hm_sort_load_rows(rows: &mut [HmLoadRow]) {
    rows.sort_by(|a, b| {
        b.inflight
            .cmp(&a.inflight)
            .then_with(|| b.alive_accounts.cmp(&a.alive_accounts))
            .then_with(|| b.enabled_accounts.cmp(&a.enabled_accounts))
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// 模型 / 分组并发摘要：分组与模型各自统计后再合并总量，并按在途数排序输出 Top 列表。
pub fn hmacct_concurrency_summary(
    groups: &[HmLoadRow],
    models: &[HmLoadRow],
) -> HmConcurrencySummary {
    let mut out = HmConcurrencySummary::default();
    for r in groups.iter().chain(models.iter()) {
        match r.kind {
            HmLoadKind::Group => out.groups = out.groups.saturating_add(1),
            HmLoadKind::Model => out.models = out.models.saturating_add(1),
        }
        if r.inflight > 0 || r.alive_accounts > 0 {
            out.active = out.active.saturating_add(1);
        }
        out.inflight = out.inflight.saturating_add(r.inflight);
        out.capacity = out.capacity.saturating_add(r.capacity);
        out.alive_accounts = out.alive_accounts.saturating_add(r.alive_accounts);
        out.enabled_accounts = out.enabled_accounts.saturating_add(r.enabled_accounts);
    }
    out.utilization_pct = if out.capacity > 0 {
        let p = (out.inflight.min(out.capacity) as f64) * 100.0 / out.capacity as f64;
        if p.is_finite() { p.clamp(0.0, 100.0) } else { 0.0 }
    } else {
        0.0
    };
    let mut g: Vec<HmLoadRow> = groups
        .iter()
        .filter(|r| r.kind == HmLoadKind::Group)
        .cloned()
        .collect();
    let mut m: Vec<HmLoadRow> = models
        .iter()
        .filter(|r| r.kind == HmLoadKind::Model)
        .cloned()
        .collect();
    hm_sort_load_rows(&mut g);
    hm_sort_load_rows(&mut m);
    out.top_groups = g;
    out.top_models = m;
    out
}

/// 今日入账金额（未加载 / 非有限归 0）；该口径只包含普通站点签到入账，不含反代签到。
pub fn hmacct_income_total(view: &HmIncomeView) -> f64 {
    match view.today_in {
        Some(v) if v.is_finite() => v,
        _ => 0.0,
    }
}

// ============================================================================
// 绘制辅助（全部无动画 / 无重绘请求）
// ============================================================================

fn hm_fit(p: &Painter, text: &str, font: &egui::FontId, max_w: f32) -> String {
    if text.is_empty() {
        return String::new();
    }
    if !max_w.is_finite() || max_w <= 0.0 {
        return String::new();
    }
    if pt::tw(p, text, font) <= max_w {
        return text.to_string();
    }
    let ell = "…";
    let ew = pt::tw(p, ell, font);
    if ew > max_w {
        return String::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let cand: String = chars[..mid].iter().collect();
        if pt::tw(p, &cand, font) + ew <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut out: String = chars[..lo].iter().collect();
    out.push('…');
    out
}

fn hm_fmt_ms(ms: f64) -> String {
    let v = hmacct_sanitize_secs(ms);
    if v <= 0.0 {
        "—".to_string()
    } else if v < 1000.0 {
        format!("{v:.0}ms")
    } else {
        format!("{:.2}s", v / 1000.0)
    }
}

fn hm_money_plain(v: Option<f64>) -> String {
    match v {
        Some(x) if x.is_finite() => {
            if x < 0.0 {
                format!("-¥{}", hmacct_fmt_money(x.abs(), false))
            } else {
                format!("¥{}", hmacct_fmt_money(x, false))
            }
        }
        _ => "—".to_string(),
    }
}

fn hm_money_plus(v: Option<f64>) -> String {
    match v {
        Some(x) if x.is_finite() => {
            if x < 0.0 {
                format!("-¥{}", hmacct_fmt_money(x.abs(), false))
            } else {
                format!("+¥{}", hmacct_fmt_money(x, false))
            }
        }
        _ => "—".to_string(),
    }
}

fn hm_rate_tone(col: &Colors, pct: f64, total: u64) -> Color32 {
    if total == 0 {
        col.muted
    } else if pct >= 90.0 {
        col.ok()
    } else if pct >= 70.0 {
        col.warn()
    } else {
        col.bad()
    }
}

fn hm_pill_w(p: &Painter, text: &str, size: f32) -> f32 {
    pt::tw(p, text, &pt::bold_font(size)) + 12.0
}

fn hm_pill(
    p: &Painter,
    col: &Colors,
    x: f32,
    cy: f32,
    text: &str,
    fg: Color32,
    size: f32,
) -> f32 {
    let w = hm_pill_w(p, text, size);
    let h = size + 6.0;
    let r = Rect::from_min_size(Pos2::new(x, cy - h * 0.5), Vec2::new(w, h));
    let bg = pt::a(fg, if col.dark { 0.18 } else { 0.10 });
    p.rect(
        r,
        CornerRadius::same(6),
        bg,
        Stroke::new(1.0, pt::a(fg, 0.38)),
        StrokeKind::Inside,
    );
    pt::tm(p, text, r.center().x, cy, size, true, fg);
    x + w
}

fn hm_pill_right(
    p: &Painter,
    col: &Colors,
    right: f32,
    cy: f32,
    text: &str,
    fg: Color32,
    size: f32,
) -> f32 {
    let w = hm_pill_w(p, text, size);
    hm_pill(p, col, right - w, cy, text, fg, size);
    right - w
}

struct HmKpi {
    label: String,
    value: String,
    sub: String,
    tone: Color32,
    muted: bool,
}

impl HmKpi {
    fn new(label: &str, value: String, tone: Color32) -> Self {
        Self {
            label: label.to_string(),
            value,
            sub: String::new(),
            tone,
            muted: false,
        }
    }

    fn sub(mut self, sub: String) -> Self {
        self.sub = sub;
        self
    }

    fn muted(mut self) -> Self {
        self.muted = true;
        self
    }
}

fn hm_kpi_cell_h(lay: &HmLayout) -> f32 {
    lay.kpi_sz + lay.small_sz + 18.0 + if lay.show_secondary { 14.0 } else { 0.0 }
}

fn hm_kpi_grid_height(lay: &HmLayout, n: usize, cols: usize) -> f32 {
    if n == 0 {
        return 0.0;
    }
    let cols = cols.max(1).min(n);
    let rows = (n + cols - 1) / cols;
    let rows_f = rows as f32;
    rows_f * hm_kpi_cell_h(lay) + (rows.saturating_sub(1) as f32) * lay.gap
}

#[allow(clippy::too_many_arguments)]
fn hm_kpi_grid(
    p: &Painter,
    col: &Colors,
    lay: &HmLayout,
    x: f32,
    y: f32,
    w: f32,
    items: &[HmKpi],
    cols: usize,
) -> f32 {
    if items.is_empty() {
        return y;
    }
    let cols = cols.max(1).min(items.len());
    let gap = lay.gap;
    let cw = ((w - gap * (cols as f32 - 1.0)) / cols as f32).max(1.0);
    let ch = hm_kpi_cell_h(lay);
    for (i, it) in items.iter().enumerate() {
        let row = i / cols;
        let col_i = i % cols;
        let x0 = x + col_i as f32 * (cw + gap);
        let y0 = y + row as f32 * (ch + gap);
        let r = Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(cw, ch));
        let fill = pt::mix(col.surface, col.elevated, if col.dark { 0.30 } else { 0.55 });
        p.rect(
            r,
            CornerRadius::same(8),
            fill,
            Stroke::new(1.0, pt::a(col.border, 0.55)),
            StrokeKind::Inside,
        );
        let fg = if it.muted { col.muted } else { it.tone };
        let lf = pt::bold_font(lay.small_sz);
        let lab = hm_fit(p, &it.label, &lf, cw - 12.0);
        pt::tl(
            p,
            &lab,
            x0 + 6.0,
            y0 + 5.0 + lay.small_sz * 0.5,
            lay.small_sz,
            false,
            col.muted,
        );
        let vf = pt::bold_font(lay.kpi_sz);
        let val = hm_fit(p, &it.value, &vf, cw - 12.0);
        let vcy = y0 + 5.0 + lay.small_sz + 4.0 + lay.kpi_sz * 0.5;
        pt::tl(p, &val, x0 + 6.0, vcy, lay.kpi_sz, true, fg);
        if lay.show_secondary && !it.sub.is_empty() {
            let sf = pt::ui_font(lay.small_sz);
            let sub = hm_fit(p, &it.sub, &sf, cw - 12.0);
            pt::tl(
                p,
                &sub,
                x0 + 6.0,
                y0 + ch - 4.0 - lay.small_sz * 0.5,
                lay.small_sz,
                false,
                col.muted,
            );
        }
    }
    let rows = (items.len() + cols - 1) / cols;
    y + rows as f32 * ch + (rows.saturating_sub(1) as f32) * gap
}

fn hm_header(
    p: &Painter,
    col: &Colors,
    lay: &HmLayout,
    rect: Rect,
    title: &str,
    right: &str,
    right_fg: Color32,
) -> f32 {
    let x = rect.min.x + lay.pad;
    let cy = rect.min.y + lay.pad + lay.title_sz * 0.5;
    let rw = if right.is_empty() {
        0.0
    } else {
        pt::tw(p, right, &pt::bold_font(lay.small_sz)) + 8.0
    };
    let max_w = (rect.width() - lay.pad * 2.0 - rw).max(0.0);
    let tf = pt::bold_font(lay.title_sz);
    let fit = hm_fit(p, title, &tf, max_w);
    pt::tl(p, &fit, x, cy, lay.title_sz, true, col.ink);
    if !right.is_empty() {
        let rf = pt::bold_font(lay.small_sz);
        let rtxt = hm_fit(p, right, &rf, (rect.width() - lay.pad * 2.0 - 40.0).max(0.0));
        pt::tr(p, &rtxt, rect.max.x - lay.pad, cy, lay.small_sz, true, right_fg);
    }
    rect.min.y + lay.pad + lay.title_sz + 8.0
}

fn hm_shell(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    height: f32,
    tip: &str,
) -> (Rect, egui::Response, HmLayout) {
    let raw_w = ui.available_width();
    let lay = hmacct_layout(size, raw_w);
    let w = if raw_w.is_finite() { raw_w.max(1.0) } else { 1.0 };
    let h = if height.is_finite() { height.max(1.0) } else { 1.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter().clone();
    let cr = 12u8;
    pt::shadow(
        &p,
        rect,
        cr,
        [0, 4],
        12,
        col.shadow_ink(if col.dark { 34 } else { 14 }),
    );
    p.rect(
        rect,
        CornerRadius::same(cr),
        col.surface,
        Stroke::new(
            1.0,
            pt::mix(
                col.border,
                col.ink,
                if col.dark { 0.12 } else { 0.06 },
            ),
        ),
        StrokeKind::Inside,
    );
    pt::top_hl(&p, rect, cr, col.dark, 0.55);
    let response = if tip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tip)
    };
    (rect, response, lay)
}

// ============================================================================
// 模块 1：8787 账号实时性能摘要
// ============================================================================

pub fn hmacct_account_perf_card(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
) -> HmRenderOut {
    ui.push_id(egui::Id::new("hmacct_account_perf"), |ui| {
        let lay0 = hmacct_layout(size, ui.available_width());
        let n_items = match lay0.size {
            HmSize::S | HmSize::M => 4usize,
            HmSize::L => 6usize,
            HmSize::XL => 8usize,
        };
        let cols = lay0.cols;
        let h = lay0.pad * 2.0
            + lay0.title_sz
            + 8.0
            + hm_kpi_grid_height(&lay0, n_items, cols);
        let loaded = input.loaded_accounts;
        let st = hmacct_account_stats(&input.accounts, Some(HmScope::Gateway));
        let tip = format!(
            "8787 网关账号实时性能（独立口径，不含反代）：账号 {} · 启用 {} · 成{} 败{} · 成功率 {:.1}% · 均耗 {} · 冷却 {} · 需重登 {}",
            st.total,
            st.enabled,
            st.ok,
            st.fail,
            st.success_pct,
            hm_fmt_ms(st.avg_ms),
            st.cooling,
            st.needs_relogin
        );
        let (rect, response, lay) = hm_shell(ui, col, size, h, &tip);
        let p = ui.painter().clone();
        let right = if loaded {
            format!("成{} · 败{}", fmt_int(st.ok as i64), fmt_int(st.fail as i64))
        } else {
            "加载中…".to_string()
        };
        let y = hm_header(
            &p,
            col,
            &lay,
            rect,
            "8787 账号实时性能",
            &right,
            if loaded { col.muted } else { col.warn() },
        );
        let v = |s: String| if loaded { s } else { "—".to_string() };
        let total_calls = st.ok.saturating_add(st.fail);
        let rate_tone = hm_rate_tone(col, st.success_pct, total_calls);
        let mut items: Vec<HmKpi> = Vec::new();
        let mk = |label: &str, val: String, tone: Color32, muted: bool, sub: String| {
            let mut k = HmKpi::new(label, val, tone).sub(sub);
            if muted || !loaded {
                k = k.muted();
            }
            k
        };
        let account_item = mk(
            "账号",
            v(fmt_int(st.total as i64)),
            col.ink,
            st.total == 0,
            format!("启用 {} · 需重登 {}", st.enabled, st.needs_relogin),
        );
        let rate_item = mk(
            "成功率",
            v(format!("{:.1}%", st.success_pct)),
            rate_tone,
            total_calls == 0,
            format!("成{} / 败{}", st.ok, st.fail),
        );
        let avg_item = mk(
            "均耗",
            v(hm_fmt_ms(st.avg_ms)),
            col.info(),
            st.avg_ms <= 0.0,
            format!("在途 {}", st.inflight),
        );
        let cool_item = mk(
            "冷却中",
            v(fmt_int(st.cooling as i64)),
            if st.cooling > 0 { col.warn() } else { col.ok() },
            st.cooling == 0,
            format!("失败 {} · 限速 {}", st.failing, st.rate_limited),
        );
        match lay.size {
            HmSize::S | HmSize::M => {
                items.extend([account_item, rate_item, avg_item, cool_item]);
            }
            HmSize::L => {
                items.extend([
                    account_item,
                    mk(
                        "启用",
                        v(fmt_int(st.enabled as i64)),
                        col.info(),
                        st.enabled == 0,
                        format!("共 {}", st.total),
                    ),
                    rate_item,
                    avg_item,
                    mk(
                        "在途",
                        v(fmt_int(st.inflight as i64)),
                        col.info(),
                        st.inflight == 0,
                        "实时并发".to_string(),
                    ),
                    cool_item,
                ]);
            }
            HmSize::XL => {
                items.extend([
                    account_item,
                    mk(
                        "启用",
                        v(fmt_int(st.enabled as i64)),
                        col.info(),
                        st.enabled == 0,
                        format!("共 {}", st.total),
                    ),
                    mk(
                        "成功",
                        v(fmt_int(st.ok as i64)),
                        col.ok(),
                        st.ok == 0,
                        format!("尝试 {}", st.attempts),
                    ),
                    mk(
                        "失败",
                        v(fmt_int(st.fail as i64)),
                        if st.fail > 0 { col.bad() } else { col.ok() },
                        st.fail == 0,
                        format!("连败告警 {}", st.failing),
                    ),
                    rate_item,
                    avg_item,
                    mk(
                        "在途",
                        v(fmt_int(st.inflight as i64)),
                        col.info(),
                        st.inflight == 0,
                        format!("限速 {}", st.rate_limited),
                    ),
                    cool_item,
                ]);
            }
        }
        let x = rect.min.x + lay.pad;
        let w = (rect.width() - lay.pad * 2.0).max(1.0);
        hm_kpi_grid(&p, col, &lay, x, y, w, &items, lay.cols);
        HmRenderOut::new(response)
    })
    .inner
}

// ============================================================================
// 模块 2 / 3：冷却账号实时清单（8787 网关 / 反代独立）
// ============================================================================

fn hm_cool_list_impl(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
    scope: HmScope,
    title: &str,
) -> HmRenderOut {
    let lay0 = hmacct_layout(size, ui.available_width());
    let rows = hmacct_cooldown_rows(&input.accounts, scope);
    let show_n = if input.loaded_accounts {
        rows.len().min(lay0.max_rows)
    } else {
        0
    };
    let notice = if !input.loaded_accounts {
        Some("账号数据加载中…")
    } else if rows.is_empty() {
        Some(if scope == HmScope::Gateway {
            "当前无冷却 / 限速的 8787 网关账号"
        } else {
            "当前无冷却 / 限速的反代账号"
        })
    } else {
        None
    };
    let body_n = if notice.is_some() { 1 } else { show_n };
    let hidden = if notice.is_none() {
        rows.len().saturating_sub(show_n)
    } else {
        0
    };
    let footer_h = if hidden > 0 { lay0.small_sz + 5.0 } else { 0.0 };
    let h = lay0.pad * 2.0
        + lay0.title_sz
        + 8.0
        + body_n as f32 * lay0.row_h
        + footer_h;
    let tip = format!(
        "{}：共 {} 个冷却 / 限速账号；商汤置顶，剩余秒 0.1s 精度（≤2s 显示「2s 递增」标识）",
        scope.label(),
        rows.len()
    );
    let (rect, response, lay) = hm_shell(ui, col, size, h, &tip);
    let p = ui.painter().clone();
    let right = if input.loaded_accounts {
        format!("{} 个", rows.len())
    } else {
        "加载中…".to_string()
    };
    let y = hm_header(
        &p,
        col,
        &lay,
        rect,
        title,
        &right,
        if input.loaded_accounts { col.muted } else { col.warn() },
    );
    let x0 = rect.min.x + lay.pad;
    let x1 = rect.max.x - lay.pad;
    let inner_w = (x1 - x0).max(1.0);
    if let Some(msg) = notice {
        let r = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(inner_w, lay.row_h));
        p.rect(
            r,
            CornerRadius::same(6),
            pt::a(col.ink, if col.dark { 0.025 } else { 0.02 }),
            Stroke::NONE,
            StrokeKind::Inside,
        );
        let f = pt::ui_font(lay.body_sz);
        let t = hm_fit(&p, msg, &f, inner_w - 10.0);
        pt::tl(
            &p,
            &t,
            x0 + 8.0,
            r.center().y,
            lay.body_sz,
            false,
            if input.loaded_accounts { col.muted } else { col.warn() },
        );
    } else {
        for (i, row) in rows.iter().take(show_n).enumerate() {
            let ry = y + i as f32 * lay.row_h;
            let rr = Rect::from_min_size(Pos2::new(x0, ry), Vec2::new(inner_w, lay.row_h));
            if i % 2 == 0 {
                p.rect(
                    rr,
                    CornerRadius::same(6),
                    pt::a(col.ink, if col.dark { 0.025 } else { 0.02 }),
                    Stroke::NONE,
                    StrokeKind::Inside,
                );
            }
            let cy = rr.center().y;
            let hard = row.is_hard_cooled();
            let fg = if hard { col.warn() } else { col.info() };
            let dot_c = if row.is_sensenova() {
                col.accent
            } else if hard {
                col.warn()
            } else {
                col.info()
            };
            p.circle_filled(Pos2::new(x0 + 9.0, cy), 3.0, dot_c);
            let mut cx = x0 + 18.0;
            let badge_sz = lay.small_sz.max(9.0) - 1.0;
            if row.is_sensenova() {
                cx = hm_pill(&p, col, cx, cy, "商汤", col.accent, badge_sz) + 5.0;
            }
            let cd_secs = if hard {
                row.effective_cool()
            } else {
                row.effective_rate()
            };
            if cd_secs > 0.0 && cd_secs <= 2.0 {
                cx = hm_pill(&p, col, cx, cy, "2s 递增", col.warn(), badge_sz) + 5.0;
            }
            let cool_txt = hmacct_row_cool_text(row);
            let cool_sz = lay.body_sz + 0.5;
            let cool_w = pt::tw(&p, &cool_txt, &pt::mono_font(cool_sz));
            pt::tmono_r(
                &p,
                &cool_txt,
                x1 - 3.0,
                cy,
                cool_sz,
                fg,
            );
            let name_max = (x1 - 3.0 - cool_w - 8.0 - cx).max(0.0);
            let full_name = row.display_name();
            let shown = if lay.size == HmSize::S || lay.narrow {
                hmacct_mask_name(&full_name)
            } else {
                full_name
            };
            let multif = lay.show_secondary && lay.row_h >= 32.0;
            if multif {
                let nf = pt::bold_font(lay.body_sz);
                let nt = hm_fit(&p, &shown, &nf, name_max);
                pt::tl(&p, &nt, cx, cy - 6.0, lay.body_sz, true, col.ink);
                let sub = {
                    let mut s = String::new();
                    if !row.gid.is_empty() {
                        s.push_str(&row.gid);
                    } else if !row.provider.is_empty() {
                        s.push_str(&row.provider);
                    }
                    if s.is_empty() {
                        s.push_str(&format!("连败{}", row.consec_fail));
                    } else {
                        s.push_str(&format!(" · 连败{} · 限速命中{}", row.consec_fail, row.rate_hits));
                    }
                    s
                };
                let sf = pt::ui_font(lay.small_sz);
                let st = hm_fit(&p, &sub, &sf, name_max);
                pt::tl(&p, &st, cx, cy + 7.0, lay.small_sz, false, col.muted);
            } else {
                let nf = pt::bold_font(lay.body_sz);
                let nt = hm_fit(&p, &shown, &nf, name_max);
                pt::tl(&p, &nt, cx, cy, lay.body_sz, true, col.ink);
            }
        }
    }
    if hidden > 0 {
        let fy = y + body_n as f32 * lay.row_h + 5.0;
        let f = pt::ui_font(lay.small_sz);
        let t = format!("另有 {} 个未显示，增大尺寸或宽度查看", hidden);
        let t = hm_fit(&p, &t, &f, inner_w);
        pt::tl(&p, &t, x0, fy + lay.small_sz * 0.5, lay.small_sz, false, col.muted);
    }
    HmRenderOut::new(response)
}

pub fn hmacct_cooldown_list_card(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
) -> HmRenderOut {
    ui.push_id(egui::Id::new("hmacct_cooldown_list"), |ui| {
        hm_cool_list_impl(ui, col, size, input, HmScope::Gateway, "8787 冷却账号清单")
    })
    .inner
}

pub fn hmacct_relay_cooldown_card(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
) -> HmRenderOut {
    ui.push_id(egui::Id::new("hmacct_relay_cooldown"), |ui| {
        hm_cool_list_impl(ui, col, size, input, HmScope::Relay, "反代账号冷却清单")
    })
    .inner
}

// ============================================================================
// 模块 4 / 5：普通今日签到 / 反代今日签到（独立模块）
// ============================================================================

fn hm_checkin_card_impl(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
    relay: bool,
) -> HmRenderOut {
    let lay0 = hmacct_layout(size, ui.available_width());
    let s = if relay {
        &input.checkin.relay
    } else {
        &input.checkin.normal
    };
    let loaded = s.loaded;
    let n_items = if lay0.size == HmSize::XL { 5 } else { 4 };
    let cols = if lay0.size == HmSize::XL {
        lay0.cols.min(5)
    } else {
        lay0.cols.min(4)
    };
    let footer = matches!(lay0.size, HmSize::L | HmSize::XL);
    let footer_h = if footer { lay0.small_sz + 6.0 } else { 0.0 };
    let h = lay0.pad * 2.0
        + lay0.title_sz
        + 8.0
        + hm_kpi_grid_height(&lay0, n_items, cols)
        + footer_h;
    let title = if relay {
        "反代今日签到"
    } else {
        "普通今日签到"
    };
    let tip = if loaded {
        format!(
            "{}（{}）：已签 {} · 失败 {} · 待签 {} · 成功率 {:.1}% · 风险跳过 {}",
            title,
            if relay { "独立口径，不含普通站点" } else { "普通站点口径，不含反代" },
            s.ok,
            s.failed,
            s.pending,
            s.success(),
            s.risk_skip
        )
    } else {
        format!("{title}：签到数据加载中…")
    };
    let (rect, response, lay) = hm_shell(ui, col, size, h, &tip);
    let p = ui.painter().clone();
    let right = if !loaded {
        "加载中…".to_string()
    } else if relay {
        "独立口径".to_string()
    } else if let Some(v) = s.today_in {
        format!("今日 {}", hm_money_plus(Some(v)))
    } else {
        "普通站点".to_string()
    };
    let y = hm_header(
        &p,
        col,
        &lay,
        rect,
        title,
        &right,
        if loaded { col.muted } else { col.warn() },
    );
    let v = |x: String| if loaded { x } else { "—".to_string() };
    let attempts = s.ok.saturating_add(s.failed);
    let rate_tone = hm_rate_tone(col, s.success(), attempts);
    let mk = |label: &str, val: String, tone: Color32, muted: bool, sub: String| {
        let mut k = HmKpi::new(label, val, tone).sub(sub);
        if muted || !loaded {
            k = k.muted();
        }
        k
    };
    let ok_item = mk(
        "成功",
        v(fmt_int(s.ok as i64)),
        col.ok(),
        s.ok == 0,
        format!("共 {} 个", s.total),
    );
    let fail_item = mk(
        "失败",
        v(fmt_int(s.failed as i64)),
        if s.failed > 0 { col.bad() } else { col.ok() },
        s.failed == 0,
        format!("失败标记 {}", s.failing),
    );
    let pending_item = mk(
        "待签",
        v(fmt_int(s.pending as i64)),
        if s.pending > 0 { col.warn() } else { col.ok() },
        s.pending == 0,
        format!("跳过 {}", s.risk_skip),
    );
    let rate_item = mk(
        "成功率",
        v(format!("{:.1}%", s.success())),
        rate_tone,
        attempts == 0,
        format!("成{} / 败{}", s.ok, s.failed),
    );
    let mut items = vec![ok_item, fail_item, pending_item, rate_item];
    if lay.size == HmSize::XL {
        items.push(mk(
            "风险跳过",
            v(fmt_int(s.risk_skip as i64)),
            if s.risk_skip > 0 { col.warn() } else { col.ok() },
            s.risk_skip == 0,
            format!("{} 独立口径", if relay { "反代" } else { "普通" }),
        ));
    }
    let x = rect.min.x + lay.pad;
    let w = (rect.width() - lay.pad * 2.0).max(1.0);
    let gy = hm_kpi_grid(&p, col, &lay, x, y, w, &items, cols);
    if footer {
        let fy = gy + lay.gap + 2.0 + lay.small_sz * 0.5;
        let f = pt::ui_font(lay.small_sz);
        let text = if loaded {
            format!(
                "总数 {} · 风险跳过 {} · 失败标记 {} · 口径：{}",
                s.total,
                s.risk_skip,
                s.failing,
                if relay { "反代签到（独立，不并入普通站点）" } else { "普通站点签到（不含反代）" }
            )
        } else {
            "签到数据加载中…".to_string()
        };
        let t = hm_fit(&p, &text, &f, w);
        pt::tl(&p, &t, x, fy, lay.small_sz, false, if loaded { col.muted } else { col.warn() });
    }
    HmRenderOut::new(response)
}

pub fn hmacct_normal_checkin_card(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
) -> HmRenderOut {
    ui.push_id(egui::Id::new("hmacct_normal_checkin"), |ui| {
        hm_checkin_card_impl(ui, col, size, input, false)
    })
    .inner
}

pub fn hmacct_relay_checkin_card(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
) -> HmRenderOut {
    ui.push_id(egui::Id::new("hmacct_relay_checkin"), |ui| {
        hm_checkin_card_impl(ui, col, size, input, true)
    })
    .inner
}

// ============================================================================
// 模块 6 / 13：反代今日调用 / 8787 今日调用（独立模块）
// ============================================================================

fn hm_calls_card_impl(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
    scope: HmScope,
) -> HmRenderOut {
    let lay0 = hmacct_layout(size, ui.available_width());
    let part = if scope == HmScope::Gateway {
        &input.calls.gateway
    } else {
        &input.calls.relay
    };
    let loaded = part.loaded;
    let title = if scope == HmScope::Gateway {
        "8787 今日调用"
    } else {
        "反代今日调用"
    };
    let n_items = if lay0.size == HmSize::XL { 6 } else { 5 };
    let cols = if lay0.size == HmSize::S {
        lay0.cols
    } else if lay0.size == HmSize::XL {
        lay0.cols.min(6)
    } else {
        lay0.cols.min(5)
    };
    let footer = matches!(lay0.size, HmSize::L | HmSize::XL);
    let footer_h = if footer { lay0.small_sz + 6.0 } else { 0.0 };
    let h = lay0.pad * 2.0
        + lay0.title_sz
        + 8.0
        + hm_kpi_grid_height(&lay0, n_items, cols)
        + footer_h;
    let tip = if loaded {
        format!(
            "{}（独立口径，不混算另一通道）：{}",
            title,
            hmacct_calls_line(part)
        )
    } else {
        format!("{}：今日调用加载中…", title)
    };
    let (rect, response, lay) = hm_shell(ui, col, size, h, &tip);
    let p = ui.painter().clone();
    let right = if !loaded {
        "加载中…".to_string()
    } else if lay.narrow {
        String::new()
    } else {
        format!("成{} · 败{}", part.ok, part.fail)
    };
    let y = hm_header(
        &p,
        col,
        &lay,
        rect,
        title,
        &right,
        if loaded { col.muted } else { col.warn() },
    );
    let v = |x: String| if loaded { x } else { "—".to_string() };
    let total = part.total();
    let rate_tone = hm_rate_tone(col, part.success_pct, total);
    let mk = |label: &str, val: String, tone: Color32, muted: bool, sub: String| {
        let mut k = HmKpi::new(label, val, tone).sub(sub);
        if muted || !loaded {
            k = k.muted();
        }
        k
    };
    let mut items = vec![
        mk(
            "成功",
            v(fmt_int(part.ok as i64)),
            col.ok(),
            part.ok == 0,
            format!("总调用 {}", total),
        ),
        mk(
            "失败",
            v(fmt_int(part.fail as i64)),
            if part.fail > 0 { col.bad() } else { col.ok() },
            part.fail == 0,
            format!("成功率 {:.1}%", part.success_pct),
        ),
        mk(
            "成功率",
            v(format!("{:.1}%", part.success_pct)),
            rate_tone,
            total == 0,
            format!("成{} / 败{}", part.ok, part.fail),
        ),
        mk(
            "速率",
            v(format!("{:.1}/分", part.req_per_min)),
            col.info(),
            part.req_per_min <= 0.0,
            "每分钟请求".to_string(),
        ),
        mk(
            "均耗时",
            v(hm_fmt_ms(part.avg_ms)),
            col.info(),
            part.avg_ms <= 0.0,
            "今日平均".to_string(),
        ),
    ];
    if lay.size == HmSize::XL {
        items.push(mk(
            "总调用",
            v(fmt_int(total as i64)),
            col.ink,
            total == 0,
            if scope == HmScope::Gateway { "8787 独立池" } else { "反代独立池" }.to_string(),
        ));
    }
    let x = rect.min.x + lay.pad;
    let w = (rect.width() - lay.pad * 2.0).max(1.0);
    let gy = hm_kpi_grid(&p, col, &lay, x, y, w, &items, cols);
    if footer {
        let fy = gy + lay.gap + 2.0 + lay.small_sz * 0.5;
        let f = pt::mono_font(lay.small_sz);
        let text = hmacct_calls_line(part);
        let t = hm_fit(&p, &text, &f, w);
        pt::tmono_l(
            &p,
            &t,
            x,
            fy,
            lay.small_sz,
            if loaded { col.muted } else { col.warn() },
        );
    }
    HmRenderOut::new(response)
}

pub fn hmacct_relay_calls_card(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
) -> HmRenderOut {
    ui.push_id(egui::Id::new("hmacct_relay_calls"), |ui| {
        hm_calls_card_impl(ui, col, size, input, HmScope::Relay)
    })
    .inner
}

pub fn hmacct_gateway_calls_card(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
) -> HmRenderOut {
    ui.push_id(egui::Id::new("hmacct_gateway_calls"), |ui| {
        hm_calls_card_impl(ui, col, size, input, HmScope::Gateway)
    })
    .inner
}

// ============================================================================
// 模块 7：8787 vs 反代双口径（不混算）
// ============================================================================

struct HmDualBlock {
    label: &'static str,
    right: String,
    lines: Vec<String>,
}

pub fn hmacct_dual_scope_card(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
) -> HmRenderOut {
    ui.push_id(egui::Id::new("hmacct_dual_scope"), |ui| {
        let lay0 = hmacct_layout(size, ui.available_width());
        let slots = match lay0.size {
            HmSize::S => 2usize,
            HmSize::M => 3usize,
            HmSize::L | HmSize::XL => 4usize,
        };
        let line_h = if lay0.narrow {
            (lay0.row_h * 0.88).max(20.0)
        } else {
            lay0.row_h
        };
        let block_h = 6.0 + slots as f32 * line_h;
        let stacked = lay0.size == HmSize::S || lay0.narrow;
        let h = lay0.pad * 2.0
            + lay0.title_sz
            + 8.0
            + if stacked {
                block_h * 2.0 + lay0.gap
            } else {
                block_h
            };
        let st_g = hmacct_account_stats(&input.accounts, Some(HmScope::Gateway));
        let st_r = hmacct_account_stats(&input.accounts, Some(HmScope::Relay));
        let la = input.loaded_accounts;
        let mk_block = |gw: bool| -> HmDualBlock {
            let st = if gw { &st_g } else { &st_r };
            let part = if gw {
                &input.calls.gateway
            } else {
                &input.calls.relay
            };
            let ck = if gw {
                &input.checkin.normal
            } else {
                &input.checkin.relay
            };
            let label = if gw { "8787 网关" } else { "反代" };
            let right = if lay0.size == HmSize::S {
                if la {
                    format!("号{} · 冷{}", st.total, st.cooling)
                } else {
                    "加载中…".to_string()
                }
            } else {
                "独立口径".to_string()
            };
            let acct = if la {
                format!(
                    "账号 {}（启用 {}）· 冷却 {} · 限速 {} · 异常 {} · 需重登 {}",
                    st.total, st.enabled, st.cooling, st.rate_limited, st.failing, st.needs_relogin
                )
            } else {
                "账号数据加载中…".to_string()
            };
            let calls_short = if part.loaded {
                format!(
                    "今日调用 成{} 败{} · 成功率{:.1}%",
                    part.ok, part.fail, part.success_pct
                )
            } else {
                "今日调用加载中…".to_string()
            };
            let calls_full = if part.loaded {
                format!(
                    "{} · 速率{:.1}/分 · 均{}",
                    calls_short,
                    part.req_per_min,
                    hm_fmt_ms(part.avg_ms)
                )
            } else {
                calls_short.clone()
            };
            let ck_short = if ck.loaded {
                format!("成{}/待{}", ck.ok, ck.pending)
            } else {
                "加载中…".to_string()
            };
            let ck_long = if ck.loaded {
                format!(
                    "成{} 败{} 待{} 成功率{:.1}%",
                    ck.ok,
                    ck.failed,
                    ck.pending,
                    ck.success()
                )
            } else {
                "加载中…".to_string()
            };
            let mut lines: Vec<String> = Vec::with_capacity(slots.saturating_sub(1));
            match slots {
                2 => {
                    lines.push(format!("{} · 签到 {}", calls_short, ck_short));
                }
                3 => {
                    lines.push(acct);
                    lines.push(format!("{} · 签到 {}", calls_short, ck_long));
                }
                _ => {
                    lines.push(acct);
                    lines.push(calls_full);
                    lines.push(format!("签到 {}", ck_long));
                }
            }
            HmDualBlock { label, right, lines }
        };
        let blocks = [mk_block(true), mk_block(false)];
        let tip = format!(
            "双口径隔离（不混算）：8787 网关 = 账号 + 网关调用 + 普通签到；反代 = 反代账号 + 反代调用 + 反代签到。\n{}\n{}",
            blocks[0]
                .lines
                .iter()
                .map(|s| format!("· {s}"))
                .collect::<Vec<_>>()
                .join("\n"),
            blocks[1]
                .lines
                .iter()
                .map(|s| format!("· {s}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        let (rect, response, lay) = hm_shell(ui, col, size, h, &tip);
        let p = ui.painter().clone();
        let y = hm_header(
            &p,
            col,
            &lay,
            rect,
            "双口径隔离：8787 vs 反代",
            if lay.narrow { "" } else { "不混算" },
            col.accent,
        );
        let x0 = rect.min.x + lay.pad;
        let total_w = (rect.width() - lay.pad * 2.0).max(1.0);
        let panel_w = if stacked {
            total_w
        } else {
            ((total_w - lay.gap) * 0.5).max(1.0)
        };
        for (i, b) in blocks.iter().enumerate() {
            let (px, py) = if stacked {
                (x0, y + i as f32 * (block_h + lay.gap))
            } else {
                (x0 + i as f32 * (panel_w + lay.gap), y)
            };
            let pr = Rect::from_min_size(Pos2::new(px, py), Vec2::new(panel_w, block_h));
            let fill = pt::mix(col.surface, col.elevated, if col.dark { 0.34 } else { 0.55 });
            p.rect(
                pr,
                CornerRadius::same(9),
                fill,
                Stroke::new(1.0, pt::a(col.border, 0.60)),
                StrokeKind::Inside,
            );
            let bar_col = if i == 0 { col.accent } else { col.info() };
            let bar = Rect::from_min_size(
                Pos2::new(pr.min.x, pr.min.y + 5.0),
                Vec2::new(2.5, (block_h - 10.0).max(0.0)),
            );
            p.rect_filled(bar, CornerRadius::same(2), bar_col);
            let hcy = py + 3.0 + line_h * 0.5;
            p.circle_filled(Pos2::new(px + 11.0, hcy), 3.0, bar_col);
            let hf = pt::bold_font(lay.body_sz);
            let rw = if b.right.is_empty() {
                0.0
            } else {
                pt::tw(&p, &b.right, &pt::bold_font(lay.small_sz)) + 8.0
            };
            let title_max = (panel_w - 18.0 - 8.0 - rw).max(0.0);
            let ht = hm_fit(&p, b.label, &hf, title_max);
            pt::tl(&p, &ht, px + 18.0, hcy, lay.body_sz, true, col.ink);
            if !b.right.is_empty() {
                let rf = pt::bold_font(lay.small_sz);
                let rt = hm_fit(&p, &b.right, &rf, (panel_w * 0.55).max(0.0));
                pt::tr(
                    &p,
                    &rt,
                    pr.max.x - 8.0,
                    hcy,
                    lay.small_sz,
                    true,
                    col.muted,
                );
            }
            for (li, line) in b.lines.iter().enumerate() {
                let lcy = py + 3.0 + line_h * (li as f32 + 1.5);
                let f = pt::ui_font(lay.body_sz);
                let t = hm_fit(&p, line, &f, (panel_w - 22.0).max(0.0));
                let lc = if li == 0 && slots >= 3 {
                    col.muted
                } else {
                    col.ink
                };
                pt::tl(&p, &t, px + 12.0, lcy, lay.body_sz, false, lc);
            }
        }
        HmRenderOut::new(response)
    })
    .inner
}

// ============================================================================
// 模块 8：账号失败 / 重登告警
// ============================================================================

pub fn hmacct_alert_card(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
) -> HmRenderOut {
    ui.push_id(egui::Id::new("hmacct_alert"), |ui| {
        let lay0 = hmacct_layout(size, ui.available_width());
        let alerts = hmacct_alerts(&input.accounts);
        let show_n = if input.loaded_accounts {
            alerts.len().min(lay0.max_rows)
        } else {
            0
        };
        let notice = if !input.loaded_accounts {
            Some("账号数据加载中…")
        } else if alerts.is_empty() {
            Some("当前无失败 / 重登告警")
        } else {
            None
        };
        let body_n = if notice.is_some() { 1 } else { show_n };
        let hidden = if notice.is_none() {
            alerts.len().saturating_sub(show_n)
        } else {
            0
        };
        let footer_h = if hidden > 0 { lay0.small_sz + 5.0 } else { 0.0 };
        let h = lay0.pad * 2.0
            + lay0.title_sz
            + 8.0
            + body_n as f32 * lay0.row_h
            + footer_h;
        let n_relogin = alerts
            .iter()
            .filter(|a| a.kind == HmAlertKind::NeedsRelogin)
            .count();
        let tip = format!(
            "账号失败 / 重登告警：共 {} 条（需重登 {} 条）；优先级：需重登 > 连续失败 > 一般错误",
            alerts.len(),
            n_relogin
        );
        let (rect, response, lay) = hm_shell(ui, col, size, h, &tip);
        let p = ui.painter().clone();
        let right = if !input.loaded_accounts {
            "加载中…".to_string()
        } else if alerts.is_empty() {
            "正常".to_string()
        } else {
            format!("{} 条 · 重登 {}", alerts.len(), n_relogin)
        };
        let y = hm_header(
            &p,
            col,
            &lay,
            rect,
            "账号失败 / 重登告警",
            &right,
            if !input.loaded_accounts {
                col.warn()
            } else if alerts.is_empty() {
                col.ok()
            } else {
                col.bad()
            },
        );
        let x0 = rect.min.x + lay.pad;
        let x1 = rect.max.x - lay.pad;
        let inner_w = (x1 - x0).max(1.0);
        if let Some(msg) = notice {
            let r = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(inner_w, lay.row_h));
            p.rect(
                r,
                CornerRadius::same(6),
                pt::a(col.ink, if col.dark { 0.025 } else { 0.02 }),
                Stroke::NONE,
                StrokeKind::Inside,
            );
            let f = pt::ui_font(lay.body_sz);
            let t = hm_fit(&p, msg, &f, inner_w - 10.0);
            let fg = if !input.loaded_accounts {
                col.warn()
            } else {
                col.muted
            };
            pt::tl(&p, &t, x0 + 8.0, r.center().y, lay.body_sz, false, fg);
        } else {
            let badge_sz = lay.small_sz.max(9.0) - 1.0;
            for (i, a) in alerts.iter().take(show_n).enumerate() {
                let ry = y + i as f32 * lay.row_h;
                let rr = Rect::from_min_size(Pos2::new(x0, ry), Vec2::new(inner_w, lay.row_h));
                if i % 2 == 0 {
                    p.rect(
                        rr,
                        CornerRadius::same(6),
                        pt::a(col.ink, if col.dark { 0.025 } else { 0.02 }),
                        Stroke::NONE,
                        StrokeKind::Inside,
                    );
                }
                let cy = rr.center().y;
                let kf = match a.kind {
                    HmAlertKind::NeedsRelogin => col.bad(),
                    HmAlertKind::ConsecutiveFail => col.warn(),
                    HmAlertKind::LastError => col.info(),
                };
                let mut cx = hm_pill(&p, col, x0 + 6.0, cy, a.kind.label(), kf, badge_sz) + 6.0;
                let scope_txt = if a.scope == HmScope::Gateway { "8787" } else { "反代" };
                let sf = pt::bold_font(lay.small_sz);
                let scope_fit = hm_fit(&p, scope_txt, &sf, inner_w * 0.25);
                pt::tl(&p, &scope_fit, cx, cy, lay.small_sz, true, col.muted);
                cx += pt::tw(&p, &scope_fit, &sf) + 6.0;
                let meta = if a.kind == HmAlertKind::NeedsRelogin && a.consec_fail > 0 {
                    format!("连败{}", a.consec_fail)
                } else if a.consec_fail > 0 {
                    format!("连败{}", a.consec_fail)
                } else if a.cool_left_s > 0.0 {
                    format!("冷却 {}", hmacct_fmt_cooldown(a.cool_left_s))
                } else {
                    String::new()
                };
                let mf = pt::mono_font(lay.small_sz);
                let meta_w = if meta.is_empty() {
                    0.0
                } else {
                    pt::tw(&p, &meta, &mf) + 8.0
                };
                if !meta.is_empty() {
                    let mt = hm_fit(&p, &meta, &mf, inner_w * 0.3);
                    pt::tmono_r(&p, &mt, x1 - 4.0, cy, lay.small_sz, kf);
                }
                let right_limit = (x1 - 4.0 - meta_w).max(cx);
                let nf = pt::bold_font(lay.body_sz);
                if lay.show_secondary && right_limit - cx > 120.0 {
                    let name_max = ((right_limit - cx) * 0.42).max(40.0);
                    let nt = hm_fit(&p, &a.name, &nf, name_max);
                    pt::tl(&p, &nt, cx, cy, lay.body_sz, true, col.ink);
                    let dx = cx + pt::tw(&p, &nt, &nf) + 8.0;
                    if dx < right_limit - 8.0 {
                        let df = pt::ui_font(lay.small_sz);
                        let dt = hm_fit(&p, &a.detail, &df, right_limit - dx);
                        pt::tl(&p, &dt, dx, cy, lay.small_sz, false, col.muted);
                    }
                } else {
                    let nt = hm_fit(&p, &a.name, &nf, (right_limit - cx).max(0.0));
                    pt::tl(&p, &nt, cx, cy, lay.body_sz, true, col.ink);
                }
            }
        }
        if hidden > 0 {
            let fy = y + body_n as f32 * lay.row_h + 5.0;
            let f = pt::ui_font(lay.small_sz);
            let t = format!("另有 {} 条告警未显示，增大尺寸或宽度查看", hidden);
            let t = hm_fit(&p, &t, &f, inner_w);
            pt::tl(
                &p,
                &t,
                x0,
                fy + lay.small_sz * 0.5,
                lay.small_sz,
                false,
                col.muted,
            );
        }
        HmRenderOut::new(response)
    })
    .inner
}

// ============================================================================
// 模块 9：最近调用列表
// ============================================================================

pub fn hmacct_recent_calls_card(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
) -> HmRenderOut {
    ui.push_id(egui::Id::new("hmacct_recent_calls"), |ui| {
        let lay0 = hmacct_layout(size, ui.available_width());
        let rows = &input.recent;
        let show_n = if input.loaded_recent || !rows.is_empty() {
            rows.len().min(lay0.max_rows)
        } else {
            0
        };
        let notice = if rows.is_empty() {
            Some(if input.loaded_recent {
                "暂无调用记录"
            } else {
                "调用流水加载中…"
            })
        } else {
            None
        };
        let body_n = if notice.is_some() { 1 } else { show_n };
        let hidden = if notice.is_none() {
            rows.len().saturating_sub(show_n)
        } else {
            0
        };
        let footer_h = if hidden > 0 { lay0.small_sz + 5.0 } else { 0.0 };
        let h = lay0.pad * 2.0
            + lay0.title_sz
            + 8.0
            + body_n as f32 * lay0.row_h
            + footer_h;
        let tip = format!(
            "最近调用：共 {} 条，当前显示最多 {} 条；点击行回传下标；8787 与反代分别标记",
            rows.len(),
            show_n
        );
        let (rect, response, lay) = hm_shell(ui, col, size, h, &tip);
        let p = ui.painter().clone();
        let right = if rows.is_empty() {
            if input.loaded_recent {
                "0 条".to_string()
            } else {
                "加载中…".to_string()
            }
        } else {
            format!("{} 条", rows.len())
        };
        let y = hm_header(
            &p,
            col,
            &lay,
            rect,
            "最近调用",
            &right,
            if rows.is_empty() && !input.loaded_recent {
                col.warn()
            } else {
                col.muted
            },
        );
        let x0 = rect.min.x + lay.pad;
        let x1 = rect.max.x - lay.pad;
        let inner_w = (x1 - x0).max(1.0);
        let mut clicked_index: Option<usize> = None;
        if let Some(msg) = notice {
            let r = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(inner_w, lay.row_h));
            p.rect(
                r,
                CornerRadius::same(6),
                pt::a(col.ink, if col.dark { 0.025 } else { 0.02 }),
                Stroke::NONE,
                StrokeKind::Inside,
            );
            let f = pt::ui_font(lay.body_sz);
            let t = hm_fit(&p, msg, &f, inner_w - 10.0);
            let fg = if !input.loaded_recent && rows.is_empty() {
                col.warn()
            } else {
                col.muted
            };
            pt::tl(&p, &t, x0 + 8.0, r.center().y, lay.body_sz, false, fg);
        } else {
            let badge_sz = lay.small_sz.max(9.0) - 1.0;
            for (i, row) in rows.iter().take(show_n).enumerate() {
                let ry = y + i as f32 * lay.row_h;
                let rr = Rect::from_min_size(Pos2::new(x0, ry), Vec2::new(inner_w, lay.row_h));
                let rresp = ui.interact(
                    rr,
                    egui::Id::new(("hmacct_recent_row", i)),
                    Sense::click(),
                );
                let hovered = rresp.hovered();
                if rresp.clicked() {
                    clicked_index = Some(i);
                }
                if hovered {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let bg = if hovered {
                    pt::a(col.accent, if col.dark { 0.12 } else { 0.07 })
                } else if i % 2 == 0 {
                    pt::a(col.ink, if col.dark { 0.025 } else { 0.02 })
                } else {
                    Color32::TRANSPARENT
                };
                p.rect(rr, CornerRadius::same(6), bg, Stroke::NONE, StrokeKind::Inside);
                let cy = rr.center().y;
                let time_txt = if row.ts_ms > 0 {
                    pt::fmt_hm((row.ts_ms / 1000) as i64)
                } else {
                    "--:--".to_string()
                };
                let tf = pt::mono_font(lay.small_sz);
                let time_fit = hm_fit(&p, &time_txt, &tf, 48.0);
                let time_w = pt::tw(&p, &time_fit, &tf);
                pt::tmono_l(&p, &time_fit, x0 + 6.0, cy, lay.small_sz, col.muted);
                let mut cx = x0 + 6.0 + time_w + 7.0;
                let dot_c = if row.ok { col.ok() } else { col.bad() };
                p.circle_filled(Pos2::new(cx + 3.0, cy), 3.0, dot_c);
                cx += 11.0;
                let (scope_txt, scope_fg) = match row.scope {
                    HmScope::Gateway => ("8787", col.accent),
                    HmScope::Relay => ("反代", col.info()),
                };
                let pill_txt = if lay.narrow && row.scope == HmScope::Relay {
                    "反"
                } else {
                    scope_txt
                };
                cx = hm_pill(&p, col, cx, cy, pill_txt, scope_fg, badge_sz) + 6.0;
                let ms_txt = hm_fmt_ms(row.ms);
                let right_txt = if !row.ok && row.status > 0 {
                    format!("HTTP {} · {}", row.status, ms_txt)
                } else {
                    ms_txt
                };
                let rf = pt::mono_font(lay.small_sz);
                let right_fit = hm_fit(&p, &right_txt, &rf, inner_w * 0.42);
                let rw = pt::tw(&p, &right_fit, &rf);
                pt::tmono_r(
                    &p,
                    &right_fit,
                    x1 - 5.0,
                    cy,
                    lay.small_sz,
                    if row.ok { col.muted } else { col.bad() },
                );
                let main_max = (x1 - 5.0 - rw - 8.0 - cx).max(0.0);
                let mut main = if !row.model.trim().is_empty() {
                    row.model.clone()
                } else if !row.gid.trim().is_empty() {
                    row.gid.clone()
                } else {
                    "（未知模型）".to_string()
                };
                if lay.show_secondary || lay.size == HmSize::XL {
                    let extra = if !row.account.trim().is_empty() {
                        row.account.trim()
                    } else if !row.provider.trim().is_empty() {
                        row.provider.trim()
                    } else {
                        ""
                    };
                    if !extra.is_empty() {
                        main.push_str(" · ");
                        main.push_str(extra);
                    }
                }
                let mf = pt::bold_font(lay.body_sz);
                let main_fit = hm_fit(&p, &main, &mf, main_max);
                pt::tl(&p, &main_fit, cx, cy, lay.body_sz, true, col.ink);
                let tip = format!(
                    "{} {} · {} · {}{}\n耗时 {} · 状态 {}{}",
                    scope_txt,
                    time_txt,
                    if row.ok { "成功" } else { "失败" },
                    if row.model.is_empty() { "（未知模型）" } else { row.model.as_str() },
                    if row.account.is_empty() {
                        String::new()
                    } else {
                        format!(" · 账号 {}", row.account)
                    },
                    hm_fmt_ms(row.ms),
                    if row.status > 0 { row.status.to_string() } else { "—".to_string() },
                    if row.detail.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", row.detail)
                    }
                );
                let _ = rresp.on_hover_text(tip);
            }
        }
        if hidden > 0 {
            let fy = y + body_n as f32 * lay.row_h + 5.0;
            let f = pt::ui_font(lay.small_sz);
            let t = format!("另有 {} 条调用未显示，增大尺寸或宽度查看", hidden);
            let t = hm_fit(&p, &t, &f, inner_w);
            pt::tl(
                &p,
                &t,
                x0,
                fy + lay.small_sz * 0.5,
                lay.small_sz,
                false,
                col.muted,
            );
        }
        let mut out = HmRenderOut::new(response);
        out.clicked_index = clicked_index;
        out
    })
    .inner
}

// ============================================================================
// 模块 10：常用运维
// ============================================================================

pub fn hmacct_ops_card(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
) -> HmRenderOut {
    ui.push_id(egui::Id::new("hmacct_ops"), |ui| {
        let lay0 = hmacct_layout(size, ui.available_width());
        let loaded = input.loaded_accounts || input.loaded_checkin || input.loaded_groups;
        let st_all = hmacct_account_stats(&input.accounts, None);
        let st_relay = hmacct_account_stats(&input.accounts, Some(HmScope::Relay));
        let alerts_n = hmacct_alerts(&input.accounts).len() as u64;
        let items = hmacct_ops_items(loaded, st_all.cooling, alerts_n, st_relay.cooling);
        let mut cols = match lay0.size {
            HmSize::S => 2usize,
            HmSize::M => 3usize,
            HmSize::L => 3usize,
            HmSize::XL => 6usize,
        };
        if lay0.narrow {
            cols = if lay0.width < 230.0 { 1 } else { cols.min(2) };
        }
        let show_hint = matches!(lay0.size, HmSize::L | HmSize::XL);
        let btn_h = if show_hint {
            lay0.row_h + 26.0
        } else {
            lay0.row_h + 10.0
        };
        let n = items.len();
        let rows_n = (n + cols - 1) / cols;
        let h = lay0.pad * 2.0
            + lay0.title_sz
            + 8.0
            + rows_n as f32 * btn_h
            + (rows_n.saturating_sub(1) as f32) * lay0.gap;
        let tip = "常用运维：只读渲染，不直接执行；点击可用按钮通过 HmRenderOut.action 回传动作";
        let (rect, response, lay) = hm_shell(ui, col, size, h, tip);
        let p = ui.painter().clone();
        let y = hm_header(
            &p,
            col,
            &lay,
            rect,
            "常用运维",
            if lay.narrow { "" } else { "动作回传" },
            col.accent,
        );
        let x0 = rect.min.x + lay.pad;
        let inner_w = (rect.width() - lay.pad * 2.0).max(1.0);
        let gap = lay.gap;
        let bw = ((inner_w - gap * (cols as f32 - 1.0)) / cols as f32).max(1.0);
        let mut action: Option<HmOpsAction> = None;
        for (i, item) in items.iter().enumerate() {
            let row = i / cols;
            let col_i = i % cols;
            let bx = x0 + col_i as f32 * (bw + gap);
            let by = y + row as f32 * (btn_h + gap);
            let br = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(bw, btn_h));
            let rresp = ui.interact(br, egui::Id::new(("hmacct_ops", i)), Sense::click());
            let hovered = rresp.hovered();
            let clicked = rresp.clicked();
            if hovered && item.enabled {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if clicked && item.enabled {
                action = Some(item.action);
            }
            let fg = if !item.enabled {
                col.muted
            } else if item.danger {
                col.bad()
            } else {
                col.accent
            };
            let base = pt::mix(col.surface, col.elevated, if col.dark { 0.45 } else { 0.55 });
            let fill = if !item.enabled {
                pt::a(col.ink, if col.dark { 0.03 } else { 0.025 })
            } else if hovered {
                pt::mix(base, fg, if col.dark { 0.22 } else { 0.13 })
            } else {
                pt::mix(base, fg, if col.dark { 0.11 } else { 0.06 })
            };
            let stroke_c = if !item.enabled {
                pt::a(col.border, 0.45)
            } else {
                pt::a(fg, if hovered { 0.58 } else { 0.36 })
            };
            p.rect(
                br,
                CornerRadius::same(9),
                fill,
                Stroke::new(1.0, stroke_c),
                StrokeKind::Inside,
            );
            let lf = pt::bold_font(lay.body_sz);
            let label = hm_fit(&p, &item.label, &lf, (bw - 16.0).max(0.0));
            if show_hint {
                pt::tl(&p, &label, bx + 8.0, by + 8.0 + lay.body_sz * 0.5, lay.body_sz, true, fg);
                let hf = pt::ui_font(lay.small_sz);
                let hint = hm_fit(&p, &item.hint, &hf, (bw - 16.0).max(0.0));
                pt::tl(
                    &p,
                    &hint,
                    bx + 8.0,
                    by + btn_h - 8.0 - lay.small_sz * 0.5,
                    lay.small_sz,
                    false,
                    if item.enabled { col.muted } else { col.muted },
                );
            } else {
                pt::tl(&p, &label, bx + 8.0, br.center().y, lay.body_sz, true, fg);
            }
            let tip = format!(
                "{}：{}{}",
                item.label,
                item.hint,
                if item.enabled { "" } else { "（当前不可用）" }
            );
            let _ = rresp.on_hover_text(tip);
        }
        let mut out = HmRenderOut::new(response);
        out.action = action;
        out
    })
    .inner
}

// ============================================================================
// 模块 11：模型 / 分组并发摘要
// ============================================================================

pub fn hmacct_concurrency_card(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
) -> HmRenderOut {
    ui.push_id(egui::Id::new("hmacct_concurrency"), |ui| {
        let lay0 = hmacct_layout(size, ui.available_width());
        let summary = hmacct_concurrency_summary(&input.groups, &input.models);
        let loaded = input.loaded_groups || !input.groups.is_empty() || !input.models.is_empty();
        let n_items = match lay0.size {
            HmSize::S | HmSize::M => 4usize,
            HmSize::L | HmSize::XL => 6usize,
        };
        let cols = match lay0.size {
            HmSize::S => lay0.cols,
            HmSize::M => lay0.cols.min(4),
            HmSize::L | HmSize::XL => lay0.cols.min(6),
        };
        let show_list = matches!(lay0.size, HmSize::L | HmSize::XL);
        let mut combined: Vec<HmLoadRow> = Vec::new();
        if show_list {
            combined.extend(summary.top_groups.iter().cloned());
            combined.extend(summary.top_models.iter().cloned());
            hm_sort_load_rows(&mut combined);
        }
        let show_n = if show_list && loaded {
            combined.len().min(lay0.max_rows)
        } else {
            0
        };
        let list_notice = if show_list && !loaded {
            Some("分组 / 模型负载加载中…")
        } else if show_list && combined.is_empty() {
            Some("暂无分组 / 模型负载")
        } else {
            None
        };
        let list_body_n = if show_list {
            if list_notice.is_some() { 1 } else { show_n }
        } else {
            0
        };
        let hidden = if show_list && list_notice.is_none() {
            combined.len().saturating_sub(show_n)
        } else {
            0
        };
        let list_h = if show_list {
            8.0 + list_body_n as f32 * lay0.row_h
                + if hidden > 0 { lay0.small_sz + 5.0 } else { 0.0 }
        } else {
            0.0
        };
        let h = lay0.pad * 2.0
            + lay0.title_sz
            + 8.0
            + hm_kpi_grid_height(&lay0, n_items, cols)
            + list_h;
        let tip = format!(
            "模型 / 分组并发摘要：分组 {} · 模型 {} · 活跃项 {} · 在途 {}/{}（利用率 {:.1}%）· 存活账号 {}/{}",
            summary.groups,
            summary.models,
            summary.active,
            summary.inflight,
            summary.capacity,
            summary.utilization_pct,
            summary.alive_accounts,
            summary.enabled_accounts
        );
        let (rect, response, lay) = hm_shell(ui, col, size, h, &tip);
        let p = ui.painter().clone();
        let right = if !loaded {
            "加载中…".to_string()
        } else if lay.narrow {
            String::new()
        } else {
            format!("在途 {} / 容量 {}", summary.inflight, summary.capacity)
        };
        let y = hm_header(
            &p,
            col,
            &lay,
            rect,
            "模型 / 分组并发摘要",
            &right,
            if loaded { col.muted } else { col.warn() },
        );
        let util_tone = if summary.capacity == 0 {
            col.muted
        } else if summary.utilization_pct >= 85.0 {
            col.bad()
        } else if summary.utilization_pct >= 60.0 {
            col.warn()
        } else {
            col.ok()
        };
        let v = |x: String| if loaded { x } else { "—".to_string() };
        let mk = |label: &str, val: String, tone: Color32, muted: bool, sub: String| {
            let mut k = HmKpi::new(label, val, tone).sub(sub);
            if muted || !loaded {
                k = k.muted();
            }
            k
        };
        let groups_item = mk(
            "分组",
            v(fmt_int(summary.groups as i64)),
            col.info(),
            summary.groups == 0,
            format!("活跃项 {}", summary.active),
        );
        let models_item = mk(
            "模型",
            v(fmt_int(summary.models as i64)),
            col.info(),
            summary.models == 0,
            format!("活跃 {}", summary.active),
        );
        let inflight_item = mk(
            "在途",
            v(fmt_int(summary.inflight as i64)),
            if summary.inflight > 0 { col.info() } else { col.muted },
            summary.inflight == 0,
            format!("容量 {}", summary.capacity),
        );
        let util_item = mk(
            "利用率",
            v(format!("{:.1}%", summary.utilization_pct)),
            util_tone,
            summary.capacity == 0,
            format!("在途 {} / 容量 {}", summary.inflight, summary.capacity),
        );
        let mut items = match lay.size {
            HmSize::S => vec![groups_item, models_item, inflight_item, util_item],
            HmSize::M => vec![
                groups_item,
                models_item,
                mk(
                    "在途 / 容量",
                    v(format!("{} / {}", summary.inflight, summary.capacity)),
                    col.info(),
                    summary.capacity == 0 && summary.inflight == 0,
                    format!("活跃项 {}", summary.active),
                ),
                util_item,
            ],
            HmSize::L | HmSize::XL => vec![
                groups_item,
                models_item,
                mk(
                    "活跃项",
                    v(fmt_int(summary.active as i64)),
                    col.info(),
                    summary.active == 0,
                    format!("存活账号 {}", summary.alive_accounts),
                ),
                inflight_item,
                mk(
                    "容量",
                    v(fmt_int(summary.capacity as i64)),
                    col.info(),
                    summary.capacity == 0,
                    format!("启用账号 {}", summary.enabled_accounts),
                ),
                util_item,
            ],
        };
        items.shrink_to_fit();
        let x0 = rect.min.x + lay.pad;
        let x1 = rect.max.x - lay.pad;
        let inner_w = (x1 - x0).max(1.0);
        let gy = hm_kpi_grid(&p, col, &lay, x0, y, inner_w, &items, cols);
        if show_list {
            let div_y = gy + 4.0;
            p.hline(
                egui::Rangef::new(x0, x1),
                div_y,
                Stroke::new(1.0, col.divider()),
            );
            let ly = gy + 8.0;
            if let Some(msg) = list_notice {
                let rr = Rect::from_min_size(Pos2::new(x0, ly), Vec2::new(inner_w, lay.row_h));
                let f = pt::ui_font(lay.body_sz);
                let t = hm_fit(&p, msg, &f, inner_w - 10.0);
                pt::tl(
                    &p,
                    &t,
                    x0 + 6.0,
                    rr.center().y,
                    lay.body_sz,
                    false,
                    if loaded { col.muted } else { col.warn() },
                );
            } else {
                let badge_sz = lay.small_sz.max(9.0) - 1.0;
                for (i, r) in combined.iter().take(show_n).enumerate() {
                    let ry = ly + i as f32 * lay.row_h;
                    let rr = Rect::from_min_size(Pos2::new(x0, ry), Vec2::new(inner_w, lay.row_h));
                    if i % 2 == 0 {
                        p.rect(
                            rr,
                            CornerRadius::same(6),
                            pt::a(col.ink, if col.dark { 0.025 } else { 0.02 }),
                            Stroke::NONE,
                            StrokeKind::Inside,
                        );
                    }
                    let cy = rr.center().y;
                    let (kf, kt) = match r.kind {
                        HmLoadKind::Group => (col.accent, "分组"),
                        HmLoadKind::Model => (col.warn(), "模型"),
                    };
                    let mut cx = hm_pill(&p, col, x0 + 6.0, cy, kt, kf, badge_sz) + 6.0;
                    let meta = format!(
                        "在途 {}/{} · 活 {}/{}",
                        r.inflight, r.capacity, r.alive_accounts, r.enabled_accounts
                    );
                    let mf = pt::mono_font(lay.small_sz);
                    let mw = pt::tw(&p, &meta, &mf);
                    let meta_max = (inner_w * 0.55).max(0.0);
                    let meta_fit = hm_fit(&p, &meta, &mf, meta_max);
                    let mw_used = pt::tw(&p, &meta_fit, &mf).min(mw);
                    pt::tmono_r(&p, &meta_fit, x1 - 4.0, cy, lay.small_sz, col.muted);
                    let label = if !r.label.trim().is_empty() {
                        r.label.clone()
                    } else {
                        r.id.clone()
                    };
                    let nf = pt::bold_font(lay.body_sz);
                    let label_fit = hm_fit(&p, &label, &nf, (x1 - 4.0 - mw_used - 8.0 - cx).max(0.0));
                    pt::tl(&p, &label_fit, cx, cy, lay.body_sz, true, col.ink);
                }
            }
            if hidden > 0 {
                let fy = ly + list_body_n as f32 * lay.row_h + 5.0;
                let f = pt::ui_font(lay.small_sz);
                let t = format!("另有 {} 个分组 / 模型未显示", hidden);
                let t = hm_fit(&p, &t, &f, inner_w);
                pt::tl(
                    &p,
                    &t,
                    x0,
                    fy + lay.small_sz * 0.5,
                    lay.small_sz,
                    false,
                    col.muted,
                );
            }
        }
        HmRenderOut::new(response)
    })
    .inner
}

// ============================================================================
// 模块 12：今日入账
// ============================================================================

pub fn hmacct_income_card(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    input: &HmAccountInput,
) -> HmRenderOut {
    ui.push_id(egui::Id::new("hmacct_income"), |ui| {
        let lay0 = hmacct_layout(size, ui.available_width());
        let view = &input.income;
        let loaded = input.loaded_income || view.loaded;
        let n_items = match lay0.size {
            HmSize::S | HmSize::M => 4usize,
            HmSize::L | HmSize::XL => 6usize,
        };
        let cols = match lay0.size {
            HmSize::S => lay0.cols,
            HmSize::M => lay0.cols.min(4),
            HmSize::L | HmSize::XL => lay0.cols.min(6),
        };
        let footer = matches!(lay0.size, HmSize::M | HmSize::L | HmSize::XL);
        let footer_h = if footer { lay0.small_sz + 6.0 } else { 0.0 };
        let h = lay0.pad * 2.0
            + lay0.title_sz
            + 8.0
            + hm_kpi_grid_height(&lay0, n_items, cols)
            + footer_h;
        let tip = if loaded {
            format!(
                "今日入账（只取普通站点签到口径，不含反代签到）：今日 {} · 普通余额 {} · 大额余额 {} · 普通 Token {} · 大额 Token {} · 大额次数 {} · 日期 {}",
                hm_money_plus(view.today_in),
                hm_money_plain(view.normal_balance),
                hm_money_plain(view.big_balance),
                fmt_int(view.normal_tokens as i64),
                fmt_int(view.big_tokens as i64),
                view.big_count,
                if view.date.is_empty() { "—" } else { view.date.as_str() }
            )
        } else {
            "今日入账：入账数据加载中…".to_string()
        };
        let (rect, response, lay) = hm_shell(ui, col, size, h, &tip);
        let p = ui.painter().clone();
        let right = if !loaded {
            "加载中…".to_string()
        } else if !view.date.is_empty() {
            view.date.clone()
        } else {
            "普通口径".to_string()
        };
        let y = hm_header(
            &p,
            col,
            &lay,
            rect,
            "今日入账",
            &right,
            if loaded { col.muted } else { col.warn() },
        );
        let v = |x: String| if loaded { x } else { "—".to_string() };
        let mk = |label: &str, val: String, tone: Color32, muted: bool, sub: String| {
            let mut k = HmKpi::new(label, val, tone).sub(sub);
            if muted || !loaded {
                k = k.muted();
            }
            k
        };
        let today_tone = match view.today_in {
            Some(x) if x < 0.0 => col.bad(),
            _ => col.ok(),
        };
        let today_item = mk(
            "今日入账",
            v(hm_money_plus(view.today_in)),
            today_tone,
            view.today_in.is_none(),
            if view.date.is_empty() {
                "普通站点".to_string()
            } else {
                format!("日期 {}", view.date)
            },
        );
        let normal_bal = mk(
            "普通余额",
            v(hm_money_plain(view.normal_balance)),
            col.info(),
            view.normal_balance.is_none(),
            "普通站点余额".to_string(),
        );
        let big_bal = mk(
            "大额余额",
            v(hm_money_plain(view.big_balance)),
            col.info(),
            view.big_balance.is_none(),
            format!("大额 {} 次", view.big_count),
        );
        let normal_tok = mk(
            "普通 Token",
            v(fmt_compact(view.normal_tokens as f64)),
            col.info(),
            view.normal_tokens == 0,
            format!("精确 {}", fmt_int(view.normal_tokens as i64)),
        );
        let mut items: Vec<HmKpi> = match lay.size {
            HmSize::S | HmSize::M => vec![today_item, normal_bal, big_bal, normal_tok],
            HmSize::L | HmSize::XL => vec![
                today_item,
                normal_bal,
                big_bal,
                normal_tok,
                mk(
                    "大额 Token",
                    v(fmt_compact(view.big_tokens as f64)),
                    col.info(),
                    view.big_tokens == 0,
                    format!("精确 {}", fmt_int(view.big_tokens as i64)),
                ),
                mk(
                    "大额次数",
                    v(fmt_int(view.big_count as i64)),
                    col.info(),
                    view.big_count == 0,
                    "大额账号".to_string(),
                ),
            ],
        };
        items.shrink_to_fit();
        let x = rect.min.x + lay.pad;
        let w = (rect.width() - lay.pad * 2.0).max(1.0);
        let gy = hm_kpi_grid(&p, col, &lay, x, y, w, &items, cols);
        if footer {
            let fy = gy + lay.gap + 2.0 + lay.small_sz * 0.5;
            let text = if !loaded {
                "入账数据加载中…".to_string()
            } else if lay.size == HmSize::M {
                "入账口径：普通站点签到（不含反代签到）".to_string()
            } else {
                format!(
                    "入账口径：普通站点签到（不含反代签到）· 日期 {} · 大额 {} 次 / {} tokens",
                    if view.date.is_empty() { "—" } else { view.date.as_str() },
                    view.big_count,
                    fmt_int(view.big_tokens as i64)
                )
            };
            let f = pt::ui_font(lay.small_sz);
            let t = hm_fit(&p, &text, &f, w);
            pt::tl(
                &p,
                &t,
                x,
                fy,
                lay.small_sz,
                false,
                if loaded { col.muted } else { col.warn() },
            );
        }
        HmRenderOut::new(response)
    })
    .inner
}

// ============================================================================
// 单元测试（纯函数）
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn mk_acc(scope: HmScope, name: &str, gid: &str) -> HmAccount {
        HmAccount {
            scope,
            gid: gid.to_string(),
            name: name.to_string(),
            enabled: true,
            ..HmAccount::default()
        }
    }

    #[test]
    fn hmacct_layout_sizes_and_narrow_adapt() {
        let s = hmacct_layout(HmSize::S, 600.0);
        let m = hmacct_layout(HmSize::M, 600.0);
        let l = hmacct_layout(HmSize::L, 900.0);
        let xl = hmacct_layout(HmSize::XL, 1200.0);
        assert_eq!(s.size, HmSize::S);
        assert!(s.title_sz < m.title_sz && m.title_sz < l.title_sz && l.title_sz < xl.title_sz);
        assert_eq!((s.cols, m.cols, l.cols, xl.cols), (2, 4, 6, 8));
        assert!(!s.show_secondary);
        assert!(m.show_secondary && l.show_secondary && xl.show_secondary);
        assert!(s.max_rows < m.max_rows && m.max_rows < l.max_rows && l.max_rows < xl.max_rows);
        let narrow = hmacct_layout(HmSize::XL, 300.0);
        assert!(narrow.narrow);
        assert_eq!(narrow.cols, 2);
        assert!(!narrow.show_secondary);
        assert!(narrow.pad < xl.pad);
        assert!(narrow.max_rows <= 4);
        let tiny = hmacct_layout(HmSize::M, 180.0);
        assert!(tiny.narrow && tiny.cols == 1);
        let bad = hmacct_layout(HmSize::L, f32::NAN);
        assert_eq!(bad.width, 0.0);
        assert!(bad.narrow && bad.cols == 1);
        assert_eq!(HmSize::from_width(f32::NAN), HmSize::S);
        assert_eq!(HmSize::from_width(900.0), HmSize::XL);
        assert_eq!(HmSize::ALL.map(|x| x.key()), ["S", "M", "L", "XL"]);
    }

    #[test]
    fn hmacct_pct_and_money_edges() {
        assert_eq!(hmacct_pct(1, 4), 25.0);
        assert_eq!(hmacct_pct(5, 4), 100.0);
        assert_eq!(hmacct_pct(0, 0), 0.0);
        assert_eq!(hmacct_pct(0, 7), 0.0);
        assert_eq!(hmacct_fmt_money(1234.5, false), "1,234.50");
        assert_eq!(hmacct_fmt_money(-12.345, true), "-12.35");
        assert_eq!(hmacct_fmt_money(0.0, true), "+0.00");
        assert_eq!(hmacct_fmt_money(1.999, false), "2.00");
        assert_eq!(hmacct_fmt_money(1_000_000.0, false), "1,000,000.00");
        assert_eq!(hmacct_fmt_money(f64::NAN, false), "—");
        assert_eq!(hmacct_fmt_money(f64::INFINITY, true), "—");
        assert_eq!(hm_money_plus(Some(2.5)), "+¥2.50");
        assert_eq!(hm_money_plus(Some(-2.5)), "-¥2.50");
        assert_eq!(hm_money_plain(None), "—");
    }

    #[test]
    fn hmacct_cooldown_precision_and_tags() {
        assert_eq!(hmacct_fmt_cooldown(0.04), "0.1s");
        assert_eq!(hmacct_fmt_cooldown(0.1), "0.1s");
        assert_eq!(hmacct_fmt_cooldown(0.24), "0.2s");
        assert_eq!(hmacct_fmt_cooldown(1.96), "2.0s");
        assert_eq!(hmacct_fmt_cooldown(2.01), "2s");
        assert_eq!(hmacct_fmt_cooldown(9999.0), "9999s");
        assert_eq!(hmacct_fmt_cooldown(9999.1), ">9999s");
        assert_eq!(hmacct_fmt_cooldown(f64::NAN), "0s");
        assert_eq!(hmacct_fmt_cooldown(f64::INFINITY), "0s");
        assert_eq!(hmacct_fmt_cooldown(-1.0), "0s");
        assert_eq!(hmacct_short_cooldown_tag(0.0), "—");
        assert_eq!(hmacct_short_cooldown_tag(0.3), "2s 递增");
        assert_eq!(hmacct_short_cooldown_tag(2.0), "2s 递增");
        assert_eq!(hmacct_short_cooldown_tag(3.0), "秒级");
        assert_eq!(hmacct_short_cooldown_tag(10000.0), "超长");
        assert_eq!(hmacct_sanitize_secs(-3.0), 0.0);
        assert_eq!(hmacct_sanitize_secs(f64::NAN), 0.0);
        assert_eq!(hmacct_effective_cool(10.0, Some(100.0), 104.5), 5.5);
        assert_eq!(hmacct_effective_cool(10.0, Some(100.0), 120.0), 0.0);
        assert_eq!(hmacct_effective_cool(10.0, Some(100.0), 99.0), 10.0);
        assert_eq!(hmacct_effective_cool(10.0, Some(f64::NAN), 104.0), 10.0);
    }

    #[test]
    fn hmacct_sensenova_mask_and_trunc() {
        assert!(hmacct_is_sensenova("SenseNova"));
        assert!(hmacct_is_sensenova("商汤科技"));
        assert!(!hmacct_is_sensenova("openai"));
        assert_eq!(hmacct_mask_name(""), "—");
        assert_eq!(hmacct_mask_name("a"), "a***");
        assert_eq!(hmacct_mask_name("ab"), "a***");
        assert_eq!(hmacct_mask_name("abc"), "a***c");
        assert_eq!(hmacct_mask_name("abcdef"), "ab***ef");
        assert_eq!(hmacct_mask_name("abcdefghijkl"), "abc***jkl");
        assert_eq!(hmacct_mask_name("商汤账号").chars().nth(1), Some('*'));
        assert_eq!(hmacct_trunc("abcdef", 4), "abc…");
        assert_eq!(hmacct_trunc("abc", 4), "abc");
        assert_eq!(hmacct_trunc("abc", 0), "");
        assert_eq!(hmacct_is_reverse_call("workbuddy", "any"), true);
        assert_eq!(hmacct_is_reverse_call("acct", "trae/model"), true);
        assert_eq!(hmacct_is_reverse_call("gpt", "gpt-4o"), false);
        assert_eq!(hmacct_ts_ms(1_700_000_000), 1_700_000_000_000);
        assert_eq!(hmacct_ts_ms(1_700_000_000_000), 1_700_000_000_000);
        assert_eq!(hmacct_ts_ms(0), 0);
    }

    #[test]
    fn hmacct_parse_accounts_and_stats_separate_scopes() {
        let v = json!({
            "account_health": {
                "accounts": [
                    {"scope":"gateway","gid":"g1","name":"gw-a","enabled":true,"ok":9,"fail":1,"calls":10,"attempts":11,"last_ms":100.0,"cool_left_s":0.0,"rate_left_s":0.0,"pinned":true,"consec_fail":0,"needs_relogin":false},
                    {"scope":"gateway","gid":"g2","name":"gw-b","enabled":true,"ok":1,"fail":4,"calls":5,"attempts":5,"last_ms":300.0,"cool_left_s":12.0,"rate_left_s":5.0,"rate_hits":3,"consec_fail":2,"needs_relogin":true,"pinned":false},
                    {"scope":"relay","gid":"r1","provider":"codex","name":"relay-a","enabled":true,"ok":7,"fail":3,"calls":10,"attempts":10,"last_ms":200.0,"cool_left_s":1.5,"rate_left_s":0.0,"pinned":false,"consec_fail":0,"needs_relogin":false},
                    {"scope":"relay","gid":"r2","name":"","enabled":false,"ok":0,"fail":2,"calls":2,"attempts":2,"last_ms":0.0,"cool_left_s":0.0,"rate_left_s":9.0,"rate_hits":2,"pinned":true,"consec_fail":0,"needs_relogin":false,"last_error":"rate limited"}
                ]
            }
        });
        let accounts = hmacct_parse_accounts(&v);
        assert_eq!(accounts.len(), 4);
        assert_eq!(accounts[3].display_name(), "r2");
        assert!(accounts[1].is_hard_cooled() && accounts[1].is_rate_limited());
        assert!(accounts[1].is_failing());
        assert_eq!(accounts[0].calls, 10);
        assert_eq!(accounts[2].effective_cool(), 1.5);
        let gw = hmacct_account_stats(&accounts, Some(HmScope::Gateway));
        assert_eq!(gw.total, 2);
        assert_eq!(gw.gateway, 2);
        assert_eq!(gw.relay, 2);
        assert_eq!(gw.ok, 10);
        assert_eq!(gw.fail, 5);
        assert_eq!(gw.calls, 15);
        assert_eq!(gw.cooling, 1);
        assert_eq!(gw.hard_cooled, 1);
        assert_eq!(gw.rate_limited, 1);
        assert_eq!(gw.needs_relogin, 1);
        assert_eq!(gw.failing, 1);
        assert_eq!(gw.pinned, 1);
        assert_eq!(gw.avg_ms, 200.0);
        assert!((gw.success_pct - 66.666_666).abs() < 0.001);
        let relay = hmacct_account_stats(&accounts, Some(HmScope::Relay));
        assert_eq!(relay.total, 2);
        assert_eq!(relay.enabled, 1);
        assert_eq!(relay.ok, 7);
        assert_eq!(relay.fail, 5);
        assert_eq!(relay.cooling, 2);
        assert_eq!(relay.hard_cooled, 1);
        assert_eq!(relay.rate_limited, 1);
        assert_eq!(relay.pinned, 1);
        let all = hmacct_account_stats(&accounts, None);
        assert_eq!((all.total, all.gateway, all.relay), (4, 2, 2));
        let direct = json!([{"scope":"relay","name":"x","cool_left_s":0.5,"ok":1,"fail":0}]);
        let arr = hmacct_parse_accounts(&direct);
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0].scope, HmScope::Relay);
        assert!(hmacct_parse_accounts(&json!(null)).is_empty());
    }

    #[test]
    fn hmacct_cooldown_rows_sensenova_top_and_order() {
        let mut a = mk_acc(HmScope::Gateway, "普通冷却10", "g1");
        a.cool_left_s = 10.0;
        let mut b = mk_acc(HmScope::Gateway, "普通冷却30", "g2");
        b.cool_left_s = 30.0;
        let mut c = mk_acc(HmScope::Gateway, "SenseNova-Pro", "g3");
        c.cool_left_s = 0.4;
        let mut d = mk_acc(HmScope::Gateway, "置顶账号", "g4");
        d.pinned = true;
        d.cool_left_s = 5.0;
        let mut e = mk_acc(HmScope::Gateway, "仅限速", "g5");
        e.rate_left_s = 60.0;
        e.rate_limited = true;
        let mut f = mk_acc(HmScope::Gateway, "正常", "g6");
        f.cool_left_s = 0.0;
        let mut r = mk_acc(HmScope::Relay, "反代冷却", "r1");
        r.cool_left_s = 100.0;
        let rows = vec![a, b, c, d, e, f, r];
        let gw = hmacct_cooldown_rows(&rows, HmScope::Gateway);
        let names: Vec<String> = gw.iter().map(|x| x.display_name()).collect();
        assert_eq!(
            names.iter().map(String::as_str).collect::<Vec<_>>(),
            ["SenseNova-Pro", "置顶账号", "普通冷却30", "普通冷却10", "仅限速"]
        );
        assert!(hmacct_cooldown_rows(&rows, HmScope::Relay).iter().all(|x| x.scope == HmScope::Relay));
        assert_eq!(hmacct_cooldown_rows(&rows, HmScope::Relay).len(), 1);
        assert_eq!(hmacct_row_cool_text(&gw[0]), "0.4s");
        assert_eq!(hmacct_row_cool_text(&gw[4]), "限60s");
        assert_eq!(hmacct_row_cool_text(&rows[5]), "—");
    }

    #[test]
    fn hmacct_checkin_parse_normal_relay_independent_and_legacy() {
        let usage = json!({
            "checkin_today": {
                "normal": {"scope":"normal","label":"普通","total":10,"ok":6,"failed":2,"pending":2,"risk_skip":0,"failing":1,"success_pct":75.0,"today_in":12.5},
                "relay": {"scope":"relay","label":"反代","accounts_total":8,"accounts_enabled":7,"checked":6,"ok":4,"failed":1,"risk_skip":1,"pending_today":2,"success_pct":80.0}
            }
        });
        let day = hmacct_parse_checkin(&usage);
        assert!(day.normal.loaded && day.relay.loaded);
        assert_eq!(day.normal.ok, 6);
        assert_eq!(day.normal.failed, 2);
        assert_eq!(day.normal.pending, 2);
        assert_eq!(day.normal.success(), 75.0);
        assert_eq!(day.normal.today_in, Some(12.5));
        assert_eq!(day.relay.total, 8);
        assert_eq!(day.relay.ok, 4);
        assert_eq!(day.relay.failed, 1);
        assert_eq!(day.relay.risk_skip, 1);
        assert_eq!(day.relay.pending, 2);
        assert_eq!(day.relay.success(), 80.0);
        let legacy = json!({
            "checkin_today": {"normal": {"total":4,"ok":1,"failed":1,"pending":2,"success_pct":50.0}},
            "subs": {"enabled":5,"ok_today":2,"failed_today":1,"risk_today":1}
        });
        let old = hmacct_parse_checkin(&legacy);
        assert_eq!(old.relay.total, 5);
        assert_eq!(old.relay.pending, 1);
        assert_eq!(old.relay.risk_skip, 1);
        assert!((old.relay.success() - 200.0 / 3.0).abs() < 0.0001);
        assert_eq!(hmacct_checkin_pending(5, 4, 3, 1), 0);
        let status = json!({"checkin_status":{"sites":6,"ok_today":4,"failing":1,"today_in":3.0}});
        let st = hmacct_parse_checkin(&status);
        assert!(st.normal.loaded);
        assert_eq!(st.normal.total, 6);
        assert_eq!(st.normal.ok, 4);
        assert_eq!(st.normal.pending, 2);
        assert!(!st.relay.loaded);
    }

    #[test]
    fn hmacct_today_calls_parse_no_cross_fallback() {
        let gw_only = json!({"today_calls":{"elapsed_secs":60,"gateway":{"ok":8,"fail":2},"relay":null}});
        let c = hmacct_parse_today_calls(&gw_only);
        assert!(c.gateway.loaded);
        assert_eq!(c.gateway.ok, 8);
        assert_eq!(c.gateway.fail, 2);
        assert_eq!(c.gateway.success_pct, 80.0);
        assert_eq!(c.gateway.req_per_min, 10.0);
        assert_eq!(c.gateway.total(), 10);
        assert!(!c.relay.loaded);
        assert_eq!(c.relay.ok, 0);
        assert_eq!(c.relay.total(), 0);
        let both = json!({
            "date":"2026-01-02",
            "gateway":{"ok":9,"fail":1,"success_pct":90.0,"req_per_min":3.0,"avg_ms":120.0},
            "relay":{"ok":4,"fail":6,"success_pct":40.0,"req_per_min":1.5,"avg_ms":250.0}
        });
        let c2 = hmacct_parse_today_calls(&both);
        assert_eq!(c2.gateway.ok, 9);
        assert_eq!(c2.relay.ok, 4);
        assert_eq!(c2.relay.fail, 6);
        assert_eq!(c2.gateway.avg_ms, 120.0);
        assert_eq!(c2.relay.avg_ms, 250.0);
        assert_eq!(
            hmacct_calls_line(&c2.relay),
            "成4 败6 成功率40% 速率1.5/分 均250ms"
        );
        assert_eq!(hmacct_calls_line(&HmCallPart::default()), "今日调用加载中…");
    }

#[test]
    fn hmacct_parse_recent_scope_inference_and_fields() {
        let arr = json!([
            {"ts":1700000000,"gid":"g1","model":"gpt-4o","account":"a1","ok":true,"status":200,"ms":120},
            {"ts_ms":1700000005000i64,"scope":"relay","gid":"r1","provider":"codex","model":"gpt-5","account":"acc","ok":false,"status":429,"latency_ms":900,"error":"rate limited"},
            {"ts":1700000010,"gid":"whatever","model":"trae/model-x","success":true,"elapsed_ms":50},
            {"ts":1700000020,"gid":"claude","model":"x","ok":true},
            {"not":"a row"},
            "bad"
        ]);
        let rows = hmacct_parse_recent(&arr);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].scope, HmScope::Gateway);
        assert_eq!(rows[0].ts_ms, 1_700_000_000_000);
        assert!(rows[0].ok && rows[0].ms == 120.0);
        assert_eq!(rows[1].scope, HmScope::Relay);
        assert!(!rows[1].ok);
        assert_eq!(rows[1].status, 429);
        assert_eq!(rows[1].detail, "rate limited");
        assert_eq!(rows[1].provider, "codex");
        assert_eq!(rows[2].scope, HmScope::Relay);
        assert!(rows[2].ok);
        assert_eq!(rows[3].scope, HmScope::Relay);
        let wrapped = json!({"recent_calls":{"calls":[
            {"ts_ms":1700000000000i64,"scope":"gateway_8787","model":"m","ok":true,"ms":10}
        ]}});
        let w = hmacct_parse_recent(&wrapped);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].scope, HmScope::Gateway);
        assert!(hmacct_parse_recent(&json!({"calls": []})).is_empty());
    }

    #[test]
    fn hmacct_alerts_priority_and_ops_disabled() {
        let mut a = mk_acc(HmScope::Relay, "需重登账号", "r1");
        a.needs_relogin = true;
        a.consec_fail = 4;
        a.last_error = "token expired".to_string();
        let mut b = mk_acc(HmScope::Gateway, "连败账号", "g1");
        b.consec_fail = 5;
        b.fail = 5;
        let mut c = mk_acc(HmScope::Gateway, "一般错误", "g2");
        c.last_error = "timeout".to_string();
        let mut d = mk_acc(HmScope::Gateway, "正常账号", "g3");
        d.ok = 10;
        let rows = vec![d.clone(), b, a, c];
        let alerts = hmacct_alerts(&rows);
        assert_eq!(alerts.len(), 3);
        assert_eq!(alerts[0].kind, HmAlertKind::NeedsRelogin);
        assert_eq!(alerts[0].severity, 3);
        assert_eq!(alerts[0].detail, "token expired");
        assert_eq!(alerts[1].kind, HmAlertKind::ConsecutiveFail);
        assert_eq!(alerts[1].name, "连败账号");
        assert_eq!(alerts[1].severity, 2);
        assert_eq!(alerts[2].kind, HmAlertKind::LastError);
        assert_eq!(alerts[2].severity, 1);
        assert!(hmacct_alerts(&[d]).is_empty());

        let off = hmacct_ops_items(false, 3, 2, 1);
        assert_eq!(off.len(), 6);
        assert!(off[0].enabled);
        assert!(off[1..].iter().all(|x| !x.enabled));
        let on = hmacct_ops_items(true, 3, 2, 0);
        assert!(on[1].enabled);
        assert!(on[1].danger);
        assert!(!on[2].enabled);
        let on2 = hmacct_ops_items(true, 3, 0, 4);
        assert!(!on2[1].enabled);
        assert!(on2[2].enabled);
        assert!(on2[3].enabled && on2[4].enabled && on2[5].enabled);
        assert!(on2[1].hint.contains("没有"));
        assert_eq!(
            on.iter().map(|x| x.action).collect::<Vec<_>>(),
            vec![
                HmOpsAction::RefreshAccounts,
                HmOpsAction::ReloginFailed,
                HmOpsAction::ClearRelayCooldown,
                HmOpsAction::RunNormalCheckin,
                HmOpsAction::RunRelayCheckin,
                HmOpsAction::OpenLogs
            ]
        );
    }

    #[test]
    fn hmacct_parse_groups_models_and_concurrency_summary() {
        let payload = json!({
            "stats": {
                "groups": [
                    {"id":"g1","name":"主力组","alive_accounts":3,"enabled_accounts":4,"inflight":5,"concurrency":10,"cooling":1,"rate_hits":2,"default_model":"gpt-4o","tier":"pro"},
                    {"id":"g2","label":"备用组","alive":1,"enabled":2,"inflight":1,"max_concurrency":4},
                    {"bad":"row"}
                ],
                "models": [
                    {"model":"gpt-4o","group_id":"g1","alive_accounts":2,"enabled_accounts":3,"inflight":3,"capacity":6},
                    {"name":"claude-sonnet","alive":1,"enabled":1,"active":2}
                ]
            }
        });
        let groups = hmacct_parse_groups(&payload);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].kind, HmLoadKind::Group);
        assert_eq!(groups[0].label, "主力组");
        assert_eq!(groups[0].capacity, 10);
        assert_eq!(groups[1].label, "备用组");
        assert_eq!(groups[1].capacity, 4);
        assert!(hmacct_parse_groups(&json!({"groups":[{"id":"x"}]})).len() == 1);
        let models = hmacct_parse_model_loads(&payload);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].kind, HmLoadKind::Model);
        assert_eq!(models[0].id, "gpt-4o");
        assert_eq!(models[1].id, "claude-sonnet");
        assert_eq!(models[1].capacity, 1);
        let summary = hmacct_concurrency_summary(&groups, &models);
        assert_eq!((summary.groups, summary.models), (2, 2));
        assert_eq!(summary.inflight, 5 + 1 + 3 + 2);
        assert_eq!(summary.capacity, 10 + 4 + 6 + 1);
        assert_eq!(summary.active, 4);
        assert_eq!(summary.top_groups[0].id, "g1");
        assert_eq!(summary.top_models[0].id, "gpt-4o");
        assert!(summary.utilization_pct > 0.0 && summary.utilization_pct <= 100.0);
        let empty = hmacct_concurrency_summary(&[], &[]);
        assert_eq!(empty.utilization_pct, 0.0);
        assert!(empty.top_groups.is_empty() && empty.top_models.is_empty());
        assert!(hmacct_parse_model_loads(&json!(null)).is_empty());
    }

    #[test]
    fn hmacct_parse_income_and_no_relay_mix() {
        let status = json!({
            "checkin_status": {
                "sites": 6, "ok_today": 5, "today_in": 8.75,
                "normal_balance": 120.5, "big_balance": 40.0,
                "normal_tokens": 12000, "big_tokens": 5000,
                "big_count": 2, "date": "2026-01-02"
            }
        });
        let view = hmacct_parse_income(&status);
        assert!(view.loaded);
        assert_eq!(view.today_in, Some(8.75));
        assert_eq!(view.normal_balance, Some(120.5));
        assert_eq!(view.big_balance, Some(40.0));
        assert_eq!(view.normal_tokens, 12000);
        assert_eq!(view.big_tokens, 5000);
        assert_eq!(view.big_count, 2);
        assert_eq!(view.date, "2026-01-02");
        assert_eq!(hmacct_income_total(&view), 8.75);
        assert_eq!(hmacct_income_view(&status), view);

        let normal_only = json!({
            "checkin_today": {
                "normal": {"today_in": 2.0, "date": "2026-01-02"},
                "relay": {"today_in": 999.0}
            }
        });
        let n = hmacct_parse_income(&normal_only);
        assert_eq!(n.today_in, Some(2.0));
        assert!(n.loaded);

        let relay_only = json!({
            "checkin_today": { "relay": {"today_in": 999.0} }
        });
        let r = hmacct_parse_income(&relay_only);
        assert_eq!(r.today_in, None);
        assert!(!r.loaded);
        assert_eq!(hmacct_income_total(&r), 0.0);
        let mut bad = HmIncomeView::default();
        bad.today_in = Some(f64::NAN);
        assert_eq!(hmacct_income_total(&bad), 0.0);
        assert_eq!(hmacct_parse_income(&json!({"checkin_status":{"today_in":"bad","normal_balance":null}})).today_in, None);
    }

    #[test]
    fn hmacct_build_input_from_payloads() {
        let stats = json!({
            "account_health": {"accounts": [
                {"scope":"gateway","gid":"g1","name":"gw","enabled":true,"ok":3,"fail":0,"cool_left_s":0},
                {"scope":"relay","gid":"r1","name":"rel","enabled":true,"ok":1,"fail":2,"cool_left_s":4.0}
            ]},
            "groups": [{"id":"g1","name":"组1","alive_accounts":1,"enabled_accounts":1}],
            "models": [{"model":"m1","alive_accounts":1,"enabled_accounts":1,"inflight":1}]
        });
        let usage = json!({
            "checkin_today": {
                "normal": {"total":5,"ok":4,"failed":1,"pending":0,"success_pct":80.0},
                "relay": {"accounts_total":3,"ok":2,"failed":1,"pending":0,"success_pct":66.7}
            }
        });
        let status = json!({"checkin_status":{"sites":5,"ok_today":4,"failing":1,"today_in":4.5}});
        let calls = json!({"gateway":{"ok":10,"fail":1,"success_pct":90.9,"req_per_min":2.0,"avg_ms":100.0},"relay":{"ok":2,"fail":2,"success_pct":50.0,"req_per_min":0.5,"avg_ms":300.0}});
        let recent = json!([{"ts_ms":1700000000000i64,"model":"m","ok":true,"ms":80}]);
        let groups_payload = json!({"groups":[{"id":"g9","name":"组9","alive_accounts":2,"enabled_accounts":3}]});
        let input = hmacct_build_input(&stats, &usage, &status, &calls, &recent, &groups_payload);
        assert!(input.loaded_accounts && input.loaded_checkin && input.loaded_calls);
        assert!(input.loaded_recent && input.loaded_groups && input.loaded_income);
        assert_eq!(input.accounts.len(), 2);
        assert_eq!(input.checkin.normal.total, 5);
        assert_eq!(input.checkin.relay.ok, 2);
        assert_eq!(input.calls.gateway.ok, 10);
        assert_eq!(input.calls.relay.fail, 2);
        assert_eq!(input.recent.len(), 1);
        assert_eq!(input.groups.len(), 1);
        assert_eq!(input.models.len(), 1);
        assert_eq!(input.income.today_in, Some(4.5));
        let empty = hmacct_build_input(&Value::Null, &Value::Null, &Value::Null, &Value::Null, &Value::Null, &Value::Null);
        assert!(!empty.loaded_accounts && !empty.loaded_checkin && !empty.loaded_calls);
        assert!(!empty.loaded_recent && !empty.loaded_groups && !empty.loaded_income);
        assert!(empty.accounts.is_empty() && empty.recent.is_empty());
        // 普通签到缺失时由 checkin_status 回退，不影响反代独立池。
        let fallback = hmacct_build_input(&Value::Null, &json!({"checkin_today":{"relay":{"accounts_total":2,"ok":1,"failed":1,"pending":0}}}), &status, &Value::Null, &Value::Null, &Value::Null);
        assert!(fallback.checkin.normal.loaded);
        assert_eq!(fallback.checkin.normal.total, 5);
        assert!(fallback.checkin.relay.loaded);
        assert_eq!(fallback.checkin.relay.total, 2);
        assert_eq!(fallback.income.today_in, Some(4.5));
    }

    #[test]
    fn hmacct_dual_scope_lines_do_not_mix() {
        // 8787 与反代分别统计：数据里只给 gateway 冷却，不应污染 relay 冷却。
        let mut g = mk_acc(HmScope::Gateway, "gw", "g1");
        g.cool_left_s = 5.0;
        let mut r = mk_acc(HmScope::Relay, "rel", "r1");
        r.rate_left_s = 3.0;
        r.rate_limited = true;
        let stats = hmacct_account_stats(&[g, r], None);
        assert_eq!((stats.gateway, stats.relay), (1, 1));
        assert_eq!(stats.hard_cooled, 1);
        assert_eq!(stats.rate_limited, 1);
        let mut gw_cool = mk_acc(HmScope::Gateway, "SenseNova", "g");
        gw_cool.cool_left_s = 5.0;
        let gw_only = hmacct_cooldown_rows(&[gw_cool, mk_acc(HmScope::Relay, "relay", "r")], HmScope::Gateway);
        assert_eq!(gw_only.len(), 1);
        assert_eq!(gw_only[0].name, "SenseNova");
        // 今日调用单池成功/失败加总只作用于自身，不混用另一池。
        let calls = json!({
            "gateway":{"ok":100,"fail":0,"success_pct":100.0,"req_per_min":5.0,"avg_ms":50.0},
            "relay":{"ok":0,"fail":3,"success_pct":0.0,"req_per_min":0.0,"avg_ms":0.0}
        });
        let c = hmacct_parse_today_calls(&calls);
        assert_eq!(hmacct_calls_line(&c.gateway), "成100 败0 成功率100% 速率5.0/分 均50ms");
        assert_eq!(hmacct_calls_line(&c.relay), "成0 败3 成功率0% 速率0.0/分 均0ms");
        assert_eq!(c.gateway.success_pct + c.relay.success_pct, 100.0);
    }
}
