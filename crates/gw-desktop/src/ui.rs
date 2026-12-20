//! §4.435：自绘 UI —— NativeApp（egui/eframe App 实现）与全部 13 个视图。
//!
//! 资源策略：
//! - egui 只在有输入/后台响应/定时轮询时重绘，空闲不刷帧；
//! - 只有窗口真正在绘制（最近 2 秒内 ui 被调用过）时才定时轮询，最小化/隐藏到托盘后零请求；
//! - 重接口（模型列表 / 插件市场）长 TTL，避免反复拉大 JSON；列表全部服务端分页/搜索。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};
use serde_json::{json, Value};

use crate::api::{decode_icon, Api, Event};
use crate::theme::{self, Colors};
use crate::WINDOW_VISIBLE;

const POLL_SECS: u64 = 5;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Overview,
    Groups,
    Accounts,
    Subscriptions,
    Clients,
    Models,
    Logs,
    CallHistory,
    Checkin,
    Pool,
    Ecosystem,
    Plugins,
    Settings,
}

const SIDEBAR: [(&str, &[View]); 3] = [
    (
        "控制中心",
        &[
            View::Overview,
            View::Groups,
            View::Accounts,
            View::Subscriptions,
            View::Clients,
            View::Models,
            View::Logs,
            View::CallHistory,
        ],
    ),
    (
        "资源与签到",
        &[View::Checkin, View::Pool, View::Ecosystem, View::Plugins],
    ),
    ("系统", &[View::Settings]),
];

impl View {
    fn label(self) -> &'static str {
        match self {
            View::Overview => "运行概览",
            View::Groups => "接入站点",
            View::Accounts => "账号运维",
            View::Subscriptions => "登录反代",
            View::Clients => "接入客户端",
            View::Models => "可用模型",
            View::Logs => "监控与流水",
            View::CallHistory => "调用历史",
            View::Checkin => "签到中心",
            View::Pool => "代理出口池",
            View::Ecosystem => "生态与账本",
            View::Plugins => "插件市场",
            View::Settings => "设置与调试",
        }
    }
    fn id(self) -> &'static str {
        match self {
            View::Overview => "overview",
            View::Groups => "groups",
            View::Accounts => "accounts",
            View::Subscriptions => "subscriptions",
            View::Clients => "clients",
            View::Models => "models",
            View::Logs => "logs",
            View::CallHistory => "callhistory",
            View::Checkin => "checkin",
            View::Pool => "pool",
            View::Ecosystem => "ecosystem",
            View::Plugins => "plugins",
            View::Settings => "settings",
        }
    }
    fn from_id(s: &str) -> View {
        SIDEBAR
            .iter()
            .flat_map(|(_, vs)| vs.iter())
            .copied()
            .find(|v| v.id() == s)
            .unwrap_or(View::Overview)
    }
}

/// 窗口几何（逻辑点）。
#[derive(Clone, Copy)]
pub struct Geom {
    pub w: f32,
    pub h: f32,
    pub x: f32,
    pub y: f32,
    pub max: bool,
    pub has_pos: bool,
}

/// 窗口启动前读取 window.json。
pub fn load_geom() -> Option<Geom> {
    let raw = std::fs::read_to_string(crate::geom_path()).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    let w = v.get("w").and_then(|x| x.as_f64()).unwrap_or(1340.0).max(960.0) as f32;
    let h = v.get("h").and_then(|x| x.as_f64()).unwrap_or(860.0).max(620.0) as f32;
    let x = v.get("x").and_then(|x| x.as_f64());
    let y = v.get("y").and_then(|x| x.as_f64());
    let max = v.get("max").and_then(|x| x.as_bool()).unwrap_or(false);
    match (x, y) {
        (Some(x), Some(y))
            if x > -10000.0 && y > -10000.0 && x < 30000.0 && y < 30000.0 =>
        {
            Some(Geom {
                w,
                h,
                x: x as f32,
                y: y as f32,
                max,
                has_pos: true,
            })
        }
        _ => Some(Geom {
            w,
            h,
            x: 0.0,
            y: 0.0,
            max,
            has_pos: false,
        }),
    }
}

/// 运行期上下文（由 main.rs 在内核就绪后传入）。
pub struct Boot {
    pub base_url: String,
    pub listen: String,
    pub entry_key: String,
    pub config_path: PathBuf,
    pub start_hidden: bool,
    pub prefs: Prefs,
    pub restart: Arc<Mutex<bool>>,
}

/// 本地 UI 偏好（数据目录 ui_prefs.json）：主题 + 上次视图。
#[derive(Clone)]
pub struct Prefs {
    pub theme: String,
    pub view: String,
}

pub fn load_prefs() -> Prefs {
    let p = crate::default_data_dir().join("ui_prefs.json");
    let v: Value = std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    Prefs {
        theme: v.get("theme").and_then(|x| x.as_str()).unwrap_or("porcelain").to_string(),
        view: v.get("view").and_then(|x| x.as_str()).unwrap_or("overview").to_string(),
    }
}

fn save_prefs(theme: &str, view: &str) {
    let dir = crate::default_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let body = json!({"theme": theme, "view": view}).to_string();
    let _ = gw_runtime::registry::atomic_write(&dir.join("ui_prefs.json"), body.as_bytes());
}

pub struct NativeApp {
    ctx: egui::Context,
    base_url: String,
    #[allow(dead_code)]
    listen: String,
    config_path: PathBuf,
    entry_key: String,
    version: &'static str,
    api: Api,
    theme_idx: usize,
    view: View,
    cache: HashMap<String, Value>,
    at: HashMap<String, Instant>,
    fail_at: HashMap<String, Instant>,
    // —— 过滤/分页状态 ——
    q_groups: String,
    groups_alive: bool,
    groups_enabled: bool,
    groups_offset: usize,
    q_accounts: String,
    accounts_status: usize,
    accounts_offset: usize,
    q_models: String,
    models_show: usize,
    q_sites: String,
    sites_filter: usize,
    sites_offset: usize,
    q_market: String,
    market_tab: usize,
    market_show: usize,
    hist_only_fail: bool,
    hist_offset: usize,
    // —— 输入缓冲 ——
    new_key_name: String,
    new_key_limit: String,
    target_in: String,
    target_dirty: bool,
    // —— 运行态 ——
    last_ui_frame: Instant,
    last_poll: Instant,
    last_geom_save: Option<Geom>,
    toast: Option<(String, Instant)>,
    quitting: bool,
    hidden: bool,
    rehide_done: bool,
    hidden_at: Instant,
    restart: Arc<Mutex<bool>>,
    actions: crate::api::ActionQueue,
    _tray: Option<tray_icon::TrayIcon>,
    _menu: Option<muda::Menu>,
    _items: Vec<muda::MenuItem>,
    _sep: Vec<muda::PredefinedMenuItem>,
}

