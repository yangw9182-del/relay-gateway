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

function prefersReduced(): boolean {
  return typeof window !== 'undefined' && !!window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
}

const DURATION = 260;

export function useCountUp(value: number, duration = DURATION): number {
  const [shown, setShown] = useState(value);
  const from = useRef(value);
  const target = useRef(value);
  const raf = useRef(0);
  const mounted = useRef(false);

  useEffect(() => {
    if (!mounted.current) {
      mounted.current = true;
      from.current = value;
      target.current = value;
      setShown(value);
      return;
    }
    if (prefersReduced() || !Number.isFinite(value)) {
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
  }, [value, duration]);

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
