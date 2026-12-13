import type { ReactNode } from 'react';
import { useEffect, useRef, useState } from 'react';
import { Check, Copy, CopyPlus, GripVertical, Pencil, X } from 'lucide-react';
import { useInstanceScope } from './InstanceContext';
import { FxText } from './FxText';

/** 双击（或点铅笔）就地改名；回车/失焦保存，Esc 取消，清空 = 恢复模板标题 */
export function EditableTitle({
  value,
  fallback,
  size = '',
}: {
  value?: string;
  fallback: string;
  /**
   * 标题字号。默认留空 —— 交给 `.rg-mhead h3` 的 clamp() 随卡片宽度连续缩放；
   * 只有控制总览这类要「大标题」的地方才显式传固定值。
   */
  size?: string;
}) {
  const scope = useInstanceScope();
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(value ?? '');
  const ref = useRef<HTMLInputElement>(null);
  const text = value?.trim() || fallback;

  useEffect(() => {
    if (editing) {
      ref.current?.focus();
      ref.current?.select();
    }
  }, [editing]);

  const save = () => {
    scope?.setTitle(draft.trim());
    setEditing(false);
  };

  if (editing && scope) {
    return (
      <input
        ref={ref}
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={save}
        onKeyDown={(e) => {
          if (e.key === 'Enter') save();
          if (e.key === 'Escape') {
            setDraft(value ?? '');
            setEditing(false);
          }
        }}
        placeholder={fallback}
        className={`w-full rounded-md border border-sky-400/60 bg-surface px-1.5 py-0.5 font-semibold text-ink outline-none ${size}`}
      />
    );
  }

  return (
    <h3 className={`flex min-w-0 items-center gap-1.5 font-semibold text-ink ${size}`}>
      {scope?.fx.some((f) => f === 'textScramble' || f === 'typewriter' || f === 'marquee') ? (
        <span className="min-w-0" onDoubleClick={() => setEditing(true)}>
          <FxText text={text} fx={scope.fx} />
        </span>
      ) : (
        <span className="truncate" onDoubleClick={() => scope && setEditing(true)}>
          {text}
        </span>
      )}
      {scope && (
        <button
          type="button"
          onClick={() => {
            setDraft(value ?? '');
            setEditing(true);
          }}
          title="重命名这一块"
          className="grid h-4 w-4 shrink-0 place-items-center rounded text-muted/40 opacity-0 transition hover:text-ink group-hover:opacity-100"
        >
          <Pencil size={10.5} />
        </button>
      )}
    </h3>
  );
}

/**
 * 首页模块外壳。
 *
 * - 头部即拖拽把手（`.drag-handle`，react-grid-layout 的 dragConfig.handle 指向它）；
 * - 头部按钮区带 `.no-drag`，避免点按钮时误触发拖拽；
 * - `onHide` 缺省时从积木作用域取「移除这一块」，所以每个模块不用自己传回调；
 * - 作用域存在时额外给一个「复制这一块」按钮（同模板多块 = 一个模块多种玩法）；
 * - 标题可双击改名（只影响这一块，记在实例上）。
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
      {/* 头部**单行**（flex-nowrap）：换行会让同一行里等宽的卡片长出不同的头高
          —— 签到概览只有 3 个形态按钮、模型热度有 5 个，165px 宽下头高差 20~47px，
          正文起点跟着错位，看着就是「搭积木」。装不下的按钮由容器查询逐级收掉。 */}
      <header className="rg-mhead drag-handle flex shrink-0 cursor-grab flex-nowrap items-center gap-x-2 border-b border-hairline/70 px-3.5 py-2 active:cursor-grabbing">
        {/* 左区不再写死 `min-w-[7rem]`（112px）：卡片被拖到 105px 宽时它自己就溢出了。
            `min-w-0` + 标题 truncate 才能跟着卡片一起缩。 */}
        <div className="flex min-w-0 flex-1 items-center gap-1">
          <GripVertical
            size={13}
            className="shrink-0 text-muted/35 transition group-hover:text-muted/80"
          />
          <div className="min-w-0">
            <EditableTitle value={scope?.title} fallback={title} />
            {sub && <p className="rg-msub truncate text-muted">{sub}</p>}
          </div>
        </div>
        {/* 操作区可以收缩：`shrink-0` 会让它按内容宽度撑满、再窄就整组顶出卡片。
            改回可收缩 + `min-w-0` 后，内部 `flex-wrap` 才有机会真正换行。
            极窄容器下由 `useGridStyles()` 里的容器查询把它整块换到第二行。 */}
        <div className="rg-actions no-drag ml-auto flex min-w-0 flex-wrap items-center justify-end gap-1.5">
          {actions}
          {scope && (
            <button
              type="button"
              onClick={scope.duplicate}
              title="复制这一块（形态一起带走）"
              /* `rg-hoverbtn`：只在 hover 时显形（opacity-0 → group-hover）。
                 窄卡里头部本来就排不下一行，它会把这一行顶成两行、自己还被
                 「移除」按钮盖住（两个按钮落在同一个 x，后者在 DOM 里更靠后 →
                 永远点不到复制）。`useGridStyles()` 的容器查询在 <360px 收掉它。 */
              className="rg-hoverbtn grid h-6 w-6 place-items-center rounded-md text-muted/50 opacity-0 transition hover:bg-elevated hover:text-ink group-hover:opacity-100"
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
        'inline-flex items-center gap-1.5 rounded-md border border-hairline/80 bg-elevated/80 px-2 py-0.5 font-mono rg-t-md text-ink transition hover:border-sky-400/60'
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
