//! hubmods_core.rs — 核心 KPI / 总速率 / 合并统计自包含 egui 模块库（v0.2.679）
//!
//! 设计约定：
//! - 仅依赖 `eframe::egui`（不依赖本 crate 其它 UI/主题模块），可直接在 `ui.rs` 中
//!   `mod hubmods_core;` 后调用 `hubmods_core::hmcore_*(ui, &ui.visuals().clone(), &input, HmSize::M)`。
//! - 所有主题色由调用方传入的 `&egui::Visuals` 推导（`HmPalette::from_visuals`），深浅色自适应；
//!   调用方也可以直接传自备的 `HmPalette` 给带 `_p` 后缀的底层渲染函数。
//! - 尺寸档 `HmSize::{S, M, L, XL}` 各自专门排版：
//!   S 只保留核心读数；M 增加对比条与趋势；L 大号数字 + 分解 + 图例；XL 增加明细列表与双栏。
//! - 所有显式 egui Id 均以 `hmcore_` 开头；不创建定时器、不触发额外重绘、不做常驻动画。
//! - 模块无全局状态，全部输入通过 `HmCoreInput` 传入，纯计算函数与渲染函数分离，便于单测。
//!
//! 公开 API 一览：
//! - 尺寸：`HmSize`（`ALL` / `key` / `pad` / `title_px` / `big_px`）
//! - 主题：`HmPalette::from_visuals`
//! - 输入：`HmSide`、`HmCoreInput`（`new` / `with_trend` / `total_trend` / `recomputed_total`）
//! - 渲染：`hmcore_kpi`、`hmcore_rate`、`hmcore_merged`、`hmcore_all`，
//!   以及 `hmcore_kpi_p` / `hmcore_rate_p` / `hmcore_merged_p`（直接传 `HmPalette`）
//! - 纯函数：`hmcore_effective_attempts`、`hmcore_effective_success_pct`、`hmcore_fail_pct`、
//!   `hmcore_merge_sides`、`hmcore_total_trend`、`hmcore_pct_frac`、`hmcore_ratio_of`、
//!   `hmcore_share`、`hmcore_bar_fill_w`、`hmcore_trend_stats`、`hmcore_trend_scale`、
//!   `hmcore_split_w`、`hmcore_col_widths`、`hmcore_fmt_count`、`hmcore_fmt_compact`、
//!   `hmcore_fmt_pct`、`hmcore_fmt_rate`、`hmcore_fmt_ms`

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Label, Layout, Margin, Pos2, Rect,
    Response, RichText, Sense, Stroke, Ui, Vec2, Visuals,
};

// ============================================================================
// 尺寸档
// ============================================================================

/// 模块尺寸档：S 紧凑读数 / M 对比与趋势 / L 大号数字与分解图例 / XL 双栏明细。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HmSize {
    S,
    M,
    L,
    XL,
}

impl HmSize {
    /// 由小到大的全部尺寸档，便于调用方遍历或做响应式选择。
    pub const ALL: [HmSize; 4] = [HmSize::S, HmSize::M, HmSize::L, HmSize::XL];

    /// 稳定 Salt 片段（参与 `hmcore_` 前缀 Id 构造）。
    pub fn key(self) -> &'static str {
        match self {
            HmSize::S => "s",
            HmSize::M => "m",
            HmSize::L => "l",
            HmSize::XL => "xl",
        }
    }

    /// 卡片内边距（egui `Margin::same` 的 i8 口径）。
    pub fn pad(self) -> i8 {
        match self {
            HmSize::S => 8,
            HmSize::M => 10,
            HmSize::L => 12,
            HmSize::XL => 14,
        }
    }

    /// 卡片标题字号。
    pub fn title_px(self) -> f32 {
        match self {
            HmSize::S => 12.2,
            HmSize::M => 13.2,
            HmSize::L => 14.0,
            HmSize::XL => 14.6,
        }
    }

    /// 各模块主读数基准字号（具体排版可在此基础上下浮动）。
    pub fn big_px(self) -> f32 {
        match self {
            HmSize::S => 16.0,
            HmSize::M => 20.0,
            HmSize::L => 32.0,
            HmSize::XL => 38.0,
        }
    }
}

// ============================================================================
// 主题取色（从 egui Visuals 推导，深浅色自适应）
// ============================================================================

/// 模块调色板：全部颜色来自传入的 `egui::Visuals` 或由它二次混合得到。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HmPalette {
    pub dark: bool,
    /// 卡片底色（`Visuals::window_fill`）。
    pub surface: Color32,
    /// 抬升底色（`Visuals::extreme_bg_color`）。
    pub elevated: Color32,
    /// 主文本色（`Visuals::override_text_color` 或深浅色默认）。
    pub ink: Color32,
    /// 次级文本色（`Visuals::weak_text_color` 或 ink/surface 混合）。
    pub muted: Color32,
    /// 卡片描边色（`Visuals::widgets.noninteractive.bg_stroke.color`）。
    pub border: Color32,
    /// 标题分隔线 / 表格行线。
    pub divider: Color32,
    /// 进度条 / 趋势图轨道底色。
    pub track: Color32,
    /// 强调色（`Visuals::hyperlink_color`，本 crate 主题中即 accent）。
    pub accent: Color32,
    /// 8787 主通道标识色（= accent）。
    pub primary: Color32,
    /// 反代通道标识色（紫）。
    pub reverse: Color32,
    /// 合并 total 标识色（中性 ink，避免与成功绿混淆）。
    pub total: Color32,
    /// 成功语义色（深浅色微调）。
    pub ok: Color32,
    /// 失败语义色（`Visuals::error_fg_color`）。
    pub bad: Color32,
    /// 警告语义色（`Visuals::warn_fg_color`）。
    pub warn: Color32,
    /// 卡片顶部受光发丝线。
    pub top_hl: Color32,
}

impl HmPalette {
    /// 从 egui `Visuals` 推导完整调色板，兼容浅色 / 深色以及本 crate 的 19 套主题。
    pub fn from_visuals(vis: &Visuals) -> Self {
        let dark = vis.dark_mode;
        let fallback_surface = if dark {
            Color32::from_rgb(21, 24, 31)
        } else {
            Color32::from_rgb(255, 255, 255)
        };
        let surface = if vis.window_fill.a() > 0 {
            vis.window_fill
        } else {
            fallback_surface
        };
        let fallback_ink = if dark {
            Color32::from_rgb(241, 244, 249)
        } else {
            Color32::from_rgb(15, 23, 42)
        };
        let ink = match vis.override_text_color {
            Some(c) if c.a() > 0 => c,
            _ => fallback_ink,
        };
        let muted = match vis.weak_text_color {
            Some(c) if c.a() > 0 => c,
            _ => hm_rgba_mix(ink, surface, 0.42),
        };
        let border = if vis.widgets.noninteractive.bg_stroke.color.a() > 0 {
            vis.widgets.noninteractive.bg_stroke.color
        } else {
            hm_rgba_mix(surface, ink, 0.14)
        };
        let accent = if vis.hyperlink_color.a() > 0 {
            vis.hyperlink_color
        } else if dark {
            Color32::from_rgb(96, 165, 250)
        } else {
            Color32::from_rgb(64, 104, 158)
        };
        let ok = if dark {
            Color32::from_rgb(52, 211, 153)
        } else {
            Color32::from_rgb(5, 150, 105)
        };
        let bad = if vis.error_fg_color.a() > 0 {
            vis.error_fg_color
        } else if dark {
            Color32::from_rgb(248, 113, 113)
        } else {
            Color32::from_rgb(220, 38, 38)
        };
        let warn = if vis.warn_fg_color.a() > 0 {
            vis.warn_fg_color
        } else if dark {
            Color32::from_rgb(251, 191, 36)
        } else {
            Color32::from_rgb(180, 83, 9)
        };
        let elevated = if vis.extreme_bg_color.a() > 0 {
            vis.extreme_bg_color
        } else {
            hm_rgba_mix(surface, ink, 0.06)
        };
        let reverse = if dark {
            Color32::from_rgb(167, 139, 250)
        } else {
            Color32::from_rgb(124, 58, 237)
        };
        let total = ink;
        let divider = hm_rgba_mix(border, ink, if dark { 0.10 } else { 0.05 });
        let track = hm_rgba_mix(surface, ink, if dark { 0.10 } else { 0.07 });
        let top_hl = Color32::from_white_alpha(if dark { 14 } else { 70 });
        Self {
            dark,
            surface,
            elevated,
            ink,
            muted,
            border,
            divider,
            track,
            accent,
            primary: accent,
            reverse,
            total,
            ok,
            bad,
            warn,
            top_hl,
        }
    }
}

