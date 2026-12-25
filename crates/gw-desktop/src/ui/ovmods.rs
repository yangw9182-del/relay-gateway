//! §4.439：14 种总览积木的内容渲染（随卡片尺寸自适应重排）。

mod extra;

use super::ov::{
    fit_text, tone_ink, OvData, OvOut,
};
use super::ovcharts as ch;
use super::*;
use crate::dash;
use crate::paint::{fmt_compact, fmt_dur, fmt_hm, fmt_int};

/// 内容渲染的统一入口。`p` 已按卡片内容区裁剪。
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_body(
    app: &mut NativeApp,
    ui: &mut Ui,
    col: &Colors,
    d: &OvData,
    out: &mut OvOut,
    key: &str,
    tpl_id: &str,
    mode: &str,
    body: Rect,
    p: &Painter,
) {
    if body.width() < 40.0 || body.height() < 30.0 {
        return;
    }
    match tpl_id {
        "hero" => hero(app, ui, col, d, out, key, body, p),
        "kpi" => kpi(app, ui, col, d, out, key, body, p),
        "traffic" => traffic(app, ui, col, d, out, key, mode, body, p),
        "health" => health(app, ui, col, d, out, key, mode, body, p),
        "connect" => connect(app, ui, col, d, out, key, body, p),
        "ops" => ops(app, ui, col, out, body, p),
        _ => extra::draw(app, ui, col, d, out, key, tpl_id, mode, body, p),
    }
}

// ---------------------------------------------------------------- 小工具

/// 右上角小计数胶囊（如成功率）。
#[allow(clippy::too_many_arguments)]
fn head_pill(p: &Painter, col: &Colors, tex: &egui::TextureHandle, right: f32, y: f32, label: &str, fg: Color32) {
    // v0.2.429：头部状态胶囊重做 —— 语义色晕染底 + 0.32 描边 + 顶部高光 + 轻投影。
    let f = pt::ui_font(11.0);
    let tw = pt::tw(p, label, &f);
    let r = Rect::from_min_size(Pos2::new(right - tw - 20.0, y), Vec2::new(tw + 20.0, 22.0));
    // v0.2.498：右上角计数胶囊（成功率 / 站点率 / OpenAI 兼容）启用烘焙贴图 grads.pct_pill（浮层底 + 琥珀柔光）+ 语义光晕。
    pt::glow(p, r, 11, fg, if col.dark { 0.20 } else { 0.14 }, 8);
    pt::shadow(p, r, 11, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if col.dark { 0.34 } else { 0.10 }));
    pt::paint_tex_cr(p, tex, r, CornerRadius::same(11), Stroke::new(1.0, pt::a(fg, 0.34)));
    pt::top_hl(p, r, 11, col.dark, 0.85);
    p.text(r.center(), Align2::CENTER_CENTER, label, f, fg);
}

#[allow(clippy::too_many_arguments)]
fn seg<'a>(ui: &mut Ui, col: &Colors, rect: Rect, labels: &[&'a str], active: usize) -> Option<usize> {
    // v0.2.492：分段控件扁平化 —— 淡轨道 + 白色 / 提亮滑块 + 细边，无投影、无高光线。
    let dark = col.dark;
    let n = labels.len().max(1) as f32;
    let track_fill = pt::mix(col.surface, col.ink, if dark { 0.085 } else { 0.05 });
    let tp = ui.painter();
    // v0.2.497：轨道内凹（顶部内阴影 + 底部高光），滑块恢复投影 / 强调色柔光。
    tp.hline(egui::Rangef::new(rect.min.x + pt::R_CTRL as f32, rect.max.x - pt::R_CTRL as f32), rect.min.y + 1.0, Stroke::new(1.0, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.28 } else { 0.08 })));
    tp.hline(egui::Rangef::new(rect.min.x + pt::R_CTRL as f32, rect.max.x - pt::R_CTRL as f32), rect.max.y - 0.5, Stroke::new(1.0, pt::a(Color32::WHITE, if dark { 0.06 } else { 0.65 })));
    pt::boxed(
        tp,
        rect,
        pt::R_CTRL,
        track_fill,
        Stroke::new(1.0, pt::a(col.border, if dark { 0.85 } else { 0.80 })),
    );
    let inset = 3.0;
    let inner = rect.shrink(inset);
    let cw = (inner.width() / n).floor();
    let mut hit = None;
    let thumb_bg = if dark { pt::mix(col.surface, col.ink, 0.14) } else { col.surface };
    let t_target = inner.min.x + (active.min(labels.len().saturating_sub(1))) as f32 * cw;
    let sid = egui::Id::new(("ovseg_sl", rect.min.x as i32, rect.min.y as i32));
    let mut tx = ui.ctx().data(|d| d.get_temp::<f32>(sid)).unwrap_or(t_target);
    if (t_target - tx).abs() > 0.3 {
        tx += (t_target - tx) * 0.28;
        ui.ctx().data_mut(|d| d.insert_temp(sid, tx));
        ui.ctx().request_repaint();
    } else if (tx - t_target).abs() > 0.001 {
        tx = t_target;
        ui.ctx().data_mut(|d| d.insert_temp(sid, tx));
    }
    let tr = Rect::from_min_size(Pos2::new(tx, inner.min.y), Vec2::new(cw, inner.height()));
    pt::glow(ui.painter(), tr, pt::R_SMALL, col.accent, if dark { 0.26 } else { 0.18 }, 8);
    pt::shadow(ui.painter(), tr, pt::R_SMALL, [0, 1], 4, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.44 } else { 0.15 }));
    pt::boxed(ui.painter(), tr, pt::R_SMALL, thumb_bg, Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, 0.46), if dark { 0.92 } else { 0.88 })));
    pt::top_hl(ui.painter(), tr, pt::R_SMALL, dark, 0.9);
    for (i, l) in labels.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(inner.min.x + i as f32 * cw, inner.min.y), Vec2::new(cw, inner.height()));
        let resp = ui.interact(r, egui::Id::new(("ovseg", rect.min.x as i32, rect.min.y as i32, i, active)), Sense::click())
            .on_hover_text(format!("切换到「{}」时间窗口{}", l, if i == active { "（当前）" } else { "" }));
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let on = i == active;
        let hov = resp.hovered();
        let p = ui.painter();
        if !on && hov {
            pt::boxed(p, r, pt::R_SMALL, pt::mix(track_fill, col.ink, if dark { 0.06 } else { 0.04 }), Stroke::NONE);
        }
        p_text(p, l, r.center(), 11.0, on, if on { col.ink } else if hov { col.ink } else { col.muted });
        if resp.clicked() {
            hit = Some(i);
        }
    }
    hit
}

fn p_text(p: &Painter, s: &str, center: Pos2, size: f32, bold: bool, color: Color32) {
    let f = if bold { pt::bold_font(size) } else { pt::ui_font(size) };
    p.text(center, Align2::CENTER_CENTER, s, f, color);
}

/// 行内「名称 …… 值」明细行；返回是否点击。
#[allow(dead_code)]
fn row_click(ui: &mut Ui, r: Rect, id: egui::Id, col: &Colors) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(r, CornerRadius::same(6), col.soft(50));
    }
    resp.clicked()
}

// ---------------------------------------------------------------- 控制总览（hero）

