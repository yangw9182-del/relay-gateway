//! 总览积木内容（续）：分级 / 热门 / 调用 / 签到 / 模型热度 / 失败诊断 / 免费模型 / 成本。

use super::super::ov::{fit_text, tone_ink, OvData, OvOut};
use super::super::ovcharts as ch;
use super::*;
use crate::paint::{fmt_compact, fmt_hm, fmt_int};

/// 卡片内标题 + 模式切换（可点）；返回 (标题行底部 y, 当前模式)。
#[allow(clippy::too_many_arguments)]
pub(super) fn head(
    app: &mut NativeApp,
    ui: &mut Ui,
    col: &Colors,
    p: &Painter,
    r: Rect,
    key: &str,
    _title: &str,
    sub: &str,
    modes: &[&str],
    mode: &str,
    out: &mut OvOut,
) -> f32 {
    let dark = col.dark;
    let sf = pt::ui_font(11.0);
    // 标题已由通用卡片头绘制；这里只画模式切换（右）与动态说明（左）
    // v0.2.432：视图模式改为分段轨道（轨道底 + 强调色晕染滑块 + 顶部高光），与流量卡/健康卡保持一致。
    let tf = pt::ui_font(11.0);
    let gap = 2.0f32;
    let inset = 3.0f32;
    let mut items: Vec<(&str, &str, f32)> = Vec::new();
    let mut total = inset * 2.0;
    for m in modes.iter().rev() {
        let label = dash::mode_label(m);
        let w = pt::tw(p, label, &tf) + 16.0;
        let used = total + w + if items.is_empty() { 0.0 } else { gap };
        if r.max.x - 2.0 - used < r.min.x + 60.0 {
            break;
        }
        total = used;
        items.push((m, label, w));
    }
    items.reverse();
    let mut mx = r.max.x - 2.0;
    if !items.is_empty() {
        // v0.2.470：模式轨道统一为加深淡染凹槽（下投影 + 混合描边 + 内凹顶线 + 底部白高光），与总览 seg / 流量模式轨一致。
        let track = Rect::from_min_size(Pos2::new(r.max.x - 2.0 - total, r.min.y), Vec2::new(total, 30.0));
        let track_fill = pt::mix(col.surface, col.ink, if dark { 0.085 } else { 0.05 });
        pt::shadow(p, track, 12, [0, 2], 6, Color32::from_rgba_unmultiplied(2, 6, 23, if dark { 38 } else { 12 }));
        pt::boxed(p, track, 12, track_fill, Stroke::new(1.0, pt::mix(col.border, col.ink, if dark { 0.10 } else { 0.05 })));
        p.hline(egui::Rangef::new(track.min.x + 7.0, track.max.x - 7.0), track.min.y + 1.0, Stroke::new(1.0, pt::a(col.ink, if dark { 0.16 } else { 0.08 })));
        p.hline(egui::Rangef::new(track.min.x + 7.0, track.max.x - 7.0), track.max.y - 1.5, Stroke::new(1.0, Color32::from_white_alpha(if dark { 14 } else { 80 })));
        let mut ix = track.min.x + inset;
        for (m, label, w) in items.iter() {
            let active = mode == *m;
            let ir = Rect::from_min_size(Pos2::new(ix, track.min.y + inset), Vec2::new(*w, 30.0 - inset * 2.0));
            ix += *w + gap;
            let resp = ui.interact(ir, egui::Id::new(("ovm", key, "mode", *m)), Sense::click())
                .on_hover_text(format!("切换到「{}」视图{}", label, if active { "（当前）" } else { "" }));
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if active {
                let thumb = pt::mix(col.surface, col.accent, if dark { 0.22 } else { 0.11 });
                pt::shadow(p, ir, 9, [0, 2], 8, pt::a(col.accent, if dark { 0.26 } else { 0.16 }));
                pt::shadow(p, ir, 9, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 58 } else { 18 }));
                pt::boxed(p, ir, 9, thumb, Stroke::new(1.0, pt::a(col.accent, if dark { 0.58 } else { 0.48 })));
                p.hline(egui::Rangef::new(ir.min.x + 6.0, ir.max.x - 6.0), ir.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 34 } else { 92 })));
                p.hline(egui::Rangef::new(ir.min.x + 8.0, ir.max.x - 8.0), ir.max.y - 1.5, Stroke::new(1.0, pt::a(col.accent, 0.32)));
            } else if resp.hovered() {
                pt::shadow(p, ir, 9, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 36 } else { 10 }));
                pt::boxed(p, ir, 9, pt::mix(track_fill, col.accent, if dark { 0.16 } else { 0.09 }), Stroke::new(1.0, pt::a(col.accent, 0.30)));
                p.hline(egui::Rangef::new(ir.min.x + 6.0, ir.max.x - 6.0), ir.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 18 } else { 66 })));
            }
            let fg = if active { col.accent } else if resp.hovered() { col.ink } else { col.muted };
            let ff = if active { pt::bold_font(11.0) } else { tf.clone() };
            p.text(ir.center(), Align2::CENTER_CENTER, label, ff, fg);
            if resp.clicked() {
                if let Some(inst) = app.dash.inst.iter_mut().find(|i| i.key == key) {
                    inst.mode = m.to_string();
                    out.dirty = true;
                }
            }
        }
        mx = track.min.x - 4.0;
    }
    if !sub.is_empty() {
        let sub_max = mx - (r.min.x + 2.0) - 10.0;
        if sub_max > 40.0 {
            let ts = fit_text(p, sub, (sub_max - 9.0).max(20.0), &sf);
            // v0.2.470：说明文字前加 2.5×9 强调色刻度，与配置项标签/表格状态刻度统一。
            p.rect_filled(
                Rect::from_min_size(Pos2::new(r.min.x + 2.0, r.min.y + 11.5), Vec2::new(2.5, 9.0)),
                CornerRadius::same(1),
                pt::a(col.accent, if dark { 0.72 } else { 0.62 }),
            );
            p.text(Pos2::new(r.min.x + 10.0, r.min.y + 16.0), Align2::LEFT_CENTER, ts, sf, pt::a(col.muted, 0.96));
        }
    }
    r.min.y + 34.0
}