impl NativeApp {
    pub fn new(cc: &eframe::CreationContext<'_>, boot: Boot) -> Self {
        let ctx = cc.egui_ctx.clone();
        theme::install_fonts(&ctx);
        let theme_idx = theme::theme_index(&boot.prefs.theme);
        theme::apply(&ctx, theme_idx);
        let view = View::from_id(&boot.prefs.view);
        let wake_ctx = ctx.clone();
        let api = Api::start(boot.base_url.clone(), boot.entry_key.clone(), move || {
            wake_ctx.request_repaint();
        });
        let actions: crate::api::ActionQueue = Arc::new(Mutex::new(Vec::new()));
        // —— 系统托盘 + 原生右键菜单 ——
        let build_ctx = ctx.clone();
        let build_actions = actions.clone();
        crate::WINDOW_VISIBLE.store(!boot.start_hidden, Ordering::Relaxed);
        // 回调在托盘消息泵线程执行：只推动作并唤醒 egui。
        let act_t = actions.clone();
        let ctx_t = build_ctx.clone();
        tray_icon::TrayIconEvent::set_event_handler(Some(move |ev: tray_icon::TrayIconEvent| {
            if let tray_icon::TrayIconEvent::Click {
                button: tray_icon::MouseButton::Left,
                button_state: tray_icon::MouseButtonState::Up,
                ..
            } = ev
            {
                act_t.lock().unwrap().push("toggle".into());
                ctx_t.request_repaint();
            }
        }));
        let act_m = build_actions.clone();
        let ctx_m = ctx.clone();
        muda::MenuEvent::set_event_handler(Some(Arc::new(move |ev: muda::MenuEvent| {
            act_m.lock().unwrap().push(ev.id.0.clone());
            ctx_m.request_repaint();
        })));
        let sep1 = muda::PredefinedMenuItem::separator();
        let sep2 = muda::PredefinedMenuItem::separator();
        let items = vec![
            muda::MenuItem::with_id("toggle", "显示 / 隐藏窗口", true, None),
            muda::MenuItem::with_id("checkin", "打开签到面板", true, None),
            muda::MenuItem::with_id("rebind", "全部换新出口", true, None),
            muda::MenuItem::with_id("reload", "重载配置", true, None),
            muda::MenuItem::with_id("quit", "退出 Relay Gateway", true, None),
        ];
        let menu = muda::Menu::with_items(&[
            &items[0],
            &sep1,
            &items[1],
            &items[2],
            &items[3],
            &sep2,
            &items[4],
        ])
        .ok();
        let mut tray = None;
        if let Some(m) = menu.clone() {
            if let Some(icon) = decode_icon(include_bytes!("../icons/32x32.png")) {
                if let Ok(ic) = tray_icon::Icon::from_rgba(icon.rgba.clone(), icon.width, icon.height) {
                    tray = tray_icon::TrayIconBuilder::new()
                        .with_menu(Box::new(m))
                        .with_icon(ic)
                        .with_tooltip(crate::APP_TITLE)
                        .with_menu_on_left_click(false)
                        .build()
                        .ok();
                }
            }
        }
        let hidden = boot.start_hidden;
        let restart = boot.restart.clone();
        if hidden {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        let now = Instant::now();
        Self {
            ctx,
            base_url: boot.base_url,
            listen: boot.listen,
            config_path: boot.config_path,
            entry_key: boot.entry_key,
            version: env!("CARGO_PKG_VERSION"),
            api,
            theme_idx,
            view,
            cache: HashMap::new(),
            at: HashMap::new(),
            fail_at: HashMap::new(),
            q_groups: String::new(),
            groups_alive: false,
            groups_enabled: false,
            groups_offset: 0,
            q_accounts: String::new(),
            accounts_status: 0,
            accounts_offset: 0,
            q_models: String::new(),
            models_show: 150,
            q_sites: String::new(),
            sites_filter: 0,
            sites_offset: 0,
            q_market: String::new(),
            market_tab: 0,
            market_show: 60,
            hist_only_fail: false,
            hist_offset: 0,
            new_key_name: String::new(),
            new_key_limit: String::new(),
            target_in: String::new(),
            target_dirty: false,
            last_ui_frame: now - Duration::from_secs(10),
            last_poll: now - Duration::from_secs(POLL_SECS + 1),
            last_geom_save: None,
            toast: None,
            quitting: false,
            hidden,
            rehide_done: !hidden,
            hidden_at: now,
            restart,
            actions,
            _tray: tray,
            _menu: menu,
            _items: items,
            _sep: vec![sep1, sep2],
        }
    }

    fn col(&self) -> Colors {
        Colors::from(&theme::THEMES[self.theme_idx % theme::THEMES.len()])
    }

    // ---------- 数据请求调度 ----------

    fn want(&mut self, key: &str, path: &str, ttl: f64) {
        if let Some(t) = self.at.get(key) {
            if t.elapsed().as_secs_f64() < ttl {
                return;
            }
        }
        if let Some(t) = self.fail_at.get(key) {
            if t.elapsed().as_secs_f64() < 6.0 {
                return;
            }
        }
        self.api.get(key, path);
    }

    fn view_path(&self) -> String {
        match self.view {
            View::Overview => "/api/stats?lite=1".into(),
            View::Groups => {
                let mut p = format!("/api/groups?offset={}&limit=100", self.groups_offset);
                if !self.q_groups.trim().is_empty() {
                    p.push_str(&format!("&q={}", enc(self.q_groups.trim())));
                }
                if self.groups_alive {
                    p.push_str("&alive=1");
                }
                if self.groups_enabled {
                    p.push_str("&enabled=1");
                }
                p
            }
            View::Accounts => {
                const ST: [&str; 5] = ["all", "alive", "cooled", "disabled", "failing"];
                let mut p = format!(
                    "/api/accounts?offset={}&limit=100&status={}",
                    self.accounts_offset,
                    ST[self.accounts_status.min(4)]
                );
                if !self.q_accounts.trim().is_empty() {
                    p.push_str(&format!("&q={}", enc(self.q_accounts.trim())));
                }
                p
            }
            View::Subscriptions => "/api/subs".into(),
            View::Clients => "/api/clients".into(),
            View::Models => "/api/models".into(),
            View::Logs => "/api/calls?limit=60".into(),
            View::CallHistory => format!(
                "/api/calls/history?limit=60&offset={}{}",
                self.hist_offset,
                if self.hist_only_fail { "&only_fail=1" } else { "" }
            ),
            View::Checkin => {
                const FL: [&str; 6] = ["all", "todo", "skip", "fail", "gateway", "big"];
                let mut p = format!(
                    "/api/checkin/sites?offset={}&limit=100&filter={}",
                    self.sites_offset,
                    FL[self.sites_filter.min(5)]
                );
                if !self.q_sites.trim().is_empty() {
                    p.push_str(&format!("&q={}", enc(self.q_sites.trim())));
                }
                p
            }
            View::Pool => "/api/proxy".into(),
            View::Ecosystem => "/api/usage/ledger".into(),
            View::Plugins => "/api/plugins/market".into(),
            View::Settings => "/api/sys/status".into(),
        }
    }

    /// 当前视图需要的全部 (key, path, ttl)。
    fn wants(&self) -> Vec<(String, String, f64)> {
        let mut v = vec![
            ("stats".to_string(), "/api/stats?lite=1".to_string(), 5.0),
            ("series".to_string(), "/api/series".to_string(), 5.0),
        ];
        let p = self.view_path();
        let ttl = match self.view {
            View::Overview => 5.0,
            View::Models => 60.0,
            View::Plugins => 60.0,
            View::Subscriptions | View::Ecosystem => 20.0,
            View::Settings => 10.0,
            _ => 6.0,
        };
        v.push((self.view.id().to_string(), p.clone(), ttl));
        match self.view {
            View::Logs => {
                v.push(("calls".into(), p, 4.0));
                v.push(("checkin_status".into(), "/api/checkin/status".into(), 6.0));
            }
            View::Checkin => {
                v.push(("checkin_status".into(), "/api/checkin/status".into(), 6.0));
            }
            View::Ecosystem => {
                v.push(("https".into(), "/api/https".into(), 20.0));
                v.push(("sys".into(), "/api/sys/status".into(), 20.0));
            }
            View::Settings => {
                v.push(("sys".into(), "/api/sys/status".into(), 10.0));
                v.push(("keys".into(), "/api/keys".into(), 10.0));
                v.push(("target".into(), "/api/proxy/target".into(), 60.0));
            }
            _ => {}
        }
        v
    }

    fn sync(&mut self) {
        let wants = self.wants();
        for (k, p, ttl) in wants {
            self.want(&k, &p, ttl);
        }
    }

    fn force_all(&mut self) {
        let wants = self.wants();
        for (k, p, _) in wants {
            self.fail_at.remove(&k);
            self.api.get_force(&k, &p);
        }
    }

    fn handle_events(&mut self) {
        let now = Instant::now();
        let events = self.api.pump();
        for ev in events {
            match ev {
                Event::Res(key, Ok(v)) => {
                    self.cache.insert(key.clone(), v);
                    self.at.insert(key.clone(), now);
                    self.fail_at.remove(&key);
                }
                Event::Res(key, Err(e)) => {
                    self.fail_at.insert(key.clone(), now);
                    if key == self.view.id() || key == "stats" {
                        self.toast = Some((format!("加载失败：{e}"), now));
                    }
                }
                Event::Done {
                    key,
                    ok,
                    err,
                    toast,
                    after,
                } => {
                    if ok {
                        if let Some(t) = toast {
                            self.toast = Some((t, now));
                        }
                        for k in after {
                            match k.as_str() {
                                "stats" => {
                                    self.api.get_force("stats", "/api/stats?lite=1");
                                }
                                "series" => {
                                    self.api.get_force("series", "/api/series");
                                }
                                _ => {
                                    // "view" 或指定 key：刷新当前视图主数据与附属数据
                                    self.fail_at.remove(&k);
                                    let wants = self.wants();
                                    let vp = self.view_path();
                                    for (wk, wp, _) in wants {
                                        if wk == k || (k == "view" && wp == vp) || k == "view" {
                                            self.api.get_force(&wk, &wp);
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        self.toast = Some((
                            format!("操作失败：{}", err.unwrap_or_else(|| "未知错误".into())),
                            now,
                        ));
                    }
                    let _ = key;
                }
            }
        }
    }

    fn handle_actions(&mut self) {
        let acts: Vec<String> = {
            let mut g = self.actions.lock().unwrap();
            if g.is_empty() {
                return;
            }
            g.drain(..).collect()
        };
        for a in acts {
            match a.as_str() {
                "toggle" => {
                    if self.hidden {
                        self.show_window();
                    } else {
                        self.hide_window();
                    }
                }
                "checkin" => {
                    self.show_window();
                    self.view = View::Checkin;
                    self.force_all();
                }
                "rebind" => {
                    self.api.post(
                        "/api/proxy/rebind",
                        Some(json!({"account": null})),
                        Some("已触发全部换新出口".into()),
                        vec!["stats", "series", "view"],
                    );
                }
                "reload" => {
                    self.api.post(
                        "/api/reload",
                        None,
                        Some("配置已重载".into()),
                        vec!["stats", "series", "view"],
                    );
                }
                "quit" => {
                    self.save_geom();
                    self.quitting = true;
                    self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                _ => {}
            }
        }
    }

    fn show_window(&mut self) {
        self.hidden = false;
        self.rehide_done = true;
        WINDOW_VISIBLE.store(true, Ordering::Relaxed);
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.last_poll = Instant::now() - Duration::from_secs(POLL_SECS + 1);
        self.ctx.request_repaint();
    }

    fn hide_window(&mut self) {
        self.save_geom();
        self.hidden = true;
        self.hidden_at = Instant::now();
        WINDOW_VISIBLE.store(false, Ordering::Relaxed);
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        gw_api::app::trim_working_set();
    }

    fn save_geom(&mut self) {
        if let Some(g) = self.last_geom_save {
            if g.w >= 400.0 && g.h >= 300.0 {
                let v = json!({
                    "w": g.w.round(),
                    "h": g.h.round(),
                    "x": if g.has_pos { Some(g.x.round()) } else { None },
                    "y": if g.has_pos { Some(g.y.round()) } else { None },
                    "max": g.max,
                });
                let dir = crate::default_data_dir();
                let _ = std::fs::create_dir_all(&dir);
                let _ = gw_runtime::registry::atomic_write(&crate::geom_path(), v.to_string().as_bytes());
            }
        }
    }

    /// 捕获当前窗口几何（在 ui() 里每帧调用；只在非最小化时更新）。
    fn capture_geom(&mut self) {
        let info = self.ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect, v.outer_rect, v.maximized.unwrap_or(false), v.minimized.unwrap_or(false))
        });
        let (inner, outer, max, min) = info;
        if min {
            return;
        }
        if let Some(ir) = inner {
            if ir.width() >= 400.0 && ir.height() >= 300.0 {
                let (x, y, has_pos) = match outer {
                    Some(o) => (o.min.x, o.min.y, true),
                    None => (0.0, 0.0, false),
                };
                self.last_geom_save = Some(Geom {
                    w: ir.width(),
                    h: ir.height(),
                    x,
                    y,
                    max,
                    has_pos,
                });
            }
        }
    }

    fn cycle_theme(&mut self) {
        self.theme_idx = (self.theme_idx + 1) % theme::THEMES.len();
        theme::apply(&self.ctx, self.theme_idx);
        save_prefs(theme::THEMES[self.theme_idx].id, self.view.id());
    }

    fn set_view(&mut self, v: View) {
        if self.view != v {
            self.view = v;
            save_prefs(theme::THEMES[self.theme_idx].id, self.view.id());
            self.ctx.request_repaint();
        }
    }

    // ---------- 顶部栏 ----------

    fn top_bar(&mut self, ui: &mut Ui, col: &Colors) {
        ui.horizontal_centered(|ui| {
            ui.add_space(4.0);
            ui.label(RichText::new(format!("v{}", self.version)).size(12.0).color(col.muted));
            ui.add_space(6.0);
            ui.label(
                RichText::new(self.view.label())
                    .size(17.0)
                    .strong()
                    .color(col.ink),
            );
            ui.add_space(8.0);
            ui.label(RichText::new(self.base_url.clone()).size(12.0).color(col.muted).monospace());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(RichText::new("隐藏到托盘").size(12.5)).clicked() {
                    self.hide_window();
                }
                if ui.button(RichText::new("配置目录").size(12.5)).clicked() {
                    crate::open_config_dir(&self.config_path);
                }
                if ui.button(RichText::new("Web 面板").size(12.5)).clicked() {
                    let _ = crate::open_external(&self.base_url);
                }
                if ui.button(RichText::new(format!("主题 · {}", theme::THEMES[self.theme_idx].label)).size(12.5)).clicked() {
                    self.cycle_theme();
                }
                if ui.button(RichText::new("刷新").size(12.5)).clicked() {
                    self.force_all();
                }
            });
        });
    }

    // ---------- 侧栏 ----------

    fn sidebar(&mut self, ui: &mut Ui, col: &Colors) {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.label(RichText::new("Relay Gateway").size(16.0).strong().color(col.ink));
                ui.label(RichText::new("原生自绘桌面端 · 低资源").size(11.0).color(col.muted));
            });
        });
        ui.add_space(10.0);
        let mut clicked: Option<View> = None;
        egui::ScrollArea::vertical().id_salt("nav_scroll").auto_shrink([false, false]).show(ui, |ui| {
            for (group, views) in SIDEBAR {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.label(RichText::new(group).size(11.0).color(col.muted));
                });
                ui.add_space(2.0);
                for v in views {
                    let sel = self.view == *v;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
                    let p = ui.painter_at(rect);
                    if sel {
                        p.rect_filled(rect.shrink2(Vec2::new(8.0, 1.0)), CornerRadius::same(7), col.accent_soft(if col.dark { 46 } else { 26 }));
                    } else if resp.hovered() {
                        p.rect_filled(rect.shrink2(Vec2::new(8.0, 1.0)), CornerRadius::same(7), col.soft(14));
                    }
                    let fg = if sel { col.accent } else { col.ink };
                    p.text(rect.left_center() + Vec2::new(22.0, 0.0), Align2::LEFT_CENTER, v.label(), FontId::proportional(13.2), fg);
                    if resp.clicked() {
                        clicked = Some(*v);
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                }
            }
            ui.add_space(8.0);
        });
        // 底部状态
        let uptime = self.cache.get("stats").map(|s| jint(s, "uptime_ms")).unwrap_or(0);
        ui.add_space(4.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.vertical(|ui| {
                let ok = !self.entry_key.is_empty();
                ui.label(RichText::new(if ok { "● 内核就绪" } else { "● 未设入口密钥" }).size(11.5).color(if ok { col.ok() } else { col.warn() }));
                ui.label(RichText::new(format!("已运行 {}", fmt_uptime(uptime))).size(11.0).color(col.muted));
            });
        });
        ui.add_space(8.0);
        if let Some(v) = clicked {
            self.set_view(v);
        }
    }

    // ---------- 提示条 ----------

    fn toast_overlay(&mut self, ctx: &egui::Context, col: &Colors) {
        let Some((msg, at)) = self.toast.clone() else { return };
        if at.elapsed().as_secs_f64() > 4.5 {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(400));
        #[allow(deprecated)]
        egui::Area::new(egui::Id::new("rg_toast_area"))
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -18.0))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(col.elevated)
                    .stroke(Stroke::new(1.0, col.accent))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        ui.label(RichText::new(msg).size(12.8).color(col.ink));
                    });
            });
    }
}

