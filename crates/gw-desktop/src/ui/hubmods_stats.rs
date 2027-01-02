#![allow(dead_code)]
//! 调用统计 / 图表类自包含 egui 模块库（v0.2.679 细化，模块实现者 I）。
//!
//! 本文件只依赖 `egui`、`crate::paint` 与 `crate::theme`，不依赖 `ui.rs` / `NativeApp`，
//! 供后续在 `ui.rs` 中声明 `mod hubmods_stats;` 后直接调用。
//!
//! 设计要点：
//! - 12 个统计模块：成功 / 失败计数、尝试成功率环形、成功率、速率读数、总速率、
//!   均耗时 / TTFT、请求趋势折线、尝试 vs 成功条形、模型热度排行、站点分级、失败诊断、额度余额。
//! - 每个模块都按 `HmSize`（S / M / L / XL）走各自的排版分支，不是把同一张图整体拉伸；
//!   宽度不足时再进入窄宽专用排布（隐藏次要列、改为上下布局或紧凑行）。
//! - 主题取色统一走 `Colors` / `Tone`，浅色与深色主题使用各自对比度合适的颜色。
//! - 每个模块只创建一个显式 `ui.interact`，Id 由 `hmstat_id` 生成，统一前缀 `hmstat_`；
//!   悬停提示即时计算，不申请额外重绘，没有新的常驻重绘或动画。
//! - 纯函数（百分比、格式化、排序、几何、hover 命中、额度状态等）全部公开并带单元测试。

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    Vec2,
};

use crate::paint as pt;
use crate::theme::{Colors, Tone};

/// 所有模块交互 Id 的固定前缀。
pub const HMSTAT_ID_PREFIX: &str = "hmstat_";
/// 成功率模块默认目标线（百分比）。
pub const HMSTAT_DEFAULT_SLA: f64 = 95.0;

// ============================================================================
// 尺寸、模块枚举与输入结构
// ============================================================================

/// 模块档位：四个档位各有专门排版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HmSize {
    S,
    M,
    L,
    XL,
}

impl HmSize {
    pub const ALL: [HmSize; 4] = [HmSize::S, HmSize::M, HmSize::L, HmSize::XL];

    /// 按可用宽度给出建议档位（仅建议；调用方仍可指定任意档位，渲染时再走窄宽适配）。
    pub fn from_width(width: f32) -> Self {
        if !width.is_finite() {
            return HmSize::M;
        }
        if width < 180.0 {
            HmSize::S
        } else if width < 320.0 {
            HmSize::M
        } else if width < 520.0 {
            HmSize::L
        } else {
            HmSize::XL
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HmSize::S => "S",
            HmSize::M => "M",
            HmSize::L => "L",
            HmSize::XL => "XL",
        }
    }

    pub const fn index(self) -> usize {
        match self {
            HmSize::S => 0,
            HmSize::M => 1,
            HmSize::L => 2,
            HmSize::XL => 3,
        }
    }
}

/// 12 个统计模块的稳定标识。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HmModule {
    Counts,
    AttemptRing,
    SuccessRate,
    RateReadout,
    TotalRate,
    Latency,
    TrendLine,
    AttemptBars,
    ModelHeat,
    SiteTiers,
    FailDiag,
    Quota,
}

impl HmModule {
    pub const ALL: [HmModule; 12] = [
        HmModule::Counts,
        HmModule::AttemptRing,
        HmModule::SuccessRate,
        HmModule::RateReadout,
        HmModule::TotalRate,
        HmModule::Latency,
        HmModule::TrendLine,
        HmModule::AttemptBars,
        HmModule::ModelHeat,
        HmModule::SiteTiers,
        HmModule::FailDiag,
        HmModule::Quota,
    ];

    /// Id 中使用的稳定短名（与 `hmstat_` 组合）。
    pub const fn key(self) -> &'static str {
        match self {
            HmModule::Counts => "counts",
            HmModule::AttemptRing => "attempt_ring",
            HmModule::SuccessRate => "success_rate",
            HmModule::RateReadout => "rate_readout",
            HmModule::TotalRate => "total_rate",
            HmModule::Latency => "latency",
            HmModule::TrendLine => "trend_line",
            HmModule::AttemptBars => "attempt_bars",
            HmModule::ModelHeat => "model_heat",
            HmModule::SiteTiers => "site_tiers",
            HmModule::FailDiag => "fail_diag",
            HmModule::Quota => "quota",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            HmModule::Counts => "调用计数",
            HmModule::AttemptRing => "尝试成功率",
            HmModule::SuccessRate => "成功率",
            HmModule::RateReadout => "速率读数",
            HmModule::TotalRate => "总速率",
            HmModule::Latency => "均耗时 / TTFT",
            HmModule::TrendLine => "请求趋势",
            HmModule::AttemptBars => "尝试 vs 成功",
            HmModule::ModelHeat => "模型热度",
            HmModule::SiteTiers => "站点分级",
            HmModule::FailDiag => "失败诊断",
            HmModule::Quota => "额度余额",
        }
    }
}

/// 站点分级。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HmGrade {
    A,
    B,
    C,
    D,
}

impl HmGrade {
    pub const ALL: [HmGrade; 4] = [HmGrade::A, HmGrade::B, HmGrade::C, HmGrade::D];

    pub const fn index(self) -> usize {
        match self {
            HmGrade::A => 0,
            HmGrade::B => 1,
            HmGrade::C => 2,
            HmGrade::D => 3,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            HmGrade::A => "A",
            HmGrade::B => "B",
            HmGrade::C => "C",
            HmGrade::D => "D",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            HmGrade::A => "A 级",
            HmGrade::B => "B 级",
            HmGrade::C => "C 级",
            HmGrade::D => "D 级",
        }
    }
}

/// 成功率相对目标线的状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HmRateLevel {
    OnTarget,
    Watch,
    Low,
}

impl HmRateLevel {
    pub const fn label(self) -> &'static str {
        match self {
            HmRateLevel::OnTarget => "达标",
            HmRateLevel::Watch => "关注",
            HmRateLevel::Low => "偏低",
        }
    }
}

/// 额度使用状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HmQuotaLevel {
    Healthy,
    Watch,
    Critical,
    Exhausted,
}

impl HmQuotaLevel {
    pub const fn label(self) -> &'static str {
        match self {
            HmQuotaLevel::Healthy => "正常",
            HmQuotaLevel::Watch => "关注",
            HmQuotaLevel::Critical => "紧张",
            HmQuotaLevel::Exhausted => "用尽",
        }
    }

    pub const fn is_low(self) -> bool {
        !matches!(self, HmQuotaLevel::Healthy)
    }
}

/// 单个档位的排版参数（不同档位数值不同，供模块内部精确落位）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HmLayout {
    pub pad: f32,
    pub title_px: f32,
    pub sub_px: f32,
    pub value_px: f32,
    pub small_px: f32,
    pub header_h: f32,
    pub row_h: f32,
    pub gap: f32,
    pub show_sub: bool,
    pub show_badge: bool,
}

/// 时间桶（趋势折线 / 尝试 vs 成功条形共用）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HmBucket {
    pub label: String,
    pub ok: f64,
    pub fail: f64,
    /// 该桶尝试次数；若为 0 或小于 ok + fail，自动按至少 ok + fail 处理。
    pub attempts: f64,
}

impl HmBucket {
    pub fn new(label: impl Into<String>, ok: f64, fail: f64) -> Self {
        Self {
            label: label.into(),
            ok,
            fail,
            attempts: 0.0,
        }
    }

    pub fn with_attempts(label: impl Into<String>, ok: f64, fail: f64, attempts: f64) -> Self {
        Self {
            label: label.into(),
            ok,
            fail,
            attempts,
        }
    }
}

/// 模型热度条目。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HmModelRow {
    pub name: String,
    pub requests: f64,
    pub ok: f64,
    pub fail: f64,
    pub avg_ms: f64,
}

impl HmModelRow {
    pub fn new(name: impl Into<String>, requests: f64) -> Self {
        Self {
            name: name.into(),
            requests,
            ok: 0.0,
            fail: 0.0,
            avg_ms: 0.0,
        }
    }
}

/// 站点分级条目。
#[derive(Clone, Debug, PartialEq)]
pub struct HmSiteRow {
    pub name: String,
    pub requests: f64,
    pub ok: f64,
    pub fail: f64,
    pub grade: HmGrade,
}

impl HmSiteRow {
    pub fn new(name: impl Into<String>, requests: f64, grade: HmGrade) -> Self {
        Self {
            name: name.into(),
            requests,
            ok: 0.0,
            fail: 0.0,
            grade,
        }
    }
}

/// 失败原因条目。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HmFailReason {
    pub label: String,
    pub count: f64,
    /// 可选说明，仅在悬停提示里展示。
    pub hint: String,
}

impl HmFailReason {
    pub fn new(label: impl Into<String>, count: f64) -> Self {
        Self {
            label: label.into(),
            count,
            hint: String::new(),
        }
    }
}

/// 单项额度。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HmQuota {
    pub name: String,
    pub used: f64,
    pub limit: f64,
    pub unit: String,
}

impl HmQuota {
    pub fn new(name: impl Into<String>, used: f64, limit: f64, unit: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            used,
            limit,
            unit: unit.into(),
        }
    }
}

/// 统计模块的统一输入。
///
/// 百分比字段（`attempt_success_rate` / `success_rate` / `sla_target_pct`）统一使用 0..100 口径；
/// 显式成功率为 `None` 或非数时由 ok / fail / attempts 自动推导。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HmStatsData {
    pub ok: f64,
    pub fail: f64,
    /// 尝试次数（可大于 ok + fail，差额视为未决 / 重试中）。
    pub attempts: f64,
    /// 尝试成功率（0..100）；None 时按 ok / attempts 推导。
    pub attempt_success_rate: Option<f64>,
    /// 成功率（0..100）；None 时按 ok / (ok + fail) 推导。
    pub success_rate: Option<f64>,
    pub sla_target_pct: f64,
    pub rate_per_min: f64,
    pub rate_per_sec: f64,
    pub peak_rate_per_min: f64,
    pub rate_series: Vec<f64>,
    pub total_rate_per_min: f64,
    pub ok_rate_per_min: f64,
    pub fail_rate_per_min: f64,
    pub avg_ms: f64,
    pub ttft_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub buckets: Vec<HmBucket>,
    pub models: Vec<HmModelRow>,
    pub sites: Vec<HmSiteRow>,
    pub fails: Vec<HmFailReason>,
    pub quotas: Vec<HmQuota>,
    pub window_label: String,
}

// ============================================================================
// 纯函数：数值、格式化、几何、排序与状态
// ============================================================================

/// 非负有限值清洗：负数 / NaN / 无穷一律归 0。
pub fn hmstat_pos(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        0.0
    }
}

pub fn hmstat_ok_fail(ok: f64, fail: f64) -> (f64, f64) {
    (hmstat_pos(ok), hmstat_pos(fail))
}

/// 清洗并补足尝试次数：至少不小于 ok + fail。
pub fn hmstat_attempts(ok: f64, fail: f64, attempts: f64) -> f64 {
    let (ok, fail) = hmstat_ok_fail(ok, fail);
    let att = hmstat_pos(attempts);
    let sum = ok + fail;
    if sum.is_finite() {
        att.max(sum)
    } else {
        att
    }
}

/// 未决 / 重试中的尝试数（attempts - ok - fail，非负）。
pub fn hmstat_pending(ok: f64, fail: f64, attempts: f64) -> f64 {
    let (ok, fail) = hmstat_ok_fail(ok, fail);
    let att = hmstat_attempts(ok, fail, attempts);
    (att - ok - fail).max(0.0)
}

/// 百分比夹取到 [0, 100]，NaN / 无穷归 0，并抹平 -0.0。
pub fn hmstat_clamp_pct(pct: f64) -> f64 {
    if !pct.is_finite() {
        return 0.0;
    }
    let c = pct.clamp(0.0, 100.0);
    if c == 0.0 {
        0.0
    } else {
        c
    }
}

/// 回收率：成功 / (成功 + 失败) * 100；显式值优先。
pub fn hmstat_success_rate(ok: f64, fail: f64, explicit: Option<f64>) -> f64 {
    if let Some(v) = explicit {
        if v.is_finite() {
            return hmstat_clamp_pct(v);
        }
    }
    let (ok, fail) = hmstat_ok_fail(ok, fail);
    let sum = ok + fail;
    if sum.is_finite() && sum > 0.0 {
        hmstat_clamp_pct(ok / sum * 100.0)
    } else {
        0.0
    }
}

/// 尝试成功率：成功 / 尝试次数 * 100；显式值优先。
pub fn hmstat_attempt_rate(ok: f64, fail: f64, attempts: f64, explicit: Option<f64>) -> f64 {
    if let Some(v) = explicit {
        if v.is_finite() {
            return hmstat_clamp_pct(v);
        }
    }
    let (ok, fail) = hmstat_ok_fail(ok, fail);
    let att = hmstat_attempts(ok, fail, attempts);
    if att.is_finite() && att > 0.0 {
        hmstat_clamp_pct(ok / att * 100.0)
    } else {
        0.0
    }
}

pub fn hmstat_sla_target(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 {
        v.clamp(1.0, 100.0)
    } else {
        HMSTAT_DEFAULT_SLA
    }
}

pub fn hmstat_rate_level(pct: f64, target: f64) -> HmRateLevel {
    let p = hmstat_clamp_pct(pct);
    let t = hmstat_sla_target(target);
    if p + 1e-9 >= t {
        HmRateLevel::OnTarget
    } else if p + 1e-9 >= t - 10.0 {
        HmRateLevel::Watch
    } else {
        HmRateLevel::Low
    }
}

/// 速率读数折算：优先每分钟，缺失时由每秒折算。
pub fn hmstat_effective_rate_per_min(rate_per_min: f64, rate_per_sec: f64) -> f64 {
    let m = hmstat_pos(rate_per_min);
    if m > 0.0 {
        m
    } else {
        let s = hmstat_pos(rate_per_sec) * 60.0;
        if s.is_finite() {
            s
        } else {
            0.0
        }
    }
}

/// 总速率拆分：(总速率, 成功速率, 失败速率)。总速率至少不小于成功 + 失败；
/// 成功 / 失败速率缺失时按成功 / 失败计数比例拆分总速率。
pub fn hmstat_total_rate_parts(
    total: f64,
    ok_rate: f64,
    fail_rate: f64,
    ok_count: f64,
    fail_count: f64,
) -> (f64, f64, f64) {
    let mut ok_r = hmstat_pos(ok_rate);
    let mut fail_r = hmstat_pos(fail_rate);
    let total_in = hmstat_pos(total);
    let mut total_r = total_in.max(ok_r + fail_r);
    if total_r <= 0.0 || !total_r.is_finite() {
        return (0.0, 0.0, 0.0);
    }
    if ok_r + fail_r <= 0.0 {
        let (okc, failc) = hmstat_ok_fail(ok_count, fail_count);
        let sum = okc + failc;
        if sum.is_finite() && sum > 0.0 {
            ok_r = total_r * okc / sum;
            fail_r = (total_r - ok_r).max(0.0);
        } else {
            ok_r = total_r;
            fail_r = 0.0;
        }
    }
    if total_in < ok_r + fail_r {
        total_r = ok_r + fail_r;
    }
    (total_r, ok_r, fail_r)
}

pub fn hmstat_rate_max(series: &[f64], current: f64, peak: f64) -> f64 {
    let mut m = hmstat_pos(current).max(hmstat_pos(peak));
    for v in series {
        m = m.max(hmstat_pos(*v));
    }
    if m > 0.0 && m.is_finite() {
        m
    } else {
        1.0
    }
}

pub fn hmstat_latency_max(avg: f64, ttft: f64, p50: f64, p95: f64) -> f64 {
    let m = hmstat_pos(avg)
        .max(hmstat_pos(ttft))
        .max(hmstat_pos(p50))
        .max(hmstat_pos(p95));
    if m > 0.0 && m.is_finite() {
        m
    } else {
        1.0
    }
}

/// part / base * 100，非负且封顶 999.9；base 为 0 / 非数时返回 0。
pub fn hmstat_ratio_pct(part: f64, base: f64) -> f64 {
    let p = hmstat_pos(part);
    let b = hmstat_pos(base);
    if b <= 0.0 {
        return 0.0;
    }
    let r = p / b * 100.0;
    if r.is_finite() && r > 0.0 {
        r.min(999.9)
    } else {
        0.0
    }
}

fn hmstat_trim_fixed(s: String) -> String {
    if s.contains('.') {
        let t = s.trim_end_matches('0').trim_end_matches('.').to_string();
        if t.is_empty() {
            "0".to_string()
        } else {
            t
        }
    } else {
        s
    }
}

pub fn hmstat_fmt_pct(pct: f64) -> String {
    format!("{:.1}%", hmstat_clamp_pct(pct))
}

pub fn hmstat_fmt_count(v: f64) -> String {
    let clean = if v.is_finite() { v } else { 0.0 };
    pt::fmt_compact(clean)
}

pub fn hmstat_fmt_ms(ms: f64) -> String {
    let v = hmstat_pos(ms);
    if v <= 0.0 {
        "—".to_string()
    } else if v < 10.0 {
        format!("{:.1} ms", v)
    } else if v < 1000.0 {
        format!("{:.0} ms", v)
    } else {
        format!("{:.2} s", v / 1000.0)
    }
}

pub fn hmstat_fmt_rate(v: f64, unit: &str) -> String {
    let v = hmstat_pos(v);
    let num = if v >= 1_000_000.0 {
        format!("{}M", hmstat_trim_fixed(format!("{:.1}", v / 1_000_000.0)))
    } else if v >= 1_000.0 {
        format!("{}k", hmstat_trim_fixed(format!("{:.1}", v / 1_000.0)))
    } else if v >= 100.0 {
        format!("{:.0}", v)
    } else if v >= 10.0 {
        hmstat_trim_fixed(format!("{:.1}", v))
    } else if v > 0.0 {
        hmstat_trim_fixed(format!("{:.2}", v))
    } else {
        "0".to_string()
    };
    let u = unit.trim();
    if u.is_empty() {
        num
    } else {
        format!("{num} {u}")
    }
}

pub fn hmstat_fmt_quota(v: f64, unit: &str) -> String {
    let n = hmstat_fmt_count(hmstat_pos(v));
    let u = unit.trim();
    if u.is_empty() {
        n
    } else {
        format!("{n} {u}")
    }
}

/// 纯文本截断：超过 `max_chars` 个字符时保留 `max_chars - 1` 个并追加省略号。
pub fn hmstat_truncate_label(text: &str, max_chars: usize) -> String {
    let n = text.chars().count();
    if max_chars == 0 {
        return String::new();
    }
    if n <= max_chars {
        return text.to_string();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let mut out: String = text.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

pub fn hmstat_axis_label(v: f64, max: f64) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    let vv = if v == 0.0 { 0.0 } else { v };
    if max.is_finite() && (max >= 1000.0 || vv.abs() >= 1000.0) {
        hmstat_fmt_count(vv)
    } else if (vv.fract()).abs() > 0.001 {
        if vv.abs() < 10.0 {
            hmstat_trim_fixed(format!("{:.2}", vv))
        } else {
            hmstat_trim_fixed(format!("{:.1}", vv))
        }
    } else {
        format!("{:.0}", vv)
    }
}

/// 给定原始最大值，返回 (整齐坐标上限, 刻度数组)，刻度数控制在 3..=7 个。
pub fn hmstat_nice_axis(raw: f64) -> (f64, Vec<f64>) {
    let r = if raw.is_finite() && raw > 0.0 { raw } else { 1.0 };
    let exp = r.log10().floor();
    for de in [-1.0_f64, 0.0, 1.0] {
        let base = 10f64.powf(exp + de);
        for m in [1.0_f64, 2.0, 5.0, 10.0] {
            let step = base * m;
            if !step.is_finite() || step <= 0.0 {
                continue;
            }
            let count = (r / step).ceil();
            if count.is_finite() && count >= 2.0 && count <= 6.0 {
                let max = step * count;
                let ticks = (0..=(count as usize)).map(|i| step * i as f64).collect();
                return (max, ticks);
            }
        }
    }
    (r, vec![0.0, r * 0.5, r])
}

/// 0..=max 的等分刻度（`count` 为区间数，返回 count + 1 个值）。
pub fn hmstat_tick_values(max: f64, count: usize) -> Vec<f64> {
    let c = count.max(1);
    let m = if max.is_finite() && max > 0.0 { max } else { 1.0 };
    (0..=c).map(|i| m * i as f64 / c as f64).collect()
}

pub fn hmstat_line_points(rect: Rect, values: &[f64], max: f64) -> Vec<Pos2> {
    let n = values.len();
    if n == 0 || !rect.width().is_finite() || !rect.height().is_finite() || rect.width() <= 0.0 || rect.height() <= 0.0
    {
        return Vec::new();
    }
    let mx = if max.is_finite() && max > 0.0 { max } else { 1.0 };
    let denom = (n.saturating_sub(1)).max(1) as f32;
    values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let x = if n == 1 {
                rect.center().x
            } else {
                rect.min.x + rect.width() * i as f32 / denom
            };
            let s = if v.is_finite() && *v > 0.0 {
                (*v / mx).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let y = rect.max.y - s * rect.height();
            Pos2::new(x, y)
        })
        .collect()
}

pub fn hmstat_bar_h(value: f64, max: f64, height: f32) -> f32 {
    let v = hmstat_pos(value);
    let m = hmstat_pos(max);
    if v <= 0.0 || m <= 0.0 || !height.is_finite() || height <= 0.0 {
        return 0.0;
    }
    let r = v / m;
    if !r.is_finite() {
        return 0.0;
    }
    let h = r.clamp(0.0, 1.0) as f32 * height;
    if h.is_finite() {
        h.max(0.0)
    } else {
        0.0
    }
}

pub fn hmstat_bar_fill_w(frac: f32, track_w: f32, min_w: f32) -> f32 {
    if !frac.is_finite() || !track_w.is_finite() || track_w <= 0.0 || frac <= 0.0 {
        return 0.0;
    }
    let f = frac.clamp(0.0, 1.0);
    let floor = if min_w.is_finite() { min_w.max(0.0).min(track_w) } else { 0.0 };
    let w = (track_w * f).max(floor).min(track_w);
    if w.is_finite() {
        w.max(0.0)
    } else {
        0.0
    }
}

pub fn hmstat_line_hover_idx(x: f32, min_x: f32, width: f32, n: usize) -> Option<usize> {
    if n == 0
        || !x.is_finite()
        || !min_x.is_finite()
        || !width.is_finite()
        || width <= 0.0
        || x < min_x
        || x > min_x + width
    {
        return None;
    }
    if n == 1 {
        return Some(0);
    }
    let rel = ((x - min_x) / width).clamp(0.0, 1.0);
    let idx = (rel * (n - 1) as f32).round() as isize;
    Some(idx.clamp(0, n as isize - 1) as usize)
}

pub fn hmstat_bar_hover_idx(x: f32, min_x: f32, width: f32, n: usize) -> Option<usize> {
    if n == 0
        || !x.is_finite()
        || !min_x.is_finite()
        || !width.is_finite()
        || width <= 0.0
        || x < min_x
        || x > min_x + width
    {
        return None;
    }
    let rel = ((x - min_x) / width).clamp(0.0, 1.0);
    let idx = (rel * n as f32).floor() as isize;
    Some(idx.clamp(0, n as isize - 1) as usize)
}

pub fn hmstat_row_hover_idx(y: f32, top: f32, row_h: f32, n: usize) -> Option<usize> {
    if n == 0 || !y.is_finite() || !top.is_finite() || !row_h.is_finite() || row_h <= 0.0 {
        return None;
    }
    let rel = (y - top) / row_h;
    if !rel.is_finite() || rel < 0.0 {
        return None;
    }
    let idx = rel.floor() as isize;
    if idx >= 0 && idx < n as isize {
        Some(idx as usize)
    } else {
        None
    }
}

/// 取最近 `cap` 个桶的下标（`len <= cap` 时返回全部，保持时间正序）。
pub fn hmstat_window_indices(len: usize, cap: usize) -> Vec<usize> {
    if len == 0 || cap == 0 {
        return Vec::new();
    }
    if len <= cap {
        return (0..len).collect();
    }
    ((len - cap)..len).collect()
}

/// 从 `0..len` 中等距抽取最多 `cap` 个下标（len <= cap 时返回全部），包含首尾。
pub fn hmstat_sample_indices(len: usize, cap: usize) -> Vec<usize> {
    if len == 0 || cap == 0 {
        return Vec::new();
    }
    if len <= cap {
        return (0..len).collect();
    }
    if cap == 1 {
        return vec![0];
    }
    let mut out = Vec::with_capacity(cap);
    for i in 0..cap {
        let idx = ((i as f64 * (len - 1) as f64) / (cap - 1) as f64).round() as usize;
        if out.last().copied() != Some(idx) {
            out.push(idx);
        }
    }
    out
}

pub fn hmstat_ring_frac(pct: f64) -> f32 {
    (hmstat_clamp_pct(pct) / 100.0) as f32
}

pub fn hmstat_ring_sweep(pct: f64) -> f32 {
    hmstat_ring_frac(pct) * 360.0
}

pub fn hmstat_ring_point(center: Pos2, radius: f32, deg: f32) -> Pos2 {
    let r = if radius.is_finite() && radius > 0.0 { radius } else { 0.0 };
    let d = if deg.is_finite() { deg } else { 0.0 };
    let a = d.to_radians();
    Pos2::new(center.x + r * a.cos(), center.y + r * a.sin())
}

pub fn hmstat_arc_points(
    center: Pos2,
    radius: f32,
    start_deg: f32,
    sweep_deg: f32,
    max_step_deg: f32,
) -> Vec<Pos2> {
    if !radius.is_finite() || radius <= 0.0 || !sweep_deg.is_finite() || sweep_deg <= 0.0 {
        return Vec::new();
    }
    let start = if start_deg.is_finite() { start_deg } else { 0.0 };
    let sweep = sweep_deg.clamp(0.0, 360.0);
    let step = if max_step_deg.is_finite() {
        max_step_deg.clamp(1.0, 45.0)
    } else {
        6.0
    };
    let n = ((sweep / step).ceil() as usize).clamp(1, 180);
    (0..=n)
        .map(|k| hmstat_ring_point(center, radius, start + sweep * k as f32 / n as f32))
        .collect()
}

pub fn hmstat_seg_frac(v: f64, total: f64) -> f32 {
    let v = hmstat_pos(v);
    let t = hmstat_pos(total);
    if v <= 0.0 || t <= 0.0 || !t.is_finite() {
        return 0.0;
    }
    let r = v / t;
    if r.is_finite() {
        r.clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

pub fn hmstat_bar_cap(size: HmSize, narrow: bool) -> usize {
    match size {
        HmSize::S => {
            if narrow {
                4
            } else {
                6
            }
        }
        HmSize::M => {
            if narrow {
                5
            } else {
                9
            }
        }
        HmSize::L => {
            if narrow {
                7
            } else {
                12
            }
        }
        HmSize::XL => {
            if narrow {
                9
            } else {
                16
            }
        }
    }
}

pub fn hmstat_model_rows(size: HmSize, narrow: bool) -> usize {
    match size {
        HmSize::S => 1,
        HmSize::M => {
            if narrow {
                2
            } else {
                3
            }
        }
        HmSize::L => {
            if narrow {
                3
            } else {
                5
            }
        }
        HmSize::XL => {
            if narrow {
                4
            } else {
                6
            }
        }
    }
}

/// 按请求量降序（同量按名称升序、再按下标）排列并截取前 `cap` 个下标。
pub fn hmstat_sorted_models(models: &[HmModelRow], cap: usize) -> Vec<usize> {
    if cap == 0 {
        return Vec::new();
    }
    let mut idxs: Vec<usize> = (0..models.len()).collect();
    idxs.sort_by(|&a, &b| {
        let ra = hmstat_pos(models[a].requests);
        let rb = hmstat_pos(models[b].requests);
        rb.partial_cmp(&ra)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| models[a].name.cmp(&models[b].name))
            .then_with(|| a.cmp(&b))
    });
    idxs.truncate(cap);
    idxs
}

pub fn hmstat_model_share(requests: f64, total: f64) -> f64 {
    let r = hmstat_pos(requests);
    let t = hmstat_pos(total);
    if r <= 0.0 || t <= 0.0 || !t.is_finite() {
        return 0.0;
    }
    let p = r / t * 100.0;
    if p.is_finite() {
        hmstat_clamp_pct(p)
    } else {
        0.0
    }
}

pub fn hmstat_heat_level(frac: f64) -> f32 {
    if !frac.is_finite() {
        return 0.0;
    }
    let f = frac.clamp(0.0, 1.0);
    if f <= 0.0 {
        0.0
    } else {
        f as f32
    }
}

pub fn hmstat_grade_of(pct: f64) -> HmGrade {
    let p = hmstat_clamp_pct(pct);
    if p >= 99.0 {
        HmGrade::A
    } else if p >= 95.0 {
        HmGrade::B
    } else if p >= 85.0 {
        HmGrade::C
    } else {
        HmGrade::D
    }
}

pub fn hmstat_grade_counts(sites: &[HmSiteRow]) -> [usize; 4] {
    let mut out = [0usize; 4];
    for s in sites {
        let i = s.grade.index();
        if i < 4 {
            out[i] += 1;
        }
    }
    out
}

pub fn hmstat_grade_requests(sites: &[HmSiteRow]) -> [f64; 4] {
    let mut out = [0.0f64; 4];
    for s in sites {
        let i = s.grade.index();
        if i < 4 {
            out[i] += hmstat_pos(s.requests);
        }
    }
    out
}

/// 站点排行：按请求量降序（同量按名称升序、再按下标）截取前 `cap` 个下标。
pub fn hmstat_sorted_sites(sites: &[HmSiteRow], cap: usize) -> Vec<usize> {
    if cap == 0 {
        return Vec::new();
    }
    let mut idxs: Vec<usize> = (0..sites.len()).collect();
    idxs.sort_by(|&a, &b| {
        let ra = hmstat_pos(sites[a].requests);
        let rb = hmstat_pos(sites[b].requests);
        rb.partial_cmp(&ra)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| sites[a].name.cmp(&sites[b].name))
            .then_with(|| a.cmp(&b))
    });
    idxs.truncate(cap);
    idxs
}

pub fn hmstat_fail_total(fails: &[HmFailReason]) -> f64 {
    let mut sum = 0.0f64;
    for f in fails {
        let v = hmstat_pos(f.count);
        let next = sum + v;
        if next.is_finite() {
            sum = next;
        }
    }
    sum
}

