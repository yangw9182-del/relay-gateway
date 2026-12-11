/**
 * 首页模块注册表。
 *
 * 设计要点：
 * - 模块是纯数据+组件，布局（x/y/w/h）与可见性由用户控制，保存在 localStorage。
 * - 默认布局按「信息密度」排布：先 KPI 与健康，再趋势，再明细。
 * - `minW/minH` 防止用户把图表压成一条线导致重绘异常。
 * - 提供三套预设（运维 / 成本 / 极简），一键切换不必手动拖。
 */
import type { Layout, LayoutItem } from 'react-grid-layout';

export type ModuleId =
  | 'hero'
  | 'kpi'
  | 'traffic'
  | 'tiers'
  | 'health'
  | 'hot'
  | 'calls'
  | 'connect'
  | 'ops'
  | 'modelRank'
  | 'failRank'
  | 'checkinCal'
  | 'freeQuota'
  | 'cost';

export interface ModuleDef {
  id: ModuleId;
  title: string;
  desc: string;
  /** 默认布局（12 栅格） */
  lg: { x: number; y: number; w: number; h: number };
  minW: number;
  minH: number;
  /** 该模块依赖的额外数据，用于懒加载判定 */
  deps: Array<'groups' | 'checkin' | 'models' | 'ledger'>;
}

export const MODULES: ModuleDef[] = [
  { id: 'hero', title: '控制总览', desc: '入口地址 / 密钥 / 快捷动作', lg: { x: 0, y: 0, w: 12, h: 4 }, minW: 6, minH: 3, deps: [] },
  { id: 'kpi', title: '核心指标', desc: '站点 / 账号 / 模型 / 出口 / 签到', lg: { x: 0, y: 4, w: 12, h: 4 }, minW: 6, minH: 3, deps: [] },
  { id: 'traffic', title: '流量趋势', desc: '成功/失败吞吐曲线', lg: { x: 0, y: 8, w: 8, h: 9 }, minW: 4, minH: 6, deps: [] },
  { id: 'health', title: '健康度与出口', desc: '成功率环形 + 地区分布', lg: { x: 8, y: 8, w: 4, h: 9 }, minW: 3, minH: 6, deps: [] },
  { id: 'tiers', title: '站点分级', desc: '按响应等级的站点与活号分布', lg: { x: 0, y: 17, w: 6, h: 8 }, minW: 4, minH: 6, deps: ['groups'] },
  { id: 'hot', title: '热门调度', desc: '真实路由尝试次数 Top', lg: { x: 6, y: 17, w: 6, h: 8 }, minW: 4, minH: 6, deps: ['groups'] },
  { id: 'calls', title: '最近调用', desc: '实时调用明细（可看失败）', lg: { x: 0, y: 25, w: 8, h: 9 }, minW: 4, minH: 6, deps: [] },
  { id: 'connect', title: '客户端接入', desc: 'API Base / cURL 示例', lg: { x: 8, y: 25, w: 4, h: 6 }, minW: 3, minH: 4, deps: [] },
  { id: 'ops', title: '常用运维', desc: '签到 / 测速 / 热重载', lg: { x: 8, y: 31, w: 4, h: 6 }, minW: 3, minH: 4, deps: [] },
  { id: 'modelRank', title: '模型热度', desc: '按调用量排序的模型', lg: { x: 0, y: 34, w: 4, h: 8 }, minW: 3, minH: 6, deps: ['ledger'] },
  { id: 'failRank', title: '失败诊断', desc: '失败原因分布 Top', lg: { x: 4, y: 34, w: 4, h: 8 }, minW: 3, minH: 6, deps: [] },
  { id: 'checkinCal', title: '签到概览', desc: '今日入账 / 异常站点', lg: { x: 8, y: 34, w: 4, h: 8 }, minW: 3, minH: 6, deps: ['checkin'] },
  { id: 'freeQuota', title: '免费模型', desc: '免费模型数量与站点覆盖', lg: { x: 0, y: 42, w: 6, h: 7 }, minW: 3, minH: 5, deps: ['models'] },
  { id: 'cost', title: '成本估算', desc: '月度花费与预算占用', lg: { x: 6, y: 42, w: 6, h: 7 }, minW: 3, minH: 5, deps: ['ledger'] },
];

export const MODULE_MAP = new Map(MODULES.map((m) => [m.id, m]));

