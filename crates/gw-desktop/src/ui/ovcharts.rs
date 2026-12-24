//! §4.439：总览积木用到的轻量自绘图表（条形 / 柱状 / 环形 / 折线），零外部依赖。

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

/// 横向条形图：标签 | 轨道 + 填充 | 右对齐数值。
pub(super) fn hbar(p: &Painter, rect: Rect, rows: &[Row], col: &Colors, row_h: f32) -> usize {
    if rows.is_empty() || rect.height() < 12.0 || rect.width() < 80.0 {
        return 0;
    }
    let dark = col.dark;
    let maxv = rows.iter().map(|r| r.value).fold(0.0f64, f64::max).max(1e-9);
    let mut tw_max = 0.0f32;
    let f_lab = pt::ui_font(11.5);
    let f_val = pt::mono_font(10.5);
    for r in rows {
        tw_max = tw_max.max(pt::tw(p, &r.label, &f_lab));
    }
    let lw = tw_max.clamp(36.0, (rect.width() * 0.42).max(36.0));
    let vw = 64.0f32.min(rect.width() * 0.22);
    let track_x0 = rect.min.x + lw + 9.0;
    let track_x1 = (rect.max.x - vw - 8.0).max(track_x0 + 12.0);
    let mut n = 0usize;
    for (i, r) in rows.iter().enumerate() {
        let cy = rect.min.y + row_h * (i as f32 + 0.5);
        if cy > rect.max.y - row_h * 0.3 {
            break;
        }
        let fg = col.ink;
        let lp = p.with_clip_rect(Rect::from_min_max(rect.min, Pos2::new(track_x0 - 4.0, rect.max.y)));
        lp.text(Pos2::new(rect.min.x, cy), Align2::LEFT_CENTER, &r.label, f_lab.clone(), fg);
        // v0.2.436：条形轨道改为圆角 5 + 细描边，填充加语义色光晕、顶部高光与端点圆点。
        let track = Rect::from_min_max(Pos2::new(track_x0, cy - 3.5), Pos2::new(track_x1, cy + 3.5));
        let tc = if dark { Color32::from_rgba_unmultiplied(255, 255, 255, 18) } else { Color32::from_rgb(234, 239, 244) };
        pt::boxed(p, track, 5, tc, Stroke::new(1.0, pt::a(col.border, if dark { 0.30 } else { 0.55 })));
        let frac = (r.value / maxv).clamp(0.0, 1.0) as f32;
        let w = (frac * track.width()).max(if r.value > 0.0 { 6.0 } else { 0.0 }).min(track.width());
        if w > 0.0 {
            let fr = Rect::from_min_size(track.min, Vec2::new(w, 7.0));
            pt::shadow(p, fr, 5, [0, 1], 4, pt::a(r.color, if dark { 0.32 } else { 0.22 }));
            p.rect_filled(fr, CornerRadius::same(5), r.color);
            if w > 8.0 {
                p.hline(egui::Rangef::new(fr.min.x + 3.0, fr.max.x - 3.0), fr.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 40 } else { 90 })));
            }
            p.circle_filled(Pos2::new(fr.max.x - 2.5, cy), 2.5, Color32::from_white_alpha(if dark { 200 } else { 150 }));
        }
        p.text(Pos2::new(rect.max.x, cy), Align2::RIGHT_CENTER, &r.text, f_val.clone(), col.muted);
        n += 1;
    }
    n
}

