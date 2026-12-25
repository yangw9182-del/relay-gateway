//! §4.439：总览积木用到的轻量自绘图表（条形 / 柱状 / 环形 / 折线），零外部依赖。
//! v0.2.492：图表原语重做 —— 细线、实线网格、渐变面积、数值刻度与克制的语义色；
//! 去掉点击式光晕弧、投影、端点圆点、顶部高光与胶囊粗轨道，空闲不重绘（悬停十字线仅随指针重绘）。

use super::*;

/// 统一色板（与核心指标五联卡一致）。
pub(super) fn hue(i: usize) -> Color32 {
    match i % 5 {
        0 => Tone::Blue.c500(),
        1 => Tone::Green.c500(),
        2 => Tone::Violet.c500(),
        3 => Tone::Amber.c500(),
        _ => Tone::Rose.c500(),
    }
}

/// 图表行：标签、数值、右侧展示文本、颜色。
pub(super) struct Row {
    pub label: String,
    pub value: f64,
    pub text: String,
    pub color: Color32,
}

impl Row {
    pub(super) fn new(label: impl Into<String>, value: f64, text: impl Into<String>, color: Color32) -> Self {
        Row { label: label.into(), value, text: text.into(), color }
    }
}

fn grid_c(col: &Colors) -> Color32 {
    pt::a(col.ink, if col.dark { 0.085 } else { 0.07 })
}

fn axis_c(col: &Colors) -> Color32 {
    pt::a(col.ink, if col.dark { 0.20 } else { 0.17 })
}

fn track_c(col: &Colors) -> Color32 {
    pt::mix(col.surface, col.ink, if col.dark { 0.085 } else { 0.06 })
}

/// 横向条形图：标签 | 细轨道 + 平涂填充 | 右对齐数值（数据可视化风格，无光晕 / 端点圆点）。
pub(super) fn hbar(p: &Painter, rect: Rect, rows: &[Row], col: &Colors, row_h: f32) -> usize {
    if rows.is_empty() || rect.height() < 12.0 || rect.width() < 80.0 {
        return 0;
    }
    let maxv = rows.iter().map(|r| r.value).fold(0.0f64, f64::max).max(1e-9);
    let mut tw_max = 0.0f32;
    let f_lab = pt::ui_font(11.5);
    let f_val = pt::mono_font(10.5);
    for r in rows {
        tw_max = tw_max.max(pt::tw(p, &r.label, &f_lab));
    }
    let lw = tw_max.clamp(36.0, (rect.width() * 0.42).max(36.0));
    let vw = 64.0f32.min(rect.width() * 0.22);
    let track_x0 = rect.min.x + lw + 10.0;
    let track_x1 = (rect.max.x - vw - 8.0).max(track_x0 + 12.0);
    let mut n = 0usize;
    for (i, r) in rows.iter().enumerate() {
        let cy = rect.min.y + row_h * (i as f32 + 0.5);
        if cy > rect.max.y - row_h * 0.3 {
            break;
        }
        let lp = p.with_clip_rect(Rect::from_min_max(rect.min, Pos2::new(track_x0 - 4.0, rect.max.y)));
        lp.text(Pos2::new(rect.min.x, cy), Align2::LEFT_CENTER, &r.label, f_lab.clone(), col.ink);
        let track = Rect::from_min_max(Pos2::new(track_x0, cy - 2.5), Pos2::new(track_x1, cy + 2.5));
        p.rect_filled(track, CornerRadius::same(3), track_c(col));
        let frac = (r.value / maxv).clamp(0.0, 1.0) as f32;
        let w = (frac * track.width()).max(if r.value > 0.0 { 4.0 } else { 0.0 }).min(track.width());
        if w > 0.0 {
            let fr = Rect::from_min_size(track.min, Vec2::new(w, 5.0));
            let c_start = pt::mix(r.color, col.surface, if col.dark { 0.25 } else { 0.18 });
            let c_end = pt::mix(r.color, Color32::WHITE, if col.dark { 0.22 } else { 0.05 });
            pt::glow(p, fr, 3, r.color, if col.dark { 0.34 } else { 0.20 }, 6);
            pt::grad_rect_h(p, fr, c_start, c_end);
            p.circle_filled(Pos2::new(fr.max.x - 1.5, cy), 2.6, pt::a(c_end, 0.95));
            p.circle_filled(Pos2::new(fr.max.x - 1.5, cy), 1.1, pt::a(Color32::WHITE, 0.72));
        }
        p.text(Pos2::new(rect.max.x, cy), Align2::RIGHT_CENTER, &r.text, f_val.clone(), col.muted);
        n += 1;
    }
    n
}