#[allow(clippy::too_many_arguments)]
fn hero(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, r: Rect, p: &Painter) {
    let dark = col.dark;
    let muted = col.muted;
    let stats = &d.stats;
    let settings = stats.get("settings").cloned().unwrap_or(Value::Null);
    let balance_pool = {
        let s = jstr(&settings, "balance_pool").to_string();
        let raw = if s.is_empty() { "round-robin".to_string() } else { s };
        match raw.as_str() {
            "all" => "号池：全部".to_string(),
            "fast" => "号池：快速".to_string(),
            "slow" => "号池：慢速".to_string(),
            "round-robin" => "号池：轮询".to_string(),
            "" => "号池：全部".to_string(),
            other => format!("号池：{}", other),
        }
    };
    let selftest = stats.get("selftest").cloned().unwrap_or(Value::Null);
    let w = r.width();
    let compact = w < 700.0;
    let lx = r.min.x + 20.0;
    let ct = r.min.y + 24.0; // 顶部控件条之下
    let bot = r.max.y - 10.0;
    // 右侧动作面板：宽 clamp(220, 38cqi, 430)，两行按钮
    let panel_w = ((w * 0.38).clamp(220.0, 430.0)).min((w - 120.0).max(200.0));
    let gap = 8.0;
    let btn_h = 36.0f32;
    let panel_h = btn_h * 2.0 + gap;
    let bx2 = r.max.x - 20.0;
    let bx1 = bx2 - panel_w;
    let bw = ((panel_w - gap) * 0.5).floor();
    let left_max = if compact { r.max.x - 20.0 } else { bx1 - 12.0 };

    // —— 左块：标题 + 状态胶囊 + 地址 / 密钥
    let ep = format!("{}/v1", app.base_url.trim_end_matches('/'));
    let raw_key = app.entry_key.clone();
    let key_txt = if raw_key.is_empty() {
        "无密码直连（免 Bearer）".to_string()
    } else {
        let n = raw_key.chars().count();
        let head: String = raw_key.chars().take(6).collect();
        let tail: String = raw_key.chars().skip(n.saturating_sub(4)).collect();
        if n > 10 {
            format!("{head}••••{tail}")
        } else {
            format!("{}{tail}", raw_key.chars().take(2).collect::<String>())
        }
    };
    let mf = FontId::monospace(11.5);
    let lf = pt::ui_font(12.0);
    let pill_h = 22.0;
    let st_label = "服务运行中";
    let st_w = pt::tw(p, st_label, &pt::bold_font(11.0)) + 24.0;
    let bp_w = pt::tw(p, &balance_pool, &pt::ui_font(11.0)) + 18.0;
    let st_pill: Option<(String, bool)> = if !selftest.is_null() {
        let ok = jbool(&selftest, "ok");
        let ms = jint(&selftest, "ms");
        let status = jint(&selftest, "status");
        Some((if ok { format!("自检正常 {ms}ms") } else { format!("自检异常 HTTP {status}") }, ok))
    } else {
        None
    };
    let lab1 = "接入地址";
    let lab2 = "入口密钥";
    let l1w = pt::tw(p, lab1, &lf);
    let l2w = pt::tw(p, lab2, &lf);
    let ep_w = (pt::tw(p, &ep, &mf) + 42.0).min((left_max - lx - l1w - 16.0).max(80.0));
    let kf = if raw_key.is_empty() { pt::ui_font(11.5) } else { mf.clone() };
    let key_w = (pt::tw(p, &key_txt, &kf) + 42.0).min((left_max - lx - l2w - 16.0).max(80.0));
    let chip1_x = lx + l1w + 8.0;
    let gap_chips = 14.0;
    let chips_total = l1w + 8.0 + ep_w + gap_chips + l2w + 8.0 + key_w;
    let chip_rows = if chips_total > left_max - lx { 2usize } else { 1usize };
    let chips_h = if chip_rows == 1 { 22.0 } else { 22.0 + 8.0 + 22.0 };
    let block_h = 42.0 + 6.0 + pill_h + 6.0 + chips_h;
    let btn_area = if compact { 30.0 + 14.0 } else { 0.0 };
    let top = ct + ((bot - btn_area - ct - block_h) * 0.5).max(0.0);

    // v0.2.495：去掉等宽全大写眉标与强调竖条，20pt 标题直接起排。
    let ty = top + 29.0;
    pt::tl(p, "控制总览", lx, ty, 20.0, true, col.ink);

    // 状态胶囊行
    let py = top + 42.0 + 6.0;
    let mut x = lx;
    {
        let pr = Rect::from_min_size(Pos2::new(x, py), Vec2::new(st_w, pill_h));
        // v0.2.497：状态胶囊恢复语义光晕 / 微投影 / 顶部高光 / 三层光晕圆点（晕 / 环 / 芯 / 白芯）。
        let okc = col.ok();
        pt::glow(p, pr, 11, okc, if dark { 0.22 } else { 0.16 }, 9);
        pt::shadow(p, pr, 11, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.34 } else { 0.10 }));
        pt::boxed(p, pr, 11, pt::a(okc, if dark { 0.16 } else { 0.11 }), Stroke::new(1.0, pt::mix(pt::a(okc, if dark { 0.46 } else { 0.34 }), col.border, if dark { 0.24 } else { 0.36 })));
        pt::top_hl(p, pr, 11, dark, 0.85);
        let dc = Pos2::new(pr.min.x + 12.0, pr.center().y);
        p.circle_filled(dc, 6.2, pt::a(okc, if dark { 0.14 } else { 0.12 }));
        p.circle_filled(dc, 4.2, pt::a(okc, if dark { 0.30 } else { 0.26 }));
        p.circle_filled(dc, 2.8, okc);
        p.circle_filled(Pos2::new(dc.x - 0.65, dc.y - 0.65), 0.85, pt::a(Color32::WHITE, 0.68));
        pt::tl(p, st_label, pr.min.x + 19.0, pr.center().y, 11.0, true, okc);
        x = pr.max.x + 6.0;
    }
    {
        let pr = Rect::from_min_size(Pos2::new(x, py), Vec2::new(bp_w + 9.0, pill_h));
        pt::glow(p, pr, 11, col.accent, if dark { 0.20 } else { 0.14 }, 9);
        pt::shadow(p, pr, 11, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.34 } else { 0.10 }));
        pt::boxed(p, pr, 11, pt::a(col.accent, if dark { 0.14 } else { 0.09 }), Stroke::new(1.0, pt::mix(pt::a(col.accent, if dark { 0.38 } else { 0.28 }), col.border, if dark { 0.30 } else { 0.40 })));
        pt::top_hl(p, pr, 11, dark, 0.85);
        let adc = Pos2::new(pr.min.x + 11.0, pr.center().y);
        p.circle_filled(adc, 5.2, pt::a(col.accent, if dark { 0.16 } else { 0.13 }));
        p.circle_filled(adc, 2.4, col.accent);
        p.circle_filled(Pos2::new(adc.x - 0.55, adc.y - 0.55), 0.75, pt::a(Color32::WHITE, 0.64));
        pt::tl(p, &balance_pool, pr.min.x + 18.0, pr.center().y, 11.0, false, pt::mix(col.ink, col.accent, 0.45));
        x = pr.max.x + 6.0;
    }
    if let Some((label, ok)) = &st_pill {
        let tw = pt::tw(p, label, &pt::ui_font(11.0));
        if x + tw + 29.0 <= left_max {
            let tone = if *ok { Tone::Green } else { Tone::Rose };
            let pr = Rect::from_min_size(Pos2::new(x, py), Vec2::new(tw + 29.0, pill_h));
            let tc = if dark { tone.c500() } else { tone.c600() };
            pt::glow(p, pr, 11, tone.c500(), if dark { 0.20 } else { 0.14 }, 9);
            pt::shadow(p, pr, 11, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.34 } else { 0.10 }));
            pt::boxed(p, pr, 11, pt::a(tone.c500(), if dark { 0.15 } else { 0.10 }), Stroke::new(1.0, pt::mix(pt::a(tone.c500(), if dark { 0.38 } else { 0.30 }), col.border, if dark { 0.28 } else { 0.40 })));
            pt::top_hl(p, pr, 11, dark, 0.85);
            let sdc = Pos2::new(pr.min.x + 11.0, pr.center().y);
            p.circle_filled(sdc, 5.2, pt::a(tone.c500(), if dark { 0.16 } else { 0.13 }));
            p.circle_filled(sdc, 2.4, tone.c500());
            p.circle_filled(Pos2::new(sdc.x - 0.55, sdc.y - 0.55), 0.75, pt::a(Color32::WHITE, 0.64));
            pt::tl(p, label, pr.min.x + 18.0, pr.center().y, 11.0, false, tc);
        }
    }

    // 地址 / 密钥 chips
    let cy = py + pill_h + 6.0 + 11.0;
    // v0.2.356：chips 改为中性表面 + 细边（旧版半透明白在浅色渐变上显脏）
    let chip_bg = if dark { col.elevated } else { col.surface };
    let chip_bd = pt::a(col.border, 0.95);
    let chip_fg = col.ink;
    pt::tl(p, lab1, lx, cy, 12.0, false, muted);
    let cp = Rect::from_min_size(Pos2::new(chip1_x, cy - 11.0), Vec2::new(ep_w, 22.0));
    let resp = ui
        .interact(cp, egui::Id::new(("ovm", key, "ep")), Sense::click())
        .on_hover_text(format!("接入地址：{ep}\n点击复制到剪贴板"));
    // v0.2.497：地址/密钥芯片恢复微投影 + 顶部高光，悬停时叠加强调色描边与柔光。
    if !resp.hovered() {
        pt::shadow(p, cp, pt::R_SMALL, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.36 } else { 0.12 }));
    } else {
        pt::glow(p, cp, pt::R_SMALL, col.accent, if dark { 0.30 } else { 0.20 }, 9);
    }
    pt::boxed(p, cp, pt::R_SMALL, chip_bg, Stroke::new(1.0, chip_bd));
    pt::top_hl(p, cp, pt::R_SMALL, dark, 0.85);
    let ep_show = fit_text(p, &ep, ep_w - 40.0, &mf);
    p.text(Pos2::new(cp.min.x + 13.0, cy), Align2::LEFT_CENTER, &ep_show, mf.clone(), chip_fg);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        p.rect_filled(cp, CornerRadius::same(pt::R_SMALL), pt::mix(chip_bg, col.accent, if dark { 0.12 } else { 0.06 }));
        p.rect(cp, CornerRadius::same(pt::R_SMALL), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.accent, 0.55)), StrokeKind::Inside);
    }
    pt::icon(p, Rect::from_center_size(Pos2::new(cp.max.x - 16.0, cy), Vec2::splat(12.0)), Icon::Copy, if resp.hovered() { col.accent } else { muted }, 1.25);
    if resp.clicked() {
        out.copy = Some(ep.clone());
        out.toast = Some(format!("已复制接入地址 {ep}"));
    }
    let (k_lab_x, k_chip_x, k_cy) = if chip_rows == 1 {
        (cp.max.x + gap_chips, cp.max.x + gap_chips + l2w + 8.0, cy)
    } else {
        (lx, lx + l2w + 8.0, cy + 30.0)
    };
    pt::tl(p, lab2, k_lab_x, k_cy, 12.0, false, muted);
    let kr = Rect::from_min_size(Pos2::new(k_chip_x, k_cy - 11.0), Vec2::new(key_w, 22.0));
    let kresp = ui
        .interact(kr, egui::Id::new(("ovm", key, "key")), Sense::click())
        .on_hover_text(if raw_key.is_empty() {
            "入口密钥：当前未设置（免 Bearer 直连）".to_string()
        } else {
            "入口密钥：已脱敏显示\n点击复制完整密钥到剪贴板".to_string()
        });
    if !kresp.hovered() {
        pt::shadow(p, kr, pt::R_SMALL, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.36 } else { 0.12 }));
    } else {
        pt::glow(p, kr, pt::R_SMALL, col.accent, if dark { 0.30 } else { 0.20 }, 9);
    }
    pt::boxed(p, kr, pt::R_SMALL, chip_bg, Stroke::new(1.0, chip_bd));
    pt::top_hl(p, kr, pt::R_SMALL, dark, 0.85);
    if kresp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        p.rect_filled(kr, CornerRadius::same(pt::R_SMALL), pt::mix(chip_bg, col.accent, if dark { 0.12 } else { 0.06 }));
        p.rect(kr, CornerRadius::same(pt::R_SMALL), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.accent, 0.55)), StrokeKind::Inside);
    }
    pt::icon(p, Rect::from_center_size(Pos2::new(kr.min.x + 17.0, k_cy), Vec2::splat(12.0)), Icon::Key, if kresp.hovered() { col.accent } else { muted }, 1.3);
    let kshow = fit_text(p, &key_txt, key_w - 40.0, &kf);
    p.text(Pos2::new(kr.min.x + 29.0, k_cy), Align2::LEFT_CENTER, &kshow, kf, chip_fg);
    if kresp.clicked() {
        if raw_key.is_empty() {
            out.toast = Some("当前未设置入口密钥（免 Bearer 直连）".into());
        } else {
            out.copy = Some(raw_key.clone());
            out.toast = Some("已复制入口密钥".into());
        }
    }

    // —— 快捷操作按钮
    let actions: [(&str, Icon, Tone, bool); 4] = [
        ("快速自检", Icon::Zap, Tone::Blue, false),
        ("测速出口", Icon::Target, Tone::Amber, false),
        ("热重载", Icon::Refresh, Tone::Blue, false),
        ("签到中心", Icon::CalendarCheck, Tone::Blue, true),
    ];
    let mut btn_rects = [Rect::NOTHING; 4];
    if compact {
        let gap4 = 8.0;
        let bw4 = ((w - 40.0 - gap4 * 3.0) / 4.0).max(70.0);
        let by = bot - 30.0;
        for (i, _) in actions.iter().enumerate() {
            btn_rects[i] = Rect::from_min_size(Pos2::new(lx + i as f32 * (bw4 + gap4), by), Vec2::new(bw4, 30.0));
        }
    } else {
        let p_top = ct + ((bot - ct - panel_h) * 0.5).max(0.0);
        btn_rects[0] = Rect::from_min_size(Pos2::new(bx1, p_top), Vec2::new(bw, btn_h));
        btn_rects[1] = Rect::from_min_size(Pos2::new(bx1 + bw + gap, p_top), Vec2::new(bw, btn_h));
        btn_rects[2] = Rect::from_min_size(Pos2::new(bx1, p_top + btn_h + gap), Vec2::new(bw, btn_h));
        btn_rects[3] = Rect::from_min_size(Pos2::new(bx1 + bw + gap, p_top + btn_h + gap), Vec2::new(bw, btn_h));
    }
    if !compact {
        // v0.2.497：分隔线恢复渐隐光带（强调色柔光芯 + 两端渐隐）。
        let vx = bx1 - 10.0;
        let vy0 = ct + 8.0;
        let vy1 = bot - 8.0;
        let (d0, d1) = (vy0 + 10.0, vy1 - 10.0);
        p.vline(vx, egui::Rangef::new(d0, d1), Stroke::new(1.0, pt::a(col.accent, if dark { 0.24 } else { 0.18 })));
        let mut m = egui::Mesh::default();
        let tr = Color32::TRANSPARENT;
        let cc = pt::a(col.border, 0.85);
        let (t0, t1, b0, b1) = (
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx - 0.5, vy0), tr); k },
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx + 0.5, vy0), tr); k },
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx - 0.5, d0), cc); k },
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx + 0.5, d0), cc); k },
        );
        let (t2, t3, b2, b3) = (
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx - 0.5, d1), cc); k },
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx + 0.5, d1), cc); k },
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx - 0.5, vy1), tr); k },
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx + 0.5, vy1), tr); k },
        );
        m.add_triangle(t0, t1, b1);
        m.add_triangle(t0, b1, b0);
        m.add_triangle(b0, b1, b2);
        m.add_triangle(b0, b2, t2);
        m.add_triangle(t2, b2, b3);
        m.add_triangle(t2, b3, t3);
        p.add(egui::Shape::mesh(m));
    }
    for (i, (label, icon, tone, primary)) in actions.iter().enumerate() {
        let br = btn_rects[i];
        if br.max.y > r.max.y - 2.0 {
            continue;
        }
        let act_hint = match i {
            0 => "向网关自身发送一次快速自检请求（POST /api/test）",
            1 => "刷新代理出口测速（POST /api/proxy/refresh）",
            2 => "热重载网关配置（POST /api/reload）",
            _ => "跳转到签到中心页面",
        };
        let resp = ui.interact(br, egui::Id::new(("ovm", key, "act", i)), Sense::click()).on_hover_text(act_hint);
        let hov = resp.hovered();
        let pressed = resp.is_pointer_button_down_on();
        if hov {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // v0.2.495：快捷操作补齐按压态（下沉 1px + 加深底色）；悬停仅在开启动效时上浮 1px；去掉主按钮投影残留。
        let txt_w = pt::tw(p, label, &pt::bold_font(12.5));
        let mut draw_r = br;
        if pressed {
            draw_r = br.translate(Vec2::new(0.0, 1.0));
        } else if hov && app.motion.enabled && !app.motion.reduce_motion {
            draw_r = br.translate(Vec2::new(0.0, -1.0));
        }
        let badge_ok = draw_r.width() >= txt_w + 24.0 + 8.0 + 24.0;
        let content_w = if badge_ok { 24.0 + 8.0 + txt_w } else { 14.0 + 6.0 + txt_w };
        let gx = draw_r.center().x - content_w / 2.0;
        let label_x = if badge_ok { gx + 32.0 } else { gx + 20.0 };
        if *primary {
            // v0.2.497：主按钮恢复强调色光晕 + 投影；常态用竖向高光渐变贴图，悬停/按压切为实体加深色保持反馈明确。
            let cr8 = CornerRadius::same(pt::R_CTRL);
            if pressed {
                p.rect_filled(draw_r, cr8, pt::mix(col.accent, col.ink, if dark { 0.26 } else { 0.30 }));
            } else {
                pt::glow(p, draw_r, pt::R_CTRL, col.accent, if hov { if dark { 0.56 } else { 0.44 } } else { if dark { 0.42 } else { 0.32 } }, 12);
                pt::shadow(p, draw_r, pt::R_CTRL, [0, 2], 5, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.42 } else { 0.22 }));
                pt::paint_tex(p, &app.grads.cta, draw_r, pt::R_CTRL, Stroke::new(1.0, pt::a(pt::mix(col.accent, Color32::WHITE, 0.35), if dark { 0.42 } else { 0.50 })));
                if hov {
                    p.rect_filled(draw_r, cr8, pt::a(if dark { Color32::WHITE } else { col.ink }, if dark { 0.08 } else { 0.10 }));
                }
            }
            pt::top_hl(p, draw_r, pt::R_CTRL, false, 0.55);
            let fg = pt::primary_fg(col);
            if badge_ok {
                let bb = Rect::from_min_size(Pos2::new(gx, draw_r.center().y - 12.0), Vec2::splat(24.0));
                p.rect_filled(bb, CornerRadius::same(7), Color32::from_white_alpha(if dark { 26 } else { 40 }));
                pt::icon(p, Rect::from_center_size(bb.center(), Vec2::splat(14.0)), *icon, fg, 1.6);
            } else {
                pt::icon(p, Rect::from_center_size(Pos2::new(gx + 7.0, draw_r.center().y), Vec2::splat(14.0)), *icon, fg, 1.5);
            }
            pt::tl(p, label, label_x, draw_r.center().y, 12.5, true, fg);
        } else {
            let base = if dark { col.elevated } else { col.surface };
            let fill = if pressed {
                pt::mix(base, col.ink, if dark { 0.10 } else { 0.06 })
            } else if hov {
                col.hover()
            } else {
                base
            };
            // v0.2.497：次按钮恢复投影 + 顶部高光 + 悬停强调色柔光。
            if !pressed {
                pt::glow(p, draw_r, pt::R_CTRL, col.accent, if dark { 0.30 } else { 0.20 } * if hov { 1.0 } else { 0.0 }, 11);
                pt::shadow(p, draw_r, pt::R_CTRL, [0, 1], 4, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.38 } else { 0.12 }));
            }
            pt::boxed(
                p,
                draw_r,
                pt::R_CTRL,
                fill,
                Stroke::new(1.0, if pressed || hov { pt::a(col.accent, 0.5) } else { pt::a(col.border, 0.95) }),
            );
            pt::top_hl(p, draw_r, pt::R_CTRL, dark, 0.9);
            let fg = col.ink;
            let tone_c = if dark { tone.c500() } else { tone.c600() };
            let ic = tone_c;
            if badge_ok {
                let bb = Rect::from_min_size(Pos2::new(gx, draw_r.center().y - 12.0), Vec2::splat(24.0));
                pt::shadow(p, bb, 7, [0, 1], 3, pt::a(tone.c500(), if dark { 0.34 } else { 0.22 }));
                p.rect_filled(
                    bb,
                    CornerRadius::same(7),
                    pt::a(tone.c500(), if dark { if hov || pressed { 0.28 } else { 0.19 } } else { if hov || pressed { 0.18 } else { 0.12 } }),
                );
                pt::top_hl(p, bb, 7, dark, 0.75);
                pt::icon(p, Rect::from_center_size(bb.center(), Vec2::splat(14.0)), *icon, ic, 1.6);
            } else {
                pt::icon(p, Rect::from_center_size(Pos2::new(gx + 7.0, draw_r.center().y), Vec2::splat(14.0)), *icon, ic, 1.5);
            }
            pt::tl(p, label, label_x, draw_r.center().y, 12.5, true, fg);
        }
        if resp.clicked() {
            match i {
                0 => out.posts.push(("/api/test", Some(json!({"model": "glm-flash", "prompt": "ping"})), "自检完成".into())),
                1 => out.posts.push(("/api/proxy/refresh", Some(json!({"verify": true, "limit": 0})), "已触发出口测速".into())),
                2 => out.posts.push(("/api/reload", None, "配置已重载".into())),
                _ => out.go_view = Some(View::Checkin),
            }
        }
    }
}

