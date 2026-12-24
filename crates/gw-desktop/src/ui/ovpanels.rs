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
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::click());
    let resp = if sub.is_empty() {
        resp.on_hover_text(format!("点击切换「{}」", label))
    } else {
        resp.on_hover_text(format!("点击切换「{}」· {}", label, sub))
    };
    let p = ui.painter();
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        p.rect_filled(rect, CornerRadius::same(10), col.soft(60));
        p.rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, pt::a(col.accent, if col.dark { 0.22 } else { 0.16 })), StrokeKind::Inside);
    }
    let cy = rect.min.y + 15.0;
    pt::tl(p, label, rect.min.x + 4.0, cy, 12.5, true, col.ink);
    if !sub.is_empty() {
        pt::tl(p, sub, rect.min.x + 4.0, rect.min.y + 29.0, 10.5, false, col.muted);
    }
    let sw = Rect::from_min_size(Pos2::new(rect.max.x - 38.0, cy - 9.0), Vec2::new(34.0, 18.0));
    let t = ui.ctx().animate_bool_with_time(resp.id, on, 0.14).clamp(0.0, 1.0);
    let bg = pt::mix(pt::a(col.muted, 0.32), Tone::Green.c500(), t);
    pt::shadow(p, sw, 9, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if col.dark { 46 } else { 16 }));
    p.rect_filled(sw, CornerRadius::same(9), bg);
    p.hline(egui::Rangef::new(sw.min.x + 5.0, sw.max.x - 5.0), sw.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 24 } else { 56 })));
    let kx = sw.min.x + 9.0 + (sw.max.x - sw.min.x - 18.0) * t;
    p.circle_filled(Pos2::new(kx, sw.center().y), 7.0, Color32::WHITE);
    if t > 0.05 {
        p.circle_stroke(Pos2::new(kx, sw.center().y), 7.0, Stroke::new(0.8, pt::a(Tone::Green.c600(), 0.35 * t)));
    }
    resp.clicked()
}

fn chip(ui: &mut Ui, col: &Colors, label: &str, desc: &str, cost: u8, on: bool, dim: bool) -> bool {
    let f = pt::bold_font(11.0);
    let p = ui.painter().clone();
    let dots = "●".repeat(cost as usize) + &"○".repeat((3 - cost) as usize);
    let tw = pt::tw(&p, label, &f);
    let dw = pt::tw(&p, &dots, &pt::ui_font(8.0));
    let w = 12.0 + tw + 6.0 + dw + 8.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
    let tip = if desc.is_empty() {
        format!("{} · 开销 {} / 3（● 越多越耗性能）", label, cost)
    } else {
        format!("{} — {}\n开销 {} / 3（● 越多越耗性能）", label, desc, cost)
    };
    let resp = resp.on_hover_text(tip);
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let bg = if on { col.accent_soft(if col.dark { 52 } else { 34 }) } else if hov { col.hover() } else { pt::a(col.muted, if col.dark { 0.10 } else { 0.06 }) };
    let bd = if on { pt::a(col.accent, 0.55) } else { pt::a(col.border, 0.9) };
    let p = ui.painter();
    if on {
        pt::shadow(p, rect, 9, [0, 1], 4, pt::a(col.accent, if col.dark { 0.34 } else { 0.20 }));
    }
    pt::boxed(p, rect, 9, bg, Stroke::new(1.0, bd));
    if on {
        p.hline(egui::Rangef::new(rect.min.x + 6.0, rect.max.x - 6.0), rect.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 22 } else { 60 })));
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
    p.text(Pos2::new(rect.min.x + 12.0 + tw + 6.0, rect.center().y - 4.0), Align2::LEFT_CENTER, &dots, pt::ui_font(8.0), pt::a(fg, 0.75));
    resp.clicked()
}

fn panel_frame(col: &Colors) -> egui::Frame {
    // v0.2.435：浮层面板圆角 14 → 16，强调色混合描边，投影更深更柔（远层 [0,14] 模糊 36）。
    egui::Frame::new()
        .fill(col.surface)
        .stroke(Stroke::new(1.0, pt::mix(col.border, col.accent, if col.dark { 0.22 } else { 0.14 })))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(16))
        .shadow(egui::Shadow {
            offset: [0, 14],
            blur: 36,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(2, 6, 23, if col.dark { 130 } else { 44 }),
        })
}

