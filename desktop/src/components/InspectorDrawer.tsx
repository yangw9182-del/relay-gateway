import { useCallback, useEffect, useState } from 'react';
import { Plus, Trash2, X } from 'lucide-react';
import { api, getEntryKey, post } from '../lib/api';
import { fmtInt } from '../lib/format';
import type { GroupDetail } from '../types';
import { AppleSwitch, EmptyState, KvRow, Pill } from './Controls';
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

  const load = useCallback(async () => {
    if (!gid) return;
    setLoading(true);
    setErr('');
    try {
      const d = await api<GroupDetail>('/api/groups/' + encodeURIComponent(gid));
      setDetail(d);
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

  const toggleGroup = async (patch: { enabled?: boolean; use_proxy?: boolean }) => {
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
    <div
      className="fixed inset-0 z-[65] flex justify-end bg-black/25 p-3 backdrop-blur-[2px]"
      onClick={onClose}
    >
      <aside
        className="apple-glass flex h-full w-[min(520px,100%)] flex-col overflow-hidden rounded-[18px]"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between gap-3 border-b border-black/[0.08] px-4 py-3.5 dark:border-white/[0.09]">
          <div className="min-w-0">
            <h3 className="truncate text-[15px] font-semibold text-[#1D1D1F] dark:text-[#F5F5F7]">
              {detail?.name || gid}
            </h3>
            <p className="truncate font-mono text-[11.5px] text-[#86868B]">
              {detail?.path || (loading ? '读取中…' : '')}
            </p>
          </div>
          <button type="button" onClick={onClose} className="btn-apple-ghost p-1.5" title="关闭 (Esc)">
            <X size={16} />
          </button>
        </div>

        <div className="flex-1 space-y-5 overflow-y-auto p-4">
          {err ? (
            <EmptyState title="无法读取该站点" desc={err} />
          ) : !detail ? (
            <div className="space-y-2.5 p-2">
              <div className="h-4 w-2/3 animate-pulse rounded-md bg-black/10 dark:bg-white/10" />
              <div className="h-4 w-1/2 animate-pulse rounded-md bg-black/10 dark:bg-white/10" />
            </div>
          ) : (
            <>
              <section>
                <h4 className="mb-1.5 text-[11.5px] font-semibold text-[#86868B]">基础属性</h4>
                <div className="rounded-xl border border-black/[0.06] bg-white/70 px-3.5 py-1 dark:border-white/[0.07] dark:bg-white/[0.04]">
                  <KvRow
                    label="运行状态"
                    value={detail.enabled ? <Pill tone="ok">启用中</Pill> : <Pill>已停用</Pill>}
                  />
                  <KvRow label="站点层级" value={detail.tier || '未分级'} />
                  <KvRow
                    label="出口策略"
                    value={detail.use_proxy ? <Pill tone="info">走代理池</Pill> : <Pill>直连</Pill>}
                  />
                  <KvRow
                    label="权重 / 速度"
                    value={
                      <span className="font-mono">
                        {detail.weight ?? 1} / {detail.speed ?? 1}
                      </span>
                    }
                  />
                  <KvRow
                    label="默认模型"
                    value={<span className="font-mono">{detail.default || '—'}</span>}
                  />
                  <KvRow
                    label="对话端点"
                    value={
                      <span className="block max-w-[280px] truncate font-mono text-[11.5px]" title={detail.chat_url}>
                        {detail.chat_url || '—'}
                      </span>
                    }
                  />
                </div>
                <div className="mt-2.5 flex gap-2">
                  <button
                    type="button"
                    className="btn-apple-secondary text-[12px]"
                    onClick={() => void toggleGroup({ enabled: !detail.enabled })}
                  >
                    {detail.enabled ? '停用站点' : '启用站点'}
                  </button>
                  <button
                    type="button"
                    className="btn-apple-secondary text-[12px]"
                    onClick={() => void toggleGroup({ use_proxy: !detail.use_proxy })}
                  >
                    {detail.use_proxy ? '改为直连' : '改为代理'}
                  </button>
                </div>
              </section>

              <section>
                <h4 className="mb-2 text-[11.5px] font-semibold text-[#86868B]">
                  声明模型 · {detail.models.length}
                </h4>
                {detail.models.length ? (
                  <div className="flex flex-wrap gap-1.5">
                    {detail.models.slice(0, 60).map((m) => (
                      <span
                        key={m}
                        className="rounded-md bg-black/[0.055] px-2 py-0.5 font-mono text-[11px] text-[#515154] dark:bg-white/[0.08] dark:text-[#AEAEB2]"
                      >
                        {m}
                      </span>
                    ))}
                  </div>
                ) : (
                  <p className="text-[12px] text-[#86868B]">未声明模型清单（支持通配或调度回退）</p>
                )}
              </section>

              {rwEntries.length > 0 && (
                <section>
                  <h4 className="mb-2 text-[11.5px] font-semibold text-[#86868B]">
                    模型改写规则 · {rwEntries.length}
                  </h4>
                  <div className="flex flex-wrap gap-1.5">
                    {rwEntries.slice(0, 40).map(([k, v]) => (
                      <span
                        key={k}
                        className="rounded-md bg-black/[0.055] px-2 py-0.5 font-mono text-[11px] text-[#515154] dark:bg-white/[0.08] dark:text-[#AEAEB2]"
                      >
                        {k} → {v}
                      </span>
                    ))}
                  </div>
                </section>
              )}

              <section>
                <div className="mb-2 flex items-center justify-between">
                  <h4 className="text-[11.5px] font-semibold text-[#86868B]">
                    绑定账号 · {detail.accounts.length}
                  </h4>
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
                        hp > 80 ? 'bg-[#34C759]' : hp > 45 ? 'bg-[#FF9500]' : 'bg-[#FF3B30]';
                      return (
                        <div
                          key={a.name}
                          className={`flex items-center gap-2.5 rounded-xl border border-black/[0.06] bg-white px-3 py-2.5 dark:border-white/[0.07] dark:bg-[#242426] ${
                            a.enabled ? '' : 'opacity-55'
                          }`}
                        >
                          <span
                            className={`h-2 w-2 shrink-0 rounded-full ${
                              !a.enabled
                                ? 'bg-[#86868B]'
                                : a.cool_left_s > 0
                                  ? 'bg-[#FF9500]'
                                  : 'bg-[#34C759]'
                            }`}
                          />
                          <div className="min-w-0 flex-1">
                            <div className="truncate text-[12.5px] font-semibold text-[#1D1D1F] dark:text-[#F5F5F7]">
                              {a.name}
                            </div>
                            <div className="truncate font-mono text-[11px] text-[#86868B]">
                              {a.key_tail}
                              {a.models.length ? ` · ${a.models.length} 模型` : ''}
                              {a.direct ? ' · 直连' : ''}
                            </div>
                          </div>
                          <div className="flex shrink-0 items-center gap-2">
                            {a.cool_left_s > 0 && <Pill tone="warn">冷却 {a.cool_left_s}s</Pill>}
                            <span
                              title={`健康度 ${hp.toFixed(0)}%`}
                              className="h-1.5 w-8 overflow-hidden rounded-full bg-black/[0.08] dark:bg-white/[0.12]"
                            >
                              <span
                                className={`block h-full rounded-full ${barColor}`}
                                style={{ width: `${Math.max(12, hp)}%` }}
                              />
                            </span>
                            <span className="font-mono text-[11px] text-[#86868B] tabular-nums">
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
                              className="btn-apple-ghost p-1"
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
