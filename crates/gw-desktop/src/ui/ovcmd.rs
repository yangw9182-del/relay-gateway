//! §4.439：命令面板（Ctrl+K）——视图、操作、主题、站点 / 模型直达。

use super::ov::fit_text;
use super::*;
use crate::dash;

enum CmdAct {
    View(View),
    RefreshAll,
    Test,
    Speed,
    Reload,
    Checkin,
    Recheck,
    ThemeCycle,
    ThemeIdx(usize),
    TopMost,
    Web,
    GroupSearch(String),
    ModelSearch(String),
    GroupFilter(String),
}

struct Item {
    section: &'static str,
    label: String,
    hint: String,
    icon: Icon,
    act: CmdAct,
}

fn build(app: &NativeApp, q: &str) -> Vec<Item> {
    let ql = q.trim().to_ascii_lowercase();
    let hit = |hay: &str| ql.is_empty() || hay.to_ascii_lowercase().contains(&ql);
    let mut v: Vec<Item> = Vec::new();
    let view_kw: &[(View, &str)] = &[
        (View::Overview, "overview 总览 首页 home dashboard 模块 积木"),
        (View::Groups, "groups 站点 接入 分组 渠道 tier"),
        (View::Accounts, "accounts 账号 号池 托管 account"),
        (View::Subscriptions, "subs 反代 登录 oauth 订阅 续期 令牌"),
        (View::Clients, "clients 客户端 接入 配置 代码 curl python"),
        (View::Models, "models 模型 免费 free 别名"),
        (View::Logs, "logs 监控 流水 调用 日志 吞吐 history"),
        (View::CallHistory, "callhistory 调用历史 明细 请求 耗时"),
        (View::Checkin, "checkin 签到 日历 额度 tokens"),
        (View::Pool, "pool 代理 出口 地区 国家 ip 节点"),
        (View::Ecosystem, "ecosystem 生态 账本 ledger 花费 费用 价格 成本"),
        (View::Plugins, "plugins 插件 市场 扩展 market"),
        (View::Settings, "settings 设置 调试 主题 theme 密钥 keys 调试"),
    ];
    for (vv, kw) in view_kw {
        if hit(&format!("{} {} {}", vv.label(), vv.id(), kw)) {
            v.push(Item { section: "视图", label: vv.label().to_string(), hint: format!("跳转到 {}", vv.label()), icon: super::nav_icon(*vv), act: CmdAct::View(*vv) });
        }
    }
    let acts: [(&str, &str, Icon, CmdAct); 9] = [
        ("刷新全部数据", "refresh 同步 重新拉取", Icon::Refresh, CmdAct::RefreshAll),
        ("快速自检", "test selftest 健康 ping", Icon::Zap, CmdAct::Test),
        ("测速出口", "proxy refresh verify 代理 测速", Icon::Target, CmdAct::Speed),
        ("热重载配置", "reload 重载 配置", Icon::Refresh, CmdAct::Reload),
        ("一键签到", "checkin run 签到", Icon::CalendarCheck, CmdAct::Checkin),
        ("重置冷却状态", "recheck 冷却 重置", Icon::Pip, CmdAct::Recheck),
        ("切换主题", "theme 主题 换肤 配色", Icon::Palette, CmdAct::ThemeCycle),
        ("置顶窗口", "topmost pin always on top 置顶", Icon::Pip, CmdAct::TopMost),
        ("打开 Web 面板", "web browser 浏览器 面板", Icon::Globe, CmdAct::Web),
    ];
    for (label, kw, icon, act) in acts {
        if hit(&format!("{label} {kw}")) {
            v.push(Item { section: "操作", label: label.to_string(), hint: kw.split(' ').next().unwrap_or("").to_string(), icon, act });
        }
    }
    for (i, t) in theme::THEMES.iter().enumerate() {
        if hit(&format!("主题 {} {}", t.label, t.id)) {
            v.push(Item { section: "主题", label: format!("切换到「{}」", t.label), hint: t.id.to_string(), icon: Icon::Palette, act: CmdAct::ThemeIdx(i) });
        }
    }
    if ql.is_empty() {
        return v;
    }
    // 已缓存站点 / 模型直达
    let groups = app.cached("groups_full").or_else(|| app.cached("groups")).unwrap_or(Value::Null);
    let mut ng = 0;
    for g in jarr(&groups, "data") {
        let name = jstr(g, "name");
        let path = jstr(g, "path");
        let model = jstr(g, "model");
        if name.to_ascii_lowercase().contains(&ql) || path.to_ascii_lowercase().contains(&ql) || model.to_ascii_lowercase().contains(&ql) {
            v.push(Item { section: "站点", label: name.to_string(), hint: format!("{} 站 · {} 活号", fmt_int(jf(g, "accounts") as i64), fmt_int(jf(g, "alive") as i64)), icon: Icon::Server, act: CmdAct::GroupFilter(name.to_string()) });
            ng += 1;
            if ng >= 5 {
                break;
            }
        }
    }
    let models = app.cached("models_list").or_else(|| app.cached("models")).unwrap_or(Value::Null);
    let mut nm = 0;
    for m in jarr(&models, "data") {
        let name = jstr(m, "model");
        let key = jstr(m, "key");
        if name.to_ascii_lowercase().contains(&ql) || key.to_ascii_lowercase().contains(&ql) {
            v.push(Item { section: "模型", label: name.to_string(), hint: format!("{} 个活号{}", fmt_int(jf(m, "accounts_alive") as i64), if jbool(m, "free") { " · 免费" } else { "" }), icon: Icon::Cpu, act: CmdAct::ModelSearch(key.to_string()) });
            nm += 1;
            if nm >= 5 {
                break;
            }
        }
    }
    v.push(Item { section: "搜索", label: format!("在接入站点中搜索「{}」", q.trim()), hint: "回车打开接入站点并筛选".into(), icon: Icon::Search, act: CmdAct::GroupSearch(q.trim().to_string()) });
    v
}

