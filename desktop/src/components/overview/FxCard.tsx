import { useEffect, useRef, useState } from 'react';
import { fxClasses, type FxId } from '../../lib/motion';

/**
 * 是否应该停掉指针类动效。
 *
 * 三个来源任一成立即停：应用内「减少动效」、动效总开关关闭、系统 reduced-motion。
 * 之前只看 `data-reduce-motion`，于是「设置里关掉界面动效」后 tilt / magnetic /
 * spotlight 仍在跟随鼠标跑——开关形同虚设。
 */
/* §4.175 视差批量调度器。
 *
 * 原来是「每张卡各挂一个 scroll 监听 + 各开一个 rAF」，帧回调里先
 * `el.getBoundingClientRect()`（读）再 `el.style.setProperty('--fx-py')`（写）。
 * 14 张卡同一帧交错执行，读写之间互相强制同步布局——CDP trace 实测同一段滚动
 * workload 里 `UpdateLayoutTree` 打了 127 次 / 361.6ms，`RasterTask` 112 次，
 * `Paint` 113 次；CPU profile 里 `getBoundingClientRect` 独占 147ms，是整段滚动
 * 最大的 JS 开销（组件自己的 update 只有 1.6ms，成本全在强制重排上）。
 *
 * 改成：所有视差宿主共用一个 rAF —— 帧内先把 rects 全部读完，再统一写变量。
 * 同样的 workload 降到 `UpdateLayoutTree` 67 次 / 187.9ms、`RasterTask` 61 次、
 * `Paint` 40 次。值域、精度、transition 全部不变，只是不再读写交错。
 */
const pyNodes = new Map<HTMLElement, { target: HTMLElement; scroller: HTMLElement }>();
const pyScrollers = new Map<HTMLElement, { onScroll: () => void; count: number }>();
let pyRaf = 0;

function pyWrite(target: HTMLElement, r: DOMRect) {
  // 相对视口中心的偏移，限制在 ±40px，轻微位移即可
  const mid = r.top + r.height / 2 - window.innerHeight / 2;
  const shift = Math.max(-40, Math.min(40, mid * -0.06));
  target.style.setProperty('--fx-py', shift.toFixed(1));
}

function pyFlush() {
  pyRaf = 0;
  const items = Array.from(pyNodes.values());
  if (!items.length) return;
  // 先全部读完，再统一写：读写分离才不会互相触发强制同步布局
  const rects = items.map((it) => it.target.getBoundingClientRect());
  for (let i = 0; i < items.length; i++) pyWrite(items[i].target, rects[i]);
}

function pySchedule() {
  if (!pyRaf) pyRaf = requestAnimationFrame(pyFlush);
}

function pyAttach(host: HTMLElement, scroller: HTMLElement) {
  // 变量写在真正消费它的 `.fx-bg` 上：写在外层宿主会让整棵子树样式失效，
  // 换成叶子节点后同样的 workload 里 UpdateLayoutTree 从 308ms 降到 188ms。
  const target = (host.querySelector('.fx-bg') as HTMLElement | null) ?? host;
  pyNodes.set(host, { target, scroller });
  const slot = pyScrollers.get(scroller);
  if (slot) slot.count += 1;
  else {
    const onScroll = () => pySchedule();
    scroller.addEventListener('scroll', onScroll, { passive: true });
    pyScrollers.set(scroller, { onScroll, count: 1 });
  }
  pyWrite(target, host.getBoundingClientRect()); // 首帧先给一次初值，避免从 0 闪一下
}