fn hm_rgba_mix(x: Color32, y: Color32, t: f32) -> Color32 {
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
    let f = |a: u8, b: u8| -> u8 {
        (a as f32 + (b as f32 - a as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(
        f(x.r(), y.r()),
        f(x.g(), y.g()),
        f(x.b(), y.b()),
        f(x.a(), y.a()),
    )
}

// ============================================================================
// 输入数据结构
// ============================================================================

/// 单通道统计（8787 与反代同口径；合并 total 也用同一结构）。
///
/// 字段单位约定：
/// - `ok` / `fail` / `attempts`：次数（`attempts == 0` 时有效尝试数回退为 `ok + fail`）。
/// - `success_rate_pct`：成功率百分比（0–100）。传 `f64::NAN` 表示由 `ok / attempts` 自动推导。
/// - `rate_per_min`：速率（次/分）。
/// - `avg_ms`：平均耗时（毫秒）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HmSide {
    pub ok: u64,
    pub fail: u64,
    pub attempts: u64,
    pub success_rate_pct: f64,
    pub rate_per_min: f64,
    pub avg_ms: f64,
}

impl HmSide {
    /// 全字段构造。
    pub fn new(
        ok: u64,
        fail: u64,
        attempts: u64,
        success_rate_pct: f64,
        rate_per_min: f64,
        avg_ms: f64,
    ) -> Self {
        Self {
            ok,
            fail,
            attempts,
            success_rate_pct,
            rate_per_min,
            avg_ms,
        }
    }

    /// 由成 / 败直接构造：`attempts = ok + fail`，成功率自动推导。
    pub fn from_counts(ok: u64, fail: u64, rate_per_min: f64, avg_ms: f64) -> Self {
        let attempts = ok.saturating_add(fail);
        let success_rate_pct = if attempts > 0 {
            ok as f64 / attempts as f64 * 100.0
        } else {
            0.0
        };
        Self {
            ok,
            fail,
            attempts,
            success_rate_pct,
            rate_per_min,
            avg_ms,
        }
    }

    /// 全零空数据。
    pub fn zero() -> Self {
        Self::default()
    }

    /// 有效尝试数：`attempts > 0` 取 `attempts`，否则回退 `ok + fail`（饱和加）。
    pub fn attempt_count(&self) -> u64 {
        hmcore_effective_attempts(self)
    }

    /// 有效成功率（%）：显式有限值优先，否则由 `ok / 有效尝试数` 推导。
    pub fn success_pct(&self) -> f64 {
        hmcore_effective_success_pct(self)
    }

    /// 失败率（%）= `100 - 有效成功率`，夹在 [0, 100]；非有限回落 0。
    pub fn fail_pct(&self) -> f64 {
        hmcore_fail_pct(self)
    }
}

/// 核心 KPI / 总速率 / 合并统计的统一输入。
///
/// `p8787` 为 8787 主通道，`reverse` 为反代通道，`total` 为合并口径；
/// 推荐用 [`HmCoreInput::new`] 构造，它会按尝试数加权自动生成 `total`。
/// `p8787_trend` / `reverse_trend` 为两通道的速率（或尝试）采样序列，旧→新排列，
/// 用于 M/L/XL 档的趋势条；为空时渲染「暂无趋势数据」占位。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HmCoreInput {
    pub p8787: HmSide,
    pub reverse: HmSide,
    pub total: HmSide,
    pub p8787_trend: Vec<f32>,
    pub reverse_trend: Vec<f32>,
}

impl HmCoreInput {
    /// 由 8787 与反代两路统计构造，并按合并口径计算 `total`。
    pub fn new(p8787: HmSide, reverse: HmSide) -> Self {
        let total = hmcore_merge_sides(&p8787, &reverse);
        Self {
            p8787,
            reverse,
            total,
            p8787_trend: Vec::new(),
            reverse_trend: Vec::new(),
        }
    }

    /// 附加两路趋势采样（旧→新）；采样点可为负 / 非有限，渲染时按 0 处理。
    pub fn with_trend(mut self, p8787_trend: Vec<f32>, reverse_trend: Vec<f32>) -> Self {
        self.p8787_trend = p8787_trend;
        self.reverse_trend = reverse_trend;
        self
    }

    /// 两路趋势逐点相加得到合并趋势（长度取较长者，缺失点按 0，非有限按 0）。
    pub fn total_trend(&self) -> Vec<f64> {
        hmcore_total_trend(&self.p8787_trend, &self.reverse_trend)
    }

    /// 忽略显式 `total`，重新由 8787 + 反代计算合并口径。
    pub fn recomputed_total(&self) -> HmSide {
        hmcore_merge_sides(&self.p8787, &self.reverse)
    }
}

// ============================================================================
// 纯函数计算与格式化
// ============================================================================

fn hm_finite_nonneg(v: f64) -> f64 {
    if v.is_finite() {
        v.max(0.0)
    } else {
        0.0
    }
}

/// 有效尝试数：`attempts > 0` 取 `attempts`，否则回退 `ok.saturating_add(fail)`。
pub fn hmcore_effective_attempts(s: &HmSide) -> u64 {
    if s.attempts > 0 {
        s.attempts
    } else {
        s.ok.saturating_add(s.fail)
    }
}

/// 有效成功率（%）：显式有限 `success_rate_pct` 优先，否则由 `ok / 有效尝试数` 推导。
pub fn hmcore_effective_success_pct(s: &HmSide) -> f64 {
    if s.success_rate_pct.is_finite() {
        return s.success_rate_pct;
    }
    let att = hmcore_effective_attempts(s);
    if att == 0 {
        0.0
    } else {
        s.ok as f64 / att as f64 * 100.0
    }
}

/// 失败率（%）= `(100 - 有效成功率)` 夹在 [0, 100]；非有限回落 0。
pub fn hmcore_fail_pct(s: &HmSide) -> f64 {
    let ok = hmcore_effective_success_pct(s);
    if !ok.is_finite() {
        0.0
    } else {
        (100.0 - ok).clamp(0.0, 100.0)
    }
}

/// 合并两路统计：
/// - 尝试 / 成 / 败：有效尝试数、成、败分别饱和相加；
/// - 成功率：`ok / 有效尝试总数 * 100`（总尝试为 0 时为 0）；
/// - 速率：两路非负有限值直接相加（非有限按 0，溢出回落 0）；
/// - 均耗时：按有效尝试数加权平均（总尝试为 0 或均耗时非有限按 0）。
pub fn hmcore_merge_sides(a: &HmSide, b: &HmSide) -> HmSide {
    let ea = hmcore_effective_attempts(a);
    let eb = hmcore_effective_attempts(b);
    let attempts = ea.saturating_add(eb);
    let ok = a.ok.saturating_add(b.ok);
    let fail = a.fail.saturating_add(b.fail);
    let success_rate_pct = if attempts > 0 {
        ok as f64 / attempts as f64 * 100.0
    } else {
        0.0
    };
    let rate_sum = hm_finite_nonneg(a.rate_per_min) + hm_finite_nonneg(b.rate_per_min);
    let rate_per_min = if rate_sum.is_finite() {
        rate_sum.max(0.0)
    } else {
        0.0
    };
    let avg_a = hm_finite_nonneg(a.avg_ms);
    let avg_b = hm_finite_nonneg(b.avg_ms);
    let avg_ms = if attempts > 0 && ea as f64 + eb as f64 > 0.0 {
        let total_w = ea as f64 + eb as f64;
        let raw = (avg_a * ea as f64 + avg_b * eb as f64) / total_w;
        if raw.is_finite() {
            raw.max(0.0)
        } else {
            0.0
        }
    } else {
        0.0
    };
    HmSide {
        ok,
        fail,
        attempts,
        success_rate_pct,
        rate_per_min,
        avg_ms,
    }
}

/// 两路趋势逐点合并：长度取较长者，缺失点按 0，非有限 / 负值按 0。
pub fn hmcore_total_trend(a: &[f32], b: &[f32]) -> Vec<f64> {
    let n = a.len().max(b.len());
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let va = a
            .get(i)
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .max(0.0) as f64;
        let vb = b
            .get(i)
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .max(0.0) as f64;
        let s = va + vb;
        out.push(if s.is_finite() { s } else { 0.0 });
    }
    out
}

/// 百分比转填充比例：`pct / 100` 夹在 [0, 1]；非有限回落 0。
pub fn hmcore_pct_frac(pct: f64) -> f32 {
    if !pct.is_finite() {
        0.0
    } else {
        (pct / 100.0).clamp(0.0, 1.0) as f32
    }
}

/// 部分 / 整体比例：`clamp(part / whole, 0, 1)`；任一非有限、非正（part、whole）回落 0。
pub fn hmcore_ratio_of(part: f64, whole: f64) -> f32 {
    if !part.is_finite() || !whole.is_finite() || part <= 0.0 || whole <= 0.0 {
        0.0
    } else {
        (part / whole).clamp(0.0, 1.0) as f32
    }
}

/// 两路对比份额：`a / (a + b)` 夹在 [0, 1]；非有限 / 分母为 0 回落 0。
pub fn hmcore_share(a: f64, b: f64) -> f32 {
    if !a.is_finite() || !b.is_finite() {
        return 0.0;
    }
    let a = a.max(0.0);
    let b = b.max(0.0);
    let d = a + b;
    if d <= 0.0 || !d.is_finite() {
        0.0
    } else {
        (a / d).clamp(0.0, 1.0) as f32
    }
}

/// 进度条填充宽度：`track_w * clamp(frac, 0, 1)`，正填充至少 2px（不越轨），
/// 非有限 / 非正输入回落 0。
pub fn hmcore_bar_fill_w(track_w: f32, frac: f32) -> f32 {
    if !track_w.is_finite() || !frac.is_finite() || track_w <= 0.0 || frac <= 0.0 {
        return 0.0;
    }
    let raw = track_w * frac.clamp(0.0, 1.0);
    raw.max(2.0_f32.min(track_w)).min(track_w)
}

/// 趋势序列统计：返回 `(点数, 峰值, 最新值)`。非有限 / 负值按 0 处理（点数为原长度）。
pub fn hmcore_trend_stats(vals: &[f64]) -> (usize, f64, f64) {
    let mut peak = 0.0_f64;
    for v in vals {
        if v.is_finite() && *v > peak {
            peak = *v;
        }
    }
    let last = vals
        .last()
        .copied()
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
        .max(0.0);
    (vals.len(), peak, last)
}

/// 趋势单点归一化高度：`clamp(v / peak, 0, 1)`；非有限 / peak <= 0 回落 0。
pub fn hmcore_trend_scale(v: f64, peak: f64) -> f32 {
    if !v.is_finite() || !peak.is_finite() || peak <= 0.0 {
        0.0
    } else {
        (v / peak).clamp(0.0, 1.0) as f32
    }
}

/// 双栏宽度拆分：先扣 `gap`（负值按 0），再按 `ratio`（夹在 0.05–0.95）拆左右列。
/// 任一非有限或可用宽 <= 0 时回落 `(0, 0)`。
pub fn hmcore_split_w(avail_w: f32, ratio: f32, gap: f32) -> (f32, f32) {
    if !avail_w.is_finite() || !ratio.is_finite() || !gap.is_finite() || avail_w <= 0.0 {
        return (0.0, 0.0);
    }
    let gap = gap.max(0.0);
    let usable = (avail_w - gap).max(0.0);
    let r = ratio.clamp(0.05, 0.95);
    let left = usable * r;
    let right = (usable - left).max(0.0);
    (left, right)
}

/// 表格列宽分配：按权重把 `avail - gap * (n - 1)` 分给各列。
/// 权重非有限 / 负值按 0；总权重为 0 时等分；可用宽或 gap 非有限回落全 0。
pub fn hmcore_col_widths(avail: f32, weights: &[f32], gap: f32) -> Vec<f32> {
    let n = weights.len();
    if n == 0 {
        return Vec::new();
    }
    if !avail.is_finite() || !gap.is_finite() || avail <= 0.0 {
        return vec![0.0; n];
    }
    let gap = gap.max(0.0);
    let usable = (avail - gap * (n.saturating_sub(1)) as f32).max(0.0);
    if usable <= 0.0 {
        return vec![0.0; n];
    }
    let clean: Vec<f32> = weights
        .iter()
        .map(|w| {
            if w.is_finite() && *w > 0.0 {
                *w
            } else {
                0.0
            }
        })
        .collect();
    let sum: f32 = clean.iter().sum();
    if sum > 0.0 && sum.is_finite() {
        clean.iter().map(|w| usable * (*w / sum)).collect()
    } else {
        vec![usable / n as f32; n]
    }
}

/// 整数千分位格式：`1234567 -> "1,234,567"`。
pub fn hmcore_fmt_count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// 紧凑整数格式（万 / 亿，与项目既有 `fmt_compact` 口径一致）：`12345 -> "1.2 万"`。
pub fn hmcore_fmt_compact(n: u64) -> String {
    let v = n as f64;
    if v >= 1e8 {
        let u = v / 1e8;
        if v >= 1e9 {
            format!("{u:.0} 亿")
        } else {
            format!("{u:.1} 亿")
        }
    } else if v >= 1e4 {
        let u = v / 1e4;
        if v >= 1e5 {
            format!("{u:.0} 万")
        } else {
            format!("{u:.1} 万")
        }
    } else {
        hmcore_fmt_count(n)
    }
}

/// 百分比文本：有限值保留一位小数加 `%`；非有限显示 `—`。
pub fn hmcore_fmt_pct(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.1}%")
    } else {
        "—".to_owned()
    }
}

/// 速率数值文本：有限负值按 0；>= 1000 取整，否则保留一位小数；非有限显示 `—`。
pub fn hmcore_fmt_rate(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_owned();
    }
    let v = v.max(0.0);
    if v >= 1000.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

