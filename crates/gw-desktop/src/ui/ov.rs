//! §4.439：可搭积木的运行概览（12 栏栅格 + 拖拽 / 八向缩放 / 双击改名 +
//! 每块视图模式、单块动效、模块管理与动效面板）。
//!
//! 布局、预设与排布算法在 `crate::dash`；每个模块的内容在 `ovmods`；
//! 图表基元在 `ovcharts`；浮层（面板 / 弹出菜单 / 命令面板）在
//! `ovpanels`、`ovcmd`。动效只在入场、悬停或拖拽时驱动，空闲时
//! 不产生任何重绘。

use super::ovcmd;
use super::ovmods;
use super::ovpanels;
use super::*;
use crate::dash::{self, Inst, Motion};

const GAP: f32 = 10.0;
const HEADER_H: f32 = 92.0;
const TITLE_H: f32 = 38.0;
const ROW_H: f32 = dash::ROW_PITCH;

/// 正在进行的拖拽 / 缩放。
#[derive(Clone)]
pub(super) struct OvDrag {
    pub key: String,
    /// 0 = 移动；其余为边掩码：1 左 / 2 右 / 4 上 / 8 下。
    pub mode: u8,
    pub start: Pos2,
    pub ox: i32,
    pub oy: i32,
    pub ow: i32,
    pub oh: i32,
}

pub(super) struct OvData {
    pub stats: Value,
    pub series: Value,
    pub ck: Value,
    pub groups: Vec<Value>,
    pub models: Vec<Value>,
    pub ledger: Value,
    pub calls: Vec<Value>,
}

#[derive(Default)]
pub(super) struct OvOut {
    pub go_view: Option<View>,
    pub copy: Option<String>,
    pub toast: Option<String>,
    pub new_min: Option<u64>,
    pub force: bool,
    pub posts: Vec<(&'static str, Option<Value>, String)>,
    pub dirty: bool,
}

pub(super) fn tone_ink(col: &Colors, t: Tone) -> Color32 {
    if col.dark {
        t.c500()
    } else {
        match t {
            Tone::Green => Color32::from_rgb(6, 95, 70),
            Tone::Blue => Color32::from_rgb(7, 89, 133),
            Tone::Violet => Color32::from_rgb(109, 40, 217),
            Tone::Amber => Color32::from_rgb(146, 64, 14),
            Tone::Rose => Color32::from_rgb(159, 18, 57),
        }
    }
}

/// 入场进度：首次调用记起点，按 `dur` 走完；`delay` 内保持 0；
/// 只在尚未结束时请求重绘（不空转）。`ease_kind`：0 线性 / 2 三次缓出 / 3 弹性。
fn anim01(ctx: &egui::Context, id: egui::Id, dur: f32, delay: f32, ease_kind: u8) -> f32 {
    let now = ctx.input(|i| i.time);
    let t0 = match ctx.data(|d| d.get_temp::<f64>(id)) {
        Some(v) => v,
        None => {
            ctx.data_mut(|d| d.insert_temp(id, now));
            now
        }
    };
    let el = (now - t0) as f32 - delay;
    if el < 0.0 {
        ctx.request_repaint();
        return 0.0;
    }
    let k = (el / dur.max(0.001)).clamp(0.0, 1.0);
    if k < 1.0 {
        ctx.request_repaint();
    }
    match ease_kind {
        3 => {
            let c1 = 1.70158f32;
            let c3 = c1 + 1.0;
            let x = k - 1.0;
            1.0 + c3 * x * x * x + c1 * x * x
        }
        2 => 1.0 - (1.0 - k).powi(3),
        _ => k,
    }
}

/// 按最大宽度裁剪文字（超出补省略号）。
pub(super) fn fit_text(p: &Painter, text: &str, max_w: f32, font: &FontId) -> String {
    if pt::tw(p, text, font) <= max_w {
        return text.to_string();
    }
    let mut s: String = text.to_string();
    loop {
        if s.is_empty() {
            return s;
        }
        s.pop();
        let cand = format!("{}…", s.trim_end());
        if pt::tw(p, &cand, font) <= max_w || s.chars().count() <= 1 {
            return cand;
        }
    }
}

/// 悬停计时（用于 Border Beam / Shimmer 等一次性光效）：悬停后最多跑 1 秒。
fn hover_elapsed(ctx: &egui::Context, id: egui::Id, hovered: bool) -> Option<f32> {
    if !hovered {
        let has = ctx.data(|d| d.get_temp::<f64>(id)).is_some();
        if has {
            ctx.data_mut(|d| {
                d.remove_temp::<f64>(id);
            });
        }
        return None;
    }
    let now = ctx.input(|i| i.time);
    let t0 = match ctx.data(|d| d.get_temp::<f64>(id)) {
        Some(v) => v,
        None => {
            ctx.data_mut(|d| d.insert_temp(id, now));
            now
        }
    };
    let el = (now - t0) as f32;
    if el < 1.05 {
        ctx.request_repaint();
    }
    Some(el)
}

fn ov_pill(p: &Painter, ui: &mut Ui, col: &Colors, pcy: f32, right: &mut f32, id: &str, label: &str, active: bool, icon: Option<Icon>, tip: &str) -> bool {
    let dark = col.dark;
    let f = pt::ui_font(12.0);
    let tw = pt::tw(p, label, &f);
    let iw = if icon.is_some() { 17.0 } else { 0.0 };
    let pw = 10.0 + iw + tw + 10.0;
    let r = Rect::from_min_size(Pos2::new(*right - pw, pcy - 14.5), Vec2::new(pw, 29.0));
    *right -= pw + 6.0;
    let resp = ui.interact(r, egui::Id::new(id), Sense::click());
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let base_fill = if dark { col.elevated } else { col.surface };
    let input_border = col.border;
    let (bg, bd, fg) = if active {
        (
            col.accent_soft(if dark { 52 } else { 34 }),
            pt::a(col.accent, 0.55),
            col.accent,
        )
    } else if hov {
        (
            pt::mix(base_fill, col.accent, if dark { 0.14 } else { 0.09 }),
            pt::a(col.accent, 0.45),
            col.ink,
        )
    } else {
        (base_fill, pt::a(input_border, 0.95), col.muted)
    };
    // v0.2.475：胶囊三态投影（选中强调色光晕 / 悬停柔和 / 常态微投影）+ 顶部高光 + 选中外圈光环。
    if active {
        pt::shadow(p, r, 11, [0, 2], 8, pt::a(col.accent, if dark { 0.28 } else { 0.18 }));
        pt::shadow(p, r, 11, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 46 } else { 14 }));
    } else if hov {
        pt::shadow(p, r, 11, [0, 1], 4, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 46 } else { 14 }));
    } else {
        pt::shadow(p, r, 11, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 36 } else { 10 }));
    }
    pt::boxed(p, r, 11, bg, Stroke::new(1.0, bd));
    p.hline(
        egui::Rangef::new(r.min.x + 7.0, r.max.x - 7.0),
        r.min.y + 1.0,
        Stroke::new(1.0, Color32::from_white_alpha(if dark { if active { 30 } else if hov { 20 } else { 14 } } else { if active { 92 } else if hov { 66 } else { 54 } })),
    );
    if active {
        p.rect_stroke(
            r.expand(1.5),
            CornerRadius::same(12),
            Stroke::new(1.0, pt::a(col.accent, if dark { 0.22 } else { 0.15 })),
            StrokeKind::Outside,
        );
    }
    let mut tx = r.min.x + 10.0;
    if let Some(ic) = icon {
        pt::icon(p, Rect::from_center_size(Pos2::new(tx + 7.0, pcy), Vec2::splat(14.0)), ic, fg, if active || hov { 1.62 } else { 1.4 });
        tx += iw;
    }
    pt::tl(p, label, tx, pcy, 12.0, active, fg);
    resp.on_hover_text(tip).clicked()
}

