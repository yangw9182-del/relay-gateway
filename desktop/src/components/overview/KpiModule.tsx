import { CalendarCheck, Cpu, Globe, Server, Users } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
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

  return (
    // auto-fit 让卡片按容器实际宽度决定列数：132px 一档能保证 719px 容器放得下 5 张
    // （5×132 + 4×12 = 708），更宽的窗口自动变 5~6 列，被拖窄时逐级降为 4/3/2/1 列，
    // 永远不会把数值挤出卡片。overflow-auto 兜底极端窄的情况。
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
  );
}