/// 纵向柱状图：实线网格 + Y 轴刻度，平涂窄柱（顶部 2px 圆角），标签在柱子下方。
pub(super) fn vbar(p: &Painter, rect: Rect, rows: &[Row], col: &Colors) -> usize {
    if rows.is_empty() || rect.height() < 40.0 || rect.width() < 60.0 {
        return 0;
    }
    let lab_h = 18.0f32;
    let maxv = rows.iter().map(|r| r.value).fold(0.0f64, f64::max).max(1e-9);
    let n = rows.len();
    let gutter = if rect.width() >= 150.0 { 28.0 } else { 0.0 };
    let base_y = rect.max.y - lab_h;
    let top_y = rect.min.y + 6.0;
    let plot = Rect::from_min_max(Pos2::new(rect.min.x + gutter, top_y), Pos2::new(rect.max.x, base_y));
    let f_ax = pt::mono_font(9.0);
    for k in 0..=3 {
        let gy = base_y - plot.height() * k as f32 / 3.0;
        p.hline(plot.x_range(), gy, Stroke::new(1.0, if k == 0 { axis_c(col) } else { grid_c(col) }));
        if gutter > 0.0 {
            p.text(
                Pos2::new(plot.min.x - 5.0, gy),
                Align2::RIGHT_CENTER,
                crate::paint::fmt_compact(maxv * k as f64 / 3.0),
                f_ax.clone(),
                pt::a(col.muted, 0.85),
            );
        }
    }
    let slot = plot.width() / n as f32;
    let bw = (slot * 0.52).clamp(2.5, 18.0);
    let f_val = pt::mono_font(9.0);
    let every = ((30.0 / slot.max(1.0)).ceil() as usize).max(1);
    for (i, r) in rows.iter().enumerate() {
        let cx = plot.min.x + slot * (i as f32 + 0.5);
        let frac = (r.value / maxv).clamp(0.0, 1.0) as f32;
        let h = ((base_y - top_y) * frac).max(if r.value > 0.0 { 1.5 } else { 0.0 });
        if h > 0.0 {
            let br = Rect::from_min_max(Pos2::new(cx - bw / 2.0, base_y - h), Pos2::new(cx + bw / 2.0, base_y));
            let cr = CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 };
            let c_top = pt::mix(r.color, Color32::WHITE, if col.dark { 0.18 } else { 0.06 });
            let c_bot = pt::a(r.color, if col.dark { 0.42 } else { 0.58 });
            pt::glow(p, br, 2, r.color, if col.dark { 0.28 } else { 0.16 }, 7);
            pt::grad_rect_v(p, br, c_top, c_bot);
            p.rect_filled(Rect::from_min_size(br.min, Vec2::new(bw, 2.0f32.min(h))), cr, c_top);
            if !r.text.is_empty() && slot >= 22.0 {
                p.text(Pos2::new(cx, base_y - h - 7.0), Align2::CENTER_CENTER, &r.text, f_val.clone(), col.muted);
            }
        }
        if i % every == 0 {
            let lab = trunc(&r.label, (slot * every as f32 / 9.5).max(2.0) as usize);
            let lr = Rect::from_min_max(
                Pos2::new(plot.min.x + slot * i as f32, base_y + 1.0),
                Pos2::new(plot.min.x + slot * (i + every) as f32, rect.max.y),
            );
            let lp = p.with_clip_rect(lr);
            lp.text(Pos2::new(cx, base_y + 10.0), Align2::CENTER_CENTER, &lab, pt::ui_font(10.0), col.muted);
        }
    }
    n
}

