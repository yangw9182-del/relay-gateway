import { useEffect, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  Activity,
  Command,
  Copy,
  KeyRound,
  Minus,
  Moon,
  RefreshCw,
  Search,
  Square,
  Sun,
  X,
} from 'lucide-react';
import { isTauri, minimizeToTray, quitApp } from '../lib/api';

interface TitleBarProps {
  listen: string;
  dark: boolean;
  reloading: boolean;
  globalQuery: string;
  onGlobalQuery: (q: string) => void;
  onOpenPalette: () => void;
  onReload: () => void;
  onToggleTheme: () => void;
  onAskKey: () => void;
}

export function TitleBar({
  listen,
  dark,
  reloading,
  globalQuery,
  onGlobalQuery,
  onOpenPalette,
  onReload,
  onToggleTheme,
  onAskKey,
}: TitleBarProps) {
  const [maximized, setMaximized] = useState(false);
  const [showClose, setShowClose] = useState(false);

  useEffect(() => {
    if (!isTauri()) return;
    const win = getCurrentWindow();
    let unlisten: (() => void) | undefined;
    void (async () => {
      setMaximized(await win.isMaximized());
      unlisten = await win.onResized(async () => {
        setMaximized(await win.isMaximized());
      });
    })();
    return () => unlisten?.();
  }, []);

  const handleToggleMax = async () => {
    if (!isTauri()) return;
    const win = getCurrentWindow();
    if (await win.isMaximized()) await win.unmaximize();
    else await win.maximize();
  };

  return (
    <>
      <header className="flex h-11 shrink-0 items-center justify-between border-b border-black/[0.08] bg-[#F2F2F7]/85 pl-3.5 pr-1.5 backdrop-blur-xl dark:border-white/[0.08] dark:bg-[#1C1C1E]/90">
        {/* Draggable Brand + Status Pill */}
        <div data-tauri-drag-region className="flex min-w-0 flex-1 items-center gap-2.5">
          <span className="pointer-events-none grid h-6 w-6 shrink-0 place-items-center rounded-[7px] bg-gradient-to-br from-[#0A84FF] to-[#0051D5] text-white shadow-[0_2px_6px_rgba(0,122,255,0.3)]">
            <Activity size={13.5} strokeWidth={2.3} />
          </span>
          <span className="pointer-events-none text-[13px] font-semibold tracking-tight text-[#1D1D1F] dark:text-[#F5F5F7]">
            Relay Gateway
          </span>
          <span className="pointer-events-none hidden items-center gap-1.5 rounded-full border border-black/[0.06] bg-white/70 px-2.5 py-0.5 text-[11px] font-medium text-[#515154] sm:inline-flex dark:border-white/[0.08] dark:bg-white/[0.06] dark:text-[#AEAEB2]">
            <span className="h-1.5 w-1.5 rounded-full bg-[#34C759] shadow-[0_0_0_2.5px_rgba(52,199,89,0.22)]" />
            <span className="font-mono tabular-nums">{listen || '127.0.0.1:8788'}</span>
          </span>
        </div>

        {/* Center/Right Spotlight Search + Quick Toolbar */}
        <div
          onMouseDown={(e) => e.stopPropagation()}
          className="flex items-center gap-1.5 pr-1"
        >
          <label className="flex h-[29px] w-52 items-center gap-1.5 rounded-[8px] border border-black/[0.07] bg-black/[0.045] px-2.5 text-[#86868B] transition-all focus-within:w-64 focus-within:border-[#007AFF] focus-within:bg-white focus-within:ring-2 focus-within:ring-[#007AFF]/20 dark:border-white/[0.08] dark:bg-white/[0.07] dark:focus-within:border-[#0A84FF] dark:focus-within:bg-[#2C2C2E] dark:focus-within:ring-[#0A84FF]/25">
            <Search size={13} />
            <input
              type="search"
              value={globalQuery}
              onChange={(e) => onGlobalQuery(e.target.value)}
              placeholder="搜索站点或模型"
              className="min-w-0 flex-1 bg-transparent text-[12px] text-[#1D1D1F] outline-none placeholder:text-[#86868B] dark:text-[#F5F5F7]"
            />
            <kbd className="rounded bg-white/80 px-1.5 py-0.5 font-mono text-[10px] text-[#86868B] shadow-sm dark:bg-black/30">
              ⌘K
            </kbd>
          </label>

          <button
            type="button"
            onClick={onOpenPalette}
            title="命令面板 (⌘K)"
            className="grid h-[29px] w-[29px] place-items-center rounded-[8px] text-[#515154] transition hover:bg-black/[0.06] hover:text-[#1D1D1F] active:scale-95 dark:text-[#AEAEB2] dark:hover:bg-white/[0.09] dark:hover:text-white"
          >
            <Command size={14} />
          </button>
          <button
            type="button"
            onClick={onReload}
            title="重新加载配置 (⇧⌘R)"
            className="grid h-[29px] w-[29px] place-items-center rounded-[8px] text-[#515154] transition hover:bg-black/[0.06] hover:text-[#1D1D1F] active:scale-95 dark:text-[#AEAEB2] dark:hover:bg-white/[0.09] dark:hover:text-white"
          >
            <RefreshCw size={14} className={reloading ? 'animate-spin text-[#007AFF]' : ''} />
          </button>
          <button
            type="button"
            onClick={onToggleTheme}
            title="切换明暗外观 (⌥T)"
            className="grid h-[29px] w-[29px] place-items-center rounded-[8px] text-[#515154] transition hover:bg-black/[0.06] hover:text-[#1D1D1F] active:scale-95 dark:text-[#AEAEB2] dark:hover:bg-white/[0.09] dark:hover:text-white"
          >
            {dark ? <Sun size={14} /> : <Moon size={14} />}
          </button>
          <button
            type="button"
            onClick={onAskKey}
            title="设置入口密钥"
            className="grid h-[29px] w-[29px] place-items-center rounded-[8px] text-[#515154] transition hover:bg-black/[0.06] hover:text-[#1D1D1F] active:scale-95 dark:text-[#AEAEB2] dark:hover:bg-white/[0.09] dark:hover:text-white"
          >
            <KeyRound size={14} />
          </button>
        </div>

        {/* Native Frameless Window Controls */}
        <div
          onMouseDown={(e) => e.stopPropagation()}
          className="ml-1 flex items-center border-l border-black/[0.07] pl-1 dark:border-white/[0.08]"
        >
          <button
            type="button"
            onClick={() => void minimizeToTray()}
            title="最小化到托盘"
            aria-label="最小化到托盘"
            className="grid h-8 w-9 place-items-center rounded-[7px] text-[#515154] transition hover:bg-black/[0.07] active:scale-90 dark:text-[#AEAEB2] dark:hover:bg-white/[0.09]"
          >
            <Minus size={14} />
          </button>
          <button
            type="button"
            onClick={() => void handleToggleMax()}
            title={maximized ? '向下还原' : '最大化'}
            aria-label={maximized ? '向下还原' : '最大化'}
            className="grid h-8 w-9 place-items-center rounded-[7px] text-[#515154] transition hover:bg-black/[0.07] active:scale-90 dark:text-[#AEAEB2] dark:hover:bg-white/[0.09]"
          >
            {maximized ? <Copy size={12} /> : <Square size={12} />}
          </button>
          <button
            type="button"
            onClick={() => setShowClose(true)}
            title="关闭窗口"
            aria-label="关闭窗口"
            className="grid h-8 w-9 place-items-center rounded-[7px] text-[#515154] transition hover:bg-[#FF3B30] hover:text-white active:scale-90 dark:text-[#AEAEB2]"
          >
            <X size={14} />
          </button>
        </div>
      </header>

      {/* Close Confirmation Sheet */}
      {showClose && (
        <div
          className="fixed inset-0 z-[80] grid place-items-center bg-black/35 p-4 backdrop-blur-sm"
          onClick={() => setShowClose(false)}
        >
          <div
            className="apple-glass w-full max-w-[380px] rounded-2xl p-5"
            onClick={(e) => e.stopPropagation()}
          >
            <h3 className="text-[15.5px] font-semibold text-[#1D1D1F] dark:text-[#F5F5F7]">
              关闭 Relay Gateway
            </h3>
            <p className="mt-1.5 text-[12.5px] leading-relaxed text-[#515154] dark:text-[#AEAEB2]">
              最小化到系统托盘后，本地网关代理与自动签到仍会在后台继续运行。
            </p>
            <div className="mt-4 flex items-center justify-end gap-2">
              <button
                type="button"
                className="btn-apple-ghost"
                onClick={() => setShowClose(false)}
              >
                取消
              </button>
              <button
                type="button"
                className="btn-apple-secondary"
                onClick={() => {
                  setShowClose(false);
                  void minimizeToTray();
                }}
              >
                最小化到托盘
              </button>
              <button
                type="button"
                className="btn-apple-danger"
                onClick={() => void quitApp()}
              >
                退出程序
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
