import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import {
  api,
  getEntryKey,
  initGatewayBridge,
  isTauri,
  post,
  setEntryKey,
  syncTrayTooltip,
} from './lib/api';
import { fmtClock, fmtCompact } from './lib/format';
import type { SeriesBucket, StatsResponse, ViewKey } from './types';
import { TitleBar } from './components/TitleBar';
import { Sidebar } from './components/Sidebar';
import { SheetModal, type SheetConfig } from './components/SheetModal';
import { CommandPalette, type PaletteCommand } from './components/CommandPalette';
import { InspectorDrawer } from './components/InspectorDrawer';
import { Toaster, type ToastItem } from './components/Toaster';
import { OverviewPage } from './pages/Overview';
import { GroupsPage } from './pages/Groups';
import { ModelsPage } from './pages/Models';
import { LogsPage } from './pages/Logs';
import { PoolPage } from './pages/Pool';
import { CheckinPage } from './pages/Checkin';
import { SettingsPage } from './pages/Settings';

export default function App() {
  const [view, setView] = useState<ViewKey>(() => {
    const saved = localStorage.getItem('rg.view') as ViewKey | null;
    return saved || 'overview';
  });
  const [dark, setDark] = useState<boolean>(() =>
    document.documentElement.classList.contains('dark')
  );
  const [listenAddr, setListenAddr] = useState('127.0.0.1:8788');
  const [stats, setStats] = useState<StatsResponse | null>(null);
  const [series, setSeries] = useState<SeriesBucket[]>([]);
  const [seriesWin, setSeriesWin] = useState<'15' | '30' | '60'>('30');
  const [syncTs, setSyncTs] = useState<number>(0);

  const [globalQuery, setGlobalQuery] = useState('');
  const [inspGid, setInspGid] = useState<string | null>(null);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [sheet, setSheet] = useState<SheetConfig | null>(null);
  const [reloading, setReloading] = useState(false);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [ready, setReady] = useState(false);

  const toastSeq = useRef(1);
  const toast = useCallback((msg: string, kind: 'ok' | 'warn' | 'bad' = 'ok') => {
    const id = toastSeq.current++;
    setToasts((prev) => [...prev, { id, msg, kind }]);
    setTimeout(
      () => setToasts((prev) => prev.filter((t) => t.id !== id)),
      kind === 'bad' ? 4200 : 2500
    );
  }, []);

  const toggleTheme = useCallback(() => {
    setDark((prev) => {
      const next = !prev;
      document.documentElement.classList.toggle('dark', next);
      localStorage.setItem('rg.theme', next ? 'dark' : 'light');
      return next;
    });
  }, []);

  const selectView = useCallback((v: ViewKey) => {
    setView(v);
    localStorage.setItem('rg.view', v);
  }, []);

  const loadStats = useCallback(async () => {
    try {
      const s = await api<StatsResponse>('/api/stats?lite=1');
      setStats(s);
      setSyncTs(Date.now());
      void syncTrayTooltip(
        `Relay Gateway · 活站 ${fmtCompact(s.totals?.groups_alive)} · 出口 ${fmtCompact(s.pool?.alive)} · 今日签到 ${fmtCompact(s.checkin?.ok_today)}`
      );
    } catch {
      /* ignore */
    }
  }, []);

  const loadSeries = useCallback(async (win: string) => {
    try {
      const d = await api<{ series: SeriesBucket[] }>('/api/series?minutes=' + win);
      setSeries(d?.series || []);
    } catch {
      /* ignore */
    }
  }, []);

  useEffect(() => {
    void (async () => {
      try {
        const info = await initGatewayBridge();
        setListenAddr(info.listen);
      } catch {
        /* ignore */
      }
      setReady(true);
    })();
  }, []);

  useEffect(() => {
    if (!ready) return;
    void loadStats();
    if (view === 'overview') void loadSeries(seriesWin);
    const id = setInterval(() => {
      if (document.hidden) return;
      void loadStats();
      if (view === 'overview') void loadSeries(seriesWin);
    }, 5000);
    return () => clearInterval(id);
  }, [ready, view, seriesWin, loadStats, loadSeries]);

  const askKey = useCallback(() => {
    setSheet({
      title: '设置入口密钥',
      desc: '写操作与受保护接口将使用此 Bearer Token；留空确认则清除本地保存的密钥。',
      fields: [
        {
          id: 'key',
          label: 'Gateway Entry Key',
          value: getEntryKey(),
          placeholder: 'sk-gw-...',
        },
      ],
      okText: '保存密钥',
      onConfirm: (vals) => {
        const k = (vals.key || '').trim();
        setEntryKey(k);
        toast(k ? '入口密钥已保存' : '已清除本地密钥');
        void loadStats();
      },
    });
  }, [toast, loadStats]);

  const runAction = useCallback(
    async (act: 'reload' | 'fetch' | 'verify' | 'test' | 'rebind' | 'recheck') => {
      if (act === 'test') {
        selectView('settings');
        return;
      }
      if (!getEntryKey()) {
        toast('请先设置入口密钥', 'warn');
        askKey();
        return;
      }
      try {
        if (act === 'reload') {
          setReloading(true);
          await post('/api/reload');
          toast('配置已热重载');
          await loadStats();
          setTimeout(() => setReloading(false), 500);
        } else if (act === 'fetch' || act === 'verify') {
          const verify = act === 'verify';
          const r = await post<{ fetched?: number; verified?: number; total?: number }>(
            '/api/proxy/refresh',
            { verify, limit: verify ? 300 : 600 }
          );
          toast(
            verify
              ? `测速完成，可用 ${r.verified || 0} 个`
              : `已入池 ${r.total || r.fetched || 0} 个出口`
          );
          await loadStats();
        } else if (act === 'rebind') {
          const r = await post<{ cleared: number }>('/api/proxy/rebind', {});
          toast(r.cleared > 0 ? `已解绑 ${r.cleared} 个账号的出口` : '当前没有被绑定的出口');
          await loadStats();
        } else if (act === 'recheck') {
          const r = await post<{ accounts_cleared: number; bindings_cleared: number }>(
            '/api/recheck',
            {}
          );
          toast(
            `已重置 ${r.accounts_cleared} 个账号的冷却，解绑 ${r.bindings_cleared} 个出口`
          );
          await loadStats();
        }
      } catch (e: any) {
        toast(e?.message || '执行失败', 'bad');
        setReloading(false);
      }
    },
    [askKey, loadStats, selectView, toast]
  );

  // Listen to native Tauri Tray menu events
  useEffect(() => {
    if (!isTauri()) return;
    let unlistenNav: (() => void) | undefined;
    let unlistenAct: (() => void) | undefined;
    void (async () => {
      unlistenNav = await listen<string>('tray-nav', (ev) => {
        if (ev.payload) selectView(ev.payload as ViewKey);
      });
      unlistenAct = await listen<string>('tray-action', (ev) => {
        if (ev.payload === 'rebind') void runAction('rebind');
        else if (ev.payload === 'reload') void runAction('reload');
      });
    })();
    return () => {
      unlistenNav?.();
      unlistenAct?.();
    };
  }, [runAction, selectView]);

  // Global keyboard shortcuts (⌘K / Alt+T / ⇧⌘R / Esc)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      if (mod && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setPaletteOpen((p) => !p);
      } else if (mod && e.shiftKey && e.key.toLowerCase() === 'r') {
        e.preventDefault();
        void runAction('reload');
      } else if (e.altKey && e.key.toLowerCase() === 't') {
        e.preventDefault();
        toggleTheme();
      } else if (e.key === 'Escape') {
        if (sheet) setSheet(null);
        else if (paletteOpen) setPaletteOpen(false);
        else if (inspGid) setInspGid(null);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [inspGid, paletteOpen, runAction, sheet, toggleTheme]);

  const paletteCommands: PaletteCommand[] = useMemo(
    () => [
      { title: '概览视图', tag: 'View', run: () => selectView('overview') },
      { title: '接入站点', tag: 'View', run: () => selectView('groups') },
      { title: '可用模型', tag: 'View', run: () => selectView('models') },
      { title: '调用记录', tag: 'View', run: () => selectView('logs') },
      { title: '代理池管理', tag: 'View', run: () => selectView('pool') },
      { title: '自动签到', tag: 'View', run: () => selectView('checkin') },
      { title: '设置与自检', tag: 'View', run: () => selectView('settings') },
      { title: '重新加载配置', tag: 'Run', run: () => void runAction('reload') },
      { title: '拉取新出口 IP', tag: 'Run', run: () => void runAction('fetch') },
      { title: '测速 300 个出口', tag: 'Run', run: () => void runAction('verify') },
      { title: '全部换新出口', tag: 'Run', run: () => void runAction('rebind') },
      { title: '重置冷却与黑名单', tag: 'Run', run: () => void runAction('recheck') },
      { title: '切换明暗外观', tag: 'Theme', run: toggleTheme },
      { title: '设置入口密钥', tag: 'Auth', run: askKey },
    ],
    [askKey, runAction, selectView, toggleTheme]
  );

  const reqOk = stats?.req?.ok || 0;
  const reqFail = stats?.req?.fail || 0;

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-[#F5F5F7] text-[#1D1D1F] dark:bg-[#0B0B0D] dark:text-[#F5F5F7]">
      <TitleBar
        listen={stats?.settings?.listen || listenAddr}
        dark={dark}
        reloading={reloading}
        globalQuery={globalQuery}
        onGlobalQuery={(q) => {
          setGlobalQuery(q);
          if (q.trim() && view !== 'groups') selectView('groups');
        }}
        onOpenPalette={() => setPaletteOpen(true)}
        onReload={() => void runAction('reload')}
        onToggleTheme={toggleTheme}
        onAskKey={askKey}
      />

      <div className="flex min-h-0 flex-1 overflow-hidden">
        <Sidebar view={view} onSelect={selectView} stats={stats} listen={listenAddr} />

        <main className="flex min-w-0 flex-1 flex-col overflow-hidden">
          <div className="flex-1 overflow-y-auto px-6 py-5">
            <div className="mx-auto max-w-[1440px]">
              {view === 'overview' && (
                <OverviewPage
                  stats={stats}
                  series={series}
                  seriesWin={seriesWin}
                  onChangeSeriesWin={(w) => {
                    setSeriesWin(w);
                    void loadSeries(w);
                  }}
                  onNavigate={selectView}
                  onAction={(a) => void runAction(a)}
                />
              )}
              {view === 'groups' && (
                <GroupsPage query={globalQuery} onInspect={(gid) => setInspGid(gid)} />
              )}
              {view === 'models' && <ModelsPage />}
              {view === 'logs' && <LogsPage calls={stats?.calls || []} />}
              {view === 'pool' && <PoolPage onToast={toast} onAskKey={askKey} />}
              {view === 'checkin' && <CheckinPage onToast={toast} onAskKey={askKey} />}
              {view === 'settings' && (
                <SettingsPage
                  stats={stats}
                  onReloadStats={() => void loadStats()}
                  onToast={toast}
                  onAskKey={askKey}
                  onAction={(a) => void runAction(a)}
                />
              )}
            </div>
          </div>

          <footer className="flex h-7 shrink-0 items-center gap-3 border-t border-black/[0.07] bg-[#F2F2F7]/75 px-5 text-[11px] text-[#86868B] dark:border-white/[0.08] dark:bg-[#1C1C1E]/85">
            <span className="inline-flex items-center gap-1.5 font-medium text-[#1D1D1F] dark:text-[#F5F5F7]">
              <span
                className={`h-1.5 w-1.5 rounded-full ${
                  reqFail > 0 && reqOk === 0 ? 'bg-[#FF3B30]' : 'bg-[#34C759]'
                }`}
              />
              运行中
            </span>
            <span className="h-2.5 w-px bg-black/10 dark:bg-white/10" />
            <span className="tabular-nums">
              请求 {fmtCompact(reqOk + reqFail)} · 成功 {fmtCompact(reqOk)} · 失败{' '}
              {fmtCompact(reqFail)}
            </span>
            <span className="h-2.5 w-px bg-black/10 dark:bg-white/10" />
            <span className="tabular-nums">
              出口 {fmtCompact(stats?.pool?.alive || 0)} / {fmtCompact(stats?.pool?.total || 0)}
            </span>
            <div className="flex-1" />
            <span className="tabular-nums">
              {syncTs ? `同步于 ${fmtClock(syncTs)}` : '连接内核中…'}
            </span>
          </footer>
        </main>
      </div>

      <InspectorDrawer
        gid={inspGid}
        onClose={() => setInspGid(null)}
        onChanged={() => void loadStats()}
        onToast={toast}
        onOpenSheet={setSheet}
        onAskKey={askKey}
      />

      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        commands={paletteCommands}
        onSearchGroup={(q) => {
          setGlobalQuery(q);
          selectView('groups');
        }}
      />

      <SheetModal config={sheet} onClose={() => setSheet(null)} />
      <Toaster items={toasts} />
    </div>
  );
}