/// 环形图：细环 + 平涂分段 + 细小间隙，中心两行文字；无光晕、无圆帽、无内圈染色。
pub(super) fn donut(p: &Painter, center: Pos2, radius: f32, sw: f32, segs: &[(f64, Color32)], center_main: &str, center_sub: &str, col: &Colors) {
    let dark = col.dark;
    let track_c = if dark { Color32::from_rgba_unmultiplied(255, 255, 255, 26) } else { Color32::from_rgba_unmultiplied(140, 150, 165, 46) };
    p.circle_stroke(center, radius, Stroke::new(sw, track_c));
    let total: f64 = segs.iter().map(|s| s.0.max(0.0)).sum();
    if total > 0.0 {
        let mut start = -90.0f32;
        let gap = if segs.iter().filter(|s| s.0 > 0.0).count() > 1 { 1.4f32 } else { 0.0f32 };
        for (v, c) in segs {
            let frac = (v.max(0.0) / total) as f32;
            if frac <= 0.0005 {
                continue;
            }
            let deg = frac * 360.0;
            let from = start + gap * 0.5;
            let to = start + deg - gap * 0.5;
            if to > from {
                let steps = (((to - from) / 2.5).ceil() as usize).max(2);
                let mut pts = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let ang = (from + (to - from) * i as f32 / steps as f32).to_radians();
                    pts.push(Pos2::new(center.x + radius * ang.cos(), center.y + radius * ang.sin()));
                }
                // Soft ambient glow ring behind the active arc
                p.add(egui::Shape::line(pts.clone(), Stroke::new(sw + 4.0, pt::a(*c, if dark { 0.22 } else { 0.14 }))));
                p.add(egui::Shape::line(pts, Stroke::new(sw, *c)));
            }
            start += deg;
        }
    }
    if !center_main.is_empty() {
        p.text(Pos2::new(center.x, center.y - 4.0), Align2::CENTER_CENTER, center_main, pt::bold_font(17.5), col.ink);
    }
    if !center_sub.is_empty() {
        p.text(Pos2::new(center.x, center.y + 13.0), Align2::CENTER_CENTER, center_sub, pt::ui_font(10.0), col.muted);
    }
}

/// Catmull-Rom 样条采样（每段 8 个细分点），纵向钳制在绘图区内。
fn smooth_line(pts: &[Pos2], ymin: f32, ymax: f32) -> Vec<Pos2> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let mut out: Vec<Pos2> = Vec::with_capacity((n - 1) * 8 + 1);
    for i in 0..n - 1 {
        let p0 = pts[i.saturating_sub(1)];
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = pts[(i + 2).min(n - 1)];
        for s in 0..8 {
            let t = s as f32 / 8.0;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * (2.0 * p1.x + (-p0.x + p2.x) * t + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2 + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3);
            let y = 0.5
                * (2.0 * p1.y + (-p0.y + p2.y) * t + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2 + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
            out.push(Pos2::new(x, y.clamp(ymin, ymax)));
        }
    }
    out.push(pts[n - 1]);
    out
}

/// 面积渐变填充：曲线顶点为语义色（低透明），底部顶点透明，网格顶点插值。
fn area_gradient(p: &Painter, curve: &[Pos2], base_y: f32, top_color: Color32) {
    if curve.len() < 2 {
        return;
    }
    let mut mesh = egui::epaint::Mesh::default();
    let bottom = pt::a(top_color, 0.0);
    let mut prev = curve[0];
    for &cur in &curve[1..] {
        let i0 = mesh.vertices.len() as u32;
        mesh.colored_vertex(prev, top_color);
        mesh.colored_vertex(Pos2::new(prev.x, base_y), bottom);
        mesh.colored_vertex(cur, top_color);
        mesh.colored_vertex(Pos2::new(cur.x, base_y), bottom);
        mesh.add_triangle(i0, i0 + 1, i0 + 2);
        mesh.add_triangle(i0 + 1, i0 + 3, i0 + 2);
        prev = cur;
    }
    p.add(egui::Shape::mesh(mesh));
}

