//! §4.439：可搭积木的运行概览（模块模板 / 栅格排布 / 预设 / 动效配置）。
//!
//! 旧的 React 版总览用 12 栏栅格 + 14 种模块模板，支持拖拽、缩放、改名、
//! 预设切换、每块视图模式与 16 种可选动效。这里把数据模型与排布算法
//! 原样搬到 Rust，由 egui 自绘渲染（`ui.rs::view_overview`），不引入任何
//! 浏览器内核。所有状态持久化在数据目录 `ui_prefs.json` 的 `dash` /
//! `motion` 字段里，重启后保持。

use serde::{Deserialize, Serialize};

/// 栅格列数（与旧版一致）。
pub const COLS: i32 = 12;
/// 一行的高度单位（逻辑点）：9px 行高 + 10px 间距 = 19px 步进。
pub const ROW_PITCH: f32 = 19.0;

/// 模块模板。
#[derive(Clone, Copy)]
pub struct Tpl {
    pub id: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub min_w: i32,
    pub min_h: i32,
    /// 支持的内容视图模式（第一个为默认）；空表示该模块没有图表模式。
    pub modes: &'static [&'static str],
}

/// 14 个模块模板，坐标 / 最小尺寸与旧 React `lib/dashboard.ts::MODULES` 一致。
pub const TEMPLATES: [Tpl; 14] = [
    Tpl { id: "hero", title: "控制总览", desc: "接入地址 · 密钥 · 快捷操作", x: 0, y: 0, w: 12, h: 10, min_w: 6, min_h: 8, modes: &[] },
    Tpl { id: "kpi", title: "核心指标", desc: "五项关键计数", x: 0, y: 10, w: 12, h: 10, min_w: 6, min_h: 8, modes: &[] },
    Tpl { id: "traffic", title: "请求吞吐趋势", desc: "按分钟统计成功 / 失败请求数", x: 0, y: 20, w: 7, h: 14, min_w: 4, min_h: 10, modes: &["line", "column", "bar", "donut", "detail"] },
    Tpl { id: "health", title: "健康度与出口分布", desc: "成功率 · 商汤承接 · 首字 · 成功耗时 · 出口地域", x: 7, y: 20, w: 5, h: 14, min_w: 4, min_h: 10, modes: &["ring", "bar", "detail"] },
    Tpl { id: "tiers", title: "站点分级", desc: "按响应等级汇总站点与活号", x: 0, y: 34, w: 6, h: 12, min_w: 4, min_h: 9, modes: &["column", "bar", "donut", "detail"] },
    Tpl { id: "hot", title: "热门调度", desc: "调度最多模型 · 成功率 / 商汤承接 / 成功耗时 P50", x: 6, y: 34, w: 6, h: 12, min_w: 4, min_h: 9, modes: &["bar", "column", "donut", "line", "detail"] },
    Tpl { id: "calls", title: "最近调用", desc: "最新调用流水 · 首字 / 生成速率 / 恢复", x: 0, y: 46, w: 7, h: 10, min_w: 4, min_h: 8, modes: &["detail", "bar"] },
    Tpl { id: "connect", title: "客户端接入", desc: "接入地址 · 启动时间 · 快捷维护", x: 7, y: 46, w: 5, h: 10, min_w: 4, min_h: 8, modes: &[] },
    Tpl { id: "checkinCal", title: "签到概览", desc: "今日自动签到进度", x: 0, y: 56, w: 4, h: 10, min_w: 3, min_h: 8, modes: &["donut", "bar", "detail"] },
    Tpl { id: "modelRank", title: "模型热度", desc: "按调用量排序", x: 4, y: 56, w: 4, h: 10, min_w: 3, min_h: 8, modes: &["bar", "column", "donut", "line", "detail"] },
    Tpl { id: "failRank", title: "失败诊断", desc: "失败次数最多的站点与模型", x: 8, y: 56, w: 4, h: 10, min_w: 3, min_h: 8, modes: &["bar", "column", "donut", "detail"] },
    Tpl { id: "ops", title: "常用运维", desc: "一键签到、测速出口与热重载，都不必离开总览", x: 0, y: 66, w: 12, h: 8, min_w: 6, min_h: 7, modes: &[] },
    Tpl { id: "freeQuota", title: "免费模型", desc: "声明免费的模型与活号", x: 0, y: 74, w: 6, h: 10, min_w: 4, min_h: 8, modes: &["bar", "column", "donut", "detail"] },
    Tpl { id: "cost", title: "成本估算", desc: "基于用量账本与内置价目表", x: 6, y: 74, w: 6, h: 10, min_w: 4, min_h: 8, modes: &["column", "bar", "donut", "detail"] },
];

