import { CalendarCheck, Cpu, Globe, Server, Users } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { fmtCompact, fmtInt, pct } from '../../lib/format';
import { useViewMode } from '../../lib/view-mode';
import { StatCard } from '../Controls';
import { ModuleShell } from './ModuleShell';
import { BarView, ColumnView, DonutView, ViewModeSwitch } from './ModuleViews';
import type { OverviewCtx } from './shared';

/** ② 核心指标：站点 / 账号 / 模型 / 出口 / 签到 */
export function KpiModule({ ctx }: { ctx: OverviewCtx }) {
  const { stats, ckExtra, onNavigate, onHide } = ctx;
  const [view, setView] = useViewMode('kpi', 'detail');
  const t = stats?.totals;
  const p = stats?.pool;
  const ck = stats?.checkin;
  const siteRatio = pct(t?.groups_alive || 0, Math.max(1, t?.groups || 1));
  const hostRef = useRef<HTMLDivElement>(null);
  // 模块被拖窄后列数会减少、卡片被迫换行，常规卡片（约 112px）两排就装不下；
  // 这里按容器实际宽度切到紧凑排版（约 91px），让同一块区域多容纳一排。
  const [compact, setCompact] = useState(false);
  useEffect(() => {
    const el = hostRef.current;
    if (!el) return;
    const sync = () => setCompact(el.clientWidth < 620);
    sync();
    const ro = new ResizeObserver(sync);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const slices = useMemo(
    () => [
      { label: '活站点', value: t?.groups_alive || 0, color: '#10b981' },
      { label: '账号', value: t?.accounts || 0, color: '#0ea5e9' },
      { label: '模型', value: t?.models || 0, color: '#8b5cf6' },
      { label: '出口', value: p?.alive || 0, color: '#06b6d4' },
      { label: '今日签到', value: ck?.ok_today || 0, color: '#f59e0b' },
    ],
    [t?.groups_alive, t?.accounts, t?.models, p?.alive, ck?.ok_today]
  );

  if (view !== 'detail') {
    return (
      <ModuleShell
        title="核心指标"
        sub="五项关键计数对比"
        bodyClass="p-3"
        onHide={() => onHide('kpi')}
        actions={<ViewModeSwitch mode={view} onChange={setView} modes={['detail', 'bar', 'column', 'donut']} />}
      >
        {view === 'bar' ? (
          <BarView rows={slices} fmt={fmtInt} />
        ) : view === 'column' ? (
          <ColumnView rows={slices} fmt={fmtInt} />
        ) : (
          <DonutView rows={slices} fmt={fmtInt} centerLabel="计数合计" centerValue={fmtCompact(slices.reduce((a, s) => a + s.value, 0))} />
        )}
      </ModuleShell>
    );
  }

  return (
    <div className="group/kpi relative h-full">
      {/* 形态切换器：明细态不占空间，鼠标移入才浮出 */}
      <div className="absolute right-1 top-1 z-10 opacity-0 transition group-hover/kpi:opacity-100">
        <ViewModeSwitch mode={view} onChange={setView} modes={['detail', 'bar', 'column', 'donut']} />
      </div>
      <div
        ref={hostRef}
        className={`grid h-full auto-rows-min content-start overflow-auto ${
          compact
            ? 'gap-2 grid-cols-[repeat(auto-fit,minmax(104px,1fr))]'
            : 'gap-3 grid-cols-[repeat(auto-fit,minmax(132px,1fr))]'
        }`}
      >
      <StatCard
        compact={compact}
        label="活跃站点"
        value={
          <>
            {fmtCompact(t?.groups_alive)}
            <span className="ml-1 text-[13px] font-medium text-muted">/ {fmtCompact(t?.groups)}</span>
          </>
        }
        hint={`启用 ${fmtCompact(t?.groups_enabled)} 站 · 存活率 ${siteRatio.toFixed(0)}%`}
        tone="green"
        icon={Server}
        onClick={() => onNavigate('groups')}
      />
      <StatCard
        compact={compact}
        label="托管账号"
        value={fmtCompact(t?.accounts)}
        hint="跨全部分组池自动轮换"
        tone="blue"
        icon={Users}
        onClick={() => onNavigate('accounts')}
      />
      <StatCard
        compact={compact}
        label="可用模型"
        value={fmtCompact(t?.models)}
        hint="支持多站点模糊别名路由"
        tone="violet"
        icon={Cpu}
        onClick={() => onNavigate('models')}
      />
      <StatCard
        compact={compact}
        label="代理出口"
        value={fmtCompact(p?.alive)}
        hint={`库存 ${fmtCompact(p?.total)} · 国内 ${fmtCompact(p?.cn)} 节点`}
        tone={(p?.alive || 0) > 0 ? 'green' : 'amber'}
        icon={Globe}
        onClick={() => onNavigate('pool')}
      />
      <StatCard
        compact={compact}
        label="今日签到"
        value={
          <>
            {fmtCompact(ck?.ok_today)}
            <span className="ml-1 text-[13px] font-medium text-muted">/ {fmtCompact(ck?.sites)}</span>
          </>
        }
        hint={
          ck?.running
            ? '正在后台分批执行签到…'
            : ckExtra && (ckExtra.normal_tokens || 0) > 0
              ? `普通约 ${fmtCompact(ckExtra.normal_tokens)} tok · 今日 +${fmtCompact(ck?.today_in)}`
              : `今日入账 ${fmtCompact(ck?.today_in)} · 异常 ${fmtInt(ck?.failing || 0)}`
        }
        tone={(ck?.failing || 0) > 0 ? 'amber' : 'violet'}
        icon={CalendarCheck}
        onClick={() => onNavigate('checkin')}
      />
      </div>
    </div>
  );
}
