//! §4.439：总览浮层——动效面板、模块管理面板、单块「视图模式 / 动效」弹出菜单。

use super::ov::OvOut;
use super::*;
use crate::dash;

fn outside(ctx: &egui::Context, anchor: Option<Rect>, panel: Rect) -> bool {
    let (click, pos) = ctx.input(|i| (i.pointer.any_click(), i.pointer.latest_pos()));
    if !click {
        return false;
    }
    let Some(pos) = pos else { return false };
    if panel.expand(4.0).contains(pos) {
        return false;
    }
    if let Some(a) = anchor {
        if a.expand(3.0).contains(pos) {
            return false;
        }
    }
    true
}

/// 自绘开关行：返回是否被点击。
fn toggle_row(ui: &mut Ui, col: &Colors, w: f32, label: &str, sub: &str, on: bool) -> bool {
    let dark = col.dark;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::click());
    let resp = if sub.is_empty() {
        resp.on_hover_text(format!("点击切换「{}」", label))
    } else {
        resp.on_hover_text(format!("点击切换「{}」· {}", label, sub))
    };
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter().clone();
    // v0.2.464：开关行悬停淡染面板 + 强调色刻度；v0.2.499：玻璃悬停态 —— 渐隐强调底 + 柔光 + 双层投影 + 渐隐顶高光 + 常驻开启刻度。
    if hov {
        let hr = rect.expand2(Vec2::new(0.0, 1.0));
        pt::glow(&p, hr, 10, col.accent, if dark { 0.15 } else { 0.10 }, 9);
        pt::shadow(&p, hr, 10, [0, 3], 8, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 42 } else { 14 }));
        pt::shadow(&p, hr, 10, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 34 } else { 10 }));
        p.rect_filled(hr, CornerRadius::same(10), pt::mix(col.surface, col.accent, if dark { 0.095 } else { 0.055 }));
        pt::grad_rect_v(&p, hr.shrink2(Vec2::new(5.0, 2.0)), pt::a(col.accent, if dark { 0.09 } else { 0.055 }), pt::a(col.accent, 0.0));
        p.rect_stroke(hr, CornerRadius::same(10), Stroke::new(1.0, pt::a(col.accent, if dark { 0.34 } else { 0.24 })), StrokeKind::Inside);
        pt::top_hl(&p, hr, 10, dark, 0.95);
        let tick = Rect::from_min_size(Pos2::new(hr.min.x + 3.0, hr.center().y - 7.0), Vec2::new(3.0, 14.0));
        pt::glow(&p, tick, 1, col.accent, if dark { 0.50 } else { 0.32 }, 4);
        p.rect_filled(tick, CornerRadius::same(2), pt::a(col.accent, 0.88));
    } else if on {
        // v0.2.501：开启态不再只留一根孤立刻度 —— 补极淡强调色玻璃底 + 发丝描边 + 顶高光，与悬停态保持同一语言。
        p.rect_filled(rect, CornerRadius::same(10), pt::mix(col.surface, col.accent, if dark { 0.032 } else { 0.020 }));
        p.rect_filled(Rect::from_min_size(Pos2::new(rect.min.x + 5.0, rect.min.y + 2.0), Vec2::new(rect.width() - 10.0, 1.0)), CornerRadius::same(1), Color32::from_white_alpha(if dark { 8 } else { 42 }));
        p.rect(rect, CornerRadius::same(10), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.accent, if dark { 0.10 } else { 0.07 })), StrokeKind::Inside);
        let otick = Rect::from_min_size(Pos2::new(rect.min.x + 3.0, rect.center().y - 6.0), Vec2::new(2.0, 12.0));
        pt::glow(&p, otick, 1, col.accent, if dark { 0.24 } else { 0.16 }, 4);
        p.rect_filled(otick, CornerRadius::same(1), pt::a(col.accent, if dark { 0.56 } else { 0.44 }));
    }
    let cy = rect.min.y + 15.0;
    let lx = rect.min.x + if hov { 12.0 } else { 4.0 };
    pt::tl(&p, label, lx, cy, 12.5, true, if hov || on { pt::mix(col.ink, col.accent, if on { 0.26 } else { 0.22 }) } else { col.ink });
    if !sub.is_empty() {
        pt::tl(&p, sub, lx, rect.min.y + 29.0, 10.5, false, pt::a(col.muted, if hov { 1.0 } else { 0.92 }));
    }
    let sw = Rect::from_min_size(Pos2::new(rect.max.x - 38.0, cy - 9.0), Vec2::new(34.0, 18.0));
    let t = ui.ctx().animate_bool_with_time(resp.id, on, 0.14).clamp(0.0, 1.0);
    // v0.2.501：开关左侧补状态文字（开启 / 关闭），随动画插值淡入淡出，扫视时不用逐个看滑块位置。
    {
        let st_txt = "已开启";
        let st_off = "已关闭";
        let s_act = pt::bold_font(10.2);
        let s_ina = pt::ui_font(10.2);
        let w_on = pt::tw(&p, st_txt, &s_act);
        let w_off = pt::tw(&p, st_off, &s_ina);
        let sx = sw.min.x - 8.0;
        let a_on = t.clamp(0.0, 1.0);
        let a_off = 1.0 - a_on;
        if a_on > 0.02 {
            p.text(
                Pos2::new(sx, cy),
                Align2::RIGHT_CENTER,
                st_txt,
                s_act,
                pt::a(pt::mix(col.accent, col.ink, 0.10), a_on * if hov { 1.0 } else { 0.86 }),
            );
        }
        if a_off > 0.02 {
            p.text(
                Pos2::new(sx, cy),
                Align2::RIGHT_CENTER,
                st_off,
                s_ina,
                pt::a(col.muted, a_off * if hov { 0.95 } else { 0.72 }),
            );
        }
        let _ = (w_on, w_off);
    }
    // v0.2.499：开关配色统一为强调色（与 ui.rs toggle_r 一致），轨道加内高光与细描边，滑块投影 + 细环。
    let on_col = col.accent;
    let off_col = pt::mix(col.surface, col.ink, if dark { 0.26 } else { 0.19 });
    let hover_boost = if hov { if on { 0.14 } else { 0.16 } } else { 0.0 };
    let base = pt::mix(off_col, on_col, t);
    let bg = pt::mix(base, on_col, hover_boost * t.max(0.35));
    pt::shadow(&p, sw, 9, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 46 } else { 16 }));
    if t > 0.04 {
        pt::glow(&p, sw, 9, on_col, if dark { 0.30 } else { 0.20 } * t, 9);
    }
    p.rect_filled(sw, CornerRadius::same(9), bg);
    p.hline(egui::Rangef::new(sw.min.x + 5.0, sw.max.x - 5.0), sw.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 26 } else { if t > 0.5 { 76 } else { 56 } })));
    p.rect_stroke(sw, CornerRadius::same(9), Stroke::new(1.0, pt::a(on_col, 0.34 * t)), StrokeKind::Inside);
    let kx = sw.min.x + 9.0 + (sw.max.x - sw.min.x - 18.0) * t;
    let kc = Pos2::new(kx, sw.center().y);
    if t > 0.04 {
        p.circle_filled(kc, 9.4, pt::a(on_col, 0.16 * t));
    }
    pt::shadow(&p, Rect::from_center_size(kc, Vec2::splat(13.0)), 7, [0, 2], 4, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 110 } else { 58 }));
    p.circle_filled(kc, 6.8, Color32::WHITE);
    p.circle_stroke(kc, 6.8, Stroke::new(1.0, pt::a(on_col, 0.32 * t)));
    p.circle_filled(Pos2::new(kc.x - 2.0, kc.y - 2.2), 1.5, Color32::from_white_alpha(if dark { 200 } else { 255 }));
    // 滑块内微光点（开启时强调色小点，提示 ON 状态）
    if t > 0.5 {
        p.circle_filled(kc, 1.8, pt::a(on_col, (t - 0.5) * 1.4));
    }
    resp.clicked()
}