/// 纵向柱状图：底部基线，柱顶圆角，柱宽自适应；标签在柱子下方。
pub(super) fn vbar(p: &Painter, rect: Rect, rows: &[Row], col: &Colors) -> usize {
    if rows.is_empty() || rect.height() < 40.0 || rect.width() < 60.0 {
        return 0;
    }
    let dark = col.dark;
    let lab_h = 18.0f32;
    let val_h = 14.0f32;
    let base_y = rect.max.y - lab_h;
    let top_y = rect.min.y + val_h;
    let maxv = rows.iter().map(|r| r.value).fold(0.0f64, f64::max).max(1e-9);
    let n = rows.len();
    let slot = rect.width() / n as f32;
    let bw = (slot * 0.56).clamp(4.0, 30.0);
    // 基线（v0.2.436：双层柔和基线）
    let line_c = if dark { Color32::from_rgba_unmultiplied(255, 255, 255, 30) } else { Color32::from_rgb(222, 229, 237) };
    p.hline(Rect::from_min_max(rect.min, Pos2::new(rect.max.x, base_y)).x_range(), base_y + 0.5, Stroke::new(2.0, pt::a(line_c, 0.35)));
    p.hline(rect.x_range(), base_y, Stroke::new(1.0, line_c));
    let f_val = pt::mono_font(9.5);
    for (i, r) in rows.iter().enumerate() {
        let cx = rect.min.x + slot * (i as f32 + 0.5);
        let frac = (r.value / maxv).clamp(0.0, 1.0) as f32;
        let h = ((base_y - top_y) * frac).max(if r.value > 0.0 { 2.0 } else { 0.0 });
        if h > 0.0 {
            let br = Rect::from_min_max(Pos2::new(cx - bw / 2.0, base_y - h), Pos2::new(cx + bw / 2.0, base_y));
            let cr = CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 };
            pt::shadow(p, br, 4, [0, 2], 6, pt::a(r.color, if dark { 0.30 } else { 0.20 }));
            p.rect_filled(br, cr, r.color);
            if br.height() > 6.0 {
                p.hline(egui::Rangef::new(br.min.x + 1.5, br.max.x - 1.5), br.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 44 } else { 96 })));
            }
            p.text(Pos2::new(cx, base_y - h - 7.0), Align2::CENTER_CENTER, &r.text, f_val.clone(), col.muted);
        }
        let lab = trunc(&r.label, (slot / 9.5).max(2.0) as usize);
        let lr = Rect::from_min_max(Pos2::new(rect.min.x + slot * i as f32, base_y + 2.0), Pos2::new(rect.min.x + slot * (i + 1) as f32, rect.max.y));
        let lp = p.with_clip_rect(lr);
        lp.text(Pos2::new(cx, base_y + 10.0), Align2::CENTER_CENTER, &lab, pt::ui_font(10.0), col.muted);
    }
    n
}

/// 环形图：`segs` 为 (数值, 颜色)，自适应半径，中心两行文字。
pub(super) fn donut(p: &Painter, center: Pos2, radius: f32, sw: f32, segs: &[(f64, Color32)], center_main: &str, center_sub: &str, col: &Colors) {
    let dark = col.dark;
    // v0.2.436：外圈光晕轨道 + 分段间隙 + 中心主值放大加粗。
    let track_c = if dark { Color32::from_rgba_unmultiplied(255, 255, 255, 22) } else { Color32::from_rgba_unmultiplied(140, 150, 165, 40) };
    p.circle_stroke(center, radius, Stroke::new(sw, track_c));
    p.circle_stroke(center, radius + sw * 0.5 + 3.0, Stroke::new(1.0, pt::a(col.accent, if dark { 0.14 } else { 0.10 })));
    p.circle_filled(center, (radius - sw * 0.5 - 1.0).max(0.0), pt::a(col.accent, if dark { 0.035 } else { 0.025 }));
    let total: f64 = segs.iter().map(|s| s.0.max(0.0)).sum();
    if total > 0.0 {
        let mut start = -90.0f32;
        let gap = if segs.iter().filter(|s| s.0 > 0.0).count() > 1 { 2.2f32 } else { 0.0f32 };
        for (v, c) in segs {
            let frac = (v.max(0.0) / total) as f32;
            if frac <= 0.0005 {
                continue;
            }
            let deg = frac * 360.0;
            let from = start + gap * 0.5;
            let to = start + deg - gap * 0.5;
            if to > from {
                let steps = (((to - from) / 3.0).ceil() as usize).max(2);
                let mut pts = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let ang = (from + (to - from) * i as f32 / steps as f32).to_radians();
                    pts.push(Pos2::new(center.x + radius * ang.cos(), center.y + radius * ang.sin()));
                }
                p.add(egui::Shape::line(pts.clone(), Stroke::new(sw, *c)));
                // 柔和光晕弧（低透明、稍粗）
                p.add(egui::Shape::line(pts.clone(), Stroke::new(sw + 5.0, pt::a(*c, if dark { 0.14 } else { 0.10 }))));
                p.circle_filled(pts[0], sw / 2.0, *c);
                p.circle_filled(pts[0], sw / 6.0, Color32::from_white_alpha(if dark { 60 } else { 110 }));
                p.circle_filled(*pts.last().unwrap(), sw / 2.0, *c);
                p.circle_filled(*pts.last().unwrap(), sw / 6.0, Color32::from_white_alpha(if dark { 60 } else { 110 }));
            }
            start += deg;
        }
    }
    if !center_main.is_empty() {
        p.text(Pos2::new(center.x, center.y - 5.0), Align2::CENTER_CENTER, center_main, pt::bold_font(18.5), col.ink);
    }
    if !center_sub.is_empty() {
        p.text(Pos2::new(center.x, center.y + 14.0), Align2::CENTER_CENTER, center_sub, pt::ui_font(10.0), col.muted);
    }
}

