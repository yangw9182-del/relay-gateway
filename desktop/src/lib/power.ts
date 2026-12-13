/**
 * 统一轮询调度器（功耗）。
 *
 * 退出前的老实现是每个页面各写一份 `setInterval(fn, N)`，只在回调里判
 * `document.hidden`。这样有三个浪费点：
 *
 * 1. **窗口失焦但仍然可见**（用户切去浏览器/编辑器，面板还摆在旁边）时，
 *    仍然按全速跑。这时候没人看数字，3s 一次唤醒纯属白烧。
 * 2. **窗口最小化**时 timer 仍在跑（Chromium 会把后台 timer 节流到 1/分钟，
 *    但每次仍要唤醒一次 JS 和一次 NetworkService）。
 * 3. **回到前台**要等下一个整拍才刷新，用户看到的是最长 N 秒前的旧数字。
 *
 * 这个调度器把三件事一起解决：
 *
 * | 状态 | 间隔 |
 * |---|---|
 * | 可见 + 有焦点 | `baseMs`（各页面原本的节奏） |
 * | 可见 + 无焦点 | `min(max(baseMs*3, 3000), 30000)` —— 降频但不失效 |
 * | 隐藏 / 最小化 | `max(baseMs*6, 20000)` —— 只是保活，不再拉数据 |
 *
 * 另外监听 `visibilitychange` 与 `focus`，回前台时先清掉待触发的那一拍、
 * 立刻补一次、再从新的一拍开始计时，避免「刚回来就先等 10s」。
 *
 * 刻意不用 `setInterval`：需要按当前焦点状态改下一拍的长度，只有
 * 一拍接一拍的 `setTimeout` 能做到；也顺带避免了「异步回调还没返回，
 * 下一拍已经开始」的重叠请求。
 */
export function startPolling(fn: () => void, baseMs: number): () => void {
  if (typeof window === 'undefined') return () => {};
  const base = Math.max(1000, Math.round(baseMs));
  let stopped = false;
  let timer: number | null = null;

  const focused = () => (document.hasFocus ? document.hasFocus() : true);

  const delayFor = () => {
    if (document.hidden) return Math.max(base * 6, 20_000);
    if (!focused()) return Math.min(Math.max(base * 3, 3_000), 30_000);
    return base;
  };

  /** 上次真正调 `fn()` 的时刻，用于 `wake()` 的去抖（见下）。 */
  let lastRunAt = 0;

  const run = () => {
    lastRunAt = Date.now();
    try {
      fn();
    } catch {
      /* 单拍失败不影响排下一拍；错误态由调用方自己维护 */
    }
  };

  const schedule = () => {
    if (stopped) return;
    timer = window.setTimeout(() => {
      timer = null;
      if (stopped) return;
      // 隐藏期间只保活不拉数据：省掉一次网络请求与一次渲染
      if (!document.hidden) run();
      schedule();
    }, delayFor());
  };

  /**
   * 回到前台：立刻补一次，并重置节奏（否则会先等完上一拍的剩余时间）。
   *
   * **必须去抖**：页面从最小化恢复时，浏览器会在同一轮里先后派发
   * `visibilitychange` 与 `focus`（有时还紧跟一次 `pageshow`），
   * 三个监听各补一次就是 3 个并发请求打同一个接口。
   * 400ms 窗口足够把这一批合并成一次，又短到用户察觉不出延迟
   * （正常人从「切回窗口」到「看清数字」远大于 400ms）。
   */
  const wake = () => {
    if (stopped || document.hidden) return;
    if (timer !== null) {
      window.clearTimeout(timer);
      timer = null;
    }
    if (Date.now() - lastRunAt > 400) run();
    schedule();
  };

  document.addEventListener('visibilitychange', wake);
  window.addEventListener('focus', wake);
  schedule();

  return () => {
    stopped = true;
    if (timer !== null) window.clearTimeout(timer);
    timer = null;
    document.removeEventListener('visibilitychange', wake);
    window.removeEventListener('focus', wake);
  };
}
