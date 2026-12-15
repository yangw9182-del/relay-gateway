import { useMemo } from 'react';
import { fmtInt, fmtHm, pct } from '../../lib/format';
import { useModuleViewMode } from './InstanceContext';
import { EmptyState, SegmentedControl } from '../Controls';
import { TimeChart, GhostChart } from '../TimeChart';
import { CHART_COLORS } from '../../lib/chart-theme';
import { ModuleShell } from './ModuleShell';
import { ColumnView, DonutView, StackedColumnView, ViewModeSwitch } from './ModuleViews';
import type { OverviewCtx, SeriesWin } from './shared';

/** ③ 请求吞吐趋势：uPlot 画时序（LTTB 降采样），窗口可切 */
export function TrafficModule({ ctx }: { ctx: OverviewCtx }) {
  const { stats, series, seriesWin, onChangeSeriesWin } = ctx;
  const [mode, setMode] = useModuleViewMode('traffic', 'line');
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
  /** 柱状/环形用最近 40 个桶（约 40 分钟），太多了柱子会细到看不见 */
  const recent = useMemo(() => series.slice(-40), [series]);
  const stackRows = useMemo(
    () =>
      recent.map((b) => ({
        label: fmtHm(b.ts),
        parts: [
          { label: '成功', value: b.ok || 0, color: CHART_COLORS.ok },
          { label: '失败', value: b.fail || 0, color: CHART_COLORS.fail },
        ],
      })),
    [recent]
  );
  const donutSlices = useMemo(
    () => [
      { label: '成功', value: okN, color: CHART_COLORS.ok },
      { label: '失败', value: failN, color: CHART_COLORS.fail },
    ],
    [okN, failN]
  );

  return (
    <ModuleShell
      title="请求吞吐趋势"
      sub={hasData ? `累计成功 ${fmtInt(okN)} · 失败 ${fmtInt(failN)}` : '按分钟统计成功 / 失败请求数'}
      bodyClass="flex h-full flex-col p-3"
      actions={
        <>
          <ViewModeSwitch mode={mode} onChange={setMode} modes={['line', 'column', 'donut']} />
          <SegmentedControl<SeriesWin>
            ariaLabel="吞吐统计时间窗"
            options={[
              { value: '15', label: '15m' },
              { value: '30', label: '30m' },
              { value: '60', label: '60m' },
            ]}
            value={seriesWin}
            onChange={onChangeSeriesWin}
          />
        </>
      }
    >
      {!hasData ? (
        mode === 'line' ? (
          <GhostChart
            windowMin={Number(seriesWin) || 60}
            className="min-h-[120px] w-full flex-1"
          />
        ) : (
          <EmptyState
            title="当前窗口尚无流量记录"
            desc="发起首次聊天补全请求后，这里会按分钟绘制成功/失败曲线"
          />
        )
      ) : mode === 'column' ? (
        <div className="min-h-[120px] w-full flex-1 pt-1">
          <StackedColumnView rows={stackRows} fmt={fmtInt} className="h-full" />
        </div>
      ) : mode === 'donut' ? (
        <div className="grid min-h-[120px] flex-1 place-items-center">
          <DonutView
            rows={donutSlices}
            fmt={fmtInt}
            centerLabel="请求总数"
            centerValue={fmtInt(okN + failN)}
            palette={[CHART_COLORS.ok, CHART_COLORS.fail]}
          />
        </div>
      ) : (
        <div className="min-h-[120px] w-full flex-1">
          <TimeChart
            timestamps={ts}
            series={chartSeries}
            maxPoints={600}
            /* §4.202：uPlot 画的是 canvas，读屏听不到任何东西，这张首页主图
               此前等于不存在。名字同时点明两条曲线，一次说完比让用户自己猜好。 */
            label={`请求吞吐趋势（${seriesWin} 分钟窗口，成功与失败双曲线）`}
            className="h-full w-full"
          />
        </div>
      )}
      {hasData && (
        <div className="mt-1 flex shrink-0 items-center justify-between px-1 font-mono rg-t-xs text-muted">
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
  const { stats, groups, onNavigate } = ctx;
  const [mode, setMode] = useModuleViewMode('tiers', 'bar');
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
  const siteSlices = useMemo(() => data.map((d) => ({ label: d.name, value: d.sites, color: d.color })), [data]);
  const aliveSlices = useMemo(() => data.map((d) => ({ label: d.name, value: d.alive, color: d.color })), [data]);
  const totalSites = data.reduce((a, d) => a + d.sites, 0);
  const totalAlive = data.reduce((a, d) => a + d.alive, 0);

  return (
    <ModuleShell
      title="站点分级与活号分布"
      sub={`已采样 ${fmtInt(groups.length)} 个配置站点 · 按响应等级汇总`}
      bodyClass="p-3"
      actions={
        <>
          <ViewModeSwitch mode={mode} onChange={setMode} modes={['bar', 'column', 'donut']} />
          <button type="button" onClick={() => onNavigate('groups')} className="btn-apple-ghost rg-navbtn rg-t-sm">
            查看站点
          </button>
        </>
      }
    >
      {mode === 'donut' ? (
        <DonutView rows={siteSlices} fmt={fmtInt} centerLabel="站点总数" centerValue={fmtInt(totalSites)} />
      ) : mode === 'column' ? (
        <div className="space-y-2">
          <ColumnView rows={siteSlices} fmt={fmtInt} />
          <div className="flex flex-wrap items-center justify-between gap-1 border-t border-hairline/50 pt-1 rg-t-xs text-muted">
            <span>柱高 = 站点数</span>
            <span className="font-mono tabular-nums">活号合计 {fmtInt(totalAlive)}</span>
          </div>
        </div>
      ) : (
        <div className="space-y-2.5">
          {data.map((d) => (
            <div key={d.name} className="space-y-1">
              <div className="flex items-baseline justify-between rg-t-md">
                <span className="font-medium text-ink">{d.name}</span>
                <span className="font-mono rg-t-sm tabular-nums text-muted">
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
      )}
      <div className="mt-3 flex items-center gap-3 border-t border-hairline/60 pt-2 rg-t-xs text-muted">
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
