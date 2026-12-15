import { useEffect, useRef, useState } from 'react';

/**
 * 数字滚动。
 *
 * 数字类指标在刷新时直接跳变会"闪"，看不清是涨还是跌；这里让它在
 * 260ms 内从旧值滑到新值，**方向由新旧值大小自动决定**（新值更大就往上走、
 * 更小就往下减），所以同一份数据无论是升是降，动效方向都是对的。
 *
 * 约束：
 * - 首次挂载也滚（从 0 升到终值），时长略长一点；页面的整块数字同时起飞，
 *   看起来是"载入完成"而不是闪一下；
 * - 用 rAF 逐帧插值而不是 CSS —— 数字本身要参与格式化（万 / 亿 / 百分比）；
 * - `prefers-reduced-motion` / 减少动效 / 界面动效总开关关闭时直接给最终值。
 */

/**
 * 是否应当**不动画**。
 *
 * 四个来源任一成立即静止：
 * - 应用内「减少动效」（`html[data-reduce-motion='1']`，App 启动与设置页都会写）；
 * - 应用内「界面动效」总开关关闭（`html[data-fx='off']`）；
 * - 应用内「省电模式」（`html[data-power-save='1']`）；
 * - 系统 `prefers-reduced-motion`（无属性时的兜底）。
 *
 * §4.156：省电模式这条是补上的第四态。它一直在 `index.css` 的 CSS 动画兜底里，
 * 但 JS 驱动的数字滚动没读它——用户在设置里打开「省电模式」，卡通通还在原地滚。
 * 同一类漏网在 `FxText`（打字/乱码）、`Interactions`、`FxCard` 上也曾各缺一态，
 * §4.154 已收口前两者（按「指针类」那一类），本节把剩下两个 JS 动效补齐。
 * 靠 `useMotionOff()` 订阅的 `rg:motion`（`saveMotion` 改完 powerSave 会 emit），
 * 这里加一行就能实时生效，不需要额外事件。
 */
export function motionOff(): boolean {
  if (typeof document === 'undefined') return false;
  const el = document.documentElement;
  if (el.dataset.reduceMotion === '1') return true;
  if (el.dataset.fx === 'off') return true;
  if (el.dataset.powerSave === '1') return true;
  return typeof window !== 'undefined' && !!window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
}

/**
 * 订阅动效开关变化，返回当前是否静止。
 *
 * 数字滚动是 rAF 驱动的，开关切换后若不重新求值，正在滚的数会继续滚到结束
 * —— 必须让它在用户一关开关时立刻落到终值。
 */
export function useMotionOff(): boolean {
  const [off, setOff] = useState(motionOff);
  useEffect(() => {
    if (typeof window === 'undefined') return;
    const sync = () => setOff(motionOff());
    const mq = window.matchMedia?.('(prefers-reduced-motion: reduce)');
    mq?.addEventListener?.('change', sync);
    window.addEventListener('rg:motion', sync);
    window.addEventListener('rg:reduce-motion', sync);
    sync();
    return () => {
      mq?.removeEventListener?.('change', sync);
      window.removeEventListener('rg:motion', sync);
      window.removeEventListener('rg:reduce-motion', sync);
    };
  }, []);
  return off;
}

const DURATION = 260;

/**
 * 首挂载的滚入时长。
 *
 * 之前首挂载是"直接给终值"（注释理由是避免整屏数字一起从 0 起飞）。但页面
 * 每次换页都会整块重挂载（App.tsx 的页面壳带 key），而首页所有指标都走 Num，
 * 于是这条守卫让「数字递增」这个动效**在任何一次切页里都不会出现** —— 用户说
 * 「动效根本没体现」首先指的就是它。
 *
 * 现在改成首挂载也从 0 滚上来，时长比刷新插值长 60ms：多出来的时间刚好让
 * 收尾和卡片的 rgEnter 入场（240ms）错开一点，不会显得卡在动画里。
 */
const ENTER_DURATION = 320;

