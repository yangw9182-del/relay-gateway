import { useEffect, useMemo, useState } from 'react';
import { Check, Copy, Search } from 'lucide-react';
import { api } from '../lib/api';
import { fmtInt } from '../lib/format';
import type { ModelRow } from '../types';
import { AppleCheckbox, EmptyState, Pill, SegmentedControl } from '../components/Controls';

const FAMILIES = [
  { value: '', label: '全部' },
  { value: 'gpt', label: 'GPT' },
  { value: 'claude', label: 'Claude' },
  { value: 'gemini', label: 'Gemini' },
  { value: 'deepseek', label: 'DeepSeek' },
  { value: 'qwen', label: 'Qwen' },
  { value: 'glm', label: 'GLM' },
];

export function ModelsPage({ onToast }: { onToast: (msg: string) => void }) {
  const [rows, setRows] = useState<ModelRow[]>([]);
  const [q, setQ] = useState('');
  const [family, setFamily] = useState('');
  const [onlyLive, setOnlyLive] = useState(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);

  useEffect(() => {
    void api<{ data: ModelRow[] }>('/api/models')
      .then((d) => setRows(d.data || []))
      .catch(() => {});
  }, []);

  const filtered = useMemo(() => {
    const k = q.trim().toLowerCase();
    return rows.filter((r) => {
      if (onlyLive && !(r.accounts_alive > 0)) return false;
      const name = (r.model || r.key || '').toLowerCase();
      if (family && !name.includes(family)) return false;
      if (!k) return true;
      return name.includes(k) || (r.key || '').toLowerCase().includes(k);
    });
  }, [rows, q, family, onlyLive]);

  const max = Math.max(1, ...filtered.map((r) => r.accounts_alive || 0));

  const copyModel = (id: string) => {
    void navigator.clipboard.writeText(id).then(() => {
      setCopiedId(id);
      onToast(`已复制模型名 ${id}`);
      setTimeout(() => setCopiedId(null), 1400);
    });
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[20px] font-bold tracking-tight text-ink">可用模型</h1>
          <p className="text-[12px] text-muted">
            {fmtInt(filtered.length)} / {fmtInt(rows.length)} 个全池去重模型 · 点击模型名一键复制
          </p>
        </div>
        <div className="flex-1" />
        <SegmentedControl value={family} onChange={setFamily} options={FAMILIES} />
        <label className="flex h-[30px] w-44 items-center gap-1.5 rounded-[9px] border border-hairline bg-surface px-2.5 text-muted focus-within:border-sky-500">
          <Search size={13} />
          <input
            type="search"
            value={q}
            onChange={(e) => setQ(e.target.value)}
            placeholder="过滤模型名"
            className="min-w-0 flex-1 bg-transparent text-[12px] text-ink outline-none"
          />
        </label>
        <AppleCheckbox checked={onlyLive} onChange={setOnlyLive} label="仅有活号" />
      </div>

      <div className="apple-card overflow-hidden">
        <div className="max-h-[calc(100vh-205px)] overflow-auto">
          {!filtered.length ? (
            <EmptyState title="没有匹配的模型" desc="换个关键词或取消「仅有活号」过滤" />
          ) : (
            <table className="w-full border-collapse text-[12.5px]">
              <thead>
                <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
                  <th className="sticky top-0 bg-surface px-4 py-2.5">模型标识</th>
                  <th className="sticky top-0 bg-surface px-3.5 py-2.5">别名与变体</th>
                  <th className="sticky top-0 bg-surface px-3.5 py-2.5 text-right">可用账号</th>
                  <th className="sticky top-0 w-44 bg-surface px-4 py-2.5">冗余容量</th>
                </tr>
              </thead>
              <tbody>
                {filtered.slice(0, 500).map((r) => {
                  const id = r.model || r.key;
                  const al = r.accounts_alive || 0;
                  const sp = (r.spellings || []).filter((x) => x !== r.model);
                  return (
                    <tr
                      key={r.key || r.model}
                      className="border-b border-hairline/45 transition last:border-b-0 hover:bg-elevated/55"
                    >
                      <td className="px-4 py-2.5">
                        <button
                          type="button"
                          onClick={() => copyModel(id)}
                          className="group inline-flex items-center gap-1.5 font-mono font-semibold text-ink hover:text-sky-500"
                        >
                          <span>{id}</span>
                          {copiedId === id ? (
                            <Check size={12} className="text-emerald-500" />
                          ) : (
                            <Copy size={11.5} className="opacity-0 transition group-hover:opacity-70" />
                          )}
                        </button>
                      </td>
                      <td className="px-3.5 py-2.5">
                        <div className="flex flex-wrap gap-1.5">
                          {sp.length ? (
                            <>
                              {sp.slice(0, 4).map((s) => (
                                <span
                                  key={s}
                                  className="rounded-md bg-elevated px-2 py-0.5 font-mono text-[11px] text-muted"
                                >
                                  {s}
                                </span>
                              ))}
                              {sp.length > 4 && (
                                <span className="rounded-md bg-elevated px-2 py-0.5 text-[11px] text-muted">
                                  +{sp.length - 4}
                                </span>
                              )}
                            </>
                          ) : (
                            <span className="text-muted">—</span>
                          )}
                        </div>
                      </td>
                      <td className="px-3.5 py-2.5 text-right">
                        <Pill tone={al > 0 ? 'ok' : 'neutral'}>{fmtInt(al)}</Pill>
                      </td>
                      <td className="px-4 py-2.5">
                        <div className="h-1.5 overflow-hidden rounded-full bg-elevated">
                          <div
                            className="h-full rounded-full bg-gradient-to-r from-sky-500 to-emerald-500"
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
