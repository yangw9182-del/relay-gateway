import { useCallback, useEffect, useMemo, useState } from 'react';
import { LayoutGrid, RotateCcw } from 'lucide-react';
import 'react-grid-layout/css/styles.css';
import 'react-resizable/css/styles.css';
import { ResponsiveGridLayout, useContainerWidth, type Layout } from 'react-grid-layout';
import { api, isTauri, switchConfigFile } from '../lib/api';
import {
  BREAKPOINTS,
  COLS,
  GRID_MARGIN,
  MODULES,
  PRESETS,
  ROW_HEIGHT,
  applyPreset,
  loadDashboard,
  resetDashboard,
  saveDashboard,
  type DashboardState,
  type Layouts,
  type ModuleId,
  type PresetId,
} from '../lib/dashboard';
import { resetViewModes } from '../lib/view-mode';
import type { CheckinStatusResponse, GroupRow, SeriesBucket, StatsResponse, ViewKey } from '../types';
import { HeroModule } from '../components/overview/HeroModule';
import { KpiModule } from '../components/overview/KpiModule';
import { TrafficModule, TiersModule } from '../components/overview/TrafficModule';
import { HealthModule } from '../components/overview/HealthModule';
import { HotModule } from '../components/overview/HotModule';
import { CallsModule } from '../components/overview/CallsModule';
import { ConnectModule } from '../components/overview/ConnectModule';
import { OpsModule } from '../components/overview/OpsModule';
import {
  CheckinCalModule,
  CostModule,
  FailRankModule,
  FreeQuotaModule,
  ModelRankModule,
} from '../components/overview/ExtraModules';
import type { ActionKind, OverviewCtx, SeriesWin } from '../components/overview/shared';

/** 注入 RGL 自身样式已在模块顶层 import；这里只补几个本项目需要的微调 */
function useGridStyles() {
  useEffect(() => {
    const id = 'rg-grid-tweaks';
    if (document.getElementById(id)) return;
    const style = document.createElement('style');
    style.id = id;
    style.textContent = `
.react-grid-item.react-grid-placeholder {
  background: rgb(var(--c-accent) / 0.16);
  border: 1px dashed rgb(var(--c-accent) / 0.5);
  border-radius: 14px;
  opacity: 1;
}
/* RGL 默认 handle 是 20x20 透明块，只在 hover 时露出右下角小三角。
   四边四角都能缩放后，光靠三角看不见，这里补成"边缘一条细亮线 + 四角小三角"。 */
.rg-dash .react-grid-item > .react-resizable-handle {
  position: absolute;
  width: 22px;
  height: 22px;
  opacity: 0;
  transition: opacity 140ms ease;
  z-index: 5;
}
.rg-dash .react-grid-item:hover > .react-resizable-handle,
.rg-dash .react-grid-item.react-resizable-resizing > .react-resizable-handle {
  opacity: 1;
}
.rg-dash .react-grid-item > .react-resizable-handle::after {
  border-right-color: rgb(var(--c-muted) / 0.55);
  border-bottom-color: rgb(var(--c-muted) / 0.55);
}
/* 四边中点的 handle 改成短亮条，避免四个角全是三角 */
.rg-dash .react-grid-item > .react-resizable-handle-n,
.rg-dash .react-grid-item > .react-resizable-handle-s,
.rg-dash .react-grid-item > .react-resizable-handle-e,
.rg-dash .react-grid-item > .react-resizable-handle-w {
  background-image: none;
}
.rg-dash .react-grid-item > .react-resizable-handle-n::after,
.rg-dash .react-grid-item > .react-resizable-handle-s::after,
.rg-dash .react-grid-item > .react-resizable-handle-e::after,
.rg-dash .react-grid-item > .react-resizable-handle-w::after {
  content: '';
  position: absolute;
  border: 0;
  border-radius: 999px;
  background: rgb(var(--c-accent) / 0.75);
}
.rg-dash .react-grid-item > .react-resizable-handle-n::after,
.rg-dash .react-grid-item > .react-resizable-handle-s::after {
  left: 50%;
  width: 26px;
  height: 3px;
  margin-left: -13px;
}
.rg-dash .react-grid-item > .react-resizable-handle-n::after { top: 3px; }
.rg-dash .react-grid-item > .react-resizable-handle-s::after { bottom: 3px; }
.rg-dash .react-grid-item > .react-resizable-handle-e::after,
.rg-dash .react-grid-item > .react-resizable-handle-w::after {
  top: 50%;
  width: 3px;
  height: 26px;
  margin-top: -13px;
}
.rg-dash .react-grid-item > .react-resizable-handle-e::after { right: 3px; }
.rg-dash .react-grid-item > .react-resizable-handle-w::after { left: 3px; }
/* 拖动/缩放时给出"窗口正在被操作"的强反馈 */
.rg-dash .react-grid-item.react-draggable-dragging,
.rg-dash .react-grid-item.react-resizable-resizing {
  z-index: 30;
  box-shadow: 0 12px 32px rgb(0 0 0 / 0.18);
  outline: 1px solid rgb(var(--c-accent) / 0.4);
  outline-offset: -1px;
}
.rg-dash .react-grid-item.react-draggable-dragging { z-index: 31; }
.rg-dash .react-grid-item { transition: none; }
`;
    document.head.appendChild(style);
  }, []);
}

