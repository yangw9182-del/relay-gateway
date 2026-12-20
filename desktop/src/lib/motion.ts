/**
 * UI 动效注册表（16 种）· 全局偏好与功耗策略。
 *
 * 设计目标（用户原话）：
 * - 「不拖沓」：微交互 100~200ms，弹窗/抽屉 200~300ms；
 * - 「高性能属性」：位移/缩放/透明度一律走 transform + opacity，不改 width/left/top；
 * - 「尊重系统设置」：`prefers-reduced-motion` 或应用内的「减少动效」开关会关掉非必要动画；
 * - 「注意功耗」：所有循环类动效（边缘流光 / 流光彩带 / 跑马灯 / 光晕）在窗口失焦隐藏时暂停，
 *   省电模式下直接不跑；用户还能按模块逐个挑选，默认只开最省的那几个。
 *
 * 存储：`rg.motion.v1` 全局默认偏好；每块积木的选择存在 `rg.dashboard.v4` 的实例上（`fx`）。
 */
export type FxId =
  | 'spotlight'
  | 'scrollReveal'
  | 'borderBeam'
  | 'magnetic'
  | 'scrolltelling'
  | 'tilt'
  | 'textScramble'
  | 'shimmer'
  | 'parallax'
  | 'countUp'
  | 'hoverLift'
  | 'typewriter'
  | 'stagger'
  | 'marquee'
  | 'spring'
  | 'easing';

export type FxScope = 'card' | 'text' | 'element' | 'page';

export interface FxDef {
  id: FxId;
  name: string;
  desc: string;
  /** 作用对象：卡片 / 文字 / 单个元素 / 页面背景 */
  scope: FxScope;
  /**
   * 功耗级别 1~3：
   * 1 = 只在交互瞬间跑一次（transform/opacity，几乎无成本）
   * 2 = 悬停或进入视口时短暂运行
   * 3 = 常驻循环动画（会持续占用合成线程，省电模式下自动关闭）
   */
  cost: 1 | 2 | 3;
}

export const FX_DEFS: FxDef[] = [
  { id: 'spotlight', name: 'Spotlight 鼠标聚光灯', desc: '光晕跟随鼠标照亮卡片局部', scope: 'card', cost: 2 },
  { id: 'scrollReveal', name: 'Scroll Reveal 滚动显示', desc: '进入视口时淡入上浮', scope: 'card', cost: 1 },
  { id: 'borderBeam', name: 'Border Beam 边缘流光', desc: '光线沿卡片边框循环流动', scope: 'card', cost: 3 },
  { id: 'magnetic', name: 'Magnetic 磁吸按钮', desc: '鼠标靠近时按钮轻微偏移', scope: 'element', cost: 2 },
  { id: 'scrolltelling', name: 'Scrolltelling 滚动叙事', desc: '模块内标题滚动吸附', scope: 'card', cost: 1 },
  { id: 'tilt', name: '3D Tilt 3D 倾斜', desc: '鼠标位置驱动卡片轻微旋转', scope: 'card', cost: 2 },
  { id: 'textScramble', name: 'Text Scramble 文字解码', desc: '标题先跳随机字符再还原', scope: 'text', cost: 2 },
  { id: 'shimmer', name: 'Shimmer 流光扫过', desc: '高光每隔几秒扫过表面', scope: 'card', cost: 3 },
  { id: 'parallax', name: 'Parallax 视差滚动', desc: '背景层随滚动缓移', scope: 'page', cost: 2 },
  { id: 'countUp', name: 'Count Up 数字递增', desc: '数值从旧值滑到新值（升降自适应）', scope: 'text', cost: 1 },
  { id: 'hoverLift', name: 'Hover Lift 悬停上浮', desc: '悬停时卡片上浮、阴影加深', scope: 'card', cost: 1 },
  { id: 'typewriter', name: 'Typewriter 打字机', desc: '标题逐字出现', scope: 'text', cost: 2 },
  { id: 'stagger', name: 'Stagger 错峰动画', desc: '一组元素依次进入', scope: 'card', cost: 1 },
  { id: 'marquee', name: 'Marquee 跑马灯', desc: '内容水平无缝滚动，悬停暂停', scope: 'element', cost: 3 },
  { id: 'spring', name: 'Spring 弹性动画', desc: '到位后轻微回弹', scope: 'card', cost: 1 },
  { id: 'easing', name: 'Easing 缓动', desc: '统一 ease-out 曲线，动作更自然', scope: 'page', cost: 1 },
];

