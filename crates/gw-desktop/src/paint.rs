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
    /// v0.2.497：顶栏底纹（左侧强调色余光 + 顶部提亮）
    pub topbar: TextureHandle,
    /// v0.2.497：强调主按钮的竖向高光渐变
    pub cta: TextureHandle,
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
        // v0.2.497：恢复光影层次 —— 主视觉卡 = 中性表面 + 强调色左上主光 + 副色右上反光 + 底部收束。
        let acc_rgb = crgb(col.accent);
        let sec_rgb = crgb(mix(col.accent, Tone::Violet.c500(), if dark { 0.45 } else { 0.32 }));
        let hero_base = crgb(col.surface);
        let (ha, hb, hc) = if dark { (0.34, 0.18, 0.09) } else { (0.22, 0.11, 0.045) };
        let hero = tex(ctx, "rg_hero", 160, 80, move |x, y| {
            let mut c = hero_base;
            radial(&mut c, x, y, 0.06, -0.02, 0.76, 1.55, acc_rgb, ha, 0.86);
            radial(&mut c, x, y, 0.96, 0.06, 0.48, 1.15, sec_rgb, hb, 0.78);
            radial(&mut c, x, y, 0.52, 1.28, 0.66, 0.88, acc_rgb, hc, 0.92);
            // Subtle top-down studio glass sheen
            linear_v(&mut c, y, [255.0, 255.0, 255.0], if dark { 0.045 } else { 0.18 }, 0.45);
            c
        });
        // KPI 五联卡：卡面 + 语义色左上柔光 + 右下深色收边（语义色有存在感但不抢数字）。
        let tones = [Tone::Green, Tone::Blue, Tone::Violet, Tone::Green, Tone::Amber];
        let tone = std::array::from_fn(|i| {
            let rgb = crgb(tones[i].c500());
            let rgb2 = crgb(tones[i].c600());
            let nm = format!("rg_tone_{}", i);
            let base = crgb(col.surface);
            let (ta, tb) = if dark { (0.16, 0.065) } else { (0.115, 0.04) };
            tex(ctx, &nm, 96, 48, move |x, y| {
                let mut c = base;
                radial(&mut c, x, y, 0.0, -0.06, 1.15, 1.50, rgb, ta, 1.0);
                radial(&mut c, x, y, 1.05, 1.08, 0.85, 1.05, rgb2, tb, 0.92);
                linear_v(&mut c, y, [255.0, 255.0, 255.0], if dark { 0.035 } else { 0.14 }, 0.42);
                c
            })
        });
        // 地域条：主题强调色 → 副色（不再写死 sky→indigo）
        let (r0, r1) = (crgb(col.accent), crgb(mix(col.accent, Tone::Violet.c500(), if dark { 0.40 } else { 0.28 })));
        let region = tex(ctx, "rg_region", 64, 8, move |x, _| {
            [
                r0[0] + (r1[0] - r0[0]) * x,
                r0[1] + (r1[1] - r0[1]) * x,
                r0[2] + (r1[2] - r0[2]) * x,
            ]
        });
        // Logo：强调色斜向渐变 + 左上高光（亮蓝色徽标，深浅主题都有光泽）
        let (l0, l1) = if dark {
            (
                crgb(mix(col.accent, Color32::WHITE, 0.26)),
                crgb(mix(col.accent, Color32::from_rgb(0, 0, 0), 0.50)),
            )
        } else {
            (
                crgb(mix(col.accent, Color32::WHITE, 0.24)),
                crgb(mix(col.accent, Color32::from_rgb(0, 0, 0), 0.36)),
            )
        };
        let white_rgb = [255.0f32, 255.0, 255.0];
        let logo = tex(ctx, "rg_logo", 32, 32, move |x, y| {
            let t = ((x * 0.40 + y * 0.60) as f32).clamp(0.0, 1.0);
            let mut c = [
                l0[0] + (l1[0] - l0[0]) * t,
                l0[1] + (l1[1] - l0[1]) * t,
                l0[2] + (l1[2] - l0[2]) * t,
            ];
            radial(&mut c, x, y, 0.20, 0.14, 0.50, 0.50, white_rgb, 0.34, 0.70);
            c
        });
        // 侧栏选中胶囊：强调色渐变（上亮下稳）+ 右上副色反光
        let acc_sb = crgb(col.accent);
        let sec_sb = sec_rgb;
        let active = if dark {
            let base = crgb(col.elevated);
            tex(ctx, "rg_active", 32, 32, move |x, y| {
                let mut c = base;
                over(&mut c, acc_sb, 0.26 - 0.10 * y);
                radial(&mut c, x, y, 0.92, 0.10, 0.55, 0.70, sec_sb, 0.12, 0.9);
                c
            })
        } else {
            let base = crgb(col.surface);
            tex(ctx, "rg_active", 32, 32, move |x, y| {
                let mut c = base;
                over(&mut c, acc_sb, 0.18 - 0.07 * y);
                radial(&mut c, x, y, 0.92, 0.10, 0.55, 0.70, sec_sb, 0.09, 0.9);
                c
            })
        };
        // 侧栏遥测卡：卡面 + 顶部强调色柔光
        let tele_base = crgb(card_bg(col));
        let tele = tex(ctx, "rg_tele", 8, 64, move |_, y| {
            let mut c = tele_base;
            let al = if dark { 0.16 } else { 0.11 } * (1.0 - y).powf(1.4);
            over(&mut c, acc_rgb, al);
            c
        });
        // 底部卡片表头带：卡面 + 顶部强调色渐隐（用于表头行背景）
        let band_base = crgb(card_bg(col));
        let band = tex(ctx, "rg_band", 8, 32, move |_, y| {
            let mut c = band_base;
            let al = if dark { 0.13 } else { 0.085 } * (1.0 - y).powf(1.5);
            over(&mut c, acc_rgb, al);
            c
        });
        // KPI 表头渐隐带：中性表面 + 强调色渐隐
        let kpi_band = {
            let base = crgb(card_bg(col));
            let acc = crgb(col.accent);
            let (ta, tb) = if dark { (0.22, 0.0) } else { (0.15, 0.0) };
            tex(ctx, "rg_kpi_band", 8, 64, move |_, y| {
                let al = ta + (tb - ta) * (y / 0.90).min(1.0);
                let mut c = base;
                over(&mut c, acc, al);
                c
            })
        };
        // 图标胶囊底色：浮层色 + 左上强调色柔光
        let kpi_pill = {
            let base = crgb(col.elevated);
            let acc = crgb(col.accent);
            let a0 = if dark { 0.16 } else { 0.09 };
            tex(ctx, "rg_kpi_pill", 8, 16, move |_, y| {
                let mut c = base;
                over(&mut c, acc, a0 * (1.0 - y));
                c
            })
        };
        // 百分比胶囊底色：浮层色 + 琥珀柔光
        let pct_pill = {
            let base = crgb(col.elevated);
            let amb = crgb(Tone::Amber.c500());
            let a0 = if dark { 0.18 } else { 0.11 };
            tex(ctx, "rg_pct_pill", 8, 16, move |_, y| {
                let mut c = base;
                over(&mut c, amb, a0 * (1.0 - y));
                c
            })
        };
        // v0.2.497：画布环境光 —— 三团柔光：强调色左上主光 + 副色右上反光 + 强调色右下收束。
        let base = crgb(col.canvas);
        let accent = crgb(col.accent);
        let sec = sec_rgb;
        let (a_tl, a_tr, a_br) = if dark { (0.26, 0.14, 0.16) } else { (0.19, 0.09, 0.12) };
        let canvas = tex(ctx, "rg_canvas", 192, 96, move |x, y| {
            let mut c = base;
            let dx = (x - 0.12) / 0.50;
            let dy = (y + 0.08) / 0.40;
            let d = (dx * dx + dy * dy).sqrt();
            if d < 1.0 {
                over(&mut c, accent, (1.0 - d).powf(1.65) * a_tl);
            }
            let dx1 = (x - 0.94) / 0.48;
            let dy1 = (y + 0.04) / 0.34;
            let d1 = (dx1 * dx1 + dy1 * dy1).sqrt();
            if d1 < 1.0 {
                over(&mut c, sec, (1.0 - d1).powf(1.65) * a_tr);
            }
            let dx2 = (x - 0.98) / 0.46;
            let dy2 = (y - 1.08) / 0.38;
            let d2 = (dx2 * dx2 + dy2 * dy2).sqrt();
            if d2 < 1.0 {
                over(&mut c, accent, (1.0 - d2).powf(1.75) * a_br);
            }
            c
        });
        // 顶栏底纹：表面色 + 左端强调色余光 + 中段副色微光
        let tb_base = crgb(title_bg(col));
        let tb = tex(ctx, "rg_topbar", 128, 8, move |x, y| {
            let mut c = tb_base;
            radial(&mut c, x, y, -0.02, 0.30, 0.34, 1.30, accent, if dark { 0.20 } else { 0.13 }, 1.0);
            radial(&mut c, x, y, 0.58, -0.30, 0.30, 1.40, sec, if dark { 0.09 } else { 0.055 }, 1.0);
            c
        });
        // 主按钮渐变：强调色上亮下深（配合顶部高光线）
        let c_top = crgb(mix(col.accent, Color32::WHITE, if dark { 0.10 } else { 0.16 }));
        let c_bot = crgb(mix(col.accent, Color32::from_rgb(0, 0, 0), if dark { 0.16 } else { 0.08 }));
        let cta = tex(ctx, "rg_cta", 8, 16, move |_, y| {
            [
                c_top[0] + (c_bot[0] - c_top[0]) * y,
                c_top[1] + (c_bot[1] - c_top[1]) * y,
                c_top[2] + (c_bot[2] - c_top[2]) * y,
            ]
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

/// v0.2.497：卡片双层投影 —— 一层柔和环境影 + 一层贴边接触影；悬停抬升时两层一起加深。
/// 只表达层级与光影，不涂语义色。
pub fn card_elev(p: &Painter, rect: Rect, dark: bool, lift: f32) {
    let lift = lift.clamp(0.0, 1.0);
    // 环境影：模糊大、偏移随抬升起沉
    let o_env = (4.0 + 6.0 * lift).round() as i8;
    let b_env = (14.0 + 14.0 * lift).round() as u8;
    let a_env = if dark {
        (44.0 + 34.0 * lift).round() as u8
    } else {
        (18.0 + 16.0 * lift).round() as u8
    };
    shadow(p, rect, R_CARD, [0, o_env], b_env, Color32::from_rgba_unmultiplied(15, 23, 42, a_env));
    // 接触影：贴边一条，勾出卡片边缘
    let o_c = (1.0 + 1.0 * lift).round() as i8;
    let b_c = (2.0 + 2.0 * lift).round() as u8;
    let a_c = if dark {
        (30.0 + 16.0 * lift).round() as u8
    } else {
        (15.0 + 10.0 * lift).round() as u8
    };
    shadow(p, rect, R_CARD, [0, o_c], b_c, Color32::from_rgba_unmultiplied(15, 23, 42, a_c));
}

/// v0.2.497：外发光（强调色光晕）—— 用于主按钮 / 选中态 / 悬停高亮。
pub fn glow(p: &Painter, rect: Rect, cr: u8, color: Color32, alpha: f32, blur: u8) {
    if alpha <= 0.004 {
        return;
    }
    let s = egui::Shadow {
        offset: [0, 2],
        blur,
        spread: 0,
        color: a(color, alpha),
    };
    p.add(Shape::Rect(s.as_shape(rect, cr)));
}

/// v0.2.497：顶部内侧高光线 —— 给面板 / 卡片 / 胶囊加一道顶部受光。
/// 升级为渐隐高光（两端透明、中间锐利受光），模拟 studio glass 顶部折射。
pub fn top_hl(p: &Painter, rect: Rect, cr: u8, dark: bool, strength: f32) {
    if rect.width() <= 6.0 || rect.height() <= 4.0 {
        return;
    }
    let r = CornerRadius::same(cr);
    let k = strength.clamp(0.0, 1.5);
    let al = if dark { 0.13 * k } else { 0.92 * k };
    let h = (r.nw as f32).max(2.0).min(rect.height() * 0.45);
    let x0 = rect.min.x + h;
    let x1 = rect.max.x - h;
    if x1 <= x0 + 2.0 {
        return;
    }
    let y = rect.min.y + 0.5;
    let xm = (x0 + x1) * 0.5;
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

