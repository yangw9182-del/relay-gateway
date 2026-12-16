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
   * 标题字号。默认留空 —— 交给 `.rg-mhead h2` 的 clamp() 随卡片宽度连续缩放；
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
        aria-label="模块标题"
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
        className={`w-full rounded-[10px] border border-sky-400/60 bg-surface px-1.5 py-0.5 font-semibold text-ink outline-none ${size}`}
      />
    );
  }

  return (
    <h2 className={`flex min-w-0 items-center gap-1.5 font-semibold text-ink ${size}`}>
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
          /* §4.194：`title` 同时是这条按钮的**可访问名兜底**，于是 14 张卡的铅笔
             在读屏器的按钮列表里全部叫「重命名这一块」，逐条听下来无法分辨是哪一块。
             实测全页 14 个同一名字。给它带上卡片标题就唯一了；`title` 保留给鼠标
             tooltip，两者不冲突（aria-label 优先作为可访问名）。 */
          aria-label={`重命名「${value?.trim() || fallback}」`}
          /* §4.127：这颗铅笔平时是透明的（opacity-0 → group-hover 显形），但它是
             真按钮、pointer-events 一直是 auto —— 于是标题右缘外那 16px 是一条
             「看不见但吃点击」的宽条：实测在标题右缘 +0/+2/+4px 处点下去，命中的
             就是这个透明按钮的空白区（+6px 才落到按钮本体），本意点标题的人会
             被直接拉进重命名输入框。
             现在默认 pointer-events-none，只有「悬停整张卡」或「键盘聚焦」时才接管
             指针；由于按钮本身仍可被 Tab 聚焦，可访问性不受影响，键盘聚焦时同时
             补 opacity-100，否则会聚焦到一个完全看不见的东西。 */
          className="rg-hoverbtn pointer-events-none grid h-4 w-4 shrink-0 place-items-center rounded text-muted/40 opacity-0 transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:text-ink focus-visible:pointer-events-auto focus-visible:opacity-100 group-hover:pointer-events-auto group-hover:opacity-100"
        >
          <Pencil size={10.5} />
        </button>
      )}
    </h2>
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
      {/* 头部**固定两行**：第一行标题（独占整卡宽度），第二行操作区。
          以前是「单行、装不下才折行」，头高就成了「这个模块恰好有几个按钮」的函数
          —— 同样 253px 宽的两张卡一个 42px 一个 89px，同排正文起点差 47px，
          209px 的卡里标题还被压成「客户…」（实测 20/85），这就是「像搭积木」。
          两行结构把头高锁成「宽度 → 一个值」，同行完全对齐；装不下的按钮由
          Overview.tsx 里的容器查询逐级收掉，操作区自己绝不折成第三行。 */}
      <header className="rg-mhead drag-handle flex shrink-0 cursor-grab flex-wrap items-center gap-x-2 border-b border-hairline/70 px-3.5 py-2 active:cursor-grabbing">
        {/* 左区不再写死 `min-w-[7rem]`（112px）：卡片被拖到 105px 宽时它自己就溢出了。
            `min-w-0` + 标题 truncate 才能跟着卡片一起缩（两行结构下它独占第一行）。 */}
        <div className="flex min-w-0 flex-1 items-center gap-1">
          {/* §4.191：把手从纯装饰的图标改成**可聚焦的按钮**。
              改前它是 `<svg>`，没有 tabIndex —— 键盘用户根本到不了它，而栅格的
              拖动/缩放只绑了鼠标事件（dragConfig 只认 mousedown/touchstart），
              等于「布局自定义」这个核心功能对键盘和读屏用户完全不存在。
              实测 .rg-dash 里 15 个 .drag-handle 全是 HEADER、tabindex 全为 null，
              107 个可聚焦元素里没有一个能移动卡片。
              为什么包在这里而不是给 <header> 加 tabIndex：
                · header 里已经有标题编辑、复制、移除等真按钮，header 再变成
                  role=button 会把它们的语义吞掉，Tab 顺序也会乱；
                · 图标本来就是「拖我」的视觉锚点，把它做成键盘入口最不容易误解。
              为什么加 `.no-drag`：RGL 的 `cancel` 选择器含 `.no-drag`，不加的话
              mousedown 会被 DraggableCore preventDefault 掉、按钮永远拿不到焦点。
              代价是不能再按住这个 13px 图标拖动 —— 头部其余区域仍是把手，没丢能力。 */}
          {scope ? (
            <button
              type="button"
              onKeyDown={(e) => {
                /* 方向键 = 移动，Shift+方向键 = 改尺寸；单位是栅格，约束交给
                   Overview 的 nudge（最小宽高、列越界、锁定时拒绝都在那边）。
                   必须 preventDefault：否则上下键会先把页面滚走，用户以为没生效。 */
                const k = e.key;
                const d: { dx?: number; dy?: number; dw?: number; dh?: number } = {};
                if (k === 'ArrowLeft') e.shiftKey ? (d.dw = -1) : (d.dx = -1);
                else if (k === 'ArrowRight') e.shiftKey ? (d.dw = 1) : (d.dx = 1);
                else if (k === 'ArrowUp') e.shiftKey ? (d.dh = -1) : (d.dy = -1);
                else if (k === 'ArrowDown') e.shiftKey ? (d.dh = 1) : (d.dy = 1);
                else return;
                e.preventDefault();
                scope.nudge(d);
              }}
              data-disabled={scope.locked ? '1' : undefined}
              aria-disabled={scope.locked || undefined}
              aria-label={`调整「${scope.title?.trim() || title}」位置与大小：方向键移动，Shift+方向键改尺寸`}
              title="方向键移动这一块，Shift+方向键改尺寸"
              className="rg-grip no-drag grid h-[18px] w-[18px] shrink-0 place-items-center rounded-[5px] text-muted/35 opacity-0 transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:bg-elevated hover:text-ink focus-visible:bg-elevated focus-visible:text-ink focus-visible:opacity-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-sky-500/70 group-hover:text-muted/80 group-hover:opacity-100"
            >
              <GripVertical size={13} aria-hidden />
            </button>
          ) : (
            <GripVertical
              size={13}
              className="shrink-0 text-muted/35 opacity-0 transition-[color,background-color,border-color,opacity,box-shadow,transform] group-hover:text-muted/80 group-hover:opacity-100"
            />
          )}
          {/* 副标题与标题**同一行**（尾随、可截断）。
              早先是 block 堆叠，于是「有副标题」的卡片第一行 28px、「没有」的只有 16px，
              同排头高 68 / 55 两种 —— 两行头部结构下这一项又成了新的不对齐源。
              并成一行后，有无副标题都不再影响头高。 */}
          <div className="flex min-w-0 items-baseline gap-1.5">
            <EditableTitle value={scope?.title} fallback={title} />
            {sub && <p className="rg-msub min-w-0 truncate text-muted">{sub}</p>}
          </div>
        </div>
        {/* 操作区独占第二行（`basis-full` 由内联样式表统一给，见 useGridStyles）。
            这里保留 `flex-wrap` 是为了非 dashboard 场景（同组件在别处复用时）不炸。 */}
        <div className="rg-actions no-drag ml-auto flex min-w-0 flex-wrap items-center justify-end gap-1.5">
          {actions}
          {scope && (
            <button
              type="button"
              onClick={scope.duplicate}
              title="复制这一块（形态一起带走）"
              /* §4.194：同样的事 —— 14 张卡的复制按钮原来共用「复制这一块（形态一起带走）」
                 这一个可访问名（实测 count 17，另 14 个在「模块管理」面板里）。带上标题。 */
              aria-label={`复制「${scope.title?.trim() || title}」这一块`}
              /* `rg-hoverbtn`：只在 hover 时显形（opacity-0 → group-hover）。
                 窄卡里头部本来就排不下一行，它会把这一行顶成两行、自己还被
                 「移除」按钮盖住（两个按钮落在同一个 x，后者在 DOM 里更靠后 →
                 永远点不到复制）。`useGridStyles()` 的容器查询在 <360px 收掉它。
                 §4.150：`focus-visible` 必须补上。它默认 opacity-0，只有 hover 才显形，
                 键盘 Tab 到它时（activeElement 已经是它）依然完全看不见 —— 用户拿到的是
                 「焦点消失」而不是「按钮出现」。同组的「移除」按钮本来就常显，所以这个
                 缺陷只影响复制这一个。加 pointer-events-auto 是因为父级安静态并不挂
                 pointer-events-none，但 focus 态显形后仍要能点到，写法与其它 hoverbtn 一致。 */
              className="rg-hoverbtn rg-iconbtn grid h-6 w-6 place-items-center rounded-md text-muted/50 opacity-0 transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:bg-elevated hover:text-ink focus-visible:pointer-events-auto focus-visible:opacity-100 group-hover:opacity-100"
            >
              <CopyPlus size={13} />
            </button>
          )}
          {hide && (
            <button
              type="button"
              onClick={hide}
              title="移除这一块（可从「模块管理」加回来）"
              /* §4.194：14 个「移除这一块（可从「模块管理」加回来）」并列，读屏器分不清
                 会移除哪一块 —— 这是最危险的一条：按错的代价是丢一整块布局。 */
              aria-label={`移除「${scope?.title?.trim() || title}」这一块`}
              className="rg-iconbtn grid h-6 w-6 place-items-center rounded-md text-muted/50 transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:bg-elevated hover:text-ink"
            >
              <X size={13} />
            </button>
          )}
        </div>
      </header>
      {/* `rg-mbody`：正文是 flex 列 + 首尾 margin 自动，让内容在卡片里**纵向居中**。
          没有它时即使三态自己居中了，普通列表（tier 条形、成本明细）仍贴顶，
          卡片被拉高后底部留一大块空白（实测「站点分级」351px 正文只用到 176px）。
          margin auto 而不是 justify-content:center —— 后者在内容超过容器时会
          把顶上那截裁掉，auto 则归零、退回正常滚动。 */}
      <div className={`rg-mbody min-h-0 flex-1 overflow-auto ${bodyClass}`}>{children}</div>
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
        'inline-flex items-center gap-1.5 rounded-md border border-hairline/80 bg-elevated/80 px-2 py-0.5 font-mono rg-t-md text-ink transition-[color,background-color,border-color] hover:border-sky-400/60'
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