export const BREAKPOINTS = { lg: 1200, md: 980, sm: 700, xs: 0 };
export const COLS = { lg: 12, md: 8, sm: 4, xs: 2 };
export const ROW_HEIGHT = 26;
export const GRID_MARGIN: [number, number] = [12, 12];

export type Layouts = Record<string, LayoutItem[]>;

export interface DashboardState {
  visible: ModuleId[];
  layouts: Layouts;
  hidden: ModuleId[];
}

const LS_KEY = 'rg.dashboard.v2';

export function defaultLayouts(): Layouts {
  const lg = MODULES.map((m) => ({
    i: m.id,
    x: m.lg.x,
    y: m.lg.y,
    w: m.lg.w,
    h: m.lg.h,
    minW: m.minW,
    minH: m.minH,
  })) as LayoutItem[];
  return { lg, md: refit(lg, 12, 8), sm: refit(lg, 12, 4), xs: refit(lg, 12, 2) };
}

/** 把 12 栅格布局等比压到更少列，保持视觉顺序 */
function refit(lg: Layout, from: number, to: number): LayoutItem[] {
  return lg.map((it) => {
    const w = Math.max(1, Math.min(to, Math.round((it.w * to) / from)));
    const x = Math.max(0, Math.min(to - w, Math.round((it.x * to) / from)));
    return { ...it, x, w, minW: Math.min(w, it.minW ?? 1) };
  });
}

export function loadDashboard(): DashboardState {
  const fallback: DashboardState = {
    visible: MODULES.map((m) => m.id),
    layouts: defaultLayouts(),
    hidden: [],
  };
  try {
    const raw = localStorage.getItem(LS_KEY);
    if (!raw) return fallback;
    const parsed = JSON.parse(raw) as Partial<DashboardState>;
    if (!parsed || !Array.isArray(parsed.visible) || !parsed.layouts) return fallback;
    const known = new Set(MODULES.map((m) => m.id));
    const visible = parsed.visible.filter((id): id is ModuleId => known.has(id as ModuleId));
    // 新版本新增的模块默认补到末尾
    for (const m of MODULES) if (!visible.includes(m.id)) visible.push(m.id);
    const layouts: Layouts = {};
    for (const [bp, list] of Object.entries(parsed.layouts)) {
      if (Array.isArray(list)) {
        layouts[bp] = (list as LayoutItem[]).filter((it) => known.has(it.i as ModuleId));
      }
    }
    if (!layouts.lg || !layouts.lg.length) layouts.lg = defaultLayouts().lg;
    return { visible, layouts, hidden: parsed.hidden || [] };
  } catch {
    return fallback;
  }
}

export function saveDashboard(state: DashboardState): void {
  try {
    localStorage.setItem(LS_KEY, JSON.stringify(state));
  } catch {
    /* 存储满或隐私模式：静默降级为仅本次会话 */
  }
}

export function resetDashboard(): DashboardState {
  const s: DashboardState = { visible: MODULES.map((m) => m.id), layouts: defaultLayouts(), hidden: [] };
  saveDashboard(s);
  return s;
}

export type PresetId = 'ops' | 'cost' | 'minimal' | 'full';

export const PRESETS: { id: PresetId; name: string; desc: string; modules: ModuleId[] }[] = [
  {
    id: 'ops',
    name: '运维视图',
    desc: '重点看站点健康与实时调用',
    modules: ['hero', 'kpi', 'traffic', 'health', 'tiers', 'hot', 'calls', 'ops'],
  },
  {
    id: 'cost',
    name: '成本视图',
    desc: '重点看模型、免费额度与花费',
    modules: ['kpi', 'modelRank', 'freeQuota', 'cost', 'traffic', 'calls'],
  },
  {
    id: 'minimal',
    name: '极简视图',
    desc: '只保留 KPI 与趋势，最省内存',
    modules: ['kpi', 'traffic'],
  },
  {
    id: 'full',
    name: '全部模块',
    desc: '恢复默认的完整面板',
    modules: MODULES.map((m) => m.id),
  },
];

export function applyPreset(preset: PresetId): DashboardState {
  const p = PRESETS.find((x) => x.id === preset) || PRESETS[3];
  const keep = new Set(p.modules);
  const base = defaultLayouts();
  const layouts: Layouts = {};
  for (const [bp, list] of Object.entries(base)) {
    layouts[bp] = list.filter((it) => keep.has(it.i as ModuleId));
  }
  const s: DashboardState = { visible: p.modules.slice(), layouts, hidden: [] };
  saveDashboard(s);
  return s;
}
