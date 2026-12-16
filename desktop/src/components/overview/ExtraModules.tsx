import { useEffect, useMemo, useState } from 'react';
import { ChevronRight } from 'lucide-react';
import { api } from '../../lib/api';
import { fmtCompact, fmtCny, fmtInt, fmtMs, pct } from '../../lib/format';
import { useModuleViewMode } from './InstanceContext';
import { EmptyState, Pill } from '../Controls';
import { ModuleShell } from './ModuleShell';
import { BarView, ColumnView, DonutView, LineView, ViewModeSwitch } from './ModuleViews';
import type { OverviewCtx } from './shared';

/* ──────────────────────────────────────────────────────────────
 * 懒加载数据源：只在模块被渲染（=用户可见）时才请求，且带 30s 缓存，
 * 避免模块化首页在多块之间重复打后端。
 * ────────────────────────────────────────────────────────────── */

interface LedgerAnalytics {
  enabled: boolean;
  usd_cny_rate: number;
  overview: {
    requests: number;
    ok_rate: number;
    prompt_tokens: number;
    completion_tokens: number;
    cost_usd: number;
    cost_cny: number;
    avg_ttft_ms: number;
  };
  by_model: Array<{
    model: string;
    requests: number;
    prompt_tokens: number;
    completion_tokens: number;
    cost_usd: number;
    cost_cny: number;
    avg_ms: number;
  }>;
  by_provider?: Array<{ provider: string; requests: number; ok_count: number; cost_usd: number; cost_cny: number }>;
  pricing_total?: number;
}

interface ModelRow {
  key: string;
  model: string;
  spellings?: string[];
  spellings_count?: number;
  accounts_alive: number;
  exposed: boolean;
  free?: boolean;
}

let ledgerCache: { at: number; data: LedgerAnalytics | null } = { at: 0, data: null };
let modelsCache: { at: number; data: ModelRow[] } = { at: 0, data: [] };
const TTL = 30_000;

function useLedger(on: boolean) {
  const [data, setData] = useState<LedgerAnalytics | null>(ledgerCache.data);
  const [loading, setLoading] = useState(false);
  useEffect(() => {
    if (!on) return;
    if (Date.now() - ledgerCache.at < TTL && ledgerCache.data) {
      setData(ledgerCache.data);
      return;
    }
    setLoading(true);
    void api<LedgerAnalytics>('/api/usage/ledger')
      .then((d) => {
        ledgerCache = { at: Date.now(), data: d };
        setData(d);
      })
      .catch(() => setData(null))
      .finally(() => setLoading(false));
  }, [on]);
  return { data, loading };
}

function useModels(on: boolean) {
  const [rows, setRows] = useState<ModelRow[]>(modelsCache.data);
  useEffect(() => {
    if (!on) return;
    if (Date.now() - modelsCache.at < TTL && modelsCache.data.length) {
      setRows(modelsCache.data);
      return;
    }
    void api<{ count: number; data: ModelRow[] }>('/api/models')
      .then((d) => {
        modelsCache = { at: Date.now(), data: d.data || [] };
        setRows(d.data || []);
      })
      .catch(() => setRows([]));
  }, [on]);
  return rows;
}

