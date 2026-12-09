import { Fragment, useEffect, useMemo, useState } from 'react';
import {
  Activity,
  Bolt,
  CalendarCheck,
  Check,
  ChevronRight,
  Coins,
  Copy,
  Cpu,
  Globe,
  KeyRound,
  Network,
  RefreshCw,
  Server,
  Shield,
  Terminal,
  Users,
  Zap,
} from 'lucide-react';
import {
  Area,
  AreaChart,
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { api, getEntryKey } from '../lib/api';
import { fmtClock, fmtCompact, fmtHm, fmtInt, fmtMs, pct } from '../lib/format';
import type { CallItem, CheckinStatusResponse, GroupRow, SeriesBucket, StatsResponse, ViewKey } from '../types';
import { AppleCheckbox, EmptyState, KvRow, Pill, SegmentedControl, StatCard } from '../components/Controls';

const PROTO_LABELS: Record<string, string> = {
  'openai-chat': 'Chat',
  chat: 'Chat',
  'openai-responses': 'Resp',
  responses: 'Resp',
  'anthropic-messages': 'Claude',
  anthropic: 'Claude',
  'google-gemini': 'Gemini',
  gemini: 'Gemini',
  'openai-completions': 'Comp',
  completions: 'Comp',
};

const ERR_KIND_LABELS: Record<string, string> = {
  rate: '限流',
  auth: '鉴权',
  balance: '无额度',
  no_balance: '无额度',
  net: '网络',
  upstream: '上游',
  risk: '风控',
  unavailable: '无可用号',
};

function fmtProxyShort(proxy?: string) {
  if (!proxy) return '';
  if (proxy === 'direct') return '直连';
  if (proxy === 'cli') return 'CLI';
  return proxy.replace(/^https?:\/\//i, '').replace(/^socks5h?:\/\//i, 's5:');
}

export function CallsTable({
  rows,
  compact = false,
  onInspectSite,
}: {
  rows: CallItem[];
  compact?: boolean;
  onInspectSite?: (gid: string) => void;
}) {
  const [expandedKey, setExpandedKey] = useState<string | null>(null);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  if (!rows.length) {
    return <EmptyState title="还没有调用记录" desc="向本地网关发起任意对话请求后会实时展示在这里" />;
  }

  return (
    <table className="w-full border-collapse text-[12px]">
      <thead>
        <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
          <th className="sticky top-0 z-10 bg-surface px-3 py-2">时间 / 通道</th>
          <th className="sticky top-0 z-10 bg-surface px-3 py-2">模型</th>
          <th className="sticky top-0 z-10 bg-surface px-3 py-2">站点 / 账号 / 出口</th>
          <th className="sticky top-0 z-10 bg-surface px-3 py-2 text-right">耗时 / Token</th>
          <th className="sticky top-0 z-10 bg-surface px-3 py-2">结果 / 诊断</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((c, idx) => {
          const rowKey = `${c.ts}-${c.gid}-${c.account}-${idx}`;
          const expanded = expandedKey === rowKey;
          const proto = c.protocol ? PROTO_LABELS[c.protocol] || c.protocol : '';
          const reqM = c.req_model || c.model || '—';
          const mappedDiff = c.real_model && c.real_model !== reqM;
          const pt = c.prompt_tokens || 0;
          const ct = c.completion_tokens || 0;
          const cached = c.cached_tokens || 0;
          const hasTokens = pt > 0 || ct > 0;
          const statusCode = c.status || (c.ok ? 200 : 0);
          const ek = c.err_kind ? ERR_KIND_LABELS[c.err_kind] || c.err_kind : '';
          const isPseudo = c.note?.includes('pseudo');
          const pShort = fmtProxyShort(c.proxy);

          return (
            <Fragment key={rowKey}>
              <tr
                onClick={() => setExpandedKey(expanded ? null : rowKey)}
                className={`cursor-pointer border-b border-hairline/45 transition last:border-b-0 hover:bg-elevated/70 ${
                  expanded ? 'bg-elevated/60' : ''
                }`}
              >
                <td className="whitespace-nowrap px-3 py-2 align-top">
                  <div className="font-mono text-[11.5px] text-ink">{fmtClock(c.ts)}</div>
                  <div className="mt-0.5 flex items-center gap-1">
                    {proto && (
                      <span className="rounded bg-sky-500/12 px-1 py-0.2 font-mono text-[10px] font-semibold text-sky-600 dark:text-sky-400">
                        {proto}
                      </span>
                    )}
                    <span
                      className={`rounded px-1 py-0.2 font-mono text-[10px] ${
                        isPseudo
                          ? 'bg-violet-500/12 text-violet-600 dark:text-violet-400'
                          : c.stream
                            ? 'bg-emerald-500/12 text-emerald-600 dark:text-emerald-400'
                            : 'bg-black/[0.05] text-muted dark:bg-white/[0.06]'
                      }`}
                    >
                      {isPseudo ? '伪流' : c.stream ? 'SSE' : 'JSON'}
                    </span>
                  </div>
                </td>

                <td className="max-w-[175px] px-3 py-2 align-top">
                  <div className="truncate font-mono text-[12px] font-semibold text-ink" title={reqM}>
                    {reqM}
                  </div>
                  {mappedDiff && (
                    <div className="truncate font-mono text-[10.5px] text-muted" title={`上游真实模型: ${c.real_model}`}>
                      ↳ {c.real_model}
                    </div>
                  )}
                </td>

                <td className="max-w-[190px] px-3 py-2 align-top">
                  <div className="flex items-center gap-1">
                    {onInspectSite && c.gid && !['auto'].includes(c.gid) ? (
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          onInspectSite(c.gid);
                        }}
                        className="truncate font-medium text-sky-600 hover:underline dark:text-sky-400"
                        title={`查看站 ${c.gid}`}
                      >
                        {c.gid}
                      </button>
                    ) : (
                      <span className="truncate font-medium text-ink">{c.gid || '—'}</span>
                    )}
                    {(c.attempt || 1) > 1 && (
                      <span className="shrink-0 rounded bg-amber-500/15 px-1 font-mono text-[10px] text-amber-600 dark:text-amber-400">
                        #{c.attempt}
                      </span>
                    )}
                  </div>
                  <div className="mt-0.5 flex items-center gap-1.5 text-[10.5px] text-muted">
                    <span className="truncate">{c.account || '—'}</span>
                    {pShort && (
                      <span className="shrink-0 rounded border border-hairline/70 px-1 font-mono text-[9.5px]">
                        {pShort}
                      </span>
                    )}
                  </div>
                </td>

                <td className="whitespace-nowrap px-3 py-2 text-right align-top font-mono tabular-nums">
                  <div className="text-[12px] font-semibold text-ink">{fmtMs(c.ms)}</div>
                  {c.stream && (c.ttft_ms || 0) > 0 && c.ttft_ms !== c.ms ? (
                    <div className="text-[10px] text-sky-500">TTFT {fmtMs(c.ttft_ms)}</div>
                  ) : hasTokens ? (
                    <div className="text-[10px] text-muted">
                      ↑{fmtCompact(pt)} ↓{fmtCompact(ct)}
                      {cached > 0 ? ` ⚡${fmtCompact(cached)}` : ''}
                    </div>
                  ) : null}
                </td>

                <td className={`${compact ? 'max-w-[165px]' : 'max-w-[260px]'} px-3 py-2 align-top`}>
                  <div className="flex items-center gap-1">
                    <Pill tone={c.ok ? 'ok' : 'bad'}>
                      {statusCode > 0 ? `${statusCode} ` : ''}
                      {c.ok ? '成功' : ek || '失败'}
                    </Pill>
                    {c.client_key && c.client_key !== 'root' && !compact && (
                      <span className="truncate rounded border border-hairline/70 px-1 font-mono text-[10px] text-muted">
                        {c.client_key}
                      </span>
                    )}
                  </div>
                  {c.note && (
                    <div className="mt-0.5 truncate text-[10.5px] text-muted" title={c.note}>
                      {c.note}
                    </div>
                  )}
                </td>
              </tr>
              {expanded && (
                <tr className="border-b border-hairline/60 bg-elevated/85">
                  <td colSpan={5} className="px-3.5 py-2.5 text-[11.5px]">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex flex-wrap items-center gap-x-4 gap-y-1 font-mono text-[11px] text-muted">
                        <span>
                          密钥: <b className="text-ink">{c.client_key || 'root'}</b>
                        </span>
                        <span>
                          路由: <b className="text-ink">{reqM}</b>
                          {c.real_model ? ` → ${c.real_model}` : ''}
                        </span>
                        <span>
                          出口: <b className="text-ink">{c.proxy || '—'}</b>
                        </span>
                        <span>
                          耗时: <b className="text-ink">{fmtMs(c.ms)}</b>
                          {(c.ttft_ms || 0) > 0 ? ` (TTFT ${fmtMs(c.ttft_ms)})` : ''}
                        </span>
                        <span>
                          Token: <b className="text-ink">{pt}</b> in / <b className="text-ink">{ct}</b> out
                          {cached > 0 ? ` / ${cached} cached` : ''}
                        </span>
                      </div>
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          void navigator.clipboard?.writeText(JSON.stringify(c, null, 2));
                          setCopiedKey(rowKey);
                          setTimeout(() => setCopiedKey(null), 1500);
                        }}
                        className="btn-apple-secondary px-2 py-0.5 text-[10.5px]"
                      >
                        {copiedKey === rowKey ? <Check size={11} className="text-emerald-500" /> : <Copy size={11} />}
                        {copiedKey === rowKey ? '已复制' : '复制诊断 JSON'}
                      </button>
                    </div>
                    {c.note && (
                      <div className="mt-1.5 rounded-lg border border-hairline/60 bg-surface px-2.5 py-1.5 font-mono text-[11px] text-ink">
                        {c.note}
                      </div>
                    )}
                  </td>
                </tr>
              )}
            </Fragment>
          );
        })}
      </tbody>
    </table>
  );
}

