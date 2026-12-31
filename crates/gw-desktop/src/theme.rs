//! §4.435：自绘 UI 的多套主题（v0.2.491 起共 16 套，全部取自 GitHub 高星开源配色项目：
//! Catppuccin / Gruvbox / Tokyo Night / Everforest / Rosé Pine / Solarized / Nord /
//! Dracula / Kanagawa / Night Owl / Monokai / Ayu / Flexoki）以及 egui 样式/字体注入。
//! 纯 Rust 绘制，不依赖任何 WebView。
//! v0.2.495：移除 v0.2.494 的 macOS 主题与布局，恢复 16 套配色。
//! v0.2.550：默认 porcelain 与深色 obsidian 恢复「有层次的中性 + 克制色彩」——
//! 画布/侧栏/表面/浮层四级中性阶、发丝线加深可读、强调色改为克制的雾霭蓝与低饱和天蓝
//! （porcelain #40689E / obsidian #60A5FA，均满足白字/画布 AA 对比度）；其余 17 套主题 ID 与配色保持不变。

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, ThemePreference, Visuals,
};

/// 一套主题的 9 个语义色（RGB 0-255）。
/// v0.2.550：`canvas < sidebar / elevated < surface` 保持四级中性层次，
/// `accent` 为克制的中性偏冷强调色（不再用近纯黑 #18181B 充当品牌色）。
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
    // v0.2.493：前 8 套恢复旧 Web 面板的原始配色（见 desktop/src/index.css 的 --c-* 变量），
    // 与历代 WebUI 观感一致；后 8 套（索引 8–15）保持不变（共 16 套）。
    // 0) 雅白云母（浅色）：v0.2.550 恢复层次 —— 冷雾画布 + 纸白侧栏 + 纯白卡片 + 浮层浅灰，
    //    发丝线加深一档可读，强调色改为克制的雾霭蓝（与旧 Web 面板 #016CA9 同调但更柔和）。
    Palette {
        id: "porcelain",
        label: "雅白云母",
        dark: false,
        canvas: [236, 240, 246],
        sidebar: [247, 249, 252],
        surface: [255, 255, 255],
        elevated: [243, 246, 250],
        ink: [15, 23, 42],
        muted: [96, 105, 122],
        border: [214, 222, 234],
        accent: [64, 104, 158],
    },
    // 1) 石墨轻雾（浅色）：冷灰画布 + 柔白卡片 + 天蓝强调
    Palette {
        id: "graphite",
        label: "石墨轻雾",
        dark: false,
        canvas: [232, 234, 239],
        sidebar: [228, 231, 237],
        surface: [249, 250, 251],
        elevated: [241, 243, 247],
        ink: [24, 24, 27],
        muted: [82, 96, 116],
        border: [209, 213, 219],
        accent: [2, 132, 199],
    },
    // 2) 深邃炭黑（深色）：v0.2.550 同步层次 —— 墨蓝炭底 / 抬升侧栏 / 石墨卡片 / 冷高阶，
    //    细边略提亮，强调色用低饱和天蓝，暗色下卡片边缘与高光更清晰。
    Palette {
        id: "obsidian",
        label: "深邃炭黑",
        dark: true,
        canvas: [10, 11, 15],
        sidebar: [15, 17, 23],
        surface: [21, 24, 31],
        elevated: [30, 34, 44],
        ink: [241, 244, 249],
        muted: [154, 162, 178],
        border: [45, 51, 65],
        accent: [96, 165, 250],
    },
    // 3) 暗夜极光（深色）：深海湛蓝 + 星云微光
    Palette {
        id: "midnight",
        label: "暗夜极光",
        dark: true,
        canvas: [6, 11, 23],
        sidebar: [11, 18, 34],
        surface: [16, 26, 48],
        elevated: [24, 38, 68],
        ink: [226, 238, 252],
        muted: [148, 163, 184],
        border: [30, 48, 82],
        accent: [56, 189, 248],
    },
    // 4) 墨韵松林（深色）：沉稳深绿 + 柔和护眼
    Palette {
        id: "forest",
        label: "墨韵松林",
        dark: true,
        canvas: [6, 17, 13],
        sidebar: [10, 26, 20],
        surface: [15, 36, 28],
        elevated: [22, 51, 40],
        ink: [226, 245, 236],
        muted: [141, 175, 159],
        border: [28, 62, 49],
        accent: [52, 211, 153],
    },
    // 5) 樱雾晨光（浅色）：浅粉暖调 + 柔和高级
    Palette {
        id: "sakura",
        label: "樱雾晨光",
        dark: false,
        canvas: [247, 238, 241],
        sidebar: [255, 247, 249],
        surface: [255, 255, 255],
        elevated: [253, 244, 246],
        ink: [39, 26, 32],
        muted: [114, 91, 100],
        border: [240, 222, 228],
        accent: [219, 39, 119],
    },
    // 6) 戈壁暖沙（浅色）：米杏纸感 + 长时阅读
    Palette {
        id: "sand",
        label: "戈壁暖沙",
        dark: false,
        canvas: [241, 235, 224],
        sidebar: [251, 247, 239],
        surface: [255, 253, 248],
        elevated: [249, 244, 235],
        ink: [40, 33, 24],
        muted: [108, 96, 81],
        border: [232, 222, 205],
        accent: [180, 83, 9],
    },
    // 7) 北境冷杉（深色）：Nord 冷蓝 + 极简克制
    Palette {
        id: "nord",
        label: "北境冷杉",
        dark: true,
        canvas: [46, 52, 64],
        sidebar: [51, 58, 71],
        surface: [59, 66, 82],
        elevated: [67, 76, 94],
        ink: [236, 239, 244],
        muted: [196, 205, 219],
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
    // 16) 曜石流光（深色）：Linear / Raycast 高端流光美学，冷曜石底 + 电光天蓝
    Palette {
        id: "luminous",
        label: "曜石流光",
        dark: true,
        canvas: [9, 11, 16],
        sidebar: [12, 15, 22],
        surface: [17, 21, 30],
        elevated: [24, 30, 43],
        ink: [240, 244, 250],
        muted: [148, 160, 184],
        border: [38, 48, 68],
        accent: [56, 189, 248],
    },
    // 17) 极光琉璃（深色）：午夜靛蓝底 + 柔紫靛强调
    Palette {
        id: "aurora",
        label: "极光琉璃",
        dark: true,
        canvas: [7, 9, 20],
        sidebar: [10, 13, 28],
        surface: [15, 20, 38],
        elevated: [22, 30, 56],
        ink: [238, 242, 255],
        muted: [150, 160, 198],
        border: [32, 43, 74],
        accent: [129, 140, 248],
    },
    // 18) 晨曦琉璃（浅色）：高定瓷白底 + 蓝宝石强调
    Palette {
        id: "pearl",
        label: "晨曦琉璃",
        dark: false,
        canvas: [242, 245, 250],
        sidebar: [250, 252, 255],
        surface: [255, 255, 255],
        elevated: [245, 248, 252],
        ink: [15, 23, 42],
        muted: [94, 108, 132],
        border: [218, 226, 238],
        accent: [2, 132, 199],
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
    /// v0.2.550：卡片顶面轻微提亮色（浅色主题向暖白靠一档，深色主题向冷高光靠一档）。
    /// 用于卡片渐变 / 高光层，让 `surface` 不再是死板单色块。
    pub fn surface_hi(&self) -> Color32 {
        if self.dark {
            mix_c(self.surface, Color32::from_rgb(148, 163, 184), 0.07)
        } else {
            mix_c(self.surface, Color32::from_rgb(248, 250, 252), 0.55)
        }
    }
    /// v0.2.550：卡片底面轻微压暗色（与 `surface_hi` 组成极克制的竖向渐变）。
    pub fn surface_lo(&self) -> Color32 {
        if self.dark {
            mix_c(self.surface, Color32::from_rgb(0, 0, 0), 0.10)
        } else {
            mix_c(self.surface, self.canvas, 0.42)
        }
    }
    /// v0.2.550：可读的发丝分隔线（比 border 更轻、比 hairline 更实，用于表格行 / 页头细线）。
    pub fn divider(&self) -> Color32 {
        if self.dark {
            mix_c(self.border, self.ink, 0.10)
        } else {
            mix_c(self.border, self.ink, 0.05)
        }
    }
    /// v0.2.550：柔和的环境阴影色（浅色 slate 调、深色近黑）。
    pub fn shadow_ink(&self, alpha: u8) -> Color32 {
        if self.dark {
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha)
        } else {
            Color32::from_rgba_unmultiplied(15, 23, 42, alpha)
        }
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
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    // v0.2.550：浮层/窗口柔和阴影 —— 浅色 slate 低透明、深色近黑，建立浮层与画布层次。
    let ws = chrome_shadow(p.dark, false);
    v.window_shadow = egui::Shadow {
        offset: [0, ws.0],
        blur: ws.1,
        spread: 0,
        color: col.shadow_ink(ws.2),
    };
    let ps = chrome_shadow(p.dark, true);
    v.popup_shadow = egui::Shadow {
        offset: [0, ps.0],
        blur: ps.1,
        spread: 0,
        color: col.shadow_ink(ps.2),
    };
    v.hyperlink_color = col.accent;
    v.selection.bg_fill = col.accent_soft(if p.dark { 72 } else { 56 });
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
    v.widgets.noninteractive.corner_radius = CornerRadius::same(9);
    v.widgets.noninteractive.expansion = 0.0;
    let btn_fill = crate::paint::mix(col.surface, col.ink, if p.dark { 0.05 } else { 0.03 });
    v.widgets.inactive.bg_fill = btn_fill;
    v.widgets.inactive.weak_bg_fill = btn_fill;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, col.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, col.ink);
    v.widgets.inactive.corner_radius = CornerRadius::same(8);
    v.widgets.inactive.expansion = 0.0;
    // hover：中性抬升 + 柔和强调色细边（不再整块铺强调色，减少“发光按钮”感）
    let hov_fill = crate::paint::mix(col.surface, col.accent, if p.dark { 0.08 } else { 0.055 });
    v.widgets.hovered.bg_fill = hov_fill;
    v.widgets.hovered.weak_bg_fill = hov_fill;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, col.accent_soft(if p.dark { 168 } else { 138 }));
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, col.ink);
    v.widgets.hovered.corner_radius = CornerRadius::same(8);
    v.widgets.hovered.expansion = 0.0;
    v.widgets.active.bg_fill = crate::paint::mix(col.surface, col.accent, if p.dark { 0.16 } else { 0.11 });
    v.widgets.active.weak_bg_fill = crate::paint::mix(col.surface, col.accent, if p.dark { 0.16 } else { 0.11 });
    v.widgets.active.bg_stroke = Stroke::new(1.0, col.accent_soft(176));
    v.widgets.active.fg_stroke = Stroke::new(1.5, col.ink);
    v.widgets.active.corner_radius = CornerRadius::same(8);
    v.widgets.active.expansion = 0.0;
    v.widgets.open.bg_fill = col.surface;
    v.widgets.open.weak_bg_fill = col.surface;
    v.widgets.open.bg_stroke = Stroke::new(1.0, col.accent_soft(170));
    v.widgets.open.fg_stroke = Stroke::new(1.0, col.ink);
    v.widgets.open.corner_radius = CornerRadius::same(8);
    v.widgets.open.expansion = 0.0;
    v.text_edit_bg_color = Some(crate::paint::mix(col.elevated, col.surface, 0.45));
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

