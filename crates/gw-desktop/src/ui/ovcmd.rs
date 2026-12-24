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
        let open = ctx.animate_bool_with_time(egui::Id::new("rg_cmd_fade"), true, 0.2);
        if open < 1.0 {
            ctx.request_repaint();
        }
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
    let fade0 = ctx.animate_bool_with_time(egui::Id::new("rg_cmd_pop"), true, 0.2);
    if fade0 < 1.0 {
        ctx.request_repaint();
    }
    let pos = Pos2::new(x, top + (1.0 - fade0) * 10.0);
    egui::Area::new(egui::Id::new("rg_cmd_palette"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let fade = ctx.animate_bool_with_time(egui::Id::new("rg_cmd_pop"), true, 0.2);
            if fade < 1.0 {
                ctx.request_repaint();
            }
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
            pt::shadow(&p, frame_rect, 18, [0, 18], 48, Color32::from_rgba_unmultiplied(2, 6, 23, (70.0 * fade) as u8));
            pt::shadow(&p, frame_rect, 18, [0, 3], 10, Color32::from_rgba_unmultiplied(15, 23, 42, ((if col.dark { 90.0 } else { 34.0 }) * fade) as u8));
            p.rect_filled(frame_rect, CornerRadius::same(18), col.surface);
            p.rect(frame_rect, CornerRadius::same(18), Color32::TRANSPARENT, Stroke::new(1.0, pt::mix(col.border, col.accent, if col.dark { 0.24 } else { 0.16 })), StrokeKind::Inside);
            p.hline(egui::Rangef::new(frame_rect.min.x + 18.0, frame_rect.max.x - 18.0), frame_rect.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 22 } else { 90 })));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(frame_rect.shrink2(Vec2::new(14.0, 12.0))));
            let cw = width - 28.0;
            // 输入框
            let (ir, _) = child.allocate_exact_size(Vec2::new(cw, input_h), Sense::hover());
            // v0.2.431：搜索框 12 圆角 + 强调色柔光 + 搜索图标徽章。
            pt::shadow(child.painter(), ir, 12, [0, 2], 10, pt::a(col.accent, if col.dark { 0.24 } else { 0.14 }));
            pt::boxed(child.painter(), ir, 12, if col.dark { col.elevated } else { col.canvas }, Stroke::new(1.0, pt::a(col.accent, 0.55)));
            child.painter().hline(egui::Rangef::new(ir.min.x + 12.0, ir.max.x - 12.0), ir.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 18 } else { 70 })));
            let sb = Rect::from_center_size(Pos2::new(ir.min.x + 24.0, ir.center().y), Vec2::splat(28.0));
            child.painter().rect_filled(sb, CornerRadius::same(8), pt::a(col.accent, if col.dark { 0.22 } else { 0.13 }));
            pt::icon(child.painter(), Rect::from_center_size(sb.center(), Vec2::splat(15.0)), Icon::Search, col.accent, 1.7);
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
            for (i, it) in items.iter().enumerate() {
                if y + 38.0 > max_y {
                    break;
                }
                if it.section != last_section {
                    last_section = it.section;
                    let gp = child.painter().with_clip_rect(list_clip);
                    gp.rect_filled(Rect::from_min_size(Pos2::new(pos.x + 15.0, y + 5.0), Vec2::new(8.0, 14.0)), CornerRadius::same(3), pt::a(col.accent, 0.18));
                    gp.rect_filled(Rect::from_min_size(Pos2::new(pos.x + 17.5, y + 7.0), Vec2::new(3.0, 10.0)), CornerRadius::same(2), pt::a(col.accent, 0.80));
                    gp.text(Pos2::new(pos.x + 29.0, y + 12.0), Align2::LEFT_CENTER, it.section, pt::bold_font(10.8), col.muted);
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
                if sel || resp.hovered() {
                    if sel {
                        child.painter().hline(egui::Rangef::new(r.min.x + 10.0, r.max.x - 10.0), r.max.y - 0.5, Stroke::new(1.0, pt::a(col.accent, 0.18)));
                    }
                    let bg = if sel { col.accent_soft(if col.dark { 56 } else { 36 }) } else { col.soft(60) };
                    if sel {
                        pt::shadow(child.painter(), r, 10, [0, 1], 6, pt::a(col.accent, if col.dark { 0.26 } else { 0.18 }));
                    }
                    child.painter().rect_filled(r, CornerRadius::same(10), bg);
                    if sel {
                        child.painter().rect(r, CornerRadius::same(10), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.accent, 0.38)), StrokeKind::Inside);
                        child.painter().hline(egui::Rangef::new(r.min.x + 12.0, r.max.x - 12.0), r.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 20 } else { 70 })));
                        child.painter().rect_filled(Rect::from_min_size(Pos2::new(r.min.x + 2.0, r.center().y - 10.0), Vec2::new(9.0, 20.0)), CornerRadius::same(4), pt::a(col.accent, if col.dark { 0.26 } else { 0.18 }));
                        child.painter().rect_filled(Rect::from_min_size(Pos2::new(r.min.x + 5.0, r.center().y - 8.0), Vec2::new(3.0, 16.0)), CornerRadius::same(2), col.accent);
                    }
                }
                let fg = if sel { col.accent } else { col.ink };
                let ib = Rect::from_center_size(Pos2::new(r.min.x + 28.0, r.center().y), Vec2::splat(28.0));
                child.painter().rect_filled(ib, CornerRadius::same(8), if sel { pt::a(col.accent, if col.dark { 0.24 } else { 0.14 }) } else { pt::a(col.muted, if col.dark { 0.16 } else { 0.09 }) });
                pt::icon(child.painter(), Rect::from_center_size(ib.center(), Vec2::splat(15.0)), it.icon, if sel { col.accent } else { col.muted }, 1.6);
                let lf = pt::bold_font(12.8);
                let show = fit_text(child.painter(), &it.label, r.width() - 208.0, &lf);
                pt::tl(child.painter(), &show, r.min.x + 50.0, r.center().y, 12.8, sel, fg);
                pt::tr(child.painter(), &it.hint, r.max.x - 12.0, r.center().y, 10.5, false, col.muted);
                if resp.hovered() && !sel {
                    app.cmd_sel = i;
                }
                if resp.clicked() {
                    exec = Some(i);
                }
                y += 38.0;
            }
            if items.is_empty() {
                child.painter().text(Pos2::new(pos.x + width / 2.0, y + 18.0), Align2::CENTER_CENTER, "没有匹配的视图 / 站点 / 模型 / 操作", pt::ui_font(12.0), col.muted);
            }
            // —— 底部状态栏：Kbd 按键提示 + 结果计数 ——
            let fpy = footer_y + footer_h * 0.5;
            let p = child.painter().with_clip_rect(frame_rect);
            p.hline((pos.x + 14.0)..=(pos.x + width - 14.0), footer_y, Stroke::new(1.0, pt::a(col.border, 0.75)));
            let mut kx = pos.x + 16.0;
            for (k, lab) in [("↑↓", "选择"), ("Enter", "执行"), ("Esc", "关闭")] {
                let kf = FontId::monospace(9.8);
                let kw = pt::tw(&p, k, &kf) + 10.0;
                let kr = Rect::from_min_size(Pos2::new(kx, fpy - 8.5), Vec2::new(kw, 17.0));
                pt::shadow(&p, kr, 6, [0, 1], 2, Color32::from_rgba_unmultiplied(15, 23, 42, if col.dark { 44 } else { 14 }));
                pt::boxed(&p, kr, 6, pt::mix(col.surface, col.ink, if col.dark { 0.08 } else { 0.045 }), Stroke::new(1.0, pt::a(col.border, 0.95)));
                pt::tmono_l(&p, k, kr.min.x + 5.0, fpy, 9.8, col.muted);
                pt::tl(&p, lab, kr.max.x + 5.0, fpy, 10.5, false, col.muted);
                kx = kr.max.x + 5.0 + pt::tw(&p, lab, &pt::ui_font(10.5)) + 14.0;
            }
            let cnt = format!("{} 项结果", fmt_int(n as i64));
            let cf = pt::ui_font(10.5);
            let cw2 = pt::tw(&p, &cnt, &cf) + 14.0;
            let cr2 = Rect::from_min_size(Pos2::new(pos.x + width - 16.0 - cw2, fpy - 8.5), Vec2::new(cw2, 17.0));
            pt::shadow(&p, cr2, 9, [0, 1], 3, pt::a(col.accent, if col.dark { 0.30 } else { 0.20 }));
            pt::boxed(&p, cr2, 9, pt::mix(col.surface, col.accent, if col.dark { 0.16 } else { 0.10 }), Stroke::new(1.0, pt::a(col.accent, 0.38)));
            p.text(Pos2::new(cr2.center().x, fpy), Align2::CENTER_CENTER, cnt, cf, col.accent);
            let _ = cw;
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