/// 折线绘图区 + 实线网格 + Y 轴刻度；返回 plot 矩形（左侧为刻度留 30px 槽）。
fn line_frame(p: &Painter, rect: Rect, maxv: f64, col: &Colors, grid: bool) -> Rect {
    let gutter = if rect.width() >= 150.0 { 32.0 } else { 0.0 };
    let plot = Rect::from_min_max(Pos2::new(rect.min.x + gutter, rect.min.y + 8.0), Pos2::new(rect.max.x, rect.max.y));
    let f_ax = pt::mono_font(9.0);
    for k in 0..=3 {
        let gy = plot.max.y - plot.height() * k as f32 / 3.0;
        if k == 0 {
            p.hline(plot.x_range(), gy, Stroke::new(1.0, axis_c(col)));
        } else if grid {
            p.hline(plot.x_range(), gy, Stroke::new(1.0, grid_c(col)));
        }
        if gutter > 0.0 && (grid || k == 0) {
            p.text(
                Pos2::new(plot.min.x - 6.0, gy),
                Align2::RIGHT_CENTER,
                crate::paint::fmt_compact(maxv * k as f64 / 3.0),
                f_ax.clone(),
                pt::a(col.muted, 0.85),
            );
        }
    }
    plot
}

/// 折线图：`pts` 为数值序列，可带面积渐变填充；网格为实线细线 + 左侧 Y 轴刻度，悬停显示竖线与数值。
pub(super) fn line_chart(p: &Painter, rect: Rect, pts: &[f64], color: Color32, fill: Option<Color32>, col: &Colors, grid: bool) {
    if pts.len() < 2 || rect.height() < 16.0 || rect.width() < 24.0 {
        return;
    }
    let dark = col.dark;
    let maxv = pts.iter().cloned().fold(0.0f64, f64::max).max(1e-9);
    let plot = line_frame(p, rect, maxv, col, grid);
    let n = pts.len();
    let x_of = |i: usize| -> f32 { plot.min.x + (i as f32 / (n - 1) as f32) * plot.width() };
    let y_of = |v: f64| -> f32 { plot.max.y - (v / maxv).clamp(0.0, 1.0) as f32 * plot.height() };
    let raw: Vec<Pos2> = pts.iter().enumerate().map(|(i, v)| Pos2::new(x_of(i), y_of(*v))).collect();
    let curve = smooth_line(&raw, plot.min.y, plot.max.y);
    let top_a = if dark { 0.34 } else { 0.22 };
    let has_fill = fill.is_some();
    if has_fill {
        area_gradient(p, &curve, plot.max.y, pt::a(color, top_a));
    }
    // Dual-pass luminous stroke: soft ambient bloom beneath crisp core curve
    p.add(egui::Shape::line(curve.clone(), Stroke::new(5.5, pt::a(color, if dark { 0.22 } else { 0.14 }))));
    p.add(egui::Shape::line(curve, Stroke::new(2.0, pt::mix(color, Color32::WHITE, if dark { 0.14 } else { 0.0 }))));
    if n <= 12 {
        for pt in &raw {
            p.circle_filled(*pt, 2.0, color);
        }
    }
    if let Some(last) = raw.last() {
        p.circle_filled(*last, 8.0, pt::a(color, if dark { 0.20 } else { 0.14 }));
        p.circle_filled(*last, 5.0, pt::a(color, if dark { 0.38 } else { 0.28 }));
        p.circle_filled(*last, 3.2, color);
        p.circle_filled(*last, 1.3, Color32::WHITE);
    }
    // 悬停：竖线 + 数值标签
    if let Some(hp) = p.ctx().pointer_hover_pos() {
        if plot.contains(hp) {
            let i = (((hp.x - plot.min.x) / plot.width().max(1.0)) * (n - 1) as f32).round() as usize;
            let i = i.min(n - 1);
            let hx = raw[i].x;
            p.vline(hx, plot.y_range(), Stroke::new(1.0, pt::a(col.ink, if dark { 0.30 } else { 0.22 })));
            if n > 12 {
                p.circle_filled(raw[i], 3.4, color);
                p.circle_filled(raw[i], 1.5, col.surface);
            }
            let txt = crate::paint::fmt_compact(pts[i]);
            let f = pt::mono_font(9.5);
            let tw = pt::tw(p, &txt, &f) + 12.0;
            let bx = (hx - tw * 0.5).clamp(plot.min.x, plot.max.x - tw);
            let br = Rect::from_min_size(Pos2::new(bx, plot.min.y - 2.0), Vec2::new(tw, 19.0));
            pt::shadow(p, br, 6, [0, 3], 10, pt::a(Color32::from_rgb(2, 6, 23), if dark { 0.52 } else { 0.18 }));
            p.rect_filled(br, CornerRadius::same(6), col.elevated);
            p.rect_stroke(br, CornerRadius::same(6), Stroke::new(1.0, pt::mix(col.border, color, 0.45)), StrokeKind::Inside);
            pt::top_hl(p, br, 6, dark, 0.85);
            p.text(br.center(), Align2::CENTER_CENTER, &txt, f, col.ink);
        }
    }
}