pub(crate) fn cmd_overlay(app: &mut NativeApp, ctx: &egui::Context, col: &Colors) {
    let screen = ctx.content_rect();
    let width = 580.0f32.min(screen.width() - 40.0);
    let top = screen.min.y + 96.0;
    // 背景遮罩：点击空白处关闭
    let back = egui::Area::new(egui::Id::new("rg_cmd_back")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
        // v0.2.495：命令面板由键盘触发（高频操作），按动效规范不做入场动画，立即呈现。
        let open = 1.0f32;
        ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(8, 12, 20, (110.0 * open) as u8));
        if resp.clicked() {
            app.cmd_open = false;
            app.cmd_query.clear();
        }
    });
    let _ = back;
    let items = build(app, &app.cmd_query);
    let n = items.len();
    if app.cmd_sel >= n {
        app.cmd_sel = n.saturating_sub(1);
    }
    // 键盘
    let (up, down, enter, esc) = ctx.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
        )
    });
    let mut exec: Option<usize> = None;
    if esc {
        app.cmd_open = false;
        app.cmd_query.clear();
        return;
    }
    if down && n > 0 {
        app.cmd_sel = (app.cmd_sel + 1) % n;
    }
    if up && n > 0 {
        app.cmd_sel = (app.cmd_sel + n - 1) % n;
    }
    if enter && n > 0 {
        exec = Some(app.cmd_sel);
    }
    let x = screen.center().x - width / 2.0;
    let pos = Pos2::new(x, top);
    egui::Area::new(egui::Id::new("rg_cmd_palette"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let fade = 1.0f32;
            // 预估列表高度（最多展示 9 条；区块标题各占 22px）
            let mut list_h = 0.0f32;
            let mut last_s0 = "";
            let mut shown = 0usize;
            for it in &items {
                if it.section != last_s0 {
                    last_s0 = it.section;
                    list_h += 24.0;
                }
                list_h += 38.0;
                shown += 1;
                if shown >= 9 {
                    break;
                }
            }
            if items.is_empty() {
                list_h = 50.0;
            }
            let pad = 12.0f32;
            let input_h = 44.0f32;
            let footer_h = 32.0f32;
            let frame_h = pad + input_h + 8.0 + list_h + 6.0 + footer_h + pad;
            let frame_rect = Rect::from_min_size(pos, Vec2::new(width, frame_h));
            let p = ui.painter().clone();
            // v0.2.431：命令面板重做 —— 远/近双层投影，强调色混入描边与顶部高光，圆角 18。
            // v0.2.499：玻璃质感升级 —— 第三层强调色柔光 + 顶部棚光渐变 + 内环细白线 + 底部渐隐强调线 + 顶高光。
            let dark = col.dark;
            pt::glow(&p, frame_rect, 18, col.accent, (if dark { 0.16 } else { 0.10 }) * fade, 26);
            pt::shadow(&p, frame_rect, 18, [0, 20], 54, Color32::from_rgba_unmultiplied(2, 6, 23, (88.0 * fade) as u8));
            pt::shadow(&p, frame_rect, 18, [0, 3], 12, Color32::from_rgba_unmultiplied(15, 23, 42, ((if dark { 105.0 } else { 40.0 }) * fade) as u8));
            pt::shadow(&p, frame_rect, 18, [0, 10], 26, Color32::from_rgba_unmultiplied(2, 6, 23, ((if dark { 70.0 } else { 22.0 }) * fade) as u8));
            p.rect_filled(frame_rect, CornerRadius::same(18), col.surface);
            // 顶部玻璃棚光：左上强调柔光向下渐隐（不覆盖整个面板，保持内容可读）。
            let sheen = Rect::from_min_size(frame_rect.min, Vec2::new(frame_rect.width(), 78.0));
            pt::grad_rect_v(&p, sheen.shrink2(Vec2::new(3.0, 2.0)), pt::a(col.accent, if dark { 0.085 } else { 0.05 }), pt::a(col.accent, 0.0));
            // 左上角高光晕团（模拟玻璃折射亮斑）。
            let streak = Rect::from_min_max(Pos2::new(frame_rect.min.x + 10.0, frame_rect.min.y + 2.0), Pos2::new(frame_rect.min.x + frame_rect.width() * 0.52, frame_rect.min.y + 26.0));
            pt::grad_rect_h(&p, streak, Color32::from_white_alpha(if dark { 10 } else { 64 }), Color32::TRANSPARENT);
            p.rect(frame_rect, CornerRadius::same(18), Color32::TRANSPARENT, Stroke::new(1.0, pt::mix(col.border, col.accent, if dark { 0.34 } else { 0.22 })), StrokeKind::Inside);
            p.rect(frame_rect.shrink(1.5), CornerRadius::same(17), Color32::TRANSPARENT, Stroke::new(0.8, Color32::from_white_alpha(if dark { 14 } else { 58 })), StrokeKind::Inside);
            pt::top_hl(&p, frame_rect, 18, dark, 1.15);
            // 底部渐隐强调线（两端透明、中点提亮，呼应主按钮光泽）。
            pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(frame_rect.min.x + 6.0, frame_rect.max.y - 1.2), Vec2::new(frame_rect.width() * 0.5 - 6.0, 1.6)), pt::a(col.accent, 0.0), pt::a(col.accent, 0.62));
            pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(frame_rect.center().x, frame_rect.max.y - 1.2), Vec2::new(frame_rect.width() * 0.5 - 6.0, 1.6)), pt::a(col.accent, 0.62), pt::a(col.accent, 0.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(frame_rect.shrink2(Vec2::new(14.0, 12.0))));
            let cw = width - 28.0;
            // 输入框
            let (ir, _) = child.allocate_exact_size(Vec2::new(cw, input_h), Sense::hover());
            // v0.2.431：搜索框 12 圆角 + 强调色柔光 + 搜索图标徽章。
            // v0.2.477：输入框悬停态加强调色投影与更高对比描边，底部加强调色细线。
            let ir_hov = child.ctx().pointer_hover_pos().map(|pp| ir.contains(pp)).unwrap_or(false);
            if ir_hov {
                pt::shadow(child.painter(), ir, 12, [0, 3], 14, pt::a(col.accent, if col.dark { 0.30 } else { 0.18 }));
            }
            pt::shadow(child.painter(), ir, 12, [0, 2], 10, pt::a(col.accent, if col.dark { 0.24 } else { 0.14 }));
            pt::boxed(child.painter(), ir, 12, if col.dark { col.elevated } else { col.canvas }, Stroke::new(1.0, pt::a(col.accent, if ir_hov { 0.72 } else { 0.55 })));
            child.painter().hline(egui::Rangef::new(ir.min.x + 12.0, ir.max.x - 12.0), ir.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 18 } else { 70 })));
            if ir_hov {
                child.painter().hline(egui::Rangef::new(ir.min.x + 14.0, ir.max.x - 14.0), ir.max.y - 0.5, Stroke::new(1.0, pt::a(col.accent, 0.22)));
            }
            let sb = Rect::from_center_size(Pos2::new(ir.min.x + 24.0, ir.center().y), Vec2::splat(28.0));
            // v0.2.459：搜索图标徽章加微投影、顶部高光与同色细环。
            // v0.2.499：徽章玻璃化 —— 柔光 + 渐变底 + 渐隐顶高光 + 高光点。
            pt::glow(child.painter(), sb, 9, col.accent, if col.dark { 0.20 } else { 0.12 }, 8);
            pt::shadow(child.painter(), sb, 9, [0, 1], 3, pt::a(col.accent, if col.dark { 0.32 } else { 0.20 }));
            pt::boxed(child.painter(), sb, 9, pt::a(col.accent, if col.dark { 0.22 } else { 0.13 }), Stroke::new(1.0, pt::a(col.accent, if col.dark { 0.42 } else { 0.30 })));
            pt::grad_rect_v(child.painter(), sb.shrink2(Vec2::new(3.0, 1.5)), Color32::from_white_alpha(if col.dark { 16 } else { 60 }), Color32::TRANSPARENT);
            pt::top_hl(child.painter(), sb, 9, col.dark, 1.0);
            pt::icon(child.painter(), Rect::from_center_size(sb.center(), Vec2::splat(15.0)), Icon::Search, col.accent, 1.75);
            let te_rect = Rect::from_min_max(Pos2::new(ir.min.x + 46.0, ir.min.y + 4.0), Pos2::new(ir.max.x - 12.0, ir.max.y - 4.0));
            let te = child.put(
                te_rect,
                egui::TextEdit::singleline(&mut app.cmd_query)
                    .id(egui::Id::new("rg_cmd_input"))
                    .frame(egui::Frame::NONE)
                    .font(pt::ui_font(14.0))
                    .text_color(col.ink)
                    .hint_text(RichText::new("搜索视图 / 站点 / 模型 / 操作 / 主题…").size(14.0).color(col.muted))
                    .vertical_align(Align::Center),
            );
            if app.cmd_focus {
                te.request_focus();
                app.cmd_focus = false;
            }
            // v0.2.459：聚焦时叠加双层强调色光环 + 底部强调色细线，输入焦点更明确。
            // v0.2.499：聚焦光晕升级 —— 外扩柔光 + 双层轮廓环 + 两端渐隐的底部强调线 + 顶内高光。
            if te.has_focus() {
                let cp = child.painter();
                pt::glow(cp, ir, 12, col.accent, if col.dark { 0.34 } else { 0.22 }, 18);
                pt::glow(cp, ir, 12, col.accent, if col.dark { 0.20 } else { 0.13 }, 8);
                let r1 = ir.expand(1.5);
                cp.rect(r1, CornerRadius::same(13), Color32::TRANSPARENT, Stroke::new(2.0, pt::a(col.accent, if col.dark { 0.26 } else { 0.16 })), StrokeKind::Outside);
                let r2 = ir.expand(3.0);
                cp.rect(r2, CornerRadius::same(14), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.accent, if col.dark { 0.12 } else { 0.08 })), StrokeKind::Outside);
                let mid = ir.center().x;
                let yb = ir.max.y - 1.0;
                if mid - 14.0 > ir.min.x + 8.0 {
                    pt::grad_rect_h(cp, Rect::from_min_size(Pos2::new(ir.min.x + 12.0, yb), Vec2::new(mid - 14.0 - (ir.min.x + 12.0), 1.4)), pt::a(col.accent, 0.0), pt::a(col.accent, 0.58));
                    pt::grad_rect_h(cp, Rect::from_min_size(Pos2::new(mid + 2.0, yb), Vec2::new(ir.max.x - 12.0 - (mid + 2.0), 1.4)), pt::a(col.accent, 0.58), pt::a(col.accent, 0.0));
                    let core = Rect::from_min_size(Pos2::new(mid - 30.0, yb - 0.3), Vec2::new(60.0, 2.0));
                    pt::glow(cp, core, 1, col.accent, if col.dark { 0.50 } else { 0.34 }, 6);
                }
                pt::top_hl(cp, ir, 12, col.dark, 1.0);
            }
            let changed = te.changed();
            if changed {
                app.cmd_sel = 0;
            }
            // 注意：键盘输入后条目列表可能变化，这里用最新查询重建一次
            let items = build(app, &app.cmd_query);
            let n = items.len();
            if app.cmd_sel >= n {
                app.cmd_sel = n.saturating_sub(1);
            }
            child.add_space(8.0);
            let list_clip = child.clip_rect();
            let mut last_section = "";
            let mut y = ir.max.y + 8.0;
            let footer_y = frame_rect.max.y - 12.0 - footer_h;
            let max_y = footer_y - 4.0;
            let mut drawn_items = 0usize;
            // v0.2.501：分组标题右侧追加该组条数（如「×3」），扫视时知道每组规模；不交互、不新增 Id。
            let mut sec_counts: Vec<(&str, usize)> = Vec::new();
            for it in items.iter() {
                if let Some(e) = sec_counts.iter_mut().find(|(s, _)| *s == it.section) {
                    e.1 += 1;
                } else {
                    sec_counts.push((it.section, 1));
                }
            }
            for (i, it) in items.iter().enumerate() {
                if y + 38.0 > max_y {
                    break;
                }
                drawn_items += 1;
                if it.section != last_section {
                    last_section = it.section;
                    let gp = child.painter().with_clip_rect(list_clip);
                    let gd = col.dark;
                    // v0.2.499：分组标题精修 —— 发光徽标底 + 强调色左刻度 + 柔光小圆点前导 + 双色渐隐分隔线 + 右侧小装饰点。
                    let sl = Rect::from_min_size(Pos2::new(pos.x + 15.0, y + 5.0), Vec2::new(8.0, 14.0));
                    pt::glow(&gp, sl, 4, col.accent, if gd { 0.20 } else { 0.12 }, 6);
                    pt::shadow(&gp, sl, 4, [0, 1], 2, pt::a(col.accent, if gd { 0.26 } else { 0.16 }));
                    pt::boxed(&gp, sl, 4, pt::a(col.accent, if gd { 0.20 } else { 0.14 }), Stroke::new(1.0, pt::a(col.accent, if gd { 0.36 } else { 0.24 })));
                    pt::top_hl(&gp, sl, 4, gd, 0.9);
                    gp.rect_filled(Rect::from_min_size(Pos2::new(pos.x + 17.5, y + 7.0), Vec2::new(3.0, 10.0)), CornerRadius::same(2), pt::a(col.accent, 0.86));
                    let sf = pt::bold_font(10.8);
                    // 小菱形强调点（前导）
                    let dm = Pos2::new(pos.x + 30.0, y + 12.0);
                    gp.rect_filled(Rect::from_center_size(dm, Vec2::splat(4.2)), CornerRadius::same(1), pt::a(col.accent, 0.78));
                    gp.text(Pos2::new(pos.x + 37.0, y + 12.0), Align2::LEFT_CENTER, it.section, sf.clone(), pt::mix(col.muted, col.accent, 0.36));
                    let sx0 = pos.x + 37.0 + pt::tw(&gp, it.section, &sf) + 10.0;
                    let sx1 = (pos.x + width - 20.0).max(sx0 + 12.0);
                    let seg = ((sx1 - sx0) * 0.58).max(20.0).min(sx1 - sx0);
                    pt::grad_rect_h(&gp, Rect::from_min_size(Pos2::new(sx0, y + 11.5), Vec2::new(seg, 1.0)), pt::a(col.accent, if gd { 0.46 } else { 0.36 }), pt::a(col.border, 0.42));
                    if sx1 - (sx0 + seg) > 8.0 {
                        pt::grad_rect_h(&gp, Rect::from_min_size(Pos2::new(sx0 + seg, y + 11.5), Vec2::new(sx1 - (sx0 + seg), 1.0)), pt::a(col.border, 0.42), pt::a(col.border, 0.0));
                    }
                    // 分隔线中点带一颗淡发光小点
                    let md = Pos2::new(sx0 + seg, y + 12.0);
                    gp.circle_filled(md, 3.0, pt::a(col.accent, if gd { 0.14 } else { 0.10 }));
                    gp.circle_filled(md, 1.3, pt::a(col.accent, 0.66));
                    // 分组条数徽章（右对齐、极小号等宽，弱化不抢戏）
                    if let Some((_, sc)) = sec_counts.iter().find(|(s, _)| *s == it.section) {
                        let sc_txt = format!("×{}", sc);
                        let scf = pt::mono_font(9.4);
                        let scw = pt::tw(&gp, &sc_txt, &scf) + 12.0;
                        let scr = Rect::from_min_size(Pos2::new(pos.x + width - 26.0 - scw, y + 3.0), Vec2::new(scw, 16.0));
                        let sc_strength = if *sc > 1 { if gd { 0.16 } else { 0.11 } } else { 0.0 };
                        if sc_strength > 0.0 {
                            pt::boxed(&gp, scr, 5, pt::a(col.accent, sc_strength), Stroke::new(1.0, pt::a(col.accent, if gd { 0.30 } else { 0.22 })));
                        }
                        gp.text(scr.center(), Align2::CENTER_CENTER, &sc_txt, scf, if *sc > 1 { pt::mix(col.muted, col.accent, if gd { 0.46 } else { 0.52 }) } else { pt::a(col.muted, 0.78) });
                    }
                    y += 24.0;
                    if y + 38.0 > max_y {
                        break;
                    }
                }
                let r = Rect::from_min_size(Pos2::new(pos.x + 12.0, y), Vec2::new(width - 24.0, 36.0));
                let resp = child.interact(r, egui::Id::new(("rg_cmd_item", i)), Sense::click()).on_hover_text(format!(
                    "{}{} — {}\n点击或按 Enter 执行",
                    if i == app.cmd_sel { "[当前选中] " } else { "" },
                    it.label,
                    it.hint
                ));
                // v0.2.431：选中行强调色晕染 + 近距投影 + 顶部高光 + 光晕竖条；图标改为 28×28 圆角徽章。
                let sel = i == app.cmd_sel;
                let hov_row = resp.hovered() && !sel;
                if hov_row {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if sel || resp.hovered() {
                    let rp = child.painter();
                    let cd = col.dark;
                    if sel {
                        // v0.2.499：选中行强调色渐变胶囊 —— 柔光 + 强调影 + 从左到右渐隐的强调底 + 内环 / 外扩光环 +
                        // 左缘发光刻度柱 + 顶部渐隐高光 + 底部细强调线。
                        pt::glow(rp, r, 10, col.accent, if cd { 0.30 } else { 0.18 }, 14);
                        pt::shadow(rp, r, 10, [0, 2], 10, pt::a(col.accent, if cd { 0.32 } else { 0.20 }));
                        pt::shadow(rp, r, 10, [0, 1], 4, Color32::from_rgba_unmultiplied(15, 23, 42, if cd { 62 } else { 20 }));
                        pt::boxed(rp, r, 10, col.accent_soft(if cd { 44 } else { 30 }), Stroke::new(1.0, pt::a(col.accent, if cd { 0.50 } else { 0.40 })));
                        pt::grad_rect_h(rp, r.shrink2(Vec2::new(2.0, 2.0)), pt::a(col.accent, if cd { 0.24 } else { 0.14 }), pt::a(col.accent, if cd { 0.045 } else { 0.02 }));
                        pt::grad_rect_v(rp, r.shrink2(Vec2::new(6.0, 2.0)), Color32::from_white_alpha(if cd { 16 } else { 70 }), Color32::TRANSPARENT);
                        pt::top_hl(rp, r, 10, cd, 1.1);
                        // 左侧强调刻度柱（带柔光）
                        let rail = Rect::from_min_size(Pos2::new(r.min.x + 4.0, r.center().y - 11.0), Vec2::new(3.0, 22.0));
                        pt::glow(rp, rail, 2, col.accent, if cd { 0.55 } else { 0.36 }, 5);
                        rp.rect_filled(rail, CornerRadius::same(2), col.accent);
                        rp.rect_filled(Rect::from_min_size(Pos2::new(r.min.x + 4.5, r.center().y - 10.0), Vec2::new(1.0, 20.0)), CornerRadius::same(1), Color32::from_white_alpha(110));
                        rp.hline(egui::Rangef::new(r.min.x + 14.0, r.max.x - 10.0), r.max.y - 0.5, Stroke::new(1.0, pt::a(col.accent, 0.26)));
                    } else if hov_row {
                        // v0.2.477：未选中行悬停时补全轻量徽章语言——细描边、顶部白高光与左侧刻度。
                        pt::glow(rp, r, 10, col.accent, if cd { 0.12 } else { 0.08 }, 8);
                        pt::shadow(rp, r, 10, [0, 1], 4, Color32::from_rgba_unmultiplied(15, 23, 42, if cd { 44 } else { 14 }));
                        pt::boxed(rp, r, 10, pt::mix(col.hover(), col.accent, if cd { 0.075 } else { 0.045 }), Stroke::new(1.0, pt::a(col.accent, if cd { 0.28 } else { 0.20 })));
                        pt::grad_rect_h(rp, r.shrink2(Vec2::new(2.0, 2.0)), pt::a(col.accent, if cd { 0.075 } else { 0.045 }), pt::a(col.accent, 0.0));
                        pt::top_hl(rp, r, 10, cd, 0.85);
                        let tick = Rect::from_min_size(Pos2::new(r.min.x + 4.0, r.center().y - 8.0), Vec2::new(2.5, 16.0));
                        pt::glow(rp, tick, 1, col.accent, if cd { 0.40 } else { 0.24 }, 4);
                        rp.rect_filled(tick, CornerRadius::same(1), pt::a(col.accent, 0.70));
                    }
                }
                let fg = if sel { col.accent } else { col.ink };
                let ib = Rect::from_center_size(Pos2::new(r.min.x + 28.0, r.center().y), Vec2::splat(28.0));
                // v0.2.459：条目图标徽章加投影、顶部高光与选中态光环/细环。
                // v0.2.499：选中徽章升级渐变玻璃 —— 柔光 + 外扩细环 + 极内环 + 顶部高光点；悬停徽章补轻投影与顶高光。
                {
                    let hp = child.painter();
                    let cd = col.dark;
                    if sel {
                        pt::glow(hp, ib, 9, col.accent, if cd { 0.26 } else { 0.16 }, 10);
                        hp.rect(ib.expand(2.0), CornerRadius::same(11), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.accent, if cd { 0.28 } else { 0.18 })), StrokeKind::Outside);
                    }
                    pt::shadow(hp, ib, 9, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if sel { if cd { 56 } else { 20 } } else if hov_row { if cd { 48 } else { 16 } } else { if cd { 36 } else { 10 } }));
                    pt::boxed(
                        hp,
                        ib,
                        9,
                        if sel { pt::a(col.accent, if cd { 0.24 } else { 0.14 }) } else if hov_row { pt::a(col.accent, if cd { 0.11 } else { 0.065 }) } else { pt::a(col.muted, if cd { 0.16 } else { 0.09 }) },
                        Stroke::new(1.0, if sel { pt::a(col.accent, if cd { 0.54 } else { 0.40 }) } else if hov_row { pt::a(col.accent, if cd { 0.34 } else { 0.24 }) } else { pt::a(col.border, 0.55) }),
                    );
                    if sel {
                        pt::grad_rect_v(hp, ib.shrink2(Vec2::new(3.0, 2.0)), Color32::from_white_alpha(if cd { 22 } else { 86 }), Color32::TRANSPARENT);
                    } else if hov_row {
                        pt::grad_rect_v(hp, ib.shrink2(Vec2::new(3.0, 2.0)), Color32::from_white_alpha(if cd { 12 } else { 46 }), Color32::TRANSPARENT);
                    }
                    pt::top_hl(hp, ib, 9, cd, if sel { 1.15 } else if hov_row { 0.9 } else { 0.65 });
                    pt::icon(hp, Rect::from_center_size(ib.center(), Vec2::splat(15.0)), it.icon, if sel { col.accent } else if hov_row { pt::mix(col.muted, col.accent, 0.40) } else { col.muted }, 1.65);
                }
                let lf = pt::bold_font(12.8);
                let show = fit_text(child.painter(), &it.label, r.width() - 208.0, &lf);
                pt::tl(child.painter(), &show, r.min.x + 50.0, r.center().y, 12.8, sel, fg);
                pt::tr(child.painter(), &it.hint, r.max.x - 12.0, r.center().y, 10.5, false, if sel { pt::mix(col.muted, col.accent, 0.30) } else if hov_row { pt::mix(col.muted, col.ink, 0.42) } else { col.muted });
                if resp.hovered() && !sel {
                    app.cmd_sel = i;
                }
                if resp.clicked() {
                    exec = Some(i);
                }
                y += 38.0;
            }
            // v0.2.501：列表右侧迷你滚动指示条（仅当结果超出可视范围时显示）—— 轨道 + 按选中比例定位的强调滑块。
            if drawn_items > 0 && drawn_items < n {
                let tp = child.painter();
                let cd = col.dark;
                let track = Rect::from_min_max(Pos2::new(pos.x + width - 9.0, ir.max.y + 12.0), Pos2::new(pos.x + width - 5.5, (y - 2.0).min(max_y - 2.0)));
                if track.height() > 12.0 {
                    tp.rect_filled(track, CornerRadius::same(2), pt::a(col.ink, if cd { 0.10 } else { 0.065 }));
                    tp.hline(egui::Rangef::new(track.min.x + 1.0, track.max.x - 1.0), track.min.y + 0.5, Stroke::new(1.0, pt::a(col.ink, if cd { 0.26 } else { 0.10 })));
                    let frac = (drawn_items as f32 / n as f32).clamp(0.08, 1.0);
                    let th = (track.height() * frac).max(14.0);
                    let span = (track.height() - th).max(0.0);
                    let prog = if n > 1 { (app.cmd_sel as f32 / (n - 1) as f32).clamp(0.0, 1.0) } else { 0.0 };
                    let tr = Rect::from_min_size(Pos2::new(track.min.x, track.min.y + span * prog), Vec2::new(track.width(), th));
                    pt::glow(tp, tr, 2, col.accent, if cd { 0.34 } else { 0.22 }, 4);
                    tp.rect_filled(tr, CornerRadius::same(2), pt::a(col.accent, if cd { 0.72 } else { 0.62 }));
                    tp.rect_filled(Rect::from_min_size(Pos2::new(tr.min.x + 0.9, tr.min.y + 1.5), Vec2::new(0.9, (th - 3.0).max(1.0))), CornerRadius::same(1), Color32::from_white_alpha(if cd { 70 } else { 130 }));
                }
            }
            if items.is_empty() {
                // v0.2.459：空态改为光晕圆盘 + 放大镜图标 + 主副文案。
                let ec = Pos2::new(pos.x + width / 2.0, y + 22.0);
                let ep = child.painter();
                ep.circle_filled(ec + Vec2::new(0.0, 2.0), 26.0, pt::a(col.accent, if col.dark { 0.05 } else { 0.035 }));
                ep.circle_filled(ec + Vec2::new(0.0, 1.0), 21.0, pt::a(col.accent, if col.dark { 0.08 } else { 0.055 }));
                ep.circle_filled(ec, 18.0, pt::a(col.accent, if col.dark { 0.14 } else { 0.09 }));
                pt::grad_rect_v(ep, Rect::from_center_size(ec + Vec2::new(0.0, -5.0), Vec2::new(20.0, 12.0)), Color32::from_white_alpha(if col.dark { 12 } else { 70 }), Color32::TRANSPARENT);
                ep.circle_stroke(ec, 18.0, Stroke::new(1.0, pt::a(col.accent, if col.dark { 0.40 } else { 0.30 })));
                ep.circle_stroke(ec, 20.5, Stroke::new(0.8, pt::a(col.accent, if col.dark { 0.14 } else { 0.10 })));
                pt::icon(ep, Rect::from_center_size(ec, Vec2::splat(17.0)), Icon::Search, col.accent, 1.7);
                ep.text(Pos2::new(ec.x, ec.y + 36.0), Align2::CENTER_CENTER, "没有匹配的视图 / 站点 / 模型 / 操作", pt::ui_font(12.0), col.muted);
                ep.text(Pos2::new(ec.x, ec.y + 53.0), Align2::CENTER_CENTER, "试试更短的关键词，或直接输入视图名", pt::ui_font(10.8), pt::a(col.muted, 0.80));
            }
            // —— 底部状态栏：Kbd 按键提示 + 结果计数 ——
            let fpy = footer_y + footer_h * 0.5;
            let p = child.painter().with_clip_rect(frame_rect);
            // v0.2.499：底部提示条玻璃化 —— 顶部内阴影 + 底部内收暗带 + 两端渐隐分隔线 + 左侧发光强调短段。
            let fp_dark = col.dark;
            let fbar = Rect::from_min_max(Pos2::new(pos.x + 1.0, footer_y), Pos2::new(pos.x + width - 1.0, frame_rect.max.y - 1.0));
            pt::grad_rect_v(&p, fbar, Color32::from_white_alpha(if fp_dark { 5 } else { 34 }), pt::a(col.ink, if fp_dark { 0.16 } else { 0.028 }));
            p.hline(egui::Rangef::new(pos.x + 14.0, pos.x + width - 14.0), footer_y, Stroke::new(1.0, pt::a(col.border, 0.52)));
            let mid_x = pos.x + width * 0.5;
            pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(pos.x + 14.0, footer_y + 1.3), Vec2::new((width * 0.5 - 14.0).max(0.0), 1.0)), pt::a(col.accent, if fp_dark { 0.28 } else { 0.20 }), Color32::TRANSPARENT);
            pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(mid_x, footer_y + 1.3), Vec2::new((width * 0.5 - 14.0).max(0.0), 1.0)), Color32::TRANSPARENT, Color32::from_white_alpha(if fp_dark { 10 } else { 48 }));
            let dash = Rect::from_min_size(Pos2::new(pos.x + 16.0, footer_y - 0.8), Vec2::new(22.0, 1.6));
            pt::glow(&p, dash, 1, col.accent, if fp_dark { 0.45 } else { 0.30 }, 4);
            p.rect_filled(dash, CornerRadius::same(1), pt::a(col.accent, 0.76));
            let mut kx = pos.x + 16.0;
            for (k, lab) in [("↑↓", "选择"), ("Enter", "执行"), ("Esc", "关闭")] {
                let kf = FontId::monospace(9.8);
                let kw = pt::tw(&p, k, &kf) + 10.0;
                let kr = Rect::from_min_size(Pos2::new(kx, fpy - 8.5), Vec2::new(kw, 17.0));
                // Keycap 立体感：加深底边投影 + 双层渐变键面 + 内环 + 顶高光 + 底沿暗线。
                pt::shadow(&p, kr, 6, [0, 2], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if fp_dark { 62 } else { 22 }));
                pt::shadow(&p, kr, 6, [0, 1], 2, Color32::from_rgba_unmultiplied(15, 23, 42, if fp_dark { 44 } else { 14 }));
                let ktop = if fp_dark { pt::mix(col.elevated, Color32::WHITE, 0.06) } else { pt::mix(Color32::WHITE, col.surface, 0.18) };
                let kbot = pt::mix(col.surface, col.ink, if fp_dark { 0.11 } else { 0.065 });
                pt::boxed(&p, kr, 6, kbot, Stroke::new(1.0, pt::a(col.border, 0.95)));
                pt::grad_rect_v(&p, kr.shrink2(Vec2::new(1.5, 1.0)), ktop, pt::mix(ktop, kbot, 0.55));
                p.rect(kr.shrink(0.5), CornerRadius::same(5), Color32::TRANSPARENT, Stroke::new(0.8, Color32::from_white_alpha(if fp_dark { 10 } else { 70 })), StrokeKind::Inside);
                pt::top_hl(&p, kr, 6, fp_dark, 0.9);
                p.hline(egui::Rangef::new(kr.min.x + 3.5, kr.max.x - 3.5), kr.max.y - 1.0, Stroke::new(1.0, pt::a(col.ink, if fp_dark { 0.28 } else { 0.10 })));
                pt::tmono_l(&p, k, kr.min.x + 5.0, fpy - 0.4, 9.8, pt::mix(col.muted, col.ink, 0.25));
                pt::tl(&p, lab, kr.max.x + 5.0, fpy, 10.5, false, pt::mix(col.muted, col.ink, 0.08));
                kx = kr.max.x + 5.0 + pt::tw(&p, lab, &pt::ui_font(10.5)) + 14.0;
            }
            let cnt = format!("{} 项结果", fmt_int(n as i64));
            let cf = pt::bold_font(10.5);
            let cw2 = pt::tw(&p, &cnt, &cf) + 24.0;
            let cr2 = Rect::from_min_size(Pos2::new(pos.x + width - 16.0 - cw2, fpy - 8.5), Vec2::new(cw2, 17.0));
            // v0.2.499：结果计数徽章玻璃化 —— 柔光 + 强调影 + 渐变底 + 内描边 + 顶高光 + 三层强调信标。
            pt::glow(&p, cr2, 9, col.accent, if fp_dark { 0.24 } else { 0.16 }, 9);
            pt::shadow(&p, cr2, 9, [0, 1], 3, pt::a(col.accent, if fp_dark { 0.30 } else { 0.20 }));
            pt::boxed(&p, cr2, 9, pt::mix(col.surface, col.accent, if fp_dark { 0.16 } else { 0.10 }), Stroke::new(1.0, pt::a(col.accent, if fp_dark { 0.44 } else { 0.34 })));
            pt::grad_rect_h(&p, cr2.shrink2(Vec2::new(3.0, 2.0)), pt::a(col.accent, if fp_dark { 0.16 } else { 0.09 }), pt::a(col.accent, 0.0));
            pt::grad_rect_v(&p, cr2.shrink2(Vec2::new(5.0, 2.0)), Color32::from_white_alpha(if fp_dark { 14 } else { 66 }), Color32::TRANSPARENT);
            pt::top_hl(&p, cr2, 9, fp_dark, 1.0);
            let dot_c = Pos2::new(cr2.min.x + 10.5, fpy);
            p.circle_filled(dot_c, 4.6, pt::a(col.accent, if fp_dark { 0.22 } else { 0.16 }));
            p.circle_stroke(dot_c, 3.1, Stroke::new(1.0, pt::a(col.accent, 0.46)));
            p.circle_filled(dot_c, 1.9, col.accent);
            p.circle_filled(Pos2::new(dot_c.x - 0.5, dot_c.y - 0.5), 0.55, Color32::from_white_alpha(160));
            p.text(Pos2::new(cr2.center().x + 6.0, fpy), Align2::CENTER_CENTER, cnt, cf, col.accent);
            let _ = (cw, mid_x);
        });
    // 重建以取最新列表执行（cmd_query 可能在本帧变化）
    if let Some(i) = exec {
        let items = build(app, &app.cmd_query);
        if let Some(it) = items.get(i) {
            let act = match &it.act {
                CmdAct::View(v) => CmdAct::View(*v),
                CmdAct::ThemeIdx(k) => CmdAct::ThemeIdx(*k),
                CmdAct::GroupSearch(s) => CmdAct::GroupSearch(s.clone()),
                CmdAct::ModelSearch(s) => CmdAct::ModelSearch(s.clone()),
                CmdAct::GroupFilter(s) => CmdAct::GroupFilter(s.clone()),
                CmdAct::RefreshAll => CmdAct::RefreshAll,
                CmdAct::Test => CmdAct::Test,
                CmdAct::Speed => CmdAct::Speed,
                CmdAct::Reload => CmdAct::Reload,
                CmdAct::Checkin => CmdAct::Checkin,
                CmdAct::Recheck => CmdAct::Recheck,
                CmdAct::ThemeCycle => CmdAct::ThemeCycle,
                CmdAct::TopMost => CmdAct::TopMost,
                CmdAct::Web => CmdAct::Web,
            };
            run(app, ctx, act);
        }
        app.cmd_open = false;
        app.cmd_query.clear();
        ctx.request_repaint();
    }
}

