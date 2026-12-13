/**
 * 悬浮才生成 `title`（§4.78）· 零常驻成本的全站兜底。
 *
 * 表格里大量文本靠 `truncate`（`text-overflow: ellipsis`）收窄，被截断的值
 * 只能靠原生 `title` 悬停查看。但全站 125 处手写 `title` 之外仍有一大批截断
 * 单元格没有标题——实测最小窗口下「账号运维」183 处、「可用模型」247 处、
 * 「签到中心」329 处文本被省略号吃掉且无提示，等于信息永久丢失。
 *
 * 不给每个单元格补 `title`（改 40+ 文件、且 React 里还要拿到值），改为一个
 * **只在指针进入时**运行的委托监听：
 *
 * - 不挂 MutationObserver / ResizeObserver：空载时一次回调都没有；
 * - 每次指针进入只检查**一个**元素（`closest` 到最近的截断容器），代价是一次
 *   `scrollWidth > clientWidth` 读取，微秒级；
 * - 命中后写一次 `title` 并记进 WeakSet，同一元素永不重复处理；
 * - 已经自带 `title` 的元素完全不动（手写的优先，语义可能比 textContent 更准）。
 *
 * 缺省不接管 `<input>` / `<textarea>` / 可编辑区，避免把表单控件的
 * 原生 title 行为改掉。
 */
const SEEN = new WeakSet<HTMLElement>();

const SKIP = new Set(['INPUT', 'TEXTAREA', 'SELECT', 'OPTION']);

/** 是否真的被省略号截断（没有截断就不该凭空多一个 tooltip） */
function overflowing(el: HTMLElement): boolean {
  if (el.scrollWidth <= el.clientWidth + 2) return false;
  const cs = getComputedStyle(el);
  return cs.textOverflow === 'ellipsis' || cs.overflowX === 'hidden';
}

/** 从悬停目标往上找最近一个被截断且没有 title 的元素（最多 4 层） */
function findTarget(node: EventTarget | null): HTMLElement | null {
  if (!(node instanceof HTMLElement)) return null;
  let el: HTMLElement | null = node;
  for (let i = 0; i < 4 && el; i += 1) {
    if (SKIP.has(el.tagName)) return null;
    if (SEEN.has(el)) {
      /* 已经补过 title 的元素：再进一次时校验是否还截断。
         数据刷新后文本可能变短、或者卡片被拖宽，此时 title 就该收回去，
         否则会留下一个「明明看得见全文却还弹提示」的假提示。
         收回时把它从 SEEN 里删掉，下次真的再被截断还能重新补上。 */
      if (el.hasAttribute('title') && !overflowing(el)) {
        el.removeAttribute('title');
        SEEN.delete(el);
      }
      return null;
    }
    if (el.hasAttribute('title')) return null;
    if (overflowing(el)) return el;
    el = el.parentElement;
  }
  return null;
}

/**
 * 安装一次即可（App 挂载时调用）。返回卸载函数。
 *
 * 用 `pointerover` 而不是 `pointermove`：前者每个元素只来一次，
 * 后者每帧都来——把一次性检查挂在每帧事件上就是白白多出 60 次/秒的布局读。
 */
export function installAutoTitle(): () => void {
  if (typeof document === 'undefined') return () => {};

  const onOver = (e: PointerEvent) => {
    const el = findTarget(e.target);
    if (!el) return;
    SEEN.add(el);
    const text = (el.textContent || '').trim();
    // 太长的（整段说明）和太短的（几个字符）都没必要挂 tooltip
    if (!text || text.length > 400) return;
    el.title = text;
  };

  document.addEventListener('pointerover', onOver, { passive: true, capture: true });
  return () => document.removeEventListener('pointerover', onOver, { capture: true });
}