/// 均耗时文本：非有限显示 `—`，<= 0 显示 `0 ms`，< 10 两位小数，< 100 一位小数，其余取整。
pub fn hmcore_fmt_ms(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_owned();
    }
    if v <= 0.0 {
        return "0 ms".to_owned();
    }
    if v < 10.0 {
        format!("{v:.2} ms")
    } else if v < 100.0 {
        format!("{v:.1} ms")
    } else {
        format!("{v:.0} ms")
    }
}

// ============================================================================
// 渲染辅助（卡片 / 标题 / 指标 / 条 / 趋势 / 图例 / 表格）
// ============================================================================

fn hm_card<R>(
    ui: &mut Ui,
    th: &HmPalette,
    size: HmSize,
    id: &'static str,
    add: impl FnOnce(&mut Ui, &HmPalette) -> R,
) -> egui::InnerResponse<R> {
    let resp = Frame::new()
        .fill(th.surface)
        .stroke(Stroke::new(1.0, th.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(size.pad()))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.push_id(("hmcore_card", id, size.key()), |ui| add(ui, th))
                .inner
        });
    let r = resp.response.rect;
    if r.width().is_finite() && r.height().is_finite() && r.width() > 24.0 {
        let x0 = r.min.x + 10.0;
        let x1 = r.max.x - 10.0;
        ui.painter().hline(
            egui::Rangef::new(x0, x1),
            r.min.y + 1.0,
            Stroke::new(1.0, th.top_hl),
        );
    }
    resp
}

fn hm_header(ui: &mut Ui, th: &HmPalette, size: HmSize, title: &str, sub: &str) {
    let full_w = ui.available_width();
    let title_px = size.title_px();
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(
            RichText::new(title)
                .size(title_px)
                .strong()
                .color(th.ink),
        );
        if !sub.is_empty() {
            ui.label(RichText::new(sub).size(11.5).color(th.muted));
        }
    });
    let tip = if sub.is_empty() {
        title.to_owned()
    } else {
        format!("{title} · {sub}")
    };
    let resp = row.response.on_hover_text(tip);
    let r = resp.rect;
    let x0 = r.min.x;
    let x1 = if full_w.is_finite() {
        (x0 + full_w).max(x0)
    } else {
        r.max.x
    };
    if x1 > x0 {
        ui.painter().hline(
            egui::Rangef::new(x0, x1),
            r.max.y + 4.0,
            Stroke::new(1.0, th.divider),
        );
    }
    ui.add_space(if size == HmSize::S { 6.0 } else { 8.0 });
}

fn hm_section(ui: &mut Ui, th: &HmPalette, text: &str) {
    ui.label(RichText::new(text).size(10.8).strong().color(th.muted));
    ui.add_space(2.0);
}

#[allow(clippy::too_many_arguments)]
fn hm_metric(
    ui: &mut Ui,
    th: &HmPalette,
    label: &str,
    value: &str,
    unit: &str,
    sub: &str,
    value_px: f32,
    color: Color32,
) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(label).size(11.0).color(th.muted));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                RichText::new(value)
                    .size(value_px)
                    .strong()
                    .color(color),
            );
            if !unit.is_empty() {
                ui.label(RichText::new(unit).size(10.5).color(th.muted));
            }
        });
        if !sub.is_empty() {
            ui.label(RichText::new(sub).size(10.5).color(th.muted));
        }
    });
}

fn hm_stack_bar(
    ui: &mut Ui,
    th: &HmPalette,
    height: f32,
    segs: &[(f32, Color32)],
    tip: Option<String>,
) {
    let w = ui.available_width();
    if !w.is_finite() || w <= 0.0 {
        return;
    }
    let h = if height.is_finite() {
        height.clamp(2.0, 24.0)
    } else {
        7.0
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let cr = CornerRadius::same((h * 0.5).round().clamp(1.0, 8.0) as u8);
    let p = ui.painter();
    p.rect_filled(rect, cr, th.track);
    let mut x = rect.min.x;
    let seg_cr = CornerRadius::same((h * 0.5).round().clamp(1.0, 4.0) as u8);
    for (frac, color) in segs {
        let f = if frac.is_finite() {
            frac.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let x1 = (x + rect.width() * f).min(rect.max.x);
        if x1 > x {
            let seg = Rect::from_min_max(Pos2::new(x, rect.min.y), Pos2::new(x1, rect.max.y));
            p.rect_filled(seg, seg_cr, *color);
            x = x1;
        }
    }
    if let Some(t) = tip {
        resp.on_hover_text(t);
    }
}

fn hm_split_caption(
    ui: &mut Ui,
    th: &HmPalette,
    left: (&str, String, Color32),
    right: (&str, String, Color32),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let (dr, _) = ui.allocate_exact_size(Vec2::new(7.0, 7.0), Sense::hover());
        ui.painter().circle_filled(dr.center(), 3.2, left.2);
        ui.label(RichText::new(left.0).size(10.5).color(th.muted));
        ui.label(RichText::new(left.1).size(10.8).strong().color(th.ink));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.label(RichText::new(right.1).size(10.8).strong().color(th.ink));
            ui.label(RichText::new(right.0).size(10.5).color(th.muted));
            let (dr, _) = ui.allocate_exact_size(Vec2::new(7.0, 7.0), Sense::hover());
            ui.painter().circle_filled(dr.center(), 3.2, right.2);
        });
    });
}

fn hm_legend(ui: &mut Ui, th: &HmPalette, items: &[(&str, Color32, String)]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.spacing_mut().item_spacing.y = 4.0;
        for (name, color, val) in items {
            let (dr, _) = ui.allocate_exact_size(Vec2::new(8.0, 8.0), Sense::hover());
            ui.painter().circle_filled(dr.center(), 3.4, *color);
            ui.label(RichText::new(*name).size(10.8).color(th.muted));
            if !val.is_empty() {
                ui.label(RichText::new(val).size(11.0).strong().color(th.ink));
            }
            ui.add_space(4.0);
        }
    });
}

fn hm_trend(
    ui: &mut Ui,
    th: &HmPalette,
    vals: &[f64],
    height: f32,
    color: Color32,
    label: &str,
    empty_text: &str,
) {
    let w = ui.available_width();
    if !w.is_finite() || w <= 0.0 {
        return;
    }
    let h = if height.is_finite() {
        height.clamp(18.0, 120.0)
    } else {
        26.0
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let cr = CornerRadius::same(6);
    let p = ui.painter();
    p.rect_filled(rect, cr, th.track);
    let (count, peak, last) = hmcore_trend_stats(vals);
    if count == 0 || peak <= 0.0 {
        let msg = if vals.is_empty() {
            empty_text
        } else {
            "趋势暂无波动"
        };
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            msg,
            FontId::proportional(10.5),
            th.muted,
        );
    } else {
        let inner = rect.shrink2(Vec2::new(4.0, 4.0));
        let bars = count.min(32);
        let start = count - bars;
        let gap = 2.0_f32;
        let bw = ((inner.width() - gap * (bars as f32 - 1.0)) / bars as f32).max(1.0);
        for i in 0..bars {
            let v = vals[start + i];
            let frac = hmcore_trend_scale(v, peak);
            let bh = if v.is_finite() && v > 0.0 {
                (inner.height() * frac).max(1.5)
            } else {
                0.0
            };
            if bh <= 0.0 {
                continue;
            }
            let x = inner.min.x + i as f32 * (bw + gap);
            let bar = Rect::from_min_max(
                Pos2::new(x, inner.max.y - bh),
                Pos2::new((x + bw).min(inner.max.x), inner.max.y),
            );
            let c = if i + 1 == bars {
                color
            } else {
                hm_rgba_mix(color, th.track, 0.38)
            };
            p.rect_filled(bar, CornerRadius::same(1), c);
        }
    }
    let tip = format!(
        "{label}（次/分）\n窗口 {} 点 · 峰值 {} · 最新 {}",
        count,
        hmcore_fmt_rate(peak),
        hmcore_fmt_rate(last)
    );
    resp.on_hover_text(tip);
}

/// 带圆点标识的占比行：名称 + 进度条 + 右侧读数。
fn hm_rate_row(
    ui: &mut Ui,
    th: &HmPalette,
    name: &str,
    color: Color32,
    pct: f64,
    value_txt: &str,
) {
    let avail = ui.available_width();
    if !avail.is_finite() || avail <= 0.0 {
        return;
    }
    let name_w = 64.0_f32.min((avail * 0.28).max(36.0));
    let val_w = 78.0_f32.min((avail * 0.32).max(44.0));
    let bar_w = (avail - name_w - val_w - 16.0).max(0.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.allocate_ui_with_layout(
            Vec2::new(name_w, 18.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                let (dr, _) = ui.allocate_exact_size(Vec2::new(8.0, 8.0), Sense::hover());
                ui.painter().circle_filled(dr.center(), 3.4, color);
                ui.add(Label::new(RichText::new(name).size(11.0).color(th.ink)).truncate());
            },
        );
        if bar_w >= 8.0 {
            let (br, _) = ui.allocate_exact_size(Vec2::new(bar_w, 6.0), Sense::hover());
            let cr = CornerRadius::same(3);
            ui.painter().rect_filled(br, cr, th.track);
            let fw = hmcore_bar_fill_w(bar_w, hmcore_pct_frac(pct));
            if fw > 0.0 {
                let fr = Rect::from_min_size(br.min, Vec2::new(fw, br.height()));
                ui.painter().rect_filled(fr, cr, color);
            }
        }
        ui.allocate_ui_with_layout(
            Vec2::new(val_w, 18.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.add(
                    Label::new(
                        RichText::new(value_txt)
                            .size(11.2)
                            .strong()
                            .color(th.ink),
                    )
                    .truncate(),
                );
            },
        );
    });
}

fn hm_two_col<R1, R2>(
    ui: &mut Ui,
    gap: f32,
    ratio: f32,
    left: impl FnOnce(&mut Ui) -> R1,
    right: impl FnOnce(&mut Ui) -> R2,
) {
    let (lw, rw) = hmcore_split_w(ui.available_width(), ratio, gap);
    if lw <= 0.0 || rw <= 0.0 {
        left(ui);
        ui.add_space(6.0);
        right(ui);
        return;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.allocate_ui_with_layout(
            Vec2::new(lw, 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(lw);
                left(ui);
            },
        );
        ui.allocate_ui_with_layout(
            Vec2::new(rw, 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(rw);
                right(ui);
            },
        );
    });
}

fn hm_table_header(ui: &mut Ui, th: &HmPalette, widths: &[f32], header: &[&str]) {
    if widths.is_empty() || header.is_empty() {
        return;
    }
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (i, title) in header.iter().enumerate() {
            let w = widths.get(i).copied().unwrap_or(0.0);
            let layout = if i == 0 {
                Layout::left_to_right(Align::Center)
            } else {
                Layout::right_to_left(Align::Center)
            };
            ui.allocate_ui_with_layout(Vec2::new(w, 17.0), layout, |ui| {
                ui.add(
                    Label::new(RichText::new(*title).size(10.3).color(th.muted)).truncate(),
                );
            });
        }
    });
    let r = row.response.rect;
    if r.width().is_finite() && r.width() > 0.0 {
        ui.painter().hline(
            egui::Rangef::new(r.min.x, r.max.x),
            r.max.y + 1.0,
            Stroke::new(1.0, th.divider),
        );
    }
}