pub fn hmstat_fail_share(count: f64, total: f64) -> f64 {
    let c = hmstat_pos(count);
    let t = hmstat_pos(total);
    if c <= 0.0 || t <= 0.0 || !t.is_finite() {
        return 0.0;
    }
    let p = c / t * 100.0;
    if p.is_finite() {
        p.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

/// 失败原因排行：按次数降序（同量按标签升序、再按下标）截取前 `cap` 个下标。
pub fn hmstat_sorted_fails(fails: &[HmFailReason], cap: usize) -> Vec<usize> {
    if cap == 0 {
        return Vec::new();
    }
    let mut idxs: Vec<usize> = (0..fails.len()).collect();
    idxs.sort_by(|&a, &b| {
        let ca = hmstat_pos(fails[a].count);
        let cb = hmstat_pos(fails[b].count);
        cb.partial_cmp(&ca)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| fails[a].label.cmp(&fails[b].label))
            .then_with(|| a.cmp(&b))
    });
    idxs.truncate(cap);
    idxs
}

pub fn hmstat_quota_remaining(used: f64, limit: f64) -> f64 {
    let u = hmstat_pos(used);
    let l = hmstat_pos(limit);
    if l <= 0.0 {
        0.0
    } else {
        (l - u).max(0.0)
    }
}

/// 原始已用比例（可超过 100，供状态判定）。
pub fn hmstat_quota_raw_pct(used: f64, limit: f64) -> f64 {
    let u = hmstat_pos(used);
    let l = hmstat_pos(limit);
    if l <= 0.0 {
        return if u > 0.0 { 100.0 } else { 0.0 };
    }
    let p = u / l * 100.0;
    if p.is_finite() {
        p.max(0.0)
    } else {
        100.0
    }
}

/// 进度条用已用百分比，夹取到 [0, 100]。
pub fn hmstat_quota_pct(used: f64, limit: f64) -> f64 {
    hmstat_clamp_pct(hmstat_quota_raw_pct(used, limit))
}

pub fn hmstat_quota_level(used: f64, limit: f64) -> HmQuotaLevel {
    let u = hmstat_pos(used);
    let l = hmstat_pos(limit);
    if l <= 0.0 {
        return if u > 0.0 {
            HmQuotaLevel::Exhausted
        } else {
            HmQuotaLevel::Healthy
        };
    }
    let raw = hmstat_quota_raw_pct(u, l);
    if raw >= 100.0 {
        HmQuotaLevel::Exhausted
    } else if raw >= 90.0 {
        HmQuotaLevel::Critical
    } else if raw >= 70.0 {
        HmQuotaLevel::Watch
    } else {
        HmQuotaLevel::Healthy
    }
}

/// (正常, 关注, 紧张, 用尽) 四档计数。
pub fn hmstat_quota_counts(quotas: &[HmQuota]) -> (usize, usize, usize, usize) {
    let mut out = (0usize, 0usize, 0usize, 0usize);
    for q in quotas {
        match hmstat_quota_level(q.used, q.limit) {
            HmQuotaLevel::Healthy => out.0 += 1,
            HmQuotaLevel::Watch => out.1 += 1,
            HmQuotaLevel::Critical => out.2 += 1,
            HmQuotaLevel::Exhausted => out.3 += 1,
        }
    }
    out
}

/// 需要提示的额度项数（关注 + 紧张 + 用尽）。
pub fn hmstat_quota_low_count(quotas: &[HmQuota]) -> usize {
    let c = hmstat_quota_counts(quotas);
    c.1 + c.2 + c.3
}

pub fn hmstat_quota_rows(size: HmSize, narrow: bool) -> usize {
    match size {
        HmSize::S => 1,
        HmSize::M => 2,
        HmSize::L => {
            if narrow {
                2
            } else {
                3
            }
        }
        HmSize::XL => {
            if narrow {
                3
            } else {
                4
            }
        }
    }
}

pub fn hmstat_bucket_ok(b: &HmBucket) -> f64 {
    hmstat_pos(b.ok)
}

pub fn hmstat_bucket_attempts(b: &HmBucket) -> f64 {
    let (ok, fail) = hmstat_ok_fail(b.ok, b.fail);
    hmstat_attempts(ok, fail, b.attempts)
}

/// 所有时间桶里最大的尝试数（空桶返回 0，由坐标轴函数兜底）。
pub fn hmstat_trend_max(buckets: &[HmBucket]) -> f64 {
    let mut m = 0.0f64;
    for b in buckets {
        let v = hmstat_bucket_attempts(b);
        if v > m {
            m = v;
        }
    }
    m
}

pub fn hmstat_bucket_label(b: &HmBucket, idx: usize) -> String {
    let t = b.label.trim();
    if t.is_empty() {
        format!("#{}", idx + 1)
    } else {
        t.to_string()
    }
}

/// 窄宽判定：调用方指定的档位遇到更窄的宽度时进入窄宽专用分支。
pub fn hmstat_narrow(size: HmSize, width: f32) -> bool {
    let w = if width.is_finite() { width } else { 0.0 };
    match size {
        HmSize::S => w < 120.0,
        HmSize::M => w < 200.0,
        HmSize::L => w < 300.0,
        HmSize::XL => w < 420.0,
    }
}

pub fn hmstat_layout(size: HmSize) -> HmLayout {
    match size {
        HmSize::S => HmLayout {
            pad: 8.0,
            title_px: 9.5,
            sub_px: 8.0,
            value_px: 20.0,
            small_px: 8.5,
            header_h: 14.0,
            row_h: 14.0,
            gap: 4.0,
            show_sub: false,
            show_badge: true,
        },
        HmSize::M => HmLayout {
            pad: 10.0,
            title_px: 11.0,
            sub_px: 9.2,
            value_px: 26.0,
            small_px: 9.2,
            header_h: 20.0,
            row_h: 17.0,
            gap: 6.0,
            show_sub: false,
            show_badge: true,
        },
        HmSize::L => HmLayout {
            pad: 12.0,
            title_px: 12.0,
            sub_px: 9.8,
            value_px: 32.0,
            small_px: 10.2,
            header_h: 28.0,
            row_h: 20.0,
            gap: 8.0,
            show_sub: true,
            show_badge: true,
        },
        HmSize::XL => HmLayout {
            pad: 15.0,
            title_px: 13.5,
            sub_px: 10.8,
            value_px: 40.0,
            small_px: 11.2,
            header_h: 38.0,
            row_h: 24.0,
            gap: 10.0,
            show_sub: true,
            show_badge: true,
        },
    }
}

/// 模块卡片高度：四档高度与图表 / 排行类模块的额外高度都是固定预算。
pub fn hmstat_card_height(module: HmModule, size: HmSize) -> f32 {
    let base = match size {
        HmSize::S => 96.0,
        HmSize::M => 136.0,
        HmSize::L => 184.0,
        HmSize::XL => 232.0,
    };
    let extra = match module {
        HmModule::TrendLine | HmModule::AttemptBars => match size {
            HmSize::S => 0.0,
            HmSize::M => 4.0,
            HmSize::L => 8.0,
            HmSize::XL => 12.0,
        },
        HmModule::ModelHeat | HmModule::SiteTiers => match size {
            HmSize::XL => 8.0,
            _ => 0.0,
        },
        _ => 0.0,
    };
    base + extra
}

/// 稳定交互 Id：统一前缀 `hmstat_`，同一 key / module / idx 跨帧一致。
pub fn hmstat_id(key: &str, module: &str, idx: usize) -> egui::Id {
    egui::Id::new((HMSTAT_ID_PREFIX, key, module, idx))
}

// ============================================================================
// 悬停提示文本（纯函数，便于测试与复用）
// ============================================================================

pub fn hmstat_tip_counts(d: &HmStatsData) -> String {
    let (ok, fail) = hmstat_ok_fail(d.ok, d.fail);
    let att = hmstat_attempts(d.ok, d.fail, d.attempts);
    let ar = hmstat_attempt_rate(d.ok, d.fail, d.attempts, d.attempt_success_rate);
    let sr = hmstat_success_rate(d.ok, d.fail, d.success_rate);
    format!(
        "调用计数\n成功 {} · 失败 {} · 尝试 {}\n尝试成功率 {:.1}% · 成功率 {:.1}%",
        hmstat_fmt_count(ok),
        hmstat_fmt_count(fail),
        hmstat_fmt_count(att),
        ar,
        sr
    )
}

pub fn hmstat_tip_attempt_ring(d: &HmStatsData) -> String {
    let (ok, fail) = hmstat_ok_fail(d.ok, d.fail);
    let att = hmstat_attempts(d.ok, d.fail, d.attempts);
    let pending = hmstat_pending(d.ok, d.fail, d.attempts);
    let ar = hmstat_attempt_rate(d.ok, d.fail, d.attempts, d.attempt_success_rate);
    format!(
        "尝试成功率 {:.1}%\n成功 {} · 失败 {} · 待定 {}\n尝试总数 {}",
        ar,
        hmstat_fmt_count(ok),
        hmstat_fmt_count(fail),
        hmstat_fmt_count(pending),
        hmstat_fmt_count(att)
    )
}

pub fn hmstat_tip_success_rate(d: &HmStatsData) -> String {
    let sr = hmstat_success_rate(d.ok, d.fail, d.success_rate);
    let target = hmstat_sla_target(d.sla_target_pct);
    let level = hmstat_rate_level(sr, target);
    let ar = hmstat_attempt_rate(d.ok, d.fail, d.attempts, d.attempt_success_rate);
    format!(
        "成功率 {:.1}% · 目标 {:.1}% · {}\n成功 {} · 失败 {} · 尝试成功率 {:.1}%",
        sr,
        target,
        level.label(),
        hmstat_fmt_count(hmstat_pos(d.ok)),
        hmstat_fmt_count(hmstat_pos(d.fail)),
        ar
    )
}

pub fn hmstat_tip_rate_readout(d: &HmStatsData) -> String {
    let rate = hmstat_effective_rate_per_min(d.rate_per_min, d.rate_per_sec);
    let per_sec = if d.rate_per_sec.is_finite() && d.rate_per_sec > 0.0 {
        d.rate_per_sec
    } else {
        rate / 60.0
    };
    let peak = hmstat_rate_max(&d.rate_series, rate, d.peak_rate_per_min);
    format!(
        "当前速率 {}\n每秒 {} · 峰值 {}\n序列样本 {} 个",
        hmstat_fmt_rate(rate, "/min"),
        hmstat_fmt_rate(per_sec, "/s"),
        hmstat_fmt_rate(peak, "/min"),
        d.rate_series.len()
    )
}

pub fn hmstat_tip_total_rate(d: &HmStatsData) -> String {
    let (total, ok_r, fail_r) =
        hmstat_total_rate_parts(d.total_rate_per_min, d.ok_rate_per_min, d.fail_rate_per_min, d.ok, d.fail);
    let pending = (total - ok_r - fail_r).max(0.0);
    let ok_pct = hmstat_ratio_pct(ok_r, total);
    let fail_pct = hmstat_ratio_pct(fail_r, total);
    format!(
        "总速率 {}\n成功 {} ({:.1}%) · 失败 {} ({:.1}%)\n其他 {}",
        hmstat_fmt_rate(total, "/min"),
        hmstat_fmt_rate(ok_r, "/min"),
        ok_pct,
        hmstat_fmt_rate(fail_r, "/min"),
        fail_pct,
        hmstat_fmt_rate(pending, "/min")
    )
}

pub fn hmstat_tip_latency(d: &HmStatsData) -> String {
    let ratio = hmstat_ratio_pct(d.ttft_ms, d.avg_ms);
    format!(
        "均耗时 {} · TTFT {}\nP50 {} · P95 {}\n首字 / 均耗 {:.1}%",
        hmstat_fmt_ms(d.avg_ms),
        hmstat_fmt_ms(d.ttft_ms),
        hmstat_fmt_ms(d.p50_ms),
        hmstat_fmt_ms(d.p95_ms),
        ratio
    )
}

pub fn hmstat_tip_trend(d: &HmStatsData) -> String {
    let n = d.buckets.len();
    let peak = hmstat_trend_max(&d.buckets);
    let ok: f64 = d.buckets.iter().map(hmstat_bucket_ok).sum();
    let att: f64 = d.buckets.iter().map(hmstat_bucket_attempts).sum();
    format!(
        "请求趋势 · {} 个桶\n峰值尝试 {} / 桶\n区间尝试 {} · 成功 {}",
        n,
        hmstat_fmt_count(peak),
        hmstat_fmt_count(att),
        hmstat_fmt_count(ok)
    )
}

pub fn hmstat_tip_bucket(b: &HmBucket) -> String {
    let att = hmstat_bucket_attempts(b);
    let (ok, fail) = hmstat_ok_fail(b.ok, b.fail);
    let sr = hmstat_success_rate(ok, fail, None);
    let label = if b.label.trim().is_empty() {
        "(未命名)".to_string()
    } else {
        b.label.trim().to_string()
    };
    format!(
        "{}\n尝试 {} · 成功 {} · 失败 {}\n桶成功率 {:.1}%",
        label,
        hmstat_fmt_count(att),
        hmstat_fmt_count(ok),
        hmstat_fmt_count(fail),
        sr
    )
}

pub fn hmstat_tip_model_heat(d: &HmStatsData) -> String {
    let total: f64 = d.models.iter().map(|m| hmstat_pos(m.requests)).sum();
    let top = hmstat_sorted_models(&d.models, 1);
    if let Some(&i) = top.first() {
        let m = &d.models[i];
        let share = hmstat_model_share(m.requests, total);
        format!(
            "模型热度 · {} 个模型\n榜首 {} · {} 次 ({:.1}%)\n总请求 {}",
            d.models.len(),
            if m.name.trim().is_empty() { "(未命名模型)" } else { m.name.trim() },
            hmstat_fmt_count(hmstat_pos(m.requests)),
            share,
            hmstat_fmt_count(total)
        )
    } else {
        "模型热度\n暂无模型调用记录".to_string()
    }
}

pub fn hmstat_tip_model(m: &HmModelRow, share_pct: f64) -> String {
    let name = if m.name.trim().is_empty() {
        "(未命名模型)"
    } else {
        m.name.trim()
    };
    let (ok, fail) = hmstat_ok_fail(m.ok, m.fail);
    let sr = hmstat_success_rate(ok, fail, None);
    format!(
        "{}\n请求 {} · 占比 {:.1}%\n成功 {} · 失败 {} · 成功率 {:.1}%\n均耗 {}",
        name,
        hmstat_fmt_count(hmstat_pos(m.requests)),
        hmstat_clamp_pct(share_pct),
        hmstat_fmt_count(ok),
        hmstat_fmt_count(fail),
        sr,
        hmstat_fmt_ms(m.avg_ms)
    )
}

pub fn hmstat_tip_site_tiers(d: &HmStatsData) -> String {
    let counts = hmstat_grade_counts(&d.sites);
    format!(
        "站点分级 · {} 个站点\nA {} · B {} · C {} · D {}",
        d.sites.len(),
        counts[0],
        counts[1],
        counts[2],
        counts[3]
    )
}

pub fn hmstat_tip_site(s: &HmSiteRow) -> String {
    let name = if s.name.trim().is_empty() {
        "(未命名站点)"
    } else {
        s.name.trim()
    };
    let (ok, fail) = hmstat_ok_fail(s.ok, s.fail);
    let sr = hmstat_success_rate(ok, fail, None);
    format!(
        "{} · {} 级\n请求 {} · 成功 {} · 失败 {}\n站点成功率 {:.1}%",
        name,
        s.grade.label(),
        hmstat_fmt_count(hmstat_pos(s.requests)),
        hmstat_fmt_count(ok),
        hmstat_fmt_count(fail),
        sr
    )
}

pub fn hmstat_tip_fail_diag(d: &HmStatsData) -> String {
    let total = hmstat_fail_total(&d.fails);
    let top = hmstat_sorted_fails(&d.fails, 1);
    if let Some(&i) = top.first() {
        let f = &d.fails[i];
        let share = hmstat_fail_share(f.count, total);
        let label = if f.label.trim().is_empty() { "(未分类)" } else { f.label.trim() };
        format!(
            "失败诊断\n共 {} 次失败 · {} 类原因\n首要原因 {} ({:.1}%)",
            hmstat_fmt_count(total),
            d.fails.len(),
            label,
            share
        )
    } else {
        format!("失败诊断\n无失败记录（失败计数 {}）", hmstat_fmt_count(hmstat_pos(d.fail)))
    }
}

pub fn hmstat_tip_fail(f: &HmFailReason, share_pct: f64) -> String {
    let label = if f.label.trim().is_empty() { "(未分类)" } else { f.label.trim() };
    let hint = f.hint.trim();
    if hint.is_empty() {
        format!(
            "{}\n失败 {} 次 · 占失败 {:.1}%",
            label,
            hmstat_fmt_count(hmstat_pos(f.count)),
            hmstat_clamp_pct(share_pct)
        )
    } else {
        format!(
            "{}\n失败 {} 次 · 占失败 {:.1}%\n{}",
            label,
            hmstat_fmt_count(hmstat_pos(f.count)),
            share_pct.clamp(0.0, 100.0),
            hint
        )
    }
}

pub fn hmstat_tip_quota_balance(d: &HmStatsData) -> String {
    let (healthy, watch, critical, exhausted) = hmstat_quota_counts(&d.quotas);
    format!(
        "额度余额 · {} 项\n正常 {} · 关注 {} · 紧张 {} · 用尽 {}",
        d.quotas.len(),
        healthy,
        watch,
        critical,
        exhausted
    )
}

pub fn hmstat_tip_quota(q: &HmQuota) -> String {
    let name = if q.name.trim().is_empty() { "(未命名额度)" } else { q.name.trim() };
    let level = hmstat_quota_level(q.used, q.limit);
    let used = hmstat_pos(q.used);
    let limit = hmstat_pos(q.limit);
    let pct = hmstat_quota_raw_pct(used, limit);
    format!(
        "{} · {}\n已用 {} / {}\n剩余 {} · 已用 {:.1}%",
        name,
        level.label(),
        hmstat_fmt_quota(used, &q.unit),
        hmstat_fmt_quota(limit, &q.unit),
        hmstat_fmt_quota(hmstat_quota_remaining(used, limit), &q.unit),
        pct
    )
}

// ============================================================================
// 绘制辅助（非公开）
// ============================================================================

fn cr_u8(v: f32) -> u8 {
    if !v.is_finite() {
        return 0;
    }
    v.round().clamp(0.0, 255.0) as u8
}

fn tone_color(t: Tone, col: &Colors) -> Color32 {
    if col.dark {
        t.c500()
    } else {
        t.c600()
    }
}

fn grade_color(g: HmGrade, col: &Colors) -> Color32 {
    match g {
        HmGrade::A => col.ok(),
        HmGrade::B => tone_color(Tone::Blue, col),
        HmGrade::C => col.warn(),
        HmGrade::D => col.bad(),
    }
}

fn rate_level_color(level: HmRateLevel, col: &Colors) -> Color32 {
    match level {
        HmRateLevel::OnTarget => col.ok(),
        HmRateLevel::Watch => col.warn(),
        HmRateLevel::Low => col.bad(),
    }
}

fn quota_level_color(level: HmQuotaLevel, col: &Colors) -> Color32 {
    match level {
        HmQuotaLevel::Healthy => col.ok(),
        HmQuotaLevel::Watch => col.warn(),
        HmQuotaLevel::Critical => col.bad(),
        HmQuotaLevel::Exhausted => Tone::Rose.c500(),
    }
}

fn rank_color(col: &Colors, rank: usize) -> Color32 {
    match rank {
        0 => tone_color(Tone::Amber, col),
        1 => tone_color(Tone::Blue, col),
        2 => tone_color(Tone::Violet, col),
        _ => col.muted,
    }
}

fn hmstat_ellipsis(p: &Painter, text: &str, font: &FontId, max_w: f32) -> String {
    if !max_w.is_finite() || max_w <= 0.0 {
        return String::new();
    }
    if pt::tw(p, text, font) <= max_w {
        return text.to_string();
    }
    let ell = "…";
    if pt::tw(p, ell, font) > max_w {
        return String::new();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut cand = out.clone();
        cand.push(ch);
        let with_ell = format!("{cand}…");
        if pt::tw(p, &with_ell, font) > max_w {
            break;
        }
        out = cand;
    }
    if out.is_empty() {
        "…".to_string()
    } else {
        format!("{out}…")
    }
}

/// 绘制自适应字号数值：宽度不够时逐档缩小字号，最小 8px，仍不够则省略尾部。
#[allow(clippy::too_many_arguments)]
fn paint_fit(
    p: &Painter,
    text: &str,
    pos: Pos2,
    align: Align2,
    color: Color32,
    max_px: f32,
    max_w: f32,
    bold: bool,
    mono: bool,
) -> f32 {
    if !max_w.is_finite() || max_w <= 0.0 {
        return 0.0;
    }
    let mut sz = if max_px.is_finite() { max_px.max(6.0) } else { 12.0 };
    loop {
        let font = if mono {
            pt::mono_font(sz)
        } else if bold {
            pt::bold_font(sz)
        } else {
            pt::ui_font(sz)
        };
        let tw = pt::tw(p, text, &font);
        if tw <= max_w || sz <= 8.0 {
            let shown = if tw <= max_w {
                text.to_string()
            } else {
                hmstat_ellipsis(p, text, &font, max_w)
            };
            if shown.is_empty() {
                return 0.0;
            }
            let r = p.text(pos, align, &shown, font, color);
            return r.width();
        }
        let next = sz - 1.5;
        sz = if next < 8.0 { 8.0 } else { next };
    }
}

/// 左对齐绘制「大数值 + 单位」，数值宽度不够时自动缩字号。
#[allow(clippy::too_many_arguments)]
fn paint_value_unit(
    p: &Painter,
    value: &str,
    unit: &str,
    x: f32,
    cy: f32,
    max_w: f32,
    px: f32,
    color: Color32,
    unit_color: Color32,
) -> f32 {
    if !max_w.is_finite() || max_w <= 0.0 {
        return 0.0;
    }
    let uf = pt::bold_font((px * 0.34).clamp(8.5, 12.5));
    let uw = if unit.is_empty() { 0.0 } else { pt::tw(p, unit, &uf) };
    let gap = if unit.is_empty() { 0.0 } else { 3.0 };
    let num_max = (max_w - uw - gap).max(0.0);
    let nw = paint_fit(p, value, Pos2::new(x, cy), Align2::LEFT_CENTER, color, px, num_max, true, false);
    if !unit.is_empty() && nw > 0.0 && uw + gap < max_w {
        p.text(Pos2::new(x + nw + gap, cy + px * 0.16), Align2::LEFT_CENTER, unit, uf, unit_color);
    }
    nw + gap + uw
}

fn paint_frame(p: &Painter, col: &Colors, rect: Rect) {
    pt::shadow(
        p,
        rect,
        pt::R_CARD,
        [0, 3],
        12,
        col.shadow_ink(if col.dark { 32 } else { 12 }),
    );
    p.rect_filled(rect, CornerRadius::same(pt::R_CARD), col.surface);
    p.rect(
        rect,
        CornerRadius::same(pt::R_CARD),
        Color32::TRANSPARENT,
        Stroke::new(1.0, col.divider()),
        StrokeKind::Inside,
    );
    pt::top_hl(p, rect, pt::R_CARD, col.dark, 1.0);
}

fn begin_card(ui: &mut Ui, module: HmModule, size: HmSize) -> (Rect, Painter, Rect) {
    let aw = ui.available_width();
    let w = if aw.is_finite() { aw.clamp(72.0, 1280.0) } else { 320.0 };
    let h = hmstat_card_height(module, size);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter_at(rect);
    let lay = hmstat_layout(size);
    let inner = Rect::from_min_max(
        Pos2::new(rect.min.x + lay.pad, rect.min.y + lay.pad * 0.8),
        Pos2::new(rect.max.x - lay.pad, rect.max.y - lay.pad * 0.8),
    );
    (rect, p, inner)
}

#[allow(clippy::too_many_arguments)]
fn full_card(
    ui: &mut Ui,
    col: &Colors,
    module: HmModule,
    size: HmSize,
    key: &str,
) -> (Rect, Painter, Rect, Response) {
    let (rect, p, inner) = begin_card(ui, module, size);
    paint_frame(&p, col, rect);
    let resp = ui.interact(rect, hmstat_id(key, module.key(), 0), Sense::hover());
    (rect, p, inner, resp)
}

#[allow(clippy::too_many_arguments)]
fn paint_header(
    p: &Painter,
    col: &Colors,
    inner: Rect,
    size: HmSize,
    title: &str,
    sub: &str,
    badge: Option<(&str, Color32)>,
) -> f32 {
    let lay = hmstat_layout(size);
    let top = inner.min.y;
    let (title_cy, sub_cy) = match size {
        HmSize::S | HmSize::M => (top + lay.header_h * 0.5, top + lay.header_h * 0.5),
        HmSize::L | HmSize::XL => (
            top + lay.title_px * 0.62,
            top + lay.header_h - lay.sub_px * 0.62,
        ),
    };
    let mut badge_reserve = 0.0f32;
    if lay.show_badge {
        if let Some((btxt, tone)) = badge {
            let bf = pt::bold_font(lay.small_px);
            let bw = pt::tw(p, btxt, &bf) + 12.0;
            let bh = (lay.small_px * 1.55).clamp(13.0, 20.0);
            let max_bw = inner.width() * if size == HmSize::S { 0.45 } else { 0.55 };
            if bw > 0.0 && bw <= max_bw {
                badge_reserve = bw + 6.0;
                let br = Rect::from_min_size(
                    Pos2::new(inner.max.x - bw, (title_cy - bh * 0.5).max(top)),
                    Vec2::new(bw, bh),
                );
                let radius = CornerRadius::same(cr_u8(bh * 0.5));
                p.rect_filled(br, radius, pt::a(tone, if col.dark { 0.14 } else { 0.10 }));
                p.rect(
                    br,
                    radius,
                    Color32::TRANSPARENT,
                    Stroke::new(1.0, pt::a(tone, 0.36)),
                    StrokeKind::Inside,
                );
                p.text(br.center(), Align2::CENTER_CENTER, btxt, bf, tone);
            }
        }
    }
    let tf = pt::bold_font(lay.title_px);
    let tmax = (inner.width() - badge_reserve).max(0.0);
    let ttxt = hmstat_ellipsis(p, title, &tf, tmax);
    if !ttxt.is_empty() {
        p.text(Pos2::new(inner.min.x, title_cy), Align2::LEFT_CENTER, ttxt, tf, col.ink);
    }
    if lay.show_sub && !sub.is_empty() {
        let sf = pt::ui_font(lay.sub_px);
        let stxt = hmstat_ellipsis(p, sub, &sf, inner.width());
        if !stxt.is_empty() {
            p.text(Pos2::new(inner.min.x, sub_cy), Align2::LEFT_CENTER, stxt, sf, col.muted);
        }
    }
    inner.min.y + lay.header_h + lay.gap * 0.5
}

fn body_of(inner: Rect, body_top: f32) -> Rect {
    let y = if body_top.is_finite() {
        body_top.clamp(inner.min.y, inner.max.y)
    } else {
        inner.min.y
    };
    Rect::from_min_max(Pos2::new(inner.min.x, y), inner.max)
}

fn paint_seg_bar(p: &Painter, col: &Colors, rect: Rect, segs: &[(f64, Color32)], radius: u8) {
    if rect.width() <= 0.5 || rect.height() <= 0.5 {
        return;
    }
    let rr = radius.min(cr_u8(rect.height() * 0.5));
    p.rect_filled(
        rect,
        CornerRadius::same(rr),
        pt::a(col.ink, if col.dark { 0.085 } else { 0.065 }),
    );
    let positive: Vec<(f64, Color32)> = segs
        .iter()
        .filter(|(v, _)| v.is_finite() && *v > 0.0)
        .map(|(v, c)| (*v, *c))
        .collect();
    let total: f64 = positive.iter().map(|(v, _)| *v).sum();
    if positive.is_empty() || !total.is_finite() || total <= 0.0 {
        return;
    }
    let gap = if positive.len() > 1 && rect.width() >= 24.0 { 1.5 } else { 0.0 };
    let usable = (rect.width() - gap * positive.len().saturating_sub(1) as f32).max(0.0);
    let mut x = rect.min.x;
    for (v, c) in positive {
        let frac = (v / total).clamp(0.0, 1.0) as f32;
        let w = usable * frac;
        if w <= 0.01 || x >= rect.max.x {
            continue;
        }
        let r = Rect::from_min_size(
            Pos2::new(x, rect.min.y),
            Vec2::new(w.min(rect.max.x - x), rect.height()),
        );
        if r.width() <= 0.1 {
            break;
        }
        p.rect_filled(r, CornerRadius::same(rr.min(cr_u8(r.height() * 0.5))), c);
        if r.height() >= 4.0 {
            p.hline(
                egui::Rangef::new(r.min.x + 1.0, (r.max.x - 1.0).max(r.min.x + 1.0)),
                r.min.y + 0.6,
                Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 26 } else { 60 })),
            );
        }
        x += w + gap;
    }
}

fn paint_track_bar(p: &Painter, col: &Colors, rect: Rect, frac: f32, fill: Color32, radius: u8) {
    if rect.width() <= 0.5 || rect.height() <= 0.5 {
        return;
    }
    let rr = radius.min(cr_u8(rect.height() * 0.5));
    p.rect_filled(
        rect,
        CornerRadius::same(rr),
        pt::a(col.ink, if col.dark { 0.085 } else { 0.065 }),
    );
    let fw = hmstat_bar_fill_w(frac, rect.width(), 2.0f32.min(rect.width()));
    if fw > 0.0 {
        let fr = Rect::from_min_size(rect.min, Vec2::new(fw, rect.height()));
        p.rect_filled(fr, CornerRadius::same(rr.min(cr_u8(rect.height() * 0.5))), fill);
        if rect.height() >= 5.0 && fr.width() > 4.0 {
            p.hline(
                egui::Rangef::new(fr.min.x + 1.0, (fr.max.x - 1.0).max(fr.min.x + 1.0)),
                fr.min.y + 0.6,
                Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 28 } else { 66 })),
            );
        }
    }
}

fn paint_spark(
    p: &Painter,
    rect: Rect,
    vals: &[f64],
    max: f64,
    color: Color32,
    sw: f32,
    grid: Option<&Colors>,
) -> Vec<Pos2> {
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return Vec::new();
    }
    if let Some(col) = grid {
        for k in 1..=2 {
            let gy = rect.min.y + rect.height() * k as f32 / 3.0;
            p.hline(
                rect.x_range(),
                gy,
                Stroke::new(1.0, pt::a(col.ink, if col.dark { 0.075 } else { 0.055 })),
            );
        }
    }
    let pts = hmstat_line_points(rect, vals, max);
    if pts.len() >= 2 {
        let fill_top = pt::a(color, if sw >= 2.0 { 0.22 } else { 0.14 });
        let fill_bot = pt::a(color, 0.0);
        let base = rect.max.y;
        let mut mesh = egui::Mesh::default();
        for w in pts.windows(2) {
            let a = w[0];
            let b = w[1];
            if !a.x.is_finite() || !a.y.is_finite() || !b.x.is_finite() || !b.y.is_finite() {
                continue;
            }
            let i0 = mesh.vertices.len() as u32;
            mesh.colored_vertex(a, fill_top);
            mesh.colored_vertex(Pos2::new(a.x, base), fill_bot);
            mesh.colored_vertex(b, fill_top);
            mesh.colored_vertex(Pos2::new(b.x, base), fill_bot);
            mesh.add_triangle(i0, i0 + 1, i0 + 2);
            mesh.add_triangle(i0 + 1, i0 + 3, i0 + 2);
        }
        p.add(egui::Shape::mesh(mesh));
        p.add(egui::Shape::line(pts.clone(), Stroke::new(sw, color)));
    } else if pts.len() == 1 {
        p.circle_filled(pts[0], sw * 0.9, color);
    }
    pts
}

#[allow(clippy::too_many_arguments)]
fn paint_arc(
    p: &Painter,
    center: Pos2,
    radius: f32,
    sw: f32,
    start_deg: f32,
    sweep_deg: f32,
    color: Color32,
) {
    if !radius.is_finite() || radius <= 0.0 || !sw.is_finite() || sw <= 0.0 {
        return;
    }
    if sweep_deg >= 359.0 {
        p.circle_stroke(center, radius, Stroke::new(sw, color));
        return;
    }
    let pts = hmstat_arc_points(center, radius, start_deg, sweep_deg, 5.0);
    if pts.len() < 2 {
        return;
    }
    p.add(egui::Shape::line(pts.clone(), Stroke::new(sw, color)));
    p.circle_filled(pts[0], sw * 0.5, color);
    if let Some(last) = pts.last() {
        p.circle_filled(*last, sw * 0.5, color);
    }
}

fn paint_ring_ticks(p: &Painter, col: &Colors, center: Pos2, radius: f32, sw: f32) {
    let r_out = radius - sw * 0.5 - 1.4;
    let r_in = r_out - 3.2;
    if r_in <= 4.0 || r_out - r_in < 1.0 {
        return;
    }
    let c = pt::a(col.ink, if col.dark { 0.22 } else { 0.16 });
    for k in 0..24 {
        let long = k % 6 == 0;
        let ang = k as f32 * 15.0 - 90.0;
        let a = if long { r_in - 1.2 } else { r_in };
        if r_out - a < 0.6 {
            continue;
        }
        p.line_segment(
            [hmstat_ring_point(center, a, ang), hmstat_ring_point(center, r_out, ang)],
            Stroke::new(1.0, c),
        );
    }
}