export const FX_MAP = new Map<FxId, FxDef>(FX_DEFS.map((f) => [f.id, f]));

/** 默认只开「零成本」的几项；循环类动画交给用户自己按模块点亮。
 *  `scrollReveal` 是 cost 1（只在进入视口时跑一次 transition，不常驻），
 *  加进来是为了让**首屏之下**的积木滚到眼前时有一点真实的运动 —— 早先默认
 *  三项（hoverLift / easing / countUp）全要等用户去 hover 或等数据变化才动，
 *  首屏看上去完全是静态的，这也是「动效根本没体现出来」的一部分（§4.139）。 */
export const DEFAULT_FX: FxId[] = ['hoverLift', 'easing', 'countUp', 'scrollReveal'];

export interface MotionConfig {
  /** 动效总开关（关掉后只剩必要的 150ms 过渡） */
  enabled: boolean;
  /** 省电模式：停掉所有 3 级循环动画，并跳过指针驱动的光效 */
  powerSaver: boolean;
  /** 玻璃拟态（backdrop-blur 很吃 GPU，默认关） */
  glass: boolean;
  /** 新积木的默认动效集合 */
  defaults: FxId[];
}

const LS_KEY = 'rg.motion.v1';
/** §4.139 一次性迁移标记：给存量 defaults 补 scrollReveal，补过就不再补 */
const MIG_KEY = 'rg.motion.mig.scrollReveal';

function readMigrated(): boolean {
  try {
    return localStorage.getItem(MIG_KEY) === '1';
  } catch {
    return true;
  }
}

function writeMigrated(): void {
  try {
    localStorage.setItem(MIG_KEY, '1');
  } catch {
    /* 隐私模式：下次启动会再补一次，无副作用 */
  }
}

export function normalizeFx(list?: unknown): FxId[] {
  if (!Array.isArray(list)) return [];
  const out: FxId[] = [];
  for (const v of list) {
    if (typeof v === 'string' && FX_MAP.has(v as FxId) && !out.includes(v as FxId)) out.push(v as FxId);
  }
  return out;
}

function readLocal(): Partial<MotionConfig> | null {
  try {
    const raw = localStorage.getItem(LS_KEY);
    return raw ? (JSON.parse(raw) as Partial<MotionConfig>) : null;
  } catch {
    return null;
  }
}

/** 系统「减少动态效果」偏好（Windows 设置里关掉动画时 Chromium 会置 true） */
export function systemReduceMotion(): boolean {
  try {
    return typeof window !== 'undefined' && !!window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
  } catch {
    return false;
  }
}

/** 低配设备自动进入省电模式：核数少或内存小，循环动画收益远低于卡顿代价 */
export function lowPowerDevice(): boolean {
  try {
    const cores = navigator.hardwareConcurrency || 8;
    const mem = (navigator as unknown as { deviceMemory?: number }).deviceMemory || 8;
    return cores <= 4 || mem <= 4;
  } catch {
    return false;
  }
}

