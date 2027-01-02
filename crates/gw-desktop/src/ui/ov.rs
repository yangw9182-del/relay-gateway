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
const HEADER_H: f32 = 48.0;
const TITLE_H: f32 = 38.0;
const ROW_H: f32 = dash::ROW_PITCH;
/// v0.2.666：概览专属的最近调用缓存 key / 路径 / 刷新周期。
/// 独立于日志页的共享 `calls` key，避免日志筛选（only_fail / q / protocol）污染首页最近调用与失败诊断。
const OV_CALLS_KEY: &str = "ov_calls";
const OV_CALLS_PATH: &str = "/api/calls?limit=60";
const OV_STATS_KEY: &str = "stats";
const OV_STATS_PATH: &str = "/api/stats?lite=1";
/// 聚焦时 5 秒（与后端 lite 缓存 2 秒桶 / 控制台心跳同档）；失焦时放宽到 15 秒减少后台请求。
const OV_TTL_FOCUSED: f64 = 5.0;
const OV_TTL_UNFOCUSED: f64 = 15.0;

/// v0.2.666：概览是否需要拉取 `/api/calls` 明细（最近调用 / 失败诊断两块消费 `OvData::calls`）。
fn ov_calls_wanted(has_calls: bool, has_fail_rank: bool) -> bool {
    has_calls || has_fail_rank
}

/// v0.2.666：窗口隐藏或最小化时不发起概览专属请求（空闲零轮询）。
fn ov_should_poll(hidden: bool, minimized: bool) -> bool {
    !hidden && !minimized
}

/// v0.2.666：概览刷新 TTL：聚焦 5s、失焦 15s（纯 bool 分支，保守少请求）。
fn ov_refresh_ttl(focused: bool) -> f64 {
    if focused { OV_TTL_FOCUSED } else { OV_TTL_UNFOCUSED }
}

/// v0.2.669：刷新按钮强制重拉 `ov_calls` 的纯条件 —— 仅当需要调用流水、当前可轮询
/// （未隐藏 / 未最小化）且没有在途请求时才发；避免隐藏或最小化状态下被强制请求穿透。
fn ov_should_force_calls(need_calls: bool, poll: bool, inflight: bool) -> bool {
    need_calls && poll && !inflight
}

/// v0.2.670：写操作（POST / DELETE）是否仍在途；ui.rs 的 after 列表未把 `ov_calls` 纳入 wants，
/// 由概览在写操作完成后再补刷一次专属调用流水。
fn ov_is_write_inflight_key(key: &str) -> bool {
    key.starts_with("POST ") || key.starts_with("DELETE ")
}

/// v0.2.670：写操作完成后补刷 `ov_calls` 的纯条件 —— 有待补刷标记、仍消费调用流水、
/// 当前可轮询（未隐藏 / 未最小化）且没有写操作在途；确保补刷请求排在 after 刷新之后。
fn ov_should_refresh_calls_after_post(
    pending: bool,
    need_calls: bool,
    poll: bool,
    write_inflight: bool,
) -> bool {
    pending && need_calls && poll && !write_inflight
}

/// v0.2.671：写操作完成后的补刷还需避让在途的 `ov_calls` GET —— 若已有请求在飞
/// （可能是写操作前发出的旧快照），先保留待补刷标记，等该请求返回并唤醒下一帧后再强制重拉，
/// 避免同一 key 重复投递与旧响应覆盖新结果。
fn ov_should_issue_calls_refresh(refresh: bool, calls_inflight: bool) -> bool {
    refresh && !calls_inflight
}

/// v0.2.672：常规轮询是否应拉取 `ov_calls`。待补刷标记存在时由下方补刷逻辑统一强制拉取一次；
/// 此前若先走常规 `want`（TTL 恰好过期），会让随后的补刷因「已有在途」再延后一帧并重复请求。
fn ov_should_poll_calls(need_calls: bool, poll: bool, post_pending: bool) -> bool {
    need_calls && poll && !post_pending
}

/// v0.2.672：刷新按钮在写完成后已成功投递新的 `ov_calls` GET 且没有写操作仍在途时，
/// 该请求已覆盖待补刷需求，可清除标记避免响应返回后下一帧再重复强制拉取。
fn ov_force_covers_post_pending(force_issued: bool, write_inflight: bool) -> bool {
    force_issued && !write_inflight
}

/// v0.2.673：刷新按钮点下时若已有 `ov_calls` GET 在飞，`ov_should_force_calls` 会因去重放弃投递；
/// 此时把这次强制刷新记为待补刷，等旧请求返回唤醒下一帧（且写操作已清空）后再补拉一次，
/// 避免刷新点击被吞掉、只剩写前旧快照。
fn ov_defer_force_calls(need_calls: bool, poll: bool, calls_inflight: bool) -> bool {
    need_calls && poll && calls_inflight
}

/// v0.2.674：待补刷标记在「已无消费模块」时可清除；但若仍有写操作在途则先保留 ——
/// 用户写操作途中临时移除、随后又勾回调用卡片时，写完成后仍能补拉一次最新调用流水，而不是等 TTL。
/// v0.2.676：若还有 `ov_calls` GET 在途（可能是写完成前的旧快照）也暂缓清除：等该响应返回唤醒下一帧后，
/// 卡片仍移除则清除，卡片已勾回则立即强制补拉，避免写前旧响应落在新 stats 之后被误当成新鲜快照。
fn ov_should_clear_post_pending(need_calls: bool, write_inflight: bool, calls_inflight: bool) -> bool {
    !need_calls && !write_inflight && !calls_inflight
}

/// v0.2.675：写操作仍在途时刷新按钮已投递的 `ov_calls` GET 可能是写完成前的旧快照；
/// 即使本次强制请求成功发出也要重新记上待补刷标记，等写操作完成后再补拉一次最新流水。
fn ov_force_requeues_during_write(force_issued: bool, write_inflight: bool) -> bool {
    force_issued && write_inflight
}

/// v0.2.676：帧内登记待补刷标记的纯条件 —— 本页刚投递了写操作，或观察到任意写操作仍在途
/// （顶栏 / 命令面板 / 托盘等直接投递的写操作不经过 out.posts，v670 的 `!posts.is_empty()` 覆盖不到）；
/// 写完成且无消费模块 / 无在途 `ov_calls` GET 时仍由 ov_should_clear_post_pending 回收，不残留。
fn ov_should_mark_post_pending(posts_dispatched: bool, write_inflight: bool) -> bool {
    posts_dispatched || write_inflight
}

/// v0.2.669：stats 载荷是否带有可用的 `calls` 数组（即使为空数组也算有效载荷）。
fn ov_stats_has_calls(stats: &Value) -> bool {
    stats.get("calls").map_or(false, Value::is_array)
}

/// v0.2.667：stats 是否比 ov_calls 更晚返回（用于避免写操作 / 托盘动作刷新 stats 后仍展示陈旧 ov_calls）。
fn ov_stats_is_newer(stats_at: Option<Instant>, own_at: Option<Instant>) -> bool {
    match (stats_at, own_at) {
        (Some(s), Some(o)) => s.saturating_duration_since(o) > std::time::Duration::ZERO,
        (Some(_), None) => true,
        _ => false,
    }
}