fn draw_header(app: &mut NativeApp, ui: &mut Ui, r: Rect, col: &Colors, out: &mut OvOut) {
    let dark = col.dark;
    let ink = col.ink;
    let muted = col.muted;
    let p = ui.painter().clone();
    let hx = r.min.x;
    let hy = r.min.y;
    let pcy = hy + 22.0;
    let base_fill = if dark { col.elevated } else { col.surface };
    let input_border = col.border;
    // v0.2.425：页头标题区重构 —— 眉标小字 + 光晕强调竖条 + 23pt 主标题 + 副标题，排版层级更清晰。
    pt::tl(&p, "CONTROL CENTER · LIVE OVERVIEW", hx + 15.0, hy + 7.0, 9.5, true, pt::a(col.accent, 0.92));
    p.rect_filled(Rect::from_min_size(Pos2::new(hx - 3.0, hy + 11.0), Vec2::new(11.0, 32.0)), CornerRadius::same(6), col.accent_soft(18));
    p.rect_filled(Rect::from_min_size(Pos2::new(hx - 1.0, hy + 13.0), Vec2::new(7.0, 28.0)), CornerRadius::same(4), col.accent_soft(28));
    p.rect_filled(Rect::from_min_size(Pos2::new(hx + 1.0, hy + 15.0), Vec2::new(4.0, 24.0)), CornerRadius::same(2), col.accent);
    pt::tl(&p, "运行概览", hx + 16.0, hy + 27.0, 23.0, true, ink);
    pt::tl(&p, "站点、账号与流量的实时总览 · 布局、图表与动效都按块定制", hx + 16.0, hy + 49.0, 12.0, false, muted);
    let mut rx = r.max.x;
    // 刷新
    let rr = Rect::from_min_size(Pos2::new(rx - 32.0, pcy - 16.0), Vec2::splat(32.0));
    let resp = ui.interact(rr, egui::Id::new("ov_refresh"), Sense::click());
    let resp = resp.on_hover_text("刷新全部数据：立即重新拉取站点、账号、流量与账本统计");
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if hov {
        pt::shadow(&p, rr, 11, [0, 2], 8, pt::a(col.accent, if dark { 0.28 } else { 0.17 }));
        pt::shadow(&p, rr, 11, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 44 } else { 14 }));
        pt::boxed(&p, rr, 11, pt::mix(base_fill, col.accent, if dark { 0.14 } else { 0.09 }), Stroke::new(1.0, pt::a(col.accent, 0.50)));
    } else {
        pt::shadow(&p, rr, 11, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 36 } else { 10 }));
        pt::boxed(&p, rr, 11, base_fill, Stroke::new(1.0, pt::a(input_border, 0.9)));
    }
    p.hline(
        egui::Rangef::new(rr.min.x + 7.0, rr.max.x - 7.0),
        rr.min.y + 1.0,
        Stroke::new(1.0, Color32::from_white_alpha(if dark { if hov { 26 } else { 14 } } else { if hov { 78 } else { 54 } })),
    );
    pt::icon(&p, Rect::from_center_size(rr.center(), Vec2::splat(15.0)), Icon::Refresh, if hov { col.accent } else { muted }, if hov { 1.65 } else { 1.5 });
    if resp.clicked() {
        out.force = true;
        out.toast = Some("已刷新全部数据".into());
    }
    rx -= 42.0;
    // 锁定
    let lr = Rect::from_min_size(Pos2::new(rx - 32.0, pcy - 16.0), Vec2::splat(32.0));
    let lresp = ui.interact(lr, egui::Id::new("ov_lock"), Sense::click());
    let lresp = lresp.on_hover_text(if app.dash.locked {
        "解锁布局：允许拖拽标题栏重排、四边四角缩放与双击标题改名"
    } else {
        "锁定布局：关闭拖拽、缩放与重命名，避免误触改动排版"
    });
    let lhov = lresp.hovered();
    if lhov {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let locked = app.dash.locked;
    if locked {
        pt::shadow(&p, lr, 11, [0, 2], 8, pt::a(col.accent, if dark { 0.26 } else { 0.16 }));
        pt::shadow(&p, lr, 11, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 46 } else { 14 }));
        pt::boxed(&p, lr, 11, col.accent_soft(if dark { 52 } else { 34 }), Stroke::new(1.0, pt::a(col.accent, 0.55)));
        p.rect_stroke(
            lr.expand(1.5),
            CornerRadius::same(12),
            Stroke::new(1.0, pt::a(col.accent, if dark { 0.22 } else { 0.15 })),
            StrokeKind::Outside,
        );
    } else if lhov {
        pt::shadow(&p, lr, 11, [0, 2], 8, pt::a(col.accent, if dark { 0.28 } else { 0.17 }));
        pt::shadow(&p, lr, 11, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 44 } else { 14 }));
        pt::boxed(&p, lr, 11, pt::mix(base_fill, col.accent, if dark { 0.14 } else { 0.09 }), Stroke::new(1.0, pt::a(col.accent, 0.50)));
    } else {
        pt::shadow(&p, lr, 11, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 36 } else { 10 }));
        pt::boxed(&p, lr, 11, base_fill, Stroke::new(1.0, pt::a(input_border, 0.95)));
    }
    p.hline(
        egui::Rangef::new(lr.min.x + 7.0, lr.max.x - 7.0),
        lr.min.y + 1.0,
        Stroke::new(1.0, Color32::from_white_alpha(if dark { if locked || lhov { 26 } else { 14 } } else { if locked || lhov { 84 } else { 54 } })),
    );
    let lic = if locked || lhov {
        col.accent
    } else {
        muted
    };
    pt::icon(&p, Rect::from_center_size(lr.center(), Vec2::splat(15.0)), Icon::Lock, lic, 1.5);
    if lresp.clicked() {
        app.dash.locked = !locked;
        out.dirty = true;
        out.toast = Some(if app.dash.locked { "已锁定布局：拖拽与缩放已关闭".into() } else { "已解锁布局：可拖拽与缩放模块".into() });
        app.ov_drag = None;
        app.rename_key = None;
    }
    rx -= 40.0;
    // 动效面板
    let fx_active = app.fx_panel || (app.motion.enabled && !app.motion.reduce_motion);
    let fx_tip = if app.fx_panel {
        "关闭「动效与性能」面板".to_string()
    } else {
        "打开「动效与性能」面板：全局动效开关、默认动效与预设".to_string()
    };
    if ov_pill(&p, ui, col, pcy, &mut rx, "ov_mode_fx", "动效", fx_active, Some(Icon::Sparkles), fx_tip.as_str()) {
        app.fx_panel = !app.fx_panel;
        app.mod_panel = false;
        app.ov_menu = None;
        app.ov_anchor = Some(Rect::from_center_size(Pos2::new(rx + 36.0, pcy), Vec2::new(60.0, 29.0)));
    }
    // v0.2.425：四个预设收拢为一枚分段控件 —— 圆角轨道 + 选中滑块（带投影与强调色描边）+ 悬停反馈。
    let presets = [
        ("full", "ov_mode_all", "全部模块"),
        ("minimal", "ov_mode_min", "极简视图"),
        ("cost", "ov_mode_cost", "成本视图"),
        ("ops", "ov_mode_ops", "运维视图"),
    ];
    let seg_f = pt::ui_font(12.0);
    let seg_pad = 11.0;
    let item_w: Vec<f32> = presets.iter().map(|(_, _, l)| pt::tw(&p, l, &seg_f) + seg_pad * 2.0).collect();
    let seg_w: f32 = item_w.iter().sum::<f32>() + 6.0;
    let seg_h = 31.0;
    let seg = Rect::from_min_size(Pos2::new(rx - seg_w, pcy - seg_h / 2.0), Vec2::new(seg_w, seg_h));
    rx -= seg_w + 6.0;
    pt::shadow(&p, seg, 12, [0, 2], 6, Color32::from_rgba_unmultiplied(2, 6, 23, if dark { 38 } else { 12 }));
    let track_fill = pt::mix(base_fill, col.ink, if dark { 0.085 } else { 0.05 });
    pt::boxed(&p, seg, 12, track_fill, Stroke::new(1.0, pt::mix(input_border, col.ink, if dark { 0.10 } else { 0.05 })));
    p.hline(egui::Rangef::new(seg.min.x + 7.0, seg.max.x - 7.0), seg.min.y + 1.0, Stroke::new(1.0, pt::a(col.ink, if dark { 0.16 } else { 0.08 })));
    p.hline(egui::Rangef::new(seg.min.x + 7.0, seg.max.x - 7.0), seg.max.y - 1.5, Stroke::new(1.0, Color32::from_white_alpha(if dark { 14 } else { 80 })));
    let mut sx = seg.min.x + 3.0;
    for (i, (pid, id, label)) in presets.iter().enumerate() {
        let active = app.dash.preset == *pid;
        let ir = Rect::from_min_size(Pos2::new(sx, seg.min.y + 3.0), Vec2::new(item_w[i], seg_h - 6.0));
        sx += item_w[i];
        let resp = ui.interact(ir, egui::Id::new(*id), Sense::click());
        let preset_tip = if active {
            format!("当前预设：{}（已选中）", label)
        } else {
            format!("套用「{}」预设：一键排布该视图的模块组合", label)
        };
        let resp = resp.on_hover_text(preset_tip);
        let hov = resp.hovered();
        if hov {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if active {
            pt::shadow(&p, ir, 8, [0, 2], 8, pt::a(col.accent, if dark { 0.26 } else { 0.16 }));
            pt::shadow(&p, ir, 8, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 58 } else { 18 }));
            let thumb = pt::mix(if dark { col.elevated } else { col.surface }, col.accent, if dark { 0.22 } else { 0.11 });
            pt::boxed(&p, ir, 8, thumb, Stroke::new(1.0, pt::a(col.accent, if dark { 0.58 } else { 0.48 })));
            p.hline(egui::Rangef::new(ir.min.x + 6.0, ir.max.x - 6.0), ir.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 34 } else { 92 })));
            p.hline(egui::Rangef::new(ir.min.x + 8.0, ir.max.x - 8.0), ir.max.y - 1.5, Stroke::new(1.0, pt::a(col.accent, 0.32)));
        } else if hov {
            pt::shadow(&p, ir, 8, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 36 } else { 10 }));
            pt::boxed(&p, ir, 8, pt::mix(track_fill, col.accent, if dark { 0.16 } else { 0.09 }), Stroke::new(1.0, pt::a(col.accent, 0.30)));
            p.hline(egui::Rangef::new(ir.min.x + 6.0, ir.max.x - 6.0), ir.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 18 } else { 66 })));
        }
        let fg = if active { col.accent } else if hov { col.ink } else { muted };
        pt::tm(&p, label, ir.center().x, pcy, 12.0, active, fg);
        if resp.clicked() {
            let name = dash::PRESETS.iter().find(|x| x.id == *pid).map(|x| x.name).unwrap_or(label);
            if app.dash.preset == *pid {
                out.toast = Some(format!("当前已是「{name}」"));
            } else {
                app.dash.apply_preset(pid);
                out.toast = Some(format!("已切换到「{name}」"));
                out.dirty = true;
            }
            app.ov_drag = None;
            app.ov_menu = None;
            app.rename_key = None;
        }
    }
    // 第二行：模块管理芯片 + 操作提示
    let cy2 = hy + 76.0;
    let n = app.dash.inst.len();
    let chip_lbl = "模块管理";
    let chip_cnt = format!("{n} 块");
    let f = pt::ui_font(12.0);
    let cw = 10.0 + 14.0 + 6.0 + pt::tw(&p, chip_lbl, &f) + 8.0 + pt::tw(&p, &chip_cnt, &pt::ui_font(11.0)) + 10.0;
    let chip = Rect::from_min_size(Pos2::new(hx, cy2 - 13.0), Vec2::new(cw, 26.0));
    let cr = ui.interact(chip, egui::Id::new("ov_chip_modules"), Sense::click())
        .on_hover_text("模块管理：勾选积木添加模块、套用预设或重置布局");
    if cr.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let chip_active = app.mod_panel;
    let chip_bg = if chip_active {
        col.accent_soft(if dark { 52 } else { 34 })
    } else if cr.hovered() {
        col.hover()
    } else {
        base_fill
    };
    let chip_bd = if chip_active { pt::a(col.accent, 0.55) } else if cr.hovered() { pt::a(col.accent, 0.42) } else { pt::a(input_border, 0.95) };
    if chip_active {
        pt::shadow(&p, chip, 11, [0, 2], 8, pt::a(col.accent, if dark { 0.28 } else { 0.17 }));
        pt::shadow(&p, chip, 11, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 46 } else { 14 }));
    } else if cr.hovered() {
        pt::shadow(&p, chip, 11, [0, 2], 7, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 54 } else { 16 }));
    } else {
        pt::shadow(&p, chip, 11, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 36 } else { 10 }));
    }
    pt::boxed(&p, chip, 11, chip_bg, Stroke::new(1.0, chip_bd));
    p.hline(
        egui::Rangef::new(chip.min.x + 7.0, chip.max.x - 7.0),
        chip.min.y + 1.0,
        Stroke::new(1.0, Color32::from_white_alpha(if dark { if chip_active || cr.hovered() { 28 } else { 14 } } else { if chip_active || cr.hovered() { 86 } else { 54 } })),
    );
    let ib = Rect::from_center_size(Pos2::new(chip.min.x + 17.0, cy2), Vec2::splat(18.0));
    p.rect_filled(ib, CornerRadius::same(6), if chip_active { pt::a(col.accent, if dark { 0.20 } else { 0.12 }) } else { pt::mix(base_fill, col.ink, if dark { 0.06 } else { 0.035 }) });
    p.rect_stroke(ib, CornerRadius::same(6), Stroke::new(1.0, if chip_active { pt::a(col.accent, 0.44) } else { pt::a(input_border, 0.80) }), StrokeKind::Inside);
    pt::icon(&p, Rect::from_center_size(Pos2::new(chip.min.x + 17.0, cy2), Vec2::splat(12.5)), Icon::Grid, if chip_active || cr.hovered() { col.accent } else { ink }, if chip_active || cr.hovered() { 1.6 } else { 1.4 });
    pt::tl(&p, chip_lbl, chip.min.x + 30.0, cy2, 12.0, false, ink);
    pt::tl(&p, &chip_cnt, chip.min.x + 30.0 + pt::tw(&p, chip_lbl, &f) + 8.0, cy2, 11.0, false, muted);
    if cr.clicked() {
        app.mod_panel = !app.mod_panel;
        app.fx_panel = false;
        app.ov_menu = None;
        app.ov_anchor = Some(chip);
    }
    let hint = if app.dash.locked { "布局已锁定 · 解锁后可拖拽标题栏重排、四边四角缩放、双击标题改名" } else { "拖拽标题栏重排 · 四边四角缩放 · 双击标题改名" };
    let hint_x = chip.max.x + 12.0;
    let clip = p.with_clip_rect(Rect::from_min_max(Pos2::new(hint_x, hy), Pos2::new(r.max.x, r.max.y)));
    clip.text(Pos2::new(hint_x, cy2), Align2::LEFT_CENTER, hint, pt::ui_font(11.0), muted);
}


