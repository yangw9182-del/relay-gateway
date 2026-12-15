import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  ChevronLeft,
  ChevronRight,
  Download,
  RefreshCw,
  Search,
  Trash2,
  X,
} from 'lucide-react';
import { api, getGatewayBase, getEntryKey, post } from '../lib/api';
import { fmtClock, fmtCompact, fmtInt, fmtMs } from '../lib/format';
import { AppleCheckbox, AppleSwitch, EmptyState, ErrorState, LoadingState, Pill, SegmentedControl } from '../components/Controls';
import { CallsTable } from '../components/CallsTable';
import { SlideToConfirm } from '../components/Interactions';
import { Num } from '../components/overview/CountUp';
import type { CallItem } from '../types';

type RangeKey = 'all' | '1h' | '24h' | '7d';

interface HistRow extends CallItem {
  /** 落库时间（毫秒） */
  ts: number;
  provider?: string;
  cost_usd?: number;
}

interface HistSummary {
  total: number;
  ok: number;
  fail: number;
  avg_ms: number;
  ttft_avg_ms: number;
  prompt_tokens: number;
  completion_tokens: number;
  cached_tokens: number;
  cost_usd: number;
}

interface HistResponse {
  ok: boolean;
  enabled: boolean;
  total: number;
  summary: HistSummary;
  rows: HistRow[];
  providers: string[];
  config: { max_rows: number };
  rows_stored: number;
  ledger_enabled: boolean;
}

const PAGE_SIZE = 50;

function rangeToFrom(key: RangeKey): number | undefined {
  const now = Date.now();
  if (key === '1h') return now - 3600_000;
  if (key === '24h') return now - 86400_000;
  if (key === '7d') return now - 7 * 86400_000;
  return undefined;
}