fn chip(ui: &mut Ui, col: &Colors, label: &str, desc: &str, cost: u8, on: bool, dim: bool) -> bool {
    let f = pt::bold_font(11.0);
    let p = ui.painter().clone();
    let pip_w = 18.0;
    let tw = pt::tw(&p, label, &f);
    let w = 12.0 + tw + 6.0 + pip_w + 8.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
    let tip = if desc.is_empty() {
        format!("{} · 开销 {} / 3（圆点越多越耗性能）", label, cost)
    } else {
        format!("{} — {}\n开销 {} / 3（圆点越多越耗性能）", label, desc, cost)
    };
    let resp = resp.on_hover_text(tip);
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let dark = col.dark;
    let bg = if on {
        pt::mix(col.surface, col.accent, if dark { 0.24 } else { 0.13 })
    } else if hov {
        pt::mix(col.surface, col.accent, if dark { 0.12 } else { 0.07 })
    } else {
        pt::mix(col.surface, col.ink, if dark { 0.055 } else { 0.03 })
    };
    let bd = if on {
        pt::a(col.accent, if dark { 0.62 } else { 0.52 })
    } else if hov {
        pt::a(col.accent, 0.34)
    } else {
        pt::a(col.border, 0.92)
    };
    let p = ui.painter();
    // v0.2.464：动效胶囊重做 —— 选中强调色投影 + 顶部高光 + 左侧刻度，开销改为三枚圆点指示。
    // v0.2.499：玻璃化 —— 选中柔光 + 上沿渐隐强调色渐变底 + 渐隐顶部高光；悬停轻投影；开销圆点选中态带光晕。
    if on {
        pt::glow(p, rect, 9, col.accent, if dark { 0.26 } else { 0.16 }, 9);
        pt::shadow(p, rect, 9, [0, 2], 8, pt::a(col.accent, if dark { 0.26 } else { 0.16 }));
    } else if hov {
        pt::shadow(p, rect, 9, [0, 2], 6, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 40 } else { 14 }));
    }
    pt::shadow(p, rect, 9, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 44 } else { 14 }));
    pt::boxed(p, rect, 9, bg, Stroke::new(1.0, bd));
    if on {
        pt::grad_rect_v(p, rect.shrink2(Vec2::new(5.0, 2.0)), pt::a(col.accent, if dark { 0.16 } else { 0.09 }), pt::a(col.accent, 0.0));
    }
    if on || hov {
        pt::top_hl(p, rect, 9, dark, if on { 1.05 } else { 0.75 });
    }
    if on {
        let tick = Rect::from_min_size(Pos2::new(rect.min.x + 3.0, rect.center().y - 7.0), Vec2::new(3.0, 14.0));
        pt::glow(p, tick, 1, col.accent, if dark { 0.50 } else { 0.32 }, 4);
        p.rect_filled(tick, CornerRadius::same(2), col.accent);
    } else if hov {
        p.rect_filled(Rect::from_min_size(Pos2::new(rect.min.x + 3.0, rect.center().y - 6.0), Vec2::new(2.0, 12.0)), CornerRadius::same(1), pt::a(col.accent, 0.55));
    }
    let fg = if dim {
        pt::a(col.muted, 0.5)
    } else if on {
        col.accent
    } else if hov {
        col.ink
    } else {
        col.muted
    };
    pt::tl(p, label, rect.min.x + 12.0, rect.center().y, 11.0, true, fg);
    let px = rect.min.x + 12.0 + tw + 6.0 + 2.2;
    for i in 0..3u8 {
        let c = Pos2::new(px + i as f32 * 5.6, rect.center().y + 0.4);
        if i < cost {
            if on && !dim {
                p.circle_filled(c, 4.2, pt::a(col.accent, if dark { 0.22 } else { 0.15 }));
            }
            p.circle_filled(c, 2.2, pt::a(fg, if dim { 0.55 } else { 0.92 }));
            p.circle_filled(Pos2::new(c.x - 0.5, c.y - 0.5), 0.6, pt::a(Color32::WHITE, 0.60));
        } else {
            p.circle_stroke(c, 1.9, Stroke::new(1.0, pt::a(fg, if dim { 0.28 } else { 0.42 })));
        }
    }
    resp.clicked()
}

fn panel_frame(col: &Colors) -> egui::Frame {
    // Luminous studio glass floating panel with deeper ambient shadow and accent-tinted hairline border
    egui::Frame::new()
        .fill(col.surface)
        .stroke(Stroke::new(1.0, pt::mix(col.border, col.accent, if col.dark { 0.28 } else { 0.18 })))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(16))
        .shadow(egui::Shadow {
            offset: [0, 16],
            blur: 42,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(2, 6, 23, if col.dark { 155 } else { 52 }),
        })
}

/// v0.2.499：浮层玻璃外壳（叠层）—— 在 panel_frame 预留的两个底层槽位回填「贴边接触影 + 冷色深影」，
/// 再在内容之上叠顶部玻璃棚光渐变、强化混合描边、内环细白线、渐隐顶部高光与底部受光收边。
fn glass_shell(ui: &Ui, slots: [egui::layers::ShapeIdx; 2], r: Rect, col: &Colors) {
    let dark = col.dark;
    let p = ui.painter();
    p.set(
        slots[0],
        egui::Shadow {
            offset: [0, 3],
            blur: 10,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 88 } else { 26 }),
        }
        .as_shape(r, CornerRadius::same(16)),
    );
    p.set(
        slots[1],
        egui::Shadow {
            offset: [0, 10],
            blur: 28,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(2, 6, 23, if dark { 96 } else { 30 }),
        }
        .as_shape(r, CornerRadius::same(16)),
    );
    let top_h = (r.height() * 0.34).min(44.0);
    let sheen = Rect::from_min_size(r.min, Vec2::new(r.width(), top_h));
    pt::grad_rect_v(p, sheen.shrink2(Vec2::new(3.0, 2.0)), pt::a(col.accent, if dark { 0.045 } else { 0.024 }), pt::a(col.accent, 0.0));
    p.rect(r, CornerRadius::same(16), Color32::TRANSPARENT, Stroke::new(1.0, pt::mix(col.border, col.accent, if dark { 0.42 } else { 0.28 })), StrokeKind::Inside);
    p.rect(r.shrink(1.5), CornerRadius::same(15), Color32::TRANSPARENT, Stroke::new(0.8, Color32::from_white_alpha(if dark { 14 } else { 58 })), StrokeKind::Inside);
    pt::top_hl(p, r, 16, dark, 1.2);
    p.hline(egui::Rangef::new(r.min.x + 18.0, r.max.x - 18.0), r.max.y - 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 10 } else { 90 })));
}

