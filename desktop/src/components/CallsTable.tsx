import { Fragment, useCallback, useEffect, useRef, useState } from 'react';
import { Check, Copy } from 'lucide-react';
import { fmtClock, fmtCompact, fmtMs } from '../lib/format';
import type { CallItem } from '../types';
import { EmptyState, Pill } from './Controls';

export const PROTO_LABELS: Record<string, string> = {
  'openai-chat': 'Chat',
  chat: 'Chat',
  'openai-responses': 'Resp',
  responses: 'Resp',
  'anthropic-messages': 'Claude',
  anthropic: 'Claude',
  'google-gemini': 'Gemini',
  gemini: 'Gemini',
  'openai-completions': 'Comp',
  completions: 'Comp',
};

export const ERR_KIND_LABELS: Record<string, string> = {
  rate: '限流',
  auth: '鉴权',
  balance: '无额度',
  no_balance: '无额度',
  net: '网络',
  upstream: '上游',
  risk: '风控',
  unavailable: '无可用号',
};

export function fmtProxyShort(proxy?: string) {
  if (!proxy) return '';
  if (proxy === 'direct') return '直连';
  if (proxy === 'cli') return 'CLI';
  return proxy.replace(/^https?:\/\//i, '').replace(/^socks5h?:\/\//i, 's5:');
}

/** 调用明细表：可点开每行看完整诊断，支持高亮站点跳转 */
export function CallsTable({
  rows,
  compact = false,
  onInspectSite,
  label,
}: {
  rows: CallItem[];
  compact?: boolean;
  onInspectSite?: (gid: string) => void;
  /** §4.199：这张表的可访问名。同组件被三处复用（监控与流水 / 调用历史 /
   *  首页「最近调用」），名字必须由调用方给，否则读屏器的表格列表里三张
   *  一样的匿名「表格」。 */
  label?: string;
}) {
  const [expandedKey, setExpandedKey] = useState<string | null>(null);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  /* 复制反馈的复位定时器必须能在卸载时清掉：
     表格是随时被轮询刷新的，用户点了「复制诊断 JSON」之后马上切页/刷新，
     1.5 秒后那次 setState 会落到已卸载的组件上（React 19 虽不再报警告，
     但定时器本身仍在跑，最小化到托盘时也会无谓唤醒一次）。 */
  const copyTimer = useRef<number | null>(null);
  const clearCopyTimer = useCallback(() => {
    if (copyTimer.current !== null) {
      window.clearTimeout(copyTimer.current);
      copyTimer.current = null;
    }
  }, []);
  useEffect(() => () => clearCopyTimer(), [clearCopyTimer]);

  if (!rows.length) {
    return <EmptyState title="还没有调用记录" desc="向本地网关发起任意对话请求后会实时展示在这里" />;
  }

  return (
<table aria-label={label} className="w-full border-collapse text-[12px]">
      <thead>
        <tr className="border-b border-hairline/75 text-left text-[11px] font-semibold text-muted">
          <th className="sticky top-0 z-10 bg-surface px-3 py-2">时间 / 通道</th>
          <th className="sticky top-0 z-10 bg-surface px-3 py-2">模型</th>
          <th className="sticky top-0 z-10 bg-surface px-3 py-2">商家 / 站点 / 账号</th>
          <th className="sticky top-0 z-10 bg-surface px-3 py-2 text-right">耗时 / Token</th>
          <th className="sticky top-0 z-10 bg-surface px-3 py-2">结果 / 诊断</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((c) => {
          /*
           * 行身份：**绝不能用数组下标**。
           *
           * `/api/calls` 是「最新在前」（后端 `for c in guard.iter().rev()`），
           * 每 3s 轮询一旦有新记录进来，它插在数组头部 → 所有行的 `idx` 整体后移
           * → 用户展开的那一行会「跳」到位移后的另一条记录上，
           * 「复制诊断 JSON」的已复制标记同理。属「拿位置当身份」类缺陷。
           *
           * 优先用后端持久化主键 `id`（`/api/calls/history` 带）；
           * 实时窗口源没有 id，退化成内容组合键。理论上同秒同账号同模型的
           * 重复记录会共享展开态，但那种记录在视觉上本就无法区分，可接受。
           */
          const rowKey =
            c.id != null
              ? 'c' + c.id
              : `${c.ts}-${c.gid}-${c.account}-${c.model}-${c.req_model || ''}`;
          const expanded = expandedKey === rowKey;
          const proto = c.protocol ? PROTO_LABELS[c.protocol] || c.protocol : '';
          const reqM = c.req_model || c.model || '—';
          const mappedDiff = c.real_model && c.real_model !== reqM;
          const pt = c.prompt_tokens || 0;
          const ct = c.completion_tokens || 0;
          const cached = c.cached_tokens || 0;
          const hasTokens = pt > 0 || ct > 0;
          const statusCode = c.status || (c.ok ? 200 : 0);
          const ek = c.err_kind ? ERR_KIND_LABELS[c.err_kind] || c.err_kind : '';
          const isPseudo = c.note?.includes('pseudo');
          const pShort = fmtProxyShort(c.proxy);

          return (
            <Fragment key={rowKey}>
              <tr
                /* §4.129：整行是一个「点开看详情」的开关，但原来只有 onClick ——
                   键盘用户无法展开任何一行（Tab 会直接跳过整张表）。
                   只补 tabIndex + Enter/Space，不加 role="button"：tr 的角色应当保持
                   row，否则表格的行/列语义（以及读屏的「第 N 行」播报）会被破坏。 */
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ' || e.key === 'Spacebar') {
                    e.preventDefault();
                    setExpandedKey(expanded ? null : rowKey);
                  }
                }}
                onClick={() => setExpandedKey(expanded ? null : rowKey)}
                className={`cursor-pointer border-b border-hairline/45 transition-[background-color,opacity] last:border-b-0 hover:bg-elevated/70 ${
                  expanded ? 'bg-elevated/60' : ''
                }`}
              >
                <td className="whitespace-nowrap px-3 py-2 align-top">
                  <div className="font-mono text-[11.5px] text-ink">{fmtClock(c.ts)}</div>
                  <div className="mt-0.5 flex items-center gap-1">
                    {proto && (
                      <span className="rounded bg-sky-500/12 px-1 py-0.2 font-mono text-[10px] font-semibold text-sky-600 dark:text-sky-400">
                        {proto}
                      </span>
                    )}
                    <span
                      className={`rounded px-1 py-0.2 font-mono text-[10px] ${
                        isPseudo
                          ? 'bg-violet-500/12 text-violet-600 dark:text-violet-400'
                          : c.stream
                            ? 'bg-emerald-500/12 text-emerald-600 dark:text-emerald-400'
                            : 'bg-black/[0.05] text-muted dark:bg-white/[0.06]'
                      }`}
                    >
                      {isPseudo ? '伪流' : c.stream ? 'SSE' : 'JSON'}
                    </span>
                  </div>
                </td>

                <td className="max-w-[175px] px-3 py-2 align-top">
                  <div className="truncate font-mono text-[12px] font-semibold text-ink" title={reqM}>
                    {reqM}
                  </div>
                  {mappedDiff && (
                    <div className="truncate font-mono text-[10.5px] text-muted" title={`上游真实模型: ${c.real_model}`}>
                      ↳ {c.real_model}
                    </div>
                  )}
                </td>

                <td className="max-w-[190px] px-3 py-2 align-top">
                  {c.provider && (
                    <div className="truncate text-[10.5px] font-semibold text-violet-600 dark:text-violet-400" title={`商家: ${c.provider}`}>
                      {c.provider}
                    </div>
                  )}
                  <div className="flex items-center gap-1">
                    {onInspectSite && c.gid && !['auto'].includes(c.gid) ? (
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          onInspectSite(c.gid);
                        }}
                        className="truncate font-medium text-sky-600 underline decoration-transparent transition-colors duration-150 hover:decoration-current dark:text-sky-400"
                        title={`查看站 ${c.gid}`}
                      >
                        {c.gid}
                      </button>
                    ) : (
                      <span className="truncate font-medium text-ink">{c.gid || '—'}</span>
                    )}
                    {(c.attempt || 1) > 1 && (
                      <span className="shrink-0 rounded bg-amber-500/15 px-1 font-mono text-[10px] text-amber-600 dark:text-amber-400">
                        #{c.attempt}
                      </span>
                    )}
                  </div>
                  <div className="mt-0.5 flex items-center gap-1.5 text-[10.5px] text-muted">
                    <span className="truncate">{c.account || '—'}</span>
                    {pShort && (
                      <span className="shrink-0 rounded border border-hairline/70 px-1 font-mono text-[9.5px]">
                        {pShort}
                      </span>
                    )}
                  </div>
                </td>

                <td className="whitespace-nowrap px-3 py-2 text-right align-top font-mono tabular-nums">
                  <div className="text-[12px] font-semibold text-ink">{fmtMs(c.ms)}</div>
                  {c.stream && (c.ttft_ms || 0) > 0 && c.ttft_ms !== c.ms ? (
                    <div className="text-[10px] text-sky-500">TTFT {fmtMs(c.ttft_ms)}</div>
                  ) : hasTokens ? (
                    <div className="text-[10px] text-muted">
                      ↑{fmtCompact(pt)} ↓{fmtCompact(ct)}
                      {cached > 0 ? ` ⚡${fmtCompact(cached)}` : ''}
                    </div>
                  ) : null}
                </td>

                <td className={`${compact ? 'max-w-[165px]' : 'max-w-[260px]'} px-3 py-2 align-top`}>
                  <div className="flex items-center gap-1">
                    <Pill tone={c.ok ? 'ok' : 'bad'}>
                      {statusCode > 0 ? `${statusCode} ` : ''}
                      {c.ok ? '成功' : ek || '失败'}
                    </Pill>
                    {c.client_key && c.client_key !== 'root' && !compact && (
                      <span className="truncate rounded border border-hairline/70 px-1 font-mono text-[10px] text-muted">
                        {c.client_key}
                      </span>
                    )}
                  </div>
                  {c.note && (
                    <div className="mt-0.5 truncate text-[10.5px] text-muted" title={c.note}>
                      {c.note}
                    </div>
                  )}
                </td>
              </tr>
              {expanded && (
                <tr className="border-b border-hairline/60 bg-elevated/85">
                  <td colSpan={5} className="px-3.5 py-2.5 text-[11.5px]">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex flex-wrap items-center gap-x-4 gap-y-1 font-mono text-[11px] text-muted">
                        <span>
                          密钥: <b className="text-ink">{c.client_key || 'root'}</b>
                        </span>
                        <span>
                          路由: <b className="text-ink">{reqM}</b>
                          {c.real_model ? ` → ${c.real_model}` : ''}
                        </span>
                        <span>
                          商家: <b className="text-ink">{c.provider || c.gid}</b>
                        </span>
                        <span>
                          出口: <b className="text-ink">{c.proxy || '—'}</b>
                        </span>
                        <span>
                          耗时: <b className="text-ink">{fmtMs(c.ms)}</b>
                          {(c.ttft_ms || 0) > 0 ? ` (TTFT ${fmtMs(c.ttft_ms)})` : ''}
                        </span>
                        <span>
                          Token: <b className="text-ink">{pt}</b> in / <b className="text-ink">{ct}</b> out
                          {cached > 0 ? ` / ${cached} cached` : ''}
                          {typeof c.cost_usd === 'number' && c.cost_usd > 0
                            ? ` · $${c.cost_usd.toFixed(6)}`
                            : ''}
                        </span>
                      </div>
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          void navigator.clipboard?.writeText(JSON.stringify(c, null, 2));
                          clearCopyTimer();
                          setCopiedKey(rowKey);
                          copyTimer.current = window.setTimeout(() => setCopiedKey(null), 1500);
                        }}
                        className="btn-apple-secondary px-2 py-0.5 text-[10.5px]"
                      >
                        {copiedKey === rowKey ? <Check size={11} className="text-emerald-500" /> : <Copy size={11} />}
                        {copiedKey === rowKey ? '已复制' : '复制诊断 JSON'}
                      </button>
                    </div>
                    {c.note && (
                      <div className="mt-1.5 rounded-lg border border-hairline/60 bg-surface px-2.5 py-1.5 font-mono text-[11px] text-ink">
                        {c.note}
                      </div>
                    )}
                  </td>
                </tr>
              )}
            </Fragment>
          );
        })}
      </tbody>
    </table>
  );
}
