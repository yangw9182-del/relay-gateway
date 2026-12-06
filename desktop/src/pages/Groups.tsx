import { useCallback, useEffect, useState } from 'react';
import { ChevronRight } from 'lucide-react';
import { api } from '../lib/api';
import { fmtInt, pct } from '../lib/format';
import type { GroupRow } from '../types';
import { AppleCheckbox, EmptyState, Pill, SegmentedControl } from '../components/Controls';

export function GroupsPage({
  query,
  onInspect,
}: {
  query: string;
  onInspect: (gid: string) => void;
}) {
  const [tier, setTier] = useState('');
  const [alive, setAlive] = useState(true);
  const [enabled, setEnabled] = useState(false);
  const [offset, setOffset] = useState(0);
  const [total, setTotal] = useState(0);
  const [rows, setRows] = useState<GroupRow[]>([]);
  const limit = 50;

  useEffect(() => {
    setOffset(0);
  }, [query, tier, alive, enabled]);

  const load = useCallback(async () => {
    const qs = new URLSearchParams();
    qs.set('offset', String(offset));
    qs.set('limit', String(limit));
    if (query) qs.set('q', query);
    if (alive) qs.set('alive', '1');
    if (enabled) qs.set('enabled', '1');
    if (tier) qs.set('tier', tier);
    try {
      const d = await api<{ total: number; data: GroupRow[] }>('/api/groups?' + qs.toString());
      setTotal(d.total || 0);
      setRows(d.data || []);
    } catch {
      /* ignore */
    }
  }, [offset, query, alive, enabled, tier]);

  useEffect(() => {
    void load();
  }, [load]);

  const from = total ? offset + 1 : 0;
  const to = Math.min(offset + limit, total);

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[20px] font-bold tracking-tight text-ink">接入站点</h1>
          <p className="text-[12px] text-muted">
            共 {fmtInt(total)} 个匹配站点 · 点击任意行打开右侧详情与实时测通面板
          </p>
        </div>
        <div className="flex-1" />
        <SegmentedControl
          value={tier}
          onChange={setTier}
          options={[
            { value: '', label: '全部' },
            { value: 'fast', label: '快速' },
            { value: 'normal', label: '普通' },
            { value: 'slow', label: '慢速' },
            { value: 'none', label: '未分级' },
          ]}
        />
        <AppleCheckbox checked={alive} onChange={setAlive} label="仅可用" />
        <AppleCheckbox checked={enabled} onChange={setEnabled} label="仅启用" />
      </div>

      <div className="apple-card overflow-hidden">
        <div className="max-h-[calc(100vh-225px)] overflow-auto">
          {!rows.length ? (
            <EmptyState title="没有匹配的站点" desc="尝试放宽层级或取消「仅可用」筛选条件" />
          ) : (
            <table className="w-full border-collapse text-[12.5px]">
              <thead>
                <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
                  <th className="sticky top-0 bg-surface px-4 py-2.5">站点</th>
                  <th className="sticky top-0 bg-surface px-3.5 py-2.5">层级</th>
                  <th className="sticky top-0 bg-surface px-3.5 py-2.5">活号占比</th>
                  <th className="sticky top-0 bg-surface px-3.5 py-2.5 text-right">成功</th>
                  <th className="sticky top-0 bg-surface px-3.5 py-2.5 text-right">失败</th>
                  <th className="sticky top-0 bg-surface px-3.5 py-2.5">出口</th>
                  <th className="sticky top-0 bg-surface px-4 py-2.5">状态</th>
                  <th className="sticky top-0 w-8 bg-surface px-3 py-2.5"></th>
                </tr>
              </thead>
              <tbody>
                {rows.map((r) => {
                  const tierName =
                    r.tier === 'fast'
                      ? '快速'
                      : r.tier === 'normal'
                        ? '普通'
                        : r.tier === 'slow'
                          ? '慢速'
                          : '未分级';
                  const tierTone = r.tier === 'fast' ? 'ok' : r.tier === 'normal' ? 'info' : r.tier === 'slow' ? 'warn' : 'neutral';
                  const ratio = pct(r.alive || 0, Math.max(1, r.accounts || 1));
                  const statusEl = !r.enabled ? (
                    <Pill>已停用</Pill>
                  ) : r.alive > 0 ? (
                    <Pill tone="ok">{r.alive} 活</Pill>
                  ) : r.cooled > 0 ? (
                    <Pill tone="warn">冷却 {r.cooled}</Pill>
                  ) : (
                    <Pill tone="bad">无活号</Pill>
                  );
                  return (
                    <tr
                      key={r.id}
                      onClick={() => onInspect(r.id)}
                      className="cursor-pointer border-b border-hairline/45 transition last:border-b-0 hover:bg-elevated/60"
                    >
                      <td className="px-4 py-2.5">
                        <div className="font-semibold text-ink">{r.name || r.id}</div>
                        <div className="font-mono text-[11px] text-muted">{r.path || r.id}</div>
                      </td>
                      <td className="px-3.5 py-2.5">
                        <Pill tone={tierTone}>{tierName}</Pill>
                      </td>
                      <td className="px-3.5 py-2.5">
                        <div className="flex w-28 items-center gap-2">
                          <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-elevated">
                            <div
                              className={`h-full rounded-full ${r.alive > 0 ? 'bg-emerald-500' : 'bg-zinc-400'}`}
                              style={{ width: `${ratio}%` }}
                            />
                          </div>
                          <span className="font-mono text-[11.5px] tabular-nums text-muted">
                            {r.alive}/{r.accounts}
                          </span>
                        </div>
                      </td>
                      <td className="px-3.5 py-2.5 text-right font-mono tabular-nums text-ink">{fmtInt(r.ok)}</td>
                      <td className="px-3.5 py-2.5 text-right font-mono tabular-nums text-muted">{fmtInt(r.fail)}</td>
                      <td className="px-3.5 py-2.5">
                        {r.use_proxy ? <Pill tone="info">代理</Pill> : <Pill>直连</Pill>}
                      </td>
                      <td className="px-4 py-2.5">{statusEl}</td>
                      <td className="px-3 py-2.5 text-muted/60">
                        <ChevronRight size={14} />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
        <div className="flex items-center justify-between border-t border-hairline/70 px-4 py-2.5 text-[12px] text-muted tabular-nums">
          <span>
            第 {fmtInt(from)}–{fmtInt(to)} 条 · 共 {fmtInt(total)} 站
          </span>
          <div className="flex gap-2">
            <button
              type="button"
              className="btn-apple-secondary px-3 py-1 text-[11.5px]"
              disabled={offset <= 0}
              onClick={() => setOffset((o) => Math.max(0, o - limit))}
            >
              上一页
            </button>
            <button
              type="button"
              className="btn-apple-secondary px-3 py-1 text-[11.5px]"
              disabled={offset + limit >= total}
              onClick={() => setOffset((o) => o + limit)}
            >
              下一页
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