fn fx_panel(app: &mut NativeApp, ctx: &egui::Context, col: &Colors, pos: Pos2, anchor: Option<Rect>) {
    let width = 368.0;
    let mut close = false;
    let area = egui::Area::new(egui::Id::new("rg_fx_panel"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let shell_p = ui.painter().clone();
            let slots = [shell_p.add(egui::Shape::Noop), shell_p.add(egui::Shape::Noop)];
            let inner = panel_frame(col).show(ui, |ui| {
                ui.set_width(width);
                let w = width;
                let p = ui.painter().clone();
                // v0.2.435：面板标题区重做 —— 光晕竖条 + 15 号标题 + 10.8 副标题。
                // v0.2.499：标题竖条加柔光晕；关闭按钮悬停改为玫瑰色玻璃态（投影 + 描边 + 顶高光）。
                let (hr, _) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::hover());
                let dark = col.dark;
                let bar = Rect::from_min_size(Pos2::new(hr.min.x, hr.min.y + 4.0), Vec2::new(3.0, 14.0));
                pt::glow(&p, bar, 1, col.accent, if dark { 0.50 } else { 0.34 }, 5);
                p.rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 3.0, hr.min.y + 0.5), Vec2::new(9.0, 21.0)), CornerRadius::same(5), col.accent_soft(if dark { 22 } else { 16 }));
                p.rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 1.0, hr.min.y + 2.5), Vec2::new(5.0, 17.0)), CornerRadius::same(3), col.accent_soft(if dark { 40 } else { 30 }));
                p.rect_filled(bar, CornerRadius::same(2), col.accent);
                pt::tl(&p, "动效与性能", hr.min.x + 12.0, hr.min.y + 11.0, 15.0, true, col.ink);
                pt::tl(&p, "全局开关 · 卡片右上角的动效按钮可逐块微调", hr.min.x + 12.0, hr.min.y + 28.0, 10.8, false, col.muted);
                // v0.2.501：标题区底部发丝分隔线（中部实、两端渐隐），把标题与开关列表在节奏上分开。
                let hx0 = hr.min.x + 2.0;
                let hx1 = hr.max.x - 30.0;
                let hmid = (hx0 + hx1) * 0.5;
                if hx1 - hx0 > 40.0 {
                    pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(hx0, hr.max.y - 2.0), Vec2::new((hmid - hx0).max(0.0), 1.0)), pt::a(col.border, 0.0), pt::a(col.border, 0.55));
                    pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(hmid, hr.max.y - 2.0), Vec2::new((hx1 - hmid).max(0.0), 1.0)), pt::a(col.border, 0.55), pt::a(col.border, 0.0));
                    p.hline(egui::Rangef::new(hmid - 22.0, hmid + 22.0), hr.max.y - 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 16 } else { 60 })));
                }
                let xr = Rect::from_min_size(Pos2::new(hr.max.x - 22.0, hr.min.y + 1.0), Vec2::splat(22.0));
                let xresp = ui.interact(xr, egui::Id::new("rg_fx_close"), Sense::click()).on_hover_text("关闭「动效与性能」面板");
                if xresp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    pt::shadow(ui.painter(), xr, 6, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 40.0 } else { 12.0 }));
                    pt::boxed(ui.painter(), xr, 6, pt::a(Tone::Rose.c500(), if dark { 0.18 } else { 0.10 }), Stroke::new(1.0, pt::a(Tone::Rose.c500(), if dark { 0.40 } else { 0.28 })));
                    pt::top_hl(ui.painter(), xr, 6, dark, 0.75);
                }
                pt::icon(ui.painter(), Rect::from_center_size(xr.center(), Vec2::splat(11.0)), Icon::X, if xresp.hovered() { col.ink } else { col.muted }, 1.5);
                if xresp.clicked() {
                    close = true;
                }
                let mut ch = false;
                if toggle_row(ui, col, w, "界面动效", "关闭后所有动效立即停用（最省电）", app.motion.enabled) {
                    app.motion.enabled = !app.motion.enabled;
                    ch = true;
                }
                if toggle_row(ui, col, w, "省电模式", "自动停用开销为 ●●● 的重动效（Shimmer / Marquee / Border Beam）", app.motion.power_saver) {
                    app.motion.power_saver = !app.motion.power_saver;
                    ch = true;
                }
                if toggle_row(ui, col, w, "玻璃拟态", "卡片半透明磨砂 + 高光描边", app.motion.glass) {
                    app.motion.glass = !app.motion.glass;
                    ch = true;
                }
                if toggle_row(ui, col, w, "减少动效", "尊重系统「减少动态效果」；手动开启同样生效", app.motion.reduce_motion) {
                    app.motion.reduce_motion = !app.motion.reduce_motion;
                    ch = true;
                }
                ui.add_space(6.0);
                let (dr, _) = ui.allocate_exact_size(Vec2::new(w, 3.0), Sense::hover());
                // v0.2.499：分隔线两端渐隐 + 左侧强调色短段带柔光。
                let dg = ui.painter();
                pt::grad_rect_h(dg, Rect::from_min_size(Pos2::new(dr.min.x, dr.min.y), Vec2::new(dr.width() * 0.5, 1.0)), pt::a(col.accent, 0.55), pt::a(col.border, 0.55));
                pt::grad_rect_h(dg, Rect::from_min_size(Pos2::new(dr.center().x, dr.min.y), Vec2::new(dr.width() * 0.5, 1.0)), pt::a(col.border, 0.55), pt::a(col.border, 0.0));
                dg.hline(egui::Rangef::new(dr.min.x + 5.0, dr.max.x), dr.min.y + 1.5, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 14 } else { 60 })));
                let accent_dash = Rect::from_min_size(Pos2::new(dr.min.x, dr.min.y - 0.5), Vec2::new(22.0, 1.5));
                pt::glow(dg, accent_dash, 1, col.accent, if col.dark { 0.45 } else { 0.30 }, 4);
                dg.rect_filled(accent_dash, CornerRadius::same(1), pt::a(col.accent, 0.78));
                ui.add_space(5.0);
                let (tr, tr_resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::hover());
                let _ = tr_resp.on_hover_text(format!(
                    "已开启 {} / {} 项默认动效：之后新添加的模块积木默认继承这些开关",
                    group_num(app.motion.defaults.len() as i64),
                    group_num(dash::FX.len() as i64)
                ));
                let tp = ui.painter();
                tp.rect_filled(Rect::from_min_size(Pos2::new(tr.min.x, tr.center().y - 8.0), Vec2::new(7.0, 16.0)), CornerRadius::same(4), col.accent_soft(if col.dark { 40 } else { 26 }));
                tp.rect_filled(Rect::from_min_size(Pos2::new(tr.min.x + 2.0, tr.center().y - 6.0), Vec2::new(3.0, 12.0)), CornerRadius::same(2), pt::a(col.accent, 0.86));
                pt::tl(tp, "默认动效（新积木默认继承）", tr.min.x + 13.0, tr.center().y, 11.5, true, col.ink);
                let cnt = format!("{} / {} 开启", group_num(app.motion.defaults.len() as i64), group_num(dash::FX.len() as i64));
                let cf = pt::bold_font(10.2);
                let cw = pt::tw(tp, &cnt, &cf) + 16.0;
                let cbr = Rect::from_min_size(Pos2::new(tr.max.x - cw, tr.center().y - 9.0), Vec2::new(cw, 18.0));
                // v0.2.499：计数徽章玻璃化 —— 轻投影 + 强调色淡染底 + 顶高光 + 左侧小刻度。
                pt::shadow(tp, cbr, 6, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if col.dark { 34.0 } else { 10.0 }));
                pt::paint_tex(tp, &app.grads.pct_pill, cbr, 6, Stroke::new(1.0, pt::a(col.accent, if col.dark { 0.34 } else { 0.24 })));
                pt::top_hl(tp, cbr, 6, col.dark, 0.8);
                let cdot = Rect::from_min_size(Pos2::new(cbr.min.x + 5.0, cbr.center().y - 0.5), Vec2::new(2.0, 11.0)).shrink2(Vec2::new(0.0, 3.0));
                tp.rect_filled(cdot, CornerRadius::same(1), pt::a(col.accent, 0.80));
                tp.text(Pos2::new(cbr.center().x + 2.0, cbr.center().y), Align2::CENTER_CENTER, &cnt, cf, pt::mix(col.muted, col.ink, 0.30));
                let _ = (tr, dr);
                // 16 枚动效胶囊，自动换行
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                    for (id, name, desc, cost) in dash::FX.iter() {
                        let on = app.motion.is_default_fx(id);
                        let dim = app.motion.power_saver && *cost >= 3;
                        if chip(ui, col, name, desc, *cost, on, dim) {
                            app.motion.toggle_default(id);
                            ch = true;
                        }
                    }
                });
                ui.add_space(4.0);
                let (sr, sr_resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::hover());
                let sr_tip = if !app.motion.enabled {
                    "当前状态：界面动效总开关已关闭，所有过渡与重绘都会跳过"
                } else if app.motion.reduce_motion {
                    "当前状态：已启用「减少动效」，仅保留即时的状态变化，不做过渡动画"
                } else if app.motion.power_saver {
                    "当前状态：省电模式已开启，开销为 ●●● 的重动效（Shimmer / Marquee / Border Beam）被停用"
                } else {
                    "当前状态：标准动效 —— 微交互 150ms、入场 250–400ms，仅使用 transform / opacity 以保证低开销"
                };
                let _ = sr_resp.on_hover_text(sr_tip);
                let note = if !app.motion.enabled {
                    "界面动效已关闭：不产生任何过渡重绘"
                } else if app.motion.reduce_motion {
                    "已启用「减少动效」：仅保留即时状态变化"
                } else if app.motion.power_saver {
                    "省电模式：重动效已停用，轻动效保留"
                } else {
                    "微交互 150ms · 入场 250–400ms · 仅 transform / opacity"
                };
                let np = ui.painter();
                let nrect = Rect::from_min_size(Pos2::new(sr.min.x, sr.center().y - 14.0), Vec2::new(w, 28.0));
                // v0.2.499：状态提示条玻璃化 —— 内凹渐变底 + 语义光晕 + 三层发光信标 + 顶高光。
                let status_c = if !app.motion.enabled || app.motion.reduce_motion { Tone::Amber.c500() } else if app.motion.power_saver { Tone::Blue.c500() } else { Tone::Green.c500() };
                pt::shadow(np, nrect, 9, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if col.dark { 34.0 } else { 10.0 }));
                np.rect_filled(nrect, CornerRadius::same(9), pt::mix(col.surface, col.ink, if col.dark { 0.05 } else { 0.028 }));
                pt::grad_rect_v(np, nrect.shrink2(Vec2::new(6.0, 2.0)), pt::a(status_c, if col.dark { 0.09 } else { 0.05 }), pt::a(status_c, 0.0));
                pt::boxed(np, nrect, 9, Color32::TRANSPARENT, Stroke::new(1.0, pt::mix(status_c, col.border, if col.dark { 0.62 } else { 0.66 })));
                pt::top_hl(np, nrect, 9, col.dark, 0.85);
                let dc = Pos2::new(nrect.min.x + 12.5, nrect.center().y);
                np.circle_filled(dc, 5.2, pt::a(status_c, if col.dark { 0.20 } else { 0.14 }));
                np.circle_stroke(dc, 3.4, Stroke::new(1.0, pt::a(status_c, 0.42)));
                np.circle_filled(dc, 2.2, status_c);
                np.circle_filled(Pos2::new(dc.x - 0.55, dc.y - 0.55), 0.65, pt::a(Color32::WHITE, 0.64));
                pt::tl(np, note, nrect.min.x + 22.0, nrect.center().y, 10.5, false, pt::mix(col.muted, col.ink, 0.20));
                if ch {
                    app.save_prefs();
                }
            });
            glass_shell(ui, slots, inner.response.rect, col);
        });
    if close || outside(ctx, anchor, area.response.rect) {
        app.fx_panel = false;
    }
}

