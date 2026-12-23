//! §4.437：复刻版绘制原语 —— 渐变贴图烘焙、线性图标、文本与数字格式化。
//!
//! 所有渐变只在启动 / 切换主题时烘焙一次（小尺寸 RGBA 纹理），之后每帧只是普通贴图绘制，
//! 不参与逐像素计算；空闲时 egui 不重绘，CPU 接近 0。

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Vec2,
};
use eframe::egui::{epaint::RectShape, ColorImage};

pub use crate::theme::{bold_font, mono_font, ui_font};
use crate::theme::{Colors, Tone};

// ---------- 语义色 ----------
pub fn sky400() -> Color32 {
    Color32::from_rgb(56, 189, 248)
}
pub fn sky500() -> Color32 {
    Color32::from_rgb(14, 165, 233)
}
pub fn sky600() -> Color32 {
    Color32::from_rgb(2, 132, 199)
}
pub fn sky700() -> Color32 {
    Color32::from_rgb(3, 105, 161)
}
pub fn indigo500() -> Color32 {
    Color32::from_rgb(99, 102, 241)
}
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
    if col.dark {
        col.surface
    } else {
        Color32::from_rgb(253, 254, 253)
    }
}

pub fn side_bg(col: &Colors) -> Color32 {
    if col.dark {
        col.sidebar
    } else {
        Color32::from_rgb(253, 254, 254)
    }
}

pub fn hairline(col: &Colors) -> Color32 {
    if col.dark {
        col.border
    } else {
        Color32::from_rgb(232, 237, 243)
    }
}

/// 卡片底色（略偏冷白，对应 .apple-card 的 surface 叠在画布上的观感）。
pub fn card_bg(col: &Colors) -> Color32 {
    if col.dark {
        col.surface
    } else {
        Color32::from_rgb(251, 252, 253)
    }
}

pub fn primary_fg(col: &Colors) -> Color32 {
    if col.dark {
        Color32::from_rgb(9, 9, 11)
    } else {
        Color32::WHITE
    }
}