/// 折线图：`pts` 为 (数值)，可带面积填充；底部画横轴刻度（`labels`：下标 → 文本）。
pub(super) fn line_chart(p: &Painter, rect: Rect, pts: &[f64], color: Color32, fill: Option<Color32>, col: &Colors, grid: bool) {
    if pts.len() < 2 || rect.height() < 16.0 || rect.width() < 24.0 {
        return;
    }
    let maxv = pts.iter().cloned().fold(0.0f64, f64::max).max(1e-9);
    let n = pts.len();
    let x_of = |i: usize| -> f32 { rect.min.x + (i as f32 / (n - 1) as f32) * rect.width() };
    let y_of = |v: f64| -> f32 { rect.max.y - (v / maxv).clamp(0.0, 1.0) as f32 * rect.height() };
    if grid {
        for k in 0..3 {
            let gy = rect.min.y + rect.height() * k as f32 / 2.0;
            let shapes = egui::Shape::dashed_line(&[Pos2::new(rect.min.x, gy), Pos2::new(rect.max.x, gy)], Stroke::new(1.0, pt::a(col.muted, 0.20)), 4.0, 4.0);
            p.extend(shapes);
        }
    }
    let line: Vec<Pos2> = pts.iter().enumerate().map(|(i, v)| Pos2::new(x_of(i), y_of(*v))).collect();
    // v0.2.436：折线加柔和投影、双层渐变面积、数据点圆点与末点高亮。
    if let Some(fc) = fill {
        let mut area = line.clone();
        area.push(Pos2::new(rect.max.x, rect.max.y));
        area.push(Pos2::new(rect.min.x, rect.max.y));
        p.add(egui::Shape::convex_polygon(area, fc, Stroke::NONE));
    }
    p.add(egui::Shape::line(line.clone(), Stroke::new(4.5, pt::a(color, 0.10))));
    p.add(egui::Shape::line(line.clone(), Stroke::new(2.0, color)));
    if n <= 64 {
        for (i, pt) in line.iter().enumerate() {
            let last = i + 1 == n;
            if last {
                p.circle_filled(*pt, 5.4, pt::a(color, 0.22));
                p.circle_filled(*pt, 3.0, color);
                p.circle_filled(*pt, 1.2, Color32::from_white_alpha(220));
            } else {
                p.circle_filled(*pt, 1.8, color);
            }
        }
    }
}

/// 多折线（成功 / 失败两条）。
pub(super) fn line_chart2(p: &Painter, rect: Rect, ok: &[f64], fail: &[f64], col: &Colors) {
    if ok.len() < 2 || rect.height() < 16.0 || rect.width() < 24.0 {
        return;
    }
    let maxv = ok.iter().chain(fail.iter()).cloned().fold(0.0f64, f64::max).max(1e-9);
    let n = ok.len().min(fail.len());
    let x_of = |i: usize| -> f32 { rect.min.x + (i as f32 / (n - 1) as f32) * rect.width() };
    let y_of = |v: f64| -> f32 { rect.max.y - (v / maxv).clamp(0.0, 1.0) as f32 * rect.height() };
    for k in 0..3 {
        let gy = rect.min.y + rect.height() * k as f32 / 2.0;
        let shapes = egui::Shape::dashed_line(&[Pos2::new(rect.min.x, gy), Pos2::new(rect.max.x, gy)], Stroke::new(1.0, pt::a(col.muted, 0.20)), 4.0, 4.0);
        p.extend(shapes);
    }
    let okp: Vec<Pos2> = (0..n).map(|i| Pos2::new(x_of(i), y_of(ok[i]))).collect();
    let flp: Vec<Pos2> = (0..n).map(|i| Pos2::new(x_of(i), y_of(fail[i]))).collect();
    // v0.2.436：成功/失败双线加面积层次、柔和光晕线、端点圆点与失败点标记。
    let okc = Tone::Green.c500();
    let flc = Tone::Rose.c500();
    let mut area = okp.clone();
    area.push(Pos2::new(okp[n - 1].x, rect.max.y));
    area.push(Pos2::new(okp[0].x, rect.max.y));
    p.add(egui::Shape::convex_polygon(area.clone(), pt::a(okc, 0.14), Stroke::NONE));
    let mut area2 = okp.clone();
    area2.push(Pos2::new(okp[n - 1].x, rect.max.y));
    area2.push(Pos2::new(okp[0].x, rect.max.y));
    p.add(egui::Shape::convex_polygon(area2, pt::a(okc, 0.07), Stroke::NONE));
    p.add(egui::Shape::line(okp.clone(), Stroke::new(5.0, pt::a(okc, 0.10))));
    p.add(egui::Shape::line(okp.clone(), Stroke::new(2.1, okc)));
    p.add(egui::Shape::line(flp.clone(), Stroke::new(4.5, pt::a(flc, 0.09))));
    p.add(egui::Shape::line(flp.clone(), Stroke::new(1.8, flc)));
    if n <= 64 {
        for pt in &okp {
            p.circle_filled(*pt, 1.8, okc);
        }
        for (i, pt) in flp.iter().enumerate() {
            if fail[i] > 0.0 {
                p.circle_filled(*pt, 2.4, Color32::from_white_alpha(220));
                p.circle_filled(*pt, 1.6, flc);
            }
        }
        if let Some(last) = okp.last() {
            p.circle_filled(*last, 5.4, pt::a(okc, 0.24));
            p.circle_filled(*last, 3.2, okc);
            p.circle_filled(*last, 1.3, Color32::from_white_alpha(230));
        }
    }
}

