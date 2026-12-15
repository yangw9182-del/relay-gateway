import { useCallback, useEffect, useRef, useState, type PointerEvent as RPointerEvent, type ReactNode } from 'react';
import { Check, ChevronRight } from 'lucide-react';

/**
 * 交互件小集合：把几个「高级产品感」的做法收敛成符合本项目风格（圆角 2xl、
 * 单色 + 天蓝强调、柔和阴影）的可复用组件。
 *
 * 共同约束（与动效系统一致）：
 * - 只动 transform / opacity，绝不改 width/height/top/left；
 * - 系统「减少动态效果」或 `html[data-reduce-motion='1']` 时直接落到终态；
 * - 指针拖拽用 Pointer Events + setPointerCapture，避免跑出元素后丢事件。
 */

/**
 * 是否应当停掉指针类动效。
 *
 * §4.154：原来这里只读 `data-reduce-motion`，而且**只在挂载时读一次**。
 * 实测（首页 hero 磁吸）：
 *   - `data-fx='off'`（设置里关掉界面动效）→ 指针移动后元素仍跟手 translate3d(-4.68px,…)
 *   - `data-reduce-motion='1'`（勾上减少动效）→ 同样还在跟
 * 用户看到的「开关没反应」有一半就是这种：rAF / 指针效果各自读各自的属性，
 * 谁少读一个，那个效果就成了漏网之鱼。
 *
 * 现在四个来源任一成立即停，且由 `usePointerFxOff` 订阅事件实时重算：
 * 应用内「减少动效」`data-reduce-motion='1'`、「界面动效」总开关 `data-fx='off'`、
 * 省电模式 `data-power-save='1'`（指针跟手和聚光灯同一类开销，省电时一并停）、
 * 系统 `prefers-reduced-motion`（仅在两个应用内属性都缺失时兜底）。
 */
function reduced(): boolean {
  if (typeof document === 'undefined') return false;
  const el = document.documentElement;
  // 应用内开关优先（「设置 → 减少动效」），属性缺失时退回系统偏好。
  if (el.dataset.reduceMotion === '1') return true;
  if (el.dataset.fx === 'off') return true;
  if (el.dataset.powerSave === '1') return true;
  if (el.dataset.reduceMotion === '0') return false;
  return typeof window !== 'undefined' && !!window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
}

/**
 * 订阅开关变化。
 *
 * 挂载时读一次是不够的：用户是在**动效已经跑起来之后**才去关开关的，
 * 不重算的话监听器永远留在元素上，指针每次移动都白跑一个 rAF。
 * 三个事件都听：`rg:motion`（总开关 / 省电，applyMotionAttrs 后 emit）、
 * `rg:reduce-motion`（`setReduceMotion` 单独发）、系统偏好变化。
 */
function usePointerFxOff(): boolean {
  const [off, setOff] = useState(reduced);
  useEffect(() => {
    if (typeof window === 'undefined') return;
    const sync = () => setOff(reduced());
    const mq = window.matchMedia?.('(prefers-reduced-motion: reduce)');
    mq?.addEventListener?.('change', sync);
    window.addEventListener('rg:motion', sync);
    window.addEventListener('rg:reduce-motion', sync);
    sync();
    return () => {
      mq?.removeEventListener?.('change', sync);
      window.removeEventListener('rg:motion', sync);
      window.removeEventListener('rg:reduce-motion', sync);
    };
  }, []);
  return off;
}

/** 磁吸：指针靠近时元素轻微跟手（±strength px），离开回正。 */
export function Magnetic({
  children,
  strength = 6,
  className,
}: {
  children: ReactNode;
  strength?: number;
  className?: string;
}) {
  const ref = useRef<HTMLSpanElement>(null);
  // §4.154：off 变化时必须重跑 effect —— 依赖里带上它，关掉开关的那一刻
  // 监听器就被摘掉，元素回正，不会等下一次挂载。
  const off = usePointerFxOff();

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    if (off) {
      // 开关已经关掉：把可能残留的位移与过渡一起还原，别让元素停在偏移位置。
      el.style.transform = '';
      el.style.transition = '';
      return;
    }
    let raf = 0;
    let tx = 0;
    let ty = 0;

    const apply = () => {
      raf = 0;
      el.style.transform = `translate3d(${tx}px, ${ty}px, 0)`;
    };
    const move = (e: PointerEvent) => {
      if (e.buttons !== 0) return;
      const r = el.getBoundingClientRect();
      tx = ((e.clientX - (r.left + r.width / 2)) / (r.width / 2)) * strength;
      ty = ((e.clientY - (r.top + r.height / 2)) / (r.height / 2)) * strength;
      if (!raf) raf = requestAnimationFrame(apply);
    };
    const reset = () => {
      tx = 0;
      ty = 0;
      if (!raf) raf = requestAnimationFrame(apply);
    };

    el.style.transition = 'transform 180ms cubic-bezier(0.22, 1, 0.36, 1)';
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerleave', reset);
    el.addEventListener('pointercancel', reset);
    return () => {
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerleave', reset);
      el.removeEventListener('pointercancel', reset);
      if (raf) cancelAnimationFrame(raf);
    };
  }, [strength, off]);

  return (
    <span ref={ref} className={`inline-flex ${className ?? ''}`}>
      {children}
    </span>
  );
}

