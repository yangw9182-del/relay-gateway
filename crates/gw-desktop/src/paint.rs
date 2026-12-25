//! §4.437：复刻版绘制原语 —— 渐变贴图烘焙、线性图标、文本与数字格式化。
//!
//! 所有渐变只在启动 / 切换主题时烘焙一次（小尺寸 RGBA 纹理），之后每帧只是普通贴图绘制，
//! 不参与逐像素计算；空闲时 egui 不重绘，CPU 接近 0。

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind,
    TextureHandle, TextureOptions,
};
use eframe::egui::{epaint::RectShape, ColorImage};

pub use crate::theme::{bold_font, icon_font, mono_font, ui_font};
use crate::theme::{Colors, Tone};

// ---------- 语义色 ----------
#[allow(dead_code)]
pub fn sky400() -> Color32 {
    Color32::from_rgb(56, 189, 248)
}
#[allow(dead_code)]
pub fn sky500() -> Color32 {
    Color32::from_rgb(14, 165, 233)
}
#[allow(dead_code)]
pub fn sky600() -> Color32 {
    Color32::from_rgb(2, 132, 199)
}
#[allow(dead_code)]
pub fn sky700() -> Color32 {
    Color32::from_rgb(3, 105, 161)
}
#[allow(dead_code)]
pub fn indigo500() -> Color32 {
    Color32::from_rgb(99, 102, 241)
}
#[allow(dead_code)]
pub fn zinc900() -> Color32 {
    Color32::from_rgb(24, 24, 27)
}
pub fn a(c: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        c.r(),
        c.g(),
        c.b(),
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

pub fn mix(x: Color32, y: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |p: u8, q: u8| (p as f32 * (1.0 - t) + q as f32 * t).round() as u8;
    Color32::from_rgb(f(x.r(), y.r()), f(x.g(), y.g()), f(x.b(), y.b()))
}

pub fn title_bg(col: &Colors) -> Color32 {
    col.surface
}

pub fn side_bg(col: &Colors) -> Color32 {
    col.sidebar
}

/// v0.2.488：发丝线统一由主题边框色推导，不再写死冷灰。
pub fn hairline(col: &Colors) -> Color32 {
    mix(col.border, col.surface, if col.dark { 0.25 } else { 0.30 })
}

/// 卡片底色：与主题表面一致，保持画布 / 卡片 / 浮层三级中性层次。
pub fn card_bg(col: &Colors) -> Color32 {
    col.surface
}

pub fn primary_fg(col: &Colors) -> Color32 {
    if col.dark {
        Color32::from_rgb(9, 9, 11)
    } else {
        Color32::WHITE
    }
}

// ---------- 渐变贴图 ----------

#[allow(dead_code)]
pub struct Grads {
    pub hero: TextureHandle,
    pub tone: [TextureHandle; 5],
    pub region: TextureHandle,
    pub logo: TextureHandle,
    pub active: TextureHandle,
    pub tele: TextureHandle,
    pub band: TextureHandle,
    pub kpi_band: TextureHandle,
    pub kpi_pill: TextureHandle,
    pub pct_pill: TextureHandle,
    pub canvas: TextureHandle,
}

fn crgb(c: Color32) -> [f32; 3] {
    [c.r() as f32, c.g() as f32, c.b() as f32]
}

fn over(dst: &mut [f32; 3], src: [f32; 3], alpha: f32) {
    let alpha = alpha.clamp(0.0, 1.0);
    for i in 0..3 {
        dst[i] = dst[i] * (1.0 - alpha) + src[i] * alpha;
    }
}

#[allow(clippy::too_many_arguments)]
fn radial(
    dst: &mut [f32; 3],
    x: f32,
    y: f32,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    col: [f32; 3],
    a0: f32,
    end: f32,
) {
    let dx = (x - cx) / rx;
    let dy = (y - cy) / ry;
    let d = (dx * dx + dy * dy).sqrt();
    let t = d / end;
    if t < 1.0 {
        over(dst, col, a0 * (1.0 - t));
    }
}

#[allow(dead_code)]
fn linear_v(dst: &mut [f32; 3], y: f32, col: [f32; 3], a0: f32, end: f32) {
    let t = y / end;
    if t < 1.0 {
        over(dst, col, a0 * (1.0 - t));
    }
}

fn tex(
    ctx: &egui::Context,
    name: &str,
    w: usize,
    h: usize,
    f: impl Fn(f32, f32) -> [f32; 3],
) -> TextureHandle {
    let mut bytes = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let fx = (x as f32 + 0.5) / w as f32;
            let fy = (y as f32 + 0.5) / h as f32;
            let c = f(fx, fy);
            bytes.push(c[0].clamp(0.0, 255.0).round() as u8);
            bytes.push(c[1].clamp(0.0, 255.0).round() as u8);
            bytes.push(c[2].clamp(0.0, 255.0).round() as u8);
            bytes.push(255);
        }
    }
    ctx.load_texture(
        name,
        ColorImage::from_rgba_unmultiplied([w, h], &bytes),
        TextureOptions::LINEAR,
    )
}