/// 加载系统字体（不内嵌大字体，从 Windows 字体目录按需读取）：
/// - Proportional：Segoe UI Variable / Segoe UI 优先，msyh.ttc 作为中文 fallback；
/// - Monospace：Cascadia Mono / Consolas 优先，msyh.ttc 仅作次级中文 fallback。
/// - 粗体族与 Phosphor Light 图标字体保持独立注册。
pub fn install_fonts(ctx: &egui::Context) {
    // 1) 先以 Highest 注入 CJK 字体，随后再把拉丁/等宽字体插到它前面，
    //    保证最终优先级顺序为：Proportional = [SegoeUI, CJK, ...], Monospace = [CascadiaMono/Consola, CJK, ...]。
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
    // 2) Proportional 最高优先级：Segoe UI Variable / Segoe UI（英文/数字更利落）
    let ui_candidates = [
        r"C:\Windows\Fonts\SegUIVar.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
    ];
    for path in ui_candidates {
        let Ok(bytes) = std::fs::read(path) else { continue };
        if bytes.len() < 1024 {
            continue;
        }
        let families = vec![egui::epaint::text::InsertFontFamily {
            family: FontFamily::Proportional,
            priority: egui::epaint::text::FontPriority::Highest,
        }];
        ctx.add_font(egui::epaint::text::FontInsert::new(
            "ui-latin-system",
            egui::FontData::from_owned(bytes),
            families,
        ));
        tracing::info!(path, "已加载系统 UI 主字体");
        break;
    }
    // 3) Monospace 最高优先级：Cascadia Mono / Consolas（真等宽数字与代码，严禁被 msyh.ttc 覆盖）
    let mono_candidates = [
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\consola.ttf",
    ];
    for path in mono_candidates {
        let Ok(bytes) = std::fs::read(path) else { continue };
        if bytes.len() < 1024 {
            continue;
        }
        let families = vec![egui::epaint::text::InsertFontFamily {
            family: FontFamily::Monospace,
            priority: egui::epaint::text::FontPriority::Highest,
        }];
        ctx.add_font(egui::epaint::text::FontInsert::new(
            "mono-system",
            egui::FontData::from_owned(bytes),
            families,
        ));
        tracing::info!(path, "已加载系统等宽字体");
        break;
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

/// v0.2.624：去除模板化的重投影 —— 窗口与浮层阴影回收到更小偏移、更小模糊半径与更低透明，
/// 由「浮起来的卡片」变成贴合纸面的细边层次（返回 偏移dy / 模糊半径 / 阴影 alpha）。
pub fn chrome_shadow(dark: bool, popup: bool) -> (i8, u8, u8) {
    let blur = if popup { 9 } else { 12 };
    let dy = if popup { 2 } else { 4 };
    let alpha = match (dark, popup) {
        (true, true) => 54,
        (true, false) => 46,
        (false, true) => 16,
        (false, false) => 14,
    };
    (dy, blur, alpha)
}

#[cfg(test)]
mod tests {
    use super::{chrome_shadow, theme_index, Colors, THEMES};

    #[test]
    fn v624_chrome_shadow_branches() {
        assert_eq!(chrome_shadow(true, false), (4, 12, 46));
        assert_eq!(chrome_shadow(true, true), (2, 9, 54));
        assert_eq!(chrome_shadow(false, false), (4, 12, 14));
        assert_eq!(chrome_shadow(false, true), (2, 9, 16));
    }

    #[test]
    fn v624_theme_registry_intact() {
        assert_eq!(THEMES.len(), 19);
        assert_eq!(THEMES[0].id, "porcelain");
        assert_eq!(THEMES[2].id, "obsidian");
        assert_eq!(theme_index("porcelain"), 0);
        assert_eq!(theme_index("obsidian"), 2);
        assert_eq!(theme_index("no-such-theme"), 0);
        let c = Colors::from(&THEMES[0]);
        assert!(!c.dark);
        assert!(c.surface_hi().r() >= 248);
        assert!(c.surface_lo().b() <= c.surface.b());
    }
}