fn paint_ring(
    p: &Painter,
    col: &Colors,
    center: Pos2,
    radius: f32,
    sw: f32,
    segs: &[(f64, Color32)],
    ticks: bool,
) {
    if !radius.is_finite() || radius <= 0.0 || !sw.is_finite() || sw <= 0.0 {
        return;
    }
    let track = pt::a(col.ink, if col.dark { 0.09 } else { 0.07 });
    p.circle_stroke(center, radius, Stroke::new(sw, track));
    if radius > sw * 0.5 + 3.0 {
        p.circle_stroke(
            center,
            radius - sw * 0.5 + 0.7,
            Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 14 } else { 52 })),
        );
    }
    if ticks && radius >= 34.0 {
        paint_ring_ticks(p, col, center, radius, sw);
    }
    let positive: Vec<(f64, Color32)> = segs
        .iter()
        .filter(|(v, _)| v.is_finite() && *v > 0.0)
        .map(|(v, c)| (*v, *c))
        .collect();
    let total: f64 = positive.iter().map(|(v, _)| *v).sum();
    if positive.is_empty() || !total.is_finite() || total <= 0.0 {
        return;
    }
    let gap = if positive.len() > 1 { 1.8 } else { 0.0 };
    let mut start = -90.0f32;
    for (v, c) in positive {
        let raw = ((v / total).clamp(0.0, 1.0) as f32) * 360.0;
        let sweep = (raw - gap).max(0.0);
        if sweep > 0.12 {
            paint_arc(p, center, radius, sw, start + gap * 0.5, sweep, c);
        }
        start += raw;
        if start > 270.0 {
            start -= 360.0;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_ring_center(
    p: &Painter,
    col: &Colors,
    center: Pos2,
    radius: f32,
    sw: f32,
    main: &str,
    sub: &str,
    main_px: f32,
    sub_px: f32,
    main_color: Color32,
) {
    let inner_d = ((radius - sw * 0.5).max(1.0) * 2.0 * 0.84).max(0.0);
    let has_sub = !sub.is_empty() && inner_d > sub_px * 2.4;
    let cy = if has_sub {
        center.y - sub_px * 0.45
    } else {
        center.y
    };
    paint_fit(
        p,
        main,
        Pos2::new(center.x, cy),
        Align2::CENTER_CENTER,
        main_color,
        main_px,
        inner_d,
        true,
        false,
    );
    if has_sub {
        let sf = pt::ui_font(sub_px);
        let s = hmstat_ellipsis(p, sub, &sf, inner_d);
        if !s.is_empty() {
            p.text(
                Pos2::new(center.x, center.y + sub_px * 1.05),
                Align2::CENTER_CENTER,
                s,
                sf,
                col.muted,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_pill(
    p: &Painter,
    col: &Colors,
    right: f32,
    cy: f32,
    text: &str,
    tone: Color32,
    font_px: f32,
    max_w: f32,
) -> f32 {
    if !max_w.is_finite() || max_w <= 0.0 {
        return 0.0;
    }
    let font = pt::bold_font(font_px);
    let full = pt::tw(p, text, &font) + 14.0;
    let (shown, bw) = if full <= max_w {
        (text.to_string(), full)
    } else {
        let avail = (max_w - 14.0).max(0.0);
        if avail < font_px * 0.8 {
            return 0.0;
        }
        let s = hmstat_ellipsis(p, text, &font, avail);
        if s.is_empty() {
            return 0.0;
        }
        let w = pt::tw(p, &s, &font) + 14.0;
        (s, w)
    };
    let bh = (font_px * 1.55).clamp(13.0, 20.0);
    let r = Rect::from_min_size(Pos2::new(right - bw, cy - bh * 0.5), Vec2::new(bw, bh));
    let radius = CornerRadius::same(cr_u8(bh * 0.5));
    p.rect_filled(r, radius, pt::a(tone, if col.dark { 0.14 } else { 0.10 }));
    p.rect(
        r,
        radius,
        Color32::TRANSPARENT,
        Stroke::new(1.0, pt::a(tone, 0.36)),
        StrokeKind::Inside,
    );
    p.text(r.center(), Align2::CENTER_CENTER, shown, font, tone);
    bw
}

fn paint_row_bg(p: &Painter, col: &Colors, rect: Rect, hovered: bool) {
    if hovered {
        p.rect_filled(
            rect,
            CornerRadius::same(6),
            pt::a(col.ink, if col.dark { 0.055 } else { 0.035 }),
        );
    }
}

fn paint_grade_pill(p: &Painter, col: &Colors, rect: Rect, grade: HmGrade, font_px: f32) {
    let c = grade_color(grade, col);
    let radius = CornerRadius::same(cr_u8(3.5));
    p.rect_filled(rect, radius, pt::a(c, if col.dark { 0.16 } else { 0.12 }));
    p.rect(
        rect,
        radius,
        Color32::TRANSPARENT,
        Stroke::new(1.0, pt::a(c, 0.38)),
        StrokeKind::Inside,
    );
    p.text(rect.center(), Align2::CENTER_CENTER, grade.label(), pt::bold_font(font_px), c);
}

fn paint_dot(p: &Painter, center: Pos2, r: f32, color: Color32) {
    p.circle_filled(center, r.max(0.5), color);
}

fn paint_empty(p: &Painter, col: &Colors, body: Rect, text: &str, size: HmSize) {
    let lay = hmstat_layout(size);
    let f = pt::ui_font((lay.small_px + 0.6).min(11.0));
    let t = hmstat_ellipsis(p, text, &f, (body.width() - 8.0).max(0.0));
    if !t.is_empty() {
        p.text(body.center(), Align2::CENTER_CENTER, t, f, col.muted);
    }
}

fn paint_hover_cross(
    p: &Painter,
    col: &Colors,
    x: f32,
    plot: Rect,
    dots: &[(f32, Color32)],
) {
    let c = pt::a(col.ink, if col.dark { 0.28 } else { 0.22 });
    p.vline(
        x,
        egui::Rangef::new(plot.min.y, plot.max.y),
        Stroke::new(1.0, c),
    );
    for (y, color) in dots {
        if !y.is_finite() {
            continue;
        }
        p.circle_filled(Pos2::new(x, *y), 4.2, col.surface);
        p.circle_filled(Pos2::new(x, *y), 2.8, *color);
    }
}

fn paint_legend_item(p: &Painter, col: &Colors, x: f32, cy: f32, color: Color32, label: &str, font_px: f32) -> f32 {
    paint_dot(p, Pos2::new(x + 3.5, cy), 3.0, color);
    let f = pt::ui_font(font_px);
    let t = pt::tw(p, label, &f);
    p.text(Pos2::new(x + 10.0, cy), Align2::LEFT_CENTER, label, f, col.muted);
    x + 10.0 + t
}

// ============================================================================
// 模块 1：成功 / 失败计数
// ============================================================================

pub fn hmstat_mod_counts(ui: &mut Ui, col: &Colors, size: HmSize, key: &str, d: &HmStatsData) -> Response {
    let module = HmModule::Counts;
    let (rect, p, inner, resp) = full_card(ui, col, module, size, key);
    let narrow = hmstat_narrow(size, rect.width());
    let lay = hmstat_layout(size);
    let (ok, fail) = hmstat_ok_fail(d.ok, d.fail);
    let att = hmstat_attempts(d.ok, d.fail, d.attempts);
    let pending = hmstat_pending(d.ok, d.fail, d.attempts);
    let finished = ok + fail;
    let ok_share = if finished > 0.0 { ok / finished * 100.0 } else { 0.0 };
    let fail_share = if finished > 0.0 { fail / finished * 100.0 } else { 0.0 };
    let badge_s = format!("共 {} 次", hmstat_fmt_count(att));
    let sub = if d.window_label.trim().is_empty() {
        "成功 / 失败计数".to_string()
    } else {
        format!("{} · 成功 / 失败计数", d.window_label.trim())
    };
    let body_top = paint_header(&p, col, inner, size, module.title(), &sub, Some((&badge_s, col.accent)));
    let body = body_of(inner, body_top);
    let ok_c = col.ok();
    let fail_c = col.bad();
    let pend_c = col.warn();
    match size {
        HmSize::S => {
            let bar = Rect::from_min_max(Pos2::new(body.min.x, body.max.y - 4.0), body.max);
            paint_seg_bar(&p, col, bar, &[(ok, ok_c), (fail, fail_c), (pending, pend_c)], 2);
            let content_bottom = bar.min.y - 5.0;
            let val_cy = body.min.y + (content_bottom - body.min.y) * 0.62;
            let col_w = (body.width() * 0.5 - 4.0).max(8.0);
            let sf = pt::ui_font(lay.small_px);
            p.text(Pos2::new(body.min.x, body.min.y + 5.0), Align2::LEFT_CENTER, "成功", sf.clone(), col.muted);
            p.text(Pos2::new(body.max.x, body.min.y + 5.0), Align2::RIGHT_CENTER, "失败", sf, col.muted);
            paint_fit(
                &p,
                &hmstat_fmt_count(ok),
                Pos2::new(body.min.x, val_cy),
                Align2::LEFT_CENTER,
                ok_c,
                lay.value_px,
                col_w,
                true,
                false,
            );
            paint_fit(
                &p,
                &hmstat_fmt_count(fail),
                Pos2::new(body.max.x, val_cy),
                Align2::RIGHT_CENTER,
                fail_c,
                lay.value_px,
                col_w,
                true,
                false,
            );
        }
        HmSize::M => {
            let bar_h = 7.0;
            let bar = Rect::from_min_max(Pos2::new(body.min.x, body.max.y - bar_h), body.max);
            let content_bottom = bar.min.y - 8.0;
            let mid_x = body.center().x;
            let sf = pt::ui_font(lay.small_px);
            p.vline(
                mid_x,
                egui::Rangef::new(body.min.y + 4.0, content_bottom),
                Stroke::new(1.0, col.divider()),
            );
            let col_w = (body.width() * 0.5 - 10.0).max(8.0);
            let lx = body.min.x + 2.0;
            let rx = body.max.x - 2.0;
            paint_dot(&p, Pos2::new(lx + 3.0, body.min.y + 8.0), 3.0, ok_c);
            p.text(Pos2::new(lx + 10.0, body.min.y + 8.0), Align2::LEFT_CENTER, "成功", sf.clone(), col.muted);
            paint_dot(&p, Pos2::new(rx - col_w + 3.0, body.min.y + 8.0), 3.0, fail_c);
            p.text(
                Pos2::new(rx - col_w + 10.0, body.min.y + 8.0),
                Align2::LEFT_CENTER,
                "失败",
                sf.clone(),
                col.muted,
            );
            let val_cy = body.min.y + (content_bottom - body.min.y) * 0.50;
            paint_fit(
                &p,
                &hmstat_fmt_count(ok),
                Pos2::new(lx, val_cy),
                Align2::LEFT_CENTER,
                ok_c,
                lay.value_px,
                col_w,
                true,
                false,
            );
            paint_fit(
                &p,
                &hmstat_fmt_count(fail),
                Pos2::new(rx, val_cy),
                Align2::RIGHT_CENTER,
                fail_c,
                lay.value_px,
                col_w,
                true,
                false,
            );
            if !narrow {
                let sy = (val_cy + lay.value_px * 0.75).min(content_bottom - 4.0);
                let tiny = pt::ui_font((lay.small_px - 0.6).max(8.0));
                p.text(
                    Pos2::new(lx, sy),
                    Align2::LEFT_CENTER,
                    format!("占 {:.1}%", ok_share),
                    tiny.clone(),
                    pt::mix(col.muted, ok_c, 0.35),
                );
                p.text(
                    Pos2::new(rx, sy),
                    Align2::RIGHT_CENTER,
                    format!("占 {:.1}%", fail_share),
                    tiny,
                    pt::mix(col.muted, fail_c, 0.35),
                );
            }
            paint_seg_bar(&p, col, bar, &[(ok, ok_c), (fail, fail_c), (pending, pend_c)], 3);
        }
        HmSize::L => {
            let split = body.min.x + body.width() * 0.56;
            let sf = pt::ui_font(lay.small_px);
            p.vline(
                split,
                egui::Rangef::new(body.min.y + 3.0, body.min.y + 79.0),
                Stroke::new(1.0, col.divider()),
            );
            let lw = (split - body.min.x - 10.0).max(8.0);
            let rw = (body.max.x - split - 10.0).max(8.0);
            paint_dot(&p, Pos2::new(body.min.x + 3.0, body.min.y + 7.0), 3.2, ok_c);
            p.text(Pos2::new(body.min.x + 11.0, body.min.y + 7.0), Align2::LEFT_CENTER, "成功调用", sf.clone(), col.muted);
            paint_dot(&p, Pos2::new(split + 11.0, body.min.y + 7.0), 3.2, fail_c);
            p.text(Pos2::new(split + 19.0, body.min.y + 7.0), Align2::LEFT_CENTER, "失败调用", sf.clone(), col.muted);
            paint_fit(
                &p,
                &hmstat_fmt_count(ok),
                Pos2::new(body.min.x, body.min.y + 34.0),
                Align2::LEFT_CENTER,
                ok_c,
                lay.value_px,
                lw,
                true,
                false,
            );
            paint_fit(
                &p,
                &hmstat_fmt_count(fail),
                Pos2::new(split + 8.0, body.min.y + 34.0),
                Align2::LEFT_CENTER,
                fail_c,
                lay.value_px,
                rw,
                true,
                false,
            );
            if !narrow {
                let tiny = pt::ui_font((lay.small_px - 0.4).max(8.0));
                p.text(
                    Pos2::new(body.min.x, body.min.y + 60.0),
                    Align2::LEFT_CENTER,
                    format!("占完成 {:.1}% · 尝试 {}", ok_share, hmstat_fmt_count(att)),
                    tiny.clone(),
                    col.muted,
                );
                p.text(
                    Pos2::new(split + 8.0, body.min.y + 60.0),
                    Align2::LEFT_CENTER,
                    format!("占失败 {:.1}%", fail_share),
                    tiny,
                    col.muted,
                );
            }
            let bar = Rect::from_min_max(Pos2::new(body.min.x, body.max.y - 24.0), Pos2::new(body.max.x, body.max.y - 15.0));
            paint_seg_bar(&p, col, bar, &[(ok, ok_c), (fail, fail_c), (pending, pend_c)], 4);
            let foot = format!(
                "尝试成功率 {:.1}% · 成功率 {:.1}%",
                hmstat_attempt_rate(d.ok, d.fail, d.attempts, d.attempt_success_rate),
                hmstat_success_rate(d.ok, d.fail, d.success_rate)
            );
            let ff = pt::ui_font(lay.small_px);
            let ft = hmstat_ellipsis(&p, &foot, &ff, body.width());
            p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, ft, ff, col.muted);
        }
        HmSize::XL => {
            if narrow {
                // 窄宽 XL：三格收紧为「标签 + 数值」，不显示副说明。
                let gap = 6.0;
                let tw = ((body.width() - gap * 2.0) / 3.0).max(8.0);
                let th = 60.0f32.min(body.height() * 0.48);
                let tiles = [
                    ("成功", hmstat_fmt_count(ok), ok_c, String::new()),
                    ("失败", hmstat_fmt_count(fail), fail_c, String::new()),
                    ("尝试", hmstat_fmt_count(att), col.accent, String::new()),
                ];
                for (i, (lab, val, c, _)) in tiles.iter().enumerate() {
                    let tr = Rect::from_min_size(Pos2::new(body.min.x + i as f32 * (tw + gap), body.min.y), Vec2::new(tw, th));
                    p.rect_filled(tr, CornerRadius::same(8), pt::mix(col.surface, col.elevated, 0.55));
                    p.rect(
                        tr,
                        CornerRadius::same(8),
                        Color32::TRANSPARENT,
                        Stroke::new(1.0, col.divider()),
                        StrokeKind::Inside,
                    );
                    p.rect_filled(
                        Rect::from_min_size(tr.min + Vec2::new(1.0, 0.0), Vec2::new((tr.width() - 2.0).max(0.0), 2.0)),
                        CornerRadius::same(1),
                        *c,
                    );
                    let sf = pt::ui_font(lay.small_px);
                    p.text(Pos2::new(tr.min.x + 8.0, tr.min.y + 15.0), Align2::LEFT_CENTER, *lab, sf, col.muted);
                    paint_fit(
                        &p,
                        val,
                        Pos2::new(tr.min.x + 8.0, tr.min.y + 39.0),
                        Align2::LEFT_CENTER,
                        *c,
                        lay.value_px * 0.72,
                        (tr.width() - 16.0).max(8.0),
                        true,
                        false,
                    );
                }
                let bar_y = body.min.y + th + 14.0;
                let bar = Rect::from_min_max(Pos2::new(body.min.x, bar_y), Pos2::new(body.max.x, bar_y + 11.0));
                paint_seg_bar(&p, col, bar, &[(ok, ok_c), (fail, fail_c), (pending, pend_c)], 5);
                let foot = format!(
                    "成功率 {:.1}% · 尝试成功率 {:.1}% · 待定 {}",
                    hmstat_success_rate(d.ok, d.fail, d.success_rate),
                    hmstat_attempt_rate(d.ok, d.fail, d.attempts, d.attempt_success_rate),
                    hmstat_fmt_count(pending)
                );
                let ff = pt::ui_font(lay.small_px);
                let ft = hmstat_ellipsis(&p, &foot, &ff, body.width());
                p.text(Pos2::new(body.min.x, bar.max.y + 14.0), Align2::LEFT_CENTER, ft, ff, col.muted);
            } else {
                let gap = 8.0;
                let tw = ((body.width() - gap * 2.0) / 3.0).max(8.0);
                let th = 76.0f32.min(body.height() * 0.48);
                let tiles = [
                    ("成功调用", hmstat_fmt_count(ok), ok_c, format!("占完成 {:.1}%", ok_share)),
                    ("失败调用", hmstat_fmt_count(fail), fail_c, format!("占失败 {:.1}%", fail_share)),
                    (
                        "尝试总数",
                        hmstat_fmt_count(att),
                        col.accent,
                        format!(
                            "尝试成功率 {:.1}%",
                            hmstat_attempt_rate(d.ok, d.fail, d.attempts, d.attempt_success_rate)
                        ),
                    ),
                ];
                for (i, (lab, val, c, subline)) in tiles.iter().enumerate() {
                    let tr = Rect::from_min_size(Pos2::new(body.min.x + i as f32 * (tw + gap), body.min.y), Vec2::new(tw, th));
                    p.rect_filled(tr, CornerRadius::same(9), pt::mix(col.surface, col.elevated, 0.55));
                    p.rect(
                        tr,
                        CornerRadius::same(9),
                        Color32::TRANSPARENT,
                        Stroke::new(1.0, col.divider()),
                        StrokeKind::Inside,
                    );
                    p.rect_filled(
                        Rect::from_min_size(tr.min + Vec2::new(1.0, 0.0), Vec2::new((tr.width() - 2.0).max(0.0), 2.5)),
                        CornerRadius::same(1),
                        *c,
                    );
                    let sf = pt::ui_font(lay.small_px);
                    p.text(Pos2::new(tr.min.x + 11.0, tr.min.y + 17.0), Align2::LEFT_CENTER, *lab, sf, col.muted);
                    paint_fit(
                        &p,
                        val,
                        Pos2::new(tr.min.x + 11.0, tr.min.y + 42.0),
                        Align2::LEFT_CENTER,
                        *c,
                        lay.value_px,
                        (tr.width() - 22.0).max(8.0),
                        true,
                        false,
                    );
                    let tiny = pt::ui_font((lay.small_px - 0.8).max(8.0));
                    let st = hmstat_ellipsis(&p, subline, &tiny, (tr.width() - 22.0).max(0.0));
                    p.text(Pos2::new(tr.min.x + 11.0, tr.min.y + 64.0), Align2::LEFT_CENTER, st, tiny, col.muted);
                }
                let bar_y = body.min.y + th + 18.0;
                let bar = Rect::from_min_max(Pos2::new(body.min.x, bar_y), Pos2::new(body.max.x, bar_y + 12.0));
                paint_seg_bar(&p, col, bar, &[(ok, ok_c), (fail, fail_c), (pending, pend_c)], 5);
                let ff = pt::ui_font(lay.small_px);
                let ly = bar.max.y + 13.0;
                let left = format!(
                    "成功率 {:.1}%",
                    hmstat_success_rate(d.ok, d.fail, d.success_rate)
                );
                let right = format!("未决 {} · 共 {} 次", hmstat_fmt_count(pending), hmstat_fmt_count(att));
                p.text(Pos2::new(body.min.x, ly), Align2::LEFT_CENTER, left, ff.clone(), col.muted);
                let rt = hmstat_ellipsis(&p, &right, &ff, body.width() * 0.6);
                p.text(Pos2::new(body.max.x, ly), Align2::RIGHT_CENTER, rt, ff, col.muted);
            }
        }
    }
    resp.on_hover_text(hmstat_tip_counts(d))
}

// ============================================================================
// 模块 2：尝试成功率环形
// ============================================================================

pub fn hmstat_mod_attempt_ring(ui: &mut Ui, col: &Colors, size: HmSize, key: &str, d: &HmStatsData) -> Response {
    let module = HmModule::AttemptRing;
    let (rect, p, inner, resp) = full_card(ui, col, module, size, key);
    let narrow = hmstat_narrow(size, rect.width());
    let lay = hmstat_layout(size);
    let (ok, fail) = hmstat_ok_fail(d.ok, d.fail);
    let att = hmstat_attempts(d.ok, d.fail, d.attempts);
    let pending = hmstat_pending(d.ok, d.fail, d.attempts);
    let ar = hmstat_attempt_rate(d.ok, d.fail, d.attempts, d.attempt_success_rate);
    let ok_frac = hmstat_seg_frac(ok, att);
    let fail_frac = hmstat_seg_frac(fail, att);
    let pend_frac = hmstat_seg_frac(pending, att);
    let ok_c = col.ok();
    let fail_c = col.bad();
    let pend_c = col.warn();
    let segs = [(ok, ok_c), (fail, fail_c), (pending, pend_c)];
    let pct_txt = hmstat_fmt_pct(ar);
    let badge_s = format!("尝试 {}", hmstat_fmt_count(att));
    let sub = if d.window_label.trim().is_empty() {
        "按尝试口径".to_string()
    } else {
        format!("{} · 按尝试口径", d.window_label.trim())
    };
    let body_top = paint_header(&p, col, inner, size, module.title(), &sub, Some((&badge_s, col.accent)));
    let body = body_of(inner, body_top);
    match size {
        HmSize::S => {
            if narrow || body.width() < 104.0 {
                let r = (body.height() * 0.30).clamp(14.0, 22.0);
                let sw = (r * 0.30).clamp(4.0, 7.0);
                let center = Pos2::new(body.center().x, body.center().y - 1.0);
                paint_ring(&p, col, center, r, sw, &segs, false);
                paint_ring_center(&p, col, center, r, sw, &pct_txt, "", 11.0, 6.5, col.ink);
            } else {
                let r = (body.height() * 0.31).clamp(16.0, 22.0);
                let sw = 6.0;
                let center = Pos2::new(body.min.x + r + 2.0, body.center().y - 1.0);
                paint_ring(&p, col, center, r, sw, &segs, false);
                paint_ring_center(&p, col, center, r, sw, &pct_txt, "", 11.0, 6.5, col.ink);
                let rx0 = center.x + r + sw * 0.5 + 8.0;
                let rx1 = body.max.x;
                let rows = [("成功", ok_c, ok_frac), ("失败", fail_c, fail_frac), ("待定", pend_c, pend_frac)];
                let lf = pt::ui_font(lay.small_px);
                let vf = pt::bold_font(lay.small_px);
                for (i, (lab, c, frac)) in rows.iter().enumerate() {
                    let cy = body.center().y + (i as f32 - 1.0) * 17.0 - 1.0;
                    paint_dot(&p, Pos2::new(rx0 + 3.0, cy), 3.0, *c);
                    let lw = pt::tw(&p, lab, &lf);
                    p.text(Pos2::new(rx0 + 10.0, cy), Align2::LEFT_CENTER, *lab, lf.clone(), col.muted);
                    let vtxt = format!("{:.0}%", frac * 100.0);
                    let vr = (rx1 - (rx0 + 10.0 + lw + 4.0)).max(0.0);
                    paint_fit(
                        &p,
                        &vtxt,
                        Pos2::new(rx1, cy),
                        Align2::RIGHT_CENTER,
                        col.ink,
                        lay.small_px,
                        vr,
                        true,
                        false,
                    );
                }
            }
        }
        HmSize::M => {
            if body.width() < 100.0 {
                let r = (body.height() * 0.26).clamp(18.0, 25.0);
                let sw = (r * 0.30).clamp(5.0, 8.0);
                let center = Pos2::new(body.center().x, body.center().y - 1.0);
                paint_ring(&p, col, center, r, sw, &segs, false);
                paint_ring_center(&p, col, center, r, sw, &pct_txt, "", 12.5, 7.0, col.ink);
            } else if narrow {
                let r = (body.height() * 0.25).clamp(20.0, 25.0);
                let sw = (r * 0.32).clamp(5.5, 8.0);
                let center = Pos2::new(body.min.x + r + 2.0, body.center().y - 1.0);
                paint_ring(&p, col, center, r, sw, &segs, false);
                paint_ring_center(&p, col, center, r, sw, &pct_txt, "", 12.0, 7.0, col.ink);
                let rx0 = center.x + r + sw * 0.5 + 7.0;
                let rx1 = body.max.x;
                let rows = [("成功", ok_c, ok_frac), ("失败", fail_c, fail_frac), ("待定", pend_c, pend_frac)];
                let lf = pt::ui_font(lay.small_px);
                for (i, (lab, c, frac)) in rows.iter().enumerate() {
                    let cy = body.center().y + (i as f32 - 1.0) * 19.0 - 1.0;
                    paint_dot(&p, Pos2::new(rx0 + 3.0, cy), 2.8, *c);
                    let lw = pt::tw(&p, lab, &lf);
                    p.text(Pos2::new(rx0 + 9.0, cy), Align2::LEFT_CENTER, *lab, lf.clone(), col.muted);
                    let vtxt = format!("{:.0}%", frac * 100.0);
                    let vr = (rx1 - (rx0 + 9.0 + lw + 3.0)).max(0.0);
                    paint_fit(
                        &p,
                        &vtxt,
                        Pos2::new(rx1, cy),
                        Align2::RIGHT_CENTER,
                        col.ink,
                        lay.small_px,
                        vr,
                        true,
                        false,
                    );
                }
            } else {
                let r = (body.height() * 0.33).clamp(26.0, 32.0);
                let sw = (r * 0.28).clamp(6.5, 9.0);
                let center = Pos2::new(body.min.x + r + 4.0, body.center().y - 1.0);
                paint_ring(&p, col, center, r, sw, &segs, false);
                paint_ring_center(&p, col, center, r, sw, &pct_txt, "", 14.5, 7.5, col.ink);
                let rx0 = center.x + r + sw * 0.5 + 13.0;
                let rx1 = body.max.x;
                let rows = [
                    ("成功", ok_c, ok, ok_frac),
                    ("失败", fail_c, fail, fail_frac),
                    ("待定", pend_c, pending, pend_frac),
                ];
                let lf = pt::ui_font(lay.small_px);
                let vf = pt::bold_font(lay.small_px);
                for (i, (lab, c, count, frac)) in rows.iter().enumerate() {
                    let cy = body.min.y + body.height() * [0.18, 0.50, 0.82][i];
                    paint_dot(&p, Pos2::new(rx0 + 3.0, cy), 3.2, *c);
                    let lw = pt::tw(&p, lab, &lf);
                    p.text(Pos2::new(rx0 + 10.0, cy), Align2::LEFT_CENTER, *lab, lf.clone(), col.muted);
                    let vtxt = format!("{} · {:.1}%", hmstat_fmt_count(*count), frac * 100.0);
                    let vmax = (rx1 - (rx0 + 10.0 + lw + 4.0)).max(0.0);
                    let shown = hmstat_ellipsis(&p, &vtxt, &vf, vmax);
                    p.text(Pos2::new(rx1, cy), Align2::RIGHT_CENTER, shown, vf.clone(), col.ink);
                }
            }
        }
        HmSize::L => {
            if narrow {
                let sw = 9.0;
                let r = (body.height() * 0.27).clamp(26.0, 36.0);
                let center = Pos2::new(body.center().x, body.min.y + r + sw * 0.5 + 2.0);
                paint_ring(&p, col, center, r, sw, &segs, true);
                paint_ring_center(&p, col, center, r, sw, &pct_txt, "尝试成功率", 18.5, 8.0, col.ink);
                let leg_y = body.max.y - 11.0;
                let cols = [("成功", "成", ok_c, ok_frac), ("失败", "败", fail_c, fail_frac), ("待定", "待", pend_c, pend_frac)];
                let col_w = body.width() / 3.0;
                let short = col_w < 58.0;
                for (i, (lab, short_lab, c, frac)) in cols.iter().enumerate() {
                    let x0 = body.min.x + i as f32 * col_w;
                    let x1 = x0 + col_w - 3.0;
                    paint_dot(&p, Pos2::new(x0 + 3.0, leg_y), 2.8, *c);
                    let lf = pt::ui_font(8.6);
                    let label = if short { *short_lab } else { *lab };
                    p.text(Pos2::new(x0 + 9.0, leg_y), Align2::LEFT_CENTER, label, lf.clone(), col.muted);
                    let lw = pt::tw(&p, label, &lf);
                    let vtxt = format!("{:.0}%", frac * 100.0);
                    let vmax = (x1 - (x0 + 9.0 + lw + 2.0)).max(0.0);
                    paint_fit(
                        &p,
                        &vtxt,
                        Pos2::new(x1, leg_y),
                        Align2::RIGHT_CENTER,
                        col.ink,
                        9.6,
                        vmax,
                        true,
                        false,
                    );
                }
            } else {
                let sw = 11.0;
                let r = (body.height() * 0.34).clamp(34.0, 46.0);
                let center = Pos2::new(body.min.x + body.width() * 0.22, body.center().y - 2.0);
                paint_ring(&p, col, center, r, sw, &segs, true);
                paint_ring_center(&p, col, center, r, sw, &pct_txt, "尝试成功率", 22.0, 8.6, col.ink);
                let rx0 = body.min.x + body.width() * 0.45;
                let rx1 = body.max.x;
                let rw = (rx1 - rx0).max(0.0);
                let rows = [
                    ("成功尝试", ok_c, ok, ok_frac),
                    ("失败尝试", fail_c, fail, fail_frac),
                    ("待定未成", pend_c, pending, pend_frac),
                ];
                let lf = pt::ui_font(lay.small_px);
                let vf = pt::bold_font(lay.small_px);
                for (i, (lab, c, count, frac)) in rows.iter().enumerate() {
                    let cy = body.min.y + 18.0 + i as f32 * 28.0;
                    paint_dot(&p, Pos2::new(rx0 + 3.5, cy), 3.4, *c);
                    let lw = pt::tw(&p, lab, &lf);
                    let lt = hmstat_ellipsis(&p, lab, &lf, (rw - 88.0).max(24.0));
                    p.text(Pos2::new(rx0 + 12.0, cy), Align2::LEFT_CENTER, lt, lf.clone(), col.ink);
                    let vtxt = format!("{} · {:.1}%", hmstat_fmt_count(*count), frac * 100.0);
                    let vmax = (rx1 - (rx0 + 12.0 + lw.min(rw * 0.5) + 4.0)).max(0.0);
                    let shown = hmstat_ellipsis(&p, &vtxt, &vf, vmax.max(rw - 50.0));
                    p.text(Pos2::new(rx1, cy), Align2::RIGHT_CENTER, shown, vf.clone(), col.ink);
                }
                let bar = Rect::from_min_max(Pos2::new(rx0, body.max.y - 22.0), Pos2::new(rx1, body.max.y - 14.0));
                paint_seg_bar(&p, col, bar, &segs, 4);
                let ff = pt::ui_font((lay.small_px - 0.6).max(8.0));
                let ft = format!("成功 {} / 尝试 {}", hmstat_fmt_count(ok), hmstat_fmt_count(att));
                let shown = hmstat_ellipsis(&p, &ft, &ff, rw);
                p.text(Pos2::new(rx0, body.max.y - 5.0), Align2::LEFT_CENTER, shown, ff, col.muted);
            }
        }
        HmSize::XL => {
            if narrow {
                let sw = 10.0;
                let r = (body.height() * 0.23).clamp(28.0, 38.0);
                let center = Pos2::new(body.center().x, body.min.y + r + sw * 0.5 + 3.0);
                paint_ring(&p, col, center, r, sw, &segs, true);
                paint_ring_center(&p, col, center, r, sw, &pct_txt, "尝试成功率", 19.0, 8.0, col.ink);
                let leg_y = (center.y + r + sw * 0.5 + 15.0).min(body.max.y - 28.0);
                let cols = [("成功", "成", ok_c, ok_frac), ("失败", "败", fail_c, fail_frac), ("待定", "待", pend_c, pend_frac)];
                let col_w = body.width() / 3.0;
                let short = col_w < 68.0;
                for (i, (lab, short_lab, c, frac)) in cols.iter().enumerate() {
                    let x0 = body.min.x + i as f32 * col_w;
                    let x1 = x0 + col_w - 4.0;
                    paint_dot(&p, Pos2::new(x0 + 3.0, leg_y), 3.0, *c);
                    let lf = pt::ui_font(9.4);
                    let label = if short { *short_lab } else { *lab };
                    p.text(Pos2::new(x0 + 10.0, leg_y), Align2::LEFT_CENTER, label, lf.clone(), col.muted);
                    let lw = pt::tw(&p, label, &lf);
                    let vtxt = format!("{:.0}%", frac * 100.0);
                    let vmax = (x1 - (x0 + 10.0 + lw + 3.0)).max(0.0);
                    paint_fit(
                        &p,
                        &vtxt,
                        Pos2::new(x1, leg_y),
                        Align2::RIGHT_CENTER,
                        col.ink,
                        10.6,
                        vmax,
                        true,
                        false,
                    );
                }
                let bar = Rect::from_min_max(Pos2::new(body.min.x, leg_y + 15.0), Pos2::new(body.max.x, leg_y + 22.0));
                paint_seg_bar(&p, col, bar, &segs, 4);
                let foot = format!(
                    "共 {} 次尝试 · 成功率 {:.1}%",
                    hmstat_fmt_count(att),
                    hmstat_success_rate(d.ok, d.fail, d.success_rate)
                );
                let ff = pt::ui_font(lay.small_px);
                let ft = hmstat_ellipsis(&p, &foot, &ff, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 5.0), Align2::LEFT_CENTER, ft, ff, col.muted);
            } else {
                let sw = 14.0;
                let r = (body.height() * 0.36).clamp(48.0, 62.0);
                let center = Pos2::new(body.min.x + r + sw * 0.5 + 10.0, body.center().y);
                paint_ring(&p, col, center, r, sw, &segs, true);
                paint_ring_center(&p, col, center, r, sw, &pct_txt, "尝试成功率", 25.0, 9.2, col.ink);
                let rx = center.x + r + sw * 0.5 + 18.0;
                let gap = 8.0;
                let tw = ((body.max.x - rx - gap) / 2.0).max(8.0);
                let th = ((body.height() - gap) / 2.0).max(8.0);
                let tiles = [
                    ("成功尝试", hmstat_fmt_count(ok), ok_c, format!("占尝试 {:.1}%", ok_frac * 100.0)),
                    ("失败尝试", hmstat_fmt_count(fail), fail_c, format!("占尝试 {:.1}%", fail_frac * 100.0)),
                    ("待定未成", hmstat_fmt_count(pending), pend_c, format!("占尝试 {:.1}%", pend_frac * 100.0)),
                    (
                        "尝试总数",
                        hmstat_fmt_count(att),
                        col.accent,
                        format!("尝试成功率 {:.1}%", ar),
                    ),
                ];
                for (i, (lab, val, c, subline)) in tiles.iter().enumerate() {
                    let cx = rx + (i % 2) as f32 * (tw + gap);
                    let cy = body.min.y + (i / 2) as f32 * (th + gap);
                    let tr = Rect::from_min_size(Pos2::new(cx, cy), Vec2::new(tw, th));
                    p.rect_filled(tr, CornerRadius::same(9), pt::mix(col.surface, col.elevated, 0.55));
                    p.rect(
                        tr,
                        CornerRadius::same(9),
                        Color32::TRANSPARENT,
                        Stroke::new(1.0, col.divider()),
                        StrokeKind::Inside,
                    );
                    p.rect_filled(
                        Rect::from_min_size(tr.min + Vec2::new(10.0, 0.0), Vec2::new((tr.width() - 20.0).max(0.0), 2.0)),
                        CornerRadius::same(1),
                        *c,
                    );
                    let sf = pt::ui_font(lay.small_px);
                    paint_dot(&p, Pos2::new(tr.min.x + 14.0, tr.min.y + 17.0), 3.2, *c);
                    p.text(Pos2::new(tr.min.x + 22.0, tr.min.y + 17.0), Align2::LEFT_CENTER, *lab, sf, col.muted);
                    paint_fit(
                        &p,
                        val,
                        Pos2::new(tr.min.x + 12.0, tr.min.y + 43.0),
                        Align2::LEFT_CENTER,
                        *c,
                        lay.value_px * 0.70,
                        (tr.width() - 24.0).max(8.0),
                        true,
                        false,
                    );
                    let tiny = pt::ui_font((lay.small_px - 0.8).max(8.0));
                    let st = hmstat_ellipsis(&p, subline, &tiny, (tr.width() - 24.0).max(0.0));
                    p.text(Pos2::new(tr.min.x + 12.0, tr.min.y + th - 12.0), Align2::LEFT_CENTER, st, tiny, col.muted);
                }
            }
        }
    }
    resp.on_hover_text(hmstat_tip_attempt_ring(d))
}

// ============================================================================
// 模块 3：成功率
// ============================================================================

pub fn hmstat_mod_success_rate(ui: &mut Ui, col: &Colors, size: HmSize, key: &str, d: &HmStatsData) -> Response {
    let module = HmModule::SuccessRate;
    let (rect, p, inner, resp) = full_card(ui, col, module, size, key);
    let narrow = hmstat_narrow(size, rect.width());
    let lay = hmstat_layout(size);
    let (ok, fail) = hmstat_ok_fail(d.ok, d.fail);
    let finished = ok + fail;
    let sr = hmstat_success_rate(d.ok, d.fail, d.success_rate);
    let ar = hmstat_attempt_rate(d.ok, d.fail, d.attempts, d.attempt_success_rate);
    let target = hmstat_sla_target(d.sla_target_pct);
    let level = hmstat_rate_level(sr, target);
    let lc = rate_level_color(level, col);
    let att = hmstat_attempts(d.ok, d.fail, d.attempts);
    let sr_frac = hmstat_ring_frac(sr);
    let target_frac = hmstat_ring_frac(target);
    let badge_s = level.label().to_string();
    let sub = if d.window_label.trim().is_empty() {
        "完成口径 · 成功 / (成功 + 失败)".to_string()
    } else {
        format!("{} · 完成口径", d.window_label.trim())
    };
    let body_top = paint_header(&p, col, inner, size, module.title(), &sub, Some((&badge_s, lc)));
    let body = body_of(inner, body_top);
    let pct_txt = hmstat_fmt_pct(sr);
    let ok_c = col.ok();
    let fail_c = col.bad();
    match size {
        HmSize::S => {
            let f = pt::ui_font(lay.small_px);
            let val_cy = body.min.y + 17.0;
            let lw = paint_fit(
                &p,
                &pct_txt,
                Pos2::new(body.min.x, val_cy),
                Align2::LEFT_CENTER,
                lc,
                lay.value_px,
                body.width() * 0.62,
                true,
                false,
            );
            let _ = lw;
            let lt = hmstat_ellipsis(&p, &format!("目标 {:.0}% · {}", target, level.label()), &f, body.width() * 0.36);
            if !lt.is_empty() {
                p.text(Pos2::new(body.max.x, val_cy), Align2::RIGHT_CENTER, lt, f.clone(), col.muted);
            }
            let bar = Rect::from_min_max(Pos2::new(body.min.x, body.max.y - 24.0), Pos2::new(body.max.x, body.max.y - 18.0));
            paint_track_bar(&p, col, bar, sr_frac, lc, 3);
            let tx = bar.min.x + bar.width() * target_frac;
            p.vline(
                tx,
                egui::Rangef::new(bar.min.y - 2.0, bar.max.y + 2.0),
                Stroke::new(1.2, pt::a(col.ink, 0.62)),
            );
            let foot = if narrow {
                format!("成功 {} · 失败 {}", hmstat_fmt_count(ok), hmstat_fmt_count(fail))
            } else {
                format!(
                    "成功 {} · 失败 {} · 尝试成功率 {:.1}%",
                    hmstat_fmt_count(ok),
                    hmstat_fmt_count(fail),
                    ar
                )
            };
            let ft = hmstat_ellipsis(&p, &foot, &f, body.width());
            p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, ft, f, col.muted);
        }
        HmSize::M => {
            let cy = body.min.y + 21.0;
            let badge_w = if narrow { 0.0 } else { 58.0 };
            paint_fit(
                &p,
                &pct_txt,
                Pos2::new(body.min.x, cy),
                Align2::LEFT_CENTER,
                lc,
                lay.value_px + 2.0,
                (body.width() - badge_w).max(16.0),
                true,
                false,
            );
            if !narrow {
                paint_pill(
                    &p,
                    col,
                    body.max.x,
                    cy,
                    &format!("目标 {:.0}%", target),
                    col.muted,
                    lay.small_px,
                    body.width() * 0.30,
                );
            }
            let f = pt::ui_font(lay.small_px);
            let line_y = cy + 22.0;
            let line = format!(
                "成功 {} · 失败 {}",
                hmstat_fmt_count(ok),
                hmstat_fmt_count(fail)
            );
            let lt = hmstat_ellipsis(&p, &line, &f, body.width());
            p.text(Pos2::new(body.min.x, line_y), Align2::LEFT_CENTER, lt, f.clone(), col.muted);
            let bar = Rect::from_min_max(Pos2::new(body.min.x, body.min.y + 55.0), Pos2::new(body.max.x, body.min.y + 63.0));
            paint_track_bar(&p, col, bar, sr_frac, lc, 4);
            let tx = bar.min.x + bar.width() * target_frac;
            p.vline(
                tx,
                egui::Rangef::new(bar.min.y - 3.0, bar.max.y + 3.0),
                Stroke::new(1.2, pt::a(col.ink, 0.62)),
            );
            let foot = if narrow {
                format!("尝试成功率 {:.1}%", ar)
            } else {
                format!(
                    "尝试成功率 {:.1}% · 目标线 {:.1}% · 共 {} 次尝试",
                    ar, target, hmstat_fmt_count(att)
                )
            };
            let ft = hmstat_ellipsis(&p, &foot, &f, body.width());
            p.text(Pos2::new(body.min.x, body.max.y - 7.0), Align2::LEFT_CENTER, ft, f, col.muted);
        }
        HmSize::L => {
            let bar_y = body.max.y - 34.0;
            if narrow {
                let cy = body.min.y + 24.0;
                paint_fit(
                    &p,
                    &pct_txt,
                    Pos2::new(body.min.x, cy),
                    Align2::LEFT_CENTER,
                    lc,
                    lay.value_px,
                    body.width() * 0.56,
                    true,
                    false,
                );
                paint_pill(
                    &p,
                    col,
                    body.max.x,
                    cy,
                    level.label(),
                    lc,
                    lay.small_px,
                    body.width() * 0.36,
                );
                let f = pt::ui_font(lay.small_px);
                let line = format!(
                    "成功 {} · 失败 {} · 尝试成功率 {:.1}%",
                    hmstat_fmt_count(ok),
                    hmstat_fmt_count(fail),
                    ar
                );
                let lt = hmstat_ellipsis(&p, &line, &f, body.width());
                p.text(Pos2::new(body.min.x, cy + 26.0), Align2::LEFT_CENTER, lt, f.clone(), col.muted);
                let bar = Rect::from_min_max(Pos2::new(body.min.x, bar_y), Pos2::new(body.max.x, bar_y + 9.0));
                paint_track_bar(&p, col, bar, sr_frac, lc, 4);
                let tx = bar.min.x + bar.width() * target_frac;
                p.vline(
                    tx,
                    egui::Rangef::new(bar.min.y - 3.0, bar.max.y + 3.0),
                    Stroke::new(1.3, pt::a(col.ink, 0.62)),
                );
                let foot = format!("目标 {:.1}% · {} · 尝试 {} 次", target, level.label(), hmstat_fmt_count(att));
                let ft = hmstat_ellipsis(&p, &foot, &f, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 7.0), Align2::LEFT_CENTER, ft, f, col.muted);
            } else {
                let split = body.min.x + body.width() * 0.54;
                let cy = body.min.y + 28.0;
                paint_fit(
                    &p,
                    &pct_txt,
                    Pos2::new(body.min.x, cy),
                    Align2::LEFT_CENTER,
                    lc,
                    lay.value_px,
                    (split - body.min.x - 12.0).max(16.0),
                    true,
                    false,
                );
                paint_pill(
                    &p,
                    col,
                    body.max.x.min(split + 86.0).max(body.min.x + 30.0),
                    body.min.y + 8.0,
                    level.label(),
                    lc,
                    lay.small_px,
                    80.0,
                );
                let f = pt::ui_font(lay.small_px);
                let subline = format!(
                    "成功 {} / 完成 {} · 目标 {:.1}%",
                    hmstat_fmt_count(ok),
                    hmstat_fmt_count(finished),
                    target
                );
                let st = hmstat_ellipsis(&p, &subline, &f, (split - body.min.x - 12.0).max(0.0));
                p.text(Pos2::new(body.min.x, cy + 30.0), Align2::LEFT_CENTER, st, f.clone(), col.muted);
                p.vline(
                    split,
                    egui::Rangef::new(body.min.y + 4.0, bar_y - 8.0),
                    Stroke::new(1.0, col.divider()),
                );
                let rx0 = split + 12.0;
                let rx1 = body.max.x;
                let rows = [
                    ("成功", ok_c, hmstat_fmt_count(ok)),
                    ("失败", fail_c, hmstat_fmt_count(fail)),
                    ("尝试成功率", col.accent, hmstat_fmt_pct(ar)),
                ];
                for (i, (lab, c, val)) in rows.iter().enumerate() {
                    let ry = body.min.y + 14.0 + i as f32 * 29.0;
                    paint_dot(&p, Pos2::new(rx0 + 3.0, ry), 3.0, *c);
                    p.text(Pos2::new(rx0 + 10.0, ry), Align2::LEFT_CENTER, *lab, f.clone(), col.muted);
                    let shown = hmstat_ellipsis(&p, val, &pt::bold_font(lay.small_px), (rx1 - rx0 - 66.0).max(20.0));
                    p.text(Pos2::new(rx1, ry), Align2::RIGHT_CENTER, shown, pt::bold_font(lay.small_px), col.ink);
                }
                let bar = Rect::from_min_max(Pos2::new(body.min.x, bar_y), Pos2::new(body.max.x, bar_y + 11.0));
                paint_seg_bar(&p, col, bar, &[(ok, ok_c), (fail, fail_c)], 5);
                let tx = bar.min.x + bar.width() * target_frac;
                p.vline(
                    tx,
                    egui::Rangef::new(bar.min.y - 4.0, bar.max.y + 4.0),
                    Stroke::new(1.4, pt::a(col.ink, 0.68)),
                );
                let foot = format!(
                    "目标线 {:.1}% · {} · 尝试 {} 次",
                    target,
                    level.label(),
                    hmstat_fmt_count(att)
                );
                let ft = hmstat_ellipsis(&p, &foot, &f, body.width() * 0.62);
                p.text(Pos2::new(body.min.x, body.max.y - 7.0), Align2::LEFT_CENTER, ft, f, col.muted);
            }
        }
        HmSize::XL => {
            if narrow {
                let cy = body.min.y + 24.0;
                paint_fit(
                    &p,
                    &pct_txt,
                    Pos2::new(body.min.x, cy),
                    Align2::LEFT_CENTER,
                    lc,
                    lay.value_px * 0.9,
                    body.width() * 0.55,
                    true,
                    false,
                );
                paint_pill(
                    &p,
                    col,
                    body.max.x,
                    cy,
                    level.label(),
                    lc,
                    lay.small_px,
                    body.width() * 0.38,
                );
                let f = pt::ui_font(lay.small_px);
                let line1 = format!("目标 {:.1}% · 共 {} 次尝试", target, hmstat_fmt_count(att));
                let l1 = hmstat_ellipsis(&p, &line1, &f, body.width());
                p.text(Pos2::new(body.min.x, cy + 27.0), Align2::LEFT_CENTER, l1, f.clone(), col.muted);
                let line2 = format!(
                    "成功 {} · 失败 {} · 尝试成功率 {:.1}%",
                    hmstat_fmt_count(ok),
                    hmstat_fmt_count(fail),
                    ar
                );
                let l2 = hmstat_ellipsis(&p, &line2, &f, body.width());
                p.text(Pos2::new(body.min.x, cy + 44.0), Align2::LEFT_CENTER, l2, f.clone(), col.muted);
                let bar_y = body.max.y - 36.0;
                let bar = Rect::from_min_max(Pos2::new(body.min.x, bar_y), Pos2::new(body.max.x, bar_y + 11.0));
                paint_seg_bar(&p, col, bar, &[(ok, ok_c), (fail, fail_c)], 5);
                let tx = bar.min.x + bar.width() * target_frac;
                p.vline(
                    tx,
                    egui::Rangef::new(bar.min.y - 4.0, bar.max.y + 4.0),
                    Stroke::new(1.5, pt::a(col.ink, 0.68)),
                );
                let foot = format!("达标线 {:.1}% · {}", target, level.label());
                let ft = hmstat_ellipsis(&p, &foot, &f, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 7.0), Align2::LEFT_CENTER, ft, f, col.muted);
            } else {
                let split = body.min.x + body.width() * 0.55;
                let f = pt::ui_font(lay.small_px);
                let cy = body.min.y + 34.0;
                paint_fit(
                    &p,
                    &pct_txt,
                    Pos2::new(body.min.x, cy),
                    Align2::LEFT_CENTER,
                    lc,
                    lay.value_px,
                    (split - body.min.x - 74.0).max(20.0),
                    true,
                    false,
                );
                paint_pill(
                    &p,
                    col,
                    split - 14.0,
                    cy,
                    level.label(),
                    lc,
                    lay.small_px,
                    72.0,
                );
                let l1 = format!("目标 {:.1}% · 完成 {} 次", target, hmstat_fmt_count(finished));
                let l1t = hmstat_ellipsis(&p, &l1, &f, (split - body.min.x - 14.0).max(0.0));
                p.text(Pos2::new(body.min.x, cy + 30.0), Align2::LEFT_CENTER, l1t, f.clone(), col.muted);
                let l2 = format!("尝试 {} 次 · 尝试成功率 {:.1}%", hmstat_fmt_count(att), ar);
                let l2t = hmstat_ellipsis(&p, &l2, &f, (split - body.min.x - 14.0).max(0.0));
                p.text(Pos2::new(body.min.x, cy + 48.0), Align2::LEFT_CENTER, l2t, f.clone(), col.muted);
                let rx0 = split + 12.0;
                let rx1 = body.max.x;
                let rw = (rx1 - rx0).max(0.0);
                p.vline(
                    split,
                    egui::Rangef::new(body.min.y + 4.0, body.max.y - 54.0),
                    Stroke::new(1.0, col.divider()),
                );
                let rows = [
                    ("成功", ok_c, hmstat_fmt_count(ok), hmstat_seg_frac(ok, finished)),
                    ("失败", fail_c, hmstat_fmt_count(fail), hmstat_seg_frac(fail, finished)),
                    ("尝试成功率", col.accent, hmstat_fmt_pct(ar), hmstat_ring_frac(ar)),
                ];
                for (i, (lab, c, val, frac)) in rows.iter().enumerate() {
                    let ry = body.min.y + 4.0 + i as f32 * 32.0;
                    paint_dot(&p, Pos2::new(rx0 + 3.0, ry + 7.0), 3.2, *c);
                    p.text(Pos2::new(rx0 + 11.0, ry + 7.0), Align2::LEFT_CENTER, *lab, f.clone(), col.muted);
                    let shown = hmstat_ellipsis(&p, val, &pt::bold_font(lay.small_px), (rw - 66.0).max(20.0));
                    p.text(Pos2::new(rx1, ry + 7.0), Align2::RIGHT_CENTER, shown, pt::bold_font(lay.small_px), col.ink);
                    let mini = Rect::from_min_max(Pos2::new(rx0 + 11.0, ry + 19.0), Pos2::new(rx1, ry + 22.0));
                    paint_track_bar(&p, col, mini, *frac, *c, 2);
                }
                let bar_y = body.max.y - 42.0;
                let bar = Rect::from_min_max(Pos2::new(body.min.x, bar_y), Pos2::new(body.max.x, bar_y + 12.0));
                paint_seg_bar(&p, col, bar, &[(ok, ok_c), (fail, fail_c)], 5);
                let tx = bar.min.x + bar.width() * target_frac;
                p.vline(
                    tx,
                    egui::Rangef::new(bar.min.y - 4.0, bar.max.y + 4.0),
                    Stroke::new(1.5, pt::a(col.ink, 0.68)),
                );
                let fy = body.max.y - 10.0;
                let left = format!("成功占比 {:.1}%", hmstat_seg_frac(ok, finished) * 100.0);
                let right = format!("失败占比 {:.1}%", hmstat_seg_frac(fail, finished) * 100.0);
                p.text(Pos2::new(body.min.x, fy), Align2::LEFT_CENTER, left, f.clone(), col.muted);
                let rt = hmstat_ellipsis(&p, &right, &f, body.width() * 0.45);
                p.text(Pos2::new(body.max.x, fy), Align2::RIGHT_CENTER, rt, f, col.muted);
            }
        }
    }
    resp.on_hover_text(hmstat_tip_success_rate(d))
}

// ============================================================================
// 模块 4：速率读数
// ============================================================================

pub fn hmstat_mod_rate_readout(ui: &mut Ui, col: &Colors, size: HmSize, key: &str, d: &HmStatsData) -> Response {
    let module = HmModule::RateReadout;
    let (rect, p, inner, resp) = full_card(ui, col, module, size, key);
    let narrow = hmstat_narrow(size, rect.width());
    let lay = hmstat_layout(size);
    let rate = hmstat_effective_rate_per_min(d.rate_per_min, d.rate_per_sec);
    let per_sec = if d.rate_per_sec.is_finite() && d.rate_per_sec > 0.0 {
        d.rate_per_sec
    } else {
        rate / 60.0
    };
    let peak = hmstat_rate_max(&d.rate_series, rate, d.peak_rate_per_min);
    let series = &d.rate_series;
    let accent = col.accent;
    let sub = if d.window_label.trim().is_empty() {
        "当前每分钟请求速率".to_string()
    } else {
        format!("{} · 当前速率", d.window_label.trim())
    };
    let badge_s = format!("峰值 {}", hmstat_fmt_rate(peak, "/min"));
    let body_top = paint_header(&p, col, inner, size, module.title(), &sub, Some((&badge_s, accent)));
    let body = body_of(inner, body_top);
    let val_txt = hmstat_fmt_rate(rate, "");
    match size {
        HmSize::S => {
            let sf = pt::ui_font(lay.small_px);
            let spark_w = if narrow { 0.0 } else { body.width() * 0.38 };
            let val_w = body.width() - if spark_w > 0.0 { spark_w + 8.0 } else { 0.0 };
            let vw = paint_value_unit(
                &p,
                &val_txt,
                "/min",
                body.min.x,
                body.min.y + 17.0,
                val_w.max(8.0),
                lay.value_px,
                accent,
                col.muted,
            );
            let _ = vw;
            if spark_w > 0.0 && body.height() > 22.0 {
                let sr = Rect::from_min_max(
                    Pos2::new(body.max.x - spark_w, body.min.y + 6.0),
                    Pos2::new(body.max.x, body.min.y + 24.0),
                );
                paint_spark(&p, sr, series, peak, accent, 1.6, None);
            }
            let foot = format!("每秒 {} · 峰值 {}", hmstat_fmt_rate(per_sec, "/s"), hmstat_fmt_rate(peak, "/min"));
            let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
            p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, ft, sf, col.muted);
        }
        HmSize::M => {
            let spark_h = if narrow { 18.0 } else { 26.0 };
            let spark = Rect::from_min_max(
                Pos2::new(body.min.x, body.max.y - spark_h - 16.0),
                Pos2::new(body.max.x, body.max.y - 16.0),
            );
            let paint_spark_h = spark.height().max(0.0);
            if spark.width() > 4.0 && paint_spark_h > 2.0 {
                paint_spark(&p, spark, series, peak, accent, 2.0, Some(col));
                let pts = hmstat_line_points(spark, series, peak);
                if let Some(last) = pts.last() {
                    p.circle_filled(*last, 3.2, col.surface);
                    p.circle_filled(*last, 2.2, accent);
                }
            }
            paint_value_unit(
                &p,
                &val_txt,
                "/min",
                body.min.x,
                body.min.y + 18.0,
                body.width(),
                lay.value_px,
                accent,
                col.muted,
            );
            let sf = pt::ui_font(lay.small_px);
            let left = format!("每秒 {}", hmstat_fmt_rate(per_sec, "/s"));
            let right = format!("峰值 {}", hmstat_fmt_rate(peak, "/min"));
            if narrow {
                let line = format!("{left} · {right}");
                let lt = hmstat_ellipsis(&p, &line, &sf, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, lt, sf, col.muted);
            } else {
                p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, left, sf.clone(), col.muted);
                paint_fit(
                    &p,
                    &right,
                    Pos2::new(body.max.x, body.max.y - 6.0),
                    Align2::RIGHT_CENTER,
                    col.muted,
                    lay.small_px,
                    body.width() * 0.5,
                    false,
                    false,
                );
            }
        }
        HmSize::L => {
            let split = if narrow { body.min.x + body.width() * 0.5 } else { body.min.x + body.width() * 0.44 };
            let sf = pt::ui_font(lay.small_px);
            let vw = paint_value_unit(
                &p,
                &val_txt,
                "/min",
                body.min.x,
                body.min.y + 30.0,
                (split - body.min.x - 14.0).max(8.0),
                lay.value_px,
                accent,
                col.muted,
            );
            let _ = vw;
            if !narrow {
                let t1 = format!("每秒 {}", hmstat_fmt_rate(per_sec, "/s"));
                let t2 = format!("峰值 {}", hmstat_fmt_rate(peak, "/min"));
                p.text(Pos2::new(body.min.x, body.min.y + 64.0), Align2::LEFT_CENTER, t1, sf.clone(), col.muted);
                let t2s = hmstat_ellipsis(&p, &t2, &sf, (split - body.min.x - 14.0).max(0.0));
                p.text(Pos2::new(body.min.x, body.min.y + 80.0), Align2::LEFT_CENTER, t2s, sf.clone(), col.muted);
            }
            p.vline(
                split,
                egui::Rangef::new(body.min.y + 4.0, body.max.y - 22.0),
                Stroke::new(1.0, col.divider()),
            );
            let plot = Rect::from_min_max(
                Pos2::new(split + 12.0, body.min.y + 8.0),
                Pos2::new(body.max.x, body.max.y - 30.0),
            );
            if plot.width() > 8.0 && plot.height() > 8.0 {
                paint_spark(&p, plot, series, peak, accent, 2.2, Some(col));
                let pts = hmstat_line_points(plot, series, peak);
                if let Some(last) = pts.last() {
                    p.circle_filled(*last, 3.6, col.surface);
                    p.circle_filled(*last, 2.5, accent);
                }
                let margin_plot = plot;
                let axis_color = col.muted;
                let tf = pt::mono_font((lay.small_px - 1.0).max(8.0));
                p.text(
                    Pos2::new(margin_plot.min.x, margin_plot.min.y - 1.0),
                    Align2::LEFT_TOP,
                    hmstat_axis_label(peak, peak),
                    pt::mono_font((lay.small_px - 1.2).max(8.0)),
                    axis_color,
                );
                let _ = tf;
                p.text(
                    Pos2::new(margin_plot.min.x, margin_plot.max.y + 12.0),
                    Align2::LEFT_CENTER,
                    format!("{} 个样本", series.len()),
                    sf.clone(),
                    col.muted,
                );
            }
            let foot = if narrow {
                format!("每秒 {} · 峰值 {}", hmstat_fmt_rate(per_sec, "/s"), hmstat_fmt_rate(peak, "/min"))
            } else {
                format!("峰值 {} · 每秒 {}", hmstat_fmt_rate(peak, "/min"), hmstat_fmt_rate(per_sec, "/s"))
            };
            let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
            p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, ft, sf, col.muted);
        }
        HmSize::XL => {
            if narrow {
                paint_value_unit(
                    &p,
                    &val_txt,
                    "/min",
                    body.min.x,
                    body.min.y + 28.0,
                    body.width(),
                    lay.value_px,
                    accent,
                    col.muted,
                );
                let f = pt::ui_font(lay.small_px);
                let line = format!(
                    "每秒 {} · 峰值 {} · {} 个样本",
                    hmstat_fmt_rate(per_sec, "/s"),
                    hmstat_fmt_rate(peak, "/min"),
                    series.len()
                );
                let lt = hmstat_ellipsis(&p, &line, &f, body.width());
                p.text(Pos2::new(body.min.x, body.min.y + 56.0), Align2::LEFT_CENTER, lt, f.clone(), col.muted);
                let plot = Rect::from_min_max(
                    Pos2::new(body.min.x, body.min.y + 74.0),
                    Pos2::new(body.max.x, body.max.y - 8.0),
                );
                if plot.width() > 8.0 && plot.height() > 8.0 {
                    paint_spark(&p, plot, series, peak, accent, 2.2, Some(col));
                    let pts = hmstat_line_points(plot, series, peak);
                    if let Some(last) = pts.last() {
                        p.circle_filled(*last, 3.6, col.surface);
                        p.circle_filled(*last, 2.5, accent);
                    }
                }
            } else {
                let split = body.min.x + body.width() * 0.52;
                paint_value_unit(
                    &p,
                    &val_txt,
                    "/min",
                    body.min.x,
                    body.min.y + 34.0,
                    (split - body.min.x - 20.0).max(8.0),
                    lay.value_px,
                    accent,
                    col.muted,
                );
                let f = pt::ui_font(lay.small_px);
                let pill_w = 88.0f32.min((body.width() * 0.25).max(0.0));
                let _ = paint_pill(
                    &p,
                    col,
                    split - 18.0,
                    body.min.y + 20.0,
                    &format!("峰值 {}", hmstat_fmt_rate(peak, "")),
                    accent,
                    lay.small_px,
                    pill_w,
                );
                let l1 = format!("每秒 {} · 峰值 {}", hmstat_fmt_rate(per_sec, "/s"), hmstat_fmt_rate(peak, "/min"));
                let l1t = hmstat_ellipsis(&p, &l1, &f, (split - body.min.x - 20.0).max(0.0));
                p.text(Pos2::new(body.min.x, body.min.y + 72.0), Align2::LEFT_CENTER, l1t, f.clone(), col.muted);
                let gap = 8.0;
                let tw = ((body.max.x - split - gap) / 2.0).max(8.0);
                let th = ((body.height() - 30.0 - gap) / 2.0).max(8.0);
                let tiles = [
                    ("每秒", hmstat_fmt_rate(per_sec, "/s"), col.info()),
                    ("峰值", hmstat_fmt_rate(peak, "/min"), accent),
                    ("样本", format!("{}", series.len()), col.muted),
                    (
                        "均值",
                        hmstat_fmt_rate(
                            if series.is_empty() {
                                0.0
                            } else {
                                series.iter().map(|v| hmstat_pos(*v)).sum::<f64>() / series.len() as f64
                            },
                            "/min",
                        ),
                        col.ok(),
                    ),
                ];
                for (i, (lab, val, c)) in tiles.iter().enumerate() {
                    let tr = Rect::from_min_size(
                        Pos2::new(split + (i % 2) as f32 * (tw + gap), body.min.y + (i / 2) as f32 * (th + gap)),
                        Vec2::new(tw, th),
                    );
                    p.rect_filled(tr, CornerRadius::same(9), pt::mix(col.surface, col.elevated, 0.55));
                    p.rect(
                        tr,
                        CornerRadius::same(9),
                        Color32::TRANSPARENT,
                        Stroke::new(1.0, col.divider()),
                        StrokeKind::Inside,
                    );
                    let tf = pt::ui_font((lay.small_px - 0.8).max(8.0));
                    p.text(Pos2::new(tr.min.x + 10.0, tr.min.y + 17.0), Align2::LEFT_CENTER, *lab, tf, col.muted);
                    paint_fit(
                        &p,
                        val,
                        Pos2::new(tr.min.x + 10.0, tr.min.y + 40.0),
                        Align2::LEFT_CENTER,
                        *c,
                        lay.value_px * 0.45,
                        (tr.width() - 20.0).max(8.0),
                        true,
                        false,
                    );
                }
                let plot = Rect::from_min_max(
                    Pos2::new(body.min.x, body.max.y - 84.0),
                    Pos2::new(body.min.x + body.width() * 0.5 - 12.0, body.max.y - 4.0),
                );
                if plot.width() > 8.0 && plot.height() > 8.0 {
                    paint_spark(&p, plot, series, peak, accent, 2.4, Some(col));
                    let pts = hmstat_line_points(plot, series, peak);
                    if let Some(last) = pts.last() {
                        p.circle_filled(*last, 3.8, col.surface);
                        p.circle_filled(*last, 2.6, accent);
                    }
                }
            }
        }
    }
    resp.on_hover_text(hmstat_tip_rate_readout(d))
}