impl Grads {
    pub fn build(ctx: &egui::Context, col: &Colors) -> Self {
        let dark = col.dark;
        // v0.2.488：主视觉卡改为中性表面 + 极淡的强调色左上晕染（单层、克制，去彩虹极光）
        let acc_rgb = crgb(col.accent);
        let hero_base = crgb(col.surface);
        let (ha, hb) = if dark { (0.13, 0.055) } else { (0.055, 0.022) };
        let hero = tex(ctx, "rg_hero", 160, 80, move |x, y| {
            let mut c = hero_base;
            radial(&mut c, x, y, 0.10, 0.05, 0.78, 1.55, acc_rgb, ha, 0.74);
            radial(&mut c, x, y, 0.96, 0.06, 0.46, 1.15, acc_rgb, hb, 0.70);
            c
        });
        // KPI 五联卡：中性卡面 + 几乎不可见的语义色倾向（语义色只出现在图标 / 进度条上）
        let tones = [Tone::Green, Tone::Blue, Tone::Violet, Tone::Green, Tone::Amber];
        let tone = std::array::from_fn(|i| {
            let rgb = crgb(tones[i].c500());
            let nm = format!("rg_tone_{}", i);
            let base = crgb(col.surface);
            let ta = if dark { 0.034 } else { 0.026 };
            tex(ctx, &nm, 96, 48, move |x, y| {
                let mut c = base;
                radial(&mut c, x, y, 0.0, -0.05, 1.20, 1.55, rgb, ta, 1.0);
                c
            })
        });
        // 地域条：主题强调色 → 向 ink 略混（不再写死 sky→indigo）
        let (r0, r1) = (crgb(col.accent), crgb(mix(col.accent, col.ink, if dark { 0.0 } else { 0.22 })));
        let region = tex(ctx, "rg_region", 64, 8, move |x, _| {
            [
                r0[0] + (r1[0] - r0[0]) * x,
                r0[1] + (r1[1] - r0[1]) * x,
                r0[2] + (r1[2] - r0[2]) * x,
            ]
        });
        // Logo
        let (l0, l1) = if dark {
            (crgb(col.accent), crgb(mix(col.accent, Color32::from_rgb(0, 0, 0), 0.42)))
        } else {
            ([43.0, 43.0, 48.0], [18.0, 18.0, 22.0])
        };
        let logo = tex(ctx, "rg_logo", 32, 32, move |_, y| {
            [
                l0[0] + (l1[0] - l0[0]) * y,
                l0[1] + (l1[1] - l0[1]) * y,
                l0[2] + (l1[2] - l0[2]) * y,
            ]
        });
        // 侧栏选中胶囊：中性表面 + 强调色低透明倾向（由主题 accent 驱动，不再写死天蓝）
        let acc_sb = crgb(col.accent);
        let active = if dark {
            let base = crgb(col.elevated);
            tex(ctx, "rg_active", 32, 32, move |_, y| {
                let mut c = base;
                over(&mut c, acc_sb, 0.16 - 0.06 * y);
                c
            })
        } else {
            let base = crgb(col.surface);
            tex(ctx, "rg_active", 32, 32, move |_, y| {
                let mut c = base;
                over(&mut c, acc_sb, 0.09 - 0.03 * y);
                c
            })
        };
        // 侧栏遥测卡：纯中性底色（去顶部光晕）
        let tele_base = crgb(card_bg(col));
        let tele = tex(ctx, "rg_tele", 8, 64, move |_, _| tele_base);
        // 底部卡片表头带：纯中性（去渐隐）
        let band_base = crgb(card_bg(col));
        let band = tex(ctx, "rg_band", 8, 32, move |_, _| band_base);
        // KPI 表头渐隐带：中性表面 + 极淡强调色（旧版天蓝渐隐过时，改为中性）
        let kpi_band = {
            let base = crgb(card_bg(col));
            let acc = crgb(col.accent);
            let (ta, tb) = if dark { (0.10, 0.0) } else { (0.085, 0.0) };
            tex(ctx, "rg_kpi_band", 8, 64, move |_, y| {
                let al = ta + (tb - ta) * (y / 0.86).min(1.0);
                let mut c = base;
                over(&mut c, acc, al);
                c
            })
        };
        // 图标胶囊底色：中性填充
        let kpi_pill = {
            let base = crgb(if dark { col.elevated } else { col.elevated });
            tex(ctx, "rg_kpi_pill", 8, 16, move |_, _| base)
        };
        // 百分比胶囊底色：中性 + 淡琥珀倾向（低饱和）
        let pct_pill = {
            let base = crgb(if dark { col.elevated } else { col.elevated });
            let amb = crgb(Tone::Amber.c500());
            let a0 = if dark { 0.10 } else { 0.07 };
            tex(ctx, "rg_pct_pill", 8, 16, move |_, _| {
                let mut c = base;
                over(&mut c, amb, a0);
                c
            })
        };
        // v0.2.493：画布环境光对齐旧 Web 面板 —— 纯画布色 + 两团极淡强调色径向光
        // （左上 1100×640 at 14% -10% α0.085 浅 / 0.10 深；右下 900×560 at 100% 112% α0.065 浅 / 0.07 深）。
        let base = crgb(col.canvas);
        let accent = crgb(col.accent);
        let a_tl = if dark { 0.10 } else { 0.085 };
        let a_br = if dark { 0.07 } else { 0.065 };
        let canvas = tex(ctx, "rg_canvas", 192, 96, move |x, y| {
            let mut c = base;
            // 左上光团
            let dx = (x - 0.14) / 0.44;
            let dy = (y + 0.10) / 0.34;
            let d = (dx * dx + dy * dy).sqrt();
            if d < 1.0 {
                over(&mut c, accent, (1.0 - d).powf(1.8) * a_tl);
            }
            // 右下光团
            let dx2 = (x - 1.0) / 0.40;
            let dy2 = (y - 1.12) / 0.32;
            let d2 = (dx2 * dx2 + dy2 * dy2).sqrt();
            if d2 < 1.0 {
                over(&mut c, accent, (1.0 - d2).powf(1.8) * a_br);
            }
            c
        });
        Self {
            hero,
            tone,
            region,
            logo,
            active,
            tele,
            band,
            kpi_band,
            kpi_pill,
            pct_pill,
            canvas,
        }
    }
}

