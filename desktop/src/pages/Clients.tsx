import { useCallback, useEffect, useState } from 'react';
import { Copy, Plug, RefreshCw, Unplug } from 'lucide-react';
import { api, post } from '../lib/api';
import { ErrorState, LoadingState, Pill } from '../components/Controls';
import type { ClientInfo, ClientsListResponse } from '../types';

export function ClientsPage({
  onToast,
  onAskKey,
}: {
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  onAskKey: () => void;
}) {
  const [data, setData] = useState<ClientsListResponse | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  /** 'loading' | 'ok' | 'error'：扫描本机客户端要读磁盘，慢的时候别显示成「一个都没检测到」 */
  const [phase, setPhase] = useState<'loading' | 'ok' | 'error'>('loading');

  const load = useCallback(async () => {
    try {
      const r = await api<ClientsListResponse>('/api/clients');
      setData(r);
      setPhase('ok');
    } catch (e: any) {
      setPhase((p) => (p === 'ok' ? 'ok' : 'error'));
      onToast(e?.message || '扫描本机客户端失败', 'bad');
    }
  }, [onToast]);

  useEffect(() => {
    void load();
  }, [load]);

  const handleConnect = async (c: ClientInfo) => {
    setBusyId(c.id);
    try {
      await post(`/api/clients/${c.id}/connect`, {});
      onToast(`${c.name} 已一键接入并备份原配置`);
      await load();
    } catch (e: any) {
      if (String(e?.message).includes('401') || String(e?.message).includes('invalid')) onAskKey();
      else onToast(e?.message || '接入失败', 'bad');
    } finally {
      setBusyId(null);
    }
  };

  const handleDisconnect = async (c: ClientInfo) => {
    setBusyId(c.id);
    try {
      await post(`/api/clients/${c.id}/disconnect`, {});
      onToast(`${c.name} 已断开并无损还原原配置`);
      await load();
    } catch (e: any) {
      onToast(e?.message || '还原失败', 'bad');
    } finally {
      setBusyId(null);
    }
  };

  const statusPill = (s: ClientInfo['status']) => {
    switch (s) {
      case 'connected':
        return <Pill tone="ok">已接入</Pill>;
      case 'drift':
        return <Pill tone="warn">配置漂移</Pill>;
      case 'disconnected':
        return <Pill tone="neutral">未接入（已安装）</Pill>;
      default:
        return <Pill tone="neutral">未检测到</Pill>;
    }
  };

  return (
    <div className="space-y-4">
      {/* §4.100：页头从玻璃卡里提出来，与其余页面统一成「画布上的 h1 + 副标题 +
          右侧动作」。之前标题压在卡内 p-4 上，h1 顶边比别的页面低 16px，
          切页时整行标题会往下跳一下。 */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          {/* §4.87：标题原本是 `text-[15px] font-semibold` 并把 6 个客户端名
              全塞在括号里 —— 实测只要字号提到 16px 就会折成两行，所以它一直
              停在 15px，也就没资格用其它页面那套 20px + accent 短柱的
              标题规则。这里把客户端清单挪进副标题，标题只留四个字，
              于是可以升到 20px 并自动继承短柱。 */}
          <h1 className="text-[20px] font-bold tracking-tight text-ink">接入客户端</h1>
          {/* §4.211：同「登录反代」，副标题 68 字在 590px 下折成两行（36px），
              标题块 66px + 右侧动作组换行 = 页头 110px。砍掉「，断开按字节还原」
              这半句（8 个字的承诺，正文里客户端卡片上有更具体说明），
              余 80 字单行 18px，页头 110 → 92。 */}
          <p className="text-[12px] text-muted">
            支持 Claude Code / Codex / Gemini CLI / OpenCode / Qwen / Cline · 自动备份并签发 ck_* 子密钥
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Pill tone={(data?.connected || 0) > 0 ? 'ok' : 'neutral'}>
            已接入 {data?.connected || 0} 个客户端
          </Pill>
          <button
            type="button"
            onClick={() => void load()}
            className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-hairline px-3 text-[12px] font-medium text-ink hover:bg-black/[0.04] dark:hover:bg-white/[0.06]"
          >
            <RefreshCw className="h-3.5 w-3.5" />
            重新扫描
          </button>
        </div>
      </div>

      <div className="grid grid-cols-1 gap-3.5 md:grid-cols-2">
        {phase === 'loading' && !(data?.clients || []).length ? (
          <div className="md:col-span-2">
            <LoadingState text="正在扫描本机客户端…" />
          </div>
        ) : phase === 'error' && !(data?.clients || []).length ? (
          <div className="md:col-span-2">
            <ErrorState desc="本机客户端列表没能取到，检查网关是否可达。" onRetry={() => void load()} />
          </div>
        ) : null}
        {(data?.clients || []).map((c) => (
          <div key={c.id} className="apple-card flex flex-col justify-between gap-3 rounded-2xl p-4">
            <div className="space-y-2">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <span className="text-[14px] font-semibold text-ink">{c.name}</span>
                  <span className="rounded bg-black/[0.06] px-1.5 py-0.5 font-mono text-[10.5px] uppercase text-muted dark:bg-white/[0.08]">
                    {c.protocol}
                  </span>
                </div>
                {statusPill(c.status)}
              </div>
              <p className="text-[11.5px] text-muted">{c.note}</p>
              <div className="space-y-1 rounded-xl bg-black/[0.025] p-2.5 text-[11px] dark:bg-white/[0.03]">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-muted">配置路径：</span>
                  <span className="truncate font-mono text-ink" title={c.config_path}>
                    {c.config_path}
                  </span>
                </div>
                <div className="flex items-center justify-between gap-2">
                  <span className="text-muted">端点地址：</span>
                  <div className="flex items-center gap-1.5">
                    <span className="font-mono text-ink">{c.base_url}</span>
                    <button
                      type="button"
                      onClick={() => {
                        void navigator.clipboard?.writeText(c.base_url);
                        onToast(`已复制 ${c.base_url}`);
                      }}
                      /* §4.105：原来是 `rounded p-0.5`（16x16），是整页最小的点按目标 ——
                         图标本身只有 12px，加上 2px padding 也才 16px，触摸/高分屏下几乎点不准。
                         改成 24x24 的正方形网格（与卡片里其它图标按钮一致），
                         图标同步提到 13px，视觉大小不变但热区翻了一倍。 */
                      title="复制接入地址"
                      aria-label="复制接入地址"
                      className="grid h-6 w-6 shrink-0 place-items-center rounded-md text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-ink"
                    >
                      <Copy className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>
                {c.subkey_tail && (
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-muted">绑定子密钥：</span>
                    <span className="font-mono text-emerald-600 dark:text-emerald-400">
                      {c.subkey_tail}
                    </span>
                  </div>
                )}
              </div>
            </div>

            <div className="flex items-center justify-end gap-2 border-t border-hairline/60 pt-2.5">
              {c.can_auto_wire ? (
                <>
                  {(c.status === 'connected' || c.status === 'drift') && (
                    <button
                      type="button"
                      disabled={busyId === c.id}
                      onClick={() => void handleDisconnect(c)}
                      className="inline-flex h-7 items-center gap-1 rounded-lg border border-hairline px-2.5 text-[11.5px] font-medium text-rose-500 hover:bg-rose-500/10"
                    >
                      <Unplug className="h-3.5 w-3.5" />
                      断开还原
                    </button>
                  )}
                  <button
                    type="button"
                    disabled={busyId === c.id}
                    onClick={() => void handleConnect(c)}
                    /* §4.112：这一处「主操作」小按钮原来手写了一套反色按钮
                       （bg-zinc-900 + text-white / dark:bg-white + dark:text-zinc-900），
                       暗色主题下反而是一块纯白，比页面里所有 .btn-apple-primary
                       （dark:bg-sky-400 + dark:text-zinc-950）都亮 —— 一屏里出现
                       两种「主按钮」，主次关系就乱了。改成与 primary 同一套反色逻辑。 */
                    className="inline-flex h-7 items-center gap-1 rounded-lg bg-zinc-900 px-3 text-[11.5px] font-medium text-white transition-colors hover:bg-zinc-800 dark:bg-sky-400 dark:text-zinc-950 dark:hover:bg-sky-300"
                  >
                    <Plug className="h-3.5 w-3.5" />
                    {c.status === 'connected' ? '重新写入配置' : '一键接入网关'}
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  onClick={() => {
                    void navigator.clipboard?.writeText(c.base_url);
                    onToast(`已复制 ${c.base_url}`);
                  }}
                  className="inline-flex h-7 items-center gap-1 rounded-lg border border-hairline px-2.5 text-[11.5px] text-muted hover:text-ink"
                >
                  <Copy className="h-3.5 w-3.5" />
                  复制端点地址
                </button>
              )}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