// ============================================================================
// 模块 5：总速率
// ============================================================================

pub fn hmstat_mod_total_rate(ui: &mut Ui, col: &Colors, size: HmSize, key: &str, d: &HmStatsData) -> Response {
    let module = HmModule::TotalRate;
    let (rect, p, inner, resp) = full_card(ui, col, module, size, key);
    let narrow = hmstat_narrow(size, rect.width());
    let lay = hmstat_layout(size);
    let (total, ok_r, fail_r) = hmstat_total_rate_parts(
        d.total_rate_per_min,
        d.ok_rate_per_min,
        d.fail_rate_per_min,
        d.ok,
        d.fail,
    );
    let pend_r = (total - ok_r - fail_r).max(0.0);
    let ok_pct = hmstat_ratio_pct(ok_r, total);
    let fail_pct = hmstat_ratio_pct(fail_r, total);
    let pend_pct = hmstat_ratio_pct(pend_r, total);
    let ok_c = col.ok();
    let fail_c = col.bad();
    let pend_c = col.warn();
    let accent = col.accent;
    let segs = [(ok_r, ok_c), (fail_r, fail_c), (pend_r, pend_c)];
    let total_txt = hmstat_fmt_rate(total, "");
    let sub = if d.window_label.trim().is_empty() {
        "成功 / 失败 / 其他拆分".to_string()
    } else {
        format!("{} · 成功 / 失败 / 其他", d.window_label.trim())
    };
    let badge_s = format!("成功 {:.0}%", ok_pct);
    let body_top = paint_header(&p, col, inner, size, module.title(), &sub, Some((&badge_s, ok_c)));
    let body = body_of(inner, body_top);
    match size {
        HmSize::S => {
            let sf = pt::ui_font(lay.small_px);
            paint_value_unit(&p, &total_txt, "/min", body.min.x, body.min.y + 17.0, body.width(), lay.value_px, accent, col.muted);
            let bar = Rect::from_min_max(Pos2::new(body.min.x, body.max.y - 20.0), Pos2::new(body.max.x, body.max.y - 14.0));
            paint_seg_bar(&p, col, bar, &segs, 3);
            let foot = if narrow {
                format!("成 {:.0}% · 败 {:.0}%", ok_pct, fail_pct)
            } else {
                format!(
                    "成功 {} {:.0}% · 失败 {} {:.0}%",
                    hmstat_fmt_rate(ok_r, "/min"),
                    ok_pct,
                    hmstat_fmt_rate(fail_r, "/min"),
                    fail_pct
                )
            };
            let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
            p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, ft, sf, col.muted);
        }
        HmSize::M => {
            let sf = pt::ui_font(lay.small_px);
            paint_value_unit(&p, &total_txt, "/min", body.min.x, body.min.y + 20.0, body.width() * 0.62, lay.value_px, accent, col.muted);
            if !narrow {
                let rt = format!("{} 项拆分", 3);
                let ft = hmstat_ellipsis(&p, &rt, &sf, body.width() * 0.3);
                p.text(Pos2::new(body.max.x, body.min.y + 20.0), Align2::RIGHT_CENTER, ft, sf.clone(), col.muted);
            }
            let bar = Rect::from_min_max(Pos2::new(body.min.x, body.min.y + 44.0), Pos2::new(body.max.x, body.min.y + 52.0));
            paint_seg_bar(&p, col, bar, &segs, 4);
            let ly = body.min.y + 68.0;
            if narrow {
                let line = format!("成功 {:.0}% · 失败 {:.0}%", ok_pct, fail_pct);
                let lt = hmstat_ellipsis(&p, &line, &sf, body.width());
                p.text(Pos2::new(body.min.x, ly), Align2::LEFT_CENTER, lt, sf, col.muted);
            } else {
                let cols = [("成功", ok_c, ok_r, ok_pct), ("失败", fail_c, fail_r, fail_pct), ("其他", pend_c, pend_r, pend_pct)];
                let cw = body.width() / 3.0;
                for (i, (lab, c, r, pct)) in cols.iter().enumerate() {
                    let x0 = body.min.x + i as f32 * cw;
                    paint_dot(&p, Pos2::new(x0 + 3.0, ly), 3.0, *c);
                    p.text(Pos2::new(x0 + 10.0, ly), Align2::LEFT_CENTER, *lab, sf.clone(), col.muted);
                    let vtxt = format!("{} · {:.0}%", hmstat_fmt_rate(*r, "/min"), pct);
                    let shown = hmstat_ellipsis(&p, &vtxt, &pt::bold_font(lay.small_px), (cw - 42.0).max(0.0));
                    p.text(Pos2::new(x0 + 10.0, ly + 17.0), Align2::LEFT_CENTER, shown, pt::bold_font(lay.small_px), col.ink);
                }
            }
        }
        HmSize::L => {
            let sf = pt::ui_font(lay.small_px);
            let bar_y = body.max.y - 44.0;
            let split = if narrow { body.min.x + body.width() * 0.5 } else { body.min.x + body.width() * 0.5 };
            paint_value_unit(&p, &total_txt, "/min", body.min.x, body.min.y + 30.0, (split - body.min.x - 12.0).max(8.0), lay.value_px, accent, col.muted);
            let l1 = format!("成功 {} · {:.1}%", hmstat_fmt_rate(ok_r, "/min"), ok_pct);
            let l2 = format!("失败 {} · {:.1}%", hmstat_fmt_rate(fail_r, "/min"), fail_pct);
            let l1t = hmstat_ellipsis(&p, &l1, &sf, (split - body.min.x - 12.0).max(0.0));
            p.text(Pos2::new(body.min.x, body.min.y + 64.0), Align2::LEFT_CENTER, l1t, sf.clone(), col.muted);
            let l2t = hmstat_ellipsis(&p, &l2, &sf, (split - body.min.x - 12.0).max(0.0));
            p.text(Pos2::new(body.min.x, body.min.y + 80.0), Align2::LEFT_CENTER, l2t, sf.clone(), col.muted);
            p.vline(split, egui::Rangef::new(body.min.y + 4.0, bar_y - 10.0), Stroke::new(1.0, col.divider()));
            let rx0 = split + 12.0;
            let rx1 = body.max.x;
            let rows = [("成功速率", ok_c, ok_r, ok_pct), ("失败速率", fail_c, fail_r, fail_pct), ("其他速率", pend_c, pend_r, pend_pct)];
            let _ = narrow;
            for (i, (lab, c, r, pct)) in rows.iter().enumerate() {
                let ry = body.min.y + 14.0 + i as f32 * 28.0;
                paint_dot(&p, Pos2::new(rx0 + 3.0, ry), 3.2, *c);
                p.text(Pos2::new(rx0 + 11.0, ry), Align2::LEFT_CENTER, *lab, sf.clone(), col.muted);
                let vtxt = format!("{} · {:.1}%", hmstat_fmt_rate(*r, "/min"), pct);
                let shown = hmstat_ellipsis(&p, &vtxt, &pt::bold_font(lay.small_px), (rx1 - rx0 - 78.0).max(16.0));
                p.text(Pos2::new(rx1, ry), Align2::RIGHT_CENTER, shown, pt::bold_font(lay.small_px), col.ink);
            }
            let bar = Rect::from_min_max(Pos2::new(body.min.x, bar_y), Pos2::new(body.max.x, bar_y + 11.0));
            paint_seg_bar(&p, col, bar, &segs, 5);
            let foot = format!("总速率 {} · 其他 {} ({:.1}%)", hmstat_fmt_rate(total, "/min"), hmstat_fmt_rate(pend_r, "/min"), pend_pct);
            let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
            p.text(Pos2::new(body.min.x, body.max.y - 7.0), Align2::LEFT_CENTER, ft, sf, col.muted);
        }
        HmSize::XL => {
            if narrow {
                let sf = pt::ui_font(lay.small_px);
                paint_value_unit(&p, &total_txt, "/min", body.min.x, body.min.y + 28.0, body.width(), lay.value_px, accent, col.muted);
                let line = format!(
                    "成功 {} {:.0}% · 失败 {} {:.0}%",
                    hmstat_fmt_rate(ok_r, "/min"),
                    ok_pct,
                    hmstat_fmt_rate(fail_r, "/min"),
                    fail_pct
                );
                let lt = hmstat_ellipsis(&p, &line, &sf, body.width());
                p.text(Pos2::new(body.min.x, body.min.y + 58.0), Align2::LEFT_CENTER, lt, sf.clone(), col.muted);
                let bar = Rect::from_min_max(Pos2::new(body.min.x, body.max.y - 28.0), Pos2::new(body.max.x, body.max.y - 18.0));
                paint_seg_bar(&p, col, bar, &segs, 5);
                let f2 = format!("其他 {} · {:.1}%", hmstat_fmt_rate(pend_r, "/min"), pend_pct);
                let l2t = hmstat_ellipsis(&p, &f2, &sf, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 7.0), Align2::LEFT_CENTER, l2t, sf, col.muted);
            } else {
                let sf = pt::ui_font(lay.small_px);
                paint_value_unit(&p, &total_txt, "/min", body.min.x, body.min.y + 34.0, body.width() * 0.42, lay.value_px, accent, col.muted);
                let gap = 8.0;
                let tiles_x = body.min.x + body.width() * 0.46;
                let avail = (body.max.x - tiles_x).max(8.0);
                let tw = ((avail - gap * 2.0) / 3.0).max(8.0);
                let th = 64.0f32.min(body.height() * 0.42);
                let tiles = [("成功速率", ok_r, ok_pct, ok_c), ("失败速率", fail_r, fail_pct, fail_c), ("其他速率", pend_r, pend_pct, pend_c)];
                for (i, (lab, r, pct, c)) in tiles.iter().enumerate() {
                    let tr = Rect::from_min_size(Pos2::new(tiles_x + i as f32 * (tw + gap), body.min.y + 2.0), Vec2::new(tw, th));
                    p.rect_filled(tr, CornerRadius::same(9), pt::mix(col.surface, col.elevated, 0.55));
                    p.rect(tr, CornerRadius::same(9), Color32::TRANSPARENT, Stroke::new(1.0, col.divider()), StrokeKind::Inside);
                    paint_dot(&p, Pos2::new(tr.min.x + 13.0, tr.min.y + 17.0), 3.2, *c);
                    p.text(Pos2::new(tr.min.x + 21.0, tr.min.y + 17.0), Align2::LEFT_CENTER, *lab, sf.clone(), col.muted);
                    let vtxt = format!("{}", hmstat_fmt_rate(*r, "/min"));
                    paint_fit(&p, &vtxt, Pos2::new(tr.min.x + 11.0, tr.min.y + 38.0), Align2::LEFT_CENTER, *c, lay.value_px * 0.44, (tr.width() - 22.0).max(8.0), true, false);
                    let ptxt = format!("{:.1}%", pct);
                    p.text(Pos2::new(tr.min.x + 11.0, tr.min.y + th - 11.0), Align2::LEFT_CENTER, ptxt, pt::bold_font((lay.small_px - 0.8).max(8.0)), col.muted);
                }
                let bar = Rect::from_min_max(Pos2::new(body.min.x, body.max.y - 46.0), Pos2::new(body.max.x, body.max.y - 32.0));
                paint_seg_bar(&p, col, bar, &segs, 6);
                let foot = format!(
                    "总计 {} · 成功 {} · 失败 {} · 其他 {}",
                    hmstat_fmt_rate(total, "/min"),
                    hmstat_fmt_rate(ok_r, "/min"),
                    hmstat_fmt_rate(fail_r, "/min"),
                    hmstat_fmt_rate(pend_r, "/min")
                );
                let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 10.0), Align2::LEFT_CENTER, ft, sf, col.muted);
                let _ = paint_legend_item(&p, col, body.min.x, body.max.y - 24.0, ok_c, "成功", lay.small_px);
            }
        }
    }
    resp.on_hover_text(hmstat_tip_total_rate(d))
}

// ============================================================================
// 模块 6：均耗时 / TTFT
// ============================================================================