/// 贴图填充圆角矩形（贴图 RGB 与白色相乘，即原样显示）。
pub fn paint_tex(p: &Painter, tex: &TextureHandle, rect: Rect, cr: u8, stroke: Stroke) {
    paint_tex_cr(p, tex, rect, CornerRadius::same(cr), stroke);
}

/// 贴图填充圆角矩形（可分别指定四角圆角）。
pub fn paint_tex_cr(p: &Painter, tex: &TextureHandle, rect: Rect, cr: CornerRadius, stroke: Stroke) {
    let mut rs = RectShape::new(rect, cr, Color32::WHITE, stroke, StrokeKind::Inside);
    rs = rs.with_texture(tex.id(), Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)));
    p.add(Shape::Rect(rs));
}

/// 柔和投影（egui 高斯近似）。
pub fn shadow(p: &Painter, rect: Rect, cr: u8, offset: [i8; 2], blur: u8, color: Color32) {
    let s = egui::Shadow {
        offset,
        blur,
        spread: 0,
        color,
    };
    p.add(Shape::Rect(s.as_shape(rect, cr)));
}

/// v0.2.495：设计 token —— 圆角阶梯（卡片 / 控件 / 小元素）。
pub const R_CARD: u8 = 12;
pub const R_CTRL: u8 = 8;
pub const R_SMALL: u8 = 6;