export function useCountUp(value: number, duration = DURATION): number {
  /**
   * 首帧就要是 0（动效开启时），否则会先闪一帧终值再跳回 0 开始滚。
   * 这里用惰性初始化读一次开关；后续变化由 useEffect 里的 `off` 接管。
   */
  const [shown, setShown] = useState(() => {
    if (motionOff()) return value;
    return Number.isFinite(value) ? 0 : value;
  });
  /**
   * 当前**已经显示出来**的值。
   *
   * 动的起点必须取它，而不是上一次的目标值：`StrictMode` 下挂载会连着跑两遍
   * effect（跑 → 清 → 再跑），第一遍刚把目标值记下就被取消，第二遍若以上一次
   * 目标为起点，起点==终点，数字会直接落到终值 —— 动效看起来完全没发生。
   */
  const shownRef = useRef(shown);
  const raf = useRef(0);
  const mounted = useRef(false);
  const off = useMotionOff();

  useEffect(() => {
    const stop = () => {
      if (raf.current) cancelAnimationFrame(raf.current);
      raf.current = 0;
    };
    const commit = (n: number) => {
      shownRef.current = n;
      setShown(n);
    };
    /** 从 a 滑到 b，easeOutQuad（先快后慢，收尾更"稳"）。 */
    const animate = (a: number, b: number, dur: number) => {
      stop();
      const start = performance.now();
      const step = (now: number) => {
        // 必须夹到 0：rAF 的回调时间戳是**帧开始时刻**，可能早于这里调
        // performance.now() 取出 start 的时间，t 会变成负数 → easeOutQuad
        // 向后外插，数字先跳到负值再回正（实测首帧出现过 -9,099）。
        const t = Math.max(0, Math.min(1, (now - start) / dur));
        const e = 1 - (1 - t) * (1 - t);
        commit(a + (b - a) * e);
        if (t < 1) {
          raf.current = requestAnimationFrame(step);
        } else {
          raf.current = 0;
          commit(b);
        }
      };
      raf.current = requestAnimationFrame(step);
    };

    const to = Number.isFinite(value) ? value : 0;
    if (off) {
      stop();
      commit(to);
      return;
    }
    const first = !mounted.current;
    mounted.current = true;
    const a = first ? 0 : shownRef.current;
    if (Math.abs(to - a) < 1e-9) {
      stop();
      commit(to);
      return;
    }
    animate(a, to, first ? ENTER_DURATION : duration);
    return stop;
  }, [value, duration, off]);

  useEffect(() => () => {
    if (raf.current) cancelAnimationFrame(raf.current);
  }, []);

  return shown;
}

/**
 * 动画数字。`fmt` 决定最终显示（万/亿/整数/百分比）。
 * 例如百分比：`<Num value={rate} fmt={(v) => v.toFixed(1)} suffix="%" />`
 *
 * 值为 null / undefined / NaN 时渲染 `placeholder`（默认「—」，与 fmtInt /
 * fmtCompact 对空值的处理一致）：以前各页直接传 fmtCompact(x)，未加载时显示
 * 「—」；换成 Num 后若把空值当 0 处理，会先把「—」变成「0」再滚上去。
 */
export function Num({
  value,
  fmt,
  prefix = '',
  suffix = '',
  className,
  placeholder = '—',
}: {
  value: number | null | undefined;
  fmt?: (n: number) => string;
  prefix?: string;
  suffix?: string;
  className?: string;
  /** 空值时显示的占位（不做动画）。传 null 表示把空值当 0 处理。 */
  placeholder?: string | null;
}) {
  const known = typeof value === 'number' && Number.isFinite(value);
  if (!known && placeholder != null) {
    return (
      <span className={`tabular-nums ${className || ''}`}>
        {prefix}
        {placeholder}
        {suffix}
      </span>
    );
  }
  /**
   * 动画分支必须拆成子组件：`useCountUp` 是 hook，不能写在条件 return 之后。
   * 之前直接在本体里「先返回占位、再调 hook」，空值 → 有值时 hook 数量从 0
   * 变 1，React 报 `Expected static flag was missing`（dev 控制台首页刷出
   * 十几条），生产构建下同样是无 hook 顺序保证的未定义行为。
   */
  return (
    <NumRoll
      value={known ? (value as number) : 0}
      fmt={fmt}
      prefix={prefix}
      suffix={suffix}
      className={className}
    />
  );
}

function NumRoll({
  value,
  fmt,
  prefix,
  suffix,
  className,
}: {
  value: number;
  fmt?: (n: number) => string;
  prefix: string;
  suffix: string;
  className?: string;
}) {
  const shown = useCountUp(value);
  const text = fmt ? fmt(shown) : String(Math.round(shown));
  return (
    <span className={`tabular-nums ${className || ''}`}>
      {prefix}
      {text}
      {suffix}
    </span>
  );
}
