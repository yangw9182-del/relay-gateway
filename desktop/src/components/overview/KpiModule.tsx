import { CalendarCheck, Cpu, Globe, Server, Users } from 'lucide-react';
import { useMemo } from 'react';
import { fmtCompact, fmtInt, pct } from '../../lib/format';
import { useModuleViewMode } from './InstanceContext';
import { StatCard } from '../Controls';
import { ModuleShell } from './ModuleShell';
import { BarView, ColumnView, DonutView, ViewModeSwitch } from './ModuleViews';
import { Num } from './CountUp';
import type { OverviewCtx } from './shared';

/** ② 核心指标：站点 / 账号 / 模型 / 出口 / 签到 */
export function KpiModule({ ctx }: { ctx: OverviewCtx }) {
  const { stats, ckExtra, onNavigate } = ctx;
  const [view, setView] = useModuleViewMode('kpi', 'detail');
  const t = stats?.totals;
  const p = stats?.pool;
  const ck = stats?.checkin;
  const siteRatio = pct(t?.groups_alive || 0, Math.max(1, t?.groups || 1));
  // 卡内密度交给容器查询（cqi），不再按 620px 二值切 compact：
  // 之前 ResizeObserver 在 620px 处把 minmax 从 132px 硬换成 104px，模块一拖就整排跳列，
  // 正是"像搭积木"的来源之一。现在一条 minmax(clamp(...)) 连续过渡。
  //
  // 2026-12-13：`auto-fit` 在默认 519px 宽下只能排出 **4 列**（下限 92px × 4 + 间距 = 489），
  // 第 5 张被折到第二行，而卡片高度只够一行 → 首屏 KPI 正文就带纵向滚动条、底部还留一大块空白。
  // 五项计数永远只有五张卡，列数不该由宽度决定：显式写死 5 列，密度交给
  // Overview.tsx 里的 `.kpi-grid` 容器查询（窄卡收图标/分母/说明，宽卡自然放大）。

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

  /** 大数字 + `/ 分母` 的小尾巴（分母也走数字动效，两个数字同步滑）。
   *  极窄卡片里分母会被 `.kpi-grid` 的容器查询收掉（见 Overview.tsx）。 */
  const ratio = (v?: number, total?: number) => (
    <>
      <Num value={v} fmt={fmtCompact} />
      <span className="rg-fluid-den ml-1 rg-t-lg font-medium text-muted">
        / <Num value={total} fmt={fmtCompact} className="rg-t-lg" />
      </span>
    </>
  );

  return (
    <ModuleShell
      title="核心指标"
      sub={view === 'detail' ? '五项关键计数' : '五项关键计数对比'}
      /* 非 detail 视图（条形/柱状/环形）用的是共享的 DonutView / BarView，
         圆环本身 clamp 到 104px、图例 106px，p-3 的 24px 内边距在当前
         卡高（h=10，正文 123px）里差 7px 会被顶出滚动条 —— 这里收到 p-2。
         改 padding 而不是改共享组件的圆环上限，是因为 DonutView 还被
         7 个模块 + 签到页复用，动它会影响那些高层足够的地方。

         §4.220：纵向 10/8 保持不变（上面那条高度预算仍然成立），只把
         **水平** 从 10/8 放到 12 —— 首页其余十二张卡的正文都是左右 12，
         只有这张是 10，同一列里正文左缘比上下邻卡缩进 2px，肉眼可见。
         `px-3 py-2.5` / `px-3 py-2` 拆开写就是为了这个：横向对齐、纵向不动。 */
      bodyClass={view === 'detail' ? 'px-3 py-2.5' : 'px-3 py-2'}
      actions={<ViewModeSwitch mode={view} onChange={setView} modes={['detail', 'bar', 'column', 'donut']} />}
    >
      {view === 'bar' ? (
        /* 条形视图只有 5 条、正文却只有 123px 高：BarView 默认的 18px 行高 +
           8px 行距算出来 178px，会多出 55px 滚动。加 kpi-bars 收紧行高行距
           （见 Overview.tsx 内联样式），不改编共享 BarView。 */
        <BarView rows={slices} fmt={fmtInt} className="kpi-bars" />
      ) : view === 'column' ? (
        <ColumnView rows={slices} fmt={fmtInt} />
      ) : view === 'donut' ? (
        <DonutView
          rows={slices}
          fmt={fmtInt}
          centerLabel="计数合计"
          centerValue={fmtCompact(slices.reduce((a, s) => a + s.value, 0))}
        />
      ) : (
        <div className="grid gap-2.5 kpi-grid">
          <StatCard
            label="活跃站点"
            value={ratio(t?.groups_alive, t?.groups)}
            hint={`启用 ${fmtCompact(t?.groups_enabled)} 站 · 存活率 ${siteRatio.toFixed(0)}%`}
            tone="green"
            icon={Server}
            aurora
            onClick={() => onNavigate('groups')}
          />
          <StatCard
            label="托管账号"
            value={<Num value={t?.accounts} fmt={fmtCompact} />}
            hint="跨全部分组池自动轮换"
            tone="blue"
            icon={Users}
            onClick={() => onNavigate('accounts')}
          />
          <StatCard
            label="可用模型"
            value={<Num value={t?.models} fmt={fmtCompact} />}
            hint="支持多站点模糊别名路由"
            tone="violet"
            icon={Cpu}
            onClick={() => onNavigate('models')}
          />
          <StatCard
            label="代理出口"
            value={<Num value={p?.alive} fmt={fmtCompact} />}
            hint={`库存 ${fmtCompact(p?.total)} · 国内 ${fmtCompact(p?.cn)} 节点`}
            tone={(p?.alive || 0) > 0 ? 'green' : 'amber'}
            icon={Globe}
            onClick={() => onNavigate('pool')}
          />
          <StatCard
            label="今日签到"
            value={ratio(ck?.ok_today, ck?.sites)}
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
      )}
    </ModuleShell>
  );
}
