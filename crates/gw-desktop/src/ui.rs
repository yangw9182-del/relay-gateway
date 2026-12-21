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

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, Painter, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use serde_json::{json, Value};

use crate::api::{decode_icon, Api, Event};
use crate::paint::{self as pt, fmt_compact, fmt_dur, fmt_hm, fmt_int, Grads, Icon};
use crate::theme::{self, Colors, Tone};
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

/// §4.438：进行中的反代登录流程（OAuth 浏览器 / 设备码）。
#[derive(Clone, Default)]
struct SubFlow {
    flow_id: String,
    provider: String,
    provider_name: String,
    mode: String,
    status: String,
    auth_url: String,
    user_code: String,
    verification_uri: String,
    error: String,
    account_label: String,
    callback_in: String,
}

/// §4.438：手动粘贴 Token 导入表单。
#[derive(Clone, Default)]
struct SubTokenForm {
    access_token: String,
    refresh_token: String,
    label: String,
    user_id: String,
    enterprise_id: String,
    domain: String,
    project_id: String,
    base_url_override: String,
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
    // —— §4.437 复刻界面状态 ——
    series_min: u64,
    always_on_top: bool,
    top_search: String,
    top_search_id: egui::Id,
    grads: Grads,
    // —— §4.438 登录反代 / 插件选项 ——
    sub_flow: Option<SubFlow>,
    sub_flow_poll: Instant,
    sub_token_pkg: Option<(String, String)>,
    sub_token: SubTokenForm,
    sub_confirm: Option<(String, String)>,
    opt_pkg: Option<String>,
    opt_text: String,
    opt_err: Option<String>,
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
        let grads = Grads::build(&ctx, &Colors::from(&theme::THEMES[theme_idx % theme::THEMES.len()]));
        let top_search_id = egui::Id::new("rg_top_search");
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
            series_min: 30,
            always_on_top: false,
            top_search: String::new(),
            top_search_id,
            grads,
            sub_flow: None,
            sub_flow_poll: now,
            sub_token_pkg: None,
            sub_token: SubTokenForm::default(),
            sub_confirm: None,
            opt_pkg: None,
            opt_text: String::new(),
            opt_err: None,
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
            ("series".to_string(), format!("/api/series?minutes={}", self.series_min), 5.0),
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
            View::Overview => {
                v.push(("checkin_status".into(), "/api/checkin/status".into(), 10.0));
            }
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
                    if key == "sub_flow" {
                        // §4.438：登录流程轮询结果（不写入缓存，直接驱动流程状态）
                        if let Some(fl) = v.get("flow") {
                            self.update_sub_flow(fl);
                        }
                        continue;
                    }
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
                    body,
                } => {
                    if ok {
                        let mut shown = toast;
                        if let Some(b) = &body {
                            if key.starts_with("POST /api/subs/") && key.ends_with("/login") {
                                if let Some(fl) = b.get("flow") {
                                    self.start_sub_flow(fl);
                                }
                                shown = None;
                            } else if key.starts_with("POST /api/subs/login/") {
                                if let Some(fl) = b.get("flow") {
                                    self.update_sub_flow(fl);
                                }
                                shown = None;
                            } else if key.ends_with("/import-local") {
                                let n = jint(b, "imported");
                                shown = Some(format!("从本机导入 {n} 个账号并自动启用"));
                            } else if key.starts_with("POST /api/subs/") && key.ends_with("/checkin") {
                                if let Some(sm) = b.get("summary") {
                                    shown = Some(format!(
                                        "签到完成：成功 {} · 已签 {} · 失败 {}",
                                        jint(sm, "success"),
                                        jint(sm, "already"),
                                        jint(sm, "fail")
                                    ));
                                }
                            }
                        }
                        if let Some(t) = shown {
                            if !t.is_empty() {
                                self.toast = Some((t, now));
                            }
                        }
                        for k in after {
                            match k.as_str() {
                                "stats" => {
                                    self.api.get_force("stats", "/api/stats?lite=1");
                                }
                                "series" => {
                                    let path = format!("/api/series?minutes={}", self.series_min);
                                    self.api.get_force("series", &path);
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
                        // 登录流程启动失败：清理等待状态并提示后端返回的具体原因
                        if key.starts_with("POST /api/subs/") && key.ends_with("/login") {
                            self.sub_flow = None;
                        }
                        self.toast = Some((
                            format!("操作失败：{}", err.unwrap_or_else(|| "未知错误".into())),
                            now,
                        ));
                    }
                }
            }
        }
    }

    /// §4.438：把后端返回的 flow JSON 写入进行中流程，必要时打开浏览器。
    fn start_sub_flow(&mut self, fl: &Value) {
        let pid = jstr(fl, "provider").to_string();
        let f = SubFlow {
            flow_id: jstr(fl, "flow_id").to_string(),
            provider_name: self.sub_provider_name(&pid),
            provider: pid,
            mode: jstr(fl, "mode").to_string(),
            status: jstr(fl, "status").to_string(),
            auth_url: jstr(fl, "auth_url").to_string(),
            user_code: jstr(fl, "user_code").to_string(),
            verification_uri: jstr(fl, "verification_uri").to_string(),
            error: jstr(fl, "error").to_string(),
            account_label: jstr(fl, "account_label").to_string(),
            callback_in: String::new(),
        };
        if !f.auth_url.is_empty() {
            let _ = crate::open_external(&f.auth_url);
        }
        if f.status == "done" {
            self.update_sub_flow(fl);
            return;
        }
        self.sub_flow_poll = Instant::now() - Duration::from_secs(5);
        self.sub_flow = Some(f);
    }

    /// §4.438：更新进行中流程；done 自动关闭并刷新视图，error 保留卡片展示原因。
    fn update_sub_flow(&mut self, fl: &Value) {
        let status = jstr(fl, "status").to_string();
        let mut provider_name = String::new();
        let mut mode = String::new();
        if let Some(cur) = self.sub_flow.as_mut() {
            let fid = jstr(fl, "flow_id");
            if !fid.is_empty() && !cur.flow_id.is_empty() && cur.flow_id != fid {
                return;
            }
            if !status.is_empty() {
                cur.status = status.clone();
            }
            if !jstr(fl, "error").is_empty() {
                cur.error = jstr(fl, "error").to_string();
            }
            if !jstr(fl, "account_label").is_empty() {
                cur.account_label = jstr(fl, "account_label").to_string();
            }
            if !jstr(fl, "auth_url").is_empty() {
                cur.auth_url = jstr(fl, "auth_url").to_string();
            }
            if !jstr(fl, "user_code").is_empty() {
                cur.user_code = jstr(fl, "user_code").to_string();
            }
            provider_name = cur.provider_name.clone();
            mode = cur.mode.clone();
        }
        let now = Instant::now();
        if status == "done" {
            let label = jstr(fl, "account_label").to_string();
            let who = if label.is_empty() { provider_name } else { label };
            self.toast = Some((format!("已登录并启用：{who}"), now));
            self.sub_flow = None;
            self.fail_at.remove("subscriptions");
            self.api.get_force("subscriptions", "/api/subs");
            self.api.get_force("stats", "/api/stats?lite=1");
        } else if status == "error" {
            let e = jstr(fl, "error").to_string();
            let msg = if e.is_empty() { "未知错误".to_string() } else { e };
            let _ = mode;
            self.toast = Some((format!("登录失败：{msg}"), now));
        }
    }

    /// §4.438：从已缓存的 /api/subs 里找 provider 显示名。
    fn sub_provider_name(&self, id: &str) -> String {
        if let Some(d) = self.cache.get("subscriptions") {
            if let Some(p) = jarr(d, "providers").iter().find(|p| jstr(p, "id") == id) {
                let n = jstr(p, "name");
                if !n.is_empty() {
                    return n.to_string();
                }
            }
        }
        id.to_string()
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
        self.grads = Grads::build(&self.ctx, &self.col());
        save_prefs(theme::THEMES[self.theme_idx].id, self.view.id());
        self.ctx.request_repaint();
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
        let rect = ui.max_rect();
        let p = ui.painter().clone();
        let dark = col.dark;
        let h = rect.height();
        // 背景 + 底部发丝线 + 柔和落影
        p.rect_filled(rect, CornerRadius::ZERO, pt::title_bg(col));
        let hl = pt::hairline(col);
        p.hline(rect.x_range(), rect.max.y - 0.5, Stroke::new(1.0, hl));
        let _ = h;
        // 空余区域可拖拽 / 双击最大化
        let drag_resp = ui.interact(rect, egui::Id::new("rg_topbar_drag"), Sense::click_and_drag());
        if drag_resp.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag_resp.double_clicked() {
            let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
        }
        let cy = rect.center().y;
        let mut toast: Option<String> = None;
        let mut cycle_theme = false;
        let mut force_refresh = false;
        let mut goto: Option<View> = None;
        let mut toggle_top = false;
        let mut close_win = false;
        let mut toggle_max = false;
        // ---- 左：Logo + 标题 + 接口地址胶囊 ----
        let logo = Rect::from_min_size(Pos2::new(rect.min.x + 19.0, cy - 12.0), Vec2::splat(24.0));
        pt::shadow(&p, logo, 8, [0, 1], 4, Color32::from_rgba_unmultiplied(15, 23, 42, 60));
        pt::paint_tex(&p, &self.grads.logo, logo, 8, Stroke::NONE);
        pt::icon(&p, Rect::from_center_size(logo.center(), Vec2::splat(15.0)), Icon::Activity, Color32::WHITE, 1.7);
        pt::tl(&p, "Relay Gateway", logo.max.x + 10.0, cy, 13.5, true, col.ink);
        let ep = format!("http://{}/v1", self.listen);
        let ep_font = FontId::monospace(11.0);
        let ep_w = pt::tw(&p, &self.listen, &ep_font);
        let title_w = pt::tw(&p, "Relay Gateway", &pt::bold_font(13.5));
        let pill_x = logo.max.x + 10.0 + title_w + 14.0;
        let pill_h = 22.0;
        let pill_w = 10.0 + 6.0 + 6.0 + ep_w + 6.0 + 12.0 + 10.0;
        let pill = Rect::from_min_size(Pos2::new(pill_x, cy - pill_h / 2.0), Vec2::new(pill_w, pill_h));
        let pill_fill = if dark { col.elevated } else { Color32::from_rgb(248, 250, 252) };
        pt::boxed(&p, pill, 11, pill_fill, Stroke::new(1.0, pt::a(col.border, 0.85)));
        let r = ui.interact(pill, egui::Id::new("rg_top_endpoint"), Sense::click());
        if r.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            p.rect(pill, CornerRadius::same(11), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.accent, 0.45)), StrokeKind::Inside);
        }
        let dot_c = Pos2::new(pill.min.x + 13.0, cy);
        p.circle_filled(dot_c, 5.5, pt::a(Tone::Green.c500(), 0.18));
        p.circle_filled(dot_c, 3.0, Tone::Green.c500());
        pt::tmono_l(&p, &self.listen, dot_c.x + 9.0, cy, 11.0, col.ink);
        let copy_x = pill.max.x - 16.0;
        pt::icon(&p, Rect::from_center_size(Pos2::new(copy_x, cy), Vec2::splat(12.0)), Icon::Copy, col.muted, 1.2);
        if r.clicked() {
            ui.ctx().copy_text(ep.clone());
            toast = Some(format!("已复制接口地址 {ep}"));
        }
        // ---- 右：窗口按钮 + 工具按钮 + 搜索框 ----
        let mut x = rect.max.x;
        let ctrl_w = 36.0;
        let ctrl_h = 30.0;
        // 关闭
        let xr = Rect::from_min_size(Pos2::new(x - ctrl_w, cy - ctrl_h / 2.0), Vec2::new(ctrl_w, ctrl_h));
        let rx = ui.interact(xr, egui::Id::new("rg_win_close"), Sense::click());
        if rx.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            p.rect_filled(xr, CornerRadius::same(7), Tone::Rose.c500());
            pt::icon(&p, Rect::from_center_size(xr.center(), Vec2::splat(13.0)), Icon::X, Color32::WHITE, 1.5);
        } else {
            pt::icon(&p, Rect::from_center_size(xr.center(), Vec2::splat(13.0)), Icon::X, col.muted, 1.5);
        }
        if rx.clicked() {
            close_win = true;
        }
        x -= ctrl_w;
        // 最大化
        let xmr = Rect::from_min_size(Pos2::new(x - ctrl_w, cy - ctrl_h / 2.0), Vec2::new(ctrl_w, ctrl_h));
        let rxm = ui.interact(xmr, egui::Id::new("rg_win_max"), Sense::click());
        if rxm.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            p.rect_filled(xmr, CornerRadius::same(7), col.soft(16));
        }
        pt::icon(&p, Rect::from_center_size(xmr.center(), Vec2::splat(12.0)), Icon::Square, col.muted, 1.4);
        if rxm.clicked() {
            toggle_max = true;
        }
        x -= ctrl_w;
        // 最小化到托盘
        let xnr = Rect::from_min_size(Pos2::new(x - ctrl_w, cy - ctrl_h / 2.0), Vec2::new(ctrl_w, ctrl_h));
        let rxn = ui.interact(xnr, egui::Id::new("rg_win_min"), Sense::click());
        if rxn.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            p.rect_filled(xnr, CornerRadius::same(7), col.soft(16));
        }
        pt::icon(&p, Rect::from_center_size(xnr.center(), Vec2::splat(13.0)), Icon::Minus, col.muted, 1.5);
        if rxn.clicked() {
            close_win = true;
        }
        x -= ctrl_w + 6.0;
        p.vline(x - 4.0, (cy - 9.0)..=(cy + 9.0), Stroke::new(1.0, hl));
        x -= 12.0;
        // 工具按钮（从右到左：置顶、密钥、主题、刷新、命令面板）
        macro_rules! icon_tool {
            ($x:expr, $id:expr, $ic:expr) => {{
                let r = Rect::from_min_size(Pos2::new($x - 29.0, cy - 14.5), Vec2::new(29.0, 29.0));
                let resp = ui.interact(r, egui::Id::new($id), Sense::click());
                let hov = resp.hovered();
                if hov {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    p.rect_filled(r, CornerRadius::same(8), col.soft(16));
                }
                pt::icon(&p, Rect::from_center_size(r.center(), Vec2::splat(15.0)), $ic, if hov { col.ink } else { col.muted }, 1.5);
                $x -= 29.0;
                resp.clicked()
            }};
        }
        if icon_tool!(x, "rg_tb_pip", Icon::Pip) {
            toggle_top = true;
        }
        x -= 2.0;
        if icon_tool!(x, "rg_tb_key", Icon::Key) {
            goto = Some(View::Settings);
        }
        x -= 2.0;
        // 主题按钮：Palette + 当前主题名
        let label = theme::THEMES[self.theme_idx % theme::THEMES.len()].label;
        let lf = pt::ui_font(11.5);
        let lw = pt::tw(&p, label, &lf);
        let tw_w = 8.0 + 15.0 + 5.0 + lw + 9.0;
        let tr = Rect::from_min_size(Pos2::new(x - tw_w, cy - 14.5), Vec2::new(tw_w, 29.0));
        let rt = ui.interact(tr, egui::Id::new("rg_tb_theme"), Sense::click());
        let hov = rt.hovered();
        if hov {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            p.rect_filled(tr, CornerRadius::same(8), col.soft(16));
        }
        pt::icon(&p, Rect::from_center_size(Pos2::new(tr.min.x + 15.5, cy), Vec2::splat(15.0)), Icon::Palette, if hov { col.ink } else { col.muted }, 1.5);
        pt::tl(&p, label, tr.min.x + 28.0, cy, 11.5, false, if hov { col.ink } else { col.muted });
        if rt.clicked() {
            cycle_theme = true;
        }
        x -= tw_w + 2.0;
        if icon_tool!(x, "rg_tb_refresh", Icon::Refresh) {
            force_refresh = true;
        }
        x -= 2.0;
        if icon_tool!(x, "rg_tb_cmd", Icon::Command) {
            toast = Some("命令面板：在左侧导航或搜索框快速定位站点 / 模型".into());
        }
        x -= 10.0;
        // 搜索框
        let sw = 224.0;
        let sr = Rect::from_min_size(Pos2::new(x - sw, cy - 14.5), Vec2::new(sw, 29.0));
        let search_fill = if dark { col.elevated } else { Color32::from_rgb(247, 249, 251) };
        let focused = ui.ctx().memory(|m| m.has_focus(self.top_search_id));
        let search_stroke = if focused { pt::a(pt::sky400(), 0.8) } else { pt::a(col.border, 0.85) };
        pt::boxed(&p, sr, 10, search_fill, Stroke::new(1.0, search_stroke));
        pt::icon(&p, Rect::from_center_size(Pos2::new(sr.min.x + 15.0, cy), Vec2::splat(13.0)), Icon::Search, col.muted, 1.4);
        let kbd = "Ctrl+K";
        let kf = FontId::monospace(10.0);
        let kw = pt::tw(&p, kbd, &kf) + 12.0;
        let kr = Rect::from_min_size(Pos2::new(sr.max.x - kw - 6.0, cy - 9.0), Vec2::new(kw, 18.0));
        pt::boxed(&p, kr, 5, col.surface, Stroke::new(1.0, pt::a(col.border, 0.9)));
        pt::tm(&p, kbd, kr.center().x, cy, 10.0, false, col.muted);
        let te_x = sr.min.x + 28.0;
        let te_w = kr.min.x - 6.0 - te_x;
        let te_rect = Rect::from_min_size(Pos2::new(te_x, cy - 11.0), Vec2::new(te_w.max(10.0), 22.0));
        let te = ui.put(
            te_rect,
            egui::TextEdit::singleline(&mut self.top_search)
                .id(self.top_search_id)
                .frame(egui::Frame::NONE)
                .font(pt::ui_font(11.5))
                .text_color(col.ink)
                .hint_text(RichText::new("快速定位站点 / 模型…").size(11.5).color(col.muted))
                .vertical_align(Align::Center),
        );
        let ctrl_k = ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::K));
        if ctrl_k {
            te.request_focus();
        }
        if te.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
            let target = top_search_target(&self.top_search);
            if let Some(v) = target {
                goto = Some(v);
            }
            self.top_search.clear();
        }
        // ---- 应用动作 ----
        if close_win {
            self.hide_window();
        }
        if toggle_max {
            let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
        }
        if toggle_top {
            self.always_on_top = !self.always_on_top;
            let lvl = if self.always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            };
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::WindowLevel(lvl));
            toast = Some(if self.always_on_top { "窗口已置顶".into() } else { "已取消置顶".into() });
        }
        if cycle_theme {
            self.cycle_theme();
        }
        if force_refresh {
            self.force_all();
            toast = Some("已刷新全部数据".into());
        }
        if let Some(v) = goto {
            self.set_view(v);
        }
        if let Some(t) = toast {
            self.toast = Some((t, Instant::now()));
        }
    }

    // ---------- 侧栏 ----------

    fn sidebar(&mut self, ui: &mut Ui, col: &Colors) {
        let rect = ui.max_rect();
        let p = ui.painter().clone();
        let dark = col.dark;
        p.rect_filled(rect, CornerRadius::ZERO, pt::side_bg(col));
        let hl = pt::hairline(col);
        p.vline(rect.max.x - 0.5, rect.y_range(), Stroke::new(1.0, hl));
        // 底部状态区的高度（固定贴底）
        let bottom_h = 194.0;
        let stats = self.cache.get("stats").cloned().unwrap_or(Value::Null);
        let totals = stats.get("totals").cloned().unwrap_or(Value::Null);
        let pool = stats.get("pool").cloned().unwrap_or(Value::Null);
        let ck = stats.get("checkin").cloned().unwrap_or(Value::Null);
        let req = stats.get("req").cloned().unwrap_or(Value::Null);
        let mut badges: [Option<String>; 13] = Default::default();
        if !stats.is_null() {
            badges[view_bid(View::Groups)] = Some(fmt_compact(jf(&totals, "groups_alive")));
            badges[view_bid(View::Accounts)] = Some(fmt_compact(jf(&totals, "accounts")));
            badges[view_bid(View::Models)] = Some(group_num(jint(&totals, "models")));
            badges[view_bid(View::Logs)] = Some(group_num(jint(&req, "ok") + jint(&req, "fail")));
            badges[view_bid(View::Checkin)] = Some(if jbool(&ck, "running") {
                "执行中".into()
            } else {
                group_num(jint(&ck, "ok_today"))
            });
            badges[view_bid(View::Pool)] = Some(group_num(jint(&pool, "alive")));
        }
        let muted_fg = if dark { col.muted } else { Color32::from_rgb(102, 102, 110) };
        let row_x = rect.min.x + 12.0;
        let row_w = rect.width() - 24.0;
        let row_h = ((rect.height() - bottom_h - 16.0 - 20.0 * 3.0 - 10.0 * 3.0) / 13.0 - 4.0).clamp(30.0, 36.0);
        let mut clicked: Option<View> = None;
        let y = rect.min.y + 14.0;
        let nav_bottom = rect.max.y - bottom_h;
        if y < nav_bottom {
            let nid = egui::Id::new("rg_nav_area");
            let area = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, nav_bottom));
            let mut off = ui.ctx().data(|d| d.get_temp::<f32>(nid)).unwrap_or(0.0);
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            let content_h = 14.0 + 20.0 * 3.0 + 10.0 * 3.0 + (row_h + 4.0) * 13.0 + 8.0;
            let min_off = -(content_h - area.height()).max(0.0);
            if ui.rect_contains_pointer(area) && scroll.abs() > 0.0 {
                off = (off + scroll).clamp(min_off, 0.0);
            }
            ui.ctx().data_mut(|d| d.insert_temp(nid, off));
            let clip = p.with_clip_rect(area);
            let mut yy = y + off;
            for (gi, (group, views)) in SIDEBAR.iter().enumerate() {
                clip.rect_filled(Rect::from_min_size(Pos2::new(row_x + 4.0, yy + 1.5), Vec2::new(2.0, 9.0)), CornerRadius::same(1), pt::a(pt::sky500(), 0.38));
                pt::tl(&clip, group, row_x + 12.0, yy + 6.0, 10.5, true, muted_fg);
                yy += 20.0;
                for v in *views {
                    let sel = self.view == *v;
                    let row = Rect::from_min_size(Pos2::new(row_x, yy), Vec2::new(row_w, row_h));
                    let resp = ui.interact(row, egui::Id::new(("rg_nav", gi, v.id())), Sense::click());
                    let hov = resp.hovered() && ui.rect_contains_pointer(area);
                    if hov {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if sel {
                        pt::shadow(&clip, row, 10, [0, 1], 4, pt::a(pt::sky500(), if dark { 0.25 } else { 0.14 }));
                        pt::paint_tex(&clip, &self.grads.active, row, 10, Stroke::new(1.0, pt::a(pt::sky400(), if dark { 0.35 } else { 0.42 })));
                        let bar = Rect::from_min_size(Pos2::new(row.min.x, row.min.y + 8.0), Vec2::new(3.0, row.height() - 16.0));
                        clip.rect_filled(bar, CornerRadius::same(2), pt::sky400());
                    } else if hov {
                        clip.rect_filled(row, CornerRadius::same(10), col.soft(if dark { 18 } else { 12 }));
                    }
                    let fg = if sel || hov { col.ink } else { muted_fg };
                    let ic_c = if sel {
                        if dark {
                            pt::sky400()
                        } else {
                            pt::sky700()
                        }
                    } else {
                        muted_fg
                    };
                    pt::icon(&clip, Rect::from_center_size(Pos2::new(row.min.x + 21.0, row.center().y), Vec2::splat(16.0)), nav_icon(*v), ic_c, 1.55);
                    pt::tl(&clip, v.label(), row.min.x + 38.0, row.center().y, 13.0, sel, fg);
                    if let Some(b) = &badges[view_bid(*v)] {
                        let bf = pt::ui_font(10.5);
                        let bw = pt::tw(&clip, b, &bf) + 12.0;
                        let br = Rect::from_min_size(Pos2::new(row.max.x - bw - 8.0, row.center().y - 9.0), Vec2::new(bw, 18.0));
                        let (bg, fgc) = if sel {
                            (pt::a(pt::sky500(), if dark { 0.22 } else { 0.14 }), if dark { pt::sky400() } else { pt::sky700() })
                        } else {
                            (if dark { col.elevated } else { Color32::from_rgb(248, 250, 252) }, muted_fg)
                        };
                        clip.rect_filled(br, CornerRadius::same(9), bg);
                        pt::tm(&clip, b, br.center().x, br.center().y, 10.5, false, fgc);
                    }
                    if resp.clicked() {
                        clicked = Some(*v);
                    }
                    yy += row_h + 4.0;
                }
                yy += 10.0;
            }
        }
        // ---- 底部：遥测卡 + 两个按钮 ----
        let sep_y = rect.max.y - bottom_h;
        p.hline(rect.x_range(), sep_y, Stroke::new(1.0, if dark { col.border } else { Color32::from_rgb(233, 237, 243) }));
        let card = Rect::from_min_size(Pos2::new(rect.min.x + 12.0, sep_y + 10.0), Vec2::new(rect.width() - 24.0, 100.0));
        pt::paint_tex(&p, &self.grads.tele, card, 12, Stroke::new(1.0, if dark { col.border } else { Color32::from_rgb(227, 234, 241) }));
        if !dark {
            let segs = 24;
            for k in 0..segs {
                let t0 = k as f32 / segs as f32;
                let t1 = (k + 1) as f32 / segs as f32;
                let tm = (t0 + t1) * 0.5;
                let alpha = 0.10 + 0.42 * (1.0 - (tm * 2.0 - 1.0).abs());
                let x0 = card.min.x + 10.0 + t0 * (card.width() - 20.0);
                let x1 = card.min.x + 10.0 + t1 * (card.width() - 20.0);
                p.hline(x0..=x1, card.min.y + 0.6, Stroke::new(1.0, pt::a(col.accent, alpha)));
            }
        }
        let cl = card.min.x + 14.0;
        let crr = card.max.x - 14.0;
        let c1 = card.min.y + 21.0;
        p.circle_filled(Pos2::new(cl + 4.0, c1), 5.5, pt::a(Tone::Green.c500(), 0.2));
        p.circle_filled(Pos2::new(cl + 4.0, c1), 3.2, Tone::Green.c500());
        pt::tl(&p, "Rust 引擎在线", cl + 13.0, c1, 12.0, true, col.ink);
        pt::tmono_r(&p, &format!("v{}", self.version), crr, c1, 10.5, muted_fg);
        let c2 = card.min.y + 48.0;
        pt::tl(&p, "监听地址", cl, c2, 11.5, false, muted_fg);
        pt::tmono_r(&p, &self.listen, crr, c2, 11.0, col.ink);
        let c3 = card.min.y + 73.0;
        let uptime = jint(&stats, "uptime_ms");
        pt::tl(&p, "连续运行", cl, c3, 11.5, false, muted_fg);
        pt::tr(&p, &fmt_dur(uptime), crr, c3, 11.5, false, col.ink);
        let btn_y = card.max.y + 10.0;
        let gap = 8.0;
        let bw = (rect.width() - 24.0 - gap) / 2.0;
        let br1 = Rect::from_min_size(Pos2::new(rect.min.x + 12.0, btn_y), Vec2::new(bw, 28.0));
        let br2 = Rect::from_min_size(Pos2::new(br1.max.x + gap, btn_y), Vec2::new(bw, 28.0));
        let btn_stroke = Stroke::new(1.0, if dark { col.border } else { Color32::from_rgb(234, 238, 244) });
        let r1 = ui.interact(br1, egui::Id::new("rg_sb_theme"), Sense::click());
        let r2 = ui.interact(br2, egui::Id::new("rg_sb_cfg"), Sense::click());
        if r1.hovered() || r2.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        pt::boxed(&p, br1, 8, if r1.hovered() { col.elevated } else { col.surface }, btn_stroke);
        pt::boxed(&p, br2, 8, if r2.hovered() { col.elevated } else { col.surface }, btn_stroke);
        let lbl = theme::THEMES[self.theme_idx % theme::THEMES.len()].label;
        pt::icon(&p, Rect::from_center_size(Pos2::new(br1.min.x + 17.0, br1.center().y), Vec2::splat(13.0)), Icon::Palette, muted_fg, 1.4);
        pt::tl(&p, lbl, br1.min.x + 27.0, br1.center().y, 11.5, false, col.ink);
        pt::icon(&p, Rect::from_center_size(Pos2::new(br2.min.x + 17.0, br2.center().y), Vec2::splat(13.0)), Icon::FolderOpen, muted_fg, 1.4);
        pt::tl(&p, "配置目录", br2.min.x + 27.0, br2.center().y, 11.5, false, col.ink);
        let open_cfg = r2.clicked();
        let theme_clicked = r1.clicked();
        if theme_clicked {
            self.cycle_theme();
        }
        if open_cfg {
            crate::open_config_dir(&self.config_path);
        }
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
        let dark = col.dark;
        let bg = if dark { col.elevated } else { Color32::from_rgb(24, 24, 27) };
        let fg = if dark { col.ink } else { Color32::from_rgb(250, 250, 250) };
        #[allow(deprecated)]
        egui::Area::new(egui::Id::new("rg_toast_area"))
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-22.0, -22.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let font = pt::ui_font(12.8);
                let p = ui.painter().clone();
                let w = (pt::tw(&p, &msg, &font) + 36.0).min(520.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::hover());
                pt::shadow(&p, rect, 12, [0, 6], 18, Color32::from_rgba_unmultiplied(0, 0, 0, if dark { 80 } else { 60 }));
                p.rect_filled(rect, CornerRadius::same(12), bg);
                p.rect(rect, CornerRadius::same(12), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(if dark { col.border } else { Color32::from_rgb(60, 60, 66) }, 0.9)), StrokeKind::Inside);
                p.circle_filled(Pos2::new(rect.min.x + 15.0, rect.center().y), 3.0, Tone::Green.c500());
                let clipped = ui.painter().with_clip_rect(Rect::from_min_max(Pos2::new(rect.min.x + 24.0, rect.min.y), Pos2::new(rect.max.x - 6.0, rect.max.y)));
                clipped.text(Pos2::new(rect.min.x + 25.0, rect.center().y), Align2::LEFT_CENTER, msg, font, fg);
            });
    }
}