fn link(ui: &mut Ui, col: &Colors, p: &Painter, r: Rect, id: egui::Id, label: &str) -> bool {
    // v0.2.432：链接改为 11 号，悬停显示强调色柔底胶囊 + 细下划线。
    let f = pt::ui_font(11.0);
    let w = pt::tw(p, label, &f);
    let lr = Rect::from_min_size(Pos2::new(r.max.x - w - 10.0, r.max.y - 20.0), Vec2::new(w + 10.0, 18.0));
    let clean = label.trim_end_matches(|c: char| c == '→' || c.is_whitespace());
    let resp = ui.interact(lr, id, Sense::click()).on_hover_text(format!("跳转到「{}」", clean));
    // v0.2.470：悬停胶囊加双层强调投影 + 同色内描边 + 顶部高光，静态时加微弱强调色底点。
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        pt::shadow(p, lr, 7, [0, 2], 7, pt::a(col.accent, if col.dark { 0.26 } else { 0.16 }));
        pt::shadow(p, lr, 7, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if col.dark { 40 } else { 12 }));
        pt::boxed(p, lr, 7, col.accent_soft(if col.dark { 40 } else { 26 }), Stroke::new(1.0, pt::a(col.accent, if col.dark { 0.44 } else { 0.34 })));
        p.hline(egui::Rangef::new(lr.min.x + 6.0, lr.max.x - 6.0), lr.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 28 } else { 92 })));
        let tx0 = lr.center().x - w * 0.5;
        p.hline(egui::Rangef::new(tx0 + 1.0, tx0 + w - 10.0), lr.max.y - 3.0, Stroke::new(1.0, pt::a(col.accent, 0.60)));
    } else {
        p.circle_filled(Pos2::new(lr.min.x + 4.0, lr.center().y), 1.8, pt::a(col.accent, 0.55));
    }
    let dx = if hov { 1.5 } else { 0.0 };
    p.text(Pos2::new(lr.center().x + dx, lr.center().y), Align2::CENTER_CENTER, label, f, if hov { col.ink } else { col.accent });
    resp.clicked()
}

fn mode_chart(p: &Painter, col: &Colors, mode: &str, body: Rect, rows: &[ch::Row], center_main: &str, center_sub: &str) {
    match mode {
        "column" => {
            ch::vbar(p, body, rows, col);
        }
        "donut" => {
            let segs: Vec<(f64, Color32)> = rows.iter().map(|r| (r.value, r.color)).collect();
            let c = Pos2::new(body.center().x, body.center().y);
            let rad = (body.width().min(body.height()) * 0.34).clamp(20.0, 56.0);
            ch::donut(p, c, rad, 9.0, &segs, center_main, center_sub, col);
            // 图例（左上）
            let f = pt::ui_font(10.5);
            let mut y = body.min.y + 8.0;
            for r in rows.iter().take(5) {
                if y + 10.0 > body.max.y {
                    break;
                }
                // v0.2.455：图例色点加淡光晕与白芯高光。
                p.circle_filled(Pos2::new(c.x + rad + 18.0, y), 5.4, pt::a(r.color, if col.dark { 0.18 } else { 0.13 }));
                p.circle_filled(Pos2::new(c.x + rad + 18.0, y), 3.0, r.color);
                p.circle_filled(Pos2::new(c.x + rad + 17.3, y - 0.7), 0.85, Color32::from_white_alpha(if col.dark { 130 } else { 190 }));
                let label = fit_text(p, &r.label, (body.max.x - (c.x + rad + 26.0)).max(10.0), &f);
                p.text(Pos2::new(c.x + rad + 26.0, y), Align2::LEFT_CENTER, label, f.clone(), col.muted);
                y += 17.0;
            }
        }
        "line" => {
            let pts: Vec<f64> = rows.iter().map(|r| r.value).collect();
            ch::line_chart(p, body, &pts, rows.first().map(|r| r.color).unwrap_or(col.accent), Some(pt::a(col.accent, 0.10)), col, true);
        }
        "detail" => {
            // v0.2.455：明细视图重做——表头底带 + 前三名奖牌圆环 + 行悬停强调高亮与刻度 + 数值信息色芯片。
            let dark = col.dark;
            let f = pt::ui_font(11.0);
            let fh = pt::bold_font(10.8);
            let hover = p.ctx().pointer_hover_pos();
            let head_r = Rect::from_min_max(Pos2::new(body.min.x, body.min.y + 1.0), Pos2::new(body.max.x, body.min.y + 23.0));
            p.rect_filled(head_r, CornerRadius::same(6), pt::mix(col.surface, col.ink, if dark { 0.06 } else { 0.035 }));
            p.hline(
                egui::Rangef::new(head_r.min.x + 6.0, head_r.max.x - 6.0),
                head_r.min.y + 1.0,
                Stroke::new(1.0, Color32::from_white_alpha(if dark { 16 } else { 70 })),
            );
            let hy = head_r.center().y;
            p.text(Pos2::new(body.min.x + 14.0, hy), Align2::CENTER_CENTER, "#", fh.clone(), col.muted);
            p.text(Pos2::new(body.min.x + 42.0, hy), Align2::LEFT_CENTER, "名称", fh.clone(), col.muted);
            p.text(Pos2::new(body.max.x - 11.0, hy), Align2::RIGHT_CENTER, "数值", fh.clone(), col.muted);
            let mut yy = head_r.max.y + 11.0;
            for (i, r) in rows.iter().enumerate() {
                if yy + 9.0 > body.max.y {
                    break;
                }
                let row_r = Rect::from_min_max(Pos2::new(body.min.x, yy - 9.0), Pos2::new(body.max.x, yy + 9.0));
                let hov = hover.map(|hp| row_r.contains(hp)).unwrap_or(false);
                if hov {
                    p.rect_filled(row_r, CornerRadius::same(6), pt::a(col.accent, if dark { 0.10 } else { 0.06 }));
                    p.rect_filled(
                        Rect::from_min_size(Pos2::new(row_r.min.x + 1.0, row_r.min.y + 4.0), Vec2::new(2.0, 10.0)),
                        CornerRadius::same(1),
                        col.accent,
                    );
                }
                // 排名：前三名用成功 / 信息 / 警示色圆环奖牌
                let rx = body.min.x + 14.0;
                if i < 3 {
                    let (rc, rr) = match i {
                        0 => (col.ok(), 7.4f32),
                        1 => (col.info(), 7.0),
                        _ => (col.warn(), 6.6),
                    };
                    p.circle_filled(Pos2::new(rx, yy), rr + 1.0, pt::a(rc, if dark { 0.16 } else { 0.11 }));
                    p.circle_stroke(Pos2::new(rx, yy), rr, Stroke::new(1.0, pt::a(rc, 0.48)));
                    p.text(Pos2::new(rx, yy), Align2::CENTER_CENTER, format!("{}", i + 1), pt::bold_font(10.0), rc);
                } else {
                    p.text(Pos2::new(rx, yy), Align2::CENTER_CENTER, format!("{}", i + 1), f.clone(), pt::a(col.muted, 0.90));
                }
                // 颜色点：淡光晕 + 核心 + 左上高光
                let dx = body.min.x + 33.0;
                p.circle_filled(Pos2::new(dx, yy), 5.4, pt::a(r.color, if dark { 0.16 } else { 0.12 }));
                p.circle_filled(Pos2::new(dx, yy), 3.0, r.color);
                p.circle_filled(Pos2::new(dx - 0.8, yy - 0.8), 0.9, Color32::from_white_alpha(if dark { 130 } else { 190 }));
                let nm = fit_text(p, &r.label, (body.width() - 150.0).max(20.0), &f);
                p.text(Pos2::new(body.min.x + 43.0, yy), Align2::LEFT_CENTER, nm, f.clone(), if hov { col.ink } else { col.ink });
                // 数值：信息蓝淡底芯片
                let vt = &r.text;
                let vw = pt::tw(p, vt, &fh);
                let chip_r = Rect::from_min_max(Pos2::new(body.max.x - vw - 21.0, yy - 8.0), Pos2::new(body.max.x - 2.0, yy + 8.0));
                // v0.2.470：数值信息芯片补信息色微投影与顶部高光，悬停行提亮描边。
                pt::shadow(p, chip_r, 6, [0, 1], 3, pt::a(col.info(), if dark { 0.24 } else { 0.14 }));
                p.rect_filled(chip_r, CornerRadius::same(6), pt::a(col.info(), if dark { 0.13 } else { 0.08 }));
                p.rect_stroke(
                    chip_r,
                    CornerRadius::same(6),
                    Stroke::new(1.0, pt::a(col.info(), if hov { if dark { 0.50 } else { 0.38 } } else if dark { 0.32 } else { 0.22 })),
                    StrokeKind::Inside,
                );
                p.hline(egui::Rangef::new(chip_r.min.x + 4.0, chip_r.max.x - 4.0), chip_r.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 18 } else { 70 })));
                p.text(Pos2::new(body.max.x - 11.0, yy), Align2::RIGHT_CENTER, vt, fh.clone(), tone_ink(col, Tone::Blue));
                yy += 20.0;
            }
        }
        _ => {
            ch::hbar(p, body, rows, col, 24.0);
        }
    }
}