impl eframe::App for NativeApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 关闭按钮（OS 装饰或 ViewportCommand::Close）：默认收进托盘，不退出内核
        let close = ctx.input(|i| i.viewport().close_requested());
        self.handle_actions();
        self.handle_events();
        if close && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_window();
        }
        // 外部再次启动被单实例逻辑唤醒（ShowWindow + SetForegroundWindow）：隐藏状态下窗口拿到焦点 → 视为显示
        if self.hidden
            && self.rehide_done
            && self.hidden_at.elapsed() > Duration::from_secs(1)
            && ctx.input(|i| i.viewport().focused == Some(true))
        {
            self.show_window();
        }
        let active = !self.hidden && self.last_ui_frame.elapsed() < Duration::from_secs(2);
        if active {
            // 只在窗口真正绘制期间轮询；最小化/隐藏后 last_ui_frame 不再更新 → 自动停止
            if self.last_poll.elapsed() >= Duration::from_secs(POLL_SECS) {
                // 定时轮询只拉取「已过期」的接口，不强制重拉 60 秒 TTL 的大列表（模型/插件市场）
                self.last_poll = Instant::now();
                self.sync();
            }
            let left = Duration::from_secs(POLL_SECS).saturating_sub(self.last_poll.elapsed());
            ctx.request_repaint_after(left.max(Duration::from_millis(250)));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let col = self.col();
        self.last_ui_frame = Instant::now();
        self.capture_geom();
        let ctx = ui.ctx().clone();
        // 顶部栏
        egui::Panel::top("topbar")
            .exact_size(46.0)
            .show_separator_line(true)
            .frame(egui::Frame::new().fill(col.surface).inner_margin(Margin::symmetric(12, 6)))
            .show(ui, |ui| self.top_bar(ui, &col));
        // 侧栏
        egui::Panel::left("sidebar")
            .exact_size(208.0)
            .resizable(false)
            .show_separator_line(true)
            .frame(egui::Frame::new().fill(col.sidebar).inner_margin(Margin::same(0)))
            .show(ui, |ui| self.sidebar(ui, &col));
        // 主内容区
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(col.canvas).inner_margin(Margin::same(16)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("view_scroll", self.view.id()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        match self.view {
                            View::Overview => self.view_overview(ui, &col),
                            View::Groups => self.view_groups(ui, &col),
                            View::Accounts => self.view_accounts(ui, &col),
                            View::Subscriptions => self.view_subs(ui, &col),
                            View::Clients => self.view_clients(ui, &col),
                            View::Models => self.view_models(ui, &col),
                            View::Logs => self.view_logs(ui, &col),
                            View::CallHistory => self.view_callhist(ui, &col),
                            View::Checkin => self.view_checkin(ui, &col),
                            View::Pool => self.view_pool(ui, &col),
                            View::Ecosystem => self.view_ecosystem(ui, &col),
                            View::Plugins => self.view_plugins(ui, &col),
                            View::Settings => self.view_settings(ui, &col),
                        }
                        ui.add_space(24.0);
                    });
            });
        self.toast_overlay(&ctx, &col);
        // 首帧穿透修正：eframe 在首帧渲染后无条件 set_visible(true)，隐藏启动时再压回托盘
        if self.hidden && !self.rehide_done {
            self.rehide_done = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            gw_api::app::trim_working_set();
        }
        // 按当前状态发起/补发未缓存请求（inflight 去重，不会重复发）；隐藏到托盘时不发任何请求
        if !self.hidden {
            self.sync();
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        let _ = visuals;
        let c = theme::Colors::from(&theme::THEMES[self.theme_idx % theme::THEMES.len()]).canvas;
        [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, 1.0]
    }
}

// =====================================================================
// 通用小部件
// =====================================================================

fn card<R>(ui: &mut Ui, col: &Colors, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(col.surface)
        .stroke(Stroke::new(1.0, col.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

fn card_title(ui: &mut Ui, col: &Colors, title: &str, sub: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(14.5).strong().color(col.ink));
        if !sub.is_empty() {
            ui.label(RichText::new(sub).size(11.8).color(col.muted));
        }
    });
    ui.add_space(4.0);
}

fn kpi(ui: &mut Ui, col: &Colors, label: &str, value: &str, sub: &str, tint: Color32) {
    egui::Frame::new()
        .fill(col.surface)
        .stroke(Stroke::new(1.0, col.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(72.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(label).size(12.0).color(col.muted));
                ui.label(RichText::new(value).size(23.0).strong().color(tint));
                if !sub.is_empty() {
                    ui.label(RichText::new(sub).size(11.2).color(col.muted));
                }
            });
        });
}

fn pill(ui: &mut Ui, col: &Colors, text: &str, fg: Color32) {
    let _ = col;
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 28))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.2).color(fg));
        });
}

fn kv(ui: &mut Ui, col: &Colors, k: &str, v: &str) {
    ui.label(RichText::new(k).size(11.8).color(col.muted));
    ui.label(RichText::new(v).size(12.5).color(col.ink));
}

fn pager(ui: &mut Ui, col: &Colors, offset: usize, limit: usize, total: usize) -> Option<usize> {
    let mut new_off = None;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let start = if total == 0 { 0 } else { offset.saturating_add(1) };
        let end = offset.saturating_add(limit).min(total);
        ui.label(RichText::new(format!("第 {} - {} 条 / 共 {} 条", start, end, total)).size(12.0).color(col.muted));
        if ui.add_enabled(offset > 0, egui::Button::new("上一页")).clicked() {
            new_off = Some(offset.saturating_sub(limit));
        }
        if ui.add_enabled(end < total, egui::Button::new("下一页")).clicked() {
            new_off = Some(offset.saturating_add(limit));
        }
    });
    new_off
}

fn empty_hint(ui: &mut Ui, col: &Colors, loading: bool, text: &str) {
    ui.add_space(14.0);
    ui.label(
        RichText::new(if loading { "加载中…" } else { text })
            .size(12.5)
            .color(col.muted),
    );
    ui.add_space(14.0);
}

fn search_box(ui: &mut Ui, col: &Colors, hint: &str, q: &mut String, changed: &mut bool) {
    let mut buf = q.clone();
    let resp = ui.add(
        egui::TextEdit::singleline(&mut buf)
            .hint_text(RichText::new(hint).color(col.muted))
            .desired_width(220.0),
    );
    if resp.changed() {
        *q = buf;
        *changed = true;
    }
}

fn apply_ops(app: &mut NativeApp, ops: &[(String, Option<Value>, String)]) {
    for (path, body, toast) in ops {
        app.api.post(path, body.clone(), Some(toast.clone()), vec!["stats", "series", "view"]);
    }
}

// ---- JSON 取值小工具 ----

fn jstr<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}
fn jint(v: &Value, k: &str) -> i64 {
    v.get(k)
        .and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64)))
        .unwrap_or(0)
}
fn jf(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0)
}
fn jbool(v: &Value, k: &str) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(false)
}
fn jarr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[])
}

fn enc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{:02X}", b));
        }
    }
    o
}