/** ⑩ 模型热度：按调用量排序（账本） */
export function ModelRankModule({ ctx }: { ctx: OverviewCtx }) {
  const { onNavigate } = ctx;
  const { data } = useLedger(true);
  const [mode, setMode] = useModuleViewMode('modelRank');
  const all = useMemo(
    () => [...(data?.by_model || [])].sort((a, b) => b.requests - a.requests),
    [data?.by_model]
  );
  const rows = useMemo(() => all.slice(0, mode === 'detail' ? 8 : 6), [all, mode]);
  const maxReq = Math.max(1, ...rows.map((r) => r.requests));
  const slices = useMemo(
    () => rows.map((r) => ({ label: r.model, value: r.requests })),
    [rows]
  );

  const views = (
    <>
      {mode === 'bar' && <BarView rows={slices} fmt={fmtCompact} palette={['#8b5cf6', '#0ea5e9']} />}
      {mode === 'column' && (
        <ColumnView
          rows={slices.slice(0, 5).map((s) => ({ ...s, label: s.label.length > 10 ? s.label.slice(0, 9) + '…' : s.label }))}
          fmt={fmtCompact}
          palette={['#8b5cf6', '#6366f1', '#0ea5e9', '#06b6d4', '#10b981']}
        />
      )}
      {mode === 'donut' && (
        <DonutView
          rows={slices.slice(0, 5)}
          fmt={fmtCompact}
          centerLabel="调用次数"
          centerValue={fmtCompact(rows.reduce((a, r) => a + r.requests, 0))}
          palette={['#8b5cf6', '#6366f1', '#0ea5e9', '#06b6d4', '#10b981']}
        />
      )}
      {mode === 'line' && (
        <LineView rows={slices} fmt={fmtCompact} palette={['#8b5cf6']} />
      )}
      {mode === 'detail' && (
        <div className="space-y-2">
          {rows.map((r) => (
            <div key={r.model} className="space-y-1">
              <div className="flex items-baseline justify-between gap-2 rg-t-md">
                <span className="truncate font-mono font-semibold text-ink" title={r.model}>
                  {r.model}
                </span>
                <span className="shrink-0 font-mono rg-t-xs tabular-nums text-muted">
                  {fmtCompact(r.requests)} 次 · {fmtMs(r.avg_ms)}
                </span>
              </div>
              <div className="h-1 overflow-hidden rounded-full bg-elevated">
                <div
                  className="h-full rounded-full bg-gradient-to-r from-violet-500 to-sky-500"
                  style={{ width: `${(r.requests / maxReq) * 100}%` }}
                />
              </div>
            </div>
          ))}
        </div>
      )}
    </>
  );

  return (
    <ModuleShell
      title="模型热度"
      sub={rows.length ? '按账本调用量排序' : '启用用量账本后可见'}
      bodyClass="p-3"
      actions={
        <>
          <ViewModeSwitch mode={mode} onChange={setMode} />
          <button type="button" onClick={() => onNavigate('models')} className="btn-apple-ghost rg-navbtn rg-t-sm">
            全部模型 <ChevronRight size={12} />
          </button>
        </>
      }
    >
      {rows.length === 0 ? (
        <EmptyState title="暂无账本数据" desc="在「生态与账本」里启用量账本后会开始累计" />
      ) : (
        views
      )}
    </ModuleShell>
  );
}

/** ⑪ 失败诊断：最近调用的失败原因分布 */
export function FailRankModule({ ctx }: { ctx: OverviewCtx }) {
  const { stats, onNavigate } = ctx;
  const [mode, setMode] = useModuleViewMode('failRank');
  const rows = useMemo(() => {
    const acc = new Map<string, number>();
    for (const c of stats?.calls || []) {
      if (c.ok) continue;
      const k = c.err_kind || (c.status ? `HTTP ${c.status}` : '未知');
      acc.set(k, (acc.get(k) || 0) + 1);
    }
    return [...acc.entries()].sort((a, b) => b[1] - a[1]).slice(0, 6);
  }, [stats?.calls]);
  const total = rows.reduce((a, r) => a + r[1], 0);
  const max = Math.max(1, ...rows.map((r) => r[1]));
  const slices = useMemo(() => rows.map(([k, n]) => ({ label: k, value: n })), [rows]);
  const palette = ['#f43f5e', '#fb7185', '#f59e0b', '#fbbf24', '#a3a3a3', '#71717a'];

  const views = (
    <>
      {mode === 'bar' && <BarView rows={slices} palette={palette} />}
      {mode === 'column' && (
        <ColumnView
          rows={slices.slice(0, 4).map((s) => ({ ...s, label: s.label.length > 8 ? s.label.slice(0, 7) + '…' : s.label }))}
          palette={palette}
        />
      )}
      {mode === 'donut' && (
        <DonutView rows={slices.slice(0, 5)} centerLabel="失败次数" centerValue={fmtInt(total)} palette={palette} />
      )}
      {mode === 'line' && <LineView rows={slices} palette={['#f43f5e']} />}
      {mode === 'detail' && (
        <div className="space-y-2">
          {rows.map(([k, n]) => (
            <div key={k} className="flex items-center gap-2 rg-t-md">
              {/* 失败字段名宽度原来用 `w-14 sm:w-20`：`sm:` 判的是视口宽度而不是卡片宽度，
                  卡片被拖窄到 4 栅格时视口还是 1200px，于是 80px 的固定标签挤掉了进度条。
                  改成容器查询后宽度随卡片连续变化：360px 卡宽约 56px，≥516px 卡宽封顶 80px。 */}
              <span
                className="shrink-0 truncate font-mono rg-t-sm text-ink"
                style={{ width: 'clamp(56px, 15.5cqi, 80px)' }}
                title={k}
              >
                {k}
              </span>
              <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-elevated">
                <div
                  className="h-full rounded-full bg-gradient-to-r from-rose-500 to-amber-500"
                  style={{ width: `${(n / max) * 100}%` }}
                />
              </div>
              <span className="w-9 shrink-0 text-right font-mono tabular-nums text-muted">{n}</span>
            </div>
          ))}
        </div>
      )}
    </>
  );

  return (
    <ModuleShell
      title="失败诊断"
      sub={total > 0 ? `最近窗口共 ${fmtInt(total)} 次失败` : '最近窗口无失败请求'}
      bodyClass="p-3"
      actions={
        <>
          <ViewModeSwitch mode={mode} onChange={setMode} />
          <button type="button" onClick={() => onNavigate('callhistory')} className="btn-apple-ghost rg-navbtn rg-t-sm">
            调用历史 <ChevronRight size={12} />
          </button>
        </>
      }
    >
      {rows.length === 0 ? (
        <EmptyState title="没有失败记录" desc="所有请求均成功，或尚未产生流量" />
      ) : (
        views
      )}
    </ModuleShell>
  );
}