fn mod_panel(app: &mut NativeApp, ctx: &egui::Context, col: &Colors, pos: Pos2, anchor: Option<Rect>) {
    let width = 392.0;
    let mut close = false;
    let mut dirty = false;
    let area = egui::Area::new(egui::Id::new("rg_mod_panel"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let shell_p = ui.painter().clone();
            let slots = [shell_p.add(egui::Shape::Noop), shell_p.add(egui::Shape::Noop)];
            let inner = panel_frame(col).show(ui, |ui| {
                ui.set_width(width);
                let w = width;
                let p = ui.painter().clone();
                // v0.2.435：面板标题区重做 —— 光晕竖条 + 15 号标题 + 10.8 副标题。
                // v0.2.499：竖条加柔光晕；关闭按钮悬停改为玫瑰色玻璃态（投影 + 描边 + 顶高光）。
                let (hr, _) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::hover());
                let dark = col.dark;
                let bar = Rect::from_min_size(Pos2::new(hr.min.x, hr.min.y + 4.0), Vec2::new(3.0, 14.0));
                pt::glow(&p, bar, 1, col.accent, if dark { 0.50 } else { 0.34 }, 5);
                p.rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 3.0, hr.min.y + 0.5), Vec2::new(9.0, 21.0)), CornerRadius::same(5), col.accent_soft(if dark { 22 } else { 16 }));
                p.rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 1.0, hr.min.y + 2.5), Vec2::new(5.0, 17.0)), CornerRadius::same(3), col.accent_soft(if dark { 40 } else { 30 }));
                p.rect_filled(bar, CornerRadius::same(2), col.accent);
                pt::tl(&p, "模块管理", hr.min.x + 12.0, hr.min.y + 11.0, 15.0, true, col.ink);
                pt::tl(&p, "勾选显示内置模板；「＋」可添加同一模板的多个副本", hr.min.x + 12.0, hr.min.y + 28.0, 10.8, false, col.muted);
                // v0.2.501：标题区底部发丝分隔线（中部实、两端渐隐），与动效面板标题区统一。
                let hx0 = hr.min.x + 2.0;
                let hx1 = hr.max.x - 30.0;
                let hmid = (hx0 + hx1) * 0.5;
                if hx1 - hx0 > 40.0 {
                    pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(hx0, hr.max.y - 2.0), Vec2::new((hmid - hx0).max(0.0), 1.0)), pt::a(col.border, 0.0), pt::a(col.border, 0.55));
                    pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(hmid, hr.max.y - 2.0), Vec2::new((hx1 - hmid).max(0.0), 1.0)), pt::a(col.border, 0.55), pt::a(col.border, 0.0));
                    p.hline(egui::Rangef::new(hmid - 22.0, hmid + 22.0), hr.max.y - 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 16 } else { 60 })));
                }
                let xr = Rect::from_min_size(Pos2::new(hr.max.x - 22.0, hr.min.y + 1.0), Vec2::splat(22.0));
                let xresp = ui.interact(xr, egui::Id::new("rg_mod_close"), Sense::click()).on_hover_text("关闭「模块管理」面板");
                if xresp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    pt::shadow(ui.painter(), xr, 6, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 40.0 } else { 12.0 }));
                    pt::boxed(ui.painter(), xr, 6, pt::a(Tone::Rose.c500(), if dark { 0.18 } else { 0.10 }), Stroke::new(1.0, pt::a(Tone::Rose.c500(), if dark { 0.40 } else { 0.28 })));
                    pt::top_hl(ui.painter(), xr, 6, dark, 0.75);
                }
                pt::icon(ui.painter(), Rect::from_center_size(xr.center(), Vec2::splat(11.0)), Icon::X, if xresp.hovered() { col.ink } else { col.muted }, 1.5);
                if xresp.clicked() {
                    close = true;
                }
                ui.add_space(5.0);
                // v0.2.480：模板搜索 —— 按名称 / 说明过滤下方列表，实时显示匹配计数与实例总数。
                let q = app.dash.filter.trim().to_lowercase();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let qr = text_input(ui, col, &mut app.dash.filter, "搜索模块名称 / 说明（如 趋势 / 签到 / 成本）…", w - 122.0, 28.0, false, 11.6);
                    if qr.changed() {
                        app.ov_drag = None;
                    }
                    if !app.dash.filter.is_empty() {
                        let hit = ui
                            .add(egui::Button::new(RichText::new("×").size(13.0).color(col.muted)).frame(false))
                            .on_hover_text("清空搜索词");
                        if hit.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if hit.clicked() {
                            app.dash.filter.clear();
                        }
                    }
                    let shown = dash::TEMPLATES
                        .iter()
                        .filter(|t| q.is_empty() || t.id.to_lowercase().contains(&q) || t.title.to_lowercase().contains(&q) || t.desc.to_lowercase().contains(&q))
                        .count();
                    let n_inst = app.dash.inst.len();
                    let cnt_tip = format!("当前总览共 {} 个模块实例；列表显示 {} / {} 个内置模板", n_inst, shown, dash::TEMPLATES.len());
                    let cnt_txt = format!("{}/{}", shown, dash::TEMPLATES.len());
                    let cnt_col = if shown == 0 { col.warn() } else if !q.is_empty() && shown < dash::TEMPLATES.len() { col.accent } else { col.muted };
                    egui::Frame::new()
                        .fill(pt::a(cnt_col, if col.dark { 0.13 } else { 0.08 }))
                        .stroke(Stroke::new(1.0, pt::a(cnt_col, if col.dark { 0.32 } else { 0.22 })))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(7, 1))
                        .show(ui, |ui| {
                            ui.label(RichText::new(&cnt_txt).size(10.8).strong().color(cnt_col).monospace()).on_hover_text(cnt_tip);
                        });
                });
                ui.add_space(5.0);
                // 预设
                let (pr, _) = ui.allocate_exact_size(Vec2::new(w, 16.0), Sense::hover());
                pt::tl(ui.painter(), "快速预设", pr.min.x, pr.center().y, 11.5, true, col.ink);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                    for ps in dash::PRESETS.iter() {
                        let on = app.dash.preset == ps.id;
                        let p2 = ui.painter().clone();
                        let f = pt::bold_font(11.0);
                        let tw = pt::tw(&p2, ps.name, &f);
                        // v0.2.501：预设胶囊追加模块数（右侧小号等宽数字），不用悬浮即可判断预设规模。
                        let cnt_f = pt::mono_font(9.2);
                        let cnt_txt = format!("{}", ps.modules.len());
                        let cnt_w = pt::tw(&p2, &cnt_txt, &cnt_f);
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(tw + cnt_w + 30.0, 26.0), Sense::click());
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        // v0.2.435：预设胶囊改为强调色淡染滑块 + 投影 + 顶部高光。
                        // v0.2.499：玻璃化 —— 选中柔光 + 上沿强调色渐隐 + 渐隐顶部高光；悬停轻投影。
                        let pdark = col.dark;
                        let bg = if on {
                            pt::mix(col.surface, col.accent, if pdark { 0.22 } else { 0.12 })
                        } else if resp.hovered() {
                            pt::mix(col.surface, col.accent, if pdark { 0.12 } else { 0.07 })
                        } else {
                            pt::mix(col.surface, col.ink, if pdark { 0.04 } else { 0.022 })
                        };
                        let bd = if on { pt::a(col.accent, if pdark { 0.58 } else { 0.48 }) } else if resp.hovered() { pt::a(col.accent, 0.30) } else { pt::a(col.border, 0.9) };
                        if on {
                            pt::glow(&p2, rect, 9, col.accent, if pdark { 0.22 } else { 0.14 }, 8);
                            pt::shadow(&p2, rect, 9, [0, 1], 4, Color32::from_rgba_unmultiplied(15, 23, 42, if pdark { 70 } else { 24 }));
                        } else if resp.hovered() {
                            pt::shadow(&p2, rect, 9, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if pdark { 34 } else { 10 }));
                        }
                        pt::boxed(&p2, rect, 9, bg, Stroke::new(1.0, bd));
                        if on {
                            pt::grad_rect_v(&p2, rect.shrink2(Vec2::new(5.0, 2.0)), pt::a(col.accent, if pdark { 0.15 } else { 0.08 }), pt::a(col.accent, 0.0));
                        }
                        if on || resp.hovered() {
                            pt::top_hl(&p2, rect, 9, pdark, if on { 1.05 } else { 0.75 });
                        }
                        if on {
                            let tick = Rect::from_min_size(Pos2::new(rect.min.x + 3.0, rect.center().y - 6.5), Vec2::new(2.0, 13.0));
                            pt::glow(&p2, tick, 1, col.accent, if pdark { 0.46 } else { 0.30 }, 4);
                            p2.rect_filled(tick, CornerRadius::same(1), col.accent);
                        }
                        let name_x = rect.min.x + 12.0;
                        p2.text(Pos2::new(name_x, rect.center().y), Align2::LEFT_CENTER, ps.name, f, if on { col.accent } else { col.ink });
                        p2.text(
                            Pos2::new(rect.max.x - 9.0, rect.center().y + 0.3),
                            Align2::RIGHT_CENTER,
                            &cnt_txt,
                            cnt_f,
                            if on { pt::a(col.accent, if pdark { 0.72 } else { 0.68 }) } else { pt::a(col.muted, 0.82) },
                        );
                        // v0.2.480：预设悬停补充模块数与当前态说明。
                        let ps_tip = format!(
                            "{}\n{} · 预设包含 {} 个模块{}",
                            ps.desc,
                            ps.name,
                            ps.modules.len(),
                            if on { "（当前正在使用）" } else { "；点击切换会保留已有实例的标题 / 动效 / 视图模式" }
                        );
                        if resp.on_hover_text(ps_tip).clicked() {
                            if app.dash.preset != ps.id {
                                app.dash.apply_preset(ps.id);
                                app.ov_drag = None;
                                app.ov_menu = None;
                                dirty = true;
                            }
                        }
                    }
                });
                ui.add_space(4.0);
                let (dr, _) = ui.allocate_exact_size(Vec2::new(w, 3.0), Sense::hover());
                // v0.2.499：分隔线两端渐隐 + 左侧强调色短段带柔光。
                {
                    let dg = ui.painter();
                    pt::grad_rect_h(dg, Rect::from_min_size(Pos2::new(dr.min.x, dr.min.y), Vec2::new(dr.width() * 0.5, 1.0)), pt::a(col.accent, 0.55), pt::a(col.border, 0.55));
                    pt::grad_rect_h(dg, Rect::from_min_size(Pos2::new(dr.center().x, dr.min.y), Vec2::new(dr.width() * 0.5, 1.0)), pt::a(col.border, 0.55), pt::a(col.border, 0.0));
                    dg.hline(egui::Rangef::new(dr.min.x + 5.0, dr.max.x), dr.min.y + 1.5, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 14 } else { 60 })));
                    let accent_dash = Rect::from_min_size(Pos2::new(dr.min.x, dr.min.y - 0.5), Vec2::new(22.0, 1.5));
                    pt::glow(dg, accent_dash, 1, col.accent, if col.dark { 0.45 } else { 0.30 }, 4);
                    dg.rect_filled(accent_dash, CornerRadius::same(1), pt::a(col.accent, 0.78));
                }
                ui.add_space(1.0);
                // 模板列表（v0.2.480：按搜索词过滤；每行右侧显示实例计数徽章）
                let mut shown_rows = 0usize;
                for t in dash::TEMPLATES.iter() {
                    if !q.is_empty()
                        && !t.id.to_lowercase().contains(&q)
                        && !t.title.to_lowercase().contains(&q)
                        && !t.desc.to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    shown_rows += 1;
                    let on = app.dash.has(t.id);
                    let cnt = app.dash.inst_count(t.id);
                    let keys = app.dash.inst_keys(t.id);
                    let at_cap = cnt >= dash::MAX_INST;
                    let key_list = if keys.is_empty() { "无".to_string() } else { keys.join("、") };
                    let row_tip = if on {
                        format!(
                            "{} — {}\n实例 {} 个（{}，上限 {}）\n点击隐藏该模板的全部实例；点「＋」可再加一个副本",
                            t.title, t.desc, cnt, key_list, dash::MAX_INST
                        )
                    } else {
                        format!("{} — {}\n当前未显示；点击显示该模块（默认 1 个实例），或点「＋」直接添加副本", t.title, t.desc)
                    };
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::hover());
                    let resp = resp.on_hover_text(row_tip);
                    let hov = resp.hovered();
                    // v0.2.499：列表行玻璃态 —— 悬停淡染 + 顶部柔光 + 投影 + 内描边 + 渐隐顶高光；开启态左侧刻度 + 淡染底。
                    if hov {
                        let rp0 = ui.painter();
                        let dark = col.dark;
                        pt::glow(rp0, rect, 10, col.accent, if dark { 0.12 } else { 0.08 }, 8);
                        pt::shadow(rp0, rect, 10, [0, 2], 8, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 40 } else { 14 }));
                        pt::shadow(rp0, rect, 10, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 32 } else { 10 }));
                        pt::boxed(rp0, rect, 10, pt::mix(col.surface, col.accent, if dark { 0.085 } else { 0.052 }), Stroke::new(1.0, pt::a(col.accent, if dark { 0.34 } else { 0.24 })));
                        pt::grad_rect_h(rp0, Rect::from_min_size(rect.min + Vec2::new(1.5, 1.5), Vec2::new(rect.width() * 0.5 - 1.5, rect.height() - 3.0)), pt::a(col.accent, if dark { 0.08 } else { 0.05 }), pt::a(col.accent, 0.0));
                        pt::top_hl(rp0, rect, 10, dark, 0.9);
                        let tick = Rect::from_min_size(Pos2::new(rect.min.x + 2.5, rect.center().y - 6.0), Vec2::new(2.0, 12.0));
                        pt::glow(rp0, tick, 1, col.accent, if dark { 0.45 } else { 0.28 }, 4);
                        rp0.rect_filled(tick, CornerRadius::same(1), pt::a(col.accent, 0.82));
                    } else if on {
                        let rp0 = ui.painter();
                        let dark = col.dark;
                        pt::boxed(rp0, rect, 10, pt::a(col.accent, if dark { 0.055 } else { 0.034 }), Stroke::new(1.0, pt::a(col.accent, if dark { 0.14 } else { 0.10 })));
                        pt::top_hl(rp0, rect, 10, dark, 0.55);
                        rp0.rect_filled(Rect::from_min_size(Pos2::new(rect.min.x + 2.5, rect.center().y - 5.0), Vec2::new(2.0, 10.0)), CornerRadius::same(1), pt::a(col.accent, if dark { 0.55 } else { 0.42 }));
                    }
                    let cb = Rect::from_center_size(Pos2::new(rect.min.x + 14.0, rect.center().y), Vec2::splat(15.0));
                    let cb_tip = if on {
                        format!("取消勾选：移除「{}」的全部 {} 个实例", t.title, cnt)
                    } else {
                        format!("勾选：显示「{}」（默认 1 个实例）", t.title)
                    };
                    let cr = ui.interact(cb, egui::Id::new(("rg_mod_cb", t.id)), Sense::click()).on_hover_text(cb_tip);
                    if cr.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let bg = if on { col.accent } else { pt::mix(col.surface, col.ink, if col.dark { 0.05 } else { 0.028 }) };
                    if on {
                        pt::glow(ui.painter(), cb, 6, col.accent, if col.dark { 0.30 } else { 0.18 }, 7);
                        pt::shadow(ui.painter(), cb, 6, [0, 2], 6, pt::a(col.accent, if col.dark { 0.38 } else { 0.24 }));
                        pt::grad_rect_v(ui.painter(), Rect::from_min_size(cb.min + Vec2::new(2.0, 1.5), Vec2::new(cb.width() - 4.0, cb.height() * 0.5 - 1.5)), Color32::from_white_alpha(if col.dark { 34 } else { 64 }), Color32::TRANSPARENT);
                    }
                    let cbd = if on {
                        pt::a(col.accent, 1.0)
                    } else if cr.hovered() || hov {
                        pt::a(col.accent, 0.66)
                    } else {
                        pt::a(col.muted, 0.62)
                    };
                    pt::boxed(ui.painter(), cb, 6, bg, Stroke::new(1.2, cbd));
                    pt::top_hl(ui.painter(), cb, 6, col.dark, if on { 0.95 } else { 0.60 });
                    if on {
                        ui.painter().line_segment([Pos2::new(cb.min.x + 3.5, cb.center().y), Pos2::new(cb.min.x + 6.5, cb.center().y + 3.0)], Stroke::new(1.8, Color32::WHITE));
                        ui.painter().line_segment([Pos2::new(cb.min.x + 6.5, cb.center().y + 3.0), Pos2::new(cb.max.x - 3.0, cb.min.y + 4.0)], Stroke::new(1.8, Color32::WHITE));
                    }
                    let badge_w = if cnt > 0 { 34.0 } else { 0.0 };
                    let tt = Rect::from_min_size(Pos2::new(rect.min.x + 30.0, rect.min.y), Vec2::new(rect.width() - 70.0 - badge_w, 30.0));
                    let tr = ui.interact(tt, egui::Id::new(("rg_mod_t", t.id)), Sense::click()).on_hover_text(format!(
                        "{} — {}\n当前实例 {} 个{}；点击切换显示 / 隐藏",
                        t.title,
                        t.desc,
                        cnt,
                        if on { "" } else { "（未显示）" }
                    ));
                    if tr.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    pt::tl(ui.painter(), t.title, rect.min.x + 30.0, rect.center().y, 12.0, on, col.ink);
                    let tw = pt::tw(ui.painter(), t.title, &pt::bold_font(12.0));
                    let desc_x = rect.min.x + 30.0 + tw + 8.0;
                    let desc_max = rect.max.x - 30.0 - badge_w - 8.0;
                    let desc_room = (desc_max - desc_x).max(0.0);
                    // v0.2.501：说明文字改为按剩余宽度裁剪并补省略号（此前是硬截断，末尾字符被切半）。
                    let desc_txt = if desc_room < 24.0 {
                        String::new()
                    } else {
                        let df = pt::ui_font(10.5);
                        let cut = t.desc.chars().take(40).collect::<String>();
                        super::ov::fit_text(ui.painter(), &cut, desc_room, &df)
                    };
                    if !desc_txt.is_empty() {
                        pt::tl(ui.painter(), &desc_txt, desc_x, rect.center().y, 10.5, false, col.muted);
                    }
                    // v0.2.480：实例计数徽章（仅在已显示时出现；副本 ≥2 时高亮强调色）。
                    if cnt > 0 {
                        let bx = rect.max.x - 30.0 - badge_w;
                        let brc = Rect::from_min_size(Pos2::new(bx, rect.center().y - 9.0), Vec2::new(badge_w, 18.0));
                        let multi = cnt > 1;
                        let bc = if multi { col.accent } else { col.muted };
                        let btip = format!("已显示 {} 个实例：{}（上限 {}）", cnt, key_list, dash::MAX_INST);
                        let bresp = ui.interact(brc, egui::Id::new(("rg_mod_cnt", t.id)), Sense::hover()).on_hover_text(btip);
                        // v0.2.499：实例计数徽章玻璃化 —— 投影 + 渐变底 + 顶高光；多副本时强调色柔光。
                        if multi {
                            pt::glow(ui.painter(), brc, 6, col.accent, if col.dark { 0.20 } else { 0.12 }, 6);
                        }
                        pt::shadow(ui.painter(), brc, 6, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if col.dark { 34.0 } else { 10.0 }));
                        pt::boxed(ui.painter(), brc, 6, pt::a(bc, if multi { if col.dark { 0.20 } else { 0.12 } } else if col.dark { 0.10 } else { 0.06 }), Stroke::new(1.0, pt::a(bc, if multi { 0.50 } else { 0.28 })));
                        pt::grad_rect_v(ui.painter(), brc.shrink2(Vec2::new(2.5, 1.5)), pt::a(bc, if multi { if col.dark { 0.10 } else { 0.06 } } else { 0.0 }), pt::a(bc, 0.0));
                        pt::top_hl(ui.painter(), brc, 6, col.dark, 0.8);
                        if bresp.hovered() {
                            ui.painter().rect_stroke(brc.expand(1.5), CornerRadius::same(7), Stroke::new(1.0, pt::a(col.accent, 0.30)), StrokeKind::Inside);
                        }
                        let btxt = format!("×{}", cnt);
                        p_text_c(ui.painter(), &btxt, brc.center(), 10.5, multi, if multi { col.accent } else { col.muted });
                    }
                    let plus = Rect::from_min_size(Pos2::new(rect.max.x - 26.0, rect.center().y - 11.0), Vec2::new(24.0, 22.0));
                    // v0.2.480：「＋」带上限说明；达到 MAX_INST 后禁用（变淡、不响应点击）。
                    let plus_tip = if at_cap {
                        format!("「{}」已达上限 {} 个实例；如需更多请先隐藏或移除部分副本", t.title, dash::MAX_INST)
                    } else {
                        format!("添加一个「{}」的副本实例（当前 {} 个，最多 {} 个）", t.title, cnt, dash::MAX_INST)
                    };
                    let pr = ui.interact(plus, egui::Id::new(("rg_mod_add", t.id)), Sense::click()).on_hover_text(plus_tip);
                    let pr_hot = pr.hovered() && !at_cap;
                    if pr_hot {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        // v0.2.499：悬停「＋」玻璃化 —— 柔光 + 投影 + 渐变底 + 顶高光。
                        pt::glow(ui.painter(), plus, 7, col.accent, if col.dark { 0.22 } else { 0.14 }, 7);
                        pt::shadow(ui.painter(), plus, 7, [0, 1], 4, Color32::from_rgba_unmultiplied(15, 23, 42, if col.dark { 40 } else { 14 }));
                        pt::boxed(ui.painter(), plus, 7, pt::mix(col.surface, col.accent, if col.dark { 0.14 } else { 0.09 }), Stroke::new(1.0, pt::a(col.accent, if col.dark { 0.42 } else { 0.30 })));
                        pt::grad_rect_v(ui.painter(), plus.shrink2(Vec2::new(3.0, 2.0)), pt::a(col.accent, if col.dark { 0.12 } else { 0.07 }), pt::a(col.accent, 0.0));
                        pt::top_hl(ui.painter(), plus, 7, col.dark, 0.85);
                    } else if at_cap {
                        pt::boxed(ui.painter(), plus, 7, pt::mix(col.surface, col.ink, if col.dark { 0.025 } else { 0.015 }), Stroke::new(1.0, pt::a(col.border, 0.70)));
                    } else {
                        ui.painter().rect_stroke(plus, CornerRadius::same(7), Stroke::new(1.0, pt::a(col.border, 0.55)), StrokeKind::Inside);
                    }
                    let rp = ui.painter();
                    let c = plus.center();
                    let plus_col = if at_cap { pt::a(col.muted, 0.45) } else if pr_hot { col.ink } else { col.muted };
                    rp.line_segment([Pos2::new(c.x - 4.0, c.y), Pos2::new(c.x + 4.0, c.y)], Stroke::new(1.5, plus_col));
                    rp.line_segment([Pos2::new(c.x, c.y - 4.0), Pos2::new(c.x, c.y + 4.0)], Stroke::new(1.5, plus_col));
                    if cr.clicked() || tr.clicked() {
                        app.dash.toggle_tpl(t.id, !on);
                        app.ov_drag = None;
                        app.rename_key = None;
                        dirty = true;
                    }
                    if pr.clicked() && !at_cap {
                        let _ = app.dash.add_instance(t.id);
                        app.ov_drag = None;
                        dirty = true;
                    }
                }
                // v0.2.480：搜索无匹配时的空态提示；v0.2.499：玻璃空态卡（虚线感渐隐底 + 发光信标 + 主副文案）。
                if shown_rows == 0 {
                    let (er, _) = ui.allocate_exact_size(Vec2::new(w, 56.0), Sense::hover());
                    let empty_txt = format!("没有匹配「{}」的模块模板", app.dash.filter.trim());
                    let box_r = er.shrink2(Vec2::new(0.0, 4.0));
                    let ep = ui.painter();
                    let dark = col.dark;
                    pt::shadow(ep, box_r, 9, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 28.0 } else { 8.0 }));
                    pt::boxed(ep, box_r, 9, pt::mix(col.surface, col.ink, if dark { 0.045 } else { 0.024 }), Stroke::new(1.0, pt::a(col.border, 0.72)));
                    pt::grad_rect_v(ep, box_r.shrink2(Vec2::new(5.0, 2.0)), pt::a(col.accent, if dark { 0.07 } else { 0.04 }), pt::a(col.accent, 0.0));
                    pt::top_hl(ep, box_r, 9, dark, 0.75);
                    let bc = Pos2::new(box_r.min.x + 17.0, box_r.center().y);
                    ep.circle_filled(bc, 9.0, pt::a(col.accent, if dark { 0.14 } else { 0.09 }));
                    ep.circle_stroke(bc, 9.0, Stroke::new(1.0, pt::a(col.accent, if dark { 0.34 } else { 0.24 })));
                    pt::icon(ep, Rect::from_center_size(bc, Vec2::splat(10.0)), Icon::Search, col.accent, 1.5);
                    pt::tl(ep, &empty_txt, er.min.x + 32.0, box_r.min.y + 15.0, 11.5, false, pt::mix(col.ink, col.muted, 0.25));
                    pt::tl(ep, "试试「趋势」「健康」「成本」「签到」等关键词，或点上方 × 清空搜索", er.min.x + 32.0, box_r.min.y + 33.0, 10.5, false, pt::a(col.muted, 0.86));
                }
                ui.add_space(4.0);
                let (dr2, _) = ui.allocate_exact_size(Vec2::new(w, 3.0), Sense::hover());
                // v0.2.499：底部分隔线两端渐隐 + 左侧强调色短段带柔光。
                {
                    let dg = ui.painter();
                    pt::grad_rect_h(dg, Rect::from_min_size(Pos2::new(dr2.min.x, dr2.min.y), Vec2::new(dr2.width() * 0.5, 1.0)), pt::a(col.accent, 0.55), pt::a(col.border, 0.55));
                    pt::grad_rect_h(dg, Rect::from_min_size(Pos2::new(dr2.center().x, dr2.min.y), Vec2::new(dr2.width() * 0.5, 1.0)), pt::a(col.border, 0.55), pt::a(col.border, 0.0));
                    dg.hline(egui::Rangef::new(dr2.min.x + 5.0, dr2.max.x), dr2.min.y + 1.5, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 14 } else { 60 })));
                    let accent_dash = Rect::from_min_size(Pos2::new(dr2.min.x, dr2.min.y - 0.5), Vec2::new(22.0, 1.5));
                    pt::glow(dg, accent_dash, 1, col.accent, if col.dark { 0.45 } else { 0.30 }, 4);
                    dg.rect_filled(accent_dash, CornerRadius::same(1), pt::a(col.accent, 0.78));
                }
                ui.add_space(3.0);
                // 底部操作
                let bw = (w - 10.0) / 2.0;
                let mut acts: Vec<(&str, Rect, egui::Id)> = Vec::new();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 0.0);
                    let (b1, r1) = ui.allocate_exact_size(Vec2::new(bw, 28.0), Sense::click());
                    let r1 = r1.on_hover_text("重置布局：恢复默认的模块排列与尺寸");
                    acts.push(("重置布局", b1, r1.id));
                    if r1.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let hov1 = r1.hovered();
                    let dark = col.dark;
                    // v0.2.499：底部操作按钮玻璃化 —— 悬停柔光 + 双层投影 + 渐变底 + 渐隐顶高光。
                    if hov1 {
                        pt::glow(ui.painter(), b1, 10, col.accent, if dark { 0.16 } else { 0.10 }, 8);
                        pt::shadow(ui.painter(), b1, 10, [0, 2], 6, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 48 } else { 18 }));
                    }
                    pt::shadow(ui.painter(), b1, 10, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 30 } else { 10 }));
                    pt::boxed(ui.painter(), b1, 10, pt::mix(col.surface, col.ink, if dark { 0.05 } else { 0.028 }), Stroke::new(1.0, if hov1 { pt::a(col.accent, 0.40) } else { pt::a(col.border, 0.95) }));
                    if hov1 {
                        pt::grad_rect_v(ui.painter(), b1.shrink2(Vec2::new(5.0, 2.0)), pt::a(col.accent, if dark { 0.11 } else { 0.065 }), pt::a(col.accent, 0.0));
                    } else {
                        pt::grad_rect_v(ui.painter(), b1.shrink2(Vec2::new(5.0, 2.0)), Color32::from_white_alpha(if dark { 8 } else { 40 }), Color32::TRANSPARENT);
                    }
                    pt::top_hl(ui.painter(), b1, 10, dark, if hov1 { 0.95 } else { 0.65 });
                    p_text_c(ui.painter(), "重置布局", b1.center(), 11.5, hov1, if hov1 { col.ink } else { pt::mix(col.muted, col.ink, 0.15) });
                    if r1.clicked() {
                        app.dash.reset_layout();
                        app.ov_drag = None;
                        dirty = true;
                    }
                    let (b2, r2) = ui.allocate_exact_size(Vec2::new(bw, 28.0), Sense::click());
                    if r2.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let locked = app.dash.locked;
                    let r2 = r2.on_hover_text(if locked { "解锁拖拽与缩放：允许重新拖动和调整总览卡片" } else { "锁定拖拽与缩放：禁止拖动和调整总览卡片，防误触" });
                    let hov2 = r2.hovered();
                    // v0.2.499：锁定态为强调色玻璃主按钮（柔光 + 渐变底 + 顶高光）；未锁定悬停态加柔光与抗投影。
                    if locked {
                        pt::glow(ui.painter(), b2, 10, col.accent, if dark { 0.24 } else { 0.15 }, 9);
                        pt::shadow(ui.painter(), b2, 10, [0, 2], 8, pt::a(col.accent, if dark { 0.30 } else { 0.18 }));
                    } else if hov2 {
                        pt::glow(ui.painter(), b2, 10, col.accent, if dark { 0.16 } else { 0.10 }, 8);
                        pt::shadow(ui.painter(), b2, 10, [0, 2], 6, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 48 } else { 18 }));
                    }
                    pt::shadow(ui.painter(), b2, 10, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 30 } else { 10 }));
                    let b2_fill = if locked { col.accent_soft(if dark { 52 } else { 34 }) } else if hov2 { pt::mix(col.surface, col.accent, if dark { 0.10 } else { 0.06 }) } else { pt::mix(col.surface, col.ink, if dark { 0.05 } else { 0.028 }) };
                    pt::boxed(ui.painter(), b2, 10, b2_fill, Stroke::new(1.0, if locked { pt::a(col.accent, if dark { 0.58 } else { 0.48 }) } else if hov2 { pt::a(col.accent, 0.40) } else { pt::a(col.border, 0.95) }));
                    if locked {
                        pt::grad_rect_v(ui.painter(), b2.shrink2(Vec2::new(5.0, 2.0)), pt::a(col.accent, if dark { 0.20 } else { 0.11 }), pt::a(col.accent, 0.0));
                    } else if hov2 {
                        pt::grad_rect_v(ui.painter(), b2.shrink2(Vec2::new(5.0, 2.0)), pt::a(col.accent, if dark { 0.11 } else { 0.065 }), pt::a(col.accent, 0.0));
                    } else {
                        pt::grad_rect_v(ui.painter(), b2.shrink2(Vec2::new(5.0, 2.0)), Color32::from_white_alpha(if dark { 8 } else { 40 }), Color32::TRANSPARENT);
                    }
                    pt::top_hl(ui.painter(), b2, 10, dark, if locked { 1.1 } else if hov2 { 0.95 } else { 0.65 });
                    p_text_c(ui.painter(), if locked { "解锁拖拽与缩放" } else { "锁定拖拽与缩放" }, b2.center(), 11.5, locked || hov2, if locked { col.accent } else if hov2 { col.ink } else { pt::mix(col.muted, col.ink, 0.15) });
                    if r2.clicked() {
                        app.dash.locked = !locked;
                        app.ov_drag = None;
                        dirty = true;
                    }
                });
                let _ = acts;
            });
            glass_shell(ui, slots, inner.response.rect, col);
        });
    if dirty {
        app.save_prefs();
    }
    if close || outside(ctx, anchor, area.response.rect) {
        app.mod_panel = false;
    }
}

