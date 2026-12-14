import { useEffect, useMemo, useState } from 'react';
import { Search } from 'lucide-react';

export interface PaletteCommand {
  title: string;
  tag: string;
  run: () => void;
}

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

  useEffect(() => {
    if (open) {
      setQ('');
      setSel(0);
    }
  }, [open]);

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
        /* §4.130：面板本体要有对话框语义，否则读屏只会把它念成一堆散落的元素。
           焦点本来就 autoFocus 到搜索框，这里补 role / aria-modal / aria-label 即可。 */
        role="dialog"
        aria-modal="true"
        aria-label="命令面板"
        className="rg-cmdk-panel apple-glass w-[min(580px,92vw)] overflow-hidden rounded-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex h-12 items-center gap-2.5 border-b border-hairline/80 px-4">
          <Search size={16} className="shrink-0 text-muted" />
          <input
            aria-label="搜索视图、操作或站点"
            autoFocus
            value={q}
            onChange={(e) => {
              setQ(e.target.value);
              setSel(0);
            }}
            onKeyDown={(e) => {
              if (e.key === 'ArrowDown') {
                e.preventDefault();
                setSel((s) => Math.min(items.length - 1, s + 1));
              } else if (e.key === 'ArrowUp') {
                e.preventDefault();
                setSel((s) => Math.max(0, s - 1));
              } else if (e.key === 'Enter') {
                e.preventDefault();
                if (items[sel]) {
                  items[sel].run();
                  onClose();
                }
              } else if (e.key === 'Escape') {
                onClose();
              }
            }}
            placeholder="搜索视图、执行操作，或直达站点…"
            className="flex-1 bg-transparent text-[14.5px] text-ink outline-none placeholder:text-muted"
          />
          <kbd className="rounded border border-hairline bg-elevated px-1.5 py-0.5 font-mono text-[10px] text-muted">
            ESC
          </kbd>
        </div>

        <div className="max-h-[45vh] overflow-y-auto p-2">
          {!items.length ? (
            <div className="py-6 text-center text-[12.5px] text-[#86868B]">没有匹配的命令</div>
          ) : (
            items.map((it, idx) => {
              const active = idx === sel;
              return (
                <button
                  key={it.title + idx}
                  type="button"
                  onMouseEnter={() => setSel(idx)}
                  onClick={() => {
                    it.run();
                    onClose();
                  }}
                  className={`flex w-full items-center justify-between gap-3 rounded-[10px] px-3 py-2 text-left text-[13px] font-medium transition-[color,background-color,border-color,opacity,box-shadow,transform] ${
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