// ---------------------------------------------------------------- 站点分级与活号分布（tiers）

#[allow(clippy::too_many_arguments)]
fn tiers(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let mut buckets: [(&str, f64, f64); 5] = [("快速", 0.0, 0.0), ("标准", 0.0, 0.0), ("慢速", 0.0, 0.0), ("未分级", 0.0, 0.0), ("其他", 0.0, 0.0)];
    for g in &d.groups {
        let t = jstr(g, "tier").to_ascii_lowercase();
        let idx = match t.as_str() {
            "fast" => 0,
            "normal" => 1,
            "slow" => 2,
            "" => 3,
            _ => 4,
        };
        buckets[idx].1 += 1.0;
        buckets[idx].2 += jf(g, "alive");
    }
    let show_alive = true;
    let total_sites: f64 = buckets.iter().map(|b| b.1).sum();
    let total_alive: f64 = buckets.iter().map(|b| b.2).sum();
    let sub = if d.groups.is_empty() { "正在采样站点…".to_string() } else { format!("已采样 {} 个启用站点 · 活号合计 {}", fmt_int(d.groups.len() as i64), fmt_int(total_alive as i64)) };
    let body_top = head(app, ui, col, p, r, key, "站点分级与活号分布", &sub, &["column", "bar", "donut", "detail"], mode, out);
    let body = Rect::from_min_max(Pos2::new(r.min.x + 2.0, body_top + 2.0), Pos2::new(r.max.x - 2.0, r.max.y - (if r.height() > 120.0 { 20.0 } else { 2.0 })));
    if body.height() < 24.0 {
        return;
    }
    if d.groups.is_empty() {
        ch::empty_state(p, body, col, "正在采样站点…");
        return;
    }
    let rows: Vec<ch::Row> = buckets
        .iter()
        .filter(|b| b.1 > 0.0)
        .enumerate()
        .map(|(i, b)| {
            let v = if show_alive { b.2 } else { b.1 };
            let txt = if mode == "detail" { format!("{} 站 · {} 活号", fmt_int(b.1 as i64), fmt_int(b.2 as i64)) } else { format!("{} 站 · {} 活", fmt_int(b.1 as i64), fmt_int(b.2 as i64)) };
            let _ = i;
            ch::Row::new(b.0, v, txt, ch::hue(idx_of(b.0)), )
        })
        .collect();
    let _ = total_sites;
    let main = fmt_int(total_alive as i64);
    mode_chart(p, col, mode, body, &rows, &main, "活号");
    if link(ui, col, p, r, egui::Id::new(("ovm", key, "lnk")), "查看站点 →") {
        out.go_view = Some(View::Groups);
    }
}

fn idx_of(name: &str) -> usize {
    match name.chars().next() {
        Some('快') => 0,
        Some('标') => 1,
        Some('慢') => 2,
        Some('未') => 3,
        _ => 4,
    }
}

// ---------------------------------------------------------------- 热门调度模型（hot）

