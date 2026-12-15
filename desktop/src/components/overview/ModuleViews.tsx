/**
 * 首页模块可复用的四种「轻量图形」。
 *
 * 统一约束（这是低资源占用的关键）：
 * - **纯 SVG / 纯 CSS**，不引任何图表库。recharts 一旦进 import 就会带来
 *   449KB 的 charts chunk；这里的实现全部内联，0 依赖、0 额外请求。
 * - **不用 ResizeObserver 逐个测量**：环形图用固定 viewBox 等比缩放，
 *   柱状图用 flex + 百分比高度，折线用 viewBox + `non-scaling-stroke`。
 *   容器怎么变都自动适配，不触发额外布局计算。
 * - **不开动画**：每帧重绘是纯浪费，列表 5s 刷新时尤其明显。
 * - 数据点上限由调用方裁剪（Top N），组件不再做降采样。
 */

export interface Slice {
  label: string;
  value: number;
  color?: string;
}

export interface ModuleViewsProps {
  rows: Slice[];
  /** 数值格式化（默认千分位） */
  fmt?: (v: number) => string;
  /** 调色板：不传时按索引取内置色 */
  palette?: string[];
  /** 环形图中心文案 */
  centerLabel?: string;
  centerValue?: string;
  className?: string;
}

const DEFAULT_PALETTE = [
  '#0ea5e9',
  '#10b981',
  '#f59e0b',
  '#8b5cf6',
  '#06b6d4',
  '#f43f5e',
  '#84cc16',
  '#eab308',
];

const defFmt = (v: number) => (Number.isFinite(v) ? v.toLocaleString('zh-CN') : '0');

function colorAt(i: number, palette?: string[], own?: string): string {
  return own || palette?.[i % (palette?.length || 1)] || DEFAULT_PALETTE[i % DEFAULT_PALETTE.length];
}

/* ────────────────────────── 横向条形 ────────────────────────── */

export function BarView({ rows, fmt = defFmt, palette, className = '' }: ModuleViewsProps) {
  const max = Math.max(1, ...rows.map((r) => r.value));
  return (
    <div className={`space-y-2 ${className}`}>
      {rows.map((r, i) => (
        <div key={r.label} className="space-y-1">
          <div className="flex items-baseline justify-between gap-2 rg-t-md">
            <span className="truncate font-mono font-semibold text-ink" title={r.label}>
              {r.label}
            </span>
            <span className="shrink-0 font-mono rg-t-xs tabular-nums text-muted">{fmt(r.value)}</span>
          </div>
          <div className="h-1 overflow-hidden rounded-full bg-elevated">
            <div
              className="h-full rounded-full"
              style={{
                width: `${Math.max(2, (r.value / max) * 100)}%`,
                background: colorAt(i, palette, r.color),
              }}
            />
          </div>
        </div>
      ))}
    </div>
  );
}

/* ────────────────────────── 纵向柱状 ────────────────────────── */