/// v0.2.495：统一的卡片单层投影 —— 静止时仅一道发丝级落影，悬停抬升时渐进加深，只表达层级、不透染语义色。
pub fn card_elev(p: &Painter, rect: Rect, dark: bool, lift: f32) {
    let lift = lift.clamp(0.0, 1.0);
    let o = (1.0 + 3.0 * lift).round() as i8;
    let b = (2.0 + 12.0 * lift).round() as u8;
    let a = if dark {
        (26.0 + 26.0 * lift).round() as u8
    } else {
        (10.0 + 14.0 * lift).round() as u8
    };
    shadow(p, rect, R_CARD, [0, o], b, Color32::from_rgba_unmultiplied(15, 23, 42, a));
}

#[allow(dead_code)]
pub fn card_shadow(p: &Painter, rect: Rect, cr: u8) {
    shadow(
        p,
        rect,
        cr,
        [0, 5],
        24,
        Color32::from_rgba_unmultiplied(15, 23, 42, 22),
    );
    shadow(
        p,
        rect,
        cr,
        [0, 1],
        3,
        Color32::from_rgba_unmultiplied(15, 23, 42, 14),
    );
}

// ---------- 文本 ----------

pub fn tw(p: &Painter, text: &str, font: &FontId) -> f32 {
    p.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE).size().x
}

pub fn tl(p: &Painter, text: &str, x: f32, cy: f32, size: f32, bold: bool, color: Color32) {
    let f = if bold { bold_font(size) } else { ui_font(size) };
    p.text(egui::pos2(x, cy), Align2::LEFT_CENTER, text, f, color);
}

pub fn tm(p: &Painter, text: &str, x: f32, cy: f32, size: f32, bold: bool, color: Color32) {
    let f = if bold { bold_font(size) } else { ui_font(size) };
    p.text(egui::pos2(x, cy), Align2::CENTER_CENTER, text, f, color);
}

pub fn tr(p: &Painter, text: &str, right: f32, cy: f32, size: f32, bold: bool, color: Color32) {
    let f = if bold { bold_font(size) } else { ui_font(size) };
    p.text(egui::pos2(right, cy), Align2::RIGHT_CENTER, text, f, color);
}

pub fn tmono_l(p: &Painter, text: &str, x: f32, cy: f32, size: f32, color: Color32) {
    p.text(egui::pos2(x, cy), Align2::LEFT_CENTER, text, mono_font(size), color);
}

pub fn tmono_r(p: &Painter, text: &str, right: f32, cy: f32, size: f32, color: Color32) {
    p.text(egui::pos2(right, cy), Align2::RIGHT_CENTER, text, mono_font(size), color);
}

// ---------- 数字 / 时间格式 ----------

pub fn fmt_int(n: i64) -> String {
    let neg = n < 0;
    let s = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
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

pub fn fmt_compact(n: f64) -> String {
    let a = n.abs();
    if a >= 1e8 {
        let v = n / 1e8;
        if a >= 1e9 {
            format!("{v:.0} 亿")
        } else {
            format!("{v:.1} 亿")
        }
    } else if a >= 1e4 {
        let v = n / 1e4;
        if a >= 1e5 {
            format!("{v:.0} 万")
        } else {
            format!("{v:.1} 万")
        }
    } else {
        fmt_int(n.round() as i64)
    }
}

pub fn fmt_dur(ms: i64) -> String {
    let s = (ms.max(0) / 1000) as u64;
    if s >= 86400 {
        format!("{} 天 {} 小时", s / 86400, (s % 86400) / 3600)
    } else if s >= 3600 {
        format!("{} 小时 {} 分", s / 3600, (s % 3600) / 60)
    } else if s >= 60 {
        format!("{} 分 {:02} 秒", s / 60, s % 60)
    } else {
        format!("{s} 秒")
    }
}

/// 本地时间 HH:MM（按 UTC+8 近似，本工具面向中文用户）。
pub fn fmt_hm(ts: i64) -> String {
    let s = (ts + 8 * 3600).rem_euclid(86400);
    format!("{:02}:{:02}", s / 3600, (s % 3600) / 60)
}

// ---------- 线性图标（v0.2.488：Lucide 图标字体，预描边字形按码点绘制） ----------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Dashboard,
    Server,
    Users,
    Key,
    Plug,
    Cpu,
    ListOrdered,
    History,
    CalendarCheck,
    Globe,
    Layers,
    Blocks,
    Sliders,
    Palette,
    FolderOpen,
    Activity,
    Copy,
    Search,
    Command,
    Refresh,
    Pip,
    Minus,
    Square,
    Restore,
    X,
    Lock,
    Sparkles,
    Zap,
    Gauge,
    Grid,
    Rows,
    BarChart,
    PieChart,
    LineChart,
    Target,
}

