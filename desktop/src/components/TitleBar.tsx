import { useCallback, useEffect, useRef, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  Activity,
  Check,
  Command,
  Copy,
  KeyRound,
  Minus,
  Palette,
  PictureInPicture2,
  RefreshCw,
  Search,
  Square,
  X,
} from 'lucide-react';
import { isTauri, minimizeToTray, quitApp } from '../lib/api';
import { useModalFocus } from '../lib/modal-focus';
import { KBD_PALETTE, KBD_RELOAD, KBD_THEME } from '../lib/platform';
import { resolveTheme, type ThemeId } from '../lib/themes';

interface TitleBarProps {
  listen: string;
  themeId: ThemeId;
  reloading: boolean;
  globalQuery: string;
  onGlobalQuery: (q: string) => void;
  onOpenPalette: () => void;
  onReload: () => void;
  onCycleTheme: () => void;
  onAskKey: () => void;
  onEnterMini?: () => void;
  onToast: (msg: string) => void;
}

export function TitleBar({
  listen,
  themeId,
  reloading,
  globalQuery,
  onGlobalQuery,
  onOpenPalette,
  onReload,
  onCycleTheme,
  onAskKey,
  onEnterMini,
  onToast,
}: TitleBarProps) {
  const [maximized, setMaximized] = useState(false);
  const [showClose, setShowClose] = useState(false);
  const [copiedUrl, setCopiedUrl] = useState(false);
  const themeDef = resolveTheme(themeId);
  const endpoint = `http://${listen || '127.0.0.1:8788'}/v1`;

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

  /* 复制成功的「已复制」标记 1.6 秒后要复位。这个定时器同样必须可清：
     用户在提示还没消失时就用托盘/快捷键关了窗口，回调会落到已卸载的组件上。 */
  const copyTimer = useRef<number | null>(null);

  /* §4.164：关闭确认弹层的焦点管理（Esc / Tab 循环 / 归还焦点）。
     与 SheetModal / CommandPalette / 三个导入弹层用同一份 useModalFocus，
     不再让这唯一一个弹层掉队。 */
  const closePanelRef = useRef<HTMLDivElement | null>(null);
  useModalFocus(closePanelRef, () => setShowClose(false), showClose);
  const clearCopyTimer = useCallback(() => {
    if (copyTimer.current !== null) {
      window.clearTimeout(copyTimer.current);
      copyTimer.current = null;
    }
  }, []);
  useEffect(() => () => clearCopyTimer(), [clearCopyTimer]);

  const handleToggleMax = async () => {
    if (!isTauri()) return;
    const win = getCurrentWindow();
    if (await win.isMaximized()) await win.unmaximize();
    else await win.maximize();
  };

  const copyEndpoint = () => {
    void navigator.clipboard.writeText(endpoint).then(() => {
      setCopiedUrl(true);
      onToast(`已复制接口地址 ${endpoint}`);
      clearCopyTimer();
      copyTimer.current = window.setTimeout(() => setCopiedUrl(false), 1600);
    });
  };

  return (
    <>
      <header className="flex h-[44px] shrink-0 items-center justify-between border-b border-hairline/80 bg-sidebar/95 pl-3.5 pr-1.5 shadow-[0_1px_0_rgba(15,23,42,0.03),0_4px_14px_-8px_rgba(15,23,42,0.14)] backdrop-blur-xl">
        {/* Draggable Brand + Copyable Endpoint Pill */}
        <div data-tauri-drag-region className="flex min-w-0 flex-1 items-center gap-2.5">
          <span className="pointer-events-none grid h-6 w-6 shrink-0 place-items-center rounded-[8px] bg-gradient-to-br from-zinc-900 to-zinc-700 text-white shadow-sm dark:from-sky-500 dark:to-indigo-600">
            <Activity size={13.5} strokeWidth={2.4} />
          </span>
          <span className="pointer-events-none text-[13.5px] font-bold tracking-tight text-ink">
            Relay Gateway
          </span>
          <button
            type="button"
            onMouseDown={(e) => e.stopPropagation()}
            onClick={copyEndpoint}
            title="点击复制 OpenAI 兼容接口地址"
            /* §4.215：22.1px 高的接口地址胶囊（点击复制），命中区纵向撑到 24px。 */
            className="rg-hit24 hidden items-center gap-1.5 rounded-full border border-hairline/80 bg-elevated/80 px-2.5 py-0.5 text-[11px] font-medium text-muted transition-[color,background-color,border-color] hover:border-sky-400/50 hover:text-ink sm:inline-flex"
          >
            {/* §4.122：这颗点是「已连上」的静态事实，不需要一直闪。原来挂
                `animate-pulse`（2000ms infinite），是全站唯一一个在所有 12 个
                页面上永久空转的合成动画 —— 实测空闲态每页都有 1 条 pulse 在跑。
                Sidebar 与 MiniHud 的状态点早就是「离线才 pulse」，只有这里
                在线也 pulse，属于写法不一致。摘掉后空闲态首页 0 条常驻动画
                （极光除外），点仍是实心绿 + 一圈柔光。 */}
            <span className="h-1.5 w-1.5 rounded-full bg-emerald-500 shadow-[0_0_0_2px_rgba(16,185,129,0.25)]" />
            <span className="font-mono tabular-nums">{listen || '127.0.0.1:8788'}</span>
            {copiedUrl ? <Check size={11} className="text-emerald-500" /> : <Copy size={10.5} className="opacity-60" />}
          </button>
        </div>

        {/* Center/Right Spotlight Search + Quick Actions */}
        <div
          onMouseDown={(e) => e.stopPropagation()}
          className="flex items-center gap-1 pr-1"
        >
          {/* §4.119：原来是 `transition-all` + `focus-within:w-64`。聚焦时宽度
              从 208px 补间到 256px，整个顶栏中段会被重排、右侧三个按钮跟着
              右移 48px —— 这是本仓最后一处布局属性补间，也是最容易被察觉的
              「动效不合理」。改成只补间边框 / 底色 / 光环，并去掉
              `focus-within:w-64`：顶栏是常驻静态区域，不该因为聚焦输入框而
              整体移位。 */}
          {/* §4.162：宽度从 `w-52`（208px）提到 `w-56`（224px）。kbd 里的提示
              在 macOS 是 `⌘K`（29px），到 Windows 变成 `Ctrl+K`（47px），多
              占 18px；在 960 最小窗口下输入框只剩 115px，而 placeholder
              「快速定位站点 / 模型…」需要 122px —— 会被硬切掉尾巴。
              加宽 16px 后输入框回到 131px，留 9px 余量。这 16px 由左侧
              `flex-1 min-w-0` 的 brand 区吸收（实测 394 → 378px，其中
              brand 24px + 端点 pill 85px，仍然宽松），顶栏 scrollWidth
              保持 960 不溢出。 */}
          <label className="flex h-[29px] w-56 items-center gap-1.5 rounded-[10px] border border-hairline/80 bg-elevated/75 px-2.5 text-muted transition-[border-color,background-color,box-shadow] duration-200 ease-out focus-within:border-sky-500/70 focus-within:bg-surface focus-within:ring-2 focus-within:ring-sky-500/15">
            <Search size={13} />
            <input
              type="search"
              value={globalQuery}
              onChange={(e) => onGlobalQuery(e.target.value)}
              aria-label="全局搜索站点或模型"
              placeholder="快速定位站点 / 模型…"
              className="min-w-0 flex-1 bg-transparent text-[12px] text-ink outline-none"
            />
            {/* §4.162：原来写死 `⌘K`（macOS 符号）。全局 keydown 一直是
                meta 或 ctrl 都算 mod，Windows 上按 Ctrl+K 才能开面板，
                提示与实按不一致，等于让人以为快捷键坏了。改走 lib/platform
                的 KBD_PALETTE，Windows 显示 Ctrl+K、macOS 仍是 ⌘K。 */}
            <kbd className="rounded border border-hairline/70 bg-surface px-1.5 py-0.5 font-mono text-[10px] text-muted">
              {KBD_PALETTE}
            </kbd>
          </label>

          <button
            type="button"
            onClick={onOpenPalette}
            title={`命令面板 (${KBD_PALETTE})`}
            className="grid h-[29px] w-[29px] place-items-center rounded-[8px] text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-ink active:scale-95"
          >
            <Command size={14} />
          </button>
          <button
            type="button"
            onClick={onReload}
            title={`热重载配置 (${KBD_RELOAD})`}
            className="grid h-[29px] w-[29px] place-items-center rounded-[8px] text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-ink active:scale-95"
          >
            <RefreshCw size={14} className={reloading ? 'animate-spin text-sky-500' : ''} />
          </button>
          <button
            type="button"
            onClick={onCycleTheme}
            title={`切换外观主题：当前「${themeDef.name}」(${KBD_THEME})`}
            className="flex h-[29px] items-center gap-1.5 rounded-[8px] px-2 text-[11.5px] font-medium text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-ink active:scale-95"
          >
            <Palette size={13.5} />
            <span className="hidden md:inline">{themeDef.name}</span>
          </button>
          <button
            type="button"
            onClick={onAskKey}
            title="设置网关入口密钥"
            className="grid h-[29px] w-[29px] place-items-center rounded-[8px] text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-ink active:scale-95"
          >
            <KeyRound size={14} />
          </button>
          {onEnterMini && (
            <button
              type="button"
              onClick={onEnterMini}
              title="切换精简悬浮窗（置顶小窗）"
              className="grid h-[29px] w-[29px] place-items-center rounded-[8px] text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-sky-500 active:scale-95"
            >
              <PictureInPicture2 size={14} />
            </button>
          )}
        </div>

        {/* Native Frameless Window Controls */}
        <div
          onMouseDown={(e) => e.stopPropagation()}
          className="ml-1 flex items-center border-l border-hairline/75 pl-1"
        >
          <button
            type="button"
            onClick={() => void minimizeToTray()}
            title="最小化到托盘"
            aria-label="最小化到托盘"
            className="grid h-8 w-9 place-items-center rounded-[7px] text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-ink active:scale-90"
          >
            <Minus size={14} />
          </button>
          <button
            type="button"
            onClick={() => void handleToggleMax()}
            title={maximized ? '向下还原' : '最大化'}
            aria-label={maximized ? '向下还原' : '最大化'}
            className="grid h-8 w-9 place-items-center rounded-[7px] text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-ink active:scale-90"
          >
            <Square size={12} />
          </button>
          <button
            type="button"
            onClick={() => setShowClose(true)}
            title="关闭窗口"
            aria-label="关闭窗口"
            className="grid h-8 w-9 place-items-center rounded-[7px] text-muted transition-[color,background-color,transform] hover:bg-rose-500 hover:text-white active:scale-90"
          >
            <X size={14} />
          </button>
        </div>
      </header>

      {/* Close Confirmation Sheet
          §4.164：这是全站 8 个弹层里唯一的裸弹层 —— 遮罩和面板同一帧硬切（无任何
          animation）、没有 role="dialog"/aria-modal、没有焦点陷阱与初始焦点，而且
          Esc 关不掉（App 的全局 Escape 只处理 sheet/palette/inspGid 三个状态，
          showClose 不在里面）。

          它却是命中率第二高的弹层：标题栏右上角的 ✕ 就在鼠标必经路径上，
          点了之后画面「啪」一下换成一个对话框，读起来像故障而不是确认。

          现在补齐四项，全部复用既有资产，不新增 CSS：
          - 遮罩 `.rg-veil`（veilIn 160ms，同 SheetModal/CommandPalette）
          - 面板 `[animation:sheetIn_220ms_...]`（同三个导入弹层）
          - role/aria-modal/aria-labelledby 指向 h3
          - `useModalFocus`：Esc 关闭 + Tab 锁在 3 个按钮内 + 关闭后归还焦点到 ✕
          遮罩与面板都走默认 fill-mode（none），四态兜底靠 index.css 里已经
          覆盖的 `.rg-veil` 与 `[class*='[animation:sheetIn']` 前缀匹配。 */}
      {showClose && (
        <div
          className="rg-veil fixed inset-0 z-[80] grid place-items-center bg-black/40 p-4 backdrop-blur-sm"
          onClick={() => setShowClose(false)}
        >
          <div
            ref={closePanelRef}
            tabIndex={-1}
            role="dialog"
            aria-modal="true"
            aria-labelledby="rg-close-title"
            className="apple-glass w-full max-w-[380px] rounded-2xl p-5 outline-none [animation:sheetIn_220ms_cubic-bezier(0.33,1,0.68,1)]"
            onClick={(e) => e.stopPropagation()}
          >
            <h2 id="rg-close-title" className="text-[15.5px] font-semibold text-ink">
              关闭 Relay Gateway
            </h2>
            <p className="mt-1.5 text-[12.5px] leading-relaxed text-muted">
              最小化到系统托盘后，本地网关转发服务与自动签到任务将继续在后台稳定运行。
            </p>
            <div className="mt-4 flex items-center justify-end gap-2">
              <button type="button" className="btn-apple-ghost" onClick={() => setShowClose(false)}>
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
              <button type="button" className="btn-apple-danger" onClick={() => void quitApp()}>
                退出程序
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
