export interface ToastItem {
  id: number;
  msg: string;
  kind?: 'ok' | 'warn' | 'bad';
}

/**
 * §4.134 三条改动：
 *
 * 1. 容器常驻。原来 `if (!items.length) return null`，第一条 toast 出现时才
 *    新建 live region —— 读屏不会播报「新建区域里一开始就有的内容」，等于
 *    第一条永远读不出来。改成始终渲染容器（空的时候只是一个 fixed 的
 *    pointer-events-none 空 div，不占位也不吃点击）。
 * 2. `role="status" + aria-live="polite"`：默认的 aria-relevant 是
 *    "additions text"，正好对应「追加一条消息」。用 polite 不用 assertive，
 *    提示不该打断用户正在读的内容。
 * 3. `.rg-toast` 入场：从右侧轻推 + 淡入 180ms（微交互区间 100–200ms）。
 *    只动 transform / opacity。退出仍是瞬时移除 —— 弹层类才需要离场动画，
 *    一次性的提示消失得干脆比拖沓好。
 */
export function Toaster({ items }: { items: ToastItem[] }) {
  return (
    <div
      role="status"
      aria-live="polite"
      aria-atomic="false"
      className="pointer-events-none fixed bottom-10 right-5 z-[90] flex flex-col items-end gap-2"
    >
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
            className="rg-toast apple-glass flex max-w-[360px] items-center gap-2.5 rounded-xl px-3.5 py-2.5 text-[12.5px] font-medium text-[#1D1D1F] dark:text-[#F5F5F7]"
          >
            <span className={`h-2 w-2 shrink-0 rounded-full ${dot}`} />
            <span>{t.msg}</span>
          </div>
        );
      })}
    </div>
  );
}
