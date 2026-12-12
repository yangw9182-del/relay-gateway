/**
 * 首页模块注册表 · 积木化（v4）。
 *
 * 设计要点：
 * - `MODULES` 是"模板"，`instances` 是用户真正摆上去的"积木"。
 *   同一个模板可以放多块（kpi / kpi-2 / kpi-3），每块用自己的 key 记住形态，
 *   于是「一个模块多种玩法」= 同时摆一块看明细、一块看环形、一块看折线。
 * - 布局（x/y/w/h）按实例 key 存，与可见性天然合一：删掉积木就没有空位。
 * - `minW/minH` 防止用户把图表压成一条线导致重绘异常。
 * - 预设（运维 / 成本 / 极简 / 全部）一键把某组模板各摆一块。
 *
 * 存储版本：v4（实例化）。旧的 v3（`visible: ModuleId[]`）会在首次加载时自动迁移，
 * 用户已经调好的位置不会丢。
 */
import type { Layout, LayoutItem } from 'react-grid-layout';
import { normalizeFx, type FxId } from './motion';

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

/** 一块积木：`key` 是实例 key（`kpi`、`kpi-2`），`id` 是模板 */
export interface ModuleInstance {
  key: string;
  id: ModuleId;
  /** 自定义标题：覆盖模板默认标题（空则用模板标题） */
  title?: string;
  /** 这块积木自己挑的动效；未选则沿用全局默认（见 lib/motion.ts） */
  fx?: FxId[];
}

export interface DashboardState {
  instances: ModuleInstance[];
  layouts: Layouts;
  /** 锁定布局：禁止拖拽与缩放（防止误碰把调好的面板弄乱） */
  locked?: boolean;
  /** 3D 倾斜：鼠标在积木上移动时按指针位置做轻微透视旋转 */
  tilt?: boolean;
}

// v4：模板 → 实例。旧版 md/sm/sm 布局是「只按比例缩 x/w、不重排行」算出来的，
// 且 `visible` 无法表达"同一模块放多块"。换 key 让旧结构走迁移分支而不是被误读。
const LS_KEY = 'rg.dashboard.v4';
const LS_KEY_V3 = 'rg.dashboard.v3';

/** 所有断点均为 12 栅格：lg 布局直接克隆，不做任何降列换算。 */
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
  const clone = () => lg.map((it) => ({ ...it }));
  return { lg, md: clone(), sm: clone(), xs: clone() };
}

/** 每个模板各摆一块（默认面板）。 */
export function defaultState(): DashboardState {
  return {
    instances: MODULES.map((m) => ({ key: m.id, id: m.id })),
    layouts: defaultLayouts(),
  };
}

/** 从实例 key 反推模板 id（模块 id 都是驼峰，不含 `-`）。 */
export function idOfKey(key: string): ModuleId {
  return key.split('-')[0] as ModuleId;
}

/** 为模板生成不冲突的实例 key：`kpi` 已占用则 `kpi-2`、`kpi-3`… */
export function uniqueKey(id: ModuleId, instances: ModuleInstance[]): string {
  const used = new Set(instances.map((i) => i.key));
  if (!used.has(id)) return id;
  let n = 2;
  while (used.has(`${id}-${n}`)) n += 1;
  return `${id}-${n}`;
}

function instanceItem(key: string, def: ModuleDef, y: number): LayoutItem {
  return { i: key, x: 0, y, w: def.lg.w, h: def.lg.h, minW: def.minW, minH: def.minH };
}

/** 再放一块同模板的积木（落到底部，用户随后可以拖到任何位置）。 */
export function addInstance(state: DashboardState, id: ModuleId): DashboardState {
  const def = MODULE_MAP.get(id);
  if (!def) return state;
  const key = uniqueKey(id, state.instances);
  const layouts: Layouts = {};
  for (const [bp, list] of Object.entries(state.layouts)) {
    layouts[bp] = [...list, instanceItem(key, def, 10_000)];
  }
  // 保险：某个断点缺失时也补上
  for (const bp of Object.keys(BREAKPOINTS)) {
    if (!layouts[bp]) layouts[bp] = [instanceItem(key, def, 10_000)];
  }
  // 注意要带上 locked / tilt 这些顶层开关，否则加一块积木就把开关丢了
  return { ...state, instances: [...state.instances, { key, id }], layouts };
}

/** 移除一块积木（最后一个同名实例移除后，模板回到"未放置"）。 */
export function removeInstance(state: DashboardState, key: string): DashboardState {
  const layouts: Layouts = {};
  for (const [bp, list] of Object.entries(state.layouts)) {
    layouts[bp] = list.filter((it) => it.i !== key);
  }
  return { ...state, instances: state.instances.filter((i) => i.key !== key), layouts };
}