/// 极简空态：虚线底 + 居中胶囊提示。
pub(super) fn empty_state(p: &Painter, rect: Rect, col: &Colors, label: &str) {
    let muted = col.muted;
    let dark = col.dark;
    if rect.height() > 70.0 && rect.width() > 80.0 {
        for k in 0..3 {
            let gy = rect.min.y + 14.0 + (rect.height() - 28.0) * k as f32 / 2.0;
            let shapes = egui::Shape::dashed_line(&[Pos2::new(rect.min.x + 4.0, gy), Pos2::new(rect.max.x - 4.0, gy)], Stroke::new(1.0, pt::a(muted, 0.26)), 4.0, 4.0);
            p.extend(shapes);
        }
    }
    // v0.2.473：空态胶囊重做——圆角 13、双层投影、强调色混合描边、顶部高光、左侧三层光晕点，与全局 pill 语言统一。
    let f = pt::ui_font(11.5);
    let cw = (pt::tw(p, label, &f) + 34.0).min(rect.width() - 8.0);
    let c = Rect::from_center_size(rect.center(), Vec2::new(cw, 26.0));
    pt::shadow(p, c, 13, [0, 2], 8, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 40 } else { 12 }));
    pt::shadow(p, c, 13, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 32 } else { 8 }));
    pt::boxed(
        p,
        c,
        13,
        pt::mix(col.surface, col.accent, if dark { 0.06 } else { 0.035 }),
        Stroke::new(1.0, pt::mix(pt::a(col.accent, if dark { 0.30 } else { 0.20 }), col.border, if dark { 0.30 } else { 0.40 })),
    );
    p.hline(egui::Rangef::new(c.min.x + 9.0, c.max.x - 9.0), c.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 20 } else { 80 })));
    let dc = Pos2::new(c.min.x + 14.5, c.center().y);
    p.circle_filled(dc, 5.2, pt::a(col.accent, if dark { 0.18 } else { 0.13 }));
    p.circle_stroke(dc, 3.4, Stroke::new(1.0, pt::a(col.accent, 0.42)));
    p.circle_filled(dc, 2.0, col.accent);
    p.circle_filled(Pos2::new(dc.x - 0.65, dc.y - 0.65), 0.65, Color32::from_white_alpha(if dark { 110 } else { 170 }));
    pt::tm(p, label, c.center().x + 5.0, c.center().y, 11.5, false, pt::mix(muted, col.ink, if dark { 0.14 } else { 0.10 }));
}