fn hm_table_row(
    ui: &mut Ui,
    th: &HmPalette,
    widths: &[f32],
    name: &str,
    color: Color32,
    cells: &[String],
    last: bool,
) {
    if widths.is_empty() {
        return;
    }
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let w0 = widths[0];
        ui.allocate_ui_with_layout(
            Vec2::new(w0, 20.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (dr, _) = ui.allocate_exact_size(Vec2::new(8.0, 8.0), Sense::hover());
                ui.painter().circle_filled(dr.center(), 3.3, color);
                ui.add(
                    Label::new(
                        RichText::new(name)
                            .size(11.2)
                            .strong()
                            .color(th.ink),
                    )
                    .truncate(),
                );
            },
        );
        for (i, cell) in cells.iter().enumerate() {
            let w = widths.get(i + 1).copied().unwrap_or(0.0);
            ui.allocate_ui_with_layout(
                Vec2::new(w, 20.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.add(
                        Label::new(RichText::new(cell.as_str()).size(11.1).color(th.ink))
                            .truncate(),
                    );
                },
            );
        }
    });
    let r = row.response.rect;
    if !last && r.width().is_finite() && r.width() > 0.0 {
        ui.painter().hline(
            egui::Rangef::new(r.min.x, r.max.x),
            r.max.y,
            Stroke::new(1.0, th.divider),
        );
    }
}

fn hm_detail_table(
    ui: &mut Ui,
    th: &HmPalette,
    id: &'static str,
    avail_w: f32,
    header: &[&str],
    rows: &[(&str, Color32, Vec<String>)],
) {
    if header.is_empty() || rows.is_empty() || !avail_w.is_finite() || avail_w <= 0.0 {
        return;
    }
    let mut weights = Vec::with_capacity(header.len());
    for i in 0..header.len() {
        weights.push(if i == 0 { 1.15 } else { 1.0 });
    }
    let widths = hmcore_col_widths(avail_w, &weights, 6.0);
    ui.push_id(("hmcore_table", id), |ui| {
        hm_table_header(ui, th, &widths, header);
        let total = rows.len();
        for (idx, (name, color, cells)) in rows.iter().enumerate() {
            hm_table_row(ui, th, &widths, name, *color, cells, idx + 1 == total);
        }
    });
}

// ============================================================================
// 模块一：核心 KPI
// ============================================================================

/// 核心 KPI 模块（8787 / 反代 / 合并成功率）：
/// - S：三列核心成功率读数；
/// - M：三列读数（含尝试数）+ 尝试占比对比条 + 合并速率趋势；
/// - L：合并成功率大号数字 + 双通道分解 + 成功率分解条 + 图例；
/// - XL：左栏大号数字 / 对比条 / 分解 / 图例，右栏分通道明细表（双栏）。
pub fn hmcore_kpi(ui: &mut Ui, vis: &Visuals, input: &HmCoreInput, size: HmSize) -> Response {
    hmcore_kpi_p(ui, &HmPalette::from_visuals(vis), input, size)
}

/// 同 [`hmcore_kpi`]，直接使用调用方提供的调色板。
pub fn hmcore_kpi_p(ui: &mut Ui, th: &HmPalette, input: &HmCoreInput, size: HmSize) -> Response {
    let card = hm_card(ui, th, size, "hmcore_kpi", |ui, th| {
        let p = &input.p8787;
        let r = &input.reverse;
        let t = &input.total;
        let p_pct = hmcore_effective_success_pct(p);
        let r_pct = hmcore_effective_success_pct(r);
        let t_pct = hmcore_effective_success_pct(t);
        let p_att = hmcore_effective_attempts(p);
        let r_att = hmcore_effective_attempts(r);
        let t_att = hmcore_effective_attempts(t);
        let sp = hmcore_share(p_att as f64, r_att as f64);
        let sr = hmcore_share(r_att as f64, p_att as f64);
        match size {
            HmSize::S => {
                hm_header(ui, th, size, "核心 KPI", "");
                ui.columns(3, |cols| {
                    hm_metric(
                        &mut cols[0],
                        th,
                        "8787 成功率",
                        &hmcore_fmt_pct(p_pct),
                        "",
                        "",
                        16.0,
                        th.primary,
                    );
                    hm_metric(
                        &mut cols[1],
                        th,
                        "反代成功率",
                        &hmcore_fmt_pct(r_pct),
                        "",
                        "",
                        16.0,
                        th.reverse,
                    );
                    hm_metric(
                        &mut cols[2],
                        th,
                        "合并成功率",
                        &hmcore_fmt_pct(t_pct),
                        "",
                        "",
                        16.0,
                        th.total,
                    );
                });
            }
            HmSize::M => {
                hm_header(ui, th, size, "核心 KPI", "成功率 · 对比与趋势");
                ui.columns(3, |cols| {
                    hm_metric(
                        &mut cols[0],
                        th,
                        "8787 成功率",
                        &hmcore_fmt_pct(p_pct),
                        "",
                        &format!("尝试 {}", hmcore_fmt_count(p_att)),
                        20.0,
                        th.primary,
                    );
                    hm_metric(
                        &mut cols[1],
                        th,
                        "反代成功率",
                        &hmcore_fmt_pct(r_pct),
                        "",
                        &format!("尝试 {}", hmcore_fmt_count(r_att)),
                        20.0,
                        th.reverse,
                    );
                    hm_metric(
                        &mut cols[2],
                        th,
                        "合并成功率",
                        &hmcore_fmt_pct(t_pct),
                        "",
                        &format!("尝试 {}", hmcore_fmt_count(t_att)),
                        20.0,
                        th.total,
                    );
                });
                ui.add_space(4.0);
                hm_section(ui, th, "尝试占比对比");
                hm_stack_bar(
                    ui,
                    th,
                    7.0,
                    &[(sp, th.primary), (sr, th.reverse)],
                    Some(format!(
                        "8787 尝试 {} · 反代尝试 {}",
                        hmcore_fmt_count(p_att),
                        hmcore_fmt_count(r_att)
                    )),
                );
                ui.add_space(3.0);
                hm_split_caption(
                    ui,
                    th,
                    ("8787", hmcore_fmt_pct(sp as f64 * 100.0), th.primary),
                    ("反代", hmcore_fmt_pct(sr as f64 * 100.0), th.reverse),
                );
                ui.add_space(5.0);
                let trend = input.total_trend();
                hm_section(ui, th, "合并速率趋势");
                hm_trend(ui, th, &trend, 26.0, th.accent, "合并速率趋势", "暂无趋势数据");
            }
            HmSize::L => {
                hm_header(ui, th, size, "核心 KPI", "成功率 · 分解与图例");
                let lp = hmcore_split_w(ui.available_width(), 0.44, 12.0);
                if lp.0 > 0.0 && lp.1 > 0.0 {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        ui.allocate_ui_with_layout(
                            Vec2::new(lp.0, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(lp.0);
                                ui.label(RichText::new("合并成功率").size(11.2).color(th.muted));
                                ui.label(
                                    RichText::new(hmcore_fmt_pct(t_pct))
                                        .size(32.0)
                                        .strong()
                                        .color(th.ink),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "成功 {} · 失败 {} · 尝试 {}",
                                        hmcore_fmt_count(t.ok),
                                        hmcore_fmt_count(t.fail),
                                        hmcore_fmt_count(t_att)
                                    ))
                                    .size(11.0)
                                    .color(th.muted),
                                );
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(lp.1, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(lp.1);
                                ui.columns(2, |cols| {
                                    hm_metric(
                                        &mut cols[0],
                                        th,
                                        "8787 成功率",
                                        &hmcore_fmt_pct(p_pct),
                                        "",
                                        &format!(
                                            "{} / {} 成",
                                            hmcore_fmt_count(p.ok),
                                            hmcore_fmt_count(p_att)
                                        ),
                                        21.0,
                                        th.primary,
                                    );
                                    hm_metric(
                                        &mut cols[1],
                                        th,
                                        "反代成功率",
                                        &hmcore_fmt_pct(r_pct),
                                        "",
                                        &format!(
                                            "{} / {} 成",
                                            hmcore_fmt_count(r.ok),
                                            hmcore_fmt_count(r_att)
                                        ),
                                        21.0,
                                        th.reverse,
                                    );
                                });
                            },
                        );
                    });
                } else {
                    ui.label(RichText::new("合并成功率").size(11.2).color(th.muted));
                    ui.label(
                        RichText::new(hmcore_fmt_pct(t_pct))
                            .size(32.0)
                            .strong()
                            .color(th.ink),
                    );
                    ui.label(
                        RichText::new(format!(
                            "成功 {} · 失败 {} · 尝试 {}",
                            hmcore_fmt_count(t.ok),
                            hmcore_fmt_count(t.fail),
                            hmcore_fmt_count(t_att)
                        ))
                        .size(11.0)
                        .color(th.muted),
                    );
                }
                ui.add_space(8.0);
                hm_section(ui, th, "成功率分解");
                hm_rate_row(ui, th, "8787", th.primary, p_pct, &hmcore_fmt_pct(p_pct));
                hm_rate_row(ui, th, "反代", th.reverse, r_pct, &hmcore_fmt_pct(r_pct));
                hm_rate_row(ui, th, "合并", th.total, t_pct, &hmcore_fmt_pct(t_pct));
                ui.add_space(6.0);
                hm_legend(
                    ui,
                    th,
                    &[
                        (
                            "8787",
                            th.primary,
                            format!("尝试 {}", hmcore_fmt_count(p_att)),
                        ),
                        (
                            "反代",
                            th.reverse,
                            format!("尝试 {}", hmcore_fmt_count(r_att)),
                        ),
                        (
                            "合并",
                            th.total,
                            format!("尝试 {}", hmcore_fmt_count(t_att)),
                        ),
                    ],
                );
            }
            HmSize::XL => {
                hm_header(ui, th, size, "核心 KPI", "成功率 · 双栏明细");
                hm_two_col(
                    ui,
                    14.0,
                    0.40,
                    |left| {
                        hm_section(left, th, "合并成功率");
                        left.label(
                            RichText::new(hmcore_fmt_pct(t_pct))
                                .size(38.0)
                                .strong()
                                .color(th.ink),
                        );
                        left.label(
                            RichText::new(format!(
                                "成功 {} · 失败 {}",
                                hmcore_fmt_count(t.ok),
                                hmcore_fmt_count(t.fail)
                            ))
                            .size(11.2)
                            .color(th.muted),
                        );
                        left.add_space(8.0);
                        hm_section(left, th, "尝试占比对比");
                        hm_stack_bar(
                            left,
                            th,
                            7.0,
                            &[(sp, th.primary), (sr, th.reverse)],
                            Some(format!(
                                "8787 尝试 {} · 反代尝试 {}",
                                hmcore_fmt_count(p_att),
                                hmcore_fmt_count(r_att)
                            )),
                        );
                        left.add_space(3.0);
                        hm_split_caption(
                            left,
                            th,
                            ("8787", hmcore_fmt_pct(sp as f64 * 100.0), th.primary),
                            ("反代", hmcore_fmt_pct(sr as f64 * 100.0), th.reverse),
                        );
                        left.add_space(7.0);
                        hm_section(left, th, "成功率分解");
                        hm_rate_row(left, th, "8787", th.primary, p_pct, &hmcore_fmt_pct(p_pct));
                        hm_rate_row(left, th, "反代", th.reverse, r_pct, &hmcore_fmt_pct(r_pct));
                        hm_rate_row(left, th, "合并", th.total, t_pct, &hmcore_fmt_pct(t_pct));
                        left.add_space(6.0);
                        hm_legend(
                            left,
                            th,
                            &[
                                (
                                    "8787",
                                    th.primary,
                                    format!(
                                        "成 {} / 败 {}",
                                        hmcore_fmt_count(p.ok),
                                        hmcore_fmt_count(p.fail)
                                    ),
                                ),
                                (
                                    "反代",
                                    th.reverse,
                                    format!(
                                        "成 {} / 败 {}",
                                        hmcore_fmt_count(r.ok),
                                        hmcore_fmt_count(r.fail)
                                    ),
                                ),
                                (
                                    "合并",
                                    th.total,
                                    format!("尝试 {}", hmcore_fmt_count(t_att)),
                                ),
                            ],
                        );
                    },
                    |right| {
                        hm_section(right, th, "分通道明细");
                        let header = ["通道", "成功", "失败", "尝试", "成功率", "均耗时"];
                        let rows = [
                            (
                                "8787",
                                th.primary,
                                vec![
                                    hmcore_fmt_count(p.ok),
                                    hmcore_fmt_count(p.fail),
                                    hmcore_fmt_count(p_att),
                                    hmcore_fmt_pct(p_pct),
                                    hmcore_fmt_ms(p.avg_ms),
                                ],
                            ),
                            (
                                "反代",
                                th.reverse,
                                vec![
                                    hmcore_fmt_count(r.ok),
                                    hmcore_fmt_count(r.fail),
                                    hmcore_fmt_count(r_att),
                                    hmcore_fmt_pct(r_pct),
                                    hmcore_fmt_ms(r.avg_ms),
                                ],
                            ),
                            (
                                "合并",
                                th.total,
                                vec![
                                    hmcore_fmt_count(t.ok),
                                    hmcore_fmt_count(t.fail),
                                    hmcore_fmt_count(t_att),
                                    hmcore_fmt_pct(t_pct),
                                    hmcore_fmt_ms(t.avg_ms),
                                ],
                            ),
                        ];
                        hm_detail_table(right, th, "hmcore_kpi_xl", right.available_width(), &header, &rows);
                    },
                );
            }
        }
    });
    card.response
}