/** 复制一块积木（形态在调用方按 view-mode 一起复制）。 */
export function duplicateInstance(state: DashboardState, key: string): DashboardState {
  const src = state.instances.find((i) => i.key === key);
  if (!src) return state;
  const def = MODULE_MAP.get(src.id);
  if (!def) return state;
  const nextKey = uniqueKey(src.id, state.instances);
  const layouts: Layouts = {};
  for (const [bp, list] of Object.entries(state.layouts)) {
    const cur = list.find((it) => it.i === key);
    layouts[bp] = [
      ...list,
      cur
        ? { ...cur, i: nextKey }
        : instanceItem(nextKey, def, 10_000),
    ];
  }
  return {
    ...state,
    instances: [
      ...state.instances,
      { key: nextKey, id: src.id, title: src.title, fx: src.fx ? [...src.fx] : undefined },
    ],
    layouts,
  };
}

/** 把任意来源的数据洗成合法结构：过滤未知模板、去重 key、补齐缺失布局。 */
function sanitize(raw: Partial<DashboardState> | null | undefined): DashboardState {
  if (!raw || !Array.isArray(raw.instances)) return defaultState();
  const known = new Set(MODULES.map((m) => m.id));
  const instances: ModuleInstance[] = [];
  const seen = new Set<string>();
  for (const item of raw.instances) {
    const id = item?.id as ModuleId;
    if (!known.has(id)) continue;
    let key = typeof item?.key === 'string' && item.key ? item.key : id;
    if (seen.has(key)) key = uniqueKey(id, instances);
    seen.add(key);
    const title = typeof item?.title === 'string' && item.title.trim() ? item.title.trim() : undefined;
    const fx = normalizeFx(item?.fx);
    const next: ModuleInstance = { key, id };
    if (title) next.title = title;
    if (fx.length) next.fx = fx;
    instances.push(next);
  }
  if (!instances.length) return defaultState();

  const keys = new Set(instances.map((i) => i.key));
  const layouts: Layouts = {};
  for (const [bp, list] of Object.entries(raw.layouts || {})) {
    if (!Array.isArray(list)) continue;
    layouts[bp] = (list as LayoutItem[])
      .filter((it) => keys.has(it.i))
      .map((it) => ({ ...it }));
  }
  for (const bp of Object.keys(BREAKPOINTS)) {
    const list = layouts[bp] || (layouts[bp] = []);
    for (const inst of instances) {
      if (list.some((it) => it.i === inst.key)) continue;
      const def = MODULE_MAP.get(inst.id)!;
      list.push(instanceItem(inst.key, def, 10_000));
    }
  }
  // 顶层开关一并保留（sanitize 是关键路径：加载/迁移都会过这里）
  const out: DashboardState = { instances, layouts };
  if (raw.locked === true) out.locked = true;
  if (raw.tilt === true) out.tilt = true;
  return out;
}

/** v3（可见模块列表）→ v4（实例列表）。位置原样保留。 */
function migrateV3(raw: unknown): DashboardState | null {
  if (!raw || typeof raw !== 'object') return null;
  const o = raw as { visible?: unknown; layouts?: unknown };
  if (!Array.isArray(o.visible)) return null;
  const known = new Set(MODULES.map((m) => m.id));
  const instances = (o.visible as unknown[])
    .filter((id): id is ModuleId => typeof id === 'string' && known.has(id as ModuleId))
    .map((id) => ({ key: id, id }));
  if (!instances.length) return null;
  return sanitize({ instances, layouts: o.layouts as Layouts });
}

export function loadDashboard(): DashboardState {
  try {
    const v4 = localStorage.getItem(LS_KEY);
    if (v4) {
      try {
        return sanitize(JSON.parse(v4) as Partial<DashboardState>);
      } catch {
        return defaultState();
      }
    }
    const v3 = localStorage.getItem(LS_KEY_V3);
    if (v3) {
      try {
        const migrated = migrateV3(JSON.parse(v3) as unknown);
        if (migrated) {
          saveDashboard(migrated);
          return migrated;
        }
      } catch {
        /* 迁移失败就走默认 */
      }
    }
  } catch {
    /* 隐私模式 */
  }
  return defaultState();
}

export function saveDashboard(state: DashboardState): void {
  try {
    localStorage.setItem(LS_KEY, JSON.stringify(state));
  } catch {
    /* 存储满或隐私模式：静默降级为仅本次会话 */
  }
}

export function resetDashboard(): DashboardState {
  const s = defaultState();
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
  const base = defaultState();
  const instances = base.instances.filter((i) => keep.has(i.id));
  const layouts: Layouts = {};
  const onlyMonitored = new Set<string>(instances.map((i) => i.key));
  for (const [bp, list] of Object.entries(base.layouts)) {
    layouts[bp] = list.filter((it) => onlyMonitored.has(it.i));
  }
  const s: DashboardState = { instances, layouts };
  saveDashboard(s);
  return s;
}