fn fmt_uptime(ms: i64) -> String {
    let secs = ms / 1000;
    if secs < 60 {
        format!("{} 秒", secs)
    } else if secs < 3600 {
        format!("{} 分 {} 秒", secs / 60, secs % 60)
    } else {
        format!("{} 小时 {} 分", secs / 3600, (secs % 3600) / 60)
    }
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn ago(ts: i64) -> String {
    if ts <= 0 {
        return "-".into();
    }
    let d = now_secs() - ts;
    if d < 0 {
        return "刚刚".into();
    }
    if d < 60 {
        format!("{} 秒前", d)
    } else if d < 3600 {
        format!("{} 分钟前", d / 60)
    } else if d < 86400 {
        format!("{} 小时前", d / 3600)
    } else {
        format!("{} 天前", d / 86400)
    }
}

fn group_num(n: i64) -> String {
    let neg = n < 0;
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if neg {
        format!("-{out}")
    } else {
        out
    }
}

fn trunc(s: &str, n: usize) -> String {
    let count = s.chars().count();
    if count <= n {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(n).collect();
        t.push('…');
        t
    }
}

// =====================================================================
// 13 个视图
// =====================================================================

impl NativeApp {
    fn cached(&self, key: &str) -> Option<Value> {
        self.cache.get(key).cloned()
    }

    // ---------- 运行概览 ----------
    fn view_overview(&mut self, ui: &mut Ui, col: &Colors) {
        let stats = self.cached("stats").unwrap_or(Value::Null);
        let series = self.cached("series").unwrap_or(Value::Null);
        if stats.is_null() {
            empty_hint(ui, col, true, "暂无数据");
            return;
        }
        let totals = stats.get("totals").cloned().unwrap_or(Value::Null);
        let pool = stats.get("pool").cloned().unwrap_or(Value::Null);
        let ck = stats.get("checkin").cloned().unwrap_or(Value::Null);
        let req = stats.get("req").cloned().unwrap_or(Value::Null);
        let cols = 4;
        ui.columns(cols, |cols| {
            kpi(&mut cols[0], col, "接入站点", &group_num(jint(&totals, "groups")), &format!("启用 {} · 存活 {}", jint(&totals, "groups_enabled"), jint(&totals, "groups_alive")), col.accent);
            kpi(&mut cols[1], col, "账号总数", &group_num(jint(&totals, "accounts")), &format!("可用模型 {}", jint(&totals, "models")), col.ink);
            kpi(&mut cols[2], col, "代理出口存活", &group_num(jint(&pool, "alive")), &format!("总 {} · 国内 {} · 海外 {}", group_num(jint(&pool, "total")), jint(&pool, "cn"), jint(&pool, "foreign")), col.ok());
            kpi(&mut cols[3], col, "今日签到成功", &group_num(jint(&ck, "ok_today")), &format!("失败 {} · 今日入账 {:.2}", jint(&ck, "failing"), jf(&ck, "today_in")), col.info());
        });
        ui.add_space(10.0);
        ui.columns(2, |cols| {
            card(&mut cols[0], col, |ui| {
                card_title(ui, col, "请求流量", "按 5 秒桶统计");
                let list = jarr(&series, "series");
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 96.0), Sense::hover());
                let p = ui.painter_at(rect);
                p.rect_filled(rect, CornerRadius::same(6), col.elevated);
                if list.is_empty() {
                    p.text(rect.center(), Align2::CENTER_CENTER, "暂无调用数据", FontId::proportional(12.0), col.muted);
                } else {
                    let tail = &list[list.len().saturating_sub(48)..];
                    let maxv = tail.iter().map(|b| jint(b, "ok").max(0) + jint(b, "fail").max(0)).max().unwrap_or(1).max(1) as f32;
                    let bw = rect.width() / (tail.len() as f32).max(1.0);
                    for (i, b) in tail.iter().enumerate() {
                        let okv = jint(b, "ok").max(0) as f32;
                        let failv = jint(b, "fail").max(0) as f32;
                        let x = rect.left() + i as f32 * bw;
                        let h_ok = (okv / maxv) * (rect.height() - 8.0);
                        let h_fail = (failv / maxv) * (rect.height() - 8.0);
                        if okv > 0.0 {
                            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x + 0.5, rect.bottom() - 3.0 - h_ok), Vec2::new((bw - 1.5).max(1.0), h_ok)), CornerRadius::same(1), col.ok());
                        }
                        if failv > 0.0 {
                            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x + 0.5, rect.bottom() - 3.0 - h_ok - h_fail), Vec2::new((bw - 1.5).max(1.0), h_fail)), CornerRadius::same(1), col.bad());
                        }
                    }
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    kv(ui, col, "成功 / 失败", &format!("{} / {}", group_num(jint(&req, "ok")), group_num(jint(&req, "fail"))));
                    ui.add_space(10.0);
                    kv(ui, col, "引擎", jstr(&stats, "engine"));
                });
            });
            card(&mut cols[1], col, |ui| {
                card_title(ui, col, "签到与代理", "实时概况");
                let settings = stats.get("settings").cloned().unwrap_or(Value::Null);
                egui::Grid::new("ov_status").num_columns(2).spacing([14.0, 5.0]).show(ui, |ui| {
                    kv(ui, col, "签到站点", &format!("{} 个（状态 {}）· 运行中 {}", jint(&ck, "sites"), jint(&ck, "state_sites"), if jbool(&ck, "running") { "是" } else { "否" }));
                    ui.end_row();
                    kv(ui, col, "代理解析", &format!("范围 {} · 目标国内 {}", jstr(&settings, "proxy_scope"), jint(&settings, "pool_cn_target")));
                    ui.end_row();
                    kv(ui, col, "余额池 / 模式", &format!("{} / {}", jstr(&settings, "balance_pool"), jstr(&settings, "balance_mode")));
                    ui.end_row();
                    kv(ui, col, "通配回退 / 隐私伪装", &format!("{} / {}", if jbool(&settings, "wildcard_fallback") { "开" } else { "关" }, if jbool(&settings, "privacy_masking") { "开" } else { "关" }));
                    ui.end_row();
                    kv(ui, col, "入口监听", jstr(&settings, "listen"));
                    ui.end_row();
                });
            });
        });
        ui.add_space(10.0);
        ui.columns(2, |cols| {
            card(&mut cols[0], col, |ui| {
                card_title(ui, col, "路由 / 节点", "最近活跃");
                let routes = jarr(&stats, "routes");
                if routes.is_empty() {
                    empty_hint(ui, col, false, "暂无活跃路由");
                } else {
                    egui::Grid::new("ov_routes").num_columns(3).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
                        for r in routes.iter().take(12) {
                            ui.label(RichText::new(trunc(jstr(r, "name"), 28)).size(12.2).color(col.ink));
                            ui.label(RichText::new(jstr(r, "path")).size(12.0).color(col.muted));
                            pill(ui, col, jstr(r, "status"), col.ok());
                            ui.end_row();
                        }
                    });
                }
            });
            card(&mut cols[1], col, |ui| {
                card_title(ui, col, "最近调用", "实时");
                let calls = jarr(&stats, "calls");
                if calls.is_empty() {
                    empty_hint(ui, col, false, "暂无调用");
                } else {
                    egui::Grid::new("ov_calls").num_columns(4).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                        for c in calls.iter().take(12) {
                            ui.label(RichText::new(trunc(jstr(c, "model"), 26)).size(12.0).color(col.ink));
                            ui.label(RichText::new(trunc(jstr(c, "account"), 18)).size(11.8).color(col.muted));
                            ui.label(RichText::new(format!("{} ms", jint(c, "ms"))).size(11.8).color(col.muted));
                            let ok = c.get("ok").and_then(|x| x.as_bool()).unwrap_or(jint(c, "ok") > 0);
                            pill(ui, col, if ok { "成功" } else { "失败" }, if ok { col.ok() } else { col.bad() });
                            ui.end_row();
                        }
                    });
                }
            });
        });
    }

    // ---------- 接入站点 ----------
    fn view_groups(&mut self, ui: &mut Ui, col: &Colors) {
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        let mut q = self.q_groups.clone();
        let mut q_changed = false;
        let mut alive = self.groups_alive;
        let mut enabled = self.groups_enabled;
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        ui.horizontal(|ui| {
            search_box(ui, col, "搜索站点名 / 路径 / 备注…", &mut q, &mut q_changed);
            ui.checkbox(&mut alive, "仅存活");
            ui.checkbox(&mut enabled, "仅启用");
            if data.is_null() {
                ui.spinner();
            } else {
                ui.label(RichText::new(format!("共 {} 个站点", group_num(jint(&data, "total")))).size(12.0).color(col.muted));
            }
        });
        ui.add_space(8.0);
        if q_changed || alive != self.groups_alive || enabled != self.groups_enabled {
            self.q_groups = q;
            self.groups_alive = alive;
            self.groups_enabled = enabled;
            self.groups_offset = 0;
        }
        let total = jint(&data, "total").max(0) as usize;
        card(ui, col, |ui| {
            let rows = jarr(&data, "data");
            if rows.is_empty() {
                empty_hint(ui, col, data.is_null(), "没有匹配的站点");
            } else {
                egui::Grid::new("tbl_groups").num_columns(8).striped(true).spacing([12.0, 5.0]).show(ui, |ui| {
                    for h in ["站点", "路径", "账号", "存活", "模型", "成功/失败", "状态", "操作"] {
                        ui.label(RichText::new(h).size(11.8).strong().color(col.muted));
                    }
                    ui.end_row();
                    for g in rows {
                        let id = jstr(g, "id").to_string();
                        let on = jbool(g, "enabled");
                        ui.label(RichText::new(trunc(jstr(g, "name"), 32)).size(12.5).color(col.ink)).on_hover_text(jstr(g, "name"));
                        ui.label(RichText::new(trunc(jstr(g, "path"), 28)).size(12.0).color(col.muted));
                        ui.label(RichText::new(format!("{}", jint(g, "accounts"))).size(12.2).color(col.ink));
                        ui.label(RichText::new(format!("{}/{}", jint(g, "alive"), jint(g, "cooled"))).size(12.2).color(col.ok()));
                        ui.label(RichText::new(format!("{}", jint(g, "models"))).size(12.2).color(col.ink));
                        ui.label(RichText::new(format!("{} / {}", jint(g, "ok"), jint(g, "fail"))).size(12.0).color(col.muted));
                        if on {
                            pill(ui, col, "启用", col.ok());
                        } else {
                            pill(ui, col, "停用", col.muted);
                        }
                        if ui.button(if on { "停用" } else { "启用" }).clicked() {
                            ops.push((
                                format!("/api/groups/{}", enc(&id)),
                                Some(json!({"enabled": !on})),
                                if on { "站点已停用".into() } else { "站点已启用".into() },
                            ));
                        }
                        ui.end_row();
                    }
                });
            }
        });
        if let Some(off) = pager(ui, col, self.groups_offset, 100, total) {
            self.groups_offset = off;
        }
        apply_ops(self, &ops);
    }

    // ---------- 账号运维 ----------
    fn view_accounts(&mut self, ui: &mut Ui, col: &Colors) {
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        let mut q = self.q_accounts.clone();
        let mut q_changed = false;
        let mut status = self.accounts_status;
        let mut status_changed = false;
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        const ST: [&str; 5] = ["全部状态", "可用", "冷却中", "已停用", "失败"];
        ui.horizontal(|ui| {
            search_box(ui, col, "搜索账号 / 站点…", &mut q, &mut q_changed);
            egui::ComboBox::from_id_salt("acc_status")
                .selected_text(ST[status.min(4)])
                .width(110.0)
                .show_ui(ui, |ui| {
                    for (i, s) in ST.iter().enumerate() {
                        if ui.selectable_value(&mut status, i, *s).changed() {
                            status_changed = true;
                        }
                    }
                });
            let summary = data.get("summary").cloned().unwrap_or(Value::Null);
            if !summary.is_null() {
                ui.label(
                    RichText::new(format!(
                        "全部 {} · 可用 {} · 冷却 {} · 停用 {}",
                        group_num(jint(&summary, "all")),
                        group_num(jint(&summary, "alive")),
                        jint(&summary, "cooled"),
                        group_num(jint(&summary, "disabled"))
                    ))
                    .size(12.0)
                    .color(col.muted),
                );
            }
        });
        ui.add_space(8.0);
        if q_changed {
            self.q_accounts = q;
            self.accounts_offset = 0;
        }
        if status_changed || status != self.accounts_status {
            self.accounts_status = status;
            self.accounts_offset = 0;
        }
        let total = jint(&data, "total").max(0) as usize;
        card(ui, col, |ui| {
            let rows = jarr(&data, "data");
            if rows.is_empty() {
                empty_hint(ui, col, data.is_null(), "没有匹配的账号");
            } else {
                egui::Grid::new("tbl_accounts").num_columns(9).striped(true).spacing([12.0, 5.0]).show(ui, |ui| {
                    for h in ["站点", "账号", "层级", "模型", "健康", "成功/失败", "延迟", "代理", "操作"] {
                        ui.label(RichText::new(h).size(11.8).strong().color(col.muted));
                    }
                    ui.end_row();
                    for a in rows {
                        let gid = jstr(a, "gid").to_string();
                        let name = jstr(a, "name").to_string();
                        let on = jbool(a, "enabled");
                        ui.label(RichText::new(trunc(jstr(a, "group_name"), 22)).size(12.2).color(col.ink));
                        ui.label(RichText::new(trunc(&name, 24)).size(12.2).color(col.ink)).on_hover_text(&name);
                        ui.label(RichText::new(if jstr(a, "tier").is_empty() { "-" } else { jstr(a, "tier") }).size(12.0).color(col.muted));
                        ui.label(RichText::new(format!("{}", jint(a, "models_count"))).size(12.0).color(col.ink));
                        let h = jf(a, "health");
                        ui.label(RichText::new(format!("{:.2}", h)).size(12.0).color(if h >= 0.6 { col.ok() } else if h >= 0.3 { col.warn() } else { col.bad() }));
                        ui.label(RichText::new(format!("{} / {}", jint(a, "ok"), jint(a, "fail"))).size(12.0).color(col.muted));
                        ui.label(RichText::new(format!("{} ms", jint(a, "last_ms"))).size(12.0).color(col.muted));
                        ui.label(RichText::new(if jbool(a, "direct") { "直连".into() } else if jstr(a, "bound_proxy").is_empty() { "-".into() } else { trunc(jstr(a, "bound_proxy"), 18) }).size(11.5).color(col.muted));
                        if ui.button(if on { "停用" } else { "启用" }).clicked() {
                            ops.push((
                                format!("/api/groups/{}/account", enc(&gid)),
                                Some(json!({"name": name, "enabled": !on})),
                                if on { "账号已停用".into() } else { "账号已启用".into() },
                            ));
                        }
                        ui.end_row();
                    }
                });
            }
        });
        if let Some(off) = pager(ui, col, self.accounts_offset, 100, total) {
            self.accounts_offset = off;
        }
        apply_ops(self, &ops);
    }

    // ---------- 登录反代 ----------
    fn view_subs(&mut self, ui: &mut Ui, col: &Colors) {
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        if data.is_null() {
            empty_hint(ui, col, true, "暂无数据");
            return;
        }
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        ui.label(
            RichText::new(format!(
                "已启用：{} · 活跃池 {} · 账号总数 {}",
                if jbool(&data, "any_enabled") { "是" } else { "否" },
                jint(&data, "active_pools"),
                jint(&data, "total_accounts")
            ))
            .size(12.0)
            .color(col.muted),
        );
        ui.add_space(8.0);
        let providers = jarr(&data, "providers").to_vec();
        for (i, p) in providers.iter().enumerate() {
            let id = jstr(p, "id").to_string();
            let on = jbool(p, "enabled");
            card(ui, col, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(jstr(p, "name")).size(14.0).strong().color(col.ink));
                    ui.label(RichText::new(format!("前缀 {}", jstr(p, "prefix"))).size(11.5).color(col.muted).monospace());
                    if on {
                        pill(ui, col, "已启用", col.ok());
                    } else {
                        pill(ui, col, "未启用", col.muted);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(if on { "停用" } else { "启用" }).clicked() {
                            ops.push((
                                format!("/api/subs/{}/toggle", enc(&id)),
                                Some(json!({"enabled": !on})),
                                if on { "反代已停用".into() } else { "反代已启用".into() },
                            ));
                        }
                        if jbool(p, "supports_local_import") && ui.button("导入本地凭证").clicked() {
                            ops.push((
                                format!("/api/subs/{}/import-local", enc(&id)),
                                None,
                                "已导入本地凭证".into(),
                            ));
                        }
                    });
                });
                ui.add_space(2.0);
                ui.label(RichText::new(jstr(p, "description")).size(12.2).color(col.muted));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    kv(ui, col, "账号", &format!("{}/{} 活跃", jint(p, "active_count"), jint(p, "account_count")));
                    ui.add_space(10.0);
                    kv(ui, col, "模型", &format!("{} 个", jarr(p, "models").len()));
                    ui.add_space(10.0);
                    kv(ui, col, "能力", &format!(
                        "{}{}{}",
                        if jbool(p, "supports_browser_oauth") { "浏览器OAuth " } else { "" },
                        if jbool(p, "supports_device_code") { "设备码 " } else { "" },
                        if jbool(p, "supports_local_import") { "本地导入" } else { "" }
                    ));
                });
                let accts = jarr(p, "accounts");
                if !accts.is_empty() {
                    ui.add_space(4.0);
                    egui::Grid::new(format!("sub_acc_{i}")).num_columns(3).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
                        for a in accts.iter().take(8) {
                            let label = a.get("label").and_then(|x| x.as_str()).or_else(|| a.get("name").and_then(|x| x.as_str())).unwrap_or("-");
                            ui.label(RichText::new(trunc(label, 26)).size(12.0).color(col.ink));
                            ui.label(RichText::new(jstr(a, "id")).size(11.5).color(col.muted));
                            let active = a.get("active").and_then(|x| x.as_bool()).or_else(|| a.get("enabled").and_then(|x| x.as_bool())).unwrap_or(true);
                            pill(ui, col, if active { "活跃" } else { "停用" }, if active { col.ok() } else { col.muted });
                            ui.end_row();
                        }
                    });
                }
            });
            ui.add_space(8.0);
        }
        apply_ops(self, &ops);
    }

    // ---------- 接入客户端 ----------
    fn view_clients(&mut self, ui: &mut Ui, col: &Colors) {
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        if data.is_null() {
            empty_hint(ui, col, true, "暂无数据");
            return;
        }
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        ui.label(RichText::new(format!("网关地址 {} · 已连接 {}", jstr(&data, "gateway_base"), jint(&data, "connected"))).size(12.0).color(col.muted));
        ui.add_space(8.0);
        let clients = jarr(&data, "clients").to_vec();
        for c in clients.iter() {
            let id = jstr(c, "id").to_string();
            let status = jstr(c, "status");
            let connected = status == "connected" || jbool(c, "connected");
            card(ui, col, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(jstr(c, "name")).size(14.0).strong().color(col.ink));
                    ui.label(RichText::new(jstr(c, "protocol")).size(11.5).color(col.muted).monospace());
                    if connected {
                        pill(ui, col, status, col.ok());
                    } else {
                        pill(ui, col, if status.is_empty() { "disconnected" } else { status }, col.muted);
                    }
                    if jbool(c, "installed") {
                        pill(ui, col, "已安装", col.info());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if connected {
                            if ui.button("断开").clicked() {
                                ops.push((format!("/api/clients/{}/disconnect", enc(&id)), None, "已断开".into()));
                            }
                        } else if ui.button("接入").clicked() {
                            ops.push((format!("/api/clients/{}/connect", enc(&id)), None, "已接入".into()));
                        }
                    });
                });
                ui.add_space(2.0);
                ui.label(RichText::new(jstr(c, "note")).size(12.0).color(col.muted));
                ui.horizontal_wrapped(|ui| {
                    kv(ui, col, "配置", jstr(c, "config_path"));
                    ui.add_space(10.0);
                    kv(ui, col, "地址", jstr(c, "base_url"));
                });
            });
            ui.add_space(8.0);
        }
        apply_ops(self, &ops);
    }

    // ---------- 可用模型 ----------
    fn view_models(&mut self, ui: &mut Ui, col: &Colors) {
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        let mut q = self.q_models.clone();
        let mut q_changed = false;
        let mut show_more = false;
        ui.horizontal(|ui| {
            search_box(ui, col, "搜索模型 ID / 名称…", &mut q, &mut q_changed);
            ui.label(RichText::new(format!("共 {} 个模型键", group_num(jint(&data, "count")))).size(12.0).color(col.muted));
        });
        ui.add_space(8.0);
        if q_changed {
            self.q_models = q;
            self.models_show = 150;
        }
        card(ui, col, |ui| {
            let rows = jarr(&data, "data");
            if rows.is_empty() {
                empty_hint(ui, col, data.is_null(), "暂无模型");
                return;
            }
            let needle = self.q_models.trim().to_lowercase();
            let filtered: Vec<&Value> = rows
                .iter()
                .filter(|m| {
                    needle.is_empty()
                        || jstr(m, "key").to_lowercase().contains(&needle)
                        || jstr(m, "model").to_lowercase().contains(&needle)
                })
                .collect();
            let shown = filtered.len().min(self.models_show);
            egui::Grid::new("tbl_models").num_columns(5).striped(true).spacing([14.0, 5.0]).show(ui, |ui| {
                for h in ["模型键", "模型名", "拼写数", "存活账号", "状态"] {
                    ui.label(RichText::new(h).size(11.8).strong().color(col.muted));
                }
                ui.end_row();
                for m in filtered.iter().take(shown) {
                    ui.label(RichText::new(trunc(jstr(m, "key"), 52)).size(12.2).color(col.ink).monospace());
                    ui.label(RichText::new(trunc(jstr(m, "model"), 34)).size(12.0).color(col.muted));
                    ui.label(RichText::new(format!("{}", jint(m, "spellings_count"))).size(12.0).color(col.ink));
                    ui.label(RichText::new(format!("{}", jint(m, "accounts_alive"))).size(12.0).color(if jint(m, "accounts_alive") > 0 { col.ok() } else { col.bad() }));
                    if jbool(m, "free") {
                        pill(ui, col, "免费", col.ok());
                    } else if jbool(m, "exposed") {
                        pill(ui, col, "已暴露", col.info());
                    } else {
                        pill(ui, col, "可用", col.muted);
                    }
                    ui.end_row();
                }
            });
            if shown < filtered.len() {
                ui.add_space(6.0);
                if ui.button(format!("显示更多（还有 {} 个）", filtered.len() - shown)).clicked() {
                    show_more = true;
                }
            }
        });
        if show_more {
            self.models_show += 200;
        }
    }

    // ---------- 监控与流水 ----------
    fn view_logs(&mut self, ui: &mut Ui, col: &Colors) {
        let calls = self.cached(self.view.id()).unwrap_or(Value::Null).get("calls").cloned().map(|c| Value::Array(c.as_array().cloned().unwrap_or_default())).unwrap_or(Value::Null);
        let calls_doc = self.cached(self.view.id()).unwrap_or(Value::Null);
        let _ = calls;
        let ck = self.cached("checkin_status").unwrap_or(Value::Null);
        let summary = calls_doc.get("summary").cloned().unwrap_or(Value::Null);
        ui.columns(4, |cols| {
            kpi(&mut cols[0], col, "近期调用", &group_num(jint(&summary, "total")), &format!("成功 {} · 失败 {}", jint(&summary, "ok"), jint(&summary, "fail")), col.accent);
            kpi(&mut cols[1], col, "平均延迟", &format!("{} ms", jint(&summary, "avg_ms")), &format!("首字 {} ms", jint(&summary, "ttft_avg_ms")), col.ink);
            kpi(&mut cols[2], col, "Token", &group_num(jint(&summary, "prompt_tokens") + jint(&summary, "completion_tokens")), &format!("输入 {} · 输出 {}", group_num(jint(&summary, "prompt_tokens")), group_num(jint(&summary, "completion_tokens"))), col.info());
            kpi(&mut cols[3], col, "签到状态", &format!("{} / {}", jint(&ck, "ok_today"), jint(&ck, "sites")), &format!("失败 {} · 运行中 {}", jint(&ck, "failing"), if jbool(&ck, "running") { "是" } else { "否" }), col.ok());
        });
        ui.add_space(10.0);
        card(ui, col, |ui| {
            card_title(ui, col, "最近调用", "实时");
            let rows = jarr(&calls_doc, "calls");
            if rows.is_empty() {
                empty_hint(ui, col, calls_doc.is_null(), "暂无调用记录");
            } else {
                egui::Grid::new("tbl_calls").num_columns(6).striped(true).spacing([12.0, 5.0]).show(ui, |ui| {
                    for h in ["模型", "账号", "耗时", "首字", "Token", "状态"] {
                        ui.label(RichText::new(h).size(11.8).strong().color(col.muted));
                    }
                    ui.end_row();
                    for c in rows {
                        ui.label(RichText::new(trunc(jstr(c, "model"), 36)).size(12.0).color(col.ink).monospace());
                        ui.label(RichText::new(trunc(jstr(c, "account"), 20)).size(12.0).color(col.muted));
                        ui.label(RichText::new(format!("{} ms", jint(c, "ms"))).size(12.0).color(col.ink));
                        ui.label(RichText::new(format!("{} ms", jint(c, "ttft_ms"))).size(12.0).color(col.muted));
                        ui.label(RichText::new(format!("{} / {}", jint(c, "prompt_tokens"), jint(c, "completion_tokens"))).size(12.0).color(col.muted));
                        let ok = c.get("ok").and_then(|x| x.as_bool()).unwrap_or(jint(c, "ok") > 0);
                        pill(ui, col, if ok { "成功" } else { "失败" }, if ok { col.ok() } else { col.bad() });
                        ui.end_row();
                    }
                });
            }
        });
        ui.add_space(10.0);
        card(ui, col, |ui| {
            card_title(ui, col, "签到流水", "最近 300 条");
            let recent = jarr(&ck, "recent");
            if recent.is_empty() {
                empty_hint(ui, col, ck.is_null(), "暂无签到流水");
            } else {
                egui::Grid::new("tbl_ck_recent").num_columns(5).striped(true).spacing([12.0, 5.0]).show(ui, |ui| {
                    for h in ["站点", "结果", "入账", "余额", "时间"] {
                        ui.label(RichText::new(h).size(11.8).strong().color(col.muted));
                    }
                    ui.end_row();
                    for r in recent.iter().take(80) {
                        let ok = jbool(r, "ok");
                        ui.label(RichText::new(trunc(jstr(r, "name"), 34)).size(12.0).color(col.ink)).on_hover_text(jstr(r, "message"));
                        pill(ui, col, if ok { "成功" } else { "失败" }, if ok { col.ok() } else { col.bad() });
                        ui.label(RichText::new(format!("{:+.2}", jf(r, "today_in"))).size(12.0).color(if jf(r, "today_in") >= 0.0 { col.ok() } else { col.bad() }));
                        ui.label(RichText::new(format!("{:.2}", jf(r, "balance"))).size(12.0).color(col.muted));
                        ui.label(RichText::new(ago(jint(r, "ts"))).size(11.8).color(col.muted));
                        ui.end_row();
                    }
                });
            }
        });
    }

    // ---------- 调用历史 ----------
    fn view_callhist(&mut self, ui: &mut Ui, col: &Colors) {
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        let mut fail_only = self.hist_only_fail;
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        ui.horizontal(|ui| {
            if ui.checkbox(&mut fail_only, "仅看失败").changed() {
                self.hist_only_fail = fail_only;
                self.hist_offset = 0;
            }
            let enabled = jbool(&data, "enabled");
            pill(ui, col, if enabled { "历史记录已开启" } else { "历史记录未开启" }, if enabled { col.ok() } else { col.warn() });
            ui.label(RichText::new(format!("已存 {} 条 / 上限 {}", group_num(jint(&data, "rows_stored")), group_num(jint(&data, "config").max(0)))).size(12.0).color(col.muted));
            if !enabled && ui.button("开启历史记录").clicked() {
                ops.push(("/api/calls/history/config".into(), Some(json!({"enabled": true, "max_rows": 50000})), "已开启调用历史".into()));
            }
            if enabled && ui.button("清空历史").clicked() {
                self.api.delete("/api/calls/history", Some("已清空调用历史".into()), vec!["stats", "series", "view"]);
            }
        });
        ui.add_space(8.0);
        let total = jint(&data, "total").max(0) as usize;
        card(ui, col, |ui| {
            let rows = jarr(&data, "rows");
            if rows.is_empty() {
                empty_hint(ui, col, data.is_null(), "暂无调用历史");
            } else {
                egui::Grid::new("tbl_callhist").num_columns(8).striped(true).spacing([12.0, 5.0]).show(ui, |ui| {
                    for h in ["时间", "模型", "账号", "耗时", "Token", "费用($)", "状态", "备注"] {
                        ui.label(RichText::new(h).size(11.8).strong().color(col.muted));
                    }
                    ui.end_row();
                    for r in rows {
                        let ok = jbool(r, "ok");
                        ui.label(RichText::new(ago(jint(r, "ts"))).size(11.8).color(col.muted));
                        ui.label(RichText::new(trunc(jstr(r, "model"), 30)).size(12.0).color(col.ink).monospace());
                        ui.label(RichText::new(trunc(jstr(r, "account"), 18)).size(12.0).color(col.muted));
                        ui.label(RichText::new(format!("{} ms", jint(r, "ms"))).size(12.0).color(col.ink));
                        ui.label(RichText::new(format!("{} / {}", jint(r, "prompt_tokens"), jint(r, "completion_tokens"))).size(11.8).color(col.muted));
                        ui.label(RichText::new(format!("{:.4}", jf(r, "cost_usd"))).size(11.8).color(col.muted));
                        pill(ui, col, if ok { "成功" } else { "失败" }, if ok { col.ok() } else { col.bad() });
                        ui.label(RichText::new(trunc(jstr(r, "note"), 24)).size(11.5).color(col.muted)).on_hover_text(jstr(r, "note"));
                        ui.end_row();
                    }
                });
            }
        });
        if let Some(off) = pager(ui, col, self.hist_offset, 60, total) {
            self.hist_offset = off;
        }
        apply_ops(self, &ops);
    }

    // ---------- 签到中心 ----------
    fn view_checkin(&mut self, ui: &mut Ui, col: &Colors) {
        let ck = self.cached("checkin_status").unwrap_or(Value::Null);
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        ui.columns(4, |cols| {
            kpi(&mut cols[0], col, "站点 / 今日成功", &format!("{} / {}", group_num(jint(&ck, "sites")), group_num(jint(&ck, "ok_today"))), &format!("状态站点 {}", jint(&ck, "state_sites")), col.accent);
            kpi(&mut cols[1], col, "失败 / 运行中", &format!("{} / {}", jint(&ck, "failing"), if jbool(&ck, "running") { "是" } else { "否" }), &format!("降级 {}", if jbool(&ck, "degraded") { "是" } else { "否" }), col.warn());
            kpi(&mut cols[2], col, "今日入账", &format!("{:.2}", jf(&ck, "today_in")), &format!("普通余额 {:.2} · 大额 {:.2}", jf(&ck, "normal_balance"), jf(&ck, "big_balance")), col.ok());
            kpi(&mut cols[3], col, "估算 Token", &group_num((jf(&ck, "normal_tokens") + jf(&ck, "big_tokens")) as i64), &format!("大额站点 {}", jint(&ck, "big_count")), col.info());
        });
        ui.add_space(10.0);
        let mut q = self.q_sites.clone();
        let mut q_changed = false;
        let mut filter = self.sites_filter;
        let mut filter_changed = false;
        const FL: [&str; 6] = ["全部", "待签到", "跳过", "失败", "走网关", "大额"];
        ui.horizontal(|ui| {
            search_box(ui, col, "搜索站点名 / 域名…", &mut q, &mut q_changed);
            egui::ComboBox::from_id_salt("site_filter").selected_text(FL[filter.min(5)]).width(100.0).show_ui(ui, |ui| {
                for (i, f) in FL.iter().enumerate() {
                    if ui.selectable_value(&mut filter, i, *f).changed() {
                        filter_changed = true;
                    }
                }
            });
            if ui.button("立即签到").clicked() {
                ops.push(("/api/checkin/run".into(), Some(json!({"dry": false, "force": false, "only_names": [], "concurrency": 4})), "已触发签到任务".into()));
            }
            if ui.button("试运行").clicked() {
                ops.push(("/api/checkin/run".into(), Some(json!({"dry": true, "force": false, "only_names": [], "concurrency": 4})), "已触发试运行".into()));
            }
            if !data.is_null() {
                let dist = data.get("dist").cloned().unwrap_or(Value::Null);
                ui.label(RichText::new(format!("今日已签 {} · 待签 {} · 跳过 {} · 失败 {}", jint(&dist, "done"), jint(&dist, "todo"), jint(&dist, "skip"), jint(&dist, "fail"))).size(11.8).color(col.muted));
            }
        });
        if q_changed {
            self.q_sites = q;
            self.sites_offset = 0;
        }
        if filter_changed || filter != self.sites_filter {
            self.sites_filter = filter;
            self.sites_offset = 0;
        }
        ui.add_space(8.0);
        let total = jint(&data, "total").max(0) as usize;
        card(ui, col, |ui| {
            let rows = jarr(&data, "data");
            if rows.is_empty() {
                empty_hint(ui, col, data.is_null(), "没有匹配的签到站点");
            } else {
                egui::Grid::new("tbl_sites").num_columns(8).striped(true).spacing([12.0, 5.0]).show(ui, |ui| {
                    for h in ["站点", "类型", "账号", "今日", "余额", "估算Token", "最近运行", "状态"] {
                        ui.label(RichText::new(h).size(11.8).strong().color(col.muted));
                    }
                    ui.end_row();
                    for s in rows {
                        ui.label(RichText::new(trunc(jstr(s, "name"), 34)).size(12.2).color(col.ink)).on_hover_text(format!("{}\n{}", jstr(s, "name"), jstr(s, "msg")));
                        ui.label(RichText::new(jstr(s, "type")).size(11.8).color(col.muted));
                        ui.label(RichText::new(format!("{}", jint(s, "accounts"))).size(12.0).color(col.ink));
                        ui.label(RichText::new(format!("{:+.2}", jf(s, "today_in"))).size(12.0).color(if jf(s, "today_in") > 0.0 { col.ok() } else { col.muted }));
                        ui.label(RichText::new(format!("{:.2}", jf(s, "balance"))).size(12.0).color(col.ink));
                        ui.label(RichText::new(group_num(jf(s, "est_tokens") as i64)).size(12.0).color(col.muted));
                        ui.label(RichText::new(trunc(jstr(s, "last_run"), 19)).size(11.5).color(col.muted));
                        if jbool(s, "done_today") {
                            pill(ui, col, "已签", col.ok());
                        } else if jbool(s, "skip") {
                            pill(ui, col, "跳过", col.muted);
                        } else if !jbool(s, "ok") && !jstr(s, "msg").is_empty() && jstr(s, "last_run").is_empty() {
                            pill(ui, col, "未签", col.muted);
                        } else if jstr(s, "msg").contains("失败") {
                            pill(ui, col, "失败", col.bad());
                        } else {
                            pill(ui, col, "待签", col.warn());
                        }
                        ui.end_row();
                    }
                });
            }
        });
        if let Some(off) = pager(ui, col, self.sites_offset, 100, total) {
            self.sites_offset = off;
        }
        apply_ops(self, &ops);
    }

    // ---------- 代理出口池 ----------
    fn view_pool(&mut self, ui: &mut Ui, col: &Colors) {
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        if data.is_null() {
            empty_hint(ui, col, true, "暂无数据");
            return;
        }
        let stats = data.get("stats").cloned().unwrap_or(Value::Null);
        ui.columns(5, |cols| {
            kpi(&mut cols[0], col, "代理总数", &group_num(jint(&stats, "total")), "全部来源", col.ink);
            kpi(&mut cols[1], col, "存活", &group_num(jint(&stats, "alive")), "最近验证通过", col.ok());
            kpi(&mut cols[2], col, "国内出口", &group_num(jint(&stats, "cn")), "CN", col.accent);
            kpi(&mut cols[3], col, "海外出口", &group_num(jint(&stats, "foreign")), &format!("未知地区 {}", jint(&stats, "unknown_region")), col.info());
            let schemes = data.get("schemes").cloned().unwrap_or(Value::Null);
            kpi(&mut cols[4], col, "协议分布", &format!("{} / {}", jint(&schemes, "http"), jint(&schemes, "socks")), "HTTP / SOCKS", col.muted);
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let scope = jstr(&data, "scope");
            ui.label(RichText::new("代理范围").size(12.0).color(col.muted));
            for (id, label) in [("cn", "国内"), ("foreign", "海外"), ("all", "全部"), ("off", "关闭")] {
                if ui.selectable_label(scope == id, label).clicked() && scope != id {
                    ops.push(("/api/proxy/scope".into(), Some(json!({"scope": id})), format!("代理范围已切换为 {label}")));
                }
            }
            ui.add_space(12.0);
            if ui.button("刷新代理池").clicked() {
                ops.push(("/api/proxy/refresh".into(), Some(json!({"verify": false, "limit": 0})), "已触发代理池刷新".into()));
            }
            if ui.button("验证存活").clicked() {
                ops.push(("/api/proxy/refresh".into(), Some(json!({"verify": true, "limit": 0})), "已触发存活验证".into()));
            }
            if ui.button("全部换新出口").clicked() {
                ops.push(("/api/proxy/rebind".into(), Some(json!({"account": null})), "已触发全部换新出口".into()));
            }
        });
        ui.add_space(8.0);
        ui.columns(2, |cols| {
            card(&mut cols[0], col, |ui| {
                card_title(ui, col, "国家 / 地区分布", &format!("刷新 {} · 验证 {}", ago(jint(&stats, "last_refresh")), ago(jint(&stats, "last_verify"))));
                let countries = jarr(&stats, "countries");
                if countries.is_empty() {
                    empty_hint(ui, col, false, "暂无国家分布");
                } else {
                    egui::Grid::new("tbl_countries").num_columns(3).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                        for c in countries.iter().take(24) {
                            ui.label(RichText::new(jstr(c, "code")).size(12.2).strong().color(col.ink).monospace());
                            ui.label(RichText::new(group_num(jint(c, "n"))).size(12.0).color(col.ink));
                            let maxn = countries.iter().map(|x| jint(x, "n")).max().unwrap_or(1).max(1) as f32;
                            let w = (jint(c, "n") as f32 / maxn * 140.0).max(2.0);
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(150.0, 10.0), Sense::hover());
                            ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(w, rect.height())), CornerRadius::same(2), col.accent);
                            ui.end_row();
                        }
                    });
                }
            });
            card(&mut cols[1], col, |ui| {
                card_title(ui, col, "出口样本", "最近 60 条");
                let samples = jarr(&data, "samples");
                if samples.is_empty() {
                    empty_hint(ui, col, false, "暂无样本");
                } else {
                    egui::Grid::new("tbl_samples").num_columns(5).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                        for h in ["出口", "地区", "国家", "延迟", "状态"] {
                            ui.label(RichText::new(h).size(11.6).strong().color(col.muted));
                        }
                        ui.end_row();
                        for s in samples.iter().take(30) {
                            ui.label(RichText::new(trunc(jstr(s, "url"), 36)).size(11.5).color(col.ink).monospace());
                            ui.label(RichText::new(jstr(s, "region")).size(11.6).color(col.muted));
                            ui.label(RichText::new(jstr(s, "country")).size(11.6).color(col.muted));
                            ui.label(RichText::new(format!("{} ms", jint(s, "latency_ms"))).size(11.6).color(col.ink));
                            if jint(s, "ok") > 0 {
                                pill(ui, col, "可用", col.ok());
                            } else {
                                pill(ui, col, "异常", col.bad());
                            }
                            ui.end_row();
                        }
                    });
                }
            });
        });
        apply_ops(self, &ops);
    }

    // ---------- 生态与账本 ----------
    fn view_ecosystem(&mut self, ui: &mut Ui, col: &Colors) {
        let ledger = self.cached(self.view.id()).unwrap_or(Value::Null);
        let https = self.cached("https").unwrap_or(Value::Null);
        let sys = self.cached("sys").unwrap_or(Value::Null);
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        let ov = ledger.get("overview").cloned().unwrap_or(Value::Null);
        ui.columns(4, |cols| {
            kpi(&mut cols[0], col, "账本请求", &group_num(jint(&ov, "requests")), &format!("成功率 {:.1}%", jf(&ov, "ok_rate") * 100.0), col.accent);
            kpi(&mut cols[1], col, "成本(USD)", &format!("${:.4}", jf(&ov, "cost_usd")), &format!("≈ ¥{:.4} · 汇率 {}", jf(&ov, "cost_cny"), jf(&ledger, "usd_cny_rate")), col.ink);
            kpi(&mut cols[2], col, "Token 用量", &group_num(jint(&ov, "prompt_tokens") + jint(&ov, "completion_tokens")), &format!("输入 {} · 输出 {}", group_num(jint(&ov, "prompt_tokens")), group_num(jint(&ov, "completion_tokens"))), col.info());
            kpi(&mut cols[3], col, "平均首字", &format!("{} ms", jint(&ov, "avg_ttft_ms")), &format!("账本{}", if jbool(&ledger, "enabled") { "已开启" } else { "未开启" }), col.ok());
        });
        ui.add_space(10.0);
        ui.columns(2, |cols| {
            card(&mut cols[0], col, |ui| {
                card_title(ui, col, "价格表", &format!("共 {} 条", jint(&ledger, "pricing_total")));
                let pricing = jarr(&ledger, "pricing");
                if pricing.is_empty() {
                    empty_hint(ui, col, ledger.is_null(), "暂无价格数据");
                } else {
                    egui::Grid::new("tbl_pricing").num_columns(4).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                        for h in ["模型", "输入/1M", "输出/1M", "缓存读/1M"] {
                            ui.label(RichText::new(h).size(11.6).strong().color(col.muted));
                        }
                        ui.end_row();
                        for p in pricing.iter().take(40) {
                            ui.label(RichText::new(trunc(jstr(p, "id"), 38)).size(11.8).color(col.ink).monospace());
                            ui.label(RichText::new(format!("${:.3}", jf(p, "input_per_1m"))).size(11.8).color(col.muted));
                            ui.label(RichText::new(format!("${:.3}", jf(p, "output_per_1m"))).size(11.8).color(col.muted));
                            ui.label(RichText::new(format!("${:.3}", jf(p, "cache_read_per_1m"))).size(11.8).color(col.muted));
                            ui.end_row();
                        }
                    });
                }
            });
            card(&mut cols[1], col, |ui| {
                card_title(ui, col, "HTTPS 抓包与信任", "本地 CA");
                let st = https.get("status").cloned().unwrap_or(Value::Null);
                let running = jbool(&st, "running");
                ui.horizontal(|ui| {
                    pill(ui, col, if running { "运行中" } else { "未启动" }, if running { col.ok() } else { col.muted });
                    ui.label(RichText::new(format!("监听 {}", jstr(&st, "bind"))).size(12.0).color(col.ink).monospace());
                    if ui.button(if running { "停止" } else { "启动" }).clicked() {
                        ops.push(("/api/https".into(), Some(json!({"enabled": !running, "bind": null})), if running { "HTTPS 已停止".into() } else { "HTTPS 已启动".into() }));
                    }
                });
                ui.add_space(4.0);
                egui::Grid::new("eco_https").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                    kv(ui, col, "CA 证书", jstr(&st, "ca_cert_path"));
                    ui.end_row();
                    kv(ui, col, "CA 已安装", if jbool(&st, "ca_installed") { "是" } else { "否" });
                    ui.end_row();
                    kv(ui, col, "抓包", &format!("{} · 已捕获 {}", if jbool(&st, "capture_enabled") { "开" } else { "关" }, jint(&st, "captured_count")));
                    ui.end_row();
                });
                ui.add_space(8.0);
                card_title(ui, col, "系统状态", "");
                egui::Grid::new("eco_sys").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                    kv(ui, col, "版本", jstr(&sys, "version"));
                    ui.end_row();
                    kv(ui, col, "开机自启", if jbool(&sys, "autostart") { "已开启" } else { "未开启" });
                    ui.end_row();
                    kv(ui, col, "防休眠", if jbool(&sys, "awake") { "已开启" } else { "未开启" });
                    ui.end_row();
                });
                ui.add_space(8.0);
                card_title(ui, col, "按来源统计", "");
                let byp = jarr(&ledger, "by_provider");
                if byp.is_empty() {
                    empty_hint(ui, col, false, "暂无用量");
                } else {
                    egui::Grid::new("tbl_byp").num_columns(3).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                        for p in byp.iter().take(16) {
                            ui.label(RichText::new(trunc(jstr(p, "provider").to_string().as_str(), 24)).size(12.0).color(col.ink));
                            ui.label(RichText::new(format!("{} 次", jint(p, "requests"))).size(11.8).color(col.muted));
                            ui.label(RichText::new(format!("${:.4}", jf(p, "cost_usd"))).size(11.8).color(col.muted));
                            ui.end_row();
                        }
                    });
                }
            });
        });
        apply_ops(self, &ops);
    }

    // ---------- 插件市场 ----------
    fn view_plugins(&mut self, ui: &mut Ui, col: &Colors) {
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        let mut q = self.q_market.clone();
        let mut q_changed = false;
        let mut tab = self.market_tab;
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        let status = data.get("status").cloned().unwrap_or(Value::Null);
        ui.horizontal(|ui| {
            if ui.selectable_label(tab == 0, format!("已安装（{}）", jarr(&data, "installed").len())).clicked() {
                tab = 0;
            }
            if ui.selectable_label(tab == 1, format!("插件市场（{}）", jarr(&data, "plugins").len())).clicked() {
                tab = 1;
            }
            search_box(ui, col, "搜索插件…", &mut q, &mut q_changed);
            pill(ui, col, if jbool(&status, "enabled") { "运行时已启用" } else { "运行时未启用" }, if jbool(&status, "enabled") { col.ok() } else { col.warn() });
            ui.label(RichText::new(format!("运行时 {} · worker {}", jstr(&status, "runtime"), if jbool(&status, "worker_alive") { "存活" } else { "未启动" })).size(11.8).color(col.muted));
        });
        ui.add_space(8.0);
        if q_changed {
            self.q_market = q;
        }
        if tab != self.market_tab {
            self.market_tab = tab;
            self.market_show = 60;
        }
        let needle = self.q_market.trim().to_lowercase();
        let mut show_more = false;
        card(ui, col, |ui| {
            if data.is_null() {
                empty_hint(ui, col, true, "暂无数据");
                return;
            }
            if self.market_tab == 0 {
                let list: Vec<&Value> = jarr(&data, "installed")
                    .iter()
                    .filter(|p| needle.is_empty() || jstr(p, "package").to_lowercase().contains(&needle) || jstr(p, "name").to_lowercase().contains(&needle))
                    .collect();
                if list.is_empty() {
                    empty_hint(ui, col, false, "暂无已安装插件");
                }
                for p in list {
                    let pkg = jstr(p, "package").to_string();
                    let on = jbool(p, "enabled");
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(jstr(p, "name")).size(12.8).strong().color(col.ink));
                        ui.label(RichText::new(format!("{} · v{}", jstr(p, "kind"), jstr(p, "version"))).size(11.4).color(col.muted));
                        if on {
                            pill(ui, col, "已启用", col.ok());
                        } else {
                            pill(ui, col, "已停用", col.muted);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("卸载").clicked() {
                                ops.push(("/api/plugins/market/uninstall".into(), Some(json!({"package": pkg})), format!("已卸载 {}", pkg)));
                            }
                            if ui.button(if on { "停用" } else { "启用" }).clicked() {
                                ops.push(("/api/plugins/market/toggle".into(), Some(json!({"package": pkg, "enabled": !on})), if on { "插件已停用".into() } else { "插件已启用".into() }));
                            }
                        });
                    });
                    ui.label(RichText::new(trunc(jstr(p, "description"), 140)).size(11.6).color(col.muted));
                    ui.add_space(4.0);
                    ui.separator();
                }
            } else {
                let list: Vec<&Value> = jarr(&data, "plugins")
                    .iter()
                    .filter(|p| {
                        needle.is_empty()
                            || jstr(p, "package").to_lowercase().contains(&needle)
                            || jstr(p, "name").to_lowercase().contains(&needle)
                            || jstr(p, "summary_zh").to_lowercase().contains(&needle)
                    })
                    .collect();
                let installed: Vec<String> = jarr(&data, "installed").iter().map(|p| jstr(p, "package").to_string()).collect();
                let shown = list.len().min(self.market_show);
                if list.is_empty() {
                    empty_hint(ui, col, false, "没有匹配的插件");
                }
                for p in list.iter().take(shown) {
                    let pkg = jstr(p, "package").to_string();
                    let has = installed.iter().any(|x| x == &pkg);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(jstr(p, "name")).size(12.8).strong().color(col.ink));
                        ui.label(RichText::new(format!("{} · {}", jstr(p, "kind"), pkg)).size(11.4).color(col.muted).monospace());
                        if jbool(p, "community") {
                            pill(ui, col, "社区", col.info());
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if has {
                                pill(ui, col, "已安装", col.ok());
                            } else if jbool(p, "installable") && ui.button("安装").clicked() {
                                ops.push(("/api/plugins/market/install".into(), Some(json!({"package": pkg})), format!("已安装 {}", pkg)));
                            }
                        });
                    });
                    let sum = if jstr(p, "summary_zh").is_empty() { jstr(p, "summary_en") } else { jstr(p, "summary_zh") };
                    ui.label(RichText::new(trunc(sum, 150)).size(11.6).color(col.muted));
                    ui.add_space(4.0);
                    ui.separator();
                }
                if shown < list.len()
                    && ui
                        .button(format!("显示更多（还有 {} 个）", list.len() - shown))
                        .clicked()
                {
                    show_more = true;
                }
            }
        });
        if show_more {
            self.market_show += 80;
        }
        apply_ops(self, &ops);
    }

    // ---------- 设置与调试 ----------
    fn view_settings(&mut self, ui: &mut Ui, col: &Colors) {
        let stats = self.cached("stats").unwrap_or(Value::Null);
        let settings = stats.get("settings").cloned().unwrap_or(Value::Null);
        let sys = self.cached("sys").unwrap_or(Value::Null);
        let keys = self.cached("keys").unwrap_or(Value::Null);
        let target = self.cached("target").unwrap_or(Value::Null);
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        if !self.target_dirty {
            let t = jint(&target, "pool_cn_target");
            if t > 0 {
                self.target_in = t.to_string();
            }
        }
        // 外观
        card(ui, col, |ui| {
            card_title(ui, col, "外观主题", "8 套配色，点击即切换并记住");
            ui.horizontal_wrapped(|ui| {
                for (i, t) in theme::THEMES.iter().enumerate() {
                    if ui.selectable_label(self.theme_idx == i, t.label).clicked() {
                        self.theme_idx = i;
                        theme::apply(&self.ctx, i);
                        save_prefs(t.id, self.view.id());
                    }
                }
            });
        });
        ui.add_space(10.0);
        ui.columns(2, |cols| {
            // 路由与出口
            card(&mut cols[0], col, |ui| {
                card_title(ui, col, "路由与出口", "实时生效");
                let pool = jstr(&settings, "balance_pool").to_string();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("号池选择").size(12.5).color(col.ink));
                    for (id, label) in [("all", "全部"), ("fast", "快速"), ("slow", "慢速")] {
                        if ui.selectable_label(pool == id, label).clicked() && pool != id {
                            ops.push(("/api/settings/pool".into(), Some(json!({"pool": id})), format!("号池已切换为 {label}")));
                        }
                    }
                });
                let mode = jstr(&settings, "balance_mode").to_string();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("均衡模式").size(12.5).color(col.ink));
                    for (id, label) in [("model", "按模型"), ("global", "全局")] {
                        if ui.selectable_label(mode == id, label).clicked() && mode != id {
                            ops.push(("/api/settings/balance".into(), Some(json!({"mode": id})), format!("均衡模式已切换为 {label}")));
                        }
                    }
                });
                let scope = jstr(&settings, "proxy_scope").to_string();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("代理范围").size(12.5).color(col.ink));
                    for (id, label) in [("cn", "国内"), ("foreign", "海外"), ("all", "全部"), ("off", "关闭")] {
                        if ui.selectable_label(scope == id, label).clicked() && scope != id {
                            ops.push(("/api/proxy/scope".into(), Some(json!({"scope": id})), format!("代理范围已切换为 {label}")));
                        }
                    }
                });
                let mut wildcard = jbool(&settings, "wildcard_fallback");
                if ui.checkbox(&mut wildcard, "通配模型回退").changed() {
                    ops.push(("/api/settings/wildcard".into(), Some(json!({"on": wildcard})), if wildcard { "已开启通配回退".into() } else { "已关闭通配回退".into() }));
                }
                let mut masking = jbool(&settings, "privacy_masking");
                if ui.checkbox(&mut masking, "隐私伪装（请求头指纹）").changed() {
                    ops.push(("/api/settings/masking".into(), Some(json!({"on": masking})), if masking { "已开启隐私伪装".into() } else { "已关闭隐私伪装".into() }));
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("国内出口目标数").size(12.5).color(col.ink));
                    let mut tin = self.target_in.clone();
                    let mut dirty = false;
                    if ui.add(egui::TextEdit::singleline(&mut tin).desired_width(70.0)).changed() {
                        self.target_in = tin.clone();
                        self.target_dirty = true;
                        dirty = true;
                    }
                    let _ = dirty;
                    if ui.button("保存").clicked() {
                        if let Ok(n) = self.target_in.trim().parse::<i64>() {
                            self.target_dirty = false;
                            ops.push(("/api/proxy/target".into(), Some(json!({"pool_cn_target": n})), format!("国内出口目标已设为 {n}")));
                        }
                    }
                });
            });
            // 系统
            card(&mut cols[1], col, |ui| {
                card_title(ui, col, "系统与启动", "当前进程");
                let mut autostart = jbool(&sys, "autostart");
                if ui.checkbox(&mut autostart, "开机自启（静默进托盘）").changed() {
                    ops.push(("/api/sys/autostart".into(), Some(json!({"enabled": autostart})), if autostart { "已开启开机自启".into() } else { "已关闭开机自启".into() }));
                }
                let mut awake = jbool(&sys, "awake");
                if ui.checkbox(&mut awake, "防止系统休眠").changed() {
                    ops.push(("/api/sys/awake".into(), Some(json!({"enabled": awake})), if awake { "已开启防休眠".into() } else { "已关闭防休眠".into() }));
                }
                ui.horizontal(|ui| {
                    if ui.button("重载配置").clicked() {
                        ops.push(("/api/reload".into(), None, "配置已重载".into()));
                    }
                    if ui.button("打开配置目录").clicked() {
                        crate::open_config_dir(&self.config_path);
                    }
                    if ui.button("切换配置文件…").clicked() {
                        // 文件选择 + 写 pending_config.txt，退出后重启进程加载新配置
                        if let Some(p) = crate::pick_config_file_dialog() {
                            match validate_config(&p) {
                                Ok(()) => {
                                    crate::write_pending_config(&p);
                                    self.save_geom();
                                    *self.restart.lock().unwrap() = true;
                                    self.quitting = true;
                                    self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                                Err(e) => {
                                    self.toast = Some((e, Instant::now()));
                                }
                            }
                        }
                    }
                });
                ui.add_space(4.0);
                egui::Grid::new("set_sys").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                    kv(ui, col, "当前配置", &self.config_path.display().to_string());
                    ui.end_row();
                    kv(ui, col, "内核地址", &self.base_url);
                    ui.end_row();
                    kv(ui, col, "入口密钥", if self.entry_key.is_empty() { "未设置（不校验）" } else { "已设置（Bearer）" });
                    ui.end_row();
                    kv(ui, col, "版本", self.version);
                    ui.end_row();
                    kv(ui, col, "隐私伪装统计", &format!("已处理 {} 次 · {} 项", jint(stats.get("masking").unwrap_or(&Value::Null), "masked_requests"), jint(stats.get("masking").unwrap_or(&Value::Null), "masked_items")));
                    ui.end_row();
                });
            });
        });
        ui.add_space(10.0);
        // API Keys
        card(ui, col, |ui| {
            card_title(ui, col, "子密钥（API Keys）", "供外部客户端接入网关");
            let rows = jarr(&keys, "data");
            if rows.is_empty() {
                empty_hint(ui, col, keys.is_null(), "还没有子密钥");
            } else {
                egui::Grid::new("tbl_keys").num_columns(6).striped(true).spacing([12.0, 5.0]).show(ui, |ui| {
                    for h in ["名称", "密钥", "今日/总请求", "限额", "状态", "操作"] {
                        ui.label(RichText::new(h).size(11.8).strong().color(col.muted));
                    }
                    ui.end_row();
                    for k in rows {
                        let id = jstr(k, "id").to_string();
                        let on = jbool(k, "enabled");
                        ui.label(RichText::new(jstr(k, "name")).size(12.2).color(col.ink));
                        ui.label(RichText::new(jstr(k, "masked")).size(11.8).color(col.muted).monospace());
                        ui.label(RichText::new(format!("{} / {}", jint(k, "used_today"), jint(k, "total_reqs"))).size(12.0).color(col.ink));
                        ui.label(RichText::new(if jint(k, "daily_limit") > 0 { jint(k, "daily_limit").to_string() } else { "不限".into() }).size(12.0).color(col.muted));
                        if on {
                            pill(ui, col, "启用", col.ok());
                        } else {
                            pill(ui, col, "停用", col.muted);
                        }
                        ui.horizontal(|ui| {
                            if ui.button(if on { "停用" } else { "启用" }).clicked() {
                                ops.push((format!("/api/keys/{}/toggle", enc(&id)), Some(json!({"enabled": !on})), if on { "子密钥已停用".into() } else { "子密钥已启用".into() }));
                            }
                            if ui.button("删除").clicked() {
                                self.api.delete(&format!("/api/keys/{}", enc(&id)), Some("子密钥已删除".into()), vec!["stats", "series", "view"]);
                            }
                        });
                        ui.end_row();
                    }
                });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let mut name = self.new_key_name.clone();
                let mut limit = self.new_key_limit.clone();
                ui.label(RichText::new("新建：").size(12.2).color(col.muted));
                if ui.add(egui::TextEdit::singleline(&mut name).hint_text("名称").desired_width(130.0)).changed() {
                    self.new_key_name = name.clone();
                }
                if ui.add(egui::TextEdit::singleline(&mut limit).hint_text("每日限额(可选)").desired_width(130.0)).changed() {
                    self.new_key_limit = limit.clone();
                }
                if ui.button("创建子密钥").clicked() {
                    if self.new_key_name.trim().is_empty() {
                        self.toast = Some(("请填写子密钥名称".into(), Instant::now()));
                    } else {
                        let lim = self.new_key_limit.trim().parse::<u64>().unwrap_or(0);
                        ops.push((
                            "/api/keys/new".into(),
                            Some(json!({"name": self.new_key_name.trim(), "allowed_groups": [], "allowed_models": [], "daily_limit": lim, "ttl_hours": null})),
                            "子密钥已创建".into(),
                        ));
                        self.new_key_name.clear();
                        self.new_key_limit.clear();
                    }
                }
            });
        });
        apply_ops(self, &ops);
    }
}

/// 校验用户挑选的配置文件是否像 gateway_config.json。
fn validate_config(p: &std::path::Path) -> Result<(), String> {
    if !p.is_file() {
        return Err("配置文件不存在".into());
    }
    let data = std::fs::read(p).map_err(|e| format!("读取失败：{e}"))?;
    let v: Value = serde_json::from_slice(&data).map_err(|e| format!("不是合法 JSON，可能选错了文件：{e}"))?;
    if v.get("groups").is_none() {
        return Err("文件里没有 groups 字段，看起来不是 gateway_config.json".into());
    }
    Ok(())
}