export function loadMotion(): MotionConfig {
  const saved = readLocal() || {};
  let defaults = normalizeFx(saved.defaults);
  /* 存量用户早就把 defaults 写进 localStorage 了（通常是 hoverLift / easing /
     countUp），改 DEFAULT_FX 对他们是无效的 —— 新默认只影响首次启动的人。
     scrollReveal 之前在这套布局里根本跑不起来（§4.139），所以没人会手动选它；
     这里做一次一次性迁移，把 scrollReveal 补给存量用户，让他们下次启动就能
     看到滚动入场。只补一次（MIG_KEY 落盘），用户之后自己取消不会被强行加回来。 */
  if (defaults.length && !defaults.includes('scrollReveal') && !readMigrated()) {
    defaults = [...defaults, 'scrollReveal'];
    writeMigrated();
    /* 同时写回存档：只写内存的话，这次启动能看到滚动入场，下次启动又没了
       （MIG_KEY 已经落盘，迁移不会重跑）。 */
    try {
      localStorage.setItem(LS_KEY, JSON.stringify({ ...saved, defaults }));
    } catch {
      /* 隐私模式：仅本次会话生效 */
    }
  }
  /* 低配自动省电只在「用户从没表过态」时生效。
     早先是 saved.powerSaver === true || lowPowerDevice()，等于把用户显式关掉的
     省电又悄悄打开：4 核机器上设置页明明显示「标准」，cost 3 的循环动效却全被
     resolveFx 过滤掉了，看起来就是「动效没生效」。现在显式 false 优先。 */
  const powerSaver = saved.powerSaver === true || (saved.powerSaver !== false && lowPowerDevice());
  return {
    enabled: saved.enabled !== false,
    powerSaver,
    glass: saved.glass === true,
    defaults: defaults.length ? defaults : DEFAULT_FX,
  };
}

export function saveMotion(cfg: MotionConfig): void {
  try {
    localStorage.setItem(
      LS_KEY,
      JSON.stringify({
        enabled: cfg.enabled,
        powerSaver: cfg.powerSaver,
        glass: cfg.glass,
        defaults: cfg.defaults,
      })
    );
  } catch {
    /* 隐私模式：仅本次会话生效 */
  }
  applyMotionAttrs(cfg);
  emit();
}

/** 把全局开关写到 <html> 上，CSS 只按属性选择器判断，无需逐组件传参 */
export function applyMotionAttrs(cfg: MotionConfig): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  root.dataset.fx = cfg.enabled ? 'on' : 'off';
  root.dataset.powerSave = cfg.powerSaver ? '1' : '0';
  root.dataset.glass = cfg.glass ? '1' : '0';
}

const EVENT = 'rg:motion';

/**
 * 页面隐藏时给 <html> 打 `data-hidden='1'`，让 CSS 侧把常驻循环动画 pause 掉。
 * 最小化到托盘时 Chromium 仍会调度合成帧，pause 比让它空转省一截电。
 *
 * §4.434：WebView2 在窗口最小化/隐藏到托盘时不一定派发 visibilitychange
 * （启动参数里关掉了 CalculateNativeWinOcclusion），实测最小化后 document.hidden
 * 仍为 false、data-hidden 永远是 '0'，动画照跑把 GPU 顶到满核。
 * 因此这里额外结合三条信号，任一为「不可见」即置 data-hidden='1'：
 *   1. document.hidden（普通浏览器标签页切换/最小化）；
 *   2. 窗口失焦/重新获焦（window blur/focus）—— 切到别的应用时也停，省电；
 *   3. Tauri 桌面端 Rust 侧在窗口 hide/minimize/restore/focus 时 emit 的
 *      `rg-window-active`（payload: boolean）—— 唯一能在最小化到托盘时可靠触发的信号。
 * 另外，WebView2 在某些情况下 document.hasFocus() 为 false 且 blur 事件已错过，
 * 初始化时以 document.hasFocus() 作为失焦兜底（仅在页面可见时可信）。
 */
