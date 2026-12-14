import { useState } from 'react';
import { Activity, CalendarCheck, Maximize2, Minus, Network, RefreshCw, Zap } from 'lucide-react';
import { getEntryKey, minimizeToTray, post } from '../lib/api';
import { ArmButton } from './Interactions';
import { fmtCompact } from '../lib/format';
import type { StatsResponse } from '../types';

export function MiniHud({
  stats,
  listen,
  onRestore,
  onReloadStats,
  onToast,
  onAskKey,
  onOpenView,
}: {
  stats: StatsResponse | null;
  listen: string;
  onRestore: () => void;
  onReloadStats: () => void;
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
  onAskKey: () => void;
  onOpenView: (view: 'checkin' | 'pool' | 'overview') => void;
}) {
  const [busy, setBusy] = useState<'checkin' | 'rebind' | 'test' | null>(null);
  const [pingLabel, setPingLabel] = useState<string | null>(null);

  const requireKey = () => {
    if (!getEntryKey()) {
      onToast('请先设置入口密钥', 'warn');
      onAskKey();
      return false;
    }
    return true;
  };

  const handleCheckin = async () => {
    if (!requireKey()) return;
    setBusy('checkin');
    try {
      const r = await post<{ success?: number; failed?: number }>('/api/checkin/run', {
        dry: false,
        force: false,
        only_names: [],
        concurrency: 16,
      });
      onToast(`签到完成：成功 ${r.success ?? 0} · 失败 ${r.failed ?? 0}`);
      onReloadStats();
    } catch (e: any) {
      onToast(e?.message || '签到失败', 'bad');
    } finally {
      setBusy(null);
    }
  };

  const handleRebind = async () => {
    if (!requireKey()) return;
    setBusy('rebind');
    try {
      const r = await post<{ cleared?: number }>('/api/proxy/rebind', {});
      onToast(r.cleared ? `已换新出口 ${r.cleared} 个` : '暂无绑定出口可解绑');
      onReloadStats();
    } catch (e: any) {
      onToast(e?.message || '换绑失败', 'bad');
    } finally {
      setBusy(null);
    }
  };

  const handleSelftest = async () => {
    setBusy('test');
    try {
      const r = await post<{ ok?: boolean; ms?: number; model?: string; status?: number }>('/api/test', {
        prompt: 'hi',
      });
      setPingLabel(r.ok ? `${r.ms ?? 0}ms` : `ERR ${r.status ?? ''}`);
      onToast(
        r.ok ? `自检通过 · ${r.model || 'auto'} (${r.ms ?? 0}ms)` : `自检失败 HTTP ${r.status ?? ''}`,
        r.ok ? 'ok' : 'bad'
      );
      onReloadStats();
    } catch (e: any) {
      setPingLabel('ERR');
      onToast(e?.message || '自检异常', 'bad');
    } finally {
      setBusy(null);
    }
  };

  const scope = stats?.settings?.proxy_scope || 'all';
  const scopeText =
    scope === 'cn' ? '仅国内' : scope === 'foreign' ? '仅海外' : scope === 'off' ? '已关闭' : '全代理';

  return (
    <div className="flex h-screen w-screen flex-col justify-between overflow-hidden bg-canvas p-2.5 text-ink select-none">
      {/* Draggable Mini Header */}
      <div
        data-tauri-drag-region
        className="flex items-center justify-between gap-2 rounded-xl border border-hairline/75 bg-surface/90 px-2.5 py-1.5 backdrop-blur-md"
      >
        <div className="pointer-events-none flex min-w-0 items-center gap-1.5">
          <span
            className={`h-2 w-2 shrink-0 rounded-full ${
              stats ? 'bg-emerald-500 shadow-[0_0_0_2px_rgba(16,185,129,0.22)]' : 'animate-pulse bg-amber-500'
            }`}
          />
          <span className="truncate text-[12px] font-bold tracking-tight">Relay Gateway</span>
          <span className="rounded bg-elevated px-1 py-0.5 font-mono text-[10px] text-muted">
            :{listen.split(':').pop() || '8788'}
          </span>
        </div>

        <div onMouseDown={(e) => e.stopPropagation()} className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => void minimizeToTray()}
            title="收进系统托盘"
            className="grid h-6 w-6 place-items-center rounded-md text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-ink"
          >
            <Minus size={12.5} />
          </button>
          <button
            type="button"
            onClick={onRestore}
            title="还原为主界面"
            className="inline-flex h-6 items-center gap-1 rounded-md bg-elevated px-2 text-[11px] font-medium text-ink transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:bg-sky-500 hover:text-white"
          >
            <Maximize2 size={11} />
            展开
          </button>
        </div>
      </div>

      {/* 3 Compact Telemetry Cards */}
      <div className="grid grid-cols-3 gap-2">
        <button
          type="button"
          onClick={() => {
            onRestore();
            onOpenView('overview');
          }}
          className="rounded-xl border border-hairline/75 bg-surface px-2.5 py-2 text-left transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:border-sky-400/50"
        >
          <div className="text-[10px] font-medium text-muted">可用站点</div>
          <div className="mt-0.5 font-mono text-[15px] font-bold tabular-nums text-emerald-500">
            {fmtCompact(stats?.totals?.groups_alive)}
            <span className="ml-0.5 text-[10.5px] font-normal text-muted">/{fmtCompact(stats?.totals?.groups)}</span>
          </div>
        </button>

        <button
          type="button"
          onClick={() => {
            onRestore();
            onOpenView('pool');
          }}
          className="rounded-xl border border-hairline/75 bg-surface px-2.5 py-2 text-left transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:border-sky-400/50"
        >
          <div className="flex items-center justify-between text-[10px] font-medium text-muted">
            <span>出口池</span>
            <span className="text-[9.5px] text-sky-500">{scopeText}</span>
          </div>
          <div className="mt-0.5 font-mono text-[15px] font-bold tabular-nums text-ink">
            {fmtCompact(stats?.pool?.alive)}
            <span className="ml-1 text-[10px] font-normal text-muted">CN {fmtCompact(stats?.pool?.cn)}</span>
          </div>
        </button>

        <button
          type="button"
          onClick={() => {
            onRestore();
            onOpenView('checkin');
          }}
          className="rounded-xl border border-hairline/75 bg-surface px-2.5 py-2 text-left transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:border-sky-400/50"
        >
          <div className="text-[10px] font-medium text-muted">今日签到</div>
          <div className="mt-0.5 font-mono text-[15px] font-bold tabular-nums text-violet-500">
            {fmtCompact(stats?.checkin?.ok_today)}
            <span className="ml-0.5 text-[10.5px] font-normal text-muted">
              /{fmtCompact(stats?.checkin?.sites)}
            </span>
          </div>
        </button>
      </div>

      {/* Bottom 1-Click Action Strip */}
      <div className="grid grid-cols-3 gap-2">
        <button
          type="button"
          disabled={busy !== null || !!stats?.checkin?.running}
          onClick={() => void handleCheckin()}
          className="btn-apple-primary h-8 justify-center px-2 text-[11.5px]"
        >
          {busy === 'checkin' || stats?.checkin?.running ? (
            <RefreshCw size={12} className="animate-spin" />
          ) : (
            <CalendarCheck size={12} />
          )}
          全站签到
        </button>
        <ArmButton
          label="换新 IP"
          armedLabel="确认换新"
          disabled={busy !== null}
          icon={
            <span className="inline-flex items-center gap-1">
              <Network size={12} />
              换新 IP
            </span>
          }
          className="btn-apple-secondary h-8 justify-center px-2 text-[11.5px]"
          onConfirm={() => void handleRebind()}
        />
        <button
          type="button"
          disabled={busy !== null}
          onClick={() => void handleSelftest()}
          className="btn-apple-secondary h-8 justify-center px-2 text-[11.5px]"
        >
          {busy === 'test' ? (
            <Activity size={12} className="animate-spin text-sky-500" />
          ) : (
            <Zap size={12} className="text-amber-500" />
          )}
          {pingLabel ? `自检 ${pingLabel}` : '快速自检'}
        </button>
      </div>
    </div>
  );
}
