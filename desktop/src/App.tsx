import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import {
  api,
  getEntryKey,
  initGatewayBridge,
  isTauri,
  post,
  setEntryKey,
  setMiniMode as setNativeMiniMode,
  syncTrayTooltip,
} from './lib/api';
import { fmtClock, fmtCompact } from './lib/format';
import { applyThemeAnimated, cycleNextTheme, initAppearance, type ThemeId } from './lib/themes';
import { focusTopModal, hasOpenModal } from './lib/modal-focus';
import { applyMotionAttrs, getMotion, watchPageVisibility } from './lib/motion';
import { installAutoTitle } from './lib/auto-title';
import { documentTitleFor } from './lib/views';
import { installFxIdle } from './lib/fx-idle';
import { startPolling } from './lib/power';
import type { SeriesBucket, StatsResponse, ViewKey } from './types';
import { TitleBar } from './components/TitleBar';
import { Sidebar } from './components/Sidebar';
import { MiniHud } from './components/MiniHud';
import { SheetModal, type SheetConfig } from './components/SheetModal';
import { CommandPalette, type PaletteCommand } from './components/CommandPalette';
import { InspectorDrawer } from './components/InspectorDrawer';
import { Toaster, type ToastItem } from './components/Toaster';
import { OverviewPage } from './pages/Overview';
import { GroupsPage } from './pages/Groups';
import { AccountsPage } from './pages/Accounts';
import { SubscriptionsPage } from './pages/Subscriptions';
import { ClientsPage } from './pages/Clients';
import { ModelsPage } from './pages/Models';
import { LogsPage } from './pages/Logs';
import { CallHistoryPage } from './pages/CallHistory';
import { PoolPage } from './pages/Pool';
import { CheckinPage } from './pages/Checkin';
import { EcosystemPage } from './pages/Ecosystem';
import { PluginsPage } from './pages/Plugins';
import { SettingsPage } from './pages/Settings';

