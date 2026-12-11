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
  // minH 统一按"内容在最小宽度下的自然高度"来定：用户把模块缩到极限时，
  // 内容刚好装得下而不出现内部滚动条（数值全部来自实测 scrollHeight）。
  { id: 'hero', title: '控制总览', desc: '入口地址 / 密钥 / 快捷动作', lg: { x: 0, y: 0, w: 12, h: 5 }, minW: 6, minH: 4, deps: [] },
  // kpi 缩到 6 栅格（354px）时会掉成 2 列、内容自然高约 377px，minH 给 15 行才不滚动。
  { id: 'kpi', title: '核心指标', desc: '站点 / 账号 / 模型 / 出口 / 签到', lg: { x: 0, y: 5, w: 12, h: 5 }, minW: 6, minH: 6, deps: [] },
  // 7/5 分配：1000px 视口下栅格只有 719px，4/12 仅 232px，健康度标题会被截成「健康度与…」；
  // 5/12 给到约 292px，标题与三行状态都能完整显示。
  { id: 'traffic', title: '流量趋势', desc: '成功/失败吞吐曲线', lg: { x: 0, y: 10, w: 7, h: 10 }, minW: 4, minH: 6, deps: [] },
  { id: 'health', title: '健康度与出口', desc: '成功率环形 + 地区分布', lg: { x: 7, y: 10, w: 5, h: 10 }, minW: 4, minH: 6, deps: [] },
  { id: 'tiers', title: '站点分级', desc: '按响应等级的站点与活号分布', lg: { x: 0, y: 20, w: 6, h: 11 }, minW: 4, minH: 6, deps: ['groups'] },
  // hot 放 6 条记录，h 要 11 行（约 406px）才不滚动；与 tiers 同高，下一行都从 y31 起。
  { id: 'hot', title: '热门调度', desc: '真实路由尝试次数 Top', lg: { x: 6, y: 20, w: 6, h: 11 }, minW: 4, minH: 6, deps: ['groups'] },
  // 从这一行起所有模块宽度都 ≥ 4 栅格（约 232px）。这是内部内容的硬下限：
  // 3 栅格只有 171px，签到概览会折行被截、成本估算小卡会溢出，所以 minW 一并抬到 4。
  // calls / connect 同排等高收尾。
  { id: 'calls', title: '最近调用', desc: '实时调用明细（可看失败）', lg: { x: 0, y: 31, w: 7, h: 8 }, minW: 4, minH: 6, deps: [] },
  { id: 'connect', title: '客户端接入', desc: 'API Base / cURL 示例', lg: { x: 7, y: 31, w: 5, h: 8 }, minW: 4, minH: 5, deps: [] },
  // 中间一排三块等宽（各 4 栅格 ≈ 232px），内容各自独立滚动。
  { id: 'checkinCal', title: '签到概览', desc: '今日入账 / 异常站点', lg: { x: 0, y: 39, w: 4, h: 9 }, minW: 4, minH: 6, deps: ['checkin'] },
  { id: 'modelRank', title: '模型热度', desc: '按调用量排序的模型', lg: { x: 4, y: 39, w: 4, h: 9 }, minW: 4, minH: 6, deps: ['ledger'] },
  { id: 'failRank', title: '失败诊断', desc: '失败原因分布 Top', lg: { x: 8, y: 39, w: 4, h: 9 }, minW: 4, minH: 6, deps: [] },
  // 常用运维铺满整行：它内部是 auto-fit 多列按钮，窄到 5 栅格（293px）时每个按钮会折成三行，
  // 整块要 400px 以上高度才装得下；给满 12 栅格后可 5~6 列并排，两排即收。
  { id: 'ops', title: '常用运维', desc: '签到 / 测速 / 热重载', lg: { x: 0, y: 48, w: 12, h: 6 }, minW: 6, minH: 4, deps: [] },
  // 收尾两块各 6 栅格（≈354px），成本估算的小卡需要这个宽度才排得开。
  { id: 'freeQuota', title: '免费模型', desc: '免费模型数量与站点覆盖', lg: { x: 0, y: 54, w: 6, h: 8 }, minW: 4, minH: 5, deps: ['models'] },
  { id: 'cost', title: '成本估算', desc: '月度花费与预算占用', lg: { x: 6, y: 54, w: 6, h: 8 }, minW: 4, minH: 5, deps: ['ledger'] },
];

export const MODULE_MAP = new Map(MODULES.map((m) => [m.id, m]));

export const BREAKPOINTS = { lg: 1200, md: 980, sm: 700, xs: 0 };
/**
 * 所有断点都用 12 栅格。
 *
 * 早期是 12/8/4/2 递减，但断点判的是**栅格容器宽度**而不是视口：真实桌面窗口
 * 1340px 减掉侧栏后容器只有约 1090px，直接落到 md（8 列）；调试浏览器 1000px 时
 * 容器 719px，落到 sm（4 列）——于是同一个模块一半宽度只剩 171px，环形图挤竖排、
 * KPI 卡片被压扁。既然模块本身可以随意拖拽缩放，栅格就没有必要再按屏幕宽度降列：
 * 统一 12 列能让每个模块的相对宽度在任何窗口下都保持一致。
 */
export const COLS = { lg: 12, md: 12, sm: 12, xs: 12 };
export const ROW_HEIGHT = 26;
export const GRID_MARGIN: [number, number] = [12, 12];

export type Layouts = Record<string, LayoutItem[]>;

export interface DashboardState {
  visible: ModuleId[];
  layouts: Layouts;
  hidden: ModuleId[];
}

// v3：旧版 md/sm 布局是「只按比例缩 x/w、不重排行」算出来的，窄屏下会互相顶到
// 下一行（签到概览/免费模型/成本估算交叉错位），且错误结果被写进 localStorage。
// 换 key 让旧布局整体作废，重新按 v3 的打包算法生成。
const LS_KEY = 'rg.dashboard.v3';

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
  // 所有断点同为 12 栅格：直接复用 lg 布局，不做任何降列换算。
  const clone = () => lg.map((it) => ({ ...it }));
  return { lg, md: clone(), sm: clone(), xs: clone() };
}

/**
 * 把 12 栅格布局压到更少列：按原始视觉顺序（先 y 后 x）做「货架式」重排。
 *
 * 现在所有断点都是 12 栅格，这个函数暂时没有调用方；保留是因为将来若要为
 * 手机等超窄屏单独降列，仍需要「重排行」而不是「等比缩 x/w」的算法——
 * 早期只缩 x/w 不重排的做法会让同一行的模块被压窄后横向冲突，
 * react-grid-layout 只能把其中一个整体推到下一行，产生交叉错位。
 */
function refit(lg: Layout, from: number, to: number): LayoutItem[] {
  const order = [...lg].sort((a, b) => a.y - b.y || a.x - b.x);
  const out: LayoutItem[] = [];
  let x = 0;
  let y = 0;
  let rowH = 0;
  for (const it of order) {
    const w = Math.max(1, Math.min(to, Math.round((it.w * to) / from)));
    if (x + w > to) {
      y += rowH;
      x = 0;
      rowH = 0;
    }
    out.push({ ...it, x, y, w, minW: Math.min(w, it.minW ?? 1) });
    x += w;
    rowH = Math.max(rowH, it.h);
  }
  return out;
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