#[allow(clippy::too_many_arguments)]
fn hot(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let routes = jarr(&d.stats, "routes").to_vec();
    let mut entries: Vec<(String, f64, String)> = Vec::new();
    if !routes.is_empty() {
        let mut rs = routes.clone();
        rs.sort_by(|a, b| jf(b, "attempts").partial_cmp(&jf(a, "attempts")).unwrap_or(std::cmp::Ordering::Equal));
        for x in rs.iter().take(6) {
            let name = {
                let m = jstr(x, "model");
                if !m.is_empty() { m.to_string() } else { jstr(x, "req_model").to_string() }
            };
            let att = jf(x, "attempts");
            let ok = jf(x, "ok");
            // v0.2.487：调度明细追加 SLA 口径 —— 尝试级成功率、主力（商汤）承接占比、成功耗时 P50。
            let mut txt = format!("{} 次 · 成功 {}", fmt_compact(att), fmt_compact(ok));
            if att > 0.0 {
                txt.push_str(&format!(" · {:.1}%", jf(x, "success_pct")));
            }
            let pshare = jf(x, "primary_share_pct");
            let p50 = jf(x, "t2s_p50_ms");
            if ok > 0.0 && pshare > 0.0 {
                txt.push_str(&format!(" · 承接 {pshare:.0}%"));
            }
            if ok > 0.0 && p50 > 0.0 {
                txt.push_str(&format!(" · P50 {:.2}s", p50 / 1000.0));
            }
            entries.push((name, att, txt));
        }
    } else {
        let mut gs: Vec<&Value> = d.groups.iter().filter(|g| jbool(g, "enabled") && jf(g, "alive") > 0.0).collect();
        gs.sort_by(|a, b| {
            let rank = |g: &Value| match jstr(g, "tier") {
                "fast" => 3,
                "normal" => 2,
                "slow" => 1,
                _ => 0,
            };
            rank(b).cmp(&rank(a)).then(jf(b, "alive").partial_cmp(&jf(a, "alive")).unwrap_or(std::cmp::Ordering::Equal))
        });
        for g in gs.iter().take(6) {
            let name = jstr(g, "name").to_string();
            let alive = jf(g, "alive");
            let accts = jf(g, "accounts");
            let tier = jstr(g, "tier");
            let tl = match tier {
                "" => "未分级".to_string(),
                "fast" => "快速".to_string(),
                "normal" => "标准".to_string(),
                "slow" => "慢速".to_string(),
                other => other.to_string(),
            };
            entries.push((name, alive, format!("{} / {} 活号 · {tl}", fmt_int(alive as i64), fmt_int(accts as i64))));
        }
    }
    let sub = if !routes.is_empty() {
        "按调度尝试次数排序 · 成功率 / 商汤承接 / 成功耗时 P50".to_string()
    } else {
        "调度统计尚未启用，暂按站点活号排序".to_string()
    };
    let body_top = head(app, ui, col, p, r, key, "热门调度模型", &sub, &["bar", "column", "donut", "line", "detail"], mode, out);
    let body = Rect::from_min_max(Pos2::new(r.min.x + 2.0, body_top + 2.0), Pos2::new(r.max.x - 2.0, r.max.y - (if r.height() > 120.0 { 20.0 } else { 2.0 })));
    if body.height() < 24.0 {
        return;
    }
    if entries.is_empty() {
        ch::empty_state(p, body, col, "暂无调度数据");
        return;
    }
    let rows: Vec<ch::Row> = entries
        .iter()
        .enumerate()
        .map(|(i, (name, v, txt))| ch::Row::new(name.clone(), *v, txt.clone(), ch::hue(i)))
        .collect();
    let total: f64 = entries.iter().map(|e| e.1).sum();
    mode_chart(p, col, mode, body, &rows, &fmt_compact(total), "合计");
    if link(ui, col, p, r, egui::Id::new(("ovm", key, "lnk")), "查看站点 →") {
        out.go_view = Some(View::Groups);
    }
}

// ---------------------------------------------------------------- 最近调用（calls）