fn top_search_target(q: &str) -> Option<View> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return None;
    }
    let pairs: [(View, &str); 13] = [
        (View::Overview, "运行概览 总览 overview 首页"),
        (View::Groups, "接入站点 站点 分组 groups"),
        (View::Accounts, "账号运维 账号 accounts"),
        (View::Subscriptions, "登录反代 订阅 凭证 subscriptions"),
        (View::Clients, "接入客户端 客户端 clients"),
        (View::Models, "可用模型 模型 models"),
        (View::Logs, "监控与流水 日志 监控 logs"),
        (View::CallHistory, "调用历史 历史 callhistory"),
        (View::Checkin, "签到中心 签到 checkin"),
        (View::Pool, "代理出口池 出口 代理 节点 pool"),
        (View::Ecosystem, "生态与账本 账本 生态 ecosystem"),
        (View::Plugins, "插件市场 插件 plugins"),
        (View::Settings, "设置与调试 设置 调试 settings"),
    ];
    for (v, kw) in pairs {
        if kw.contains(&q) || v.label().to_lowercase().contains(&q) || v.id().contains(&q) {
            return Some(v);
        }
    }
    None
}

fn view_bid(v: View) -> usize {
    match v {
        View::Overview => 0,
        View::Groups => 1,
        View::Accounts => 2,
        View::Subscriptions => 3,
        View::Clients => 4,
        View::Models => 5,
        View::Logs => 6,
        View::CallHistory => 7,
        View::Checkin => 8,
        View::Pool => 9,
        View::Ecosystem => 10,
        View::Plugins => 11,
        View::Settings => 12,
    }
}