impl NativeApp {
    pub(super) fn view_overview(&mut self, ui: &mut Ui, col: &Colors) {
        overview(self, ui, col);
    }

    pub(super) fn cmd_overlay(&mut self, ctx: &egui::Context, col: &Colors) {
        ovcmd::cmd_overlay(self, ctx, col);
    }
}

fn mode_icon(m: &str) -> Icon {
    match m {
        "line" => Icon::LineChart,
        "column" | "bar" => Icon::BarChart,
        "donut" | "ring" => Icon::PieChart,
        _ => Icon::Rows,
    }
}

pub(super) fn overview(app: &mut NativeApp, ui: &mut Ui, col: &Colors) {
    let ctx = ui.ctx().clone();
    let dark = col.dark;
    // ---------- 取数（全部来自已经缓存的接口结果）
    let stats = app.cached("stats").unwrap_or(Value::Null);
    let series = app.cached("series").unwrap_or(Value::Null);
    let ck = app.cached("checkin_status").unwrap_or(Value::Null);
    let groups: Vec<Value> = {
        let g = app.cached("groups_full").or_else(|| app.cached("groups")).unwrap_or(Value::Null);
        jarr(&g, "data").to_vec()
    };
    let models: Vec<Value> = {
        let m = app.cached("models_list").or_else(|| app.cached("models")).unwrap_or(Value::Null);
        jarr(&m, "data").to_vec()
    };
    let ledger = app.cached("ledger").unwrap_or(Value::Null);
    let calls: Vec<Value> = {
        let c = app.cached("calls").unwrap_or(Value::Null);
        let a = jarr(&c, "calls");
        if !a.is_empty() {
            a.to_vec()
        } else {
            jarr(&stats, "calls").to_vec()
        }
    };
    let data = OvData { stats, series, ck, groups, models, ledger, calls };
    let mut out = OvOut::default();

    // ---------- 布局
    let w = ui.available_width().max(360.0);
    let insts = app.dash.inst.clone();
    let mut max_row = 0;
    for it in &insts {
        max_row = max_row.max(it.y + it.h);
    }
    let content_h = if insts.is_empty() { 150.0 } else { max_row as f32 * ROW_H + 6.0 };
    let (area, _) = ui.allocate_exact_size(Vec2::new(w, HEADER_H + content_h), Sense::hover());
    let header_rect = Rect::from_min_size(area.min, Vec2::new(w, HEADER_H));
    let origin_x = area.min.x;
    let origin_y = area.min.y + HEADER_H;
    let colw = ((w - 11.0 * GAP) / 12.0).max(20.0);

    // 先画卡片外壳与内容（浮层随后由 ovpanels 绘制在最上层）
    draw_header(app, ui, header_rect, col, &mut out);
    let panels_open = ovpanels::any_open(app);

    if insts.is_empty() {
        let er = Rect::from_min_size(Pos2::new(origin_x, origin_y), Vec2::new(w, 132.0));
        let p = ui.painter().clone();
        // v0.2.476：空态卡片重做——强调色柔光投影 + 淡染卡面 + 顶部白色高光 + 底部渐隐强调线。
        pt::card_shadow(&p, er, 14);
        pt::shadow(&p, er, 14, [0, 6], 20, pt::a(col.accent, if col.dark { 0.14 } else { 0.09 }));
        pt::boxed(
            &p,
            er,
            14,
            pt::mix(pt::card_bg(col), col.accent, if col.dark { 0.045 } else { 0.025 }),
            Stroke::new(1.0, pt::mix(pt::a(col.border, 0.90), col.accent, if col.dark { 0.24 } else { 0.16 })),
        );
        p.hline(
            egui::Rangef::new(er.min.x + 14.0, er.max.x - 14.0),
            er.min.y + 1.0,
            Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 24 } else { 90 })),
        );
        for (seg_x, seg_w, seg_a) in [(14.0f32, 72.0f32, 0.60f32), (86.0, 40.0, 0.32), (126.0, 22.0, 0.12)] {
            p.hline(
                egui::Rangef::new(er.min.x + seg_x, er.min.x + seg_x + seg_w),
                er.max.y - 1.2,
                Stroke::new(1.6, pt::a(col.accent, if col.dark { seg_a } else { seg_a * 0.85 })),
            );
        }
        p.text(Pos2::new(er.center().x, er.center().y - 14.0), Align2::CENTER_CENTER, "总览还是空的", pt::bold_font(15.0), col.ink);
        p.text(Pos2::new(er.center().x, er.center().y + 8.0), Align2::CENTER_CENTER, "从「模块管理」勾选积木，或直接套用一个预设", pt::ui_font(12.0), col.muted);
        let br = Rect::from_center_size(Pos2::new(er.center().x, er.center().y + 36.0), Vec2::new(124.0, 30.0));
        let resp = ui.interact(br, egui::Id::new("ov_empty_open"), Sense::click())
            .on_hover_text("打开模块管理面板：勾选积木开始搭建总览");
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        pt::shadow(&p, br, 10, [0, 3], 10, pt::a(col.accent, if col.dark { if resp.hovered() { 0.44 } else { 0.32 } } else if resp.hovered() { 0.30 } else { 0.20 }));
        pt::shadow(&p, br, 10, [0, 1], 4, Color32::from_rgba_unmultiplied(2, 6, 23, if col.dark { 70 } else { 26 }));
        pt::boxed(&p, br, 10, if resp.hovered() { pt::mix(col.accent, Color32::WHITE, 0.12) } else { col.accent }, Stroke::new(1.0, pt::a(Color32::WHITE, if resp.hovered() { 0.26 } else { 0.16 })));
        p.hline(
            egui::Rangef::new(br.min.x + 9.0, br.max.x - 9.0),
            br.min.y + 1.0,
            Stroke::new(1.0, Color32::from_white_alpha(if resp.hovered() { 120 } else { 82 })),
        );
        p.text(br.center(), Align2::CENTER_CENTER, "打开模块管理", pt::bold_font(12.0), Color32::WHITE);
        if resp.clicked() {
            app.mod_panel = true;
            app.fx_panel = false;
            app.ov_menu = None;
            app.ov_anchor = Some(br);
        }
    }

    let motion = app.motion.clone();
    let renaming: Option<String> = app.rename_key.clone();

    for (i, inst0) in insts.iter().enumerate() {
        let Some(tpl) = dash::tpl(&inst0.tpl) else { continue };
        let key = inst0.key.clone();
        let (gx, gy, gw, gh) = (inst0.x, inst0.y, inst0.w, inst0.h);
        let card = Rect::from_min_size(
            Pos2::new(origin_x + gx as f32 * (colw + GAP), origin_y + gy as f32 * ROW_H),
            Vec2::new(gw as f32 * colw + (gw - 1) as f32 * GAP, gh as f32 * ROW_H - GAP),
        );
        // —— 入场动效（只有开了相应动效才会跑动画；否则 a=1，不产生重绘）
        let enter_on = inst0.fx_on(&motion, "scrollReveal") || inst0.fx_on(&motion, "stagger") || inst0.fx_on(&motion, "easing") || inst0.fx_on(&motion, "spring") || inst0.fx_on(&motion, "scrolltelling");
        let a = if enter_on {
            let ease_kind = if inst0.fx_on(&motion, "spring") { 3 } else if inst0.fx_on(&motion, "easing") { 2 } else { 0 };
            let delay = if inst0.fx_on(&motion, "stagger") { (i % 8) as f32 * 0.035 } else { 0.0 };
            // 用固定 id（只按实例 key），这样预设 / 增删模块不会重播整页
            anim01(&ctx, egui::Id::new(("ovin", key.as_str())), 0.28, delay, ease_kind)
        } else {
            1.0
        };
        let appear_dy = if inst0.fx_on(&motion, "scrollReveal") || enter_on { (1.0 - a.clamp(0.0, 1.05)) * 10.0 } else { 0.0 };
        let appear_dx = if inst0.fx_on(&motion, "scrolltelling") { -(1.0 - a.clamp(0.0, 1.0)) * 14.0 } else { 0.0 };

        // —— 悬停检测（浮层打开时不让底下卡片跟着动）
        let hovered = !panels_open && ui.rect_contains_pointer(card);
        let lift_fx = inst0.fx_on(&motion, "hoverLift") || inst0.fx_on(&motion, "easing");
        let lift_e = if hovered && lift_fx { ctx.animate_bool_with_time(egui::Id::new(("ovhov", key.as_str())), true, 0.15) } else { 0.0 };
        let dy = appear_dy - 2.0 * lift_e;
        let dx = appear_dx;
        let rect = card.translate(Vec2::new(dx, dy));
        let opacity = a.clamp(0.0, 1.0);

        // —— 外壳绘制
        {
            let mut p = ui.painter().clone();
            p.multiply_opacity(opacity);
            let r = rect;
            let glass = motion.glass;
            let hover_edge = hovered && motion.enabled && !motion.reduce_motion;
            // 落影
            if lift_fx && lift_e > 0.01 {
                let c = Color32::from_rgba_unmultiplied(15, 23, 42, (20.0 + 14.0 * lift_e) as u8);
                pt::shadow(&p, r, 14, [0, (5.0 + 6.0 * lift_e) as i8], (20.0 + 10.0 * lift_e) as u8, c);
            } else {
                pt::shadow(&p, r, 14, [0, 2], 10, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 40 } else { 16 }));
            }
            // 卡面
            let bd = if hovered && hover_edge { pt::a(col.accent, if dark { 0.6 } else { 0.5 }) } else { pt::a(col.border, if dark { 0.95 } else { 0.9 }) };
            if tpl.id == "hero" {
                // Hero 卡：极光渐变贴图（天空蓝 → 靛紫 → 薄荷绿 + 顶部白色高光）
                pt::paint_tex_cr(&p, &app.grads.hero, r, CornerRadius::same(14), Stroke::new(1.0, bd));
            } else {
                let fill = if glass {
                    let base = if dark { col.elevated } else { col.surface };
                    Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), if dark { 205 } else { 215 })
                } else {
                    pt::card_bg(col)
                };
                p.rect_filled(r, CornerRadius::same(14), fill);
                p.rect(r, CornerRadius::same(14), Color32::TRANSPARENT, Stroke::new(1.0, bd), StrokeKind::Inside);
                // v0.2.476：普通卡片顶部内缩 14px 叠加 1px 白色高光线，与全局 KPI/卡片语言统一。
                if !glass {
                    p.hline(
                        egui::Rangef::new(r.min.x + 14.0, r.max.x - 14.0),
                        r.min.y + 1.0,
                        Stroke::new(1.0, Color32::from_white_alpha(if dark { 22 } else { 84 })),
                    );
                }
            }
            if glass {
                // 顶部玻璃高光
                let sheen = Rect::from_min_max(r.min, Pos2::new(r.max.x, r.min.y + (r.height() * 0.38).min(64.0)));
                let mut m = egui::Mesh::default();
                let c0 = Color32::from_rgba_unmultiplied(255, 255, 255, if dark { 16 } else { 72 });
                let c1 = Color32::from_rgba_unmultiplied(255, 255, 255, 0);
                let idx = |m: &mut egui::Mesh, pt: Pos2, c: Color32| -> u32 { let k = m.vertices.len() as u32; m.colored_vertex(pt, c); k };
                let a0 = idx(&mut m, sheen.left_top(), c0);
                let b0 = idx(&mut m, sheen.right_top(), c0);
                let c2 = idx(&mut m, sheen.right_bottom(), c1);
                let d0 = idx(&mut m, sheen.left_bottom(), c1);
                m.add_triangle(a0, b0, c2);
                m.add_triangle(a0, c2, d0);
                p.add(egui::Shape::mesh(m));
            }
            draw_card_fx(&ctx, ui, &p, r, col, inst0, &motion, hovered, lift_e);
        }

        // —— 标题栏
        let is_hero = tpl.id == "hero";
        let title_txt = inst0.display_title();
        let controls: Vec<(&str, Icon)> = {
            let mut v: Vec<(&str, Icon)> = Vec::new();
            if !tpl.modes.is_empty() {
                v.push(("mode", mode_icon(&inst0.eff_mode())));
            }
            v.push(("fx", Icon::Sparkles));
            v.push(("dup", Icon::Copy));
            v.push(("close", Icon::X));
            v
        };
        let ctl_w = controls.len() as f32 * 24.0 + 8.0;
        let title_area_w = (rect.width() - ctl_w - 30.0).max(20.0);
        // 指针视差 / 磁吸：给标题一点微移
        let mut tdx = 0.0f32;
        let mut tdy = 0.0f32;
        if hovered && motion.enabled && !motion.reduce_motion {
            if let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) {
                if inst0.fx_on(&motion, "parallax") || inst0.fx_on(&motion, "magnetic") {
                    let ox = ((pos.x - card.center().x) / card.width().max(1.0)).clamp(-0.5, 0.5);
                    let oy = ((pos.y - card.center().y) / card.height().max(1.0)).clamp(-0.5, 0.5);
                    tdx = ox * 3.0;
                    tdy = oy * 2.0;
                }
            }
        }
        let tfont = pt::bold_font(12.5);
        let raw_title = fit_text(ui.painter(), &title_txt, title_area_w, &tfont);
        let is_renaming = renaming.as_deref() == Some(key.as_str());
        {
            let mut p = ui.painter().clone();
            p.multiply_opacity(opacity);
            let tcy = rect.min.y + TITLE_H * 0.5 - 1.0;
            if is_hero {
                // Hero 卡自带标题区（由 ovmods::hero 绘制），这里只保留右上角控件
            } else if is_renaming {
                let er = Rect::from_min_size(Pos2::new(rect.min.x + 10.0, tcy - 12.0), Vec2::new(title_area_w.min(rect.width() - 40.0), 24.0));
                let te_id = egui::Id::new(("ovren", key.as_str()));
                let te_rect = er;
                let resp = ui.put(
                    te_rect,
                    egui::TextEdit::singleline(&mut app.rename_text)
                        .id(te_id)
                        .frame(egui::Frame::NONE)
                        .font(pt::bold_font(12.5))
                        .text_color(col.ink)
                        .margin(Margin::symmetric(4, 2))
                        .vertical_align(Align::Center),
                );
                if app.rename_focus {
                    resp.request_focus();
                    app.rename_focus = false;
                }
                p.rect(er, CornerRadius::same(6), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.accent, 0.65)), StrokeKind::Inside);
                let esc = ctx.input(|k| k.key_pressed(egui::Key::Escape));
                if esc {
                    app.rename_key = None;
                } else if resp.lost_focus() {
                    let t = app.rename_text.trim().to_string();
                    if let Some(inst) = app.dash.inst.iter_mut().find(|x| x.key == key) {
                        inst.title = if t.is_empty() { None } else { Some(t) };
                    }
                    app.rename_key = None;
                    out.dirty = true;
                }
            } else {
                // 标题入场效果：打字机 / 乱码解码（只在前 0.4 秒内）
                let mut shown = raw_title.clone();
                if motion.enabled && !motion.reduce_motion && a < 1.0 {
                    if inst0.fx_on(&motion, "typewriter") {
                        let n = (raw_title.chars().count() as f32 * a.clamp(0.0, 1.0)).ceil() as usize;
                        shown = raw_title.chars().take(n).collect();
                    } else if inst0.fx_on(&motion, "textScramble") {
                        let glyphs: Vec<char> = "ABCDEFHJKLMNPRSTUVWXYZ0123456789#%&".chars().collect();
                        let n = raw_title.chars().count() as f32 * a.clamp(0.0, 1.0);
                        shown = raw_title
                            .chars()
                            .enumerate()
                            .map(|(ci, ch)| if (ci as f32) < n { ch } else { glyphs[(ci * 7 + ci / 3) % glyphs.len()] })
                            .collect();
                    }
                }
                // v0.2.476：标题左侧加 3×12 强调色刻度与柔光晕，与全局卡片标题语言统一。
                let tk = Rect::from_min_size(Pos2::new(rect.min.x + 9.0 + tdx, tcy + tdy - 6.0), Vec2::new(3.0, 12.0));
                p.rect_filled(Rect::from_center_size(tk.center(), Vec2::new(9.0, 18.0)), CornerRadius::same(4), pt::a(col.accent, if dark { 0.16 } else { 0.11 }));
                p.rect_filled(tk, CornerRadius::same(2), col.accent);
                pt::tl(&p, &shown, rect.min.x + 17.0 + tdx, tcy + tdy, 12.5, true, col.ink);
                // 标题旁副标题（模块说明）
                if !tpl.desc.is_empty() {
                    let sf = pt::ui_font(11.0);
                    let stw = pt::tw(&p, &shown, &tfont);
                    let sub_max = title_area_w - stw - 12.0;
                    if sub_max > 30.0 {
                        let sd = fit_text(&p, tpl.desc, sub_max, &sf);
                        p.text(Pos2::new(rect.min.x + 16.0 + stw + 10.0 + tdx, tcy + tdy), Align2::LEFT_CENTER, sd, sf, col.muted);
                    }
                }
                if motion.glass {
                    // 标题下方细分隔线
                    p.hline(egui::Rangef::new(rect.min.x + 12.0, rect.max.x - 12.0), rect.min.y + TITLE_H - 2.0, Stroke::new(1.0, pt::a(col.border, 0.6)));
                }
            }
            // 标题栏右侧控件
            let ctl_y = if is_hero { rect.min.y + 3.0 } else { rect.min.y + (TITLE_H - 24.0) * 0.5 - 1.0 };
            let mut bx = rect.max.x - 6.0;
            for (tag, icon) in controls.iter().rev() {
                let br = Rect::from_min_size(Pos2::new(bx - 24.0, ctl_y), Vec2::splat(24.0));
                bx -= 24.0;
                let id = egui::Id::new(("ovctl", key.as_str(), *tag));
                let ctl_tip = match *tag {
                    "mode" => "切换该模块的展示视图（图表 / 内容）",
                    "fx" => "该模块的动效开关：逐项启用或停用此模块的动效",
                    "dup" => "添加副本：复制该模块到总览",
                    _ => "隐藏该模块（可在模块管理重新添加）",
                };
                let resp = ui.interact(br, id, Sense::click()).on_hover_text(ctl_tip);
                let is_open = matches!(&app.ov_menu, Some((k, kind)) if k == &key && ((*tag == "mode" && kind == "mode") || (*tag == "fx" && kind == "fx")));
                // v0.2.476：控件徽章重做——悬停柔和投影 + 顶部高光，激活态强调色光晕与细外圈。
                if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if is_open {
                    pt::shadow(&p, br, 8, [0, 2], 7, pt::a(col.accent, if dark { 0.28 } else { 0.18 }));
                    pt::shadow(&p, br, 8, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 44 } else { 14 }));
                    p.rect_filled(br, CornerRadius::same(8), col.accent_soft(if dark { 52 } else { 36 }));
                    p.rect_stroke(br, CornerRadius::same(8), Stroke::new(1.0, pt::a(col.accent, if dark { 0.46 } else { 0.36 })), StrokeKind::Inside);
                    p.rect_stroke(
                        Rect::from_min_size(br.min - Vec2::splat(1.5), br.size() + Vec2::splat(3.0)),
                        CornerRadius::same(9),
                        Stroke::new(1.0, pt::a(col.accent, if dark { 0.20 } else { 0.14 })),
                        StrokeKind::Inside,
                    );
                    p.hline(egui::Rangef::new(br.min.x + 6.0, br.max.x - 6.0), br.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 28 } else { 90 })));
                } else if resp.hovered() {
                    let is_close = *tag == "close";
                    let hc = if is_close { Tone::Rose.c500() } else { col.ink };
                    pt::shadow(&p, br, 8, [0, 1], 3, if is_close { pt::a(Tone::Rose.c500(), if dark { 0.26 } else { 0.16 }) } else { Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 40 } else { 12 }) });
                    p.rect_filled(br, CornerRadius::same(8), if is_close { pt::a(Tone::Rose.c500(), if dark { 0.22 } else { 0.12 }) } else { col.soft(if dark { 78 } else { 66 }) });
                    p.rect_stroke(br, CornerRadius::same(8), Stroke::new(1.0, pt::a(hc, if is_close { if dark { 0.40 } else { 0.30 } } else { if dark { 0.24 } else { 0.18 } })), StrokeKind::Inside);
                    p.hline(egui::Rangef::new(br.min.x + 6.0, br.max.x - 6.0), br.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 22 } else { 70 })));
                }
                let ic_col = if is_open { col.accent } else if resp.hovered() { if *tag == "close" { Tone::Rose.c600() } else { col.ink } } else { col.muted };
                pt::icon(&p, Rect::from_center_size(br.center(), Vec2::splat(13.5)), *icon, ic_col, if resp.hovered() || is_open { 1.55 } else { 1.4 });
                if resp.clicked() {
                    match *tag {
                        "mode" | "fx" => {
                            let kind = if *tag == "mode" { "mode" } else { "fx" };
                            if is_open {
                                app.ov_menu = None;
                            } else {
                                app.ov_menu = Some((key.clone(), kind.to_string()));
                                app.ov_anchor = Some(br);
                                app.fx_panel = false;
                                app.mod_panel = false;
                            }
                        }
                        "dup" => {
                            let _ = app.dash.duplicate(&key);
                            app.ov_drag = None;
                            out.dirty = true;
                            out.toast = Some("已添加副本".into());
                        }
                        _ => {
                            app.dash.remove(&key);
                            if app.rename_key.as_deref() == Some(key.as_str()) {
                                app.rename_key = None;
                            }
                            app.ov_menu = None;
                            app.ov_drag = None;
                            out.dirty = true;
                            out.toast = Some("已隐藏模块，可在模块管理重新添加".into());
                        }
                    }
                }
            }
        }
        if app.dash.inst.iter().all(|x| x.key != key) {
            continue;
        }

        // —— 内容区（按卡片裁剪）
        let body = if is_hero {
            rect
        } else {
            Rect::from_min_max(Pos2::new(rect.min.x + 12.0, rect.min.y + TITLE_H + 2.0), Pos2::new(rect.max.x - 12.0, rect.max.y - 10.0))
        };
        {
            let clip_r = if is_hero { rect.shrink(1.0) } else { body.expand(1.0).intersect(area) };
            let mut bp = ui.painter().with_clip_rect(clip_r);
            bp.multiply_opacity(opacity);
            let mode = inst0.eff_mode();
            ovmods::draw_body(app, ui, col, &data, &mut out, key.as_str(), inst0.tpl.as_str(), mode.as_str(), body, &bp);
        }

        // —— 标题栏拖拽重排 / 双击改名
        if !is_renaming {
            let tz = if is_hero {
                Rect::from_min_size(Pos2::new(rect.min.x + 4.0, rect.min.y + 1.0), Vec2::new((rect.width() - ctl_w - 12.0).max(10.0), 23.0))
            } else {
                Rect::from_min_size(Pos2::new(rect.min.x + 4.0, rect.min.y + 2.0), Vec2::new((rect.width() - ctl_w - 12.0).max(10.0), TITLE_H - 6.0))
            };
            let locked = app.dash.locked;
            let tre = ui.interact(tz, egui::Id::new(("ovtitle", key.as_str())), if locked { Sense::click() } else { Sense::click_and_drag() });
            if tre.double_clicked() && !locked && !is_hero {
                app.rename_key = Some(key.clone());
                let cur = app.dash.inst.iter().find(|x| x.key == key).and_then(|x| x.title.clone()).unwrap_or_default();
                app.rename_text = cur;
                app.rename_focus = true;
                app.ov_menu = None;
                app.ov_drag = None;
            } else if locked {
                if tre.hovered() {
                    tre.on_hover_text("布局已锁定，点击标题栏左上角锁头解锁");
                }
            } else {
                let tre = tre.on_hover_text(if is_hero {
                    "拖拽移动模块：拖动标题栏可重排位置"
                } else {
                    "拖拽移动模块：拖动标题栏重排位置；双击标题改名"
                });
                if tre.hovered() && !tre.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::Grab);
                }
                if tre.drag_started() {
                    if let Some(pos) = tre.interact_pointer_pos() {
                        app.ov_drag = Some(OvDrag { key: key.clone(), mode: 0, start: pos, ox: gx, oy: gy, ow: gw, oh: gh });
                    }
                    app.ov_menu = None;
                }
            }
        }
        // 缩放把手（独立一块，避免和标题拖拽的借用纠缠）
        if !app.dash.locked && !is_renaming {
            let edge = 5.0f32;
            let zones: [(u8, Rect, egui::CursorIcon); 8] = [
                (1, Rect::from_min_max(Pos2::new(card.min.x - 1.0, card.min.y + 8.0), Pos2::new(card.min.x + edge, card.max.y - 8.0)), egui::CursorIcon::ResizeHorizontal),
                (2, Rect::from_min_max(Pos2::new(card.max.x - edge, card.min.y + 8.0), Pos2::new(card.max.x + 1.0, card.max.y - 8.0)), egui::CursorIcon::ResizeHorizontal),
                (4, Rect::from_min_max(Pos2::new(card.min.x + 8.0, card.min.y - 1.0), Pos2::new(card.max.x - 8.0, card.min.y + edge)), egui::CursorIcon::ResizeVertical),
                (8, Rect::from_min_max(Pos2::new(card.min.x + 8.0, card.max.y - edge), Pos2::new(card.max.x - 8.0, card.max.y + 1.0)), egui::CursorIcon::ResizeVertical),
                (5, Rect::from_min_max(Pos2::new(card.min.x - 1.0, card.min.y - 1.0), Pos2::new(card.min.x + edge + 2.0, card.min.y + edge + 2.0)), egui::CursorIcon::ResizeNwSe),
                (10, Rect::from_min_max(Pos2::new(card.max.x - edge - 2.0, card.min.y - 1.0), Pos2::new(card.max.x + 1.0, card.min.y + edge + 2.0)), egui::CursorIcon::ResizeNeSw),
                (9, Rect::from_min_max(Pos2::new(card.min.x - 1.0, card.max.y - edge - 2.0), Pos2::new(card.min.x + edge + 2.0, card.max.y + 1.0)), egui::CursorIcon::ResizeNeSw),
                (12, Rect::from_min_max(Pos2::new(card.max.x - edge - 2.0, card.max.y - edge - 2.0), Pos2::new(card.max.x + 1.0, card.max.y + 1.0)), egui::CursorIcon::ResizeNwSe),
            ];
            for (zn, zr, cur) in zones.iter() {
                // 当标题拖拽正在进行时，缩放全部让位
                let dragging_other = matches!(&app.ov_drag, Some(d) if d.key != key || d.mode != 0);
                if dragging_other {
                    continue;
                }
                let zr2 = zr.intersect(Rect::from_min_max(Pos2::new(area.min.x, origin_y - 40.0), area.max));
                let resp = ui.interact(zr2, egui::Id::new(("ovrz", key.as_str(), *zn)), Sense::drag())
                    .on_hover_text(if *zn == 12 {
                        "缩放模块：拖拽右下角握柄调整宽高（按网格对齐）"
                    } else {
                        "缩放模块：拖拽边缘调整宽高（按网格对齐）"
                    });
                if resp.hovered() {
                    ctx.set_cursor_icon(*cur);
                }
                if resp.drag_started() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        app.ov_drag = Some(OvDrag { key: key.clone(), mode: *zn, start: pos, ox: gx, oy: gy, ow: gw, oh: gh });
                        app.ov_menu = None;
                    }
                }
                // 右下角可见握柄（锁定外始终显示一点点）
                if *zn == 12 {
                    let mut gp = ui.painter().clone();
                    let gh = resp.hovered();
                    gp.multiply_opacity(if gh { 0.95 } else { 0.35 });
                    if gh {
                        // v0.2.476：悬停时握柄叠加淡强调色光晕底盘，提示可拖拽缩放。
                        gp.circle_filled(Pos2::new(card.max.x - 7.5, card.max.y - 7.5), 11.0, pt::a(col.accent, if dark { 0.18 } else { 0.12 }));
                    }
                    for k in 0..3 {
                        let o = 3.0 + k as f32 * 3.5;
                        let dc = if gh && k == 0 { col.accent } else { col.muted };
                        gp.circle_filled(Pos2::new(card.max.x - o, card.max.y - 3.0), 1.1, dc);
                        gp.circle_filled(Pos2::new(card.max.x - 3.0, card.max.y - o), 1.1, dc);
                    }
                }
            }
        }
    }

    // ---------- 处理拖拽 / 缩放状态
    if let Some(d) = app.ov_drag.clone() {
        let ptr = ctx.input(|k| k.pointer.interact_pos().or(k.pointer.latest_pos()));
        let primary_down = ctx.input(|k| k.pointer.primary_down());
        if let Some(pos) = ptr {
            let dcol = ((pos.x - d.start.x) / (colw + GAP)).round() as i32;
            let drow = ((pos.y - d.start.y) / ROW_H).round() as i32;
            let moving = dcol != 0 || drow != 0;
            if let Some(inst) = app.dash.inst.iter_mut().find(|x| x.key == d.key) {
                let Some(tpl) = dash::tpl(&inst.tpl) else { app.ov_drag = None; return };
                if d.mode == 0 {
                    if moving {
                        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                    }
                    inst.x = (d.ox + dcol).clamp(0, dash::COLS - d.ow);
                    inst.y = (d.oy + drow).max(0);
                } else {
                    let mut nx = d.ox;
                    let mut ny = d.oy;
                    let mut nw = d.ow;
                    let mut nh = d.oh;
                    if d.mode & 1 != 0 {
                        let cand = (d.ox + dcol).clamp(0, d.ox + d.ow - tpl.min_w);
                        nw = d.ow + (d.ox - cand);
                        nx = cand;
                    }
                    if d.mode & 2 != 0 {
                        nw = (d.ow + dcol).clamp(tpl.min_w, dash::COLS - d.ox);
                    }
                    if d.mode & 4 != 0 {
                        let cand = (d.oy + drow).clamp(0, d.oy + d.oh - tpl.min_h);
                        nh = d.oh + (d.oy - cand);
                        ny = cand;
                    }
                    if d.mode & 8 != 0 {
                        nh = (d.oh + drow).max(tpl.min_h);
                    }
                    inst.x = nx;
                    inst.y = ny;
                    inst.w = nw;
                    inst.h = nh;
                }
            }
        }
        if !primary_down {
            app.dash.resolve_overlaps();
            app.ov_drag = None;
            out.dirty = true;
        } else if d.mode == 0 {
            ctx.request_repaint();
        }
    }

    // ---------- 应用副作用
    if let Some(t) = out.copy.clone() {
        ctx.copy_text(t);
    }
    let posts = std::mem::take(&mut out.posts);
    for (path, body, toast) in posts {
        app.api.post(path, body, Some(toast), vec!["stats", "series", "view"]);
    }
    if let Some(m) = out.new_min {
        app.series_min = m;
        app.fail_at.remove("series");
        app.api.get_force("series", &format!("/api/series?minutes={m}"));
    }
    if out.force {
        app.force_all();
    }
    if out.dirty {
        app.save_prefs();
    }
    if let Some(v) = out.go_view {
        app.set_view(v);
    }
    if let Some(t) = out.toast.clone() {
        app.toast = Some((t, Instant::now()));
    }
    // ---------- 浮层（最上层）
    ovpanels::draw(app, &ctx, col);
}

