import { useEffect, useMemo, useState } from 'react';
import { Search } from 'lucide-react';
import { api } from '../lib/api';
import { fmtInt } from '../lib/format';
import type { ModelRow } from '../types';
import { AppleCheckbox, EmptyState, Pill } from '../components/Controls';

export function ModelsPage() {
  const [rows, setRows] = useState<ModelRow[]>([]);
  const [q, setQ] = useState('');
  const [onlyLive, setOnlyLive] = useState(false);

  useEffect(() => {
    void api<{ data: ModelRow[] }>('/api/models')
      .then((d) => setRows(d.data || []))
      .catch(() => {});
  }, []);

  const filtered = useMemo(() => {
    const k = q.trim().toLowerCase();
    return rows.filter((r) => {
      if (onlyLive && !(r.accounts_alive > 0)) return false;
      if (!k) return true;
      return (r.model || '').toLowerCase().includes(k) || (r.key || '').includes(k);
    });
  }, [rows, q, onlyLive]);

  const max = Math.max(1, ...filtered.map((r) => r.accounts_alive || 0));

  return (
    <div className="space-y-3.5">
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[20px] font-bold tracking-tight">可用模型</h1>
          <p className="text-[12px] text-[#86868B]">
            {fmtInt(filtered.length)} / {fmtInt(rows.length)} 个全池去重模型
          </p>
        </div>
        <div className="flex-1" />
        <label className="flex h-[30px] w-48 items-center gap-1.5 rounded-[8px] border border-black/[0.08] bg-white px-2.5 text-[#86868B] focus-within:border-[#007AFF] focus-within:ring-2 focus-within:ring-[#007AFF]/20 dark:border-white/[0.1] dark:bg-[#2C2C2E]">
          <Search size={13} />
          <input
            type="search"
            value={q}
            onChange={(e) => setQ(e.target.value)}
            placeholder="过滤模型名"
            className="min-w-0 flex-1 bg-transparent text-[12px] text-[#1D1D1F] outline-none dark:text-[#F5F5F7]"
          />
        </label>
        <AppleCheckbox checked={onlyLive} onChange={setOnlyLive} label="仅有活号" />
      </div>

      <div className="apple-card overflow-hidden">
        <div className="max-h-[calc(100vh-195px)] overflow-auto">
          {!filtered.length ? (
            <EmptyState title="没有匹配的模型" desc="换个关键词或取消「仅有活号」过滤" />
          ) : (
            <table className="w-full border-collapse text-[12.5px]">
              <thead>
                <tr className="border-b border-black/[0.07] text-left text-[11px] font-semibold text-[#86868B] dark:border-white/[0.08]">
                  <th className="sticky top-0 bg-white px-4 py-2.5 dark:bg-[#1C1C1E]">模型</th>
                  <th className="sticky top-0 bg-white px-3.5 py-2.5 dark:bg-[#1C1C1E]">别名与变体</th>
                  <th className="sticky top-0 bg-white px-3.5 py-2.5 text-right dark:bg-[#1C1C1E]">可用账号</th>
                  <th className="sticky top-0 w-40 bg-white px-4 py-2.5 dark:bg-[#1C1C1E]">全池占比</th>
                </tr>
              </thead>
              <tbody>
                {filtered.slice(0, 500).map((r) => {
                  const al = r.accounts_alive || 0;
                  const sp = (r.spellings || []).filter((x) => x !== r.model);
                  return (
                    <tr
                      key={r.key || r.model}
                      className="border-b border-black/[0.05] transition hover:bg-black/[0.03] last:border-b-0 dark:border-white/[0.05] dark:hover:bg-white/[0.04]"
                    >
                      <td className="px-4 py-2.5 font-mono font-semibold">{r.model || r.key}</td>
                      <td className="px-3.5 py-2.5">
                        <div className="flex flex-wrap gap-1.5">
                          {sp.length ? (
                            <>
                              {sp.slice(0, 4).map((s) => (
                                <span
                                  key={s}
                                  className="rounded-md bg-black/[0.055] px-2 py-0.5 font-mono text-[11px] text-[#515154] dark:bg-white/[0.08] dark:text-[#AEAEB2]"
                                >
                                  {s}
                                </span>
                              ))}
                              {sp.length > 4 && (
                                <span className="rounded-md bg-black/[0.055] px-2 py-0.5 text-[11px] text-[#86868B] dark:bg-white/[0.08]">
                                  +{sp.length - 4}
                                </span>
                              )}
                            </>
                          ) : (
                            <span className="text-[#86868B]">—</span>
                          )}
                        </div>
                      </td>
                      <td className="px-3.5 py-2.5 text-right">
                        <Pill tone={al > 0 ? 'ok' : 'bad'}>{fmtInt(al)}</Pill>
                      </td>
                      <td className="px-4 py-2.5">
                        <div className="h-1.5 overflow-hidden rounded-full bg-black/[0.07] dark:bg-white/[0.09]">
                          <div
                            className="h-full rounded-full bg-gradient-to-r from-[#3294FF] to-[#007AFF]"
                            style={{ width: `${(al / max) * 100}%` }}
                          />
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      </div>
    </div>
  );
}