// ---------------------------------------------------------------- 核心指标（kpi）

#[allow(clippy::too_many_arguments)]
fn kpi(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, r: Rect, p: &Painter) {
    let dark = col.dark;
    let stats = &d.stats;
    let totals = stats.get("totals").cloned().unwrap_or(Value::Null);
    let pool = stats.get("pool").cloned().unwrap_or(Value::Null);
    let ck = stats.get("checkin").cloned().unwrap_or(Value::Null);
    let ckst = &d.ck;
    let groups = jf(&totals, "groups");
    let groups_enabled = jf(&totals, "groups_enabled");
    let groups_alive = jf(&totals, "groups_alive");
    let accounts = jf(&totals, "accounts");
    let models = jint(&totals, "models");
    let pool_alive = jf(&pool, "alive");
    let pool_total = jf(&pool, "total");
    let pool_cn = jf(&pool, "cn");
    let ok_today = jf(&ck, "ok_today");
    let sites = jf(&ck, "sites");
    let running = jbool(&ck, "running");
    let failing = jint(&ck, "failing");
    let today_in = jf(&ck, "today_in");
    let normal_tokens = jf(ckst, "normal_tokens").max(today_in);
    let site_ratio = if groups > 0.0 { (groups_alive / groups * 100.0).clamp(0.0, 100.0) } else { 0.0 };
    // v0.2.427：各瓦片底部进度条比例（-1 表示不画进度条）。
    let pool_ratio = if pool_total > 0.0 { (pool_alive / pool_total).clamp(0.0, 1.0) } else { -1.0 };
    let ck_ratio = if sites > 0.0 { (ok_today / sites).clamp(0.0, 1.0) } else { -1.0 };
    let ratios: [f64; 5] = [site_ratio / 100.0, -1.0, -1.0, pool_ratio, ck_ratio];
    let items: [(&str, Icon, Tone, f64, String, String, View); 5] = [
        ("活跃站点", Icon::Server, Tone::Green, groups_alive, format!("/ {}", fmt_compact(groups)), format!("启用 {} 站，存活率 {:.0}%", fmt_compact(groups_enabled), site_ratio), View::Groups),
        ("托管账号", Icon::Users, Tone::Blue, accounts, String::new(), "跨全部分组池自动轮换".into(), View::Accounts),
        ("可用模型", Icon::Cpu, Tone::Violet, models as f64, String::new(), "支持多站点模糊别名路由".into(), View::Models),
        ("代理出口", Icon::Globe, if pool_alive > 0.0 { Tone::Green } else { Tone::Rose }, pool_alive, String::new(), format!("库存 {}，国内 {} 节点", fmt_compact(pool_total), fmt_compact(pool_cn)), View::Pool),
        ("今日签到", Icon::CalendarCheck, if failing > 0 { Tone::Amber } else { Tone::Violet }, ok_today, format!("/ {}", fmt_compact(sites)), if running { "正在后台分批执行签到…".into() } else if normal_tokens > 0.0 { format!("普通约 {} tok · 今日 +{}", fmt_compact(normal_tokens), fmt_compact(today_in)) } else { format!("今日入账 {} · 异常 {}", fmt_compact(today_in), failing) }, View::Checkin),
    ];
    let n_cols = if r.width() >= 760.0 { 5 } else if r.width() >= 470.0 { 3 } else { 2 };
    let gap = 10.0;
    let cw = ((r.width() - gap * (n_cols as f32 - 1.0)) / n_cols as f32).floor().max(80.0);
    // 行高：足够时撑满，否则压缩到最小 84
    let rows_n = (5 + n_cols - 1) / n_cols;
    let avail_h = r.height();
    let ch = ((avail_h - gap * (rows_n as f32 - 1.0)) / rows_n as f32).max(78.0);
    let do_count = app.motion.enabled && !app.motion.reduce_motion && app.motion.defaults.iter().any(|x| x == "countUp");
    for (i, (label, icon, tone, val, total, hint, dest)) in items.iter().enumerate() {
        let cx = r.min.x + (i % n_cols) as f32 * (cw + gap);
        let cy = r.min.y + (i / n_cols) as f32 * (ch + gap);
        let cr = Rect::from_min_size(Pos2::new(cx, cy), Vec2::new(cw, ch));
        if cy + ch > r.max.y + 1.0 {
            continue;
        }
        let id = egui::Id::new(("ovm", key, "kpi", i));
        let resp = ui.interact(cr, id, Sense::click())
            .on_hover_text(format!("{}：{}\n点击打开对应页面", label, hint));
        let hov = resp.hovered();
        if hov {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let lift_e = if app.motion.enabled && !app.motion.reduce_motion {
            ui.ctx().animate_bool_with_time(id.with("hov"), hov, 0.14)
        } else {
            0.0
        };
        let lift = -2.0 * lift_e;
        let draw = cr.translate(Vec2::new(0.0, lift));
        let tone_c = if dark { tone.c500() } else { tone.c600() };
        // v0.2.497：瓦片恢复光影 —— 语义色渐变底纹 + 两层落影 + 顶部高光；悬停叠语义色光晕与外发光。
        let tex = &app.grads.tone[i % app.grads.tone.len()];
        pt::card_elev(p, draw, dark, lift_e.max(0.35));
        if lift_e > 0.002 {
            pt::glow(p, draw, pt::R_CARD, tone.c500(), (if dark { 0.36 } else { 0.26 }) * lift_e, 14);
        }
        let edge = if lift_e > 0.002 {
            pt::mix(col.border, tone.c500(), (if dark { 0.65 } else { 0.55 }) * lift_e)
        } else {
            pt::a(col.border, if dark { 0.95 } else { 0.88 })
        };
        pt::paint_tex(p, tex, draw, pt::R_CARD, Stroke::new(1.0, edge));
        // v0.2.498 悬停中段叠加 grads.kpi_band（卡片底 + 强调色顶部渐隐光带），营造玻璃受光抬升感
        if lift_e > 0.55 {
            pt::paint_tex_cr(p, &app.grads.kpi_band, draw, CornerRadius::same(pt::R_CARD), Stroke::NONE);
        }
        pt::top_hl(p, draw, pt::R_CARD, dark, 0.95);
        pt::tl(p, label, draw.min.x + 15.0, draw.min.y + 19.0, 11.5, true, col.muted);
        // 图标容器：渐变高光底 + 语义色细边 + 彩色投影 + 顶部高光
        let ib = Rect::from_min_size(Pos2::new(draw.max.x - 44.0, draw.min.y + 11.0), Vec2::splat(30.0));
        pt::glow(p, ib, 9, tone.c500(), if dark { 0.28 + 0.14 * lift_e } else { 0.16 + 0.10 * lift_e }, 8);
        pt::shadow(p, ib, 9, [0, 2], 5, pt::a(tone.c500(), if dark { 0.34 } else { 0.22 }));
        pt::paint_tex(
            p,
            &app.grads.kpi_pill,
            ib,
            9,
            Stroke::new(1.0, pt::a(tone.c500(), if dark { 0.42 + 0.22 * lift_e } else { 0.32 + 0.20 * lift_e })),
        );
        p.rect_filled(
            ib,
            CornerRadius::same(9),
            pt::a(tone.c500(), if dark { 0.14 + 0.10 * lift_e } else { 0.09 + 0.07 * lift_e }),
        );
        pt::top_hl(p, ib, 9, dark, 0.95);
        pt::icon(p, Rect::from_center_size(ib.center(), Vec2::splat(15.0 + 1.0 * lift_e)), *icon, tone_c, 1.55);
        let v = if do_count {
            ui.ctx().animate_value_with_time(id.with("num"), *val as f32, 0.4) as f64
        } else {
            *val
        };
        let vtxt = if *val >= 10000.0 || label == &"活跃站点" { fmt_compact(v) } else { group_num(v.round() as i64) };
        let vy = draw.min.y + 52.0;
        let vfont = pt::bold_font(if cw < 150.0 { 23.0 } else { 30.0 });
        let vw = pt::tw(p, &vtxt, &vfont);
        p.text(Pos2::new(draw.min.x + 15.0, vy), Align2::LEFT_CENTER, &vtxt, vfont, col.ink);
        if !total.is_empty() {
            let tf = pt::ui_font(13.0);
            let tw = pt::tw(p, total, &tf);
            if 15.0 + vw + 6.0 + tw < cw - 8.0 {
                p.text(Pos2::new(draw.min.x + 15.0 + vw + 6.0, vy + 6.0), Align2::LEFT_CENTER, total, tf, col.muted);
            }
        }
        let hf = pt::ui_font(11.0);
        let hint_show = fit_text(p, hint, cw - 42.0, &hf);
        let hy = draw.max.y - 19.0;
        p.text(Pos2::new(draw.min.x + 15.0, hy), Align2::LEFT_CENTER, clean_inline(&hint_show), hf, col.muted);
        // 底部进度条：有比例数据的瓦片绘制语义色进度轨道
        let ratio = ratios[i] as f32;
        if ratio >= 0.0 && cw >= 120.0 {
            let trk = Rect::from_min_size(Pos2::new(draw.min.x + 15.0, draw.max.y - 10.0), Vec2::new(draw.width() - 30.0, 4.0));
            p.rect_filled(trk, CornerRadius::same(2), pt::a(tone.c500(), if dark { 0.20 } else { 0.14 }));
            let fw = (trk.width() * ratio).max(4.0).min(trk.width());
            let fill = Rect::from_min_size(trk.min, Vec2::new(fw, 4.0));
            // v0.2.497：进度条恢复柔光 + 微高光。
            pt::glow(p, fill, 2, tone.c500(), if dark { 0.50 } else { 0.34 }, 6);
            p.rect_filled(fill, CornerRadius::same(2), if dark { pt::mix(tone.c500(), Color32::WHITE, 0.12) } else { tone.c600() });
            p.hline(egui::Rangef::new(fill.min.x + 2.0, fill.max.x - 2.0), fill.min.y + 1.0, Stroke::new(1.0, pt::a(Color32::WHITE, 0.34)));
        }
        // v0.2.495：去掉悬停时右下角浮现的「→」贴片（整卡可点 + 指针已足够表达可跳转）。
        if resp.clicked() {
            out.go_view = Some(*dest);
        }
    }
}

/// 去掉文本里的换行，避免超长提示撑破裁剪区。
fn clean_inline(s: &str) -> String {
    s.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect()
}

// ---------------------------------------------------------------- 请求吞吐趋势（traffic）

#[allow(clippy::too_many_arguments)]
fn traffic(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let dark = col.dark;
    let ser = jarr(&d.series, "series");
    let mut buckets: Vec<(i64, f64, f64)> = Vec::with_capacity(ser.len());
    for b in ser {
        buckets.push((jint(b, "ts"), jf(b, "ok"), jf(b, "fail")));
    }
    let sum_ok: f64 = buckets.iter().map(|b| b.1).sum();
    let sum_fail: f64 = buckets.iter().map(|b| b.2).sum();
    let total = sum_ok + sum_fail;
    let has_data = !buckets.is_empty() && total > 0.0;
    // 标题已由通用卡片头绘制；内容区顶部只放模式切换与时间窗口
    // v0.2.428：头部重做 —— 左侧时间窗口为 30 高带轨道分段控件；右侧五种视图模式合并为同风格分段轨道。
    let head_h = 36.0;
    let modes: [(&str, &str); 5] = [("line", "折线"), ("column", "柱状"), ("bar", "条形"), ("donut", "环形"), ("detail", "明细")];
    let track_fill = pt::mix(col.surface, col.ink, if dark { 0.085 } else { 0.05 });
    let m_inset = 3.0;
    let m_gap = 2.0;
    let mf = pt::ui_font(11.0);
    let mut m_total = m_inset * 2.0 + m_gap * (modes.len() as f32 - 1.0);
    for (_, label) in modes.iter() {
        m_total += pt::tw(p, label, &mf) + 16.0;
    }
    let mtrack = Rect::from_min_size(Pos2::new(r.max.x - m_total, r.min.y), Vec2::new(m_total, 30.0));
    pt::shadow(p, mtrack, 9, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.34 } else { 0.10 }));
    p.hline(egui::Rangef::new(mtrack.min.x + 9.0, mtrack.max.x - 9.0), mtrack.min.y + 1.0, Stroke::new(1.0, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.28 } else { 0.10 })));
    p.hline(egui::Rangef::new(mtrack.min.x + 9.0, mtrack.max.x - 9.0), mtrack.max.y - 0.5, Stroke::new(1.0, pt::a(Color32::WHITE, if dark { 0.06 } else { 0.65 })));
    pt::boxed(p, mtrack, 9, track_fill, Stroke::new(1.0, pt::a(col.border, if dark { 0.88 } else { 0.84 })));
    let m_widths: Vec<f32> = modes.iter().map(|(_, label)| pt::tw(p, label, &mf) + 16.0).collect();
    let m_act = modes.iter().position(|(mid, _)| mode == *mid).unwrap_or(0);
    let mut m_tx = mtrack.min.x + m_inset;
    for k in 0..m_act {
        m_tx += m_widths[k] + m_gap;
    }
    let m_tw = m_widths[m_act];
    let mt_id = egui::Id::new(("ovm_tmode_x", key));
    let mw_id = egui::Id::new(("ovm_tmode_w", key));
    let mut cur_mx = ui.ctx().data(|d| d.get_temp::<f32>(mt_id)).unwrap_or(m_tx);
    let mut cur_mw = ui.ctx().data(|d| d.get_temp::<f32>(mw_id)).unwrap_or(m_tw);
    if (m_tx - cur_mx).abs() > 0.3 || (m_tw - cur_mw).abs() > 0.3 {
        cur_mx += (m_tx - cur_mx) * 0.28;
        cur_mw += (m_tw - cur_mw) * 0.28;
        ui.ctx().data_mut(|d| {
            d.insert_temp(mt_id, cur_mx);
            d.insert_temp(mw_id, cur_mw);
        });
        ui.ctx().request_repaint();
    } else if (cur_mx - m_tx).abs() > 0.001 || (cur_mw - m_tw).abs() > 0.001 {
        cur_mx = m_tx;
        cur_mw = m_tw;
        ui.ctx().data_mut(|d| {
            d.insert_temp(mt_id, cur_mx);
            d.insert_temp(mw_id, cur_mw);
        });
    }
    let mthumb_r = Rect::from_min_size(Pos2::new(cur_mx, mtrack.min.y + m_inset), Vec2::new(cur_mw, mtrack.height() - m_inset * 2.0));
    let mthumb_bg = if dark { pt::mix(col.surface, col.accent, 0.14) } else { col.surface };
    pt::glow(ui.painter(), mthumb_r, 6, col.accent, if dark { 0.26 } else { 0.16 }, 8);
    pt::shadow(ui.painter(), mthumb_r, 6, [0, 1], 4, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.44 } else { 0.14 }));
    pt::boxed(ui.painter(), mthumb_r, 6, mthumb_bg, Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, 0.48), if dark { 0.92 } else { 0.88 })));
    pt::top_hl(ui.painter(), mthumb_r, 6, dark, 0.9);
    let mut mx = mtrack.min.x + m_inset;
    for (i, (mid, label)) in modes.iter().enumerate() {
        let active = mode == *mid;
        let w = m_widths[i];
        let mr = Rect::from_min_size(Pos2::new(mx, mtrack.min.y + m_inset), Vec2::new(w, mtrack.height() - m_inset * 2.0));
        mx += w + m_gap;
        let resp = ui.interact(mr, egui::Id::new(("ovm", key, "tmode", mid)), Sense::click())
            .on_hover_text(format!("切换到「{}」视图{}", label, if active { "（当前）" } else { "" }));
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let hov = resp.hovered();
        let pa = ui.painter();
        if !active && hov {
            pt::boxed(pa, mr, 6, pt::mix(track_fill, col.ink, if dark { 0.06 } else { 0.04 }), Stroke::NONE);
        }
        p.text(mr.center(), Align2::CENTER_CENTER, *label, if active { pt::bold_font(11.0) } else { mf.clone() }, if active { col.accent } else if hov { col.ink } else { col.muted });
        if resp.clicked() {
            if let Some(inst) = app.dash.inst.iter_mut().find(|i| i.key == key) {
                inst.mode = mid.to_string();
                out.dirty = true;
            }
        }
    }
    // 时间窗口（带轨道分段控件）
    let segr = Rect::from_min_size(Pos2::new(r.min.x + 2.0, r.min.y), Vec2::new(168.0, 30.0));
    let labels = ["15 分钟", "30 分钟", "60 分钟"];
    let active = match app.series_min { 15 => 0, 60 => 2, _ => 1 };
    if let Some(i) = seg(ui, col, segr, &labels, active) {
        let m = [15u64, 30, 60][i];
        if m != app.series_min {
            app.series_min = m;
            out.new_min = Some(m);
        }
    }
    let body = Rect::from_min_max(Pos2::new(r.min.x + 2.0, r.min.y + head_h + 6.0), Pos2::new(r.max.x - 2.0, r.max.y - 2.0));
    if body.height() < 30.0 {
        return;
    }
    if !has_data {
        ch::empty_state_rich(p, body, col, Icon::Activity, "等待第一批请求", "发起模型调用后，这里会实时绘制吞吐曲线与成功率");
        return;
    }
    match mode {
        "column" => {
            let n = buckets.len().min(48);
            let step = buckets.len() / n.max(1);
            let rows: Vec<ch::Row> = buckets
                .iter()
                .rev()
                .step_by(step.max(1))
                .take(n)
                .map(|b| {
                    // v0.2.499：柱状视图带紧凑数值，宽槽时显示柱顶值，悬停浮层显示完整读数。
                    let c = b.1 + b.2;
                    let txt = fmt_compact(c);
                    let colr = if b.2 > b.1 && b.2 > 0.0 { Tone::Rose.c500() } else { Tone::Green.c500() };
                    ch::Row::new(fmt_hm(b.0), c, txt, colr)
                })
                .collect();
            ch::vbar(p, body, &rows, col);
        }
        "bar" => {
            let rows = vec![
                ch::Row::new("成功", sum_ok, fmt_int(sum_ok as i64), Tone::Green.c500()),
                ch::Row::new("失败", sum_fail, fmt_int(sum_fail as i64), Tone::Rose.c500()),
            ];
            ch::hbar(p, body, &rows, col, 26.0);
            let peak = buckets.iter().map(|b| b.1 + b.2).fold(0.0f64, f64::max);
            let _ = peak;
        }
        "donut" => {
            let rate = if total > 0.0 { sum_ok / total * 100.0 } else { 0.0 };
            let c = Pos2::new(body.center().x, body.center().y);
            let rad = (body.width().min(body.height()) * 0.34).clamp(24.0, 60.0);
            ch::donut(p, c, rad, 7.0, &[(sum_ok, Tone::Green.c500()), (sum_fail, Tone::Rose.c500())], &format!("{rate:.0}%"), "成功率", col);
            ch::badge(p, body.min.x + 4.0, body.min.y + 10.0, &format!("成功 {}", fmt_int(sum_ok as i64)), Tone::Green.c600(), pt::a(Tone::Green.c500(), if dark { 0.18 } else { 0.12 }));
            ch::badge(p, body.min.x + 4.0, body.min.y + 32.0, &format!("失败 {}", fmt_int(sum_fail as i64)), Tone::Rose.c600(), pt::a(Tone::Rose.c500(), if dark { 0.18 } else { 0.12 }));
        }
        "detail" => {
            // v0.2.466：明细视图重做 —— 圆角表头带（淡染底 + 顶部高光）、行高 20、悬停强调高亮 + 左侧刻度、行间细线。
            let dark_d = col.dark;
            let f = pt::ui_font(11.0);
            let fh = pt::bold_font(10.6);
            let head = Rect::from_min_max(Pos2::new(body.min.x + 1.0, body.min.y + 1.0), Pos2::new(body.max.x - 1.0, body.min.y + 23.0));
            pt::paint_tex(p, &app.grads.band, head, 6, Stroke::new(1.0, pt::a(col.border, 0.55)));
            pt::top_hl(p, head, 6, dark_d, 0.8);
            p.hline(egui::Rangef::new(head.min.x, head.max.x), head.max.y, Stroke::new(1.0, pt::a(col.border, 0.75)));
            p.text(Pos2::new(head.min.x + 13.0, head.center().y), Align2::LEFT_CENTER, "时间", fh.clone(), col.muted);
            p.text(Pos2::new(head.max.x - 90.0, head.center().y), Align2::RIGHT_CENTER, "成功", fh.clone(), col.muted);
            p.text(Pos2::new(head.max.x - 11.0, head.center().y), Align2::RIGHT_CENTER, "失败", fh.clone(), col.muted);
            let mut yy = head.max.y + 12.0;
            let rh = 20.0;
            let hover_y = ui.ctx().pointer_hover_pos().map(|pp| pp.y);
            for b in buckets.iter().rev() {
                if yy + rh * 0.5 > body.max.y {
                    break;
                }
                let row = Rect::from_min_max(Pos2::new(body.min.x + 2.0, yy - 9.0), Pos2::new(body.max.x - 2.0, yy + 9.0));
                let hov_row = hover_y.map(|hy| hy >= row.min.y && hy <= row.max.y).unwrap_or(false);
                if hov_row {
                    p.rect_filled(row, CornerRadius::same(6), pt::a(col.accent, if dark_d { 0.10 } else { 0.06 }));
                    p.rect_filled(Rect::from_min_size(Pos2::new(row.min.x + 2.0, row.min.y + 4.0), Vec2::new(2.0, 10.0)), CornerRadius::same(1), col.accent);
                }
                p.text(Pos2::new(body.min.x + 13.0, yy), Align2::LEFT_CENTER, fmt_hm(b.0), f.clone(), if hov_row { col.ink } else { pt::a(col.ink, 0.88) });
                p.text(Pos2::new(body.max.x - 90.0, yy), Align2::RIGHT_CENTER, fmt_int(b.1 as i64), f.clone(), Tone::Green.c500());
                p.text(Pos2::new(body.max.x - 11.0, yy), Align2::RIGHT_CENTER, fmt_int(b.2 as i64), f.clone(), Tone::Rose.c600());
                if (yy + rh * 0.5 + 1.0) <= body.max.y {
                    p.hline(egui::Rangef::new(row.min.x + 8.0, row.max.x - 8.0), yy + rh * 0.5, Stroke::new(1.0, pt::a(col.border, 0.30)));
                }
                yy += rh;
            }
        }
        _ => {
            let ok: Vec<f64> = buckets.iter().map(|b| b.1).collect();
            let fail: Vec<f64> = buckets.iter().map(|b| b.2).collect();
            // v0.2.499：把采集时间点传给多折线，绘制抽稀对齐的时间轴标签。
            let ts: Vec<String> = buckets.iter().map(|b| fmt_hm(b.0)).collect();
            ch::line_chart2_ts(p, body, &ok, &fail, &ts, col);
            let rate = if total > 0.0 { sum_ok / total * 100.0 } else { 0.0 };
            let foot_y = body.max.y + 2.0;
            if foot_y < r.max.y {
                pt::tmono_l(p, &format!("成功率 {rate:.1}% · 共 {} 次", fmt_int(total as i64)), body.min.x, foot_y + 6.0, 11.0, col.muted);
                if let Some(last) = buckets.last() {
                    pt::tmono_r(p, &format!("最新点 {}", fmt_hm(last.0)), body.max.x, foot_y + 6.0, 11.0, col.muted);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- 健康度与出口分布（health）

#[allow(clippy::too_many_arguments)]
fn health(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let dark = col.dark;
    let stats = &d.stats;
    let totals = stats.get("totals").cloned().unwrap_or(Value::Null);
    let pool = stats.get("pool").cloned().unwrap_or(Value::Null);
    let settings = stats.get("settings").cloned().unwrap_or(Value::Null);
    let ck = stats.get("checkin").cloned().unwrap_or(Value::Null);
    let groups = jf(&totals, "groups");
    let alive = jf(&totals, "groups_alive");
    let site_ratio = if groups > 0.0 { (alive / groups * 100.0).clamp(0.0, 100.0) } else { 0.0 };
    let pool_alive = jf(&pool, "alive");
    let pool_total = jf(&pool, "total");
    let proxy_health = if pool_total > 0.0 { (pool_alive / pool_total * 100.0).clamp(0.0, 100.0) } else { 0.0 };
    let failing = jint(&ck, "failing");
    let wildcard = jbool(&settings, "wildcard_fallback");
    let scope = jstr(&settings, "proxy_scope").to_string();
    let scope_disp = match scope.as_str() {
        "cn" => "国内".to_string(),
        "foreign" => "海外".to_string(),
        "all" => "全部".to_string(),
        "off" => "关闭".to_string(),
        "" => "—".to_string(),
        other => other.to_string(),
    };
    // 请求成功率优先；没有请求数据时回退到站点存活率
    let req = stats.get("req").cloned().unwrap_or(Value::Null);
    let req_ok = jf(&req, "ok");
    let req_fail = jf(&req, "fail");
    let req_total = req_ok + req_fail;
    let rate = if req_total > 0.0 { (req_ok / req_total * 100.0).clamp(0.0, 100.0) } else { 0.0 };
    let score = if req_total > 0.0 { rate } else { site_ratio };
    let (ring_col, pill_fg) = if score >= 85.0 {
        (Tone::Green.c500(), Tone::Green.c600())
    } else if score >= 55.0 {
        (Tone::Amber.c500(), Tone::Amber.c600())
    } else {
        (Tone::Rose.c500(), Tone::Rose.c600())
    };
    let pill_txt = if req_total > 0.0 { format!("成功 {rate:.1}%") } else { format!("站点 {site_ratio:.0}%") };
    // v0.2.429：头部重做 —— 语义胶囊居中于 30 高轨道；右侧三种视图模式合并为同风格分段轨道（与流量卡一致）。
    let pf = pt::ui_font(11.0);
    let pill_w = pt::tw(p, &pill_txt, &pf) + 20.0;
    head_pill(p, col, &app.grads.pct_pill, r.max.x - 2.0, r.min.y + 4.0, &pill_txt, pill_fg);
    let modes: [(&str, &str); 3] = [("ring", "环形"), ("bar", "条形"), ("detail", "明细")];
    let track_fill = pt::mix(col.surface, col.ink, if dark { 0.07 } else { 0.045 });
    let m_inset = 3.0;
    let m_gap = 2.0;
    let mf = pt::ui_font(11.0);
    let mut m_total = m_inset * 2.0 + m_gap * (modes.len() as f32 - 1.0);
    for (_, label) in modes.iter() {
        m_total += pt::tw(p, label, &mf) + 16.0;
    }
    let mtrack = Rect::from_min_size(Pos2::new(r.max.x - 2.0 - pill_w - 10.0 - m_total, r.min.y), Vec2::new(m_total, 30.0));
    pt::shadow(p, mtrack, 11, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.34 } else { 0.10 }));
    // v0.2.498：轨道内凹（顶部内阴影 + 底部高光）+ 滑动强调色滑块（与流量卡 / 页头预设分段一致）。
    p.hline(egui::Rangef::new(mtrack.min.x + 11.0, mtrack.max.x - 11.0), mtrack.min.y + 1.0, Stroke::new(1.0, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.28 } else { 0.10 })));
    p.hline(egui::Rangef::new(mtrack.min.x + 11.0, mtrack.max.x - 11.0), mtrack.max.y - 0.5, Stroke::new(1.0, pt::a(Color32::WHITE, if dark { 0.06 } else { 0.65 })));
    pt::boxed(p, mtrack, 11, track_fill, Stroke::new(1.0, pt::a(col.border, if dark { 0.88 } else { 0.84 })));
    let m_widths: Vec<f32> = modes.iter().map(|(_, label)| pt::tw(p, label, &mf) + 16.0).collect();
    let m_act = modes.iter().position(|(mid, _)| mode == *mid).unwrap_or(0);
    let mut m_tx = mtrack.min.x + m_inset;
    for k in 0..m_act {
        m_tx += m_widths[k] + m_gap;
    }
    let m_tw = m_widths[m_act];
    let mt_id = egui::Id::new(("ovm_hmode_x", key));
    let mw_id = egui::Id::new(("ovm_hmode_w", key));
    let mut cur_mx = ui.ctx().data(|d| d.get_temp::<f32>(mt_id)).unwrap_or(m_tx);
    let mut cur_mw = ui.ctx().data(|d| d.get_temp::<f32>(mw_id)).unwrap_or(m_tw);
    if (m_tx - cur_mx).abs() > 0.3 || (m_tw - cur_mw).abs() > 0.3 {
        cur_mx += (m_tx - cur_mx) * 0.28;
        cur_mw += (m_tw - cur_mw) * 0.28;
        ui.ctx().data_mut(|d| {
            d.insert_temp(mt_id, cur_mx);
            d.insert_temp(mw_id, cur_mw);
        });
        ui.ctx().request_repaint();
    } else if (cur_mx - m_tx).abs() > 0.001 || (cur_mw - m_tw).abs() > 0.001 {
        cur_mx = m_tx;
        cur_mw = m_tw;
        ui.ctx().data_mut(|d| {
            d.insert_temp(mt_id, cur_mx);
            d.insert_temp(mw_id, cur_mw);
        });
    }
    let mthumb_r = Rect::from_min_size(Pos2::new(cur_mx, mtrack.min.y + m_inset), Vec2::new(cur_mw, mtrack.height() - m_inset * 2.0));
    let mthumb_bg = if dark { pt::mix(col.surface, col.accent, 0.15) } else { col.surface };
    pt::glow(ui.painter(), mthumb_r, 8, col.accent, if dark { 0.26 } else { 0.16 }, 8);
    pt::shadow(ui.painter(), mthumb_r, 8, [0, 1], 4, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.44 } else { 0.14 }));
    pt::boxed(ui.painter(), mthumb_r, 8, mthumb_bg, Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, 0.48), if dark { 0.92 } else { 0.88 })));
    pt::top_hl(ui.painter(), mthumb_r, 8, dark, 0.9);
    let mut mx = mtrack.min.x + m_inset;
    for (i, (mid, label)) in modes.iter().enumerate() {
        let active = mode == *mid;
        let w = m_widths[i];
        let mr = Rect::from_min_size(Pos2::new(mx, mtrack.min.y + m_inset), Vec2::new(w, mtrack.height() - m_inset * 2.0));
        mx += w + m_gap;
        let resp = ui.interact(mr, egui::Id::new(("ovm", key, "hmode", mid)), Sense::click())
            .on_hover_text(format!("切换到「{}」视图{}", label, if active { "（当前）" } else { "" }));
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let hov = resp.hovered();
        let pa = ui.painter();
        if !active && hov {
            pt::boxed(pa, mr, 8, pt::mix(track_fill, col.ink, if dark { 0.06 } else { 0.04 }), Stroke::NONE);
        }
        p.text(mr.center(), Align2::CENTER_CENTER, *label, if active { pt::bold_font(11.0) } else { mf.clone() }, if active { col.accent } else if hov { col.ink } else { col.muted });
        if resp.clicked() {
            if let Some(inst) = app.dash.inst.iter_mut().find(|i| i.key == key) {
                inst.mode = mid.to_string();
                out.dirty = true;
            }
        }
    }
    let body = Rect::from_min_max(Pos2::new(r.min.x + 2.0, r.min.y + 36.0), Pos2::new(r.max.x - 2.0, r.max.y - 2.0));
    if body.height() < 40.0 {
        return;
    }
    let countries = jarr(&pool, "countries").to_vec();
    match mode {
        "bar" => {
            // v0.2.487：bar 视图前置 SLA 口径行 —— 整体成功率（请求级）与商汤主力承接占比（成功请求中的主力份额）。
            let sla_b = stats.get("sla").cloned().unwrap_or(Value::Null);
            let sla_att_b = jf(&sla_b, "attempts");
            let sla_ok_b = jf(&sla_b, "ok");
            let sla_rate_b = jf(&sla_b, "success_pct");
            let sla_share_b = jf(&sla_b, "primary_share_pct");
            let mut rows = Vec::new();
            if sla_att_b > 0.0 {
                rows.push(ch::Row::new(
                    "请求成功率",
                    sla_rate_b,
                    format!("{sla_rate_b:.1}%（{} / {}）", fmt_compact(sla_ok_b), fmt_compact(sla_att_b)),
                    if sla_rate_b >= 85.0 { Tone::Green.c500() } else if sla_rate_b >= 55.0 { Tone::Amber.c500() } else { Tone::Rose.c500() },
                ));
            }
            if sla_ok_b > 0.0 {
                rows.push(ch::Row::new("商汤主力承接", sla_share_b, format!("{sla_share_b:.1}%"), Tone::Violet.c500()));
            }
            rows.push(ch::Row::new("站点存活率", site_ratio, format!("{site_ratio:.0}%"), Tone::Green.c500()));
            rows.push(ch::Row::new("出口健康度", proxy_health, format!("{proxy_health:.0}%"), Tone::Blue.c500()));
            rows.push(ch::Row::new("签到异常", failing as f64, format!("{failing} 站"), if failing > 0 { Tone::Rose.c500() } else { Tone::Green.c500() }));
            for c in countries.iter().take(4) {
                let c_code = jstr(c, "code");
                let c_disp = if c_code.is_empty() || c_code == "??" { "未知".to_string() } else { c_code.to_string() };
                rows.push(ch::Row::new(c_disp, jf(c, "n"), fmt_int(jf(c, "n") as i64), Tone::Violet.c500()));
            }
            ch::hbar(p, body, &rows, col, 24.0);
        }
        "detail" => {
            let f = pt::ui_font(11.5);
            let mut yy = body.min.y + 8.0;
            // v0.2.487：读取后端 /api/stats 的 sla 摘要（history.rs overall()），缺失时回退为占位。
            let sla = stats.get("sla").cloned().unwrap_or(Value::Null);
            let sla_att = jf(&sla, "attempts");
            let sla_ok = jf(&sla, "ok");
            let sla_rate = jf(&sla, "success_pct");
            let sla_pok = jf(&sla, "primary_ok");
            let sla_share = jf(&sla, "primary_share_pct");
            let sla_ttft = jf(&sla, "ttft_avg_ms");
            let sla_ttft_n = jf(&sla, "ttft_n");
            let sla_gtps = jf(&sla, "gen_tps");
            let sla_etps = jf(&sla, "e2e_tps");
            let sla_ctok = jf(&sla, "completion_tokens");
            let sla_p50 = jf(&sla, "t2s_p50_ms");
            let sla_p90 = jf(&sla, "t2s_p90_ms");
            let sla_p95 = jf(&sla, "t2s_p95_ms");
            let sla_avg = jf(&sla, "ok_avg_ms");
            let sla_rec = jf(&sla, "recovered");
            let sla_ff = jf(&sla, "final_fail");
            let sla_rrate = jf(&sla, "recovery_rate_pct");
            let sla_detail_rate = if sla_att > 0.0 {
                format!("{sla_rate:.1}%（{} / {}）", fmt_compact(sla_ok), fmt_compact(sla_att))
            } else {
                "暂无数据".to_string()
            };
            let sla_detail_share = if sla_ok > 0.0 {
                format!("{sla_share:.1}%（主力 {} 次 · 他站 {:.1}%）", fmt_compact(sla_pok), jf(&sla, "other_share_pct"))
            } else {
                "暂无数据".to_string()
            };
            let sla_detail_ttft = if sla_ttft_n > 0.0 {
                format!("{sla_ttft:.0} ms（{} 个流式成功样本）", fmt_int(sla_ttft_n as i64))
            } else {
                "暂无流式样本".to_string()
            };
            let sla_detail_tps = if sla_gtps > 0.0 {
                format!("{sla_gtps:.1} tok/s（端到端 {sla_etps:.1} · {} tok）", fmt_compact(sla_ctok))
            } else {
                "暂无生成样本".to_string()
            };
            let sla_detail_t2s = if sla_ok > 0.0 {
                format!("P50 {sla_p50:.0} / P90 {sla_p90:.0} / P95 {sla_p95:.0} ms · 均值 {sla_avg:.0}")
            } else {
                "暂无成功样本".to_string()
            };
            let sla_detail_rec = if sla_rec + sla_ff > 0.0 {
                format!("{sla_rrate:.1}%（恢复 {} 次 / 最终失败 {} 次）", fmt_int(sla_rec as i64), fmt_int(sla_ff as i64))
            } else {
                "暂无失败样本".to_string()
            };
            for (k, v) in [
                ("站点存活率", format!("{site_ratio:.1}%（{} / {}）", fmt_int(alive as i64), fmt_int(groups as i64))),
                ("代理作用域", scope_disp.clone()),
                ("通配模型兜底", if wildcard { "已启用".into() } else { "已关闭".into() }),
                ("签到异常站点", format!("{failing} 站")),
                ("出口库存", format!("{} 活 / {} 总", fmt_int(pool_alive as i64), fmt_int(pool_total as i64))),
                // v0.2.487：以下为 SLA 口径 —— 所有比率按「尝试级 / 请求级」分别统计，耗时只取成功样本。
                ("整体成功率", sla_detail_rate.clone()),
                ("商汤主力承接", sla_detail_share.clone()),
                ("首字均值（流式）", sla_detail_ttft.clone()),
                ("生成速率", sla_detail_tps.clone()),
                ("成功耗时", sla_detail_t2s.clone()),
                ("失败恢复率", sla_detail_rec.clone()),
            ] {
                if yy > body.max.y {
                    break;
                }
                p.rect_filled(Rect::from_min_size(Pos2::new(body.min.x + 2.0, yy - 6.0), Vec2::new(3.0, 12.0)), CornerRadius::same(2), pt::a(col.accent, 0.55));
                p.text(Pos2::new(body.min.x + 11.0, yy), Align2::LEFT_CENTER, k, f.clone(), col.muted);
                p.text(Pos2::new(body.max.x - 2.0, yy), Align2::RIGHT_CENTER, v.clone(), pt::bold_font(11.2), pt::mix(col.ink, col.accent, 0.18));
                if yy + 14.0 < body.max.y {
                    p.hline(egui::Rangef::new(body.min.x + 11.0, body.max.x - 2.0), yy + 10.0, Stroke::new(1.0, pt::a(col.border, 0.35)));
                }
                yy += 20.0;
            }
        }
        _ => {
            let score_txt = format!("{score:.0}%");
            let score_sub = if req_total > 0.0 { "成功率" } else { "活站率" };
            // 上半区 = 环形 + 图例（固定高度）；下半区 = 分隔线 + 活跃代理地区
            let top_h = 63.0f32;
            let div_y = body.min.y + top_h;
            let cy0 = div_y + 14.0;
            let rad = ((top_h - 4.0) * 0.5 - 3.5).clamp(18.0, 34.0);
            let c = Pos2::new(body.min.x + 14.0 + rad + 3.5, body.min.y + top_h * 0.5);
            ch::donut(p, c, rad, 6.5, &[(score, ring_col), ((100.0 - score).max(0.0), pt::a(col.muted, 0.16))], &score_txt, score_sub, col);
            let lx = c.x + rad + 3.5 + 16.0;
            let mut yy = body.min.y + 12.0;
            for (k, v, tone, ink) in [
                ("通配兜底", if wildcard { "已启用".to_string() } else { "已关闭".to_string() }, if wildcard { Tone::Green } else { Tone::Amber }, true),
                ("代理作用域", scope_disp.clone(), Tone::Blue, true),
                ("签到异常", if failing > 0 { format!("{failing} 站") } else { "无异常".to_string() }, if failing > 0 { Tone::Rose } else { Tone::Green }, false),
            ] {
                if yy + 8.0 > body.max.y {
                    break;
                }
                let dc = Pos2::new(lx + 3.0, yy);
                let tc = tone.c500();
                p.circle_filled(dc, 5.4, pt::a(tc, if dark { 0.18 } else { 0.14 }));
                p.circle_filled(dc, 2.8, tc);
                p.circle_filled(Pos2::new(dc.x - 0.6, dc.y - 0.6), 0.8, pt::a(Color32::WHITE, 0.70));
                let leg_tip = match k {
                    "通配兜底" => format!("通配模型兜底：{}（找不到精确匹配的模型时是否允许按通配规则回退）", v),
                    "代理作用域" => format!("代理作用域：{}（{}，当前出口代理范围）", v, if scope.is_empty() { "未设置".to_string() } else { scope.clone() }),
                    "签到异常" => format!("签到异常：{}（近 24 小时内签到失败的站点数）", v),
                    _ => format!("{}：{}", k, v),
                };
                let _ = ui.interact(
                    Rect::from_min_max(Pos2::new(lx - 2.0, yy - 8.0), Pos2::new(body.max.x - 2.0, yy + 8.0)),
                    egui::Id::new(("ovm", key, "hleg", k)),
                    Sense::hover(),
                ).on_hover_text(leg_tip);
                p.text(Pos2::new(lx + 12.0, yy), Align2::LEFT_CENTER, k, pt::ui_font(11.5), col.muted);
                p.text(Pos2::new(body.max.x - 2.0, yy), Align2::RIGHT_CENTER, v, pt::ui_font(11.5), if ink { col.ink } else { tone_ink(col, tone) });
                yy += 19.0;
            }
            // 分隔线
            if div_y + 34.0 < body.max.y {
                p.hline(egui::Rangef::new(body.min.x + 2.0, body.max.x - 2.0), div_y, Stroke::new(1.0, pt::a(col.border, 0.70)));
            }
            if cy0 + 12.0 < body.max.y {
                p.text(Pos2::new(body.min.x + 2.0, cy0), Align2::LEFT_CENTER, "活跃代理地区 Top 5", pt::bold_font(11.0), col.muted);
                let lrf = pt::ui_font(10.5);
                let lrw = pt::tw(p, "管理出口 →", &lrf) + 4.0;
                let lr = Rect::from_min_size(Pos2::new(body.max.x - lrw - 2.0, cy0 - 8.0), Vec2::new(lrw, 16.0));
                let resp = ui.interact(lr, egui::Id::new(("ovm", key, "pool")), Sense::click()).on_hover_text("前往「代理出口池」页面管理出口");
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                p.text(Pos2::new(lr.max.x, cy0), Align2::RIGHT_CENTER, "管理出口 →", lrf, if resp.hovered() { col.ink } else { col.accent });
                if resp.clicked() {
                    out.go_view = Some(View::Pool);
                }
                if countries.is_empty() {
                    p.text(Pos2::new(body.min.x + 2.0, cy0 + 18.0), Align2::LEFT_CENTER, "暂无出口地域数据", pt::ui_font(11.0), col.muted);
                }
                let mx_n = countries.iter().map(|c| jf(c, "n")).fold(0.0f64, f64::max).max(1.0);
                let mut by = cy0 + 15.0;
                for c in countries.iter().take(5) {
                    if by + 6.0 > body.max.y {
                        break;
                    }
                    let n = jf(c, "n");
                    let c_code = jstr(c, "code");
                    let c_unknown = c_code.is_empty() || c_code == "??";
                    let c_disp = if c_unknown { "未知" } else { c_code };
                    let c_total: f64 = countries.iter().map(|x| jf(x, "n")).sum::<f64>().max(1.0);
                    let _ = ui.interact(
                        Rect::from_min_max(Pos2::new(body.min.x, by - 7.0), Pos2::new(body.max.x, by + 7.0)),
                        egui::Id::new(("ovm", key, "ctry", c_code)),
                        Sense::hover(),
                    ).on_hover_text(format!(
                        "活跃出口地区 {}：{} 个出口（占全部活跃出口 {:.1}%）",
                        if c_unknown { "未知（未识别国家 / 地区代码）" } else { c_code },
                        fmt_int(n as i64),
                        n / c_total * 100.0
                    ));
                    if c_unknown {
                        p.text(Pos2::new(body.min.x + 2.0, by), Align2::LEFT_CENTER, c_disp, pt::ui_font(10.5), col.muted);
                    } else {
                        p.text(Pos2::new(body.min.x + 2.0, by), Align2::LEFT_CENTER, c_disp, pt::mono_font(10.5), col.ink);
                    }
                    let tx0 = body.min.x + 34.0;
                    let tx1 = body.max.x - 44.0;
                    if tx1 > tx0 {
                        let trk = Rect::from_min_max(Pos2::new(tx0, by - 2.0), Pos2::new(tx1, by + 2.0));
                        p.rect_filled(trk, CornerRadius::same(2), pt::mix(col.surface, col.ink, if dark { 0.085 } else { 0.06 }));
                        let wfill = ((tx1 - tx0) * (n / mx_n).clamp(0.0, 1.0) as f32).max(2.5);
                        let bar = Rect::from_min_max(Pos2::new(tx0, by - 2.0), Pos2::new(tx0 + wfill, by + 2.0));
                        p.rect_filled(bar, CornerRadius::same(2), pt::a(col.accent, 0.85));
                    }
                    pt::tmono_r(p, &fmt_int(n as i64), body.max.x - 2.0, by, 10.5, col.muted);
                    by += 15.5;
                }
            }
        }
    }
}