const TIER_META: Record<string, { label: string; color: string }> = {
  fast: { label: '快速 Fast', color: '#10b981' },
  normal: { label: '普通 Normal', color: '#0ea5e9' },
  slow: { label: '慢速 Slow', color: '#f59e0b' },
  none: { label: '未分级', color: '#71717a' },
};

export function OverviewPage({
  stats,
  ready,
  listen,
  series,
  seriesWin,
  onChangeSeriesWin,
  onNavigate,
  onInspect,
  onAction,
  onToast,
}: {
  stats: StatsResponse | null;
  ready: boolean;
  listen: string;
  series: SeriesBucket[];
  seriesWin: '15' | '30' | '60';
  onChangeSeriesWin: (w: '15' | '30' | '60') => void;
  onNavigate: (v: ViewKey) => void;
  onInspect: (gid: string) => void;
  onAction: (act: 'reload' | 'fetch' | 'verify' | 'test' | 'rebind' | 'recheck' | 'checkin') => void;
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
}) {
  const [groups, setGroups] = useState<GroupRow[]>([]);
  const [ckExtra, setCkExtra] = useState<CheckinStatusResponse | null>(null);
  const [chartMode, setChartMode] = useState<'auto' | 'tiers' | 'traffic'>('auto');
  const [onlyFail, setOnlyFail] = useState(false);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  useEffect(() => {
    if (!ready) return;
    const pull = () => {
      void api<{ data: GroupRow[] }>('/api/groups?limit=300')
        .then((d) => setGroups(d.data || []))
        .catch(() => {});
      void api<CheckinStatusResponse>('/api/checkin/status')
        .then((d) => setCkExtra(d))
        .catch(() => {});
    };
    pull();
    const id = setInterval(() => {
      if (!document.hidden) pull();
    }, 30000);
    return () => clearInterval(id);
  }, [ready]);

  const t = stats?.totals;
  const p = stats?.pool;
  const ck = stats?.checkin;
  const req = stats?.req;
  const okN = req?.ok || 0;
  const failN = req?.fail || 0;
  const totalReq = okN + failN;
  const rate = pct(okN, totalReq);

  const activeChartTab =
    chartMode === 'auto' ? (series.length > 0 && totalReq > 0 ? 'traffic' : 'tiers') : chartMode;

  const tierChartData = useMemo(() => {
    const acc = new Map<string, { tier: string; name: string; sites: number; aliveAccounts: number; color: string }>();
    for (const k of ['fast', 'normal', 'slow', 'none']) {
      acc.set(k, {
        tier: k,
        name: TIER_META[k].label,
        sites: 0,
        aliveAccounts: 0,
        color: TIER_META[k].color,
      });
    }
    for (const g of groups) {
      const k = g.tier && TIER_META[g.tier] ? g.tier : 'none';
      const row = acc.get(k)!;
      row.sites += 1;
      row.aliveAccounts += g.alive || 0;
    }
    return [...acc.values()];
  }, [groups]);

  const topFastSites = useMemo(
    () =>
      [...groups]
        .filter((g) => g.enabled && g.alive > 0)
        .sort((a, b) => {
          const score = (x: GroupRow) => (x.tier === 'fast' ? 3 : x.tier === 'normal' ? 2 : 1);
          const sd = score(b) - score(a);
          if (sd !== 0) return sd;
          return (b.alive || 0) - (a.alive || 0);
        })
        .slice(0, 6),
    [groups]
  );

  const trafficData = series.map((b) => ({
    time: fmtHm(b.ts),
    total: (b.ok || 0) + (b.fail || 0),
    ok: b.ok || 0,
    fail: b.fail || 0,
  }));

  const countries = useMemo(() => (p?.countries || []).slice(0, 5), [p?.countries]);
  const maxCountry = Math.max(1, ...countries.map((c) => c.n || 0));

  const R = 36;
  const C = 2 * Math.PI * R;
  const healthScore = totalReq > 0 ? rate : pct(t?.groups_alive || 0, Math.max(1, t?.groups || 1));
  const dashOffset = C * (1 - Math.min(100, healthScore) / 100);
  const ringStroke =
    healthScore >= 85 ? '#10b981' : healthScore >= 55 ? '#f59e0b' : '#ef4444';

  const allCalls = stats?.calls || [];
  const calls = allCalls.filter((c) => !onlyFail || !c.ok).slice(0, 20);
  const recentOk = allCalls.filter((c) => c.ok).length;
  const recentFail = allCalls.length - recentOk;
  const recentAvgMs = allCalls.length
    ? Math.round(allCalls.reduce((acc, c) => acc + (c.ms || 0), 0) / allCalls.length)
    : 0;
  const hotRoutes = [...(stats?.routes || [])]
    .sort((a, b) => (b.attempts || 0) - (a.attempts || 0))
    .slice(0, 6);
  const maxHot = Math.max(1, ...hotRoutes.map((r) => r.attempts || 0));

  const baseEndpoint = `http://${listen || '127.0.0.1:8788'}/v1`;
  const entryKey = getEntryKey();
  const maskedEntryKey = entryKey
    ? entryKey.length > 10
      ? `${entryKey.slice(0, 6)}••${entryKey.slice(-4)}`
      : `${entryKey.slice(0, 3)}•••`
    : '';
  const curlSnippet = `curl ${baseEndpoint}/chat/completions \\\n  -H "Content-Type: application/json" \\\n  ${entryKey ? `-H "Authorization: Bearer ${entryKey}" \\\n  ` : ''}-d '{"model":"glm-flash","messages":[{"role":"user","content":"hi"}]}'`;
  const stRes = stats?.selftest;

  const copyItem = (id: string, text: string, label: string) => {
    void navigator.clipboard.writeText(text).then(
      () => {
        setCopiedKey(id);
        onToast(`${label}已复制`);
        setTimeout(() => setCopiedKey(null), 1600);
      },
      () => onToast('复制失败', 'bad')
    );
  };

  const quickOps: { title: string; desc: string; icon: typeof Activity; run: () => void }[] = [
    { title: '一键签到', desc: '查看入账并立即触发签到', icon: CalendarCheck, run: () => onNavigate('checkin') },
    { title: '测速出口', desc: '对 300 个代理节点测速', icon: Bolt, run: () => onAction('verify') },
    { title: '热重载配置', desc: '刷新 gateway_config.json', icon: RefreshCw, run: () => onAction('reload') },
    { title: '在线试调', desc: '发送测试消息检查路由', icon: Terminal, run: () => onAction('test') },
    { title: '拉取新出口', desc: '从节点源同步新代理 IP', icon: Globe, run: () => onAction('fetch') },
    { title: '全部换绑', desc: '清空账号当前绑定出口', icon: Network, run: () => onAction('rebind') },
  ];

  const siteRatio = pct(t?.groups_alive || 0, Math.max(1, t?.groups || 1));

  return (
    <div className="space-y-4">
      {/* Hero Gateway Control Deck */}
      <div className="apple-card relative overflow-hidden p-4 sm:p-5">
        <div className="pointer-events-none absolute -right-14 -top-14 h-44 w-44 rounded-full bg-sky-500/10 blur-2xl" />
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="min-w-0 space-y-1.5">
            <div className="flex flex-wrap items-center gap-2">
              <h1 className="text-[20px] font-bold tracking-tight text-ink">控制总览</h1>
              <Pill tone={stats ? 'ok' : 'warn'}>
                <span className={`h-1.5 w-1.5 rounded-full ${stats ? 'bg-emerald-500' : 'bg-amber-500 animate-pulse'}`} />
                {stats ? '服务运行中' : '等待连接'}
              </Pill>
              <Pill tone="info">{stats?.settings?.balance_pool || 'round-robin'}</Pill>
              {stRes && (
                <Pill tone={stRes.ok ? 'ok' : 'bad'}>
                  {stRes.ok ? `自检正常 · ${fmtMs(stRes.ms)}` : `自检异常 HTTP ${stRes.status}`}
                </Pill>
              )}
            </div>
            <div className="flex flex-wrap items-center gap-2 text-[12px] text-muted">
              <span>接入 URL</span>
              <button
                type="button"
                onClick={() => copyItem('endpoint', baseEndpoint, '接口地址')}
                className="inline-flex items-center gap-1.5 rounded-md border border-hairline/80 bg-elevated/80 px-2 py-0.5 font-mono text-[11.5px] text-ink transition hover:border-sky-400/60"
              >
                {baseEndpoint}
                {copiedKey === 'endpoint' ? (
                  <Check size={11.5} className="text-emerald-500" />
                ) : (
                  <Copy size={11} className="text-muted" />
                )}
              </button>
              <span className="opacity-40">•</span>
              <span>入口 KEY</span>
              {entryKey ? (
                <button
                  type="button"
                  onClick={() => copyItem('entrykey', entryKey, '入口密钥 KEY')}
                  title="点击复制完整入口密钥"
                  className="inline-flex items-center gap-1.5 rounded-md border border-hairline/80 bg-elevated/80 px-2 py-0.5 font-mono text-[11.5px] text-ink transition hover:border-sky-400/60"
                >
                  <KeyRound size={11} className="text-sky-500" />
                  {maskedEntryKey}
                  {copiedKey === 'entrykey' ? (
                    <Check size={11.5} className="text-emerald-500" />
                  ) : (
                    <Copy size={11} className="text-muted" />
                  )}
                </button>
              ) : (
                <span className="rounded-md border border-hairline/60 bg-elevated/50 px-2 py-0.5 text-[11px] text-muted">
                  无密码直连（免 Bearer）
                </span>
              )}
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => onAction('test')}
              className="btn-apple-secondary"
              title="发送一发测试请求验证当前路由与上游连通性"
            >
              <Zap size={14} className="text-sky-500" />
              快速自检
            </button>
            <button
              type="button"
              onClick={() => onAction('verify')}
              className="btn-apple-secondary"
            >
              <Bolt size={14} className="text-amber-500" />
              测速出口池
            </button>
            <button
              type="button"
              onClick={() => onAction('reload')}
              className="btn-apple-secondary"
            >
              <RefreshCw size={14} />
              热重载
            </button>
            <button
              type="button"
              onClick={() => onNavigate('checkin')}
              className="btn-apple-primary"
            >
              <CalendarCheck size={14} />
              打开签到中心
            </button>
          </div>
        </div>
      </div>

      {/* 5-Column Bento KPI Strip (TraeWorkAssistant StatCard Aesthetic) */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-5">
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

      {/* Middle Bento Visualization Row — Always Richly Populated */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-[1.45fr_1fr]">
        <div className="apple-card overflow-hidden">
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-hairline/70 px-4 py-3">
            <div>
              <h3 className="text-[14px] font-semibold text-ink">
                {activeChartTab === 'tiers' ? '站点分级与活号分布' : `请求吞吐趋势 · 近 ${seriesWin} 分钟`}
              </h3>
              <p className="text-[11.5px] text-muted">
                {activeChartTab === 'tiers'
                  ? `已采样 ${fmtInt(groups.length)} 个配置站点 · 按响应等级汇总`
                  : `累计成功 ${fmtInt(okN)} · 失败 ${fmtInt(failN)}`}
              </p>
            </div>
            <div className="flex items-center gap-2">
              {activeChartTab === 'traffic' && (
                <SegmentedControl
                  value={seriesWin}
                  onChange={onChangeSeriesWin}
                  options={[
                    { value: '15', label: '15m' },
                    { value: '30', label: '30m' },
                    { value: '60', label: '60m' },
                  ]}
                />
              )}
              <SegmentedControl
                value={activeChartTab}
                onChange={(v) => setChartMode(v)}
                options={[
                  { value: 'tiers', label: '站点分布' },
                  { value: 'traffic', label: '流量趋势' },
                ]}
              />
            </div>
          </div>

          <div className="h-[220px] p-4">
            {activeChartTab === 'tiers' ? (
              <ResponsiveContainer width="100%" height="100%">
                <BarChart data={tierChartData} margin={{ top: 8, right: 12, left: -12, bottom: 0 }} barCategoryGap="28%">
                  <CartesianGrid strokeDasharray="3 3" stroke="rgba(128,128,145,0.16)" vertical={false} />
                  <XAxis dataKey="name" tick={{ fontSize: 11.5, fill: 'rgb(var(--c-muted))' }} axisLine={false} tickLine={false} />
                  <YAxis tick={{ fontSize: 11, fill: 'rgb(var(--c-muted))' }} axisLine={false} tickLine={false} allowDecimals={false} />
                  <Tooltip
                    cursor={{ fill: 'rgba(128,128,145,0.08)' }}
                    contentStyle={{
                      borderRadius: 12,
                      border: '1px solid rgb(var(--c-border))',
                      backgroundColor: 'rgb(var(--c-surface))',
                      color: 'rgb(var(--c-ink))',
                      fontSize: 12,
                      boxShadow: '0 8px 24px rgba(0,0,0,0.12)',
                    }}
                    formatter={(val: any, name: any) => [
                      fmtInt(Number(val)),
                      name === 'sites' ? '配置站点数' : '活跃账号数',
                    ]}
                  />
                  <Bar dataKey="sites" name="sites" radius={[6, 6, 0, 0]} maxBarSize={42} isAnimationActive={false}>
                    {tierChartData.map((entry) => (
                      <Cell key={entry.tier} fill={entry.color} fillOpacity={0.9} />
                    ))}
                  </Bar>
                  <Bar dataKey="aliveAccounts" name="aliveAccounts" radius={[6, 6, 0, 0]} maxBarSize={42} fill="#6366f1" fillOpacity={0.45} isAnimationActive={false} />
                </BarChart>
              </ResponsiveContainer>
            ) : !trafficData.length ? (
              <EmptyState
                title="当前窗口尚无流量记录"
                desc="发起首次聊天补全请求后，这里会按分钟绘制成功/失败曲线"
                action={
                  <button
                    type="button"
                    className="btn-apple-secondary text-[11.5px]"
                    onClick={() => setChartMode('tiers')}
                  >
                    查看站点分级图
                  </button>
                }
              />
            ) : (
              <ResponsiveContainer width="100%" height="100%">
                <AreaChart data={trafficData} margin={{ top: 6, right: 8, left: -18, bottom: 0 }}>
                  <defs>
                    <linearGradient id="rgDesktopArea" x1="0" y1="0" x2="0" y2="1">
                      <stop offset="0%" stopColor="#0ea5e9" stopOpacity={0.32} />
                      <stop offset="100%" stopColor="#0ea5e9" stopOpacity={0} />
                    </linearGradient>
                  </defs>
                  <CartesianGrid strokeDasharray="3 3" stroke="rgba(128,128,145,0.16)" vertical={false} />
                  <XAxis dataKey="time" tick={{ fontSize: 10.5, fill: 'rgb(var(--c-muted))' }} axisLine={false} tickLine={false} />
                  <YAxis tick={{ fontSize: 10.5, fill: 'rgb(var(--c-muted))' }} axisLine={false} tickLine={false} allowDecimals={false} />
                  <Tooltip
                    contentStyle={{
                      borderRadius: 12,
                      border: '1px solid rgb(var(--c-border))',
                      backgroundColor: 'rgb(var(--c-surface))',
                      color: 'rgb(var(--c-ink))',
                      fontSize: 12,
                    }}
                  />
                  <Area type="monotone" dataKey="ok" name="成功" stroke="#10b981" strokeWidth={2} fill="url(#rgDesktopArea)" isAnimationActive={false} />
                  <Area type="monotone" dataKey="fail" name="失败" stroke="#f43f5e" strokeWidth={1.8} fillOpacity={0} isAnimationActive={false} />
                </AreaChart>
              </ResponsiveContainer>
            )}
          </div>
        </div>

        {/* Right: Pool Region Distribution + Gateway Health Ring */}
        <div className="apple-card flex flex-col overflow-hidden">
          <div className="flex items-center justify-between border-b border-hairline/70 px-4 py-3">
            <div>
              <h3 className="text-[14px] font-semibold text-ink">健康度与出口分布</h3>
              <p className="text-[11.5px] text-muted">
                {totalReq > 0 ? '基于实时调用成功率' : '基于站池存活与出口地域'}
              </p>
            </div>
            <Pill tone={healthScore >= 85 ? 'ok' : healthScore >= 55 ? 'warn' : 'bad'}>
              {totalReq > 0 ? `成功 ${rate.toFixed(1)}%` : `站点 ${siteRatio.toFixed(0)}%`}
            </Pill>
          </div>

          <div className="flex flex-1 flex-col justify-between gap-4 p-4">
            <div className="flex items-center gap-4">
              <div className="relative h-20 w-20 shrink-0">
                <svg viewBox="0 0 90 90" className="h-full w-full -rotate-90">
                  <circle cx="45" cy="45" r={R} fill="none" stroke="rgba(128,128,145,0.16)" strokeWidth="7.5" />
                  <circle
                    cx="45"
                    cy="45"
                    r={R}
                    fill="none"
                    stroke={ringStroke}
                    strokeWidth="7.5"
                    strokeLinecap="round"
                    strokeDasharray={C}
                    strokeDashoffset={dashOffset}
                  />
                </svg>
                <div className="absolute inset-0 flex flex-col items-center justify-center">
                  <b className="text-[16px] font-bold tracking-tight tabular-nums text-ink">
                    {healthScore.toFixed(0)}%
                  </b>
                  <span className="text-[10px] text-muted">{totalReq > 0 ? '成功率' : '活站率'}</span>
                </div>
              </div>

              <div className="min-w-0 flex-1 space-y-1.5 text-[12px]">
                <div className="flex items-center justify-between">
                  <span className="text-muted">通配模型兜底</span>
                  <span className="font-medium text-ink">
                    {stats?.settings?.wildcard_fallback ? '已启用' : '已关闭'}
                  </span>
                </div>
                <div className="flex items-center justify-between">
                  <span className="text-muted">代理作用域</span>
                  <span className="font-mono font-medium text-ink">{stats?.settings?.proxy_scope || 'all'}</span>
                </div>
                <div className="flex items-center justify-between">
                  <span className="text-muted">异常签到站点</span>
                  <span className={`font-semibold tabular-nums ${(ck?.failing || 0) > 0 ? 'text-rose-500' : 'text-emerald-500'}`}>
                    {(ck?.failing || 0) > 0 ? `${ck?.failing} 站` : '无异常'}
                  </span>
                </div>
              </div>
            </div>

            <div className="space-y-2 border-t border-hairline/60 pt-3">
              <div className="flex items-center justify-between text-[11px] font-semibold text-muted">
                <span>活跃代理地区 Top 5</span>
                <button
                  type="button"
                  onClick={() => onNavigate('pool')}
                  className="text-sky-500 hover:underline"
                >
                  管理出口 →
                </button>
              </div>
              {countries.length === 0 ? (
                <div className="py-2 text-[11.5px] text-muted">
                  当前共 {fmtCompact(p?.alive)} 个可用节点（国内 {fmtCompact(p?.cn)} · 海外 {fmtCompact(p?.foreign)}）
                </div>
              ) : (
                <div className="space-y-1.5">
                  {countries.map((c) => (
                    <div key={c.code} className="flex items-center gap-2 text-[11.5px]">
                      <span className="w-8 font-mono font-semibold text-ink">{c.code || '??'}</span>
                      <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-elevated">
                        <div
                          className="h-full rounded-full bg-gradient-to-r from-sky-500 to-indigo-500"
                          style={{ width: `${Math.max(4, ((c.n || 0) / maxCountry) * 100)}%` }}
                        />
                      </div>
                      <span className="w-11 text-right font-mono tabular-nums text-muted">{fmtCompact(c.n)}</span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>
        </div>
      </div>

      {/* Bottom Bento: Top Fast Sites (or Hot Models) + Quick Connect & Ops */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-[1.25fr_1fr]">
        <div className="apple-card overflow-hidden">
          <div className="flex items-center justify-between border-b border-hairline/70 px-4 py-3">
            <div>
              <h3 className="text-[14px] font-semibold text-ink">
                {hotRoutes.length > 0 ? '热门调度模型 Top 6' : '高速主力站点 Top 6'}
              </h3>
              <p className="text-[11.5px] text-muted">
                {hotRoutes.length > 0 ? '按实际尝试路由次数排序' : '点击任意站点可打开右侧详情抽屉'}
              </p>
            </div>
            <button
              type="button"
              onClick={() => onNavigate(hotRoutes.length > 0 ? 'models' : 'groups')}
              className="btn-apple-ghost text-[11.5px]"
            >
              查看全部 <ChevronRight size={13} />
            </button>
          </div>

          <div className="p-3">
            {hotRoutes.length > 0 ? (
              <div className="space-y-2.5 p-1">
                {hotRoutes.map((r) => {
                  const okr = r.attempts > 0 ? pct(r.ok || 0, r.attempts) : 0;
                  const pa = r.primary_attempts || 0;
                  const oa = r.other_attempts || 0;
                  const pRate = pa > 0 ? pct(r.primary_ok || 0, pa).toFixed(0) + '%' : '—';
                  const oRate = oa > 0 ? pct(r.other_ok || 0, oa).toFixed(0) + '%' : '—';
                  const ttft = r.ttft_avg_ms && r.ttft_avg_ms > 0 ? `首字 ${fmtMs(r.ttft_avg_ms)}` : '';
                  return (
                    <div key={r.model} className="space-y-1">
                      <div className="flex items-baseline justify-between gap-2 text-[12px]">
                        <span className="truncate font-mono font-semibold text-ink">{r.model}</span>
                        <span className="shrink-0 font-mono text-[11px] tabular-nums text-muted">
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
            ) : !topFastSites.length ? (
              <EmptyState title="尚未加载站点列表" desc="请先确认配置文件 gateway_config.json 已加载" />
            ) : (
              <div className="divide-y divide-hairline/45">
                {topFastSites.map((g) => {
                  const ratio = pct(g.alive || 0, Math.max(1, g.accounts || 1));
                  return (
                    <button
                      key={g.id}
                      type="button"
                      onClick={() => onInspect(g.id)}
                      className="flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left transition hover:bg-elevated/70"
                    >
                      <span
                        className={`h-2 w-2 shrink-0 rounded-full ${
                          g.tier === 'fast' ? 'bg-emerald-500' : 'bg-sky-500'
                        }`}
                      />
                      <span className="min-w-0 flex-1">
                        <b className="block truncate text-[12.5px] font-semibold text-ink">
                          {g.name || g.id}
                        </b>
                        <span className="block truncate font-mono text-[11px] text-muted">
                          {g.id}
                        </span>
                      </span>
                      <Pill tone={g.tier === 'fast' ? 'ok' : 'info'}>
                        {g.tier === 'fast' ? '快速' : g.tier === 'normal' ? '普通' : '可用'}
                      </Pill>
                      <div className="w-20 text-right">
                        <div className="font-mono text-[11.5px] font-semibold tabular-nums text-ink">
                          {g.alive} / {g.accounts}
                        </div>
                        <div className="mt-1 h-1 overflow-hidden rounded-full bg-elevated">
                          <div
                            className="h-full rounded-full bg-emerald-500"
                            style={{ width: `${ratio}%` }}
                          />
                        </div>
                      </div>
                      <ChevronRight size={14} className="shrink-0 text-muted/60" />
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        </div>

        {/* Right: Recent Calls (Always Visible, Exceeds 8787) + Client Connect + Ops Grid */}
        <div className="flex flex-col gap-4">
          <div className="apple-card flex-1 overflow-hidden">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-hairline/70 px-4 py-3">
              <div className="flex items-center gap-2">
                <h3 className="text-[14px] font-semibold text-ink">最近调用</h3>
                {allCalls.length > 0 && (
                  <div className="flex items-center gap-1 font-mono text-[10.5px]">
                    <Pill tone="ok">✓{recentOk}</Pill>
                    {recentFail > 0 && <Pill tone="bad">✗{recentFail}</Pill>}
                    <span className="text-muted">均{fmtMs(recentAvgMs)}</span>
                  </div>
                )}
              </div>
              <div className="flex items-center gap-2.5">
                <AppleCheckbox checked={onlyFail} onChange={setOnlyFail} label="只看失败" />
                <button
                  type="button"
                  onClick={() => onNavigate('logs')}
                  className="inline-flex items-center gap-0.5 text-[11.5px] font-medium text-sky-500 hover:underline"
                >
                  全部流水 <ChevronRight size={13} />
                </button>
              </div>
            </div>
            <div className="max-h-[290px] overflow-auto">
              <CallsTable rows={calls} compact onInspectSite={onInspect} />
            </div>
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-center justify-between border-b border-hairline/70 px-4 py-3">
              <div>
                <h3 className="text-[14px] font-semibold text-ink">客户端接入凭证</h3>
                <p className="text-[11.5px] text-muted">适用于 Cherry Studio / Cursor / OpenAI SDK</p>
              </div>
              <button
                type="button"
                onClick={() => copyItem('curl', curlSnippet, 'cURL 示例')}
                className="btn-apple-secondary px-2.5 py-1 text-[11.5px]"
              >
                {copiedKey === 'curl' ? <Check size={12} className="text-emerald-500" /> : <Copy size={12} />}
                复制 cURL
              </button>
            </div>
            <div className="p-4 pt-2">
              <KvRow
                label="API Base URL"
                value={<code className="font-mono text-[12px] font-semibold">{baseEndpoint}</code>}
              />
              <KvRow
                label="内核架构"
                value={<span className="font-medium">Rust · axum + reqwest</span>}
              />
              <KvRow
                label="启动时间"
                value={<span className="font-mono">{fmtClock(stats?.boot_ts)}</span>}
              />
              <KvRow
                label="快捷维护"
                value={
                  <button
                    type="button"
                    onClick={() => onAction('recheck')}
                    className="inline-flex items-center gap-1 text-[12px] font-medium text-sky-500 hover:underline"
                  >
                    <Shield size={12} /> 重置冷却状态
                  </button>
                }
              />
            </div>
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-center justify-between border-b border-hairline/70 px-4 py-2.5">
              <h3 className="text-[13.5px] font-semibold text-ink">常用运维</h3>
              <span className="text-[11px] text-muted">⌘K 打开完整命令板</span>
            </div>
            <div className="grid grid-cols-2 gap-2 p-3">
              {quickOps.map((a) => {
                const Icon = a.icon;
                return (
                  <button
                    key={a.title}
                    type="button"
                    onClick={a.run}
                    className="flex items-center gap-2.5 rounded-xl border border-hairline/65 bg-elevated/60 px-2.5 py-2 text-left transition hover:border-sky-400/40 hover:bg-elevated active:scale-[0.98]"
                  >
                    <span className="grid h-7 w-7 shrink-0 place-items-center rounded-lg bg-surface text-sky-500 shadow-sm ring-1 ring-hairline/70">
                      <Icon size={14} />
                    </span>
                    <span className="min-w-0 flex-1">
                      <b className="block truncate text-[12px] font-semibold text-ink">{a.title}</b>
                      <span className="block truncate text-[10.5px] text-muted">{a.desc}</span>
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