// ---------- 渐变贴图 ----------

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
        // Hero 渐变（按目标截图 v0.2.333 拟合）：左上天空蓝 → 右上靛紫 → 底部薄荷绿 + 顶部白色高光
        let hero_base = if dark {
            crgb(col.surface)
        } else {
            [250.0, 251.0, 252.0]
        };
        let (sa, va, ea, wa, we) = if dark {
            (0.22, 0.17, 0.16, 0.10, 0.72)
        } else {
            (0.351, 0.266, 0.260, 0.60, 0.98)
        };
        let hero = tex(ctx, "rg_hero", 160, 80, move |x, y| {
            let mut c = hero_base;
            linear_v(&mut c, y, [255.0, 255.0, 255.0], wa, we);
            radial(&mut c, x, y, 0.555, 1.052, 0.319, 1.10, [14.0, 186.0, 141.0], ea, 0.764);
            radial(&mut c, x, y, 0.158, 0.225, 0.427, 3.10, [57.0, 189.0, 250.0], sa, 0.656);
            radial(&mut c, x, y, 0.855, 0.21, 0.392, 3.48, [123.0, 134.0, 252.0], va, 0.676);
            c
        });
        // KPI 五联卡注色（绿 / 蓝 / 紫 / 绿 / 琥珀），按目标截图逐卡拟合
        let tones = [Tone::Green, Tone::Blue, Tone::Violet, Tone::Green, Tone::Amber];
        let tone_alphas = [0.246f32, 0.193, 0.160, 0.201, 0.167];
        let tone_base = if dark { crgb(col.elevated) } else { [254.12, 254.12, 254.12] };
        let tone = std::array::from_fn(|i| {
            let rgb = crgb(tones[i].c500());
            let nm = format!("rg_tone_{}", i);
            if dark {
                let a0 = tone_alphas[i] * 0.55;
                let base = crgb(col.elevated);
                tex(ctx, &nm, 96, 48, move |x, y| {
                    let mut c = base;
                    linear_v(&mut c, y, [255.0, 255.0, 255.0], 0.06, 0.46);
                    radial(&mut c, x, y, -0.06, -0.10, 1.90, 2.30, rgb, a0, 1.0);
                    c
                })
            } else if i == 0 {
                // 卡 0（绿）：独立的左上绿色径向 + 右上蓝紫高光
                let base = [253.793, 253.793, 253.793];
                tex(ctx, &nm, 96, 48, move |x, y| {
                    let mut c = base;
                    linear_v(&mut c, y, [255.0, 255.0, 255.0], 1.0, 1.29);
                    radial(&mut c, x, y, -0.219, -0.283, 2.326, 6.634, rgb, 0.246, 0.817);
                    radial(&mut c, x, y, 0.814, 0.212, 0.35, 0.66, [105.6, 105.0, 255.0], 0.300, 0.753);
                    c
                })
            } else {
                // 卡 1..4：共享形状（左上角柔和色晕，向底部淡出）
                let a0 = tone_alphas[i];
                tex(ctx, &nm, 96, 48, move |x, y| {
                    let mut c = tone_base;
                    linear_v(&mut c, y, [255.0, 255.0, 255.0], 1.0, 1.188);
                    radial(&mut c, x, y, -0.40, -0.351, 4.355, 2.337, rgb, a0, 1.056);
                    c
                })
            }
        });
        // 地域条：sky → indigo
        let (r0, r1) = (crgb(sky500()), crgb(indigo500()));
        let region = tex(ctx, "rg_region", 64, 8, move |x, _| {
            [
                r0[0] + (r1[0] - r0[0]) * x,
                r0[1] + (r1[1] - r0[1]) * x,
                r0[2] + (r1[2] - r0[2]) * x,
            ]
        });
        // Logo
        let (l0, l1) = if dark {
            (crgb(sky400()), crgb(indigo500()))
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
        // 侧栏选中胶囊：#e0f2fe → #f0f9ff（深色：sky 低透明度）
        let active = if dark {
            let base = crgb(col.surface);
            let acc = crgb(sky500());
            let s = tex(ctx, "rg_active", 32, 32, move |_, y| {
                let mut c = base;
                over(&mut c, acc, 0.26 - 0.12 * y);
                c
            });
            s
        } else {
            tex(ctx, "rg_active", 32, 32, move |_, y| {
                let top = [224.0, 242.0, 254.0];
                let bot = [240.0, 249.0, 255.0];
                [
                    top[0] + (bot[0] - top[0]) * y,
                    top[1] + (bot[1] - top[1]) * y,
                    top[2] + (bot[2] - top[2]) * y,
                ]
            })
        };
        // 侧栏遥测卡：accent 由上向下淡出
        let tele_base = if dark { crgb(col.elevated) } else { [249.0, 251.0, 253.0] };
        let acc = crgb(col.accent);
        let (ta, tm) = if dark { (0.16f32, 0.04f32) } else { (0.16f32, 0.02f32) };
        let tele = tex(ctx, "rg_tele", 8, 64, move |_, y| {
            let mut c = tele_base;
            let al = if y < 0.42 {
                ta + (tm - ta) * (y / 0.42)
            } else {
                tm * (1.0 - (y - 0.42) / 0.58)
            };
            over(&mut c, acc, al.max(0.0));
            c
        });
        // 底部卡片表头渐隐带
        let band = if dark {
            let base = crgb(card_bg(col));
            let acc = crgb(col.accent);
            tex(ctx, "rg_band", 8, 32, move |_, y| {
                let mut c = base;
                over(&mut c, acc, 0.12 * (1.0 - y));
                c
            })
        } else {
            let top = [234.0, 242.0, 248.0];
            let bot = [251.0, 252.0, 253.0];
            tex(ctx, "rg_band", 8, 32, move |_, y| {
                [
                    top[0] + (bot[0] - top[0]) * y,
                    top[1] + (bot[1] - top[1]) * y,
                    top[2] + (bot[2] - top[2]) * y,
                ]
            })
        };
        // KPI 表头天蓝渐隐带（目标：#d7e9f2 → #fafcfd，上缘略深）
        let kpi_band = if dark {
            let base = crgb(col.surface);
            let acc = crgb(col.accent);
            tex(ctx, "rg_kpi_band", 8, 64, move |_, y| {
                let mut c = base;
                over(&mut c, acc, 0.14 * (1.0 - y));
                c
            })
        } else {
            let top = [213.0, 232.0, 242.0];
            let bot = [250.0, 252.0, 253.0];
            tex(ctx, "rg_kpi_band", 8, 64, move |_, y| {
                let t = (y / 0.86).min(1.0);
                [
                    top[0] + (bot[0] - top[0]) * t,
                    top[1] + (bot[1] - top[1]) * t,
                    top[2] + (bot[2] - top[2]) * t,
                ]
            })
        };
        // KPI 表头图标胶囊底色（#e7f0f6 → #f4f7fa 纵向渐变）
        let kpi_pill = if dark {
            tex(ctx, "rg_kpi_pill", 8, 16, move |_, y| {
                let mut c = crgb(col.elevated);
                over(&mut c, crgb(sky500()), 0.10 - 0.05 * y);
                c
            })
        } else {
            tex(ctx, "rg_kpi_pill", 8, 16, move |_, y| {
                let t0 = [231.0, 240.0, 246.0];
                let t1 = [244.0, 247.0, 250.0];
                [
                    t0[0] + (t1[0] - t0[0]) * y,
                    t0[1] + (t1[1] - t0[1]) * y,
                    t0[2] + (t1[2] - t0[2]) * y,
                ]
            })
        };
        // 右卡百分比胶囊底色（琥珀淡染：#eedcc2 顶缘 → #f9eedb 主体）
        let pct_pill = if dark {
            tex(ctx, "rg_pct_pill", 8, 16, move |_, y| {
                let mut c = crgb(col.elevated);
                over(&mut c, crgb(Tone::Amber.c500()), 0.22 - 0.04 * y);
                c
            })
        } else {
            tex(ctx, "rg_pct_pill", 8, 16, move |_, y| {
                let edge = [233.0, 213.0, 185.0];
                let body = [249.0, 238.0, 219.0];
                // 顶部约 28% 为较深的暖色边带，随后快速过渡到浅色主体（目标 y715..721 深、y722 起浅）
                let t = ((y - 0.26) / 0.08).clamp(0.0, 1.0);
                [
                    edge[0] + (body[0] - edge[0]) * t,
                    edge[1] + (body[1] - edge[1]) * t,
                    edge[2] + (body[2] - edge[2]) * t,
                ]
            })
        };
        // 画布环境光：左上角天蓝灰晕染 + 顶部栏下方柔和投影
        let base = crgb(col.canvas);
        let tint = crgb(Color32::from_rgb(219, 228, 237));
        let shadow_c = [15.0, 23.0, 42.0];
        let canvas = tex(ctx, "rg_canvas", 192, 96, move |x, y| {
            let mut c = base;
            if dark {
                let dx = x / 0.55;
                let dy = y / 0.30;
                let d = (dx * dx + dy * dy).sqrt();
                if d < 1.0 {
                    over(&mut c, crgb(col.accent), 0.08 * (1.0 - d));
                }
                let sa = 0.35 * (1.0 - (y / 0.012)).max(0.0);
                over(&mut c, [0.0, 0.0, 0.0], sa);
            } else {
                let dx = x / 0.44;
                let dy = y / 0.22;
                let d = (dx * dx + dy * dy).sqrt();
                if d < 1.0 {
                    let k = (1.0 - d).powf(1.25);
                    c[0] += (tint[0] - c[0]) * k;
                    c[1] += (tint[1] - c[1]) * k;
                    c[2] += (tint[2] - c[2]) * k;
                }
                let sa = 0.11 * (1.0 - (y / 0.012)).max(0.0);
                over(&mut c, shadow_c, sa);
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

// ---------- 线性图标 ----------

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

struct Ico<'a> {
    p: &'a Painter,
    r: Rect,
    s: Stroke,
}

impl Ico<'_> {
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(self.r.min.x + x * self.r.width(), self.r.min.y + y * self.r.height())
    }
    fn ln(&self, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.p.line_segment([self.pt(x0, y0), self.pt(x1, y1)], self.s);
    }
    fn poly(&self, pts: &[(f32, f32)], close: bool) {
        let mut v: Vec<Pos2> = pts.iter().map(|(x, y)| self.pt(*x, *y)).collect();
        if close {
            v.push(self.pt(pts[0].0, pts[0].1));
        }
        self.p.add(Shape::line(v, self.s));
    }
    fn rect(&self, x0: f32, y0: f32, x1: f32, y1: f32, rad: u8) {
        let r = Rect::from_min_max(self.pt(x0, y0), self.pt(x1, y1));
        self.p.rect_stroke(r, CornerRadius::same(rad), self.s, StrokeKind::Middle);
    }
    fn circle(&self, cx: f32, cy: f32, r: f32) {
        self.p.circle_stroke(self.pt(cx, cy), r * self.r.width(), self.s);
    }
    fn dot(&self, cx: f32, cy: f32, r: f32) {
        self.p.circle_filled(self.pt(cx, cy), r * self.r.width(), self.s.color);
    }
    fn arc(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) {
        let steps = (((a1 - a0).abs() / 9.0).ceil() as usize).max(4);
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let ang = (a0 + (a1 - a0) * t).to_radians();
            pts.push(self.pt(cx + r * ang.cos(), cy + r * ang.sin()));
        }
        self.p.add(Shape::line(pts, self.s));
    }
}

