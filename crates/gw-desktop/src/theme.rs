//! §4.435：自绘 UI 的多套主题（v0.2.491 起共 16 套，全部取自 GitHub 高星开源配色项目：
//! Catppuccin / Gruvbox / Tokyo Night / Everforest / Rosé Pine / Solarized / Nord /
//! Dracula / Kanagawa / Night Owl / Monokai / Ayu / Flexoki）以及 egui 样式/字体注入。
//! 纯 Rust 绘制，不依赖任何 WebView。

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

pub const THEMES: &[Palette] = &[
    // v0.2.490：主题色板改用高星开源配色方案（Catppuccin / Gruvbox / Tokyo Night / Everforest / Rosé Pine / Solarized / Nord）
    // 0) 雅白云母 ← Catppuccin Latte（浅色）：奶白蓝灰底 + 纯白卡片 + 钴蓝强调
    Palette {
        id: "porcelain",
        label: "雅白云母",
        dark: false,
        canvas: [239, 241, 245],
        sidebar: [230, 233, 239],
        surface: [255, 255, 255],
        elevated: [243, 245, 249],
        ink: [76, 79, 105],
        muted: [108, 111, 133],
        border: [204, 208, 218],
        accent: [30, 102, 245],
    },
    // 1) 石墨轻雾 ← Gruvbox Dark Soft（暖炭灰）：暖灰底 + 暖米白文字 + 琥珀黄强调
    Palette {
        id: "graphite",
        label: "石墨轻雾",
        dark: true,
        canvas: [40, 40, 40],
        sidebar: [50, 48, 47],
        surface: [60, 56, 54],
        elevated: [80, 73, 69],
        ink: [235, 219, 178],
        muted: [168, 153, 132],
        border: [88, 81, 77],
        accent: [250, 189, 47],
    },
    // 2) 深邃炭黑 ← Catppuccin Mocha（深色）：深蓝紫黑底 + 柔和薰衣草蓝强调
    Palette {
        id: "obsidian",
        label: "深邃炭黑",
        dark: true,
        canvas: [17, 17, 27],
        sidebar: [24, 24, 37],
        surface: [30, 30, 46],
        elevated: [49, 50, 68],
        ink: [205, 214, 244],
        muted: [147, 153, 178],
        border: [69, 71, 90],
        accent: [137, 180, 250],
    },
    // 3) 暗夜极光 ← Tokyo Night Night（深蓝夜空）：墨蓝底 + 电光蓝强调
    Palette {
        id: "midnight",
        label: "暗夜极光",
        dark: true,
        canvas: [26, 27, 38],
        sidebar: [22, 22, 30],
        surface: [36, 40, 59],
        elevated: [41, 46, 66],
        ink: [192, 202, 245],
        muted: [125, 137, 177],
        border: [45, 51, 75],
        accent: [122, 162, 247],
    },
    // 4) 墨韵松林 ← Everforest Dark Medium（森系）：灰绿底 + 苔藓绿强调
    Palette {
        id: "forest",
        label: "墨韵松林",
        dark: true,
        canvas: [45, 53, 59],
        sidebar: [52, 63, 68],
        surface: [61, 72, 77],
        elevated: [71, 82, 88],
        ink: [211, 198, 170],
        muted: [150, 156, 143],
        border: [83, 96, 102],
        accent: [167, 192, 128],
    },
    // 5) 樱雾晨光 ← Rosé Pine Dawn（浅色）：暖粉白底 + 梅紫墨色 + 玫瑰强调
    Palette {
        id: "sakura",
        label: "樱雾晨光",
        dark: false,
        canvas: [250, 244, 237],
        sidebar: [255, 250, 243],
        surface: [255, 250, 243],
        elevated: [244, 237, 232],
        ink: [87, 82, 121],
        muted: [137, 132, 152],
        border: [223, 218, 217],
        accent: [180, 99, 122],
    },
    // 6) 戈壁暖沙 ← Solarized Light（经典暖纸）：羊皮纸底 + 蓝灰墨色 + 赭橙强调
    Palette {
        id: "sand",
        label: "戈壁暖沙",
        dark: false,
        canvas: [253, 246, 227],
        sidebar: [238, 232, 213],
        surface: [254, 250, 238],
        elevated: [246, 239, 220],
        ink: [88, 110, 117],
        muted: [120, 138, 143],
        border: [222, 214, 190],
        accent: [203, 75, 22],
    },
    // 7) 北境冷杉 ← Nord（极地冷蓝）：北极蓝灰底 + 冰蓝强调
    Palette {
        id: "nord",
        label: "北境冷杉",
        dark: true,
        canvas: [46, 52, 64],
        sidebar: [52, 58, 71],
        surface: [59, 66, 82],
        elevated: [67, 76, 94],
        ink: [236, 239, 244],
        muted: [143, 156, 178],
        border: [76, 86, 106],
        accent: [136, 192, 208],
    },
    // v0.2.491：在原有 8 套高星配色之上再扩 8 套（共 16 套），全部来自 GitHub 高星开源主题：
    // Dracula（★23.6k）/ Gruvbox Light（★15.9k）/ Solarized Dark（★6.6k）/ Kanagawa（★6.5k）/
    // Flexoki（★4.0k）/ Night Owl（★3.0k）/ Ayu（★1.8k）/ Monokai（★1.5k）。
    // 8) 德古拉夜 ← Dracula（深色）：暗紫灰底 + 玫紫强调
    Palette {
        id: "dracula",
        label: "德古拉夜",
        dark: true,
        canvas: [40, 42, 54],
        sidebar: [33, 34, 44],
        surface: [52, 55, 70],
        elevated: [68, 71, 90],
        ink: [248, 248, 242],
        muted: [154, 162, 205],
        border: [68, 71, 90],
        accent: [189, 147, 249],
    },
    // 9) 神奈川浪 ← Kanagawa（深色）：墨蓝和纸底 + 浪花蓝强调
    Palette {
        id: "kanagawa",
        label: "神奈川浪",
        dark: true,
        canvas: [31, 31, 40],
        sidebar: [22, 22, 29],
        surface: [42, 42, 55],
        elevated: [54, 54, 70],
        ink: [220, 215, 186],
        muted: [137, 134, 122],
        border: [54, 54, 70],
        accent: [126, 156, 216],
    },
    // 10) 夜猫深蓝 ← Night Owl（深色）：午夜深海蓝底 + 星蓝强调
    Palette {
        id: "nightowl",
        label: "夜猫深蓝",
        dark: true,
        canvas: [1, 22, 39],
        sidebar: [1, 14, 26],
        surface: [11, 41, 66],
        elevated: [29, 59, 83],
        ink: [214, 222, 235],
        muted: [130, 160, 186],
        border: [29, 59, 83],
        accent: [130, 170, 255],
    },
    // 11) 莫诺凯粉 ← Monokai（深色）：炭褐底 + 亮粉强调
    Palette {
        id: "monokai",
        label: "莫诺凯粉",
        dark: true,
        canvas: [39, 40, 34],
        sidebar: [30, 31, 28],
        surface: [46, 47, 42],
        elevated: [62, 61, 50],
        ink: [248, 248, 242],
        muted: [160, 156, 140],
        border: [73, 72, 62],
        accent: [249, 38, 114],
    },
    // 12) 阿尤暖橙 ← Ayu Mirage（深色）：蓝灰夜底 + 暖橙强调
    Palette {
        id: "ayu",
        label: "阿尤暖橙",
        dark: true,
        canvas: [31, 36, 48],
        sidebar: [28, 33, 43],
        surface: [35, 40, 52],
        elevated: [52, 58, 73],
        ink: [204, 202, 194],
        muted: [138, 145, 153],
        border: [52, 58, 73],
        accent: [255, 204, 102],
    },
    // 13) 深海青蓝 ← Solarized Dark（深色）：墨青底 + 海蓝强调
    Palette {
        id: "solardark",
        label: "深海青蓝",
        dark: true,
        canvas: [0, 43, 54],
        sidebar: [7, 54, 66],
        surface: [10, 56, 69],
        elevated: [18, 75, 90],
        ink: [160, 175, 175],
        muted: [125, 147, 155],
        border: [20, 75, 90],
        accent: [38, 139, 210],
    },
    // 14) 复古暖纸 ← Gruvbox Light（浅色）：米黄纸底 + 铁锈橙强调
    Palette {
        id: "gruvlight",
        label: "复古暖纸",
        dark: false,
        canvas: [251, 241, 199],
        sidebar: [235, 219, 178],
        surface: [249, 245, 215],
        elevated: [235, 219, 178],
        ink: [60, 56, 54],
        muted: [124, 111, 100],
        border: [213, 196, 161],
        accent: [175, 58, 3],
    },
    // 15) 纸墨暖橙 ← Flexoki Light（浅色）：象牙纸底 + 赭橙强调
    Palette {
        id: "flexoki",
        label: "纸墨暖橙",
        dark: false,
        canvas: [245, 243, 233],
        sidebar: [231, 229, 218],
        surface: [255, 252, 240],
        elevated: [240, 238, 227],
        ink: [16, 15, 15],
        muted: [111, 110, 105],
        border: [218, 216, 206],
        accent: [188, 82, 21],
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
        // v0.2.490：语义色恢复清晰可辨的柔和饱和值（随高星主题色板协调）。
        match self {
            Tone::Green => Color32::from_rgb(16, 185, 129),
            Tone::Blue => Color32::from_rgb(14, 165, 233),
            Tone::Violet => Color32::from_rgb(139, 92, 246),
            Tone::Amber => Color32::from_rgb(245, 158, 11),
            Tone::Rose => Color32::from_rgb(244, 63, 94),
        }
    }
    /// 深一档语义色（用于大号数字文本）。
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

/// Phosphor Light 图标字体族（预描边字形，直接按字符码点绘制）。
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
    // v0.2.489：内嵌 Phosphor Light 图标字体（细线几何风格，轮廓字形按码点绘制），注册为独立字体族 "icon"。
    let icon_families = vec![egui::epaint::text::InsertFontFamily {
        family: FontFamily::Name("icon".into()),
        priority: egui::epaint::text::FontPriority::Highest,
    }];
    ctx.add_font(egui::epaint::text::FontInsert::new(
        "phosphor-light-icon",
        egui::FontData::from_static(include_bytes!("../assets/phosphor-light.ttf")),
        icon_families,
    ));
}