/// 多折线（成功 / 失败两条）：实线网格 + 成功面积渐变 + 失败细线，悬停显示双读数。
pub(super) fn line_chart2(p: &Painter, rect: Rect, ok: &[f64], fail: &[f64], col: &Colors) {
    if ok.len() < 2 || rect.height() < 16.0 || rect.width() < 24.0 {
        return;
    }
    let dark = col.dark;
    let maxv = ok.iter().chain(fail.iter()).cloned().fold(0.0f64, f64::max).max(1e-9);
    let n = ok.len().min(fail.len());
    let plot = line_frame(p, rect, maxv, col, true);
    let x_of = |i: usize| -> f32 { plot.min.x + (i as f32 / (n - 1) as f32) * plot.width() };
    let y_of = |v: f64| -> f32 { plot.max.y - (v / maxv).clamp(0.0, 1.0) as f32 * plot.height() };
    let okc = Tone::Green.c500();
    let flc = Tone::Rose.c500();
    let okr: Vec<Pos2> = (0..n).map(|i| Pos2::new(x_of(i), y_of(ok[i]))).collect();
    let flr: Vec<Pos2> = (0..n).map(|i| Pos2::new(x_of(i), y_of(fail[i]))).collect();
    let okc_curve = smooth_line(&okr, plot.min.y, plot.max.y);
    let flc_curve = smooth_line(&flr, plot.min.y, plot.max.y);
    area_gradient(p, &okc_curve, plot.max.y, pt::a(okc, if dark { 0.34 } else { 0.22 }));
    area_gradient(p, &flc_curve, plot.max.y, pt::a(flc, if dark { 0.14 } else { 0.09 }));
    p.add(egui::Shape::line(flc_curve.clone(), Stroke::new(4.0, pt::a(flc, if dark { 0.18 } else { 0.11 }))));
    p.add(egui::Shape::line(flc_curve, Stroke::new(1.6, pt::a(flc, 0.88))));
    p.add(egui::Shape::line(okc_curve.clone(), Stroke::new(5.5, pt::a(okc, if dark { 0.22 } else { 0.14 }))));
    p.add(egui::Shape::line(okc_curve, Stroke::new(2.0, pt::mix(okc, Color32::WHITE, if dark { 0.12 } else { 0.0 }))));
    if n <= 12 {
        for pt in &okr {
            p.circle_filled(*pt, 2.0, okc);
        }
        for (i, pt) in flr.iter().enumerate() {
            if fail[i] > 0.0 {
                p.circle_filled(*pt, 2.0, flc);
            }
        }
    }
    if let Some(last) = okr.last() {
        p.circle_filled(*last, 8.0, pt::a(okc, if dark { 0.20 } else { 0.14 }));
        p.circle_filled(*last, 5.0, pt::a(okc, if dark { 0.38 } else { 0.28 }));
        p.circle_filled(*last, 3.2, okc);
        p.circle_filled(*last, 1.3, Color32::WHITE);
    }
    // 悬停：竖线 + 成功 / 失败双读数浮层
    if let Some(hp) = p.ctx().pointer_hover_pos() {
        if plot.contains(hp) {
            let i = ((((hp.x - plot.min.x) / plot.width().max(1.0)) * (n - 1) as f32).round() as usize).min(n - 1);
            let hx = okr[i].x;
            p.vline(hx, plot.y_range(), Stroke::new(1.0, pt::a(col.ink, if dark { 0.30 } else { 0.22 })));
            for (pt, c) in [(okr[i], okc), (flr[i], flc)] {
                p.circle_filled(pt, 3.4, col.surface);
                p.circle_filled(pt, 2.3, c);
            }
            let t1 = format!("成功 {}", crate::paint::fmt_int(ok[i].round() as i64));
            let t2 = format!("失败 {}", crate::paint::fmt_int(fail[i].round() as i64));
            let f = pt::mono_font(9.5);
            let w = pt::tw(p, &t1, &f).max(pt::tw(p, &t2, &f)) + 12.0;
            let bx = (hx - w * 0.5).clamp(plot.min.x, plot.max.x - w);
            let by = (okr[i].y - 40.0).max(plot.min.y - 2.0);
            let br = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(w, 34.0));
            pt::shadow(p, br, 7, [0, 4], 12, pt::a(Color32::from_rgb(2, 6, 23), if dark { 0.56 } else { 0.20 }));
            p.rect_filled(br, CornerRadius::same(7), col.elevated);
            p.rect_stroke(br, CornerRadius::same(7), Stroke::new(1.0, pt::mix(col.border, col.accent, 0.38)), StrokeKind::Inside);
            pt::top_hl(p, br, 7, dark, 0.85);
            p.text(Pos2::new(br.min.x + 6.0, br.min.y + 9.5), Align2::LEFT_CENTER, &t1, f.clone(), pt::mix(okc, col.ink, 0.15));
            p.text(Pos2::new(br.min.x + 6.0, br.min.y + 24.5), Align2::LEFT_CENTER, &t2, f.clone(), pt::mix(flc, col.ink, 0.15));
        }
    }
}