pub fn tpl(id: &str) -> Option<&'static Tpl> {
    TEMPLATES.iter().find(|t| t.id == id)
}

pub fn tpl_rank(id: &str) -> usize {
    TEMPLATES.iter().position(|t| t.id == id).unwrap_or(99)
}

/// 视图模式的中文名。
pub fn mode_label(m: &str) -> &'static str {
    match m {
        "line" => "折线",
        "bar" => "条形",
        "column" => "柱状",
        "donut" | "ring" => "环形",
        "detail" => "明细",
        _ => "明细",
    }
}

/// 一个模块实例（用户可拖动 / 缩放 / 改名 / 选动效 / 选视图模式）。
#[derive(Clone, Serialize, Deserialize)]
pub struct Inst {
    pub key: String,
    pub tpl: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub fx: Vec<String>,
    #[serde(default)]
    pub mode: String,
}

impl Inst {
    pub fn display_title(&self) -> String {
        if let Some(t) = self.title.as_deref() {
            if !t.trim().is_empty() {
                return t.trim().to_string();
            }
        }
        tpl(&self.tpl).map(|t| t.title.to_string()).unwrap_or_else(|| self.tpl.clone())
    }

    pub fn eff_mode(&self) -> String {
        let t = match tpl(&self.tpl) {
            Some(t) => t,
            None => return "detail".into(),
        };
        if !self.mode.is_empty() && t.modes.contains(&self.mode.as_str()) {
            return self.mode.clone();
        }
        t.modes.first().map(|s| s.to_string()).unwrap_or_else(|| "detail".into())
    }

    /// 某动效在这块积木上是否生效：
    /// 1. 全局关闭或系统「减少动态效果」→ 一律关闭；
    /// 2. 省电模式停用开销 3 的重动效；
    /// 3. 实例上显式写 `!id` 关闭，显式写 `id` 开启；
    /// 4. 否则跟随全局默认列表 `motion.defaults`（新积木默认 4 项开启）。
    pub fn fx_on(&self, motion: &Motion, id: &str) -> bool {
        if !motion.enabled || motion.reduce_motion {
            return false;
        }
        if motion.power_saver && fx_cost(id) >= 3 {
            return false;
        }
        if self.fx.iter().any(|x| x == &format!("!{id}")) {
            return false;
        }
        if self.fx.iter().any(|x| x == id) {
            return true;
        }
        motion.defaults.iter().any(|x| x == id)
    }

    /// 切换这块积木上的某个动效（写入实例的显式开/关标记）。
    pub fn toggle_fx(&mut self, motion: &Motion, id: &str) {
        let on = self.fx_on(motion, id);
        let neg = format!("!{id}");
        self.fx.retain(|x| x != id && x != &neg);
        if on {
            // 关掉：默认开启的写 !id，显式开启的直接移除即可
            if motion.defaults.iter().any(|x| x == id) {
                self.fx.push(neg);
            }
        } else if !motion.defaults.iter().any(|x| x == id) {
            self.fx.push(id.to_string());
        }
    }

    pub fn overlaps(&self, o: &Inst) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Dash {
    #[serde(default)]
    pub inst: Vec<Inst>,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "d_full")]
    pub preset: String,
    #[serde(default)]
    pub seq: u32,
    /// v0.2.480：模板搜索词（仅界面态，不落盘）。
    #[serde(skip)]
    pub filter: String,
}
/// v0.2.480：同一模板允许的副本实例上限。
pub const MAX_INST: usize = 6;

fn d_full() -> String {
    "full".into()
}

