export type ThemeId =
  | 'porcelain'
  | 'graphite'
  | 'obsidian'
  | 'midnight'
  | 'forest'
  | 'sakura'
  | 'sand'
  | 'nord';

export interface ThemeDef {
  id: ThemeId;
  name: string;
  desc: string;
  dark: boolean;
  preview: {
    canvas: string;
    sidebar: string;
    card: string;
    accent: string;
  };
}

export const THEMES: ThemeDef[] = [
  {
    id: 'porcelain',
    name: '雅白云母',
    desc: '澄澈亮白 · 曜石强调',
    dark: false,
    preview: {
      canvas: '#F4F5F8',
      sidebar: '#FFFFFF',
      card: '#FFFFFF',
      accent: '#18181B',
    },
  },
  {
    id: 'graphite',
    name: '石墨轻雾',
    desc: 'macOS 冷灰 · 细腻层级',
    dark: false,
    preview: {
      canvas: '#ECEEF2',
      sidebar: '#E4E7ED',
      card: '#F9FAFB',
      accent: '#0284C7',
    },
  },
  {
    id: 'obsidian',
    name: '深邃炭黑',
    desc: '经典暗黑 · 高对比度',
    dark: true,
    preview: {
      canvas: '#09090B',
      sidebar: '#111114',
      card: '#16161A',
      accent: '#38BDF8',
    },
  },
  {
    id: 'midnight',
    name: '暗夜极光',
    desc: '深海湛蓝 · 星云微光',
    dark: true,
    preview: {
      canvas: '#060B17',
      sidebar: '#0B1222',
      card: '#101A30',
      accent: '#38BDF8',
    },
  },
  {
    id: 'forest',
    name: '墨韵松林',
    desc: '沉稳深绿 · 柔和护眼',
    dark: true,
    preview: {
      canvas: '#06110D',
      sidebar: '#0A1A14',
      card: '#0F241C',
      accent: '#34D399',
    },
  },
  {
    id: 'sakura',
    name: '樱雾晨光',
    desc: '浅粉暖调 · 柔和高级',
    dark: false,
    preview: {
      canvas: '#FBF3F5',
      sidebar: '#FFF7F9',
      card: '#FFFFFF',
      accent: '#DB2777',
    },
  },
  {
    id: 'sand',
    name: '戈壁暖沙',
    desc: '米杏纸感 · 长时阅读',
    dark: false,
    preview: {
      canvas: '#F6F1E7',
      sidebar: '#FBF7EF',
      card: '#FFFDF8',
      accent: '#B45309',
    },
  },
  {
    id: 'nord',
    name: '北境冷杉',
    desc: 'Nord 冷蓝 · 极简克制',
    dark: true,
    preview: {
      canvas: '#2E3440',
      sidebar: '#333A47',
      card: '#3B4252',
      accent: '#88C0D0',
    },
  },
];

const THEME_MAP = new Map(THEMES.map((t) => [t.id, t]));

export function resolveTheme(id?: string | null): ThemeDef {
  if (id && THEME_MAP.has(id as ThemeId)) return THEME_MAP.get(id as ThemeId)!;
  if (id === 'dark') return THEME_MAP.get('obsidian')!;
  if (id === 'light') return THEME_MAP.get('porcelain')!;
  return THEME_MAP.get('porcelain')!;
}

export function applyTheme(id: ThemeId): ThemeDef {
  const def = resolveTheme(id);
  const root = document.documentElement;
  root.dataset.theme = def.id;
  root.classList.toggle('dark', def.dark);
  localStorage.setItem('rg.theme', def.id);
  return def;
}

/* ── 可访问性偏好：色盲友好色板 / 减少动效 ─────────────────────────── */

export function getColorBlind(): boolean {
  try {
    return localStorage.getItem('rg.colorblind') === '1';
  } catch {
    return false;
  }
}

export function setColorBlind(on: boolean): void {
  try {
    localStorage.setItem('rg.colorblind', on ? '1' : '0');
  } catch {
    /* ignore */
  }
  document.documentElement.dataset.colorblind = on ? '1' : '0';
}

export function getReduceMotion(): boolean {
  try {
    const saved = localStorage.getItem('rg.reducemotion');
    if (saved !== null) return saved === '1';
    // 未显式设置时跟随系统偏好
    return (
      typeof window !== 'undefined' &&
      !!window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
    );
  } catch {
    return false;
  }
}

export function setReduceMotion(on: boolean): void {
  try {
    localStorage.setItem('rg.reducemotion', on ? '1' : '0');
  } catch {
    /* ignore */
  }
  document.documentElement.dataset.reduceMotion = on ? '1' : '0';
  // 通知正在跑的 rAF 动效（数字滚动 / 文字动效 / 指针光效）立刻收尾。
  // 只写 dataset 的话，已经启动的动画会继续跑完——开关看起来「没反应」。
  if (typeof window !== 'undefined') {
    window.dispatchEvent(new Event('rg:reduce-motion'));
  }
}

/** 启动时一次性应用所有外观与可访问性偏好 */
export function initAppearance(): ThemeId {
  const id = getSavedTheme();
  applyTheme(id);
  setColorBlind(getColorBlind());
  setReduceMotion(getReduceMotion());
  return id;
}

export function getSavedTheme(): ThemeId {
  try {
    const saved = localStorage.getItem('rg.theme');
    if (saved) return resolveTheme(saved).id;
    return 'porcelain';
  } catch {
    return 'porcelain';
  }
}

export function cycleNextTheme(current: ThemeId): ThemeDef {
  const idx = THEMES.findIndex((t) => t.id === current);
  const next = THEMES[(idx + 1) % THEMES.length];
  return applyTheme(next.id);
}
