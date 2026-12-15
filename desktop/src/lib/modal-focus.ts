import { useEffect, useRef, type RefObject } from 'react';

const FOCUSABLE =
  'button:not([disabled]), a[href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/**
 * §4.189 叠层弹层：维护「当前打开着哪些弹层」的栈，只让最上层响应键盘。
 *
 * 问题：每个 useModalFocus 实例都在 document 的**捕获阶段**挂 keydown，
 * `if (e.key === 'Escape') { e.stopPropagation(); cb.current(); }` —— 没有
 * 「我是不是最上层」的判断。于是两层同时打开时（实测：签到页「导入 Cookie」
 * 弹层 + Ctrl+K 命令面板，两个都是 z-[75]），按一次 Esc 会把两层一起关掉：
 * both-open veils:2 → esc+120 veils:0。Tab 陷阱也一样互相打架。
 *
 * 修法：模块级数组记录弹层 DOM 的挂载顺序（后挂载 = 视觉上更上层，与
 * 「子组件晚挂载」的实际情况一致），onKey 里先判断自己是不是栈顶。
 * 栈只用来判定「谁该响应键盘」，不改任何绘制顺序，因此不会影响 z-index。
 */
const modalStack: HTMLElement[] = [];

/** 弹层挂载时入栈（幂等：同一元素重复挂载不会重复入栈）。 */
export function registerModal(el: HTMLElement | null) {
  if (!el) return;
  const i = modalStack.indexOf(el);
  if (i >= 0) modalStack.splice(i, 1);
  modalStack.push(el);
}

/** 弹层卸载时出栈。 */
export function unregisterModal(el: HTMLElement | null) {
  if (!el) return;
  const i = modalStack.indexOf(el);
  if (i >= 0) modalStack.splice(i, 1);
}

/** 当前最上层弹层的面板元素；没有则返回 null。已卸载的残留节点会被跳过。 */
export function topModalElement(): HTMLElement | null {
  for (let i = modalStack.length - 1; i >= 0; i--) {
    const el = modalStack[i];
    if (el && el.isConnected) return el;
  }
  return null;
}

/** 该元素是否是最上层弹层。 */
export function isTopModal(el: HTMLElement | null): boolean {
  if (!el) return false;
  return topModalElement() === el;
}