/// 在 `rect`（正方形，通常 16pt 或 14pt）内绘制线性图标。
pub fn icon(p: &Painter, rect: Rect, kind: Icon, color: Color32, sw: f32) {
    let side = rect.width().min(rect.height());
    let r = Rect::from_center_size(rect.center(), Vec2::splat(side));
    let i = Ico {
        p,
        r,
        s: Stroke::new(sw, color),
    };
    match kind {
        Icon::Activity => {
            i.poly(&[(0.04, 0.54), (0.28, 0.54), (0.40, 0.18), (0.60, 0.84), (0.73, 0.46), (0.96, 0.46)], false);
        }
        Icon::Dashboard => {
            // 布局网格：外圆角框 + 偏左通高竖线 + 偏上通宽横线（上排左格窄、下排左列窄）
            i.rect(0.09, 0.11, 0.91, 0.89, 2);
            i.ln(0.36, 0.11, 0.36, 0.89);
            i.ln(0.09, 0.34, 0.91, 0.34);
        }
        Icon::Server => {
            i.rect(0.10, 0.12, 0.90, 0.46, 2);
            i.rect(0.10, 0.54, 0.90, 0.88, 2);
            i.dot(0.24, 0.29, 0.035);
            i.dot(0.24, 0.71, 0.035);
        }
        Icon::Users => {
            i.circle(0.40, 0.34, 0.15);
            i.arc(0.40, 0.86, 0.30, 195.0, 345.0);
            i.circle(0.74, 0.40, 0.11);
            i.arc(0.78, 0.86, 0.24, 250.0, 330.0);
        }
        Icon::Key => {
            i.circle(0.33, 0.36, 0.18);
            i.ln(0.46, 0.49, 0.88, 0.88);
            i.ln(0.72, 0.74, 0.86, 0.60);
            i.ln(0.84, 0.84, 0.94, 0.72);
        }
        Icon::Plug => {
            i.ln(0.35, 0.06, 0.35, 0.34);
            i.ln(0.65, 0.06, 0.65, 0.34);
            i.poly(&[(0.20, 0.34), (0.80, 0.34), (0.78, 0.62), (0.50, 0.74), (0.22, 0.62)], true);
            i.ln(0.50, 0.74, 0.50, 0.96);
        }
        Icon::Cpu => {
            i.rect(0.24, 0.24, 0.76, 0.76, 2);
            i.rect(0.40, 0.40, 0.60, 0.60, 1);
            for t in [0.34f32, 0.50, 0.66] {
                i.ln(t, 0.06, t, 0.24);
                i.ln(t, 0.76, t, 0.94);
                i.ln(0.06, t, 0.24, t);
                i.ln(0.76, t, 0.94, t);
            }
        }
        Icon::ListOrdered => {
            for (y, w) in [(0.24f32, 0.72f32), (0.50, 0.60), (0.76, 0.76)] {
                i.dot(0.14, y, 0.04);
                i.ln(0.30, y, w, y);
            }
        }
        Icon::History => {
            i.arc(0.50, 0.52, 0.38, -60.0, 250.0);
            i.poly(&[(0.50, 0.14), (0.36, 0.16), (0.46, 0.30)], false);
            i.ln(0.50, 0.52, 0.50, 0.34);
            i.ln(0.50, 0.52, 0.64, 0.58);
        }
        Icon::CalendarCheck => {
            i.rect(0.10, 0.20, 0.90, 0.90, 2);
            i.ln(0.10, 0.42, 0.90, 0.42);
            i.ln(0.34, 0.06, 0.34, 0.26);
            i.ln(0.66, 0.06, 0.66, 0.26);
            i.poly(&[(0.32, 0.66), (0.45, 0.78), (0.70, 0.54)], false);
        }
        Icon::Globe => {
            i.circle(0.5, 0.5, 0.40);
            i.ln(0.10, 0.50, 0.90, 0.50);
            i.arc(0.5, 0.5, 0.40, -90.0, 90.0);
            let mut pts = vec![];
            for k in 0..=12 {
                let t = k as f32 / 12.0;
                pts.push((0.5 + 0.19 * (t * 360.0).to_radians().sin(), 0.5 + 0.40 * (t - 0.5) * 2.0));
            }
            i.poly(&pts, false);
        }
        Icon::Layers => {
            i.poly(&[(0.50, 0.08), (0.92, 0.30), (0.50, 0.52), (0.08, 0.30)], true);
            i.poly(&[(0.08, 0.50), (0.50, 0.72), (0.92, 0.50)], false);
            i.poly(&[(0.08, 0.68), (0.50, 0.90), (0.92, 0.68)], false);
        }
        Icon::Blocks => {
            i.rect(0.12, 0.12, 0.46, 0.46, 2);
            i.rect(0.56, 0.10, 0.88, 0.38, 2);
            i.rect(0.56, 0.54, 0.90, 0.88, 2);
            i.rect(0.12, 0.58, 0.44, 0.88, 2);
        }
        Icon::Sliders => {
            for (y, k) in [(0.24f32, 0.36f32), (0.50, 0.66), (0.76, 0.46)] {
                i.ln(0.08, y, 0.92, y);
                i.dot(k, y, 0.09);
                i.p.circle_stroke(i.pt(k, y), 0.08 * i.r.width(), Stroke::new(i.s.width, i.s.color));
            }
        }
        Icon::Palette => {
            i.arc(0.5, 0.5, 0.40, 20.0, 330.0);
            i.poly(&[(0.5, 0.9), (0.42, 0.82), (0.52, 0.74)], false);
            i.dot(0.34, 0.42, 0.05);
            i.dot(0.52, 0.30, 0.05);
            i.dot(0.70, 0.44, 0.05);
        }
        Icon::FolderOpen => {
            i.poly(&[(0.10, 0.82), (0.10, 0.24), (0.40, 0.24), (0.50, 0.36), (0.86, 0.36), (0.86, 0.46)], false);
            i.poly(&[(0.10, 0.82), (0.24, 0.50), (0.94, 0.50), (0.80, 0.82)], true);
        }
        Icon::Copy => {
            i.rect(0.12, 0.12, 0.62, 0.62, 2);
            i.rect(0.38, 0.38, 0.88, 0.88, 2);
        }
        Icon::Search => {
            i.circle(0.42, 0.42, 0.27);
            i.ln(0.62, 0.62, 0.90, 0.90);
        }
        Icon::Command => {
            i.rect(0.30, 0.30, 0.70, 0.70, 2);
            for (cx, cy) in [(0.26f32, 0.26f32), (0.74, 0.26), (0.26, 0.74), (0.74, 0.74)] {
                i.circle(cx, cy, 0.14);
            }
            i.ln(0.40, 0.26, 0.12, 0.26);
            i.ln(0.26, 0.40, 0.26, 0.12);
            i.ln(0.60, 0.26, 0.88, 0.26);
            i.ln(0.74, 0.40, 0.74, 0.12);
            i.ln(0.40, 0.74, 0.12, 0.74);
            i.ln(0.26, 0.60, 0.26, 0.88);
            i.ln(0.60, 0.74, 0.88, 0.74);
            i.ln(0.74, 0.60, 0.74, 0.88);
        }
        Icon::Refresh => {
            i.arc(0.5, 0.5, 0.36, 40.0, 320.0);
            i.poly(&[(0.76, 0.24), (0.80, 0.42), (0.62, 0.38)], false);
            i.arc(0.5, 0.5, 0.36, 220.0, 140.0);
            i.poly(&[(0.24, 0.76), (0.20, 0.58), (0.38, 0.62)], false);
        }
        Icon::Pip => {
            i.rect(0.08, 0.16, 0.92, 0.84, 2);
            i.rect(0.54, 0.54, 0.84, 0.76, 1);
        }
        Icon::Minus => i.ln(0.2, 0.5, 0.8, 0.5),
        Icon::Square => i.rect(0.22, 0.22, 0.78, 0.78, 1),
        Icon::Restore => {
            // 叠放的两个圆角方框（最大化后还原）
            i.rect(0.30, 0.16, 0.86, 0.72, 1);
            i.poly(&[(0.24, 0.30), (0.14, 0.30), (0.14, 0.86), (0.70, 0.86), (0.70, 0.76)], false);
        }
        Icon::X => {
            i.ln(0.2, 0.2, 0.8, 0.8);
            i.ln(0.8, 0.2, 0.2, 0.8);
        }
        Icon::Lock => {
            i.rect(0.20, 0.46, 0.80, 0.88, 2);
            i.arc(0.5, 0.46, 0.22, 180.0, 360.0);
        }
        Icon::Sparkles => {
            i.poly(&[(0.42, 0.10), (0.48, 0.32), (0.70, 0.38), (0.48, 0.44), (0.42, 0.66), (0.36, 0.44), (0.14, 0.38), (0.36, 0.32)], true);
            i.dot(0.78, 0.72, 0.06);
            i.ln(0.78, 0.56, 0.78, 0.88);
            i.ln(0.62, 0.72, 0.94, 0.72);
        }
        Icon::Zap => {
            i.poly(&[(0.58, 0.05), (0.20, 0.56), (0.46, 0.56), (0.40, 0.95), (0.82, 0.42), (0.55, 0.42)], true);
        }
        Icon::Gauge => {
            i.arc(0.5, 0.62, 0.38, 180.0, 360.0);
            i.ln(0.50, 0.62, 0.68, 0.34);
            i.dot(0.50, 0.62, 0.06);
        }
        Icon::Target => {
            i.circle(0.5, 0.5, 0.38);
            i.circle(0.5, 0.5, 0.18);
            i.dot(0.5, 0.5, 0.05);
        }
        Icon::Grid => {
            i.rect(0.10, 0.10, 0.44, 0.44, 2);
            i.rect(0.56, 0.10, 0.90, 0.44, 2);
            i.rect(0.10, 0.56, 0.44, 0.90, 2);
            i.rect(0.56, 0.56, 0.90, 0.90, 2);
        }
        Icon::Rows => {
            // 三行堆叠（无圆点）：外框 + 两条通宽横线（右卡/图标胶囊首项）
            i.rect(0.10, 0.11, 0.90, 0.89, 2);
            i.ln(0.10, 0.37, 0.90, 0.37);
            i.ln(0.10, 0.61, 0.90, 0.61);
        }
        Icon::BarChart => {
            // L 形坐标轴 + 三根竖柱（短 / 高 / 中）
            i.ln(0.15, 0.10, 0.15, 0.87);
            i.ln(0.15, 0.87, 0.92, 0.87);
            i.ln(0.375, 0.55, 0.375, 0.87);
            i.ln(0.58, 0.22, 0.58, 0.87);
            i.ln(0.81, 0.34, 0.81, 0.87);
        }
        Icon::PieChart => {
            // 圆环在右上留缺口 + 右上 1/4 扇形切片（圆心 (0.50,0.50)，半径 0.40）
            i.arc(0.50, 0.50, 0.40, 15.0, 255.0);
            i.ln(0.50, 0.50, 0.50, 0.10);
            i.ln(0.50, 0.50, 0.90, 0.50);
            i.arc(0.50, 0.50, 0.40, -90.0, 0.0);
        }
        Icon::LineChart => {
            // L 形坐标轴 + 上部锯齿折线
            i.ln(0.14, 0.10, 0.14, 0.87);
            i.ln(0.14, 0.87, 0.90, 0.87);
            i.poly(&[(0.24, 0.58), (0.37, 0.42), (0.50, 0.55), (0.63, 0.40), (0.80, 0.56)], false);
        }
    }
}

/// 圆角矩形小工具（填充 + 可选描边）。
pub fn boxed(p: &Painter, rect: Rect, cr: u8, fill: Color32, stroke: Stroke) {
    p.rect(rect, CornerRadius::same(cr), fill, stroke, StrokeKind::Inside);
}

