import { useEffect, useRef, useState } from 'react';
import { fxClasses, type FxId } from '../../lib/motion';

/**
 * 是否应该停掉指针类动效。
 *
 * 三个来源任一成立即停：应用内「减少动效」、动效总开关关闭、系统 reduced-motion。
 * 之前只看 `data-reduce-motion`，于是「设置里关掉界面动效」后 tilt / magnetic /
 * spotlight 仍在跟随鼠标跑——开关形同虚设。
 */
function pointerFxOff(): boolean {
  if (typeof document === 'undefined') return false;
  const el = document.documentElement;
  // 应用内开关优先（属性存在就以它为准），只有属性缺失才退回系统偏好。
  if (el.dataset.reduceMotion === '1') return true;
  if (el.dataset.fx === 'off') return true;
  // §4.154：省电模式也停。tilt / magnetic 是每帧跟着指针写 transform 的效果，
  // 和聚光灯同属「监听有成本」的一类；之前只把 spotlight 收进 spotOn，
  // 用户手动给某块开了倾斜后，省电模式下它照样跟手跑。
  if (el.dataset.powerSave === '1') return true;
  if (el.dataset.reduceMotion === '0' && el.dataset.fx === 'on') return false;
  return typeof window !== 'undefined' && !!window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
}

/** 订阅开关变化：改完设置立刻生效，不用重新挂载卡片。 */
function usePointerFxOff(): boolean {
  const [off, setOff] = useState(pointerFxOff);
  useEffect(() => {
    if (typeof window === 'undefined') return;
    const sync = () => setOff(pointerFxOff());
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

/**
 * 省电模式是否开启。
 *
 * 省电模式下 `.fx-spot` 被 CSS 设成 display:none，但指针监听原本照样挂着：
 * 每次 pointermove 都要跑一遍 rAF、算一遍百分比、写两个 CSS 变量，
 * 画面上一个像素都不会变——纯白烧 CPU。聚光灯是这里唯一「监听有成本但被 CSS 关掉」
 * 的效果，所以单独订阅一次 powerSave，让监听跟着一起消失。
 */
function usePowerSaver(): boolean {
  const read = () =>
    typeof document !== 'undefined' && document.documentElement.dataset.powerSave === '1';
  const [on, setOn] = useState(read);
  useEffect(() => {
    if (typeof window === 'undefined') return;
    const sync = () => setOn(read());
    window.addEventListener('rg:motion', sync);
    sync();
    return () => window.removeEventListener('rg:motion', sync);
  }, []);
  return on;
}

/**
 * 滚动进入视口时的淡入上浮（Scroll Reveal）。
 *
 * 之前这条效果是纯 CSS 的 `animation-timeline: view()`，实测在首页完全没用：
 * 栅格项是 `position: absolute` + `transform` 平移摆位的，view() 时间轴在那个
 * 滚动区里算不出正确几何，四次滚动采样的 progress 全是 1、opacity 全是 1 ——
 * 动画从头到尾停在终点（§4.139）。所以改成观察者驱动：
 *
 * - 第一次回调时**只有确实不在视口里的卡**才加 `.fx-pre`（压暗 + 下移 10px），
 *   首屏可见的卡一个类都不加，免得和 `rgEnter` 的入场撞车、也免得慢一帧闪一下；
 * - 之后某张卡进入视口 → 摘掉 `.fx-pre`，由 `.fx-scrollReveal` 上的 transition
 *   把 opacity / translate 过渡回原位，然后 `unobserve`，一张卡只演一次；
 * - 关掉动效 / 减少动效时 `enabled` 为 false：不加类、不挂观察者。
 *
 * 只碰 opacity 与 translate 两个属性，没有 animation、没有 fill-mode。
 */
function useScrollReveal(root: React.RefObject<HTMLDivElement | null>, enabled: boolean) {
  useEffect(() => {
    const el = root.current;
    if (!el) return;
    if (!enabled || typeof IntersectionObserver === 'undefined') {
      el.classList.remove('fx-pre');
      return;
    }
    let first = true;
    const io = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (e.isIntersecting) {
            e.target.classList.remove('fx-pre');
            io.unobserve(e.target);
          } else if (first) {
            // 首帧就在视口外的才藏；已经在屏幕里的保持原样
            e.target.classList.add('fx-pre');
          }
        }
        first = false;
      },
      { threshold: 0.01, rootMargin: '0px 0px -6% 0px' },
    );
    io.observe(el);
    return () => {
      io.disconnect();
      el.classList.remove('fx-pre');
    };
  }, [enabled, root]);
}

