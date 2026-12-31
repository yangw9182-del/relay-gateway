//! §4.437：复刻版绘制原语 —— 渐变贴图烘焙、线性图标、文本与数字格式化。
//!
//! 所有渐变只在启动 / 切换主题时烘焙一次（小尺寸 RGBA 纹理），之后每帧只是普通贴图绘制，
//! 不参与逐像素计算；空闲时 egui 不重绘，CPU 接近 0。
//! v0.2.624：去模板化纸面化 —— 卡片双层投影收为单层轻影、外发光上限 0.10 / blur 8、
//! 顶部高光与底边反光整体减半（四个纯函数 + 四组单元测试）。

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

/// 顶栏底色：v0.2.550 取 surface 与 sidebar 之间的纸感中性色（与顶栏渐变贴图协调）。
pub fn title_bg(col: &Colors) -> Color32 {
    mix(col.surface, col.sidebar, if col.dark { 0.55 } else { 0.60 })
}

/// 侧栏底色：比画布亮一档（浅色）/ 比画布抬高一档（深色），形成左右分区。
pub fn side_bg(col: &Colors) -> Color32 {
    col.sidebar
}

/// v0.2.488：发丝线统一由主题边框色推导，不再写死冷灰。
/// v0.2.550：加深一档，避免浅色主题里分隔线几乎看不见。
pub fn hairline(col: &Colors) -> Color32 {
    mix(col.border, col.surface, if col.dark { 0.18 } else { 0.20 })
}

/// 卡片底色：保持画布 / 侧栏 / 卡片 / 浮层四级中性层次（卡片始终为最亮的纸白 surface）。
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
    /// v0.2.497：顶栏底纹（左侧强调色余光 + 顶部提亮）
    pub topbar: TextureHandle,
    /// v0.2.497：强调主按钮的竖向高光渐变
    pub cta: TextureHandle,
    /// v0.2.550：普通卡片底纹（纸白→冷灰微竖向渐变 + 左上角极淡品牌光）
    pub card: TextureHandle,
}

