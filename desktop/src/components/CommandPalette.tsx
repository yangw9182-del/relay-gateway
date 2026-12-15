import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { Search } from 'lucide-react';
import { useModalFocus } from '../lib/modal-focus';

export interface PaletteCommand {
  title: string;
  tag: string;
  run: () => void;
}

/**
 * §4.198：结果行右侧那个英文 tag（View / Run / Theme / Auth / Search / Window）
 * 是给眼睛扫的短标识。按钮的可访问名由文本内容拼出来，于是读屏念的是
 * 「接入站点View」「拉取新出口 IPRun」—— 中英文直接粘在一起，中间没有停顿。
 * 这里给一份中文对照，只用于 aria-label，界面上的英文 tag 保持原样。
 */
const TAG_CN: Record<string, string> = {
  View: '视图',
  Run: '操作',
  Theme: '主题',
  Auth: '密钥',
  Search: '搜索',
  Window: '窗口',
};

export function CommandPalette({
  open,
  onClose,
  commands,
  onSearchGroup,
}: {
  open: boolean;
  onClose: () => void;
  commands: PaletteCommand[];
  onSearchGroup: (q: string) => void;
}) {
  const [q, setQ] = useState('');
  const [sel, setSel] = useState(0);
  const panelRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  /* §4.198：结果行的 id 必须稳定且唯一，供 `aria-activedescendant` 指向。
     `useId` 保证同一页面上多个实例（预览、测试）也不会撞号。 */
  const uid = useId();
  const optionId = (i: number) => `${uid}-opt-${i}`;
  const listId = `${uid}-list`;

  /* §4.152：Esc / Tab 循环 / 关闭后归还焦点统一走 useModalFocus。
     原来 Esc 只挂在 input 的 onKeyDown 上 —— 用户 Tab 到列表按钮之后再按 Esc
     就关不掉了（App 的全局 handler 其实能兜住，但焦点照样会跑到遮罩下的页面去）。
     现在 Tab 被锁在面板内，关闭后焦点回到 ⌘K 的触发位置。 */
  useModalFocus(panelRef, onClose, open);

  useEffect(() => {
    if (open) {
      setQ('');
      setSel(0);
    }
  }, [open]);

  /* §4.152：选中项必须跟着滚。列表 18 条、可视高 387px（约 10 行），
     原来 sel 一路涨到 17，高亮一直挂在列表底部之外 —— 键盘上下键在视觉上
     完全没反应。`block: 'nearest'` 避免每按一次就把列表整体居中。 */
  useEffect(() => {
    const box = listRef.current;
    if (!box) return;
    const el = box.querySelectorAll('button')[sel] as HTMLElement | undefined;
    el?.scrollIntoView({ block: 'nearest' });
  }, [sel, q]);

  const items = useMemo(() => {
    const t = q.trim().toLowerCase();
    const list = commands.filter((c) => !t || c.title.toLowerCase().includes(t));
    if (t) {
      list.push({
        title: `在接入站点中搜索「${q.trim()}」`,
        tag: 'Search',
        run: () => onSearchGroup(q.trim()),
      });
    }
    return list;
  }, [q, commands, onSearchGroup]);

  useEffect(() => {
    setSel((prev) => Math.min(prev, Math.max(0, items.length - 1)));
  }, [items.length]);

  if (!open) return null;

  return (
    <div
      /* §4.128：全站 7 个弹层里只有这里和积木动效面板没有入场动画，
         而 ⌘K 是命中率最高的一个入口，硬切读起来像「按下去没反应，然后突然出现」。
         遮罩 160ms 淡入、面板 220ms 从上方 -10px 落下，都只动 opacity/transform。 */
      className="rg-veil fixed inset-0 z-[75] flex flex-col items-center bg-black/30 pt-[13vh] backdrop-blur-sm"
      onClick={onClose}
    >
      <div
        ref={panelRef}
        /* §4.130：面板本体要有对话框语义，否则读屏只会把它念成一堆散落的元素。
           焦点本来就 autoFocus 到搜索框，这里补 role / aria-modal / aria-label 即可。 */
        role="dialog"
        aria-modal="true"
        aria-label="命令面板"
        tabIndex={-1}
        className="rg-cmdk-panel apple-glass w-[min(580px,92vw)] overflow-hidden rounded-2xl"
        onClick={(e) => e.stopPropagation()}
        /* §4.152：方向键 / Enter 从「只挂 input」提到面板层。
           原来 Tab 到列表按钮之后按上下键毫无反应（handler 在 input 上，事件不经过它），
           高亮项不会动，等于键盘导航在列表区彻底失效。
           Enter 只在焦点位于输入框时接管 —— 焦点在按钮上时交给按钮自己的 onClick，
           否则一次回车会同时触发面板 handler 和按钮 click，命令被执行两遍。 */
        onKeyDown={(e) => {
          const fromInput = e.target === e.currentTarget.querySelector('input');
          if (e.key === 'ArrowDown') {
            e.preventDefault();
            setSel((s) => Math.min(items.length - 1, s + 1));
          } else if (e.key === 'ArrowUp') {
            e.preventDefault();
            setSel((s) => Math.max(0, s - 1));
          } else if (e.key === 'Enter' && fromInput) {
            e.preventDefault();
            if (items[sel]) {
              items[sel].run();
              onClose();
            }
          }
        }}
      >
        <div className="flex h-12 items-center gap-2.5 border-b border-hairline/80 px-4">
          <Search size={16} className="shrink-0 text-muted" />
          <input
            aria-label="搜索视图、操作或站点"
            /* §4.198：方向键高亮原来是**纯视觉**的 —— 只有 `bg-zinc-900 text-white`
              这一层内联样式在动，无障碍树上什么都没变。读屏用户按 ↑↓ 听不到任何反馈，
              也不知道回车会执行哪一条（实测：input 上没有 role/aria-expanded/
               aria-controls/aria-activedescendant，结果行上没有 role/aria-selected）。
              按 ARIA combobox 模式补齐：输入框是 combobox，列表是 listbox，
              当前项用 aria-activedescendant 指过去 —— 它的值一变，读屏器就会念新的选项，
              这是唯一能在「焦点不动」前提下播报高亮变化的标准做法。 */
            role="combobox"
            aria-expanded={items.length > 0}
            aria-controls={listId}
            aria-autocomplete="list"
            aria-activedescendant={items.length ? optionId(sel) : undefined}
            autoFocus
            value={q}
            onChange={(e) => {
              setQ(e.target.value);
              setSel(0);
            }}
            placeholder="搜索视图、执行操作，或直达站点…"
            className="flex-1 bg-transparent text-[14.5px] text-ink outline-none placeholder:text-muted"
          />
          <kbd className="rounded border border-hairline bg-elevated px-1.5 py-0.5 font-mono text-[10px] text-muted">
            ESC
          </kbd>
        </div>

        <div
          ref={listRef}
          /* 空态那行「没有匹配的命令」不是 option，此时不挂 listbox，
             否则 listbox 里塞了个非 option 子节点。 */
          role={items.length ? 'listbox' : undefined}
          id={items.length ? listId : undefined}
          aria-label={items.length ? '命令结果' : undefined}
          className="max-h-[45vh] overflow-y-auto p-2"
        >
          {!items.length ? (
            <div className="py-6 text-center text-[12.5px] text-[#86868B]">没有匹配的命令</div>
          ) : (
            items.map((it, idx) => {
              const active = idx === sel;
              return (
                <button
                  key={it.title + idx}
                  type="button"
                  id={optionId(idx)}
                  /* role=option 只换语义，元素仍是 <button>：Tab 照样能落上来、
                     回车/空格照样原生触发 click（useModalFocus 的 FOCUSABLE 也是按
                     button 匹配的，Tab 陷阱不受影响）。 */
                  role="option"
                  aria-selected={active}
                  /* §4.198：可访问名由文本内容拼，原来是「接入站点View」这种
                     中英直接粘连。tag 是给眼睛扫的，读屏这边换成中文并用逗号断开。
                     界面上那个英文 tag 保持原样，不动。 */
                  aria-label={`${it.title}，${TAG_CN[it.tag] || it.tag}`}
                  onMouseEnter={() => setSel(idx)}
                  onClick={() => {
                    it.run();
                    onClose();
                  }}
                  /* §4.167：整行结果行挂 rg-no-press —— 它是 w-full，
                     套全局 `:active { scale: .97 }` 会连整行文字一起缩，
                     读起来像「整块面板在抖」。 */
                  className={`rg-no-press flex w-full items-center justify-between gap-3 rounded-[10px] px-3 py-2 text-left text-[13px] font-medium transition-[color,background-color,border-color,opacity,box-shadow,transform] ${
                    active
                      ? 'bg-zinc-900 text-white dark:bg-sky-500/20 dark:text-sky-200 dark:ring-1 dark:ring-sky-400/30'
                      : 'text-ink hover:bg-elevated/70'
                  }`}
                >
                  <span>{it.title}</span>
                  <span
                    className={`rounded-md px-2 py-0.5 font-mono text-[10.5px] ${
                      active
                        ? 'bg-white/[0.18] text-white dark:bg-sky-400/20 dark:text-sky-200'
                        : 'bg-elevated text-muted'
                    }`}
                  >
                    {it.tag}
                  </span>
                </button>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
}