/// 极简空态：细实线底 + 居中扁平提示胶囊（无投影 / 无光晕）。
pub(super) fn empty_state(p: &Painter, rect: Rect, col: &Colors, label: &str) {
    let muted = col.muted;
    let dark = col.dark;
    if rect.height() > 70.0 && rect.width() > 80.0 {
        for k in 0..3 {
            let gy = rect.min.y + 14.0 + (rect.height() - 28.0) * k as f32 / 2.0;
            p.hline(Rect::from_min_max(Pos2::new(rect.min.x + 4.0, gy), Pos2::new(rect.max.x - 4.0, gy)).x_range(), gy, Stroke::new(1.0, grid_c(col)));
        }
    }
    let f = pt::ui_font(11.5);
    let cw = (pt::tw(p, label, &f) + 30.0).min(rect.width() - 8.0);
    let c = Rect::from_center_size(rect.center(), Vec2::new(cw, 28.0));
    pt::glow(p, c, 8, col.accent, if dark { 0.20 } else { 0.12 }, 10);
    pt::shadow(p, c, 8, [0, 2], 6, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.36 } else { 0.10 }));
    pt::boxed(
        p,
        c,
        8,
        pt::mix(col.surface, col.accent, if dark { 0.08 } else { 0.04 }),
        Stroke::new(1.0, pt::mix(pt::a(col.accent, if dark { 0.36 } else { 0.24 }), col.border, if dark { 0.35 } else { 0.45 })),
    );
    pt::top_hl(p, c, 8, dark, 0.9);
    let dc = Pos2::new(c.min.x + 12.0, c.center().y);
    p.circle_filled(dc, 4.8, pt::a(col.accent, if dark { 0.22 } else { 0.16 }));
    p.circle_filled(dc, 2.4, col.accent);
    p.circle_filled(Pos2::new(dc.x - 0.5, dc.y - 0.5), 0.7, pt::a(Color32::WHITE, 0.7));
    pt::tm(p, label, c.center().x + 4.0, c.center().y, 11.5, false, pt::mix(muted, col.ink, if dark { 0.18 } else { 0.12 }));
}

