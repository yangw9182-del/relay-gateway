import { Bolt, CalendarCheck, CopyPlus, GripVertical, KeyRound, RefreshCw, X, Zap } from 'lucide-react';
import { fmtMs } from '../../lib/format';
import { getEntryKey } from '../../lib/api';
import { Pill } from '../Controls';
import { CopyChip } from './ModuleShell';
import { useInstanceScope } from './InstanceContext';
import type { OverviewCtx } from './shared';

/** ① 控制总览：入口地址 / 密钥 / 快捷动作 */
export function HeroModule({ ctx }: { ctx: OverviewCtx }) {
  const { stats, listen, onAction, onNavigate, copiedKey, copyItem } = ctx;
  const scope = useInstanceScope();
  const entryKey = getEntryKey();
  const baseEndpoint = `http://${listen || '127.0.0.1:8788'}/v1`;
  const maskedEntryKey = entryKey
    ? entryKey.length > 10
      ? `${entryKey.slice(0, 6)}••${entryKey.slice(-4)}`
      : `${entryKey.slice(0, 3)}•••`
    : '';
  const stRes = stats?.selftest;

  return (
    <div className="apple-card group relative flex h-full flex-col overflow-hidden">
      <div className="drag-handle flex shrink-0 cursor-grab items-center justify-between gap-2 px-3 py-1.5 active:cursor-grabbing">
        <GripVertical size={13} className="shrink-0 text-muted/25 transition group-hover:text-muted/70" />
        <div className="no-drag ml-auto flex shrink-0 items-center gap-1">
          {scope && (
            <button
              type="button"
              onClick={scope.duplicate}
              title="复制这一块（形态一起带走）"
              className="grid h-6 w-6 place-items-center rounded-md text-muted/50 opacity-0 transition hover:bg-elevated hover:text-ink group-hover:opacity-100"
            >
              <CopyPlus size={13} />
            </button>
          )}
          {scope && (
            <button
              type="button"
              onClick={scope.remove}
              title="移除这一块（可从「模块管理」加回来）"
              className="grid h-6 w-6 place-items-center rounded-md text-muted/50 transition hover:bg-elevated hover:text-ink"
            >
              <X size={13} />
            </button>
          )}
        </div>
      </div>
      <div className="pointer-events-none absolute -right-14 -top-14 h-44 w-44 rounded-full bg-sky-500/10 blur-2xl" />
      <div className="relative flex min-h-0 flex-1 flex-wrap items-start justify-between gap-3 p-4 sm:p-5 sm:pt-3">
        <div className="min-w-0 space-y-2">
          <h1 className="text-[20px] font-bold tracking-tight text-ink">控制总览</h1>
          <div className="flex flex-wrap items-center gap-2">
            <Pill tone={stats ? 'ok' : 'warn'}>
              <span
                className={`h-1.5 w-1.5 rounded-full ${stats ? 'bg-emerald-500' : 'bg-amber-500 animate-pulse'}`}
              />
              {stats ? '服务运行中' : '等待连接'}
            </Pill>
            <Pill tone="info">{stats?.settings?.balance_pool || 'round-robin'}</Pill>
            {stRes && (
              <Pill tone={stRes.ok ? 'ok' : 'bad'}>
                {stRes.ok ? `自检正常 · ${fmtMs(stRes.ms)}` : `自检异常 HTTP ${stRes.status}`}
              </Pill>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-2 text-[12px] text-muted">
            <span>接入地址</span>
            <CopyChip
              text={baseEndpoint}
              label="接口地址"
              copied={copiedKey === 'endpoint'}
              onCopy={(t, l) => copyItem('endpoint', t, l)}
            >
              {baseEndpoint}
            </CopyChip>
            <span>入口密钥</span>
            {entryKey ? (
              <CopyChip
                text={entryKey}
                label="入口密钥 KEY"
                copied={copiedKey === 'entrykey'}
                onCopy={(t, l) => copyItem('entrykey', t, l)}
              >
                <KeyRound size={11} className="text-sky-500" />
                {maskedEntryKey}
              </CopyChip>
            ) : (
              <span className="font-mono text-[11.5px]">无密码直连（免 Bearer）</span>
            )}
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button type="button" className="btn-apple-secondary" onClick={() => onAction('test')}>
            <Zap size={14} className="text-sky-500" />
            快速自检
          </button>
          <button type="button" className="btn-apple-secondary" onClick={() => onAction('verify')}>
            <Bolt size={14} className="text-amber-500" />
            测速出口池
          </button>
          <button type="button" className="btn-apple-secondary" onClick={() => onAction('reload')}>
            <RefreshCw size={14} />
            热重载
          </button>
          <button type="button" className="btn-apple-primary" onClick={() => onNavigate('checkin')}>
            <CalendarCheck size={14} />
            打开签到中心
          </button>
        </div>
      </div>
    </div>
  );
}
