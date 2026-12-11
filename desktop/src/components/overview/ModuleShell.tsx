import type { ReactNode } from 'react';
import { Check, Copy, GripVertical, X } from 'lucide-react';

/**
 * 首页模块外壳。
 *
 * - 头部即拖拽把手（`.drag-handle`，react-grid-layout 的 dragConfig.handle 指向它）；
 * - 头部按钮区带 `.no-drag`，避免点按钮时误触发拖拽；
 * - `onHide` 存在时显示隐藏按钮（模块进「已隐藏」列表，可从工具栏恢复）。
 */
export function ModuleShell({
  title,
  sub,
  actions,
  onHide,
  children,
  bodyClass = 'p-3',
}: {
  title: string;
  sub?: string;
  actions?: ReactNode;
  onHide?: () => void;
  children: ReactNode;
  bodyClass?: string;
}) {
  return (
    <section className="apple-card group relative flex h-full flex-col overflow-hidden">
      <header className="drag-handle flex shrink-0 cursor-grab items-center justify-between gap-2 border-b border-hairline/70 px-3.5 py-2 active:cursor-grabbing">
        <div className="flex min-w-0 items-center gap-1">
          <GripVertical
            size={13}
            className="shrink-0 text-muted/35 transition group-hover:text-muted/80"
          />
          <div className="min-w-0">
            <h3 className="truncate text-[13.5px] font-semibold text-ink">{title}</h3>
            {sub && <p className="truncate text-[11px] text-muted">{sub}</p>}
          </div>
        </div>
        <div className="no-drag flex shrink-0 items-center gap-1.5">
          {actions}
          {onHide && (
            <button
              type="button"
              onClick={onHide}
              title="隐藏该模块"
              className="grid h-6 w-6 place-items-center rounded-md text-muted/50 transition hover:bg-elevated hover:text-ink"
            >
              <X size={13} />
            </button>
          )}
        </div>
      </header>
      <div className={`min-h-0 flex-1 overflow-auto ${bodyClass}`}>{children}</div>
    </section>
  );
}

/** 复制按钮（带 1.6s 成功态），供各模块复用 */
export function CopyChip({
  text,
  label,
  copied,
  onCopy,
  children,
  className = '',
}: {
  text: string;
  label: string;
  copied: boolean;
  onCopy: (text: string, label: string) => void;
  children: ReactNode;
  className?: string;
}) {
  return (
    <button
      type="button"
      onClick={() => onCopy(text, label)}
      title={`点击复制${label}`}
      className={
        className ||
        'inline-flex items-center gap-1.5 rounded-md border border-hairline/80 bg-elevated/80 px-2 py-0.5 font-mono text-[11.5px] text-ink transition hover:border-sky-400/60'
      }
    >
      {children}
      {copied ? (
        <Check size={11.5} className="text-emerald-500" />
      ) : (
        <Copy size={11} className="text-muted" />
      )}
    </button>
  );
}
