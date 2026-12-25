//! §4.435：自绘 UI 的 8 套主题（与旧 Web 面板 `desktop/src/lib/themes.ts` 色板一一对应）
//! 以及 egui 样式/字体注入。纯 Rust 绘制，不依赖任何 WebView。

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, ThemePreference, Visuals,
};

/// 一套主题的 9 个语义色（RGB 0-255）。
#[derive(Clone, Copy)]
pub struct Palette {
    pub id: &'static str,
    pub label: &'static str,
    pub dark: bool,
    pub canvas: [u8; 3],
    pub sidebar: [u8; 3],
    pub surface: [u8; 3],
    pub elevated: [u8; 3],
    pub ink: [u8; 3],
    pub muted: [u8; 3],
    pub border: [u8; 3],
    pub accent: [u8; 3],
}

pub const THEMES: [Palette; 8] = [
    Palette {
        id: "porcelain",
        label: "雅白云母",
        dark: false,
        canvas: [243, 245, 248],
        sidebar: [250, 251, 253],
        surface: [255, 255, 255],
        elevated: [246, 248, 251],
        ink: [24, 27, 34],
        muted: [100, 108, 122],
        border: [224, 229, 236],
        accent: [37, 99, 235],
    },
    Palette {
        id: "graphite",
        label: "石墨轻雾",
        dark: false,
        canvas: [230, 232, 237],
        sidebar: [237, 239, 243],
        surface: [250, 250, 251],
        elevated: [240, 242, 246],
        ink: [25, 28, 35],
        muted: [88, 97, 112],
        border: [208, 213, 222],
        accent: [51, 65, 85],
    },
    Palette {
        id: "obsidian",
        label: "深邃炭黑",
        dark: true,
        canvas: [10, 10, 12],
        sidebar: [15, 15, 18],
        surface: [22, 22, 26],
        elevated: [30, 30, 35],
        ink: [242, 243, 245],
        muted: [158, 161, 170],
        border: [40, 41, 47],
        accent: [129, 140, 248],
    },
    Palette {
        id: "midnight",
        label: "暗夜极光",
        dark: true,
        canvas: [7, 10, 18],
        sidebar: [11, 16, 28],
        surface: [16, 23, 39],
        elevated: [22, 31, 52],
        ink: [228, 235, 247],
        muted: [143, 155, 177],
        border: [30, 42, 68],
        accent: [96, 165, 250],
    },
    Palette {
        id: "forest",
        label: "墨韵松林",
        dark: true,
        canvas: [8, 15, 12],
        sidebar: [12, 21, 17],
        surface: [16, 27, 22],
        elevated: [22, 36, 30],
        ink: [228, 240, 233],
        muted: [140, 165, 152],
        border: [30, 48, 40],
        accent: [72, 199, 142],
    },
    Palette {
        id: "sakura",
        label: "樱雾晨光",
        dark: false,
        canvas: [246, 239, 241],
        sidebar: [253, 247, 249],
        surface: [255, 254, 254],
        elevated: [251, 244, 246],
        ink: [42, 29, 35],
        muted: [118, 98, 107],
        border: [236, 221, 227],
        accent: [196, 64, 120],
    },
    Palette {
        id: "sand",
        label: "戈壁暖沙",
        dark: false,
        canvas: [240, 235, 226],
        sidebar: [249, 245, 238],
        surface: [255, 253, 249],
        elevated: [247, 242, 234],
        ink: [42, 35, 27],
        muted: [110, 99, 85],
        border: [227, 219, 205],
        accent: [173, 92, 38],
    },
    Palette {
        id: "nord",
        label: "北境冷杉",
        dark: true,
        canvas: [43, 48, 59],
        sidebar: [50, 56, 68],
        surface: [58, 65, 79],
        elevated: [67, 75, 91],
        ink: [232, 236, 243],
        muted: [188, 197, 211],
        border: [77, 87, 105],
        accent: [136, 192, 208],
    },
];