/// v0.2.666：概览最近调用行选择（纯逻辑，便于回归）——
/// 1) 概览专属缓存 `ov_calls`（/api/calls?limit=60）有行且不比 stats 旧时优先；
/// 2) 否则若 stats 已返回（非 null）用 `stats.calls`（lite 最近 20 条，同源且未经日志页筛选）；
/// 3) 仅当 stats 尚未返回时才退回旧共享 `calls` 缓存作首帧占位。
/// v0.2.667：若 stats 比 ov_calls 更新（如写操作刚强制刷新 stats），先展示更新鲜的 stats.calls，
/// 不再优先展示陈旧的 ov_calls 快照；常规轮询同帧先发 stats 后发 ov_calls，仍优先 ov_calls。
fn ov_pick_calls(own: &Value, stats: &Value, legacy: &Value, stats_newer: bool) -> Vec<Value> {
    let a = jarr(own, "calls");
    let stats_arrived = !stats.is_null();
    // v0.2.669：只有 stats 确实携带数组形式的 calls 才算有效载荷；空数组仍视为有效（权威空结果），
    // 但缺失 calls / calls 非数组 / 顶层非对象的畸形载荷不再被当成「stats 说没有调用」。
    let stats_valid = ov_stats_has_calls(stats);
    // v0.2.668：stats 已到达、载荷有效且更新鲜时直接采用 stats.calls（即使为空也不再回退陈旧快照）；
    // v0.2.669：畸形 stats 更新鲜时不丢弃已有的有效 ov_calls 行。
    if stats_arrived && stats_valid && stats_newer {
        return jarr(stats, "calls").to_vec();
    }
    if !a.is_empty() {
        return a.to_vec();
    }
    if stats_arrived {
        // stats 已到达：有效载荷以 stats.calls 为准（可为空）；畸形载荷返回空，且不回退 legacy，
        // 避免展示可能被日志页筛选污染的共享 calls 缓存。
        return if stats_valid { jarr(stats, "calls").to_vec() } else { Vec::new() };
    }
    jarr(legacy, "calls").to_vec()
}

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
    // v0.2.550：胶囊底改为「纸白 surface + 品牌色微混」，比 elevated 更亮更干净，和页头底形成层次。
    let base_fill = if dark { pt::mix(col.surface, col.elevated, 0.45) } else { col.surface };
    let input_border = pt::hairline(col);
    let (bg, bd, fg) = if active {
        (
            pt::mix(col.surface, col.accent, if dark { 0.22 } else { 0.13 }),
            pt::a(col.accent, 0.58),
            pt::mix(col.accent, col.ink, if dark { 0.10 } else { 0.22 }),
        )
    } else if hov {
        (
            pt::mix(base_fill, col.accent, if dark { 0.13 } else { 0.085 }),
            pt::a(col.accent, 0.46),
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
    let hx: f32 = r.min.x;
    let pcy: f32 = r.center().y - 2.0;
    let base_fill = if dark { col.elevated } else { col.surface };
    let input_border = pt::hairline(col);
    // v0.2.550：单行紧凑页头恢复克制的层次（高度不变，仍 48px）——
    // 1) 标题背后一团扁平品牌色光晕（软椭圆，贴顶，被页头矩形裁剪）；
    // 2) 标题前 3px 品牌色竖向圆角指示条（上亮下深微渐变）；
    // 3) 底部 1px 分隔线：左段品牌色余晖 → 中段发丝线 → 右端渐隐。
    soft_bloom(
        &p,
        r,
        Pos2::new(hx + 30.0, r.min.y + HEADER_H * 0.52),
        200.0,
        30.0,
        col.accent,
        if dark { 0.10 } else { 0.075 },
        18,
    );
    let hy = r.max.y - 0.5;
    let hl = pt::hairline(col);
    let accent_hl = pt::a(col.accent, if dark { 0.50 } else { 0.42 });
    let hmid = (r.min.x + r.max.x) * 0.5;
    let h3 = r.min.x + (r.max.x - r.min.x) * 0.34;
    // 分隔线裁到页头矩形内，避免 1px 渐变线溢出到下方卡片区域。
    let hclip = p.with_clip_rect(r);
    pt::grad_rect_h(&hclip, Rect::from_min_max(Pos2::new(r.min.x, hy), Pos2::new(h3, hy + 1.0)), accent_hl, hl);
    pt::grad_rect_h(&hclip, Rect::from_min_max(Pos2::new(h3, hy), Pos2::new(hmid, hy + 1.0)), hl, pt::a(hl, 0.55));
    pt::grad_rect_h(&hclip, Rect::from_min_max(Pos2::new(hmid, hy), Pos2::new(r.max.x, hy + 1.0)), pt::a(hl, 0.55), pt::a(hl, 0.0));
    // 单行紧凑页头：左侧标题 + 模块管理，右侧分段视图切换 + 动效 + 锁定 + 刷新
    let title_dot_x = hx;
    let title_x = hx + 10.5;
    let title_f = pt::bold_font(19.0);
    pt::tl(&p, "运行概览", title_x, pcy, 19.0, true, ink);
    let title_w: f32 = pt::tw(&p, "运行概览", &title_f);
    // 标题前品牌色竖向圆角指示条（顶部提亮、底部收深，带一丝受光）。
    let bar = Rect::from_min_size(Pos2::new(title_dot_x, pcy - 8.5), Vec2::new(3.5, 17.0));
    let bar_top = pt::mix(col.accent, Color32::WHITE, if dark { 0.22 } else { 0.18 });
    let bar_bot = pt::mix(col.accent, Color32::from_rgb(0, 0, 0), if dark { 0.20 } else { 0.14 });
    pt::shadow(&p, bar, 2, [0, 1], 3, pt::a(col.accent, if dark { 0.34 } else { 0.26 }));
    grad_v_round(&p, bar, 2, bar_top, bar_bot);

    // 模块管理芯片紧邻标题
    let n = app.dash.inst.len();
    let chip_lbl = "模块管理";
    let chip_cnt = format!("{n}");
    let f = pt::ui_font(12.0);
    let cw: f32 = 10.0 + 13.0 + 6.0 + pt::tw(&p, chip_lbl, &f) + 6.0 + pt::tw(&p, &chip_cnt, &pt::mono_font(11.0)) + 10.0;
    let chip = Rect::from_min_size(Pos2::new(title_x + title_w + 13.0, pcy - 14.0), Vec2::new(cw, 28.0));
    let cr = ui.interact(chip, egui::Id::new("ov_chip_modules"), Sense::click())
        .on_hover_text("模块管理：勾选积木添加模块、套用预设或重置布局");
    if cr.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let chip_active = app.mod_panel;
    let active_fill = pt::mix(col.surface, col.accent, if dark { 0.24 } else { 0.14 });
    let hover_fill = pt::mix(col.surface, col.accent, if dark { 0.12 } else { 0.07 });
    let chip_bg = if chip_active {
        active_fill
    } else if cr.hovered() {
        hover_fill
    } else {
        base_fill
    };
    if chip_active || cr.hovered() {
        pt::glow(&p, chip, pt::R_CTRL, col.accent, if chip_active { 0.20 } else { 0.12 }, 8);
    }
    pt::shadow(&p, chip, pt::R_CTRL, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.34 } else { 0.10 }));
    pt::boxed(&p, chip, pt::R_CTRL, chip_bg, Stroke::new(1.0, if chip_active { pt::a(col.accent, 0.45) } else { input_border }));
    grad_v_round(&p, chip, pt::R_CTRL, pt::a(Color32::WHITE, if dark { 0.07 } else { 0.55 }), pt::a(Color32::WHITE, 0.0));
    pt::top_hl(&p, chip, pt::R_CTRL, dark, 0.8);
    pt::icon(&p, Rect::from_center_size(Pos2::new(chip.min.x + 16.0, pcy), Vec2::splat(13.0)), Icon::Grid, if chip_active || cr.hovered() { col.accent } else { muted }, 1.45);
    pt::tl(&p, chip_lbl, chip.min.x + 28.0, pcy, 12.0, chip_active, ink);
    pt::tmono_l(&p, &chip_cnt, chip.min.x + 28.0 + pt::tw(&p, chip_lbl, &f) + 6.0, pcy, 10.5, muted);
    if cr.clicked() {
        app.mod_panel = !app.mod_panel;
        app.fx_panel = false;
        app.ov_menu = None;
        app.ov_anchor = Some(chip);
    }

    let mut rx: f32 = r.max.x;
    // 刷新
    let rr = Rect::from_min_size(Pos2::new(rx - 28.0, pcy - 14.0), Vec2::splat(28.0));
    let resp = ui.interact(rr, egui::Id::new("ov_refresh"), Sense::click());
    let resp = resp.on_hover_text("刷新全部数据：立即重新拉取站点、账号、流量与账本统计");
    let hov = resp.hovered();
    if hov {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let rr_bg = if hov { hover_fill } else { base_fill };
    if hov {
        pt::glow(&p, rr, pt::R_CTRL, col.accent, 0.14, 8);
    }
    pt::shadow(&p, rr, pt::R_CTRL, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.34 } else { 0.10 }));
    pt::boxed(&p, rr, pt::R_CTRL, rr_bg, Stroke::new(1.0, if hov { pt::a(col.accent, 0.42) } else { input_border }));
    grad_v_round(&p, rr, pt::R_CTRL, pt::a(Color32::WHITE, if dark { 0.07 } else { 0.55 }), pt::a(Color32::WHITE, 0.0));
    pt::top_hl(&p, rr, pt::R_CTRL, dark, 0.8);
    pt::icon(&p, Rect::from_center_size(rr.center(), Vec2::splat(14.0)), Icon::Refresh, if hov { col.accent } else { muted }, 1.5);
    if resp.clicked() {
        out.force = true;
        out.toast = Some("已刷新全部数据".into());
    }
    rx -= 36.0;
    // 锁定
    let lr = Rect::from_min_size(Pos2::new(rx - 28.0, pcy - 14.0), Vec2::splat(28.0));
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
    let lr_bg = if locked {
        active_fill
    } else if lhov {
        hover_fill
    } else {
        base_fill
    };
    if locked || lhov {
        pt::glow(&p, lr, pt::R_CTRL, col.accent, if locked { 0.20 } else { 0.12 }, 8);
    }
    pt::shadow(&p, lr, pt::R_CTRL, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.34 } else { 0.10 }));
    pt::boxed(&p, lr, pt::R_CTRL, lr_bg, Stroke::new(1.0, if locked { pt::a(col.accent, 0.45) } else { input_border }));
    grad_v_round(&p, lr, pt::R_CTRL, pt::a(Color32::WHITE, if dark { 0.07 } else { 0.55 }), pt::a(Color32::WHITE, 0.0));
    pt::top_hl(&p, lr, pt::R_CTRL, dark, 0.8);
    let lic = if locked { col.accent } else if lhov { ink } else { muted };
    pt::icon(&p, Rect::from_center_size(lr.center(), Vec2::splat(14.0)), Icon::Lock, lic, 1.5);
    if lresp.clicked() {
        app.dash.locked = !locked;
        out.dirty = true;
        out.toast = Some(if app.dash.locked { "已锁定布局：拖拽与缩放已关闭".into() } else { "已解锁布局：可拖拽与缩放模块".into() });
        app.ov_drag = None;
        app.rename_key = None;
    }
    rx -= 36.0;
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
        app.ov_anchor = Some(Rect::from_center_size(Pos2::new(rx + 36.0, pcy), Vec2::new(60.0, 28.0)));
    }
    // 四个预设分段控制器 —— 内凹中性轨道 + 抬升纸白滑块 + 帧率无关阻尼
    let presets = [
        ("full", "ov_mode_all", "全部模块"),
        ("minimal", "ov_mode_min", "极简视图"),
        ("cost", "ov_mode_cost", "成本视图"),
        ("ops", "ov_mode_ops", "运维视图"),
    ];
    let seg_f = pt::ui_font(12.0);
    let seg_pad: f32 = 9.0;
    let item_w: Vec<f32> = presets.iter().map(|(_, _, l)| pt::tw(&p, l, &seg_f) + seg_pad * 2.0).collect();
    let seg_w: f32 = item_w.iter().sum::<f32>() + 4.0;
    let seg_h: f32 = 28.0;
    let seg = Rect::from_min_size(Pos2::new(rx - seg_w, pcy - seg_h / 2.0), Vec2::new(seg_w, seg_h));
    // 轨道：比页头底再深一档（浅色取 canvas/sidebar 混合，深色取画布混 surface），内凹感来自顶部 1px 暗线与底部受光线。
    let track_fill = if dark {
        pt::mix(col.canvas, col.surface, 0.28)
    } else {
        pt::mix(col.canvas, col.sidebar, 0.45)
    };
    pt::boxed(&p, seg, pt::R_CTRL, track_fill, Stroke::new(1.0, pt::hairline(col)));
    // 轨道顶部内阴影线：极淡墨色，制造轻微内凹。
    p.hline(
        egui::Rangef::new(seg.min.x + 6.0, seg.max.x - 6.0),
        seg.min.y + 1.0,
        Stroke::new(1.0, pt::a(col.ink, if dark { 0.16 } else { 0.055 })),
    );
    let active_idx = presets.iter().position(|(pid, _, _)| app.dash.preset == *pid).unwrap_or(0);
    let mut target_sx: f32 = seg.min.x + 2.0;
    for k in 0..active_idx {
        target_sx += item_w[k];
    }
    let target_sw: f32 = item_w[active_idx];
    let sx_id = egui::Id::new("rg_ov_seg_x");
    let sw_id = egui::Id::new("rg_ov_seg_w");
    let mut cur_sx: f32 = ui.ctx().data(|d| d.get_temp::<f32>(sx_id)).unwrap_or(target_sx);
    let mut cur_sw: f32 = ui.ctx().data(|d| d.get_temp::<f32>(sw_id)).unwrap_or(target_sw);
    if (target_sx - cur_sx).abs() >= 0.2 || (target_sw - cur_sw).abs() >= 0.2 {
        let dt: f32 = ui.input(|i| i.stable_dt).min(0.05);
        let k: f32 = 1.0 - (-18.0_f32 * dt).exp();
        cur_sx += (target_sx - cur_sx) * k;
        cur_sw += (target_sw - cur_sw) * k;
        ui.ctx().data_mut(|d| {
            d.insert_temp(sx_id, cur_sx);
            d.insert_temp(sw_id, cur_sw);
        });
        ui.ctx().request_repaint();
    } else if cur_sx != target_sx || cur_sw != target_sw {
        cur_sx = target_sx;
        cur_sw = target_sw;
        ui.ctx().data_mut(|d| {
            d.insert_temp(sx_id, cur_sx);
            d.insert_temp(sw_id, cur_sw);
        });
    }
    let thumb_r = Rect::from_min_size(Pos2::new(cur_sx, seg.min.y + 2.0), Vec2::new(cur_sw, seg_h - 4.0));
    let thumb_fill = if dark {
        pt::mix(col.elevated, col.surface, 0.35)
    } else {
        Color32::WHITE
    };
    // 滑块：接触阴影 + 微弱品牌色外晕 + 顶部受光渐变 + 可读发丝边。
    pt::glow(&p, thumb_r, pt::R_SMALL, col.accent, if dark { 0.16 } else { 0.10 }, 8);
    pt::shadow(&p, thumb_r, pt::R_SMALL, [0, 2], 5, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.42 } else { 0.16 }));
    pt::shadow(&p, thumb_r, pt::R_SMALL, [0, 1], 2, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.30 } else { 0.09 }));
    pt::boxed(&p, thumb_r, pt::R_SMALL, thumb_fill, Stroke::new(1.0, pt::mix(col.border, col.surface, if dark { 0.10 } else { 0.35 })));
    grad_v_round(&p, thumb_r, pt::R_SMALL, pt::a(Color32::WHITE, if dark { 0.08 } else { 0.70 }), pt::a(Color32::WHITE, if dark { 0.0 } else { 0.10 }));
    pt::top_hl(&p, thumb_r, pt::R_SMALL, dark, 0.9);
    let mut sx: f32 = seg.min.x + 2.0;
    for (i, (pid, id, label)) in presets.iter().enumerate() {
        let active = app.dash.preset == *pid;
        let ir = Rect::from_min_size(Pos2::new(sx, seg.min.y + 2.0), Vec2::new(item_w[i], seg_h - 4.0));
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
        let fg = if active { ink } else if hov { ink } else { muted };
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
    // 仅在解锁且打开模块管理面板、空间充裕时显示简短操作提示（日常态隐藏）
    if !app.dash.locked && app.mod_panel && seg.min.x - chip.max.x > 180.0 {
        let hint_x: f32 = chip.max.x + 12.0;
        let clip = p.with_clip_rect(Rect::from_min_max(Pos2::new(hint_x, r.min.y), Pos2::new(seg.min.x - 10.0, r.max.y)));
        clip.text(Pos2::new(hint_x, pcy), Align2::LEFT_CENTER, "拖拽标题栏重排 · 边缘缩放", pt::ui_font(11.0), muted);
    }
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
    // v0.2.666：概览自管取数（仅依赖 ui.rs 的 cache / want / api 既有能力，不改 ui.rs）：
    // - `stats` 用 `/api/stats?lite=1`（已含 sla / routes / calls 字段）→ 传给 ovmods::draw_body 的 `d.stats`；
    // - `ov_calls` 用 `/api/calls?limit=60`，与日志页共享的 `calls` key 隔离，避免筛选结果串到首页；
    // - 隐藏 / 最小化时不发起请求，失焦时 TTL 放宽到 15s；本函数不新增任何 request_repaint。
    let (ov_focused, ov_minimized) = ctx.input(|i| {
        let vp = i.viewport();
        (vp.focused.unwrap_or(true), vp.minimized.unwrap_or(false))
    });
    let ov_poll = ov_should_poll(app.hidden, ov_minimized);
    // v0.2.670：写操作补刷 ov_calls 的跨帧标记（仅存 egui 临时数据，不新增常驻重绘）。
    let mut post_pending = ctx
        .data(|d| d.get_temp::<bool>(egui::Id::new("ov_calls_post_pending")))
        .unwrap_or(false);
    let ov_ttl = ov_refresh_ttl(ov_focused);
    let ov_need_calls = ov_calls_wanted(app.dash.has("calls"), app.dash.has("failRank"));
    if ov_poll {
        app.want(OV_STATS_KEY, OV_STATS_PATH, ov_ttl);
        // v0.2.672：待补刷期间跳过常规 ov_calls 轮询，避免 TTL 恰过期时先投递普通 GET 再被补刷逻辑重复拉取。
        if ov_should_poll_calls(ov_need_calls, ov_poll, post_pending) {
            app.want(OV_CALLS_KEY, OV_CALLS_PATH, ov_ttl);
        }
    }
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
        let own = app.cached(OV_CALLS_KEY).unwrap_or(Value::Null);
        let legacy = app.cached("calls").unwrap_or(Value::Null);
        let stats_newer = ov_stats_is_newer(
            app.at.get(OV_STATS_KEY).copied(),
            app.at.get(OV_CALLS_KEY).copied(),
        );
        ov_pick_calls(&own, &stats, &legacy, stats_newer)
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
        // v0.2.550：空态卡片与普通面板同一套质感语言 —— 烘焙卡片底纹（纸面微渐变 + 顶部受光 + 左上品牌余光）
        // + 双层柔和投影 + 发丝描边；不再叠加额外柔光/底部反光层，避免与通用卡片重复。
        let er_bd = if col.dark { pt::a(pt::mix(col.border, col.ink, 0.08), 0.95) } else { pt::a(col.divider(), 0.95) };
        pt::paint_card_shell(&p, &app.grads.card, er, col, 0.0, er_bd);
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
        // v0.2.679：视口裁剪 —— 滚动到屏幕外的卡片直接跳过绘制与动效，保留可用区当帧成本。
        if !ui.clip_rect().expand2(Vec2::new(24.0, 48.0)).intersects(card) {
            continue;
        }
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
            // 普通卡（非 hero、非玻璃）由 paint_card_shell 内部统一绘制双层柔影，避免重复叠加；
            // hero / 玻璃卡仍在外部先铺投影再画渐变底。
            if is_hero_card || glass {
                pt::card_elev(&p, r, dark, lift_a);
            }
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
                pt::mix(col.border, col.accent, if dark { 0.34 } else { 0.26 })
            } else if dark {
                pt::a(pt::mix(col.border, col.ink, 0.08), 0.95)
            } else {
                pt::a(col.divider(), 0.95)
            };
            if is_hero_card && !glass {
                // Hero 卡：烘焙渐变贴图（纸面微渐变 + 左上品牌光 + 右上紫调反光），不再重复叠卡面渐变。
                pt::paint_tex(&p, &app.grads.hero, r, cr, Stroke::new(1.0, bd));
            } else if glass {
                let base = if dark { col.elevated } else { col.surface };
                let fill = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), if dark { 205 } else { 215 });
                p.rect_filled(r, CornerRadius::same(cr), fill);
                p.rect(r, CornerRadius::same(cr), Color32::TRANSPARENT, Stroke::new(1.0, bd), StrokeKind::Inside);
            } else {
                // v0.2.550：普通卡片恢复质感底纹 —— 纸白→冷灰微竖渐 + 顶部受光 + 左上品牌余光 + 底部反光。
                pt::paint_card_shell(&p, &app.grads.card, r, col, lift_a, bd);
            }
            // Studio glass tapered top specular highlight（v0.2.550：普通卡已由 paint_card_shell 绘制，不重复叠加）
            if is_hero_card || glass {
                pt::top_hl(&p, r, cr, dark, if is_hero_card { 1.15 } else { 0.95 });
            }
            // 通用顶部柔光：玻璃卡 / 悬停普通卡各一档极低透明度；hero 非玻璃与普通卡静态已由烘焙贴图承担，不重复叠加。
            if !(is_hero_card && !glass) && (glass || hover_edge) {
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
            // 标题栏右侧管理控件：渐进式披露（默认 alpha = 0 隐藏，卡片 Hover 或菜单展开时 0.14s 平滑淡入）
            let card_menu_open = matches!(&app.ov_menu, Some((k, _)) if k == &key);
            let show_ctl = hovered || card_menu_open;
            let ctl_a: f32 = ctx.animate_bool_with_time(
                egui::Id::new(("ovhov", key.as_str())).with("ctl"),
                show_ctl,
                0.14,
            );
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
                let hov = resp.hovered();
                let pressed = hov && resp.is_pointer_button_down_on();
                let is_close = *tag == "close";
                let rose = Tone::Rose.c500();
                if hov {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let eff_a: f32 = if is_open || hov { 1.0 } else { ctl_a };
                if eff_a > 0.01 {
                    if is_open {
                        // v0.2.550：选中/展开态改为主题推导的中性抬升底，不再写死灰阶。
                        let open_bg = if dark {
                            pt::mix(col.surface, col.ink, 0.11)
                        } else {
                            pt::mix(col.elevated, col.ink, 0.06)
                        };
                        p.rect_filled(br, CornerRadius::same(pt::R_SMALL), open_bg);
                        p.rect_stroke(br, CornerRadius::same(pt::R_SMALL), Stroke::new(1.0, col.divider()), StrokeKind::Inside);
                    } else if hov {
                        let bg = if is_close {
                            pt::a(rose, if dark { 0.16 } else { 0.10 })
                        } else if dark {
                            pt::mix(col.surface, col.ink, 0.07)
                        } else {
                            pt::mix(col.elevated, col.ink, 0.035)
                        };
                        p.rect_filled(br, CornerRadius::same(pt::R_SMALL), bg);
                    }
                    let base_ic = if is_open {
                        col.ink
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
                    pt::icon(&p, ic_rect, *icon, pt::a(base_ic, eff_a), if hov || is_open { 1.55 } else { 1.4 });
                }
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
    let posts_dispatched = !posts.is_empty();
    for (path, body, toast) in posts {
        // v0.2.666：附带 "ov_calls"（B 将 ov_calls 纳入 ui.rs::wants() 后，写操作完成会自动强刷首页调用流水；未纳入时 ui.rs 安全忽略）。
        app.api.post(path, body, Some(toast), vec!["stats", "series", "view", "ov_calls"]);
    }
    // v0.2.670：写操作是否仍在途（含上一帧遗留与刚投递的写请求）；提前到刷新按钮前计算供补刷去重。
    let write_inflight = app
        .api
        .inflight
        .keys()
        .any(|k| ov_is_write_inflight_key(k));
    // v0.2.670：记录待补刷标记；等写操作完成（ui.rs 处理 Done 并入队 after 刷新）后再补拉 ov_calls。
    // v0.2.676：本页 out.posts 之外的任意在途写操作（顶栏 / 命令面板 / 托盘直接投递）同样登记，
    // 写完成后立即补拉一次最新调用流水，不必等 5s / 15s TTL。
    if ov_should_mark_post_pending(posts_dispatched, write_inflight) {
        post_pending = true;
    }
    if let Some(m) = out.new_min {
        app.series_min = m;
        app.fail_at.remove("series");
        app.api.get_force("series", &format!("/api/series?minutes={m}"));
    }
    if out.force {
        app.force_all();
        // v0.2.666：刷新按钮同时强制重拉概览专属调用流水；若 ui.rs 的 wants 已纳入 ov_calls 则避免重复投递。
        // v0.2.669：隐藏 / 最小化时也不强制发请求。
        let calls_busy = app.api.inflight.contains_key(OV_CALLS_KEY);
        let force_calls_issued = ov_should_force_calls(ov_need_calls, ov_poll, calls_busy);
        if force_calls_issued {
            app.fail_at.remove(OV_CALLS_KEY);
            app.api.get_force(OV_CALLS_KEY, OV_CALLS_PATH);
        } else if ov_defer_force_calls(ov_need_calls, ov_poll, calls_busy) {
            // v0.2.673：已有 ov_calls 在飞导致本次强制刷新被去重：记待补刷，等旧请求返回后补拉。
            post_pending = true;
        }
        // v0.2.672：写已完成且刷新按钮已投递新的 ov_calls GET 时，该请求即覆盖待补刷，清除标记避免重复拉取。
        // v0.2.675：写操作仍在途时刚发出的 ov_calls GET 可能是写前快照，改为保留 / 置位待补刷标记，
        // 写完成后由下方补刷逻辑再强制拉取一次，避免刷新点击被写前旧结果覆盖后不再更新。
        if ov_force_requeues_during_write(force_calls_issued, write_inflight) {
            post_pending = true;
        } else if ov_force_covers_post_pending(force_calls_issued, write_inflight) {
            post_pending = false;
        }
    }
    // v0.2.671：已有 ov_calls GET 在飞时先保留待补刷标记，等该请求返回（worker 会唤醒重绘）再补拉。
    let calls_inflight = app.api.inflight.contains_key(OV_CALLS_KEY);
    if ov_should_issue_calls_refresh(
        ov_should_refresh_calls_after_post(post_pending, ov_need_calls, ov_poll, write_inflight),
        calls_inflight,
    ) {
        app.fail_at.remove(OV_CALLS_KEY);
        app.api.get_force(OV_CALLS_KEY, OV_CALLS_PATH);
        post_pending = false;
    } else if post_pending
        && ov_should_clear_post_pending(ov_need_calls, write_inflight, calls_inflight)
    {
        post_pending = false;
    }
    if post_pending {
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new("ov_calls_post_pending"), true);
        });
    } else {
        ctx.data_mut(|d| {
            d.remove_temp::<bool>(egui::Id::new("ov_calls_post_pending"));
        });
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

#[cfg(test)]
mod tests {
    use super::*;

    fn call_id(v: &Value) -> Option<&str> {
        v.get("id").and_then(Value::as_str)
    }

    #[test]
    fn v666_ov_calls_wanted_matches_modules() {
        assert!(!ov_calls_wanted(false, false));
        assert!(ov_calls_wanted(true, false));
        assert!(ov_calls_wanted(false, true));
        assert!(ov_calls_wanted(true, true));
    }

    #[test]
    fn v666_ov_poll_and_ttl() {
        assert!(ov_should_poll(false, false));
        assert!(!ov_should_poll(true, false));
        assert!(!ov_should_poll(false, true));
        assert!(!ov_should_poll(true, true));
        assert_eq!(ov_refresh_ttl(true), 5.0);
        assert_eq!(ov_refresh_ttl(false), 15.0);
    }

    #[test]
    fn v666_ov_pick_calls_prefers_own_then_stats_then_legacy() {
        let own = serde_json::json!({"calls": [{"id": "own"}]});
        let stats = serde_json::json!({"calls": [{"id": "stats"}], "sla": {"success_pct": 99.5}, "routes": [{"model": "m"}]});
        let legacy = serde_json::json!({"calls": [{"id": "legacy"}]});
        let got = ov_pick_calls(&own, &stats, &legacy, false);
        assert_eq!(got.len(), 1);
        assert_eq!(call_id(&got[0]), Some("own"));
        // stats 的 sla / routes 字段随 OvData::stats 原样透传给 ovmods::draw_body。
        assert_eq!(stats["sla"]["success_pct"].as_f64(), Some(99.5));
        assert_eq!(jarr(&stats, "routes").len(), 1);

        let empty_own = serde_json::json!({"calls": []});
        let got = ov_pick_calls(&empty_own, &stats, &legacy, false);
        assert_eq!(call_id(&got[0]), Some("stats"));

        let got = ov_pick_calls(&empty_own, &Value::Null, &legacy, false);
        assert_eq!(call_id(&got[0]), Some("legacy"));

        assert!(ov_pick_calls(&Value::Null, &Value::Null, &Value::Null, false).is_empty());

        // stats 已加载且调用为空：不再退回可能被日志页筛选污染的共享 calls。
        let empty_stats = serde_json::json!({"calls": []});
        assert!(ov_pick_calls(&empty_own, &empty_stats, &legacy, false).is_empty());
    }

    #[test]
    fn v667_ov_pick_calls_prefers_newer_stats_over_stale_own() {
        let own = serde_json::json!({"calls": [{"id": "own-old"}]});
        let stats = serde_json::json!({"calls": [{"id": "stats-fresh"}]});
        let legacy = serde_json::json!({"calls": [{"id": "legacy"}]});
        // 写操作刚强制刷新 stats：stats 更新鲜，先展示 stats.calls。
        let got = ov_pick_calls(&own, &stats, &legacy, true);
        assert_eq!(call_id(&got[0]), Some("stats-fresh"));
        // stats 新鲜但调用为空：不应回退到陈旧 ov_calls 快照。
        let empty_stats = serde_json::json!({"calls": []});
        assert!(ov_pick_calls(&own, &empty_stats, &legacy, true).is_empty());
        // stats 未返回时即使 stats_newer 为真也仍可展示已有 ov_calls。
        let got = ov_pick_calls(&own, &Value::Null, &legacy, true);
        assert_eq!(call_id(&got[0]), Some("own-old"));
        // 常规轮询 stats 不比 ov_calls 新：仍优先 ov_calls（60 条）。
        let got = ov_pick_calls(&own, &stats, &legacy, false);
        assert_eq!(call_id(&got[0]), Some("own-old"));
    }

    #[test]
    fn v668_ov_pick_calls_tolerates_malformed_payloads() {
        let legacy = serde_json::json!({"calls": [{"id": "legacy"}]});
        // stats 未返回：own 非数组 / 缺失时退回 legacy，不 panic。
        let bad_own = serde_json::json!({"calls": "not-an-array"});
        let got = ov_pick_calls(&bad_own, &Value::Null, &legacy, false);
        assert_eq!(got.len(), 1);
        assert_eq!(call_id(&got[0]), Some("legacy"));
        let got = ov_pick_calls(&serde_json::json!("x"), &Value::Null, &legacy, true);
        assert_eq!(call_id(&got[0]), Some("legacy"));
        // stats 已加载但 calls 缺失 / 非数组：以 stats 为准返回空，不回退 legacy。
        let bad_stats = serde_json::json!({"calls": {"oops": 1}});
        assert!(ov_pick_calls(&bad_own, &bad_stats, &legacy, false).is_empty());
        assert!(ov_pick_calls(&bad_own, &bad_stats, &legacy, true).is_empty());
        let no_calls_stats = serde_json::json!({"sla": {}});
        assert!(ov_pick_calls(&bad_own, &no_calls_stats, &legacy, false).is_empty());
        // 全部缺失：空结果。
        assert!(ov_pick_calls(&Value::Null, &Value::Null, &Value::Null, true).is_empty());
    }

    #[test]
    fn v667_ov_stats_is_newer_boundaries() {
        let t0 = Instant::now();
        let t1 = t0 + std::time::Duration::from_millis(5);
        assert!(!ov_stats_is_newer(Some(t0), Some(t0)));
        assert!(!ov_stats_is_newer(Some(t0), Some(t1)));
        assert!(ov_stats_is_newer(Some(t1), Some(t0)));
        assert!(ov_stats_is_newer(Some(t1), None));
        assert!(!ov_stats_is_newer(None, Some(t0)));
        assert!(!ov_stats_is_newer(None, None));
    }

    #[test]
    fn v669_ov_pick_calls_malformed_stats_keeps_valid_own() {
        let own = serde_json::json!({"calls": [{"id": "own-60"}]});
        let legacy = serde_json::json!({"calls": [{"id": "legacy"}]});
        // stats 更新鲜但载荷畸形（calls 非数组 / 缺失 / 顶层非对象）：不丢弃有效的 ov_calls 行。
        for bad_stats in [
            serde_json::json!({"calls": "not-an-array"}),
            serde_json::json!({"calls": {"oops": 1}}),
            serde_json::json!({"calls": null}),
            serde_json::json!({"error": "bad gateway"}),
            serde_json::json!(["not", "an", "object"]),
            serde_json::json!("oops"),
        ] {
            let got = ov_pick_calls(&own, &bad_stats, &legacy, true);
            assert_eq!(got.len(), 1);
            assert_eq!(call_id(&got[0]), Some("own-60"));
        }
        // 有效的 stats.calls（含空数组）仍是权威结果：更新鲜时覆盖 own。
        let valid_empty = serde_json::json!({"calls": []});
        assert!(ov_pick_calls(&own, &valid_empty, &legacy, true).is_empty());
        let valid_rows = serde_json::json!({"calls": [{"id": "stats"}]});
        let got = ov_pick_calls(&own, &valid_rows, &legacy, true);
        assert_eq!(call_id(&got[0]), Some("stats"));
        // own 畸形且 stats 畸形：返回空，且 stats 已到达时不回退 legacy。
        let bad_own = serde_json::json!({"calls": "not-an-array"});
        let bad_stats = serde_json::json!({"calls": {"oops": 1}});
        assert!(ov_pick_calls(&bad_own, &bad_stats, &legacy, false).is_empty());
        assert!(ov_pick_calls(&bad_own, &bad_stats, &legacy, true).is_empty());
        // stats 未返回（null）时才退回 legacy。
        let got = ov_pick_calls(&bad_own, &Value::Null, &legacy, false);
        assert_eq!(call_id(&got[0]), Some("legacy"));
    }

    #[test]
    fn v669_ov_should_force_calls_requires_need_poll_and_no_inflight() {
        assert!(ov_should_force_calls(true, true, false));
        // 隐藏 / 最小化（poll=false）不强制发请求。
        assert!(!ov_should_force_calls(true, false, false));
        // 无消费模块不发。
        assert!(!ov_should_force_calls(false, true, false));
        // 已有在途请求不重复投递。
        assert!(!ov_should_force_calls(true, true, true));
        assert!(!ov_should_force_calls(true, false, true));
        assert!(!ov_should_force_calls(false, false, false));
    }

    #[test]
    fn v670_ov_refresh_calls_after_post_waits_for_write_and_poll() {
        // 写操作全部完成、可见、仍需要调用流水：补刷开启。
        assert!(ov_should_refresh_calls_after_post(true, true, true, false));
        // 无待补刷标记 / 无消费模块 / 隐藏最小化 / 写操作仍在途：不补刷。
        assert!(!ov_should_refresh_calls_after_post(
            false, true, true, false
        ));
        assert!(!ov_should_refresh_calls_after_post(
            true, false, true, false
        ));
        assert!(!ov_should_refresh_calls_after_post(
            true, true, false, false
        ));
        assert!(!ov_should_refresh_calls_after_post(true, true, true, true));
        assert!(!ov_should_refresh_calls_after_post(
            true, false, false, true
        ));
        // 写操作 key 识别：GET 的 stats / ov_calls 不算写操作。
        assert!(ov_is_write_inflight_key("POST /api/groups"));
        assert!(ov_is_write_inflight_key("DELETE /api/groups/1"));
        assert!(!ov_is_write_inflight_key("stats"));
        assert!(!ov_is_write_inflight_key("ov_calls"));
        assert!(!ov_is_write_inflight_key("POSTS"));
    }

    #[test]
    fn v671_ov_post_refresh_defers_while_calls_inflight() {
        let ready = ov_should_refresh_calls_after_post(true, true, true, false);
        assert!(ready);
        // 无在途 ov_calls：立即补刷。
        assert!(ov_should_issue_calls_refresh(ready, false));
        // 已有 ov_calls GET 在飞（可能是写前旧快照）：保留待补刷标记，等响应唤醒后再补拉。
        assert!(!ov_should_issue_calls_refresh(ready, true));
        // 本就不该补刷时，无论是否在途都不发请求。
        assert!(!ov_should_issue_calls_refresh(false, false));
        assert!(!ov_should_issue_calls_refresh(false, true));
        // 隐藏 / 最小化、写操作仍在途时，即使没有在途 calls 也不补刷。
        let hidden = ov_should_refresh_calls_after_post(true, true, false, false);
        assert!(!ov_should_issue_calls_refresh(hidden, false));
        let writing = ov_should_refresh_calls_after_post(true, true, true, true);
        assert!(!ov_should_issue_calls_refresh(writing, false));
        let no_need = ov_should_refresh_calls_after_post(true, false, true, false);
        assert!(!ov_should_issue_calls_refresh(no_need, false));
    }

    #[test]
    fn v672_ov_pending_skips_regular_calls_poll() {
        // v0.2.672：待补刷期间不发起常规 ov_calls 轮询，避免 TTL 恰好过期时先发普通 GET 再重复强制拉取。
        assert!(!ov_should_poll_calls(true, true, true));
        assert!(ov_should_poll_calls(true, true, false));
        // 无消费模块 / 隐藏或最小化时始终不常规轮询。
        assert!(!ov_should_poll_calls(false, true, false));
        assert!(!ov_should_poll_calls(false, true, true));
        assert!(!ov_should_poll_calls(true, false, false));
        assert!(!ov_should_poll_calls(true, false, true));
        assert!(!ov_should_poll_calls(false, false, false));
        assert!(!ov_should_poll_calls(false, false, true));
        // 恢复可见且写完成（无待补刷）后，常规轮询按 TTL 正常恢复。
        assert!(ov_should_poll_calls(true, true, false));
    }

    #[test]
    fn v672_ov_force_refresh_clears_pending_only_when_issued_and_idle() {
        // v0.2.672：写已完成、刷新按钮成功投递新的 ov_calls GET → 覆盖待补刷，清除标记。
        let issued = ov_should_force_calls(true, true, false);
        assert!(issued);
        assert!(ov_force_covers_post_pending(issued, false));
        // 写操作仍在途：即使刷新按钮投递了 GET，也可能是写完成前的快照，保留待补刷标记。
        assert!(!ov_force_covers_post_pending(issued, true));
        // 刷新按钮未能投递（隐藏 / 最小化 / 已有在途 / 无消费模块）：保留待补刷标记。
        assert!(!ov_force_covers_post_pending(false, false));
        assert!(!ov_force_covers_post_pending(false, true));
        let hidden = ov_should_force_calls(true, false, false);
        assert!(!hidden);
        assert!(!ov_force_covers_post_pending(hidden, false));
        let busy = ov_should_force_calls(true, true, true);
        assert!(!busy);
        assert!(!ov_force_covers_post_pending(busy, false));
        let no_need = ov_should_force_calls(false, true, false);
        assert!(!no_need);
        assert!(!ov_force_covers_post_pending(no_need, false));
    }

    #[test]
    fn v673_ov_force_refresh_defers_when_calls_inflight() {
        // v0.2.673：刷新按钮点下时 ov_calls 已在飞 → 不强发重复 GET，但转记待补刷。
        let busy = ov_should_force_calls(true, true, true);
        assert!(!busy);
        assert!(ov_defer_force_calls(true, true, true));
        // 旧请求返回、标记仍为待补刷且无写操作在途 → 下一帧补拉一次。
        let ready = ov_should_refresh_calls_after_post(true, true, true, false);
        assert!(ov_should_issue_calls_refresh(ready, false));
        // 待补刷期间常规轮询继续让位，避免与补拉重复。
        assert!(!ov_should_poll_calls(true, true, true));
        // 无在途请求时刷新按钮直接投递，不需要转待补刷。
        let issued = ov_should_force_calls(true, true, false);
        assert!(issued);
        assert!(!ov_defer_force_calls(true, true, false));
        assert!(ov_force_covers_post_pending(issued, false));
        // 隐藏 / 最小化 / 无消费模块：既不投递也不转待补刷（不穿透空闲零轮询）。
        assert!(!ov_should_force_calls(true, false, true));
        assert!(!ov_defer_force_calls(true, false, true));
        assert!(!ov_defer_force_calls(false, true, true));
        assert!(!ov_defer_force_calls(false, false, true));
        // 写操作仍在途时即使转记待补刷，补刷逻辑也要等写完成。
        assert!(ov_defer_force_calls(true, true, true));
        assert!(!ov_should_issue_calls_refresh(
            ov_should_refresh_calls_after_post(true, true, true, true),
            false,
        ));
    }

    #[test]
    fn v674_ov_pending_survives_card_removed_during_write() {
        // v0.2.674：写操作在途时即使用户暂时移除调用卡片（need_calls=false）也保留待补刷标记。
        assert!(!ov_should_clear_post_pending(false, true, false));
        // 写完成且仍无消费模块：与旧版一致清除标记，不残留。
        assert!(ov_should_clear_post_pending(false, false, false));
        // 有消费模块时永远不清除，交给补刷逻辑统一拉取后清除。
        assert!(!ov_should_clear_post_pending(true, false, false));
        assert!(!ov_should_clear_post_pending(true, true, false));
        // v0.2.676：仍有 ov_calls GET 在途时暂缓清除，等响应返回唤醒下一帧再判定。
        assert!(!ov_should_clear_post_pending(false, false, true));
        assert!(!ov_should_clear_post_pending(false, true, true));
        // 端到端组合：写中移除 → 保留；写完成前勾回 → 立即补刷一次并清除。
        let pending_after_removed = !ov_should_clear_post_pending(false, true, false);
        assert!(pending_after_removed);
        let ready = ov_should_refresh_calls_after_post(pending_after_removed, true, true, false);
        assert!(ov_should_issue_calls_refresh(ready, false));
        // 若写完成后卡片仍未勾回，则清除标记，之后勾回走常规 TTL 轮询即可。
        assert!(ov_should_clear_post_pending(false, false, false));
        assert!(ov_should_poll_calls(true, true, false));
    }

    #[test]
    fn v675_ov_force_during_write_requeues_post_refresh() {
        // v0.2.675：写操作仍在途时刷新按钮投递了 GET → 视为可能过期，重新记待补刷。
        let issued = ov_should_force_calls(true, true, false);
        assert!(issued);
        assert!(ov_force_requeues_during_write(issued, true));
        // 写已清空时不需要二次补刷，直接由本次 GET 覆盖（原有语义不变）。
        assert!(!ov_force_requeues_during_write(issued, false));
        assert!(ov_force_covers_post_pending(issued, false));
        // 本次未能投递（隐藏 / 最小化 / 已有在途 / 无消费模块）时不适用「已发出再补刷」，交给延后逻辑。
        assert!(!ov_force_requeues_during_write(false, true));
        assert!(!ov_force_requeues_during_write(false, false));
        // 端到端：写中刷新已发出 → 标记保留；写完成后等旧 GET 返回（若仍在途继续等），
        // 无在途时立即补拉一次并清除标记。
        let requeued = ov_force_requeues_during_write(issued, true);
        assert!(requeued);
        assert!(!ov_should_issue_calls_refresh(
            ov_should_refresh_calls_after_post(requeued, true, true, true),
            false
        ));
        let ready = ov_should_refresh_calls_after_post(requeued, true, true, false);
        assert!(ready);
        assert!(!ov_should_issue_calls_refresh(ready, true));
        assert!(ov_should_issue_calls_refresh(ready, false));
        // 待补刷期间常规轮询继续让位，避免与补拉重复。
        assert!(!ov_should_poll_calls(true, true, requeued));
        // 隐藏 / 最小化时补拉不穿透空闲零轮询，标记保留到恢复可见后再补。
        assert!(!ov_should_issue_calls_refresh(
            ov_should_refresh_calls_after_post(requeued, true, false, false),
            false
        ));
        assert!(!ov_should_clear_post_pending(true, false, false));
        // 写完成后卡片已被移除且无写操作在途：清除标记，之后勾回走常规轮询。
        assert!(ov_should_clear_post_pending(false, false, false));
        assert!(ov_should_poll_calls(true, true, false));
    }

    #[test]
    fn v676_ov_pending_covers_external_writes_and_waits_for_inflight_calls() {
        // v0.2.676：任何在途写操作（顶栏 / 命令面板 / 托盘直接投递）都登记待补刷，本页未投递 posts 也一样。
        assert!(ov_should_mark_post_pending(false, true));
        assert!(ov_should_mark_post_pending(true, false));
        assert!(ov_should_mark_post_pending(true, true));
        // 无写操作且本页未投递：不无端置位。
        assert!(!ov_should_mark_post_pending(false, false));
        // 外部写操作在途 → 登记后写未完成前不补刷、常规轮询也让位；写完成后立即补拉一次并清除。
        let pending = ov_should_mark_post_pending(false, true);
        assert!(!ov_should_refresh_calls_after_post(pending, true, true, true));
        assert!(!ov_should_poll_calls(true, true, pending));
        let ready = ov_should_refresh_calls_after_post(pending, true, true, false);
        assert!(ov_should_issue_calls_refresh(ready, false));
        // 隐藏 / 最小化期间写完成：有消费模块时不提前清除，恢复可见后再补拉。
        assert!(!ov_should_clear_post_pending(true, false, false));
        assert!(!ov_should_issue_calls_refresh(
            ov_should_refresh_calls_after_post(pending, true, false, false),
            false
        ));
        // 写前旧 ov_calls GET 仍在飞且卡片已被移除：不提前清除标记（v0.2.676 新条件）。
        assert!(!ov_should_clear_post_pending(false, false, true));
        // 旧 GET 返回后（calls_inflight=false）：卡片仍移除 → 清除；卡片已勾回 → 强制补拉一次。
        assert!(ov_should_clear_post_pending(false, false, false));
        let ready_again = ov_should_refresh_calls_after_post(pending, true, true, false);
        assert!(!ov_should_issue_calls_refresh(ready_again, true));
        assert!(ov_should_issue_calls_refresh(ready_again, false));
        // 写操作本身仍在途时，即使没有在途 GET 也不清除。
        assert!(!ov_should_clear_post_pending(false, true, false));
        // 端到端：外部写完成 → 立即强制补拉并清标记 → 常规轮询恢复。
        assert!(ov_should_issue_calls_refresh(ready_again, false));
        assert!(ov_should_poll_calls(true, true, false));
    }
}
