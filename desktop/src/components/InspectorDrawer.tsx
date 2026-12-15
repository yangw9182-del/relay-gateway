import { useCallback, useEffect, useRef, useState } from 'react';
import { Plus, Trash2, Unlock, X } from 'lucide-react';
import { api, getEntryKey, post } from '../lib/api';
import { fmtCompact, fmtInt, fmtMs } from '../lib/format';
import { isTopModal, registerModal, unregisterModal } from '../lib/modal-focus';
import type { GroupDetail } from '../types';
import { AppleSwitch, EmptyState, KvRow, Pill, SegmentedControl } from './Controls';
import type { SheetConfig } from './SheetModal';

export function InspectorDrawer({
  gid,
  onClose,
  onChanged,
  onToast,
  onOpenSheet,
  onAskKey,
}: {
  gid: string | null;
  onClose: () => void;
  onChanged: () => void;
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  onOpenSheet: (cfg: SheetConfig) => void;
  onAskKey: () => void;
}) {
  const [detail, setDetail] = useState<GroupDetail | null>(null);
  const [loading, setLoading] = useState(false);
  const [err, setErr] = useState('');
  const [dailyInput, setDailyInput] = useState('0');
  const panelRef = useRef<HTMLElement | null>(null);
  const closeRef = useRef<HTMLButtonElement | null>(null);

  /* §4.130 焦点管理：抽屉打开时把焦点送进「关闭」按钮，并在抽屉内部做 Tab 循环；
     关闭时把焦点还给打开它的那个元素（通常是表格行）。
     没有这一段的时候，打开抽屉后 activeElement 一直是 BODY ——
     键盘用户按 Tab 会一路跑到遮罩底下被盖住的表格里，完全不知道自己在哪。 */
  useEffect(() => {
    if (!gid) return;
    const prev = document.activeElement as HTMLElement | null;
    const id = window.setTimeout(() => closeRef.current?.focus(), 30);
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Tab') return;
      const box = panelRef.current;
      if (!box) return;
      /* §4.189：抽屉之上若还开着别的弹层（例如从抽屉里点出 SheetModal），
         Tab 循环要让位给最上层，否则两层互相抢焦点。 */
      if (!isTopModal(box)) return;
      const items = Array.from(
        box.querySelectorAll<HTMLElement>(
          'button:not([disabled]), a[href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ),
      ).filter((el) => el.offsetParent !== null);
      if (!items.length) return;
      const first = items[0];
      const last = items[items.length - 1];
      const cur = document.activeElement as HTMLElement | null;
      if (e.shiftKey && (cur === first || cur === box)) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && cur === last) {
        e.preventDefault();
        first.focus();
      }
    };
    registerModal(panelRef.current);
    document.addEventListener('keydown', onKey, true);
    return () => {
      window.clearTimeout(id);
      document.removeEventListener('keydown', onKey, true);
      unregisterModal(panelRef.current);
      prev?.focus?.();
    };
  }, [gid]);

  const load = useCallback(async () => {
    if (!gid) return;
    setLoading(true);
    setErr('');
    try {
      const d = await api<GroupDetail>('/api/groups/' + encodeURIComponent(gid));
      setDetail(d);
      setDailyInput(String(d.daily_tokens || 0));
    } catch (e: any) {
      setErr(e?.message || '读取失败');
    } finally {
      setLoading(false);
    }
  }, [gid]);

  useEffect(() => {
    if (gid) void load();
    else setDetail(null);
  }, [gid, load]);

  if (!gid) return null;

  const requireKey = () => {
    if (!getEntryKey()) {
      onToast('请先设置入口密钥', 'warn');
      onAskKey();
      return false;
    }
    return true;
  };

  const patchGroup = async (patch: {
    enabled?: boolean;
    use_proxy?: boolean;
    ip_mode?: string;
    daily_tokens?: number;
    tier?: string;
  }) => {
    if (!requireKey()) return;
    try {
      await post('/api/groups/' + encodeURIComponent(gid), patch);
      onToast('站点配置已更新');
      await load();
      onChanged();
    } catch (e: any) {
      onToast(e?.message || '操作失败', 'bad');
    }
  };

  const toggleAcct = async (name: string, enabled: boolean) => {
    if (!requireKey()) return;
    try {
      await post('/api/groups/' + encodeURIComponent(gid) + '/account', { name, enabled });
      onToast(`账号 ${name} ${enabled ? '已启用' : '已停用'}`);
      await load();
      onChanged();
    } catch (e: any) {
      onToast(e?.message || '操作失败', 'bad');
    }
  };

  const unblockAcctModel = async (name: string, model: string) => {
    if (!requireKey()) return;
    try {
      await post('/api/groups/' + encodeURIComponent(gid) + '/account', {
        name,
        model,
        model_enabled: true,
      });
      onToast(`已恢复 ${name} 对模型 ${model} 的路由`);
      await load();
    } catch (e: any) {
      onToast(e?.message || '操作失败', 'bad');
    }
  };

  const verifyKey = async (rawKey: string) => {
    const k = rawKey.trim();
    if (!k) return { ok: false, msg: '请先输入 API Key 再验证' };
    const r = await post<{ ok: boolean; msg?: string; ms?: number }>('/api/groups/' + encodeURIComponent(gid) + '/verify-key', {
      key: k,
      model: detail?.default || undefined,
    });
    return { ok: !!r.ok, msg: `${r.msg || (r.ok ? '验证有效' : '验证失败')}${r.ms ? ` (${r.ms}ms)` : ''}` };
  };

  const openAddAccount = () => {
    if (!requireKey()) return;
    onOpenSheet({
      title: '添加账号',
      desc: `为站点「${detail?.name || gid}」新增或覆盖账号密钥`,
      fields: [
        { id: 'name', label: '账号名称', placeholder: '例如 acct-02' },
        { id: 'key', label: 'API 密钥', placeholder: 'sk-...' },
      ],
      okText: '保存账号',
      verifyText: '先在线验证 Key',
      onVerify: (vals) => verifyKey(vals.key || ''),
      onConfirm: async (vals) => {
        if (!vals.name?.trim() || !vals.key?.trim()) {
          onToast('账号名称和密钥不能为空', 'warn');
          return;
        }
        try {
          await post('/api/groups/' + encodeURIComponent(gid) + '/new-account', {
            name: vals.name.trim(),
            key: vals.key.trim(),
          });
          onToast('账号已保存');
          await load();
          onChanged();
        } catch (e: any) {
          onToast(e?.message || '添加失败', 'bad');
        }
      },
    });
  };

  const openRekey = (name: string) => {
    if (!requireKey()) return;
    onOpenSheet({
      title: '更换账号密钥',
      desc: `替换账号「${name}」的 API Key 并清除失效标记`,
      fields: [{ id: 'key', label: '新 API 密钥', placeholder: 'sk-...' }],
      okText: '更新密钥',
      verifyText: '先在线验证 Key',
      onVerify: (vals) => verifyKey(vals.key || ''),
      onConfirm: async (vals) => {
        if (!vals.key?.trim()) return;
        try {
          await post('/api/groups/' + encodeURIComponent(gid) + '/account', {
            name,
            key: vals.key.trim(),
          });
          onToast(`账号 ${name} 的密钥已更新`);
          await load();
        } catch (e: any) {
          onToast(e?.message || '换 Key 失败', 'bad');
        }
      },
    });
  };

  const openDrop = (name: string) => {
    if (!requireKey()) return;
    onOpenSheet({
      title: '删除账号',
      desc: `确定要从「${detail?.name || gid}」移除账号「${name}」吗？写盘前会自动备份配置。`,
      okText: '确认删除',
      danger: true,
      onConfirm: async () => {
        try {
          await post('/api/groups/' + encodeURIComponent(gid) + '/drop-account', { name });
          onToast(`已移除账号 ${name}`);
          await load();
          onChanged();
        } catch (e: any) {
          onToast(e?.message || '删除失败', 'bad');
        }
      },
    });
  };

  const rwEntries = Object.entries(detail?.rewrite || {});

  return (
    /* §4.165：全站 8 个弹层里，只有这一个的遮罩是「瞬时变黑」的。
       面板本身早就有 drawerIn 240ms（从右侧推入 + 淡入），遮罩却在同一帧
       直接从透明跳到 bg-black/30 —— 打开抽屉时读起来是「背景突然暗下来，
       然后一个面板慢慢滑进来」，两层节奏完全脱节。

       补 `.rg-veil`（veilIn 160ms ease-out），与 SheetModal / CommandPalette /
       关闭确认 / 三个导入弹层用同一个遮罩入场。160ms < 面板的 240ms，所以
       视觉顺序是「遮罩先压暗、面板随后落位」，和其余七个弹层一致。
       不新增任何 CSS：`.rg-veil` 与四态兜底（reduce-motion 的 animation:none
       !important、power-save / fx=off 的 animation:none、hidden 的 paused）
       都已在 index.css 里覆盖到这个类名。 */
    <div
      className="rg-veil fixed inset-0 z-[65] flex justify-end bg-black/30 p-3 backdrop-blur-[2px]"
      onClick={onClose}
    >
      {/* §4.130：抽屉是一个模态对话框，但原来只有一层 div + aside ——
          读屏不会播报「进入对话框」，Tab 也不会主动跨进来（实测打开后
          activeElement 仍是 BODY，接着按 Tab 就跑到底下被遮住的页面上去了）。
          这里补 role / aria-modal / aria-labelledby（指向 h3 标题），并给
          关闭按钮一个 ref，打开时把焦点送进去。焦点陷阱与 Esc 归还焦点由
          InspectorDrawer 内部处理，见上方 effect。 */}
      <aside
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="rg-insp-title"
        tabIndex={-1}
        className="apple-glass flex h-full w-[min(540px,100%)] flex-col overflow-hidden rounded-[18px] outline-none [animation:drawerIn_240ms_cubic-bezier(0.33,1,0.68,1)]"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between gap-3 border-b border-hairline/75 px-4 py-3.5">
          <div className="min-w-0">
            <h2 id="rg-insp-title" className="truncate text-[15px] font-semibold text-ink">
              {detail?.name || gid}
            </h2>
            <p className="truncate font-mono text-[11.5px] text-muted">
              {detail?.path || (loading ? '读取中…' : '')}
            </p>
          </div>
          <button
            ref={closeRef}
            type="button"
            onClick={onClose}
            className="btn-apple-ghost p-1.5"
            title="关闭 (Esc)"
          >
            <X size={16} />
          </button>
        </div>

        <div className="flex-1 space-y-5 overflow-y-auto p-4">
          {err ? (
            <EmptyState title="无法读取该站点" desc={err} />
          ) : !detail ? (
            <div className="space-y-2.5 p-2">
              <div className="h-4 w-2/3 animate-pulse rounded-md bg-elevated" />
              <div className="h-4 w-1/2 animate-pulse rounded-md bg-elevated" />
            </div>
          ) : (
            <>
              <section className="space-y-3">
                <h3 className="text-[11.5px] font-semibold text-muted">基础属性与策略</h3>
                <div className="rounded-xl border border-hairline/75 bg-elevated/55 px-3.5 py-1">
                  <KvRow
                    label="运行状态"
                    value={detail.enabled ? <Pill tone="ok">启用中</Pill> : <Pill>已停用</Pill>}
                  />
                  <KvRow
                    label="站点层级"
                    value={
                      <SegmentedControl
                        ariaLabel="站点层级"
                        value={detail.tier || 'none'}
                        onChange={(v) => void patchGroup({ tier: v })}
                        options={[
                          { value: 'fast', label: '快速' },
                          { value: 'normal', label: '普通' },
                          { value: 'slow', label: '慢速' },
                          { value: 'none', label: '未分级' },
                        ]}
                      />
                    }
                  />
                  <KvRow
                    label="独立 IP 模式"
                    value={
                      <SegmentedControl
                        ariaLabel="独立 IP 模式"
                        value={detail.ip_mode || (detail.use_proxy ? 'proxy' : 'direct')}
                        onChange={(v) => void patchGroup({ ip_mode: v })}
                        options={[
                          { value: 'direct', label: '直连' },
                          { value: 'proxy', label: '代理' },
                          { value: 'auto', label: '自动' },
                        ]}
                      />
                    }
                  />
                  <KvRow
                    label="每日 Token 限额"
                    value={
                      <div className="flex items-center justify-end gap-1.5">
                        <input
                          aria-label="每日 Token 限额"
                          type="number"
                          min={0}
                          value={dailyInput}
                          onChange={(e) => setDailyInput(e.target.value)}
                          className="h-7 w-28 rounded-[10px] border border-hairline bg-surface px-2 text-right font-mono text-[12px] text-ink outline-none"
                        />
                        <button
                          type="button"
                          onClick={() => void patchGroup({ daily_tokens: Math.max(0, parseInt(dailyInput, 10) || 0) })}
                          className="btn-apple-secondary px-2 py-0.5 text-[11px]"
                        >
                          保存
                        </button>
                      </div>
                    }
                  />
                  <KvRow
                    label="默认模型"
                    value={<span className="font-mono">{detail.default || '—'}</span>}
                  />
                  <KvRow
                    label="调度特性"
                    value={
                      <div className="flex flex-wrap items-center justify-end gap-1">
                        {detail.free ? <Pill tone="ok">免费额度</Pill> : <Pill>付费</Pill>}
                        {detail.pace_acct ? <Pill tone="info">账号节流</Pill> : null}
                        {detail.pool_shared ? <Pill tone="info">共享池</Pill> : null}
                        {detail.max_inflight ? <Pill>单号 ≤{detail.max_inflight}</Pill> : null}
                        {detail.max_group_inflight ? <Pill>组 ≤{detail.max_group_inflight}</Pill> : null}
                      </div>
                    }
                  />
                  <KvRow
                    label="对话端点"
                    value={
                      <span className="block max-w-[290px] truncate font-mono text-[11.5px]" title={detail.chat_url}>
                        {detail.chat_url || '—'}
                      </span>
                    }
                  />
                </div>
                <div className="flex gap-2">
                  <button
                    type="button"
                    className="btn-apple-secondary text-[12px]"
                    onClick={() => void patchGroup({ enabled: !detail.enabled })}
                  >
                    {detail.enabled ? '停用站点' : '启用站点'}
                  </button>
                  <button
                    type="button"
                    className="btn-apple-secondary text-[12px]"
                    onClick={() => void patchGroup({ use_proxy: !detail.use_proxy })}
                  >
                    {detail.use_proxy ? '切换为直连' : '切换为代理'}
                  </button>
                  {(detail.daily_tokens || 0) > 0 && (
                    <Pill tone="info">
                      今日已用 {fmtCompact(detail.daily_used || 0)} / 限额 {fmtCompact(detail.daily_tokens)}
                    </Pill>
                  )}
                  {(detail.daily_tokens || 0) === 0 && (detail.daily_used || 0) > 0 && (
                    <Pill tone="neutral">今日已用 {fmtCompact(detail.daily_used || 0)} tok</Pill>
                  )}
                </div>
              </section>

              <section>
                <h3 className="mb-2 text-[11.5px] font-semibold text-muted">
                  声明模型 · {detail.models.length}
                </h3>
                {detail.models.length ? (
                  <div className="flex flex-wrap gap-1.5">
                    {detail.models.slice(0, 60).map((m) => (
                      <span
                        key={m}
                        className="rounded-md bg-elevated px-2 py-0.5 font-mono text-[11px] text-muted"
                      >
                        {m}
                      </span>
                    ))}
                  </div>
                ) : (
                  <p className="text-[12px] text-muted">未声明模型清单（支持通配或调度回退）</p>
                )}
              </section>

              {rwEntries.length > 0 && (
                <section>
                  <h3 className="mb-2 text-[11.5px] font-semibold text-muted">
                    模型改写规则 · {rwEntries.length}
                  </h3>
                  <div className="flex flex-wrap gap-1.5">
                    {rwEntries.slice(0, 40).map(([k, v]) => (
                      <span
                        key={k}
                        className="rounded-md bg-elevated px-2 py-0.5 font-mono text-[11px] text-muted"
                      >
                        {k} → {v}
                      </span>
                    ))}
                  </div>
                </section>
              )}

              <section>
                <div className="mb-2 flex items-center justify-between">
                  <h3 className="text-[11.5px] font-semibold text-muted">
                    绑定账号 · {detail.accounts.length}
                  </h3>
                  <button type="button" className="btn-apple-primary px-2.5 py-1 text-[11.5px]" onClick={openAddAccount}>
                    <Plus size={13} /> 添加账号
                  </button>
                </div>
                {!detail.accounts.length ? (
                  <EmptyState title="还没有绑定账号" desc="点击右上角「添加账号」补入密钥" />
                ) : (
                  <div className="space-y-2">
                    {detail.accounts.map((a) => {
                      const hp = Math.max(0, Math.min(100, (a.health || 0) * 100));
                      const barColor =
                        hp > 80 ? 'bg-emerald-500' : hp > 45 ? 'bg-amber-500' : 'bg-rose-500';
                      const blockedModels = a.models_blocked || [];
                      return (
                        <div
                          key={a.name}
                          className={`rounded-xl border border-hairline/75 bg-surface px-3 py-2.5 ${
                            a.enabled ? '' : 'opacity-60'
                          }`}
                        >
                          <div className="flex items-center gap-2.5">
                            <span
                              className={`h-2 w-2 shrink-0 rounded-full ${
                                !a.enabled
                                  ? 'bg-zinc-400'
                                  : a.cool_left_s > 0
                                    ? 'bg-amber-500'
                                    : 'bg-emerald-500'
                              }`}
                            />
                            <div className="min-w-0 flex-1">
                              <div className="truncate text-[12.5px] font-semibold text-ink">{a.name}</div>
                              <div className="truncate font-mono text-[11px] text-muted">
                                {a.key_tail}
                                {a.models.length ? ` · ${a.models.length} 模型` : ''}
                                {a.direct ? ' · 直连' : a.bound_proxy ? ` · ${a.bound_proxy}` : ''}
                                {a.last_ms ? ` · ${fmtMs(a.last_ms)}` : ''}
                              </div>
                            </div>
                            <div className="flex shrink-0 items-center gap-2">
                              {a.cool_left_s > 0 && <Pill tone="warn">冷却 {a.cool_left_s}s</Pill>}
                              <span
                                title={`健康度 ${hp.toFixed(0)}%`}
                                className="h-1.5 w-8 overflow-hidden rounded-full bg-elevated"
                              >
                                <span
                                  className={`block h-full rounded-full ${barColor}`}
                                  style={{ width: `${Math.max(12, hp)}%` }}
                                />
                              </span>
                              <span className="font-mono text-[11px] tabular-nums text-muted">
                                {fmtInt(a.ok)}/{fmtInt(a.fail)}
                              </span>
                              <button
                                type="button"
                                className="btn-apple-secondary px-2 py-1 text-[11px]"
                                onClick={() => openRekey(a.name)}
                              >
                                换 Key
                              </button>
                              <button
                                type="button"
                                className="btn-apple-ghost h-6 w-6 p-0"
                                onClick={() => openDrop(a.name)}
                                title="删除账号"
                              >
                                <Trash2 size={13} />
                              </button>
                              <AppleSwitch
                                checked={a.enabled}
                                label={`开关账号 ${a.name}`}
                                onChange={(next) => void toggleAcct(a.name, next)}
                              />
                            </div>
                          </div>
                          {blockedModels.length > 0 && (
                            <div className="mt-2 flex flex-wrap items-center gap-1.5 border-t border-hairline/45 pt-2 text-[11px]">
                              <span className="text-muted">模型级黑名单：</span>
                              {blockedModels.map((m) => (
                                <button
                                  key={m}
                                  type="button"
                                  onClick={() => void unblockAcctModel(a.name, m)}
                                  title="点击解除该账号对本模型的拉黑"
                                  className="inline-flex items-center gap-1 rounded-md bg-rose-500/10 px-1.5 py-0.5 font-mono text-rose-500 hover:bg-rose-500/20"
                                >
                                  <Unlock size={10} /> {m}
                                </button>
                              ))}
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                )}
              </section>
            </>
          )}
        </div>
      </aside>
    </div>
  );
}