// ---------------------------------------------------------------- 客户端接入凭证（connect）

#[allow(clippy::too_many_arguments)]
fn connect(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, r: Rect, p: &Painter) {
    let dark = col.dark;
    let muted = col.muted;
    let stats = &d.stats;
    let listen = {
        let s = stats.get("settings").cloned().unwrap_or(Value::Null);
        let l = jstr(&s, "listen").to_string();
        if l.is_empty() { app.listen.clone() } else { l }
    };
    let boot_ts = jint(stats, "boot_ts");
    let uptime = jint(stats, "uptime_ms");
    // v0.2.430：状态胶囊与健康度卡对齐（y+4），行起点下移 2pt 并加行间发丝分隔线。
    head_pill(p, col, &app.grads.pct_pill, r.max.x - 2.0, r.min.y + 4.0, "OpenAI 兼容", Tone::Blue.c600());
    let api = format!("http://{listen}/v1");
    let rows: [(&str, String, &str); 3] = [
        ("API 地址", api.clone(), "api"),
        ("内核架构", "Rust · axum + reqwest".to_string(), "engine"),
        ("启动时间", if boot_ts > 0 { format!("{} · 已运行 {}", fmt_hm(boot_ts / 1000), fmt_dur(uptime)) } else { "—".to_string() }, "boot"),
    ];
    let mut y = r.min.y + 16.0;
    for (ri, (label, val, tag)) in rows.iter().enumerate() {
        if y + 22.0 > r.max.y - 34.0 {
            break;
        }
        // v0.2.467：标签左侧加强调色刻度、标签文字加粗并略微上提对比度。
        p.rect_filled(
            Rect::from_min_size(Pos2::new(r.min.x + 2.0, y - 4.5), Vec2::new(2.5, 9.0)),
            CornerRadius::same(1),
            pt::a(col.accent, if dark { 0.72 } else { 0.62 }),
        );
        p.text(
            Pos2::new(r.min.x + 10.0, y),
            Align2::LEFT_CENTER,
            *label,
            pt::bold_font(11.2),
            pt::mix(muted, col.ink, if dark { 0.34 } else { 0.28 }),
        );
        let vf = if *tag == "api" { FontId::monospace(11.5) } else { pt::ui_font(11.5) };
        let vw = (r.width() - (if *tag == "api" { 126.0 } else { 100.0 })).max(60.0);
        let show = fit_text(p, val, vw, &vf);
        if *tag != "api" {
            p.text(Pos2::new(r.min.x + 76.0, y), Align2::LEFT_CENTER, show.clone(), vf.clone(), col.ink);
        }
        if *tag == "api" {
            // API 地址：等宽芯片（淡染底 + 细描边 + 微投影 + 顶部高光）；复制图标改为 20×20 圆角徽章，悬停强调色高亮。
            let vw_fit = pt::tw(p, &show, &vf);
            let chip = Rect::from_min_size(Pos2::new(r.min.x + 72.0, y - 9.5), Vec2::new(vw_fit + 14.0, 19.0));
            pt::shadow(p, chip, 6, [0, 1], 2, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 22 } else { 6 }));
            p.rect_filled(chip, CornerRadius::same(6), pt::mix(col.surface, col.ink, if dark { 0.065 } else { 0.035 }));
            p.rect_stroke(chip, CornerRadius::same(6), Stroke::new(1.0, pt::a(col.border, 0.86)), StrokeKind::Inside);
            p.hline(egui::Rangef::new(chip.min.x + 5.0, chip.max.x - 5.0), chip.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 16 } else { 64 })));
            p.text(Pos2::new(chip.min.x + 7.0, y), Align2::LEFT_CENTER, show, vf, pt::a(col.ink, 0.90));
            let cr = Rect::from_center_size(Pos2::new(r.max.x - 12.0, y), Vec2::splat(20.0));
            let resp = ui.interact(cr, egui::Id::new(("ovm", key, "api")), Sense::click()).on_hover_text("点击复制 API 地址");
            let hov = resp.hovered();
            if hov {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                pt::shadow(p, cr, 7, [0, 1], 4, pt::a(col.accent, if dark { 0.30 } else { 0.18 }));
            }
            p.rect_filled(
                cr,
                CornerRadius::same(7),
                if hov { pt::mix(col.surface, col.accent, if dark { 0.18 } else { 0.10 }) } else { pt::mix(col.surface, col.ink, if dark { 0.06 } else { 0.035 }) },
            );
            p.rect_stroke(
                cr,
                CornerRadius::same(7),
                Stroke::new(1.0, if hov { pt::a(col.accent, 0.52) } else { pt::a(col.border, 0.86) }),
                StrokeKind::Inside,
            );
            p.hline(egui::Rangef::new(cr.min.x + 4.0, cr.max.x - 4.0), cr.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 18 } else { 70 })));
            pt::icon(p, Rect::from_center_size(cr.center(), Vec2::splat(11.5)), Icon::Copy, if hov { col.accent } else { muted }, 1.35);
            if resp.clicked() {
                out.copy = Some(api.clone());
                out.toast = Some(format!("已复制 {api}"));
            }
        }
        if ri + 1 < rows.len() {
            p.hline(egui::Rangef::new(r.min.x + 2.0, r.max.x - 2.0), y + 11.0, Stroke::new(1.0, pt::a(col.border, 0.50)));
            p.hline(egui::Rangef::new(r.min.x + 2.0, r.max.x - 2.0), y + 12.5, Stroke::new(1.0, Color32::from_white_alpha(if dark { 12 } else { 56 })));
            p.rect_filled(
                Rect::from_min_size(Pos2::new(r.min.x + 2.0, y + 10.2), Vec2::new(22.0, 1.6)),
                CornerRadius::same(1),
                pt::a(col.accent, 0.66),
            );
        }
        y += 22.0;
    }
    // 按钮
    let bw = ((r.width() - 6.0) * 0.5).max(70.0);
    let bh = 26.0f32;
    let by = r.max.y - bh - 2.0;
    let b1 = Rect::from_min_size(Pos2::new(r.min.x + 2.0, by), Vec2::new(bw - 4.0, bh));
    let b2 = Rect::from_min_size(Pos2::new(r.min.x + 2.0 + bw + 2.0, by), Vec2::new(bw - 4.0, bh));
    for (i, (label, br)) in [("重置冷却状态", b1), ("复制 cURL", b2)].iter().enumerate() {
        let resp = ui.interact(*br, egui::Id::new(("ovm", key, "cbtn", i)), Sense::click()).on_hover_text(if i == 0 { "重置全部账号的冷却状态（POST /api/recheck）" } else { "复制 cURL 调用示例到剪贴板" });
        let hov = resp.hovered();
        if hov {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // v0.2.467：按钮加图标、悬停强调色淡染底、常驻顶部高光与语义图标色。
        let fill = if hov {
            pt::mix(col.hover(), col.accent, if dark { 0.07 } else { 0.04 })
        } else if dark {
            col.elevated
        } else {
            col.surface
        };
        if hov {
            pt::shadow(p, *br, 10, [0, 2], 7, pt::a(col.accent, if dark { 0.26 } else { 0.16 }));
            pt::shadow(p, *br, 10, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 40 } else { 12 }));
        } else {
            pt::shadow(p, *br, 10, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 30 } else { 10 }));
        }
        pt::boxed(p, *br, 10, fill, Stroke::new(1.0, if hov { pt::a(col.accent, 0.52) } else { pt::a(col.border, 0.95) }));
        p.hline(
            egui::Rangef::new(br.min.x + 8.0, br.max.x - 8.0),
            br.min.y + 1.0,
            Stroke::new(1.0, Color32::from_white_alpha(if hov { if dark { 30 } else { 96 } } else if dark { 14 } else { 52 })),
        );
        let bf = pt::bold_font(11.4);
        let tw_b = pt::tw(p, label, &bf);
        let bx0 = br.center().x - (tw_b + 15.0) * 0.5;
        pt::icon(
            p,
            Rect::from_min_size(Pos2::new(bx0, br.center().y - 6.0), Vec2::splat(12.0)),
            if i == 0 { Icon::Refresh } else { Icon::Copy },
            if hov { col.accent } else { muted },
            1.3,
        );
        p.text(Pos2::new(bx0 + 16.0, br.center().y), Align2::LEFT_CENTER, *label, bf, if hov { col.ink } else { muted });
        if resp.clicked() {
            if i == 0 {
                out.posts.push(("/api/recheck", None, "已重置冷却".into()));
            } else {
                let key_txt = if app.entry_key.is_empty() { "sk-local".to_string() } else { app.entry_key.clone() };
                let curl = format!(
                    "curl {api}/chat/completions -H \"Authorization: Bearer {key_txt}\" -H \"Content-Type: application/json\" -d '{{\"model\":\"glm-flash\",\"messages\":[{{\"role\":\"user\",\"content\":\"ping\"}}]}}'"
                );
                out.copy = Some(curl);
                out.toast = Some("已复制 cURL 示例".into());
            }
        }
    }
}