// ============================================================================
// 模块二：总速率
// ============================================================================

/// 总速率模块（合并速率 + 8787 / 反代双通道分解）：
/// - S：只显示合并总速率核心读数；
/// - M：三列速率读数 + 速率占比对比条 + 合并速率趋势；
/// - L：合并速率大号数字 + 双通道速率分解 + 占比条 + 图例；
/// - XL：左栏大号数字 / 趋势 / 对比条 / 图例，右栏速率明细表（双栏）。
pub fn hmcore_rate(ui: &mut Ui, vis: &Visuals, input: &HmCoreInput, size: HmSize) -> Response {
    hmcore_rate_p(ui, &HmPalette::from_visuals(vis), input, size)
}

/// 同 [`hmcore_rate`]，直接使用调用方提供的调色板。
pub fn hmcore_rate_p(ui: &mut Ui, th: &HmPalette, input: &HmCoreInput, size: HmSize) -> Response {
    let card = hm_card(ui, th, size, "hmcore_rate", |ui, th| {
        let p = &input.p8787;
        let r = &input.reverse;
        let t = &input.total;
        let p_rate = hm_finite_nonneg(p.rate_per_min);
        let r_rate = hm_finite_nonneg(r.rate_per_min);
        let t_rate = hm_finite_nonneg(t.rate_per_min);
        let sp = hmcore_share(p_rate, r_rate);
        let sr = hmcore_share(r_rate, p_rate);
        let p_of_total = hmcore_ratio_of(p_rate, t_rate);
        let r_of_total = hmcore_ratio_of(r_rate, t_rate);
        let t_of_total = if t_rate > 0.0 { 1.0_f32 } else { 0.0_f32 };
        match size {
            HmSize::S => {
                hm_header(ui, th, size, "总速率", "");
                hm_metric(
                    ui,
                    th,
                    "合并总速率",
                    &hmcore_fmt_rate(t.rate_per_min),
                    "次/分",
                    "",
                    19.0,
                    th.ink,
                );
            }
            HmSize::M => {
                hm_header(ui, th, size, "总速率", "合并速率 · 对比与趋势");
                ui.columns(3, |cols| {
                    hm_metric(
                        &mut cols[0],
                        th,
                        "8787 速率",
                        &hmcore_fmt_rate(p.rate_per_min),
                        "次/分",
                        &format!("占 {}", hmcore_fmt_pct(sp as f64 * 100.0)),
                        19.0,
                        th.primary,
                    );
                    hm_metric(
                        &mut cols[1],
                        th,
                        "反代速率",
                        &hmcore_fmt_rate(r.rate_per_min),
                        "次/分",
                        &format!("占 {}", hmcore_fmt_pct(sr as f64 * 100.0)),
                        19.0,
                        th.reverse,
                    );
                    hm_metric(
                        &mut cols[2],
                        th,
                        "合并速率",
                        &hmcore_fmt_rate(t.rate_per_min),
                        "次/分",
                        "",
                        19.0,
                        th.total,
                    );
                });
                ui.add_space(4.0);
                hm_section(ui, th, "速率占比对比");
                hm_stack_bar(
                    ui,
                    th,
                    7.0,
                    &[(sp, th.primary), (sr, th.reverse)],
                    Some(format!(
                        "8787 {} 次/分 · 反代 {} 次/分",
                        hmcore_fmt_rate(p.rate_per_min),
                        hmcore_fmt_rate(r.rate_per_min)
                    )),
                );
                ui.add_space(3.0);
                hm_split_caption(
                    ui,
                    th,
                    ("8787", hmcore_fmt_pct(sp as f64 * 100.0), th.primary),
                    ("反代", hmcore_fmt_pct(sr as f64 * 100.0), th.reverse),
                );
                ui.add_space(5.0);
                let trend = input.total_trend();
                hm_section(ui, th, "合并速率趋势");
                hm_trend(ui, th, &trend, 26.0, th.accent, "合并速率趋势", "暂无趋势数据");
            }
            HmSize::L => {
                hm_header(ui, th, size, "总速率", "合并速率 · 分解与图例");
                let lp = hmcore_split_w(ui.available_width(), 0.44, 12.0);
                if lp.0 > 0.0 && lp.1 > 0.0 {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        ui.allocate_ui_with_layout(
                            Vec2::new(lp.0, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(lp.0);
                                ui.label(RichText::new("合并总速率").size(11.2).color(th.muted));
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    ui.label(
                                        RichText::new(hmcore_fmt_rate(t.rate_per_min))
                                            .size(32.0)
                                            .strong()
                                            .color(th.ink),
                                    );
                                    ui.label(RichText::new("次/分").size(11.0).color(th.muted));
                                });
                                ui.label(
                                    RichText::new(format!(
                                        "8787 {} + 反代 {} 次/分",
                                        hmcore_fmt_rate(p.rate_per_min),
                                        hmcore_fmt_rate(r.rate_per_min)
                                    ))
                                    .size(11.0)
                                    .color(th.muted),
                                );
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(lp.1, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(lp.1);
                                ui.columns(2, |cols| {
                                    hm_metric(
                                        &mut cols[0],
                                        th,
                                        "8787 速率",
                                        &hmcore_fmt_rate(p.rate_per_min),
                                        "次/分",
                                        &format!(
                                            "占合并 {}",
                                            hmcore_fmt_pct(p_of_total as f64 * 100.0)
                                        ),
                                        21.0,
                                        th.primary,
                                    );
                                    hm_metric(
                                        &mut cols[1],
                                        th,
                                        "反代速率",
                                        &hmcore_fmt_rate(r.rate_per_min),
                                        "次/分",
                                        &format!(
                                            "占合并 {}",
                                            hmcore_fmt_pct(r_of_total as f64 * 100.0)
                                        ),
                                        21.0,
                                        th.reverse,
                                    );
                                });
                            },
                        );
                    });
                } else {
                    ui.label(RichText::new("合并总速率").size(11.2).color(th.muted));
                    ui.label(
                        RichText::new(format!(
                            "{} 次/分",
                            hmcore_fmt_rate(t.rate_per_min)
                        ))
                        .size(32.0)
                        .strong()
                        .color(th.ink),
                    );
                }
                ui.add_space(8.0);
                hm_section(ui, th, "速率分解");
                hm_rate_row(
                    ui,
                    th,
                    "8787",
                    th.primary,
                    p_of_total as f64 * 100.0,
                    &hmcore_fmt_rate(p.rate_per_min),
                );
                hm_rate_row(
                    ui,
                    th,
                    "反代",
                    th.reverse,
                    r_of_total as f64 * 100.0,
                    &hmcore_fmt_rate(r.rate_per_min),
                );
                hm_rate_row(
                    ui,
                    th,
                    "合并",
                    th.total,
                    t_of_total as f64 * 100.0,
                    &hmcore_fmt_rate(t.rate_per_min),
                );
                ui.add_space(6.0);
                hm_legend(
                    ui,
                    th,
                    &[
                        (
                            "8787",
                            th.primary,
                            format!("{} 次/分", hmcore_fmt_rate(p.rate_per_min)),
                        ),
                        (
                            "反代",
                            th.reverse,
                            format!("{} 次/分", hmcore_fmt_rate(r.rate_per_min)),
                        ),
                        (
                            "合并",
                            th.total,
                            format!("{} 次/分", hmcore_fmt_rate(t.rate_per_min)),
                        ),
                    ],
                );
            }
            HmSize::XL => {
                hm_header(ui, th, size, "总速率", "合并速率 · 双栏明细");
                hm_two_col(
                    ui,
                    14.0,
                    0.40,
                    |left| {
                        hm_section(left, th, "合并总速率");
                        left.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.label(
                                RichText::new(hmcore_fmt_rate(t.rate_per_min))
                                    .size(38.0)
                                    .strong()
                                    .color(th.ink),
                            );
                            ui.label(RichText::new("次/分").size(11.5).color(th.muted));
                        });
                        left.label(
                            RichText::new(format!(
                                "8787 {} + 反代 {} 次/分",
                                hmcore_fmt_rate(p.rate_per_min),
                                hmcore_fmt_rate(r.rate_per_min)
                            ))
                            .size(11.2)
                            .color(th.muted),
                        );
                        left.add_space(8.0);
                        hm_section(left, th, "合并速率趋势");
                        let trend = input.total_trend();
                        hm_trend(
                            left,
                            th,
                            &trend,
                            42.0,
                            th.accent,
                            "合并速率趋势",
                            "暂无趋势数据",
                        );
                        left.add_space(6.0);
                        hm_section(left, th, "速率占比");
                        hm_stack_bar(
                            left,
                            th,
                            7.0,
                            &[(sp, th.primary), (sr, th.reverse)],
                            Some(format!(
                                "8787 {} 次/分 · 反代 {} 次/分",
                                hmcore_fmt_rate(p.rate_per_min),
                                hmcore_fmt_rate(r.rate_per_min)
                            )),
                        );
                        left.add_space(3.0);
                        hm_split_caption(
                            left,
                            th,
                            ("8787", hmcore_fmt_pct(sp as f64 * 100.0), th.primary),
                            ("反代", hmcore_fmt_pct(sr as f64 * 100.0), th.reverse),
                        );
                        left.add_space(6.0);
                        hm_legend(
                            left,
                            th,
                            &[
                                (
                                    "8787",
                                    th.primary,
                                    format!("{} 次/分", hmcore_fmt_rate(p.rate_per_min)),
                                ),
                                (
                                    "反代",
                                    th.reverse,
                                    format!("{} 次/分", hmcore_fmt_rate(r.rate_per_min)),
                                ),
                                (
                                    "合并",
                                    th.total,
                                    format!("{} 次/分", hmcore_fmt_rate(t.rate_per_min)),
                                ),
                            ],
                        );
                    },
                    |right| {
                        hm_section(right, th, "速率明细");
                        let header = ["通道", "速率", "占比", "尝试", "均耗时"];
                        let rows = [
                            (
                                "8787",
                                th.primary,
                                vec![
                                    hmcore_fmt_rate(p.rate_per_min),
                                    hmcore_fmt_pct(p_of_total as f64 * 100.0),
                                    hmcore_fmt_count(hmcore_effective_attempts(p)),
                                    hmcore_fmt_ms(p.avg_ms),
                                ],
                            ),
                            (
                                "反代",
                                th.reverse,
                                vec![
                                    hmcore_fmt_rate(r.rate_per_min),
                                    hmcore_fmt_pct(r_of_total as f64 * 100.0),
                                    hmcore_fmt_count(hmcore_effective_attempts(r)),
                                    hmcore_fmt_ms(r.avg_ms),
                                ],
                            ),
                            (
                                "合并",
                                th.total,
                                vec![
                                    hmcore_fmt_rate(t.rate_per_min),
                                    hmcore_fmt_pct(t_of_total as f64 * 100.0),
                                    hmcore_fmt_count(hmcore_effective_attempts(t)),
                                    hmcore_fmt_ms(t.avg_ms),
                                ],
                            ),
                        ];
                        hm_detail_table(right, th, "hmcore_rate_xl", right.available_width(), &header, &rows);
                        right.add_space(6.0);
                        right.label(
                            RichText::new("合并速率 = 8787 + 反代；占比按合并速率计算")
                                .size(10.5)
                                .color(th.muted),
                        );
                    },
                );
            }
        }
    });
    card.response
}