pub fn hmstat_mod_latency(ui: &mut Ui, col: &Colors, size: HmSize, key: &str, d: &HmStatsData) -> Response {
    let module = HmModule::Latency;
    let (rect, p, inner, resp) = full_card(ui, col, module, size, key);
    let narrow = hmstat_narrow(size, rect.width());
    let lay = hmstat_layout(size);
    let avg = hmstat_pos(d.avg_ms);
    let ttft = hmstat_pos(d.ttft_ms);
    let p50 = hmstat_pos(d.p50_ms);
    let p95 = hmstat_pos(d.p95_ms);
    let mx = hmstat_latency_max(avg, ttft, p50, p95);
    let ratio = hmstat_ratio_pct(ttft, avg);
    let accent = col.accent;
    let info = col.info();
    let avg_c = accent;
    let ttft_c = info;
    let p50_c = col.ok();
    let p95_c = col.warn();
    let avg_txt = hmstat_fmt_ms(avg);
    let ttft_txt = hmstat_fmt_ms(ttft);
    let sub = if d.window_label.trim().is_empty() {
        "均耗时与首字延迟".to_string()
    } else {
        format!("{} · 均耗时 / TTFT", d.window_label.trim())
    };
    let badge_s = format!("TTFT {:.0}%", ratio);
    let body_top = paint_header(&p, col, inner, size, module.title(), &sub, Some((&badge_s, ttft_c)));
    let body = body_of(inner, body_top);
    match size {
        HmSize::S => {
            let sf = pt::ui_font(lay.small_px);
            let half = body.width() * 0.5;
            let vw = paint_fit(&p, &avg_txt, Pos2::new(body.min.x, body.min.y + 18.0), Align2::LEFT_CENTER, avg_c, lay.value_px, (half - 6.0).max(8.0), true, false);
            paint_fit(&p, &ttft_txt, Pos2::new(body.max.x, body.min.y + 18.0), Align2::RIGHT_CENTER, ttft_c, lay.value_px, (half - 6.0).max(8.0), true, false);
            p.text(Pos2::new(body.min.x, body.max.y - 7.0), Align2::LEFT_CENTER, "均耗时", sf.clone(), col.muted);
            if !narrow {
                let rt = format!("TTFT · 首字占比 {:.0}%", ratio);
                let rts = hmstat_ellipsis(&p, &rt, &sf, (half - 4.0).max(0.0));
                p.text(Pos2::new(body.max.x, body.max.y - 7.0), Align2::RIGHT_CENTER, rts, sf, col.muted);
            } else {
                p.text(Pos2::new(body.max.x, body.max.y - 7.0), Align2::RIGHT_CENTER, "TTFT", sf, col.muted);
            }
            let _ = vw;
        }
        HmSize::M => {
            let sf = pt::ui_font(lay.small_px);
            let half = body.width() * 0.5;
            let v1 = paint_fit(&p, &avg_txt, Pos2::new(body.min.x, body.min.y + 20.0), Align2::LEFT_CENTER, avg_c, lay.value_px, (half - 8.0).max(8.0), true, false);
            paint_fit(&p, &ttft_txt, Pos2::new(body.max.x, body.min.y + 20.0), Align2::RIGHT_CENTER, ttft_c, lay.value_px, (half - 8.0).max(8.0), true, false);
            let _ = v1;
            p.text(Pos2::new(body.min.x, body.min.y + 4.0), Align2::LEFT_CENTER, "均耗时", sf.clone(), col.muted);
            p.text(Pos2::new(body.max.x, body.min.y + 4.0), Align2::RIGHT_CENTER, "TTFT", sf.clone(), col.muted);
            let bar_y = body.min.y + 48.0;
            let bar = Rect::from_min_max(Pos2::new(body.min.x, bar_y), Pos2::new(body.max.x, bar_y + 7.0));
            paint_track_bar(&p, col, bar, hmstat_seg_frac(ttft, avg.max(ttft)), ttft_c, 3);
            let foot = if narrow {
                format!("P50 {} · P95 {}", hmstat_fmt_ms(p50), hmstat_fmt_ms(p95))
            } else {
                format!("P50 {} · P95 {} · 首字 / 均耗 {:.1}%", hmstat_fmt_ms(p50), hmstat_fmt_ms(p95), ratio)
            };
            let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
            p.text(Pos2::new(body.min.x, body.max.y - 7.0), Align2::LEFT_CENTER, ft, sf, col.muted);
        }
        HmSize::L => {
            let sf = pt::ui_font(lay.small_px);
            let bar_y = body.max.y - 36.0;
            let half = body.width() * 0.5;
            p.text(Pos2::new(body.min.x, body.min.y + 6.0), Align2::LEFT_CENTER, "均耗时", sf.clone(), col.muted);
            paint_fit(&p, &avg_txt, Pos2::new(body.min.x, body.min.y + 30.0), Align2::LEFT_CENTER, avg_c, lay.value_px, (half - 12.0).max(8.0), true, false);
            p.text(Pos2::new(body.max.x, body.min.y + 6.0), Align2::RIGHT_CENTER, "TTFT · 首字", sf.clone(), col.muted);
            paint_fit(&p, &ttft_txt, Pos2::new(body.max.x, body.min.y + 30.0), Align2::RIGHT_CENTER, ttft_c, lay.value_px, (half - 12.0).max(8.0), true, false);
            let gap = 6.0;
            let tw = ((body.width() - gap * 2.0) / 3.0).max(8.0);
            let tiles = [("P50", hmstat_fmt_ms(p50), p50_c), ("P95", hmstat_fmt_ms(p95), p95_c), ("首字占比", format!("{:.1}%", ratio), ttft_c)];
            if !narrow {
                for (i, (lab, val, c)) in tiles.iter().enumerate() {
                    let tr = Rect::from_min_size(Pos2::new(body.min.x + i as f32 * (tw + gap), body.min.y + 54.0), Vec2::new(tw, 34.0));
                    p.rect_filled(tr, CornerRadius::same(7), pt::mix(col.surface, col.elevated, 0.5));
                    paint_dot(&p, Pos2::new(tr.min.x + 10.0, tr.center().y), 2.8, *c);
                    p.text(Pos2::new(tr.min.x + 18.0, tr.center().y), Align2::LEFT_CENTER, *lab, pt::ui_font((lay.small_px - 0.8).max(8.0)), col.muted);
                    let shown = hmstat_ellipsis(&p, val, &pt::bold_font(lay.small_px), (tr.width() - 66.0).max(12.0));
                    p.text(Pos2::new(tr.max.x - 9.0, tr.center().y), Align2::RIGHT_CENTER, shown, pt::bold_font(lay.small_px), *c);
                }
            } else {
                let line = format!("P50 {} · P95 {} · 首字 {:.0}%", hmstat_fmt_ms(p50), hmstat_fmt_ms(p95), ratio);
                let lt = hmstat_ellipsis(&p, &line, &sf, body.width());
                p.text(Pos2::new(body.min.x, body.min.y + 64.0), Align2::LEFT_CENTER, lt, sf.clone(), col.muted);
            }
            let bar = Rect::from_min_max(Pos2::new(body.min.x, bar_y), Pos2::new(body.max.x, bar_y + 9.0));
            paint_track_bar(&p, col, bar, hmstat_seg_frac(ttft, avg.max(ttft)), ttft_c, 4);
            let t1 = format!("TTFT 占均耗 {:.1}%", ratio);
            p.text(Pos2::new(body.min.x, body.max.y - 7.0), Align2::LEFT_CENTER, t1, sf.clone(), col.muted);
            if !narrow {
                let t2 = format!("P50 {} · P95 {}", hmstat_fmt_ms(p50), hmstat_fmt_ms(p95));
                let t2s = hmstat_ellipsis(&p, &t2, &sf, body.width() * 0.48);
                p.text(Pos2::new(body.max.x, body.max.y - 7.0), Align2::RIGHT_CENTER, t2s, sf, col.muted);
            }
        }
        HmSize::XL => {
            if narrow {
                let sf = pt::ui_font(lay.small_px);
                let half = body.width() * 0.5;
                p.text(Pos2::new(body.min.x, body.min.y + 7.0), Align2::LEFT_CENTER, "均耗时", sf.clone(), col.muted);
                paint_fit(&p, &avg_txt, Pos2::new(body.min.x, body.min.y + 32.0), Align2::LEFT_CENTER, avg_c, lay.value_px * 0.8, (half - 8.0).max(8.0), true, false);
                p.text(Pos2::new(body.max.x, body.min.y + 7.0), Align2::RIGHT_CENTER, "TTFT", sf.clone(), col.muted);
                paint_fit(&p, &ttft_txt, Pos2::new(body.max.x, body.min.y + 32.0), Align2::RIGHT_CENTER, ttft_c, lay.value_px * 0.8, (half - 8.0).max(8.0), true, false);
                let line = format!("P50 {} · P95 {} · 首字占比 {:.1}%", hmstat_fmt_ms(p50), hmstat_fmt_ms(p95), ratio);
                let lt = hmstat_ellipsis(&p, &line, &sf, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 8.0), Align2::LEFT_CENTER, lt, sf, col.muted);
            } else {
                let sf = pt::ui_font(lay.small_px);
                let gap = 8.0;
                let tw = ((body.width() - gap * 3.0) / 4.0).max(8.0);
                let tiles = [
                    ("均耗时", hmstat_fmt_ms(avg), avg_c, avg),
                    ("TTFT 首字", hmstat_fmt_ms(ttft), ttft_c, ttft),
                    ("P50 中位", hmstat_fmt_ms(p50), p50_c, p50),
                    ("P95 尾部", hmstat_fmt_ms(p95), p95_c, p95),
                ];
                for (i, (lab, val, c, raw)) in tiles.iter().enumerate() {
                    let tr = Rect::from_min_size(Pos2::new(body.min.x + i as f32 * (tw + gap), body.min.y), Vec2::new(tw, 72.0));
                    p.rect_filled(tr, CornerRadius::same(9), pt::mix(col.surface, col.elevated, 0.55));
                    p.rect(tr, CornerRadius::same(9), Color32::TRANSPARENT, Stroke::new(1.0, col.divider()), StrokeKind::Inside);
                    paint_dot(&p, Pos2::new(tr.min.x + 13.0, tr.min.y + 16.0), 3.0, *c);
                    p.text(Pos2::new(tr.min.x + 21.0, tr.min.y + 16.0), Align2::LEFT_CENTER, *lab, sf.clone(), col.muted);
                    paint_fit(&p, val, Pos2::new(tr.min.x + 11.0, tr.min.y + 38.0), Align2::LEFT_CENTER, *c, lay.value_px * 0.62, (tr.width() - 22.0).max(8.0), true, false);
                    let mini = Rect::from_min_max(Pos2::new(tr.min.x + 11.0, tr.max.y - 12.0), Pos2::new(tr.max.x - 11.0, tr.max.y - 7.0));
                    paint_track_bar(&p, col, mini, hmstat_seg_frac(*raw, mx), *c, 3);
                }
                let cmp_y = body.min.y + 94.0;
                let rows = [("均耗时", avg, avg_c), ("TTFT", ttft, ttft_c), ("P50", p50, p50_c), ("P95", p95, p95_c)];
                let label_w = 72.0f32.min(body.width() * 0.2);
                let bar_h = 11.0;
                let avail_rows = ((body.max.y - cmp_y) / 4.0).max(12.0);
                let step = avail_rows.min(24.0);
                for (i, (lab, val, c)) in rows.iter().enumerate() {
                    let cy = cmp_y + step * i as f32 + step * 0.5;
                    p.text(Pos2::new(body.min.x, cy), Align2::LEFT_CENTER, *lab, sf.clone(), col.muted);
                    let track = Rect::from_min_max(Pos2::new(body.min.x + label_w, cy - bar_h * 0.5), Pos2::new(body.max.x - 74.0, cy + bar_h * 0.5));
                    paint_track_bar(&p, col, track, hmstat_seg_frac(*val, mx), *c, 4);
                    let vt = hmstat_fmt_ms(*val);
                    p.text(Pos2::new(body.max.x, cy), Align2::RIGHT_CENTER, vt, pt::bold_font((lay.small_px - 0.2).max(8.0)), col.ink);
                }
                if body.max.y - cmp_y > 86.0 {
                    let foot = format!("TTFT / 均耗时 {:.1}% · P95 / 均耗时 {:.1}%", ratio, hmstat_ratio_pct(p95, avg));
                    let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
                    p.text(Pos2::new(body.min.x, body.max.y - 5.0), Align2::LEFT_CENTER, ft, sf, col.muted);
                }
            }
        }
    }
    resp.on_hover_text(hmstat_tip_latency(d))
}

// ============================================================================
// 模块 7：请求趋势折线
// ============================================================================

pub fn hmstat_mod_trend_line(ui: &mut Ui, col: &Colors, size: HmSize, key: &str, d: &HmStatsData) -> Response {
    let module = HmModule::TrendLine;
    let (rect, p, inner, resp) = full_card(ui, col, module, size, key);
    let narrow = hmstat_narrow(size, rect.width());
    let lay = hmstat_layout(size);
    let buckets = &d.buckets;
    let att_vals: Vec<f64> = buckets.iter().map(hmstat_bucket_attempts).collect();
    let ok_vals: Vec<f64> = buckets.iter().map(hmstat_bucket_ok).collect();
    let max_raw = hmstat_trend_max(buckets);
    let (axis_max, ticks) = hmstat_nice_axis(if max_raw > 0.0 { max_raw } else { 1.0 });
    let accent = col.accent;
    let ok_c = col.ok();
    let att_c = col.info();
    let sf = pt::ui_font(lay.small_px);
    let sub = if d.window_label.trim().is_empty() {
        format!("{} 个时间桶 · 尝试与成功", buckets.len())
    } else {
        format!("{} · {} 个时间桶", d.window_label.trim(), buckets.len())
    };
    let badge_s = format!("峰值 {}", hmstat_fmt_count(max_raw));
    let body_top = paint_header(&p, col, inner, size, module.title(), &sub, Some((&badge_s, accent)));
    let body = body_of(inner, body_top);
    let mut hover_plot: Option<(Rect, bool)> = None;
    let mut hover_idx: Option<usize> = None;
    if buckets.is_empty() {
        paint_empty(&p, col, body, "暂无趋势数据", size);
        return resp.on_hover_text(hmstat_tip_trend(d));
    }
    match size {
        HmSize::S => {
            let foot_y = body.max.y - 6.0;
            let plot = Rect::from_min_max(Pos2::new(body.min.x, body.min.y + 2.0), Pos2::new(body.max.x, (foot_y - 8.0).max(body.min.y + 8.0)));
            paint_spark(&p, plot, &att_vals, max_raw.max(1.0), accent, 1.7, None);
            if let Some(last) = hmstat_line_points(plot, &att_vals, max_raw.max(1.0)).last() {
                p.circle_filled(*last, 2.8, col.surface);
                p.circle_filled(*last, 1.9, accent);
            }
            let foot = if narrow {
                format!("共 {} 桶", buckets.len())
            } else {
                format!("最新 {} · 共 {} 桶", hmstat_fmt_count(att_vals.last().copied().unwrap_or(0.0)), buckets.len())
            };
            let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
            p.text(Pos2::new(body.min.x, foot_y), Align2::LEFT_CENTER, ft, sf.clone(), col.muted);
            hover_plot = Some((plot, true));
        }
        HmSize::M => {
            let plot = Rect::from_min_max(Pos2::new(body.min.x, body.min.y + 14.0), Pos2::new(body.max.x, body.max.y - 24.0));
            if plot.width() > 8.0 && plot.height() > 8.0 {
                paint_spark(&p, plot, &att_vals, axis_max, accent, 2.0, Some(col));
                let ok_pts = hmstat_line_points(plot, &ok_vals, axis_max);
                if ok_pts.len() >= 2 {
                    p.add(egui::Shape::line(ok_pts.clone(), Stroke::new(1.4, pt::a(ok_c, 0.85))));
                }
                if let Some(last) = hmstat_line_points(plot, &att_vals, axis_max).last() {
                    p.circle_filled(*last, 3.4, col.surface);
                    p.circle_filled(*last, 2.3, accent);
                }
                let tf = pt::mono_font((lay.small_px - 1.2).max(8.0));
                p.text(Pos2::new(body.min.x, body.min.y + 1.0), Align2::LEFT_TOP, format!("上限 {}", hmstat_axis_label(axis_max, axis_max)), tf.clone(), col.muted);
                if !narrow {
                    let mut lx = body.min.x;
                    lx = paint_legend_item(&p, col, lx, body.min.y + 3.0, accent, "尝试", (lay.small_px - 0.8).max(8.0)) + 8.0;
                    let _ = paint_legend_item(&p, col, lx, body.min.y + 3.0, ok_c, "成功", (lay.small_px - 0.8).max(8.0));
                }
                let lx0 = bucket_label_at(buckets, 0);
                let lxm = bucket_label_at(buckets, buckets.len() / 2);
                let lx1 = bucket_label_at(buckets, buckets.len() - 1);
                let foot = if narrow {
                    format!("{} → {}", lx0, lx1)
                } else {
                    format!("{} · {} · {}", lx0, lxm, lx1)
                };
                let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, ft, sf.clone(), col.muted);
                if !narrow {
                    let pk = format!("峰值 {} / 桶", hmstat_fmt_count(max_raw));
                    let pkt = hmstat_ellipsis(&p, &pk, &sf, body.width() * 0.45);
                    p.text(Pos2::new(body.max.x, body.max.y - 6.0), Align2::RIGHT_CENTER, pkt, sf.clone(), col.muted);
                }
                hover_plot = Some((plot, true));
            }
        }
        HmSize::L => {
            let x_label_h = 14.0f32;
            let plot = Rect::from_min_max(Pos2::new(body.min.x + 4.0, body.min.y + 12.0), Pos2::new(body.max.x, body.max.y - x_label_h - 14.0));
            if plot.width() > 8.0 && plot.height() > 8.0 {
                let grid = pt::a(col.ink, if col.dark { 0.08 } else { 0.06 });
                for k in 0..=3 {
                    let gy = plot.min.y + plot.height() * k as f32 / 3.0;
                    p.hline(plot.x_range(), gy, Stroke::new(1.0, grid));
                }
                paint_spark(&p, plot, &att_vals, axis_max, accent, 2.2, None);
                let ok_pts = hmstat_line_points(plot, &ok_vals, axis_max);
                if ok_pts.len() >= 2 {
                    p.add(egui::Shape::line(ok_pts.clone(), Stroke::new(1.6, pt::a(ok_c, 0.88))));
                }
                let att_pts = hmstat_line_points(plot, &att_vals, axis_max);
                if let Some(last) = att_pts.last() {
                    p.circle_filled(*last, 3.8, col.surface);
                    p.circle_filled(*last, 2.5, accent);
                }
                if let Some(last) = ok_pts.last() {
                    p.circle_filled(*last, 3.4, col.surface);
                    p.circle_filled(*last, 2.2, ok_c);
                }
                let tf = pt::mono_font((lay.small_px - 1.4).max(8.0));
                p.text(Pos2::new(body.min.x, body.min.y), Align2::LEFT_TOP, format!("上限 {}", hmstat_axis_label(axis_max, axis_max)), tf.clone(), col.muted);
                if !narrow {
                    let ly = body.min.y + 1.0;
                    let rx = body.max.x;
                    let l1 = "成功";
                    let l2 = "尝试";
                    let w2 = pt::tw(&p, l2, &sf) + 18.0;
                    let w1 = pt::tw(&p, l1, &sf) + 18.0;
                    paint_legend_item(&p, col, rx - w1 - w2 - 6.0, ly, ok_c, l1, lay.small_px);
                    paint_legend_item(&p, col, rx - w2, ly, accent, l2, lay.small_px);
                }
                let y_lab = plot.max.y + 11.0;
                let first = bucket_label_at(buckets, 0);
                let last = bucket_label_at(buckets, buckets.len().saturating_sub(1));
                let f1 = hmstat_ellipsis(&p, &first, &sf, body.width() * 0.32);
                p.text(Pos2::new(body.min.x, y_lab), Align2::LEFT_CENTER, f1, sf.clone(), col.muted);
                if !narrow && buckets.len() >= 3 {
                    let mid = bucket_label_at(buckets, buckets.len() / 2);
                    let fm = hmstat_ellipsis(&p, &mid, &sf, body.width() * 0.3);
                    p.text(Pos2::new(body.center().x, y_lab), Align2::CENTER_CENTER, fm, sf.clone(), col.muted);
                }
                let fl = hmstat_ellipsis(&p, &last, &sf, body.width() * 0.32);
                p.text(Pos2::new(body.max.x, y_lab), Align2::RIGHT_CENTER, fl, sf.clone(), col.muted);
                let foot = format!(
                    "峰值 {} / 桶 · 区间尝试 {} · 成功 {}",
                    hmstat_fmt_count(max_raw),
                    hmstat_fmt_count(att_vals.iter().sum::<f64>()),
                    hmstat_fmt_count(ok_vals.iter().sum::<f64>())
                );
                let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, ft, sf.clone(), col.muted);
                hover_plot = Some((plot, true));
            }
        }
        HmSize::XL => {
            let axis_w = if narrow { 34.0 } else { 52.0 };
            let x_label_h = 16.0f32;
            let plot = Rect::from_min_max(
                Pos2::new(body.min.x + axis_w, body.min.y + 8.0),
                Pos2::new(body.max.x, body.max.y - x_label_h - 22.0),
            );
            if plot.width() > 8.0 && plot.height() > 8.0 {
                let grid = pt::a(col.ink, if col.dark { 0.085 } else { 0.06 });
                let tf = pt::mono_font((lay.small_px - 1.4).max(8.0));
                for (k, tv) in ticks.iter().enumerate() {
                    let gy = plot.max.y - plot.height() * (k as f32 / (ticks.len().saturating_sub(1)).max(1) as f32);
                    p.hline(plot.x_range(), gy, Stroke::new(1.0, grid));
                    if k == 0 || k == ticks.len() - 1 || k % 2 == 0 {
                        let shown = hmstat_ellipsis(&p, &hmstat_axis_label(*tv, axis_max), &tf, axis_w - 6.0);
                        p.text(Pos2::new(body.min.x + axis_w - 6.0, gy), Align2::RIGHT_CENTER, shown, tf.clone(), col.muted);
                    }
                }
                paint_spark(&p, plot, &att_vals, axis_max, accent, 2.5, None);
                let ok_pts = hmstat_line_points(plot, &ok_vals, axis_max);
                if ok_pts.len() >= 2 {
                    p.add(egui::Shape::line(ok_pts.clone(), Stroke::new(1.8, pt::a(ok_c, 0.9))));
                }
                let att_pts = hmstat_line_points(plot, &att_vals, axis_max);
                if let Some(last) = att_pts.last() {
                    p.circle_filled(*last, 4.2, col.surface);
                    p.circle_filled(*last, 2.8, accent);
                }
                if let Some(last) = ok_pts.last() {
                    p.circle_filled(*last, 3.8, col.surface);
                    p.circle_filled(*last, 2.5, ok_c);
                }
                let y_lab = plot.max.y + 13.0;
                let cap_labels = if narrow { 3 } else { 5 };
                let idxs = hmstat_sample_indices(buckets.len(), cap_labels);
                for (j, &bi) in idxs.iter().enumerate() {
                    let x = if buckets.len() == 1 {
                        plot.center().x
                    } else {
                        plot.min.x + plot.width() * bi as f32 / (buckets.len() - 1) as f32
                    };
                    let align = if j == 0 {
                        Align2::LEFT_CENTER
                    } else if j + 1 == idxs.len() {
                        Align2::RIGHT_CENTER
                    } else {
                        Align2::CENTER_CENTER
                    };
                    let lab = bucket_label_at(buckets, bi);
                    let max_w = (plot.width() / cap_labels as f32).max(24.0);
                    let shown = hmstat_ellipsis(&p, &lab, &sf, max_w);
                    p.text(Pos2::new(x, y_lab), align, shown, sf.clone(), col.muted);
                }
                let ly = body.max.y - 10.0;
                let lx = paint_legend_item(&p, col, body.min.x, ly, accent, "尝试", lay.small_px) + 12.0;
                let lx = paint_legend_item(&p, col, lx, ly, ok_c, "成功", lay.small_px) + 12.0;
                let _ = lx;
                if !narrow {
                    let foot = format!(
                        "峰值 {} / 桶 · 区间尝试 {} · 成功 {} · {} 个桶",
                        hmstat_fmt_count(max_raw),
                        hmstat_fmt_count(att_vals.iter().sum::<f64>()),
                        hmstat_fmt_count(ok_vals.iter().sum::<f64>()),
                        buckets.len()
                    );
                    let ft = hmstat_ellipsis(&p, &foot, &sf, body.width() * 0.62);
                    p.text(Pos2::new(body.max.x, ly), Align2::RIGHT_CENTER, ft, sf.clone(), col.muted);
                }
                hover_plot = Some((plot, true));
            }
        }
    }
    if let (Some(hp), Some((pr, _))) = (resp.hover_pos(), hover_plot) {
        if pr.contains(hp) {
            let idx = hmstat_line_hover_idx(hp.x, pr.min.x, pr.width(), att_vals.len());
            if let Some(i) = idx {
                hover_idx = Some(i);
                let x = if att_vals.len() == 1 {
                    pr.center().x
                } else {
                    pr.min.x + pr.width() * i as f32 / (att_vals.len() - 1) as f32
                };
                let ya = pr.max.y - (hmstat_pos(att_vals[i]) / axis_max).clamp(0.0, 1.0) as f32 * pr.height();
                let yo = pr.max.y - (hmstat_pos(ok_vals[i]) / axis_max).clamp(0.0, 1.0) as f32 * pr.height();
                paint_hover_cross(&p, col, x, pr, &[(ya, accent), (yo, ok_c)]);
            }
        }
    }
    let tip = match hover_idx.and_then(|i| buckets.get(i)) {
        Some(b) => hmstat_tip_bucket(b),
        None => hmstat_tip_trend(d),
    };
    resp.on_hover_text(tip)
}

fn bucket_label_at(buckets: &[HmBucket], idx: usize) -> String {
    buckets
        .get(idx)
        .map(|b| hmstat_bucket_label(b, idx))
        .unwrap_or_default()
}

// ============================================================================
// 模块 8：尝试 vs 成功条形
// ============================================================================

pub fn hmstat_mod_attempt_bars(ui: &mut Ui, col: &Colors, size: HmSize, key: &str, d: &HmStatsData) -> Response {
    let module = HmModule::AttemptBars;
    let (rect, p, inner, resp) = full_card(ui, col, module, size, key);
    let narrow = hmstat_narrow(size, rect.width());
    let lay = hmstat_layout(size);
    let buckets = &d.buckets;
    let max_raw = hmstat_trend_max(buckets);
    let (axis_max, ticks) = hmstat_nice_axis(if max_raw > 0.0 { max_raw } else { 1.0 });
    let accent = col.accent;
    let ok_c = col.ok();
    let att_c = col.info();
    let sf = pt::ui_font(lay.small_px);
    let sub = if d.window_label.trim().is_empty() {
        "每桶尝试次数与成功次数".to_string()
    } else {
        format!("{} · 每桶尝试 / 成功", d.window_label.trim())
    };
    let badge_s = format!("峰值 {}", hmstat_fmt_count(max_raw));
    let body_top = paint_header(&p, col, inner, size, module.title(), &sub, Some((&badge_s, accent)));
    let body = body_of(inner, body_top);
    let mut hover_plot: Option<Rect> = None;
    let mut hover_shown: Option<usize> = None;
    let mut hover_bucket: Option<usize> = None;
    if buckets.is_empty() {
        paint_empty(&p, col, body, "暂无分桶数据", size);
        return resp.on_hover_text(hmstat_tip_trend(d));
    }
    let cap = hmstat_bar_cap(size, narrow);
    let shown = hmstat_window_indices(buckets.len(), cap);
    match size {
        HmSize::S => {
            let foot_y = body.max.y - 6.0;
            let plot = Rect::from_min_max(Pos2::new(body.min.x, body.min.y + 2.0), Pos2::new(body.max.x, (foot_y - 8.0).max(body.min.y + 8.0)));
            paint_bars(&p, plot, buckets, &shown, axis_max, att_c, ok_c, col, 1, false);
            let last = *shown.last().unwrap_or(&0);
            let foot = if narrow {
                format!("共 {} 桶", shown.len())
            } else {
                format!("最新桶 尝试 {} / 成功 {}", hmstat_fmt_count(hmstat_bucket_attempts(&buckets[last])), hmstat_fmt_count(hmstat_bucket_ok(&buckets[last])))
            };
            let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
            p.text(Pos2::new(body.min.x, foot_y), Align2::LEFT_CENTER, ft, sf.clone(), col.muted);
            hover_plot = Some(plot);
        }
        HmSize::M => {
            let plot = Rect::from_min_max(Pos2::new(body.min.x, body.min.y + 14.0), Pos2::new(body.max.x, body.max.y - 24.0));
            let tf = pt::mono_font((lay.small_px - 1.2).max(8.0));
            p.text(Pos2::new(body.min.x, body.min.y + 1.0), Align2::LEFT_TOP, format!("上限 {}", hmstat_axis_label(axis_max, axis_max)), tf, col.muted);
            if !narrow {
                let lx = paint_legend_item(&p, col, body.min.x, body.min.y + 3.0, att_c, "尝试", (lay.small_px - 0.8).max(8.0)) + 8.0;
                let lx = paint_legend_item(&p, col, lx + 46.0, body.min.y + 3.0, ok_c, "成功", (lay.small_px - 0.8).max(8.0));
                let _ = lx;
            }
            paint_bars(&p, plot, buckets, &shown, axis_max, att_c, ok_c, col, 2, true);
            let first = bucket_label_at(buckets, shown[0]);
            let last_i = *shown.last().unwrap_or(&0);
            let last = bucket_label_at(buckets, last_i);
            let foot = if narrow {
                format!("{} → {}", first, last)
            } else {
                format!("{} → {} · {} 桶", first, last, shown.len())
            };
            let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
            p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, ft, sf.clone(), col.muted);
            hover_plot = Some(plot);
        }
        HmSize::L => {
            let plot = Rect::from_min_max(Pos2::new(body.min.x, body.min.y + 14.0), Pos2::new(body.max.x, body.max.y - 38.0));
            if plot.width() > 8.0 && plot.height() > 8.0 {
                let grid = pt::a(col.ink, if col.dark { 0.08 } else { 0.06 });
                for k in 0..=2 {
                    let gy = plot.min.y + plot.height() * k as f32 / 2.0;
                    p.hline(plot.x_range(), gy, Stroke::new(1.0, grid));
                }
                let tf = pt::mono_font((lay.small_px - 1.4).max(8.0));
                p.text(Pos2::new(body.min.x, body.min.y), Align2::LEFT_TOP, format!("上限 {}", hmstat_axis_label(axis_max, axis_max)), tf, col.muted);
                if !narrow {
                    let ly = body.min.y + 1.0;
                    let l1 = "成功";
                    let l2 = "尝试";
                    let w2 = pt::tw(&p, l2, &sf) + 18.0;
                    let w1 = pt::tw(&p, l1, &sf) + 18.0;
                    paint_legend_item(&p, col, body.max.x - w1 - w2 - 6.0, ly, ok_c, l1, lay.small_px);
                    paint_legend_item(&p, col, body.max.x - w2, ly, att_c, l2, lay.small_px);
                }
                paint_bars(&p, plot, buckets, &shown, axis_max, att_c, ok_c, col, 3, true);
                let y_lab = plot.max.y + 11.0;
                let first = bucket_label_at(buckets, shown[0]);
                let last_i = *shown.last().unwrap_or(&0);
                let last = bucket_label_at(buckets, last_i);
                let f1 = hmstat_ellipsis(&p, &first, &sf, body.width() * 0.3);
                p.text(Pos2::new(body.min.x, y_lab), Align2::LEFT_CENTER, f1, sf.clone(), col.muted);
                if !narrow && shown.len() >= 3 {
                    let mid = bucket_label_at(buckets, shown[shown.len() / 2]);
                    let fm = hmstat_ellipsis(&p, &mid, &sf, body.width() * 0.3);
                    p.text(Pos2::new(body.center().x, y_lab), Align2::CENTER_CENTER, fm, sf.clone(), col.muted);
                }
                let fl = hmstat_ellipsis(&p, &last, &sf, body.width() * 0.3);
                p.text(Pos2::new(body.max.x, y_lab), Align2::RIGHT_CENTER, fl, sf.clone(), col.muted);
                let foot = format!("峰值 {} / 桶 · 展示最近 {} 个桶", hmstat_fmt_count(max_raw), shown.len());
                let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, ft, sf.clone(), col.muted);
                hover_plot = Some(plot);
            }
        }
        HmSize::XL => {
            let axis_w = if narrow { 34.0 } else { 52.0 };
            let plot = Rect::from_min_max(
                Pos2::new(body.min.x + axis_w, body.min.y + 10.0),
                Pos2::new(body.max.x, body.max.y - 52.0),
            );
            if plot.width() > 8.0 && plot.height() > 8.0 {
                let grid = pt::a(col.ink, if col.dark { 0.085 } else { 0.06 });
                let tf = pt::mono_font((lay.small_px - 1.4).max(8.0));
                for (k, tv) in ticks.iter().enumerate() {
                    let gy = plot.max.y - plot.height() * (k as f32 / (ticks.len().saturating_sub(1)).max(1) as f32);
                    p.hline(plot.x_range(), gy, Stroke::new(1.0, grid));
                    if k == 0 || k == ticks.len() - 1 || k % 2 == 0 {
                        let shown_t = hmstat_ellipsis(&p, &hmstat_axis_label(*tv, axis_max), &tf, axis_w - 6.0);
                        p.text(Pos2::new(body.min.x + axis_w - 6.0, gy), Align2::RIGHT_CENTER, shown_t, tf.clone(), col.muted);
                    }
                }
                paint_bars(&p, plot, buckets, &shown, axis_max, att_c, ok_c, col, 5, true);
                let y_lab = plot.max.y + 12.0;
                let label_step = ((shown.len() as f32) / if narrow { 3.0 } else { 6.0 }).ceil().max(1.0) as usize;
                for (j, &bi) in shown.iter().enumerate() {
                    if j % label_step != 0 && j + 1 != shown.len() {
                        continue;
                    }
                    let slot = plot.width() / shown.len() as f32;
                    let x = plot.min.x + slot * (j as f32 + 0.5);
                    let lab = bucket_label_at(buckets, bi);
                    let align = if j == 0 {
                        Align2::LEFT_CENTER
                    } else if j + 1 == shown.len() {
                        Align2::RIGHT_CENTER
                    } else {
                        Align2::CENTER_CENTER
                    };
                    let max_w = (slot * label_step as f32 - 4.0).max(20.0);
                    let shown_l = hmstat_ellipsis(&p, &lab, &sf, max_w);
                    p.text(Pos2::new(x, y_lab), align, shown_l, sf.clone(), col.muted);
                }
                let ly = body.max.y - 10.0;
                let lx = paint_legend_item(&p, col, body.min.x, ly, att_c, "尝试", lay.small_px) + 12.0;
                let lx2 = paint_legend_item(&p, col, lx, ly, ok_c, "成功", lay.small_px) + 12.0;
                let _ = lx2;
                if !narrow {
                    let foot = format!(
                        "峰值 {} / 桶 · 展示最近 {} 个桶 · 区间成功 {}",
                        hmstat_fmt_count(max_raw),
                        shown.len(),
                        hmstat_fmt_count(shown.iter().map(|&i| hmstat_bucket_ok(&buckets[i])).sum::<f64>())
                    );
                    let ft = hmstat_ellipsis(&p, &foot, &sf, body.width() * 0.62);
                    p.text(Pos2::new(body.max.x, ly), Align2::RIGHT_CENTER, ft, sf.clone(), col.muted);
                }
                hover_plot = Some(plot);
            }
        }
    }
    if let (Some(hp), Some(pr)) = (resp.hover_pos(), hover_plot) {
        if pr.contains(hp) {
            if let Some(si) = hmstat_bar_hover_idx(hp.x, pr.min.x, pr.width(), shown.len()) {
                hover_shown = Some(si);
                hover_bucket = shown.get(si).copied();
                let slot = pr.width() / shown.len().max(1) as f32;
                let cx = pr.min.x + slot * (si as f32 + 0.5);
                let grp_w = paint_bars_group_w(slot);
                let att_h = hmstat_bar_h(hmstat_bucket_attempts(&buckets[shown[si]]), axis_max, pr.height());
                let ok_h = hmstat_bar_h(hmstat_bucket_ok(&buckets[shown[si]]), axis_max, pr.height());
                p.vline(cx, egui::Rangef::new(pr.min.y, pr.max.y), Stroke::new(1.0, pt::a(col.ink, if col.dark { 0.28 } else { 0.22 })));
                let _ = grp_w;
                p.circle_filled(Pos2::new(cx - 3.0, pr.max.y - att_h), 2.6, att_c);
                p.circle_filled(Pos2::new(cx + 3.0 + 4.0, pr.max.y - ok_h), 2.6, ok_c);
            }
        }
    }
    let _ = (hover_shown, hover_bucket);
    let tip = match hover_bucket.and_then(|i| buckets.get(i)) {
        Some(b) => hmstat_tip_bucket(b),
        None => hmstat_tip_trend(d),
    };
    resp.on_hover_text(tip)
}

fn paint_bars_group_w(slot: f32) -> f32 {
    if !slot.is_finite() || slot <= 0.0 {
        return 0.0;
    }
    (slot * 0.62).clamp(2.0, 46.0)
}

#[allow(clippy::too_many_arguments)]
fn paint_bars(
    p: &Painter,
    plot: Rect,
    buckets: &[HmBucket],
    shown: &[usize],
    axis_max: f64,
    att_c: Color32,
    ok_c: Color32,
    col: &Colors,
    radius: u8,
    baseline: bool,
) {
    let n = shown.len();
    if n == 0 || plot.width() <= 1.0 || plot.height() <= 1.0 {
        return;
    }
    if baseline {
        p.hline(
            plot.x_range(),
            plot.max.y,
            Stroke::new(1.0, pt::a(col.ink, if col.dark { 0.24 } else { 0.18 })),
        );
    }
    let slot = plot.width() / n as f32;
    let grp = paint_bars_group_w(slot);
    let gap = if grp >= 8.0 { 1.5 } else if grp >= 4.0 { 1.0 } else { 0.0 };
    let each = ((grp - gap) / 2.0).max(0.8).min(18.0);
    let rr = CornerRadius::same(radius.min(cr_u8(each * 0.5)));
    for (j, &bi) in shown.iter().enumerate() {
        let b = &buckets[bi];
        let cx = plot.min.x + slot * (j as f32 + 0.5);
        let att = hmstat_bucket_attempts(b);
        let ok = hmstat_bucket_ok(b);
        let ah = hmstat_bar_h(att, axis_max, plot.height());
        let oh = hmstat_bar_h(ok, axis_max, plot.height());
        let x0 = cx - each - gap * 0.5;
        let x1 = cx + gap * 0.5;
        if ah > 0.2 {
            let r = Rect::from_min_max(Pos2::new(x0, plot.max.y - ah), Pos2::new(x0 + each, plot.max.y));
            p.rect_filled(r, rr, att_c);
        }
        if oh > 0.2 {
            let r = Rect::from_min_max(Pos2::new(x1, plot.max.y - oh), Pos2::new(x1 + each, plot.max.y));
            p.rect_filled(r, rr, ok_c);
        }
    }
}