export function watchPageVisibility(): () => void {
  if (typeof document === 'undefined') return () => {};
  let nativeActive = true;
  // 初始焦点以 document.hasFocus() 为准（窗口在后台打开时先不跑动画/模糊）
  let focused = typeof document.hasFocus === 'function' ? document.hasFocus() : true;
  let disposed = false;
  const sync = () => {
    if (disposed) return;
    const hidden = document.hidden || !focused || !nativeActive;
    document.documentElement.dataset.hidden = hidden ? '1' : '0';
  };
  const onFocus = () => {
    focused = true;
    sync();
  };
  const onBlur = () => {
    focused = false;
    sync();
  };
  const onVis = () => sync();
  sync();
  document.addEventListener('visibilitychange', onVis);
  window.addEventListener('focus', onFocus);
  window.addEventListener('blur', onBlur);
  // 桌面端（Tauri）：监听 Rust 侧窗口可见性事件；动态导入避免浏览器预览报错。
  let unlisten: (() => void) | null = null;
  if (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window) {
    import('@tauri-apps/api/core')
      .then(({ invoke }) =>
        invoke<boolean>('get_window_active').then((active) => {
          nativeActive = active !== false;
          sync();
        })
      )
      .catch(() => {
        /* 旧版桌面端没有该命令时退回默认 true */
      });
    import('@tauri-apps/api/event')
      .then(({ listen }) =>
        listen<boolean>('rg-window-active', (e) => {
          nativeActive = e.payload !== false;
          sync();
        })
      )
      .then((off) => {
        if (disposed) off();
        else unlisten = off;
      })
      .catch(() => {
        /* 非 Tauri 或事件不可用时忽略 */
      });
  }
  return () => {
    disposed = true;
    document.removeEventListener('visibilitychange', onVis);
    window.removeEventListener('focus', onFocus);
    window.removeEventListener('blur', onBlur);
    if (unlisten) unlisten();
  };
}

let cache: MotionConfig | null = null;

export function getMotion(): MotionConfig {
  if (!cache) cache = loadMotion();
  return cache;
}

function emit() {
  cache = null;
  try {
    window.dispatchEvent(new Event(EVENT));
  } catch {
    /* ignore */
  }
}

/** 订阅全局动效配置变化（设置页改完，首页立即生效） */
export function subscribeMotion(fn: () => void): () => void {
  window.addEventListener(EVENT, fn);
  window.addEventListener('storage', fn);
  return () => {
    window.removeEventListener(EVENT, fn);
    window.removeEventListener('storage', fn);
  };
}

/** 这块积木最终生效的动效集合：实例自己的选择优先，没选过就用全局默认 */
export function resolveFx(instanceFx: FxId[] | undefined, cfg: MotionConfig): FxId[] {
  if (!cfg.enabled) return [];
  const base = instanceFx ?? cfg.defaults;
  return cfg.powerSaver ? base.filter((id) => FX_MAP.get(id)!.cost < 3) : base;
}

/** 生成卡片根节点的 class（纯 CSS 能做的效果都在这，省一层 DOM） */
export function fxClasses(fx: FxId[]): string {
  const cls: string[] = ['fx-layer'];
  for (const id of fx) {
    if (id === 'tilt' || id === 'countUp' || id === 'magnetic' || id === 'marquee' || id === 'parallax') continue;
    cls.push(`fx-${id}`);
  }
  // magnetic 需要类名才能让 CSS 认出来（虽然位移由 FxCard 写在 transform 上，
  // 但这是「这块卡片启用了磁吸」的语义标记，也方便调试与后续 CSS 扩展）。
  if (fx.includes('magnetic')) cls.push('fx-magnetic');
  // marquee 同理：位移量由 FxText 实测写入 --fx-shift。
  if (fx.includes('marquee')) cls.push('fx-marquee');
  /* §4.173：parallax 也必须落到卡片根上。
     上面那个循环把 parallax skip 掉了（原本的想法是「视差只用 CSS 变量，
     不需要类名」），但 `index.css` 里真正的两条规则是
       `.fx-parallax .fx-bg { opacity: 1 }`
       `.fx-parallax .fx-bg { transform: translate3d(0, calc(var(--fx-py) * -1px), 0) ... }`
     —— 没有这个类，视差底纹永远是 `.fx-bg` 的基础态（`opacity: 0.55`、
     `transform: none`）。FxCard 照样挂 `--fx-py`、照样监听滚动，算了一整圈
     却一个像素都没动。实测（v0.2.69，16 项动效全开）：`.fx-parallax` 命中数 0，
     手动 `classList.add('fx-parallax')` 之后 `--fx-py` 立刻从 1.3 用到
     `matrix(1.06,0,0,1.06,0,-32.8)`，`opacity` 也从 0.55 走到 1。
     修法与 marquee / magnetic 一致：在这里补一个显式 push。 */
  if (fx.includes('parallax')) cls.push('fx-parallax');
  return cls.join(' ');
}

