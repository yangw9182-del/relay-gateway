/**
 * 图表统一主题与性能约束。
 *
 * 功耗/内存要点（来自 OmniRoute ui-kit 的实测经验 + recharts 官方 issue）：
 * - 关闭所有动画：每帧重绘是纯浪费，列表刷新时尤其明显。
 * - `vertical={false}` + 不传 dot：网格线与散点是最大重绘来源。
 * - x 轴标签不测量宽度（`width: 0`）：recharts 会对每个标签做 DOM 测量，
 *   触发全文档样式重算，点数一多就是主线程杀手。
 * - y 轴固定 48px 宽 + `interval={0}`：避免反复测量后抖动重排。
 * - 时序大数据交给 uPlot（见 TimeChart.tsx），recharts 只画占比/分类。
 */

export const AXIS_TICK = {
  fontSize: 11,
  fill: 'rgb(var(--c-muted))',
  width: 0,
} as const;

export const GRID_PROPS = {
  strokeDasharray: '3 3',
  stroke: 'rgba(128,128,145,0.16)',
  vertical: false,
} as const;

export const Y_AXIS_PROPS = {
  tick: AXIS_TICK,
  axisLine: false,
  tickLine: false,
  width: 48,
  interval: 0 as const,
  allowDecimals: false,
} as const;

export const X_AXIS_PROPS = {
  tick: AXIS_TICK,
  axisLine: false,
  tickLine: false,
} as const;

export const TOOLTIP_PROPS = {
  contentStyle: {
    borderRadius: 12,
    border: '1px solid rgb(var(--c-border))',
    backgroundColor: 'rgb(var(--c-surface))',
    color: 'rgb(var(--c-ink))',
    fontSize: 12,
    boxShadow: '0 8px 24px rgba(0,0,0,0.12)',
  },
  cursor: { fill: 'rgba(128,128,145,0.08)' },
  isAnimationActive: false,
} as const;

/** 语义色板：成功 / 失败 / 主色 / 辅助，4 套色盲友好变体见 themes.ts */
export const CHART_COLORS = {
  ok: '#10b981',
  fail: '#f43f5e',
  primary: '#0ea5e9',
  secondary: '#8b5cf6',
  warn: '#f59e0b',
  muted: '#71717a',
  series: ['#0ea5e9', '#10b981', '#f59e0b', '#8b5cf6', '#06b6d4', '#f43f5e', '#84cc16', '#eab308'],
};

/** 读取 CSS 变量并转成 canvas 可用颜色（uPlot 用） */
export function cssVar(name: string, fallback = '128 128 145'): string {
  if (typeof window === 'undefined') return `rgb(${fallback})`;
  const raw = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  if (!raw) return `rgb(${fallback})`;
  return `rgb(${raw})`;
}

/** 带透明度的 CSS 变量颜色 */
export function cssVarAlpha(name: string, alpha: number, fallback = '128 128 145'): string {
  if (typeof window === 'undefined') return `rgba(${fallback.split(' ').join(',')},${alpha})`;
  const raw = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  const nums = (raw || fallback).split(/\s+/).join(',');
  return `rgba(${nums},${alpha})`;
}

/**
 * LTTB（Largest Triangle Three Buckets）降采样。
 *
 * 时序图点数上限固定后，Canvas 每帧绘制的路径长度可控，帧率与内存都稳定。
 * 复杂度 O(n)，纯函数，无分配除输出数组外。
 */
export function lttb(xs: number[], ys: number[], threshold: number): [number[], number[]] {
  const n = xs.length;
  if (threshold >= n || threshold < 3 || n < 3) return [xs.slice(), ys.slice()];

  const outX: number[] = [];
  const outY: number[] = [];
  const every = (n - 2) / (threshold - 2);
  let a = 0;
  outX.push(xs[0]);
  outY.push(ys[0]);

  for (let i = 0; i < threshold - 2; i++) {
    const avgStart = Math.floor((i + 1) * every) + 1;
    const avgEnd = Math.min(Math.floor((i + 2) * every) + 1, n);
    let avgX = 0;
    let avgY = 0;
    const avgLen = Math.max(1, avgEnd - avgStart);
    for (let j = avgStart; j < avgEnd; j++) {
      avgX += xs[j];
      avgY += ys[j];
    }
    avgX /= avgLen;
    avgY /= avgLen;

    const rangeStart = Math.floor(i * every) + 1;
    const rangeEnd = Math.floor((i + 1) * every) + 1;
    const ax = xs[a];
    const ay = ys[a];
    let maxArea = -1;
    let maxIdx = rangeStart;
    for (let j = rangeStart; j < Math.min(rangeEnd, n); j++) {
      const area = Math.abs((ax - avgX) * (ys[j] - ay) - (ax - xs[j]) * (avgY - ay));
      if (area > maxArea) {
        maxArea = area;
        maxIdx = j;
      }
    }
    outX.push(xs[maxIdx]);
    outY.push(ys[maxIdx]);
    a = maxIdx;
  }
  outX.push(xs[n - 1]);
  outY.push(ys[n - 1]);
  return [outX, outY];
}