fn crgb(c: Color32) -> [f32; 3] {
    [c.r() as f32, c.g() as f32, c.b() as f32]
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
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
        // v0.2.550：恢复「有层次的现代极简」—— 每次切主题只烘焙一次小尺寸贴图，
        // 用极低成本的纸面渐变 / 微余光 / 顶部受光替代纯色块；每帧仍是普通贴图绘制。
        let acc_rgb = crgb(col.accent);
        let surf_rgb = crgb(col.surface);
        let hi_rgb = crgb(col.surface_hi());
        let lo_rgb = crgb(col.surface_lo());
        let white_rgb = [255.0f32, 255.0, 255.0];

        // Hero 卡：表面上下微渐变 + 左上角柔和品牌光 + 右上极淡紫调反光（克制，不刺眼）。
        let hero_al: f32 = if dark { 0.13 } else { 0.085 };
        let violet_rgb = crgb(Tone::Violet.c500());
        let hero = tex(ctx, "rg_hero", 32, 32, move |x, y| {
            let mut c = mix3(hi_rgb, lo_rgb, y);
            // 左上品牌光：中心 (0.07, -0.04) 向外柔和衰减
            let dx = (x - 0.07) / 0.74;
            let dy = (y + 0.04) / 0.92;
            let d = (dx * dx + dy * dy).sqrt();
            if d < 1.0 {
                let k = 1.0 - d;
                over(&mut c, acc_rgb, hero_al * k * k);
            }
            // 右上副色反光（紫调）：只占右上角一小片
            let dx2 = (x - 0.96) / 0.52;
            let dy2 = (y + 0.02) / 0.58;
            let d2 = (dx2 * dx2 + dy2 * dy2).sqrt();
            if d2 < 1.0 {
                let k2 = 1.0 - d2;
                over(&mut c, violet_rgb, (if dark { 0.075 } else { 0.045 }) * k2 * k2);
            }
            c
        });

        // KPI 五联卡：纸面微渐变 + 顶部语义色柔光（浅色 0.06 / 深色 0.10），让五张卡各有克制的色彩指向。
        let tones = [Tone::Green, Tone::Blue, Tone::Violet, Tone::Green, Tone::Amber];
        let tone = std::array::from_fn(|i| {
            let rgb = crgb(tones[i].c500());
            let nm = format!("rg_tone_{}", i);
            let ta: f32 = if dark { 0.10 } else { 0.06 };
            tex(ctx, &nm, 16, 32, move |x, y| {
                let mut c = mix3(hi_rgb, lo_rgb, y);
                let k = (1.0 - y) * (1.0 - y) * (1.0 - 0.35 * x);
                over(&mut c, rgb, ta * k);
                c
            })
        });

        // 地域条：强调色由亮到深线性过渡（带轻微高光感）
        let r0 = crgb(mix(col.accent, Color32::WHITE, if dark { 0.14 } else { 0.20 }));
        let r1 = crgb(mix(col.accent, Color32::from_rgb(0, 0, 0), if dark { 0.22 } else { 0.12 }));
        let region = tex(ctx, "rg_region", 64, 8, move |x, _| {
            let mut c = mix3(r0, r1, x);
            // 顶部 1/3 轻微提亮，横向渐变条更有体积
            over(&mut c, white_rgb, 0.06);
            c
        });

        // Logo：强调色对角渐变 + 左上镜面高光点
        let (l0, l1) = if dark {
            (
                crgb(mix(col.accent, Color32::WHITE, 0.26)),
                crgb(mix(col.accent, Color32::from_rgb(0, 0, 0), 0.28)),
            )
        } else {
            (
                crgb(mix(col.accent, Color32::WHITE, 0.22)),
                crgb(mix(col.accent, Color32::from_rgb(0, 0, 0), 0.14)),
            )
        };
        let logo = tex(ctx, "rg_logo", 32, 32, move |x, y| {
            let t = ((x * 0.35 + y * 0.65) as f32).clamp(0.0, 1.0);
            let mut c = mix3(l0, l1, t);
            let dx = x - 0.28;
            let dy = y - 0.20;
            let d = (dx * dx + dy * dy).sqrt() / 0.56;
            if d < 1.0 {
                over(&mut c, white_rgb, 0.26 * (1.0 - d));
            }
            c
        });

        // 侧栏选中胶囊：侧栏色混入少量强调色 + 竖向微渐变（克制着色，不再纯灰块）
        let act_top = crgb(mix(col.sidebar, col.accent, if dark { 0.20 } else { 0.11 }));
        let act_bot = crgb(mix(col.sidebar, col.accent, if dark { 0.09 } else { 0.035 }));
        let active = tex(ctx, "rg_active", 8, 16, move |_, y| mix3(act_top, act_bot, y));

        // 侧栏遥测卡：纸面上下微渐变（顶部亮一点、底部收回 surface）
        let tele = tex(ctx, "rg_tele", 8, 32, move |_, y| mix3(hi_rgb, lo_rgb, y * 0.85));

        // 底部卡片表头带：顶部带一丝品牌色、向下过渡到 elevated 中性底
        let band_top = crgb(mix(col.surface, col.accent, if dark { 0.08 } else { 0.045 }));
        let band_bot = crgb(mix(col.surface, col.elevated, if dark { 0.75 } else { 0.95 }));
        let band = tex(ctx, "rg_band", 8, 16, move |_, y| mix3(band_top, band_bot, y));

        // KPI 悬停叠加带：纸面微渐变 + 顶部淡淡品牌色（与卡片底纹同一套语言）
        let kpi_band = {
            let ta: f32 = if dark { 0.075 } else { 0.045 };
            tex(ctx, "rg_kpi_band", 16, 32, move |x, y| {
                let mut c = mix3(hi_rgb, lo_rgb, y);
                let k = (1.0 - y) * (1.0 - 0.30 * x);
                over(&mut c, acc_rgb, ta * k);
                c
            })
        };

        // 图标胶囊底色：elevated 自下而上提亮一档，带微弱高光
        let pill_hi = crgb(mix(col.elevated, col.surface, 0.70));
        let pill_lo = crgb(mix(col.elevated, col.surface, 0.10));
        let kpi_pill = tex(ctx, "rg_kpi_pill", 8, 16, move |_, y| mix3(pill_hi, pill_lo, y));

        // 百分比胶囊底色：纸白→elevated 微渐变并带一丝品牌色
        let pct_top = crgb(mix(col.surface, col.accent, if dark { 0.10 } else { 0.05 }));
        let pct_bot = crgb(mix(col.elevated, col.accent, if dark { 0.06 } else { 0.02 }));
        let pct_pill = tex(ctx, "rg_pct_pill", 8, 16, move |_, y| mix3(pct_top, pct_bot, y));

        // 画布背景：横向极淡、纵向略有明暗变化的冷调纸面（顶部微亮、底部收深一档，透明度极低）
        let can_top = crgb(mix(col.canvas, col.surface, if dark { 0.06 } else { 0.30 }));
        let can_bot = crgb(mix(col.canvas, col.ink, if dark { 0.0 } else { 0.025 }));
        let canvas = tex(ctx, "rg_canvas", 8, 64, move |_, y| mix3(can_top, can_bot, y));

        // 顶栏底纹：title_bg 底 + 顶部轻提亮 + 左侧品牌色横向衰减余晖
        let tb_base = title_bg(col);
        let tb_top = crgb(mix(tb_base, Color32::WHITE, if dark { 0.035 } else { 0.40 }));
        let tb_bot = crgb(tb_base);
        let tb_ta: f32 = if dark { 0.10 } else { 0.075 };
        let tb = tex(ctx, "rg_topbar", 64, 16, move |x, y| {
            let mut c = mix3(tb_top, tb_bot, y);
            let k = (1.0 - x).clamp(0.0, 1.0);
            over(&mut c, acc_rgb, tb_ta * k * k * k);
            c
        });

        // 主按钮：强调色竖向渐变（顶部受光提亮、底部压深）+ 左上微高光
        let c_top = crgb(mix(col.accent, Color32::WHITE, if dark { 0.20 } else { 0.13 }));
        let c_bot = crgb(mix(col.accent, Color32::from_rgb(0, 0, 0), if dark { 0.16 } else { 0.10 }));
        let cta = tex(ctx, "rg_cta", 16, 32, move |x, y| {
            let mut c = mix3(c_top, c_bot, y);
            let dx = (x - 0.18) / 0.62;
            let dy = (y + 0.05) / 0.55;
            let d = (dx * dx + dy * dy).sqrt();
            if d < 1.0 {
                over(&mut c, white_rgb, 0.10 * (1.0 - d));
            }
            c
        });

        // 普通卡片底纹（v0.2.550 新增）：纸白→冷灰微竖渐 + 顶部内侧受光 + 左上品牌色极淡余光。
        let card_top_light: f32 = if dark { 0.03 } else { 0.30 };
        let card_acc: f32 = if dark { 0.10 } else { 0.055 };
        let card = tex(ctx, "rg_card", 32, 32, move |x, y| {
            let mut c = mix3(hi_rgb, lo_rgb, (y * 0.88 + x * 0.04).clamp(0.0, 1.0));
            let tl = ((0.16 - y) / 0.16).clamp(0.0, 1.0);
            over(&mut c, white_rgb, card_top_light * tl * tl);
            let dx = (x - 0.04) / 0.64;
            let dy = (y + 0.03) / 0.82;
            let d = (dx * dx + dy * dy).sqrt();
            if d < 1.0 {
                let k = 1.0 - d;
                over(&mut c, acc_rgb, card_acc * k * k);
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
            topbar: tb,
            cta,
            card,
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

/// v0.2.550：普通卡片外壳的「纸面 + 柔影 + 顶部受光 + 发丝描边」统一绘制。
/// 顺序：柔和投影 → 烘焙卡片渐变贴图（含发丝描边）→ 顶部内侧受光线 → 底部内侧反光细线。
/// v0.2.624：投影收为单层轻贴地影、顶部高光与底部反光整体减半，去掉模板化的塑胶浮起感。
pub fn paint_card_shell(p: &Painter, card_tex: &TextureHandle, rect: Rect, col: &Colors, lift: f32, border: Color32) {
    let lift = lift.clamp(0.0, 1.0);
    let dark = col.dark;
    card_elev(p, rect, dark, lift);
    paint_tex(p, card_tex, rect, R_CARD, Stroke::new(1.0, border));
    top_hl(p, rect, R_CARD, dark, 0.95 + 0.10 * lift);
    // 底部内侧反光：浅色仅悬停 / 深色常驻，让卡片底边有轻微受光体积感（v0.2.624 减半）。
    let (d0, d1, l1) = card_bottom_gloss(dark);
    let bot_a = if dark { d0 + d1 * lift } else { l1 * lift };
    if bot_a > 0.004 {
        let c = Color32::WHITE;
        let al = bot_a;
        let h = (R_CARD as f32).max(2.0).min(rect.width() * 0.30);
        let x0 = rect.min.x + h;
        let x1 = rect.max.x - h;
        if x1 > x0 + 2.0 {
            let xm = (x0 + x1) * 0.5;
            let y = rect.max.y - 1.0;
            let edge = a(c, al * 0.08);
            let mid = a(c, al);
            let mut m = egui::Mesh::default();
            let i0 = m.vertices.len() as u32;
            m.colored_vertex(egui::pos2(x0, y), edge);
            m.colored_vertex(egui::pos2(x0, y - 1.0), edge);
            m.colored_vertex(egui::pos2(xm, y), mid);
            m.colored_vertex(egui::pos2(xm, y - 1.0), mid);
            m.colored_vertex(egui::pos2(x1, y), edge);
            m.colored_vertex(egui::pos2(x1, y - 1.0), edge);
            m.add_triangle(i0, i0 + 1, i0 + 2);
            m.add_triangle(i0 + 1, i0 + 3, i0 + 2);
            m.add_triangle(i0 + 2, i0 + 3, i0 + 4);
            m.add_triangle(i0 + 3, i0 + 5, i0 + 4);
            p.add(Shape::mesh(m));
        }
    }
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

/// 设计 token —— 更细腻的圆角阶梯（卡片 / 控件 / 小元素）。
/// v0.2.550：从 10 / 6 / 4 恢复到 12 / 8 / 6，整体更柔和、贴近现代卡片式桌面观感。
pub const R_CARD: u8 = 12;
pub const R_CTRL: u8 = 8;
pub const R_SMALL: u8 = 6;

/// v0.2.624：纸面化卡片投影参数（返回 模糊半径 blur / 垂直偏移 dy / 阴影 alpha）。
/// 不再用「大半径弥散 + 贴地接触」双层塑胶影，改为单层小半径轻影贴住画布；
/// 悬停抬升只让影深一档、模糊半径 +2，克制到几乎只提供层次提示。
pub fn card_elev_k(dark: bool, lift: f32) -> (u8, i8, u8) {
    let lift = if lift.is_finite() { lift.clamp(0.0, 1.0) } else { 0.0 };
    let (base_a, gain_a, base_blur, base_dy) = if dark {
        (15.0f32, 8.0f32, 7.0f32, 2.0f32)
    } else {
        (6.0f32, 4.0f32, 6.0f32, 2.0f32)
    };
    let alpha = (base_a + gain_a * lift).round().clamp(0.0, 255.0) as u8;
    let blur = (base_blur + 2.0 * lift).round().clamp(1.0, 24.0) as u8;
    let dy = (base_dy + lift).round().clamp(0.0, 8.0) as i8;
    (blur, dy, alpha)
}

/// v0.2.624：卡片底边内侧反光（深色常驻底值 / 深色悬停增量 / 浅色悬停增量），较 v0.2.550 减半。
pub fn card_bottom_gloss(dark: bool) -> (f32, f32, f32) {
    if dark {
        (0.036, 0.022, 0.0)
    } else {
        (0.0, 0.0, 0.024)
    }
}

/// v0.2.624：外发光的克制上限 —— 所有调用方名义 alpha 统一乘 0.38 并封顶 0.10，blur 上限 8。
/// 旧版 0.28 / 18 更像是「模板 SaaS 的彩色辉光」；纸面化的界面只保留可感知的细边色晕。
pub fn glow_cap(alpha: f32, blur: u8) -> (f32, u8) {
    let alpha = if alpha.is_finite() { alpha.clamp(0.0, 1.0) } else { 0.0 };
    let capped = (alpha * 0.38).min(0.10);
    (capped, blur.min(8))
}

/// v0.2.624：顶部内侧高光强度上限 —— 深色最高 0.055、浅色最高 0.13，随调用方 strength 线性缩放。
pub fn top_hl_alpha(dark: bool, strength: f32) -> f32 {
    let k = if strength.is_finite() { strength.clamp(0.0, 1.2) } else { 0.0 };
    if dark {
        (0.048 * k).min(0.055)
    } else {
        (0.105 * k).min(0.13)
    }
}

/// 卡片轻影（v0.2.624 单层纸面影）：替代 v0.2.550 的双层投影。
pub fn card_elev(p: &Painter, rect: Rect, dark: bool, lift: f32) {
    let (blur, dy, alpha) = card_elev_k(dark, lift);
    let tone = if dark {
        Color32::from_rgb(0, 0, 0)
    } else {
        Color32::from_rgb(15, 23, 42)
    };
    shadow(
        p,
        rect,
        R_CARD,
        [0, dy],
        blur,
        Color32::from_rgba_unmultiplied(tone.r(), tone.g(), tone.b(), alpha),
    );
}

/// 外发光（v0.2.624 克制档：见 `glow_cap`，最大 alpha 0.10、blur 8；调用方多传较高的名义值，
/// 由这里统一压低，去掉霓虹灯式的彩色光晕）。
pub fn glow(p: &Painter, rect: Rect, cr: u8, color: Color32, alpha: f32, blur: u8) {
    let (alpha, blur) = glow_cap(alpha, blur);
    if alpha <= 0.004 {
        return;
    }
    let s = egui::Shadow {
        offset: [0, 1],
        blur,
        spread: 0,
        color: a(color, alpha),
    };
    p.add(Shape::Rect(s.as_shape(rect, cr)));
}

/// 顶部内侧高光线（v0.2.624 纸面化：浅色最高 0.13、深色最高 0.055，见 `top_hl_alpha`）。
pub fn top_hl(p: &Painter, rect: Rect, cr: u8, dark: bool, strength: f32) {
    if rect.width() <= 6.0 || rect.height() <= 4.0 {
        return;
    }
    let r = CornerRadius::same(cr);
    let al: f32 = top_hl_alpha(dark, strength);
    if al <= 0.004 {
        return;
    }
    let h: f32 = (r.nw as f32).max(2.0).min(rect.height() * 0.45);
    let x0: f32 = rect.min.x + h;
    let x1: f32 = rect.max.x - h;
    if x1 <= x0 + 2.0 {
        return;
    }
    let y: f32 = rect.min.y + 0.5;
    let xm: f32 = (x0 + x1) * 0.5;
    let edge = a(Color32::WHITE, al * 0.08);
    let mid = a(Color32::WHITE, al);
    let mut m = egui::Mesh::default();
    let i0 = m.vertices.len() as u32;
    m.colored_vertex(egui::pos2(x0, y), edge);
    m.colored_vertex(egui::pos2(x0, y + 1.0), edge);
    m.colored_vertex(egui::pos2(xm, y), mid);
    m.colored_vertex(egui::pos2(xm, y + 1.0), mid);
    m.colored_vertex(egui::pos2(x1, y), edge);
    m.colored_vertex(egui::pos2(x1, y + 1.0), edge);
    m.add_triangle(i0, i0 + 1, i0 + 2);
    m.add_triangle(i0 + 1, i0 + 3, i0 + 2);
    m.add_triangle(i0 + 2, i0 + 3, i0 + 4);
    m.add_triangle(i0 + 3, i0 + 5, i0 + 4);
    p.add(Shape::mesh(m));
}

/// 硬件加速双色竖向渐变填充矩形。
pub fn grad_rect_v(p: &Painter, rect: Rect, top: Color32, bot: Color32) {
    if rect.width() <= 0.5 || rect.height() <= 0.5 {
        return;
    }
    let mut m = egui::Mesh::default();
    let i0 = m.vertices.len() as u32;
    m.colored_vertex(rect.left_top(), top);
    m.colored_vertex(rect.right_top(), top);
    m.colored_vertex(rect.right_bottom(), bot);
    m.colored_vertex(rect.left_bottom(), bot);
    m.add_triangle(i0, i0 + 1, i0 + 2);
    m.add_triangle(i0, i0 + 2, i0 + 3);
    p.add(Shape::mesh(m));
}

/// 硬件加速双色横向渐变填充矩形。
pub fn grad_rect_h(p: &Painter, rect: Rect, left: Color32, right: Color32) {
    if rect.width() <= 0.5 || rect.height() <= 0.5 {
        return;
    }
    let mut m = egui::Mesh::default();
    let i0 = m.vertices.len() as u32;
    m.colored_vertex(rect.left_top(), left);
    m.colored_vertex(rect.right_top(), right);
    m.colored_vertex(rect.right_bottom(), right);
    m.colored_vertex(rect.left_bottom(), left);
    m.add_triangle(i0, i0 + 1, i0 + 2);
    m.add_triangle(i0, i0 + 2, i0 + 3);
    p.add(Shape::mesh(m));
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
    let k = (0.96 + (sw - 1.0) * 0.08).clamp(0.90, 1.05);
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

#[cfg(test)]
mod tests {
    use super::{card_bottom_gloss, card_elev_k, glow_cap, top_hl_alpha};

    #[test]
    fn v624_card_elev_k_branches() {
        assert_eq!(card_elev_k(true, 0.0), (7, 2, 15));
        assert_eq!(card_elev_k(true, 1.0), (9, 3, 23));
        assert_eq!(card_elev_k(false, 0.0), (6, 2, 6));
        assert_eq!(card_elev_k(false, 1.0), (8, 3, 10));
        assert_eq!(card_elev_k(false, 0.25), (7, 2, 7));
        assert_eq!(card_elev_k(true, 2.0), card_elev_k(true, 1.0));
        assert_eq!(card_elev_k(false, -1.0), card_elev_k(false, 0.0));
        assert_eq!(card_elev_k(true, f32::NAN), card_elev_k(true, 0.0));
    }

    #[test]
    fn v624_glow_cap_branches() {
        assert_eq!(glow_cap(0.0, 18), (0.0, 8));
        assert_eq!(glow_cap(0.5, 18), (0.10, 8));
        assert_eq!(glow_cap(0.5, 4), (0.10, 4));
        assert_eq!(glow_cap(0.3, 18), (0.10, 8));
        assert_eq!(glow_cap(f32::NAN, 6), (0.0, 6));
        let (a, b) = glow_cap(0.1, 6);
        assert!(a > 0.0 && a < 0.10 && b == 6);
        let (a2, _) = glow_cap(0.2, 6);
        assert!(a2 > a);
    }

    #[test]
    fn v624_top_hl_alpha_branches() {
        assert_eq!(top_hl_alpha(true, 0.0), 0.0);
        assert_eq!(top_hl_alpha(true, 1.0), 0.048);
        assert_eq!(top_hl_alpha(true, 2.0), 0.055);
        assert_eq!(top_hl_alpha(false, 0.0), 0.0);
        assert_eq!(top_hl_alpha(false, 1.0), 0.105);
        let hi = top_hl_alpha(false, 2.0);
        assert!(hi > 0.12 && hi < 0.13);
        assert_eq!(top_hl_alpha(false, f32::NAN), 0.0);
    }

    #[test]
    fn v624_card_bottom_gloss_branches() {
        assert_eq!(card_bottom_gloss(true), (0.036, 0.022, 0.0));
        assert_eq!(card_bottom_gloss(false), (0.0, 0.0, 0.024));
    }
}