export default function App() {
  const [view, setView] = useState<ViewKey>(() => {
    const saved = localStorage.getItem('rg.view') as ViewKey | null;
    return saved || 'overview';
  });
  const [themeId, setThemeId] = useState<ThemeId>(() => {
    // initAppearance = 主题 + 色盲友好 + 减少动效 三件套一起初始化；
    // 后两项原先漏了，导致 html[data-reduce-motion] 一直是 null，CSS 里那套降级规则形同虚设。
    const initial = initAppearance();
    // 动效属性必须在这里写一次：saveMotion 里只覆盖「用户改配置」的路径，
    // 首次进入应用时没人调它，CSS 的 data-fx/data-power-save 会全是 null。
    applyMotionAttrs(getMotion());
    return initial;
  });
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
  const [miniMode, setMiniMode] = useState(false);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [ready, setReady] = useState(false);
  /** 轮询间隔（毫秒），可配 3/5/10/30s；localStorage 持久化。
   *  默认 10s：空载面板看数字并不需要 5s 一跳，降频能直接省掉一半唤醒与渲染。 */
  const [pollMs, setPollMs] = useState<number>(() => {
    const n = Number(localStorage.getItem('rg.poll') || 0);
    return [3000, 5000, 10000, 30000].includes(n) ? n : 10000;
  });
  const changePoll = useCallback((ms: number) => {
    setPollMs(ms);
    localStorage.setItem('rg.poll', String(ms));
  }, []);

  const toastSeq = useRef(1);
  /** 「重载中」转圈的最短显示时长定时器，同样需要卸载时清掉。 */
  const reloadTimer = useRef<number | null>(null);
  /* 每条 toast 的自动消失定时器。拿 ref 存一组，卸载时统一清掉：
     频繁点同一个按钮会在 2.5~4.2 秒内累积多个待触发回调，切到别的页面后
     它们仍会逐个唤醒并把 setToasts 打到已卸载的组件上。 */
  const toastTimers = useRef<number[]>([]);
  const toast = useCallback((msg: string, kind: 'ok' | 'warn' | 'bad' = 'ok') => {
    const id = toastSeq.current++;
    /* §4.166 堆叠上限 3 条。
       原来这里是 `[...prev, item]` 纯粹追加，只有各自的定时器会移除条目 ——
       连点同一个按钮 7 次，屏幕上就真的并排堆 7 条一模一样的提示，从右下角
       一路长到屏幕中间（实测 1340×860 下容器高 330px）。这些提示互不隶属，
       用户只需要知道「最近发生了什么」，旧的不必留着。
       用 slice(-3) 而不是 shift() 循环：超出时丢掉最旧的一条，新的一条永远
       在最下方（容器是 flex-col 且 items-end，视觉上贴着右下角），符合
       「最新消息离鼠标最近」的直觉。
       被丢弃的旧条目它的定时器仍会在 2.5/4.2 秒后触发，但那时 filter 已经
       找不到这个 id —— 空操作，不需要额外清理。 */
    setToasts((prev) => [...prev, { id, msg, kind }].slice(-3));
    const t = window.setTimeout(
      () => {
        toastTimers.current = toastTimers.current.filter((x) => x !== t);
        setToasts((prev) => prev.filter((x) => x.id !== id));
      },
      kind === 'bad' ? 4200 : 2500
    );
    toastTimers.current.push(t);
  }, []);
  useEffect(
    () => () => {
      for (const t of toastTimers.current) window.clearTimeout(t);
      toastTimers.current = [];
      if (reloadTimer.current !== null) window.clearTimeout(reloadTimer.current);
      reloadTimer.current = null;
    },
    []
  );

  const selectTheme = useCallback(
    (id: ThemeId) => {
      // §4.124：走 View Transition 交叉淡入（不支持 / 减少动效 / 省电时自动硬切）
      const def = applyThemeAnimated(id);
      setThemeId(def.id);
      toast(`外观已切换为「${def.name}」`);
    },
    [toast]
  );

  const cycleTheme = useCallback(() => {
    setThemeId((prev) => {
      const def = cycleNextTheme(prev);
      toast(`外观已切换为「${def.name}」`);
      return def.id;
    });
  }, [toast]);

  /**
   * 页面滚动容器。切换页面时要把 scrollTop 归零。
   *
   * §4.89：容器 `<div className="flex-1 overflow-y-auto ...">` 挂在 App 上，
   * 页面内容只是它的子节点，换页时 React 只换子节点、容器本身复用它自己的
   * scrollTop。以前在「运行概览」滚到 1200px 再点「账号运维」，新页面一进来
   * 就直接停在 297px（新页面总高只有 376），顶部标题和四张指标卡全在视口外，
   * 看起来像「点了没反应 / 页面是空的」。侧栏 12 个入口各个都要手滑回顶部。
   */
  const pageScrollRef = useRef<HTMLDivElement | null>(null);

  const selectView = useCallback((v: ViewKey) => {
    setView(v);
    localStorage.setItem('rg.view', v);
    // 归零放在这里而不是 useEffect：命令面板 / 全局搜索 / 事件订阅都走这个入口，
    // 一处覆盖全部换页路径；同一页面重复点击也不会产生副作用。
    if (pageScrollRef.current) pageScrollRef.current.scrollTop = 0;
  }, []);

  /**
   * 轮询去重。
   * /api/stats 的响应里有两个字段每次必变：顶层 `ts`（采样时刻）与 `uptime_ms`（运行时长）。
   * 其余业务数字在空载时是恒定的。以前每 10s 无条件 setStats，等于每 10s 用「只差时间戳」
   * 的新对象替换旧对象，整页下游的所有 useMemo / 图表都会白重算一遍。
   * 这里把这两个易变字段剔掉再做指纹，指纹没变就不 setState。
   * 只剔这两个是有依据的：实测两次响应的差异仅此二处（长度恒 1196 字节）。
   */
  const statsSig = useRef('');

  const loadStats = useCallback(async () => {
    try {
      const s = await api<StatsResponse>('/api/stats?lite=1');
      const { ts: _ts, uptime_ms: _up, ...stable } = s as StatsResponse & {
        ts?: number;
        uptime_ms?: number;
      };
      const sig = JSON.stringify(stable);
      if (sig !== statsSig.current) {
        statsSig.current = sig;
        setStats(s);
      }
      // 同步时间戳与托盘提示是「心跳」性质，即使数据没变也要刷新
      setSyncTs(Date.now());
      void syncTrayTooltip(
        `Relay Gateway · 活站 ${fmtCompact(s.totals?.groups_alive)} · 出口 ${fmtCompact(s.pool?.alive)} · 今日签到 ${fmtCompact(s.checkin?.ok_today)}`
      );
    } catch {
      /* 短暂抖动保留上一次数据，不闪空 */
    }
  }, []);

  const seriesSig = useRef('');
  const loadSeries = useCallback(async (win: string) => {
    try {
      const d = await api<{ series: SeriesBucket[] }>('/api/series?minutes=' + win);
      const next = d?.series || [];
      // 空载时这个接口恒返回 []；每次 setSeries([]) 都是新引用，会把下游
      // useMemo（趋势卡片、迷你图）全部打成失效。序列化比对后相同就不写。
      const sig = win + '|' + JSON.stringify(next);
      if (sig !== seriesSig.current) {
        seriesSig.current = sig;
        setSeries(next);
      }
    } catch {
      /* 保留上一次曲线 */
    }
  }, []);

  useEffect(() => {
    return watchPageVisibility();
  }, []);

  // 悬浮才生成 title：全站被 truncate 吞掉的文本兜底可读（见 lib/auto-title.ts）
  useEffect(() => installAutoTitle(), []);

  /* §4.200：窗口标题跟着视图走。
     之前十二页标题全是 index.html 里静态那一句「Relay Gateway」——读屏器按
     Insert+T、任务栏、窗口列表拿到的都是同一个字符串，切页之后没有任何办法
     从标题判断自己在哪一页（WCAG 2.4.2 Page Titled）。名字表放在 lib/views.ts，
     侧栏导航也用它，两处共用一份，以后加视图不会再出现 §4.197 那种漏配。 */
  useEffect(() => {
    document.title = documentTitleFor(view);
  }, [view]);

  /* §4.153 视口外的卡停止呼吸（省合成层与每帧合成开销，见 lib/fx-idle.ts）。
     动效开关变化时要重装：关→开得重新挂观察者，开→关则要把已有的 idle 标记清掉。 */
  useEffect(() => {
    let off = installFxIdle(pageScrollRef.current);
    const re = () => {
      off();
      off = installFxIdle(pageScrollRef.current);
    };
    window.addEventListener('rg:motion', re);
    return () => {
      window.removeEventListener('rg:motion', re);
      off();
    };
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
    const tick = () => {
      // 隐藏期间调度器根本不回调，这里再做一次兜底判断，
      // 防止「隐藏的瞬间回调已经在队列里」这种情况。
      if (document.hidden || document.documentElement.dataset.hidden === '1') return;
      void loadStats();
      if (view === 'overview' && !miniMode) void loadSeries(seriesWin);
    };
    tick();
    /**
     * 用统一调度器替换裸 setInterval：失焦降频（×3、上限 30s）、
     * 最小化只保活（×6、至少 20s）、回前台立刻补一拍。
     * 详见 lib/power.ts 的表。
     */
    return startPolling(tick, pollMs);
  }, [ready, view, miniMode, seriesWin, pollMs, loadStats, loadSeries]);

  const askKey = useCallback(() => {
    setSheet({
      title: '设置网关入口密钥',
      desc: '写操作与受保护管理接口将携带此 Bearer Token；清空确认则清除本地保存的密钥。',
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
    async (act: 'reload' | 'fetch' | 'verify' | 'test' | 'rebind' | 'recheck' | 'checkin') => {
      if (act === 'test') {
        selectView('settings');
        return;
      }
      if (act === 'checkin') {
        selectView('checkin');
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
          /* 「重载中」的转圈至少显示 500ms，避免请求太快时闪一下。
             同样用 ref 持有以便卸载时清掉（否则在页面切换后仍会唤醒一次）。 */
          if (reloadTimer.current !== null) window.clearTimeout(reloadTimer.current);
          reloadTimer.current = window.setTimeout(() => {
            reloadTimer.current = null;
            setReloading(false);
          }, 500);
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

  // Global keyboard shortcuts (mod+K / Alt+T / mod+Shift+R / Esc)
  // §4.162：提示文案按平台显示（见 lib/platform.ts），判定仍是 meta || ctrl。
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      if (mod && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        /* §4.189：已有弹层（Cookie 导入 / OAuth / SheetModal / 抽屉 …）开着时，
           不要再叠一层命令面板 —— 实测两层都是 z-[75]，叠上去后一次 Esc 会把
           两层一起关掉，而且 Tab 陷阱互相打架。这里改为把焦点送回最上层。 */
        if (!paletteOpen && hasOpenModal()) {
          focusTopModal();
          return;
        }
        setPaletteOpen((p) => !p);
      } else if (mod && e.shiftKey && e.key.toLowerCase() === 'r') {
        e.preventDefault();
        void runAction('reload');
      } else if (e.altKey && e.key.toLowerCase() === 't') {
        e.preventDefault();
        cycleTheme();
      } else if (e.key === 'Escape') {
        if (sheet) setSheet(null);
        else if (paletteOpen) setPaletteOpen(false);
        else if (inspGid) setInspGid(null);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [cycleTheme, inspGid, paletteOpen, runAction, sheet]);

  const switchMiniMode = useCallback(
    async (mini: boolean) => {
      setMiniMode(mini);
      try {
        await setNativeMiniMode(mini);
      } catch {
        /* 浏览器预览模式保留内联微缩模拟 */
      }
      toast(mini ? '已切换到置顶悬浮窗模式' : '已还原为主界面');
    },
    [toast]
  );

  const paletteCommands: PaletteCommand[] = useMemo(
    () => [
      { title: '运行概览', tag: 'View', run: () => selectView('overview') },
      { title: '接入站点', tag: 'View', run: () => selectView('groups') },
      { title: '账号运维', tag: 'View', run: () => selectView('accounts') },
      { title: '登录反代（WorkBuddy / Trae / 鹊）', tag: 'View', run: () => selectView('subscriptions') },
      { title: '接入客户端', tag: 'View', run: () => selectView('clients') },
      { title: '可用模型', tag: 'View', run: () => selectView('models') },
      { title: '监控与流水', tag: 'View', run: () => selectView('logs') },
      { title: '签到中心', tag: 'View', run: () => selectView('checkin') },
      { title: '代理出口池', tag: 'View', run: () => selectView('pool') },
      /* §4.197：这两页原来只能在侧栏点到。
         实测：侧栏 GROUPS 是 12 项（overview / groups / accounts / subscriptions /
         clients / models / logs / callhistory / checkin / pool / ecosystem / settings），
         而这份命令表只有 10 项 —— 缺的正是「调用历史」与「生态与账本」。
         于是 Ctrl+K 里搜「调用历史」只剩一条「在接入站点中搜索「调用历史」」的兜底项，
         点下去只会跳到接入站点页并带个搜索词，根本到不了调用历史页；搜「生态」同理。
         对照：搜「签到」能同时命中「签到中心 View」与兜底项，说明匹配逻辑本身没问题，
         纯粹是表里少了两行。顺序跟侧栏保持一致（调用历史在签到中心前、生态与账本在
         代理出口池后），让「输关键词 → 看到的东西」和「看侧栏 → 看到的东西」同序。 */
      { title: '调用历史', tag: 'View', run: () => selectView('callhistory') },
      { title: '生态与账本', tag: 'View', run: () => selectView('ecosystem') },
      { title: '插件市场（喜鹊 magpie 插件）', tag: 'View', run: () => selectView('plugins') },
      { title: '设置与调试', tag: 'View', run: () => selectView('settings') },
      { title: miniMode ? '还原主界面窗口' : '进入置顶悬浮窗模式', tag: 'Window', run: () => void switchMiniMode(!miniMode) },
      { title: '重新加载配置', tag: 'Run', run: () => void runAction('reload') },
      { title: '拉取新出口 IP', tag: 'Run', run: () => void runAction('fetch') },
      { title: '测速 300 个出口', tag: 'Run', run: () => void runAction('verify') },
      { title: '全部换新出口', tag: 'Run', run: () => void runAction('rebind') },
      { title: '重置冷却与黑名单', tag: 'Run', run: () => void runAction('recheck') },
      { title: '轮换外观主题', tag: 'Theme', run: cycleTheme },
      { title: '设置入口密钥', tag: 'Auth', run: askKey },
    ],
    [askKey, cycleTheme, miniMode, runAction, selectView, switchMiniMode]
  );

  const reqOk = stats?.req?.ok || 0;
  const reqFail = stats?.req?.fail || 0;

  if (miniMode) {
    return (
      <>
        <MiniHud
          stats={stats}
          listen={stats?.settings?.listen || listenAddr}
          onRestore={() => void switchMiniMode(false)}
          onReloadStats={() => void loadStats()}
          onToast={toast}
          onAskKey={askKey}
          onOpenView={(v) => selectView(v)}
        />
        <SheetModal config={sheet} onClose={() => setSheet(null)} />
        <Toaster items={toasts} />
      </>
    );
  }

  /* 画布底色 + 环境光由 index.css 的 `#root` 统一提供（§4.74）：
     这里不能再写 `bg-canvas` —— 不透明的底色会把 #root 的两层径向光整块盖掉，
     背景又退回一张平铺的纸。 */
  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden text-ink">
      {/* §4.136 跳过导航链接：全站 141 个可 Tab 元素，排在前面的标题栏 5 个图标按钮
          加侧栏 12 个入口，纯键盘用户每换一页都要按 17 次 Tab 才够到内容。这条链接
          平时用 .rg-skip 移到视口外，Tab 到它时滑回左上角；激活时把焦点送到 <main>。 */}
      <a
        href="#rg-main"
        className="rg-skip"
        onClick={(e) => {
          e.preventDefault();
          const el = document.getElementById('rg-main');
          el?.focus();
          el?.scrollIntoView({ block: 'start' });
        }}
      >
        跳到主内容
      </a>
      <TitleBar
        listen={stats?.settings?.listen || listenAddr}
        themeId={themeId}
        reloading={reloading}
        globalQuery={globalQuery}
        onGlobalQuery={(q) => {
          setGlobalQuery(q);
          if (q.trim() && view !== 'groups') selectView('groups');
        }}
        onOpenPalette={() => setPaletteOpen(true)}
        onReload={() => void runAction('reload')}
        onCycleTheme={cycleTheme}
        onAskKey={askKey}
        onEnterMini={() => void switchMiniMode(true)}
        onToast={(m) => toast(m)}
      />

      <div className="flex min-h-0 flex-1 overflow-hidden">
        <Sidebar
          view={view}
          onSelect={selectView}
          stats={stats}
          listen={listenAddr}
          themeId={themeId}
          onCycleTheme={cycleTheme}
        />

        <main
          /* §4.136 `tabIndex={-1}` 让跳过链接能落焦（不放 tab 序列里），
             id 是 skip-link 的 href 目标。 */
          id="rg-main"
          tabIndex={-1}
          className="relative flex min-w-0 flex-1 flex-col overflow-hidden outline-none"
        >
          {/* §4.89：滚动容器挂 ref，换页时把 scrollTop 归零（见 selectView）。

              §4.111：`scrollbar-gutter: stable`。实测 1340×860 下这个容器的
              offsetWidth 恒定 1116，但 clientWidth 会在「有纵向滚动条的页」与
              「一屏装得下的页」之间跳：运行概览 / 登录反代 / 签到中心 / 代理出口池
              / 设置与调试 等长页是 1107（Windows 经典滚动条占 9px），接入站点 /
              账号运维 / 调用历史 等短页是 1116 —— 于是每次换页，整页所有卡片的
              宽度和右边界都横移 9px（同一张卡在运行概览 cardR=1307、在接入站点
              cardR=1316）。这就是「有些模块缩小放大，看着很别扭」在页面级的
              那一条。`stable` 让滚动条槽位常驻，宽度恒定，短页右侧只是多出一条
              与画布同色的 9px 空槽，肉眼不可见。 */}
          <div
            ref={pageScrollRef}
            className="flex-1 overflow-y-auto px-6 py-5 [scrollbar-gutter:stable]"
          >
            {/* §4.88：`flex h-full flex-col` 给页面根节点一个**确定的**容器高度，
                表格页的弹性表格卡才能靠 flex:1 吃掉剩余空间。内容本来就比一屏高
                的页面不受影响：它们根节点是普通块级元素，按内容高度走，溢出的部分
                仍然传给外层滚动容器。 */}
            <div key={view} className="animate-fade-in mx-auto flex h-full max-w-[1460px] flex-col">
              {view === 'overview' && (
                <OverviewPage
                  stats={stats}
                  ready={ready}
                  listen={stats?.settings?.listen || listenAddr}
                  series={series}
                  seriesWin={seriesWin}
                  onChangeSeriesWin={(w) => {
                    setSeriesWin(w);
                    void loadSeries(w);
                  }}
                  onNavigate={selectView}
                  onInspect={(gid) => setInspGid(gid)}
                  onAction={(a) => void runAction(a)}
                  onToast={toast}
                />
              )}
              {view === 'groups' && (
                <GroupsPage
                  query={globalQuery}
                  onInspect={(gid) => setInspGid(gid)}
                  onReloadStats={() => void loadStats()}
                  onToast={toast}
                  onAskKey={askKey}
                />
              )}
              {view === 'accounts' && (
                <AccountsPage
                  onInspect={(gid) => setInspGid(gid)}
                  onToast={toast}
                  onAskKey={askKey}
                  onOpenSheet={setSheet}
                  onAction={(a) => void runAction(a)}
                />
              )}
              {view === 'subscriptions' && <SubscriptionsPage onToast={toast} onAskKey={askKey} />}
              {view === 'clients' && <ClientsPage onToast={toast} onAskKey={askKey} />}
              {view === 'models' && <ModelsPage onToast={toast} onAskKey={askKey} />}
              {view === 'logs' && <LogsPage calls={stats?.calls || []} />}
              {view === 'callhistory' && <CallHistoryPage onToast={toast} />}
              {view === 'pool' && (
                <PoolPage
                  hmsIpMode={stats?.settings?.hms_ip_mode}
                  onReloadStats={() => void loadStats()}
                  onToast={toast}
                  onAskKey={askKey}
                />
              )}
              {view === 'checkin' && <CheckinPage onToast={toast} onAskKey={askKey} />}
              {view === 'ecosystem' && <EcosystemPage onToast={toast} onAskKey={askKey} />}
              {view === 'plugins' && <PluginsPage onToast={toast} onAskKey={askKey} />}
              {view === 'settings' && (
                <SettingsPage
                  stats={stats}
                  themeId={themeId}
                  onSelectTheme={selectTheme}
                  onReloadStats={() => void loadStats()}
                  onToast={toast}
                  onAskKey={askKey}
                  onAction={(a) => void runAction(a)}
                />
              )}
            </div>
          </div>

          <footer className="flex h-7 shrink-0 items-center gap-3 border-t border-hairline/75 bg-sidebar/90 px-5 text-[11px] text-muted">
            <span className="inline-flex items-center gap-1.5 font-medium text-ink">
              <span
                className={`h-1.5 w-1.5 rounded-full ${
                  stats ? 'bg-emerald-500' : 'bg-amber-500'
                }`}
              />
              {stats ? '本地转发内核已连接' : '连接内核中…'}
            </span>
            <span className="hidden font-mono sm:inline">
              {stats?.settings?.listen || listenAddr}
            </span>
            <span className="hidden md:inline">
              • 累计请求 {fmtCompact(reqOk + reqFail)}（成功 {fmtCompact(reqOk)}）
            </span>
            <div className="flex-1" />
            <span className="tabular-nums">
              {syncTs ? `同步于 ${fmtClock(syncTs)}` : '等待首帧'}
            </span>
            {/* §4.131：原来只有 title —— title 作无障碍名在各浏览器/读屏组合里
                支持不一致（有的只当 tooltip），表单控件要稳就得显式 aria-label。
                这个 select 出现在全部 12 个页面里，是覆盖率最高的一处。 */}
            <select
              value={pollMs}
              onChange={(e) => changePoll(Number(e.target.value))}
              title="刷新频率"
              aria-label="刷新频率"
              className="h-5 rounded border border-hairline/70 bg-transparent px-1 font-mono text-[10.5px] text-muted outline-none transition-colors duration-150 hover:text-ink"
            >
              <option value={3000}>3s</option>
              <option value={5000}>5s</option>
              <option value={10000}>10s</option>
              <option value={30000}>30s</option>
            </select>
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
