import { useMemo } from 'react';
import { fmtCompact, pct } from '../../lib/format';
import { useModuleViewMode } from './InstanceContext';
import { Pill } from '../Controls';
import { ModuleShell } from './ModuleShell';
import { BarView, ColumnView, DonutView, ViewModeSwitch } from './ModuleViews';
import { Num } from './CountUp';
import type { OverviewCtx } from './shared';

/** ⑤ 健康度与出口分布：成功率环形 + 地区 Top 5 */
export function HealthModule({ ctx }: { ctx: OverviewCtx }) {
  const { stats, onNavigate } = ctx;
  const [mode, setMode] = useModuleViewMode('health', 'bar');
  const t = stats?.totals;
  const p = stats?.pool;
  const ck = stats?.checkin;
  const req = stats?.req;
  const okN = req?.ok || 0;
  const failN = req?.fail || 0;
  const totalReq = okN + failN;
  const rate = pct(okN, totalReq);
  const siteRatio = pct(t?.groups_alive || 0, Math.max(1, t?.groups || 1));

  const R = 36;
  const C = 2 * Math.PI * R;
  const healthScore = totalReq > 0 ? rate : siteRatio;
  const dashOffset = C * (1 - Math.min(100, healthScore) / 100);
  const ringStroke = healthScore >= 85 ? '#10b981' : healthScore >= 55 ? '#f59e0b' : '#ef4444';

  const countries = useMemo(() => (p?.countries || []).slice(0, 5), [p?.countries]);
  const maxCountry = Math.max(1, ...countries.map((c) => c.n || 0));
  const countrySlices = useMemo(
    () => countries.map((c) => ({ label: c.code || '??', value: c.n || 0 })),
    [countries]
  );
  const regionPalette = ['#0ea5e9', '#6366f1', '#8b5cf6', '#06b6d4', '#10b981'];

  return (
    <ModuleShell
      title="健康度与出口分布"
      sub={totalReq > 0 ? '基于实时调用成功率' : '基于站池存活与出口地域'}
      /* §4.220：`p-4` → `p-3`。这张卡的内容是弹性图表 + justify-between，
         纵向从 16 收到 12 只会让图表更高一点，不会有溢出风险；横向与
         首页其余卡统一到 12，左右缘才能和上下邻卡对齐。 */
      bodyClass="flex h-full flex-col justify-between gap-3 p-3"
      actions={
        <>
          <ViewModeSwitch mode={mode} onChange={setMode} modes={['bar', 'column', 'donut']} />
          <Pill tone={healthScore >= 85 ? 'ok' : healthScore >= 55 ? 'warn' : 'bad'}>
            {totalReq > 0 ? `成功 ${rate.toFixed(1)}%` : `站点 ${siteRatio.toFixed(0)}%`}
          </Pill>
        </>
      }
    >
      {/* 环形图与右侧设置栏的宽度都跟卡片走：卡片窄到 256px 时仍能挤在同一行，
          不会因为 80+132+间距 > 正文宽度而折成两行、把下面的地区榜顶出滚动条。 */}
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <div className="relative h-[clamp(52px,21cqi,80px)] w-[clamp(52px,21cqi,80px)] shrink-0">
          {/* §4.202：环只画弧，真正的信息在下面那个覆盖层里（87% + 成功率），
              读屏本来就能读到 —— 环标 aria-hidden，别再多念一句「图形」。 */}
          <svg aria-hidden viewBox="0 0 90 90" className="h-full w-full -rotate-90">
            <circle cx={45} cy={45} r={R} fill="none" stroke="rgba(128,128,145,0.16)" strokeWidth={7.5} />
            <circle
              cx={45}
              cy={45}
              r={R}
              fill="none"
              stroke={ringStroke}
              strokeWidth={7.5}
              strokeLinecap="round"
              strokeDasharray={C}
              strokeDashoffset={dashOffset}
            />
          </svg>
          <div className="absolute inset-0 flex flex-col items-center justify-center">
            <b className="rg-t-h font-bold tracking-tight tabular-nums text-ink">
              <Num value={healthScore} fmt={(v) => v.toFixed(0)} suffix="%" />
            </b>
            <span className="rg-t-xs text-muted">{totalReq > 0 ? '成功率' : '活站率'}</span>
          </div>
        </div>

        {/* §4.176：卡片被拖到 minW（4 列 = 189px 卡宽）时，环形图占 52px、
            min-w 把文字列锁在 87px，右侧值（「已启用」「无异常」）再吃掉 17~32px，
            标签实际只剩 48px —— 「通配模型兜底」「异常签到站点」(63px) 被截 15px。
            收成四字（42px）后全宽零截断；词根保留，读起来仍然是同一个开关和同一个计数。 */}
        <div className="min-w-[clamp(86px,42cqi,132px)] flex-1 space-y-1.5 rg-t-md">
          <div className="flex items-center justify-between gap-2">
            <span className="truncate text-muted">通配兜底</span>
            <span className="shrink-0 whitespace-nowrap font-medium text-ink">
              {stats?.settings?.wildcard_fallback ? '已启用' : '已关闭'}
            </span>
          </div>
          <div className="flex items-center justify-between gap-2">
            <span className="truncate text-muted">代理作用域</span>
            <span className="shrink-0 whitespace-nowrap font-mono font-medium text-ink">{stats?.settings?.proxy_scope || 'all'}</span>
          </div>
          <div className="flex items-center justify-between gap-2">
            <span className="truncate text-muted">签到异常</span>
            <span
              className={`shrink-0 whitespace-nowrap font-semibold tabular-nums ${
                (ck?.failing || 0) > 0
                  ? 'text-rose-700 dark:text-rose-400'
                  : 'text-emerald-700 dark:text-emerald-400'
              }`}
            >
              {(ck?.failing || 0) > 0 ? `${ck?.failing} 站` : '无异常'}
            </span>
          </div>
        </div>
      </div>

      <div className="space-y-2 border-t border-hairline/60 pt-3">
        <div className="flex items-center justify-between rg-t-sm font-semibold text-muted">
          <span>活跃代理地区 Top 5</span>
          <button
            type="button"
            onClick={() => onNavigate('pool')}
            /* §4.215：15px 高 —— 全站最矮的交互控件之一（卡片内的小标题行），
               命中区纵向撑到 24px，视觉不变。 */
            className="rg-hit24 text-sky-600 underline decoration-transparent transition-colors duration-150 hover:decoration-current dark:text-sky-400"
          >
            管理出口 →
          </button>
        </div>
        {countries.length === 0 ? (
          <p className="rg-t-md text-muted">
            当前共 <Num value={p?.alive} fmt={fmtCompact} /> 个可用节点（国内{' '}
            <Num value={p?.cn} fmt={fmtCompact} /> · 海外 <Num value={p?.foreign} fmt={fmtCompact} />）
          </p>
        ) : mode === 'donut' ? (
          <DonutView
            rows={countrySlices}
            fmt={fmtCompact}
            centerLabel="可用节点"
            centerValue={fmtCompact(p?.alive)}
            palette={regionPalette}
          />
        ) : mode === 'column' ? (
          <ColumnView rows={countrySlices} fmt={fmtCompact} palette={regionPalette} />
        ) : (
          countries.map((c) => (
            <div key={c.code || 'unknown'} className="flex items-center gap-2 rg-t-md">
              <span className="min-w-[clamp(1.6rem,7cqi,2rem)] shrink-0 font-mono font-semibold text-ink">{c.code || '??'}</span>
              <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-elevated">
                <div
                  className="h-full rounded-full bg-gradient-to-r from-sky-500 to-indigo-500"
                  style={{ width: `${Math.max(4, ((c.n || 0) / maxCountry) * 100)}%` }}
                />
              </div>
              <span className="min-w-[2.5rem] shrink-0 text-right font-mono tabular-nums text-muted">
                <Num value={c.n} fmt={fmtCompact} />
              </span>
            </div>
          ))
        )}
      </div>
    </ModuleShell>
  );
}
