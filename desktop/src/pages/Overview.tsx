import { useState } from 'react';
import {
  Activity,
  AlertTriangle,
  Bolt,
  CalendarCheck,
  CheckCircle2,
  ChevronRight,
  Coins,
  Cpu,
  Globe,
  Network,
  RefreshCw,
  Server,
  Shield,
  Terminal,
  Users,
} from 'lucide-react';
import {
  Area,
  AreaChart,
  CartesianGrid,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { fmtClock, fmtCompact, fmtHm, fmtInt, fmtMs, pct } from '../lib/format';
import type { CallItem, SeriesBucket, StatsResponse, ViewKey } from '../types';
import { AppleCheckbox, EmptyState, KvRow, Pill, SegmentedControl } from '../components/Controls';

function MetricTile({
  label,
  value,
  sub,
  tone,
  icon: Icon,
}: {
  label: string;
  value: string;
  sub: string;
  tone?: 'ok' | 'info' | 'warn' | 'bad' | 'purple';
  icon: typeof Activity;
}) {
  const icoCls =
    tone === 'ok'
      ? 'bg-[#34C759]/[0.14] text-[#1F9D3A] dark:bg-[#30D158]/[0.18] dark:text-[#30D158]'
      : tone === 'info'
        ? 'bg-[#007AFF]/[0.12] text-[#007AFF] dark:bg-[#0A84FF]/20 dark:text-[#0A84FF]'
        : tone === 'warn'
          ? 'bg-[#FF9500]/[0.14] text-[#C77700] dark:bg-[#FF9F0A]/[0.18] dark:text-[#FF9F0A]'
          : tone === 'bad'
            ? 'bg-[#FF3B30]/[0.12] text-[#D92D20] dark:bg-[#FF453A]/[0.18] dark:text-[#FF453A]'
            : tone === 'purple'
              ? 'bg-[#AF52DE]/[0.12] text-[#6E40C9] dark:bg-[#BF5AF2]/[0.18] dark:text-[#BF5AF2]'
              : 'bg-black/[0.06] text-[#515154] dark:bg-white/[0.09] dark:text-[#AEAEB2]';

  const valCls =
    tone === 'ok'
      ? 'text-[#1F9D3A] dark:text-[#30D158]'
      : tone === 'warn'
        ? 'text-[#C77700] dark:text-[#FF9F0A]'
        : tone === 'bad'
          ? 'text-[#D92D20] dark:text-[#FF453A]'
          : tone === 'purple'
            ? 'text-[#6E40C9] dark:text-[#BF5AF2]'
            : 'text-[#1D1D1F] dark:text-[#F5F5F7]';

  return (
    <div className="apple-card flex flex-col gap-2 px-4 py-3.5 transition-transform duration-150 hover:-translate-y-0.5">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[12px] font-medium text-[#86868B]">{label}</span>
        <span className={`grid h-7 w-7 place-items-center rounded-lg ${icoCls}`}>
          <Icon size={14.5} strokeWidth={1.9} />
        </span>
      </div>
      <div className={`text-[24px] font-bold leading-tight tracking-tight tabular-nums ${valCls}`}>
        {value}
      </div>
      <div className="truncate text-[11.5px] text-[#86868B]">{sub}</div>
    </div>
  );
}

export function CallsTable({ rows }: { rows: CallItem[] }) {
  if (!rows.length) {
    return <EmptyState title="还没有调用记录" desc="客户端首次请求后会实时显示在这里" />;
  }
  return (
    <table className="w-full border-collapse text-[12.5px]">
      <thead>
        <tr className="border-b border-black/[0.07] text-left text-[11px] font-semibold text-[#86868B] dark:border-white/[0.08]">
          <th className="sticky top-0 bg-white px-3.5 py-2.5 dark:bg-[#1C1C1E]">时间</th>
          <th className="sticky top-0 bg-white px-3.5 py-2.5 dark:bg-[#1C1C1E]">模型</th>
          <th className="sticky top-0 bg-white px-3.5 py-2.5 dark:bg-[#1C1C1E]">站点</th>
          <th className="sticky top-0 bg-white px-3.5 py-2.5 dark:bg-[#1C1C1E]">账号</th>
          <th className="sticky top-0 bg-white px-3.5 py-2.5 text-right dark:bg-[#1C1C1E]">耗时</th>
          <th className="sticky top-0 bg-white px-3.5 py-2.5 dark:bg-[#1C1C1E]">结果</th>
          <th className="sticky top-0 bg-white px-3.5 py-2.5 dark:bg-[#1C1C1E]">备注</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((c, idx) => (
          <tr
            key={`${c.ts}-${idx}`}
            className="border-b border-black/[0.05] transition hover:bg-black/[0.03] last:border-b-0 dark:border-white/[0.05] dark:hover:bg-white/[0.04]"
          >
            <td className="whitespace-nowrap px-3.5 py-2 font-mono text-[#6E6E73] dark:text-[#AEAEB2]">
              {fmtClock(c.ts)}
            </td>
            <td className="max-w-[160px] truncate px-3.5 py-2 font-mono font-semibold text-[#1D1D1F] dark:text-[#F5F5F7]">
              {c.model || '—'}
            </td>
            <td className="max-w-[120px] truncate px-3.5 py-2 text-[#6E6E73] dark:text-[#AEAEB2]">
              {c.gid || '—'}
            </td>
            <td className="max-w-[120px] truncate px-3.5 py-2 text-[#6E6E73] dark:text-[#AEAEB2]">
              {c.account || '—'}
            </td>
            <td className="whitespace-nowrap px-3.5 py-2 text-right font-mono tabular-nums">
              {fmtMs(c.ms)}
            </td>
            <td className="whitespace-nowrap px-3.5 py-2">
              <Pill tone={c.ok ? 'ok' : 'bad'}>{c.ok ? '成功' : '失败'}</Pill>
            </td>
            <td className="max-w-[180px] truncate px-3.5 py-2 text-[#86868B]">{c.note || ''}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export function OverviewPage({
  stats,
  series,
  seriesWin,
  onChangeSeriesWin,
  onNavigate,
  onAction,
}: {
  stats: StatsResponse | null;
  series: SeriesBucket[];
  seriesWin: '15' | '30' | '60';
  onChangeSeriesWin: (w: '15' | '30' | '60') => void;
  onNavigate: (v: ViewKey) => void;
  onAction: (act: 'reload' | 'fetch' | 'verify' | 'test' | 'rebind' | 'recheck') => void;
}) {
  const [onlyFail, setOnlyFail] = useState(false);

  const t = stats?.totals;
  const p = stats?.pool;
  const ck = stats?.checkin;
  const req = stats?.req;
  const okN = req?.ok || 0;
  const failN = req?.fail || 0;
  const totalReq = okN + failN;
  const rate = pct(okN, totalReq);

  const chartData = series.map((b) => ({
    time: fmtHm(b.ts),
    total: (b.ok || 0) + (b.fail || 0),
    ok: b.ok || 0,
    fail: b.fail || 0,
  }));

  const R = 42;
  const C = 2 * Math.PI * R;
  const dashOffset = totalReq > 0 ? C * (1 - rate / 100) : C;
  const ringStroke =
    totalReq === 0 ? '#007AFF' : rate >= 95 ? '#34C759' : rate >= 70 ? '#FF9500' : '#FF3B30';

  const calls = (stats?.calls || []).filter((c) => !onlyFail || !c.ok).slice(0, 24);
  const hotRoutes = [...(stats?.routes || [])]
    .sort((a, b) => (b.attempts || 0) - (a.attempts || 0))
    .slice(0, 8);
  const maxHot = Math.max(1, ...hotRoutes.map((r) => r.attempts || 0));

  const actions: { title: string; desc: string; icon: typeof Activity; run: () => void }[] = [
    { title: '重新加载配置', desc: '热重载 gateway_config.json', icon: RefreshCw, run: () => onAction('reload') },
    { title: '拉取新出口', desc: '从公开源补充代理节点', icon: Globe, run: () => onAction('fetch') },
    { title: '测速 300 节点', desc: '按延迟排序验证可用性', icon: Bolt, run: () => onAction('verify') },
    { title: '自动签到面板', desc: '查看入账并触发本轮签到', icon: CalendarCheck, run: () => onNavigate('checkin') },
    { title: '连通性自检', desc: '真实打一发请求查落点', icon: Terminal, run: () => onAction('test') },
    { title: '全部换新出口', desc: '解绑全部账号当前出口 IP', icon: Network, run: () => onAction('rebind') },
    { title: '重置冷却黑名单', desc: '清理失效与限流冷却状态', icon: Shield, run: () => onAction('recheck') },
    { title: '浏览可用模型', desc: '按活号数检索全池模型', icon: Cpu, run: () => onNavigate('models') },
  ];

  return (
    <div className="space-y-4">
      <div>
        <h1 className="text-[20px] font-bold tracking-tight text-[#1D1D1F] dark:text-[#F5F5F7]">
          运行概览
        </h1>
        <p className="text-[12px] text-[#86868B]">实时吞吐、健康度与多账号调度摘要</p>
      </div>

      {/* 4x2 Apple Bento KPI Grid */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <MetricTile
          label="活跃站点"
          value={fmtCompact(t?.groups_alive)}
          sub={`共 ${fmtCompact(t?.groups)} 站 · 已启用 ${fmtCompact(t?.groups_enabled)}`}
          tone="ok"
          icon={Server}
        />
        <MetricTile
          label="托管账号"
          value={fmtCompact(t?.accounts)}
          sub="跨全部上游站点"
          tone="info"
          icon={Users}
        />
        <MetricTile
          label="可用模型"
          value={fmtCompact(t?.models)}
          sub="全池自动去重"
          tone="info"
          icon={Cpu}
        />
        <MetricTile
          label="可用出口 IP"
          value={fmtCompact(p?.alive)}
          sub={`库存 ${fmtCompact(p?.total)} · 国内 ${fmtCompact(p?.cn)}`}
          tone={(p?.alive || 0) > 0 ? 'ok' : 'warn'}
          icon={Globe}
        />
        <MetricTile
          label="今日签到"
          value={fmtCompact(ck?.ok_today)}
          sub={ck?.running ? '正在分批执行…' : `覆盖 ${fmtCompact(ck?.sites)} 站`}
          tone="purple"
          icon={CalendarCheck}
        />
        <MetricTile
          label="今日入账"
          value={fmtCompact(ck?.today_in)}
          sub="按各站倍率折算"
          tone="purple"
          icon={Coins}
        />
        <MetricTile
          label="请求成功"
          value={fmtCompact(okN)}
          sub={totalReq > 0 ? `成功率 ${rate.toFixed(1)}%` : '尚无调用'}
          tone={okN > 0 ? 'ok' : undefined}
          icon={CheckCircle2}
        />
        <MetricTile
          label="请求失败"
          value={fmtCompact(failN)}
          sub="含上游错误与超时"
          tone={failN > 0 ? 'bad' : undefined}
          icon={AlertTriangle}
        />
      </div>

      {/* Charts Row */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-[1.62fr_1fr]">
        <div className="apple-card overflow-hidden">
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
            <div className="flex items-baseline gap-2">
              <h3 className="text-[14px] font-semibold">请求吞吐量</h3>
              <span className="text-[11.5px] text-[#86868B]">近 {seriesWin} 分钟</span>
            </div>
            <SegmentedControl
              value={seriesWin}
              onChange={onChangeSeriesWin}
              options={[
                { value: '15', label: '15 分' },
                { value: '30', label: '30 分' },
                { value: '60', label: '60 分' },
              ]}
            />
          </div>
          <div className="h-[188px] p-4">
            {!chartData.length ? (
              <EmptyState title="暂无流量采样" desc="收到客户端请求后每分钟记录一个时间桶" />
            ) : (
              <ResponsiveContainer width="100%" height="100%">
                <AreaChart data={chartData} margin={{ top: 6, right: 8, left: -18, bottom: 0 }}>
                  <defs>
                    <linearGradient id="rgDesktopArea" x1="0" y1="0" x2="0" y2="1">
                      <stop offset="0%" stopColor="#007AFF" stopOpacity={0.28} />
                      <stop offset="100%" stopColor="#007AFF" stopOpacity={0} />
                    </linearGradient>
                  </defs>
                  <CartesianGrid strokeDasharray="3 3" stroke="rgba(128,128,136,0.16)" vertical={false} />
                  <XAxis dataKey="time" tick={{ fontSize: 10, fill: '#86868B' }} axisLine={false} tickLine={false} />
                  <YAxis tick={{ fontSize: 10, fill: '#86868B' }} axisLine={false} tickLine={false} allowDecimals={false} />
                  <Tooltip
                    contentStyle={{
                      borderRadius: 10,
                      border: '1px solid rgba(128,128,136,0.2)',
                      backgroundColor: 'rgba(28,28,30,0.9)',
                      color: '#fff',
                      fontSize: 12,
                    }}
                  />
                  <Area
                    type="monotone"
                    dataKey="total"
                    name="总请求"
                    stroke="#007AFF"
                    strokeWidth={2.2}
                    fill="url(#rgDesktopArea)"
                  />
                </AreaChart>
              </ResponsiveContainer>
            )}
          </div>
        </div>

        <div className="apple-card flex flex-col overflow-hidden">
          <div className="flex items-baseline gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
            <h3 className="text-[14px] font-semibold">转发健康度</h3>
            <span className="text-[11.5px] text-[#86868B]">累计成功占比</span>
          </div>
          <div className="flex flex-1 items-center gap-5 px-5 py-4">
            <div className="relative h-28 w-28 shrink-0">
              <svg viewBox="0 0 104 104" className="h-full w-full">
                <circle
                  cx="52"
                  cy="52"
                  r={R}
                  fill="none"
                  stroke="rgba(120,120,128,0.16)"
                  strokeWidth="10"
                />
                <circle
                  cx="52"
                  cy="52"
                  r={R}
                  fill="none"
                  stroke={ringStroke}
                  strokeWidth="10"
                  strokeLinecap="round"
                  strokeDasharray={C.toFixed(1)}
                  strokeDashoffset={dashOffset.toFixed(1)}
                  transform="rotate(-90 52 52)"
                  className="transition-all duration-500"
                />
              </svg>
              <div className="absolute inset-0 grid place-items-center text-[18px] font-bold tracking-tight tabular-nums">
                {totalReq > 0 ? `${rate.toFixed(1)}%` : '—'}
              </div>
            </div>
            <div className="min-w-0 flex-1 space-y-2">
              <div className="flex items-center justify-between rounded-lg bg-black/[0.035] px-3 py-1.5 text-[12px] dark:bg-white/[0.05]">
                <span className="text-[#86868B]">成功响应</span>
                <b className="font-semibold text-[#1F9D3A] tabular-nums dark:text-[#30D158]">
                  {fmtCompact(okN)}
                </b>
              </div>
              <div className="flex items-center justify-between rounded-lg bg-black/[0.035] px-3 py-1.5 text-[12px] dark:bg-white/[0.05]">
                <span className="text-[#86868B]">上游失败</span>
                <b
                  className={`font-semibold tabular-nums ${
                    failN > 0 ? 'text-[#D92D20] dark:text-[#FF453A]' : ''
                  }`}
                >
                  {fmtCompact(failN)}
                </b>
              </div>
              <div className="flex items-center justify-between rounded-lg bg-black/[0.035] px-3 py-1.5 text-[12px] dark:bg-white/[0.05]">
                <span className="text-[#86868B]">最近请求</span>
                <b className="font-mono text-[11px] font-medium">
                  {req?.last_client_ts ? fmtClock(req.last_client_ts) : '尚无'}
                </b>
              </div>
            </div>
          </div>
        </div>
      </div>

      {/* Calls & Hot Models */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-[1.62fr_1fr]">
        <div className="apple-card overflow-hidden">
          <div className="flex items-center justify-between border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
            <div className="flex items-baseline gap-2">
              <h3 className="text-[14px] font-semibold">最近调用</h3>
              <span className="text-[11.5px] text-[#86868B]">实时滚动采样</span>
            </div>
            <AppleCheckbox checked={onlyFail} onChange={setOnlyFail} label="只看失败" />
          </div>
          <div className="max-h-[320px] overflow-auto">
            <CallsTable rows={calls} />
          </div>
        </div>

        <div className="apple-card overflow-hidden">
          <div className="flex items-baseline gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
            <h3 className="text-[14px] font-semibold">热门模型</h3>
            <span className="text-[11.5px] text-[#86868B]">按尝试次数排序</span>
          </div>
          <div className="p-4">
            {!hotRoutes.length ? (
              <EmptyState title="还没有模型调用" desc="发起对话请求后会统计热门模型分布" />
            ) : (
              <div className="space-y-3">
                {hotRoutes.map((r) => {
                  const okr = r.attempts > 0 ? pct(r.ok || 0, r.attempts) : 0;
                  return (
                    <div key={r.model} className="space-y-1">
                      <div className="flex items-baseline justify-between gap-2 text-[12px]">
                        <span className="truncate font-mono font-medium">{r.model}</span>
                        <span className="shrink-0 text-[#86868B] tabular-nums">
                          {fmtInt(r.attempts)} 次 · {okr.toFixed(0)}%
                        </span>
                      </div>
                      <div className="h-1.5 overflow-hidden rounded-full bg-black/[0.07] dark:bg-white/[0.09]">
                        <div
                          className="h-full rounded-full bg-gradient-to-r from-[#3294FF] to-[#007AFF]"
                          style={{ width: `${((r.attempts || 0) / maxHot) * 100}%` }}
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        </div>
      </div>

      {/* System Status & Quick Actions */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <div className="apple-card overflow-hidden">
          <div className="flex items-baseline justify-between border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
            <h3 className="text-[14px] font-semibold">运行状态</h3>
            <span className="text-[11.5px] text-[#86868B]">每 5 秒自动同步</span>
          </div>
          <div className="px-4 py-2">
            <KvRow label="转发内核" value={<span className="font-semibold">Rust · axum + reqwest</span>} />
            <KvRow label="启动时间" value={<span className="font-mono">{fmtClock(stats?.boot_ts)}</span>} />
            <KvRow label="监听地址" value={<span className="font-mono">{stats?.settings?.listen || '—'}</span>} />
            <KvRow label="账号池模式" value={<Pill tone="info">{stats?.settings?.balance_pool || '—'}</Pill>} />
            <KvRow
              label="通配兜底"
              value={stats?.settings?.wildcard_fallback ? <Pill tone="ok">已开启</Pill> : <Pill>已关闭</Pill>}
            />
            <KvRow label="代理范围" value={stats?.settings?.proxy_scope || '—'} />
            <KvRow
              label="签到覆盖"
              value={`${fmtInt(ck?.sites)} 站 · 状态 ${fmtInt(ck?.state_sites)} 条`}
            />
            <KvRow
              label="反复失败站"
              value={
                (ck?.failing || 0) > 0 ? (
                  <Pill tone="bad">{fmtInt(ck?.failing)}</Pill>
                ) : (
                  <Pill tone="ok">无异常</Pill>
                )
              }
            />
          </div>
        </div>

        <div className="apple-card overflow-hidden">
          <div className="flex items-baseline gap-2 border-b border-black/[0.06] px-4 py-3 dark:border-white/[0.07]">
            <h3 className="text-[14px] font-semibold">快捷操作</h3>
            <span className="text-[11.5px] text-[#86868B]">常用运维与自检入口</span>
          </div>
          <div className="grid grid-cols-1 gap-2 p-4 sm:grid-cols-2">
            {actions.map((a) => {
              const Icon = a.icon;
              return (
                <button
                  key={a.title}
                  type="button"
                  onClick={a.run}
                  className="flex items-center gap-2.5 rounded-xl border border-black/[0.06] bg-black/[0.025] px-3 py-2.5 text-left transition hover:bg-black/[0.055] active:scale-[0.985] dark:border-white/[0.07] dark:bg-white/[0.04] dark:hover:bg-white/[0.08]"
                >
                  <span className="grid h-7 w-7 shrink-0 place-items-center rounded-lg bg-[#007AFF]/[0.12] text-[#007AFF] dark:bg-[#0A84FF]/20 dark:text-[#0A84FF]">
                    <Icon size={14} />
                  </span>
                  <span className="min-w-0 flex-1">
                    <b className="block truncate text-[12.5px] font-semibold text-[#1D1D1F] dark:text-[#F5F5F7]">
                      {a.title}
                    </b>
                    <span className="block truncate text-[11px] text-[#86868B]">{a.desc}</span>
                  </span>
                  <ChevronRight size={14} className="shrink-0 text-[#86868B]/60" />
                </button>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}