/// 图标到 Phosphor Light 字形码点的映射（phosphor-light.ttf，UPM 1024）。
pub fn icon_glyph(kind: Icon) -> char {
    let cp: u32 = match kind {
        Icon::Dashboard => 0xE2C4,
        Icon::Server => 0xE1DE,
        Icon::Users => 0xE68E,
        Icon::Key => 0xE2D6,
        Icon::Plug => 0xEB5A,
        Icon::Cpu => 0xE610,
        Icon::ListOrdered => 0xE2F6,
        Icon::History => 0xE1A0,
        Icon::CalendarCheck => 0xE712,
        Icon::Globe => 0xE28C,
        Icon::Layers => 0xE468,
        Icon::Blocks => 0xE464,
        Icon::Sliders => 0xE434,
        Icon::Palette => 0xE6C8,
        Icon::FolderOpen => 0xE256,
        Icon::Activity => 0xE000,
        Icon::Copy => 0xE1CA,
        Icon::Search => 0xE30C,
        Icon::Command => 0xE1C4,
        Icon::Refresh => 0xE036,
        Icon::Pip => 0xE3E2,
        Icon::Minus => 0xE32A,
        Icon::Square => 0xE45E,
        Icon::Restore => 0xE1CA,
        Icon::X => 0xE4F6,
        Icon::Lock => 0xE2FA,
        Icon::Sparkles => 0xE6A2,
        Icon::Zap => 0xE2DE,
        Icon::Gauge => 0xE628,
        Icon::Grid => 0xE296,
        Icon::Rows => 0xE5A2,
        Icon::BarChart => 0xE150,
        Icon::PieChart => 0xE15A,
        Icon::LineChart => 0xE154,
        Icon::Target => 0xE47C,
    };
    char::from_u32(cp).unwrap_or('\u{e000}')
}

/// 在 `rect` 内居中绘制线性图标。
/// `sw` 为旧版手绘线宽参数，保留签名以兼容调用方；图标字体字形自带描边，仅用它做轻微视觉缩放。
pub fn icon(p: &Painter, rect: Rect, kind: Icon, color: Color32, sw: f32) {
    let base = rect.width().max(rect.height());
    if base <= 1.0 {
        return;
    }
    // v0.2.489：Phosphor 字形占满 em 框（yMin -64 / yMax 960，UPM 1024），按 rect 尺寸 1:1 绘制；
    // 旧线宽参数仅做轻微视觉缩放（sw 1.4~1.7 -> k 0.95~0.98），保持各个调用点的视觉协调。
    let k = (0.93 + (sw - 1.0) * 0.08).clamp(0.88, 1.02);
    let size = base * k;
    let f = icon_font(size);
    let galley = p.layout_no_wrap(icon_glyph(kind).to_string(), f, color);
    let gs = galley.size();
    let pos = Pos2::new(rect.center().x - gs.x * 0.5, rect.center().y - gs.y * 0.5);
    p.galley(pos, galley, color);
}

/// 圆角矩形小工具（填充 + 可选描边）。
pub fn boxed(p: &Painter, rect: Rect, cr: u8, fill: Color32, stroke: Stroke) {
    p.rect(rect, CornerRadius::same(cr), fill, stroke, StrokeKind::Inside);
}

