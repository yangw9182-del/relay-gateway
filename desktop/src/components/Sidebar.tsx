import {
  CalendarCheck,
  Cpu,
  Globe,
  LayoutDashboard,
  ListOrdered,
  Server,
  SlidersHorizontal,
} from 'lucide-react';
import { fmtCompact, fmtDur } from '../lib/format';
import type { StatsResponse, ViewKey } from '../types';

interface SidebarProps {
  view: ViewKey;
  onSelect: (v: ViewKey) => void;
  stats: StatsResponse | null;
  listen: string;
}

const GROUPS: {
  title: string;
  items: { key: ViewKey; label: string; icon: typeof LayoutDashboard; badge?: (s: StatsResponse) => string }[];
}[] = [
  {
    title: '运行监控',
    items: [
      { key: 'overview', label: '概览', icon: LayoutDashboard },
      { key: 'groups', label: '接入站点', icon: Server, badge: (s) => fmtCompact(s.totals?.groups_alive || 0) },
      { key: 'models', label: '可用模型', icon: Cpu, badge: (s) => fmtCompact(s.totals?.models || 0) },
      {
        key: 'logs',
        label: '调用记录',
        icon: ListOrdered,
        badge: (s) => fmtCompact((s.req?.ok || 0) + (s.req?.fail || 0)),
      },
    ],
  },
  {
    title: '网络资源',
    items: [
      { key: 'pool', label: '代理池', icon: Globe, badge: (s) => fmtCompact(s.pool?.alive || 0) },
      {
        key: 'checkin',
        label: '自动签到',
        icon: CalendarCheck,
        badge: (s) => (s.checkin?.running ? '运行中' : fmtCompact(s.checkin?.ok_today || 0)),
      },
    ],
  },
  {
    title: '系统偏好',
    items: [{ key: 'settings', label: '设置与自检', icon: SlidersHorizontal }],
  },
];

export function Sidebar({ view, onSelect, stats, listen }: SidebarProps) {
  return (
    <aside className="flex w-[226px] shrink-0 flex-col border-r border-black/[0.08] bg-[#F2F2F7]/75 backdrop-blur-2xl dark:border-white/[0.08] dark:bg-[#1C1C1E]/85">
      <nav className="flex-1 overflow-y-auto px-3 pb-3 pt-4" aria-label="主导航">
        {GROUPS.map((grp) => (
          <div key={grp.title} className="mb-4">
            <div className="px-2.5 pb-1.5 text-[11px] font-semibold tracking-wide text-[#86868B]">
              {grp.title}
            </div>
            <div className="space-y-0.5">
              {grp.items.map((it) => {
                const Icon = it.icon;
                const active = view === it.key;
                const badge = stats && it.badge ? it.badge(stats) : '';
                return (
                  <button
                    key={it.key}
                    type="button"
                    onClick={() => onSelect(it.key)}
                    className={`flex h-[34px] w-full items-center gap-2.5 rounded-[9px] px-2.5 text-left text-[13px] transition ${
                      active
                        ? 'bg-[#007AFF] font-semibold text-white shadow-[0_2px_8px_rgba(0,122,255,0.26)] dark:bg-[#0A84FF]'
                        : 'font-medium text-[#515154] hover:bg-black/[0.055] hover:text-[#1D1D1F] dark:text-[#AEAEB2] dark:hover:bg-white/[0.07] dark:hover:text-[#F5F5F7]'
                    }`}
                  >
                    <Icon size={16} strokeWidth={1.8} className="shrink-0" />
                    <span className="flex-1 truncate">{it.label}</span>
                    {badge !== '' && (
                      <span
                        className={`tabular-nums rounded-full px-1.5 py-0.5 text-[10.5px] font-medium ${
                          active
                            ? 'bg-white/[0.22] text-white'
                            : 'bg-black/[0.06] text-[#86868B] dark:bg-white/[0.09] dark:text-[#8E8E93]'
                        }`}
                      >
                        {badge}
                      </span>
                    )}
                  </button>
                );
              })}
            </div>
          </div>
        ))}
      </nav>

      <div className="p-3">
        <div className="rounded-xl border border-black/[0.06] bg-black/[0.04] px-3 py-2.5 text-[11.5px] dark:border-white/[0.06] dark:bg-white/[0.05]">
          <div className="flex items-center justify-between py-0.5">
            <span className="text-[#86868B]">监听端口</span>
            <span className="font-mono font-medium text-[#1D1D1F] dark:text-[#F5F5F7]">
              {stats?.settings?.listen || listen || '—'}
            </span>
          </div>
          <div className="flex items-center justify-between py-0.5">
            <span className="text-[#86868B]">运行时长</span>
            <span className="tabular-nums font-medium text-[#515154] dark:text-[#AEAEB2]">
              {fmtDur(stats?.uptime_ms)}
            </span>
          </div>
          <div className="flex items-center justify-between py-0.5">
            <span className="text-[#86868B]">内核引擎</span>
            <span className="font-medium text-[#515154] dark:text-[#AEAEB2]">Rust · gw 0.2.2</span>
          </div>
        </div>
      </div>
    </aside>
  );
}