// ============================================================================
// 模块 9：模型热度排行
// ============================================================================

pub fn hmstat_mod_model_heat(ui: &mut Ui, col: &Colors, size: HmSize, key: &str, d: &HmStatsData) -> Response {
    let module = HmModule::ModelHeat;
    let (rect, p, inner, resp) = full_card(ui, col, module, size, key);
    let narrow = hmstat_narrow(size, rect.width());
    let lay = hmstat_layout(size);
    let models = &d.models;
    let total: f64 = models.iter().map(|m| hmstat_pos(m.requests)).sum();
    let cap = hmstat_model_rows(size, narrow);
    let sorted = hmstat_sorted_models(models, cap);
    let sf = pt::ui_font(lay.small_px);
    let accent = col.accent;
    let sub = if d.window_label.trim().is_empty() {
        "按调用请求量排序".to_string()
    } else {
        format!("{} · 按调用请求量排序", d.window_label.trim())
    };
    let badge_s = format!("{} 个模型", models.len());
    let body_top = paint_header(&p, col, inner, size, module.title(), &sub, Some((&badge_s, accent)));
    let body = body_of(inner, body_top);
    let mut hover_idx: Option<usize> = None;
    if models.is_empty() || sorted.is_empty() {
        paint_empty(&p, col, body, "暂无模型调用记录", size);
        return resp.on_hover_text(hmstat_tip_model_heat(d));
    }
    let rows_n = sorted.len();
    match size {
        HmSize::S => {
            let idx = sorted[0];
            let m = &models[idx];
            let name = model_label(m, idx);
            let share = hmstat_model_share(m.requests, total);
            let bar = Rect::from_min_max(Pos2::new(body.min.x, body.max.y - 8.0), Pos2::new(body.max.x, body.max.y - 3.0));
            paint_track_bar(&p, col, bar, hmstat_seg_frac(m.requests, total.max(1e-9)), accent, 2);
            if narrow {
                let nt = hmstat_ellipsis(&p, &name, &pt::bold_font(lay.small_px), body.width());
                p.text(Pos2::new(body.min.x, body.min.y + 8.0), Align2::LEFT_CENTER, nt, pt::bold_font(lay.small_px), col.ink);
                let foot = format!("{} · {:.0}%", hmstat_fmt_count(hmstat_pos(m.requests)), share);
                let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
                p.text(Pos2::new(body.min.x, body.min.y + 29.0), Align2::LEFT_CENTER, ft, sf.clone(), col.muted);
            } else {
                let nf = pt::bold_font(lay.small_px + 0.5);
                let value_txt = hmstat_fmt_count(hmstat_pos(m.requests));
                let vw = pt::tw(&p, &value_txt, &pt::bold_font(lay.value_px * 0.8)) + 6.0;
                let nt = hmstat_ellipsis(&p, &name, &nf, (body.width() - vw - 4.0).max(16.0));
                paint_dot(&p, Pos2::new(body.min.x + 3.5, body.min.y + 14.0), 3.4, accent);
                p.text(Pos2::new(body.min.x + 12.0, body.min.y + 14.0), Align2::LEFT_CENTER, nt, nf, col.ink);
                paint_fit(&p, &value_txt, Pos2::new(body.max.x, body.min.y + 14.0), Align2::RIGHT_CENTER, accent, lay.value_px * 0.8, vw, true, false);
                let sm = format!("占比 {:.1}% · 成功 {} · 失败 {}", share, hmstat_fmt_count(hmstat_pos(m.ok)), hmstat_fmt_count(hmstat_pos(m.fail)));
                let smt = hmstat_ellipsis(&p, &sm, &sf, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 20.0), Align2::LEFT_CENTER, smt, sf.clone(), col.muted);
            }
        }
        HmSize::M => {
            let row_h = (body.height() / rows_n as f32).min(lay.row_h + 5.0);
            for (ri, &mi) in sorted.iter().enumerate() {
                let m = &models[mi];
                let y0 = body.min.y + ri as f32 * row_h;
                let row = Rect::from_min_size(Pos2::new(body.min.x, y0), Vec2::new(body.width(), row_h));
                let hovered = resp.hover_pos().map(|hp| row.contains(hp)).unwrap_or(false);
                paint_row_bg(&p, col, row, hovered);
                if hovered {
                    hover_idx = Some(mi);
                }
                let cy = y0 + row_h * 0.5;
                let rc = rank_color(col, ri);
                p.text(Pos2::new(body.min.x + 2.0, cy), Align2::LEFT_CENTER, format!("{}", ri + 1), pt::mono_font(lay.small_px), rc);
                let value_txt = hmstat_fmt_count(hmstat_pos(m.requests));
                let vw = pt::tw(&p, &value_txt, &pt::bold_font(lay.small_px));
                let name_x = body.min.x + 20.0;
                let bar_w = (body.width() * 0.24).clamp(24.0, 84.0);
                let bar_x = body.max.x - vw - bar_w - 8.0;
                let name_max = (bar_x - name_x - 6.0).max(12.0);
                let name = model_label(m, mi);
                let nt = hmstat_ellipsis(&p, &name, &pt::bold_font(lay.small_px), name_max);
                p.text(Pos2::new(name_x, cy - 4.0), Align2::LEFT_CENTER, nt, pt::bold_font(lay.small_px), col.ink);
                let share = hmstat_model_share(m.requests, total);
                let tiny = pt::ui_font((lay.small_px - 1.2).max(8.0));
                p.text(Pos2::new(name_x, cy + 7.0), Align2::LEFT_CENTER, format!("占比 {:.1}%", share), tiny, col.muted);
                if !narrow && bar_x > name_x + 22.0 {
                    let tr = Rect::from_min_max(Pos2::new(bar_x, cy - 2.5), Pos2::new(bar_x + bar_w, cy + 2.5));
                    paint_track_bar(&p, col, tr, hmstat_heat_level(m.requests / total.max(1e-9) * 2.0), pt::mix(accent, col.warn(), (ri as f32 * 0.15).min(0.45)), 3);
                }
                paint_fit(&p, &value_txt, Pos2::new(body.max.x, cy), Align2::RIGHT_CENTER, col.ink, lay.small_px, (vw + 6.0).max(26.0), true, false);
            }
        }
        HmSize::L => {
            let row_h = (body.height() / rows_n as f32).min(lay.row_h + 5.0);
            for (ri, &mi) in sorted.iter().enumerate() {
                let m = &models[mi];
                let y0 = body.min.y + ri as f32 * (row_h + 1.0);
                let row = Rect::from_min_size(Pos2::new(body.min.x, y0), Vec2::new(body.width(), row_h));
                let hovered = resp.hover_pos().map(|hp| row.contains(hp)).unwrap_or(false);
                paint_row_bg(&p, col, row, hovered);
                if hovered {
                    hover_idx = Some(mi);
                }
                let cy = y0 + row_h * 0.5;
                let rc = rank_color(col, ri);
                let badge = Rect::from_center_size(Pos2::new(body.min.x + 10.0, cy), Vec2::new(18.0, 16.0));
                p.rect_filled(badge, CornerRadius::same(4), pt::a(rc, if col.dark { 0.16 } else { 0.11 }));
                p.text(badge.center(), Align2::CENTER_CENTER, format!("{}", ri + 1), pt::mono_font((lay.small_px - 0.8).max(8.0)), rc);
                let share = hmstat_model_share(m.requests, total);
                let value_txt = hmstat_fmt_count(hmstat_pos(m.requests));
                let vf = pt::bold_font(lay.small_px);
                let vw = pt::tw(&p, &value_txt, &vf);
                let tail_w = if narrow { vw + 6.0 } else { vw + 62.0 };
                let name_x = body.min.x + 24.0;
                let name_max = (body.width() - 24.0 - tail_w - 10.0).max(12.0);
                let name = model_label(m, mi);
                let nt = hmstat_ellipsis(&p, &name, &pt::bold_font(lay.small_px), name_max);
                p.text(Pos2::new(name_x, cy - 5.0), Align2::LEFT_CENTER, nt, pt::bold_font(lay.small_px), col.ink);
                let tiny = pt::ui_font((lay.small_px - 1.2).max(8.0));
                let subline = if narrow {
                    format!("{:.1}%", share)
                } else {
                    format!("占比 {:.1}% · 均耗 {}", share, hmstat_fmt_ms(m.avg_ms))
                };
                let st = hmstat_ellipsis(&p, &subline, &tiny, name_max);
                p.text(Pos2::new(name_x, cy + 7.0), Align2::LEFT_CENTER, st, tiny, col.muted);
                let bar_x = body.max.x - tail_w - 60.0;
                let bar_w = 52.0f32.min((bar_x - name_x - 8.0).max(0.0));
                if !narrow && bar_w >= 16.0 {
                    let tr = Rect::from_min_max(Pos2::new(bar_x, cy - 3.0), Pos2::new(bar_x + bar_w, cy + 3.0));
                    paint_track_bar(&p, col, tr, hmstat_heat_level(m.requests / total.max(1e-9) * 1.8), pt::mix(accent, col.warn(), (ri as f32 * 0.12).min(0.4)), 3);
                }
                p.text(Pos2::new(body.max.x, cy), Align2::RIGHT_CENTER, value_txt, vf, col.ink);
                if !narrow {
                    let sp = format!("{:.1}%", share);
                    p.text(Pos2::new(body.max.x, cy + 0.0), Align2::RIGHT_CENTER, "", sf.clone(), col.muted);
                    let _ = sp;
                }
            }
        }
        HmSize::XL => {
            let top_h = 26.0f32.min(body.height() * 0.18);
            let list_top = body.min.y + top_h;
            let list_h = (body.max.y - list_top).max(0.0);
            let row_h = (list_h / rows_n as f32).min(lay.row_h + 2.0);
            if !narrow {
                let first = &models[sorted[0]];
                let share = hmstat_model_share(first.requests, total);
                let badge = Rect::from_min_size(Pos2::new(body.min.x, body.min.y), Vec2::new(46.0, 20.0));
                p.rect_filled(badge, CornerRadius::same(5), pt::a(accent, if col.dark { 0.16 } else { 0.11 }));
                p.text(badge.center(), Align2::CENTER_CENTER, "TOP 1", pt::bold_font((lay.small_px - 1.0).max(8.0)), accent);
                let head = format!("{} · 占比 {:.1}%", model_label(first, sorted[0]), share);
                let hf = pt::bold_font(lay.small_px);
                let ht = hmstat_ellipsis(&p, &head, &hf, (body.width() - 170.0).max(24.0));
                p.text(Pos2::new(body.min.x + 54.0, badge.center().y), Align2::LEFT_CENTER, ht, hf, col.ink);
                let foot = format!("共 {} 个模型 · 总请求 {}", models.len(), hmstat_fmt_count(total));
                let ft = hmstat_ellipsis(&p, &foot, &sf, body.width() * 0.42);
                p.text(Pos2::new(body.max.x, badge.center().y), Align2::RIGHT_CENTER, ft, sf.clone(), col.muted);
            }
            for (ri, &mi) in sorted.iter().enumerate() {
                let m = &models[mi];
                let y0 = list_top + ri as f32 * row_h;
                let row = Rect::from_min_size(Pos2::new(body.min.x, y0), Vec2::new(body.width(), row_h));
                let hovered = resp.hover_pos().map(|hp| row.contains(hp)).unwrap_or(false);
                paint_row_bg(&p, col, row, hovered);
                if hovered {
                    hover_idx = Some(mi);
                }
                let cy = y0 + row_h * 0.5;
                let rc = rank_color(col, ri);
                let rank_w = 22.0;
                p.text(Pos2::new(body.min.x + 4.0, cy), Align2::LEFT_CENTER, format!("{}", ri + 1), pt::mono_font(lay.small_px), rc);
                let share = hmstat_model_share(m.requests, total);
                let value_txt = hmstat_fmt_count(hmstat_pos(m.requests));
                let vf = pt::bold_font(lay.small_px);
                let vw = pt::tw(&p, &value_txt, &vf);
                let pct_txt = format!("{:.1}%", share);
                let pw = pt::tw(&p, &pct_txt, &sf);
                let name_x = body.min.x + rank_w + 4.0;
                let right_bar_w = if narrow { 0.0 } else { (body.width() * 0.26).clamp(60.0, 180.0) };
                let bar_x = body.max.x - vw - pw - right_bar_w - 22.0;
                let name_max = if narrow {
                    (body.max.x - name_x - vw - pw - 18.0).max(12.0)
                } else {
                    (bar_x - name_x - 10.0).max(12.0)
                };
                let name = model_label(m, mi);
                let nt = hmstat_ellipsis(&p, &name, &pt::bold_font(lay.small_px), name_max);
                p.text(Pos2::new(name_x, cy), Align2::LEFT_CENTER, nt, pt::bold_font(lay.small_px), col.ink);
                if !narrow && bar_x > name_x + 20.0 {
                    let tr = Rect::from_min_max(Pos2::new(bar_x, cy - 3.5), Pos2::new(bar_x + right_bar_w, cy + 3.5));
                    let hot = pt::mix(accent, col.warn(), (ri as f32 * 0.10).min(0.35));
                    paint_track_bar(&p, col, tr, hmstat_heat_level(m.requests / total.max(1e-9) * 2.0), hot, 3);
                }
                paint_fit(&p, &value_txt, Pos2::new(body.max.x - pw - 12.0, cy), Align2::RIGHT_CENTER, col.ink, lay.small_px, (vw + 8.0).max(24.0), true, false);
                p.text(Pos2::new(body.max.x, cy), Align2::RIGHT_CENTER, pct_txt, sf.clone(), col.muted);
            }
        }
    }
    let tip = match hover_idx.and_then(|i| models.get(i)) {
        Some(m) => hmstat_tip_model(m, hmstat_model_share(m.requests, total)),
        None => hmstat_tip_model_heat(d),
    };
    resp.on_hover_text(tip)
}

fn model_label(m: &HmModelRow, idx: usize) -> String {
    let t = m.name.trim();
    if t.is_empty() {
        format!("模型 #{}", idx + 1)
    } else {
        t.to_string()
    }
}

// ============================================================================
// 模块 10：站点分级
// ============================================================================

pub fn hmstat_mod_site_tiers(ui: &mut Ui, col: &Colors, size: HmSize, key: &str, d: &HmStatsData) -> Response {
    let module = HmModule::SiteTiers;
    let (rect, p, inner, resp) = full_card(ui, col, module, size, key);
    let narrow = hmstat_narrow(size, rect.width());
    let lay = hmstat_layout(size);
    let sites = &d.sites;
    let counts = hmstat_grade_counts(sites);
    let reqs = hmstat_grade_requests(sites);
    let total_req: f64 = reqs.iter().sum();
    let total_sites = sites.len();
    let accent = col.accent;
    let sf = pt::ui_font(lay.small_px);
    let grade_c = |g: HmGrade| grade_color(g, col);
    let sub = if d.window_label.trim().is_empty() {
        "A / B / C / D 站点分布".to_string()
    } else {
        format!("{} · A / B / C / D 站点分布", d.window_label.trim())
    };
    let badge_s = format!("{} 个站点", total_sites);
    let body_top = paint_header(&p, col, inner, size, module.title(), &sub, Some((&badge_s, accent)));
    let body = body_of(inner, body_top);
    if sites.is_empty() {
        paint_empty(&p, col, body, "暂无站点数据", size);
        return resp.on_hover_text(hmstat_tip_site_tiers(d));
    }
    let top_idx = hmstat_sorted_sites(sites, 1).first().copied().unwrap_or(0);
    let top = &sites[top_idx];
    let top_name = if top.name.trim().is_empty() { "(未命名站点)" } else { top.name.trim() };
    let mut hover_idx: Option<usize> = None;
    let segs: Vec<(f64, Color32)> = HmGrade::ALL.iter().map(|&g| (counts[g.index()] as f64, grade_c(g))).collect();
    match size {
        HmSize::S => {
            let bar = Rect::from_min_max(Pos2::new(body.min.x, body.min.y + 2.0), Pos2::new(body.max.x, body.min.y + 9.0));
            paint_seg_bar(&p, col, bar, &segs, 4);
            let half_y = body.min.y + 31.0;
            let cw = body.width() / 4.0;
            for (i, &g) in HmGrade::ALL.iter().enumerate() {
                let x0 = body.min.x + i as f32 * cw;
                paint_dot(&p, Pos2::new(x0 + 3.0, half_y), 2.8, grade_c(g));
                let txt = format!("{} {}", g.label(), counts[i]);
                let max_w = (cw - 10.0).max(8.0);
                let shown = hmstat_ellipsis(&p, &txt, &pt::bold_font(lay.small_px), max_w);
                p.text(Pos2::new(x0 + 9.0, half_y), Align2::LEFT_CENTER, shown, pt::bold_font(lay.small_px), col.ink);
            }
            let foot = if narrow {
                format!("站点 {}", total_sites)
            } else {
                format!("站点 {} · 请求 {} · 最高 {} ({})", total_sites, hmstat_fmt_count(total_req), top_name, top.grade.label())
            };
            let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
            p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, ft, sf.clone(), col.muted);
        }
        HmSize::M => {
            let gap = 5.0;
            let tw = ((body.width() - gap * 3.0) / 4.0).max(8.0);
            let th = 44.0f32.min(body.height() * 0.5);
            for (i, &g) in HmGrade::ALL.iter().enumerate() {
                let tr = Rect::from_min_size(Pos2::new(body.min.x + i as f32 * (tw + gap), body.min.y), Vec2::new(tw, th));
                let gc = grade_c(g);
                p.rect_filled(tr, CornerRadius::same(7), pt::mix(col.surface, col.elevated, 0.55));
                p.rect(tr, CornerRadius::same(7), Color32::TRANSPARENT, Stroke::new(1.0, col.divider()), StrokeKind::Inside);
                p.rect_filled(
                    Rect::from_min_size(tr.min + Vec2::new(1.0, 0.0), Vec2::new((tr.width() - 2.0).max(0.0), 2.2)),
                    CornerRadius::same(1),
                    gc,
                );
                let gf = pt::bold_font((lay.small_px + 0.4).min(11.0));
                p.text(Pos2::new(tr.min.x + 7.0, tr.min.y + 13.0), Align2::LEFT_CENTER, format!("{} 级", g.label()), gf, gc);
                paint_fit(&p, &format!("{}", counts[i]), Pos2::new(tr.min.x + 7.0, tr.min.y + 31.0), Align2::LEFT_CENTER, col.ink, 15.0, (tr.width() - 14.0).max(8.0), true, false);
                let share = if total_sites > 0 { counts[i] as f64 / total_sites as f64 * 100.0 } else { 0.0 };
                let tiny = pt::ui_font((lay.small_px - 1.4).max(8.0));
                let st = hmstat_ellipsis(&p, &format!("{:.0}%", share), &tiny, (tr.width() - 12.0).max(0.0));
                if !narrow && tr.width() > 46.0 {
                    p.text(Pos2::new(tr.max.x - 6.0, tr.min.y + 13.0), Align2::RIGHT_CENTER, st, tiny, col.muted);
                }
            }
            let bar_y = body.min.y + th + 9.0;
            let bar = Rect::from_min_max(Pos2::new(body.min.x, bar_y), Pos2::new(body.max.x, bar_y + 7.0));
            paint_seg_bar(&p, col, bar, &segs, 3);
            let foot = if narrow {
                format!("共 {} 站点 · 请求 {}", total_sites, hmstat_fmt_count(total_req))
            } else {
                format!("共 {} 站点 · 请求 {} · 最高 {} ({})", total_sites, hmstat_fmt_count(total_req), top_name, top.grade.label())
            };
            let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
            p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, ft, sf.clone(), col.muted);
        }
        HmSize::L => {
            if narrow {
                let r = (body.height() * 0.24).clamp(22.0, 32.0);
                let sw = 9.0;
                let center = Pos2::new(body.center().x, body.min.y + r + sw * 0.5 + 1.0);
                paint_ring(&p, col, center, r, sw, &segs, true);
                paint_ring_center(&p, col, center, r, sw, &format!("{}", total_sites), "站点", 18.0, 8.0, col.ink);
                let gy = center.y + r + sw * 0.5 + 16.0;
                let cw = body.width() / 4.0;
                for (i, &g) in HmGrade::ALL.iter().enumerate() {
                    let x0 = body.min.x + i as f32 * cw;
                    paint_dot(&p, Pos2::new(x0 + 3.0, gy), 2.8, grade_c(g));
                    let txt = format!("{} {}", g.label(), counts[i]);
                    let shown = hmstat_ellipsis(&p, &txt, &pt::bold_font(lay.small_px), (cw - 10.0).max(8.0));
                    p.text(Pos2::new(x0 + 9.0, gy), Align2::LEFT_CENTER, shown, pt::bold_font(lay.small_px), col.ink);
                }
                let foot = format!("最高 {} ({}) · 请求 {}", top_name, top.grade.label(), hmstat_fmt_count(total_req));
                let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, ft, sf.clone(), col.muted);
            } else {
                let r = (body.height() * 0.30).clamp(34.0, 46.0);
                let sw = 12.0;
                let center = Pos2::new(body.min.x + r + sw * 0.5 + 8.0, body.min.y + r + sw * 0.5 + 6.0);
                paint_ring(&p, col, center, r, sw, &segs, true);
                paint_ring_center(&p, col, center, r, sw, &format!("{}", total_sites), "站点总数", 22.0, 8.6, col.ink);
                let foot_y = body.min.y + r * 2.0 + sw + 18.0;
                let foot = format!("最高 {} · {} 级", top_name, top.grade.label());
                let ft = hmstat_ellipsis(&p, &foot, &sf, (center.x + r + sw * 0.5 + 8.0 - body.min.x).max(0.0));
                p.text(Pos2::new(body.min.x, foot_y.min(body.max.y - 6.0)), Align2::LEFT_CENTER, ft, sf.clone(), col.muted);
                let split = body.min.x + body.width() * 0.50;
                p.vline(split, egui::Rangef::new(body.min.y + 4.0, body.max.y - 12.0), Stroke::new(1.0, col.divider()));
                let rx0 = split + 12.0;
                let rx1 = body.max.x;
                let bar_h = 5.0;
                for (i, &g) in HmGrade::ALL.iter().enumerate() {
                    let gy = body.min.y + 15.0 + i as f32 * 27.0;
                    let gc = grade_c(g);
                    let pill = Rect::from_min_size(Pos2::new(rx0, gy - 9.0), Vec2::new(22.0, 18.0));
                    paint_grade_pill(&p, col, pill, g, (lay.small_px - 0.2).max(8.0));
                    p.text(Pos2::new(rx0 + 30.0, gy), Align2::LEFT_CENTER, format!("{} 个站点", counts[i]), sf.clone(), col.ink);
                    let req_txt = format!("{} 次 · {:.0}%", hmstat_fmt_count(reqs[i]), hmstat_ratio_pct(reqs[i], total_req));
                    let rt = hmstat_ellipsis(&p, &req_txt, &sf, (rx1 - rx0 - 118.0).max(16.0));
                    p.text(Pos2::new(rx1, gy), Align2::RIGHT_CENTER, rt, sf.clone(), col.muted);
                    let tr = Rect::from_min_max(Pos2::new(rx0 + 30.0, gy + 10.0), Pos2::new(rx1, gy + 10.0 + bar_h));
                    paint_track_bar(&p, col, tr, hmstat_seg_frac(reqs[i], total_req), gc, 2);
                }
            }
        }
        HmSize::XL => {
            if narrow {
                let r = (body.height() * 0.20).clamp(26.0, 36.0);
                let sw = 10.0;
                let center = Pos2::new(body.center().x, body.min.y + r + sw * 0.5 + 2.0);
                paint_ring(&p, col, center, r, sw, &segs, true);
                paint_ring_center(&p, col, center, r, sw, &format!("{}", total_sites), "站点", 19.0, 8.0, col.ink);
                let gy = center.y + r + sw * 0.5 + 18.0;
                let cw = body.width() / 4.0;
                for (i, &g) in HmGrade::ALL.iter().enumerate() {
                    let x0 = body.min.x + i as f32 * cw;
                    paint_dot(&p, Pos2::new(x0 + 3.0, gy), 2.8, grade_c(g));
                    let txt = format!("{} {}", g.label(), counts[i]);
                    let shown = hmstat_ellipsis(&p, &txt, &pt::bold_font(lay.small_px), (cw - 10.0).max(8.0));
                    p.text(Pos2::new(x0 + 9.0, gy), Align2::LEFT_CENTER, shown, pt::bold_font(lay.small_px), col.ink);
                }
                let line = format!("请求 {} · 最高 {} ({})", hmstat_fmt_count(total_req), top_name, top.grade.label());
                let lt = hmstat_ellipsis(&p, &line, &sf, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, lt, sf.clone(), col.muted);
            } else {
                let r = (body.height() * 0.30).clamp(48.0, 62.0);
                let sw = 14.0;
                let center = Pos2::new(body.min.x + r + sw * 0.5 + 10.0, body.center().y - 8.0);
                paint_ring(&p, col, center, r, sw, &segs, true);
                paint_ring_center(&p, col, center, r, sw, &format!("{}", total_sites), "站点总数", 25.0, 9.2, col.ink);
                let mut ly = center.y + r + sw * 0.5 + 20.0;
                let foot1 = format!("A {} · B {} · C {} · D {}", counts[0], counts[1], counts[2], counts[3]);
                let f1t = hmstat_ellipsis(&p, &foot1, &sf, (center.x + r + sw * 0.5 + 8.0 - body.min.x).max(0.0));
                p.text(Pos2::new(body.min.x, ly), Align2::LEFT_CENTER, f1t, sf.clone(), col.muted);
                ly += 16.0;
                if ly <= body.max.y - 6.0 {
                    let foot2 = format!("总请求 {}", hmstat_fmt_count(total_req));
                    let f2t = hmstat_ellipsis(&p, &foot2, &sf, (center.x + r + sw * 0.5 + 8.0 - body.min.x).max(0.0));
                    p.text(Pos2::new(body.min.x, ly), Align2::LEFT_CENTER, f2t, sf.clone(), col.muted);
                }
                let split = body.min.x + body.width() * 0.40;
                p.vline(split, egui::Rangef::new(body.min.y + 4.0, body.max.y - 6.0), Stroke::new(1.0, col.divider()));
                let rx0 = split + 14.0;
                let rx1 = body.max.x;
                let rw = (rx1 - rx0).max(0.0);
                for (i, &g) in HmGrade::ALL.iter().enumerate() {
                    let gy = body.min.y + 15.0 + i as f32 * 27.0;
                    let gc = grade_c(g);
                    let pill = Rect::from_min_size(Pos2::new(rx0, gy - 9.0), Vec2::new(24.0, 18.0));
                    paint_grade_pill(&p, col, pill, g, (lay.small_px - 0.1).max(8.0));
                    p.text(Pos2::new(rx0 + 32.0, gy), Align2::LEFT_CENTER, format!("{} 个站点", counts[i]), sf.clone(), col.ink);
                    let req_txt = format!("{} 次 · {:.1}%", hmstat_fmt_count(reqs[i]), hmstat_ratio_pct(reqs[i], total_req));
                    let rt = hmstat_ellipsis(&p, &req_txt, &sf, (rw - 104.0).max(16.0));
                    p.text(Pos2::new(rx1, gy), Align2::RIGHT_CENTER, rt, sf.clone(), col.muted);
                    let tr = Rect::from_min_max(Pos2::new(rx0 + 32.0, gy + 10.0), Pos2::new(rx1, gy + 15.0));
                    paint_track_bar(&p, col, tr, hmstat_seg_frac(reqs[i], total_req), gc, 2);
                }
                let list_top = body.min.y + 124.0;
                let list_h = (body.max.y - list_top).max(0.0);
                if list_h >= 20.0 {
                    let top_n = hmstat_sorted_sites(sites, if list_h >= 45.0 { 2 } else { 1 });
                    for (ri, &si) in top_n.iter().enumerate() {
                        let s = &sites[si];
                        let row = Rect::from_min_size(Pos2::new(rx0, list_top + ri as f32 * 22.0), Vec2::new(rw, 22.0));
                        let hovered = resp.hover_pos().map(|hp| row.contains(hp)).unwrap_or(false);
                        paint_row_bg(&p, col, row, hovered);
                        if hovered {
                            hover_idx = Some(si);
                        }
                        let cy = row.center().y;
                        let gc = grade_color(s.grade, col);
                        let gpill = Rect::from_center_size(Pos2::new(row.min.x + 10.0, cy), Vec2::new(18.0, 15.0));
                        paint_grade_pill(&p, col, gpill, s.grade, (lay.small_px - 1.6).max(8.0));
                        let name = if s.name.trim().is_empty() { format!("站点 #{}", si + 1) } else { s.name.trim().to_string() };
                        let val = hmstat_fmt_count(hmstat_pos(s.requests));
                        let vw = pt::tw(&p, &val, &pt::bold_font(lay.small_px));
                        let nt = hmstat_ellipsis(&p, &name, &pt::bold_font(lay.small_px), (rw - 32.0 - vw - 8.0).max(12.0));
                        p.text(Pos2::new(row.min.x + 24.0, cy), Align2::LEFT_CENTER, nt, pt::bold_font(lay.small_px), col.ink);
                        p.text(Pos2::new(row.max.x, cy), Align2::RIGHT_CENTER, val, pt::bold_font(lay.small_px), gc);
                    }
                }
            }
        }
    }
    let tip = match hover_idx.and_then(|i| sites.get(i)) {
        Some(s) => hmstat_tip_site(s),
        None => hmstat_tip_site_tiers(d),
    };
    resp.on_hover_text(tip)
}

// ============================================================================
// 模块 11：失败诊断
// ============================================================================

/// 失败原因展示行数上限。
pub fn hmstat_fail_rows(size: HmSize, narrow: bool) -> usize {
    match size {
        HmSize::S => 1,
        HmSize::M => 2,
        HmSize::L => {
            if narrow {
                2
            } else {
                3
            }
        }
        HmSize::XL => {
            if narrow {
                3
            } else {
                5
            }
        }
    }
}