fn run(app: &mut NativeApp, ctx: &egui::Context, act: CmdAct) {
    match act {
        CmdAct::View(v) => {
            if v == View::Overview {
                app.ov_epoch = app.ov_epoch.wrapping_add(1);
            }
            app.set_view(v);
        }
        CmdAct::RefreshAll => {
            app.force_all();
            app.toast = Some(("已刷新全部数据".into(), Instant::now()));
        }
        CmdAct::Test => app.api.post("/api/test", Some(json!({"model": "glm-flash", "prompt": "ping"})), Some("自检完成".into()), vec!["stats", "series", "view"]),
        CmdAct::Speed => app.api.post("/api/proxy/refresh", Some(json!({"verify": true, "limit": 0})), Some("已触发出口测速".into()), vec!["stats", "series", "view"]),
        CmdAct::Reload => app.api.post("/api/reload", None, Some("配置已重载".into()), vec!["stats", "series", "view"]),
        CmdAct::Checkin => app.api.post("/api/checkin/run", Some(json!({"dry": false, "force": false, "only_names": [], "concurrency": 8})), Some("已开始签到".into()), vec!["stats", "series", "view"]),
        CmdAct::Recheck => app.api.post("/api/recheck", None, Some("已重置冷却".into()), vec!["stats", "series", "view"]),
        CmdAct::ThemeCycle => app.cycle_theme(),
        CmdAct::ThemeIdx(i) => {
            if i < theme::THEMES.len() {
                app.theme_idx = i;
                theme::apply(ctx, i);
                app.grads = Grads::build(ctx, &app.col());
                app.save_prefs();
                ctx.request_repaint();
                app.toast = Some((format!("已切换到「{}」主题", theme::THEMES[i].label), Instant::now()));
            }
        }
        CmdAct::TopMost => {
            app.always_on_top = !app.always_on_top;
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if app.always_on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal }));
            app.toast = Some((if app.always_on_top { "窗口已置顶".into() } else { "已取消置顶".into() }, Instant::now()));
        }
        CmdAct::Web => {
            let _ = crate::open_external(&app.base_url);
        }
        CmdAct::GroupSearch(q) | CmdAct::GroupFilter(q) => {
            app.q_groups = q.clone();
            app.groups_offset = 0;
            app.set_view(View::Groups);
            app.toast = Some((format!("已按「{q}」筛选接入站点"), Instant::now()));
        }
        CmdAct::ModelSearch(q) => {
            app.q_models = q.clone();
            app.set_view(View::Models);
            app.toast = Some((format!("已按「{q}」筛选可用模型"), Instant::now()));
        }
    }
}

#[allow(dead_code)]
fn _keep(_: dash::Motion) {}