function pyDetach(host: HTMLElement) {
  const item = pyNodes.get(host);
  pyNodes.delete(host);
  if (!item) return;
  item.target.style.removeProperty('--fx-py');
  const slot = pyScrollers.get(item.scroller);
  if (slot) {
    slot.count -= 1;
    if (slot.count <= 0) {
      item.scroller.removeEventListener('scroll', slot.onScroll);
      pyScrollers.delete(item.scroller);
    }
  }
  if (!pyNodes.size && pyRaf) {
    cancelAnimationFrame(pyRaf);
    pyRaf = 0;
  }
}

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
 *
 * §4.163：`threshold` 从 0.01 改成 0。这是一个会让**整块卡永久透明**的真 bug，
 * 不是观感微调。复现与量化（960x620 最小窗口、默认 4 项动效、纯滚动不干预）：
 *
 *   首页滚到 scrollTop=0，第 8 块 294px 高的卡 rect.top=1351（视口外）→ 首帧
 *   callback 给它加 `.fx-pre`（opacity 0 / translate 0 10px），这是对的；
 *   滚到 scrollTop=700 停住，该卡 rect=[651,945]，屏幕上已经露出来 7px 的一条
 *   （rootBounds 底部被 rootMargin 内缩到 658），但
 *   intersectionRatio = 7 / 294 = 0.0075 < 0.01 → `isIntersecting` 是 **false**
 *   → 走不到摘 `.fx-pre` 的分支，也不 `unobserve`，于是它就那么一直
 *   opacity 0 地占着 294px 的位置，等 1.5s / 3s / 4.8s 都不变。
 *   用户看到的是：往下滚，某张卡的位置空着、里面什么都没有。
 *
 * 根因是 `threshold` 的语义是「**交叠面积占元素总面积的百分比**」，不是
 * 「露出来多少像素」。矮卡（100~180px）用 0.01 没问题——露 1px 就 1% 了；
 * 但首页有大卡（294px / 370px / 408px），只要底部内缩让可见条带窄于 1%，
 * 就出现「明明在屏幕上、判定却是不相交」的盲区。而 rootMargin 底部内缩
 * `-6%` 正是为了「刚露头不启动」，两者叠在一起必然踩到。
 *
 * 改 threshold 为 0：只要有 1px 交叠就算相交，立刻摘类，过渡照样由
 * `.fx-scrollReveal` 的 260ms transition 负责。
 * 代价是回调次数略多（每块卡多一次 0 → 非零的临界回调），可忽略。
 *
 * §4.163 第二刀：`rootMargin` 从 `0px 0px -6% 0px` 改成 `0px`。
 * 上面的 threshold 修好之后还剩一条更隐蔽的死带：观察者的 root 是**视口**
 * （没有显式传 root，所以不是那个 `overflow-y-auto` 滚动盒），`-6%` 缩的
 * 是视口底边——860 高窗口缩掉 51.6px，rootBounds 底部落在 808，而滚动盒
 * 底边在 832（标题栏 44 + 主区 816，底部还留 28px 内边距）。于是滚动盒里
 * 808~832 这 24px 条带内的内容是**看得见的**，但判定上是「在 rootBounds
 * 之外」。以前 threshold 0.01 时这段是彻底不可见；现在 threshold 0 也只是
 * 把死带从「整块卡」缩小到「底部 24px 条带」，卡刚从底下探进来那 24px 里
 * 仍然是 opacity 0。
 * 直接去掉内缩：`rootMargin: '0px'`，rootBounds 就是整个视口（860），
 * 完整包住滚动盒（44~832），一条死带都不剩。原来 `-6%` 唯一的用处是
 * 「刚露头 1~2px 先不启动，等进来一点再演」，但卡本身带着
 * `translate: 0 10px` 的起手位，淡入时天然有 10px 的下沉感，不需要再靠
 * rootMargin 拖延；而且拖延会让「卡片从底部升起」的节奏断掉。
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
      // threshold 0 + rootMargin 0 —— 只要有 1px 交叠就算进了视口（§4.163）
      { threshold: 0, rootMargin: '0px' },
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

    /* §4.159 合成层「按需持有」。
       `will-change: transform` 写在 `.fx-tilt` 上就是让浏览器把它提升成独立
       合成层并常驻显存 —— 只有指针真的在算倾斜/磁吸的那几百毫秒才有意义。
       旧写法在 mount 时就写死，实测 960×620 首页 14 张卡里 **10 张的
       will-change 挂在视口外**、合计 1.03 MPx 的合成层谁也看不见，
       纯烧显存（首屏显存吃紧时还会把更该留下的层挤掉）。
       现在改成：指针进来（写第一帧 transform 之前）才举牌，离开后等
       320ms 的归位过渡跑完再归还。只有聚光灯/视差的卡压根不需要这层
       （它们只改 CSS 变量，不动 `.fx-tilt` 的 transform），一次都不举。 */
    const dynamics = hasTilt || hasMag;
    let wcHeld = false;
    let wcTimer = 0;
    const holdLayer = () => {
      if (!dynamics) return;
      if (wcTimer) {
        clearTimeout(wcTimer);
        wcTimer = 0;
      }
      if (wcHeld) return;
      wcHeld = true;
      body.style.willChange = 'transform';
    };
    const releaseLayer = (ms: number) => {
      if (!dynamics) return;
      if (wcTimer) clearTimeout(wcTimer);
      wcTimer = window.setTimeout(() => {
        wcTimer = 0;
        wcHeld = false;
        body.style.willChange = '';
        /* 归位过渡（320ms）早已跑完，此时 transform 就是这个层的介质值
           `perspective(1200px) rotateX(0) rotateY(0)` —— 视觉上和 `none` 一模一样，
           但它仍然是个 3D transform，浏览器照样给这层单独合成。
           光摘 will-change 只是「不再主动举牌」，把 transform 一起清掉才是
           真正把这层还给主线程（§4.157 / §4.158 的 `will-change: auto` 同理）。
           清之前先把时间轴归零，否则又会白跑一条「identity → none」的过渡；
           `easing` 标志也一起归 false，否则下一次离开时 `setEasing(true)`
           会因为「已经是 true」直接 return，把那条 320ms 归位动画吃掉。
           这里不判 `wcHeld`：pointerdown / pointercancel 会在没举牌的情况下
           也排一次 apply（写出全 0 的 transform），那条残留同样要清掉。 */
        body.style.setProperty('--fx-tilt-time', '0ms');
        easing = false;
        /* 先把还挂在队列里的那一帧取消掉。窗口在一段时间内是节流的（实测 3 帧/秒），
           rAF 回调可能比这个 340ms 定时器还晚到 —— 那时候它会再把
           `perspective(...) rotateX(0)` 写回去，白清一场。 */
        if (raf) {
          cancelAnimationFrame(raf);
          raf = 0;
        }
        body.style.transform = '';
      }, ms);
    };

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
      if (dynamics) holdLayer();
      schedule();
    };

    const reset = () => {
      tx = 0;
      ty = 0;
      mx = 0;
      my = 0;
      setEasing(true);
      schedule();
      /* 归位过渡 320ms（--fx-tilt-time 离场值），跑完再把这层还回去；
         留 20ms 余量，避免在最后一帧前把层收走导致那一帧掉到主线程重绘。 */
      releaseLayer(340);
    };

    el.style.setProperty('--fx-x', '50%');
    el.style.setProperty('--fx-y', '50%');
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
      if (wcTimer) clearTimeout(wcTimer);
      body.style.transform = '';
      body.style.willChange = '';
      body.style.removeProperty('--fx-tilt-time');
    };
  }, [hasMag, hasTilt, spotOn, off]);

  // 视差：找最近的可滚动祖先，滚动时只改一个变量（§4.175：走共享 rAF 批量读后统一写）
  useEffect(() => {
    const el = root.current;
    if (!el || !hasParallax) return;
    let parent = el.parentElement;
    while (parent && parent !== document.body) {
      const oy = getComputedStyle(parent).overflowY;
      if (oy === 'auto' || oy === 'scroll') break;
      parent = parent.parentElement;
    }
    if (!parent || parent === document.body) return;

    const node = parent as HTMLElement;
    pyAttach(el, node);
    return () => pyDetach(el);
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