pub fn hmstat_mod_fail_diag(ui: &mut Ui, col: &Colors, size: HmSize, key: &str, d: &HmStatsData) -> Response {
    let module = HmModule::FailDiag;
    let (rect, p, inner, resp) = full_card(ui, col, module, size, key);
    let narrow = hmstat_narrow(size, rect.width());
    let lay = hmstat_layout(size);
    let fails = &d.fails;
    let sum = hmstat_fail_total(fails);
    let total = if sum > 0.0 { sum } else { hmstat_pos(d.fail) };
    let cap = hmstat_fail_rows(size, narrow);
    let sorted = hmstat_sorted_fails(fails, cap);
    let bad_c = col.bad();
    let warn_c = col.warn();
    let accent = col.accent;
    let sf = pt::ui_font(lay.small_px);
    let sub = if d.window_label.trim().is_empty() {
        "失败原因归因与占比".to_string()
    } else {
        format!("{} · 失败原因归因", d.window_label.trim())
    };
    let badge_s = format!("共 {} 次失败", hmstat_fmt_count(total));
    let body_top = paint_header(&p, col, inner, size, module.title(), &sub, Some((&badge_s, bad_c)));
    let body = body_of(inner, body_top);
    let mut hover_idx: Option<usize> = None;
    if fails.is_empty() || sorted.is_empty() || total <= 0.0 {
        paint_empty(&p, col, body, "暂无失败记录", size);
        return resp.on_hover_text(hmstat_tip_fail_diag(d));
    }
    let top_i = sorted[0];
    let top = &fails[top_i];
    let top_name = if top.label.trim().is_empty() { "(未分类)".to_string() } else { top.label.trim().to_string() };
    let top_pct = hmstat_fail_share(top.count, total);
    match size {
        HmSize::S => {
            let total_txt = hmstat_fmt_count(total);
            paint_fit(&p, &total_txt, Pos2::new(body.min.x, body.min.y + 15.0), Align2::LEFT_CENTER, bad_c, lay.value_px, body.width() * 0.34, true, false);
            let rx = body.min.x + body.width() * 0.38;
            let rw = body.max.x - rx;
            let l1 = format!("首要原因 {:.0}%", top_pct);
            let l1t = hmstat_ellipsis(&p, &l1, &pt::bold_font(lay.small_px), rw);
            p.text(Pos2::new(rx, body.min.y + 8.0), Align2::LEFT_CENTER, l1t, pt::bold_font(lay.small_px), col.ink);
            let l2 = format!("{} 次 · {} 类", hmstat_fmt_count(hmstat_pos(top.count)), fails.len());
            let l2t = hmstat_ellipsis(&p, &l2, &sf, rw);
            p.text(Pos2::new(rx, body.min.y + 21.0), Align2::LEFT_CENTER, l2t, sf.clone(), col.muted);
            let bar = Rect::from_min_max(Pos2::new(body.min.x, body.max.y - 22.0), Pos2::new(body.max.x, body.max.y - 16.0));
            paint_track_bar(&p, col, bar, (top_pct / 100.0) as f32, bad_c, 3);
            let foot = if narrow { top_name.clone() } else { format!("{} · 占失败 {:.1}%", top_name, top_pct) };
            let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
            p.text(Pos2::new(body.min.x, body.max.y - 7.0), Align2::LEFT_CENTER, ft, sf.clone(), col.muted);
        }
        HmSize::M => {
            let sf2 = pt::ui_font(lay.small_px);
            let summary_w = body.width() * 0.32;
            paint_fit(&p, &format!("{}", hmstat_fmt_count(total)), Pos2::new(body.min.x, body.min.y + 16.0), Align2::LEFT_CENTER, bad_c, lay.value_px, (summary_w - 6.0).max(8.0), true, false);
            let st = format!("共 {} 类原因", fails.len());
            let stt = hmstat_ellipsis(&p, &st, &sf2, (summary_w - 6.0).max(0.0));
            p.text(Pos2::new(body.min.x, body.min.y + 36.0), Align2::LEFT_CENTER, stt, sf2.clone(), col.muted);
            let rx0 = body.min.x + summary_w + 8.0;
            let rx1 = body.max.x;
            let rw = (rx1 - rx0).max(0.0);
            let rows_area_h = (body.height() - 2.0).max(0.0);
            let row_h = (rows_area_h / sorted.len().max(1) as f32).min(34.0);
            for (ri, &fi) in sorted.iter().enumerate() {
                let f = &fails[fi];
                let y0 = body.min.y + ri as f32 * row_h;
                let row = Rect::from_min_size(Pos2::new(rx0, y0), Vec2::new(rw, row_h));
                let hovered = resp.hover_pos().map(|hp| row.contains(hp)).unwrap_or(false);
                paint_row_bg(&p, col, row, hovered);
                if hovered {
                    hover_idx = Some(fi);
                }
                let pct = hmstat_fail_share(f.count, total);
                let label = if f.label.trim().is_empty() { "(未分类)".to_string() } else { f.label.trim().to_string() };
                let val = format!("{} · {:.0}%", hmstat_fmt_count(hmstat_pos(f.count)), pct);
                let vf = pt::bold_font((lay.small_px - 0.2).max(8.0));
                let vw = pt::tw(&p, &val, &vf);
                let name_max = (rw - vw - 8.0).max(12.0);
                let nt = hmstat_ellipsis(&p, &label, &pt::bold_font((lay.small_px - 0.2).max(8.0)), name_max);
                p.text(Pos2::new(rx0 + 2.0, y0 + row_h * 0.34), Align2::LEFT_CENTER, nt, pt::bold_font((lay.small_px - 0.2).max(8.0)), col.ink);
                p.text(Pos2::new(rx1, y0 + row_h * 0.34), Align2::RIGHT_CENTER, val, vf, col.muted);
                let bar_y = y0 + row_h * 0.68;
                let bar = Rect::from_min_max(Pos2::new(rx0 + 2.0, bar_y), Pos2::new(rx1, bar_y + 4.0));
                let c = if ri == 0 { bad_c } else { pt::mix(bad_c, warn_c, (ri as f32 * 0.3).min(0.8)) };
                paint_track_bar(&p, col, bar, (pct / 100.0) as f32, c, 2);
            }
        }
        HmSize::L => {
            if narrow {
                let summary_w = body.width() * 0.34;
                paint_fit(&p, &format!("{}", hmstat_fmt_count(total)), Pos2::new(body.min.x, body.min.y + 18.0), Align2::LEFT_CENTER, bad_c, lay.value_px, (summary_w - 6.0).max(8.0), true, false);
                let st = format!("失败 · {} 类", fails.len());
                let stt = hmstat_ellipsis(&p, &st, &sf, (summary_w - 6.0).max(0.0));
                p.text(Pos2::new(body.min.x, body.min.y + 40.0), Align2::LEFT_CENTER, stt, sf.clone(), col.muted);
                let st2 = format!("首要 {:.0}%", top_pct);
                let st2t = hmstat_ellipsis(&p, &st2, &sf, (summary_w - 6.0).max(0.0));
                p.text(Pos2::new(body.min.x, body.min.y + 56.0), Align2::LEFT_CENTER, st2t, sf.clone(), col.muted);
                let rx0 = body.min.x + summary_w + 8.0;
                let rx1 = body.max.x;
                let rw = (rx1 - rx0).max(0.0);
                let row_h = ((body.height() - 6.0) / sorted.len().max(1) as f32).min(48.0);
                for (ri, &fi) in sorted.iter().enumerate() {
                    let f = &fails[fi];
                    let y0 = body.min.y + ri as f32 * row_h;
                    let row = Rect::from_min_size(Pos2::new(rx0, y0), Vec2::new(rw, row_h));
                    let hovered = resp.hover_pos().map(|hp| row.contains(hp)).unwrap_or(false);
                    paint_row_bg(&p, col, row, hovered);
                    if hovered {
                        hover_idx = Some(fi);
                    }
                    let pct = hmstat_fail_share(f.count, total);
                    let label = if f.label.trim().is_empty() { "(未分类)".to_string() } else { f.label.trim().to_string() };
                    let val = format!("{} · {:.1}%", hmstat_fmt_count(hmstat_pos(f.count)), pct);
                    let vf = pt::bold_font(lay.small_px);
                    let vw = pt::tw(&p, &val, &vf);
                    let name_max = (rw - vw - 8.0).max(12.0);
                    let nt = hmstat_ellipsis(&p, &label, &pt::bold_font(lay.small_px), name_max);
                    p.text(Pos2::new(rx0 + 2.0, y0 + row_h * 0.32), Align2::LEFT_CENTER, nt, pt::bold_font(lay.small_px), col.ink);
                    p.text(Pos2::new(rx1, y0 + row_h * 0.32), Align2::RIGHT_CENTER, val, vf, col.muted);
                    let bar = Rect::from_min_max(Pos2::new(rx0 + 2.0, y0 + row_h * 0.64), Pos2::new(rx1, y0 + row_h * 0.64 + 5.0));
                    let c = if ri == 0 { bad_c } else { pt::mix(bad_c, warn_c, (ri as f32 * 0.28).min(0.8)) };
                    paint_track_bar(&p, col, bar, (pct / 100.0) as f32, c, 3);
                }
            } else {
                let split = body.min.x + body.width() * 0.36;
                let sf2 = sf.clone();
                let total_txt = hmstat_fmt_count(total);
                paint_fit(&p, &total_txt, Pos2::new(body.min.x, body.min.y + 28.0), Align2::LEFT_CENTER, bad_c, lay.value_px, (split - body.min.x - 16.0).max(8.0), true, false);
                p.text(Pos2::new(body.min.x, body.min.y + 4.0), Align2::LEFT_CENTER, "失败总数", sf2.clone(), col.muted);
                let l1 = format!("{} 类原因 · 首要占 {:.1}%", fails.len(), top_pct);
                let l1t = hmstat_ellipsis(&p, &l1, &sf2, (split - body.min.x - 16.0).max(0.0));
                p.text(Pos2::new(body.min.x, body.min.y + 58.0), Align2::LEFT_CENTER, l1t, sf2.clone(), col.muted);
                let l2 = format!("头号原因：{}", top_name);
                let l2t = hmstat_ellipsis(&p, &l2, &sf2, (split - body.min.x - 16.0).max(0.0));
                p.text(Pos2::new(body.min.x, body.min.y + 74.0), Align2::LEFT_CENTER, l2t, sf2.clone(), col.muted);
                let issue_w = (split - body.min.x - 16.0).max(0.0).min(90.0);
                let _ = issue_w;
                p.vline(split, egui::Rangef::new(body.min.y + 3.0, body.max.y - 22.0), Stroke::new(1.0, col.divider()));
                let rx0 = split + 14.0;
                let rx1 = body.max.x;
                let rw = (rx1 - rx0).max(0.0);
                let gap = 5.0;
                let rh = ((body.height() - 26.0 - gap * (sorted.len().saturating_sub(1) as f32)) / sorted.len().max(1) as f32).max(22.0);
                for (ri, &fi) in sorted.iter().enumerate() {
                    let f = &fails[fi];
                    let y0 = body.min.y + ri as f32 * (rh + gap);
                    let row = Rect::from_min_size(Pos2::new(rx0, y0), Vec2::new(rw, rh));
                    let hovered = resp.hover_pos().map(|hp| row.contains(hp)).unwrap_or(false);
                    paint_row_bg(&p, col, row, hovered);
                    if hovered {
                        hover_idx = Some(fi);
                    }
                    let pct = hmstat_fail_share(f.count, total);
                    let label = if f.label.trim().is_empty() { "(未分类)".to_string() } else { f.label.trim().to_string() };
                    let val = format!("{} · {:.1}%", hmstat_fmt_count(hmstat_pos(f.count)), pct);
                    let vf = pt::bold_font(lay.small_px);
                    let vw = pt::tw(&p, &val, &vf);
                    let nt = hmstat_ellipsis(&p, &label, &pt::bold_font(lay.small_px), (rw - vw - 10.0).max(12.0));
                    p.text(Pos2::new(rx0 + 2.0, y0 + 8.0), Align2::LEFT_CENTER, nt, pt::bold_font(lay.small_px), col.ink);
                    p.text(Pos2::new(rx1, y0 + 8.0), Align2::RIGHT_CENTER, val, vf, col.muted);
                    let bar = Rect::from_min_max(Pos2::new(rx0 + 2.0, y0 + rh - 10.0), Pos2::new(rx1, y0 + rh - 5.0));
                    let c = if ri == 0 { bad_c } else { pt::mix(bad_c, warn_c, (ri as f32 * 0.28).min(0.8)) };
                    paint_track_bar(&p, col, bar, (pct / 100.0) as f32, c, 3);
                }
                let foot = format!("共 {} 次失败 · 展示前 {} 类原因", hmstat_fmt_count(total), sorted.len());
                let ft = hmstat_ellipsis(&p, &foot, &sf2, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, ft, sf2, col.muted);
            }
        }
        HmSize::XL => {
            let summary_w = if narrow { body.width() * 0.36 } else { body.width() * 0.30 };
            let left_x = body.min.x;
            let left_w = (summary_w - 14.0).max(8.0);
            paint_fit(&p, &format!("{}", hmstat_fmt_count(total)), Pos2::new(left_x, body.min.y + 28.0), Align2::LEFT_CENTER, bad_c, lay.value_px, left_w, true, false);
            p.text(Pos2::new(left_x, body.min.y + 4.0), Align2::LEFT_CENTER, "失败总数", sf.clone(), col.muted);
            let l1 = format!("{} 类失败原因", fails.len());
            let l1t = hmstat_ellipsis(&p, &l1, &sf, left_w);
            p.text(Pos2::new(left_x, body.min.y + 60.0), Align2::LEFT_CENTER, l1t, sf.clone(), col.muted);
            let l2 = format!("首要 {} · {:.1}%", top_name, top_pct);
            let l2t = hmstat_ellipsis(&p, &l2, &sf, left_w);
            p.text(Pos2::new(left_x, body.min.y + 76.0), Align2::LEFT_CENTER, l2t, sf.clone(), col.muted);
            let ring_r = (left_w.min(58.0) * 0.42).clamp(22.0, 34.0);
            let ring_c = Pos2::new(left_x + ring_r + 4.0, body.max.y - ring_r - 8.0);
            let ring_segs: Vec<(f64, Color32)> = sorted
                .iter()
                .enumerate()
                .map(|(ri, &fi)| (hmstat_pos(fails[fi].count), if ri == 0 { bad_c } else { pt::mix(bad_c, warn_c, (ri as f32 * 0.25).min(0.8)) }))
                .collect();
            paint_ring(&p, col, ring_c, ring_r, 8.0, &ring_segs, false);
            paint_ring_center(&p, col, ring_c, ring_r, 8.0, &format!("{:.0}%", top_pct), "首要", 13.0, 7.6, col.ink);
            let split = body.min.x + summary_w;
            p.vline(split, egui::Rangef::new(body.min.y + 4.0, body.max.y - 4.0), Stroke::new(1.0, col.divider()));
            let rx0 = split + 14.0;
            let rx1 = body.max.x;
            let rw = (rx1 - rx0).max(0.0);
            let row_h = ((body.height() - 6.0) / sorted.len().max(1) as f32).min(34.0);
            for (ri, &fi) in sorted.iter().enumerate() {
                let f = &fails[fi];
                let y0 = body.min.y + ri as f32 * row_h;
                let row = Rect::from_min_size(Pos2::new(rx0, y0), Vec2::new(rw, row_h));
                let hovered = resp.hover_pos().map(|hp| row.contains(hp)).unwrap_or(false);
                paint_row_bg(&p, col, row, hovered);
                if hovered {
                    hover_idx = Some(fi);
                }
                let pct = hmstat_fail_share(f.count, total);
                let label = if f.label.trim().is_empty() { "(未分类)".to_string() } else { f.label.trim().to_string() };
                let val = format!("{} · {:.1}%", hmstat_fmt_count(hmstat_pos(f.count)), pct);
                let vf = pt::bold_font(lay.small_px);
                let vw = pt::tw(&p, &val, &vf);
                let bar_area_w = if narrow { 0.0 } else { (rw * 0.34).clamp(50.0, 160.0) };
                let name_max = if narrow {
                    (rw - vw - 10.0).max(12.0)
                } else {
                    (rw - vw - bar_area_w - 18.0).max(12.0)
                };
                let nt = hmstat_ellipsis(&p, &label, &pt::bold_font(lay.small_px), name_max);
                p.text(Pos2::new(rx0 + 2.0, y0 + row_h * 0.36), Align2::LEFT_CENTER, nt, pt::bold_font(lay.small_px), col.ink);
                if !narrow && bar_area_w > 0.0 {
                    let bar_x = rx1 - vw - bar_area_w - 12.0;
                    let tr = Rect::from_min_max(Pos2::new(bar_x, y0 + row_h * 0.36 - 3.5), Pos2::new(bar_x + bar_area_w, y0 + row_h * 0.36 + 3.5));
                    let c = if ri == 0 { bad_c } else { pt::mix(bad_c, warn_c, (ri as f32 * 0.25).min(0.8)) };
                    paint_track_bar(&p, col, tr, (pct / 100.0) as f32, c, 3);
                }
                p.text(Pos2::new(rx1, y0 + row_h * 0.36), Align2::RIGHT_CENTER, val, vf, col.muted);
                if !narrow && row_h >= 26.0 {
                    let sub_b = format!("占全部失败 {:.1}% · {} 次", pct, hmstat_fmt_count(hmstat_pos(f.count)));
                    let sbt = hmstat_ellipsis(&p, &sub_b, &pt::ui_font((lay.small_px - 1.2).max(8.0)), rw);
                    p.text(Pos2::new(rx0 + 2.0, y0 + row_h * 0.72), Align2::LEFT_CENTER, sbt, pt::ui_font((lay.small_px - 1.2).max(8.0)), col.muted);
                }
            }
        }
    }
    let tip = match hover_idx.and_then(|i| fails.get(i)) {
        Some(f) => hmstat_tip_fail(f, hmstat_fail_share(f.count, total)),
        None => hmstat_tip_fail_diag(d),
    };
    resp.on_hover_text(tip)
}

// ============================================================================
// 模块 12：额度余额
// ============================================================================

/// 额度总览：(已用合计, 上限合计, 剩余合计, 已用百分比)。
pub fn hmstat_quota_summary(quotas: &[HmQuota]) -> (f64, f64, f64, f64) {
    let mut used = 0.0f64;
    let mut limit = 0.0f64;
    for q in quotas {
        let u = hmstat_pos(q.used);
        let l = hmstat_pos(q.limit);
        if used + u <= f64::MAX / 2.0 {
            used += u;
        }
        if limit + l <= f64::MAX / 2.0 {
            limit += l;
        }
    }
    let remaining = hmstat_quota_remaining(used, limit);
    let pct = hmstat_quota_pct(used, limit);
    (used, limit, remaining, pct)
}

/// 额度告警排序：用量百分比高者在前（同值按名称、下标），并截取前 `cap` 项下标。
pub fn hmstat_sorted_quotas(quotas: &[HmQuota], cap: usize) -> Vec<usize> {
    if cap == 0 {
        return Vec::new();
    }
    let mut idxs: Vec<usize> = (0..quotas.len()).collect();
    idxs.sort_by(|&a, &b| {
        let pa = hmstat_quota_raw_pct(quotas[a].used, quotas[a].limit);
        let pb = hmstat_quota_raw_pct(quotas[b].used, quotas[b].limit);
        pb.partial_cmp(&pa)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| quotas[a].name.cmp(&quotas[b].name))
            .then_with(|| a.cmp(&b))
    });
    idxs.truncate(cap);
    idxs
}

fn quota_label(q: &HmQuota, idx: usize) -> String {
    let t = q.name.trim();
    if t.is_empty() {
        format!("额度 #{}", idx + 1)
    } else {
        t.to_string()
    }
}

pub fn hmstat_mod_quota(ui: &mut Ui, col: &Colors, size: HmSize, key: &str, d: &HmStatsData) -> Response {
    let module = HmModule::Quota;
    let (rect, p, inner, resp) = full_card(ui, col, module, size, key);
    let narrow = hmstat_narrow(size, rect.width());
    let lay = hmstat_layout(size);
    let quotas = &d.quotas;
    let (used_sum, limit_sum, remain_sum, used_pct) = hmstat_quota_summary(quotas);
    let low = hmstat_quota_low_count(quotas);
    let worst_level = hmstat_quota_level(used_sum, limit_sum);
    let accent = col.accent;
    let sf = pt::ui_font(lay.small_px);
    let _ = used_pct;
    let cap = hmstat_quota_rows(size, narrow);
    let sorted = hmstat_sorted_quotas(quotas, cap);
    let sub = if d.window_label.trim().is_empty() {
        "已用与剩余额度".to_string()
    } else {
        format!("{} · 已用 / 剩余", d.window_label.trim())
    };
    let badge_s = if low > 0 {
        format!("{} 项需关注", low)
    } else {
        "额度正常".to_string()
    };
    let badge_c = if low > 0 { quota_level_color(HmQuotaLevel::Watch, col) } else { col.ok() };
    let body_top = paint_header(&p, col, inner, size, module.title(), &sub, Some((&badge_s, badge_c)));
    let body = body_of(inner, body_top);
    let mut hover_idx: Option<usize> = None;
    if quotas.is_empty() || sorted.is_empty() {
        paint_empty(&p, col, body, "暂无额度配置", size);
        return resp.on_hover_text(hmstat_tip_quota_balance(d));
    }
    let worst_c = quota_level_color(worst_level, col);
    let quota_fill = |lvl: HmQuotaLevel| quota_level_color(lvl, col);
    let unit0 = quotas.first().map(|q| q.unit.trim().to_string()).unwrap_or_default();
    match size {
        HmSize::S => {
            let unit_txt: &str = if unit0.is_empty() { "可用" } else { unit0.as_str() };
            paint_value_unit(&p, &hmstat_fmt_count(remain_sum), unit_txt, body.min.x, body.min.y + 17.0, body.width() * 0.6, lay.value_px, worst_c, col.muted);
            let pct_txt = format!("已用 {:.0}%", used_pct);
            paint_fit(&p, &pct_txt, Pos2::new(body.max.x, body.min.y + 17.0), Align2::RIGHT_CENTER, col.ink, lay.small_px, body.width() * 0.36, true, false);
            let bar = Rect::from_min_max(Pos2::new(body.min.x, body.max.y - 21.0), Pos2::new(body.max.x, body.max.y - 15.0));
            if limit_sum > 0.0 {
                paint_track_bar(&p, col, bar, (used_pct / 100.0) as f32, worst_c, 3);
            } else {
                paint_track_bar(&p, col, bar, 0.0, worst_c, 3);
            }
            let foot = if narrow {
                format!("剩余 · {} 项额度", quotas.len())
            } else {
                format!("剩余 · 共 {} 项 · {} 项需关注", quotas.len(), low)
            };
            let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
            p.text(Pos2::new(body.min.x, body.max.y - 6.0), Align2::LEFT_CENTER, ft, sf.clone(), col.muted);
        }
        HmSize::M => {
            let row_h = ((body.height() - 10.0) / sorted.len().max(1) as f32).min(40.0);
            for (ri, &qi) in sorted.iter().enumerate() {
                let q = &quotas[qi];
                let level = hmstat_quota_level(q.used, q.limit);
                let c = quota_fill(level);
                let y0 = body.min.y + ri as f32 * row_h;
                let row = Rect::from_min_size(Pos2::new(body.min.x, y0), Vec2::new(body.width(), row_h));
                let hovered = resp.hover_pos().map(|hp| row.contains(hp)).unwrap_or(false);
                paint_row_bg(&p, col, row, hovered);
                if hovered {
                    hover_idx = Some(qi);
                }
                let label = quota_label(q, qi);
                let cy1 = y0 + row_h * 0.30;
                let cy2 = y0 + row_h * 0.64;
                let pill_w = if narrow { 0.0 } else { (lay.small_px + 22.0).min(row.width() * 0.30) };
                let name_max = (body.width() - pill_w - 8.0).max(12.0);
                let nt = hmstat_ellipsis(&p, &label, &pt::bold_font(lay.small_px), name_max);
                p.text(Pos2::new(body.min.x, cy1), Align2::LEFT_CENTER, nt, pt::bold_font(lay.small_px), col.ink);
                if pill_w > 0.0 {
                    let _ = paint_pill(&p, col, body.max.x, cy1, level.label(), c, (lay.small_px - 0.8).max(8.0), pill_w);
                }
                let rem = hmstat_quota_remaining(q.used, q.limit);
                let val = format!("余 {} / {}", hmstat_fmt_quota(rem, ""), hmstat_fmt_quota(hmstat_pos(q.limit), ""));
                let vf = pt::bold_font((lay.small_px - 0.4).max(8.0));
                let vw = pt::tw(&p, &val, &vf);
                let pct = hmstat_quota_pct(q.used, q.limit);
                let ptxt = format!("{:.0}%", pct);
                let pw = pt::tw(&p, &ptxt, &sf);
                let bar_w = (body.width() - vw - pw - 22.0).max(0.0);
                if !narrow && bar_w >= 18.0 {
                    let tr = Rect::from_min_max(Pos2::new(body.min.x, cy2 - 3.0), Pos2::new(body.min.x + bar_w, cy2 + 3.0));
                    paint_track_bar(&p, col, tr, (pct / 100.0) as f32, c, 3);
                }
                p.text(Pos2::new(body.max.x - pw - 6.0, cy2), Align2::RIGHT_CENTER, val, vf, col.ink);
                p.text(Pos2::new(body.max.x, cy2), Align2::RIGHT_CENTER, ptxt, sf.clone(), c);
            }
        }
        HmSize::L => {
            let sum_w = body.width() * 0.30;
            if !narrow {
                let remain_txt = hmstat_fmt_count(remain_sum);
                paint_fit(&p, &remain_txt, Pos2::new(body.min.x, body.min.y + 26.0), Align2::LEFT_CENTER, worst_c, lay.value_px, (sum_w - 16.0).max(8.0), true, false);
                p.text(Pos2::new(body.min.x, body.min.y + 4.0), Align2::LEFT_CENTER, "剩余合计", sf.clone(), col.muted);
                let l1 = format!("已用 {} / {}", hmstat_fmt_count(used_sum), hmstat_fmt_count(limit_sum));
                let l1t = hmstat_ellipsis(&p, &l1, &sf, (sum_w - 16.0).max(0.0));
                p.text(Pos2::new(body.min.x, body.min.y + 52.0), Align2::LEFT_CENTER, l1t, sf.clone(), col.muted);
                let l2 = format!("{:.1}% · {} 项需关注", used_pct, low);
                let l2t = hmstat_ellipsis(&p, &l2, &sf, (sum_w - 16.0).max(0.0));
                p.text(Pos2::new(body.min.x, body.min.y + 68.0), Align2::LEFT_CENTER, l2t, sf.clone(), col.muted);
                let bar = Rect::from_min_max(Pos2::new(body.min.x, body.min.y + 86.0), Pos2::new(body.min.x + sum_w - 16.0, body.min.y + 95.0));
                if limit_sum > 0.0 {
                    paint_track_bar(&p, col, bar, (used_pct / 100.0) as f32, worst_c, 4);
                }
            } else {
                let lx = body.min.x;
                let lw = body.width() * 0.44;
                p.text(Pos2::new(lx, body.min.y + 6.0), Align2::LEFT_CENTER, "剩余合计", sf.clone(), col.muted);
                paint_fit(&p, &hmstat_fmt_count(remain_sum), Pos2::new(lx, body.min.y + 28.0), Align2::LEFT_CENTER, worst_c, lay.value_px * 0.85, (lw - 6.0).max(8.0), true, false);
                let l1 = format!("已用 {:.0}% · {} 项告警", used_pct, low);
                let l1t = hmstat_ellipsis(&p, &l1, &sf, (lw - 6.0).max(0.0));
                p.text(Pos2::new(lx, body.max.y - 6.0), Align2::LEFT_CENTER, l1t, sf.clone(), col.muted);
                let bar = Rect::from_min_max(Pos2::new(lx, body.min.y + 46.0), Pos2::new(lx + lw - 8.0, body.min.y + 53.0));
                if limit_sum > 0.0 {
                    paint_track_bar(&p, col, bar, (used_pct / 100.0) as f32, worst_c, 3);
                }
            }
            let split = if narrow { body.min.x + body.width() * 0.46 } else { body.min.x + sum_w };
            p.vline(split, egui::Rangef::new(body.min.y + 3.0, body.max.y - 4.0), Stroke::new(1.0, col.divider()));
            let rx0 = split + 12.0;
            let rx1 = body.max.x;
            let rw = (rx1 - rx0).max(0.0);
            let row_h = ((body.height() - 4.0) / sorted.len().max(1) as f32).min(38.0);
            for (ri, &qi) in sorted.iter().enumerate() {
                let q = &quotas[qi];
                let level = hmstat_quota_level(q.used, q.limit);
                let c = quota_fill(level);
                let y0 = body.min.y + ri as f32 * row_h;
                let row = Rect::from_min_size(Pos2::new(rx0, y0), Vec2::new(rw, row_h));
                let hovered = resp.hover_pos().map(|hp| row.contains(hp)).unwrap_or(false);
                paint_row_bg(&p, col, row, hovered);
                if hovered {
                    hover_idx = Some(qi);
                }
                let label = quota_label(q, qi);
                let cy1 = y0 + row_h * 0.30;
                let cy2 = y0 + row_h * 0.66;
                let pill_w = if narrow { (lay.small_px + 22.0).min(rw * 0.36) } else { (lay.small_px + 22.0).min(rw * 0.26) };
                let nt = hmstat_ellipsis(&p, &label, &pt::bold_font(lay.small_px), (rw - pill_w - 8.0).max(12.0));
                p.text(Pos2::new(rx0, cy1), Align2::LEFT_CENTER, nt, pt::bold_font(lay.small_px), col.ink);
                let _ = paint_pill(&p, col, rx1, cy1, level.label(), c, (lay.small_px - 0.8).max(8.0), pill_w);
                let pct = hmstat_quota_pct(q.used, q.limit);
                let rem = hmstat_quota_remaining(q.used, q.limit);
                let rem_txt = format!("余 {} · {:.0}%", hmstat_fmt_quota(rem, ""), pct);
                let rw_txt = if narrow {
                    (rw * 0.42).max(24.0)
                } else {
                    (rw * 0.46).max(30.0)
                };
                let shown = hmstat_ellipsis(&p, &rem_txt, &sf, rw_txt);
                p.text(Pos2::new(rx1, cy1), Align2::RIGHT_CENTER, shown, sf.clone(), col.muted);
                let bar = Rect::from_min_max(Pos2::new(rx0, cy2 - 2.5), Pos2::new(rx1, cy2 + 2.5));
                paint_track_bar(&p, col, bar, (pct / 100.0) as f32, c, 3);
            }
            let foot = format!("共 {} 项额度 · 剩余 {}", quotas.len(), hmstat_fmt_count(remain_sum));
            let _ = foot;
        }
        HmSize::XL => {
            if narrow {
                let lx = body.min.x;
                p.text(Pos2::new(lx, body.min.y + 2.0), Align2::LEFT_CENTER, "剩余合计", sf.clone(), col.muted);
                paint_fit(&p, &hmstat_fmt_count(remain_sum), Pos2::new(lx, body.min.y + 24.0), Align2::LEFT_CENTER, worst_c, lay.value_px * 0.8, body.width() * 0.5, true, false);
                let pct_txt = format!("已用 {:.0}%", used_pct);
                paint_fit(&p, &pct_txt, Pos2::new(body.max.x, body.min.y + 24.0), Align2::RIGHT_CENTER, col.ink, lay.small_px, body.width() * 0.38, true, false);
                let bar = Rect::from_min_max(Pos2::new(body.min.x, body.min.y + 42.0), Pos2::new(body.max.x, body.min.y + 49.0));
                paint_track_bar(&p, col, bar, (used_pct / 100.0) as f32, worst_c, 3);
                let list_top = body.min.y + 58.0;
                let list_h = (body.max.y - list_top).max(0.0);
                let row_h = (list_h / sorted.len().max(1) as f32).min(30.0);
                for (ri, &qi) in sorted.iter().enumerate() {
                    let q = &quotas[qi];
                    let level = hmstat_quota_level(q.used, q.limit);
                    let c = quota_fill(level);
                    let y0 = list_top + ri as f32 * row_h;
                    let row = Rect::from_min_size(Pos2::new(body.min.x, y0), Vec2::new(body.width(), row_h));
                    let hovered = resp.hover_pos().map(|hp| row.contains(hp)).unwrap_or(false);
                    paint_row_bg(&p, col, row, hovered);
                    if hovered {
                        hover_idx = Some(qi);
                    }
                    let cy = y0 + row_h * 0.5;
                    let label = quota_label(q, qi);
                    let pct = hmstat_quota_pct(q.used, q.limit);
                    let rem = hmstat_quota_remaining(q.used, q.limit);
                    let val = format!("余 {} · {:.0}%", hmstat_fmt_quota(rem, ""), pct);
                    let vf = pt::bold_font((lay.small_px - 0.2).max(8.0));
                    let vw = pt::tw(&p, &val, &vf);
                    let nt = hmstat_ellipsis(&p, &label, &pt::bold_font((lay.small_px - 0.2).max(8.0)), (body.width() - vw - 10.0).max(12.0));
                    p.text(Pos2::new(body.min.x + 2.0, cy - 5.0), Align2::LEFT_CENTER, nt, pt::bold_font((lay.small_px - 0.2).max(8.0)), col.ink);
                    p.text(Pos2::new(body.max.x, cy - 5.0), Align2::RIGHT_CENTER, val, vf, col.ink);
                    let bar = Rect::from_min_max(Pos2::new(body.min.x + 2.0, cy + 6.0), Pos2::new(body.max.x, cy + 9.0));
                    paint_track_bar(&p, col, bar, (pct / 100.0) as f32, c, 2);
                }
            } else {
                let gap = 8.0;
                let tw = ((body.width() - gap * 2.0) / 3.0).max(8.0);
                let th = 48.0f32.min(body.height() * 0.30);
                let tiles = [
                    ("剩余合计", hmstat_fmt_count(remain_sum), worst_c, format!("已用 {:.1}%", used_pct)),
                    ("已用合计", hmstat_fmt_count(used_sum), col.ink, format!("上限 {}", hmstat_fmt_count(limit_sum))),
                    ("额度项", format!("{}", quotas.len()), badge_c, format!("{} 项需关注", low)),
                ];
                for (i, (lab, val, c, subline)) in tiles.iter().enumerate() {
                    let tr = Rect::from_min_size(Pos2::new(body.min.x + i as f32 * (tw + gap), body.min.y), Vec2::new(tw, th));
                    p.rect_filled(tr, CornerRadius::same(9), pt::mix(col.surface, col.elevated, 0.55));
                    p.rect(tr, CornerRadius::same(9), Color32::TRANSPARENT, Stroke::new(1.0, col.divider()), StrokeKind::Inside);
                    p.rect_filled(
                        Rect::from_min_size(tr.min + Vec2::new(1.0, 0.0), Vec2::new((tr.width() - 2.0).max(0.0), 2.2)),
                        CornerRadius::same(1),
                        *c,
                    );
                    p.text(Pos2::new(tr.min.x + 10.0, tr.min.y + 12.0), Align2::LEFT_CENTER, *lab, sf.clone(), col.muted);
                    paint_fit(&p, val, Pos2::new(tr.min.x + 10.0, tr.min.y + 28.0), Align2::LEFT_CENTER, *c, lay.value_px * 0.55, (tr.width() - 20.0).max(8.0), true, false);
                    let tiny = pt::ui_font((lay.small_px - 1.2).max(8.0));
                    let st = hmstat_ellipsis(&p, subline, &tiny, (tr.width() - 20.0).max(0.0));
                    p.text(Pos2::new(tr.min.x + 10.0, tr.min.y + th - 8.0), Align2::LEFT_CENTER, st, tiny, col.muted);
                }
                let list_top = body.min.y + th + 12.0;
                let list_h = (body.max.y - list_top - 10.0).max(0.0);
                let row_h = (list_h / sorted.len().max(1) as f32).min(lay.row_h + 2.0);
                for (ri, &qi) in sorted.iter().enumerate() {
                    let q = &quotas[qi];
                    let level = hmstat_quota_level(q.used, q.limit);
                    let c = quota_fill(level);
                    let y0 = list_top + ri as f32 * row_h;
                    let row = Rect::from_min_size(Pos2::new(body.min.x, y0), Vec2::new(body.width(), row_h));
                    let hovered = resp.hover_pos().map(|hp| row.contains(hp)).unwrap_or(false);
                    paint_row_bg(&p, col, row, hovered);
                    if hovered {
                        hover_idx = Some(qi);
                    }
                    let cy = y0 + row_h * 0.5;
                    let label = quota_label(q, qi);
                    let pct = hmstat_quota_pct(q.used, q.limit);
                    let rem = hmstat_quota_remaining(q.used, q.limit);
                    let pill_w = (lay.small_px + 24.0).min(body.width() * 0.2);
                    let name_max = (body.width() * 0.24).max(40.0);
                    let nt = hmstat_ellipsis(&p, &label, &pt::bold_font(lay.small_px), name_max);
                    p.text(Pos2::new(body.min.x + 2.0, cy), Align2::LEFT_CENTER, nt, pt::bold_font(lay.small_px), col.ink);
                    let _ = paint_pill(&p, col, body.min.x + name_max + 12.0, cy, level.label(), c, (lay.small_px - 0.8).max(8.0), pill_w);
                    let rem_txt = format!("余 {}", hmstat_fmt_quota(rem, &q.unit));
                    let vf = pt::bold_font(lay.small_px);
                    let vw = pt::tw(&p, &rem_txt, &vf);
                    let pw = pt::tw(&p, &format!("{:.0}%", pct), &sf);
                    let bar_x = body.min.x + name_max + pill_w + 24.0;
                    let bar_x1 = body.max.x - vw - pw - 24.0;
                    if bar_x1 - bar_x >= 16.0 {
                        let bar = Rect::from_min_max(Pos2::new(bar_x, cy - 3.5), Pos2::new(bar_x1, cy + 3.5));
                        paint_track_bar(&p, col, bar, (pct / 100.0) as f32, c, 3);
                    }
                    p.text(Pos2::new(body.max.x - pw - 10.0, cy), Align2::RIGHT_CENTER, rem_txt, vf, col.ink);
                    p.text(Pos2::new(body.max.x, cy), Align2::RIGHT_CENTER, format!("{:.0}%", pct), sf.clone(), c);
                }
                let foot = format!("共 {} 项额度 · 按用量降序展示前 {} 项", quotas.len(), sorted.len());
                let ft = hmstat_ellipsis(&p, &foot, &sf, body.width());
                p.text(Pos2::new(body.min.x, body.max.y - 4.0), Align2::LEFT_CENTER, ft, sf.clone(), col.muted);
            }
        }
    }
    let tip = match hover_idx.and_then(|i| quotas.get(i)) {
        Some(q) => hmstat_tip_quota(q),
        None => hmstat_tip_quota_balance(d),
    };
    resp.on_hover_text(tip)
}

// ============================================================================
// 统一分发入口
// ============================================================================

/// 按模块枚举分发到对应渲染函数，签名与 `hmstat_mod_*` 一致。
pub fn hmstat_render(
    ui: &mut Ui,
    col: &Colors,
    size: HmSize,
    key: &str,
    module: HmModule,
    d: &HmStatsData,
) -> Response {
    match module {
        HmModule::Counts => hmstat_mod_counts(ui, col, size, key, d),
        HmModule::AttemptRing => hmstat_mod_attempt_ring(ui, col, size, key, d),
        HmModule::SuccessRate => hmstat_mod_success_rate(ui, col, size, key, d),
        HmModule::RateReadout => hmstat_mod_rate_readout(ui, col, size, key, d),
        HmModule::TotalRate => hmstat_mod_total_rate(ui, col, size, key, d),
        HmModule::Latency => hmstat_mod_latency(ui, col, size, key, d),
        HmModule::TrendLine => hmstat_mod_trend_line(ui, col, size, key, d),
        HmModule::AttemptBars => hmstat_mod_attempt_bars(ui, col, size, key, d),
        HmModule::ModelHeat => hmstat_mod_model_heat(ui, col, size, key, d),
        HmModule::SiteTiers => hmstat_mod_site_tiers(ui, col, size, key, d),
        HmModule::FailDiag => hmstat_mod_fail_diag(ui, col, size, key, d),
        HmModule::Quota => hmstat_mod_quota(ui, col, size, key, d),
    }
}