#[allow(clippy::too_many_arguments)]
fn calls(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, r: Rect, p: &Painter) {
    let dark = col.dark;
    let summary = d.stats.get("summary").cloned().unwrap_or(Value::Null);
    let arr: &[Value] = if !d.calls.is_empty() { &d.calls } else { jarr(&d.stats, "calls") };
    let total = arr.len();
    let ok_n = arr.iter().filter(|c| jbool(c, "ok")).count();
    let fail_n = total - ok_n;
    let avg_ms = if total > 0 {
        arr.iter().map(|c| jf(c, "ms")).sum::<f64>() / total as f64
    } else {
        jf(&summary, "avg_ms")
    };
    // 胶囊（标题已由通用卡片头绘制）
    // v0.2.433：统计胶囊改为 22 高、圆角 11、带微投影与顶部高光，字号加粗更醒目。
    let mut bx = r.max.x - 2.0;
    // v0.2.487：除 成功/失败/均耗时 外，追加 SLA 口径胶囊（商汤承接 · 首字（流式成功）· 生成速率），
    // 从右往左画，卡片太窄时循环自动截断。
    let sla = d.stats.get("sla").cloned().unwrap_or(Value::Null);
    let sla_ok = jf(&sla, "ok");
    let sla_att = jf(&sla, "attempts");
    let mut items: Vec<(String, Tone)> = vec![
        (format!("成功 {ok_n}"), Tone::Green),
        (format!("失败 {fail_n}"), Tone::Rose),
        (format!("均 {:.0}ms", avg_ms), Tone::Blue),
    ];
    let share = jf(&sla, "primary_share_pct");
    if sla_ok > 0.0 {
        items.push((format!("商汤 {:.0}%", share), Tone::Violet));
    }
    let ttft = jf(&sla, "ttft_avg_ms");
    if jf(&sla, "ttft_n") > 0.0 && ttft > 0.0 {
        items.push((format!("首字 {:.0}ms", ttft), Tone::Amber));
    }
    let tps = jf(&sla, "gen_tps");
    if tps > 0.0 {
        items.push((format!("{tps:.1} tok/s"), Tone::Blue));
    }
    let _ = sla_att;
    let f = pt::bold_font(10.8);
    for (label, tone) in items.iter() {
        let tw = pt::tw(p, label, &f);
        // v0.2.469：统计胶囊加三层光晕点（外光晕 / 细环 / 芯点 + 左上白高光），语义混合描边与顶部高光。
        let pr = Rect::from_min_size(Pos2::new(bx - tw - 27.0, r.min.y + 3.0), Vec2::new(tw + 27.0, 22.0));
        if pr.min.x < r.min.x + 8.0 {
            break;
        }
        bx -= tw + 31.0;
        pt::shadow(p, pr, 11, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 44 } else { 14 }));
        pt::boxed(
            p,
            pr,
            11,
            pt::a(tone.c500(), if dark { 0.16 } else { 0.10 }),
            Stroke::new(1.0, pt::mix(pt::a(tone.c500(), if dark { 0.42 } else { 0.32 }), col.border, if dark { 0.24 } else { 0.34 })),
        );
        p.hline(egui::Rangef::new(pr.min.x + 7.0, pr.max.x - 7.0), pr.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 20 } else { 74 })));
        let dc = Pos2::new(pr.min.x + 10.5, pr.center().y);
        let tcol = if dark { tone.c500() } else { tone.c600() };
        p.circle_filled(dc, 5.6, pt::a(tone.c500(), if dark { 0.22 } else { 0.16 }));
        p.circle_stroke(dc, 3.9, Stroke::new(1.0, pt::a(tone.c500(), 0.42)));
        p.circle_filled(dc, 2.4, tcol);
        p.circle_filled(Pos2::new(dc.x - 0.7, dc.y - 0.7), 0.65, Color32::from_white_alpha(if dark { 110 } else { 170 }));
        p.text(Pos2::new(pr.min.x + 18.0, pr.center().y), Align2::LEFT_CENTER, label.as_str(), f.clone(), tcol);
    }
    // 只看失败开关
    let tr = Rect::from_min_size(Pos2::new(r.min.x + 2.0, r.max.y - 18.0), Vec2::new(82.0, 16.0));
    let resp = ui.interact(tr, egui::Id::new(("ovm", key, "failonly")), Sense::click())
        .on_hover_text("只看失败：仅显示失败的调用记录，再次点击恢复全部");
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let on = app.ov_fail_only;
    if resp.hovered() || on {
        p.rect_filled(
            tr,
            CornerRadius::same(7),
            if on { pt::a(Tone::Rose.c500(), if dark { 0.16 } else { 0.10 }) } else { pt::mix(col.hover(), col.accent, if dark { 0.06 } else { 0.035 }) },
        );
        if resp.hovered() && !on {
            p.rect_stroke(tr, CornerRadius::same(7), Stroke::new(1.0, pt::a(col.accent, 0.42)), StrokeKind::Inside);
        }
        if on {
            p.rect_stroke(tr, CornerRadius::same(7), Stroke::new(1.0, pt::a(Tone::Rose.c500(), if dark { 0.44 } else { 0.32 }) ), StrokeKind::Inside);
        }
    }
    let box_r = Rect::from_center_size(Pos2::new(tr.min.x + 10.0, tr.center().y), Vec2::splat(14.0));
    if on {
        pt::shadow(p, box_r, 5, [0, 1], 4, pt::a(Tone::Rose.c500(), if dark { 0.42 } else { 0.28 }));
        pt::boxed(p, box_r, 5, Tone::Rose.c500(), Stroke::new(1.0, Tone::Rose.c500()));
        p.hline(egui::Rangef::new(box_r.min.x + 3.0, box_r.max.x - 3.0), box_r.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 40 } else { 80 })));
        p.line_segment([Pos2::new(box_r.min.x + 3.4, box_r.center().y + 0.4), Pos2::new(box_r.min.x + 6.0, box_r.center().y + 3.0)], Stroke::new(1.6, Color32::WHITE));
        p.line_segment([Pos2::new(box_r.min.x + 6.0, box_r.center().y + 3.0), Pos2::new(box_r.max.x - 3.2, box_r.min.y + 4.2)], Stroke::new(1.6, Color32::WHITE));
    } else {
        pt::boxed(
            p,
            box_r,
            5,
            pt::mix(col.surface, col.ink, if dark { 0.05 } else { 0.03 }),
            Stroke::new(1.0, if resp.hovered() { pt::a(col.accent, 0.60) } else { pt::a(col.muted, 0.80) }),
        );
        p.hline(egui::Rangef::new(box_r.min.x + 3.0, box_r.max.x - 3.0), box_r.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 14 } else { 60 })));
    }
    p.text(
        Pos2::new(box_r.max.x + 6.0, tr.center().y),
        Align2::LEFT_CENTER,
        "只看失败",
        if on { pt::bold_font(11.0) } else if resp.hovered() { pt::bold_font(11.0) } else { pt::ui_font(11.0) },
        if on { Tone::Rose.c600() } else if resp.hovered() { col.ink } else { col.muted },
    );
    if resp.clicked() {
        app.ov_fail_only = !on;
    }
    if link(ui, col, p, r, egui::Id::new(("ovm", key, "lnk")), "全部流水 →") {
        out.go_view = Some(View::Logs);
    }
    let body = Rect::from_min_max(Pos2::new(r.min.x + 2.0, r.min.y + 26.0), Pos2::new(r.max.x - 2.0, r.max.y - 20.0));
    if body.height() < 16.0 {
        return;
    }
    let rows: Vec<&Value> = arr.iter().filter(|c| !app.ov_fail_only || !jbool(c, "ok")).collect();
    if rows.is_empty() {
        ch::empty_state(p, body, col, if app.ov_fail_only { "暂无失败调用" } else { "暂无调用记录" });
        return;
    }
    // v0.2.433：行距 20 → 24，整行悬停柔底 + 发丝分隔线，状态点加柔光晕，时间与耗时保持等宽。
    let f = pt::bold_font(11.2);
    let mf = pt::mono_font(10.5);
    let mut yy = body.min.y + 11.0;
    let rh = 24.0;
    let nrows = rows.len();
    for (ri, c) in rows.iter().enumerate() {
        if yy + 9.0 > body.max.y {
            break;
        }
        let ok = jbool(c, "ok");
        let ts = jint(c, "ts");
        let ms = jint(c, "ms");
        let tone = if ok { Tone::Green } else { Tone::Rose };
        let row_r = Rect::from_min_max(Pos2::new(body.min.x + 1.0, yy - 10.5), Pos2::new(body.max.x - 1.0, yy + 10.5));
        let mfull = {
            let m = jstr(c, "model");
            if m.is_empty() { jstr(c, "req_model") } else { m }
        };
        let mfull = if mfull.is_empty() { "（未知模型）" } else { mfull };
        let status = jint(c, "status");
        let status_txt = format!("HTTP {status}");
        let row_hint = if ok {
            let mut h = format!("{} · {} · 成功 · {} ms", fmt_hm(ts), mfull, ms);
            let ttft = jf(c, "ttft_ms");
            if jbool(c, "stream") && ttft > 0.0 {
                h.push_str(&format!(" · 首字 {:.0}ms", ttft));
            }
            let gtps = jf(c, "gen_tps");
            if gtps > 0.0 {
                h.push_str(&format!(" · 生成 {gtps:.1} tok/s"));
            }
            if jbool(c, "recovered") {
                h.push_str(&format!(" · 第 {} 次尝试恢复成功", jint(c, "attempt")));
            }
            h
        } else {
            format!("{} · {} · 失败 HTTP {} · {} ms", fmt_hm(ts), mfull, status, ms)
        };
        let rresp = ui.interact(row_r, egui::Id::new(("ovm", key, "callrow", ri)), Sense::hover()).on_hover_text(row_hint);
        // v0.2.469：行悬停改为强调淡染 + 左侧 2×10 刻度 + 语义色内描边；状态点升级三层光晕点。
        if rresp.hovered() {
            p.rect_filled(row_r, CornerRadius::same(7), pt::a(tone.c500(), if dark { 0.12 } else { 0.075 }));
            p.rect(row_r, CornerRadius::same(7), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(tone.c500(), if dark { 0.40 } else { 0.30 })), StrokeKind::Inside);
            p.rect_filled(
                Rect::from_min_size(Pos2::new(row_r.min.x + 2.0, row_r.min.y + 5.5), Vec2::new(2.0, 10.0)),
                CornerRadius::same(1),
                pt::a(tone.c500(), if dark { 0.88 } else { 0.76 }),
            );
        }
        if ri + 1 < nrows && !rresp.hovered() {
            p.hline(egui::Rangef::new(body.min.x + 8.0, body.max.x - 8.0), yy + 12.0, Stroke::new(1.0, pt::a(col.border, 0.34)));
        }
        let dx = body.min.x + 9.0;
        let dot_c = Pos2::new(dx, yy);
        let tcol = if dark { tone.c500() } else { tone.c600() };
        p.circle_filled(dot_c, 5.8, pt::a(tone.c500(), if dark { 0.20 } else { 0.14 }));
        p.circle_stroke(dot_c, 4.0, Stroke::new(1.0, pt::a(tone.c500(), 0.42)));
        p.circle_filled(dot_c, 2.6, tcol);
        p.circle_filled(Pos2::new(dot_c.x - 0.7, dot_c.y - 0.7), 0.8, Color32::from_white_alpha(if dark { 120 } else { 180 }));
        p.text(Pos2::new(dx + 12.0, yy), Align2::LEFT_CENTER, fmt_hm(ts), mf.clone(), if rresp.hovered() { pt::a(col.ink, 0.82) } else { pt::a(col.muted, 0.95) });
        let right_txt = if ok { format!("{ms} ms") } else { format!("HTTP {status} · {ms} ms") };
        let rw = pt::tw(p, &right_txt, &mf);
        let name_max = body.width() - 74.0 - rw - 10.0;
        let name = fit_text(p, mfull, name_max.max(20.0), &f);
        p.text(Pos2::new(body.min.x + 54.0, yy), Align2::LEFT_CENTER, name, f.clone(), col.ink);
        if !ok {
            // 失败行：HTTP 状态徽章（圆角 6 + 玫瑰投影 + 顶部高光）+ 耗时语义芯片
            let sw = pt::tw(p, &status_txt, &mf);
            let time_txt = format!("{ms} ms");
            let tw2 = pt::tw(p, &time_txt, &mf);
            let chip_w = tw2 + 12.0;
            let time_r = Rect::from_min_size(Pos2::new(body.max.x - 6.0 - chip_w, yy - 8.5), Vec2::new(chip_w, 17.0));
            let badge_r = Rect::from_min_size(Pos2::new(time_r.min.x - 6.0 - sw - 12.0, yy - 8.5), Vec2::new(sw + 12.0, 17.0));
            pt::shadow(p, badge_r, 6, [0, 1], 3, pt::a(Tone::Rose.c500(), if dark { 0.34 } else { 0.20 }));
            pt::boxed(p, badge_r, 6, pt::a(Tone::Rose.c500(), if dark { 0.18 } else { 0.11 }), Stroke::new(1.0, pt::a(Tone::Rose.c500(), 0.36)));
            p.hline(egui::Rangef::new(badge_r.min.x + 4.0, badge_r.max.x - 4.0), badge_r.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 22 } else { 76 })));
            p.text(badge_r.center(), Align2::CENTER_CENTER, &status_txt, mf.clone(), Tone::Rose.c600());
            pt::boxed(p, time_r, 6, pt::a(Tone::Rose.c500(), if dark { 0.14 } else { 0.085 }), Stroke::new(1.0, pt::a(Tone::Rose.c500(), if dark { 0.32 } else { 0.24 })));
            p.text(time_r.center(), Align2::CENTER_CENTER, &time_txt, mf.clone(), if dark { Tone::Rose.c500() } else { Tone::Rose.c600() });
        } else {
            let chip_w = rw + 12.0;
            let time_r = Rect::from_min_size(Pos2::new(body.max.x - 6.0 - chip_w, yy - 8.5), Vec2::new(chip_w, 17.0));
            pt::boxed(
                p,
                time_r,
                6,
                pt::mix(col.surface, col.ink, if dark { 0.06 } else { 0.035 }),
                Stroke::new(1.0, pt::a(col.border, 0.86)),
            );
            p.text(time_r.center(), Align2::CENTER_CENTER, right_txt, mf.clone(), pt::a(col.ink, 0.86));
        }
        yy += rh;
    }
}