impl Default for Dash {
    fn default() -> Self {
        let mut d = Dash { inst: Vec::new(), locked: false, preset: "full".into(), seq: 0, filter: String::new() };
        for t in TEMPLATES.iter() {
            d.inst.push(Inst {
                key: t.id.to_string(),
                tpl: t.id.to_string(),
                x: t.x,
                y: t.y,
                w: t.w,
                h: t.h,
                title: None,
                fx: Vec::new(),
                mode: String::new(),
            });
        }
        d
    }
}

pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub modules: &'static [&'static str],
}

pub const PRESETS: [Preset; 4] = [
    Preset { id: "ops", name: "运维视图", desc: "重点看站点健康与实时调用", modules: &["hero", "kpi", "traffic", "health", "tiers", "hot", "calls", "ops"] },
    Preset { id: "cost", name: "成本视图", desc: "重点看模型、免费额度与花费", modules: &["kpi", "modelRank", "freeQuota", "cost", "traffic", "calls"] },
    Preset { id: "minimal", name: "极简视图", desc: "只保留 KPI 与趋势，最省内存", modules: &["kpi", "traffic"] },
    Preset { id: "full", name: "全部模块", desc: "恢复默认的完整面板", modules: &["hero", "kpi", "traffic", "health", "tiers", "hot", "calls", "connect", "checkinCal", "modelRank", "failRank", "ops", "freeQuota", "cost"] },
];

fn mask(x: i32, w: i32) -> u16 {
    let xi = x.clamp(0, COLS);
    let wi = w.clamp(0, COLS - xi);
    if wi == 0 {
        0
    } else {
        let m = ((1u32 << wi) - 1) as u16;
        m << xi
    }
}

/// 旧版 `packLayout` 的移植：按模板规范顺序，逐块找最靠上、最靠左的空位。
/// 同一档预设无论从什么状态切进来，排布都是确定性的。
pub fn pack(inst: &mut Vec<Inst>) {
    let mut order: Vec<usize> = (0..inst.len()).collect();
    order.sort_by(|&a, &b| {
        tpl_rank(&inst[a].tpl)
            .cmp(&tpl_rank(&inst[b].tpl))
            .then(inst[a].y.cmp(&inst[b].y))
            .then(inst[a].x.cmp(&inst[b].x))
            .then(inst[a].key.cmp(&inst[b].key))
    });
    let mut rows: Vec<u16> = Vec::new();
    let mut out: Vec<Inst> = Vec::with_capacity(inst.len());
    for i in order {
        let mut it = inst[i].clone();
        it.w = it.w.clamp(1, COLS);
        it.h = it.h.max(1);
        let mut placed = false;
        'outer: for y in 0..400 {
            for x in 0..=(COLS - it.w) {
                let mut free = true;
                for yy in y..y + it.h {
                    let r = *rows.get(yy as usize).unwrap_or(&0);
                    if r & mask(x, it.w) != 0 {
                        free = false;
                        break;
                    }
                }
                if free {
                    it.x = x;
                    it.y = y;
                    while rows.len() < (y + it.h) as usize {
                        rows.push(0);
                    }
                    for yy in y..y + it.h {
                        rows[yy as usize] |= mask(x, it.w);
                    }
                    placed = true;
                    break 'outer;
                }
            }
        }
        if !placed {
            it.x = 0;
            it.y = rows.len() as i32;
        }
        out.push(it);
    }
    *inst = out;
}

impl Dash {
    pub fn has(&self, tpl_id: &str) -> bool {
        self.inst.iter().any(|i| i.tpl == tpl_id)
    }

    /// v0.2.480：某模板当前已启用的实例数（含副本）。
    pub fn inst_count(&self, tpl_id: &str) -> usize {
        self.inst.iter().filter(|i| i.tpl == tpl_id).count()
    }

    /// v0.2.480：某模板当前实例的 key 列表（用于悬停说明）。
    pub fn inst_keys(&self, tpl_id: &str) -> Vec<String> {
        self.inst.iter().filter(|i| i.tpl == tpl_id).map(|i| i.key.clone()).collect()
    }

