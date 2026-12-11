import { CalendarCheck, Cpu, Globe, Server, Users } from 'lucide-react';
import { fmtCompact, fmtInt, pct } from '../../lib/format';
import { StatCard } from '../Controls';
import type { OverviewCtx } from './shared';

/** ② 核心指标：站点 / 账号 / 模型 / 出口 / 签到 */
export function KpiModule({ ctx }: { ctx: OverviewCtx }) {
  const { stats, ckExtra, onNavigate } = ctx;
  const t = stats?.totals;
  const p = stats?.pool;
  const ck = stats?.checkin;
  const siteRatio = pct(t?.groups_alive || 0, Math.max(1, t?.groups || 1));

  return (
    <div className="grid h-full grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-5">
      <StatCard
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
        label="托管账号"
        value={fmtCompact(t?.accounts)}
        hint="跨全部分组池自动轮换"
        tone="blue"
        icon={Users}
        onClick={() => onNavigate('groups')}
      />
      <StatCard
        label="去重可用模型"
        value={fmtCompact(t?.models)}
        hint="支持多站点模糊别名路由"
        tone="violet"
        icon={Cpu}
        onClick={() => onNavigate('models')}
      />
      <StatCard
        label="可用代理出口"
        value={fmtCompact(p?.alive)}
        hint={`库存 ${fmtCompact(p?.total)} · 国内 ${fmtCompact(p?.cn)} 节点`}
        tone={(p?.alive || 0) > 0 ? 'green' : 'amber'}
        icon={Globe}
        onClick={() => onNavigate('pool')}
      />
      <StatCard
        label="今日自动签到"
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
  );
}