// ---------------------------------------------------------------- 签到概览（checkinCal）

#[allow(clippy::too_many_arguments)]
fn checkin(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let ck = &d.ck;
    let ok_today = jf(ck, "ok_today");
    let sites = jf(ck, "sites");
    let failing = jf(ck, "failing");
    let running = jbool(ck, "running");
    let today_in = jf(ck, "today_in");
    let normal_tokens = jf(ck, "normal_tokens");
    let degraded = jf(ck, "degraded");
    let rate = if sites > 0.0 { (ok_today / sites * 100.0).clamp(0.0, 100.0) } else { 0.0 };
    let sub = format!("成功 {} · 失败 {} · 今日入账 {}", fmt_int(ok_today as i64), fmt_int(failing as i64), fmt_compact(today_in));
    let body_top = head(app, ui, col, p, r, key, "签到概览", &sub, &["donut", "bar", "detail"], mode, out);
    let body = Rect::from_min_max(Pos2::new(r.min.x + 2.0, body_top + 2.0), Pos2::new(r.max.x - 2.0, r.max.y - (if r.height() > 120.0 { 20.0 } else { 2.0 })));
    if body.height() < 24.0 {
        return;
    }
    let rows = vec![
        ch::Row::new("今日成功", ok_today, fmt_int(ok_today as i64), Tone::Green.c500()),
        ch::Row::new("今日失败", failing, fmt_int(failing as i64), Tone::Rose.c500()),
        ch::Row::new("尚未签到", (sites - ok_today - failing).max(0.0), fmt_int((sites - ok_today - failing).max(0.0) as i64), pt::a(col.muted, 0.3)),
    ];
    mode_chart(p, col, mode, body, &rows, &format!("{rate:.0}%"), "签到率");
    // 状态脚注
    let mut nx = r.min.x + 2.0;
    let fy = r.max.y - 8.0;
    if running {
        let bw = ch::badge(p, nx, fy, "正在后台分批执行签到…", Tone::Blue.c600(), pt::a(Tone::Blue.c500(), 0.14));
        ui.interact(Rect::from_min_size(Pos2::new(nx, fy - 9.0), Vec2::new(bw, 18.0)), egui::Id::new(("ovm", key, "ckb", 0)), Sense::hover()).on_hover_text("签到任务正在后台分批执行，完成后自动刷新");
        nx += bw + 6.0;
    }
    if degraded > 0.0 {
        let w = ch::badge(p, nx, fy, &format!("降级 {degraded:.0} 站"), Tone::Amber.c600(), pt::a(Tone::Amber.c500(), 0.14));
        ui.interact(Rect::from_min_size(Pos2::new(nx, fy - 9.0), Vec2::new(w, 18.0)), egui::Id::new(("ovm", key, "ckb", 1)), Sense::hover()).on_hover_text(format!("降级 {} 站：本次签到未能按常规路径完成，已使用备用方案", degraded as i64));
        nx += w + 6.0;
    }
    if normal_tokens > 0.0 && nx + 120.0 < r.max.x {
        let w = ch::badge(p, nx, fy, &format!("普通约 {} tok", fmt_compact(normal_tokens)), Tone::Violet.c600(), pt::a(Tone::Violet.c500(), 0.12));
        ui.interact(Rect::from_min_size(Pos2::new(nx, fy - 9.0), Vec2::new(w, 18.0)), egui::Id::new(("ovm", key, "ckb", 2)), Sense::hover()).on_hover_text(format!("普通签到预计消耗约 {} Token", fmt_compact(normal_tokens)));
    }
}