    fn unique_key(&self, tpl_id: &str) -> String {
        if !self.inst.iter().any(|i| i.key == tpl_id) {
            return tpl_id.to_string();
        }
        let mut n = 2;
        loop {
            let k = format!("{}-{}", tpl_id, n);
            if !self.inst.iter().any(|i| i.key == k) {
                return k;
            }
            n += 1;
        }
    }

    fn new_inst(&self, tpl_id: &str, y: i32) -> Option<Inst> {
        let t = tpl(tpl_id)?;
        Some(Inst {
            key: self.unique_key(tpl_id),
            tpl: t.id.to_string(),
            x: 0,
            y,
            w: t.w,
            h: t.h,
            title: None,
            fx: Vec::new(),
            mode: String::new(),
        })
    }

    fn bottom(&self) -> i32 {
        self.inst.iter().map(|i| i.y + i.h).max().unwrap_or(0)
    }

    /// 切换预设：保留已有实例的自定义标题 / 动效 / 视图模式，只增删模块并重新排布。
    pub fn apply_preset(&mut self, preset_id: &str) {
        let pr = match PRESETS.iter().find(|p| p.id == preset_id) {
            Some(p) => p,
            None => return,
        };
        let mut next: Vec<Inst> = Vec::new();
        for m in pr.modules {
            if let Some(old) = self.inst.iter().find(|i| i.tpl == *m) {
                let mut it = old.clone();
                if let Some(t) = tpl(m) {
                    it.w = it.w.max(t.min_w).min(COLS);
                    it.h = it.h.max(t.min_h);
                }
                next.push(it);
            } else if let Some(it) = self.new_inst(m, 0) {
                next.push(it);
            }
        }
        // 预设未列出的多余副本（例如手动复制的 kpi-2）在切预设时收起。
        pack(&mut next);
        self.inst = next;
        self.preset = preset_id.to_string();
    }

    pub fn toggle_tpl(&mut self, tpl_id: &str, on: bool) {
        if on {
            if !self.has(tpl_id) {
                if let Some(it) = self.new_inst(tpl_id, self.bottom()) {
                    self.inst.push(it);
                    pack(&mut self.inst);
                }
            }
        } else {
            self.inst.retain(|i| i.tpl != tpl_id);
            pack(&mut self.inst);
        }
        self.preset = "custom".into();
    }

    pub fn add_instance(&mut self, tpl_id: &str) -> Option<String> {
        let it = self.new_inst(tpl_id, self.bottom())?;
        let key = it.key.clone();
        self.inst.push(it);
        pack(&mut self.inst);
        self.preset = "custom".into();
        Some(key)
    }

    pub fn duplicate(&mut self, key: &str) -> Option<String> {
        let src = self.inst.iter().find(|i| i.key == key)?.clone();
        let mut it = src;
        it.key = self.unique_key(&it.tpl);
        it.title = None;
        it.y = self.bottom();
        it.x = 0;
        let nk = it.key.clone();
        self.inst.push(it);
        self.pack_clean();
        self.preset = "custom".into();
        Some(nk)
    }

    pub fn remove(&mut self, key: &str) {
        self.inst.retain(|i| i.key != key);
        self.preset = "custom".into();
    }

    pub fn reset_layout(&mut self) {
        let locked = self.locked;
        *self = Dash::default();
        self.locked = locked;
    }

