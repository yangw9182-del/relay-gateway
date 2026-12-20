import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import {
  Blocks,
  CalendarCheck,
  Cpu,
  ExternalLink,
  FolderOpen,
  Globe,
  History,
  KeyRound,
  Layers,
  LayoutDashboard,
  ListOrdered,
  Palette,
  Plug,
  Server,
  SlidersHorizontal,
  Users,
} from 'lucide-react';
import { isTauri, openConfigDir, openExternalUrl } from '../lib/api';
import { fmtCompact, fmtDur } from '../lib/format';
import { resolveTheme, type ThemeId } from '../lib/themes';
import { APP_VERSION_LABEL } from '../lib/version';
import { VIEW_TITLE } from '../lib/views';
import type { StatsResponse, ViewKey } from '../types';

interface SidebarProps {
  view: ViewKey;
  onSelect: (v: ViewKey) => void;
  stats: StatsResponse | null;
  listen: string;
  themeId: ThemeId;
  onCycleTheme: () => void;
}

const GROUPS: {
  title: string;
  items: { key: ViewKey; icon: typeof LayoutDashboard; badge?: (s: StatsResponse) => string }[];
}[] = [
  {
    title: '控制中心',
    items: [
      { key: 'overview', icon: LayoutDashboard },
      { key: 'groups', icon: Server, badge: (s) => fmtCompact(s.totals?.groups_alive || 0) },
      { key: 'accounts', icon: Users, badge: (s) => fmtCompact(s.totals?.accounts || 0) },
      { key: 'subscriptions', icon: KeyRound },
      { key: 'clients', icon: Plug },
      { key: 'models', icon: Cpu, badge: (s) => fmtCompact(s.totals?.models || 0) },
      {
        key: 'logs',
        icon: ListOrdered,
        badge: (s) => fmtCompact((s.req?.ok || 0) + (s.req?.fail || 0)),
      },
      { key: 'callhistory', icon: History },
    ],
  },
  {
    title: '资源与签到',
    items: [
      {
        key: 'checkin',
        icon: CalendarCheck,
        badge: (s) => (s.checkin?.running ? '执行中' : fmtCompact(s.checkin?.ok_today || 0)),
      },
      { key: 'pool', icon: Globe, badge: (s) => fmtCompact(s.pool?.alive || 0) },
      { key: 'ecosystem', icon: Layers },
      { key: 'plugins', icon: Blocks },
    ],
  },
  {
    title: '系统',
    items: [{ key: 'settings', icon: SlidersHorizontal }],
  },
];