fn nav_icon(v: View) -> Icon {
    match v {
        View::Overview => Icon::Dashboard,
        View::Groups => Icon::Server,
        View::Accounts => Icon::Users,
        View::Subscriptions => Icon::Key,
        View::Clients => Icon::Plug,
        View::Models => Icon::Cpu,
        View::Logs => Icon::ListOrdered,
        View::CallHistory => Icon::History,
        View::Checkin => Icon::CalendarCheck,
        View::Pool => Icon::Globe,
        View::Ecosystem => Icon::Layers,
        View::Plugins => Icon::Blocks,
        View::Settings => Icon::Sliders,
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
        // §4.438：登录流程（OAuth / 设备码）进行中时每 2 秒轮询一次状态；窗口隐藏时暂停
        if active {
            if let Some(f) = &self.sub_flow {
                if f.status == "pending" && !f.flow_id.is_empty() {
                    if self.sub_flow_poll.elapsed() >= Duration::from_secs(2) {
                        self.sub_flow_poll = Instant::now();
                        let path = format!("/api/subs/login/{}", enc(&f.flow_id));
                        self.api.get_force("sub_flow", &path);
                    }
                    ctx.request_repaint_after(Duration::from_millis(500));
                }
            }
        }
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
        // ---- 无边框窗口四边四角缩放 ----
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if !maximized {
            let screen = ctx.content_rect();
            let ptr = ctx.input(|i| i.pointer.hover_pos());
            let down = ctx.input(|i| i.pointer.primary_pressed());
            if let Some(pos) = ptr {
                const EDGE: f32 = 6.0;
                let b = 14.0;
                let l = pos.x <= screen.min.x + EDGE;
                let r = pos.x >= screen.max.x - EDGE;
                let t = pos.y <= screen.min.y + EDGE;
                let bt = pos.y >= screen.max.y - EDGE;
                let corner_l = pos.x <= screen.min.x + b;
                let corner_r = pos.x >= screen.max.x - b;
                let corner_t = pos.y <= screen.min.y + b;
                let corner_b = pos.y >= screen.max.y - b;
                let dir = if (t && corner_l) || (l && corner_t) {
                    Some((egui::ResizeDirection::NorthWest, egui::CursorIcon::ResizeNwSe))
                } else if (t && corner_r) || (r && corner_t) {
                    Some((egui::ResizeDirection::NorthEast, egui::CursorIcon::ResizeNeSw))
                } else if (bt && corner_l) || (l && corner_b) {
                    Some((egui::ResizeDirection::SouthWest, egui::CursorIcon::ResizeNeSw))
                } else if (bt && corner_r) || (r && corner_b) {
                    Some((egui::ResizeDirection::SouthEast, egui::CursorIcon::ResizeNwSe))
                } else if l {
                    Some((egui::ResizeDirection::West, egui::CursorIcon::ResizeHorizontal))
                } else if r {
                    Some((egui::ResizeDirection::East, egui::CursorIcon::ResizeHorizontal))
                } else if t {
                    Some((egui::ResizeDirection::North, egui::CursorIcon::ResizeVertical))
                } else if bt {
                    Some((egui::ResizeDirection::South, egui::CursorIcon::ResizeVertical))
                } else {
                    None
                };
                if let Some((d, icon)) = dir {
                    ctx.set_cursor_icon(icon);
                    if down {
                        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(d));
                    }
                }
            }
        }
        // 顶部栏（自绘，44pt）
        egui::Panel::top("topbar")
            .exact_size(44.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(pt::title_bg(&col)).inner_margin(Margin::same(0)))
            .show(ui, |ui| self.top_bar(ui, &col));
        // 侧栏（自绘，224pt）
        egui::Panel::left("sidebar")
            .exact_size(224.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(pt::side_bg(&col)).inner_margin(Margin::same(0)))
            .show(ui, |ui| self.sidebar(ui, &col));
        // 主内容区
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(col.canvas).inner_margin(Margin::symmetric(26, 20)))
            .show(ui, |ui| {
                // 画布环境光（一次贴图绘制）+ 顶栏落影
                let bg = ui.max_rect().expand2(Vec2::new(26.0, 20.0));
                pt::paint_tex(ui.painter(), &self.grads.canvas, bg, 0, Stroke::NONE);
                if !col.dark {
                    pt::shadow(
                        ui.painter(),
                        Rect::from_min_max(Pos2::new(bg.min.x, bg.min.y), Pos2::new(bg.max.x, bg.min.y)),
                        0,
                        [0, 3],
                        10,
                        Color32::from_rgba_unmultiplied(15, 23, 42, 30),
                    );
                }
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

/// §4.437：非概览视图的页头（竖条 + 标题 + 副标题），统一复刻观感。
fn page_header(ui: &mut Ui, col: &Colors, title: &str, subtitle: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
    let p = ui.painter().clone();
    let tick = Rect::from_min_size(Pos2::new(rect.min.x, rect.min.y + 4.0), Vec2::new(3.0, 22.0));
    p.rect_filled(tick, CornerRadius::same(2), col.accent);
    pt::tl(&p, title, rect.min.x + 12.0, rect.min.y + 14.0, 21.0, true, col.ink);
    pt::tl(&p, subtitle, rect.min.x + 12.0, rect.min.y + 37.0, 12.0, false, col.muted);
    ui.add_space(8.0);
}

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

    // ---------- 运行概览（§4.437 复刻旧版 React 布局，纯自绘） ----------
    fn view_overview(&mut self, ui: &mut Ui, col: &Colors) {
        let dark = col.dark;
        let stats = self.cached("stats").unwrap_or(Value::Null);
        let series = self.cached("series").unwrap_or(Value::Null);
        let ck_status = self.cached("checkin_status").unwrap_or(Value::Null);
        let totals = stats.get("totals").cloned().unwrap_or(Value::Null);
        let pool = stats.get("pool").cloned().unwrap_or(Value::Null);
        let ck = stats.get("checkin").cloned().unwrap_or(Value::Null);
        let req = stats.get("req").cloned().unwrap_or(Value::Null);
        let settings = stats.get("settings").cloned().unwrap_or(Value::Null);
        let groups = jf(&totals, "groups");
        let groups_enabled = jf(&totals, "groups_enabled");
        let groups_alive = jf(&totals, "groups_alive");
        let accounts = jf(&totals, "accounts");
        let models = jint(&totals, "models");
        let site_ratio = if groups > 0.0 { (groups_alive / groups * 100.0).clamp(0.0, 100.0) } else { 0.0 };
        let req_ok = jint(&req, "ok");
        let req_fail = jint(&req, "fail");
        let total_req = req_ok + req_fail;
        let health = if total_req > 0 {
            (req_ok as f64 / total_req as f64 * 100.0).clamp(0.0, 100.0)
        } else {
            site_ratio
        };
        let ok_today = jint(&ck, "ok_today");
        let failing = jint(&ck, "failing");
        let sites = jf(&ck, "sites");
        let today_in = jf(&ck, "today_in");
        let running = jbool(&ck, "running");
        let normal_tokens = jf(&ck_status, "normal_tokens");
        let pool_alive = jint(&pool, "alive");
        let pool_total = jint(&pool, "total");
        let pool_cn = jint(&pool, "cn");
        let balance_pool = jstr(&settings, "balance_pool").to_string();
        let wildcard = jbool(&settings, "wildcard_fallback");
        let scope = jstr(&settings, "proxy_scope").to_string();

        let w = ui.available_width();
        let (area, _) = ui.allocate_exact_size(Vec2::new(w, 744.0), Sense::hover());
        let x = area.min.x;
        let y0 = area.min.y;
        let p = ui.painter().clone();
        let muted = col.muted;
        let ink = col.ink;
        let base_fill = if dark { col.elevated } else { Color32::from_rgb(246, 247, 250) };
        let input_border = if dark { col.border } else { Color32::from_rgb(228, 235, 242) };

        let mut go_view: Option<View> = None;
        let mut copy_text: Option<String> = None;
        let mut toast_msg: Option<String> = None;
        let mut new_min: Option<u64> = None;
        let mut post_test = false;
        let mut post_speed = false;
        let mut post_reload = false;

        // ================= 区块 A：页头 + 模块管理行 =================
        let header_h = 97.0;
        {
            let hx = x;
            let hy = y0;
            // 标题左侧强调竖条
            let tick = Rect::from_min_size(Pos2::new(hx, hy + 4.0), Vec2::new(3.0, 22.0));
            p.rect_filled(tick, CornerRadius::same(2), col.accent);
            pt::tl(&p, "运行概览", hx + 12.0, hy + 14.0, 22.0, true, ink);
            pt::tl(&p, "站点、账号与流量的实时总览 · 布局与动效都按块定制", hx + 12.0, hy + 38.0, 12.5, false, muted);
            // 右侧胶囊按钮（从右向左：两个图标按钮、动效、全部模块、极简视图、成本视图、运维视图）
            let mut rx = hx + w;
            let pcy = hy + 22.0;
            // 刷新图标按钮
            let r_btn = Rect::from_min_size(Pos2::new(rx - 32.0, pcy - 16.0), Vec2::splat(32.0));
            let rr = ui.interact(r_btn, egui::Id::new("ov_refresh"), Sense::click());
            if rr.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            pt::boxed(&p, r_btn, 10, if rr.hovered() { col.hover() } else { base_fill }, Stroke::new(1.0, rr.hovered().then(|| pt::a(col.accent, 0.5)).unwrap_or(pt::a(input_border, 0.9))));
            pt::icon(&p, Rect::from_center_size(r_btn.center(), Vec2::splat(15.0)), Icon::Refresh, if rr.hovered() { ink } else { muted }, 1.5);
            if rr.clicked() {
                post_reload = false;
                // 刷新全部数据
                self.force_all();
                toast_msg = Some("已刷新全部数据".into());
            }
            rx -= 32.0 + 6.0;
            // 锁定图标按钮
            let l_btn = Rect::from_min_size(Pos2::new(rx - 32.0, pcy - 16.0), Vec2::splat(32.0));
            let lr = ui.interact(l_btn, egui::Id::new("ov_lock"), Sense::click());
            if lr.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            pt::boxed(&p, l_btn, 10, if lr.hovered() { col.hover() } else { base_fill }, Stroke::new(1.0, pt::a(input_border, 0.9)));
            pt::icon(&p, Rect::from_center_size(l_btn.center(), Vec2::splat(15.0)), Icon::Lock, if lr.hovered() { ink } else { muted }, 1.5);
            if lr.clicked() {
                toast_msg = Some("布局已锁定，拖拽与缩放保持当前位置".into());
            }
            rx -= 32.0 + 8.0;
            // 视图模式胶囊：动效 / 全部模块 / 极简视图 / 成本视图 / 运维视图
            let mk_pill = |p: &Painter, ui: &mut Ui, right: &mut f32, id: &str, label: &str, active: bool, icon: Option<Icon>| -> bool {
                let f = pt::ui_font(12.0);
                let tw = pt::tw(p, label, &f);
                let iw = if icon.is_some() { 15.0 } else { 0.0 };
                let pw = 10.0 + iw + tw + 10.0;
                let r = Rect::from_min_size(Pos2::new(*right - pw, pcy - 14.5), Vec2::new(pw, 29.0));
                let resp = ui.interact(r, egui::Id::new(id), Sense::click());
                let hov = resp.hovered();
                if hov {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let (bg, bd, fg) = if active {
                    (
                        pt::a(pt::sky500(), if dark { 0.22 } else { 0.13 }),
                        pt::a(pt::sky400(), if dark { 0.6 } else { 0.62 }),
                        if dark { pt::sky400() } else { pt::sky700() },
                    )
                } else {
                    (
                        if hov { col.hover() } else { base_fill },
                        pt::a(input_border, 0.9),
                        if hov { ink } else { muted },
                    )
                };
                pt::boxed(p, r, 10, bg, Stroke::new(1.0, bd));
                let mut tx = r.min.x + 10.0;
                if let Some(ic) = icon {
                    pt::icon(p, Rect::from_center_size(Pos2::new(tx + 7.0, pcy), Vec2::splat(14.0)), ic, fg, 1.4);
                    tx += iw;
                }
                pt::tl(p, label, tx, pcy, 12.0, active, fg);
                *right -= pw + 6.0;
                resp.clicked()
            };
            if mk_pill(&p, ui, &mut rx, "ov_mode_fx", "动效", false, Some(Icon::Sparkles)) {
                toast_msg = Some("动效已关闭，静态渲染更省电".into());
            }
            if mk_pill(&p, ui, &mut rx, "ov_mode_all", "全部模块", true, None) {
                self.force_all();
            }
            if mk_pill(&p, ui, &mut rx, "ov_mode_min", "极简视图", false, None) {
                toast_msg = Some("当前已是完整视图".into());
            }
            if mk_pill(&p, ui, &mut rx, "ov_mode_cost", "成本视图", false, None) {
                toast_msg = Some("切换至生态与账本可查看成本".into());
            }
            if mk_pill(&p, ui, &mut rx, "ov_mode_ops", "运维视图", false, None) {
                toast_msg = Some("切换至账号运维可查看运维细节".into());
            }
            // 第二行：模块管理胶囊 + 操作提示
            let cy2 = hy + 74.0;
            let chip_lbl = "模块管理";
            let chip_cnt = "14 块";
            let f = pt::ui_font(12.0);
            let cw = 10.0 + 14.0 + 6.0 + pt::tw(&p, chip_lbl, &f) + 8.0 + pt::tw(&p, chip_cnt, &pt::ui_font(11.0)) + 10.0;
            let chip = Rect::from_min_size(Pos2::new(hx, cy2 - 13.0), Vec2::new(cw, 26.0));
            let cr = ui.interact(chip, egui::Id::new("ov_chip_modules"), Sense::click());
            if cr.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            pt::boxed(&p, chip, 10, if cr.hovered() { col.surface } else { pt::a(col.surface, 0.78) }, Stroke::new(1.0, pt::a(input_border, 0.9)));
            pt::icon(&p, Rect::from_center_size(Pos2::new(chip.min.x + 17.0, cy2), Vec2::splat(14.0)), Icon::Grid, ink, 1.4);
            pt::tl(&p, chip_lbl, chip.min.x + 30.0, cy2, 12.0, false, ink);
            pt::tl(&p, chip_cnt, chip.min.x + 30.0 + pt::tw(&p, chip_lbl, &f) + 8.0, cy2, 11.0, false, muted);
            pt::tl(&p, "拖拽标题栏重排 · 四边四角缩放 · 双击标题改名", chip.max.x + 12.0, cy2, 11.0, false, muted);
        }

        // ================= 区块 B：Hero 控制总览 =================
        let hero_y = y0 + header_h;
        let hero_h = 178.0;
        {
            let r = Rect::from_min_size(Pos2::new(x, hero_y), Vec2::new(w, hero_h));
            // 强调色柔影 + 近影
            pt::shadow(&p, r, 16, [0, 14], 34, pt::a(col.accent, if dark { 0.30 } else { 0.20 }));
            pt::shadow(&p, r, 16, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, 20));
            pt::paint_tex(&p, &self.grads.hero, r, 16, Stroke::new(1.0, pt::a(col.accent, if dark { 0.30 } else { 0.24 })));
            // 内侧强调细环
            let inner = r.shrink(1.4);
            p.rect(inner, CornerRadius::same(15), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.accent, if dark { 0.10 } else { 0.13 })), StrokeKind::Inside);
            // 四角 L 形角标（灰色）
            let bc = pt::a(muted, 0.75);
            let bs = Stroke::new(1.3, bc);
            let arm = 6.0;
            let inset = 5.0;
            for (cx, cy, sx, sy) in [
                (r.min.x + inset, r.min.y + inset, 1.0f32, 1.0f32),
                (r.max.x - inset, r.min.y + inset, -1.0f32, 1.0f32),
                (r.min.x + inset, r.max.y - inset, 1.0f32, -1.0f32),
                (r.max.x - inset, r.max.y - inset, -1.0f32, -1.0f32),
            ] {
                p.line_segment([Pos2::new(cx, cy), Pos2::new(cx + sx * arm, cy)], bs);
                p.line_segment([Pos2::new(cx, cy), Pos2::new(cx, cy + sy * arm)], bs);
            }
            // 拖拽握把 2x3 点
            for row in 0..3 {
                for colm in 0..2 {
                    p.circle_filled(Pos2::new(r.min.x + 16.0 + colm as f32 * 4.5, r.min.y + 12.0 + row as f32 * 4.5), 1.25, pt::a(muted, 0.5));
                }
            }
            // 右上角 ×（装饰）
            pt::icon(&p, Rect::from_center_size(Pos2::new(r.max.x - 20.0, r.min.y + 20.0), Vec2::splat(13.0)), Icon::X, pt::a(muted, 0.8), 1.5);
            // 标题：竖条 + 控制总览
            let tx = r.min.x + 21.0;
            p.rect_filled(Rect::from_min_size(Pos2::new(tx, r.min.y + 55.0), Vec2::new(3.0, 18.0)), CornerRadius::same(2), col.accent);
            pt::tl(&p, "控制总览", tx + 10.0, r.min.y + 64.0, 22.0, true, ink);
            // 状态胶囊行
            let mut px = tx;
            let py = r.min.y + 95.5;
            let pill_h = 21.0;
            {
                let label = "服务运行中";
                let f = pt::ui_font(11.0);
                let pw = 9.0 + 6.0 + 5.0 + pt::tw(&p, label, &f) + 10.0;
                let pr = Rect::from_min_size(Pos2::new(px, py - pill_h / 2.0), Vec2::new(pw, pill_h));
                p.rect_filled(pr, CornerRadius::same(11), pt::a(Tone::Green.c500(), if dark { 0.22 } else { 0.16 }));
                p.circle_filled(Pos2::new(pr.min.x + 12.0, py), 3.0, Tone::Green.c500());
                pt::tl(&p, label, pr.min.x + 20.0, py, 11.0, true, if dark { Color32::from_rgb(110, 231, 183) } else { Color32::from_rgb(6, 95, 70) });
                px = pr.max.x + 7.0;
            }
            if !balance_pool.is_empty() {
                let f = pt::ui_font(11.0);
                let pw = 10.0 + pt::tw(&p, &balance_pool, &f) + 10.0;
                let pr = Rect::from_min_size(Pos2::new(px, py - pill_h / 2.0), Vec2::new(pw, pill_h));
                p.rect_filled(pr, CornerRadius::same(11), pt::a(pt::sky500(), if dark { 0.22 } else { 0.17 }));
                pt::tl(&p, &balance_pool, pr.min.x + 10.0, py, 11.0, true, if dark { pt::sky400() } else { Color32::from_rgb(19, 99, 141) });
                px = pr.max.x + 7.0;
            }
            if let Some(st) = stats.get("selftest").filter(|v| !v.is_null()) {
                let ok = jbool(st, "ok");
                let ms = jint(st, "ms");
                let code = jint(st, "status");
                let label = if ok { format!("自检正常 · {}ms", ms) } else { format!("自检异常 HTTP {}", code) };
                let f = pt::ui_font(11.0);
                let pw = 10.0 + pt::tw(&p, &label, &f) + 10.0;
                let pr = Rect::from_min_size(Pos2::new(px, py - pill_h / 2.0), Vec2::new(pw, pill_h));
                let tone = if ok { Tone::Green } else { Tone::Rose };
                p.rect_filled(pr, CornerRadius::same(11), pt::a(tone.c500(), if dark { 0.22 } else { 0.16 }));
                pt::tl(&p, &label, pr.min.x + 10.0, py, 11.0, true, if dark { tone.c500() } else { tone.c600() });
            }
            // 地址 / 密钥 复制行
            let cy = r.min.y + 124.8;
            let ep = format!("{}/v1", self.base_url);
            let mono = |_s: &str| -> FontId { FontId::monospace(11.5) };
            let mut cx = tx;
            pt::tl(&p, "接入地址", cx, cy, 12.0, false, muted);
            cx += 58.0;
            {
                let f = mono(&ep);
                let tw = pt::tw(&p, &ep, &f);
                let cw = 13.0 + tw + 7.0 + 12.0 + 11.0;
                let cr = Rect::from_min_size(Pos2::new(cx, cy - 11.0), Vec2::new(cw, 22.0));
                pt::boxed(&p, cr, 11, Color32::from_rgba_unmultiplied(255, 255, 255, if dark { 18 } else { 190 }), Stroke::new(1.0, pt::a(Color32::WHITE, if dark { 0.08 } else { 0.55 })));
                p.text(Pos2::new(cr.min.x + 13.0, cy), Align2::LEFT_CENTER, &ep, f, if dark { ink } else { Color32::from_rgb(64, 66, 69) });
                pt::icon(&p, Rect::from_center_size(Pos2::new(cr.max.x - 17.0, cy), Vec2::splat(12.0)), Icon::Copy, muted, 1.25);
                let resp = ui.interact(cr, egui::Id::new("ov_copy_ep"), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    p.rect(cr, CornerRadius::same(11), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(pt::sky400(), 0.6)), StrokeKind::Inside);
                }
                if resp.clicked() {
                    copy_text = Some(ep.clone());
                    toast_msg = Some(format!("已复制接入地址 {ep}"));
                }
                cx = cr.max.x + 14.0;
            }
            pt::tl(&p, "入口密钥", cx, cy, 12.0, false, muted);
            cx += 58.0;
            {
                let raw = self.entry_key.clone();
                let (label, empty_key) = if raw.is_empty() {
                    ("无密码直连（免 Bearer）".to_string(), true)
                } else {
                    let n = raw.chars().count();
                    let masked = if n > 10 {
                        let head: String = raw.chars().take(6).collect();
                        let tail: String = raw.chars().skip(n - 4).collect();
                        format!("{head}••••{tail}")
                    } else if n > 0 {
                        let head: String = raw.chars().take(2).collect();
                        format!("{head}•••")
                    } else {
                        String::new()
                    };
                    (masked, false)
                };
                let f = if empty_key { pt::ui_font(11.0) } else { mono(&label) };
                let tw = pt::tw(&p, &label, &f);
                let cw = 12.0 + 13.0 + 5.0 + tw + 7.0 + 12.0 + 11.0;
                let cr = Rect::from_min_size(Pos2::new(cx, cy - 11.0), Vec2::new(cw, 22.0));
                pt::boxed(&p, cr, 11, Color32::from_rgba_unmultiplied(255, 255, 255, if dark { 18 } else { 190 }), Stroke::new(1.0, pt::a(Color32::WHITE, if dark { 0.08 } else { 0.55 })));
                let ic_c = if empty_key { muted } else if dark { pt::sky400() } else { pt::sky600() };
                pt::icon(&p, Rect::from_center_size(Pos2::new(cr.min.x + 18.0, cy), Vec2::splat(12.0)), Icon::Key, ic_c, 1.3);
                p.text(Pos2::new(cr.min.x + 30.0, cy), Align2::LEFT_CENTER, &label, f, if empty_key { muted } else if dark { ink } else { Color32::from_rgb(64, 66, 69) });
                pt::icon(&p, Rect::from_center_size(Pos2::new(cr.max.x - 17.0, cy), Vec2::splat(12.0)), Icon::Copy, muted, 1.25);
                let resp = ui.interact(cr, egui::Id::new("ov_copy_key"), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    p.rect(cr, CornerRadius::same(11), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(pt::sky400(), 0.6)), StrokeKind::Inside);
                }
                if resp.clicked() {
                    if raw.is_empty() {
                        toast_msg = Some("当前未设置入口密钥（免 Bearer 直连）".into());
                    } else {
                        copy_text = Some(raw.clone());
                        toast_msg = Some("已复制入口密钥".into());
                    }
                }
            }
            // 右侧 2x2 操作按钮
            let bw = 209.0;
            let bh = 30.4;
            let gap = 10.0;
            let bx2 = r.max.x - 22.0 - bw;
            let bx1 = bx2 - gap - bw;
            let by1 = r.min.y + 55.0;
            let by2 = by1 + bh + 10.4;
            let act_btn = |ui: &mut Ui, p: &Painter, rect: Rect, id: &str, icon: Icon, icon_c: Color32, label: &str, primary: bool| -> bool {
                let resp = ui.interact(rect, egui::Id::new(id), Sense::click());
                let hov = resp.hovered();
                if hov {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if primary {
                    let bg = if dark { pt::sky400() } else { pt::zinc900() };
                    let bg = if hov { pt::mix(bg, Color32::from_rgb(64, 64, 70), if dark { 0.0 } else { 0.18 }) } else { bg };
                    pt::shadow(p, rect, 10, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, 30));
                    p.rect_filled(rect, CornerRadius::same(10), bg);
                    let fg = pt::primary_fg(col);
                    let f = pt::bold_font(12.5);
                    let tw = pt::tw(p, label, &f);
                    let gx = rect.center().x - (14.0 + 6.0 + tw) / 2.0;
                    pt::icon(p, Rect::from_center_size(Pos2::new(gx + 7.0, rect.center().y), Vec2::splat(14.0)), icon, fg, 1.6);
                    p.text(Pos2::new(gx + 20.0, rect.center().y), Align2::LEFT_CENTER, label, f, fg);
                } else {
                    let base = if dark { Color32::from_rgba_unmultiplied(col.elevated.r(), col.elevated.g(), col.elevated.b(), 200) } else { Color32::from_rgba_unmultiplied(248, 250, 252, 235) };
                    let base = if hov { pt::mix(base, Color32::WHITE, if dark { 0.06 } else { 0.5 }) } else { base };
                    pt::shadow(p, rect, 10, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, 14));
                    pt::boxed(p, rect, 10, base, Stroke::new(1.0, if hov { pt::a(col.accent, 0.5) } else { pt::a(col.border, 0.9) }));
                    let f = pt::bold_font(12.5);
                    let tw = pt::tw(p, label, &f);
                    let gx = rect.center().x - (14.0 + 6.0 + tw) / 2.0;
                    pt::icon(p, Rect::from_center_size(Pos2::new(gx + 7.0, rect.center().y), Vec2::splat(14.0)), icon, icon_c, 1.6);
                    p.text(Pos2::new(gx + 20.0, rect.center().y), Align2::LEFT_CENTER, label, f, ink);
                }
                resp.clicked()
            };
            if w >= 880.0 {
            if act_btn(ui, &p, Rect::from_min_size(Pos2::new(bx1, by1), Vec2::new(bw, bh)), "ov_act_test", Icon::Zap, if dark { pt::sky400() } else { pt::sky500() }, "快速自检", false) {
                post_test = true;
            }
            if act_btn(ui, &p, Rect::from_min_size(Pos2::new(bx2, by1), Vec2::new(bw, bh)), "ov_act_speed", Icon::Target, Tone::Amber.c500(), "测速出口", false) {
                post_speed = true;
            }
            if act_btn(ui, &p, Rect::from_min_size(Pos2::new(bx1, by2), Vec2::new(bw, bh)), "ov_act_reload", Icon::Refresh, muted, "热重载", false) {
                post_reload = true;
            }
            if act_btn(ui, &p, Rect::from_min_size(Pos2::new(bx2, by2), Vec2::new(bw, bh)), "ov_act_checkin", Icon::CalendarCheck, Color32::WHITE, "签到中心", true) {
                go_view = Some(View::Checkin);
            }
            }
        }

        // ================= 区块 C：核心指标五联卡 =================
        let kpi_y = hero_y + hero_h + 13.0;
        let kpi_h = 180.0;
        {
            let r = Rect::from_min_size(Pos2::new(x, kpi_y), Vec2::new(w, kpi_h));
            pt::card_shadow(&p, r, 16);
            pt::boxed(&p, r, 16, pt::card_bg(col), Stroke::new(1.0, pt::a(col.border, if dark { 1.0 } else { 0.78 })));
            // 表头
            pt::tl(&p, "核心指标", r.min.x + 22.0, r.min.y + 17.0, 14.0, true, ink);
            let tw = pt::tw(&p, "核心指标", &pt::bold_font(14.0));
            pt::tl(&p, "五项关键计数", r.min.x + 22.0 + tw + 12.0, r.min.y + 17.5, 11.5, false, muted);
            // 右侧装饰图标组
            let dec = [Icon::Server, Icon::Users, Icon::BarChart, Icon::Gauge];
            for (i, ic) in dec.iter().enumerate() {
                let ix = r.max.x - 176.0 + i as f32 * 24.0;
                pt::icon(&p, Rect::from_center_size(Pos2::new(ix, r.min.y + 17.0), Vec2::splat(13.0)), *ic, pt::a(muted, 0.75), 1.3);
            }
            pt::icon(&p, Rect::from_center_size(Pos2::new(r.max.x - 24.0, r.min.y + 17.0), Vec2::splat(12.0)), Icon::X, pt::a(muted, 0.8), 1.4);
            let hl = pt::mix(col.border, col.accent, if dark { 0.2 } else { 0.12 });
            p.hline(r.x_range(), r.min.y + 33.0, Stroke::new(1.0, hl));
            // 五张注色卡
            let pad = 13.0;
            let cg = 10.0;
            let cw = (r.width() - pad * 2.0 - cg * 4.0) / 5.0;
            let cy0 = r.min.y + 45.6;
            let ch = 121.6;
            #[derive(Clone)]
            struct KItem {
                tone: Tone,
                icon: Icon,
                label: &'static str,
                value: String,
                total: String,
                hint: String,
                view: View,
            }
            let hint4 = format!("库存 {} · 国内 {} 节点", fmt_compact(pool_total as f64), fmt_compact(pool_cn as f64));
            let hint5 = if running {
                "正在后台分批执行签到…".to_string()
            } else if normal_tokens > 0.0 {
                format!("普通约 {} tok · 今日 +{}", fmt_compact(normal_tokens), fmt_compact(today_in))
            } else {
                format!("今日入账 {} · 异常 {}", fmt_compact(today_in), group_num(failing))
            };
            let items = [
                KItem {
                    tone: Tone::Green,
                    icon: Icon::Server,
                    label: "活跃站点",
                    value: fmt_compact(groups_alive),
                    total: if groups > 0.0 { format!("/ {}", fmt_compact(groups)) } else { String::new() },
                    hint: format!("启用 {} 站 · 存活率 {:.0}%", fmt_compact(groups_enabled), site_ratio),
                    view: View::Groups,
                },
                KItem {
                    tone: Tone::Blue,
                    icon: Icon::Users,
                    label: "托管账号",
                    value: fmt_compact(accounts),
                    total: String::new(),
                    hint: "跨全部分组池自动轮换".into(),
                    view: View::Accounts,
                },
                KItem {
                    tone: Tone::Violet,
                    icon: Icon::Cpu,
                    label: "可用模型",
                    value: group_num(models),
                    total: String::new(),
                    hint: "支持多站点模糊别名路由".into(),
                    view: View::Models,
                },
                KItem {
                    tone: if pool_alive > 0 { Tone::Green } else { Tone::Rose },
                    icon: Icon::Globe,
                    label: "代理出口",
                    value: group_num(pool_alive),
                    total: String::new(),
                    hint: hint4,
                    view: View::Pool,
                },
                KItem {
                    tone: if failing > 0 { Tone::Amber } else { Tone::Violet },
                    icon: Icon::CalendarCheck,
                    label: "今日签到",
                    value: group_num(ok_today),
                    total: if sites > 0.0 { format!("/ {}", fmt_compact(sites)) } else { String::new() },
                    hint: hint5,
                    view: View::Checkin,
                },
            ];
            for (i, it) in items.iter().enumerate() {
                let cr = Rect::from_min_size(Pos2::new(r.min.x + pad + i as f32 * (cw + cg), cy0), Vec2::new(cw, ch));
                let resp = ui.interact(cr, egui::Id::new(("ov_kpi", i)), Sense::click());
                let hov = resp.hovered();
                if hov {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                pt::paint_tex(&p, &self.grads.tone[i], cr, 16, Stroke::new(1.0, pt::a(col.border, if dark { 1.0 } else { 0.8 })));
                if hov {
                    p.rect(cr, CornerRadius::same(16), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(it.tone.c500(), 0.55)), StrokeKind::Inside);
                }
                // 左侧 3px 色条
                let bar = Rect::from_min_size(Pos2::new(cr.min.x, cr.min.y + 10.0), Vec2::new(3.0, cr.height() - 20.0));
                p.rect_filled(bar, CornerRadius { nw: 0, sw: 0, ne: 2, se: 2 }, it.tone.c500());
                // 标签 + 右上图标盒
                let tcx = it.tone.c600();
                pt::tl(&p, it.label, cr.min.x + 14.0, cr.min.y + 19.0, 11.5, true, muted);
                let ib = Rect::from_min_size(Pos2::new(cr.max.x - 14.0 - 28.0, cr.min.y + 11.0), Vec2::splat(28.0));
                p.rect_filled(ib, CornerRadius::same(8), pt::a(it.tone.c500(), if dark { 0.18 } else { 0.13 }));
                pt::icon(&p, Rect::from_center_size(ib.center(), Vec2::splat(15.0)), it.icon, if dark { it.tone.c500() } else { tcx }, 1.55);
                // 主数值 + / total
                let bigf = pt::bold_font(27.0);
                let vx = cr.min.x + 14.0;
                let vy = cr.min.y + 50.0;
                let brect = p.text(Pos2::new(vx, vy), Align2::LEFT_CENTER, &it.value, bigf, tcx);
                if !it.total.is_empty() {
                    p.text(Pos2::new(brect.max.x + 6.0, vy + 4.0), Align2::LEFT_CENTER, &it.total, pt::ui_font(13.0), muted);
                }
                // 提示文字（底部，超宽裁切）
                let clip = p.with_clip_rect(Rect::from_min_max(Pos2::new(cr.min.x + 10.0, cr.min.y), Pos2::new(cr.max.x - 8.0, cr.max.y - 1.0)));
                clip.text(Pos2::new(vx, cr.max.y - 18.0), Align2::LEFT_CENTER, &it.hint, pt::ui_font(11.0), muted);
                if resp.clicked() {
                    go_view = Some(it.view);
                }
            }
        }

        // ================= 区块 D：请求吞吐趋势 + 健康度与出口分布 =================
        let row_y = kpi_y + kpi_h + 13.0;
        let row_h = 252.0;
        let rgap = 14.0;
        let lw = ((w - rgap) * 0.598).floor();
        let rw = w - rgap - lw;
        // ----- 左：请求吞吐趋势 -----
        {
            let r = Rect::from_min_size(Pos2::new(x, row_y), Vec2::new(lw, row_h));
            pt::card_shadow(&p, r, 16);
            pt::boxed(&p, r, 16, pt::card_bg(col), Stroke::new(1.0, pt::a(col.border, if dark { 1.0 } else { 0.78 })));
            let head_h = 58.0;
            pt::paint_tex_cr(&p, &self.grads.band, Rect::from_min_size(r.min, Vec2::new(r.width(), head_h)), CornerRadius { nw: 16, ne: 16, sw: 0, se: 0 }, Stroke::NONE);
            p.hline(r.x_range(), r.min.y + head_h, Stroke::new(1.0, pt::mix(col.border, col.accent, if dark { 0.25 } else { 0.22 })));
            let ser = jarr(&series, "series");
            let mut sum_ok = 0i64;
            let mut sum_fail = 0i64;
            for b in ser.iter() {
                sum_ok += jint(b, "ok");
                sum_fail += jint(b, "fail");
            }
            let has_data = !ser.is_empty() && (sum_ok + sum_fail) > 0;
            pt::tl(&p, "请求吞吐趋势", r.min.x + 22.0, r.min.y + 15.0, 13.0, true, ink);
            let ttw = pt::tw(&p, "请求吞吐趋势", &pt::bold_font(13.0));
            let sub = if has_data { format!("累计成功 {} · 失败 {}", group_num(sum_ok), group_num(sum_fail)) } else { "按分钟统计成功 / 失败请求数".to_string() };
            pt::tl(&p, &sub, r.min.x + 22.0 + ttw + 12.0, r.min.y + 15.0, 11.5, false, muted);
            // 第二行：迷你图表类型图标 + 分段 15m/30m/60m + ×
            let row2 = r.min.y + 39.0;
            let mut ix = r.min.x + 18.0;
            for (k, ic) in [Icon::BarChart, Icon::PieChart, Icon::LineChart].iter().enumerate() {
                let active = k == 2;
                let ir = Rect::from_min_size(Pos2::new(ix, row2 - 11.0), Vec2::new(22.0, 22.0));
                if active {
                    pt::shadow(&p, ir, 6, [0, 1], 2, Color32::from_rgba_unmultiplied(15, 23, 42, 26));
                    pt::boxed(&p, ir, 6, col.surface, Stroke::new(1.0, pt::a(col.border, 0.8)));
                }
                pt::icon(&p, Rect::from_center_size(ir.center(), Vec2::splat(13.0)), *ic, if active { ink } else { pt::a(muted, 0.85) }, 1.4);
                ix += 26.0;
            }
            // 分段控件
            let seg_x = ix + 11.0;
            let seg_h = 28.0;
            let seg_items = [("15m", 15u64), ("30m", 30u64), ("60m", 60u64)];
            let sf = pt::ui_font(12.0);
            let mut widths = [0.0f32; 3];
            for (i, (lab, _)) in seg_items.iter().enumerate() {
                widths[i] = pt::tw(&p, lab, &sf) + 20.0;
            }
            let seg_w: f32 = 6.0 + widths.iter().sum::<f32>();
            let seg = Rect::from_min_size(Pos2::new(seg_x, row2 - seg_h / 2.0), Vec2::new(seg_w, seg_h));
            pt::boxed(&p, seg, 10, if dark { col.elevated } else { Color32::from_rgb(247, 249, 251) }, Stroke::new(1.0, pt::a(col.border, 0.7)));
            let mut sx = seg.min.x + 3.0;
            for (i, (lab, mins)) in seg_items.iter().enumerate() {
                let active = self.series_min == *mins;
                let sr = Rect::from_min_size(Pos2::new(sx, seg.min.y + 3.0), Vec2::new(widths[i], seg_h - 6.0));
                let resp = ui.interact(sr, egui::Id::new(("ov_seg", i)), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if active {
                    pt::shadow(&p, sr, 7, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, 34));
                    pt::boxed(&p, sr, 7, col.surface, Stroke::new(1.0, pt::a(col.border, 0.6)));
                }
                pt::tm(&p, lab, sr.center().x, sr.center().y, 12.0, active, if active { ink } else if resp.hovered() { ink } else { muted });
                if resp.clicked() && self.series_min != *mins {
                    new_min = Some(*mins);
                }
                sx += widths[i];
            }
            pt::icon(&p, Rect::from_center_size(Pos2::new(r.max.x - 28.0, row2), Vec2::splat(12.0)), Icon::X, pt::a(muted, 0.8), 1.4);
            // 主体
            let body_top = r.min.y + head_h;
            let bx0 = r.min.x + 22.0;
            let bx1 = r.max.x - 22.0;
            if !has_data {
                for gy in [body_top + 18.0, body_top + 84.0, body_top + 160.0] {
                    let shapes = egui::Shape::dashed_line(&[Pos2::new(bx0, gy), Pos2::new(bx1, gy)], Stroke::new(1.0, pt::a(muted, 0.28)), 4.0, 4.0);
                    p.extend(shapes);
                }
                let label = "等待第一批请求";
                let f = pt::ui_font(11.5);
                let cw = pt::tw(&p, label, &f) + 24.0;
                let c = Rect::from_min_size(Pos2::new(r.center().x - cw / 2.0, body_top + 172.0), Vec2::new(cw, 24.0));
                pt::shadow(&p, c, 12, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, 16));
                pt::boxed(&p, c, 12, col.surface, Stroke::new(1.0, pt::a(col.border, 0.85)));
                pt::tm(&p, label, c.center().x, c.center().y, 11.5, false, muted);
            } else {
                // 折线图
                let top = body_top + 16.0;
                let bottom = r.max.y - 34.0;
                for gy in [top, (top + bottom) / 2.0, bottom] {
                    let shapes = egui::Shape::dashed_line(&[Pos2::new(bx0, gy), Pos2::new(bx1, gy)], Stroke::new(1.0, pt::a(muted, 0.22)), 4.0, 4.0);
                    p.extend(shapes);
                }
                let n = ser.len();
                let maxv = ser.iter().map(|b| (jint(b, "ok") + jint(b, "fail")) as f64).fold(1.0f64, f64::max);
                let px = |i: usize| -> f32 {
                    if n <= 1 {
                        r.center().x
                    } else {
                        bx0 + (i as f32 / (n - 1) as f32) * (bx1 - bx0)
                    }
                };
                let py = |v: f64| -> f32 { bottom - (v / maxv).clamp(0.0, 1.0) as f32 * (bottom - top) };
                let ok_pts: Vec<Pos2> = ser.iter().enumerate().map(|(i, b)| Pos2::new(px(i), py(jint(b, "ok") as f64))).collect();
                let fail_pts: Vec<Pos2> = ser.iter().enumerate().map(|(i, b)| Pos2::new(px(i), py(jint(b, "fail") as f64))).collect();
                if ok_pts.len() >= 2 {
                    // 面积
                    let mut area = ok_pts.clone();
                    area.push(Pos2::new(ok_pts.last().unwrap().x, bottom));
                    area.push(Pos2::new(ok_pts[0].x, bottom));
                    p.add(egui::Shape::convex_polygon(area, pt::a(Tone::Green.c500(), 0.12), Stroke::NONE));
                    p.add(egui::Shape::line(ok_pts.clone(), Stroke::new(2.0, Tone::Green.c500())));
                    p.add(egui::Shape::line(fail_pts.clone(), Stroke::new(1.6, Tone::Rose.c500())));
                } else if let Some(pt0) = ok_pts.first() {
                    p.circle_filled(*pt0, 2.5, Tone::Green.c500());
                }
                let rate = if sum_ok + sum_fail > 0 { sum_ok as f64 / (sum_ok + sum_fail) as f64 * 100.0 } else { 0.0 };
                let foot_l = format!("成功率 {:.1}% · 总 {} 次", rate, group_num(sum_ok + sum_fail));
                pt::tmono_l(&p, &foot_l, bx0, r.max.y - 18.0, 10.5, muted);
                if let Some(last) = ser.last() {
                    let foot_r = format!("最新点 {}", fmt_hm(jint(last, "ts")));
                    pt::tmono_r(&p, &foot_r, bx1, r.max.y - 18.0, 10.5, muted);
                }
            }
        }
        // ----- 右：健康度与出口分布 -----
        {
            let r = Rect::from_min_size(Pos2::new(x + lw + rgap, row_y), Vec2::new(rw, row_h));
            pt::card_shadow(&p, r, 16);
            pt::boxed(&p, r, 16, pt::card_bg(col), Stroke::new(1.0, pt::a(col.border, if dark { 1.0 } else { 0.78 })));
            let head_h = 58.0;
            pt::paint_tex_cr(&p, &self.grads.band, Rect::from_min_size(r.min, Vec2::new(r.width(), head_h)), CornerRadius { nw: 16, ne: 16, sw: 0, se: 0 }, Stroke::NONE);
            p.hline(r.x_range(), r.min.y + head_h, Stroke::new(1.0, pt::mix(col.border, col.accent, if dark { 0.25 } else { 0.22 })));
            pt::tl(&p, "健康度与出口分布", r.min.x + 22.0, r.min.y + 15.0, 13.0, true, ink);
            let ttw = pt::tw(&p, "健康度与出口分布", &pt::bold_font(13.0));
            let use_req = total_req > 0;
            let sub = if use_req { "基于实时调用成功率" } else { "基于站池存活与出口地域" };
            pt::tl(&p, sub, r.min.x + 22.0 + ttw + 12.0, r.min.y + 15.0, 11.5, false, muted);
            // 第二行：图标组 + 百分比胶囊 + ×
            let row2 = r.min.y + 39.0;
            let mut ix = r.min.x + 18.0;
            for (k, ic) in [Icon::Gauge, Icon::BarChart, Icon::PieChart].iter().enumerate() {
                let active = k == 0;
                let ir = Rect::from_min_size(Pos2::new(ix, row2 - 11.0), Vec2::new(22.0, 22.0));
                if active {
                    pt::shadow(&p, ir, 6, [0, 1], 2, Color32::from_rgba_unmultiplied(15, 23, 42, 26));
                    pt::boxed(&p, ir, 6, col.surface, Stroke::new(1.0, pt::a(col.border, 0.8)));
                }
                pt::icon(&p, Rect::from_center_size(ir.center(), Vec2::splat(13.0)), *ic, if active { ink } else { pt::a(muted, 0.85) }, 1.4);
                ix += 26.0;
            }
            let h_tone = if health >= 85.0 {
                Tone::Green
            } else if health >= 55.0 {
                Tone::Amber
            } else {
                Tone::Rose
            };
            let pill_lbl = if use_req { format!("成功率 {:.0}%", health) } else { format!("站点 {:.0}%", site_ratio) };
            {
                let f = pt::bold_font(11.5);
                let pw = pt::tw(&p, &pill_lbl, &f) + 20.0;
                let pr = Rect::from_min_size(Pos2::new(ix + 11.0, row2 - 10.5), Vec2::new(pw, 21.0));
                p.rect_filled(pr, CornerRadius::same(11), pt::a(h_tone.c500(), if dark { 0.22 } else { 0.17 }));
                pt::tm(&p, &pill_lbl, pr.center().x, pr.center().y, 11.5, true, if dark { h_tone.c500() } else { h_tone.c600() });
            }
            pt::icon(&p, Rect::from_center_size(Pos2::new(r.max.x - 26.0, row2), Vec2::splat(12.0)), Icon::X, pt::a(muted, 0.8), 1.4);
            // 环形图
            let dc = Pos2::new(r.min.x + 62.4, r.min.y + 128.8);
            let ring_r: f32 = 30.0;
            let stroke_w: f32 = 6.4;
            let track_c = if dark { Color32::from_rgba_unmultiplied(255, 255, 255, 20) } else { Color32::from_rgba_unmultiplied(128, 128, 145, 42) };
            p.circle_stroke(dc, ring_r, Stroke::new(stroke_w, track_c));
            let frac = (health / 100.0).clamp(0.0, 1.0) as f32;
            let arc_c = h_tone.c500();
            if frac > 0.0 {
                let total_deg: f32 = frac * 360.0;
                let steps = ((total_deg / 3.0).ceil() as usize).max(2);
                let mut pts = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let ang = (-90.0 + total_deg * i as f32 / steps as f32).to_radians();
                    pts.push(Pos2::new(dc.x + ring_r * ang.cos(), dc.y + ring_r * ang.sin()));
                }
                p.add(egui::Shape::line(pts.clone(), Stroke::new(stroke_w, arc_c)));
                // 圆角端帽
                p.circle_filled(pts[0], stroke_w / 2.0, arc_c);
                p.circle_filled(*pts.last().unwrap(), stroke_w / 2.0, arc_c);
            }
            pt::tm(&p, &format!("{:.0}%", health), dc.x, dc.y - 4.0, 16.0, true, ink);
            pt::tm(&p, if use_req { "成功率" } else { "活站率" }, dc.x, dc.y + 10.5, 10.0, false, muted);
            // 右侧三行状态
            let lx = r.min.x + 112.0;
            let vx = r.max.x - 16.0;
            let rows = [
                ("通配兜底", if wildcard { "已启用".to_string() } else { "已关闭".to_string() }, if wildcard { ink } else { muted }, false),
                ("代理作用域", if scope.is_empty() { "-".to_string() } else { scope.clone() }, ink, true),
                ("签到异常", if failing > 0 { format!("{} 站", group_num(failing)) } else { "无异常".to_string() }, if failing > 0 { Tone::Rose.c500() } else { Tone::Green.c600() }, false),
            ];
            for (i, (lab, val, vc, mono_flag)) in rows.iter().enumerate() {
                let ry = r.min.y + 104.0 + i as f32 * 23.0;
                pt::tl(&p, lab, lx, ry, 11.5, false, muted);
                if *mono_flag {
                    pt::tmono_r(&p, val, vx, ry, 11.5, *vc);
                } else {
                    pt::tr(&p, val, vx, ry, 11.5, failing > 0 && i == 2, *vc);
                }
            }
            // 分隔线 + 活跃代理地区 Top 5
            p.hline((r.min.x + 20.0)..=(r.max.x - 20.0), r.min.y + 176.0, Stroke::new(1.0, pt::a(col.border, 0.85)));
            pt::tl(&p, "活跃代理地区 Top 5", r.min.x + 22.0, r.min.y + 194.0, 11.5, false, muted);
            let link = "管理出口 →";
            let lf = pt::bold_font(11.5);
            let lw_ = pt::tw(&p, link, &lf);
            let lrect = Rect::from_min_size(Pos2::new(r.max.x - 22.0 - lw_ - 4.0, r.min.y + 183.0), Vec2::new(lw_ + 8.0, 22.0));
            let lr = ui.interact(lrect, egui::Id::new("ov_manage_pool"), Sense::click());
            let lc = if lr.hovered() { if dark { pt::sky400() } else { pt::sky500() } } else if dark { pt::sky400() } else { pt::sky600() };
            if lr.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            p.text(Pos2::new(r.max.x - 22.0, r.min.y + 194.0), Align2::RIGHT_CENTER, link, lf, lc);
            if lr.clicked() {
                go_view = Some(View::Pool);
            }
            // 地域条（超出卡片底部则裁切，和旧版 overflow-hidden 一致）
            let countries = jarr(&pool, "countries");
            let max_n = countries.iter().map(|c| jf(c, "n")).fold(1.0f64, f64::max);
            let clip = p.with_clip_rect(Rect::from_min_max(Pos2::new(r.min.x, r.min.y + head_h), Pos2::new(r.max.x, r.max.y - 1.0)));
            let bar_x0 = r.min.x + 54.0;
            let bar_x1 = r.max.x - 62.0;
            for (i, c) in countries.iter().take(5).enumerate() {
                let ry = r.min.y + 217.0 + i as f32 * 21.0;
                let code = jstr(c, "code");
                let code = if code.is_empty() { "??" } else { code };
                let code_str = if code == "??" { "??".to_string() } else { code.to_uppercase() };
                let n = jf(c, "n");
                clip.text(Pos2::new(r.min.x + 22.0, ry), Align2::LEFT_CENTER, &code_str, FontId::monospace(11.5), ink);
                let track = Rect::from_min_size(Pos2::new(bar_x0, ry - 3.0), Vec2::new(bar_x1 - bar_x0, 6.0));
                clip.rect_filled(track, CornerRadius::same(3), if dark { Color32::from_rgba_unmultiplied(255, 255, 255, 16) } else { Color32::from_rgb(236, 240, 244) });
                let frac_w = ((n / max_n).max(0.04) as f32 * track.width()).max(6.0);
                let fill = Rect::from_min_size(track.min, Vec2::new(frac_w.min(track.width()), 6.0));
                let mut rs = egui::epaint::RectShape::new(fill, CornerRadius::same(3), Color32::WHITE, Stroke::NONE, StrokeKind::Inside);
                rs = rs.with_texture(self.grads.region.id(), Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)));
                clip.add(egui::Shape::Rect(rs));
                clip.text(Pos2::new(r.max.x - 16.0, ry), Align2::RIGHT_CENTER, fmt_int(n.round() as i64), FontId::monospace(10.5), muted);
            }
        }

        // ================= 交互结果落地 =================
        if let Some(t) = copy_text {
            ui.ctx().copy_text(t);
        }
        if post_test {
            self.api.post("/api/test", Some(json!({"model": "glm-flash", "prompt": "ping"})), Some("自检完成".into()), vec!["stats", "series", "view"]);
        }
        if post_speed {
            self.api.post("/api/proxy/refresh", Some(json!({"verify": true, "limit": 0})), Some("已触发出口测速".into()), vec!["stats", "series", "view"]);
        }
        if post_reload {
            self.api.post("/api/reload", None, Some("配置已重载".into()), vec!["stats", "series", "view"]);
        }
        if let Some(m) = new_min {
            self.series_min = m;
            let path = format!("/api/series?minutes={}", self.series_min);
            self.fail_at.remove("series");
            self.api.get_force("series", &path);
        }
        if let Some(v) = go_view {
            self.set_view(v);
        }
        if let Some(t) = toast_msg {
            self.toast = Some((t, Instant::now()));
        }
    }

    // ---------- 接入站点 ----------
    fn view_groups(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(ui, col, "接入站点", "站点、分组、可用性与测速的统一运维入口");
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
        page_header(ui, col, "账号运维", "托管账号、状态筛选与批量操作");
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
        page_header(
            ui,
            col,
            "登录反代",
            "订阅凭证与反代登录会话 · WorkBuddy / Trae SOLO / Codex / Gemini / Qoder / CodeArts 等 · 默认关闭零开销",
        );
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        if data.is_null() {
            empty_hint(ui, col, true, "暂无数据");
            return;
        }
        let base_url = self.base_url.clone();
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        let mut dels: Vec<(String, String)> = Vec::new();
        let mut logins: Vec<(String, String)> = Vec::new();
        let mut refresh_view = false;
        let mut open_panel = false;
        let mut token_sel: Option<(String, String)> = None;
        let any_on = jbool(&data, "any_enabled");
        ui.horizontal_wrapped(|ui| {
            if any_on {
                pill(ui, col, &format!("已激活 {} 个反代池", jint(&data, "active_pools")), col.ok());
            } else {
                pill(ui, col, "全部关闭（零内存占用）", col.muted);
            }
            ui.label(
                RichText::new(format!(
                    "账号总数 {} · 用浏览器 OAuth / 设备码授权，或一键导入本机凭证、手动粘贴 Token",
                    jint(&data, "total_accounts")
                ))
                .size(11.8)
                .color(col.muted),
            );
            if ui.button("刷新状态").clicked() {
                refresh_view = true;
            }
            if ui.button("打开 Web 面板").clicked() {
                open_panel = true;
            }
        });
        ui.add_space(8.0);

        // ---------- §4.438 登录流程卡片（OAuth 浏览器回调 / 设备码） ----------
        if let Some(mut fl) = self.sub_flow.clone() {
            let mut cancel_flow = false;
            let mut reopen = false;
            let mut copy_code = false;
            let mut submit_cb = false;
            card(ui, col, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("授权登录：{}（{}）", fl.provider_name, fl.mode))
                            .size(13.5)
                            .strong()
                            .color(col.ink),
                    );
                    match fl.status.as_str() {
                        "pending" => pill(ui, col, "等待授权…", col.warn()),
                        "done" => pill(ui, col, "登录成功", col.ok()),
                        _ => pill(ui, col, "失败", col.bad()),
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            cancel_flow = true;
                        }
                    });
                });
                if fl.status == "error" || !fl.error.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("登录失败：{}", fl.error)).size(12.0).color(col.bad()));
                } else if fl.status == "done" {
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("登录成功：{}", fl.account_label)).size(12.0).color(col.ok()));
                } else {
                    if !fl.user_code.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new("在打开的网页中输入以下一次性授权码：").size(12.0).color(col.muted));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&fl.user_code).size(18.0).strong().monospace().color(col.ink));
                            if ui.button("复制授权码").clicked() {
                                copy_code = true;
                            }
                            if !fl.verification_uri.is_empty() && ui.button("打开验证页").clicked() {
                                let _ = crate::open_external(&fl.verification_uri);
                            }
                        });
                    }
                    if !fl.auth_url.is_empty() {
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("授权地址：{}", trunc(&fl.auth_url, 96))).size(11.4).color(col.muted));
                            if ui.button("重新打开浏览器").clicked() {
                                reopen = true;
                            }
                        });
                    }
                    if fl.mode == "browser" {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("等待浏览器本地回环回调中… 若浏览器跳回无法访问的端口，可将地址栏完整 URL 粘贴到此处手动完成：")
                                .size(11.8)
                                .color(col.muted),
                        );
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut fl.callback_in)
                                    .desired_width(520.0)
                                    .hint_text("http://127.0.0.1:.../authorize?code=...")
                                    .font(pt::ui_font(12.0)),
                            );
                            let ok_btn = ui.add_enabled(!fl.callback_in.trim().is_empty(), egui::Button::new("提交回调"));
                            if ok_btn.clicked() {
                                submit_cb = true;
                            }
                        });
                    } else {
                        ui.add_space(4.0);
                        ui.label(RichText::new("已自动轮询授权状态（每 2 秒），请在新的浏览器标签页完成授权…").size(11.8).color(col.muted));
                    }
                }
            });
            if copy_code {
                ui.ctx().copy_text(fl.user_code.clone());
                self.toast = Some((format!("已复制授权码 {}", fl.user_code), Instant::now()));
            }
            if reopen && !fl.auth_url.is_empty() {
                let _ = crate::open_external(&fl.auth_url);
            }
            if submit_cb {
                let url = fl.callback_in.trim().to_string();
                if !url.is_empty() {
                    ops.push((
                        format!("/api/subs/login/{}", enc(&fl.flow_id)),
                        Some(json!({"callback_url": url})),
                        String::new(),
                    ));
                }
            }
            if cancel_flow {
                self.sub_flow = None;
            } else if let Some(cur) = self.sub_flow.as_mut() {
                cur.callback_in = fl.callback_in.clone();
            }
            ui.add_space(8.0);
        }

        // ---------- §4.438 手动粘贴 Token 导入表单 ----------
        if let Some((pid, pname)) = self.sub_token_pkg.clone() {
            let mut form = self.sub_token.clone();
            let mut save = false;
            let mut cancel = false;
            card(ui, col, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("导入 {pname} 凭证（手动粘贴 Token）")).size(13.5).strong().color(col.ink));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
                ui.add_space(4.0);
                egui::Grid::new("sub_token_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label(RichText::new("账号备注名").size(12.0).color(col.muted));
                    ui.add(egui::TextEdit::singleline(&mut form.label).desired_width(340.0).hint_text("账号备注名（如 主号 / 团队号）").font(pt::ui_font(12.0)));
                    ui.end_row();
                    ui.label(RichText::new("user_id").size(12.0).color(col.muted));
                    ui.add(egui::TextEdit::singleline(&mut form.user_id).desired_width(340.0).hint_text("可选").font(pt::ui_font(12.0)));
                    ui.end_row();
                    ui.label(RichText::new("enterprise_id").size(12.0).color(col.muted));
                    ui.add(egui::TextEdit::singleline(&mut form.enterprise_id).desired_width(340.0).hint_text("可选（企业号）").font(pt::ui_font(12.0)));
                    ui.end_row();
                    ui.label(RichText::new("domain").size(12.0).color(col.muted));
                    ui.add(egui::TextEdit::singleline(&mut form.domain).desired_width(340.0).hint_text("可选（私有化域名）").font(pt::ui_font(12.0)));
                    ui.end_row();
                    ui.label(RichText::new("project_id").size(12.0).color(col.muted));
                    ui.add(egui::TextEdit::singleline(&mut form.project_id).desired_width(340.0).hint_text("可选").font(pt::ui_font(12.0)));
                    ui.end_row();
                    ui.label(RichText::new("base_url_override").size(12.0).color(col.muted));
                    ui.add(egui::TextEdit::singleline(&mut form.base_url_override).desired_width(340.0).hint_text("可选（自定义 API 基址）").font(pt::ui_font(12.0)));
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.label(RichText::new("access_token（必填）").size(12.0).color(col.muted));
                ui.add(
                    egui::TextEdit::multiline(&mut form.access_token)
                        .desired_width(f32::INFINITY)
                        .desired_rows(3)
                        .hint_text("access_token / Cloud-IDE-JWT / sk-ant-oat...")
                        .font(pt::mono_font(11.5)),
                );
                ui.add_space(4.0);
                ui.label(RichText::new("refresh_token（可选，用于自动续期）").size(12.0).color(col.muted));
                ui.add(
                    egui::TextEdit::singleline(&mut form.refresh_token)
                        .desired_width(f32::INFINITY)
                        .hint_text("refresh_token（可选）")
                        .font(pt::mono_font(11.5)),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let can = !form.access_token.trim().is_empty();
                    if ui.add_enabled(can, egui::Button::new("保存并导入")).clicked() {
                        save = true;
                    }
                    if !can {
                        ui.label(RichText::new("请先填写 access_token").size(11.4).color(col.muted));
                    }
                });
            });
            self.sub_token = form;
            if cancel {
                self.sub_token_pkg = None;
                self.sub_token = SubTokenForm::default();
            } else if save {
                let f = &self.sub_token;
                let mut body = serde_json::Map::new();
                for (k, v) in [
                    ("access_token", &f.access_token),
                    ("refresh_token", &f.refresh_token),
                    ("label", &f.label),
                    ("user_id", &f.user_id),
                    ("enterprise_id", &f.enterprise_id),
                    ("domain", &f.domain),
                    ("project_id", &f.project_id),
                    ("base_url_override", &f.base_url_override),
                ] {
                    let t = v.trim();
                    if !t.is_empty() {
                        body.insert(k.to_string(), Value::String(t.to_string()));
                    }
                }
                ops.push((
                    format!("/api/subs/{}/import-token", enc(&pid)),
                    Some(Value::Object(body)),
                    format!("已导入并启用 {pname} 账号"),
                ));
                self.sub_token_pkg = None;
                self.sub_token = SubTokenForm::default();
            }
            ui.add_space(8.0);
        }

        // ---------- 提供商卡片 ----------
        let providers = jarr(&data, "providers").to_vec();
        for (i, p) in providers.iter().enumerate() {
            let id = jstr(p, "id").to_string();
            let name = jstr(p, "name").to_string();
            let on = jbool(p, "enabled");
            let mob = jbool(p, "supports_browser_oauth");
            let mdev = jbool(p, "supports_device_code");
            let mloc = jbool(p, "supports_local_import");
            card(ui, col, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&name).size(14.0).strong().color(col.ink));
                    ui.label(
                        RichText::new(format!("{}*", jstr(p, "prefix")))
                            .size(11.5)
                            .color(col.muted)
                            .monospace(),
                    );
                    if on {
                        pill(
                            ui,
                            col,
                            &format!("已启用 · {}/{} 可用", jint(p, "active_count"), jint(p, "account_count")),
                            col.ok(),
                        );
                    } else {
                        pill(ui, col, "未启用（零开销）", col.muted);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(if on { "停用" } else { "启用" }).clicked() {
                            ops.push((
                                format!("/api/subs/{}/toggle", enc(&id)),
                                Some(json!({"enabled": !on})),
                                if on { "反代已停用".into() } else { "反代已启用".into() },
                            ));
                        }
                    });
                });
                ui.add_space(2.0);
                ui.label(RichText::new(jstr(p, "description")).size(12.2).color(col.muted));
                let models = jarr(p, "models");
                if !models.is_empty() {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for m in models.iter().take(8) {
                            if let Some(ms) = m.as_str() {
                                ui.label(
                                    RichText::new(format!(" {ms} "))
                                        .size(10.8)
                                        .color(col.info())
                                        .background_color(pt::a(col.info(), 0.10)),
                                );
                            }
                        }
                        if models.len() > 8 {
                            ui.label(RichText::new(format!("+{}", models.len() - 8)).size(10.8).color(col.muted));
                        }
                    });
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if mloc && ui.button("一键本机导入").clicked() {
                        ops.push((
                            format!("/api/subs/{}/import-local", enc(&id)),
                            Some(json!({})),
                            String::new(),
                        ));
                    }
                    if mob && ui.button("浏览器 OAuth 登录").clicked() {
                        logins.push((id.clone(), "browser".to_string()));
                    }
                    if mdev && ui.button("Device Code 授权").clicked() {
                        logins.push((id.clone(), "device".to_string()));
                    }
                    if ui.button("手动导入 Token").clicked() {
                        token_sel = Some((id.clone(), name.clone()));
                    }
                    let can_checkin = matches!(
                        id.as_str(),
                        "workbuddy" | "workbuddy_intl" | "trae" | "qoder" | "codearts" | "doubao"
                    );
                    if can_checkin && jint(p, "account_count") > 0 {
                        if ui.button("签到 & 领活动").clicked() {
                            ops.push((
                                format!("/api/subs/{}/checkin", enc(&id)),
                                Some(json!({})),
                                "签到完成".into(),
                            ));
                        }
                    }
                });
                let accts = jarr(p, "accounts");
                if !accts.is_empty() {
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);
                    for (ai, a) in accts.iter().enumerate() {
                        let aid = jstr(a, "id").to_string();
                        let a_on = jbool(a, "enabled");
                        let has_ref = jbool(a, "has_refresh");
                        let relog = jbool(a, "needs_relogin");
                        let label = a
                            .get("label")
                            .and_then(|x| x.as_str())
                            .or_else(|| a.get("name").and_then(|x| x.as_str()))
                            .unwrap_or("-")
                            .to_string();
                        let armed = self
                            .sub_confirm
                            .as_ref()
                            .map(|(cp, ca)| cp == &id && ca == &aid)
                            .unwrap_or(false);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(trunc(&label, 30)).size(12.2).strong().color(col.ink));
                            let tail = jstr(a, "token_tail");
                            if !tail.is_empty() {
                                ui.label(RichText::new(format!("…{tail}")).size(10.8).color(col.muted).monospace());
                            }
                            if relog {
                                pill(ui, col, "需重新登录", col.bad());
                            } else if !a_on {
                                pill(ui, col, "已停用", col.muted);
                            } else if has_ref {
                                pill(ui, col, "自动续期", col.ok());
                            } else {
                                pill(ui, col, "静态 Token", col.info());
                            }
                            if jint(a, "ok_count") > 0 {
                                ui.label(RichText::new(format!("成功 {}", jint(a, "ok_count"))).size(11.0).color(col.ok()));
                            }
                            if jint(a, "fail_count") > 0 {
                                ui.label(RichText::new(format!("失败 {}", jint(a, "fail_count"))).size(11.0).color(col.bad()));
                            }
                            let exp = jint(a, "expires_at") as u64;
                            if exp > 1000 {
                                let nowu = now_secs() as u64;
                                let rem = exp.saturating_sub(nowu);
                                let txt = if rem == 0 {
                                    "已过期".to_string()
                                } else if rem >= 3600 {
                                    format!("剩余 {}h{}m", rem / 3600, (rem % 3600) / 60)
                                } else {
                                    format!("剩余 {}m", rem / 60)
                                };
                                ui.label(RichText::new(txt).size(10.8).color(if rem == 0 { col.bad() } else { col.muted }));
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if armed {
                                    if ui.button("确认删除").clicked() {
                                        dels.push((
                                            format!("/api/subs/{}/accounts/{}", enc(&id), enc(&aid)),
                                            "账号已删除".into(),
                                        ));
                                        self.sub_confirm = None;
                                    }
                                    if ui.button("取消").clicked() {
                                        self.sub_confirm = None;
                                    }
                                } else {
                                    if ui.button("删除").clicked() {
                                        self.sub_confirm = Some((id.clone(), aid.clone()));
                                    }
                                    if ui.button(if a_on { "停用" } else { "启用" }).clicked() {
                                        ops.push((
                                            format!("/api/subs/{}/accounts/{}", enc(&id), enc(&aid)),
                                            Some(json!({"enabled": !a_on})),
                                            if a_on { "账号已停用".into() } else { "账号已启用".into() },
                                        ));
                                    }
                                    if ui.button("刷新").clicked() {
                                        ops.push((
                                            format!("/api/subs/{}/accounts/{}/refresh", enc(&id), enc(&aid)),
                                            Some(json!({})),
                                            "令牌已刷新".into(),
                                        ));
                                    }
                                }
                            });
                        });
                        let mut notes: Vec<(String, Color32)> = Vec::new();
                        if relog {
                            let r = jstr(a, "relogin_reason");
                            notes.push((if r.is_empty() { "该账号的刷新凭证已失效，请重新登录或重新导入".to_string() } else { r.to_string() }, col.bad()));
                        }
                        let le = jstr(a, "last_error");
                        if !le.is_empty() {
                            notes.push((format!("最近错误：{}", trunc(le, 120)), col.bad()));
                        }
                        let uid = jstr(a, "user_id");
                        if !uid.is_empty() {
                            notes.push((format!("user_id {uid}"), col.muted));
                        }
                        let tags: Vec<String> = jarr(a, "tags").iter().filter_map(|t| t.as_str().map(|x| x.to_string())).collect();
                        if !tags.is_empty() {
                            notes.push((format!("标签 {}", tags.join(" · ")), col.muted));
                        }
                        if !notes.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                ui.add_space(2.0);
                                for (t, c) in notes {
                                    ui.label(RichText::new(t).size(11.0).color(c));
                                }
                            });
                        }
                        if ai + 1 < accts.len() {
                            ui.add_space(2.0);
                            ui.separator();
                        }
                    }
                    if accts.len() > 0 {
                        ui.label(
                            RichText::new(format!(
                                "共 {} 个账号 · 每 3 分钟自动为到期/临期账号续期（改进了失败标记与需重新登录提示）",
                                accts.len()
                            ))
                            .size(10.8)
                            .color(col.muted),
                        );
                    }
                }
            });
            ui.add_space(8.0);
            let _ = i;
        }

        if let Some(sel) = token_sel {
            self.sub_token_pkg = Some(sel);
            self.sub_token = SubTokenForm::default();
        }
        for (pid, mode) in logins {
            let path = format!("/api/subs/{}/login", enc(&pid));
            self.api.post(&path, Some(json!({"mode": mode})), None, vec!["stats", "series", "view"]);
        }
        for (path, toast) in dels {
            self.api.delete(&path, Some(toast), vec!["stats", "series", "view"]);
        }
        if refresh_view {
            self.fail_at.remove("subscriptions");
            self.api.get_force("subscriptions", "/api/subs");
            self.api.get_force("stats", "/api/stats?lite=1");
        }
        if open_panel {
            let _ = crate::open_external(&base_url);
        }
        apply_ops(self, &ops);
    }

    fn view_clients(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(ui, col, "接入客户端", "已接入的客户端与调用配额");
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
        page_header(ui, col, "可用模型", "模型别名、路由映射与可用性");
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
        page_header(ui, col, "监控与流水", "实时请求日志与调用流水");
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
        page_header(ui, col, "调用历史", "历史调用记录与失败重试");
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
        page_header(ui, col, "签到中心", "每日签到执行状态与积分入账");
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
        page_header(ui, col, "代理出口池", "出口节点库存、存活与地域分布");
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
        page_header(ui, col, "生态与账本", "账本、额度与生态联动");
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
        page_header(ui, col, "插件市场", "已安装插件与社区市场");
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
        // §4.438：插件选项编辑器状态（已安装插件每个都有「选项」入口）
        let opt_pkg_cur = self.opt_pkg.clone();
        let mut opt_text = self.opt_text.clone();
        let mut opt_err = self.opt_err.clone();
        let mut opt_open: Option<(String, String)> = None;
        let mut opt_close = false;
        let mut opt_save = false;
        let mut opt_saved_msg: Option<String> = None;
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
                    let kind = jstr(p, "kind").to_string();
                    let editing = opt_pkg_cur.as_deref() == Some(pkg.as_str());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(jstr(p, "name")).size(12.8).strong().color(col.ink));
                        ui.label(RichText::new(format!("{} · v{}", kind, jstr(p, "version"))).size(11.4).color(col.muted));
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
                            // 只有 kind == "page" 的插件会提供独立页面；其它类型（middleware / tools / agent / provider）不产生界面入口
                            if on && kind == "page" && ui.button("打开页面").clicked() {
                                let url = format!("{}/api/plugins/market/page?package={}", self.base_url, enc(jstr(p, "package")));
                                let _ = crate::open_external(&url);
                            }
                            // §4.438：每个已安装插件都有「选项」配置入口（zcode 的 free_first 等）
                            if ui.button(if editing { "关闭选项" } else { "选项" }).clicked() {
                                if editing {
                                    opt_close = true;
                                } else {
                                    let cur = p.get("options").cloned().unwrap_or_else(|| json!({}));
                                    let txt = serde_json::to_string_pretty(&cur).unwrap_or_else(|_| "{}".into());
                                    opt_open = Some((pkg.clone(), txt));
                                }
                            }
                        });
                    });
                    ui.label(RichText::new(trunc(jstr(p, "description"), 140)).size(11.6).color(col.muted));
                    if editing {
                        ui.add_space(6.0);
                        egui::Frame::new()
                            .fill(pt::mix(col.surface, col.ink, 0.025))
                            .stroke(Stroke::new(1.0, col.border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new(format!("编辑 {} 的 JSON 选项", jstr(p, "name")))
                                        .size(12.0)
                                        .strong()
                                        .color(col.ink),
                                );
                                if kind == "provider" {
                                    ui.label(
                                        RichText::new("provider 插件选项随插件加载：例如 zcode 的 free_first 控制是否优先使用免费额度（true = 优先免费额度）")
                                            .size(11.2)
                                            .color(col.muted),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new("对应 magpie 中间件的 ctx.options，例如 model-map 的 {\"mapping\": {...}}")
                                            .size(11.2)
                                            .color(col.muted),
                                    );
                                }
                                // zcode：给 free_first 一个显式开关，避免手写 JSON
                                if pkg.contains("zcode") {
                                    let parsed: Value = serde_json::from_str(if opt_text.trim().is_empty() { "{}" } else { opt_text.trim() }).unwrap_or_else(|_| json!({}));
                                    let mut ff = parsed.get("free_first").and_then(|v| v.as_bool()).unwrap_or(true);
                                    if ui.checkbox(&mut ff, RichText::new("优先用免费额度（free_first）").size(12.0).color(col.ink)).changed() {
                                        let mut m = match serde_json::from_str::<Value>(if opt_text.trim().is_empty() { "{}" } else { opt_text.trim() }) {
                                            Ok(Value::Object(m)) => m,
                                            _ => serde_json::Map::new(),
                                        };
                                        m.insert("free_first".into(), Value::Bool(ff));
                                        opt_text = serde_json::to_string_pretty(&Value::Object(m)).unwrap_or_else(|_| "{}".into());
                                    }
                                }
                                ui.add_space(4.0);
                                ui.add(
                                    egui::TextEdit::multiline(&mut opt_text)
                                        .code_editor()
                                        .font(pt::mono_font(11.5))
                                        .desired_rows(6)
                                        .desired_width(f32::INFINITY),
                                );
                                if let Some(e) = &opt_err {
                                    ui.label(RichText::new(e).size(11.4).color(col.bad()));
                                }
                                ui.horizontal(|ui| {
                                    if ui.button("保存选项").clicked() {
                                        opt_save = true;
                                    }
                                    if ui.button("取消").clicked() {
                                        opt_close = true;
                                    }
                                    let defs = p.get("default_options").cloned().unwrap_or(Value::Null);
                                    if defs.as_object().map(|o| !o.is_empty()).unwrap_or(false) {
                                        ui.label(RichText::new(format!("默认选项 {}", defs)).size(10.8).color(col.muted));
                                    }
                                });
                            });
                        ui.add_space(4.0);
                    }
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
                let installed: Vec<(String, String, bool)> = jarr(&data, "installed")
                    .iter()
                    .map(|p| (jstr(p, "package").to_string(), jstr(p, "kind").to_string(), jbool(p, "enabled")))
                    .collect();
                let shown = list.len().min(self.market_show);
                if list.is_empty() {
                    empty_hint(ui, col, false, "没有匹配的插件");
                }
                for p in list.iter().take(shown) {
                    let pkg = jstr(p, "package").to_string();
                    let hit = installed.iter().find(|(x, _, _)| x == &pkg);
                    let has = hit.is_some();
                    let page_ready = hit.map(|(_, k, on)| k == "page" && *on).unwrap_or(false);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(jstr(p, "name")).size(12.8).strong().color(col.ink));
                        ui.label(RichText::new(format!("{} · {}", jstr(p, "kind"), pkg)).size(11.4).color(col.muted).monospace());
                        if jbool(p, "community") {
                            pill(ui, col, "社区", col.info());
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if has {
                                pill(ui, col, "已安装", col.ok());
                                if page_ready && ui.button("打开页面").clicked() {
                                    let url = format!("{}/api/plugins/market/page?package={}", self.base_url, enc(jstr(p, "package")));
                                    let _ = crate::open_external(&url);
                                }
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
        // ---------- §4.438 选项编辑器状态落盘 ----------
        if let Some((pkg, txt)) = opt_open {
            self.opt_pkg = Some(pkg.clone());
            opt_text = txt;
            opt_err = None;
        }
        if opt_close {
            self.opt_pkg = None;
            self.opt_text.clear();
            self.opt_err = None;
        } else {
            self.opt_text = opt_text.clone();
            self.opt_err = opt_err.clone();
        }
        if opt_save {
            if let Some(pkg) = self.opt_pkg.clone() {
                let raw = if opt_text.trim().is_empty() { "{}" } else { opt_text.trim() };
                match serde_json::from_str::<Value>(raw) {
                    Ok(v) if v.is_object() => {
                        self.opt_err = None;
                        opt_saved_msg = Some(format!("已保存 {} 的选项", pkg));
                        ops.push((
                            "/api/plugins/market/options".into(),
                            Some(json!({"package": pkg, "options": v})),
                            "已保存插件选项".into(),
                        ));
                    }
                    Ok(_) => {
                        self.opt_err = Some("插件选项必须是 JSON 对象（{...}）".into());
                    }
                    Err(e) => {
                        self.opt_err = Some(format!("选项不是合法 JSON：{e}"));
                    }
                }
            }
        }
        if let Some(m) = opt_saved_msg {
            self.toast = Some((m, Instant::now()));
        }
        apply_ops(self, &ops);
    }

    fn view_settings(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(ui, col, "设置与调试", "入口配置、主题与系统调试");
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
                        self.grads = Grads::build(&self.ctx, &self.col());
                        save_prefs(t.id, self.view.id());
                        self.ctx.request_repaint();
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
