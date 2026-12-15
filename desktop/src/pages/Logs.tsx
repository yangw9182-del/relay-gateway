import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Activity, BarChart3, CheckCircle2, Coins, ListOrdered, Search, XCircle } from 'lucide-react';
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
import { api, post } from '../lib/api';
import { startPolling } from '../lib/power';
import { fmtCompact, fmtHm, fmtInt, fmtMs, pct } from '../lib/format';
import type { CallItem, MatrixRow, TokenTrendResponse } from '../types';
import { EmptyState, ErrorState, LoadingState, Pill, SegmentedControl, StatCard } from '../components/Controls';
import { Num } from '../components/overview/CountUp';
import { CallsTable } from '../components/CallsTable';
import { SlideToConfirm } from '../components/Interactions';

export function LogsPage({ calls }: { calls: CallItem[] }) {
  const [tab, setTab] = useState<'matrix' | 'tokens' | 'calls'>('matrix');
  const [win, setWin] = useState<'1h' | '3h' | '1d' | '3d' | '7d' | '30d'>('1d');
  const [matrix, setMatrix] = useState<MatrixRow[]>([]);
  const [matrixQ, setMatrixQ] = useState('');
  const [trend, setTrend] = useState<TokenTrendResponse | null>(null);
  const [callFilter, setCallFilter] = useState<'all' | 'ok' | 'fail'>('all');
  const [callProto, setCallProto] = useState<string>('all');
  const [callQ, setCallQ] = useState('');
  const [liveCalls, setLiveCalls] = useState<CallItem[] | null>(null);
  const [liveSummary, setLiveSummary] = useState<any>(null);
  const [paused, setPaused] = useState(false);
  const [askClear, setAskClear] = useState(false);
  /** 三个 tab 各自的三态：首屏在拉的时候不能显示「暂无数据」 */
  const [matrixPhase, setMatrixPhase] = useState<'loading' | 'ok' | 'error'>('loading');
  const [trendPhase, setTrendPhase] = useState<'loading' | 'ok' | 'error'>('loading');
  const [callsPhase, setCallsPhase] = useState<'loading' | 'ok' | 'error'>('loading');

  /**
   * 轮询去重：calls tab 每 3s 拉一次，但绝大多数时候内容没变。
   * 直接 setState 会让整页（含 recharts）每分钟白跑 20 次渲染，
   * 这里用「条数 + 首项 + 末项 + summary」当指纹，指纹没变就跳过 setState。
   * 中间项的状态变化一定会同时改 summary，所以不会漏更新。
   */
  const callsSig = useRef('');

  const loadCalls = useCallback(async () => {
    try {
      const qs = new URLSearchParams({ limit: '200' });
      if (callFilter === 'fail') qs.set('only_fail', '1');
      if (callProto !== 'all') qs.set('protocol', callProto);
      if (callQ.trim()) qs.set('q', callQ.trim());
      const d = await api<{ calls: CallItem[]; summary?: any }>(`/api/calls?${qs.toString()}`);
      const next = d.calls || [];
      const nextSummary = d.summary || null;
      const sig = JSON.stringify([
        next.length,
        next.length ? next[0] : null,
        next.length ? next[next.length - 1] : null,
        nextSummary,
      ]);
      if (sig !== callsSig.current) {
        callsSig.current = sig;
        setLiveCalls(next);
        setLiveSummary(nextSummary);
      }
      setCallsPhase('ok');
    } catch {
      // 失败时保留旧数据（轮询场景下别闪空），只在还没有数据时标记错误
      setCallsPhase((p) => (p === 'ok' ? 'ok' : 'error'));
    }
  }, [callFilter, callProto, callQ]);

  const loadMatrix = useCallback(async () => {
    try {
      const d = await api<{ rows: MatrixRow[] }>('/api/stats/matrix?win=' + win);
      setMatrix(d.rows || []);
      setMatrixPhase('ok');
    } catch {
      setMatrixPhase((p) => (p === 'ok' ? 'ok' : 'error'));
    }
  }, [win]);

  const loadTrend = useCallback(async () => {
    const winSecs =
      win === '1h'
        ? 3600
        : win === '3h'
          ? 10800
          : win === '3d'
            ? 259200
            : win === '7d'
              ? 604800
              : win === '30d'
                ? 2592000
                : 86400;
    try {
      const d = await api<TokenTrendResponse>(`/api/stats/tokentrend?win=${winSecs}&pts=48`);
      setTrend(d);
      setTrendPhase('ok');
    } catch {
      setTrendPhase((p) => (p === 'ok' ? 'ok' : 'error'));
    }
  }, [win]);

  useEffect(() => {
    if (tab === 'matrix') void loadMatrix();
    else if (tab === 'tokens') void loadTrend();
    else if (tab === 'calls') {
      void loadCalls();
      if (paused) return;
      /* 原来是裸 setInterval(3s) + 只判 document.hidden：窗口失焦但可见时
         仍然 3s 一拉，最小化后也还在跑。统一调度器会给到
         可见有焦点 3s / 失焦 9s / 隐藏 20s，回来立刻补一拍。 */
      return startPolling(() => void loadCalls(), 3000);
    }
  }, [tab, loadMatrix, loadTrend, loadCalls, paused]);

  const filteredMatrix = useMemo(() => {
    const k = matrixQ.trim().toLowerCase();
    return matrix.filter(
      (r) => !k || r.site.toLowerCase().includes(k) || r.model.toLowerCase().includes(k)
    );
  }, [matrix, matrixQ]);

  const siteBars = useMemo(() => {
    const agg = new Map<string, { site: string; ok: number; fail: number; rate: number }>();
    for (const r of filteredMatrix) {
      const cur = agg.get(r.site) ?? { site: r.site, ok: 0, fail: 0, rate: 0 };
      cur.ok += r.ok;
      cur.fail += r.fail;
      const tot = cur.ok + cur.fail;
      cur.rate = tot ? Math.round((cur.ok * 100) / tot) : 0;
      agg.set(r.site, cur);
    }
    return [...agg.values()]
      .sort((a, b) => b.ok + b.fail - (a.ok + a.fail))
      .slice(0, 12);
  }, [filteredMatrix]);

  const totalReq = useMemo(
    () => filteredMatrix.reduce((s, r) => s + r.ok + r.fail, 0),
    [filteredMatrix]
  );
  const totalOk = useMemo(() => filteredMatrix.reduce((s, r) => s + r.ok, 0), [filteredMatrix]);
  const totalFail = totalReq - totalOk;
  const totalRate = pct(totalOk, totalReq);

  const filteredCalls = useMemo(() => {
    const base = liveCalls ?? calls;
    const needle = callQ.trim().toLowerCase();
    return base.filter((c) => {
      if (callFilter === 'ok' && !c.ok) return false;
      if (callFilter === 'fail' && c.ok) return false;
      if (callProto !== 'all' && !(c.protocol || '').toLowerCase().includes(callProto)) return false;
      if (!needle) return true;
      return [c.gid, c.model, c.req_model, c.real_model, c.account, c.note, c.proxy, c.err_kind]
        .some((v) => (v || '').toLowerCase().includes(needle));
    });
  }, [liveCalls, calls, callFilter, callProto, callQ]);

  const callsSummary = useMemo(() => {
    if (liveSummary && callFilter !== 'ok') return liveSummary;
    const total = filteredCalls.length;
    const ok = filteredCalls.filter((c) => c.ok).length;
    const avgMs = total ? Math.round(filteredCalls.reduce((s, c) => s + (c.ms || 0), 0) / total) : 0;
    const ttftAvgMs = total
      ? Math.round(filteredCalls.reduce((s, c) => s + (c.ttft_ms || c.ms || 0), 0) / total)
      : 0;
    const promptTokens = filteredCalls.reduce((s, c) => s + (c.prompt_tokens || 0), 0);
    const completionTokens = filteredCalls.reduce((s, c) => s + (c.completion_tokens || 0), 0);
    const cachedTokens = filteredCalls.reduce((s, c) => s + (c.cached_tokens || 0), 0);
    return {
      total,
      ok,
      fail: total - ok,
      avg_ms: avgMs,
      ttft_avg_ms: ttftAvgMs,
      prompt_tokens: promptTokens,
      completion_tokens: completionTokens,
      cached_tokens: cachedTokens,
    };
  }, [liveSummary, callFilter, filteredCalls]);

  const trendData = (trend?.series || []).map((p) => ({
    label: fmtHm(p.ts),
    tokens: p.tokens,
    reqs: p.reqs,
  }));

  return (
    <div className="rg-page-fit">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-[20px] font-bold tracking-tight text-ink">监控与流水</h1>
          <p className="text-[12px] text-muted">
            站点×模型 30 天成功率矩阵、小时级 Token 消耗趋势与实时请求流水
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          {tab !== 'calls' && (
            <SegmentedControl
              ariaLabel="统计时间窗"
              value={win}
              onChange={setWin}
              options={[
                { value: '1h', label: '1h' },
                { value: '3h', label: '3h' },
                { value: '1d', label: '1 天' },
                { value: '3d', label: '3 天' },
                { value: '7d', label: '7 天' },
                { value: '30d', label: '30 天' },
              ]}
            />
          )}
          <SegmentedControl
            ariaLabel="监控视图切换"
            value={tab}
            onChange={setTab}
            sliding
            options={[
              { value: 'matrix', label: '站点×模型矩阵' },
              { value: 'tokens', label: 'Token 趋势' },
              { value: 'calls', label: '实时调用流水' },
            ]}
          />
        </div>
      </div>

      {tab === 'matrix' && (
        <>
          <div className="grid grid-cols-2 gap-3 lg:grid-cols-4 min-[880px]:grid-cols-4">
            <StatCard label="窗口请求" value={<Num value={totalReq} fmt={fmtCompact} />} hint={`时间窗 ${win}`} tone="blue" icon={Activity} />
            <StatCard label="成功次数" value={<Num value={totalOk} fmt={fmtCompact} />} hint="返回有效正文" tone="green" icon={CheckCircle2} />
            <StatCard label="失败次数" value={<Num value={totalFail} fmt={fmtCompact} />} hint="含超时、限流与上游报错" tone={totalFail > 0 ? 'red' : 'slate'} icon={XCircle} />
            <StatCard label="窗口成功率" value={<Num value={totalRate} fmt={(v) => v.toFixed(1)} suffix="%" />} hint={`覆盖 ${fmtInt(siteBars.length)} 个活跃站`} tone={totalRate >= 70 ? 'green' : 'amber'} icon={BarChart3} />
          </div>

          <div className="apple-card overflow-hidden">
            <div className="flex items-center justify-between border-b border-hairline/70 px-4 py-3">
              <div>
                <h2 className="text-[14px] font-semibold text-ink">站点成功率排行 (Top 12)</h2>
                <p className="text-[11.5px] text-muted">绿 ≥70% · 琥珀 ≥40% · 红 &lt;40%</p>
              </div>
            </div>
            <div className="h-[195px] p-4">
              {!siteBars.length ? (
                <EmptyState title="当前窗口暂无站点统计" desc="切换到更大时间窗（如 7 天 / 30 天）或发起一次测试对话" />
              ) : (
                <ResponsiveContainer width="100%" height="100%">
                  <BarChart
                    /* §4.202：名字挂在 chart 上 → recharts spread 到生成的 <svg>；
                       不能挂外层 div，那样空态文案也会被算进「一张图」。 */
                    role="img"
                    aria-label="站点成功率排行 Top 12 柱状图"
                    data={siteBars}
                    margin={{ top: 6, right: 12, left: -16, bottom: 0 }}
                    barCategoryGap="24%"
                  >
                    <CartesianGrid strokeDasharray="3 3" stroke="rgba(128,128,145,0.16)" vertical={false} />
                    <XAxis dataKey="site" tick={{ fontSize: 10.5, fill: 'rgb(var(--c-muted))' }} tickFormatter={(s: string) => s.slice(0, 10)} axisLine={false} tickLine={false} />
                    <YAxis domain={[0, 100]} tick={{ fontSize: 11, fill: 'rgb(var(--c-muted))' }} axisLine={false} tickLine={false} />
                    <Tooltip
                      cursor={{ fill: 'rgba(128,128,145,0.08)' }}
                      contentStyle={{
                        borderRadius: 12,
                        border: '1px solid rgb(var(--c-border))',
                        backgroundColor: 'rgb(var(--c-surface))',
                        color: 'rgb(var(--c-ink))',
                        fontSize: 12,
                      }}
                      formatter={(val: any, _n: any, item: any) => [
                        `${val}%（成 ${item.payload.ok} / 败 ${item.payload.fail}）`,
                        '成功率',
                      ]}
                    />
                    <Bar dataKey="rate" radius={[5, 5, 0, 0]} maxBarSize={36} isAnimationActive={false}>
                      {siteBars.map((b) => (
                        <Cell
                          key={b.site}
                          fill={b.rate >= 70 ? '#10b981' : b.rate >= 40 ? '#f59e0b' : '#f43f5e'}
                          fillOpacity={0.9}
                        />
                      ))}
                    </Bar>
                  </BarChart>
                </ResponsiveContainer>
              )}
            </div>
          </div>

          {/* §4.98：页壳 788px、四块加起来 821px，滚动区会露出 12px 的「半个卡边」，
              看着像布局 bug。给最后一张卡 rg-grow（index.css 里 flex:1 + 内部
              滚动），表格自己吃掉剩余高度，页面正好一屏。 */}
          <div className="apple-card rg-grow">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-hairline/70 px-4 py-3">
              <div>
                <h2 className="text-[14px] font-semibold text-ink">站点 × 模型成功率明细</h2>
                <p className="text-[11.5px] text-muted">共 {fmtInt(filteredMatrix.length)} 组调度记录</p>
              </div>
              <label className="flex h-[30px] w-48 items-center gap-1.5 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 text-muted">
                <Search size={13} />
                <input
                  aria-label="过滤站点或模型"
                  type="search"
                  value={matrixQ}
                  onChange={(e) => setMatrixQ(e.target.value)}
                  placeholder="过滤站点或模型…"
                  className="min-w-0 flex-1 bg-transparent text-[12px] text-ink outline-none"
                />
              </label>
            </div>
            <div className="min-h-0 flex-1 overflow-auto">
              {matrixPhase === 'loading' && !matrix.length ? (
                <LoadingState text="正在汇总矩阵数据…" />
              ) : matrixPhase === 'error' && !matrix.length ? (
                <ErrorState desc="站点 × 模型矩阵没能取到。" onRetry={() => void loadMatrix()} />
              ) : !filteredMatrix.length ? (
                <EmptyState title="暂无矩阵明细" desc="尝试切换 7 天或 30 天时间窗" />
              ) : (
<table aria-label="站点 × 模型成功率明细" className="w-full border-collapse text-[12.5px]">
                  <thead>
                    <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
                      <th className="sticky top-0 bg-surface px-4 py-2.5">站点</th>
                      <th className="sticky top-0 bg-surface px-3.5 py-2.5">模型</th>
                      <th className="sticky top-0 bg-surface px-3.5 py-2.5 text-right">成功</th>
                      <th className="sticky top-0 bg-surface px-3.5 py-2.5 text-right">失败</th>
                      <th className="sticky top-0 bg-surface px-4 py-2.5 text-right">成功率</th>
                    </tr>
                  </thead>
                  <tbody>
                    {filteredMatrix.slice(0, 300).map((r, idx) => (
                      <tr key={`${r.gid}-${r.model}-${idx}`} className="border-b border-hairline/45 transition-[background-color,opacity] last:border-b-0 hover:bg-elevated/55">
                        <td className="max-w-[180px] truncate px-4 py-2 font-semibold text-ink">{r.site}</td>
                        <td className="max-w-[200px] truncate px-3.5 py-2 font-mono text-ink">{r.model}</td>
                        <td className="px-3.5 py-2 text-right font-mono tabular-nums text-emerald-600 dark:text-emerald-400">{fmtInt(r.ok)}</td>
                        <td className="px-3.5 py-2 text-right font-mono tabular-nums text-rose-500">{fmtInt(r.fail)}</td>
                        <td className="px-4 py-2 text-right">
                          <Pill tone={r.rate >= 70 ? 'ok' : r.rate >= 40 ? 'warn' : 'bad'}>
                            {r.rate.toFixed(1)}%
                          </Pill>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
            </div>
          </div>
        </>
      )}

      {tab === 'tokens' && (
        <>
          <div className="grid grid-cols-2 gap-3 lg:grid-cols-4 min-[880px]:grid-cols-4">
            <StatCard label="累计 Token" value={<Num value={trend?.total_tokens || 0} fmt={fmtCompact} />} hint={`时间窗 ${win}`} tone="violet" icon={Coins} />
            <StatCard label="统计请求数" value={<Num value={trend?.total_reqs || 0} fmt={fmtCompact} />} hint="含历史合并桶" tone="blue" icon={ListOrdered} />
            <StatCard label="单桶峰值 Token" value={<Num value={trend?.max_tokens || 0} fmt={fmtCompact} />} hint="小时/时段最高" tone="green" icon={BarChart3} />
            <StatCard label="窗口均速 TPS" value={<Num value={trend?.avg_tps ?? 0} />} hint="Token / 秒" tone="amber" icon={Activity} />
          </div>

          <div className="apple-card overflow-hidden">
            <div className="border-b border-hairline/70 px-4 py-3">
              <h2 className="text-[14px] font-semibold text-ink">Token 消耗时间序列</h2>
              <p className="text-[11.5px] text-muted">自动继承历史 stats_history.json 与本次运行增量</p>
            </div>
            <div className="h-[300px] p-4">
              {trendPhase === 'loading' && !trendData.length ? (
                <LoadingState text="正在加载 Token 趋势…" />
              ) : trendPhase === 'error' && !trendData.length ? (
                <ErrorState desc="Token 趋势数据没能取到。" onRetry={() => void loadTrend()} />
              ) : !trendData.length ? (
                <EmptyState title="暂无 Token 消耗趋势" desc="切换 7 天或 30 天查看历史趋势" />
              ) : (
                <ResponsiveContainer width="100%" height="100%">
                  <AreaChart
                    /* §4.202：recharts spread attrs 到 <svg>，名字挂 chart 上；
                       这张卡有 loading / error / empty 三态，只有真正画图时才带名字。 */
                    role="img"
                    aria-label="Token 消耗时间序列面积图"
                    data={trendData}
                    margin={{ top: 8, right: 12, left: 0, bottom: 0 }}
                  >
                    <defs>
                      <linearGradient id="rgTokArea" x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stopColor="#8b5cf6" stopOpacity={0.35} />
                        <stop offset="100%" stopColor="#8b5cf6" stopOpacity={0} />
                      </linearGradient>
                    </defs>
                    <CartesianGrid strokeDasharray="3 3" stroke="rgba(128,128,145,0.16)" vertical={false} />
                    <XAxis dataKey="label" tick={{ fontSize: 10.5, fill: 'rgb(var(--c-muted))' }} axisLine={false} tickLine={false} />
                    <YAxis tick={{ fontSize: 10.5, fill: 'rgb(var(--c-muted))' }} tickFormatter={(v: number) => fmtCompact(v)} axisLine={false} tickLine={false} />
                    <Tooltip
                      contentStyle={{
                        borderRadius: 12,
                        border: '1px solid rgb(var(--c-border))',
                        backgroundColor: 'rgb(var(--c-surface))',
                        color: 'rgb(var(--c-ink))',
                        fontSize: 12,
                      }}
                    />
                    <Area type="monotone" dataKey="tokens" name="Token" stroke="#8b5cf6" strokeWidth={2} fill="url(#rgTokArea)" isAnimationActive={false} />
                  </AreaChart>
                </ResponsiveContainer>
              )}
            </div>
          </div>
        </>
      )}

      {tab === 'calls' && (
        <div className="rg-page-fit gap-3">
          <div className="grid grid-cols-2 gap-3 lg:grid-cols-4 min-[880px]:grid-cols-4">
            <StatCard
              label="最近流水样本"
              value={<Num value={callsSummary.total || 0} fmt={fmtInt} />}
              hint={`成功 ${callsSummary.ok || 0} · 失败 ${callsSummary.fail || 0}`}
              tone="blue"
              icon={Activity}
            />
            <StatCard
              label="样本成功率"
              value={
                <Num
                  value={pct(callsSummary.ok || 0, Math.max(1, callsSummary.total || 0))}
                  fmt={(v) => v.toFixed(1)}
                  suffix="%"
                />
              }
              hint="实时保留最近 200 次尝试"
              tone="green"
              icon={CheckCircle2}
            />
            <StatCard
              label="平均耗时 / TTFT"
              value={<Num value={callsSummary.avg_ms || 0} fmt={fmtMs} />}
              hint={`首字均耗 ${fmtMs(callsSummary.ttft_avg_ms || 0)}`}
              tone="amber"
              icon={BarChart3}
            />
            <StatCard
              label="样本 Token 合计"
              value={
                <Num
                  value={(callsSummary.prompt_tokens || 0) + (callsSummary.completion_tokens || 0)}
                  fmt={fmtCompact}
                />
              }
              hint={`↑${fmtCompact(callsSummary.prompt_tokens || 0)} ↓${fmtCompact(callsSummary.completion_tokens || 0)}${
                (callsSummary.cached_tokens || 0) > 0 ? ` ⚡${fmtCompact(callsSummary.cached_tokens)}` : ''
              }`}
              tone="violet"
              icon={Coins}
            />
          </div>

          {/* §4.88：这一层是「实时调用流水」页签的内容容器，根节点那层 rg-page-fit
              只能管到页签外层，所以这里再套一层弹性列；表格卡吃满剩余高度。 */}
          <div className="apple-card rg-fill overflow-hidden">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-hairline/70 px-4 py-3">
              <div>
                <h2 className="text-[14px] font-semibold text-ink">实时调用流水（点击行展开诊断详情）</h2>
                <p className="text-[11.5px] text-muted">
                  涵盖协议通道、模型映射、代理出口、首字耗时 TTFT、Token/缓存与状态码 · 当前匹配 {fmtInt(filteredCalls.length)} 条
                </p>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <div className="relative">
                  <Search size={13} className="pointer-events-none absolute left-2.5 top-2.5 text-muted" />
                  <input
                    aria-label="搜索调用记录"
                    value={callQ}
                    onChange={(e) => setCallQ(e.target.value)}
                    placeholder="搜站名 / 模型 / 账号 / 出口 / 报错…"
                    className="h-8 w-52 rounded-[10px] border border-hairline bg-elevated pl-8 pr-2.5 text-[12px] text-ink outline-none"
                  />
                </div>
                <select
                  value={callProto}
                  onChange={(e) => setCallProto(e.target.value)}
                  aria-label="接口协议"
                  className="h-8 rounded-[10px] border border-hairline bg-elevated px-2 text-[12px] text-ink"
                >
                  <option value="all">全部协议</option>
                  <option value="openai-chat">OpenAI Chat</option>
                  <option value="openai-responses">Responses</option>
                  <option value="anthropic-messages">Claude</option>
                  <option value="google-gemini">Gemini</option>
                  <option value="openai-completions">Completions</option>
                </select>
                <SegmentedControl
                  ariaLabel="调用结果筛选"
                  value={callFilter}
                  onChange={setCallFilter}
                  options={[
                    { value: 'all', label: '全部' },
                    { value: 'ok', label: '成功' },
                    { value: 'fail', label: '失败' },
                  ]}
                />
                <button
                  type="button"
                  onClick={() => setPaused((v) => !v)}
                  className="btn-apple-secondary h-8 px-2.5 text-[11.5px]"
                >
                  {paused ? '继续刷新' : '暂停'}
                </button>
                <button
                  type="button"
                  onClick={() => setAskClear((v) => !v)}
                  className="btn-apple-secondary h-8 px-2.5 text-[11.5px] text-rose-500"
                >
                  清空
                </button>
              </div>
            </div>
            {askClear && (
              <div className="flex flex-wrap items-center gap-2 border-b border-rose-500/25 bg-rose-500/[0.06] px-4 py-2">
                <span className="min-w-0 flex-1 text-[11.5px] text-rose-600 dark:text-rose-400">
                  清空后无法恢复。按住滑块拖到最右端确认，或直接取消。
                </span>
                <div className="w-[190px] shrink-0">
                  <SlideToConfirm
                    label="拖到右端清空"
                    doneLabel="正在清空"
                    onConfirm={() => {
                      setAskClear(false);
                      void (async () => {
                        try {
                          await post('/api/calls/clear', {});
                          setLiveCalls([]);
                          setLiveSummary(null);
                        } catch {
                          /* ignore */
                        }
                      })();
                    }}
                  />
                </div>
                <button
                  type="button"
                  onClick={() => setAskClear(false)}
                  className="btn-apple-secondary h-8 px-2.5 text-[11.5px]"
                >
                  取消
                </button>
              </div>
            )}
            <div className="rg-fill-body">
              {callsPhase === 'loading' && !filteredCalls.length ? (
                <LoadingState text="正在加载调用流水…" />
              ) : callsPhase === 'error' && !filteredCalls.length ? (
                <ErrorState desc="调用流水没能取到。" onRetry={() => void loadCalls()} />
              ) : (
                <CallsTable label="调用流水" rows={filteredCalls} />
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
