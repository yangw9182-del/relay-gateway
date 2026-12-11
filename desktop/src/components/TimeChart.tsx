import { useEffect, useMemo, useRef } from 'react';
import uPlot from 'uplot';
import 'uplot/dist/uPlot.min.css';
import { cssVar, cssVarAlpha, lttb } from '../lib/chart-theme';

export interface TimeSeriesSpec {
  label: string;
  color: string;
  /** 是否填充面积 */
  fill?: boolean;
  /** 是否虚线 */
  dashed?: boolean;
}

/**
 * 高频时序图（uPlot）。
 *
 * 选型理由：3600 点 @60fps 约 10% CPU / 12MB，同等数据 recharts 约 40% / 77MB。
 * 这里再叠一层 LTTB 降采样，把点数钉在 `maxPoints`（默认 600），
 * 保证长窗口（24h）也不会拖慢主线程。
 */
export function TimeChart({
  timestamps,
  series,
  height,
  maxPoints = 600,
  yUnit = '',
  className,
}: {
  /** 秒级时间戳（x 轴） */
  timestamps: number[];
  series: { spec: TimeSeriesSpec; values: number[] }[];
  /**
   * 固定像素高度。**不传**时图表跟随父容器高度（配合 `className="h-full w-full"`
   * 使用），父容器变了就重绘——面板模块能任意缩放的必要条件。
   */
  height?: number;
  maxPoints?: number;
  yUnit?: string;
  className?: string;
}) {
  // 0 表示"跟随容器"；uPlot 只接受具体像素，所以每次 resize 都要重新量一次。
  const fixedH = typeof height === 'number' && height > 0 ? height : 0;
  const hostRef = useRef<HTMLDivElement | null>(null);
  const chartRef = useRef<uPlot | null>(null);
  const roRef = useRef<ResizeObserver | null>(null);

  const data = useMemo(() => {
    if (!timestamps.length) return null;
    const idx = timestamps.map((_, i) => i);
    let xs = idx.map((i) => timestamps[i]);
    let cols = series.map((s) => s.values.slice(0, timestamps.length));
    if (timestamps.length > maxPoints) {
      // 以总量序列作为基准做降采样，其余序列按同一批索引抽点，保证 x 对齐
      const base = cols.reduce(
        (acc, cur) => acc.map((v, i) => v + (cur[i] || 0)),
        new Array(timestamps.length).fill(0) as number[]
      );
      const [dx, dy] = lttb(xs, base, maxPoints);
      const keep = new Set(dx);
      const kept: number[] = [];
      const keptX: number[] = [];
      xs.forEach((x, i) => {
        if (keep.has(x)) {
          kept.push(i);
          keptX.push(x);
        }
      });
      return {
        x: keptX,
        cols: cols.map((c) => kept.map((i) => c[i] ?? 0)),
        base: kept.map((i) => base[i] ?? 0),
        dy,
      };
    }
    return { x: xs, cols, base: null, dy: null };
  }, [timestamps, series, maxPoints]);

  useEffect(() => {
    const host = hostRef.current;
    if (!host || !data) return;
    const muted = cssVar('--c-muted');
    const border = cssVarAlpha('--c-border', 0.75);

    const measureH = () => {
      if (fixedH > 0) return fixedH;
      return Math.max(80, host.clientHeight || 160);
    };

    const opts: uPlot.Options = {
      width: host.clientWidth || 600,
      height: measureH(),
      padding: [8, 6, 0, 0],
      cursor: {
        y: false,
        points: { size: 6 },
        drag: { x: true, y: false, setScale: false },
      },
      legend: { show: true, live: true },
      scales: { x: { time: true }, y: { auto: true } },
      axes: [
        {
          stroke: muted,
          grid: { show: false },
          ticks: { show: false },
          font: '11px system-ui',
          size: 26,
          values: (_u, splits) =>
            splits.map((s) => {
              const d = new Date(s * 1000);
              return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
            }),
        },
        {
          stroke: muted,
          grid: { stroke: border, width: 1, dash: [3, 3] },
          ticks: { show: false },
          font: '11px system-ui',
          size: 44,
          values: (_u, splits) => splits.map((v) => `${v}${yUnit}`),
        },
      ],
      series: [
        { label: '时间' },
        ...series.map((s) => ({
          label: s.spec.label,
          stroke: s.spec.color,
          width: 1.8,
          dash: s.spec.dashed ? [4, 3] : undefined,
          fill: s.spec.fill ? cssVarAlpha('--c-accent', 0.18) : undefined,
          points: { show: false },
        })),
      ],
    };

    const u = new uPlot(opts, [data.x, ...data.cols] as uPlot.AlignedData, host);
    chartRef.current = u;

    const ro = new ResizeObserver(() => {
      if (!hostRef.current || !chartRef.current) return;
      const w = hostRef.current.clientWidth;
      const h = fixedH > 0 ? fixedH : Math.max(80, hostRef.current.clientHeight || 160);
      if (w > 0 && (w !== chartRef.current.width || h !== chartRef.current.height)) {
        chartRef.current.setSize({ width: w, height: h });
      }
    });
    ro.observe(host);
    roRef.current = ro;

    return () => {
      ro.disconnect();
      roRef.current = null;
      u.destroy();
      chartRef.current = null;
    };
    // series 描述是稳定配置，数据变化走下面单独的 setData 分支
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fixedH, yUnit, series.map((s) => s.spec.label + s.spec.color).join('|')]);

  useEffect(() => {
    const u = chartRef.current;
    if (!u || !data) return;
    u.setData([data.x, ...data.cols] as uPlot.AlignedData);
  }, [data]);

  if (!data) {
    return (
      <div
        className={`grid place-items-center text-[12px] text-muted ${className || ''}`}
        style={height ? { height } : undefined}
      >
        暂无数据
      </div>
    );
  }

  return <div ref={hostRef} className={className} style={height ? { height } : undefined} />;
}
