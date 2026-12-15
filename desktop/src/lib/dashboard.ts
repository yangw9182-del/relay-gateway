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
  /**
   * 该模块依赖的额外数据，用于懒加载判定。
   *
   * `groups` / `checkin` 由 Overview 统一拉取（30s 一轮），所以必须标对：
   * 漏标会让模块拿到空数组、多标会白拉一份 300 条站点列表。
   * `models` / `ledger` 是模块内部各自 `useModels` / `useLedger` 带缓存取的，
   * 这里只作为声明，Overview 不会据此发请求。
   */
  deps: Array<'groups' | 'checkin' | 'models' | 'ledger'>;
}

export const MODULES: ModuleDef[] = [
  // 坐标单位说明：`h` / `minH` / `y` 用的是**行高单位**（见 ROW_HEIGHT = 9px）。
  // 旧版单位是 26px，这里全部乘 2 并配合 9px 行高 + 10px 纵向间距：
  //   2h * 9 + (2h - 1) * 10 ≈ h * 26 + (h - 1) * 12
  // 即**像素高度与旧版完全一致**，但纵向步长从 38px 降到 19px，拖拽缩放时不再一跳一格。
  // minH 统一按"内容在最小宽度（minW）下的自然高度"来定，目的是让用户把模块缩到
  // 极限时内容仍然装得下、不出现内部滚动条。数值来源是把四个断点的每块都压到
  // minW/minH 后逐块量「非 absolute/fixed 子元素的最底部」与卡片内边距的差：
  //   溢出 px ÷ 19（一格 = 9px 行高 + 10px 间距）向上取整，加回 minH。
  // 注意**不能**用 scrollHeight 当依据：hero 的 <Aurora/> 是 inset:-20% 的装饰层，
  // 会把 scrollHeight 虚增几十像素，据此推出来的 minH 会偏大一圈。
  // hero 因为走自绘卡片（没有 ModuleShell 那层滚动），已单独给它加了 overflow-y-auto，
  // 所以这里不再靠抬 minH 兜底，保持 h=10（约 181px）不动，默认布局才不会变。
  { id: 'hero', title: '控制总览', desc: '入口地址 / 密钥 / 快捷动作', lg: { x: 0, y: 0, w: 12, h: 10 }, minW: 6, minH: 10, deps: [] },
  // kpi 缩到 6 栅格（354px）时内容自然高度会涨——但那是**旧的 auto-fit 时代**：
  // 当时列数由宽度决定，窄了就从 1 行折成 2 行、自然高 256px，所以 minH 定成 12（218px）。
  // §4.63 把列数写死 5 列之后，窄卡靠容器查询逐级删修饰（说明/图标/分母），
  // 单卡反而更矮，正文在任何宽度都装得下（519 档实测 body 123/123、零滚动）。
  // 所以 minH 回落到 10，与 h 相等 —— 否则 1px 拖拽就会触发 minMaxSize 把卡片
  // 从 180px 硬顶到 218px，正是用户说的「一拖就跳」。
  // §4.174 minW 6 → 9：minW=6 在**最小窗口**下是坏的。上面那句「窄卡靠容器查询
  // 逐级删修饰、单卡反而更矮」只在容器查询能删到干净时成立，而标签和数字删不掉：
  // 871 宽主窗（栅格 590、colW 38.2）下 6 列 = 289px，五张卡各 45.5px、正文 23.5px，
  // 而四个字的标签「活跃站点」要 42px → 截掉 20px（只剩「活跃」两字）；
  // 数字「888」要 32.4px 也放不下，「9,999」要 48.1px 更是切掉一半。
  // 8 列（390px、单卡 65.6、正文 43.6）虽然标签够了，但真实计数里最容易出现的
  // 「9,999」（18px 下 48.1px）仍放不下，必须再配一次字号降档（见 Overview.tsx
  // 的 @container 60px 那条）：降档后「9,999」38.2px、「12.3 万」48.8px 都装得下。
  // 9 列（440px、单卡 80、正文 58）是这两条组合下最省的下限：
  //   871 主窗 → 正文 58.0，命中降档 15px，两种最坏值都装下；
  //   960 窗   → 正文 71.3，不降档，18px 下「12.3 万」61.3px 仍装得下。
  // 代价是只能缩到 9 列（默认 12 列，还有 3 列过程感）；不抬这一档，
  // 用户一缩就得到「活跃 + 半个数字」，正是「模块缩小放大很别扭」最典型的一处。
  { id: 'kpi', title: '核心指标', desc: '站点 / 账号 / 模型 / 出口 / 签到', lg: { x: 0, y: 10, w: 12, h: 10 }, minW: 9, minH: 10, deps: ['checkin'] },
  // 7/5 分配：1000px 视口下栅格只有 719px，4/12 仅 232px，健康度标题会被截成「健康度与…」；
  // 5/12 给到约 292px，标题与三行状态都能完整显示。
  //
  // §4.92 minW 4 → 3：屏幕上"有些模块缩小放大很别扭"的最后一块拼图就在这里。
  // 默认布局里 checkinCal / modelRank / failRank 三块正好是 w === minW === 4，
  // 于是拖左右手柄时 RGL 一按下就把宽度夹到下限、连 .react-grid-placeholder 都不出现，
  // 表现成"手柄拖了完全没反应"；而 12 栅格的常用运维拖起来是有 1059→970→881 三段过程感的。
  // 区别只在"还有没有可缩余量"，所以把有余量的块统一放开到 3 栅格。
  //
  // 3 栅格到底能不能装？1340 宽是 171px、960 宽是 160px（colW 45.58），
  // 逐块强制该宽度后量 .rg-mbody：只有下列块在 160px 下纵向溢出，
  // 所以它们**必须**留 4 —— 不是保守，是内容真的装不下：
  //   health  +67px（3 列要 21 行，而 minH 是全局下限，抬到 21 会让 4 列时底部空 70px）
  //   connect +53px（同样问题，抬到 17 行）
  //   checkinCal +69px（抬到 16 行）
  //   cost    +4px（临界，抬到 16 行；差得不多但一旦折行就会跳）
  // hot 是横向差 38px（detail 视图那一行自然宽 178px），本轮不动、留作后续。
  // hero / kpi / ops 是整行 12 栅格的块，3 栅格没有意义，保持 6。
  { id: 'traffic', title: '流量趋势', desc: '成功/失败吞吐曲线', lg: { x: 0, y: 20, w: 7, h: 20 }, minW: 3, minH: 13, deps: ['groups'] },
  // §4.116 minH 17 → 18：把这块压到 minW/minH（345×313）时，.rg-mbody 的
  // scrollHeight 是 263px 而 clientHeight 只有 256px —— 差 7px，底部那行地区分布
  // 会被裁掉半行，而且右侧多一根内部滚动条。一格 = 9px 行高 + 10px 间距 = 19px，
  // 抬 1 行到 18 后可用高度 275px，够 263px 装下且留 12px 余量。
  { id: 'health', title: '健康度与出口', desc: '成功率环形 + 地区分布', lg: { x: 7, y: 20, w: 5, h: 20 }, minW: 4, minH: 18, deps: [] },
  // §4.174 minW 3 → 4：3 栅格的余量是按 960 窗口（colW 45.6 → 160px）标定的，
  // 但主窗口实际只有 871 宽（栅格 590、colW 38.2），3 栅格只有 139px —— 实测
  // .rg-mbody 在 minH=15 下纵向溢出 30px，四行「快速/普通/慢速/未分级 + 站点数 ·
  // 活号」里的最后一行连同「累计成功 / 失败」脚注一起被切掉。
  // 4 栅格（189px）下 h15 零溢出；再往上 239/289px 也都是 0。
  // 不抬 minH 到 17 的原因：minH 是全局下限，抬到 17 会让默认 6 栅格（289px）
  // 的卡底部凭空多 38px 空白，而 3 栅格本身在 871 窗口下连标签都要折行，
  // 这个宽度对这块内容本来就没有意义（默认 w=6，收窄仍有 6→4 的过程感）。
  { id: 'tiers', title: '站点分级', desc: '按响应等级的站点与活号分布', lg: { x: 0, y: 40, w: 6, h: 22 }, minW: 4, minH: 15, deps: ['groups'] },
  // hot 放 6 条记录，h 要 22 单位（约 406px）才不滚动；与 tiers 同高，下一行都从 y62 起。
  // minH 20：把宽度压到 3 栅格（1340 下 256px、960 下 161px）时 6 行记录自然高约 365px，
  // 20 单位（370px）刚好装下。§4.93 之前这里是 minW=4，理由是 detail 行在 160px 下横向
  // 溢出 38px（行内 gap-3 + px-2.5 + w-14 太肥）；把行内改成 gap-2 / px-1.5 / w-12 后
  // 自然最小宽降到约 159px，3 栅格不再挤破，于是放开 minW=3。
  { id: 'hot', title: '热门调度', desc: '真实路由尝试次数 Top', lg: { x: 6, y: 40, w: 6, h: 22 }, minW: 3, minH: 20, deps: ['groups'] },
  // 从这一行起原本全部锁在 4 栅格（约 232px），注释写的是「3 栅格只有 171px，
  // 签到概览会折行被截、成本估算小卡会溢出」。§4.92 逐块实测后结论更细：
  //   签到概览 3 列（160px）差 69px、成本估算差 4px —— 这两块确实必须留 4；
  //   但模型热度 / 失败诊断在 160px 下 oy:0 ox:0，白锁着只是让它们拖不动。
  // 所以只把 modelRank / failRank 放开到 3。
  // calls / connect 同排等高收尾（connect 3 列差 53px，保持 4）。
  { id: 'calls', title: '最近调用', desc: '实时调用明细（可看失败）', lg: { x: 0, y: 62, w: 7, h: 16 }, minW: 3, minH: 12, deps: [] },
  // §4.116 minH 14 → 15：960px 窄窗把这块压到 minW=4（218px 宽）时 .rg-mbody
  // 需要 161px、实得 159px，差 2px —— 底部那行 cURL 示例的下沿被切掉。
  // 抬 1 行（+19px）后留 17px 余量；minH 一旦小于实际内容高，RGL 会先把卡片
  // 顶到 minH，用户再往下拖就变成「拖了不动」，正是「缩放开着别扭」的来源之一。
  { id: 'connect', title: '客户端接入', desc: 'API Base / cURL 示例', lg: { x: 7, y: 62, w: 5, h: 16 }, minW: 4, minH: 15, deps: [] },
  // 中间一排三块等宽（各 4 栅格 ≈ 232px），内容各自独立滚动。
  // §4.174 minH 12 → 13：871 主窗口（栅格 590、colW 38.2）下 4 栅格只有 189px，
  // 正文 169px 里的 2×2 计数格「今日入账 / 普通余额」按旧的最小列宽 88px 排不下，
  // auto-fit 掉成 1 列 × 2 行、整块自然高涨 55px（minH=12 的卡底部被整个切掉）。
  // 把 .rg-grid-fit-sm 的下限降到 48px 后 189px 仍是 2 列并排（69.2 + 69.2，文本零截断），
  // 但 h12 仍差 2px（实测 oy=2，最后一行边框贴到内边距上），h13 起归零。
  // 只抬 1 行（19px），默认 h=18 不受任何影响。
  { id: 'checkinCal', title: '签到概览', desc: '今日入账 / 异常站点', lg: { x: 0, y: 78, w: 4, h: 18 }, minW: 4, minH: 13, deps: ['checkin'] },
  { id: 'modelRank', title: '模型热度', desc: '按调用量排序的模型', lg: { x: 4, y: 78, w: 4, h: 18 }, minW: 3, minH: 13, deps: ['ledger'] },
  { id: 'failRank', title: '失败诊断', desc: '失败原因分布 Top', lg: { x: 8, y: 78, w: 4, h: 18 }, minW: 3, minH: 13, deps: [] },
  // 常用运维铺满整行：它内部是 auto-fit 多列按钮，窄到 5 栅格（293px）时每个按钮会折成三行，
  // 整块要 400px 以上高度才装得下；给满 12 栅格后可 5~6 列并排，两排即收。
  { id: 'ops', title: '常用运维', desc: '签到 / 测速 / 热重载', lg: { x: 0, y: 96, w: 12, h: 12 }, minW: 6, minH: 12, deps: [] },
  // 收尾两块各 6 栅格（≈354px），成本估算的小卡需要这个宽度才排得开。
  // minH 15：压到 minW=4（232px）时小卡会折成三行，自然高 284px，15 单位（275px）最接近。
  { id: 'freeQuota', title: '免费模型', desc: '免费模型数量与站点覆盖', lg: { x: 0, y: 108, w: 6, h: 16 }, minW: 4, minH: 15, deps: ['models'] },
  // §4.116 minH 15 → 16：压到 minW/minH（345×275）时 .rg-mbody 需要 222px、
  // 实得 218px，差 4px —— 底部预算进度条的下沿被切掉。抬 1 行到 16（可用 237px）
  // 后留 15px 余量，且与同行 freeQuota 的 h 16 对齐，视觉上两块等高。
  { id: 'cost', title: '成本估算', desc: '月度花费与预算占用', lg: { x: 6, y: 108, w: 6, h: 16 }, minW: 4, minH: 16, deps: ['ledger'] },
];