// ============================================================================
// 模块三：合并统计
// ============================================================================

/// 合并统计模块（合并 total：尝试 / 成功 / 失败 / 成功率 / 速率 / 均耗时）：
/// - S：只显示合并成 / 败 / 尝试三列核心计数；
/// - M：尝试 / 成功率 / 均耗时三列读数 + 成败对比条 + 合并速率趋势；
/// - L：合并尝试大号数字 + 四格分解（成 / 败 / 成功率 / 均耗时）+ 成败条 + 尝试分配条 + 图例；
/// - XL：左栏大号数字 / 四格分解 / 成败条 / 图例，右栏分通道完整明细表（双栏）。
pub fn hmcore_merged(ui: &mut Ui, vis: &Visuals, input: &HmCoreInput, size: HmSize) -> Response {
    hmcore_merged_p(ui, &HmPalette::from_visuals(vis), input, size)
}

/// 同 [`hmcore_merged`]，直接使用调用方提供的调色板。
pub fn hmcore_merged_p(ui: &mut Ui, th: &HmPalette, input: &HmCoreInput, size: HmSize) -> Response {
    let card = hm_card(ui, th, size, "hmcore_merged", |ui, th| {
        let p = &input.p8787;
        let r = &input.reverse;
        let t = &input.total;
        let p_att = hmcore_effective_attempts(p);
        let r_att = hmcore_effective_attempts(r);
        let t_att = hmcore_effective_attempts(t);
        let t_pct = hmcore_effective_success_pct(t);
        let t_fail_pct = hmcore_fail_pct(t);
        let ok_frac = hmcore_pct_frac(t_pct);
        let fail_frac = hmcore_pct_frac(t_fail_pct);
        let p_share_pct = hmcore_ratio_of(p_att as f64, t_att as f64) as f64 * 100.0;
        let r_share_pct = hmcore_ratio_of(r_att as f64, t_att as f64) as f64 * 100.0;
        let t_share_pct = if t_att > 0 { 100.0 } else { 0.0 };
        match size {
            HmSize::S => {
                hm_header(ui, th, size, "合并统计", "");
                ui.columns(3, |cols| {
                    hm_metric(
                        &mut cols[0],
                        th,
                        "尝试",
                        &hmcore_fmt_count(t_att),
                        "",
                        "",
                        16.0,
                        th.ink,
                    );
                    hm_metric(
                        &mut cols[1],
                        th,
                        "成功",
                        &hmcore_fmt_count(t.ok),
                        "",
                        "",
                        16.0,
                        th.ok,
                    );
                    hm_metric(
                        &mut cols[2],
                        th,
                        "失败",
                        &hmcore_fmt_count(t.fail),
                        "",
                        "",
                        16.0,
                        th.bad,
                    );
                });
            }
            HmSize::M => {
                hm_header(ui, th, size, "合并统计", "合并汇总 · 成败对比与趋势");
                ui.columns(3, |cols| {
                    hm_metric(
                        &mut cols[0],
                        th,
                        "尝试",
                        &hmcore_fmt_count(t_att),
                        "",
                        &format!("成功 {} · 失败 {}", hmcore_fmt_count(t.ok), hmcore_fmt_count(t.fail)),
                        22.0,
                        th.ink,
                    );
                    hm_metric(
                        &mut cols[1],
                        th,
                        "成功率",
                        &hmcore_fmt_pct(t_pct),
                        "",
                        &format!("失败率 {}", hmcore_fmt_pct(t_fail_pct)),
                        22.0,
                        th.ink,
                    );
                    hm_metric(
                        &mut cols[2],
                        th,
                        "均耗时",
                        &hmcore_fmt_ms(t.avg_ms),
                        "",
                        &format!("速率 {} 次/分", hmcore_fmt_rate(t.rate_per_min)),
                        22.0,
                        th.ink,
                    );
                });
                ui.add_space(4.0);
                hm_section(ui, th, "成 / 败对比");
                hm_stack_bar(
                    ui,
                    th,
                    8.0,
                    &[(ok_frac, th.ok), (fail_frac, th.bad)],
                    Some(format!(
                        "成功 {}（{}） · 失败 {}（{}）",
                        hmcore_fmt_count(t.ok),
                        hmcore_fmt_pct(t_pct),
                        hmcore_fmt_count(t.fail),
                        hmcore_fmt_pct(t_fail_pct)
                    )),
                );
                ui.add_space(3.0);
                hm_split_caption(
                    ui,
                    th,
                    (
                        "成功",
                        format!("{} · {}", hmcore_fmt_count(t.ok), hmcore_fmt_pct(t_pct)),
                        th.ok,
                    ),
                    (
                        "失败",
                        format!("{} · {}", hmcore_fmt_count(t.fail), hmcore_fmt_pct(t_fail_pct)),
                        th.bad,
                    ),
                );
                ui.add_space(5.0);
                let trend = input.total_trend();
                hm_section(ui, th, "合并速率趋势");
                hm_trend(ui, th, &trend, 26.0, th.accent, "合并速率趋势", "暂无趋势数据");
            }
            HmSize::L => {
                hm_header(ui, th, size, "合并统计", "合并汇总 · 分解与图例");
                let lp = hmcore_split_w(ui.available_width(), 0.38, 12.0);
                if lp.0 > 0.0 && lp.1 > 0.0 {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        ui.allocate_ui_with_layout(
                            Vec2::new(lp.0, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(lp.0);
                                ui.label(RichText::new("合并尝试").size(11.2).color(th.muted));
                                ui.label(
                                    RichText::new(hmcore_fmt_count(t_att))
                                        .size(32.0)
                                        .strong()
                                        .color(th.ink),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "均耗时 {} · 速率 {} 次/分",
                                        hmcore_fmt_ms(t.avg_ms),
                                        hmcore_fmt_rate(t.rate_per_min)
                                    ))
                                    .size(11.0)
                                    .color(th.muted),
                                );
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(lp.1, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(lp.1);
                                ui.columns(2, |cols| {
                                    cols[0].vertical(|ui| {
                                        hm_metric(
                                            ui,
                                            th,
                                            "成功",
                                            &hmcore_fmt_count(t.ok),
                                            "",
                                            "",
                                            20.0,
                                            th.ok,
                                        );
                                        ui.add_space(4.0);
                                        hm_metric(
                                            ui,
                                            th,
                                            "失败",
                                            &hmcore_fmt_count(t.fail),
                                            "",
                                            "",
                                            20.0,
                                            th.bad,
                                        );
                                    });
                                    cols[1].vertical(|ui| {
                                        hm_metric(
                                            ui,
                                            th,
                                            "成功率",
                                            &hmcore_fmt_pct(t_pct),
                                            "",
                                            "",
                                            20.0,
                                            th.ink,
                                        );
                                        ui.add_space(4.0);
                                        hm_metric(
                                            ui,
                                            th,
                                            "均耗时",
                                            &hmcore_fmt_ms(t.avg_ms),
                                            "",
                                            "",
                                            20.0,
                                            th.ink,
                                        );
                                    });
                                });
                            },
                        );
                    });
                } else {
                    ui.label(RichText::new("合并尝试").size(11.2).color(th.muted));
                    ui.label(
                        RichText::new(hmcore_fmt_count(t_att))
                            .size(32.0)
                            .strong()
                            .color(th.ink),
                    );
                    ui.label(
                        RichText::new(format!(
                            "成功 {} · 失败 {} · 成功率 {} · 均耗时 {}",
                            hmcore_fmt_count(t.ok),
                            hmcore_fmt_count(t.fail),
                            hmcore_fmt_pct(t_pct),
                            hmcore_fmt_ms(t.avg_ms)
                        ))
                        .size(11.0)
                        .color(th.muted),
                    );
                }
                ui.add_space(8.0);
                hm_section(ui, th, "成 / 败对比");
                hm_stack_bar(
                    ui,
                    th,
                    8.0,
                    &[(ok_frac, th.ok), (fail_frac, th.bad)],
                    Some(format!(
                        "成功 {}（{}） · 失败 {}（{}）",
                        hmcore_fmt_count(t.ok),
                        hmcore_fmt_pct(t_pct),
                        hmcore_fmt_count(t.fail),
                        hmcore_fmt_pct(t_fail_pct)
                    )),
                );
                ui.add_space(3.0);
                hm_split_caption(
                    ui,
                    th,
                    (
                        "成功",
                        format!("{} · {}", hmcore_fmt_count(t.ok), hmcore_fmt_pct(t_pct)),
                        th.ok,
                    ),
                    (
                        "失败",
                        format!("{} · {}", hmcore_fmt_count(t.fail), hmcore_fmt_pct(t_fail_pct)),
                        th.bad,
                    ),
                );
                ui.add_space(7.0);
                hm_section(ui, th, "尝试分配");
                hm_rate_row(
                    ui,
                    th,
                    "8787",
                    th.primary,
                    p_share_pct,
                    &format!("{} 次", hmcore_fmt_count(p_att)),
                );
                hm_rate_row(
                    ui,
                    th,
                    "反代",
                    th.reverse,
                    r_share_pct,
                    &format!("{} 次", hmcore_fmt_count(r_att)),
                );
                hm_rate_row(
                    ui,
                    th,
                    "合并",
                    th.total,
                    t_share_pct,
                    &format!("{} 次", hmcore_fmt_count(t_att)),
                );
                ui.add_space(6.0);
                hm_legend(
                    ui,
                    th,
                    &[
                        ("成功", th.ok, hmcore_fmt_count(t.ok)),
                        ("失败", th.bad, hmcore_fmt_count(t.fail)),
                        ("8787", th.primary, hmcore_fmt_count(p_att)),
                        ("反代", th.reverse, hmcore_fmt_count(r_att)),
                    ],
                );
            }
            HmSize::XL => {
                hm_header(ui, th, size, "合并统计", "合并汇总 · 双栏明细");
                hm_two_col(
                    ui,
                    14.0,
                    0.38,
                    |left| {
                        hm_section(left, th, "合并尝试");
                        left.label(
                            RichText::new(hmcore_fmt_count(t_att))
                                .size(38.0)
                                .strong()
                                .color(th.ink),
                        );
                        left.label(
                            RichText::new(format!(
                                "均耗时 {} · 速率 {} 次/分",
                                hmcore_fmt_ms(t.avg_ms),
                                hmcore_fmt_rate(t.rate_per_min)
                            ))
                            .size(11.2)
                            .color(th.muted),
                        );
                        left.add_space(6.0);
                        left.columns(2, |cols| {
                            cols[0].vertical(|ui| {
                                hm_metric(
                                    ui,
                                    th,
                                    "成功",
                                    &hmcore_fmt_count(t.ok),
                                    "",
                                    "",
                                    18.0,
                                    th.ok,
                                );
                                ui.add_space(4.0);
                                hm_metric(
                                    ui,
                                    th,
                                    "失败",
                                    &hmcore_fmt_count(t.fail),
                                    "",
                                    "",
                                    18.0,
                                    th.bad,
                                );
                            });
                            cols[1].vertical(|ui| {
                                hm_metric(
                                    ui,
                                    th,
                                    "成功率",
                                    &hmcore_fmt_pct(t_pct),
                                    "",
                                    "",
                                    18.0,
                                    th.ink,
                                );
                                ui.add_space(4.0);
                                hm_metric(
                                    ui,
                                    th,
                                    "均耗时",
                                    &hmcore_fmt_ms(t.avg_ms),
                                    "",
                                    "",
                                    18.0,
                                    th.ink,
                                );
                            });
                        });
                        left.add_space(6.0);
                        hm_section(left, th, "成 / 败对比");
                        hm_stack_bar(
                            left,
                            th,
                            8.0,
                            &[(ok_frac, th.ok), (fail_frac, th.bad)],
                            Some(format!(
                                "成功 {}（{}） · 失败 {}（{}）",
                                hmcore_fmt_count(t.ok),
                                hmcore_fmt_pct(t_pct),
                                hmcore_fmt_count(t.fail),
                                hmcore_fmt_pct(t_fail_pct)
                            )),
                        );
                        left.add_space(3.0);
                        hm_split_caption(
                            left,
                            th,
                            (
                                "成功",
                                format!("{} · {}", hmcore_fmt_count(t.ok), hmcore_fmt_pct(t_pct)),
                                th.ok,
                            ),
                            (
                                "失败",
                                format!(
                                    "{} · {}",
                                    hmcore_fmt_count(t.fail),
                                    hmcore_fmt_pct(t_fail_pct)
                                ),
                                th.bad,
                            ),
                        );
                        left.add_space(6.0);
                        hm_legend(
                            left,
                            th,
                            &[
                                ("成功", th.ok, hmcore_fmt_count(t.ok)),
                                ("失败", th.bad, hmcore_fmt_count(t.fail)),
                                ("8787", th.primary, hmcore_fmt_count(p_att)),
                                ("反代", th.reverse, hmcore_fmt_count(r_att)),
                            ],
                        );
                    },
                    |right| {
                        hm_section(right, th, "分通道明细");
                        let p_pct = hmcore_effective_success_pct(p);
                        let r_pct = hmcore_effective_success_pct(r);
                        let header = ["通道", "尝试", "成功", "失败", "成功率", "速率", "均耗时"];
                        let rows = [
                            (
                                "8787",
                                th.primary,
                                vec![
                                    hmcore_fmt_count(p_att),
                                    hmcore_fmt_count(p.ok),
                                    hmcore_fmt_count(p.fail),
                                    hmcore_fmt_pct(p_pct),
                                    hmcore_fmt_rate(p.rate_per_min),
                                    hmcore_fmt_ms(p.avg_ms),
                                ],
                            ),
                            (
                                "反代",
                                th.reverse,
                                vec![
                                    hmcore_fmt_count(r_att),
                                    hmcore_fmt_count(r.ok),
                                    hmcore_fmt_count(r.fail),
                                    hmcore_fmt_pct(r_pct),
                                    hmcore_fmt_rate(r.rate_per_min),
                                    hmcore_fmt_ms(r.avg_ms),
                                ],
                            ),
                            (
                                "合并",
                                th.total,
                                vec![
                                    hmcore_fmt_count(t_att),
                                    hmcore_fmt_count(t.ok),
                                    hmcore_fmt_count(t.fail),
                                    hmcore_fmt_pct(t_pct),
                                    hmcore_fmt_rate(t.rate_per_min),
                                    hmcore_fmt_ms(t.avg_ms),
                                ],
                            ),
                        ];
                        hm_detail_table(right, th, "hmcore_merged_xl", right.available_width(), &header, &rows);
                        right.add_space(6.0);
                        right.label(
                            RichText::new("合并口径：成功率与均耗时按尝试数加权，速率直接相加")
                                .size(10.5)
                                .color(th.muted),
                        );
                    },
                );
            }
        }
    });
    card.response
}