export function OverviewPage({
  stats,
  ready,
  listen,
  series,
  seriesWin,
  onChangeSeriesWin,
  onNavigate,
  onInspect,
  onAction,
  onToast,
}: {
  stats: StatsResponse | null;
  ready: boolean;
  listen: string;
  series: SeriesBucket[];
  seriesWin: SeriesWin;
  onChangeSeriesWin: (w: SeriesWin) => void;
  onNavigate: (v: ViewKey) => void;
  onInspect: (gid: string) => void;
  onAction: (act: ActionKind) => void;
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
}) {
  useGridStyles();

  const { width, mounted, containerRef } = useContainerWidth({ measureBeforeMount: false });

  const [groups, setGroups] = useState<GroupRow[]>([]);
  const [ckExtra, setCkExtra] = useState<CheckinStatusResponse | null>(null);
  const [onlyFail, setOnlyFail] = useState(false);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [dash, setDash] = useState<DashboardState>(() => loadDashboard());
  const [manageOpen, setManageOpen] = useState(false);

  /** 站点 / 签到明细：与 /api/stats 的 5s 轮询解耦，30s 一次足够 */
  useEffect(() => {
    if (!ready) return;
    const pull = () => {
      void api<{ data: GroupRow[] }>('/api/groups?limit=300')
        .then((d) => setGroups(d.data || []))
        .catch(() => {});
      void api<CheckinStatusResponse>('/api/checkin/status')
        .then((d) => setCkExtra(d))
        .catch(() => {});
    };
    pull();
    const id = setInterval(() => {
      if (document.hidden) return;
      pull();
    }, 30_000);
    return () => clearInterval(id);
  }, [ready]);

  const copyItem = useCallback(
    (id: string, text: string, label: string) => {
      void navigator.clipboard.writeText(text).then(
        () => {
          setCopiedKey(id);
          onToast(`${label}已复制`);
          setTimeout(() => setCopiedKey(null), 1600);
        },
        () => onToast('复制失败', 'bad')
      );
    },
    [onToast]
  );

  const onHide = useCallback((id: string) => {
    setDash((prev) => {
      const next: DashboardState = {
        ...prev,
        visible: prev.visible.filter((x) => x !== id),
        hidden: Array.from(new Set([...prev.hidden, id as ModuleId])),
      };
      saveDashboard(next);
      return next;
    });
  }, []);

  const onShow = useCallback((id: ModuleId) => {
    setDash((prev) => {
      const next: DashboardState = {
        ...prev,
        visible: prev.visible.includes(id) ? prev.visible : [...prev.visible, id],
        hidden: prev.hidden.filter((x) => x !== id),
      };
      saveDashboard(next);
      return next;
    });
  }, []);

  const onLayoutChange = useCallback(
    (_layout: unknown, layouts: Partial<Record<string, Layout>>) => {
      setDash((prev) => {
        const next = { ...prev, layouts: layouts as unknown as Layouts };
        saveDashboard(next);
        return next;
      });
    },
    []
  );

  const usePreset = useCallback((p: PresetId) => {
    setDash(applyPreset(p));
    setManageOpen(false);
  }, []);

  const doReset = useCallback(() => {
    setDash(resetDashboard());
    resetViewModes();
    setManageOpen(false);
  }, []);

  const ctx: OverviewCtx = useMemo(
    () => ({
      stats,
      ready,
      listen,
      series,
      seriesWin,
      onChangeSeriesWin,
      onNavigate,
      onInspect,
      onAction,
      onToast,
      groups,
      ckExtra,
      copiedKey,
      copyItem,
      onHide,
    }),
    [
      stats,
      ready,
      listen,
      series,
      seriesWin,
      onChangeSeriesWin,
      onNavigate,
      onInspect,
      onAction,
      onToast,
      groups,
      ckExtra,
      copiedKey,
      copyItem,
      onHide,
    ]
  );

  const renderModule = (id: ModuleId) => {
    switch (id) {
      case 'hero':
        return <HeroModule ctx={ctx} />;
      case 'kpi':
        return <KpiModule ctx={ctx} />;
      case 'traffic':
        return <TrafficModule ctx={ctx} />;
      case 'tiers':
        return <TiersModule ctx={ctx} />;
      case 'health':
        return <HealthModule ctx={ctx} />;
      case 'hot':
        return <HotModule ctx={ctx} />;
      case 'calls':
        return <CallsModule ctx={ctx} onlyFail={onlyFail} onToggleOnlyFail={setOnlyFail} />;
      case 'connect':
        return <ConnectModule ctx={ctx} />;
      case 'ops':
        return <OpsModule ctx={ctx} />;
      case 'modelRank':
        return <ModelRankModule ctx={ctx} />;
      case 'failRank':
        return <FailRankModule ctx={ctx} />;
      case 'checkinCal':
        return <CheckinCalModule ctx={ctx} />;
      case 'freeQuota':
        return <FreeQuotaModule ctx={ctx} />;
      case 'cost':
        return <CostModule ctx={ctx} />;
      default:
        return null;
    }
  };

  const visibleModules = MODULES.filter((m) => dash.visible.includes(m.id));
  const hiddenModules = MODULES.filter((m) => !dash.visible.includes(m.id));
  const layouts = useMemo(() => {
    const base: Layouts = {};
    for (const [bp, list] of Object.entries(dash.layouts)) {
      // 只保留当前可见模块，防止隐藏后布局里留下空位
      base[bp] = list.filter((it) => dash.visible.includes(it.i as ModuleId));
    }
    if (!base.lg || !base.lg.length) {
      base.lg = MODULES.filter((m) => dash.visible.includes(m.id)).map((m) => ({
        i: m.id,
        x: m.lg.x,
        y: m.lg.y,
        w: m.lg.w,
        h: m.lg.h,
        minW: m.minW,
        minH: m.minH,
      }));
    }
    return base;
  }, [dash.layouts, dash.visible]);

  return (
    <div className="space-y-3">
      {/* 首次启动引导：没有任何分组时给出下一步，而不是让用户面对一屏 0 */}
      {(stats?.totals?.groups || 0) === 0 && (
        <div className="apple-card space-y-2 border-amber-400/40 bg-amber-500/5 p-3.5">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="text-[13.5px] font-semibold text-ink">还没有接入任何站点</h3>
            <span className="text-[11.5px] text-muted">当前是一份全新的空配置，只在本机运行，不含任何密钥</span>
          </div>
          <div className="flex flex-wrap gap-2">
            {isTauri() && (
              <button
                type="button"
                className="btn-apple-secondary"
                onClick={() => {
                  void (async () => {
                    try {
                      const ok = await switchConfigFile();
                      if (ok) onToast('正在切换到所选配置，应用即将重启…');
                    } catch (e: any) {
                      onToast(e?.message || String(e), 'bad');
                    }
                  })();
                }}
              >
                导入现有配置
              </button>
            )}
            <button
              type="button"
              className="btn-apple-secondary"
              onClick={() => onNavigate('groups')}
            >
              手动添加站点
            </button>
            <button
              type="button"
              className="btn-apple-secondary"
              onClick={() => onNavigate('subscriptions')}
            >
              用登录态反代接入
            </button>
          </div>
          <p className="text-[11.5px] leading-relaxed text-muted">
            已有旧配置（gateway_config.json）时点「导入现有配置」，选择后应用自动重启并沿用那份数据，
            不会复制、不会覆盖你原来的文件。
          </p>
        </div>
      )}

      {/* 模块管理工具条 */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setManageOpen((v) => !v)}
            className={`inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[12px] font-medium transition ${
              manageOpen
                ? 'border-sky-400/60 bg-sky-500/10 text-sky-600 dark:text-sky-400'
                : 'border-hairline/70 bg-elevated/70 text-muted hover:text-ink'
            }`}
          >
            <LayoutGrid size={13} />
            模块管理
            {hiddenModules.length > 0 && (
              <span className="rounded-full bg-amber-500/20 px-1.5 text-[10px] font-semibold text-amber-600 dark:text-amber-400">
                {hiddenModules.length} 隐藏
              </span>
            )}
          </button>
          <span className="text-[11px] text-muted">拖拽标题栏可重排 · 四边与四角均可缩放</span>
        </div>
        <div className="flex items-center gap-1.5">
          {PRESETS.map((p) => (
            <button
              key={p.id}
              type="button"
              onClick={() => usePreset(p.id)}
              title={p.desc}
              className="rounded-lg border border-hairline/70 bg-elevated/70 px-2 py-1 text-[11.5px] font-medium text-muted transition hover:border-sky-400/50 hover:text-ink"
            >
              {p.name}
            </button>
          ))}
          <button
            type="button"
            onClick={doReset}
            title="恢复默认布局"
            className="grid h-[26px] w-[26px] place-items-center rounded-lg border border-hairline/70 bg-elevated/70 text-muted transition hover:text-ink"
          >
            <RotateCcw size={12.5} />
          </button>
        </div>
      </div>

      {manageOpen && (
        <div className="apple-card space-y-2.5 p-3.5">
          <div className="flex items-center justify-between">
            <h3 className="text-[13px] font-semibold text-ink">模块管理</h3>
            <span className="text-[11px] text-muted">
              共 {MODULES.length} 个模块 · 已显示 {visibleModules.length} 个
            </span>
          </div>
          <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-3 lg:grid-cols-4">
            {MODULES.map((m) => {
              const on = dash.visible.includes(m.id);
              return (
                <button
                  key={m.id}
                  type="button"
                  onClick={() => (on ? onHide(m.id) : onShow(m.id))}
                  className={`flex items-start gap-2 rounded-xl border px-2.5 py-1.5 text-left transition ${
                    on
                      ? 'border-sky-400/50 bg-sky-500/8'
                      : 'border-hairline/60 bg-elevated/50 opacity-60 hover:opacity-100'
                  }`}
                >
                  <span
                    className={`mt-1 h-2 w-2 shrink-0 rounded-full ${
                      on ? 'bg-emerald-500' : 'bg-muted/40'
                    }`}
                  />
                  <span className="min-w-0">
                    <span className="block truncate text-[12px] font-semibold text-ink">{m.title}</span>
                    <span className="block truncate text-[10.5px] text-muted">{m.desc}</span>
                  </span>
                </button>
              );
            })}
          </div>
        </div>
      )}

      {/* 栅格布局 */}
      <div ref={containerRef as React.Ref<HTMLDivElement>} className="rg-dash w-full">
        {mounted && width > 0 ? (
          <ResponsiveGridLayout
            width={width}
            layouts={layouts}
            breakpoints={BREAKPOINTS}
            cols={COLS}
            rowHeight={ROW_HEIGHT}
            margin={GRID_MARGIN}
            containerPadding={[0, 0]}
            dragConfig={{ handle: '.drag-handle', cancel: '.no-drag' }}
            resizeConfig={{ handles: ['n', 's', 'e', 'w', 'ne', 'nw', 'se', 'sw'] }}
            onLayoutChange={onLayoutChange}
          >
            {visibleModules.map((m) => (
              <div key={m.id} className="overflow-hidden">
                {renderModule(m.id)}
              </div>
            ))}
          </ResponsiveGridLayout>
        ) : (
          <div className="grid place-items-center py-16 text-[12px] text-muted">正在测量布局…</div>
        )}
      </div>
    </div>
  );
}
