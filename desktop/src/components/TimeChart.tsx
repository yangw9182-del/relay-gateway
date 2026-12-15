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
  label,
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
  /**
   * §4.202 可访问名。uPlot 往容器里塞的是 `<canvas>`，canvas 对读屏
   * 就是一个空白盒子 —— 没有名字时这张首页主图等于不存在。
   * 名字挂在容器 div 上（role="img"），canvas 自身不可聚焦、也不会被单独念。
   */
  label?: string;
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

  return (
    <div
      ref={hostRef}
      role={label ? 'img' : undefined}
      aria-label={label}
      className={className}
      style={height ? { height } : undefined}
    />
  );
}

/**
 * 空态基准图（§4.77）
 *
 * 流量模块在 `series.length === 0` 时用的是通用 `EmptyState` 文案块：
 * 一块灰底 + 两行字。这张卡是首页第二块，用户每打开一次应用就先看到它，
 * 结果它和「加载失败」「无权限」长得一样 —— 整张卡看起来像坏掉了。
 *
 * 这里改成一个「空图表」：保留坐标轴的虚线网格、时间刻度和 0 基线，
 * 曲线位置空着。视觉上说明「图表已经就绪，只是还没数据」，
 * 比一句「尚无记录」既安静又专业。刻度按当前时间往前推 `windowMin`
 * 分钟生成，与真实图表同一套版式（x 轴 26px、y 轴 44px、padding 8/6）。
 */
export function GhostChart({
  windowMin = 60,
  className,
}: {
  windowMin?: number;
  className?: string;
}) {
  const nowSec = Math.floor(Date.now() / 1000);
  const span = windowMin * 60;
  const ticks = [0, 1, 2, 3].map((i) => {
    const s = nowSec - span + (span * i) / 3;
    const d = new Date(s * 1000);
    return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
  });
  return (
    <div className={`rg-ghost relative ${className || ''}`}>
      <div className="absolute bottom-6 left-11 right-1.5 top-2">
        {/* 三条虚线横格放在 0 / 33.34% / 66.68%：第四条（top 100%）与下面那条
            0 基线正好重合，重复画一次只会把最后一条的颜色叠深，所以只画三条。 */}
        {[0, 1, 2].map((i) => (
          <div key={i} className="rg-ghost-grid absolute inset-x-0" style={{ top: `${i * 33.34}%` }} />
        ))}
        {/* 0 基线：空态下唯一「有值」的东西，画成实线，暗示这里是零点 */}
        <div className="rg-ghost-base absolute inset-x-0 bottom-0" />
        <div className="absolute inset-x-0 bottom-0 flex justify-between">
          {ticks.map((t) => (
            <span key={t} className="rg-ghost-tick font-mono text-[10.5px] text-muted">
              {t}
            </span>
          ))}
        </div>
      </div>
      <div className="absolute bottom-5 left-1.5 flex items-center font-mono text-[10.5px] text-muted">
        0
      </div>
      <div className="absolute inset-0 grid place-items-center">
        <span className="rounded-full border border-hairline/70 bg-surface/70 px-2.5 py-1 text-[11.5px] text-muted">
          等待第一批请求
        </span>
      </div>
    </div>
  );
}