/** ⑫ 签到概览：今日入账 / 异常站点 */
export function CheckinCalModule({ ctx }: { ctx: OverviewCtx }) {
  const { stats, ckExtra, onNavigate } = ctx;
  const [mode, setMode] = useModuleViewMode('checkinCal');
  const ck = stats?.checkin;
  const okN = ck?.ok_today || 0;
  const sites = ck?.sites || 0;
  const rate = pct(okN, Math.max(1, sites));
  const failN = Math.max(0, sites - okN);
  const slices = useMemo(
    () => [
      { label: '已签到', value: okN, color: '#10b981' },
      { label: '未签到', value: failN, color: '#a1a1aa' },
    ],
    [okN, failN]
  );

  return (
    <ModuleShell
      title="签到概览"
      sub={ck?.running ? '正在后台分批执行…' : '今日自动签到进度'}
      /* §4.220：`p-4` → `p-3`，与首页其余卡统一 12px 内边距。 */
      bodyClass="p-3"
      actions={
        <>
          <ViewModeSwitch mode={mode} onChange={setMode} modes={['detail', 'donut', 'bar']} />
          <button type="button" onClick={() => onNavigate('checkin')} className="btn-apple-ghost rg-navbtn rg-t-sm">
            签到中心 <ChevronRight size={12} />
          </button>
        </>
      }
    >
      <div className="space-y-3">
        {mode === 'donut' ? (
          <DonutView
            rows={slices}
            fmt={fmtInt}
            centerLabel="已签 / 总数"
            centerValue={`${fmtCompact(okN)}`}
            palette={['#10b981', '#a1a1aa']}
          />
        ) : mode === 'bar' ? (
          <BarView rows={slices} fmt={fmtInt} palette={['#10b981', '#a1a1aa']} />
        ) : (
          <>
            <div className="flex items-end justify-between">
              <div>
                <div className="rg-fluid-num font-bold leading-none tracking-tight tabular-nums text-ink">
                  {fmtInt(okN)}
                  <span className="ml-1 rg-t-lg font-medium text-muted">/ {fmtInt(sites)}</span>
                </div>
                <div className="mt-1 rg-t-sm text-muted">已签到站点 / 总站点</div>
              </div>
              <Pill tone={(ck?.failing || 0) > 0 ? 'warn' : 'ok'}>
                {(ck?.failing || 0) > 0 ? `异常 ${ck?.failing}` : '全部正常'}
              </Pill>
            </div>
            <div className="h-1.5 overflow-hidden rounded-full bg-elevated">
              {/* §4.237：`rg-bar` 只供 index.css 做省电/关动效门控（transition: none），
                  正常态仍走 duration-300；width 是 layout 属性，补间每帧重排。 */}
              <div
                className="rg-bar h-full rounded-full bg-gradient-to-r from-emerald-500 to-sky-500 transition-[width] duration-300 ease-out"
                style={{ width: `${Math.min(100, rate)}%` }}
              />
            </div>
          </>
        )}
        <div className="grid rg-grid-fit-sm gap-2 rg-t-md">
          <div className="rounded-lg border border-hairline/60 bg-elevated/50 px-2.5 py-1.5">
            <div className="text-muted">今日入账</div>
            <div className="font-mono font-semibold tabular-nums text-ink">{fmtCompact(ck?.today_in)}</div>
          </div>
          <div className="rounded-lg border border-hairline/60 bg-elevated/50 px-2.5 py-1.5">
            <div className="text-muted">普通余额</div>
            <div className="font-mono font-semibold tabular-nums text-ink">
              {fmtCompact(ckExtra?.normal_tokens ?? ckExtra?.normal_balance)}
            </div>
          </div>
        </div>
      </div>
    </ModuleShell>
  );
}