fn p_text_c(p: &Painter, s: &str, c: Pos2, size: f32, bold: bool, color: Color32) {
    p.text(c, Align2::CENTER_CENTER, s, if bold { pt::bold_font(size) } else { pt::ui_font(size) }, color);
}

fn menu(app: &mut NativeApp, ctx: &egui::Context, col: &Colors, pos: Pos2, anchor: Option<Rect>, key: &str, kind: &str) {
    let width = if kind == "fx" { 260.0 } else { 170.0 };
    let mut close = false;
    let mut dirty = false;
    let motion = app.motion.clone();
    let area = egui::Area::new(egui::Id::new("rg_ov_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let shell_p = ui.painter().clone();
            let slots = [shell_p.add(egui::Shape::Noop), shell_p.add(egui::Shape::Noop)];
            let inner = panel_frame(col).show(ui, |ui| {
                ui.set_width(width);
                let dark = col.dark;
                if kind == "mode" {
                    let modes: Vec<&'static str> = app.dash.inst.iter().find(|i| i.key == key).and_then(|i| dash::tpl(&i.tpl)).map(|t| t.modes.to_vec()).unwrap_or_default();
                    let cur = app.dash.inst.iter().find(|i| i.key == key).map(|i| i.eff_mode()).unwrap_or_default();
                    let (hr, hr_resp) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
                    // v0.2.499：菜单标题竖条加柔光晕；选中行改玻璃态（柔光 + 渐隐底 + 顶高光 + 发光刻度），悬停行加顶高光。
                    let hbar = Rect::from_min_size(Pos2::new(hr.min.x, hr.center().y - 6.0), Vec2::new(3.0, 12.0));
                    pt::glow(ui.painter(), hbar, 1, col.accent, if dark { 0.50 } else { 0.34 }, 5);
                    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 3.0, hr.center().y - 9.5), Vec2::new(9.0, 19.0)), CornerRadius::same(5), col.accent_soft(if dark { 22 } else { 16 }));
                    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 1.0, hr.center().y - 7.5), Vec2::new(5.0, 15.0)), CornerRadius::same(3), col.accent_soft(if dark { 40 } else { 30 }));
                    ui.painter().rect_filled(hbar, CornerRadius::same(2), col.accent);
                    pt::tl(ui.painter(), "图表 / 内容视图", hr.min.x + 12.0, hr.center().y, 12.0, true, col.ink);
                    let _ = hr_resp.on_hover_text("该模块支持的展示视图：选择后立即切换并记住");
                    for m in modes {
                        let on = cur == m;
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click());
                        let resp = resp.on_hover_text(if on {
                            format!("当前视图：{}（已选中）", dash::mode_label(m))
                        } else {
                            format!("切换到「{}」视图：立即应用并关闭菜单", dash::mode_label(m))
                        });
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if on {
                            let mp = ui.painter();
                            pt::glow(mp, r, 9, col.accent, if dark { 0.24 } else { 0.15 }, 9);
                            pt::shadow(mp, r, 9, [0, 1], 6, pt::a(col.accent, if dark { 0.28 } else { 0.18 }));
                            pt::boxed(mp, r, 9, pt::mix(if dark { col.elevated } else { col.surface }, col.accent, if dark { 0.24 } else { 0.13 }), Stroke::new(1.0, pt::a(col.accent, if dark { 0.50 } else { 0.40 })));
                            pt::grad_rect_v(mp, r.shrink2(Vec2::new(4.0, 2.0)), pt::a(col.accent, if dark { 0.16 } else { 0.09 }), pt::a(col.accent, 0.0));
                            pt::top_hl(mp, r, 9, dark, 1.05);
                            let tick = Rect::from_min_size(Pos2::new(r.min.x + 3.0, r.center().y - 9.0), Vec2::new(3.0, 18.0));
                            pt::glow(mp, tick, 1, col.accent, if dark { 0.50 } else { 0.32 }, 4);
                            mp.rect_filled(tick, CornerRadius::same(2), col.accent);
                        } else if resp.hovered() {
                            // v0.2.501：悬停行补齐柔光 + 渐隐底 + 发光刻度 + 顶高光，与选中行同一玻璃语言但更克制。
                            let mp = ui.painter();
                            let hr2 = r.expand2(Vec2::new(0.0, 1.0));
                            pt::glow(mp, hr2, 9, col.accent, if dark { 0.12 } else { 0.08 }, 8);
                            pt::shadow(mp, hr2, 9, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 36 } else { 12 }));
                            pt::boxed(mp, hr2, 9, pt::mix(col.surface, col.accent, if dark { 0.12 } else { 0.08 }), Stroke::new(1.0, pt::a(col.accent, 0.32)));
                            pt::grad_rect_h(mp, Rect::from_min_size(hr2.min + Vec2::new(1.5, 1.5), Vec2::new(hr2.width() * 0.55 - 1.5, hr2.height() - 3.0)), pt::a(col.accent, if dark { 0.10 } else { 0.06 }), pt::a(col.accent, 0.0));
                            pt::top_hl(mp, hr2, 9, dark, 0.8);
                            let htick = Rect::from_min_size(Pos2::new(hr2.min.x + 3.0, hr2.center().y - 6.0), Vec2::new(2.5, 12.0));
                            pt::glow(mp, htick, 1, col.accent, if dark { 0.40 } else { 0.24 }, 4);
                            mp.rect_filled(htick, CornerRadius::same(1), pt::a(col.accent, 0.68));
                        }
                        pt::tl(
                            ui.painter(),
                            dash::mode_label(m),
                            r.min.x + 12.0,
                            r.center().y,
                            12.0,
                            on || resp.hovered(),
                            if on { col.accent } else if resp.hovered() { pt::mix(col.ink, col.accent, 0.38) } else { col.ink },
                        );
                        if let Some(t) = dash::tpl(&app.dash.inst.iter().find(|i| i.key == key).map(|i| i.tpl.clone()).unwrap_or_default()) {
                            let _ = t;
                        }
                        if on {
                            let c = Pos2::new(r.max.x - 16.0, r.center().y);
                            ui.painter().line_segment([Pos2::new(c.x - 4.0, c.y), Pos2::new(c.x - 1.0, c.y + 3.0)], Stroke::new(1.6, col.accent));
                            ui.painter().line_segment([Pos2::new(c.x - 1.0, c.y + 3.0), Pos2::new(c.x + 4.0, c.y - 3.0)], Stroke::new(1.6, col.accent));
                        }
                        if resp.clicked() {
                            if let Some(inst) = app.dash.inst.iter_mut().find(|i| i.key == key) {
                                inst.mode = m.to_string();
                            }
                            dirty = true;
                            close = true;
                        }
                    }
                } else {
                    let (hr, hr_resp) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
                    let hbar = Rect::from_min_size(Pos2::new(hr.min.x, hr.center().y - 6.0), Vec2::new(3.0, 12.0));
                    pt::glow(ui.painter(), hbar, 1, col.accent, if dark { 0.50 } else { 0.34 }, 5);
                    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 3.0, hr.center().y - 9.5), Vec2::new(9.0, 19.0)), CornerRadius::same(5), col.accent_soft(if dark { 22 } else { 16 }));
                    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 1.0, hr.center().y - 7.5), Vec2::new(5.0, 15.0)), CornerRadius::same(3), col.accent_soft(if dark { 40 } else { 30 }));
                    ui.painter().rect_filled(hbar, CornerRadius::same(2), col.accent);
                    pt::tl(ui.painter(), "此模块的动效", hr.min.x + 12.0, hr.center().y, 12.0, true, col.ink);
                    let _ = hr_resp.on_hover_text("仅作用于当前模块的动效开关，覆盖全局默认；修改后立即保存");
                    let Some(inst0) = app.dash.inst.iter().find(|i| i.key == key) else {
                        close = true;
                        return;
                    };
                    let states: Vec<(&'static str, bool)> = dash::FX.iter().map(|(id, _, _, _)| (*id, inst0.fx_on(&motion, id))).collect();
                    let disabled = !motion.enabled || motion.reduce_motion;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                        for ((id, name, desc, cost), (_, on)) in dash::FX.iter().zip(states.iter()) {
                            let dim = disabled || (motion.power_saver && *cost >= 3);
                            if chip(ui, col, name, desc, *cost, *on && !disabled, dim) {
                                if let Some(inst) = app.dash.inst.iter_mut().find(|i| i.key == key) {
                                    inst.toggle_fx(&motion, id);
                                }
                                dirty = true;
                            }
                        }
                    });
                    let (sr, sr_resp) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
                    let note = if disabled {
                        if motion.reduce_motion { "已开启「减少动效」，全部停用" } else { "界面动效已关闭" }
                    } else {
                        "● 越多的动效开销越大，省电模式下停用 ●●●"
                    };
                    let note_tip = if disabled {
                        if motion.reduce_motion {
                            "当前状态：已开启「减少动效」，该模块的全部动效被停用；可在「动效与性能」面板关闭后恢复"
                        } else {
                            "当前状态：界面动效总开关已关闭，该模块全部动效停用；可在「动效与性能」面板重新开启"
                        }
                    } else if motion.power_saver {
                        "当前状态：省电模式已开启，开销为 ●●● 的重动效在此模块中停用"
                    } else {
                        "圆点越多表示该动效开销越大（● 轻量 / ●● 中等 / ●●● 重动效）；省电模式下自动停用 ●●●"
                    };
                    // v0.2.499：脚注改为玻璃提示条（顶部发丝线 + 渐隐底 + 三层信标 + 顶高光）。
                    let nrect = Rect::from_min_size(Pos2::new(sr.min.x, sr.min.y + 1.0), Vec2::new(width, 20.0));
                    let np = ui.painter();
                    np.rect_filled(nrect, CornerRadius::same(7), pt::mix(col.surface, col.ink, if dark { 0.045 } else { 0.025 }));
                    pt::grad_rect_v(np, nrect.shrink2(Vec2::new(4.0, 1.5)), pt::a(col.accent, if disabled { 0.03 } else { 0.075 }), pt::a(col.accent, 0.0));
                    np.rect(nrect, CornerRadius::same(7), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.border, 0.62)), StrokeKind::Inside);
                    pt::top_hl(np, nrect, 7, dark, 0.65);
                    let ncx = Pos2::new(nrect.min.x + 11.0, nrect.center().y);
                    np.circle_filled(ncx, 4.6, pt::a(col.accent, if disabled { 0.12 } else { 0.20 }));
                    np.circle_stroke(ncx, 3.1, Stroke::new(1.0, pt::a(col.accent, if disabled { 0.24 } else { 0.42 })));
                    np.circle_filled(ncx, 1.9, pt::a(col.accent, if disabled { 0.45 } else { 0.86 }));
                    np.circle_filled(Pos2::new(ncx.x - 0.5, ncx.y - 0.5), 0.55, Color32::from_white_alpha(150));
                    pt::tl(np, note, nrect.min.x + 20.0, nrect.center().y, 10.0, false, pt::mix(col.muted, col.ink, 0.16));
                    let _ = sr_resp.on_hover_text(note_tip);
                }
            });
            glass_shell(ui, slots, inner.response.rect, col);
        });
    if dirty {
        app.save_prefs();
    }
    if close || outside(ctx, anchor, area.response.rect) {
        app.ov_menu = None;
    }
}

