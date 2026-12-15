import { useCallback, useEffect, useRef, useState } from 'react';
import { ChevronRight, Plus } from 'lucide-react';
import { api, getEntryKey, post } from '../lib/api';
import { fmtInt, pct } from '../lib/format';
import type { GroupRow } from '../types';
import { AppleCheckbox, EmptyState, ErrorState, LoadingState, Pill, SegmentedControl } from '../components/Controls';
import { GroupBulkSyncCard } from '../components/AdvancedPanels';

export function GroupsPage({
  query,
  onInspect,
  onReloadStats,
  onToast,
  onAskKey,
}: {
  query: string;
  onInspect: (gid: string) => void;
  onReloadStats: () => void;
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  onAskKey: () => void;
}) {
  const [tier, setTier] = useState('');
  const [alive, setAlive] = useState(true);
  const [enabled, setEnabled] = useState(false);
  const [offset, setOffset] = useState(0);
  const [total, setTotal] = useState(0);
  const [rows, setRows] = useState<GroupRow[]>([]);
  const [showAdd, setShowAdd] = useState(false);
  /** 'loading' | 'ok' | 'error'：区分「还在拉」「确实没有」「拉失败了」，别都显示成空列表 */
  const [phase, setPhase] = useState<'loading' | 'ok' | 'error'>('loading');
  const [nId, setNId] = useState('');
  const [nPath, setNPath] = useState('');
  const [nBase, setNBase] = useState('');
  const [nTier, setNTier] = useState<'fast' | 'normal' | 'slow'>('normal');
  const [nAcct, setNAcct] = useState('');
  const [nKey, setNKey] = useState('');
  const limit = 50;

  /**
   * 搜索词去抖：标题栏搜索框是受控输入，每敲一个字符都会改 `query`。
   * 原先 `load` 直接依赖 `query`，等于每敲一个键发一次 `/api/groups` 请求
   * （16532 组的库，服务端还要做匹配）。这里把「输入中的 query」和
   * 「真正用于请求的 query」分开，250ms 无输入再发。
   * 站点筛选（tier/alive/enabled）是点选行为，不需要去抖，立即生效。
   */
  const [queryDebounced, setQueryDebounced] = useState(query);
  useEffect(() => {
    if (query === queryDebounced) return;
    const t = setTimeout(() => setQueryDebounced(query), 250);
    return () => clearTimeout(t);
  }, [query, queryDebounced]);

  useEffect(() => {
    setOffset(0);
  }, [queryDebounced, tier, alive, enabled]);

  /**
   * 请求序号守卫：连续输入会让多个请求同时在飞，先发的可能后到。
   * 没有守卫时，慢的那次响应会把快的那次结果覆盖掉 —— 表现在界面上就是
   * 「搜索框里明明是新词，列表却是上一个词的命中结果」，且不会自己恢复。
   */
  const reqId = useRef(0);

  const load = useCallback(async () => {
    const my = ++reqId.current;
    const qs = new URLSearchParams();
    qs.set('offset', String(offset));
    qs.set('limit', String(limit));
    if (queryDebounced) qs.set('q', queryDebounced);
    if (alive) qs.set('alive', '1');
    if (enabled) qs.set('enabled', '1');
    if (tier) qs.set('tier', tier);
    try {
      const d = await api<{ total: number; data: GroupRow[] }>('/api/groups?' + qs.toString());
      if (my !== reqId.current) return;
      setTotal(d.total || 0);
      setRows(d.data || []);
      setPhase('ok');
    } catch {
      setPhase((p) => (p === 'ok' ? 'ok' : 'error'));
    }
  }, [offset, queryDebounced, alive, enabled, tier]);

  useEffect(() => {
    void load();
  }, [load]);

  const addGroup = async () => {
    if (!nId.trim()) return onToast('请填写组 ID', 'warn');
    if (!nBase.trim()) return onToast('请填写 Base URL', 'warn');
    if (!getEntryKey()) {
      onToast('请先设置网关入口密钥', 'warn');
      onAskKey();
      return;
    }
    try {
      await post('/api/groups/new', {
        id: nId.trim(),
        base_url: nBase.trim(),
        tier: nTier,
        path: nPath.trim() || undefined,
        account: nAcct.trim() || undefined,
        key: nKey.trim() || undefined,
      });
      onToast(`已添加站点 ${nId.trim()}（写入前已自动备份）`);
      setNId('');
      setNPath('');
      setNBase('');
      setNAcct('');
      setNKey('');
      setShowAdd(false);
      onReloadStats();
      await load();
    } catch (e: any) {
      onToast(e?.message || '写入失败', 'bad');
    }
  };

  const from = total ? offset + 1 : 0;
  const to = Math.min(offset + limit, total);

  return (
    <div className="rg-page-fit">
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[20px] font-bold tracking-tight text-ink">接入站点</h1>
          <p className="text-[12px] text-muted">
            共 {fmtInt(total)} 个匹配站点 · 点击任意行打开右侧详情与实时测通面板
          </p>
        </div>
        <div className="flex-1" />
        <SegmentedControl
          ariaLabel="站点层级筛选"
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
        <button
          type="button"
          className={showAdd ? 'btn-apple-primary' : 'btn-apple-secondary'}
          onClick={() => setShowAdd((v) => !v)}
        >
          <Plus size={13.5} /> 新增站点
        </button>
      </div>

      {showAdd && (
        <div className="apple-card space-y-3 p-4">
          <div className="flex items-center justify-between border-b border-hairline/65 pb-2.5">
            <div>
              {/* §4.107：卡内标题统一到 14px，13.5px 这一档已全站消除。 */}
              <h2 className="text-[14px] font-semibold text-ink">新增上游站点</h2>
              <p className="text-[11px] text-muted">自动创建配置备份后热写入，无需重启网关</p>
            </div>
            <SegmentedControl
              ariaLabel="新增站点层级"
              value={nTier}
              onChange={setNTier}
              options={[
                { value: 'fast', label: '快速' },
                { value: 'normal', label: '普通' },
                { value: 'slow', label: '慢速' },
              ]}
            />
          </div>
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-5">
            <input
              aria-label="新建组 ID"
              value={nId}
              onChange={(e) => setNId(e.target.value)}
              placeholder="组 ID（如 my_site）"
              className="h-8 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
            />
            <input
              aria-label="入口路径"
              value={nPath}
              onChange={(e) => setNPath(e.target.value)}
              placeholder="入口路径（留空取 /组ID）"
              className="h-8 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
            />
            <input
              aria-label="上游 Base URL"
              value={nBase}
              onChange={(e) => setNBase(e.target.value)}
              placeholder="Base URL（https://.../v1）"
              className="h-8 rounded-[10px] border border-hairline bg-elevated/75 px-2.5 font-mono text-[12px] text-ink outline-none focus:border-sky-500 lg:col-span-2"
            />
            <div className="flex gap-1.5">
              <input
                aria-label="账号名"
                value={nAcct}
                onChange={(e) => setNAcct(e.target.value)}
                placeholder="账号名 (main)"
                className="h-8 w-24 rounded-[10px] border border-hairline bg-elevated/75 px-2 text-[12px] text-ink outline-none focus:border-sky-500"
              />
              <input
                aria-label="账号密钥"
                value={nKey}
                onChange={(e) => setNKey(e.target.value)}
                placeholder="sk-..."
                className="h-8 min-w-0 flex-1 rounded-[10px] border border-hairline bg-elevated/75 px-2 font-mono text-[12px] text-ink outline-none focus:border-sky-500"
              />
            </div>
          </div>
          <div className="flex justify-end gap-2">
            <button type="button" className="btn-apple-ghost text-[12px]" onClick={() => setShowAdd(false)}>
              取消
            </button>
            <button type="button" className="btn-apple-primary" onClick={() => void addGroup()}>
              确认写入配置
            </button>
          </div>
        </div>
      )}

      {/* §4.88：表格卡吃满剩余高度（详见 index.css 的 .rg-page-fit 注释）。
          原来是 max-h-[calc(100vh-225px)]，225 是手算的「标题行+同步卡」高度。 */}
      <div className="apple-card rg-fill overflow-hidden">
        <div className="rg-fill-body">
          {phase === 'loading' && !rows.length ? (
            <LoadingState text="正在加载站点列表…" />
          ) : phase === 'error' && !rows.length ? (
            <ErrorState
              desc="站点列表没能取到，可能是网关暂时不可达或入口密钥失效。"
              onRetry={() => void load()}
            />
          ) : !rows.length ? (
            <EmptyState title="没有匹配的站点" desc="尝试放宽层级或取消「仅可用」筛选条件" />
          ) : (
<table aria-label="站点列表" className="w-full border-collapse text-[12.5px]">
              <thead>
                <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
                  <th className="sticky top-0 bg-surface px-3 py-2.5">站点</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5">层级</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5">活号占比</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5 text-right">成功</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5 text-right">失败</th>
                  <th className="sticky top-0 bg-surface px-2.5 py-2.5">出口</th>
                  <th className="sticky top-0 bg-surface px-3 py-2.5">状态</th>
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
                      /* §4.129：整行点开详情抽屉，原来键盘无法触及。同 CallsTable：
                         只加 tabIndex + Enter/Space，不加 role="button"（保持 tr 的 row 语义）。 */
                      tabIndex={0}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter' || e.key === ' ' || e.key === 'Spacebar') {
                          e.preventDefault();
                          onInspect(r.id);
                        }
                      }}
                      onClick={() => onInspect(r.id)}
                      className="cursor-pointer border-b border-hairline/45 transition-[background-color,opacity] last:border-b-0 hover:bg-elevated/55"
                    >
                      <td className="max-w-[186px] px-3 py-2.5">
                        {/* 首列原来完全没有宽度上限：站点名与 path 都是完整字符串，
                            名字一长（实测 40+ 字符的站点名 + 长 path）整列就把
                            8 列推到 709px 可用宽度之外，表格出横向滚动条。 */}
                        <div className="truncate font-semibold text-ink">{r.name || r.id}</div>
                        <div className="mt-0.5 flex min-w-0 items-center gap-1">
                          <span className="truncate font-mono text-[11px] text-muted">{r.path || r.id}</span>
                          {r.pace_acct && (
                            <span title="账号级节流：同账号成功后 3s 内不重复发车，429 后退避">
                              <Pill tone="info">节流</Pill>
                            </span>
                          )}
                          {r.pool_shared && (
                            <span title="共享池：按发车槽匀速放行，避免同刻多号并发撞限速">
                              <Pill tone="info">共享池</Pill>
                            </span>
                          )}
                          {r.free && (
                            <span title="声明了免费模型，同模型优先白嫖">
                              <Pill tone="ok">免费</Pill>
                            </span>
                          )}
                        </div>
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
                      <td className="px-2.5 py-2.5 text-right font-mono tabular-nums text-ink">{fmtInt(r.ok)}</td>
                      <td className="px-2.5 py-2.5 text-right font-mono tabular-nums text-muted">{fmtInt(r.fail)}</td>
                      <td className="px-2.5 py-2.5">
                        {r.use_proxy ? <Pill tone="info">代理</Pill> : <Pill>直连</Pill>}
                      </td>
                      <td className="px-3 py-2.5">{statusEl}</td>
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
      <GroupBulkSyncCard onToast={onToast} onAskKey={onAskKey} onReload={() => void load()} />
    </div>
  );
}
