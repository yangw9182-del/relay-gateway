import { useCallback, useEffect, useRef, useState } from 'react';
import {
  CheckCircle2,
  Copy,
  ExternalLink,
  FolderInput,
  KeyRound,
  LogIn,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Trash2,
  X,
} from 'lucide-react';
import { api, del, openExternalUrl, post } from '../lib/api';
import { startPolling } from '../lib/power';
import { useModalFocus } from '../lib/modal-focus';
import { AppleSwitch, ErrorState, LoadingState, Pill } from '../components/Controls';
import { ArmButton } from '../components/Interactions';
import { SubscriptionsExtrasPanel } from '../components/AdvancedPanels';
import type { LoginFlowStatus, SubProviderView, SubsListResponse } from '../types';

export function SubscriptionsPage({
  onToast,
  onAskKey,
}: {
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  onAskKey: () => void;
}) {
  const [data, setData] = useState<SubsListResponse | null>(null);
  /** 'loading' | 'ok' | 'error'：只在完全没数据时才显示占位，刷新失败保留旧卡片 */
  const [phase, setPhase] = useState<'loading' | 'ok' | 'error'>('loading');
  const [busyId, setBusyId] = useState<string | null>(null);
  const [checkinRes, setCheckinRes] = useState<Record<string, any[]>>({});

  const [loginFlow, setLoginFlow] = useState<LoginFlowStatus | null>(null);
  const [callbackInput, setCallbackInput] = useState('');

  const [tokenModal, setTokenModal] = useState<{
    provider: SubProviderView;
    access_token: string;
    refresh_token: string;
    label: string;
    user_id: string;
    enterprise_id: string;
    domain: string;
    project_id: string;
  } | null>(null);

  /* §4.132 两个弹层的焦点管理（Esc / Tab 循环 / 归还焦点），与 Checkin Cookie 弹层同一套。 */
  const oauthPanelRef = useRef<HTMLDivElement | null>(null);
  const tokenPanelRef = useRef<HTMLDivElement | null>(null);
  useModalFocus(oauthPanelRef, useCallback(() => setLoginFlow(null), []), !!loginFlow);
  useModalFocus(tokenPanelRef, useCallback(() => setTokenModal(null), []), !!tokenModal);

  const load = useCallback(async () => {
    try {
      const r = await api<SubsListResponse>('/api/subs');
      setData(r);
      setPhase('ok');
    } catch (e: any) {
      setPhase((p) => (p === 'ok' ? 'ok' : 'error'));
      onToast(e?.message || '加载订阅池失败', 'bad');
    }
  }, [onToast]);

  useEffect(() => {
    void load();
  }, [load]);

  // 自动轮询进行中的浏览器 OAuth / Device Code 会话
  // 注意依赖只能取「流程 id + 状态」这两个标量：若直接依赖 loginFlow 对象，
  // 每 2s setLoginFlow 都会产生新引用 → 定时器被反复清掉重建（空转且容易漏拍）。
  const flowId = loginFlow?.flow_id;
  const flowStatus = loginFlow?.status;
  useEffect(() => {
    if (!flowId || flowStatus !== 'pending') return;
    let stopped = false;
    const tick = async () => {
      if (document.hidden || stopped) return;
      try {
        const r = await api<{ ok: boolean; flow: LoginFlowStatus }>(
          `/api/subs/login/${encodeURIComponent(flowId)}`
        );
        if (stopped) return;
        setLoginFlow(r.flow);
        if (r.flow.status === 'done') {
          onToast(`已登录并启用：${r.flow.account_label || r.flow.provider}`);
          void load();
        } else if (r.flow.status === 'error') {
          onToast(r.flow.error || '登录失败', 'bad');
        }
      } catch {
        /* 忽略短暂轮询抖动 */
      }
    };
    /* 原来是裸 setInterval(2s)：OAuth 登录页开着但面板被切到后台时也在全速轮询。
       统一调度器下变成 有焦点 2s / 失焦 6s / 隐藏 20s，切回来立刻补一拍。 */
    const stop = startPolling(() => void tick(), 2000);
    return () => {
      stopped = true;
      stop();
    };
  }, [flowId, flowStatus, load, onToast]);

  const handleToggleProvider = async (p: SubProviderView, next: boolean) => {
    setBusyId(p.id);
    try {
      await post(`/api/subs/${p.id}/toggle`, { enabled: next });
      onToast(`${p.name} 已${next ? '开启（按需加载）' : '关闭（已释放内存）'}`);
      await load();
    } catch (e: any) {
      if (String(e?.message).includes('401') || String(e?.message).includes('invalid')) onAskKey();
      else onToast(e?.message || '切换失败', 'bad');
    } finally {
      setBusyId(null);
    }
  };

  const handleImportLocal = async (p: SubProviderView) => {
    setBusyId(p.id);
    try {
      const r = await post<{ imported: number; accounts: string[] }>(`/api/subs/${p.id}/import-local`, {});
      onToast(`从本机导入 ${r.imported} 个 ${p.id} 账号并自动启用`);
      await load();
    } catch (e: any) {
      onToast(e?.message || '本机未检测到可用凭证', 'warn');
    } finally {
      setBusyId(null);
    }
  };

  const handleStartLogin = async (p: SubProviderView, mode = '') => {
    setBusyId(p.id);
    try {
      const r = await post<{ ok: boolean; flow: LoginFlowStatus }>(`/api/subs/${p.id}/login`, { mode });
      setLoginFlow(r.flow);
      setCallbackInput('');
      if (r.flow.auth_url) {
        void openExternalUrl(r.flow.auth_url);
      }
    } catch (e: any) {
      onToast(e?.message || '发起登录失败', 'bad');
    } finally {
      setBusyId(null);
    }
  };

  const handleSubmitCallback = async () => {
    if (!loginFlow || !callbackInput.trim()) return;
    try {
      const r = await post<{ ok: boolean; flow: LoginFlowStatus }>(
        `/api/subs/login/${encodeURIComponent(loginFlow.flow_id)}`,
        { callback_url: callbackInput.trim() }
      );
      setLoginFlow(r.flow);
      onToast(`授权完成：${r.flow.account_label || r.flow.provider}`);
      await load();
    } catch (e: any) {
      onToast(e?.message || '回调提交失败', 'bad');
    }
  };

  const handleManualSave = async () => {
    if (!tokenModal || !tokenModal.access_token.trim()) return;
    setBusyId(tokenModal.provider.id);
    try {
      await post(`/api/subs/${tokenModal.provider.id}/import-token`, {
        access_token: tokenModal.access_token.trim(),
        refresh_token: tokenModal.refresh_token.trim() || undefined,
        label: tokenModal.label.trim() || undefined,
        user_id: tokenModal.user_id.trim() || undefined,
        enterprise_id: tokenModal.enterprise_id.trim() || undefined,
        domain: tokenModal.domain.trim() || undefined,
        project_id: tokenModal.project_id.trim() || undefined,
      });
      onToast(`已导入 ${tokenModal.provider.name} 账号`);
      setTokenModal(null);
      await load();
    } catch (e: any) {
      onToast(e?.message || '导入失败', 'bad');
    } finally {
      setBusyId(null);
    }
  };

  const handleDeleteAccount = async (providerId: string, acctId: string) => {
    try {
      await del(`/api/subs/${providerId}/accounts/${encodeURIComponent(acctId)}`);
      onToast('已删除账号');
      await load();
    } catch (e: any) {
      onToast(e?.message || '删除失败', 'bad');
    }
  };

  const handleToggleAccount = async (providerId: string, acctId: string, next: boolean) => {
    try {
      await post(`/api/subs/${providerId}/accounts/${encodeURIComponent(acctId)}`, { enabled: next });
      await load();
    } catch (e: any) {
      onToast(e?.message || '操作失败', 'bad');
    }
  };

  const handleRefreshAccount = async (providerId: string, acctId: string) => {
    try {
      await post(`/api/subs/${providerId}/accounts/${encodeURIComponent(acctId)}/refresh`, {});
      onToast('令牌已刷新');
      await load();
    } catch (e: any) {
      onToast(e?.message || '刷新失败', 'warn');
    }
  };

  const handleEditTags = async (providerId: string, acctId: string, curTags?: string[]) => {
    const raw = window.prompt('输入账号标签（英文逗号分隔）:', (curTags || []).join(', '));
    if (raw === null) return;
    const tags = raw
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
    try {
      await post(`/api/subs/${providerId}/accounts/${encodeURIComponent(acctId)}/tags`, { tags });
      onToast('账号标签已更新');
      await load();
    } catch (e: any) {
      onToast(e?.message || '更新标签失败', 'bad');
    }
  };

  const handleCheckinProvider = async (providerId: string) => {
    setBusyId(`ck:${providerId}`);
    try {
      const r = await post<any>(`/api/subs/${encodeURIComponent(providerId)}/checkin`, {});
      const list = r.results || [];
      setCheckinRes((prev) => ({ ...prev, [providerId]: list }));
      const s = r.summary || {};
      onToast(
        `${providerId} 签到/活动完成：成功 ${s.success || 0} / 已领 ${s.already || 0} / 失败 ${s.fail || 0}`,
        (s.fail || 0) > 0 ? 'warn' : 'ok'
      );
      await load();
    } catch (e: any) {
      onToast(e?.message || '签到执行失败', 'bad');
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div className="space-y-4">
      {/* §4.100：页头与其它页面统一成画布上的 h1 + 副标题 + 右侧动作。
          标题从「订阅登录反代池」收回侧栏上的「登录反代」——6 个字的标题
          比同级页面长一截且与侧栏不一致；三个反代池名本来就在副标题里。
          之前标题压在玻璃卡内 p-4 上，h1 顶边比别的页面低 16px。 */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          {/* §4.87：把三个反代池名从 h1 挪到副标题，标题才能升到 20px
              并继承统一的 accent 短柱。 */}
          <h1 className="text-[20px] font-bold tracking-tight text-ink">登录反代</h1>
          {/* §4.211：副标题是一行槽位，不是两行。全文 68 字在 590px 内容宽下换行成
              36px（两行），把标题块撑到 66px，右侧 Pill + 「刷新状态」按钮被挤到第三行，
              页头实测 110px —— 比全站其它页高出一整行。
              而且被折下去的那半句「零后台轮询与零内存占用」和右边那颗 Pill
              （「全部关闭（零内存占用）」）说的是同一件事，同一条页头里重复了两遍。
              砍掉重复句 + 尾句，只留 61 字，单行 18px，页头 110 → 92，
              与「接入站点 / 账号运维 / 代理出口池」同档。 */}
          <p className="text-[12px] text-muted">
            支持 WorkBuddy / Trae SOLO / 鹊 Built-in OAuth · 三个反代池默认关闭，零后台轮询
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Pill tone={data?.any_enabled ? 'ok' : 'neutral'}>
            {data?.any_enabled ? `已激活 ${data.active_pools} 个反代池` : '全部关闭（零内存占用）'}
          </Pill>
          <button
            type="button"
            onClick={() => void load()}
            className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-hairline px-3 text-[12px] font-medium text-ink hover:bg-black/[0.04] dark:hover:bg-white/[0.06]"
          >
            <RefreshCw className="h-3.5 w-3.5" />
            刷新状态
          </button>
        </div>
      </div>

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
        {phase === 'loading' && !(data?.providers || []).length ? (
          <div className="xl:col-span-2">
            <LoadingState text="正在加载订阅池状态…" />
          </div>
        ) : phase === 'error' && !(data?.providers || []).length ? (
          <div className="xl:col-span-2">
            <ErrorState desc="订阅池状态没能取到，检查网关是否可达、入口密钥是否有效。" onRetry={() => void load()} />
          </div>
        ) : null}
        {(data?.providers || []).map((p) => (
          <section key={p.id} className="apple-card flex flex-col gap-3 rounded-2xl p-4">
            <div className="flex items-start justify-between gap-3">
              <div>
                <div className="flex items-center gap-2">
                  <span className="text-[14px] font-semibold text-ink">{p.name}</span>
                  <span className="rounded bg-black/[0.06] px-1.5 py-0.5 font-mono text-[11px] text-muted dark:bg-white/[0.08]">
                    {p.prefix}*
                  </span>
                  <Pill tone={p.enabled && p.active_count > 0 ? 'ok' : p.enabled ? 'warn' : 'neutral'}>
                    {p.enabled ? `已启用 · ${p.active_count}/${p.account_count} 可用` : '未启用（零开销）'}
                  </Pill>
                </div>
                <p className="mt-1 text-[11.5px] text-muted">{p.description}</p>
              </div>
              <AppleSwitch
                label={`启用 ${p.name}`}
                checked={p.enabled}
                onChange={(v) => {
                  if (busyId !== p.id) void handleToggleProvider(p, v);
                }}
              />
            </div>

            <div className="flex flex-wrap gap-1">
              {p.models.slice(0, 6).map((m) => (
                <button
                  key={m}
                  type="button"
                  title="点击复制模型名"
                  onClick={() => {
                    void navigator.clipboard?.writeText(m);
                    onToast(`已复制模型名 ${m}`);
                  }}
                  /* §4.237：模型名芯片视觉只有 21px 高，命中区纵向撑到 24px。
                     只纵向扩 —— 同一组里芯片横向是 gap-1（4px），扩横会互相抢点击。 */
                  className="rg-hit24 rounded-md border border-hairline/70 px-1.5 py-0.5 font-mono text-[10.5px] text-muted hover:text-ink"
                >
                  {m}
                </button>
              ))}
            </div>

            <div className="flex flex-wrap items-center gap-2 border-t border-hairline/60 pt-2.5">
              {p.supports_local_import && (
                <button
                  type="button"
                  disabled={busyId === p.id}
                  onClick={() => void handleImportLocal(p)}
                  className="inline-flex h-7 items-center gap-1 rounded-lg bg-sky-500/15 px-2.5 text-[11.5px] font-medium text-sky-600 hover:bg-sky-500/25 dark:text-sky-400"
                >
                  <FolderInput className="h-3.5 w-3.5" />
                  一键本机导入
                </button>
              )}
              {p.supports_browser_oauth && (
                <button
                  type="button"
                  disabled={busyId === p.id}
                  onClick={() => void handleStartLogin(p, 'browser')}
                  className="inline-flex h-7 items-center gap-1 rounded-lg bg-emerald-500/15 px-2.5 text-[11.5px] font-medium text-emerald-600 hover:bg-emerald-500/25 dark:text-emerald-400"
                >
                  <LogIn className="h-3.5 w-3.5" />
                  浏览器 OAuth 登录
                </button>
              )}
              {p.supports_device_code && (
                <button
                  type="button"
                  disabled={busyId === p.id}
                  onClick={() => void handleStartLogin(p, 'device')}
                  className="inline-flex h-7 items-center gap-1 rounded-lg bg-violet-500/15 px-2.5 text-[11.5px] font-medium text-violet-600 hover:bg-violet-500/25 dark:text-violet-400"
                >
                  <ShieldCheck className="h-3.5 w-3.5" />
                  Device Code 授权
                </button>
              )}
              <button
                type="button"
                onClick={() =>
                  setTokenModal({
                    provider: p,
                    access_token: '',
                    refresh_token: '',
                    label: '',
                    user_id: '',
                    enterprise_id: '',
                    domain: '',
                    project_id: '',
                  })
                }
                className="inline-flex h-7 items-center gap-1 rounded-lg border border-hairline px-2.5 text-[11.5px] font-medium text-muted hover:text-ink"
              >
                <KeyRound className="h-3.5 w-3.5" />
                手动导入 Token
              </button>
              {['workbuddy', 'workbuddy_intl', 'trae', 'qoder', 'codearts', 'doubao'].includes(p.id) &&
                p.accounts.length > 0 && (
                  <button
                    type="button"
                    disabled={busyId === `ck:${p.id}`}
                    onClick={() => void handleCheckinProvider(p.id)}
                    className="inline-flex h-7 items-center gap-1 rounded-lg bg-amber-500/15 px-2.5 text-[11.5px] font-medium text-amber-600 hover:bg-amber-500/25 dark:text-amber-400"
                  >
                    <Sparkles className="h-3.5 w-3.5" />
                    {busyId === `ck:${p.id}` ? '执行中…' : '签到 & 领活动'}
                  </button>
                )}
            </div>

            {checkinRes[p.id] && checkinRes[p.id].length > 0 && (
              <div className="space-y-1 rounded-lg border border-hairline/60 bg-elevated/50 p-2 text-[11px]">
                {checkinRes[p.id].map((r: any) => (
                  <div key={r.account_id} className="space-y-0.5">
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-medium text-ink">{r.account}</span>
                      <Pill
                        tone={
                          r.status === 'success'
                            ? 'ok'
                            : r.status === 'already' || r.status === 'skip'
                              ? 'neutral'
                              : 'bad'
                        }
                      >
                        {r.status}
                      </Pill>
                    </div>
                    <div className="text-muted">{r.message}</div>
                    {Array.isArray(r.activities) && r.activities.length > 0 && (
                      <div className="flex flex-wrap gap-1 pt-0.5">
                        {r.activities.map((act: any, idx: number) => (
                          <span
                            key={idx}
                            className="rounded border border-hairline/60 px-1.5 py-0.5 font-mono text-[10px] text-muted"
                          >
                            {act.kind}: {act.message}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                ))}
              </div>
            )}

            {p.accounts.length > 0 && (
              <div className="space-y-1.5 rounded-xl bg-black/[0.025] p-2 dark:bg-white/[0.03]">
                {p.accounts.map((a) => (
                  <div
                    key={a.id}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-lg px-2 py-1 text-[11.5px] hover:bg-black/[0.03] dark:hover:bg-white/[0.04]"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="truncate font-medium text-ink">{a.label}</span>
                        <span className="font-mono text-[10.5px] text-muted">{a.token_tail}</span>
                        <span className="text-[10.5px] text-emerald-600 dark:text-emerald-400">
                          成功 {a.ok_count}
                        </span>
                        {a.fail_count > 0 && (
                          <span className="text-[10.5px] text-rose-500">失败 {a.fail_count}</span>
                        )}
                        {(a.tags || []).map((t) => (
                          <Pill key={t} tone="neutral">
                            {t}
                          </Pill>
                        ))}
                      </div>
                      {a.last_error && (
                        <div className="truncate text-[10.5px] text-rose-500">{a.last_error}</div>
                      )}
                    </div>
                    <div className="flex items-center gap-1.5">
                      <button
                        type="button"
                        title="编辑账号标签"
                        onClick={() => void handleEditTags(p.id, a.id, a.tags)}
                        className="rounded px-1.5 py-0.5 text-[10.5px] text-muted hover:bg-black/[0.04] hover:text-ink dark:hover:bg-white/[0.06]"
                      >
                        标签
                      </button>
                      <AppleSwitch
                        /* §4.201：全站 19 个开关里唯一没传 label 的一个 —— 读屏在
                           中文界面里念英文 “toggle”，同页别的开关都是「启用 xxx」。
                           名字里**不要**带开关状态：aria-checked 已经会念开/关，
                           label 再跟着翻成「停用 xxx」就等于同一个状态播两遍。
                           账号行里可辨识的是 a.label（前缀名），句式与上一行
                           站点开关的「启用 ${p.name}」保持一致。 */
                        label={`启用 ${a.label}`}
                        checked={a.enabled}
                        onChange={(v) => void handleToggleAccount(p.id, a.id, v)}
                      />
                      {a.has_refresh && (
                        <button
                          type="button"
                          title="立即刷新 Token"
                          aria-label="立即刷新 Token"
                          onClick={() => void handleRefreshAccount(p.id, a.id)}
                          className="grid h-6 w-6 shrink-0 place-items-center rounded-md text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-ink"
                        >
                          <RefreshCw className="h-3.5 w-3.5" />
                        </button>
                      )}
                      {/* §4.105：原来是 `rounded p-1`（21x21），低于 24 的通用热区下限。
                          这里用 min-w-6 + px-1 而不是固定 w-6 —— ArmButton 进入
                          「确认」态时会把图标换成两个汉字，固定宽度会把文字挤出圆角框。 */}
                      <ArmButton
                        label="删除账号"
                        armedLabel="确认"
                        icon={<Trash2 className="h-3.5 w-3.5" />}
                        onConfirm={() => void handleDeleteAccount(p.id, a.id)}
                        className="grid h-6 min-w-6 shrink-0 place-items-center rounded-md px-1 text-muted transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:bg-elevated hover:text-rose-500"
                      />
                    </div>
                  </div>
                ))}
              </div>
            )}
          </section>
        ))}
      </div>

      {/* OAuth / Device Code Modal */}
      {loginFlow && (
        <div
          /* §4.130：补对话框语义（标题用 aria-labelledby 指向上方 h2）。
             §4.132：补入场动画 —— 与 Checkin Cookie 弹层同一套节奏。 */
          role="dialog"
          aria-modal="true"
          aria-labelledby="rg-oauth-title"
          className="rg-veil fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-sm"
        >
          <div
            ref={oauthPanelRef}
            tabIndex={-1}
            className="apple-glass w-full max-w-lg rounded-2xl p-5 shadow-2xl outline-none [animation:sheetIn_220ms_cubic-bezier(0.33,1,0.68,1)]"
          >
            <div className="flex items-center justify-between">
              <h2 id="rg-oauth-title" className="text-[15px] font-semibold text-ink">
                授权登录：{loginFlow.provider} ({loginFlow.mode})
              </h2>
              {/* §4.168：图标按钮补可读名（title + aria-label 成对，全站惯例）。 */}
              <button
                type="button"
                title="关闭"
                aria-label="关闭授权登录弹层"
                onClick={() => setLoginFlow(null)}
                className="rounded-lg p-1 text-muted hover:text-ink"
              >
                <X className="h-4 w-4" />
              </button>
            </div>
            <div className="mt-3 space-y-3 text-[12.5px]">
              {loginFlow.status === 'done' ? (
                <div className="flex items-center gap-2 rounded-xl bg-emerald-500/15 p-3 text-emerald-600 dark:text-emerald-400">
                  <CheckCircle2 className="h-4 w-4 shrink-0" />
                  <span>登录成功：{loginFlow.account_label || '已写入订阅池'}</span>
                </div>
              ) : (
                <>
                  {loginFlow.user_code && (
                    <div className="rounded-xl bg-violet-500/10 p-3 text-center">
                      <div className="text-[11px] text-muted">在打开的网页中输入以下一次性授权码：</div>
                      <div className="mt-1 flex items-center justify-center gap-2 font-mono text-lg font-bold tracking-widest text-ink">
                        {loginFlow.user_code}
                        <button
                          type="button"
                          title="复制授权码"
                          aria-label="复制授权码"
                          onClick={() => {
                            void navigator.clipboard?.writeText(loginFlow.user_code || '');
                            onToast('已复制授权码');
                          }}
                          className="rounded border border-hairline p-1 text-[11px] font-normal text-muted hover:text-ink"
                        >
                          <Copy className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                  )}
                  {loginFlow.auth_url && (
                    <div className="flex items-center gap-2 rounded-xl border border-hairline p-2.5">
                      <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-muted">
                        {loginFlow.auth_url}
                      </span>
                      <button
                        type="button"
                        onClick={() => void openExternalUrl(loginFlow.auth_url!)}
                        /* §4.112：同 Clients.tsx，手写反色按钮在暗色下会变成纯白块，
                           改成跟 .btn-apple-primary 一致的 sky-400 主色。 */
                        className="inline-flex shrink-0 items-center gap-1 rounded-lg bg-zinc-900 px-2.5 py-1 text-[11.5px] font-medium text-white transition-colors hover:bg-zinc-800 dark:bg-sky-400 dark:text-zinc-950 dark:hover:bg-sky-300"
                      >
                        <ExternalLink className="h-3.5 w-3.5" />
                        打开浏览器
                      </button>
                    </div>
                  )}
                  {loginFlow.mode === 'browser' && (
                    <div className="space-y-1.5 border-t border-hairline/60 pt-3">
                      <div className="text-[11.5px] text-muted">
                        等待浏览器本地回环回调中… 若浏览器跳回无法访问的端口，可将地址栏完整 URL 粘贴到此处手动完成：
                      </div>
                      <div className="flex gap-2">
                        <input
                          aria-label="浏览器回调 URL"
                          value={callbackInput}
                          onChange={(e) => setCallbackInput(e.target.value)}
                          placeholder="http://127.0.0.1:.../authorize?code=..."
                          className="h-8 flex-1 rounded-[10px] border border-hairline bg-transparent px-2.5 font-mono text-[11.5px] text-ink outline-none focus:border-sky-500"
                        />
                        <button
                          type="button"
                          onClick={() => void handleSubmitCallback()}
                          className="h-8 rounded-lg bg-sky-600 px-3 text-[12px] font-medium text-white hover:bg-sky-500"
                        >
                          提交回调
                        </button>
                      </div>
                    </div>
                  )}
                  {loginFlow.error && (
                    <div className="rounded-lg bg-rose-500/15 p-2 text-[12px] text-rose-500">
                      {loginFlow.error}
                    </div>
                  )}
                </>
              )}
            </div>
          </div>
        </div>
      )}

      {/* Manual Token Import Modal */}
      {tokenModal && (
        <div
          /* §4.130：同上，Token 导入弹层补对话框语义。
             §4.132：同上，遮罩淡入 + 面板落下。 */
          role="dialog"
          aria-modal="true"
          aria-labelledby="rg-token-title"
          className="rg-veil fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-sm"
        >
          <div
            ref={tokenPanelRef}
            tabIndex={-1}
            className="apple-glass w-full max-w-md rounded-2xl p-5 shadow-2xl outline-none [animation:sheetIn_220ms_cubic-bezier(0.33,1,0.68,1)]"
          >
            <div className="flex items-center justify-between">
              <h2 id="rg-token-title" className="text-[15px] font-semibold text-ink">
                导入 {tokenModal.provider.name} 凭证
              </h2>
              <button
                type="button"
                title="关闭"
                aria-label="关闭 Token 凭据弹层"
                onClick={() => setTokenModal(null)}
                className="rounded-lg p-1 text-muted hover:text-ink"
              >
                <X className="h-4 w-4" />
              </button>
            </div>
            <div className="mt-3 space-y-2.5 text-[12px]">
              <input
                aria-label="账号备注名"
                value={tokenModal.label}
                onChange={(e) => setTokenModal({ ...tokenModal, label: e.target.value })}
                placeholder="账号备注名（如 主号 / 团队号）"
                className="h-8 w-full rounded-[10px] border border-hairline bg-transparent px-2.5 text-ink outline-none"
              />
              <textarea
                aria-label="access_token"
                rows={3}
                value={tokenModal.access_token}
                onChange={(e) => setTokenModal({ ...tokenModal, access_token: e.target.value })}
                placeholder="access_token / Cloud-IDE-JWT / sk-ant-oat..."
                className="w-full rounded-[10px] border border-hairline bg-transparent p-2.5 font-mono text-[11.5px] text-ink outline-none"
              />
              <input
                aria-label="refresh_token"
                value={tokenModal.refresh_token}
                onChange={(e) => setTokenModal({ ...tokenModal, refresh_token: e.target.value })}
                placeholder="refresh_token（可选）"
                className="h-8 w-full rounded-[10px] border border-hairline bg-transparent px-2.5 font-mono text-[11.5px] text-ink outline-none"
              />
              <div className="grid grid-cols-2 gap-2">
                <input
                  aria-label="user_id"
                  value={tokenModal.user_id}
                  onChange={(e) => setTokenModal({ ...tokenModal, user_id: e.target.value })}
                  placeholder="user_id（可选）"
                  className="h-8 rounded-[10px] border border-hairline bg-transparent px-2.5 text-ink outline-none"
                />
                <input
                  aria-label="enterprise_id 或 project_id"
                  value={tokenModal.enterprise_id}
                  onChange={(e) => setTokenModal({ ...tokenModal, enterprise_id: e.target.value })}
                  placeholder="enterprise_id / project_id（可选）"
                  className="h-8 rounded-[10px] border border-hairline bg-transparent px-2.5 text-ink outline-none"
                />
              </div>
              <div className="flex justify-end gap-2 pt-2">
                <button
                  type="button"
                  onClick={() => setTokenModal(null)}
                  className="h-8 rounded-lg border border-hairline px-3 text-muted hover:text-ink"
                >
                  取消
                </button>
                <button
                  type="button"
                  onClick={() => void handleManualSave()}
                  /* §4.112：手写反色按钮收口到 .btn-apple-primary 的配色。 */
                  className="h-8 rounded-lg bg-zinc-900 px-3.5 font-medium text-white transition-colors hover:bg-zinc-800 dark:bg-sky-400 dark:text-zinc-950 dark:hover:bg-sky-300"
                >
                  保存并启用
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
      {data && (
        <SubscriptionsExtrasPanel
          providers={data.providers}
          onToast={onToast}
          onAskKey={onAskKey}
          onRefresh={() => void load()}
        />
      )}
    </div>
  );
}