// ---------------------------------------------------------------- 常用运维（ops）

#[allow(clippy::too_many_arguments)]
fn ops(app: &mut NativeApp, ui: &mut Ui, col: &Colors, out: &mut OvOut, r: Rect, p: &Painter) {
    let dark = col.dark;
    let armed = app.ov_arm_rebind.map(|t| t.elapsed() < Duration::from_millis(3200)).unwrap_or(false);
    let items: [(&str, Icon, Tone, bool); 6] = [
        ("一键签到", Icon::CalendarCheck, Tone::Green, false),
        ("测速出口", Icon::Target, Tone::Blue, false),
        ("热重载", Icon::Refresh, Tone::Blue, false),
        ("在线试调", Icon::Zap, Tone::Amber, false),
        ("拉取新出口", Icon::Globe, Tone::Violet, false),
        ("全部换绑", Icon::Pip, Tone::Rose, armed),
    ];
    let ops_hint = [
        "一键签到：立即运行全部站点的签到任务",
        "测速出口：校验并刷新代理出口池延迟",
        "热重载：重新读取网关配置文件",
        "在线试调：向网关自身发送一次模型自检请求",
        "拉取新出口：从上游拉取并注册新的代理出口",
        "全部换绑：把出口重新绑定到各托管账号（需再点一次确认）",
    ];
    let gx0 = r.min.x;
    let gy0 = r.min.y + 4.0;
    let avail_w = r.width();
    let avail_h = r.max.y - gy0;
    let cols = if avail_w >= 880.0 { 6 } else if avail_w >= 560.0 { 3 } else { 2 };
    let gap = 8.0;
    let rows = (6 + cols - 1) / cols;
    let bw = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor().max(60.0);
    let bh = ((avail_h - gap * (rows as f32 - 1.0)) / rows as f32).floor().clamp(26.0, 52.0);
    for (i, (label, icon, tone, hot)) in items.iter().enumerate() {
        let bx = gx0 + (i % cols) as f32 * (bw + gap);
        let by = gy0 + (i / cols) as f32 * (bh + gap);
        let br = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(bw, bh));
        if br.max.y > r.max.y + 1.0 {
            continue;
        }
        let resp = ui.interact(br, egui::Id::new(("ovm", "ops", i)), Sense::click())
            .on_hover_text(ops_hint[i]);
        let hov = resp.hovered();
        if hov {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // v0.2.468：常用运维瓦片重做 —— 圆角 11 + 双层投影（确认态玫瑰光环 / 悬停强调光晕）+ 常驻顶部高光；
        // 图标徽章 26×26 圆角 8 带语义描边、投影与顶部高光；悬停时左侧出现强调色刻度。
        // v0.2.490：运维瓦片图标恢复各自语义色（确认态玫瑰，悬停提亮）。
        let ic = if *hot {
            if dark { Tone::Rose.c500() } else { Tone::Rose.c600() }
        } else if dark {
            tone.c500()
        } else {
            tone.c600()
        };
        let _ = hov;
        let fill = if *hot {
            pt::a(Tone::Rose.c500(), if dark { 0.26 } else { 0.13 })
        } else if hov {
            pt::mix(col.hover(), col.accent, if dark { 0.06 } else { 0.035 })
        } else if dark {
            col.elevated
        } else {
            col.surface
        };
        if *hot {
            pt::shadow(p, br, 11, [0, 3], 12, pt::a(Tone::Rose.c500(), if dark { 0.34 } else { 0.20 }));
            pt::shadow(p, br, 11, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 40 } else { 13 }));
        } else {
            pt::shadow(p, br, 11, [0, 1], 4, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 36 } else { 12 }));
        }
        pt::boxed(
            p,
            br,
            11,
            fill,
            Stroke::new(
                1.0,
                if *hot {
                    pt::a(Tone::Rose.c500(), 0.58)
                } else if hov {
                    pt::a(col.accent, 0.52)
                } else {
                    pt::a(col.border, 0.95)
                },
            ),
        );
        if *hot {
            let ring = br.expand(1.5);
            p.rect(ring, CornerRadius::same(12), Color32::TRANSPARENT, Stroke::new(1.2, pt::a(Tone::Rose.c500(), if dark { 0.34 } else { 0.24 })), StrokeKind::Inside);
        } else if hov {
            p.rect_filled(
                Rect::from_min_size(Pos2::new(br.min.x + 1.0, br.min.y + 9.0), Vec2::new(2.5, br.height() - 18.0)),
                CornerRadius::same(1),
                pt::a(col.accent, if dark { 0.82 } else { 0.72 }),
            );
        }
        let label_show = if *hot { "再次点击确认换绑" } else { *label };
        let lf = pt::bold_font(11.5);
        let lw = pt::tw(p, label_show, &lf);
        let badge_ok = br.width() >= lw + 26.0 + 7.0 + 20.0;
        let inner_w = if badge_ok { 26.0 + 7.0 + lw } else { lw + 26.0 };
        let start = br.center().x - inner_w / 2.0 + if hov && !*hot { 1.0 } else { 0.0 };
        let lbl_col = if hov || *hot { col.ink } else { pt::mix(col.muted, col.ink, if dark { 0.30 } else { 0.24 }) };
        if badge_ok {
            let bb = Rect::from_min_size(Pos2::new(start, br.center().y - 13.0), Vec2::splat(26.0));
            p.rect_filled(
                bb,
                CornerRadius::same(8),
                if *hot {
                    pt::a(Tone::Rose.c500(), if dark { 0.30 } else { 0.17 })
                } else if hov {
                    pt::a(ic, if dark { 0.28 } else { 0.15 })
                } else {
                    pt::a(ic, if dark { 0.20 } else { 0.11 })
                },
            );
            p.rect_stroke(
                bb,
                CornerRadius::same(8),
                Stroke::new(1.0, pt::a(ic, if *hot || hov { if dark { 0.48 } else { 0.36 } } else { if dark { 0.32 } else { 0.22 } })),
                StrokeKind::Inside,
            );
            pt::icon(p, Rect::from_center_size(bb.center(), Vec2::splat(13.5)), *icon, ic, 1.65);
            pt::tl(p, label_show, start + 33.0, br.center().y, 11.5, true, lbl_col);
        } else {
            pt::icon(p, Rect::from_center_size(Pos2::new(start + 7.0, br.center().y), Vec2::splat(13.0)), *icon, ic, 1.5);
            pt::tl(p, label_show, start + 18.0, br.center().y, 11.5, true, lbl_col);
        }
        if resp.clicked() {
            match i {
                0 => out.posts.push(("/api/checkin/run", Some(json!({"dry": false, "force": false, "only_names": [], "concurrency": 8})), "已开始签到".into())),
                1 => out.posts.push(("/api/proxy/refresh", Some(json!({"verify": true, "limit": 0})), "已触发出口测速".into())),
                2 => out.posts.push(("/api/reload", None, "配置已重载".into())),
                3 => out.posts.push(("/api/test", Some(json!({"model": "glm-flash", "prompt": "ping"})), "自检完成".into())),
                4 => out.posts.push(("/api/proxy/refresh", Some(json!({"verify": false, "limit": 200})), "已触发拉取出口".into())),
                _ => {
                    if armed {
                        app.ov_arm_rebind = None;
                        out.posts.push(("/api/proxy/rebind", Some(json!({})), "已提交换绑".into()));
                    } else {
                        app.ov_arm_rebind = Some(Instant::now());
                        out.toast = Some("再点一次「全部换绑」确认".into());
                    }
                }
            }
        }
    }
}
