export interface ToastItem {
  id: number;
  msg: string;
  kind?: 'ok' | 'warn' | 'bad';
}

export function Toaster({ items }: { items: ToastItem[] }) {
  if (!items.length) return null;
  return (
    <div className="pointer-events-none fixed bottom-10 right-5 z-[90] flex flex-col items-end gap-2">
      {items.map((t) => {
        const dot =
          t.kind === 'bad'
            ? 'bg-[#FF3B30] shadow-[0_0_0_3px_rgba(255,59,48,0.18)]'
            : t.kind === 'warn'
              ? 'bg-[#FF9500] shadow-[0_0_0_3px_rgba(255,149,0,0.18)]'
              : 'bg-[#34C759] shadow-[0_0_0_3px_rgba(52,199,89,0.18)]';
        return (
          <div
            key={t.id}
            className="apple-glass flex max-w-[360px] items-center gap-2.5 rounded-xl px-3.5 py-2.5 text-[12.5px] font-medium text-[#1D1D1F] dark:text-[#F5F5F7]"
          >
            <span className={`h-2 w-2 shrink-0 rounded-full ${dot}`} />
            <span>{t.msg}</span>
          </div>
        );
      })}
    </div>
  );
}