export const MODULE_MAP = new Map(MODULES.map((m) => [m.id, m]));

export type ModuleDep = ModuleDef['deps'][number];

/**
 * 按当前面板上实际摆放的积木，汇总出需要额外拉取的数据源。
 *
 * 以前 Overview 无视面板内容，每 30s 固定拉 `/api/groups?limit=300`（约 300 条站点）
 * 加 `/api/checkin/status`。用户把 tiers/hot/traffic/kpi/checkinCal 全部删掉之后，
 * 这两个请求仍然照发不误 —— 空闲桌面端白烧流量和 CPU。这里把 `deps` 声明真正用起来：
 * 只保留 `groups` / `checkin` 两类（models/ledger 由模块内部带缓存自取）。
 */
export function neededDeps(instances: ModuleInstance[]): { groups: boolean; checkin: boolean } {
  let groups = false;
  let checkin = false;
  for (const inst of instances) {
    const def = MODULE_MAP.get(inst.id);
    if (!def) continue;
    for (const d of def.deps) {
      if (d === 'groups') groups = true;
      else if (d === 'checkin') checkin = true;
    }
    if (groups && checkin) break;
  }
  return { groups, checkin };
}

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
/**
 * 行高单位：9px，纵向间距 10px → 每个"行步"只有 19px。
 *
 * 之前是 `rowHeight 26 + margin 12 = 38px` 一步。RGL 的像素高度一律
 * `Math.round(rowHeight * h + (h - 1) * margin)`，所以拖动缩放时高度只能按 38px 台阶跳，
 * 视觉上就是「像搭积木」。把单位拆细到 19px 后，上下拖动一格只有原来一半，
 * 配合 `h`/`minH`/`y` 全部 ×2 的迁移（见 migrateV4），旧存档的**像素高度和位置完全不变**。
 *
 * 为什么不干脆用 1px 行高：`h` 会变成上千，React key 重建和布局缓存都会变慢，
 * 而且拖拽时 y 的计算误差被放大。19px 已经细到看不出台阶。
 */
