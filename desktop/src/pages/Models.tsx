import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Check, Copy, Play, Search, Star } from 'lucide-react';
import { api, getEntryKey, post } from '../lib/api';
import { fmtInt, fmtMs } from '../lib/format';
import type { ModelRow } from '../types';
import { AppleCheckbox, EmptyState, ErrorState, LoadingState, Pill, SegmentedControl } from '../components/Controls';

const FAMILIES = [
  { value: '', label: '全部' },
  { value: 'gpt', label: 'GPT' },
  { value: 'claude', label: 'Claude' },
  { value: 'gemini', label: 'Gemini' },
  { value: 'deepseek', label: 'DeepSeek' },
  { value: 'qwen', label: 'Qwen' },
  { value: 'glm', label: 'GLM' },
];

export function ModelsPage({
  onToast,
  onAskKey,
}: {
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  onAskKey?: () => void;
}) {
  const [rows, setRows] = useState<ModelRow[]>([]);
  const [exposedList, setExposedList] = useState<string[]>([]);
  const [q, setQ] = useState('');
  const [family, setFamily] = useState('');
  const [onlyLive, setOnlyLive] = useState(false);
  const [onlyExposed, setOnlyExposed] = useState(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  /** 复制态复位定时器：卸载时清掉，避免对已卸载组件 setState */
  const copiedTimer = useRef<number | null>(null);
  const [testingId, setTestingId] = useState<string | null>(null);
  const [testResults, setTestResults] = useState<Record<string, { ok: boolean; ms: number; msg: string }>>({});
  /** 'loading' | 'ok' | 'error'：模型清单首次加载要拉 20 万条，慢的时候别显示「没有匹配的模型」 */
  const [phase, setPhase] = useState<'loading' | 'ok' | 'error'>('loading');

  const loadModels = useCallback(async () => {
    try {
      const [mRes, eRes] = await Promise.all([
        api<{ data: ModelRow[] }>('/api/models'),
        api<{ exposed_models: string[] }>('/api/models/exposed').catch(() => ({ exposed_models: [] })),
      ]);
      setRows(mRes.data || []);
      setExposedList(eRes.exposed_models || []);
      setPhase('ok');
    } catch {
      setPhase((p) => (p === 'ok' ? 'ok' : 'error'));
    }
  }, []);

  useEffect(() => {
    void loadModels();
  }, [loadModels]);

  const filtered = useMemo(() => {
    const k = q.trim().toLowerCase();
    return rows.filter((r) => {
      if (onlyLive && !(r.accounts_alive > 0)) return false;
      if (onlyExposed && !r.exposed) return false;
      const name = (r.model || r.key || '').toLowerCase();
      if (family && !name.includes(family)) return false;
      if (!k) return true;
      return name.includes(k) || (r.key || '').toLowerCase().includes(k);
    });
  }, [rows, q, family, onlyLive, onlyExposed]);

  const max = Math.max(1, ...filtered.map((r) => r.accounts_alive || 0));

  const copyModel = (id: string) => {
    void navigator.clipboard.writeText(id).then(() => {
      setCopiedId(id);
      onToast(`已复制模型名 ${id}`);
      if (copiedTimer.current !== null) window.clearTimeout(copiedTimer.current);
      copiedTimer.current = window.setTimeout(() => {
        copiedTimer.current = null;
        setCopiedId(null);
      }, 1400);
    });
  };

  useEffect(() => {
    return () => {
      if (copiedTimer.current !== null) {
        window.clearTimeout(copiedTimer.current);
        copiedTimer.current = null;
      }
    };
  }, []);

  const toggleExposed = async (modelId: string, currentlyExposed: boolean) => {
    if (!getEntryKey()) {
      onToast('修改精选白名单需要先设置入口密钥', 'warn');
      onAskKey?.();
      return;
    }
    const next = currentlyExposed
      ? exposedList.filter((m) => m.toLowerCase() !== modelId.toLowerCase())
      : [...exposedList, modelId];
    try {
      const r = await post<{ exposed_models: string[] }>('/api/models/exposed', { models: next });
      setExposedList(r.exposed_models || next);
      onToast(
        currentlyExposed
          ? `已从对外精选清单移出 ${modelId}`
          : `已加入对外精选清单：${modelId}`
      );
      await loadModels();
    } catch (e: any) {
      onToast(e?.message || '保存精选白名单失败', 'bad');
    }
  };

  const testModel = async (modelId: string) => {
    if (!getEntryKey()) {
      onToast('在线试调需要先设置入口密钥', 'warn');
      onAskKey?.();
      return;
    }
    setTestingId(modelId);
    try {
      const r = await post<{ ok: boolean; ms: number; status: number; reply?: string }>('/api/test', {
        model: modelId,
        prompt: 'Reply with a single word: OK',
      });
      setTestResults((prev) => ({
        ...prev,
        [modelId]: {
          ok: !!r.ok,
          ms: r.ms || 0,
          msg: r.ok ? `${fmtMs(r.ms)} · ${r.reply?.slice(0, 28) || 'OK'}` : `HTTP ${r.status}`,
        },
      }));
      onToast(
        r.ok ? `${modelId} 实测成功 (${fmtMs(r.ms)})` : `${modelId} 测试失败 (HTTP ${r.status})`,
        r.ok ? 'ok' : 'bad'
      );
    } catch (e: any) {
      onToast(e?.message || '测试失败', 'bad');
    } finally {
      setTestingId(null);
    }
  };

  return (
    <div className="rg-page-fit">
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[20px] font-bold tracking-tight text-ink">可用模型</h1>
          <p className="text-[12px] text-muted">
            {fmtInt(filtered.length)} / {fmtInt(rows.length)} 个去重模型
            {exposedList.length > 0 ? ` · 精选白名单 ${exposedList.length} 个（/v1/models 仅暴露精选）` : ' · 点击模型名复制，星标设精选，支持在线实测'}
          </p>
        </div>
        {/* §4.209：搜索框原来排在 SegmentedControl 之后，于是 871 主窗（内容区 590px）
            里剩下的顺序变成「标题 + flex-1 占位 → 筛选段 + 搜索框 → 两个勾选框」，
            按 flex-wrap 逐行填，最后一组被挤到第三行，页头实测 124px —— 全站最高，
            比「监控与流水」的 94 还多一行，一眼看去就是这页比别的页「矮不下去」。
            把搜索框提到 spacer 之前，590px 一行就装得下「标题 346 + 搜索 176 + 间距」，
            第二行再装「筛选段 384 + 两个勾选框 164 + 间距 = 548」，页头 124 → 94px，
            与其它带筛选行的页面同档；1300px 宽窗仍是 48px 单行，不会反向变高。
            行数应当由内容量决定，而不是由源码里谁写在前面决定。 */}
        <label className="flex h-[30px] w-44 items-center gap-1.5 rounded-[10px] border border-hairline bg-surface px-2.5 text-muted focus-within:border-sky-500">
          <Search size={13} />
          <input
            aria-label="过滤模型名"
            type="search"
            value={q}
            onChange={(e) => setQ(e.target.value)}
            placeholder="过滤模型名"
            className="min-w-0 flex-1 bg-transparent text-[12px] text-ink outline-none"
          />
        </label>
        <div className="flex-1" />
        <SegmentedControl value={family} onChange={setFamily} options={FAMILIES} ariaLabel="模型系列筛选" />
        <AppleCheckbox checked={onlyLive} onChange={setOnlyLive} label="仅有活号" />
        <AppleCheckbox checked={onlyExposed} onChange={setOnlyExposed} label="仅看精选" />
      </div>

      {/* §4.88：表格卡吃满剩余高度（详见 index.css 的 .rg-page-fit 注释）。
          原来是 max-h-[calc(100vh-205px)]。 */}
      <div className="apple-card rg-fill overflow-hidden">
        <div className="rg-fill-body">
          {phase === 'loading' && !rows.length ? (
            <LoadingState text="正在加载模型清单…" />
          ) : phase === 'error' && !rows.length ? (
            <ErrorState desc="模型清单没能取到，稍后重试或检查网关状态。" onRetry={() => void loadModels()} />
          ) : !filtered.length ? (
            <EmptyState title="没有匹配的模型" desc="换个关键词或调整过滤条件" />
          ) : (
<table aria-label="模型清单" className="w-full border-collapse text-[12.5px]">
              <thead>
                <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
                  <th className="sticky top-0 bg-surface px-3 py-2.5">模型标识</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5">别名与变体</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5 text-right">可用账号</th>
                  <th className="sticky top-0 w-36 bg-surface px-3 py-2.5">冗余容量</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5 text-right">精选 / 实测</th>
                </tr>
              </thead>
              <tbody>
                {filtered.slice(0, 500).map((r) => {
                  const id = r.model || r.key;
                  const al = r.accounts_alive || 0;
                  const sp = (r.spellings || []).filter((x) => x !== r.model);
                  const tr = testResults[id];
                  const isExposed = !!r.exposed;
                  return (
                    <tr
                      key={r.key || r.model}
                      className="border-b border-hairline/45 transition-[background-color,opacity] last:border-b-0 hover:bg-elevated/55"
                    >
                      <td className="max-w-[248px] px-3 py-2.5">
                        <div className="flex items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() => copyModel(id)}
                            className="rg-hit24 group inline-flex min-w-0 items-center gap-1.5 font-mono font-semibold text-ink hover:text-sky-500"
                          >
                            <span className="truncate" title={id}>
                              {id}
                            </span>
                            {copiedId === id ? (
                              <Check size={12} className="text-emerald-500" />
                            ) : (
                              <Copy size={11.5} className="opacity-0 transition-opacity group-hover:opacity-70" />
                            )}
                          </button>
                          {isExposed && <Pill tone="purple">精选</Pill>}
                        </div>
                      </td>
                      <td className="max-w-[220px] px-3 py-2.5">
                        <div className="flex flex-wrap gap-1.5">
                          {sp.length ? (
                            <>
                              {sp.slice(0, 4).map((s) => (
                                <span
                                  key={s}
                                  className="max-w-[150px] truncate rounded-md bg-elevated px-2 py-0.5 font-mono text-[11px] text-muted"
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
                      <td className="px-3 py-2.5 text-right">
                        <Pill tone={al > 0 ? 'ok' : 'neutral'}>{fmtInt(al)}</Pill>
                      </td>
                      <td className="px-3 py-2.5">
                        <div className="h-1.5 overflow-hidden rounded-full bg-elevated">
                          <div
                            className="h-full rounded-full bg-gradient-to-r from-sky-500 to-emerald-500"
                            style={{ width: `${(al / max) * 100}%` }}
                          />
                        </div>
                      </td>
                      <td className="px-3 py-2 text-right">
                        <div className="inline-flex items-center justify-end gap-1.5">
                          {tr && (
                            <span
                              className={`max-w-[140px] truncate rounded px-1.5 py-0.5 font-mono text-[10.5px] ${
                                tr.ok ? 'bg-emerald-500/12 text-emerald-500' : 'bg-rose-500/12 text-rose-500'
                              }`}
                              title={tr.msg}
                            >
                              {tr.msg}
                            </span>
                          )}
                          <button
                            type="button"
                            onClick={() => void toggleExposed(id, isExposed)}
                            title={isExposed ? '从对外精选白名单移出' : '加入对外精选白名单'}
                            className={`btn-apple-ghost p-1.5 ${isExposed ? 'text-amber-500' : 'text-muted hover:text-amber-500'}`}
                          >
                            <Star size={13} fill={isExposed ? 'currentColor' : 'none'} />
                          </button>
                          <button
                            type="button"
                            disabled={testingId === id}
                            onClick={() => void testModel(id)}
                            className="btn-apple-ghost px-2 py-1 text-[11.5px] text-sky-500"
                          >
                            <Play size={11} className={testingId === id ? 'animate-pulse' : ''} />
                            {testingId === id ? '测试中' : '测试'}
                          </button>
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