/** ⑬ 免费模型：数量与站点覆盖 */
export function FreeQuotaModule({ ctx }: { ctx: OverviewCtx }) {
  const { onNavigate } = ctx;
  const rows = useModels(true);
  const [mode, setMode] = useModuleViewMode('freeQuota');
  const freeRows = useMemo(() => rows.filter((r) => r.free), [rows]);
  const totalAlive = useMemo(() => freeRows.reduce((a, r) => a + (r.accounts_alive || 0), 0), [freeRows]);
  const sorted = useMemo(
    () => [...freeRows].sort((a, b) => (b.accounts_alive || 0) - (a.accounts_alive || 0)),
    [freeRows]
  );
  const top = useMemo(() => sorted.slice(0, mode === 'detail' ? 6 : 5), [sorted, mode]);
  const maxAlive = Math.max(1, ...top.map((r) => r.accounts_alive || 0));
  const slices = useMemo(
    () => top.map((r) => ({ label: r.model, value: r.accounts_alive || 0 })),
    [top]
  );
  const palette = ['#10b981', '#14b8a6', '#06b6d4', '#0ea5e9', '#84cc16'];

  const views = (
    <>
      {mode === 'bar' && <BarView rows={slices} fmt={fmtInt} palette={palette} />}
      {mode === 'column' && (
        <ColumnView
          rows={slices.map((s) => ({ ...s, label: s.label.length > 10 ? s.label.slice(0, 9) + '…' : s.label }))}
          fmt={fmtInt}
          palette={palette}
        />
      )}
      {mode === 'donut' && (
        <DonutView rows={slices} fmt={fmtInt} centerLabel="活号合计" centerValue={fmtInt(totalAlive)} palette={palette} />
      )}
      {mode === 'line' && <LineView rows={slices} fmt={fmtInt} palette={['#10b981']} />}
      {mode === 'detail' && (
        <div className="space-y-2">
          {top.map((r) => (
            <div key={r.key} className="space-y-1">
              <div className="flex items-baseline justify-between gap-2 rg-t-md">
                <span className="truncate font-mono font-semibold text-ink" title={r.model}>
                  {r.model}
                </span>
                <span className="shrink-0 font-mono rg-t-xs tabular-nums text-emerald-600 dark:text-emerald-400">
                  {fmtInt(r.accounts_alive)} 活号
                </span>
              </div>
              <div className="h-1 overflow-hidden rounded-full bg-elevated">
                <div
                  className="h-full rounded-full bg-gradient-to-r from-emerald-500 to-teal-400"
                  style={{ width: `${((r.accounts_alive || 0) / maxAlive) * 100}%` }}
                />
              </div>
            </div>
          ))}
        </div>
      )}
    </>
  );

  return (
    <ModuleShell
      title="免费模型"
      sub={`${fmtInt(freeRows.length)} 个免费模型 · ${fmtInt(totalAlive)} 个活号可用`}
      bodyClass="p-3"
      actions={
        <>
          <ViewModeSwitch mode={mode} onChange={setMode} />
          <button type="button" onClick={() => onNavigate('models')} className="btn-apple-ghost rg-navbtn rg-t-sm">
            全部模型 <ChevronRight size={12} />
          </button>
        </>
      }
    >
      {top.length === 0 ? (
        <EmptyState
          title="没有声明免费模型"
          desc="站点配置里以 :free / -free 结尾的模型会出现在这里"
        />
      ) : (
        views
      )}
    </ModuleShell>
  );
}

