import { useEffect, useRef, useState } from 'react';

/**
 * 数字滚动。
 *
 * 数字类指标在刷新时直接跳变会"闪"，看不清是涨还是跌；这里让它在
 * 260ms 内从旧值滑到新值，**方向由新旧值大小自动决定**（新值更大就往上走、
 * 更小就往下减），所以同一份数据无论是升是降，动效方向都是对的。
 *
 * 约束：
 * - 只在 `value` 变化时动画，首次挂载不滚（避免整屏数字一起从 0 起飞）；
 * - 用 rAF 逐帧插值而不是 CSS —— 数字本身要参与格式化（万 / 亿 / 百分比）；
 * - `prefers-reduced-motion` 下直接给最终值。
 */

/**
 * 是否应当**不动画**。
 *
 * 三个来源任一成立即静止：
 * - 应用内「减少动效」（`html[data-reduce-motion='1']`，App 启动与设置页都会写）；
 * - 应用内「界面动效」总开关关闭（`html[data-fx='off']`）；
 * - 系统 `prefers-reduced-motion`（无属性时的兜底）。
 *
 * 之前这里只读系统偏好，导致「设置里关了动效、数字却还在滚」——用户说的
 * 「动效根本没体现」其实一半是这个反向问题：该停的没停。
 */
export function motionOff(): boolean {
  if (typeof document === 'undefined') return false;
  const el = document.documentElement;
  if (el.dataset.reduceMotion === '1') return true;
  if (el.dataset.fx === 'off') return true;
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

export function useCountUp(value: number, duration = DURATION): number {
  const [shown, setShown] = useState(value);
  const from = useRef(value);
  const target = useRef(value);
  const raf = useRef(0);
  const mounted = useRef(false);
  const off = useMotionOff();

  useEffect(() => {
    if (!mounted.current) {
      mounted.current = true;
      from.current = value;
      target.current = value;
      setShown(value);
      return;
    }
    if (off || !Number.isFinite(value)) {
      if (raf.current) {
        cancelAnimationFrame(raf.current);
        raf.current = 0;
      }
      setShown(value);
      target.current = value;
      from.current = value;
      return;
    }
    from.current = target.current;
    target.current = value;
    const start = performance.now();
    const step = (now: number) => {
      const t = Math.min(1, (now - start) / duration);
      // easeOutQuad：先快后慢，收尾更"稳"
      const e = 1 - (1 - t) * (1 - t);
      setShown(from.current + (target.current - from.current) * e);
      if (t < 1) {
        raf.current = requestAnimationFrame(step);
      } else {
        raf.current = 0;
        setShown(target.current);
      }
    };
    if (raf.current) cancelAnimationFrame(raf.current);
    raf.current = requestAnimationFrame(step);
    return () => {
      if (raf.current) cancelAnimationFrame(raf.current);
      raf.current = 0;
    };
  }, [value, duration, off]);

  useEffect(() => () => {
    if (raf.current) cancelAnimationFrame(raf.current);
  }, []);

  return shown;
}

/**
 * 动画数字。`fmt` 决定最终显示（万/亿/整数/百分比），`scale` 会在动画值上先乘。
 * 例如百分比：`<Num value={rate} fmt={(v) => v.toFixed(1)} suffix="%" />`
 */
export function Num({
  value,
  fmt,
  prefix = '',
  suffix = '',
  className,
}: {
  value: number | null | undefined;
  fmt?: (n: number) => string;
  prefix?: string;
  suffix?: string;
  className?: string;
}) {
  const v = typeof value === 'number' && Number.isFinite(value) ? value : 0;
  const shown = useCountUp(v);
  const text = fmt ? fmt(shown) : String(Math.round(shown));
  return (
    <span className={`tabular-nums ${className || ''}`}>
      {prefix}
      {text}
      {suffix}
    </span>
  );
}