fn fx_panel(app: &mut NativeApp, ctx: &egui::Context, col: &Colors, pos: Pos2, anchor: Option<Rect>) {
    let width = 368.0;
    let mut close = false;
    let area = egui::Area::new(egui::Id::new("rg_fx_panel"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            panel_frame(col).show(ui, |ui| {
                ui.set_width(width);
                let w = width;
                let p = ui.painter().clone();
                // v0.2.435：面板标题区重做 —— 光晕竖条 + 15 号标题 + 10.8 副标题。
                let (hr, _) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::hover());
                p.rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 3.0, hr.min.y + 0.5), Vec2::new(9.0, 21.0)), CornerRadius::same(5), col.accent_soft(if col.dark { 26 } else { 18 }));
                p.rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 1.0, hr.min.y + 2.5), Vec2::new(5.0, 17.0)), CornerRadius::same(3), col.accent_soft(if col.dark { 40 } else { 30 }));
                p.rect_filled(Rect::from_min_size(Pos2::new(hr.min.x, hr.min.y + 4.0), Vec2::new(3.0, 14.0)), CornerRadius::same(2), col.accent);
                pt::tl(&p, "动效与性能", hr.min.x + 12.0, hr.min.y + 11.0, 15.0, true, col.ink);
                pt::tl(&p, "全局开关 · 卡片右上角的动效按钮可逐块微调", hr.min.x + 12.0, hr.min.y + 28.0, 10.8, false, col.muted);
                let xr = Rect::from_min_size(Pos2::new(hr.max.x - 20.0, hr.min.y + 2.0), Vec2::splat(20.0));
                let xresp = ui.interact(xr, egui::Id::new("rg_fx_close"), Sense::click()).on_hover_text("关闭「动效与性能」面板");
                if xresp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter().rect_filled(xr, CornerRadius::same(6), col.soft(70));
                }
                pt::icon(ui.painter(), Rect::from_center_size(xr.center(), Vec2::splat(11.0)), Icon::X, col.muted, 1.5);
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
                let (dr, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
                ui.painter().hline(dr.x_range(), dr.center().y, Stroke::new(1.0, pt::a(col.border, 0.8)));
                ui.add_space(6.0);
                let (tr, tr_resp) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::hover());
                let _ = tr_resp.on_hover_text(format!(
                    "已开启 {} / {} 项默认动效：之后新添加的模块积木默认继承这些开关",
                    group_num(app.motion.defaults.len() as i64),
                    group_num(dash::FX.len() as i64)
                ));
                pt::tl(ui.painter(), "默认动效（新积木默认继承）", tr.min.x, tr.center().y, 11.5, true, col.ink);
                pt::tr(ui.painter(), &format!("{} / {} 开启", group_num(app.motion.defaults.len() as i64), group_num(dash::FX.len() as i64)), tr.max.x, tr.center().y, 10.5, false, col.muted);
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
                pt::tl(ui.painter(), note, sr.min.x, sr.center().y, 10.5, false, col.muted);
                if ch {
                    app.save_prefs();
                }
            });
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
            panel_frame(col).show(ui, |ui| {
                ui.set_width(width);
                let w = width;
                let p = ui.painter().clone();
                // v0.2.435：面板标题区重做 —— 光晕竖条 + 15 号标题 + 10.8 副标题。
                let (hr, _) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::hover());
                p.rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 3.0, hr.min.y + 0.5), Vec2::new(9.0, 21.0)), CornerRadius::same(5), col.accent_soft(if col.dark { 26 } else { 18 }));
                p.rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 1.0, hr.min.y + 2.5), Vec2::new(5.0, 17.0)), CornerRadius::same(3), col.accent_soft(if col.dark { 40 } else { 30 }));
                p.rect_filled(Rect::from_min_size(Pos2::new(hr.min.x, hr.min.y + 4.0), Vec2::new(3.0, 14.0)), CornerRadius::same(2), col.accent);
                pt::tl(&p, "模块管理", hr.min.x + 12.0, hr.min.y + 11.0, 15.0, true, col.ink);
                pt::tl(&p, "勾选显示内置模板；「＋」可添加同一模板的多个副本", hr.min.x + 12.0, hr.min.y + 28.0, 10.8, false, col.muted);
                let xr = Rect::from_min_size(Pos2::new(hr.max.x - 20.0, hr.min.y + 2.0), Vec2::splat(20.0));
                let xresp = ui.interact(xr, egui::Id::new("rg_mod_close"), Sense::click()).on_hover_text("关闭「模块管理」面板");
                if xresp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter().rect_filled(xr, CornerRadius::same(6), col.soft(70));
                }
                pt::icon(ui.painter(), Rect::from_center_size(xr.center(), Vec2::splat(11.0)), Icon::X, col.muted, 1.5);
                if xresp.clicked() {
                    close = true;
                }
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
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(tw + 20.0, 26.0), Sense::click());
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        // v0.2.435：预设胶囊改为强调色淡染滑块 + 投影 + 顶部高光。
                        let bg = if on {
                            pt::mix(col.surface, col.accent, if col.dark { 0.22 } else { 0.12 })
                        } else if resp.hovered() {
                            pt::mix(col.surface, col.accent, if col.dark { 0.12 } else { 0.07 })
                        } else {
                            pt::a(col.muted, 0.08)
                        };
                        let bd = if on { pt::a(col.accent, 0.55) } else if resp.hovered() { pt::a(col.accent, 0.25) } else { pt::a(col.border, 0.9) };
                        if on {
                            pt::shadow(ui.painter(), rect, 9, [0, 1], 4, Color32::from_rgba_unmultiplied(15, 23, 42, if col.dark { 70 } else { 24 }));
                        }
                        pt::boxed(ui.painter(), rect, 9, bg, Stroke::new(1.0, bd));
                        if on {
                            ui.painter().hline(egui::Rangef::new(rect.min.x + 7.0, rect.max.x - 7.0), rect.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 26 } else { 60 })));
                        }
                        p2.text(rect.center(), Align2::CENTER_CENTER, ps.name, f, if on { col.accent } else { col.ink });
                        if resp.on_hover_text(ps.desc).clicked() {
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
                let (dr, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
                ui.painter().hline(dr.x_range(), dr.center().y, Stroke::new(1.0, pt::a(col.border, 0.8)));
                ui.add_space(2.0);
                // 模板列表
                for t in dash::TEMPLATES.iter() {
                    let on = app.dash.has(t.id);
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::hover());
                    let resp = resp.on_hover_text(format!("{} — {}\n点击{}该模块", t.title, t.desc, if on { "隐藏" } else { "显示" }));
                    let hov = resp.hovered();
                    if hov {
                        ui.painter().rect_filled(rect, CornerRadius::same(10), col.soft(60));
                        ui.painter().rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, pt::a(col.accent, if col.dark { 0.22 } else { 0.16 })), StrokeKind::Inside);
                    }
                    let cb = Rect::from_center_size(Pos2::new(rect.min.x + 14.0, rect.center().y), Vec2::splat(15.0));
                    let cr = ui.interact(cb, egui::Id::new(("rg_mod_cb", t.id)), Sense::click()).on_hover_text(if on { "取消勾选：隐藏该模块" } else { "勾选：显示该模块" });
                    if cr.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let bg = if on { col.accent } else { Color32::TRANSPARENT };
                    if on {
                        pt::shadow(ui.painter(), cb, 6, [0, 1], 4, pt::a(col.accent, if col.dark { 0.40 } else { 0.26 }));
                    }
                    pt::boxed(ui.painter(), cb, 6, bg, Stroke::new(1.2, if on { col.accent } else { pt::a(col.muted, 0.7) }));
                    if on {
                        ui.painter().line_segment([Pos2::new(cb.min.x + 3.5, cb.center().y), Pos2::new(cb.min.x + 6.5, cb.center().y + 3.0)], Stroke::new(1.8, Color32::WHITE));
                        ui.painter().line_segment([Pos2::new(cb.min.x + 6.5, cb.center().y + 3.0), Pos2::new(cb.max.x - 3.0, cb.min.y + 4.0)], Stroke::new(1.8, Color32::WHITE));
                    }
                    let tt = Rect::from_min_size(Pos2::new(rect.min.x + 30.0, rect.min.y), Vec2::new(rect.width() - 70.0, 30.0));
                    let tr = ui.interact(tt, egui::Id::new(("rg_mod_t", t.id)), Sense::click()).on_hover_text(format!("{} — {}\n点击切换显示 / 隐藏", t.title, t.desc));
                    if tr.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    pt::tl(ui.painter(), t.title, rect.min.x + 30.0, rect.center().y, 12.0, on, col.ink);
                    let tw = pt::tw(ui.painter(), t.title, &pt::bold_font(12.0));
                    pt::tl(ui.painter(), t.desc, rect.min.x + 30.0 + tw + 8.0, rect.center().y, 10.5, false, col.muted);
                    let plus = Rect::from_min_size(Pos2::new(rect.max.x - 26.0, rect.center().y - 11.0), Vec2::new(24.0, 22.0));
                    let pr = ui.interact(plus, egui::Id::new(("rg_mod_add", t.id)), Sense::click()).on_hover_text(format!("添加一个「{}」的副本实例", t.title));
                    if pr.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        ui.painter().rect_filled(plus, CornerRadius::same(7), col.soft(80));
                        ui.painter().rect_stroke(plus, CornerRadius::same(7), Stroke::new(1.0, pt::a(col.accent, if col.dark { 0.24 } else { 0.18 })), StrokeKind::Inside);
                    }
                    let rp = ui.painter();
                    let c = plus.center();
                    rp.line_segment([Pos2::new(c.x - 4.0, c.y), Pos2::new(c.x + 4.0, c.y)], Stroke::new(1.5, if pr.hovered() { col.ink } else { col.muted }));
                    rp.line_segment([Pos2::new(c.x, c.y - 4.0), Pos2::new(c.x, c.y + 4.0)], Stroke::new(1.5, if pr.hovered() { col.ink } else { col.muted }));
                    if cr.clicked() || tr.clicked() {
                        app.dash.toggle_tpl(t.id, !on);
                        app.ov_drag = None;
                        app.rename_key = None;
                        dirty = true;
                    }
                    if pr.clicked() {
                        let _ = app.dash.add_instance(t.id);
                        app.ov_drag = None;
                        dirty = true;
                    }
                }
                ui.add_space(4.0);
                let (dr2, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
                ui.painter().hline(dr2.x_range(), dr2.center().y, Stroke::new(1.0, pt::a(col.border, 0.8)));
                ui.add_space(4.0);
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
                    if hov1 {
                        pt::shadow(ui.painter(), b1, 10, [0, 2], 6, Color32::from_rgba_unmultiplied(15, 23, 42, if col.dark { 48 } else { 18 }));
                    } else {
                        pt::shadow(ui.painter(), b1, 10, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if col.dark { 30 } else { 10 }));
                    }
                    pt::boxed(ui.painter(), b1, 10, if hov1 { col.hover() } else { pt::a(col.muted, 0.06) }, Stroke::new(1.0, if hov1 { pt::a(col.accent, 0.36) } else { pt::a(col.border, 0.95) }));
                    if hov1 {
                        ui.painter().hline(egui::Rangef::new(b1.min.x + 8.0, b1.max.x - 8.0), b1.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 18 } else { 60 })));
                    }
                    p_text_c(ui.painter(), "重置布局", b1.center(), 11.5, hov1, if hov1 { col.ink } else { col.muted });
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
                    if locked {
                        pt::shadow(ui.painter(), b2, 10, [0, 1], 5, pt::a(col.accent, if col.dark { 0.34 } else { 0.20 }));
                    } else if hov2 {
                        pt::shadow(ui.painter(), b2, 10, [0, 2], 6, Color32::from_rgba_unmultiplied(15, 23, 42, if col.dark { 48 } else { 18 }));
                    } else {
                        pt::shadow(ui.painter(), b2, 10, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if col.dark { 30 } else { 10 }));
                    }
                    pt::boxed(ui.painter(), b2, 10, if locked { col.accent_soft(if col.dark { 52 } else { 34 }) } else if hov2 { col.hover() } else { pt::a(col.muted, 0.06) }, Stroke::new(1.0, if locked { pt::a(col.accent, 0.55) } else if hov2 { pt::a(col.accent, 0.36) } else { pt::a(col.border, 0.95) }));
                    if locked || hov2 {
                        ui.painter().hline(egui::Rangef::new(b2.min.x + 8.0, b2.max.x - 8.0), b2.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 22 } else { 60 })));
                    }
                    p_text_c(ui.painter(), if locked { "解锁拖拽与缩放" } else { "锁定拖拽与缩放" }, b2.center(), 11.5, locked || hov2, if locked { col.accent } else if hov2 { col.ink } else { col.muted });
                    if r2.clicked() {
                        app.dash.locked = !locked;
                        app.ov_drag = None;
                        dirty = true;
                    }
                });
                let _ = acts;
            });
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
            panel_frame(col).show(ui, |ui| {
                ui.set_width(width);
                if kind == "mode" {
                    let modes: Vec<&'static str> = app.dash.inst.iter().find(|i| i.key == key).and_then(|i| dash::tpl(&i.tpl)).map(|t| t.modes.to_vec()).unwrap_or_default();
                    let cur = app.dash.inst.iter().find(|i| i.key == key).map(|i| i.eff_mode()).unwrap_or_default();
                    let (hr, hr_resp) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
                    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 3.0, hr.center().y - 9.5), Vec2::new(9.0, 19.0)), CornerRadius::same(5), col.accent_soft(if col.dark { 26 } else { 18 }));
                    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 1.0, hr.center().y - 7.5), Vec2::new(5.0, 15.0)), CornerRadius::same(3), col.accent_soft(if col.dark { 40 } else { 30 }));
                    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(hr.min.x, hr.center().y - 6.0), Vec2::new(3.0, 12.0)), CornerRadius::same(2), col.accent);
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
                            pt::shadow(ui.painter(), r, 9, [0, 1], 6, pt::a(col.accent, if col.dark { 0.28 } else { 0.18 }));
                            ui.painter().rect_filled(r, CornerRadius::same(9), pt::mix(if col.dark { col.elevated } else { col.surface }, col.accent, if col.dark { 0.22 } else { 0.12 }));
                            ui.painter().rect_stroke(r, CornerRadius::same(9), Stroke::new(1.0, pt::a(col.accent, 0.42)), StrokeKind::Inside);
                            ui.painter().hline(egui::Rangef::new(r.min.x + 8.0, r.max.x - 8.0), r.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 24 } else { 66 })));
                            ui.painter().rect_filled(Rect::from_min_size(Pos2::new(r.min.x + 3.0, r.center().y - 9.0), Vec2::new(3.0, 18.0)), CornerRadius::same(2), col.accent);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, CornerRadius::same(9), pt::mix(col.surface, col.accent, if col.dark { 0.12 } else { 0.08 }));
                            ui.painter().rect_stroke(r, CornerRadius::same(9), Stroke::new(1.0, pt::a(col.accent, 0.30)), StrokeKind::Inside);
                        }
                        pt::tl(ui.painter(), dash::mode_label(m), r.min.x + 12.0, r.center().y, 12.0, on, if on { col.accent } else { col.ink });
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
                    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 3.0, hr.center().y - 9.5), Vec2::new(9.0, 19.0)), CornerRadius::same(5), col.accent_soft(if col.dark { 26 } else { 18 }));
                    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(hr.min.x - 1.0, hr.center().y - 7.5), Vec2::new(5.0, 15.0)), CornerRadius::same(3), col.accent_soft(if col.dark { 40 } else { 30 }));
                    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(hr.min.x, hr.center().y - 6.0), Vec2::new(3.0, 12.0)), CornerRadius::same(2), col.accent);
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
                    ui.painter().circle_filled(Pos2::new(sr.min.x + 3.0, sr.center().y + 4.0), 2.0, pt::a(col.accent, if disabled { 0.35 } else { 0.70 }));
                    pt::tl(ui.painter(), note, sr.min.x + 11.0, sr.center().y + 4.0, 10.0, false, col.muted);
                    let _ = sr_resp.on_hover_text(note_tip);
                }
            });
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