export function Sidebar({ view, onSelect, stats, listen, themeId, onCycleTheme }: SidebarProps) {
  const themeDef = resolveTheme(themeId);
  const effectiveListen = stats?.settings?.listen || listen || '127.0.0.1:8788';

  /**
   * §4.89：导航自身可滚动，但激活项可能滚出视口。
   *
   * 侧栏 12 个入口自然高度 609px，而导航区在 620 高的最小窗口里只有 425px ——
   * 「签到中心 / 代理出口池 / 生态与账本 / 设置与调试」四项被压在折叠线以下。
   * 用命令面板（Ctrl+K）或全局搜索跳过去之后，高亮的那一项完全看不见，
   * 用户以为没选中。这里在 view 变化时把激活项滚进导航视口（nearest：已经
   * 可见时不动，避免每次切换都抖动整列）。
   */
  const activeRef = useRef<HTMLButtonElement | null>(null);
  useEffect(() => {
    activeRef.current?.scrollIntoView({ block: 'nearest' });
  }, [view]);

  /**
   * §4.125 激活态滑块。
   *
   * 原来每个导航项自己挂 `bg-sky-500/[0.09]` + 左侧 3px 竖条，切页时是
   * 「上一项的高亮瞬间消失、下一项瞬间出现」—— 和 §4.123 修的分段控件
   * 是同一类问题：全站最常点的控件，切换时没有位移，眼睛抓不住「落到哪一项」。
   * 侧栏 12 个入口高度本来就一致（36px），正是最适合做滑块的地方。
   *
   * 做法与 `.rg-seg-thumb` 相同：一块绝对定位的 span 躺在所有按钮之下，
   * 用 `translateY + height` 跟着激活项走，只动 transform（不触发重排）。
   * 测量的是「按钮相对 wrapper」的偏移，所以导航自身滚动时滑块跟着内容走，
   * 不需要额外同步 scrollTop。
   *
   * 首帧不补间：首次量完先用 `pillReady=false` 渲染，下一帧才打开 transition，
   * 否则刚进应用时滑块会从 y=0 一路滑到当前项，像被谁拖了一下。
   */
  const navInnerRef = useRef<HTMLDivElement | null>(null);
  const [pill, setPill] = useState<{ y: number; h: number } | null>(null);
  const [pillReady, setPillReady] = useState(false);

  useLayoutEffect(() => {
    const btn = activeRef.current;
    const wrap = navInnerRef.current;
    if (!btn || !wrap) return;
    const b = btn.getBoundingClientRect();
    const w = wrap.getBoundingClientRect();
    setPill({ y: b.top - w.top, h: b.height });
    if (!pillReady) {
      // 首帧定位完成后再开过渡，下一帧才允许滑动。
      const id = window.requestAnimationFrame(() => setPillReady(true));
      return () => window.cancelAnimationFrame(id);
    }
  }, [view, pillReady]);

  /**
   * §4.214 侧栏导航的「下面还有」提示。
   *
   * 12 个入口 + 3 个分组标题实测内容高 609px，而 871×678 窗口里导航滚动区只有
   * 483px（620 高的最小窗口只有 425px）—— 差的 126px 是硬缺口：36px 行高已经
   * 是全站按钮基线，再压就破坏一致性，滚动本身消不掉。
   *
   * 真正的问题是滚动**没有任何可见提示**：最后一行「生态与账本」正好被裁掉上
   * 半截，右侧滚动条只有 9px 宽、还是淡灰，用户读到的是「界面切坏了」而不是
   * 「下面还有两项」。这也是「像搭积木 / 看着别扭」的直接来源之一。
   *
   * 做法：给导航滚动容器加一条上下渐隐的 `mask-image`，**只在那个方向真的还
   * 有内容时**才出现 —— 滚到顶不遮上面，滚到底不遮下面，12 个入口装得下时整条
   * 遮罩都不挂。遮罩跟滚动位置即时切换、没有过渡：它是布局提示不是动效，加过渡
   * 反而会在拖动滚动条时闪一下。
   *
   * 为什么不用 `animation-timeline: scroll()`：§4.139 已在首页栅格上验证过这套
   * 时间轴在本项目里不触发（四次采样 progress 恒为 1），不能依赖。
   * 为什么不用两片绝对定位的渐变：它们得挂到 `<aside>` 上并手工算导航区上下沿，
   * 而导航高度是 flex 分配的、窗口一变就得重算；`mask` 直接以滚动视口为目标，
   * 天然跟随尺寸变化，也不用改 DOM 结构。
   */
  const navRef = useRef<HTMLElement | null>(null);
  const [navEdge, setNavEdge] = useState<{ up: boolean; down: boolean }>({ up: false, down: false });

  useEffect(() => {
    const nav = navRef.current;
    if (!nav) return;
    let raf = 0;
    const measure = () => {
      raf = 0;
      const up = nav.scrollTop > 1;
      const down = nav.scrollTop + nav.clientHeight < nav.scrollHeight - 1;
      setNavEdge((prev) => (prev.up === up && prev.down === down ? prev : { up, down }));
    };
    const schedule = () => {
      if (!raf) raf = window.requestAnimationFrame(measure);
    };
    measure();
    nav.addEventListener('scroll', schedule, { passive: true });
    /* 内容高度会随徽标数字、分组增减变化；窗口高度变化会改 clientHeight。
       两个都观察，避免只在初始渲染时算一次。 */
    const ro = new ResizeObserver(schedule);
    ro.observe(nav);
    const inner = nav.firstElementChild;
    if (inner) ro.observe(inner);
    return () => {
      nav.removeEventListener('scroll', schedule);
      ro.disconnect();
      if (raf) window.cancelAnimationFrame(raf);
    };
  }, []);

  const NAV_FADE = 26;
  const navMask = navEdge.up
    ? navEdge.down
      ? `linear-gradient(to bottom, transparent 0, #000 ${NAV_FADE}px, #000 calc(100% - ${NAV_FADE}px), transparent 100%)`
      : `linear-gradient(to bottom, transparent 0, #000 ${NAV_FADE}px)`
    : navEdge.down
      ? `linear-gradient(to bottom, #000 calc(100% - ${NAV_FADE}px), transparent 100%)`
      : undefined;

  return (
    <aside className="flex w-[224px] shrink-0 flex-col border-r border-hairline/80 bg-sidebar/95 backdrop-blur-xl">
      {/* §4.217：滚动条的 9px 槽位必须三条容器一致。
          实测：`gutter: auto` 且不溢出时 clientWidth 223、导航项 199.2；
          一旦溢出（当前 scrollHeight 609 / clientHeight 483）就变成
          214 / 190.4 —— 也就是说内容宽会在「刚好装得下」与「装不下」之间
          跳 8.8px。主内容与 `.rg-fill-body` 都已经用 `stable`，这里补齐后
          三者恒预留 9px，内容宽度不再随滚动条有无而跳动。
          注意：`stable` 是「恒预留」，所以导航项恒为 190.4，而不是 199.2
          —— 侧栏本来就一直溢出，视觉与改动前完全一致，只是不再可能跳。 */}
      <nav
        ref={navRef}
        className="flex-1 overflow-y-auto px-3 pb-3 pt-4 [scrollbar-gutter:stable]"
        aria-label="主导航"
        style={navMask ? { maskImage: navMask, WebkitMaskImage: navMask } : undefined}
      >
        <div ref={navInnerRef} className="relative">
          {/* §4.125 激活态滑块：一块躺在所有按钮之下的绝对定位色块，跟着激活项滑动。
              首帧 pillReady=false，不含 transition，避免初次挂载时从顶部滑下来。 */}
          {pill && (
            <span
              aria-hidden
              className={`rg-pill pointer-events-none absolute left-0 top-0 w-full rounded-[10px] bg-sky-500/[0.09] ring-1 ring-inset ring-sky-500/25 dark:bg-sky-400/[0.14] dark:ring-sky-400/25 ${
                pillReady ? 'transition-[transform,height] duration-300 ease-out' : ''
              }`}
              style={{ transform: `translateY(${pill.y}px)`, height: pill.h }}
            >
              {/* 左侧 3px 竖条画在滑块内部，所以它跟着一起滑 —— 原来它挂在
                  每个按钮里，切换时是「消失 / 出现」而不是移动。 */}
              <span className="absolute bottom-2 left-0 top-2 w-[3px] rounded-r-full bg-sky-400" />
            </span>
          )}
          {GROUPS.map((grp, gi) => (
            /* §4.136 三个分组原来只是裸 `<div>` + 一行小字标题，读屏从「主导航」一路念
               下去，听不出「控制中心」到「资源与签到」的换区。`role="group"` +
               `aria-labelledby` 指向那行标题，读屏会念「控制中心 分组」。 */
            <div
              key={grp.title}
              className="mb-4"
              role="group"
              aria-labelledby={`rg-navgrp-${gi}`}
            >
            {/* §4.74 分组标题前加一条 2px 短竖线：三个分组之间原来只靠 8px 的行间距区分，
                滚动时标题会淡进淡出，眼睛抓不住「换区」这个事件。竖线与激活态的左竖条
                同色系但更淡，形成一套「区块—条目」两级标记。 */}
            <div
              id={`rg-navgrp-${gi}`}
              /* §4.171：本行原为 `text-muted/80`。分组标题是 10.5px 小字，属于正文
                 阈值 4.5:1 的范畴，而 muted 加了 0.8 透明度之后在四个浅色主题里
                 全部掉到线下 —— 侧栏底色上实测 porcelain 3.67 / graphite 3.47 /
                 sakura 3.79 / sand 3.70（深色主题因为 muted 本身就亮，仍有 5.1+）。
                 去掉 /80 用满档 muted：5.69 / 5.16 / 5.87 / 5.69，四主题全部过线，
                 深色主题升到 7.1~7.5 也不刺眼。折中的 /90 不行 —— graphite 只有
                 4.19，仍不合格。组成上的区分不靠降低透明度：这行还留着 font-semibold
                 + uppercase + tracking-wider + 前置 2px 竖线，层级并不会糊。 */
              className="relative px-2.5 pb-1.5 pl-[11px] text-[10.5px] font-semibold uppercase tracking-wider text-muted"
            >
              <span
                aria-hidden
                className="absolute left-0 top-[3px] h-[9px] w-[2px] rounded-full bg-sky-500/35 dark:bg-sky-400/35"
              />
              {grp.title}
            </div>
            <div className="space-y-1">
              {grp.items.map((it) => {
                const Icon = it.icon;
                const active = view === it.key;
                const badge = stats && it.badge ? it.badge(stats) : '';
                return (
                  <button
                    key={it.key}
                    ref={active ? activeRef : undefined}
                    type="button"
                    onClick={() => onSelect(it.key)}
                    /* §4.136 激活项原来只有视觉色块 + 滑块，读屏听不出「你在哪一页」。
                       aria-current="page" 是导航里表达「当前项」的标准属性。 */
                    aria-current={active ? 'page' : undefined}
                    /* §4.152：`active:scale-[0.985]` 一直在写，但 transition 列表里没有
                       transform —— 按下去是硬跳一下。加上 transform 后 150ms 缓落。 */
                    className={`group relative flex h-[36px] w-full items-center gap-2.5 rounded-[10px] px-2.5 text-left text-[13px] transition-[color,background-color,transform] duration-150 active:scale-[0.985] ${
                      active
                        ? 'font-semibold text-ink dark:text-white'
                        : 'font-medium text-muted hover:bg-black/[0.04] hover:text-ink dark:hover:bg-white/[0.05]'
                    }`}
                  >
                    <Icon
                      size={16}
                      strokeWidth={active ? 2.1 : 1.8}
                      className={`shrink-0 transition-[color,background-color,border-color,opacity,box-shadow,transform] ${active ? 'text-sky-500 dark:text-sky-400' : 'opacity-80 group-hover:opacity-100'}`}
                    />
                    <span className="flex-1 truncate">{VIEW_TITLE[it.key]}</span>
                    {badge !== '' && (
                      <span
                        className={`tabular-nums rounded-full px-1.5 py-0.5 text-[10.5px] font-medium ${
                          active
                            ? 'bg-sky-500/15 text-sky-700 dark:bg-sky-400/20 dark:text-sky-200'
                            : 'bg-elevated text-muted'
                        }`}
                      >
                        {badge}
                      </span>
                    )}
                  </button>
                );
              })}
            </div>
          </div>
          ))}
        </div>
      </nav>

      {/* Bottom Engine Telemetry Card + Quick Theme / Console Actions */}
      <div className="space-y-2 border-t border-hairline/75 p-3">
        <div
          className={`rg-tele relative overflow-hidden rounded-xl border border-hairline/75 bg-elevated/70 px-3 py-2.5 text-[11.5px] ${
            stats ? '' : 'rg-tele-off'
          }`}
        >
          <div className="mb-1.5 flex items-center justify-between">
            <span className="inline-flex items-center gap-1.5 font-semibold text-ink">
              <span
                className={`h-2 w-2 rounded-full ${
                  stats
                    ? 'bg-emerald-500 shadow-[0_0_0_2px_rgba(16,185,129,0.2)]'
                    : 'animate-pulse bg-amber-500 shadow-[0_0_0_2px_rgba(245,158,11,0.2)]'
                }`}
              />
              {stats ? 'Rust 引擎在线' : '连接内核中…'}
            </span>
            <span className="font-mono text-[10.5px] text-muted">{APP_VERSION_LABEL}</span>
          </div>
          <div className="flex items-center justify-between py-0.5 text-muted">
            <span>监听地址</span>
            <span className="font-mono font-medium text-ink">{effectiveListen}</span>
          </div>
          <div className="flex items-center justify-between py-0.5 text-muted">
            <span>连续运行</span>
            <span className="tabular-nums font-medium text-ink">{fmtDur(stats?.uptime_ms)}</span>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-1.5">
          <button
            type="button"
            onClick={onCycleTheme}
            title="切换外观主题"
            /* §4.151：原来写的是 `transition-transform`，但 hover 改的是
               `bg-elevated` 与 `text-ink` —— 两个颜色属性都不在
               transition-property 里，0.15s 全用在了 `active:scale` 上。
               结果：按下有缩放、悬停却硬切背景色。改成显式列全颜色。 */
            className="flex items-center justify-center gap-1.5 rounded-lg border border-hairline/75 bg-surface px-2 py-1.5 text-[11.5px] font-medium text-muted transition-[color,background-color,border-color,transform] duration-150 hover:bg-elevated hover:text-ink active:scale-[0.97]"
          >
            <Palette size={12.5} />
            <span className="truncate">{themeDef.name}</span>
          </button>
          <button
            type="button"
            onClick={() =>
              isTauri()
                ? void openConfigDir()
                : void openExternalUrl(`http://${effectiveListen}`)
            }
            title={isTauri() ? '打开配置所在目录' : '在默认浏览器打开网页台'}
            /* §4.151：同上一颗，`transition-transform` 管不到 hover 的
               `bg-elevated` / `text-ink`。 */
            className="flex items-center justify-center gap-1.5 rounded-lg border border-hairline/75 bg-surface px-2 py-1.5 text-[11.5px] font-medium text-muted transition-[color,background-color,border-color,transform] duration-150 hover:bg-elevated hover:text-ink active:scale-[0.97]"
          >
            {isTauri() ? <FolderOpen size={12.5} /> : <ExternalLink size={12.5} />}
            <span>{isTauri() ? '配置目录' : '网页端'}</span>
          </button>
        </div>
      </div>
    </aside>
  );
}