// ---------------------------------------------------------------- 模型热度（modelRank）

#[allow(clippy::too_many_arguments)]
fn model_rank(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let ledger = &d.ledger;
    let enabled = jbool(ledger, "enabled");
    let enabled_flag = jbool(&d.stats, "ledger_enabled");
    let by = jarr(ledger, "by_model");
    let mut rows_v: Vec<&Value> = by.iter().collect();
    rows_v.sort_by(|a, b| jf(b, "requests").partial_cmp(&jf(a, "requests")).unwrap_or(std::cmp::Ordering::Equal));
    let sub = if by.is_empty() {
        if enabled || enabled_flag { "暂无用量记录".to_string() } else { "启用用量账本后可看按模型统计".to_string() }
    } else {
        format!("{} 个模型 · 按请求数排序", fmt_int(by.len() as i64))
    };
    let body_top = head(app, ui, col, p, r, key, "模型热度", &sub, &["bar", "column", "donut", "line", "detail"], mode, out);
    let body = Rect::from_min_max(Pos2::new(r.min.x + 2.0, body_top + 2.0), Pos2::new(r.max.x - 2.0, r.max.y - (if r.height() > 120.0 { 20.0 } else { 2.0 })));
    if body.height() < 24.0 {
        return;
    }
    if rows_v.is_empty() {
        ch::empty_state(p, body, col, "暂无账本数据");
        return;
    }
    let lim = if mode == "detail" { 8 } else { 6 };
    let taken: Vec<&Value> = rows_v.into_iter().take(lim).collect();
    let rows: Vec<ch::Row> = taken
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let name = jstr(m, "model").to_string();
            let req = jf(m, "requests");
            let ms = jf(m, "avg_ms");
            let txt = format!("{} 次 · {:.0}ms", fmt_compact(req), ms);
            ch::Row::new(name, req, txt, ch::hue(i))
        })
        .collect();
    let total: f64 = taken.iter().map(|m| jf(m, "requests")).sum();
    mode_chart(p, col, mode, body, &rows, &fmt_compact(total), "请求");
    if link(ui, col, p, r, egui::Id::new(("ovm", key, "lnk")), "查看账本 →") {
        out.go_view = Some(View::Ecosystem);
    }
}

// ---------------------------------------------------------------- 失败诊断（failRank）