// ============================================================================
// 单元测试（纯函数 / 几何 / 排序 / 格式化 / Id）
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() <= eps
    }

    fn approx_f32(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    fn sample_data() -> HmStatsData {
        HmStatsData {
            ok: 900.0,
            fail: 100.0,
            attempts: 1100.0,
            attempt_success_rate: None,
            success_rate: None,
            sla_target_pct: 95.0,
            rate_per_min: 120.0,
            rate_per_sec: 2.0,
            peak_rate_per_min: 180.0,
            rate_series: vec![20.0, 60.0, 40.0, 90.0],
            total_rate_per_min: 150.0,
            ok_rate_per_min: 130.0,
            fail_rate_per_min: 20.0,
            avg_ms: 1200.0,
            ttft_ms: 300.0,
            p50_ms: 900.0,
            p95_ms: 2600.0,
            buckets: vec![
                HmBucket::new("10:00", 10.0, 2.0),
                HmBucket::new("10:05", 20.0, 4.0),
                HmBucket::with_attempts("10:10", 15.0, 5.0, 25.0),
            ],
            models: vec![
                HmModelRow::new("gpt-4o", 120.0),
                HmModelRow::new("claude", 80.0),
                HmModelRow::new("gemini", 200.0),
            ],
            sites: vec![
                HmSiteRow::new("api-a", 50.0, HmGrade::A),
                HmSiteRow::new("api-b", 30.0, HmGrade::C),
                HmSiteRow::new("api-c", 80.0, HmGrade::B),
                HmSiteRow::new("api-d", 10.0, HmGrade::D),
            ],
            fails: vec![
                HmFailReason::new("timeout", 30.0),
                HmFailReason::new("429", 50.0),
                HmFailReason::new("5xx", 20.0),
            ],
            quotas: vec![
                HmQuota::new("日额度", 800.0, 1000.0, "次"),
                HmQuota::new("月额度", 100.0, 1000.0, "次"),
                HmQuota::new("并发", 50.0, 50.0, ""),
            ],
            window_label: "近 24 小时".to_string(),
        }
    }

    #[test]
    fn size_from_width_and_labels() {
        assert_eq!(HmSize::from_width(f32::NAN), HmSize::M);
        assert_eq!(HmSize::from_width(f32::INFINITY), HmSize::M);
        assert_eq!(HmSize::from_width(0.0), HmSize::S);
        assert_eq!(HmSize::from_width(179.9), HmSize::S);
        assert_eq!(HmSize::from_width(180.0), HmSize::M);
        assert_eq!(HmSize::from_width(319.9), HmSize::M);
        assert_eq!(HmSize::from_width(320.0), HmSize::L);
        assert_eq!(HmSize::from_width(519.9), HmSize::L);
        assert_eq!(HmSize::from_width(520.0), HmSize::XL);
        let labels: Vec<&str> = HmSize::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(labels, vec!["S", "M", "L", "XL"]);
        for (i, s) in HmSize::ALL.iter().enumerate() {
            assert_eq!(s.index(), i);
        }
    }

    #[test]
    fn module_metadata_is_stable_and_unique() {
        assert_eq!(HmModule::ALL.len(), 12);
        assert_eq!(HMSTAT_ID_PREFIX, "hmstat_");
        let mut keys: Vec<&str> = HmModule::ALL.iter().map(|m| m.key()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), 12);
        for m in HmModule::ALL {
            assert!(!m.title().is_empty());
            assert!(!m.key().is_empty());
            for s in HmSize::ALL {
                assert!(hmstat_card_height(m, s) >= 96.0);
            }
            assert_eq!(hmstat_card_height(m, HmSize::XL), hmstat_card_height(m, HmSize::XL));
        }
        // 同一档位内，不同模块有稳定的高度预算；趋势 / 条形略高。
        assert!(hmstat_card_height(HmModule::TrendLine, HmSize::XL) > hmstat_card_height(HmModule::Counts, HmSize::XL));
        assert!(hmstat_card_height(HmModule::ModelHeat, HmSize::XL) > hmstat_card_height(HmModule::Counts, HmSize::XL));
    }

    #[test]
    fn layout_tiers_are_distinct_and_monotonic() {
        let ls: Vec<HmLayout> = HmSize::ALL.iter().map(|s| hmstat_layout(*s)).collect();
        for w in ls.windows(2) {
            let a = w[0];
            let b = w[1];
            assert!(b.pad > a.pad);
            assert!(b.title_px > a.title_px);
            assert!(b.value_px > a.value_px);
            assert!(b.header_h > a.header_h);
            assert!(b.row_h > a.row_h);
            assert!(b.gap > a.gap);
        }
        assert!(!ls[0].show_sub);
        assert!(!ls[1].show_sub);
        assert!(ls[2].show_sub);
        assert!(ls[3].show_sub);
        let heights: Vec<f32> = HmSize::ALL.iter().map(|s| hmstat_card_height(HmModule::Counts, *s)).collect();
        assert!(heights.windows(2).all(|w| w[1] > w[0]));
    }

    #[test]
    fn narrow_thresholds_follow_sizes() {
        // S < 120, M < 200, L < 300, XL < 420
        assert!(hmstat_narrow(HmSize::S, 119.9));
        assert!(!hmstat_narrow(HmSize::S, 120.0));
        assert!(hmstat_narrow(HmSize::M, 199.9));
        assert!(!hmstat_narrow(HmSize::M, 200.0));
        assert!(hmstat_narrow(HmSize::L, 299.9));
        assert!(!hmstat_narrow(HmSize::L, 300.0));
        assert!(hmstat_narrow(HmSize::XL, 419.9));
        assert!(!hmstat_narrow(HmSize::XL, 420.0));
        assert!(hmstat_narrow(HmSize::XL, f32::NAN));
        // 同一宽度下，更大档位更容易判定为窄宽。
        assert!(hmstat_narrow(HmSize::XL, 260.0));
        assert!(hmstat_narrow(HmSize::L, 260.0));
        assert!(!hmstat_narrow(HmSize::M, 260.0));
    }

    #[test]
    fn count_cleaning_and_attempts() {
        assert_eq!(hmstat_pos(f64::NAN), 0.0);
        assert_eq!(hmstat_pos(f64::INFINITY), 0.0);
        assert_eq!(hmstat_pos(f64::NEG_INFINITY), 0.0);
        assert_eq!(hmstat_pos(-5.0), 0.0);
        assert_eq!(hmstat_pos(-0.0).to_bits(), 0);
        assert_eq!(hmstat_pos(3.5), 3.5);
        let (ok, fail) = hmstat_ok_fail(-1.0, f64::NAN);
        assert_eq!((ok, fail), (0.0, 0.0));
        // 尝试次数至少不小于 ok + fail。
        assert_eq!(hmstat_attempts(10.0, 5.0, 0.0), 15.0);
        assert_eq!(hmstat_attempts(10.0, 5.0, 12.0), 15.0);
        assert_eq!(hmstat_attempts(10.0, 5.0, 20.0), 20.0);
        assert_eq!(hmstat_pending(10.0, 5.0, 20.0), 5.0);
        assert_eq!(hmstat_pending(10.0, 5.0, 0.0), 0.0);
        assert_eq!(hmstat_pending(-3.0, -2.0, -1.0), 0.0);
    }

    #[test]
    fn success_and_attempt_rates() {
        assert_eq!(hmstat_clamp_pct(-5.0), 0.0);
        assert_eq!(hmstat_clamp_pct(150.0), 100.0);
        assert_eq!(hmstat_clamp_pct(f64::NAN), 0.0);
        assert_eq!(hmstat_clamp_pct(-0.0).to_bits(), 0);
        assert!((hmstat_success_rate(90.0, 10.0, None) - 90.0).abs() < 1e-9);
        // 显式值优先；NaN / 无穷则回退公式。
        assert_eq!(hmstat_success_rate(90.0, 10.0, Some(88.8)), 88.8);
        assert_eq!(hmstat_success_rate(90.0, 10.0, Some(200.0)), 100.0);
        assert!((hmstat_success_rate(90.0, 10.0, Some(f64::NAN)) - 90.0).abs() < 1e-9);
        assert_eq!(hmstat_success_rate(0.0, 0.0, None), 0.0);
        assert_eq!(hmstat_success_rate(0.0, 10.0, None), 0.0);
        // 尝试成功率：成功 / 尝试，尝试数不足时按 ok + fail。
        assert!((hmstat_attempt_rate(90.0, 10.0, 110.0, None) - 90.0 / 110.0 * 100.0).abs() < 1e-9);
        assert!((hmstat_attempt_rate(90.0, 10.0, 50.0, None) - 90.0).abs() < 1e-9);
        assert_eq!(hmstat_attempt_rate(9.0, 1.0, 10.0, Some(77.7)), 77.7);
        assert_eq!(hmstat_attempt_rate(0.0, 0.0, 0.0, None), 0.0);
    }

    #[test]
    fn sla_target_and_rate_levels() {
        assert_eq!(hmstat_sla_target(0.0), HMSTAT_DEFAULT_SLA);
        assert_eq!(hmstat_sla_target(f64::NAN), HMSTAT_DEFAULT_SLA);
        assert_eq!(hmstat_sla_target(0.2), 1.0);
        assert_eq!(hmstat_sla_target(130.0), 100.0);
        assert_eq!(hmstat_sla_target(97.5), 97.5);
        assert_eq!(hmstat_rate_level(95.0, 95.0), HmRateLevel::OnTarget);
        assert_eq!(hmstat_rate_level(95.1, 95.0), HmRateLevel::OnTarget);
        assert_eq!(hmstat_rate_level(94.9, 95.0), HmRateLevel::Watch);
        assert_eq!(hmstat_rate_level(85.0, 95.0), HmRateLevel::Watch);
        assert_eq!(hmstat_rate_level(84.99, 95.0), HmRateLevel::Low);
        assert_eq!(hmstat_rate_level(0.0, 95.0), HmRateLevel::Low);
        assert_eq!(HmRateLevel::OnTarget.label(), "达标");
        assert_eq!(HmRateLevel::Watch.label(), "关注");
        assert_eq!(HmRateLevel::Low.label(), "偏低");
    }

    #[test]
    fn effective_rate_and_total_rate_parts() {
        assert_eq!(hmstat_effective_rate_per_min(120.0, 5.0), 120.0);
        assert_eq!(hmstat_effective_rate_per_min(0.0, 2.0), 120.0);
        assert_eq!(hmstat_effective_rate_per_min(f64::NAN, 1.5), 90.0);
        assert_eq!(hmstat_effective_rate_per_min(-1.0, f64::NAN), 0.0);
        // 明确给出成功 / 失败速率。
        let (t, ok, fail) = hmstat_total_rate_parts(150.0, 130.0, 20.0, 900.0, 100.0);
        assert_eq!((t, ok, fail), (150.0, 130.0, 20.0));
        // 总速率小于分项之和时自动抬高。
        let (t, ok, fail) = hmstat_total_rate_parts(100.0, 90.0, 30.0, 0.0, 0.0);
        assert_eq!((t, ok, fail), (120.0, 90.0, 30.0));
        // 分项缺失时按计数比例拆分。
        let (t, ok, fail) = hmstat_total_rate_parts(100.0, 0.0, 0.0, 90.0, 10.0);
        assert!(approx(t, 100.0, 1e-9));
        assert!(approx(ok, 90.0, 1e-9));
        assert!(approx(fail, 10.0, 1e-9));
        // 既无速率也无计数：全为 0。
        assert_eq!(hmstat_total_rate_parts(0.0, 0.0, 0.0, 0.0, 0.0), (0.0, 0.0, 0.0));
        assert_eq!(hmstat_total_rate_parts(f64::NAN, f64::NAN, f64::NAN, 5.0, 5.0), (0.0, 0.0, 0.0));
    }

    #[test]
    fn rate_and_latency_maxima() {
        assert_eq!(hmstat_rate_max(&[], 0.0, 0.0), 1.0);
        assert_eq!(hmstat_rate_max(&[10.0, 80.0, 30.0], 20.0, 50.0), 80.0);
        assert_eq!(hmstat_rate_max(&[f64::NAN, -5.0], 20.0, 50.0), 50.0);
        assert_eq!(hmstat_latency_max(0.0, 0.0, 0.0, 0.0), 1.0);
        assert_eq!(hmstat_latency_max(120.0, 300.0, 90.0, 2600.0), 2600.0);
        assert_eq!(hmstat_latency_max(f64::NAN, -1.0, 90.0, f64::INFINITY), 90.0);
    }

    #[test]
    fn ratio_and_number_formatting() {
        assert_eq!(hmstat_ratio_pct(30.0, 120.0), 25.0);
        assert_eq!(hmstat_ratio_pct(1.0, 0.0), 0.0);
        assert_eq!(hmstat_ratio_pct(-1.0, 120.0), 0.0);
        assert_eq!(hmstat_ratio_pct(5000.0, 1.0), 999.9);
        assert_eq!(hmstat_fmt_pct(12.34), "12.3%");
        assert_eq!(hmstat_fmt_pct(150.0), "100.0%");
        assert_eq!(hmstat_fmt_pct(f64::NAN), "0.0%");
        assert_eq!(hmstat_fmt_count(1234.0), "1,234");
        assert_eq!(hmstat_fmt_count(f64::INFINITY), "0");
        assert!(hmstat_fmt_count(15_000.0).contains('万'));
        assert!(hmstat_fmt_count(250_000_000.0).contains('亿'));
        assert_eq!(hmstat_fmt_ms(0.0), "—");
        assert_eq!(hmstat_fmt_ms(-10.0), "—");
        assert_eq!(hmstat_fmt_ms(5.0), "5.0 ms");
        assert_eq!(hmstat_fmt_ms(150.0), "150 ms");
        assert_eq!(hmstat_fmt_ms(999.0), "999 ms");
        assert_eq!(hmstat_fmt_ms(1000.0), "1.00 s");
        assert_eq!(hmstat_fmt_ms(1500.0), "1.50 s");
        assert_eq!(hmstat_fmt_rate(0.0, "/min"), "0 /min");
        assert_eq!(hmstat_fmt_rate(2500.0, "/min"), "2.5k /min");
        assert_eq!(hmstat_fmt_rate(1_500_000.0, "/min"), "1.5M /min");
        assert_eq!(hmstat_fmt_rate(120.0, ""), "120");
        assert_eq!(hmstat_fmt_rate(12.34, "/s"), "12.3 /s");
        assert_eq!(hmstat_fmt_quota(1500.0, "次"), "1,500 次");
        assert_eq!(hmstat_fmt_quota(-5.0, ""), "0");
    }

    #[test]
    fn axis_labels_and_ticks() {
        assert_eq!(hmstat_axis_label(f64::NAN, 10.0), "0");
        assert_eq!(hmstat_axis_label(1500.0, 1500.0), "1,500");
        assert_eq!(hmstat_axis_label(2.5, 10.0), "2.5");
        assert_eq!(hmstat_axis_label(3.0, 10.0), "3");
        let (max, ticks) = hmstat_nice_axis(95.0);
        assert!(max >= 95.0);
        assert_eq!(ticks.first().copied(), Some(0.0));
        assert!(approx(*ticks.last().unwrap(), max, 1e-9));
        assert!(ticks.len() >= 3 && ticks.len() <= 7);
        assert!(ticks.windows(2).all(|w| w[1] > w[0]));
        let (max0, ticks0) = hmstat_nice_axis(0.0);
        assert!(max0 > 0.0);
        assert!(ticks0.len() >= 3);
        let (max_n, ticks_n) = hmstat_nice_axis(f64::NAN);
        assert!(max_n > 0.0);
        assert!(!ticks_n.is_empty());
        let (max_big, ticks_big) = hmstat_nice_axis(8.7e6);
        assert!(max_big >= 8.7e6);
        assert!(ticks_big.len() >= 3 && ticks_big.len() <= 7);
        let tv = hmstat_tick_values(10.0, 4);
        assert_eq!(tv, vec![0.0, 2.5, 5.0, 7.5, 10.0]);
        assert_eq!(hmstat_tick_values(0.0, 0), vec![0.0, 1.0]);
    }

    #[test]
    fn line_points_and_line_hover() {
        let rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(100.0, 50.0));
        let pts = hmstat_line_points(rect, &[0.0, 50.0, 100.0], 100.0);
        assert_eq!(pts.len(), 3);
        assert!(approx_f32(pts[0].x, 0.0, 1e-4) && approx_f32(pts[0].y, 50.0, 1e-4));
        assert!(approx_f32(pts[1].x, 50.0, 1e-4) && approx_f32(pts[1].y, 25.0, 1e-4));
        assert!(approx_f32(pts[2].x, 100.0, 1e-4) && approx_f32(pts[2].y, 0.0, 1e-4));
        // 单点居中；越界值夹取到上下界。
        let one = hmstat_line_points(rect, &[999.0], 100.0);
        assert_eq!(one.len(), 1);
        assert!(approx_f32(one[0].x, 50.0, 1e-4));
        assert!(approx_f32(one[0].y, 0.0, 1e-4));
        let clamped = hmstat_line_points(rect, &[-5.0, f64::NAN], 100.0);
        assert!(clamped.iter().all(|p| approx_f32(p.y, 50.0, 1e-4)));
        // 空 / 非法矩形返回空。
        assert!(hmstat_line_points(rect, &[], 100.0).is_empty());
        let zero = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(0.0, 50.0));
        assert!(hmstat_line_points(zero, &[1.0, 2.0], 10.0).is_empty());
        // 折线 hover 下标。
        assert_eq!(hmstat_line_hover_idx(0.0, 0.0, 100.0, 3), Some(0));
        assert_eq!(hmstat_line_hover_idx(50.0, 0.0, 100.0, 3), Some(1));
        assert_eq!(hmstat_line_hover_idx(100.0, 0.0, 100.0, 3), Some(2));
        assert_eq!(hmstat_line_hover_idx(25.0, 0.0, 100.0, 3), Some(1));
        assert_eq!(hmstat_line_hover_idx(-1.0, 0.0, 100.0, 3), None);
        assert_eq!(hmstat_line_hover_idx(101.0, 0.0, 100.0, 3), None);
        assert_eq!(hmstat_line_hover_idx(f32::NAN, 0.0, 100.0, 3), None);
        assert_eq!(hmstat_line_hover_idx(10.0, 0.0, 100.0, 0), None);
        assert_eq!(hmstat_line_hover_idx(37.0, 0.0, 100.0, 1), Some(0));
    }

    #[test]
    fn bar_heights_and_fill_widths() {
        assert_eq!(hmstat_bar_h(50.0, 100.0, 40.0), 20.0);
        assert_eq!(hmstat_bar_h(200.0, 100.0, 40.0), 40.0);
        assert_eq!(hmstat_bar_h(-5.0, 100.0, 40.0), 0.0);
        assert_eq!(hmstat_bar_h(10.0, 0.0, 40.0), 0.0);
        assert_eq!(hmstat_bar_h(10.0, 100.0, f32::NAN), 0.0);
        assert_eq!(hmstat_bar_h(f64::NAN, 100.0, 40.0), 0.0);
        assert_eq!(hmstat_bar_fill_w(0.5, 100.0, 2.0), 50.0);
        assert_eq!(hmstat_bar_fill_w(0.001, 100.0, 2.0), 2.0);
        assert_eq!(hmstat_bar_fill_w(0.0, 100.0, 2.0), 0.0);
        assert_eq!(hmstat_bar_fill_w(f32::NAN, 100.0, 2.0), 0.0);
        assert_eq!(hmstat_bar_fill_w(0.5, 0.0, 2.0), 0.0);
        assert_eq!(hmstat_bar_fill_w(0.5, 1.0, 5.0), 1.0);
    }

    #[test]
    fn hover_index_helpers_and_sampling() {
        assert_eq!(hmstat_row_hover_idx(5.0, 0.0, 10.0, 3), Some(0));
        assert_eq!(hmstat_row_hover_idx(15.0, 0.0, 10.0, 3), Some(1));
        assert_eq!(hmstat_row_hover_idx(25.0, 0.0, 10.0, 3), Some(2));
        assert_eq!(hmstat_row_hover_idx(30.0, 0.0, 10.0, 3), None);
        assert_eq!(hmstat_row_hover_idx(-1.0, 0.0, 10.0, 3), None);
        assert_eq!(hmstat_row_hover_idx(5.0, 0.0, 0.0, 3), None);
        assert_eq!(hmstat_bar_hover_idx(0.0, 0.0, 100.0, 4), Some(0));
        assert_eq!(hmstat_bar_hover_idx(25.0, 0.0, 100.0, 4), Some(1));
        assert_eq!(hmstat_bar_hover_idx(99.9, 0.0, 100.0, 4), Some(3));
        assert_eq!(hmstat_bar_hover_idx(100.1, 0.0, 100.0, 4), None);
        assert_eq!(hmstat_bar_hover_idx(10.0, 0.0, 100.0, 0), None);
        assert_eq!(hmstat_sample_indices(0, 5), Vec::<usize>::new());
        assert_eq!(hmstat_sample_indices(5, 0), Vec::<usize>::new());
        assert_eq!(hmstat_sample_indices(4, 6), vec![0, 1, 2, 3]);
        assert_eq!(hmstat_sample_indices(10, 5), vec![0, 2, 5, 7, 9]);
        assert_eq!(hmstat_sample_indices(10, 1), vec![0]);
        assert_eq!(hmstat_window_indices(10, 4), vec![6, 7, 8, 9]);
        assert_eq!(hmstat_window_indices(3, 6), vec![0, 1, 2]);
        assert!(hmstat_window_indices(3, 0).is_empty());
        assert!(hmstat_window_indices(0, 4).is_empty());
    }

    #[test]
    fn truncate_label_respects_char_count() {
        assert_eq!(hmstat_truncate_label("abc", 5), "abc");
        assert_eq!(hmstat_truncate_label("abcdef", 4), "abc…");
        assert_eq!(hmstat_truncate_label("abcdef", 1), "…");
        assert_eq!(hmstat_truncate_label("abcdef", 0), "");
        assert_eq!(hmstat_truncate_label("中文标签名字", 4), "中文标…");
        assert_eq!(hmstat_truncate_label("", 3), "");
    }

    #[test]
    fn ring_geometry_and_arc_sampling() {
        assert_eq!(hmstat_ring_frac(50.0), 0.5);
        assert_eq!(hmstat_ring_frac(150.0), 1.0);
        assert_eq!(hmstat_ring_frac(-1.0), 0.0);
        assert_eq!(hmstat_ring_sweep(25.0), 90.0);
        let top = hmstat_ring_point(Pos2::ZERO, 10.0, -90.0);
        assert!(approx_f32(top.x, 0.0, 1e-4) && approx_f32(top.y, -10.0, 1e-4));
        let right = hmstat_ring_point(Pos2::ZERO, 10.0, 0.0);
        assert!(approx_f32(right.x, 10.0, 1e-4) && approx_f32(right.y, 0.0, 1e-4));
        assert_eq!(hmstat_ring_point(Pos2::ZERO, f32::NAN, 0.0), Pos2::ZERO);
        let pts = hmstat_arc_points(Pos2::ZERO, 10.0, 0.0, 90.0, 45.0);
        assert_eq!(pts.len(), 3);
        assert!(approx_f32(pts[0].x, 10.0, 1e-3) && approx_f32(pts[0].y, 0.0, 1e-3));
        assert!(approx_f32(pts[2].x, 0.0, 1e-3) && approx_f32(pts[2].y, 10.0, 1e-3));
        // 非法半径 / 扫角返回空；扫角封顶 360。
        assert!(hmstat_arc_points(Pos2::ZERO, 0.0, 0.0, 90.0, 5.0).is_empty());
        assert!(hmstat_arc_points(Pos2::ZERO, 10.0, 0.0, 0.0, 5.0).is_empty());
        assert!(hmstat_arc_points(Pos2::ZERO, 10.0, 0.0, f32::NAN, 5.0).is_empty());
        let full = hmstat_arc_points(Pos2::ZERO, 10.0, 0.0, 720.0, 45.0);
        assert_eq!(full.len(), 9);
        let last = *full.last().unwrap();
        let first = full[0];
        assert!(approx_f32(last.x, first.x, 1e-3) && approx_f32(last.y, first.y, 1e-3));
        let fallback_step = hmstat_arc_points(Pos2::ZERO, 10.0, 0.0, 30.0, f32::NAN);
        assert_eq!(fallback_step.len(), 6);
    }

    #[test]
    fn segment_fraction_and_row_caps() {
        assert_eq!(hmstat_seg_frac(25.0, 100.0), 0.25);
        assert_eq!(hmstat_seg_frac(200.0, 100.0), 1.0);
        assert_eq!(hmstat_seg_frac(-1.0, 100.0), 0.0);
        assert_eq!(hmstat_seg_frac(10.0, 0.0), 0.0);
        assert_eq!(hmstat_seg_frac(f64::NAN, 100.0), 0.0);
        for s in HmSize::ALL {
            assert!(hmstat_bar_cap(s, true) <= hmstat_bar_cap(s, false));
            assert!(hmstat_model_rows(s, true) <= hmstat_model_rows(s, false));
            assert!(hmstat_quota_rows(s, true) <= hmstat_quota_rows(s, false));
            assert!(hmstat_fail_rows(s, true) <= hmstat_fail_rows(s, false));
        }
        assert_eq!(hmstat_bar_cap(HmSize::S, true), 4);
        assert_eq!(hmstat_bar_cap(HmSize::XL, false), 16);
        assert_eq!(hmstat_model_rows(HmSize::S, true), 1);
        assert_eq!(hmstat_model_rows(HmSize::XL, false), 6);
        assert_eq!(hmstat_quota_rows(HmSize::M, true), 2);
        assert_eq!(hmstat_quota_rows(HmSize::XL, false), 4);
        assert_eq!(hmstat_fail_rows(HmSize::S, true), 1);
        assert_eq!(hmstat_fail_rows(HmSize::XL, false), 5);
        // 同一档位的四种行数上限互不相同，证明各模块有独立排版预算。
        assert_ne!(hmstat_model_rows(HmSize::L, false), hmstat_fail_rows(HmSize::L, false));
        assert_ne!(hmstat_quota_rows(HmSize::L, false), hmstat_model_rows(HmSize::L, false));
    }

    #[test]
    fn model_sorting_share_and_heat() {
        let models = vec![
            HmModelRow::new("b", 10.0),
            HmModelRow::new("a", 20.0),
            HmModelRow::new("c", 20.0),
            HmModelRow::new("zero", -5.0),
        ];
        let sorted = hmstat_sorted_models(&models, 3);
        assert_eq!(sorted, vec![1, 2, 0]);
        assert_eq!(hmstat_sorted_models(&models, 0), Vec::<usize>::new());
        assert_eq!(hmstat_sorted_models(&models, 99).len(), 4);
        // 同量同名按下标稳定排序。
        let tie = vec![HmModelRow::new("same", 5.0), HmModelRow::new("same", 5.0)];
        assert_eq!(hmstat_sorted_models(&tie, 2), vec![0, 1]);
        assert_eq!(hmstat_model_share(25.0, 100.0), 25.0);
        assert_eq!(hmstat_model_share(200.0, 100.0), 100.0);
        assert_eq!(hmstat_model_share(-1.0, 100.0), 0.0);
        assert_eq!(hmstat_model_share(10.0, 0.0), 0.0);
        assert_eq!(hmstat_heat_level(0.5), 0.5);
        assert_eq!(hmstat_heat_level(2.0), 1.0);
        assert_eq!(hmstat_heat_level(-1.0), 0.0);
        assert_eq!(hmstat_heat_level(f64::NAN), 0.0);
    }

    #[test]
    fn site_grade_helpers() {
        assert_eq!(hmstat_grade_of(99.0), HmGrade::A);
        assert_eq!(hmstat_grade_of(98.99), HmGrade::B);
        assert_eq!(hmstat_grade_of(95.0), HmGrade::B);
        assert_eq!(hmstat_grade_of(94.99), HmGrade::C);
        assert_eq!(hmstat_grade_of(85.0), HmGrade::C);
        assert_eq!(hmstat_grade_of(84.99), HmGrade::D);
        assert_eq!(hmstat_grade_of(f64::NAN), HmGrade::D);
        let d = sample_data();
        assert_eq!(hmstat_grade_counts(&d.sites), [1, 1, 1, 1]);
        assert_eq!(hmstat_grade_requests(&d.sites), [50.0, 80.0, 30.0, 10.0]);
        // 排序按请求量降序：api-c(80), api-a(50), api-b(30), api-d(10)。
        assert_eq!(hmstat_sorted_sites(&d.sites, 2), vec![2, 0]);
        assert_eq!(hmstat_sorted_sites(&d.sites, 0), Vec::<usize>::new());
        assert_eq!(HmGrade::A.label(), "A");
        assert_eq!(HmGrade::D.name(), "D 级");
        for (i, g) in HmGrade::ALL.iter().enumerate() {
            assert_eq!(g.index(), i);
        }
        let empty: Vec<HmSiteRow> = Vec::new();
        assert_eq!(hmstat_grade_counts(&empty), [0, 0, 0, 0]);
        assert_eq!(hmstat_grade_requests(&empty), [0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn fail_totals_shares_and_sorting() {
        let fails = vec![
            HmFailReason::new("timeout", 30.0),
            HmFailReason::new("429", 50.0),
            HmFailReason::new("5xx", 20.0),
            HmFailReason::new("bad", f64::NAN),
        ];
        assert_eq!(hmstat_fail_total(&fails), 100.0);
        assert_eq!(hmstat_fail_total(&[]), 0.0);
        assert_eq!(hmstat_fail_share(30.0, 100.0), 30.0);
        assert_eq!(hmstat_fail_share(60.0, 50.0), 100.0);
        assert_eq!(hmstat_fail_share(-1.0, 100.0), 0.0);
        assert_eq!(hmstat_fail_share(1.0, 0.0), 0.0);
        assert_eq!(hmstat_sorted_fails(&fails, 3), vec![1, 0, 2]);
        assert_eq!(hmstat_sorted_fails(&fails, 0), Vec::<usize>::new());
        // 同量按标签升序。
        let tie = vec![HmFailReason::new("b", 5.0), HmFailReason::new("a", 5.0)];
        assert_eq!(hmstat_sorted_fails(&tie, 2), vec![1, 0]);
    }

    #[test]
    fn quota_helpers_and_alerts() {
        assert_eq!(hmstat_quota_remaining(30.0, 100.0), 70.0);
        assert_eq!(hmstat_quota_remaining(130.0, 100.0), 0.0);
        assert_eq!(hmstat_quota_remaining(10.0, 0.0), 0.0);
        assert_eq!(hmstat_quota_remaining(-10.0, 100.0), 100.0);
        assert_eq!(hmstat_quota_raw_pct(70.0, 100.0), 70.0);
        assert_eq!(hmstat_quota_raw_pct(150.0, 100.0), 150.0);
        assert_eq!(hmstat_quota_raw_pct(10.0, 0.0), 100.0);
        assert_eq!(hmstat_quota_raw_pct(0.0, 0.0), 0.0);
        assert_eq!(hmstat_quota_pct(150.0, 100.0), 100.0);
        assert_eq!(hmstat_quota_level(0.0, 100.0), HmQuotaLevel::Healthy);
        assert_eq!(hmstat_quota_level(70.0, 100.0), HmQuotaLevel::Watch);
        assert_eq!(hmstat_quota_level(90.0, 100.0), HmQuotaLevel::Critical);
        assert_eq!(hmstat_quota_level(100.0, 100.0), HmQuotaLevel::Exhausted);
        assert_eq!(hmstat_quota_level(120.0, 100.0), HmQuotaLevel::Exhausted);
        assert_eq!(hmstat_quota_level(0.0, 0.0), HmQuotaLevel::Healthy);
        assert_eq!(hmstat_quota_level(1.0, 0.0), HmQuotaLevel::Exhausted);
        assert_eq!(HmQuotaLevel::Healthy.label(), "正常");
        assert!(HmQuotaLevel::Watch.is_low());
        assert!(!HmQuotaLevel::Healthy.is_low());
        let quotas = vec![
            HmQuota::new("a", 20.0, 100.0, ""),
            HmQuota::new("b", 90.0, 100.0, ""),
            HmQuota::new("c", 50.0, 50.0, ""),
        ];
        assert_eq!(hmstat_quota_counts(&quotas), (1, 0, 1, 1));
        assert_eq!(hmstat_quota_low_count(&quotas), 2);
        let (u, l, r, p) = hmstat_quota_summary(&quotas);
        assert!(approx(u, 160.0, 1e-9) && approx(l, 250.0, 1e-9) && approx(r, 90.0, 1e-9));
        assert!(approx(p, 64.0, 1e-9));
        // 用量百分比降序：c(100%), b(90%), a(20%)。
        assert_eq!(hmstat_sorted_quotas(&quotas, 2), vec![2, 1]);
        assert_eq!(hmstat_sorted_quotas(&quotas, 0), Vec::<usize>::new());
        assert_eq!(hmstat_quota_summary(&[]), (0.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn bucket_helpers_and_trend_max() {
        let b0 = HmBucket::new(" 10:00 ", 10.0, 2.0);
        let b1 = HmBucket::with_attempts("10:05", 5.0, 1.0, 12.0);
        let b2 = HmBucket::new("", -3.0, f64::NAN);
        assert_eq!(hmstat_bucket_ok(&b0), 10.0);
        assert_eq!(hmstat_bucket_attempts(&b0), 12.0);
        assert_eq!(hmstat_bucket_attempts(&b1), 12.0);
        assert_eq!(hmstat_bucket_attempts(&b2), 0.0);
        assert_eq!(hmstat_trend_max(&[b0, b1]), 12.0);
        assert_eq!(hmstat_trend_max(&[b2.clone()]), 0.0);
        assert_eq!(hmstat_trend_max(&[]), 0.0);
        assert_eq!(hmstat_bucket_label(&HmBucket::new(" 10:00 ", 1.0, 0.0), 0), "10:00");
        assert_eq!(hmstat_bucket_label(&b2, 4), "#5");
    }

    #[test]
    fn tooltips_are_informative() {
        let d = sample_data();
        let tips = [
            hmstat_tip_counts(&d),
            hmstat_tip_attempt_ring(&d),
            hmstat_tip_success_rate(&d),
            hmstat_tip_rate_readout(&d),
            hmstat_tip_total_rate(&d),
            hmstat_tip_latency(&d),
            hmstat_tip_trend(&d),
            hmstat_tip_model_heat(&d),
            hmstat_tip_site_tiers(&d),
            hmstat_tip_fail_diag(&d),
            hmstat_tip_quota_balance(&d),
        ];
        for t in tips {
            assert!(!t.is_empty());
            assert!(t.contains('\n'));
        }
        assert!(hmstat_tip_bucket(&d.buckets[0]).contains("10:00"));
        assert!(hmstat_tip_bucket(&HmBucket::new("", 1.0, 0.0)).contains("未命名"));
        let m = d.models.iter().max_by(|a, b| a.requests.partial_cmp(&b.requests).unwrap()).unwrap();
        assert!(hmstat_tip_model(m, 50.0).contains("gemini"));
        assert!(hmstat_tip_site(&d.sites[0]).contains("api-a"));
        let mut f = HmFailReason::new("timeout", 30.0);
        let t = hmstat_tip_fail(&f, 30.0);
        assert!(t.contains("timeout") && t.contains("30.0%"));
        f.hint = "上游超时".to_string();
        assert!(hmstat_tip_fail(&f, 30.0).contains("上游超时"));
        assert!(hmstat_tip_quota(&d.quotas[0]).contains("日额度"));
        // 空数据不 panic。
        let empty = HmStatsData::default();
        assert!(hmstat_tip_model_heat(&empty).contains("暂无"));
        assert!(hmstat_tip_fail_diag(&empty).contains("无失败记录"));
        assert!(hmstat_tip_quota_balance(&empty).contains("额度余额"));
    }

    #[test]
    fn ids_are_stable_and_distinct() {
        let a = hmstat_id("card-a", HmModule::Counts.key(), 0);
        let b = hmstat_id("card-a", HmModule::Counts.key(), 0);
        let c = hmstat_id("card-a", HmModule::Counts.key(), 1);
        let d = hmstat_id("card-b", HmModule::Counts.key(), 0);
        let e = hmstat_id("card-a", HmModule::Quota.key(), 0);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_ne!(a, d);
        assert_ne!(a, e);
        // 前缀常量与模块短名直接参与 hmstat_id 的构造。
        assert_eq!(HMSTAT_ID_PREFIX, "hmstat_");
        assert_eq!(HmModule::Counts.key(), "counts");
        assert_eq!(hmstat_id("k", "counts", 0), hmstat_id("k", HmModule::Counts.key(), 0));
    }

    #[test]
    fn formatting_helpers_do_not_panic_on_extremes() {
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e300, 0.0, 1e300] {
            let _ = hmstat_fmt_pct(v);
            let _ = hmstat_fmt_count(v);
            let _ = hmstat_fmt_ms(v);
            let _ = hmstat_fmt_rate(v, "/min");
            let _ = hmstat_fmt_quota(v, "次");
            let _ = hmstat_axis_label(v, 10.0);
            assert!(hmstat_pos(v).is_finite());
            assert!(!hmstat_clamp_pct(v).is_nan());
            assert!(hmstat_seg_frac(v, 100.0).is_finite());
            assert!(hmstat_ratio_pct(v, 100.0).is_finite());
        }
        for raw in [1e-9, 0.25, 1.0, 7.0, 99.0, 100.0, 12345.0, 1e9, 1e300] {
            let (max, ticks) = hmstat_nice_axis(raw);
            assert!(max.is_finite() && max >= raw.min(f64::MAX / 2.0) * 0.999);
            assert!(ticks.iter().all(|t| t.is_finite()));
            assert!(ticks.len() >= 2);
        }
    }
}
