import type { ReactNode } from 'react';
import { Check, Copy, CopyPlus, GripVertical, X } from 'lucide-react';
import { useInstanceScope } from './InstanceContext';

/**
 * 首页模块外壳。
 *
 * - 头部即拖拽把手（`.drag-handle`，react-grid-layout 的 dragConfig.handle 指向它）；
 * - 头部按钮区带 `.no-drag`，避免点按钮时误触发拖拽；
 * - `onHide` 缺省时从积木作用域取「移除这一块」，所以每个模块不用自己传回调；
 * - 作用域存在时额外给一个「复制这一块」按钮（同模板多块 = 一个模块多种玩法）。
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
  const scope = useInstanceScope();
  const hide = onHide ?? scope?.remove;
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
          {hide && (
            <button
              type="button"
              onClick={hide}
              title="移除这一块（可从「模块管理」加回来）"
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