export const ROW_HEIGHT = 9;
export const GRID_MARGIN: [number, number] = [12, 10];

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

// v5：行高单位从 26px/12px 间距（38px 一步）改成 9px/10px 间距（19px 一步）。
// 旧 v4 存档的 h/minH/y 全部 ×2 即可保持像素高度不变，见 migrateV4。
const LS_KEY = 'rg.dashboard.v5';
const LS_KEY_V4 = 'rg.dashboard.v4';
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

/**
 * 找出「能塞下 w×h、且不与**横向相交**的现有块重叠」的最近 y。
 *
 * 从 `fromY` 起向下找，撞上谁就跳到谁的底边继续找 —— 跳到底边而不是 +1，
 * 是为了让 n 块的情况也只走 n 步。横向不相交的块完全无视：
 * 别的列可以留着不动，这正是「复制一块不会把整页推下去」的关键。
 */
function freeSlotY(
  list: LayoutItem[],
  x: number,
  w: number,
  h: number,
  fromY: number,
  skip: string
): number {
  let y = fromY;
  for (let guard = 0; guard < 4096; guard += 1) {
    let floor = -1;
    for (const it of list) {
      if (it.i === skip) continue;
      // 横向没有交叠 → 与本次落位无关
      if (!(it.x < x + w && x < it.x + it.w)) continue;
      // 纵向没有交叠 → 也不挡路
      if (!(it.y < y + h && y < it.y + it.h)) continue;
      // 取「把 y 推到最下面」的那个块，一步跨过整片重叠区
      if (it.y + it.h > floor) floor = it.y + it.h;
    }
    if (floor < 0) return y;
    y = floor;
  }
  return y;
}