export function ColumnView({ rows, fmt = defFmt, palette, className = '' }: ModuleViewsProps) {
  const max = Math.max(1, ...rows.map((r) => r.value));
  return (
    <div className={`flex h-full min-h-[96px] flex-col ${className}`}>
      <div className="flex min-h-0 flex-1 items-end gap-1.5">
        {rows.map((r, i) => {
          const h = Math.max(1.5, (r.value / max) * 100);
          return (
            <div key={r.label} className="group/col relative flex h-full min-w-0 flex-1 flex-col justify-end">
              {/* §4.202：柱高是纯 CSS，数值只存在于 title（悬停才出，读屏不念）。
                  role="img" + aria-label 让每根柱子在无障碍树里就是「名字 + 数值」，
                  于是图的数值第一次可被读出来。下面的标签条随之 aria-hidden：
                  否则同一组标签会被念两遍（一遍有数值、一遍没有）。 */}
              <div
                role="img"
                aria-label={`${r.label} ${fmt(r.value)}`}
                className="w-full rounded-t-[4px] transition-[filter] group-hover/col:brightness-110"
                style={{
                  height: `${h}%`,
                  background: `linear-gradient(180deg, ${colorAt(i, palette, r.color)}, ${colorAt(
                    i,
                    palette,
                    r.color
                  )}bb)`,
                }}
                title={`${r.label} · ${fmt(r.value)}`}
              />
            </div>
          );
        })}
      </div>
      <div aria-hidden className="mt-1.5 flex gap-1.5 border-t border-hairline/50 pt-1">
        {rows.map((r) => (
          <div key={r.label} className="min-w-0 flex-1 text-center">
            <div className="truncate rg-t-xs leading-tight text-muted" title={r.label}>
              {r.label}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

/* ────────────────────────── 环形占比 ────────────────────────── */

export function DonutView({
  rows,
  fmt = defFmt,
  palette,
  centerLabel,
  centerValue,
  className = '',
}: ModuleViewsProps) {
  const total = rows.reduce((a, r) => a + Math.max(0, r.value), 0);
  const R = 38;
  const C = 2 * Math.PI * R;
  let acc = 0;

  return (
    <div className={`flex flex-wrap items-center gap-x-[clamp(10px,5cqi,20px)] gap-y-2 ${className}`}>
      {/* 圆环尺寸跟卡片宽度走：早先是写死的 104×104，在 159px 宽的窄卡里占掉 65%，
          图例 `min-w-[110px]` 必然被挤到下一行 —— 用户说的「模块缩小放大看着别扭」
          有一部分就是这个：卡片变窄，圆环却纹丝不动。
          clamp 下限 56px（仍能看清圆弧）、上限 104px（与原先视觉一致）。 */}
      <div className="relative h-[clamp(56px,26cqi,104px)] w-[clamp(56px,26cqi,104px)] shrink-0">
        {/* §4.202：圆环本身没有任何文字，而它旁边那列图例已经把
            「名字 + 数值」全念出来了 —— 所以环是装饰，标 aria-hidden，
            避免读屏在这里多念一句无法理解的「图形」。 */}
        <svg aria-hidden viewBox="0 0 100 100" className="h-full w-full -rotate-90">
          <circle cx={50} cy={50} r={R} fill="none" stroke="rgba(128,128,145,0.14)" strokeWidth={12} />
          {total > 0 &&
            rows.map((r, i) => {
              const frac = Math.max(0, r.value) / total;
              const dash = frac * C;
              const off = acc * C;
              acc += frac;
              return (
                <circle
                  key={r.label}
                  cx={50}
                  cy={50}
                  r={R}
                  fill="none"
                  stroke={colorAt(i, palette, r.color)}
                  strokeWidth={12}
                  strokeDasharray={`${Math.max(0.4, dash)} ${C}`}
                  strokeDashoffset={-off}
                />
              );
            })}
        </svg>
        <div className="absolute inset-0 flex flex-col items-center justify-center text-center">
          <b className="rg-t-h font-bold leading-none tabular-nums text-ink">{centerValue ?? fmt(total)}</b>
          {centerLabel && <span className="mt-0.5 rg-t-xs text-muted">{centerLabel}</span>}
        </div>
      </div>
      <div className="min-w-[clamp(88px,42cqi,132px)] flex-1 space-y-1">
        {rows.map((r, i) => (
          <div key={r.label} className="flex items-center gap-1.5 rg-t-md">
            <span
              className="h-2 w-2 shrink-0 rounded-[3px]"
              style={{ background: colorAt(i, palette, r.color) }}
            />
            <span className="min-w-0 flex-1 truncate text-muted" title={r.label}>
              {r.label}
            </span>
            <span className="shrink-0 font-mono tabular-nums text-ink">{fmt(r.value)}</span>
          </div>
        ))}
      </div>
    </div>
  );
}

/* ────────────────────────── 折线 / 面积 ────────────────────────── */

export function LineView({ rows, fmt = defFmt, palette, className = '' }: ModuleViewsProps) {
  const n = rows.length;
  const max = Math.max(1, ...rows.map((r) => r.value));
  const min = Math.min(0, ...rows.map((r) => r.value));
  const span = Math.max(1, max - min);
  const W = 100;
  const H = 32;
  const pts = rows
    .map((r, i) => {
      const x = n <= 1 ? 0 : (i / (n - 1)) * W;
      const y = H - ((r.value - min) / span) * H;
      return `${x.toFixed(2)},${y.toFixed(2)}`;
    })
    .join(' ');
  const area = `0,${H} ${pts} ${W},${H}`;
  const color = colorAt(0, palette);

  return (
    <div className={`flex h-full min-h-[80px] flex-col ${className}`}>
      <div className="relative min-h-0 flex-1">
        <svg
          /* §4.202：折线图下方那行只有首尾标签和峰值，缺了「这是什么」。
             role="img" + 名字补上语义；名字里带上峰值与区间，因为这两个数
             恰恰是这张图唯一能读出来的量。 */
          role="img"
          aria-label={`${rows.length} 个数据点的面积趋势，峰值 ${fmt(max)}`}
          viewBox={`0 0 ${W} ${H}`}
          preserveAspectRatio="none"
          className="absolute inset-0 h-full w-full overflow-visible"
        >
          <polygon points={area} fill={color} opacity={0.14} />
          <polyline
            points={pts}
            fill="none"
            stroke={color}
            strokeWidth={1.6}
            strokeLinejoin="round"
            strokeLinecap="round"
            vectorEffect="non-scaling-stroke"
          />
        </svg>
      </div>
      <div className="mt-1 flex justify-between gap-2 rg-t-xs text-muted">
        <span className="truncate">{rows[0]?.label}</span>
        <span className="shrink-0 font-mono tabular-nums">峰值 {fmt(max)}</span>
        <span className="truncate text-right">{rows[n - 1]?.label}</span>
      </div>
    </div>
  );
}

/* ────────────────────────── 堆叠柱状（两序列） ────────────────────────── */

export interface StackRow {
  label: string;
  parts: { label: string; value: number; color: string }[];
}

export function StackedColumnView({
  rows,
  fmt = defFmt,
  className = '',
}: {
  rows: StackRow[];
  fmt?: (v: number) => string;
  className?: string;
}) {
  const totals = rows.map((r) => r.parts.reduce((a, p) => a + Math.max(0, p.value), 0));
  const max = Math.max(1, ...totals);
  return (
    <div className={`flex h-full min-h-[96px] flex-col ${className}`}>
      <div className="flex min-h-0 flex-1 items-end gap-[3px]">
        {rows.map((r, ri) => {
          const total = totals[ri];
          return (
            <div
              key={`${r.label}-${ri}`}
              /* §4.202 的同族缺口：ColumnView 每根柱早就有 role="img" + 名字，
                 这里的柱身是同一种纯 div，数据却只活在 title 里 —— 读屏器不念
                 tooltip，于是整块图在无障碍树上是空的。名字把分段摊平：
                 「10:05 · 成功 12 · 失败 3 · 合计 15」，一段一段都听得见。 */
              role="img"
              aria-label={`${r.label} · ${r.parts.map((p) => `${p.label} ${fmt(Math.max(0, p.value))}`).join(' · ')} · 合计 ${fmt(total)}`}
              className="group/col relative flex h-full min-w-0 flex-1 flex-col justify-end"
              title={`${r.label} · ${fmt(total)}`}
            >
              <div className="flex w-full flex-col-reverse" style={{ height: `${(total / max) * 100}%` }}>
                {r.parts.map((p) => (
                  <div
                    key={p.label}
                    style={{
                      height: total > 0 ? `${(Math.max(0, p.value) / total) * 100}%` : '0%',
                      background: p.color,
                    }}
                    className="w-full first:rounded-t-[3px]"
                  />
                ))}
              </div>
            </div>
          );
        })}
      </div>
      {/* §4.203：座标轴上的两个时间与峰值已经有读屏可读的文字，
          若不加 aria-hidden，读屏会把「首 label / 峰值 / 末 label」再念一遍，
          与上面柱子的 aria-label 重复。 */}
      <div aria-hidden className="mt-1.5 flex justify-between gap-2 border-t border-hairline/50 pt-1 rg-t-xs text-muted">
        <span className="truncate">{rows[0]?.label}</span>
        <span className="shrink-0 font-mono tabular-nums">峰值 {fmt(max)}</span>
        <span className="truncate text-right">{rows[rows.length - 1]?.label}</span>
      </div>
    </div>
  );
}

/* ────────────────────────── 形态切换按钮 ────────────────────────── */

import { BarChart3, LineChart, PieChart, Rows3, Table2 } from 'lucide-react';
import type { ViewMode } from '../../lib/view-mode';
import { VIEW_MODE_META } from '../../lib/view-mode';
import { MODULE_MAP } from '../../lib/dashboard';
import { useInstanceScope } from './InstanceContext';

const MODE_ICON: Record<ViewMode, typeof Table2> = {
  detail: Table2,
  bar: Rows3,
  column: BarChart3,
  donut: PieChart,
  line: LineChart,
};

/**
 * 模块头部的形态切换器。
 *
 * 5 个图标按钮（明细 / 条形 / 柱状 / 环形 / 折线），当前项高亮。
 * 只占 1 行 26px，不下拉、不弹层——避免在拖拽把手区域里出现交互冲突，
 * 外层需包 `.no-drag` 否则按下即触发拖拽。
 */
export function ViewModeSwitch({
  mode,
  onChange,
  modes,
}: {
  mode: ViewMode;
  onChange: (m: ViewMode) => void;
  /** 该模块实际支持的形态（不传=全部） */
  modes?: ViewMode[];
}) {
  const list = VIEW_MODE_META.filter((m) => !modes || modes.includes(m.id));
  if (list.length <= 1) return null;
  /**
   * §4.194：分组名带上卡片标题。
   *
   * 改前 14 张卡的分组全叫「展示形态」，按钮全叫「明细 / 条形 / 柱状 / 环形 / 折线」
   * （实测 明细 4 + 条形 6 + 柱状 7 + 环形 7 + 折线 4）。读屏器的「表单/分组」列表
   * 里于是出现十几个同名分组，各有五个同名按钮 —— 名字本身是对的，缺的是「这是谁的」。
   *
   * 只在有实例作用域（首页栅格）时才带标题；其它复用场景（预览、单测）保持原样。
   * 按钮名不再加前缀：分组名已经限定上下文，再拼一遍标题会让名字长到读不完。
   */
  const scope = useInstanceScope();
  /* 自定义标题优先；没改过名就退回模板标题（模块 id 只有实例作用域知道）。
     不这么做的话，14 张没改过名的卡分组名全是「展示形态」——缺陷原样存在。 */
  const own = scope ? scope.title?.trim() || MODULE_MAP.get(scope.id)?.title || '' : '';
  return (
    <div
      role="group"
      aria-label={own ? `「${own}」展示形态` : '展示形态'}
      className="no-drag inline-flex items-center rounded-[10px] border border-hairline/60 bg-elevated/90 p-[2px]"
    >
      {list.map((m) => {
        const Icon = MODE_ICON[m.id];
        const on = m.id === mode;
        return (
          <button
            key={m.id}
            type="button"
            title={m.label}
            aria-label={m.label}
            /* §4.185：5 个按钮是互斥选项，当前项只有 bg-surface + ring 的视觉差异。
               缺少 aria-pressed 时读屏器只能听到「明细 按钮」，听不出哪个是选中的。
               外层同时补 role=group + aria-label，让这 5 个成为一个可分组的单选组。 */
            aria-pressed={on}
            onClick={() => onChange(m.id)}
            className={`grid h-[22px] w-[24px] place-items-center rounded-[7px] transition-[color,background-color,border-color,opacity,box-shadow,transform] ${
              on
                ? 'bg-surface text-ink shadow-sm ring-1 ring-black/[0.05] dark:ring-white/[0.08]'
                : 'text-muted/70 hover:text-ink'
            }`}
          >
            <Icon size={12.5} />
          </button>
        );
      })}
    </div>
  );
}
