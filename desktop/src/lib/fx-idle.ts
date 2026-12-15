/**
 * §4.153 视口外的卡停止「呼吸」。
 *
 * 首页 14 块积木的呼吸环挂在 `.fx-body::after`，其余 11 页的挂在
 * `.apple-card::after` —— 两边都是 `animation: rgCardBreath 10s infinite` +
 * `will-change: opacity`。也就是说每张卡都被提升成一个独立合成层，合成器
 * 每帧都要为它算一次透明度。
 *
 * 实测（probe，1340×860，滚到顶部）：首页 21 条无限动画里有 **10 条**是
 * 完全在视口下方的卡的呼吸环；设置与调试页 12 条里有 **7 条**同样在视口外；
 * 签到中心 1 条。这些层一个像素都没进过屏幕，却照样占着合成层显存、照样
 * 参与每帧的合成。
 *
 * 做法：一个 IntersectionObserver 盯着所有会呼吸的盒子（`.fx-body` /
 * `.apple-card`），出视口就写上 `data-fx-idle='1'`，CSS 侧 `paused` +
 * 把 `will-change` 还回去；回到视口摘掉属性，继续呼吸。
 *
 * 为什么用 `rootMargin: 0px 0px 120px 0px`（上下各留 120px 余量）：
 * 完全贴边才恢复会让「滚回来的那一瞬间」看到环从冻住的一帧跳起来；
 * 提前 120px 恢复，等它真的进屏幕时已经在正常呼吸了。
 *
 * 为什么不直接在 CSS 里写：CSS 没有「元素是否在视口内」这个条件
 * （`animation-timeline: view()` 在这里不可用 —— 栅格项是 absolute +
 * transform 摆位的，§4.139 实测那个时间轴算不出正确几何）。
 *
 * 功耗约束：只在 `data-fx='on'` 且非减少动效时安装；省电 / 关动效 / 减少动效
 * 四态下环本身已经被 CSS 摘掉，这里不再挂观察者。
 */

const ATTR = 'data-fx-idle';

function fxQuiet(): boolean {
  const el = document.documentElement;
  if (el.dataset.fx === 'off') return true;
  if (el.dataset.powerSave === '1') return true;
  if (el.dataset.reduceMotion === '1') return true;
  return !!window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
}

export function installFxIdle(root: HTMLElement | null): () => void {
  if (!root) return () => {};
  if (typeof IntersectionObserver === 'undefined') return () => {};
  if (fxQuiet()) return () => {};

  const io = new IntersectionObserver(
    (entries) => {
      for (const e of entries) {
        if (e.isIntersecting) e.target.removeAttribute(ATTR);
        else e.target.setAttribute(ATTR, '1');
      }
    },
    {
      root,
      // 提前 120px 恢复：进屏那一刻已经在呼吸，不会看到冻住的一帧
      rootMargin: '0px 0px 120px 0px',
    }
  );

  const seen = new WeakSet<Element>();
  const scan = () => {
    /* 只盯真正在呼吸的盒子：`.fx-body`（首页）与「不在 FxCard 里、也不是卡内卡」的
       `.apple-card`（其余 11 页）。和 index.css 里基础规则的选择器保持一致 ——
       多标一堆不呼吸的节点虽然无害，但会让 `data-fx-idle` 的计数失去意义。 */
    root
      .querySelectorAll<HTMLElement>(
        '.fx-body, .apple-card:not(.fx-layer *):not(:where(.apple-card .apple-card))'
      )
      .forEach((el) => {
        if (seen.has(el)) return;
        seen.add(el);
        io.observe(el);
      });
  };
  scan();

  /* 换页时整棵子树会重建（`key={view}`），必须重新扫描。
     用 rAF 合并：一次换页会连续插入几十个节点，逐个回调里扫一遍太浪费。 */
  let raf = 0;
  const mo = new MutationObserver(() => {
    if (raf) return;
    raf = requestAnimationFrame(() => {
      raf = 0;
      scan();
    });
  });
  mo.observe(root, { childList: true, subtree: true });

  return () => {
    io.disconnect();
    mo.disconnect();
    if (raf) cancelAnimationFrame(raf);
    // 卸载时把所有标记清掉，避免下次装回来时这些卡一直冻着
    root.querySelectorAll('[' + ATTR + ']').forEach((el) => el.removeAttribute(ATTR));
  };
}