// ============================================================================
// 组合渲染
// ============================================================================

/// 按顺序渲染三个模块（核心 KPI → 总速率 → 合并统计），卡片间距 8px。
/// 适合总览页直接以同一 `HmSize` 一屏展示；如需单独摆放可分别调用三个模块函数。
pub fn hmcore_all(ui: &mut Ui, vis: &Visuals, input: &HmCoreInput, size: HmSize) -> Response {
    let th = HmPalette::from_visuals(vis);
    let out = ui.push_id(("hmcore_all", size.key()), |ui| {
        ui.set_width(ui.available_width());
        hmcore_kpi_p(ui, &th, input, size);
        ui.add_space(8.0);
        hmcore_rate_p(ui, &th, input, size);
        ui.add_space(8.0);
        hmcore_merged_p(ui, &th, input, size);
    });
    out.response
}

// ============================================================================
// 单元测试（纯函数）
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn side(
        ok: u64,
        fail: u64,
        attempts: u64,
        pct: f64,
        rate: f64,
        ms: f64,
    ) -> HmSide {
        HmSide::new(ok, fail, attempts, pct, rate, ms)
    }

    #[test]
    fn hmcore_size_tiers() {
        assert_eq!(HmSize::ALL.len(), 4);
        let keys: Vec<&str> = HmSize::ALL.iter().map(|s| s.key()).collect();
        assert_eq!(keys, vec!["s", "m", "l", "xl"]);
        let pads: Vec<i8> = HmSize::ALL.iter().map(|s| s.pad()).collect();
        assert_eq!(pads, vec![8, 10, 12, 14]);
        let titles: Vec<f32> = HmSize::ALL.iter().map(|s| s.title_px()).collect();
        assert!(titles.windows(2).all(|w| w[0] < w[1]));
        let big: Vec<f32> = HmSize::ALL.iter().map(|s| s.big_px()).collect();
        assert!(big.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn hmcore_side_effective_fallbacks() {
        let a = side(3, 2, 0, f64::NAN, 1.0, 10.0);
        assert_eq!(hmcore_effective_attempts(&a), 5);
        assert!((hmcore_effective_success_pct(&a) - 60.0).abs() < 1e-12);
        assert!((hmcore_fail_pct(&a) - 40.0).abs() < 1e-12);
        assert_eq!(a.attempt_count(), 5);
        assert!((a.success_pct() - 60.0).abs() < 1e-12);
        assert!((a.fail_pct() - 40.0).abs() < 1e-12);

        let explicit = side(1, 9, 10, 55.5, 2.0, 20.0);
        assert_eq!(hmcore_effective_attempts(&explicit), 10);
        assert_eq!(hmcore_effective_success_pct(&explicit), 55.5);

        let empty = HmSide::zero();
        assert_eq!(hmcore_effective_attempts(&empty), 0);
        assert_eq!(hmcore_effective_success_pct(&empty), 0.0);
        assert_eq!(hmcore_fail_pct(&empty), 100.0);

        let from_counts = HmSide::from_counts(3, 1, 5.0, 12.0);
        assert_eq!(from_counts.attempts, 4);
        assert!((from_counts.success_rate_pct - 75.0).abs() < 1e-12);
        assert_eq!(hmcore_effective_attempts(&from_counts), 4);

        let high = side(1, 0, 1, 150.0, 0.0, 0.0);
        assert_eq!(hmcore_fail_pct(&high), 0.0);
        let neg = side(1, 0, 1, -5.0, 0.0, 0.0);
        assert_eq!(hmcore_fail_pct(&neg), 100.0);
    }

    #[test]
    fn hmcore_merge_weighted_and_sanitized() {
        let a = side(9, 1, 10, 90.0, 12.5, 100.0);
        let b = side(16, 4, 20, 80.0, 7.5, 250.0);
        let m = hmcore_merge_sides(&a, &b);
        assert_eq!(m.ok, 25);
        assert_eq!(m.fail, 5);
        assert_eq!(m.attempts, 30);
        assert!((m.success_rate_pct - 25.0 / 30.0 * 100.0).abs() < 1e-12);
        assert!((m.rate_per_min - 20.0).abs() < 1e-12);
        assert!((m.avg_ms - 200.0).abs() < 1e-12);

        let z = HmSide::new(0, 0, 0, f64::NAN, f64::NAN, f64::NAN);
        let mz = hmcore_merge_sides(&z, &z);
        assert_eq!(mz.attempts, 0);
        assert_eq!(mz.ok, 0);
        assert_eq!(mz.fail, 0);
        assert_eq!(mz.success_rate_pct, 0.0);
        assert_eq!(mz.rate_per_min, 0.0);
        assert_eq!(mz.avg_ms, 0.0);

        // 尝试数缺失时按 ok + fail 回退并参与加权
        let a2 = HmSide::new(1, 0, 0, f64::NAN, f64::INFINITY, 100.0);
        let b2 = HmSide::new(1, 1, 0, f64::NAN, -4.0, 40.0);
        let m2 = hmcore_merge_sides(&a2, &b2);
        assert_eq!(m2.attempts, 3);
        assert_eq!(m2.ok, 2);
        assert_eq!(m2.fail, 1);
        assert!((m2.success_rate_pct - 2.0 / 3.0 * 100.0).abs() < 1e-12);
        assert_eq!(m2.rate_per_min, 0.0);
        assert!((m2.avg_ms - ((100.0 * 1.0 + 40.0 * 2.0) / 3.0)).abs() < 1e-12);
    }

    #[test]
    fn hmcore_input_new_and_trends() {
        let a = side(9, 1, 10, f64::NAN, 12.5, 100.0);
        let b = side(16, 4, 20, 80.0, 7.5, 250.0);
        let mut input = HmCoreInput::new(a, b);
        assert_eq!(input.total, hmcore_merge_sides(&a, &b));
        assert_eq!(input.total, input.recomputed_total());
        assert!(input.total_trend().is_empty());

        input = input.with_trend(vec![1.0, 2.0], vec![3.0, 4.0, 5.0]);
        assert_eq!(input.total_trend(), vec![4.0, 6.0, 5.0]);

        let t = input.total_trend();
        assert_eq!(t, hmcore_total_trend(&input.p8787_trend, &input.reverse_trend));

        let dirty = hmcore_total_trend(
            &[f32::NAN, -2.0, 4.0, f32::INFINITY],
            &[1.0, 3.0],
        );
        assert_eq!(dirty, vec![1.0, 3.0, 4.0, 0.0]);
        assert!(hmcore_total_trend(&[], &[]).is_empty());
    }

    #[test]
    fn hmcore_formatting() {
        assert_eq!(hmcore_fmt_count(0), "0");
        assert_eq!(hmcore_fmt_count(999), "999");
        assert_eq!(hmcore_fmt_count(1234), "1,234");
        assert_eq!(hmcore_fmt_count(1234567), "1,234,567");
        assert_eq!(hmcore_fmt_count(u64::MAX), "18,446,744,073,709,551,615");

        assert_eq!(hmcore_fmt_compact(9999), "9,999");
        assert_eq!(hmcore_fmt_compact(10_000), "1.0 万");
        assert_eq!(hmcore_fmt_compact(123_456), "12 万");
        assert_eq!(hmcore_fmt_compact(100_000_000), "1.0 亿");
        assert_eq!(hmcore_fmt_compact(2_500_000_000), "25 亿");

        assert_eq!(hmcore_fmt_pct(98.64), "98.6%");
        assert_eq!(hmcore_fmt_pct(100.0), "100.0%");
        assert_eq!(hmcore_fmt_pct(-5.0), "-5.0%");
        assert_eq!(hmcore_fmt_pct(f64::NAN), "—");
        assert_eq!(hmcore_fmt_pct(f64::INFINITY), "—");

        assert_eq!(hmcore_fmt_rate(0.0), "0.0");
        assert_eq!(hmcore_fmt_rate(12.34), "12.3");
        assert_eq!(hmcore_fmt_rate(999.94), "999.9");
        assert_eq!(hmcore_fmt_rate(1234.4), "1234");
        assert_eq!(hmcore_fmt_rate(-3.0), "0.0");
        assert_eq!(hmcore_fmt_rate(f64::NAN), "—");
        assert_eq!(hmcore_fmt_rate(f64::NEG_INFINITY), "—");

        assert_eq!(hmcore_fmt_ms(0.0), "0 ms");
        assert_eq!(hmcore_fmt_ms(-3.0), "0 ms");
        assert_eq!(hmcore_fmt_ms(0.4), "0.40 ms");
        assert_eq!(hmcore_fmt_ms(12.6), "12.6 ms");
        assert_eq!(hmcore_fmt_ms(250.0), "250 ms");
        assert_eq!(hmcore_fmt_ms(f64::NAN), "—");
        assert_eq!(hmcore_fmt_ms(f64::INFINITY), "—");
    }

    #[test]
    fn hmcore_ratio_bar_and_share_math() {
        assert_eq!(hmcore_pct_frac(50.0), 0.5);
        assert_eq!(hmcore_pct_frac(0.0), 0.0);
        assert_eq!(hmcore_pct_frac(100.0), 1.0);
        assert_eq!(hmcore_pct_frac(120.0), 1.0);
        assert_eq!(hmcore_pct_frac(-3.0), 0.0);
        assert_eq!(hmcore_pct_frac(f64::NAN), 0.0);
        assert_eq!(hmcore_pct_frac(f64::INFINITY), 0.0);

        assert_eq!(hmcore_ratio_of(30.0, 100.0), 0.3);
        assert_eq!(hmcore_ratio_of(150.0, 100.0), 1.0);
        assert_eq!(hmcore_ratio_of(0.0, 100.0), 0.0);
        assert_eq!(hmcore_ratio_of(30.0, 0.0), 0.0);
        assert_eq!(hmcore_ratio_of(-5.0, 100.0), 0.0);
        assert_eq!(hmcore_ratio_of(f64::NAN, 100.0), 0.0);

        assert_eq!(hmcore_share(3.0, 1.0), 0.75);
        assert_eq!(hmcore_share(1.0, 0.0), 1.0);
        assert_eq!(hmcore_share(0.0, 0.0), 0.0);
        assert_eq!(hmcore_share(-2.0, 1.0), 0.0);
        assert_eq!(hmcore_share(f64::NAN, 1.0), 0.0);
        assert_eq!(hmcore_share(f64::INFINITY, 1.0), 0.0);

        assert_eq!(hmcore_bar_fill_w(100.0, 0.5), 50.0);
        assert_eq!(hmcore_bar_fill_w(100.0, 0.0), 0.0);
        assert_eq!(hmcore_bar_fill_w(100.0, f32::NAN), 0.0);
        assert_eq!(hmcore_bar_fill_w(100.0, 2.0), 100.0);
        assert_eq!(hmcore_bar_fill_w(100.0, 0.001), 2.0);
        assert_eq!(hmcore_bar_fill_w(1.0, 0.5), 1.0);
        assert_eq!(hmcore_bar_fill_w(0.0, 0.5), 0.0);
        assert_eq!(hmcore_bar_fill_w(-5.0, 0.5), 0.0);
        assert_eq!(hmcore_bar_fill_w(f32::INFINITY, 0.5), 0.0);
    }

    #[test]
    fn hmcore_split_and_col_widths() {
        let (l, r) = hmcore_split_w(400.0, 0.4, 16.0);
        assert!((l - 153.6).abs() < 0.01);
        assert!((r - 230.4).abs() < 0.01);
        assert!((l + r - 384.0).abs() < 0.01);

        assert_eq!(hmcore_split_w(0.0, 0.4, 16.0), (0.0, 0.0));
        assert_eq!(hmcore_split_w(f32::NAN, 0.4, 16.0), (0.0, 0.0));
        assert_eq!(hmcore_split_w(f32::INFINITY, 0.4, 16.0), (0.0, 0.0));

        let (l2, r2) = hmcore_split_w(100.0, 2.0, 10.0);
        assert!((l2 - 85.5).abs() < 0.01);
        assert!((r2 - 4.5).abs() < 0.01);
        let (l3, r3) = hmcore_split_w(100.0, 0.0, 10.0);
        assert!((l3 - 4.5).abs() < 0.01);
        assert!((r3 - 85.5).abs() < 0.01);
        let (l4, r4) = hmcore_split_w(100.0, 0.4, -5.0);
        assert!((l4 - 40.0).abs() < 0.01);
        assert!((r4 - 60.0).abs() < 0.01);

        assert_eq!(
            hmcore_col_widths(400.0, &[2.0, 1.0, 1.0], 0.0),
            vec![200.0, 100.0, 100.0]
        );
        let g = hmcore_col_widths(400.0, &[2.0, 1.0, 1.0], 10.0);
        assert!((g[0] - 190.0).abs() < 0.01);
        assert!((g[1] - 95.0).abs() < 0.01);
        assert!((g[2] - 95.0).abs() < 0.01);
        assert_eq!(hmcore_col_widths(f32::NAN, &[1.0, 1.0], 6.0), vec![0.0, 0.0]);
        assert_eq!(
            hmcore_col_widths(200.0, &[0.0, 0.0, 0.0], 0.0),
            vec![200.0 / 3.0; 3]
        );
        let dirty = hmcore_col_widths(200.0, &[f32::NAN, 1.0, 1.0], 0.0);
        assert_eq!(dirty, vec![0.0, 100.0, 100.0]);
        assert_eq!(hmcore_col_widths(10.0, &[1.0, 1.0, 1.0], 6.0), vec![0.0, 0.0, 0.0]);
        assert!(hmcore_col_widths(100.0, &[], 6.0).is_empty());
        assert_eq!(hmcore_col_widths(100.0, &[1.0, 1.0], f32::NAN), vec![0.0, 0.0]);
    }

    #[test]
    fn hmcore_trend_helpers() {
        assert_eq!(hmcore_trend_stats(&[]), (0, 0.0, 0.0));
        assert_eq!(hmcore_trend_stats(&[1.0, 5.0, 3.0]), (3, 5.0, 3.0));
        let dirty = hmcore_trend_stats(&[f64::NAN, -2.0, 4.0]);
        assert_eq!(dirty, (3, 4.0, 4.0));
        let last_nan = hmcore_trend_stats(&[1.0, f64::NAN]);
        assert_eq!(last_nan, (2, 1.0, 0.0));
        assert_eq!(hmcore_trend_stats(&[-1.0, -2.0]), (2, 0.0, 0.0));

        assert_eq!(hmcore_trend_scale(5.0, 10.0), 0.5);
        assert_eq!(hmcore_trend_scale(20.0, 10.0), 1.0);
        assert_eq!(hmcore_trend_scale(5.0, 0.0), 0.0);
        assert_eq!(hmcore_trend_scale(f64::NAN, 10.0), 0.0);
        assert_eq!(hmcore_trend_scale(-5.0, 10.0), 0.0);
        assert_eq!(hmcore_trend_scale(5.0, f64::INFINITY), 0.0);
    }

    #[test]
    fn hmcore_palette_light_dark() {
        let dark_v = Visuals::dark();
        let light_v = Visuals::light();
        let dark = HmPalette::from_visuals(&dark_v);
        let light = HmPalette::from_visuals(&light_v);
        assert!(dark.dark);
        assert!(!light.dark);
        assert_ne!(dark.surface, light.surface);
        assert_ne!(dark.ink, light.ink);
        assert_eq!(dark.primary, dark.accent);
        assert_eq!(dark.total, dark.ink);
        assert_ne!(dark.track, dark.surface);
        assert_ne!(dark.divider, dark.border);
        assert_ne!(dark.reverse, dark.primary);
        assert_ne!(light.reverse, light.primary);
        assert_ne!(dark.accent, Color32::TRANSPARENT);
        assert_ne!(light.accent, Color32::TRANSPARENT);
        assert!(dark.ok.a() > 0 && dark.bad.a() > 0 && dark.warn.a() > 0);

        let mut custom = Visuals::dark();
        custom.override_text_color = Some(Color32::from_rgb(1, 2, 3));
        custom.window_fill = Color32::from_rgb(4, 5, 6);
        custom.hyperlink_color = Color32::from_rgb(7, 8, 9);
        let pal = HmPalette::from_visuals(&custom);
        assert_eq!(pal.ink, Color32::from_rgb(1, 2, 3));
        assert_eq!(pal.surface, Color32::from_rgb(4, 5, 6));
        assert_eq!(pal.primary, Color32::from_rgb(7, 8, 9));
    }
}