/// 富空态（v0.2.363）：淡虚线底 + 强调色图标圆盘 + 标题 + 说明。
pub(super) fn empty_state_rich(p: &Painter, rect: Rect, col: &Colors, icon: crate::paint::Icon, title: &str, sub: &str) {
    let muted = col.muted;
    let dark = col.dark;
    if rect.height() > 70.0 && rect.width() > 80.0 {
        for k in 0..3 {
            let gy = rect.min.y + 14.0 + (rect.height() - 28.0) * k as f32 / 2.0;
            let shapes = egui::Shape::dashed_line(&[Pos2::new(rect.min.x + 4.0, gy), Pos2::new(rect.max.x - 4.0, gy)], Stroke::new(1.0, pt::a(muted, 0.18)), 4.0, 4.0);
            p.extend(shapes);
        }
    }
    let cx = rect.center().x;
    let sub_h = if sub.is_empty() { 0.0 } else { 21.0 };
    let tot_h = 50.0 + 12.0 + 19.0 + sub_h;
    let top = (rect.center().y - tot_h * 0.5).max(rect.min.y + 4.0);
    let c = Pos2::new(cx, top + 25.0);
    // v0.2.436：图标圆盘放大并加三层光晕、投影与高光，标题 13.5 加粗。
    p.circle_filled(c, 42.0, pt::a(col.accent, if dark { 0.035 } else { 0.022 }));
    p.circle_filled(c, 36.0, pt::a(col.accent, if dark { 0.055 } else { 0.038 }));
    p.circle_filled(c, 28.0, pt::a(col.accent, if dark { 0.075 } else { 0.050 }));
    p.circle_filled(c, 23.0, pt::a(col.accent, if dark { 0.16 } else { 0.10 }));
    p.circle_filled(c, 23.0, pt::a(col.surface, if dark { 0.35 } else { 0.55 }));
    p.circle_filled(c, 23.0, pt::a(col.accent, if dark { 0.12 } else { 0.07 }));
    pt::shadow(p, Rect::from_center_size(c, Vec2::splat(46.0)), 23, [0, 2], 8, pt::a(col.accent, if dark { 0.30 } else { 0.20 }));
    p.circle_stroke(c, 29.0, Stroke::new(1.0, pt::a(col.accent, if dark { 0.18 } else { 0.11 })));
    p.circle_stroke(c, 23.0, Stroke::new(1.0, pt::a(col.accent, if dark { 0.42 } else { 0.30 })));
    // 圆盘内顶部高光弧
    p.add(egui::Shape::line(
        (0..=16).map(|i| {
            let ang = (-165.0 + 150.0 * i as f32 / 16.0).to_radians();
            Pos2::new(c.x + 20.0 * ang.cos(), c.y + 20.0 * ang.sin())
        }).collect::<Vec<_>>(),
        Stroke::new(1.2, Color32::from_white_alpha(if dark { 46 } else { 130 })),
    ));
    p.circle_filled(Pos2::new(c.x + 19.8, c.y - 19.8), 2.6, col.accent);
    p.circle_filled(Pos2::new(c.x + 19.8, c.y - 19.8), 5.0, pt::a(col.accent, 0.20));
    pt::icon(p, Rect::from_center_size(c, Vec2::splat(20.0)), icon, col.accent, 1.6);
    pt::tm(p, title, cx, top + 50.0 + 12.0, 13.5, true, col.ink);
    if !sub.is_empty() {
        pt::tm(p, sub, cx, top + 50.0 + 12.0 + 19.0, 11.0, false, muted);
    }
}

/// 小胶囊（数值徽标），返回宽度。
pub(super) fn badge(p: &Painter, x: f32, cy: f32, text: &str, fg: Color32, bg: Color32) -> f32 {
    // v0.2.436：数值徽标加顶部高光、微投影与 10 圆角。
    // v0.2.473：数值徽章补语义色微投影、提取描边、左侧语义刻度条与更宽内边距，层次与表格芯片统一。
    let f = pt::bold_font(10.5);
    let w = pt::tw(p, text, &f) + 26.0;
    let r = Rect::from_min_size(Pos2::new(x, cy - 9.5), Vec2::new(w, 19.0));
    pt::shadow(p, r, 10, [0, 2], 6, pt::a(fg, 0.20));
    pt::shadow(p, r, 10, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, 24));
    p.rect_filled(r, CornerRadius::same(10), bg);
    p.rect_stroke(r, CornerRadius::same(10), Stroke::new(1.0, pt::a(fg, 0.30)), StrokeKind::Inside);
    p.hline(egui::Rangef::new(r.min.x + 5.0, r.max.x - 5.0), r.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(62)));
    p.rect_filled(
        Rect::from_min_size(Pos2::new(r.min.x + 6.0, cy - 4.5), Vec2::new(2.5, 9.0)),
        CornerRadius::same(1),
        pt::a(fg, 0.82),
    );
    pt::tm(p, text, r.center().x + 3.0, cy, 10.5, true, fg);
    w
}
