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
            // v0.2.490：与高星主题的饱和语义色对齐（浅色下取 tone-700 保证对比度）。
            Tone::Green => Color32::from_rgb(4, 120, 87),
            Tone::Blue => Color32::from_rgb(3, 105, 161),
            Tone::Violet => Color32::from_rgb(109, 40, 217),
            Tone::Amber => Color32::from_rgb(180, 83, 9),
            Tone::Rose => Color32::from_rgb(190, 18, 60),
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
    // v0.2.497：恢复投影 / 顶部高光线 / 选中强调色外圈。
    if active {
        pt::glow(p, r, pt::R_CTRL, col.accent, if dark { 0.30 } else { 0.22 }, 9);
    } else if hov {
        pt::glow(p, r, pt::R_CTRL, col.accent, if dark { 0.20 } else { 0.14 }, 9);
    }
    pt::shadow(p, r, pt::R_CTRL, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.38 } else { 0.12 }));
    pt::boxed(p, r, pt::R_CTRL, bg, Stroke::new(1.0, bd));
    // v0.2.5xx：胶囊玻璃化 —— 顶部内侧柔光 + 底部内侧受光，激活态更凸、普通态也有受光。
    let (g_top, g_bot) = if active {
        (
            pt::a(col.accent, if dark { 0.20 } else { 0.12 }),
            pt::a(col.accent, if dark { 0.02 } else { 0.015 }),
        )
    } else if hov {
        (
            pt::a(Color32::WHITE, if dark { 0.09 } else { 0.55 }),
            pt::a(Color32::WHITE, 0.0),
        )
    } else {
        (
            pt::a(Color32::WHITE, if dark { 0.045 } else { 0.35 }),
            pt::a(Color32::WHITE, 0.0),
        )
    };
    grad_v_round(p, r, pt::R_CTRL, g_top, g_bot);
    card_bottom_lit(p, r, pt::R_CTRL, Color32::WHITE, if active { if dark { 0.12 } else { 0.14 } } else if hov { if dark { 0.09 } else { 0.10 } } else { if dark { 0.04 } else { 0.0 } });
    pt::top_hl(p, r, pt::R_CTRL, dark, if active { 1.0 } else { 0.9 });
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
    // v0.2.495：去掉全大写眉标与三层光晕竖条，用 22pt 标题 + 12.5pt 说明直接建立层级。
    // v0.2.5xx：页头光影层次 —— 标题后方一团极淡的强调色柔光晕（静态，不驱动重绘；椭圆完整落在页头内，不产生硬裁切）。
    soft_bloom(&p, r, Pos2::new(hx + 132.0, hy + 40.0), 132.0, 44.0, col.accent, if dark { 0.11 } else { 0.07 }, 18);
    pt::tl(&p, "运行概览", hx, hy + 20.0, 22.0, true, ink);
    pt::tl(&p, "站点、账号与流量的实时总览，可拖拽重排并逐块定制", hx, hy + 44.0, 12.5, false, muted);
    let mut rx = r.max.x;
    // 刷新
    let rr = Rect::from_min_size(Pos2::new(rx - 32.0, pcy - 16.0), Vec2::splat(32.0));
    let resp = ui.interact(rr, egui::Id::new("ov_refresh"), Sense::click());
    let resp = resp.on_hover_text("刷新全部数据：立即重新拉取站点、账号、流量与账本统计");
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    // v0.2.497：页头工具按钮恢复光影 —— 投影 + 顶部高光 + 悬停强调色光晕。
    pt::glow(&p, rr, pt::R_CTRL, col.accent, if dark { 0.30 } else { 0.22 } * if hov { 1.0 } else { 0.0 }, 10);
    pt::shadow(&p, rr, pt::R_CTRL, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.38 } else { 0.12 }));
    if hov {
        pt::boxed(&p, rr, pt::R_CTRL, pt::mix(base_fill, col.accent, if dark { 0.14 } else { 0.09 }), Stroke::new(1.0, pt::a(col.accent, 0.50)));
    } else {
        pt::boxed(&p, rr, pt::R_CTRL, base_fill, Stroke::new(1.0, pt::a(input_border, 0.9)));
    }
    pt::top_hl(&p, rr, pt::R_CTRL, dark, 0.9);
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
    pt::glow(&p, lr, pt::R_CTRL, col.accent, if dark { 0.30 } else { 0.22 } * if locked { 1.0 } else if lhov { 0.7 } else { 0.0 }, 10);
    pt::shadow(&p, lr, pt::R_CTRL, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.38 } else { 0.12 }));
    if locked {
        pt::boxed(&p, lr, pt::R_CTRL, col.accent_soft(if dark { 52 } else { 34 }), Stroke::new(1.0, pt::a(col.accent, 0.55)));
    } else if lhov {
        pt::boxed(&p, lr, pt::R_CTRL, pt::mix(base_fill, col.accent, if dark { 0.14 } else { 0.09 }), Stroke::new(1.0, pt::a(col.accent, 0.50)));
    } else {
        pt::boxed(&p, lr, pt::R_CTRL, base_fill, Stroke::new(1.0, pt::a(input_border, 0.95)));
    }
    pt::top_hl(&p, lr, pt::R_CTRL, dark, 0.9);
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
    // v0.2.497：分段控件轨道置于浅凹槽（顶部内阴影 + 底部高光），滑块恢复投影与柔光。
    let track_fill = pt::mix(base_fill, col.ink, if dark { 0.085 } else { 0.05 });
    pt::shadow(&p, seg, pt::R_CTRL, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.34 } else { 0.10 }));
    pt::boxed(&p, seg, pt::R_CTRL, track_fill, Stroke::new(1.0, pt::a(input_border, 0.95)));
    p.hline(
        egui::Rangef::new(seg.min.x + pt::R_CTRL as f32, seg.max.x - pt::R_CTRL as f32),
        seg.min.y + 1.0,
        Stroke::new(1.0, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.30 } else { 0.09 })),
    );
    p.hline(
        egui::Rangef::new(seg.min.x + pt::R_CTRL as f32, seg.max.x - pt::R_CTRL as f32),
        seg.max.y - 0.5,
        Stroke::new(1.0, pt::a(Color32::WHITE, if dark { 0.07 } else { 0.70 })),
    );
    // Sliding animated active thumb behind preset labels
    let active_idx = presets.iter().position(|(pid, _, _)| app.dash.preset == *pid).unwrap_or(0);
    let mut target_sx = seg.min.x + 3.0;
    for k in 0..active_idx {
        target_sx += item_w[k];
    }
    let target_sw = item_w[active_idx];
    let sx_id = egui::Id::new("rg_ov_seg_x");
    let sw_id = egui::Id::new("rg_ov_seg_w");
    let mut cur_sx = ui.ctx().data(|d| d.get_temp::<f32>(sx_id)).unwrap_or(target_sx);
    let mut cur_sw = ui.ctx().data(|d| d.get_temp::<f32>(sw_id)).unwrap_or(target_sw);
    if (target_sx - cur_sx).abs() > 0.3 || (target_sw - cur_sw).abs() > 0.3 {
        cur_sx += (target_sx - cur_sx) * 0.28;
        cur_sw += (target_sw - cur_sw) * 0.28;
        ui.ctx().data_mut(|d| {
            d.insert_temp(sx_id, cur_sx);
            d.insert_temp(sw_id, cur_sw);
        });
        ui.ctx().request_repaint();
    } else if (cur_sx - target_sx).abs() > 0.001 || (cur_sw - target_sw).abs() > 0.001 {
        cur_sx = target_sx;
        cur_sw = target_sw;
        ui.ctx().data_mut(|d| {
            d.insert_temp(sx_id, cur_sx);
            d.insert_temp(sw_id, cur_sw);
        });
    }
    let thumb_r = Rect::from_min_size(Pos2::new(cur_sx, seg.min.y + 3.0), Vec2::new(cur_sw, seg_h - 6.0));
    let thumb_fill = if dark { pt::mix(col.elevated, col.accent, 0.16) } else { col.surface };
    pt::glow(&p, thumb_r, pt::R_SMALL, col.accent, if dark { 0.32 } else { 0.22 }, 9);
    pt::shadow(&p, thumb_r, pt::R_SMALL, [0, 2], 5, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.44 } else { 0.15 }));
    pt::boxed(&p, thumb_r, pt::R_SMALL, thumb_fill, Stroke::new(1.0, pt::a(pt::mix(input_border, col.accent, 0.58), if dark { 0.92 } else { 0.88 })));
    // 滑块顶部内侧强调色柔光 + 底部内侧受光：让激活项像一片凸起的玻璃。
    card_sheen(&p, thumb_r, pt::R_SMALL, pt::a(col.accent, if dark { 0.16 } else { 0.11 }), (thumb_r.height() * 0.55).min(18.0));
    card_bottom_lit(&p, thumb_r, pt::R_SMALL, Color32::WHITE, if dark { 0.10 } else { 0.10 });
    pt::top_hl(&p, thumb_r, pt::R_SMALL, dark, 0.95);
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
        if !active && hov {
            // 悬停未选中项：一层极淡的玻璃底 + 细描边 + 顶部微光。
            let hr = ir.shrink(1.0);
            pt::boxed(&p, hr, pt::R_SMALL.saturating_sub(1), pt::mix(track_fill, col.accent, if dark { 0.10 } else { 0.055 }), Stroke::new(1.0, pt::a(col.accent, if dark { 0.22 } else { 0.16 })));
            pt::top_hl(&p, hr, pt::R_SMALL.saturating_sub(1), dark, 0.55);
        }
        let fg = if active { col.accent } else if hov { col.ink } else { muted };
        pt::tm(&p, label, ir.center().x, pcy, 12.0, active, fg);
        if active {
            // 选中项底部 1px 强调色指示短线（分段控件的锚点），两端渐隐。
            let iw2 = (item_w[i] * 0.34).clamp(10.0, 34.0);
            let cx = ir.center().x;
            let y = thumb_r.max.y - 2.0;
            let clear = pt::a(col.accent, 0.0);
            let ac = pt::a(col.accent, if dark { 0.85 } else { 0.75 });
            pt::grad_rect_h(&p, Rect::from_min_max(Pos2::new(cx - iw2 * 0.5, y - 0.5), Pos2::new(cx, y + 0.5)), clear, ac);
            pt::grad_rect_h(&p, Rect::from_min_max(Pos2::new(cx, y - 0.5), Pos2::new(cx + iw2 * 0.5, y + 0.5)), ac, clear);
        }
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
    let cy2 = hy + 70.0;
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
    // v0.2.497：芯片恢复投影 + 顶部高光 + 展开态强调色柔光。
    if chip_active {
        pt::glow(&p, chip, pt::R_CTRL, col.accent, if dark { 0.30 } else { 0.22 }, 10);
    } else if cr.hovered() {
        pt::glow(&p, chip, pt::R_CTRL, col.accent, if dark { 0.18 } else { 0.12 }, 10);
    }
    pt::shadow(&p, chip, pt::R_CTRL, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.36 } else { 0.11 }));
    pt::boxed(&p, chip, pt::R_CTRL, chip_bg, Stroke::new(1.0, chip_bd));
    pt::top_hl(&p, chip, pt::R_CTRL, dark, 0.9);
    let ib = Rect::from_center_size(Pos2::new(chip.min.x + 17.0, cy2), Vec2::splat(18.0));
    p.rect_filled(ib, CornerRadius::same(pt::R_SMALL), if chip_active { pt::a(col.accent, if dark { 0.20 } else { 0.12 }) } else { pt::mix(base_fill, col.ink, if dark { 0.06 } else { 0.035 }) });
    pt::icon(&p, Rect::from_center_size(Pos2::new(chip.min.x + 17.0, cy2), Vec2::splat(12.5)), Icon::Grid, if chip_active || cr.hovered() { col.accent } else { ink }, if chip_active || cr.hovered() { 1.6 } else { 1.4 });
    pt::tl(&p, chip_lbl, chip.min.x + 30.0, cy2, 12.0, false, ink);
    pt::tl(&p, &chip_cnt, chip.min.x + 30.0 + pt::tw(&p, chip_lbl, &f) + 8.0, cy2, 11.0, false, muted);
    if cr.clicked() {
        app.mod_panel = !app.mod_panel;
        app.fx_panel = false;
        app.ov_menu = None;
        app.ov_anchor = Some(chip);
    }
    let hint = if app.dash.locked { "布局已锁定，解锁后可拖拽标题栏重排、四边四角缩放、双击标题改名" } else { "拖拽标题栏重排，四边四角缩放，双击标题改名" };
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
        // v0.2.495：空态卡片与普通面板同一语言 —— 中性卡面 + 发丝描边 + 发丝落影，不加装饰线。
        pt::card_elev(&p, er, col.dark, 0.0);
        pt::boxed(
            &p,
            er,
            pt::R_CARD,
            pt::card_bg(col),
            Stroke::new(1.0, pt::mix(col.border, col.ink, if col.dark { 0.08 } else { 0.04 })),
        );
        // v0.2.5xx：空态卡沿用同一套玻璃语言（通用顶部柔光 + 底部内侧受光）。
        card_sheen(&p, er, pt::R_CARD, pt::a(col.accent, if col.dark { 0.085 } else { 0.065 }), 48.0);
        card_bottom_lit(&p, er, pt::R_CARD, Color32::WHITE, if col.dark { 0.055 } else { 0.0 });
        p.text(Pos2::new(er.center().x, er.center().y - 14.0), Align2::CENTER_CENTER, "总览还是空的", pt::bold_font(15.0), col.ink);
        p.text(Pos2::new(er.center().x, er.center().y + 8.0), Align2::CENTER_CENTER, "从「模块管理」勾选积木，或直接套用一个预设", pt::ui_font(12.0), col.muted);
        let br = Rect::from_center_size(Pos2::new(er.center().x, er.center().y + 36.0), Vec2::new(124.0, 30.0));
        let resp = ui.interact(br, egui::Id::new("ov_empty_open"), Sense::click())
            .on_hover_text("打开模块管理面板：勾选积木开始搭建总览");
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let bpressed = resp.is_pointer_button_down_on();
        let bfill = if bpressed {
            pt::mix(col.accent, col.ink, if col.dark { 0.26 } else { 0.30 })
        } else if resp.hovered() {
            pt::mix(col.accent, col.ink, if col.dark { 0.10 } else { 0.14 })
        } else {
            col.accent
        };
        let bdraw = br.translate(Vec2::new(0.0, if bpressed { 1.0 } else { 0.0 }));
        p.rect_filled(bdraw, CornerRadius::same(pt::R_CTRL), bfill);
        p.text(bdraw.center(), Align2::CENTER_CENTER, "打开模块管理", pt::bold_font(12.0), pt::primary_fg(col));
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
        let lift_e = if lift_fx {
            ctx.animate_bool_with_time(egui::Id::new(("ovhov", key.as_str())), hovered, 0.15)
        } else {
            0.0
        };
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
            // v0.2.5xx：卡片外壳玻璃化精修 —— 悬停强调色环境光 + 双侧光晕 + 顶部高光 + 通用顶部柔光 + 底部内侧受光 + 角落 Bloom。
            let hover_edge = motion.enabled && !motion.reduce_motion && lift_e > 0.002;
            let is_hero_card = tpl.id == "hero";
            let cr = pt::R_CARD;
            let lift_a = if lift_fx { lift_e.clamp(0.0, 1.0) } else { 0.0 };
            pt::card_elev(&p, r, dark, lift_a);
            let halo_a = if hover_edge {
                (if dark { 0.34 } else { 0.24 }) * lift_a
            } else if is_hero_card {
                if dark { 0.18 } else { 0.10 }
            } else {
                0.0
            };
            if halo_a > 0.004 {
                pt::glow(&p, r, cr, col.accent, halo_a, if hover_edge { 16 } else { 18 });
            }
            let bd = if hover_edge {
                pt::mix(col.border, col.accent, (if dark { 0.62 } else { 0.50 }) * lift_e)
            } else if is_hero_card {
                pt::mix(col.border, col.accent, if dark { 0.28 } else { 0.18 })
            } else {
                pt::a(col.border, if dark { 0.95 } else { 0.9 })
            };
            if is_hero_card && !glass {
                pt::paint_tex(&p, &app.grads.hero, r, cr, Stroke::new(1.0, bd));
            } else {
                let fill = if glass {
                    let base = if dark { col.elevated } else { col.surface };
                    Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), if dark { 205 } else { 215 })
                } else {
                    pt::card_bg(col)
                };
                p.rect_filled(r, CornerRadius::same(cr), fill);
                p.rect(r, CornerRadius::same(cr), Color32::TRANSPARENT, Stroke::new(1.0, bd), StrokeKind::Inside);
            }
            // Studio glass tapered top specular highlight
            pt::top_hl(&p, r, cr, dark, if is_hero_card { 1.15 } else { 0.95 });
            // 通用顶部柔光：普通卡 / 玻璃卡 / 悬停卡各一档极低透明度；hero 非玻璃已由烘焙贴图承担，不重复叠加。
            if !(is_hero_card && !glass) {
                let (sheen_top, sheen_depth) = if glass {
                    (
                        Color32::from_rgba_unmultiplied(255, 255, 255, if dark { 24 } else { 96 }),
                        (r.height() * 0.38).min(64.0),
                    )
                } else if is_hero_card {
                    (
                        pt::a(Color32::WHITE, if dark { 0.055 } else { 0.10 }),
                        (r.height() * 0.34).min(58.0),
                    )
                } else {
                    let hover_k = if hover_edge { lift_a } else { 0.0 };
                    (
                        pt::a(
                            col.accent,
                            (if dark { 0.075 } else { 0.075 }) + (if dark { 0.055 } else { 0.07 }) * hover_k,
                        ),
                        (r.height() * 0.30).min(52.0),
                    )
                };
                card_sheen(&p, r, cr, sheen_top, sheen_depth);
            }
            // 底部内侧受光发丝线（光源自下反射；悬停时更亮一点）。
            let bottom_lit = if hover_edge {
                (if dark { 0.14 } else { 0.16 }) * lift_a + if is_hero_card { 0.05 } else { 0.0 }
            } else if is_hero_card {
                if dark { 0.10 } else { 0.07 }
            } else if dark {
                0.055
            } else {
                0.0
            };
            card_bottom_lit(&p, r, cr, Color32::WHITE, bottom_lit);
            // 角落 Bloom：左上强调色余光（与顶部高光衔接），悬停时略微增强；hero 额外加一团右上副色反光。
            let inner_clip = r.shrink(1.0);
            let bloom_k = if hover_edge { lift_a } else { 0.0 };
            soft_bloom(
                &p,
                inner_clip,
                Pos2::new(r.min.x + r.width() * 0.10, r.min.y + 1.0),
                (r.width() * 0.42).max(90.0),
                66.0,
                col.accent,
                (if dark { 0.075 } else { 0.06 }) + (if dark { 0.055 } else { 0.055 }) * bloom_k,
                16,
            );
            if is_hero_card {
                soft_bloom(
                    &p,
                    inner_clip,
                    Pos2::new(r.max.x - r.width() * 0.06, r.min.y + 2.0),
                    (r.width() * 0.34).max(80.0),
                    62.0,
                    pt::mix(col.accent, Tone::Violet.c500(), if dark { 0.45 } else { 0.32 }),
                    if hover_edge {
                        (if dark { 0.09 } else { 0.065 }) + 0.03 * lift_a
                    } else {
                        if dark { 0.09 } else { 0.065 }
                    },
                    14,
                );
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
        let tfont = pt::bold_font(13.0);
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
                if resp.has_focus() {
                    // 改名输入框聚焦：极淡柔光提示正在编辑（先画光晕再描边）。
                    pt::glow(&p, er, 6, col.accent, if dark { 0.22 } else { 0.14 }, 7);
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
                // v0.2.495：去掉标题前的强调色刻度（与页头 / 卡片标题重复），标题从 x+14 起排。
                pt::tl(&p, &shown, rect.min.x + 14.0 + tdx, tcy + tdy, 13.0, true, col.ink);
                // 标题旁副标题（模块说明）
                if !tpl.desc.is_empty() {
                    let sf = pt::ui_font(11.0);
                    let stw = pt::tw(&p, &shown, &tfont);
                    let sub_max = title_area_w - stw - 12.0;
                    if sub_max > 30.0 {
                        let sd = fit_text(&p, tpl.desc, sub_max, &sf);
                        p.text(Pos2::new(rect.min.x + 14.0 + stw + 8.0 + tdx, tcy + tdy), Align2::LEFT_CENTER, sd, sf, col.muted);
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
                // v0.2.5xx：控件玻璃态精修 —— 悬停 光晕 + 渐变底 + 细描边 + 顶部高光 + 按下内收；关闭键走玫瑰语义。
                let hov = resp.hovered();
                let pressed = hov && resp.is_pointer_button_down_on();
                let is_close = *tag == "close";
                let rose = Tone::Rose.c500();
                if hov {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if is_open {
                    pt::glow(&p, br, pt::R_SMALL, col.accent, if dark { 0.30 } else { 0.22 }, 9);
                    p.rect_filled(br, CornerRadius::same(pt::R_SMALL), col.accent_soft(if dark { 44 } else { 30 }));
                    grad_v_round(
                        &p,
                        br,
                        pt::R_SMALL,
                        pt::a(col.accent, if dark { 0.28 } else { 0.19 }),
                        pt::a(col.accent, if dark { 0.12 } else { 0.08 }),
                    );
                    p.rect_stroke(br, CornerRadius::same(pt::R_SMALL), Stroke::new(1.0, pt::a(col.accent, if dark { 0.50 } else { 0.40 })), StrokeKind::Inside);
                    pt::top_hl(&p, br, pt::R_SMALL, dark, 0.9);
                } else if hov {
                    let (gc, grad_top, grad_bot, fill_k) = if is_close {
                        (
                            rose,
                            pt::a(rose, if dark { 0.30 } else { 0.18 }),
                            pt::a(rose, if dark { 0.10 } else { 0.07 }),
                            pt::a(rose, if dark { 0.14 } else { 0.08 }),
                        )
                    } else {
                        (
                            col.accent,
                            pt::a(col.accent, if dark { 0.20 } else { 0.12 }),
                            pt::a(col.accent, if dark { 0.06 } else { 0.045 }),
                            col.soft(if dark { 56 } else { 44 }),
                        )
                    };
                    pt::glow(&p, br, pt::R_SMALL, gc, if pressed { if dark { 0.24 } else { 0.16 } } else if dark { 0.36 } else { 0.24 }, 9);
                    p.rect_filled(br, CornerRadius::same(pt::R_SMALL), fill_k);
                    if pressed {
                        grad_v_round(
                            &p,
                            br,
                            pt::R_SMALL,
                            pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.24 } else { 0.10 }),
                            pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.04 } else { 0.0 }),
                        );
                    } else {
                        grad_v_round(&p, br, pt::R_SMALL, grad_top, grad_bot);
                    }
                    p.rect_stroke(
                        br,
                        CornerRadius::same(pt::R_SMALL),
                        Stroke::new(1.0, pt::a(gc, if is_close { if dark { 0.42 } else { 0.34 } } else if dark { 0.38 } else { 0.30 })),
                        StrokeKind::Inside,
                    );
                    pt::top_hl(&p, br, pt::R_SMALL, dark, 0.82);
                }
                let ic_col = if is_open {
                    col.accent
                } else if hov {
                    if is_close {
                        if dark { Tone::Rose.c500() } else { Tone::Rose.c600() }
                    } else {
                        col.ink
                    }
                } else {
                    col.muted
                };
                let ic_rect = Rect::from_center_size(br.center() + Vec2::new(0.0, if pressed { 0.5 } else { 0.0 }), Vec2::splat(13.5));
                pt::icon(&p, ic_rect, *icon, ic_col, if hov || is_open { 1.55 } else { 1.4 });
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
                // v0.2.5xx：悬停边缘时沿对应卡边描一道很淡的强调色高光线；拖拽缩放中保持可见。
                let sizing_me = matches!(&app.ov_drag, Some(d) if d.key == key && d.mode == *zn);
                let zone_active = resp.hovered() || sizing_me;
                if zone_active {
                    let ea = if sizing_me { 0.62 } else { 0.50 };
                    let ec = pt::a(col.accent, ea);
                    let halo_a = if sizing_me { 0.12 } else { 0.08 };
                    let clear = pt::a(col.accent, 0.0);
                    let eq = 8.0f32;
                    let z = *zn;
                    let mut ep = ui.painter().clone();
                    ep.multiply_opacity(opacity);
                    if z >= 5 {
                        // 角区：仅描出该角对应的两条短边 + 一团柔光
                        let l = z == 5 || z == 9;
                        let t = z == 5 || z == 10;
                        let cx = if l { card.min.x + 1.0 } else { card.max.x - 1.0 };
                        let cy = if t { card.min.y + 1.0 } else { card.max.y - 1.0 };
                        let hx = if l { cx + eq } else { cx - eq };
                        let hy = if t { cy + eq } else { cy - eq };
                        soft_bloom(&ep, Rect::from_min_max(card.min + Vec2::splat(1.0), card.max - Vec2::splat(1.0)), Pos2::new(cx, cy), 20.0, 20.0, col.accent, if sizing_me { 0.22 } else { 0.16 }, 10);
                        ep.line_segment([Pos2::new(cx, cy), Pos2::new(hx, cy)], Stroke::new(1.6, ec));
                        ep.line_segment([Pos2::new(cx, cy), Pos2::new(cx, hy)], Stroke::new(1.6, ec));
                    } else {
                        if z & 1 != 0 || z & 2 != 0 {
                            let left_edge = z & 1 != 0;
                            let x = if left_edge { card.min.x + 0.8 } else { card.max.x - 0.8 };
                            let y0 = card.min.y + 10.0;
                            let y1 = card.max.y - 10.0;
                            if y1 > y0 + 4.0 {
                                let mid = (y0 + y1) * 0.5;
                                // 光晕：向卡内一侧偏移的 4px 渐隐带
                                let hx0 = if left_edge { x } else { x - 4.0 };
                                pt::grad_rect_v(&ep, Rect::from_min_max(Pos2::new(hx0, y0), Pos2::new(hx0 + 4.0, mid)), clear, pt::a(col.accent, halo_a));
                                pt::grad_rect_v(&ep, Rect::from_min_max(Pos2::new(hx0, mid), Pos2::new(hx0 + 4.0, y1)), pt::a(col.accent, halo_a), clear);
                                // 亮线
                                pt::grad_rect_v(&ep, Rect::from_min_max(Pos2::new(x - 0.8, y0), Pos2::new(x + 0.8, mid)), clear, ec);
                                pt::grad_rect_v(&ep, Rect::from_min_max(Pos2::new(x - 0.8, mid), Pos2::new(x + 0.8, y1)), ec, clear);
                            }
                        }
                        if z & 4 != 0 || z & 8 != 0 {
                            let top_edge = z & 4 != 0;
                            let y = if top_edge { card.min.y + 0.8 } else { card.max.y - 0.8 };
                            let x0 = card.min.x + 10.0;
                            let x1 = card.max.x - 10.0;
                            if x1 > x0 + 4.0 {
                                let mid = (x0 + x1) * 0.5;
                                let hy0 = if top_edge { y } else { y - 4.0 };
                                pt::grad_rect_h(&ep, Rect::from_min_max(Pos2::new(x0, hy0), Pos2::new(mid, hy0 + 4.0)), clear, pt::a(col.accent, halo_a));
                                pt::grad_rect_h(&ep, Rect::from_min_max(Pos2::new(mid, hy0), Pos2::new(x1, hy0 + 4.0)), pt::a(col.accent, halo_a), clear);
                                pt::grad_rect_h(&ep, Rect::from_min_max(Pos2::new(x0, y - 0.8), Pos2::new(mid, y + 0.8)), clear, ec);
                                pt::grad_rect_h(&ep, Rect::from_min_max(Pos2::new(mid, y - 0.8), Pos2::new(x1, y + 0.8)), ec, clear);
                            }
                        }
                    }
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
                    gp.multiply_opacity(opacity);
                    let gh = resp.hovered() || sizing_me;
                    let grip_a = if gh { 0.95 } else { 0.38 };
                    let gc = Pos2::new(card.max.x - 7.5, card.max.y - 7.5);
                    if gh {
                        // v0.2.5xx：悬停 / 缩放中 —— 强调色柔光 Bloom + 光晕底盘 + 外环，握柄点更清晰。
                        soft_bloom(&gp, Rect::from_min_max(card.min + Vec2::splat(1.0), card.max - Vec2::splat(1.0)), gc, 24.0, 24.0, col.accent, if sizing_me { 0.34 } else { 0.26 }, 10);
                        gp.circle_stroke(gc, 8.6, Stroke::new(1.0, pt::a(col.accent, if sizing_me { 0.50 } else { 0.34 })));
                    }
                    gp.circle_filled(gc, if gh { 11.5 } else { 10.0 }, pt::a(col.accent, if gh { if dark { 0.20 } else { 0.14 } } else { if dark { 0.07 } else { 0.04 } }));
                    let dot_on = if dark { col.accent } else { col.accent };
                    for k in 0..3 {
                        let o = 3.4 + k as f32 * 3.6;
                        let rad = 1.15 + if gh && k == 0 { 0.25 } else { 0.0 };
                        let dc = if gh && k == 0 { dot_on } else { pt::a(col.muted, grip_a) };
                        gp.circle_filled(Pos2::new(card.max.x - o, card.max.y - 3.2), rad, dc);
                        gp.circle_filled(Pos2::new(card.max.x - 3.2, card.max.y - o), rad, dc);
                        if gh && k == 0 {
                            gp.circle_filled(Pos2::new(card.max.x - o - 0.35, card.max.y - 3.55), 0.45, pt::a(Color32::WHITE, 0.62));
                            gp.circle_filled(Pos2::new(card.max.x - 3.55, card.max.y - o - 0.35), 0.45, pt::a(Color32::WHITE, 0.62));
                        }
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

/// 卡片内侧顶部柔光渐变（3 行网格：顶边按圆角内收、中段柔和过渡、底部完全透明）。
fn card_sheen(p: &Painter, r: Rect, cr: u8, top: Color32, depth: f32) {
    if depth <= 2.0 || r.width() <= 24.0 || top.a() == 0 {
        return;
    }
    let rows: [(f32, f32, f32); 3] = [(0.0, cr as f32 * 0.85, 1.0), (0.36, cr as f32 * 0.42, 0.40), (1.0, 0.0, 0.0)];
    let y0 = r.min.y + 1.0;
    let y1 = (y0 + depth).min(r.max.y - 1.0);
    if y1 <= y0 + 1.0 {
        return;
    }
    let clip = p.with_clip_rect(r.shrink(1.0));
    let mut m = egui::Mesh::default();
    for (t, inset, k) in rows {
        let y = y0 + (y1 - y0) * t;
        // Color32 内部为预乘存储：只缩放 alpha 通道，颜色与 alpha 同比衰减，避免二次预乘变黑。
        let c = Color32::from_rgba_premultiplied(top.r(), top.g(), top.b(), (top.a() as f32 * k).round() as u8);
        m.colored_vertex(Pos2::new(r.min.x + 1.0 + inset, y), c);
        m.colored_vertex(Pos2::new(r.max.x - 1.0 - inset, y), c);
    }
    for k in 0..2u32 {
        let b = k * 2;
        m.add_triangle(b, b + 1, b + 3);
        m.add_triangle(b, b + 3, b + 2);
    }
    clip.add(egui::Shape::mesh(m));
}

/// 底部内侧受光发丝线（中间亮、两端渐隐，仅 1px 高）。
fn card_bottom_lit(p: &Painter, r: Rect, cr: u8, color: Color32, alpha: f32) {
    if r.width() <= 36.0 || r.height() <= 10.0 || alpha <= 0.004 {
        return;
    }
    let h = (cr as f32).max(2.0).min(r.width() * 0.3);
    let x0 = r.min.x + h;
    let x1 = r.max.x - h;
    if x1 <= x0 + 2.0 {
        return;
    }
    let xm = (x0 + x1) * 0.5;
    let y = r.max.y - 1.0;
    let edge = pt::a(color, alpha * 0.08);
    let mid = pt::a(color, alpha);
    let mut m = egui::Mesh::default();
    let i0 = m.vertices.len() as u32;
    m.colored_vertex(Pos2::new(x0, y), edge);
    m.colored_vertex(Pos2::new(x0, y - 1.0), edge);
    m.colored_vertex(Pos2::new(xm, y), mid);
    m.colored_vertex(Pos2::new(xm, y - 1.0), mid);
    m.colored_vertex(Pos2::new(x1, y), edge);
    m.colored_vertex(Pos2::new(x1, y - 1.0), edge);
    m.add_triangle(i0, i0 + 1, i0 + 2);
    m.add_triangle(i0 + 1, i0 + 3, i0 + 2);
    m.add_triangle(i0 + 2, i0 + 3, i0 + 4);
    m.add_triangle(i0 + 3, i0 + 5, i0 + 4);
    p.add(egui::Shape::mesh(m));
}

/// 柔和径向光斑（两圈扇面：中心亮核 → 中圈淡化 → 外圈透明）。用于卡片角落 Bloom 与页头标题光晕。
#[allow(clippy::too_many_arguments)]
fn soft_bloom(p: &Painter, clip_r: Rect, center: Pos2, rx: f32, ry: f32, color: Color32, alpha: f32, segs: usize) {
    if alpha <= 0.004 || rx <= 0.5 || ry <= 0.5 || segs < 3 {
        return;
    }
    // egui 的线性渐变网格是预乘 alpha：白色 / 强调色都按预乘写入，避免二次预乘发暗或发灰。
    let c0 = Color32::from_rgba_premultiplied(
        (color.r() as f32 * alpha).round().clamp(0.0, 255.0) as u8,
        (color.g() as f32 * alpha).round().clamp(0.0, 255.0) as u8,
        (color.b() as f32 * alpha).round().clamp(0.0, 255.0) as u8,
        (alpha * 255.0).round().clamp(0.0, 255.0) as u8,
    );
    let cm_a = alpha * 0.42;
    let cm = Color32::from_rgba_premultiplied(
        (color.r() as f32 * cm_a).round().clamp(0.0, 255.0) as u8,
        (color.g() as f32 * cm_a).round().clamp(0.0, 255.0) as u8,
        (color.b() as f32 * cm_a).round().clamp(0.0, 255.0) as u8,
        (cm_a * 255.0).round().clamp(0.0, 255.0) as u8,
    );
    let c1 = Color32::TRANSPARENT;
    let clip = p.with_clip_rect(clip_r);
    let mut m = egui::Mesh::default();
    let ci = m.vertices.len() as u32;
    m.colored_vertex(center, c0);
    for k in 0..segs {
        let ang = k as f32 / segs as f32 * std::f32::consts::TAU;
        m.colored_vertex(center + Vec2::new(ang.cos() * rx * 0.5, ang.sin() * ry * 0.5), cm);
    }
    for k in 0..segs {
        let ang = k as f32 / segs as f32 * std::f32::consts::TAU;
        m.colored_vertex(center + Vec2::new(ang.cos() * rx, ang.sin() * ry), c1);
    }
    let mid0 = ci + 1;
    let out0 = ci + 1 + segs as u32;
    for k in 0..segs as u32 {
        let k2 = (k + 1) % segs as u32;
        m.add_triangle(ci, mid0 + k, mid0 + k2);
        m.add_triangle(mid0 + k, out0 + k, out0 + k2);
        m.add_triangle(mid0 + k, out0 + k2, mid0 + k2);
    }
    clip.add(egui::Shape::mesh(m));
}

/// 圆角竖向渐变（按行切片近似圆角；仅用于小尺寸控件，行数 4–10，开销极低）。
fn grad_v_round(p: &Painter, r: Rect, cr: u8, top: Color32, bot: Color32) {
    if r.width() <= 2.0 || r.height() <= 2.0 || (top.a() == 0 && bot.a() == 0) {
        return;
    }
    let rad = (cr as f32).min(r.width() * 0.5).min(r.height() * 0.5);
    let rows = ((r.height() / 3.0).ceil() as usize).clamp(4, 10);
    let rh = r.height() / rows as f32;
    let inset = |d: f32| -> f32 {
        if d >= rad || rad <= 0.0 {
            0.0
        } else {
            let k = rad - d.max(0.0);
            rad - (rad * rad - k * k).max(0.0).sqrt()
        }
    };
    let lerp = |a: Color32, b: Color32, t: f32| -> Color32 {
        let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).clamp(0.0, 255.0).round() as u8;
        Color32::from_rgba_premultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
    };
    for i in 0..rows {
        let t0 = i as f32 / rows as f32;
        let t1 = (i + 1) as f32 / rows as f32;
        let y0 = r.min.y + t0 * r.height();
        let y1 = y0 + rh + 0.35;
        let ins = inset(y0 - r.min.y).max(inset(r.max.y - y0 - rh));
        let c = lerp(top, bot, (t0 + t1) * 0.5);
        let strip = Rect::from_min_max(Pos2::new(r.min.x + ins, y0), Pos2::new(r.max.x - ins, y1));
        p.rect_filled(strip, CornerRadius::ZERO, c);
    }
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
                    // 外层宽描边作柔光晕，内层细线作光束本体。
                    clip.add(egui::Shape::line(pts.clone(), Stroke::new(5.0, pt::a(col.accent, a * 0.22))));
                    if k < 3 {
                        clip.add(egui::Shape::line(pts.clone(), Stroke::new(1.0, pt::a(Color32::WHITE, a * 0.72))));
                    }
                    clip.add(egui::Shape::line(pts, Stroke::new(2.2, pt::a(col.accent, a))));
                }
                let hp = at(head);
                // 柔和光晕 → 强调色光核 → 白色高光芯
                clip.circle_filled(hp, 9.0, pt::a(col.accent, 0.20));
                clip.circle_filled(hp, 5.0, pt::a(col.accent, 0.42));
                clip.circle_filled(hp, 3.0, pt::a(Color32::WHITE, 0.92));
                clip.circle_filled(hp, 1.5, Color32::WHITE);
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
                clip2.add(egui::Shape::convex_polygon(poly, Color32::from_rgba_unmultiplied(255, 255, 255, (alpha * 0.55 * 255.0) as u8), Stroke::NONE));
                // v0.2.5xx：复用顶部柔光带思路 —— 在条带内叠加一层更窄、更亮的强调色反光，营造玻璃折射的层次。
                let acc = pt::a(col.accent, if dark { 0.10 } else { 0.07 });
                let poly2 = vec![
                    Pos2::new(x + band_w * 0.28, top),
                    Pos2::new(x + band_w * 0.46, top),
                    Pos2::new(x + band_w * 0.46 - skew, bot),
                    Pos2::new(x + band_w * 0.28 - skew, bot),
                ];
                clip2.add(egui::Shape::convex_polygon(poly2, acc, Stroke::NONE));
            }
            if inst.fx_on(motion, "marquee") && el < 1.0 {
                let k = el.clamp(0.0, 1.0);
                let y = r.max.y - 2.4;
                let wbar = (r.width() * 0.3).max(24.0);
                let x = r.min.x + (r.width() - wbar) * k;
                let bar = Rect::from_min_size(Pos2::new(x, y), Vec2::new(wbar, 2.0));
                let clip3 = p.with_clip_rect(Rect::from_min_max(r.min, r.max - Vec2::splat(1.0)));
                // 尾迹渐隐 → 头部明亮：一条带拖尾的强调色光条 + 很淡的底边余晖。
                let clear = pt::a(col.accent, 0.0);
                let mid = pt::a(col.accent, 0.62);
                let head = pt::a(col.accent, 0.95);
                pt::grad_rect_h(&clip3, bar, clear, mid);
                let bar2 = Rect::from_min_size(Pos2::new(x + wbar * 0.55, y), Vec2::new(wbar * 0.45, 2.0));
                pt::grad_rect_h(&clip3, bar2, mid, head);
                // 头部高光点与柔光
                let hx = x + wbar;
                clip3.circle_filled(Pos2::new(hx - 1.5, y + 1.0), 4.0, pt::a(col.accent, 0.26));
                clip3.circle_filled(Pos2::new(hx - 1.5, y + 1.0), 1.6, Color32::from_rgba_unmultiplied(255, 255, 255, 216));
            }
        }
    }
    let _ = (lift_e, radius);
}

