import { useMemo } from 'react';
import { ChevronRight } from 'lucide-react';
import { fmtInt, fmtMs, pct } from '../../lib/format';
import { useModuleViewMode } from './InstanceContext';
import { EmptyState, Pill } from '../Controls';
import { ModuleShell } from './ModuleShell';
import { BarView, ColumnView, DonutView, LineView, ViewModeSwitch } from './ModuleViews';
import type { OverviewCtx } from './shared';

/** ⑥ 热门调度模型 Top 6 / 高速主力站点 Top 6 */
export function HotModule({ ctx, mode }: { ctx: OverviewCtx; mode?: 'hot' | 'sites' }) {
  const { stats, groups, onNavigate, onInspect } = ctx;
  const [view, setView] = useModuleViewMode('hot');

  const hotRoutes = useMemo(
    () => [...(stats?.routes || [])].sort((a, b) => (b.attempts || 0) - (a.attempts || 0)).slice(0, 6),
    [stats?.routes]
  );
  const maxHot = Math.max(1, ...hotRoutes.map((r) => r.attempts || 0));

  const topFastSites = useMemo(
    () =>
      [...groups]
        .filter((g) => g.enabled && g.alive > 0)
        .sort((a, b) => {
          const score = (x: typeof a) => (x.tier === 'fast' ? 3 : x.tier === 'normal' ? 2 : 1);
          return score(b) - score(a) || (b.alive || 0) - (a.alive || 0);
        })
        .slice(0, 6),
    [groups]
  );

  const showHot = mode ? mode === 'hot' : hotRoutes.length > 0;

  const hotSlices = useMemo(
    () => hotRoutes.map((r) => ({ label: r.model, value: r.attempts || 0 })),
    [hotRoutes]
  );
  const siteSlices = useMemo(
    () => topFastSites.map((g) => ({ label: g.name || g.id, value: g.alive || 0 })),
    [topFastSites]
  );
  const hotPalette = ['#0ea5e9', '#06b6d4', '#10b981', '#84cc16', '#f59e0b', '#8b5cf6'];
  const sitePalette = ['#10b981', '#22c55e', '#0ea5e9', '#38bdf8', '#8b5cf6', '#f59e0b'];
  const shortLabel = (s: string, n: number) => (s.length > n ? s.slice(0, n - 1) + '…' : s);

  const hotViews = (
    <>
      {view === 'bar' && <BarView rows={hotSlices} fmt={fmtInt} palette={hotPalette} />}
      {view === 'column' && (
        <ColumnView rows={hotSlices.map((s) => ({ ...s, label: shortLabel(s.label, 10) }))} fmt={fmtInt} palette={hotPalette} />
      )}
      {view === 'donut' && (
        <DonutView
          rows={hotSlices}
          fmt={fmtInt}
          centerLabel="尝试次数"
          centerValue={fmtInt(hotSlices.reduce((a, s) => a + s.value, 0))}
          palette={hotPalette}
        />
      )}
      {view === 'line' && <LineView rows={hotSlices} fmt={fmtInt} palette={['#0ea5e9']} />}
      {view === 'detail' && (
        <div className="space-y-2.5 p-1">
          {hotRoutes.map((r) => {
            const okr = pct(r.ok || 0, r.attempts || 1);
            const pa = r.primary_attempts || 0;
            const oa = r.other_attempts || 0;
            const pRate = pa > 0 ? `${pct(r.primary_ok || 0, pa).toFixed(0)}%` : '—';
            const oRate = oa > 0 ? `${pct(r.other_ok || 0, oa).toFixed(0)}%` : '—';
            const ttft = (r.ttft_avg_ms || 0) > 0 ? `首字 ${fmtMs(r.ttft_avg_ms)}` : '';
            return (
              <div key={r.model} className="space-y-1">
                <div className="flex items-baseline justify-between gap-2 rg-t-md">
                  <span className="truncate font-mono font-semibold text-ink" title={r.model}>
                    {r.model}
                  </span>
                  <span className="shrink-0 font-mono rg-t-sm tabular-nums text-muted">
                    {fmtInt(r.attempts)}次 · 总{okr.toFixed(0)}%
                    {(pa > 0 || oa > 0) && ` · 主${pRate}/其${oRate}`}
                    {ttft && ` · ${ttft}`}
                  </span>
                </div>
                <div className="h-1.5 overflow-hidden rounded-full bg-elevated">
                  <div
                    className="h-full rounded-full bg-gradient-to-r from-sky-500 to-emerald-500"
                    style={{ width: `${((r.attempts || 0) / maxHot) * 100}%` }}
                  />
                </div>
              </div>
            );
          })}
        </div>
      )}
    </>
  );

  const siteViews = (
    <>
      {view === 'bar' && <BarView rows={siteSlices} fmt={fmtInt} palette={sitePalette} />}
      {view === 'column' && (
        <ColumnView rows={siteSlices.map((s) => ({ ...s, label: shortLabel(s.label, 10) }))} fmt={fmtInt} palette={sitePalette} />
      )}
      {view === 'donut' && (
        <DonutView
          rows={siteSlices}
          fmt={fmtInt}
          centerLabel="活号合计"
          centerValue={fmtInt(siteSlices.reduce((a, s) => a + s.value, 0))}
          palette={sitePalette}
        />
      )}
      {view === 'line' && <LineView rows={siteSlices} fmt={fmtInt} palette={['#10b981']} />}
      {view === 'detail' && (
        <div className="divide-y divide-hairline/45">
          {topFastSites.map((g) => {
            const ratio = pct(g.alive || 0, Math.max(1, g.accounts || 1));
            return (
              <button
                key={g.id}
                type="button"
                onClick={() => onInspect(g.id)}
                className="rg-no-press flex w-full items-center gap-2 rounded-xl px-1.5 py-2 text-left transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:bg-elevated/70"
              >
                <span
                  className={`h-2 w-2 shrink-0 rounded-full ${
                    g.tier === 'fast' ? 'bg-emerald-500' : 'bg-sky-500'
                  }`}
                />
                <div className="min-w-0 flex-1">
                  <div className="truncate rg-t-md font-semibold text-ink">{g.name || g.id}</div>
                  <div className="truncate font-mono rg-t-sm text-muted">{g.id}</div>
                </div>
                <Pill tone={g.tier === 'fast' ? 'ok' : 'info'}>
                  {g.tier === 'fast' ? '快速' : g.tier === 'normal' ? '普通' : '可用'}
                </Pill>
                <div className="w-12 shrink-0 text-right">
                  <div className="font-mono rg-t-md font-semibold tabular-nums text-ink">
                    {g.alive} / {g.accounts}
                  </div>
                  <div className="mt-0.5 h-1 overflow-hidden rounded-full bg-elevated">
                    <div className="h-full rounded-full bg-emerald-500" style={{ width: `${ratio}%` }} />
                  </div>
                </div>
                {/* 窄到 3 栅格（160px 左右）时这一行的固定宽度已经挤满，
                    尾部的箭头只是装饰、既点不出新东西也让内容溢出 1px。
                    由 Overview 的容器查询在 <=200px 时把它整段收起（连同它前面的 gap）。 */}
                <ChevronRight size={14} className="hot-detail-chev shrink-0 text-muted/60" />
              </button>
            );
          })}
        </div>
      )}
    </>
  );

  return (
    <ModuleShell
      title={showHot ? '热门调度模型 Top 6' : '高速主力站点 Top 6'}
      sub={showHot ? '按实际尝试路由次数排序' : '点击任意站点可打开详情抽屉'}
      /* §4.220：纵向 10 保留（这张卡装 6 行站点，纵向预算紧），只把水平
         放到 12 与全站其余卡对齐 —— 原来左右 10 让它的正文左缘比同一列
         下的「成本估算」缩进 6px，两张卡上下贴在一起时看得很明显。 */
      bodyClass="px-3 py-2.5"
      actions={
        <>
          <ViewModeSwitch mode={view} onChange={setView} />
          <button
            type="button"
            onClick={() => onNavigate(showHot ? 'models' : 'groups')}
            className="btn-apple-ghost rg-navbtn rg-t-md"
          >
            查看全部 <ChevronRight size={13} />
          </button>
        </>
      }
    >
      {showHot
        ? hotRoutes.length === 0
          ? <EmptyState title="还没有路由记录" desc="发起请求后这里会显示最常被调度的模型" />
          : hotViews
        : topFastSites.length === 0
          ? <EmptyState title="尚未加载站点列表" desc="请先确认配置文件 gateway_config.json 已加载" />
          : siteViews}
    </ModuleShell>
  );
}