pub fn theme_index(id: &str) -> usize {
    THEMES.iter().position(|p| p.id == id).unwrap_or(0)
}

/// §4.437：语义色调（与旧 Web 面板 tailwind 的 tone-500 / tone-600 对应）。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Green,
    Blue,
    Violet,
    Amber,
    Rose,
}

impl Tone {
    pub const ALL: [Tone; 4] = [Tone::Green, Tone::Blue, Tone::Violet, Tone::Amber];
    /// tailwind *-500（用于圆点、描边、图标、进度条）。
    pub fn c500(self) -> Color32 {
        match self {
            Tone::Green => Color32::from_rgb(16, 185, 129),
            Tone::Blue => Color32::from_rgb(14, 165, 233),
            Tone::Violet => Color32::from_rgb(139, 92, 246),
            Tone::Amber => Color32::from_rgb(245, 158, 11),
            Tone::Rose => Color32::from_rgb(244, 63, 94),
        }
    }
    /// tailwind *-600（用于大号数字文本）。
    pub fn c600(self) -> Color32 {
        match self {
            Tone::Green => Color32::from_rgb(5, 150, 105),
            Tone::Blue => Color32::from_rgb(2, 132, 199),
            Tone::Violet => Color32::from_rgb(124, 58, 237),
            Tone::Amber => Color32::from_rgb(217, 119, 6),
            Tone::Rose => Color32::from_rgb(225, 29, 72),
        }
    }
}

/// 粗体字体族（微软雅黑 Bold；缺失时退回系统常规字体）。
pub fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// 等宽字体族。
pub fn mono_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// 常规字体族。
pub fn ui_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Lucide 线性图标字体族（预描边字形，直接按字符码点绘制）。
pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icon".into()))
}

fn c(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

fn mix_c(x: Color32, y: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |p: u8, q: u8| (p as f32 * (1.0 - t) + q as f32 * t).round() as u8;
    Color32::from_rgb(f(x.r(), y.r()), f(x.g(), y.g()), f(x.b(), y.b()))
}

/// 当前主题的语义色视图（每次取用很便宜）。
#[derive(Clone, Copy)]
pub struct Colors {
    pub canvas: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub elevated: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub dark: bool,
}

impl Colors {
    pub fn from(p: &Palette) -> Self {
        Self {
            canvas: c(p.canvas),
            sidebar: c(p.sidebar),
            surface: c(p.surface),
            elevated: c(p.elevated),
            ink: c(p.ink),
            muted: c(p.muted),
            border: c(p.border),
            accent: c(p.accent),
            dark: p.dark,
        }
    }
    /// 语义色（成功绿 / 警告黄 / 失败红），按深浅色微调保证对比度。
    pub fn ok(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(52, 211, 153)
        } else {
            Color32::from_rgb(5, 150, 105)
        }
    }
    pub fn warn(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(251, 191, 36)
        } else {
            Color32::from_rgb(180, 83, 9)
        }
    }
    pub fn bad(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(248, 113, 113)
        } else {
            Color32::from_rgb(220, 38, 38)
        }
    }
    pub fn info(&self) -> Color32 {
        self.accent
    }
    /// 强调色半透明底（选中行、徽标底）。
    pub fn accent_soft(&self, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(
            self.accent.r(),
            self.accent.g(),
            self.accent.b(),
            alpha,
        )
    }
    pub fn soft(&self, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(self.ink.r(), self.ink.g(), self.ink.b(), alpha)
    }
    /// 悬停/按下时的浅色渐变（浅色主题压暗、深色主题提亮）。
    pub fn hover(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(
                self.elevated.r().saturating_add(14),
                self.elevated.g().saturating_add(14),
                self.elevated.b().saturating_add(14),
            )
        } else {
            Color32::from_rgb(
                self.elevated.r().saturating_sub(10),
                self.elevated.g().saturating_sub(10),
                self.elevated.b().saturating_sub(10),
            )
        }
    }
}