/**
 * 复制一块积木（形态在调用方按 view-mode 一起复制）。
 *
 * 副本落在源块**正下方**同列的第一个空位，而不是原坐标。
 * 早先直接 `{ ...cur, i: nextKey }` —— 副本与源块完全重叠，RGL 只好把
 * 覆盖到的整列往下挤，实测点一次「复制这一块」，下面 12 块全部下移 10 行
 * （190px），画面像是整页塌了一下；反复复制 hero 更是堆出一串同样的卡片。
 */
export function duplicateInstance(state: DashboardState, key: string): DashboardState {
  const src = state.instances.find((i) => i.key === key);
  if (!src) return state;
  const def = MODULE_MAP.get(src.id);
  if (!def) return state;
  const nextKey = uniqueKey(src.id, state.instances);
  const layouts: Layouts = {};
  for (const [bp, list] of Object.entries(state.layouts)) {
    const cur = list.find((it) => it.i === key);
    if (!cur) {
      layouts[bp] = [...list, instanceItem(nextKey, def, 10_000)];
      continue;
    }
    const y = freeSlotY(list, cur.x, cur.w, cur.h, cur.y + cur.h, key);
    layouts[bp] = [...list, { ...cur, i: nextKey, y }];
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
  /**
   * 存档里的 `minW` / `minH` 一律以代码为准，不保留存档值。
   *
   * 这两个值是「内容在最小尺寸下装得下」的**代码侧结论**（见 MODULES 上方的推算注释），
   * 不是用户偏好 —— 用户能改的是 x/y/w/h。早先这里 `{...it}` 原样保留，导致
   * MODULES 里改了 minH 对老存档**完全不生效**：RGL 的 `layoutItem` 优先级高于
   * 组件 props 里传的 minH，所以「kpi 的 minH 从 12 改成 10」只对新用户有效，
   * 老用户一拖还是 180px 被硬顶到 218px。这也是「调了没反应」类反馈的典型来源。
   */
  const idByKey = new Map(instances.map((i) => [i.key, i.id] as const));
  const layouts: Layouts = {};
  for (const [bp, list] of Object.entries(raw.layouts || {})) {
    if (!Array.isArray(list)) continue;
    layouts[bp] = (list as LayoutItem[])
      .filter((it) => keys.has(it.i))
      .map((it) => {
        const def = MODULE_MAP.get(idByKey.get(it.i) as ModuleId);
        const next: LayoutItem = { ...it };
        if (def) {
          next.minW = def.minW;
          next.minH = def.minH;
        }
        return next;
      });
  }
  /**
   * 四个断点共用同一份布局。
   *
   * `COLS` 全是 12，四份独立布局没有任何意义，反而是「有的模块缩小放大，看着很别扭」
   * 的第二个来源：用户在当前窗口把某块调好，一旦窗口宽度跨过 1200/980/700 任一条线，
   * RGL 就改用另一份从未被调过的布局 —— 尺寸、位置、留白全都跳回去。
   * 这里在加载时把「元素最全」的那份（优先 lg）作为唯一真源铺到所有断点，
   * 老存档里四份不一致的情况也会在这一步被纠正。
   */
  const bps = Object.keys(BREAKPOINTS);
  let fullest: LayoutItem[] | null = null;
  for (const bp of ['lg', ...bps.filter((b) => b !== 'lg')]) {
    const list = layouts[bp];
    if (!Array.isArray(list) || !list.length) continue;
    if (!fullest || list.length > fullest.length) fullest = list;
  }
  if (fullest) {
    for (const bp of bps) layouts[bp] = fullest.map((it) => ({ ...it }));
  }

  for (const bp of bps) {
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
  // v3 的 layouts 同样是 26px 行高时代的坐标，统一换算到 v5 单位
  const layouts = o.layouts && typeof o.layouts === 'object' ? scaleLayouts(o.layouts as Layouts) : undefined;
  return sanitize({ instances, layouts } as Partial<DashboardState>);
}

/**
 * v4（26px 行高）→ v5（9px 行高 + 10px 间距）的布局换算。
 *
 * 换算依据：旧像素高 = 26h + 12(h-1) = 38h - 12；新像素高 = 9H + 10(H-1) = 19H - 10。
 * 取 `H = 2h` → 38h - 10 ≈ 旧值（差 2px，视觉无感），同时 `y` 也 ×2 保持相对位置。
 */
function scaleLayouts(layouts: Layouts): Layouts {
  const scaled: Layouts = {};
  for (const [bp, list] of Object.entries(layouts)) {
    if (!Array.isArray(list)) continue;
    scaled[bp] = (list as LayoutItem[]).map((it) => {
      const next: LayoutItem = {
        ...it,
        y: Math.round((Number(it.y) || 0) * 2),
        h: Math.max(2, Math.round((Number(it.h) || 0) * 2)),
      };
      if (Number.isFinite(it.minH)) next.minH = Math.max(2, Math.round(Number(it.minH) * 2));
      return next;
    });
  }
  return scaled;
}

/** v4 存档 → v5 状态。 */
function migrateV4(raw: unknown): DashboardState | null {
  if (!raw || typeof raw !== 'object') return null;
  const o = raw as Partial<DashboardState>;
  if (!Array.isArray(o.instances) || !o.layouts) return null;
  return sanitize({ ...o, layouts: scaleLayouts(o.layouts as Layouts) } as Partial<DashboardState>);
}

export function loadDashboard(): DashboardState {
  try {
    const v5 = localStorage.getItem(LS_KEY);
    if (v5) {
      try {
        const parsed = JSON.parse(v5) as Partial<DashboardState>;
        const state = sanitize(parsed);
        /* sanitize 会把存档里的 minW/minH 重写成代码侧的最新值（见其注释），
           但**不回写的话下一次启动还是旧值**，只是又被重写一遍——内存里对，
           磁盘上永远是脏的，用别的工具读存档会看到过期的 minW/minH。
           这里只在确实有差异时写回一次，避免每次启动都白写一遍 localStorage。 */
        try {
          if (JSON.stringify(state) !== JSON.stringify(parsed)) saveDashboard(state);
        } catch {
          /* 写回失败不影响本次加载 */
        }
        return state;
      } catch {
        return defaultState();
      }
    }
    // v4：26px 行高时代的存档，×2 换算到 9px 行高后像素高度不变
    const v4 = localStorage.getItem(LS_KEY_V4);
    if (v4) {
      try {
        const migrated = migrateV4(JSON.parse(v4) as unknown);
        if (migrated) {
          saveDashboard(migrated);
          return migrated;
        }
      } catch {
        /* 迁移失败就走默认 */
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

/**
 * §4.103：预设过滤后的空洞回填（first-fit 紧凑排布）。
 *
 * 为什么 RGL 自己的垂直压实不够：它只让每个块**向上滑到第一个障碍**为止，
 * 而「控制总览」这类整行 12 栅格的块会把整张栅格横切成几段。被预设剔除的
 * 模块原来占着半行，剩下的块滑不回去——实测运维视图里「流量趋势」独占一整行
 * 却只有 7 栅格宽，右侧 5 栅格（约 446px）全是空白，而「健康度」被挡在
 * 「控制总览」下面，只能和「站点分级」挤一行。
 *
 * 这里改成按「模板的规范顺序」做 shelf packing：块的先后不取当前坐标，
 * 而是取默认布局里这个模板的位置（hero → kpi → traffic → health …），再逐块
 * 找**最靠上、且最靠左**的空位放下，保持各自的 w/h 不变。
 *
 * 为什么不能按「当前 (y, x)」排序：第一版就是这么写的，结果出现坐标漂移 ——
 * 运维视图先把 hero 压到 y=874，下一次切「全部模块」时再按当前坐标排序，
 * hero 的排名已经变成倒数，于是它永远留在下方，来回切几次位置都不复原。
 * 改用默认布局当顺序基准后，每一档预设的排布是**确定**的：同一个预设无论
 * 从哪个状态切进来，坐标都一样。
 * 只在「显示集合真的变了」的时候调用（见 applyPreset），单纯重复点同一个
 * 预设不会动布局。
 */
function packLayout(
  list: LayoutItem[],
  cols: number,
  rankOf: (key: string) => number
): LayoutItem[] {
  const order = [...list].sort(
    (a, b) =>
      rankOf(a.i) - rankOf(b.i) || a.y - b.y || a.x - b.x || a.i.localeCompare(b.i)
  );
  const rows: boolean[][] = [];
  const isFree = (x: number, y: number, w: number, h: number) => {
    for (let r = y; r < y + h; r += 1) {
      const row = rows[r];
      if (!row) continue;
      for (let c = x; c < x + w; c += 1) if (row[c]) return false;
    }
    return true;
  };
  const occupy = (x: number, y: number, w: number, h: number) => {
    for (let r = y; r < y + h; r += 1) {
      const row = rows[r] || (rows[r] = new Array<boolean>(cols).fill(false));
      for (let c = x; c < x + w; c += 1) row[c] = true;
    }
  };
  return order.map((it) => {
    const w = Math.max(1, Math.min(it.w, cols));
    const h = Math.max(1, it.h);
    let bx = 0;
    let by = 0;
    let found = false;
    for (let y = 0; !found && y < 4096; y += 1) {
      for (let x = 0; x + w <= cols; x += 1) {
        if (isFree(x, y, w, h)) {
          bx = x;
          by = y;
          found = true;
          break;
        }
      }
    }
    occupy(bx, by, w, h);
    return { ...it, x: bx, y: by, w, h };
  });
}

/**
 * 切换预设：**只改「显示哪些模块」，不重排用户已经摆好的位置与尺寸**。
 *
 * 早先是 `base = defaultState()` 然后按预设过滤 —— 等于把用户拖过的每一块
 * 都踢回默认坐标。用户常常只是想「临时只看运维相关的几块」，
 * 一点预设之前辛苦摆好的布局全没了，得重摆一遍。
 * 现在保留现有实例（key / 自定义标题 / 动效），保留它们在每个断点的
 * x/y/w/h；预设新增的模块从默认布局里取坐标，并接在所有内容下方。
 *
 * §4.103：但「保留坐标」在剔除模块后会留下补不回去的空洞（见 packLayout 的
 * 注释）。所以当显示集合**确实发生变化**时，对剩下的块做一次 first-fit
 * 重新堆叠：尺寸一个字节都不改，只改位置，顺序取模板的规范顺序。
 */
export function applyPreset(preset: PresetId, current?: DashboardState): DashboardState {
  const p = PRESETS.find((x) => x.id === preset) || PRESETS[3];
  const keep = new Set(p.modules);
  const base = defaultState();
  /* 显式传入「当前面板状态」而不是自己去读 localStorage：
     Overview 里的 dash 是内存真源，只有在 layoutChange 之后才落盘，
     直接读盘可能拿到上一次保存的旧布局（例如刚拖完立刻点预设）。 */
  const cur = current || loadDashboard();

  /* 现存的实例按预设过滤：同 id 可能有多份（用户复制过模块），全部保留。 */
  const instances = cur.instances.filter((i) => keep.has(i.id));
  const have = new Set(instances.map((i) => i.key));

  /* 预设里有、但用户面板上还没有的模块：从默认布局里补进来。
     每个 id 只补一份（复制出来的多份由用户自己决定）。 */
  const presentIds = new Set(instances.map((i) => i.id));
  for (const inst of base.instances) {
    if (!keep.has(inst.id) || presentIds.has(inst.id)) continue;
    instances.push(inst);
    have.add(inst.key);
    presentIds.add(inst.id);
  }

  const layouts: Layouts = {};
  const bps = Object.keys(BREAKPOINTS);
  /* 显示集合是否真的变了：只有变了才重新堆叠，单纯重复点同一个预设不动布局。 */
  const before = new Set(cur.instances.map((i) => i.key));
  const changed = before.size !== instances.length || instances.some((i) => !before.has(i.key));
  /* §4.103：排布顺序的基准取模板在 MODULES 里的位置（hero → kpi → traffic …），
     不取当前坐标 —— 否则上一次预设压到下面的块会一直留在下面（坐标漂移）。
     同一模板的多份副本带上实例后缀自然排在一起（`kpi` < `kpi-2`）。 */
  const rank = new Map(MODULES.map((m, idx) => [m.id, idx]));
  const rankOf = (key: string) => rank.get(idOfKey(key)) ?? 999;
  for (const bp of bps) {
    const kept = (cur.layouts[bp] || []).filter((it) => have.has(it.i)).map((it) => ({ ...it }));
    const keptKeys = new Set(kept.map((it) => it.i));
    /* 新补进来的模块接在现有内容最底部，避免插到中间把别人挤走。 */
    let bottomY = 0;
    for (const it of kept) bottomY = Math.max(bottomY, it.y + it.h);
    for (const inst of instances) {
      if (keptKeys.has(inst.key)) continue;
      const src = (base.layouts[bp] || []).find((it) => it.i === inst.key);
      const def = MODULE_MAP.get(inst.id)!;
      const item = src ? { ...src } : instanceItem(inst.key, def, bottomY);
      item.i = inst.key;
      item.y = bottomY;
      bottomY += item.h;
      kept.push(item);
    }
    /* §4.103：过滤后回填空洞。尺寸不动，顺序取模板的规范顺序，只重算 x/y。 */
    const cols = (COLS as Record<string, number>)[bp] ?? 12;
    layouts[bp] = changed ? packLayout(kept, cols, rankOf) : kept;
  }

  const s: DashboardState = { instances, layouts };
  if (cur.locked) s.locked = true;
  if (cur.tilt) s.tilt = true;
  saveDashboard(s);
  return s;
}
