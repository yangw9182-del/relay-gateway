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
      className="fixed inset-0 z-[75] flex flex-col items-center bg-black/30 pt-[13vh] backdrop-blur-sm"
      onClick={onClose}
    >
      <div
        className="apple-glass w-[min(580px,92vw)] overflow-hidden rounded-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex h-12 items-center gap-2.5 border-b border-black/[0.08] px-4 dark:border-white/[0.09]">
          <Search size={16} className="shrink-0 text-[#86868B]" />
          <input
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
            className="flex-1 bg-transparent text-[14.5px] text-[#1D1D1F] outline-none placeholder:text-[#86868B] dark:text-[#F5F5F7]"
          />
          <kbd className="rounded bg-black/[0.07] px-1.5 py-0.5 font-mono text-[10px] text-[#86868B] dark:bg-white/[0.1]">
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
                  className={`flex w-full items-center justify-between gap-3 rounded-[10px] px-3 py-2 text-left text-[13px] font-medium transition ${
                    active
                      ? 'bg-[#007AFF] text-white dark:bg-[#0A84FF]'
                      : 'text-[#1D1D1F] hover:bg-black/[0.04] dark:text-[#F5F5F7] dark:hover:bg-white/[0.06]'
                  }`}
                >
                  <span>{it.title}</span>
                  <span
                    className={`rounded-md px-2 py-0.5 font-mono text-[10.5px] ${
                      active
                        ? 'bg-white/[0.22] text-white'
                        : 'bg-black/[0.06] text-[#86868B] dark:bg-white/[0.08]'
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