export function CallHistoryPage({ onToast }: { onToast: (m: string, k?: 'ok' | 'warn' | 'bad') => void }) {
  const [data, setData] = useState<HistResponse | null>(null);
  const [loading, setLoading] = useState(false);
  /** 拉取失败且手上没有旧数据时才显示错误态；有旧数据就静默保留，避免翻页闪空 */
  const [failed, setFailed] = useState(false);
  const [page, setPage] = useState(0);
  const [range, setRange] = useState<RangeKey>('24h');
  const [onlyFail, setOnlyFail] = useState(false);
  const [provider, setProvider] = useState('');
  const [model, setModel] = useState('');
  const [q, setQ] = useState('');
  const [qDraft, setQDraft] = useState('');
  const [maxRows, setMaxRows] = useState(50_000);
  const [enabled, setEnabled] = useState(false);
  const [busyCfg, setBusyCfg] = useState(false);
  const [expanded, setExpanded] = useState<string | null>(null);
  /** 清空是重量级不可撤销操作：不放 window.confirm，改走「滑动确认」。 */
  const [confirmClear, setConfirmClear] = useState(false);
  const reqId = useRef(0);

  const query = useCallback(
    (targetPage: number) => {
      const params = new URLSearchParams();
      const from = rangeToFrom(range);
      if (from) params.set('from', String(Math.floor(from / 1000)));
      params.set('limit', String(PAGE_SIZE));
      params.set('offset', String(targetPage * PAGE_SIZE));
      if (onlyFail) params.set('only_fail', '1');
      if (provider) params.set('provider', provider);
      if (model) params.set('model', model);
      if (q) params.set('q', q);
      return `/api/calls/history?${params.toString()}`;
    },
    [range, onlyFail, provider, model, q]
  );

  const load = useCallback(
    async (targetPage = page) => {
      const my = ++reqId.current;
      setLoading(true);
      try {
        const res = await api<HistResponse>(query(targetPage));
        if (my !== reqId.current) return;
        setData(res);
        setEnabled(res.enabled);
        setMaxRows(res.config?.max_rows || 50_000);
        setPage(targetPage);
        setFailed(false);
      } catch (e) {
        if (my !== reqId.current) return;
        setFailed(true);
        onToast(e instanceof Error ? e.message : '调用历史加载失败', 'bad');
      } finally {
        if (my === reqId.current) setLoading(false);
      }
    },
    [query, page, onToast]
  );

  // 筛选条件变化时回到第一页重查
  useEffect(() => {
    void load(0);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [range, onlyFail, provider, model, q]);

  const saveConfig = useCallback(
    async (nextEnabled: boolean, nextMax?: number) => {
      setBusyCfg(true);
      try {
        const res = await post<{ ok: boolean; enabled: boolean; max_rows: number; rows_stored: number }>(
          '/api/calls/history/config',
          { enabled: nextEnabled, ...(nextMax != null ? { max_rows: nextMax } : {}) }
        );
        setEnabled(res.enabled);
        setMaxRows(res.max_rows);
        onToast(res.enabled ? '调用历史记录已开启' : '调用历史记录已关闭');
        void load(0);
      } catch (e) {
        onToast(e instanceof Error ? e.message : '配置保存失败', 'bad');
      } finally {
        setBusyCfg(false);
      }
    },
    [load, onToast]
  );

  const exportCsv = useCallback(async () => {
    try {
      const url = new URL(getGatewayBase() + '/api/calls/export');
      const from = rangeToFrom(range);
      if (from) url.searchParams.set('from', String(Math.floor(from / 1000)));
      if (onlyFail) url.searchParams.set('only_fail', '1');
      if (provider) url.searchParams.set('provider', provider);
      if (model) url.searchParams.set('model', model);
      if (q) url.searchParams.set('q', q);
      url.searchParams.set('limit', '50000');

      const key = getEntryKey();
      const r = await fetch(url.toString(), {
        headers: key ? { authorization: `Bearer ${key}` } : {},
      });
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      const blob = await r.blob();
      const a = document.createElement('a');
      a.href = URL.createObjectURL(blob);
      const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19);
      a.download = `call-history-${stamp}.csv`;
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 2000);
      onToast('CSV 已导出');
    } catch (e) {
      onToast(e instanceof Error ? e.message : '导出失败', 'bad');
    }
  }, [range, onlyFail, provider, model, q, onToast]);

  const clearAll = useCallback(async () => {
    try {
      await api('/api/calls/history', { method: 'DELETE' });
      onToast('调用历史已清空');
      setConfirmClear(false);
      void load(0);
    } catch (e) {
      onToast(e instanceof Error ? e.message : '清空失败', 'bad');
    }
  }, [load, onToast]);

  const rows = data?.rows || [];
  const total = data?.total || 0;
  const summary = data?.summary;
  const pageCount = Math.max(1, Math.ceil(total / PAGE_SIZE));
  const providers = data?.providers || [];

  // 前端把 provider/cost 补进 CallItem 供 CallsTable 渲染
  const tableRows = useMemo(
    () =>
      rows.map((r) => ({
        ...r,
        note: [r.note, r.cost_usd ? `$${(r.cost_usd || 0).toFixed(6)}` : '']
          .filter(Boolean)
          .join(' · '),
      })),
    [rows]
  );

  const activeFilters = [range !== 'all', onlyFail, !!provider, !!model, !!q].filter(Boolean).length;

  return (
    <div className="rg-page-fit gap-3">
      {/* §4.100：页头从卡里提出来，与其它页面统一成「画布上的 h1 + 副标题」。
          之前标题在卡内 p-4 里，h1 顶边比别的页面低 17px，切页时标题会跳。 */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          {/* §4.87：原本是 18px，比其它页面的 20px 小一档，也就没命中
              统一的 accent 短柱规则。这里对齐到 20px，标题层级全站一致。 */}
          <h1 className="text-[20px] font-bold tracking-tight text-ink">调用历史</h1>
          <p className="text-[12px] text-muted">
            逐条调用落到本地 SQLite · 可按时间、商家、模型与账号 / 站点追溯，支持导出 CSV
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Pill tone={enabled ? 'ok' : 'neutral'}>{enabled ? '持久化已开启' : '未开启'}</Pill>
        </div>
      </div>

      {/* 容量与动作 */}
      <div className="apple-card p-4">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0">
            {data ? (
              <div className="flex flex-wrap items-center gap-x-4 gap-y-1 font-mono text-[11px] text-muted">
                <span>
                  已存 <b className="text-ink">{fmtCompact(data.rows_stored)}</b> 行
                </span>
                <span>
                  上限 <b className="text-ink">{fmtCompact(maxRows)}</b> 行
                </span>
                <span>账本 {data.ledger_enabled ? '已启用' : '未启用'}</span>
                {!enabled && <span>开启后每次调用都会写入本地数据库</span>}
              </div>
            ) : (
              <div className="text-[11px] text-muted">开启后每次调用都会写入本地数据库</div>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <div className="flex items-center gap-2 rounded-lg border border-hairline/70 bg-elevated/60 px-2.5 py-1.5">
              <span className="text-[11.5px] text-muted">记录开关</span>
              <AppleSwitch
                label="记录调用历史"
                checked={enabled}
                onChange={(v) => void saveConfig(v, maxRows)}
                disabled={busyCfg}
              />
            </div>
            <select
              value={maxRows}
              onChange={(e) => {
                const v = Number(e.target.value);
                setMaxRows(v);
                if (enabled) void saveConfig(true, v);
              }}
              className="h-[30px] rounded-[10px] border border-hairline/70 bg-elevated/60 px-2 text-[12px] text-ink"
              title="保留行数上限"
              aria-label="保留行数上限"
            >
              {[10_000, 50_000, 200_000, 500_000].map((n) => (
                <option key={n} value={n}>
                  保留 {fmtCompact(n)} 行
                </option>
              ))}
            </select>
            <button type="button" onClick={exportCsv} className="btn-apple-secondary" disabled={!total}>
              <Download size={13} />
              导出 CSV
            </button>
            <button
              type="button"
              onClick={() => void load(page)}
              className="btn-apple-secondary"
              disabled={loading}
            >
              <RefreshCw size={13} className={loading ? 'animate-spin' : ''} />
              刷新
            </button>
            <button
              type="button"
              onClick={() => setConfirmClear((v) => !v)}
              className="btn-apple-secondary text-rose-500"
              disabled={!total}
            >
              <Trash2 size={13} />
              清空
            </button>
          </div>
        </div>

        {confirmClear && total > 0 && (
          <div className="mt-3 flex items-center gap-3 rounded-xl border border-rose-500/30 bg-rose-500/[0.06] px-3 py-2">
            <span className="min-w-0 flex-1 text-[11.5px] leading-snug text-rose-600 dark:text-rose-400">
              清空后无法恢复。按住滑块拖到最右端确认，或直接取消。
            </span>
            <div className="w-[190px] shrink-0">
              <SlideToConfirm label="拖到右端清空" doneLabel="正在清空" onConfirm={() => void clearAll()} />
            </div>
            <button
              type="button"
              onClick={() => setConfirmClear(false)}
              className="btn-apple-secondary shrink-0"
            >
              取消
            </button>
          </div>
        )}

        {/* 汇总条
            §4.144：五个纯数字格改用 <Num>（数字从 0 滚到目标值，260ms / 首挂载 320ms），
            与首页 KPI 卡同一套字形与时序。Token 是「a / b」复合字符串、成本带 $ 前缀，
            前者仍走字符串通道（两段各自滚动会出现不同步的观感），后者走 prefix + fmt。 */}
        {summary && total > 0 && (
          <div className="mt-3 grid grid-cols-2 gap-2 border-t border-hairline/60 pt-3 sm:grid-cols-4 lg:grid-cols-7">
            <SumCell label="总调用" num={summary.total} fmt={fmtInt} />
            <SumCell label="成功" num={summary.ok} fmt={fmtInt} tone="emerald" />
            <SumCell label="失败" num={summary.fail} fmt={fmtInt} tone="rose" />
            <SumCell label="均耗时" num={summary.avg_ms} fmt={fmtMs} />
            <SumCell label="均首字" num={summary.ttft_avg_ms} fmt={fmtMs} />
            <SumCell label="Token" value={`${fmtCompact(summary.prompt_tokens)} / ${fmtCompact(summary.completion_tokens)}`} />
            <SumCell
              label="估算成本"
              num={summary.cost_usd || 0}
              fmt={(v) => v.toFixed(4)}
              prefix="$"
            />
          </div>
        )}
      </div>

      {/* 筛选器
          §4.108：这是「紧凑单行条」而不是内容卡 —— 里面只有一行控件。
          原来写 p-3（四边 12px），横向 12 与上层页面卡（p-4 = 16px）差 4px，
          条内的 SegmentedControl 左边界比下面表格的左边界缩进少了 4px。
          统一成 px-4 py-3：横向跟页面卡对齐，纵向仍保持紧凑。 */}
      <div className="apple-card flex flex-wrap items-center gap-2 px-4 py-3">
        <SegmentedControl<RangeKey>
          ariaLabel="时间范围"
          value={range}
          onChange={setRange}
          options={[
            { value: 'all', label: '全部' },
            { value: '1h', label: '1 小时' },
            { value: '24h', label: '24 小时' },
            { value: '7d', label: '7 天' },
          ]}
        />
        <AppleCheckbox checked={onlyFail} onChange={setOnlyFail} label="只看失败" />
        <select
          value={provider}
          onChange={(e) => setProvider(e.target.value)}
          aria-label="商家筛选"
          className="h-[28px] max-w-[180px] rounded-[10px] border border-hairline/70 bg-elevated/60 px-2 text-[12px] text-ink"
        >
          <option value="">全部商家</option>
          {providers.map((p) => (
            <option key={p} value={p}>
              {p}
            </option>
          ))}
        </select>
        <input
          aria-label="按模型筛选"
          value={model}
          onChange={(e) => setModel(e.target.value)}
          placeholder="模型（模糊）"
          className="h-[28px] w-[150px] rounded-[10px] border border-hairline/70 bg-elevated/60 px-2 text-[12px] text-ink"
        />
        <div className="flex h-[28px] items-center gap-1 rounded-lg border border-hairline/70 bg-elevated/60 px-2">
          <Search size={12} className="text-muted" />
          <input
            aria-label="按账号、站点或备注筛选"
            value={qDraft}
            onChange={(e) => setQDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') setQ(qDraft.trim());
            }}
            placeholder="账号 / 站点 / 备注"
            className="w-[140px] bg-transparent text-[12px] text-ink outline-none"
          />
          {qDraft && (
            /* §4.168：图标按钮补可读名。里面只有一个 12px 的叉，读屏念出来是
               个没有名字的「按钮」；title 给鼠标悬停，aria-label 给读屏，
               成对写是全站惯例（见 TitleBar 三个窗口按钮）。 */
            <button
              type="button"
              title="清空搜索"
              aria-label="清空搜索"
              onClick={() => {
                setQDraft('');
                setQ('');
              }}
              className="text-muted hover:text-ink"
            >
              <X size={12} />
            </button>
          )}
        </div>
        {activeFilters > 0 && (
          <button
            type="button"
            onClick={() => {
              setRange('all');
              setOnlyFail(false);
              setProvider('');
              setModel('');
              setQ('');
              setQDraft('');
            }}
            /* §4.215：这个按钮只有 17.3px 高、且没有任何命中区外扩 —— 是筛选行里
               最容易点空的一个（它左边紧挨着搜索框，上下都是 28px 行里的留白）。
               `rg-hit24` 把命中区纵向撑到 24px，视觉不变。 */
            className="rg-hit24 text-[11.5px] font-medium text-sky-500 underline decoration-transparent transition-colors duration-150 hover:decoration-current"
          >
            清除 {activeFilters} 项筛选
          </button>
        )}
        <span className="ml-auto font-mono text-[11px] text-muted">
          共 {fmtInt(total)} 条 · 第 {page + 1}/{pageCount} 页
        </span>
      </div>

      {/* 表格 —— §4.88：整卡吃满剩余高度（详见 index.css 的 .rg-page-fit 注释）。
          原来是 max-h-[calc(100vh-330px)]，330 是手算的「开关卡+筛选条+分页」高度。
          注意空态仍走外层普通块，不进弹性层，避免「没有数据时表格被拉成一整屏」。 */}
      <div className={`apple-card overflow-hidden ${rows.length ? 'rg-fill' : ''}`}>
        {loading && !rows.length ? (
          <LoadingState text="正在加载调用历史…" />
        ) : failed && !rows.length ? (
          <ErrorState desc="调用历史没能取到，可能是网关暂时不可达。" onRetry={() => void load(page)} />
        ) : !rows.length ? (
          <EmptyState
            title={enabled ? '当前筛选下没有记录' : '调用历史未开启'}
            desc={
              enabled
                ? '试试放宽时间范围或清空筛选条件'
                : '打开右上角「记录开关」后，每次调用都会写入本地数据库'
            }
          />
        ) : (
          <div className="rg-fill-body">
            <CallsTable
              label="调用历史"
              rows={tableRows}
              onInspectSite={() => {
                /* 历史页不跳站点面板 */
              }}
            />
          </div>
        )}
      </div>

      {/* 分页 */}
      {total > PAGE_SIZE && (
        <div className="flex items-center justify-center gap-2">
          <button
            type="button"
            onClick={() => void load(Math.max(0, page - 1))}
            disabled={page <= 0 || loading}
            className="btn-apple-secondary"
          >
            <ChevronLeft size={14} /> 上一页
          </button>
          <span className="font-mono text-[12px] text-muted">
            {page + 1} / {pageCount}
          </span>
          <button
            type="button"
            onClick={() => void load(Math.min(pageCount - 1, page + 1))}
            disabled={page >= pageCount - 1 || loading}
            className="btn-apple-secondary"
          >
            下一页 <ChevronRight size={14} />
          </button>
        </div>
      )}
    </div>
  );
}

/**
 * §4.144 汇总条单元格。
 *
 * 两条渲染通道：
 * - `num` 给了数字 → 交给 `<Num>`（数字滚动 260ms，首挂载 320ms 与卡片入场错开），
 *   千分位/单位/小数位由 `fmt` 决定，货币等前缀用 `prefix`；
 * - 只给 `value` → 原样输出字符串（Token 的「a / b」这种复合体无法拆分滚动，
 *   拆成两个 Num 会各自计时、肉眼能看出两段不同步）。
 *
 * 字形：外层 `font-mono` 由 `<Num>` 的 span 继承，不给 Num 传 font-mono，
 * 否则会多一层同族字体声明（等于什么都没改，还多一次样式计算）。
 */
function SumCell({
  label,
  value,
  num,
  fmt,
  prefix,
  suffix,
  tone,
}: {
  label: string;
  value?: string;
  num?: number | null;
  fmt?: (n: number) => string;
  prefix?: string;
  suffix?: string;
  tone?: 'emerald' | 'rose';
}) {
  const cls =
    tone === 'emerald' ? 'text-emerald-600 dark:text-emerald-400' : tone === 'rose' ? 'text-rose-500' : 'text-ink';
  return (
    <div className="min-w-0">
      <div className="text-[10.5px] text-muted">{label}</div>
      <div className={`truncate font-mono text-[13px] font-semibold tabular-nums ${cls}`}>
        {num !== undefined ? <Num value={num} fmt={fmt} prefix={prefix} suffix={suffix} /> : value}
      </div>
    </div>
  );
}