/** 把焦点送进最上层弹层（供全局快捷键「别抢焦点」时用）。焦点已在最上层内则不动。 */
export function focusTopModal(): boolean {
  const el = topModalElement();
  if (!el) return false;
  const cur = document.activeElement as HTMLElement | null;
  if (cur && el.contains(cur)) return true;
  const list = Array.from(el.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(
    (x) => x.offsetParent !== null,
  );
  (list[0] ?? el).focus();
  return true;
}

/** 是否有任何弹层正开着（含抽屉）。 */
export function hasOpenModal(): boolean {
  return topModalElement() !== null;
}

/**
 * §4.132 弹层焦点管理（Esc 关闭 + Tab 循环 + 关闭后归还焦点）。
 *
 * 与 `InspectorDrawer` / `FxPicker` 里手写的那两段等价，收成一处复用：
 * 这几个弹层（签到 Cookie 导入、订阅 OAuth、订阅 Token 导入、通用 SheetModal）
 * 都是 `role="dialog" aria-modal="true"`，但完全没有管键盘 —— 打开后 activeElement
 * 停在触发按钮上，按 Tab 会一路跑到遮罩底下被盖住的页面去；Esc 也关不掉
 * （SheetModal 有 Esc，但同样没有焦点陷阱）。
 *
 * 几个刻意的选择：
 * - 捕获阶段挂 keydown：面板内部的输入框可能 stopPropagation，冒泡会被截断。
 * - 初始聚焦延迟 30ms：等入场动画挂载完成再送焦点。
 * - **已有焦点就不抢**：Cookie 弹层的 textarea 带 `autoFocus`，那是更准确的目标
 *   （用户进来就是来贴 Cookie 的），这里只判断 activeElement 是否已在面板内。
 * - Tab 循环的边界用 `offsetParent !== null` 过滤：按状态出现/隐藏的分支
 *   （OAuth 的 user_code 与回调输入框）不该被算进循环。
 *
 * **onClose 用 ref 转存、effect 只依赖 enabled**：早先直接把 onClose 放进依赖，
 * 而调用方普遍写内联箭头 `() => setShowCookieModal(false)` —— 于是弹层每敲一个字
 * （setCookieTxt 触发重渲染）都算一次 onClose 变化，effect 重跑 → cleanup 先把
 * 焦点抢回触发按钮、再重新挂 30ms 定时器把焦点丢到面板第一个按钮上，实测在
 * Cookie textarea 里连续输入时焦点会往外跳。现在不会了。
 *
 * **"打开前的焦点" 在 render 阶段记，不在 effect 里记**：面板里的 `autoFocus`
 * 是 React 在 commit 阶段（早于 useEffect）就执行的，等到 effect 里再看
 * `document.activeElement`，它已经是面板内的输入框了。那样关闭时 `prev.focus()`
 * 打在一个正在卸载的节点上，焦点只能落到 body —— 实测点标题栏「设置网关入口密钥」
 * 打开再 Esc 关闭，焦点没有回到那个按钮。改成在 render 里一看到 enabled 由 false
 * 变 true 就先抓当前 activeElement（那会儿还是触发按钮），关掉时再还回去。
 */
export function useModalFocus(
  panelRef: RefObject<HTMLElement | null>,
  onClose: () => void,
  enabled = true,
) {
  const cb = useRef(onClose);
  cb.current = onClose;

  // 打开瞬间（render 阶段、autoFocus 之前）的焦点，作为关闭时的归还目标。
  const openerRef = useRef<HTMLElement | null>(null);
  if (enabled && !openerRef.current) {
    const ae = document.activeElement as HTMLElement | null;
    // 焦点若已在面板内（重开同一弹层），不记它，否则等于还给自己。
    if (ae && ae !== document.body && !panelRef.current?.contains(ae)) {
      openerRef.current = ae;
    }
  }

  useEffect(() => {
    if (!enabled) return;

    /* §4.181：cleanup 会把 openerRef 清空（避免复用时把焦点还给早已过期的旧节点），
       但 React 18 的 StrictMode 在开发环境会「执行 effect → 立刻 cleanup → 再执行」。
       第一次 cleanup 已经把 openerRef 抹掉、并把焦点还给了触发按钮，第二次进来时
       如果不再抓一次，关闭时就永远找不到归还目标 —— 实测 FxPicker 按 Esc 后
       activeElement 落在 BODY。因为上一轮 cleanup 刚把焦点放回触发按钮，此刻的
       activeElement 正是正确的归还目标，所以「ref 空就重抓一次」是安全且幂等的。
       生产构建不会双跑 effect，这一支是空操作，行为与改动前一致。 */
    if (!openerRef.current) {
      const ae0 = document.activeElement as HTMLElement | null;
      if (ae0 && ae0 !== document.body && !panelRef.current?.contains(ae0)) {
        openerRef.current = ae0;
      }
    }

    const items = () => {
      const box = panelRef.current;
      if (!box) return [] as HTMLElement[];
      return Array.from(box.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(
        (el) => el.offsetParent !== null,
      );
    };

    const id = window.setTimeout(() => {
      const box = panelRef.current;
      if (!box) return;
      if (box.contains(document.activeElement)) return;
      const list = items();
      (list[0] ?? box).focus();
    }, 30);

    const onKey = (e: KeyboardEvent) => {
      /* §4.189：叠层时只有最上层能吃掉 Esc / Tab。
         没有这句判断时，两层都挂捕获阶段 keydown，一次 Esc 会把它们全关掉。 */
      const self = panelRef.current;
      if (!self) return;
      if (!isTopModal(self)) return;

      if (e.key === 'Escape') {
        e.stopPropagation();
        cb.current();
        return;
      }
      if (e.key !== 'Tab') return;
      const box = self;
      const list = items();
      if (!list.length) return;
      const first = list[0];
      const last = list[list.length - 1];
      const cur = document.activeElement as HTMLElement | null;
      if (e.shiftKey && (cur === first || cur === box)) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && cur === last) {
        e.preventDefault();
        first.focus();
      }
    };

    registerModal(panelRef.current);
    document.addEventListener('keydown', onKey, true);
    return () => {
      window.clearTimeout(id);
      document.removeEventListener('keydown', onKey, true);
      unregisterModal(panelRef.current);
      const opener = openerRef.current;
      openerRef.current = null;
      // 触发按钮可能随弹层一起卸载（例如整页切换），此时 focus 是空操作。
      if (opener && opener.isConnected) opener.focus();
    };
  }, [panelRef, enabled]);
}