/**
 * 一块积木的动效外壳。
 *
 * 分工（每层只负责一件事，互不覆盖 transform）：
 * - 最外层 `.fx-layer`：CSS 类效果的宿主（spotlight / borderBeam / shimmer / stagger / scrollReveal…），
 *   同时把指针位置写进 `--fx-x` / `--fx-y` 变量；
 * - 中层 `.fx-body`：hoverLift / spring 这类 CSS transform；
 * - 内层 `.fx-tilt`：tilt（3D 倾斜）与 magnetic（磁吸）合并在**一个** rAF 里算，
 *   避免两次写 transform 打架；
 * - `.fx-spot` / `.fx-bg`：纯装饰层，`pointer-events: none`。
 *
 * 功耗约束：没有效果时一个监听都不挂；`pointermove` 只写 CSS 变量 + 改 style.transform，
 * 完全不进 React state；窗口失焦/隐藏时循环动画由 CSS 侧暂停（见 index.css）。
 */
export function FxCard({
  fx,
  className = '',
  children,
}: {
  fx: FxId[];
  className?: string;
  children: React.ReactNode;
}) {
  const root = useRef<HTMLDivElement>(null);
  const inner = useRef<HTMLDivElement>(null);

  const hasSpot = fx.includes('spotlight');
  const hasTilt = fx.includes('tilt');
  const hasMag = fx.includes('magnetic');
  const hasParallax = fx.includes('parallax');
  const hasReveal = fx.includes('scrollReveal');
  const off = usePointerFxOff();
  const powerSave = usePowerSaver();
  // 省电模式下聚光灯被 CSS 隐藏，指针监听也就没必要挂（见 usePowerSaver 注释）
  const spotOn = hasSpot && !powerSave;
  // 需要装饰裁切容器的效果：边框流光、流光扫过、聚光灯、视差底纹。
  // 这些效果的图层都比卡片大（240% 宽的移动高光、inset:-20% 之类的底纹），
  // 必须有个 overflow:hidden 的圆角容器把它们剪回卡片形状；又不能把
  // overflow 加在 .fx-layer 上（会裁掉 hoverLift 的 4px 位移和阴影）。
  const hasDeco = spotOn || hasParallax || fx.includes('borderBeam') || fx.includes('shimmer');

  useEffect(() => {
    const el = root.current;
    const body = inner.current;
    if (!el || !body) return;

    if (!spotOn && !hasTilt && !hasMag) {
      body.style.transform = '';
      body.style.willChange = '';
      body.style.removeProperty('--fx-tilt-time');
      return;
    }
    if (off) {
      body.style.transform = '';
      body.style.willChange = '';
      body.style.removeProperty('--fx-tilt-time');
      return;
    }

    let raf = 0;
    let tx = 0;
    let ty = 0;
    let mx = 0;
    let my = 0;
    let easing = false;

    const apply = () => {
      raf = 0;
      if (hasTilt && hasMag) {
        body.style.transform =
          `perspective(1200px) rotateX(${tx.toFixed(2)}deg) rotateY(${ty.toFixed(2)}deg) ` +
          `translate3d(${mx.toFixed(1)}px, ${my.toFixed(1)}px, 0)`;
      } else if (hasTilt) {
        body.style.transform = `perspective(1200px) rotateX(${tx.toFixed(2)}deg) rotateY(${ty.toFixed(2)}deg)`;
      } else {
        body.style.transform = `translate3d(${mx.toFixed(1)}px, ${my.toFixed(1)}px, 0)`;
      }
    };
    const schedule = () => {
      if (!raf) raf = requestAnimationFrame(apply);
    };
    const setEasing = (on: boolean) => {
      if (easing === on) return;
      easing = on;
      /* 只改「倾斜这一条时间轴」的变量，不碰 `transition` 简写。
         旧写法 `body.style.transition = on ? 'transform 320ms ...' : 'none'`
         写的是简写属性 —— 一旦设成 `none`，CSS 里 hoverLift 的 translate/scale
         过渡也被一起抹掉（卡内只要有 tilt/magnetic，鼠标一进来上浮就变成瞬移）。 */
      body.style.setProperty('--fx-tilt-time', on ? '320ms' : '0ms');
    };

    const onMove = (e: PointerEvent) => {
      // 按住任何键说明在拖拽/缩放/选中，直接放行，别和 RGL 抢
      if (e.buttons !== 0) return;
      const r = el.getBoundingClientRect();
      if (!r.width || !r.height) return;
      const px = (e.clientX - r.left) / r.width;
      const py = (e.clientY - r.top) / r.height;

      if (spotOn) {
        // 只写 CSS 变量：不触发布局，合成层直接重绘渐变
        el.style.setProperty('--fx-x', `${(px * 100).toFixed(1)}%`);
        el.style.setProperty('--fx-y', `${(py * 100).toFixed(1)}%`);
      }
      if (hasTilt) {
        const dx = Math.max(-1, Math.min(1, px - 0.5));
        const dy = Math.max(-1, Math.min(1, py - 0.5));
        ty = dx * 8;
        tx = -dy * 8;
      }
      if (hasMag) {
        // 距中心越远吸力越大，上限 4px，够"有反馈"但不糊
        const dx = Math.max(-1, Math.min(1, (px - 0.5) * 2));
        const dy = Math.max(-1, Math.min(1, (py - 0.5) * 2));
        mx = dx * 4;
        my = dy * 4;
      }
      setEasing(false);
      schedule();
    };

    const reset = () => {
      tx = 0;
      ty = 0;
      mx = 0;
      my = 0;
      setEasing(true);
      schedule();
    };

    el.style.setProperty('--fx-x', '50%');
    el.style.setProperty('--fx-y', '50%');
    body.style.willChange = 'transform';
    el.addEventListener('pointermove', onMove, { passive: true });
    el.addEventListener('pointerleave', reset);
    el.addEventListener('pointercancel', reset);
    el.addEventListener('pointerdown', reset);
    return () => {
      el.removeEventListener('pointermove', onMove);
      el.removeEventListener('pointerleave', reset);
      el.removeEventListener('pointercancel', reset);
      el.removeEventListener('pointerdown', reset);
      if (raf) cancelAnimationFrame(raf);
      body.style.transform = '';
      body.style.willChange = '';
      body.style.removeProperty('--fx-tilt-time');
    };
  }, [hasMag, hasTilt, spotOn, off]);

  // 视差：找最近的可滚动祖先，滚动时只改一个变量
  useEffect(() => {
    const el = root.current;
    if (!el || !hasParallax) return;
    let parent = el.parentElement;
    while (parent && parent !== document.body) {
      const oy = getComputedStyle(parent).overflowY;
      if (oy === 'auto' || oy === 'scroll') break;
      parent = parent.parentElement;
    }
    const scroller: HTMLElement | Window | null =
      parent && parent !== document.body ? parent : null;
    if (!scroller) return;

    const node = scroller as HTMLElement;
    let raf = 0;
    const update = () => {
      raf = 0;
      const r = el.getBoundingClientRect();
      // 相对视口中心的偏移，限制在 ±40px，轻微位移即可
      const mid = r.top + r.height / 2 - window.innerHeight / 2;
      const shift = Math.max(-40, Math.min(40, mid * -0.06));
      el.style.setProperty('--fx-py', shift.toFixed(1));
    };
    const onScroll = () => {
      if (!raf) raf = requestAnimationFrame(update);
    };
    update();
    node.addEventListener('scroll', onScroll, { passive: true });
    return () => {
      node.removeEventListener('scroll', onScroll);
      if (raf) cancelAnimationFrame(raf);
      el.style.removeProperty('--fx-py');
    };
  }, [hasParallax]);

  // 滚动显示：进入视口才挂（淡入 + 上浮），三态下 enabled=false 连观察者都不建
  useScrollReveal(root, hasReveal && !off && !powerSave);

  const cls = `${fxClasses(fx)} ${className}`.trim();

  return (
    <div ref={root} className={cls}>
      <div className="fx-body relative z-[1]">
        {/* 装饰层放在 .fx-body 内部：hoverLift 抬起卡片时，光效跟着一起动，
            不会出现「卡片上移 4px、光还留在原地」的错位。 */}
        {hasDeco && (
          <div className="fx-deco">
            {hasParallax && <div className="fx-bg" />}
            {spotOn && <div className="fx-spot" />}
          </div>
        )}
        <div ref={inner} className="fx-tilt h-full w-full">
          {children}
        </div>
      </div>
    </div>
  );
}