/// 把主题落到 egui 的视觉样式上。
pub fn apply(ctx: &egui::Context, idx: usize) {
    let p = &THEMES[idx % THEMES.len()];
    let col = Colors::from(p);
    ctx.set_theme(if p.dark {
        ThemePreference::Dark
    } else {
        ThemePreference::Light
    });
    let mut v = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.dark_mode = p.dark;
    v.panel_fill = col.canvas;
    v.window_fill = col.surface;
    v.extreme_bg_color = col.elevated;
    v.faint_bg_color = crate::paint::mix(col.surface, col.ink, if p.dark { 0.035 } else { 0.022 });
    v.override_text_color = Some(col.ink);
    v.window_stroke = Stroke::new(1.0, col.border);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.hyperlink_color = col.accent;
    v.selection.bg_fill = col.accent_soft(60);
    v.selection.stroke = Stroke::new(1.0, col.accent);
    v.error_fg_color = col.bad();
    v.warn_fg_color = col.warn();
    // v0.2.356：参考 shadcn/elegance 的克制度 —— 中性表面 + 清晰描边 + 柔和悬停。
    // 占位符/弱文本用 muted 的柔和版本，避免默认 0.6 alpha 的黑字过重。
    v.weak_text_color = Some(mix_c(col.muted, col.surface, if p.dark { 0.15 } else { 0.25 }));
    v.weak_text_alpha = 0.78;
    // 控件：输入框/按钮用 surface 底 + border 描边
    v.widgets.noninteractive.bg_fill = col.surface;
    v.widgets.noninteractive.weak_bg_fill = col.surface;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, col.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, col.ink);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(8);
    v.widgets.noninteractive.expansion = 0.0;
    let btn_fill = crate::paint::mix(col.surface, col.ink, if p.dark { 0.04 } else { 0.028 });
    v.widgets.inactive.bg_fill = btn_fill;
    v.widgets.inactive.weak_bg_fill = btn_fill;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, col.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, col.ink);
    v.widgets.inactive.corner_radius = CornerRadius::same(7);
    v.widgets.inactive.expansion = 0.0;
    // hover：中性抬升 + 强调色细边（不再整块铺强调色，减少“发光按钮”感）
    let hov_fill = crate::paint::mix(col.surface, col.ink, if p.dark { 0.09 } else { 0.06 });
    v.widgets.hovered.bg_fill = hov_fill;
    v.widgets.hovered.weak_bg_fill = hov_fill;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, col.accent_soft(if p.dark { 170 } else { 150 }));
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, col.ink);
    v.widgets.hovered.corner_radius = CornerRadius::same(7);
    v.widgets.hovered.expansion = 0.0;
    v.widgets.active.bg_fill = col.accent_soft(if p.dark { 58 } else { 42 });
    v.widgets.active.weak_bg_fill = col.accent_soft(if p.dark { 58 } else { 42 });
    v.widgets.active.bg_stroke = Stroke::new(1.0, col.accent_soft(190));
    v.widgets.active.fg_stroke = Stroke::new(1.5, col.ink);
    v.widgets.active.corner_radius = CornerRadius::same(7);
    v.widgets.active.expansion = 0.0;
    v.widgets.open.bg_fill = col.surface;
    v.widgets.open.weak_bg_fill = col.surface;
    v.widgets.open.bg_stroke = Stroke::new(1.0, col.accent_soft(180));
    v.widgets.open.fg_stroke = Stroke::new(1.0, col.ink);
    v.widgets.open.corner_radius = CornerRadius::same(7);
    v.widgets.open.expansion = 0.0;
    v.text_edit_bg_color = Some(crate::paint::mix(col.surface, col.elevated, 0.35));
    ctx.set_visuals_of(if p.dark { egui::Theme::Dark } else { egui::Theme::Light }, v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.interact_size = egui::vec2(40.0, 28.0);
        s.spacing.menu_margin = egui::Margin::same(8);
        s.spacing.window_margin = egui::Margin::same(12);
        // v0.2.357：细悬浮滚动条，静止时完全隐去，交互时淡入
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.handle_min_length = 28.0;
        s.spacing.scroll.bar_inner_margin = 2.0;
        s.spacing.scroll.bar_outer_margin = 1.0;
        s.spacing.scroll.dormant_background_opacity = 0.0;
        s.spacing.scroll.dormant_handle_opacity = 0.0;
        s.spacing.scroll.interact_background_opacity = 0.06;
        s.spacing.scroll.active_background_opacity = 0.10;
        s.spacing.scroll.interact_handle_opacity = 0.55;
        s.spacing.scroll.active_handle_opacity = 0.85;
        s.text_styles.insert(TextStyle::Small, FontId::new(11.5, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Body, FontId::new(13.5, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(13.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Heading, FontId::new(18.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace));
        s.text_styles.insert(TextStyle::Name("title".into()), FontId::new(19.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Name("kpi".into()), FontId::new(26.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Name("h2".into()), FontId::new(15.0, FontFamily::Proportional));
    });
}

/// 加载系统 CJK 字体（不内嵌 17MB 字体，从 Windows 字体目录按需读取），
/// 作为 Proportional/Monospace 的首选字体；缺失时退回 egui 内置字体。
pub fn install_fonts(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\simsun.ttc",
    ];
    let mut regular: Option<Vec<u8>> = None;
    for path in candidates {
        let Ok(bytes) = std::fs::read(path) else { continue };
        if bytes.len() < 1024 {
            continue;
        }
        let families = vec![
            egui::epaint::text::InsertFontFamily {
                family: FontFamily::Proportional,
                priority: egui::epaint::text::FontPriority::Highest,
            },
            egui::epaint::text::InsertFontFamily {
                family: FontFamily::Monospace,
                priority: egui::epaint::text::FontPriority::Highest,
            },
        ];
        ctx.add_font(egui::epaint::text::FontInsert::new(
            "cjk-system",
            egui::FontData::from_owned(bytes.clone()),
            families,
        ));
        tracing::info!(path, "已加载系统 CJK 字体");
        regular = Some(bytes);
        break;
    }
    if regular.is_none() {
        tracing::warn!("未找到系统 CJK 字体，界面中文可能显示为方块");
    }
    // 粗体族：优先微软雅黑 Bold，缺失时退回常规字体（显式注册，避免 Name("bold") 不存在）。
    let bold_candidates = [r"C:\Windows\Fonts\msyhbd.ttc", r"C:\Windows\Fonts\msyhbd.ttf"];
    let mut bold: Option<Vec<u8>> = None;
    for path in bold_candidates {
        let Ok(bytes) = std::fs::read(path) else { continue };
        if bytes.len() < 1024 {
            continue;
        }
        tracing::info!(path, "已加载系统粗体字体");
        bold = Some(bytes);
        break;
    }
    let bold_bytes = bold.or(regular);
    if let Some(bytes) = bold_bytes {
        let bold_families = vec![egui::epaint::text::InsertFontFamily {
            family: FontFamily::Name("bold".into()),
            priority: egui::epaint::text::FontPriority::Highest,
        }];
        ctx.add_font(egui::epaint::text::FontInsert::new(
            "cjk-bold",
            egui::FontData::from_owned(bytes),
            bold_families,
        ));
    }
    // v0.2.488：内嵌 Lucide 线性图标字体（预描边轮廓字形），注册为独立字体族 "icon"。
    let icon_families = vec![egui::epaint::text::InsertFontFamily {
        family: FontFamily::Name("icon".into()),
        priority: egui::epaint::text::FontPriority::Highest,
    }];
    ctx.add_font(egui::epaint::text::FontInsert::new(
        "lucide-icon",
        egui::FontData::from_static(include_bytes!("../assets/lucide.ttf")),
        icon_families,
    ));
}