/** ⑭ 成本估算：账本汇总 */
export function CostModule({ ctx }: { ctx: OverviewCtx }) {
  const { onNavigate } = ctx;
  const { data } = useLedger(true);
  const [mode, setMode] = useModuleViewMode('cost');
  const ov = data?.overview;
  const rate = data?.usd_cny_rate || 7.2;
  const costUsd = ov?.cost_usd || 0;
  const costCny = ov?.cost_cny || costUsd * rate;
  // 按模型拆分成本，让「钱花在哪」可以直观看出来（明细/条形/柱状/环形/折线）
  const costSlices = useMemo(
    () =>
      [...(data?.by_model || [])]
        .filter((m) => m.cost_cny > 0)
        .sort((a, b) => b.cost_cny - a.cost_cny)
        .slice(0, mode === 'detail' ? 6 : 6)
        .map((m) => ({ label: m.model, value: m.cost_cny })),
    [data?.by_model, mode]
  );
  const costTotal = costSlices.reduce((a, s) => a + s.value, 0);

  const views = (
    <>
      {mode === 'bar' && <BarView rows={costSlices} fmt={(v) => fmtCny(v)} palette={['#f59e0b', '#0ea5e9']} />}
      {mode === 'column' && (
        <ColumnView
          rows={costSlices.map((s) => ({
            ...s,
            label: s.label.length > 10 ? s.label.slice(0, 9) + '…' : s.label,
          }))}
          fmt={(v) => fmtCny(v)}
          palette={['#f59e0b', '#f97316', '#ef4444', '#a855f7', '#0ea5e9', '#10b981']}
        />
      )}
      {mode === 'donut' && (
        <DonutView
          rows={costSlices}
          fmt={(v) => fmtCny(v)}
          centerLabel="合计成本"
          centerValue={fmtCny(costTotal)}
          palette={['#f59e0b', '#f97316', '#ef4444', '#a855f7', '#0ea5e9', '#10b981']}
        />
      )}
      {mode === 'line' && <LineView rows={costSlices} fmt={(v) => fmtCny(v)} palette={['#f59e0b']} />}
    </>
  );

  // §4.86：正文高度预算刚好差 3~5px。
  // 这张卡在 1340~1520 窗口下模块高 294px、正文 237px，内容实测却是 240~242px
  // （33px 大数字 + 15.7px 汇率行 + 12px 间距 + 107px 四宫格 + 12px 间距 +
  // 25px 页脚 + 上下内边距），只差 4px 就够让 .rg-mbody 露出滚动条，
  // 整张卡看着像被裁了一刀。把纵向内边距 16 → 12 省出 8px，余量变 4~6px；
  // .rg-mbody 的首尾子元素 margin:auto 会把这点余量上下均分，反而更居中。
  // §4.220：横向也从 16 收到 12 —— 原来这张卡左右比上下各宽 4px，
  // 与首页其余十二张（全 12）并排时左缘多缩进 4px。纵向本来已经是 12，
  // 所以 §4.86 的高度预算一分钱没变，直接写成 p-3。
  return (
    <ModuleShell
      title="成本估算"
      sub={data?.enabled ? '基于用量账本与内置价目表' : '账本未启用，仅为估算'}
      bodyClass="p-3"
      actions={
        <>
          <ViewModeSwitch mode={mode} onChange={setMode} />
          <button type="button" onClick={() => onNavigate('ecosystem')} className="btn-apple-ghost rg-navbtn rg-t-sm">
            账本详情 <ChevronRight size={12} />
          </button>
        </>
      }
    >
      {mode !== 'detail' && costSlices.length > 0 ? (
        views
      ) : (
      <div className="space-y-3">
        <div>
          <div className="rg-fluid-num font-bold leading-none tracking-tight tabular-nums text-ink">
            {fmtCny(costCny)}
          </div>
          <div className="mt-1 font-mono rg-t-sm text-muted">
            ≈ ${costUsd.toFixed(4)} · 汇率 {rate}
          </div>
        </div>
        <div className="grid rg-grid-2 gap-2 rg-t-md">
          <div className="rounded-lg border border-hairline/60 bg-elevated/50 px-2.5 py-1.5">
            <div className="text-muted">请求数</div>
            <div className="font-mono font-semibold tabular-nums text-ink">{fmtCompact(ov?.requests)}</div>
          </div>
          <div className="rounded-lg border border-hairline/60 bg-elevated/50 px-2.5 py-1.5">
            <div className="text-muted">成功率</div>
            <div className="font-mono font-semibold tabular-nums text-ink">
              {(ov?.ok_rate || 0).toFixed(1)}%
            </div>
          </div>
          <div className="rounded-lg border border-hairline/60 bg-elevated/50 px-2.5 py-1.5">
            <div className="text-muted">输入 Token</div>
            <div className="font-mono font-semibold tabular-nums text-ink">{fmtCompact(ov?.prompt_tokens)}</div>
          </div>
          <div className="rounded-lg border border-hairline/60 bg-elevated/50 px-2.5 py-1.5">
            <div className="text-muted">输出 Token</div>
            <div className="font-mono font-semibold tabular-nums text-ink">
              {fmtCompact(ov?.completion_tokens)}
            </div>
          </div>
        </div>
        <div className="flex items-center justify-between border-t border-hairline/60 pt-2 rg-t-sm text-muted">
          <span>价目表 {fmtInt(data?.pricing_total)} 条</span>
          <span>均首字 {fmtMs(ov?.avg_ttft_ms)}</span>
        </div>
      </div>
      )}
    </ModuleShell>
  );
}