    /// 把重叠的实例向下推开，直到互不重叠。
    pub fn resolve_overlaps(&mut self) {
        for it in self.inst.iter_mut() {
            let t = tpl(&it.tpl);
            it.w = it.w.clamp(t.map(|x| x.min_w).unwrap_or(2).min(COLS), COLS);
            it.h = it.h.max(t.map(|x| x.min_h).unwrap_or(3));
            it.x = it.x.clamp(0, COLS - it.w);
            it.y = it.y.max(0);
        }
        for _ in 0..80 {
            let mut moved = false;
            let n = self.inst.len();
            let mut push: Vec<(usize, i32)> = Vec::new();
            for i in 0..n {
                for j in 0..n {
                    if i == j {
                        continue;
                    }
                    let a = &self.inst[i];
                    let b = &self.inst[j];
                    if a.overlaps(b) {
                        let ny = a.y + a.h;
                        if b.y < ny && (j as i32) > (i as i32) {
                            push.push((j, ny));
                        }
                    }
                }
            }
            for (j, ny) in push {
                if self.inst[j].y < ny {
                    self.inst[j].y = ny;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
    }

    fn pack_clean(&mut self) {
        self.resolve_overlaps();
    }
}

// ---------------------------------------------------------------- 动效配置

/// 16 种可搭积木动效：id、名称、说明、开销等级（1 轻 / 2 中 / 3 重，省电模式下停用 3）。
pub const FX: [(&str, &str, &str, u8); 16] = [
    ("spotlight", "Spotlight 鼠标聚光灯", "指针周围的柔和光斑，跟随悬停位置", 1),
    ("scrollReveal", "Scroll Reveal 滚动显示", "首次进入总览时卡片淡入上滑", 1),
    ("borderBeam", "Border Beam 边缘流光", "悬停时卡片顶边有一道光掠过", 3),
    ("magnetic", "Magnetic 磁吸按钮", "按钮轻微吸附指针位置", 1),
    ("scrolltelling", "Scrolltelling 滚动叙事", "滚动页面时卡片内容轻微视差", 1),
    ("tilt", "3D Tilt 3D 倾斜", "悬停时卡片高光随指针偏移", 2),
    ("textScramble", "Text Scramble 文字解码", "卡片标题以乱码逐字解码", 2),
    ("shimmer", "Shimmer 流光扫过", "悬停时卡片扫过一道高光", 3),
    ("parallax", "Parallax 视差滚动", "主视觉光斑随指针轻微漂移", 1),
    ("countUp", "Count Up 数字递增", "数值从旧值平滑滑到新值，升降自适应", 1),
    ("hoverLift", "Hover Lift 悬停上浮", "悬停时卡片上浮并加深阴影", 1),
    ("typewriter", "Typewriter 打字机", "卡片标题逐字打出", 1),
    ("stagger", "Stagger 错峰动画", "多张卡片依次错峰入场", 1),
    ("marquee", "Marquee 跑马灯", "主视觉底部实时滚动动态", 3),
    ("spring", "Spring 弹性动画", "上浮与计数带轻微回弹", 2),
    ("easing", "Easing 缓动", "计数与过渡使用缓动曲线", 1),
];

pub const DEFAULT_FX: [&str; 4] = ["hoverLift", "easing", "countUp", "scrollReveal"];

pub fn fx_cost(id: &str) -> u8 {
    FX.iter().find(|f| f.0 == id).map(|f| f.3).unwrap_or(1)
}

fn d_true() -> bool {
    true
}

fn d_reduce() -> bool {
    sys_reduce_motion()
}

fn d_defaults() -> Vec<String> {
    DEFAULT_FX.iter().map(|s| s.to_string()).collect()
}

/// 读取 Windows「减少动态效果」设置（SPI_GETCLIENTAREAANIMATION = 0x1042）。
pub fn sys_reduce_motion() -> bool {
    #[cfg(windows)]
    unsafe {
        let mut on: i32 = 1;
        let ok = windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            0x1042,
            0,
            (&mut on as *mut i32).cast(),
            0,
        );
        if ok != 0 {
            return on == 0;
        }
    }
    false
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Motion {
    #[serde(default = "d_true")]
    pub enabled: bool,
    #[serde(default)]
    pub power_saver: bool,
    #[serde(default)]
    pub glass: bool,
    #[serde(default = "d_reduce")]
    pub reduce_motion: bool,
    #[serde(default = "d_defaults")]
    pub defaults: Vec<String>,
}

impl Default for Motion {
    fn default() -> Self {
        Motion {
            enabled: true,
            power_saver: false,
            glass: false,
            reduce_motion: sys_reduce_motion(),
            defaults: d_defaults(),
        }
    }
}

impl Motion {
    pub fn is_default_fx(&self, id: &str) -> bool {
        self.defaults.iter().any(|x| x == id)
    }

    /// 全局开关某个默认动效（作用于所有未显式覆盖的模块）。
    pub fn toggle_default(&mut self, id: &str) {
        if let Some(p) = self.defaults.iter().position(|x| x == id) {
            self.defaults.remove(p);
        } else {
            self.defaults.push(id.to_string());
        }
    }
}