/**
 * 滑动确认：拖到右端才执行（危险操作专用），重量级动作不该一次点击就完成。
 * 键盘可达：聚焦后按 Enter / 空格 直接确认。
 */
export function SlideToConfirm({
  label,
  doneLabel = '已确认',
  onConfirm,
  disabled,
  className,
}: {
  label: string;
  doneLabel?: string;
  onConfirm: () => void;
  disabled?: boolean;
  className?: string;
}) {
  const trackRef = useRef<HTMLDivElement>(null);
  const [x, setX] = useState(0);
  const [max, setMax] = useState(0);
  const [done, setDone] = useState(false);
  const drag = useRef<{ id: number; startX: number } | null>(null);
  const confirmTimer = useRef<number | null>(null);
  useEffect(
    () => () => {
      if (confirmTimer.current !== null) window.clearTimeout(confirmTimer.current);
      confirmTimer.current = null;
    },
    []
  );

  useEffect(() => {
    const el = trackRef.current;
    if (!el) return;
    const measure = () => setMax(Math.max(0, el.clientWidth - 34));
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const finish = useCallback(() => {
    setDone(true);
    setX(max);
    // 让「已完成」的视觉先落一帧，再触发真正动作。
    // 这个 200ms 必须可清：用户滑完立刻切页/关窗口时，回调会落到已卸载的组件上。
    if (confirmTimer.current !== null) window.clearTimeout(confirmTimer.current);
    confirmTimer.current = window.setTimeout(() => {
      confirmTimer.current = null;
      onConfirm();
    }, 200);
  }, [max, onConfirm]);

  const onDown = (e: RPointerEvent<HTMLDivElement>) => {
    if (disabled || done) return;
    drag.current = { id: e.pointerId, startX: e.clientX - x };
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const onMove = (e: RPointerEvent<HTMLDivElement>) => {
    if (!drag.current || drag.current.id !== e.pointerId) return;
    setX(Math.min(max, Math.max(0, e.clientX - drag.current.startX)));
  };
  const onUp = (e: RPointerEvent<HTMLDivElement>) => {
    if (!drag.current || drag.current.id !== e.pointerId) return;
    drag.current = null;
    if (x >= max * 0.8) finish();
    else setX(0);
  };

  const progress = max > 0 ? Math.min(1, x / max) : 0;

  return (
    <div
      ref={trackRef}
      role="button"
      tabIndex={disabled ? -1 : 0}
      aria-label={label}
      aria-disabled={disabled || done}
      onPointerDown={onDown}
      onPointerMove={onMove}
      onPointerUp={onUp}
      onPointerCancel={onUp}
      onKeyDown={(e) => {
        if (disabled || done) return;
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          finish();
        }
      }}
      className={`relative h-[34px] w-full touch-none select-none overflow-hidden rounded-[10px] border border-hairline bg-elevated/70 ${
        disabled ? 'opacity-50' : 'cursor-grab active:cursor-grabbing'
      } ${className ?? ''}`}
    >
      {/* 进度填充：宽度靠 scaleX 变，不改布局 */}
      <span
        className="pointer-events-none absolute inset-y-0 left-0 w-full origin-left bg-rose-500/15"
        style={{ transform: `scaleX(${progress})`, transition: drag.current ? 'none' : 'transform 180ms cubic-bezier(0.22,1,0.36,1)' }}
      />
      <span className="pointer-events-none absolute inset-0 grid place-items-center pl-4 text-[11.5px] font-medium text-muted">
        {done ? doneLabel : label}
      </span>
      <span
        className={`absolute top-[3px] grid h-[26px] w-[26px] place-items-center rounded-[8px] shadow-sm ${
          done ? 'bg-emerald-500 text-white' : 'bg-surface text-rose-500 ring-1 ring-hairline'
        }`}
        style={{
          transform: `translate3d(${x + 3}px, 0, 0)`,
          transition: drag.current ? 'none' : 'transform 180ms cubic-bezier(0.22,1,0.36,1)',
        }}
      >
        {done ? <Check size={13} strokeWidth={3} /> : <ChevronRight size={14} strokeWidth={2.6} />}
      </span>
    </div>
  );
}

/**
 * 两步确认按钮：第一次点击「武装」，第二次才真正执行，超时或失焦自动解除。
 *
 * 用于图标位/表格行这类**放不下滑动条**的危险操作（删子 Key、删账号、删
 * 保险库条目）。滑动确认适合宽松的卡片区，武装确认适合窄行 —— 两者共同
 * 保证「误触一次不会造成不可恢复的后果」。
 */
export function ArmButton({
  label,
  armedLabel = '确认',
  icon,
  onConfirm,
  onArmedChange,
  className,
  title,
  disabled,
  timeoutMs = 3200,
}: {
  label: string;
  armedLabel?: string;
  icon?: ReactNode;
  onConfirm: () => void;
  onArmedChange?: (armed: boolean) => void;
  className?: string;
  title?: string;
  disabled?: boolean;
  timeoutMs?: number;
}) {
  const [armed, setArmed] = useState(false);
  const timer = useRef<number | null>(null);

  const clear = useCallback(() => {
    if (timer.current !== null) {
      window.clearTimeout(timer.current);
      timer.current = null;
    }
  }, []);

  const set = useCallback(
    (next: boolean) => {
      clear();
      setArmed(next);
      onArmedChange?.(next);
    },
    [clear, onArmedChange]
  );

  useEffect(() => () => clear(), [clear]);

  const click = () => {
    if (disabled) return;
    if (armed) {
      set(false);
      onConfirm();
      return;
    }
    set(true);
    timer.current = window.setTimeout(() => set(false), timeoutMs);
  };

  return (
    <button
      type="button"
      title={title ?? label}
      aria-label={armed ? armedLabel : label}
      aria-pressed={armed}
      disabled={disabled}
      onClick={click}
      onBlur={() => armed && set(false)}
      className={`${className ?? ''} ${
        armed ? 'text-rose-500 ring-1 ring-rose-500/50 bg-rose-500/10' : ''
      } ${disabled ? 'cursor-not-allowed opacity-45' : ''}`}
    >
      {armed ? <span className="font-medium">{armedLabel}</span> : icon ?? label}
    </button>
  );
}

/**
 * 极光底纹：Hero 卡片的背景装饰（三团极低透明度的径向渐变，慢速漂移）。
 * 省电模式、减少动效、全局关动效时自动停止 —— 纯装饰，永不挡交互。
 */
export function Aurora({ className }: { className?: string }) {
  return (
    <div aria-hidden="true" className={`fx-aurora ${className ?? ''}`}>
      <span className="fx-aurora-a" />
      <span className="fx-aurora-b" />
      <span className="fx-aurora-c" />
    </div>
  );
}

/** 状态呼吸环：比一个纯色圆点更有生命感，静态时也不显呆板。
 *  §4.122：原来用 `animate-ping`（1000ms 一轮）—— 7px 的小点上每秒闪一次
 *  读起来像报警灯，而且它是全站唯一每秒重新合成的常驻动画。改用自定义
 *  `rg-orb-ping`（2600ms、scale 1→1.85、opacity .32→0），呼吸感更缓，
 *  单帧重绘降到原来的 38%。省电 / 关动效 / 窗口隐藏三种状态在 index.css
 *  里已被同一条规则收掉（和 animate-ping 一起列出）。 */
export function StatusOrb({ ok = true, size = 7 }: { ok?: boolean; size?: number }) {
  const color = ok ? 'bg-emerald-500' : 'bg-amber-500';
  return (
    <span className="relative grid shrink-0 place-items-center" style={{ width: size, height: size }}>
      <span className={`rg-orb-ping absolute inset-0 rounded-full ${color} opacity-30`} />
      <span className={`relative rounded-full ${color}`} style={{ width: size, height: size }} />
    </span>
  );
}
