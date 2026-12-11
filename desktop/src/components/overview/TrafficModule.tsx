import { useMemo } from 'react';
import { fmtInt, fmtHm, pct } from '../../lib/format';
import { EmptyState, SegmentedControl } from '../Controls';
import { TimeChart } from '../TimeChart';
import { CHART_COLORS } from '../../lib/chart-theme';
import { ModuleShell } from './ModuleShell';
import type { OverviewCtx, SeriesWin } from './shared';

/** ③ 请求吞吐趋势：uPlot 画时序（LTTB 降采样），窗口可切 */
export function TrafficModule({ ctx }: { ctx: OverviewCtx }) {
  const { stats, series, seriesWin, onChangeSeriesWin, onHide } = ctx;
  const okN = stats?.req?.ok || 0;
  const failN = stats?.req?.fail || 0;

  const ts = useMemo(() => series.map((b) => b.ts / 1000), [series]);
  const okVals = useMemo(() => series.map((b) => b.ok || 0), [series]);
  const failVals = useMemo(() => series.map((b) => b.fail || 0), [series]);

  const chartSeries = useMemo(
    () => [
      { spec: { label: '成功', color: CHART_COLORS.ok, fill: true }, values: okVals },
      { spec: { label: '失败', color: CHART_COLORS.fail, dashed: true }, values: failVals },
    ],
    [okVals, failVals]
  );

  const hasData = series.length > 0;

  return (
    <ModuleShell
      title="请求吞吐趋势"
      sub={hasData ? `累计成功 ${fmtInt(okN)} · 失败 ${fmtInt(failN)}` : '按分钟统计成功 / 失败请求数'}
      bodyClass="flex h-full flex-col p-3"
      onHide={() => onHide('traffic')}
      actions={
        <SegmentedControl<SeriesWin>
          options={[
            { value: '15', label: '15m' },
            { value: '30', label: '30m' },
            { value: '60', label: '60m' },
          ]}
          value={seriesWin}
          onChange={onChangeSeriesWin}
        />
      }
    >
      {!hasData ? (
        <EmptyState
          title="当前窗口尚无流量记录"
          desc="发起首次聊天补全请求后，这里会按分钟绘制成功/失败曲线"
        />
      ) : (
        <div className="min-h-[120px] w-full flex-1">
          <TimeChart timestamps={ts} series={chartSeries} maxPoints={600} className="h-full w-full" />
        </div>
      )}
      {hasData && (
        <div className="mt-1 flex shrink-0 items-center justify-between px-1 font-mono text-[10.5px] text-muted">
          <span>
            成功率 {pct(okN, okN + failN).toFixed(1)}% · 总 {fmtInt(okN + failN)} 次
          </span>
          <span>最新点 {fmtHm(series[series.length - 1]?.ts || 0)}</span>
        </div>
      )}
    </ModuleShell>
  );
}

/** ④ 站点分级：recharts 柱状（性能已按 chart-theme 调优） */
export function TiersModule({ ctx }: { ctx: OverviewCtx }) {
  const { stats, groups, onHide, onNavigate } = ctx;
  const okN = stats?.req?.ok || 0;
  const failN = stats?.req?.fail || 0;

  const data = useMemo(() => {
    const acc = new Map<string, { name: string; sites: number; alive: number; color: string }>();
    for (const k of ['fast', 'normal', 'slow', 'none']) {
      acc.set(k, { name: TIER_LABEL[k], sites: 0, alive: 0, color: TIER_COLOR[k] });
    }
    for (const g of groups) {
      const k = g.tier && acc.has(g.tier) ? g.tier : 'none';
      const row = acc.get(k)!;
      row.sites += 1;
      row.alive += g.alive || 0;
    }
    return [...acc.values()];
  }, [groups]);

  const maxSites = Math.max(1, ...data.map((d) => d.sites));

  return (
    <ModuleShell
      title="站点分级与活号分布"
      sub={`已采样 ${fmtInt(groups.length)} 个配置站点 · 按响应等级汇总`}
      bodyClass="p-3"
      onHide={() => onHide('tiers')}
      actions={
        <button type="button" onClick={() => onNavigate('groups')} className="btn-apple-ghost text-[11px]">
          查看站点
        </button>
      }
    >
      <div className="space-y-2.5">
        {data.map((d) => (
          <div key={d.name} className="space-y-1">
            <div className="flex items-baseline justify-between text-[12px]">
              <span className="font-medium text-ink">{d.name}</span>
              <span className="font-mono text-[11px] tabular-nums text-muted">
                {fmtInt(d.sites)} 站 · {fmtInt(d.alive)} 活号
              </span>
            </div>
            <div className="flex h-2 gap-1 overflow-hidden rounded-full bg-elevated">
              <div
                className="h-full rounded-full"
                style={{ width: `${(d.sites / maxSites) * 100}%`, background: d.color, opacity: 0.9 }}
              />
            </div>
          </div>
        ))}
      </div>
      <div className="mt-3 flex items-center gap-3 border-t border-hairline/60 pt-2 text-[10.5px] text-muted">
        <span>累计成功 {fmtInt(okN)}</span>
        <span>失败 {fmtInt(failN)}</span>
      </div>
    </ModuleShell>
  );
}

const TIER_LABEL: Record<string, string> = {
  fast: '快速 Fast',
  normal: '普通 Normal',
  slow: '慢速 Slow',
  none: '未分级',
};
const TIER_COLOR: Record<string, string> = {
  fast: '#10b981',
  normal: '#0ea5e9',
  slow: '#f59e0b',
  none: '#71717a',
};