/// 卡片上的复合动效：Spotlight / Border Beam / Shimmer / Marquee / Tilt。
/// 全部只在悬停时出现，并且 `hover_elapsed` 最多驱动 1 秒重绘，之后静止。
#[allow(clippy::too_many_arguments)]
fn draw_card_fx(ctx: &egui::Context, _ui: &mut Ui, p: &Painter, r: Rect, col: &Colors, inst: &Inst, motion: &Motion, hovered: bool, lift_e: f32) {
    if !hovered || !motion.enabled || motion.reduce_motion {
        return;
    }
    let key = inst.key.as_str();
    let dark = col.dark;
    let radius = CornerRadius::same(14);
    // Spotlight / Tilt：跟随指针的柔光
    if inst.fx_on(motion, "spotlight") || inst.fx_on(motion, "tilt") {
        if let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) {
            if r.contains(pos) {
                let mut c = pos - r.center();
                if inst.fx_on(motion, "tilt") {
                    c *= 1.35;
                }
                let center = (r.center() + c).clamp(r.min + Vec2::splat(10.0), r.max - Vec2::splat(10.0));
                let rad = if inst.fx_on(motion, "tilt") { 130.0 } else { 170.0 };
                let alpha = if inst.fx_on(motion, "tilt") { if inst.fx_on(motion, "spotlight") { 0.20 } else { 0.13 } } else { 0.14 };
                let c0 = pt::a(if inst.fx_on(motion, "tilt") && !inst.fx_on(motion, "spotlight") { Color32::WHITE } else { col.accent }, if dark { alpha * 0.9 } else { alpha });
                let c1 = pt::a(col.accent, 0.0);
                let clip = p.with_clip_rect(r.shrink(1.0));
                let mut m = egui::Mesh::default();
                let seg = 28usize;
                let ci = m.vertices.len() as u32;
                m.colored_vertex(center, c0);
                for k in 0..=seg {
                    let ang = k as f32 / seg as f32 * std::f32::consts::TAU;
                    m.colored_vertex(center + Vec2::new(ang.cos(), ang.sin()) * rad, c1);
                }
                for k in 0..seg as u32 {
                    m.add_triangle(ci, ci + 1 + k, ci + 2 + k);
                }
                clip.add(egui::Shape::mesh(m));
            }
        }
    }
    // Border Beam / Shimmer / Marquee：一次性 1 秒高光
    if inst.fx_on(motion, "borderBeam") || inst.fx_on(motion, "shimmer") || inst.fx_on(motion, "marquee") {
        if let Some(el) = hover_elapsed(ctx, egui::Id::new(("ovfx", key)), hovered) {
            let clip = p.with_clip_rect(r.shrink(0.5));
            if inst.fx_on(motion, "borderBeam") && el < 1.0 {
                let per = 2.0 * (r.width() + r.height());
                let at = |t: f32| -> Pos2 {
                    let d = (t.rem_euclid(1.0)) * per;
                    let (w, h) = (r.width(), r.height());
                    if d < w { Pos2::new(r.min.x + d, r.min.y) }
                    else if d < w + h { Pos2::new(r.max.x, r.min.y + (d - w)) }
                    else if d < 2.0 * w + h { Pos2::new(r.max.x - (d - w - h), r.max.y) }
                    else { Pos2::new(r.min.x, r.max.y - (d - 2.0 * w - h)) }
                };
                let head = el * 1.15;
                let segs = 14;
                for k in 0..segs {
                    let t0 = head - (k as f32) * 0.006;
                    let t1 = head - ((k + 1) as f32) * 0.006;
                    let fade = 1.0 - k as f32 / segs as f32;
                    let a = fade * fade * (if dark { 0.95 } else { 0.85 });
                    let pts: Vec<Pos2> = (0..=6).map(|j| at(t0 + (t1 - t0) * j as f32 / 6.0)).collect();
                    clip.add(egui::Shape::line(pts, Stroke::new(2.2, pt::a(col.accent, a))));
                }
                let hp = at(head);
                clip.circle_filled(hp, 3.2, pt::a(Color32::WHITE, 0.9));
                clip.circle_filled(hp, 6.0, pt::a(col.accent, 0.32));
            }
            if inst.fx_on(motion, "shimmer") && el < 0.9 {
                let k = (el / 0.9).clamp(0.0, 1.0);
                let band_w = (r.width() * 0.22).max(40.0);
                let x = r.min.x - band_w + (r.width() + band_w) * k;
                let top = r.min.y + 3.0;
                let bot = r.min.y + TITLE_H + 6.0;
                let skew = 16.0f32;
                let poly = vec![
                    Pos2::new(x, top),
                    Pos2::new(x + band_w * 0.5, top),
                    Pos2::new(x + band_w * 0.5 - skew, bot),
                    Pos2::new(x - skew, bot),
                ];
                let alpha = if dark { 0.10 } else { 0.28 };
                let clip2 = p.with_clip_rect(Rect::from_min_max(r.min + Vec2::splat(1.0), Pos2::new(r.max.x - 1.0, bot)));
                clip2.add(egui::Shape::convex_polygon(poly, Color32::from_rgba_unmultiplied(255, 255, 255, (alpha * 255.0) as u8), Stroke::NONE));
            }
            if inst.fx_on(motion, "marquee") && el < 1.0 {
                let k = el.clamp(0.0, 1.0);
                let y = r.max.y - 2.2;
                let wbar = (r.width() * 0.3).max(24.0);
                let x = r.min.x + (r.width() - wbar) * k;
                let bar = Rect::from_min_size(Pos2::new(x, y), Vec2::new(wbar, 2.0));
                let clip3 = p.with_clip_rect(Rect::from_min_max(r.min, r.max - Vec2::splat(1.0)));
                clip3.rect_filled(bar, CornerRadius::same(1), pt::a(col.accent, 0.55));
            }
        }
    }
    let _ = (lift_e, radius);
}