#[allow(clippy::too_many_arguments)]
fn fail_rank(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let arr: &[Value] = if !d.calls.is_empty() { &d.calls } else { jarr(&d.stats, "calls") };
    let mut map: Vec<(String, f64)> = Vec::new();
    let mut total_fail = 0.0f64;
    for c in arr.iter().filter(|c| !jbool(c, "ok")) {
        total_fail += 1.0;
        let kind = jstr(c, "err_kind");
        let status = jint(c, "status");
        let kind_disp = match kind {
            "auth" => "鉴权失败（密钥失效）",
            "rate" => "限速（429）",
            "net" => "网络超时 / 连接失败",
            "upstream" => "上游服务错误",
            "nobal" => "余额 / 额度不足",
            "model" => "模型不可用",
            "fake" => "假成功（返回内容异常）",
            "client" => "客户端请求问题",
            "refusal" => "内容安全拒答",
            "unavailable" => "服务暂不可用",
            "" => "",
            other => other,
        };
        let key_s = if !kind_disp.is_empty() {
            kind_disp.to_string()
        } else if status > 0 {
            format!("HTTP {status}")
        } else {
            "未知".to_string()
        };
        if let Some(e) = map.iter_mut().find(|e| e.0 == key_s) {
            e.1 += 1.0;
        } else {
            map.push((key_s, 1.0));
        }
    }
    map.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let sub = if total_fail > 0.0 { format!("最近 {} 次失败 · 按原因归类", fmt_int(total_fail as i64)) } else { "最近调用中暂无失败".to_string() };
    let body_top = head(app, ui, col, p, r, key, "失败诊断", &sub, &["bar", "column", "donut", "detail"], mode, out);
    let body = Rect::from_min_max(Pos2::new(r.min.x + 2.0, body_top + 2.0), Pos2::new(r.max.x - 2.0, r.max.y - (if r.height() > 120.0 { 20.0 } else { 2.0 })));
    if body.height() < 24.0 {
        return;
    }
    if map.is_empty() {
        ch::empty_state(p, body, col, "暂无失败记录");
        return;
    }
    let rows: Vec<ch::Row> = map.iter().take(6).enumerate().map(|(i, (k, v))| ch::Row::new(k.clone(), *v, format!("{} 次", fmt_int(*v as i64)), ch::hue(i))).collect();
    mode_chart(p, col, mode, body, &rows, &fmt_int(total_fail as i64), "失败");
    if link(ui, col, p, r, egui::Id::new(("ovm", key, "lnk")), "查看流水 →") {
        out.go_view = Some(View::Logs);
    }
}

// ---------------------------------------------------------------- 免费模型（freeQuota）

#[allow(clippy::too_many_arguments)]
fn free_quota(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let mut free: Vec<&Value> = d.models.iter().filter(|m| jbool(m, "free")).collect();
    free.sort_by(|a, b| jf(b, "accounts_alive").partial_cmp(&jf(a, "accounts_alive")).unwrap_or(std::cmp::Ordering::Equal));
    let total_alive: f64 = free.iter().map(|m| jf(m, "accounts_alive")).sum();
    let sub = format!("{} 个免费模型 · {} 个活号可用", fmt_int(free.len() as i64), fmt_int(total_alive as i64));
    let body_top = head(app, ui, col, p, r, key, "免费模型", &sub, &["bar", "column", "donut", "detail"], mode, out);
    let body = Rect::from_min_max(Pos2::new(r.min.x + 2.0, body_top + 2.0), Pos2::new(r.max.x - 2.0, r.max.y - (if r.height() > 120.0 { 20.0 } else { 2.0 })));
    if body.height() < 24.0 {
        return;
    }
    if free.is_empty() {
        ch::empty_state(p, body, col, if d.models.is_empty() { "正在采样模型列表…" } else { "暂无免费模型" });
        return;
    }
    let lim = if mode == "detail" { 9 } else { 6 };
    let taken: Vec<&Value> = free.iter().cloned().take(lim).collect();
    let rows: Vec<ch::Row> = taken
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let name = {
                let md = jstr(m, "model");
                if md.is_empty() { jstr(m, "key") } else { md }
            };
            let alive = jf(m, "accounts_alive");
            ch::Row::new(name.to_string(), alive, format!("{} 活号", fmt_int(alive as i64)), ch::hue(i))
        })
        .collect();
    mode_chart(p, col, mode, body, &rows, &fmt_int(total_alive as i64), "活号");
    if link(ui, col, p, r, egui::Id::new(("ovm", key, "lnk")), "查看模型 →") {
        out.go_view = Some(View::Models);
    }
}

// ---------------------------------------------------------------- 成本估算（cost）

#[allow(clippy::too_many_arguments)]
fn cost(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let ledger = &d.ledger;
    let enabled = jbool(ledger, "enabled");
    let ov = ledger.get("overview").cloned().unwrap_or(Value::Null);
    let cost_cny = jf(&ov, "cost_cny");
    let cost_usd = jf(&ov, "cost_usd");
    let requests = jf(&ov, "requests");
    let rate = jf(ledger, "usd_cny_rate");
    let mut models: Vec<&Value> = jarr(ledger, "by_model").iter().filter(|m| jf(m, "cost_cny") > 0.0).collect();
    models.sort_by(|a, b| jf(b, "cost_cny").partial_cmp(&jf(a, "cost_cny")).unwrap_or(std::cmp::Ordering::Equal));
    let sub = format!("¥{cost_cny:.2} ≈ ${cost_usd:.2} · {} 次 · 汇率 {rate:.2}", fmt_int(requests as i64));
    let body_top = head(app, ui, col, p, r, key, "成本估算", &sub, &["column", "bar", "donut", "line", "detail"], mode, out);
    let body = Rect::from_min_max(Pos2::new(r.min.x + 2.0, body_top + 2.0), Pos2::new(r.max.x - 2.0, r.max.y - (if r.height() > 120.0 { 20.0 } else { 2.0 })));
    if body.height() < 24.0 {
        return;
    }
    if models.is_empty() {
        ch::empty_state(p, body, col, if enabled { "暂无花费记录" } else { "账本未启用，仅为估算" });
        return;
    }
    let lim = if mode == "detail" { 8 } else { 6 };
    let taken: Vec<&Value> = models.into_iter().take(lim).collect();
    let rows: Vec<ch::Row> = taken
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let name = jstr(m, "model").to_string();
            let cny = jf(m, "cost_cny");
            ch::Row::new(name, cny, format!("¥{cny:.2}"), ch::hue(i))
        })
        .collect();
    mode_chart(p, col, mode, body, &rows, &format!("¥{cost_cny:.2}"), "合计");
    if link(ui, col, p, r, egui::Id::new(("ovm", key, "lnk")), "查看账本 →") {
        out.go_view = Some(View::Ecosystem);
    }
}

/// 分发到各模块。
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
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
    match tpl_id {
        "tiers" => tiers(app, ui, col, d, out, key, mode, body, p),
        "hot" => hot(app, ui, col, d, out, key, mode, body, p),
        "calls" => calls(app, ui, col, d, out, key, body, p),
        "checkinCal" => checkin(app, ui, col, d, out, key, mode, body, p),
        "modelRank" => model_rank(app, ui, col, d, out, key, mode, body, p),
        "failRank" => fail_rank(app, ui, col, d, out, key, mode, body, p),
        "freeQuota" => free_quota(app, ui, col, d, out, key, mode, body, p),
        "cost" => cost(app, ui, col, d, out, key, mode, body, p),
        _ => {}
    }
}