/// 富空态：细实线底 + 圆角图标底板 + 标题 + 说明（克制、无多层光晕圆盘）。
pub(super) fn empty_state_rich(p: &Painter, rect: Rect, col: &Colors, icon: crate::paint::Icon, title: &str, sub: &str) {
    let muted = col.muted;
    let dark = col.dark;
    if rect.height() > 70.0 && rect.width() > 80.0 {
        for k in 0..3 {
            let gy = rect.min.y + 14.0 + (rect.height() - 28.0) * k as f32 / 2.0;
            p.hline(Rect::from_min_max(Pos2::new(rect.min.x + 4.0, gy), Pos2::new(rect.max.x - 4.0, gy)).x_range(), gy, Stroke::new(1.0, grid_c(col)));
        }
    }
    let cx = rect.center().x;
    let sub_h = if sub.is_empty() { 0.0 } else { 20.0 };
    let tot_h = 42.0 + 12.0 + 18.0 + sub_h;
    let top = (rect.center().y - tot_h * 0.5).max(rect.min.y + 4.0);
    let tile = Rect::from_center_size(Pos2::new(cx, top + 21.0), Vec2::splat(44.0));
    pt::glow(p, tile, 12, col.accent, if dark { 0.30 } else { 0.18 }, 14);
    pt::shadow(p, tile, 12, [0, 3], 8, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.42 } else { 0.12 }));
    p.rect_filled(tile, CornerRadius::same(12), pt::a(col.accent, if dark { 0.16 } else { 0.10 }));
    p.rect_stroke(tile, CornerRadius::same(12), Stroke::new(1.0, pt::a(col.accent, if dark { 0.44 } else { 0.30 })), StrokeKind::Inside);
    pt::top_hl(p, tile, 12, dark, 0.9);
    pt::icon(p, Rect::from_center_size(tile.center(), Vec2::splat(20.0)), icon, col.accent, 1.6);
    pt::tm(p, title, cx, top + 42.0 + 12.0, 13.0, true, col.ink);
    if !sub.is_empty() {
        pt::tm(p, sub, cx, top + 42.0 + 12.0 + 18.0, 11.0, false, muted);
    }
}

/// 数值徽标（扁平小胶囊，无投影 / 无高光 / 无刻度条），返回宽度。
pub(super) fn badge(p: &Painter, x: f32, cy: f32, text: &str, fg: Color32, bg: Color32) -> f32 {
    let f = pt::bold_font(10.5);
    let w = pt::tw(p, text, &f) + 16.0;
    let r = Rect::from_min_size(Pos2::new(x, cy - 9.5), Vec2::new(w, 19.0));
    pt::glow(p, r, 7, fg, 0.16, 6);
    pt::shadow(p, r, 7, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), 0.14));
    p.rect_filled(r, CornerRadius::same(7), bg);
    p.rect_stroke(r, CornerRadius::same(7), Stroke::new(1.0, pt::a(fg, 0.32)), StrokeKind::Inside);
    pt::top_hl(p, r, 7, false, 0.40);
    p.text(r.center(), Align2::CENTER_CENTER, text, f, fg);
    w
}