/// 绘制所有打开的总览浮层（在 `overview` 末尾调用）。
pub(super) fn draw(app: &mut NativeApp, ctx: &egui::Context, col: &Colors) {
    if !app.fx_panel && !app.mod_panel && app.ov_menu.is_none() {
        return;
    }
    let screen = ctx.content_rect();
    let anchor = app.ov_anchor;
    let pos_for = |w: f32, right_align: bool, fallback_x: f32| -> Pos2 {
        let a = anchor;
        let y = a.map(|r| r.max.y + 8.0).unwrap_or(screen.min.y + 120.0);
        let x = if right_align {
            a.map(|r| (r.max.x - w).max(screen.min.x + 12.0)).unwrap_or(fallback_x)
        } else {
            a.map(|r| r.min.x.min(screen.max.x - w - 12.0)).unwrap_or(fallback_x)
        };
        Pos2::new(x.max(screen.min.x + 12.0), y.min(screen.max.y - 80.0))
    };
    if app.mod_panel {
        let pos = pos_for(392.0, false, screen.min.x + 260.0 + 34.0);
        mod_panel(app, ctx, col, pos, anchor);
    } else if app.fx_panel {
        let pos = pos_for(368.0, true, screen.max.x - 420.0);
        fx_panel(app, ctx, col, pos, anchor);
    } else if let Some((key, kind)) = app.ov_menu.clone() {
        let w = if kind == "fx" { 260.0 } else { 170.0 };
        let pos = pos_for(w, true, screen.max.x - 320.0);
        menu(app, ctx, col, pos, anchor, &key, &kind);
    }
}

/// 浮层自身（面板 / 菜单）是否正在占用指针——供主网格避免穿透。
pub(super) fn any_open(app: &NativeApp) -> bool {
    app.fx_panel || app.mod_panel || app.ov_menu.is_some()
}

#[allow(dead_code)]
pub(super) fn _unused(_o: &OvOut) {}
