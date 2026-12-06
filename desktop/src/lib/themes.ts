export type ThemeId = 'porcelain' | 'graphite' | 'obsidian' | 'midnight' | 'forest';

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
