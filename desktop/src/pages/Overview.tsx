import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Copy, LayoutGrid, Lock, Plus, RotateCcw, Sparkles, Unlock, X } from 'lucide-react';
import 'react-grid-layout/css/styles.css';
import 'react-resizable/css/styles.css';
import { ResponsiveGridLayout, useContainerWidth, type Layout, type LayoutItem } from 'react-grid-layout';
import { api, isTauri, switchConfigFile } from '../lib/api';
import {
  BREAKPOINTS,
  COLS,
  GRID_MARGIN,
  MODULES,
  MODULE_MAP,
  PRESETS,
  ROW_HEIGHT,
  addInstance,
  applyPreset,
  duplicateInstance,
  loadDashboard,
  neededDeps,
  removeInstance,
  resetDashboard,
  saveDashboard,
  type DashboardState,
  type Layouts,
  type ModuleId,
  type ModuleInstance,
  type PresetId,
} from '../lib/dashboard';
import { copyViewMode, dropViewMode, resetViewModes } from '../lib/view-mode';
import type { CheckinStatusResponse, GroupRow, SeriesBucket, StatsResponse, ViewKey } from '../types';
import { HeroModule } from '../components/overview/HeroModule';
import { KpiModule } from '../components/overview/KpiModule';
import { TrafficModule, TiersModule } from '../components/overview/TrafficModule';
import { HealthModule } from '../components/overview/HealthModule';
import { HotModule } from '../components/overview/HotModule';
import { CallsModule } from '../components/overview/CallsModule';
import { ConnectModule } from '../components/overview/ConnectModule';
import { OpsModule } from '../components/overview/OpsModule';
import {
  CheckinCalModule,
  CostModule,
  FailRankModule,
  FreeQuotaModule,
  ModelRankModule,
} from '../components/overview/ExtraModules';
import { InstanceScope } from '../components/overview/InstanceContext';
import { FxCard } from '../components/overview/FxCard';
import { FxPicker } from '../components/overview/FxPicker';
import { resolveFx, type FxId } from '../lib/motion';
import { startPolling } from '../lib/power';
import { useMotion } from '../lib/use-motion';
import type { ActionKind, OverviewCtx, SeriesWin } from '../components/overview/shared';

/**
 * 栅格固定使用的断点。
 *
 * `ResponsiveGridLayout` 默认会按容器宽度在 lg/md/sm/xs 之间自动切换，每个断点
 * 各存一份独立布局。但本项目的 `COLS` 四个断点全是 12 —— 也就是「窄了也不重新
 * 排」，四份布局在视觉上完全是同一套栅格。于是自动切换只剩下副作用：
 *
 * - 用户在当前宽度把某块卡片调大/挪好，写进的是当前命中的那一份；
 * - 窗口宽度跨过 1200 / 980 / 700 任一条线，RGL 立刻改用另一份从没被调过的布局，
 *   卡片尺寸和位置成片跳回去 —— 这正是「有些模块缩小放大，看着很别扭」的来源。
 *
 * 所以这里把断点钉死在 `lg`，四个断点共用 `dashboard.ts` 里统一过的那一份布局，
 * 容器宽度变化只影响 `colW`（像素），不再影响布局本身。
 */
const FIXED_BP = 'lg';

/** 注入 RGL 自身样式已在模块顶层 import；这里只补几个本项目需要的微调 */
function useGridStyles() {
  useEffect(() => {
    const id = 'rg-grid-tweaks';
    if (document.getElementById(id)) return;
    const style = document.createElement('style');
    style.id = id;
    style.textContent = `
/* —— 极窄窗口的下界 ——
   12 栅格 + 每块固定 w 的布局，在窗口宽度低于某个值之后只有两种结果：
   要么卡片内容顶破边界，要么整张网格横向滚动。本项目的默认布局最小块是 w=4，
   min-width 440px 时 colW = (440 - 11*12)/12 = 25.67，w=4 卡宽 138.7px —— 正好能
   容下模块头部（标题 + 操作区）和 HotModule 那一行；420px 时卡宽 132px 就差一点，
   340/300 只有 105px 必然把 chevron / Pill 顶出卡片。

   实测（父容器允许 420/340/300 三档）：min-width 取 0 时 340/300 各有 2 块越界，
   取 360 或 400 仍在某个宽度窗口漏出，只有 440 让三档全部干净。
   父链上最近的一层是 overflow-x:auto（.flex-1.overflow-y-auto），所以 440 以下
   表现为横向滚动条而不是把内容裁掉 —— 极窄窗口下这是正确的降级。 */
.rg-dash {
  min-width: 440px;
}
.react-grid-item.react-grid-placeholder {
  background: rgb(var(--c-accent) / 0.16);
  border: 1px dashed rgb(var(--c-accent) / 0.5);
  border-radius: 14px;
  opacity: 1;
}
/* RGL 默认 handle 是 20x20 透明块，只在 hover 时露出右下角小三角。
   四边四角都能缩放后，光靠三角看不见，这里补成"边缘一条细亮线 + 四角小三角"。 */
.rg-dash .react-grid-item > .react-resizable-handle {
  position: absolute;
  width: 22px;
  height: 22px;
  opacity: 0;
  transition: opacity 140ms ease;
  z-index: 5;
}
/*
 * 注意：RGL 2.4 在缩放时给网格项加的是 resizing，不是 react-resizable-resizing
 * （见 node_modules/react-grid-layout/dist/chunk-VZVKRSIW.js 的 clsx 调用）。
 * 之前这里只写 legacy 类名，于是「正在缩放」的三条规则全部落空：
 * handle 不常亮、z-index 不抬、transition 没关 —— 缩放时卡片带着 180ms 补间
 * 追鼠标，从 n/w 手柄拉时尤其像"漂"。两个类名都写上，兼容新旧版本。
 */
.rg-dash .react-grid-item:hover > .react-resizable-handle,
.rg-dash .react-grid-item.resizing > .react-resizable-handle,
.rg-dash .react-grid-item.react-resizable-resizing > .react-resizable-handle {
  opacity: 1;
}
.rg-dash .react-grid-item > .react-resizable-handle::after {
  border-right-color: rgb(var(--c-muted) / 0.55);
  border-bottom-color: rgb(var(--c-muted) / 0.55);
}
/* —— §4.149 八个手柄统一收成「12px 截面」——
   手柄是 opacity: 0 的透明盒子，只在 hover 时淡入；可它的命中区**常驻**。
   22×22 的截面意味着「离卡片任一边 22px 以内的内容全部按不到」：
   实测首页 7 处重叠，其中最要命的是核心指标卡——五张 StatCard 是 onClick
   跳到对应页面的，而最右那张的右下角正好压在 se 手柄下，点了不跳而是开始缩放。
   常用运维的两个文字按钮被 e/w 手柄吃掉 9.2×22px（文字左端与右端各一截）。

   收成 12px 截面后，重叠面积从 11.2×22 掉到 1.2×26，只剩左右各 1.2px 的
   贴边余量 —— 那一条落在 .rg-fluid-card 的 11~17px 内边距里，不压任何文字，
   也不压任何按钮。为什么是 12 而不是更大：RGL 用 margin: -10px 把 e/w/n/s
   的中点对齐到边线，12px 截面仍有 12px 的有效抓取宽度（远大于 macOS 的 8px
   窗口边），四角则是「两个方向一起拉」的便捷入口，同样 12px 够点。

   四条边的长度也跟着内容走：n/s 是 26×12、e/w 是 12×26 —— 正好把 26px 长的
   亮条完整罩住（亮条宽 3px 居中于 12px 截面里，上下各留 4.5px），既不会出现
   「看得见亮条却抓不到」的空档，也不会让截面越过亮条两端去抢内容。

   四个角（ne/nw/se/sw）同样 12×12：§4.140 当时只收了 ne/nw，因为满宽卡的
   操作区按钮在右上；但核心指标卡的 se/sw 压着 StatCard，常用运维的 e/w 压着
   两个文字按钮，都是同一类缺陷，这里一并收掉。 */
.rg-dash .react-grid-item > .react-resizable-handle-ne,
.rg-dash .react-grid-item > .react-resizable-handle-nw,
.rg-dash .react-grid-item > .react-resizable-handle-se,
.rg-dash .react-grid-item > .react-resizable-handle-sw {
  width: 12px;
  height: 12px;
}
/* 四边中点：长度贴亮条、截面 12px。
   margin 必须自己写：RGL 给 e/w 是 margin-top: -10px、给 n/s 是
   margin-left: -10px（按 20px 的默认手柄算的），12px 截面下要 -6px 才居中；
   这里用 -13px 是为了让 26px 的长度也一起居中，与亮条的 -13px 同源。 */
.rg-dash .react-grid-item > .react-resizable-handle-n,
.rg-dash .react-grid-item > .react-resizable-handle-s {
  width: 26px;
  height: 12px;
  margin-left: -13px;
}
.rg-dash .react-grid-item > .react-resizable-handle-e,
.rg-dash .react-grid-item > .react-resizable-handle-w {
  width: 12px;
  height: 26px;
  margin-top: -13px;
}
/* 四边中点的 handle 改成短亮条，避免四个角全是三角 */
.rg-dash .react-grid-item > .react-resizable-handle-n,
.rg-dash .react-grid-item > .react-resizable-handle-s,
.rg-dash .react-grid-item > .react-resizable-handle-e,
.rg-dash .react-grid-item > .react-resizable-handle-w {
  background-image: none;
}
.rg-dash .react-grid-item > .react-resizable-handle-n::after,
.rg-dash .react-grid-item > .react-resizable-handle-s::after,
.rg-dash .react-grid-item > .react-resizable-handle-e::after,
.rg-dash .react-grid-item > .react-resizable-handle-w::after {
  content: '';
  position: absolute;
  border: 0;
  border-radius: 999px;
  background: rgb(var(--c-accent) / 0.75);
}
.rg-dash .react-grid-item > .react-resizable-handle-n::after,
.rg-dash .react-grid-item > .react-resizable-handle-s::after {
  left: 50%;
  width: 26px;
  height: 3px;
  margin-left: -13px;
}
.rg-dash .react-grid-item > .react-resizable-handle-n::after { top: 3px; }
.rg-dash .react-grid-item > .react-resizable-handle-s::after { bottom: 3px; }
.rg-dash .react-grid-item > .react-resizable-handle-e::after,
.rg-dash .react-grid-item > .react-resizable-handle-w::after {
  top: 50%;
  width: 3px;
  height: 26px;
  margin-top: -13px;
}
.rg-dash .react-grid-item > .react-resizable-handle-e::after { right: 3px; }
.rg-dash .react-grid-item > .react-resizable-handle-w::after { left: 3px; }
/*
 * §4.234：四边中点的 accent 亮条从「悬停即亮」改成「只在真正缩放中才亮」。
 *
 * 实测（v0.2.130，运行概览默认 14 块）：112 个 .react-resizable-handle 的
 * 父盒子全部 opacity 0，但悬停时父盒子淡入（L115-118）会连带把 n/s/e/w
 * 四根 3x26 / 26x3 的蓝条一起点亮。鼠标在卡片间扫过时，14 张卡左右两侧
 * 共 28 根竖蓝条不停冒出来 —— 这就是「可以左右拖动的那个显示，很碍眼」。
 * 亮条本身是 ::after 伪元素，和父盒子的可见性绑在同一档上，没法只关一边。
 *
 * 修法：亮条自己再单独加一层 opacity。基态（含 hover，因为父盒子 opacity 1
 * 只负责「让手柄盒子参与可见」）是 0；只有处于 .resizing（RGL 2.4 真实类名）
 * 或 legacy .react-resizable-resizing 的那一块才变 1。缩放时仍然一眼看得出
 * 正在往哪个方向拉，松手即灭。
 * 四角 12x12 的小三角（muted / 0.55）不动：它们只在四个角，不在边中点，
 * 视觉上不像「左右拖动的把手」；命中区（§4.149 的 12px 截面）也全部不动，
 * 缩放能力不受影响，只是亮条不再平时碍眼。
 * 本段 CSS 在 TS 模板字符串里，注释中不能出现反引号。
 */
.rg-dash .react-grid-item > .react-resizable-handle-n::after,
.rg-dash .react-grid-item > .react-resizable-handle-s::after,
.rg-dash .react-grid-item > .react-resizable-handle-e::after,
.rg-dash .react-grid-item > .react-resizable-handle-w::after {
  opacity: 0;
  transition: opacity 140ms ease;
}
.rg-dash .react-grid-item.resizing > .react-resizable-handle-n::after,
.rg-dash .react-grid-item.resizing > .react-resizable-handle-s::after,
.rg-dash .react-grid-item.resizing > .react-resizable-handle-e::after,
.rg-dash .react-grid-item.resizing > .react-resizable-handle-w::after,
.rg-dash .react-grid-item.react-resizable-resizing > .react-resizable-handle-n::after,
.rg-dash .react-grid-item.react-resizable-resizing > .react-resizable-handle-s::after,
.rg-dash .react-grid-item.react-resizable-resizing > .react-resizable-handle-e::after,
.rg-dash .react-grid-item.react-resizable-resizing > .react-resizable-handle-w::after {
  opacity: 1;
}
html[data-power-save='1'] .rg-dash .react-grid-item > .react-resizable-handle-n::after,
html[data-power-save='1'] .rg-dash .react-grid-item > .react-resizable-handle-s::after,
html[data-power-save='1'] .rg-dash .react-grid-item > .react-resizable-handle-e::after,
html[data-power-save='1'] .rg-dash .react-grid-item > .react-resizable-handle-w::after,
html[data-fx='off'] .rg-dash .react-grid-item > .react-resizable-handle-n::after,
html[data-fx='off'] .rg-dash .react-grid-item > .react-resizable-handle-s::after,
html[data-fx='off'] .rg-dash .react-grid-item > .react-resizable-handle-e::after,
html[data-fx='off'] .rg-dash .react-grid-item > .react-resizable-handle-w::after {
  transition: none;
}
/*
 * 四边中点必须显式取消旋转。
 * RGL 自带样式给 n/e/s/w 各转了 45/135/225/315 度，目的是让那个 5px 小三角
 * "尖朝卡片外"。我们已经把四边中点改成了长条亮线，继承来的旋转会让 26px 的
 * 条变成斜的：实测 22x22 的手柄包围盒被转成 31x31，亮条在 45 度上斜甩出去，
 * 悬停时每张卡四周都挂着四条斜杠 —— 这正是"看着很别扭"的一部分。
 * 四角（ne/nw/se/sw）保持 RGL 的旋转不动，那里的三角本来就是这么用的。
 */
.rg-dash .react-grid-item > .react-resizable-handle-n,
.rg-dash .react-grid-item > .react-resizable-handle-s,
.rg-dash .react-grid-item > .react-resizable-handle-e,
.rg-dash .react-grid-item > .react-resizable-handle-w {
  transform: none;
}

/* 缩放尺寸气泡。
   卡片在缩放的每一帧都由 RGL 直接写死 inline width/height，可"现在缩到多大"
   却全靠肉眼估。更糟的是已经顶到最小尺寸的卡：一按下就直接到终态，鼠标再往里
   推什么也不动（连占位框都不出现），用户会以为拖拽坏了。
   这里在右上角常驻一个小气泡，缩放期间淡入并实时显示"列 x 行"，顶到最小尺寸
   时换成中性色并补一个"最小"，把"拖了没反应"变成"已经到底了"。
   数字由 onResize 回调直接写 textContent（不进 React state），缩放期间不重渲染。 */
.rg-size-bubble {
  position: absolute;
  top: 6px;
  right: 6px;
  z-index: 40;
  pointer-events: none;
  padding: 2px 7px;
  border-radius: 999px;
  font-size: 10.5px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  letter-spacing: 0.02em;
  color: rgb(var(--c-accent));
  background: rgb(var(--c-accent) / 0.12);
  border: 1px solid rgb(var(--c-accent) / 0.28);
  box-shadow: 0 2px 8px rgb(0 0 0 / 0.1);
  opacity: 0;
  transform: translate3d(0, -3px, 0);
  transition: opacity 140ms ease, transform 140ms cubic-bezier(0.22, 1, 0.36, 1);
}
.rg-dash .react-grid-item.resizing > .rg-size-bubble,
.rg-dash .react-grid-item.react-resizable-resizing > .rg-size-bubble {
  opacity: 1;
  transform: translate3d(0, 0, 0);
}
.rg-size-bubble.rg-at-min {
  color: rgb(var(--c-muted));
  background: rgb(var(--c-muted) / 0.1);
  border-color: rgb(var(--c-border) / 0.6);
}
/* 松手落位的收尾：缩放中那张卡带着重阴影和描边，一松手瞬间全消失，
   看着像"啪一下掉下来"。让阴影在 220ms 内淡出，给吸附一次收尾。
   §4.232：这条本身没错，但位置错了 —— 它必须排在下面「resizing 时
   transition: none」那段的后面，否则松手那一刻 resizing 还在，同特异性下
   后写的 none 会赢，淡出从头到尾不会发生。见下面那段的实测。 */
/* —— 省电 / 关动效时，栅格这一层的过渡全部停掉 ——
   本段 CSS 里原先只有「入场动画」做了四态守护（html[data-power-save='1']
   .rg-dash .react-grid-item { animation: none }），**transition 一个都没管**。
   于是省电模式下：缩放时右上角那个「3 × 5」气泡照样 140ms 淡入淡出、松手后
   卡片照样 220ms 淡出重阴影、邻居重排照样 180ms 补间 —— 三处全在合成线程上
   跑，正是省电模式该省掉的东西。

   为什么「减少动效」没这问题：index.css L316-357 有一条 * 加 !important 的
   全局兜底，把 transition-duration 压到 0.001ms；但它只挂在
   data-reduce-motion='1' 和系统 prefers-reduced-motion 上，省电与关动效
   这两态走的是散落的组件级 animation: none，覆盖不到 transition。

   语义上也该一致：省电是「我只要省电」的更强诉求，没道理比「减少动效」保留
   更多过渡。两者在这里收敛到同一结果。

   选择器特异性按 §4.147 的教训办（index.css L2568-2576）：基础规则
   .rg-dash .react-grid-item 是 (0,2,0)、.rg-dash .react-grid-item.rg-settled
   是 (0,3,0)、.rg-size-bubble 是 (0,1,0)，这里逐条加上 html[data-...='1']
   前缀各抬一档（(1,3,0) / (1,4,0) / (1,2,0)），不会输。
   只改时长，不改任何几何与终态：气泡该出现时还是出现（只是不再淡入淡出）、
   松手后阴影还是会消失（只是当场消失）、邻居还是会落到最终位置（只是不补间）。
   本段 CSS 在 TS 模板字符串里，注释中不能出现反引号。 */
html[data-power-save='1'] .rg-size-bubble,
html[data-fx='off'] .rg-size-bubble {
  transition: none;
}
html[data-power-save='1'] .rg-dash .react-grid-item.rg-settled,
html[data-fx='off'] .rg-dash .react-grid-item.rg-settled {
  transition: none;
}
html[data-power-save='1'] .rg-dash .react-grid-item,
html[data-fx='off'] .rg-dash .react-grid-item {
  transition: none;
}
/* §4.237：RGL 的**容器**（.react-grid-layout）自己还有一条
   transition: height 200ms ease（react-grid-layout/css/styles.css L3）。
   上面三条只覆盖了 .react-grid-item（子卡），容器高度在省电下仍会补间
   —— 实测运行概览 1 个 DIV | height | 0.2s | react-grid-layout。
   容器高度是 layout 属性，补间每帧重排整块栅格，正是省电该停的东西。 */
html[data-power-save='1'] .rg-dash .react-grid-layout,
html[data-fx='off'] .rg-dash .react-grid-layout {
  transition: none;
}
/* 悬停时把卡片抬到邻居之上：hoverLift 会向上位移 4px 并投一层大阴影，
   如果没有 z-index，下面那个兄弟节点会把阴影和位移压住。
   这条必须写在拖拽/缩放规则**之前**，让 z-index 30/31 在同样优先级下后置覆盖。 */
.rg-dash .react-grid-item:hover { z-index: 2; }

/* 拖动/缩放时给出"窗口正在被操作"的强反馈。
   同样要把 resizing（RGL 2.4 的真实类名）和 legacy 的 react-resizable-resizing
   都列出来，否则缩放中的卡片不会被抬起、也没有描边。
   注意：本段 CSS 在 TS 模板字符串里，注释中不能出现反引号。 */
.rg-dash .react-grid-item.react-draggable-dragging,
.rg-dash .react-grid-item.resizing,
.rg-dash .react-grid-item.react-resizable-resizing {
  z-index: 30;
  box-shadow: 0 12px 32px rgb(0 0 0 / 0.18);
  outline: 1px solid rgb(var(--c-accent) / 0.4);
  outline-offset: -1px;
}
.rg-dash .react-grid-item.react-draggable-dragging { z-index: 31; }
/* 邻居重排时只过渡 transform（位置），宽高立刻生效。
   RGL 默认 transition 会连 width/height 一起补间，每帧都要重新布局卡内的图表，
   卡顿时看得见；只补 transform 则又顺又便宜。
   §4.232：额外补一条 box-shadow。原来这里只有 transform，于是「松手后重阴影
   消失」这一步没有任何过渡可用 —— 无论 rg-settled 那条怎么写，最后回到基础
   规则时都是瞬断。transform 仍然只补位置，宽高不参与补间，性质没变。 */
.rg-dash .react-grid-item {
  transition:
    transform 180ms cubic-bezier(0.22, 1, 0.36, 1),
    box-shadow 220ms ease;
  container-type: inline-size;
}
/* 正在被拖/被缩的那块必须跟手，任何补间都会让它"漂"。
   RGL 2.4 用 resizing，legacy 用 react-resizable-resizing，两个都覆盖。 */
.rg-dash .react-grid-item.react-draggable-dragging,
.rg-dash .react-grid-item.resizing,
.rg-dash .react-grid-item.react-resizable-resizing {
  transition: none;
}
/* §4.232 松手落位的收尾 —— 这一条**必须**排在上面那段 transition: none 之后。
   原先它在 L256，也就是排在 resizing 之前。而 onResizeStop 里是先
   classList.add('rg-settled')、RGL 稍后才摘掉 resizing（实测：add 在
   mouseup 同帧，resizing 在 ~270ms 后被摘；rg-settled 自己 260ms 后被 setTimeout
   摘掉）。于是松手那一刻两个类同时在：两条规则特异性都是 (0,3,0)，后写的
   transition: none 赢 → 220ms 的阴影淡出一次都没播过。

   实测（逐 20ms 采样 boxShadow，v0.2.128 修前）：
     t=  1ms  resizing+settled  td 0s    rgba(0,0,0,0.18) 0 12px 32px
     t= 23ms  两个都已摘       td 0.18s none              ← 直接从 0.18 跳到 none
     t= 47..329ms              td 0.18s none              ← 没有任何中间值
   阳性对照（临时给基础规则补 box-shadow 220ms）立刻出现
   0.114 / 0.01 这类中间帧 → 证明链路与因果判断都成立。

   阴影终值仍是 0 10px 24px /0.12（比缩放中的 0 12px 32px /0.18 更轻），
   两段式：0.18 → 0.12（resizing 摘除后 220ms），再到 none（rg-settled 摘除后
   220ms），合计约 480ms，收尾有落感而不是"啪一下"。
   四态兜底 html[data-...='1'] 前缀是 (0,3,1) / (0,4,1)，仍高于本条 (0,3,0)，
   省电与关动效下依然是瞬断，不会被这条抢回来。
   注意：本段 CSS 在 TS 模板字符串里，注释中不能出现反引号。 */
.rg-dash .react-grid-item.rg-settled {
  box-shadow: 0 10px 24px rgb(0 0 0 / 0.12);
  transition:
    transform 180ms cubic-bezier(0.22, 1, 0.36, 1),
    box-shadow 220ms ease;
}
/* 卡内密度按自身宽度连续缩放：同一份内容在 232px 和 354px 之间是渐变，
   而不是在某个断点上突然从「两行大字」跳到「一行小字」。 */
.rg-dash .rg-fluid-card {
  padding: clamp(9px, 3.4cqi, 15px) clamp(11px, 4cqi, 17px);
}
/* §4.73：数值上限 23 → 26px。
   §4.84：斜率提到 11.8cqi、下限 18px、上限 33px —— 旧的 clamp(16px,7.6cqi,26px)
   在 123~280px 的卡宽里全程被 16px 下限卡住（7.6cqi 最高才 21px，而 199.5px 的卡
   算出来 15.2px < 16px），于是「大数字」和旁边 10px 的标签几乎一样大，
   五联卡看着就是五个灰底小字块 —— 这是「太普通」最直接的一处。
   新公式实测（960/1100/1200/1340/1500/1680/1920）：
   18 / 18 / 18 / 19.3 / 23.1 / 27.4 / 28.8px，
   数字与说明一律零截断，纵向余量最低仍有 2.1px。
   上限 33px 保证 2560 超宽屏不会大到压过 Hero 标题。 */
.rg-dash .rg-fluid-num {
  font-size: clamp(18px, 11.8cqi, 33px);
}
/* §4.95：小字抬一档。
   指标卡里 label 原 10px、hint 原 9.5px —— 1340 下五联卡实测这两行加起来只有
   29px 高，却承载了「这是哪个指标、现在什么状态」的全部说明；屏幕上它们比
   卡片圆角还细，读起来像装饰噪点，是「信息在但没有层次」的直接来源。
   各抬 0.5~1px 后：label clamp 下限 10.5、hint 下限 10.5（上限仍受 cqi 约束，
   宽屏不会失控）。缩到最小栅格时 cqi 项会把字号压回下限，所以窄卡不会溢出。 */
.rg-dash .rg-fluid-label {
  font-size: clamp(10.5px, 3.5cqi, 12px);
}
.rg-dash .rg-fluid-hint {
  font-size: clamp(10.5px, 3.4cqi, 11.5px);
}
/* 卡片内部那根 3px 色条：随高度收缩，避免在矮卡片里顶到边缘 */
.rg-dash .rg-fluid-bar {
  top: clamp(6px, 1.6cqi, 12px);
  bottom: clamp(6px, 1.6cqi, 12px);
}
/* 窄卡片下图标略收，给文字留出呼吸位 */
.rg-dash .rg-compact {
  gap: 0;
}
/* —— 模块头部：**固定两行**（标题行 + 操作行）——
   以前是「单行，装不下才折行」，头高由「这个模块恰好有几个按钮」决定：同样
   253px 宽的两张卡，一张 42px 一张 89px，同排卡片的正文起点相差 47px；
   209px 的卡里标题还被压成 20/85（只剩两个字）。这就是「像搭积木」的来源。

   现在标题独占第一行、操作区独占第二行，于是：
   1) 头高与内容无关，只跟卡片宽度有关（实测 440~1440px 全是 57px，同排完全对齐）；
   2) 标题拿到整卡宽度，任何宽度都不再被截；
   3) 操作区也拿到整卡宽度，文字按钮（查看全部 / 复制 cURL）不再被挤到第二行外。

   代价是每张卡的头高比「本来能单行」时多约 20px —— 但**同排对齐**比
   「有的卡省 20px、有的卡不省」重要得多，后者正是用户反复说的别扭感来源。
   装不下的按钮仍由下面几段容器查询逐级收掉，保证两行里不出现第三个行。 */
.rg-dash .rg-mhead {
  flex-wrap: wrap;
  row-gap: 4px;
  padding-top: 6px;
  padding-bottom: 6px;
  line-height: 1.25;
}
.rg-dash .rg-mhead > div:first-child {
  flex: 1 1 100%;
  min-width: 0;
}
/* 左区里「标题 + 副标题」那一层要跟着左区一起长。
   它默认是 flex: 0 1 auto，基准宽只按内容算，于是左区明明有整行宽，
   这一层也只占内容那么点，副标题拿到的可用宽比看上去小得多（实测
   「已采样 300 个配置站点 · 按响应等级汇总」拿到 196px，而左区有 600+px）。
   放开成 1 1 auto 后它吃满左区，副标题才有地方铺开。 */
.rg-dash .rg-mhead > div:first-child > div {
  flex: 1 1 auto;
  min-width: 0;
}
.rg-dash .rg-actions {
  flex: 1 1 100%;
  margin-left: 0;
  justify-content: flex-start;
  /* 操作区自己绝不换行：换行就意味着头高又跟内容挂钩了。
     装不下的那一个直接收掉（见下面的容器查询），而不是折到第三行。 */
  flex-wrap: nowrap;
  /* §4.127：这里原来是 overflow: hidden，本意是「装不下的按钮别溢出卡片」。
     但装不下的按钮是靠下面几条容器查询 display: none 收掉的，不是靠裁剪 ——
     裁剪只剩副作用：键盘 Tab 到操作区按钮时，焦点环是 outline 2px + offset 2px，
     需要 4px 余量，而按钮距操作区上下边缘只有 0px（.rg-iconbtn 24×22 正好填满
     22px 高）或 3px（切换器按钮 16px 高）。实测 Tab 到移除按钮时只能看到环的
     左右两条竖边，上下被切平 —— 一个只有「（ ）」的焦点框。
     改回 visible 后空转验证：230 ~ 1000px 共 20 档宽度、13 张卡的全部操作区按钮，
     越出卡片右边界的最坏情况是 0px，所以这层裁剪本来就无事可做。 */
  overflow: visible;
}
/* —— 通栏卡（12 栅格，实测 1157px）收回单行 ——
   两行结构是为「同排多卡对齐」付的代价：一格 12 列的通栏卡独占一行，
   没有邻居要对齐，两行只剩副作用 —— 第一行只有 73px 宽的标题，右边
   1000px 全空，第二行只有两个 24px 图标（常用运维卡），头高却仍是 55px
   （占卡高 25%）。
   阈值取 900px 而不是更低的 660px：660 会命中 669px 的五栅格卡
   （吞吐趋势 / 最近调用），而它们同排的 474px 邻居仍是两行 —— 同排头高
   不一致正是当初改两行的原因，不能又踩回去。900px 以上只有通栏卡。 */
@container (min-width: 900px) {
  .rg-dash .rg-mhead > div:first-child {
    flex: 1 1 auto;
  }
  .rg-dash .rg-actions {
    flex: 0 1 auto;
    margin-left: auto;
    justify-content: flex-end;
  }
}
/* —— §4.149 通栏卡的单行收回改成「渐变」，不是 20px 的台阶 ——
   上面那段把卡头从两行（55px）切成单行（34.8px），切换点是一条硬阈值：
   容器 897px 时头高 55、900px 时 34.8 —— 缩小卡片到 900 附近，操作区「唰」
   地跳上第一行，头高凭空矮了 20.2px 又把正文顶高 20.2px。这正是用户说的
   「有些模块缩小放大，看着很别扭」：不是不齐，而是**不连续**。

   做法：在 ≥900px 里给卡头一个随自身宽度线性下降的 min-height，
   让 55px 从 900px 起一路匀降到 1100px 的 34.8px，之后再恒定。
   滑块用 cqw（容器查询单位，= 容器宽的 1%）而不是 vw：
   卡怎么缩放都是相对**自己**的宽度算，拖边、改窗口、四断点切换都成立。

     55 - 34.8 = 20.2px 要在 900→1100（200px 宽 = 2cqw）里放完 → 每 1cqw 走 10.1px
     取整成 10：起点 900px（9cqw）时 145 - 90 = 55.0 ✓
     终点 1100px（11cqw）时 145 - 110 = 35，被 clamp 下界 34.8px 接住 ✓
     所以 min-height: clamp(34.8px, 145px - 10cqw, 55px)

   为什么 1100px 收尾：这是通栏卡（12 栅格满宽）在 1280 视口下的实测宽度，
   也是它最常待的位置；再宽上去本来就是单行，没有继续压的收益。

   align-content: center 是配套的：min-height 大于内容时，两行 flex 内容
   若按默认 flex-start 排列会全部贴顶、下面空一条；居中后是「标题行与操作区
   一起在卡头里垂直居中」，过渡过程中视觉上只看到两行逐渐靠拢，而不是先贴顶
   再跳。 */
@container (min-width: 900px) {
  .rg-dash .rg-mhead {
    min-height: clamp(34.8px, 145px - 10cqw, 55px);
    align-content: center;
  }
}
/* 窄卡里形态切换器收掉：165px 卡可用宽只有 137px，五个形态按钮最少也要 81px，
   再加两个图标按钮就排不进一行。收掉切换器的代价是「窄卡里暂时不能换形态」，
   加宽就回来，比把操作区顶成两行划算。 */
@container (max-width: 230px) {
  .rg-dash .rg-actions > .no-drag {
    display: none;
  }
}
/* —— 模块头部：字号固定（不再随 cqi 缩放）——
   两行结构下标题独占整行，任何宽度都放得下，不需要靠缩放兜底。
   早先写 clamp(12.2px, 2.6cqi, 14.2px)，反而让「同一排的卡标题字号不一样」，
   视觉上又是一层不该有的差异。 */
.rg-dash .rg-mhead h2 {
  font-size: 13px;
  letter-spacing: -0.01em;
}
.rg-dash .rg-msub {
  font-size: 10.5px;
}
/* 副标题是**行内尾随**的一段淡字（不是第二行）：它不改变头高，只占标题右侧的空。
   三档处理：>=420px 正常显示；340~419px 收掉（此时标题刚好吃满整行）；
   <340px 也收掉。之所以整块收掉而不是让它压扁标题——标题是这一块的身份，
   副标题只是补充说明；实测 304px 卡里两者并排会把「站点分级与活号分布」截掉 31px。 */
@container (max-width: 419px) {
  .rg-dash .rg-msub {
    display: none;
  }
}
/* —— 副标题能显示多少 ——
   早先写死 max-width: 45%，理由是「宽卡里两者并存时优先级保标题」。但两行
   结构下标题已经独占第一行、永远不会被副标题挤压（这也是当初改成两行的目的），
   这条 45% 上限就只剩下副作用：1320px 通栏卡的左区有 600+px 可用宽，副标题
   却只许占 45% —— 实测 8 张卡的副标题全被截：
     「已采样 300 个配置站点 · 按响应等级汇总」196→153
     「适用于 Cherry Studio / Cursor …」217→151
     「41 个免费模型 · 262 个活号可用」156→106
     「点击任意站点可打开详情抽屉」136→126 …
   现在把上限提到 62%（实测这一档能让 8 条全部完整显示，同时最长那条仍留
   38% 给标题右侧的呼吸位；标题本来就不会溢出，所以不会再出现截断连锁）。
   更窄的卡由下面 419px 那条整块收掉，不受影响。 */
.rg-dash .rg-msub {
  max-width: 62%;
}
/* 头部按钮区在窄卡里按比例收一点，给标题让出宽度 */
.rg-dash .rg-actions {
  row-gap: 4px;
}
@container (max-width: 340px) {
  .rg-dash .rg-actions {
    gap: 3px;
  }
}
/* 「全部模型 ›」这类文字跳转按钮 + 状态 Pill 在 400px 以下一起收掉。
   §4.150：这两样原先分在两档（navbtn 400、pill 380），于是一张卡从窄到宽会
   分三步「长」出按钮：361 冒出复制、381 冒出 Pill、401 冒出跳转 —— 缩放窗口时
   卡头里三次突兀地多出一块，正是用户说的「像搭积木」。现在合并成同一档：
   窄于 400 两样都不出现，一到 400 两样同时出现，只剩两次台阶（361 / 401），
   且 401 这一档实测三张卡的操作区都还有 130~180px 余量，不会挤爆。
   为什么是 400 而不是更窄：202px 宽的卡片里，视图切换器（5×24px）+ 跳转按钮 +
   复制 + 关闭 = 253px，必然把按钮顶出卡片外被裁一半。跳转本身模块标题/正文
   都能到，Pill 是状态摘要（正文里也有同样的数字），收掉都不损失功能。 */
@container (max-width: 400px) {
  .rg-dash .rg-actions > .rg-navbtn,
  .rg-dash .rg-actions > .rg-pill {
    display: none;
  }
}
/* 再窄一档时视图切换器的每个钮也缩一点（旧规则，现在主尺寸已由下面的 cqi clamp 负责，
   这里保留只为兼容非 .rg-dash 场景下的旧行为，不再写死 20px 以免覆盖 clamp） */

/* 「复制这一块」是 hover 才显形的次要操作（opacity-0 → group-hover），但它**仍然占位**：
   165px 宽的卡片里它会把操作区顶到第二行、还把「移除」按钮挤到同一个 x 上
   （header 换行 + justify-end，后出现的「移除」完全盖住复制，永远点不到）。
   窄卡里头部横向空间本来就只够「切换器 + 移除」，次要操作收掉；
   宽卡（>=360px）空间富余，hover 时照常出现。 */
@container (max-width: 360px) {
  .rg-dash .rg-actions > .rg-hoverbtn {
    display: none;
  }
}
/* 形态切换器 + 状态 Pill 之外的操作按钮在窄卡里收掉：
   §4.150 之前这里还有一条 @container (max-width: 380px)，它只收 navbtn + pill，
   与上面 400px 那条重叠 —— 结果是 381 一线突然多出一整组按钮（实测「健康度与出口分布」
   在 380→385 之间，操作区可见项从 3 个跳到 4 个、总宽 126→189px）。现在 pill 已并入
   400px 同一档，这条 380px 规则整体删除，不再保留空壳。 */
/* —— 操作区里的按钮尺寸随卡片宽度连续缩放 ——
   这是「头部高度不再跟内容多少挂钩」的关键：切换器的按钮个数因模块而异
   （签到概览 3 个、模型热度 5 个），固定 24px 时 5 个在窄卡里就会把操作区
   顶成第二行。改成 clamp 后按钮跟卡片同比例收放。

   **只有纯图标按钮（.rg-iconbtn、h-6 w-6）才收窄**：早先这条规则无差别
   作用在操作区的所有直接子 button 上，连「查看全部 ›」「全部流水」「复制 cURL」
   这种**文字按钮**也被压成 24px —— 实测 scrollWidth 30 / clientWidth 24、
   「复制 cURL」压成 32/20，文字被裁掉一半，只是因为外面还有 padding，
   肉眼看着像「按钮有点窄」，实际点中的是一片空白。文字按钮宽度必须由内容决定。 */
/* §4.182：原来这里还有一条 .rg-actions > .no-drag > button 的尺寸规则
   （width/height 都用 clamp），但下面那条同选择器的规则把 height 改成 100%、
   width 又用 clamp 覆盖了一遍 —— 同一个选择器、同一个作用域，是完整的死代码，已删。 */
.rg-dash .rg-actions > .rg-iconbtn {
  flex: 0 0 auto;
  width: clamp(17px, 9.5cqi, 24px);
  height: clamp(17px, 9.5cqi, 24px);
}
/* —— 操作区里所有控件统一高度 ——
   头高 = 上下 padding(16px) + 操作区最高控件。实测同一排里
   「分段控件 34px」和「切换器 26px」会把头高拉成 50 / 42 / 35 三种，
   正文起点参差 15px。把几个控件的**外框**统一到同一个 cqi clamp 后，
   同宽卡片头高完全一致，正文起点对齐。 */
.rg-dash .rg-actions {
  /* 两行结构下头高由「标题行 + 操作行」决定，控件高度不再影响同排对齐，
     所以直接给一个固定值：同一排、不同宽度的卡片控件视觉大小一致。
     早先是 clamp(18px, 7.6cqi, 26px)，窄卡里控件只有 20px、宽卡 26px，
     一眼就能看出「有的卡按钮更大」。 */
  --rg-ctl-h: 22px;
}
.rg-dash .rg-actions > .no-drag,
.rg-dash .rg-actions > .rg-seg,
.rg-dash .rg-actions > .rg-pill {
  height: var(--rg-ctl-h);
  flex: 0 0 auto;
}
/* 纯图标按钮（移除 / 复制这一块 / 铅笔）：高度也统一，宽度同样跟随 */
.rg-dash .rg-actions > button.rg-iconbtn {
  height: var(--rg-ctl-h);
}
/* 文字按钮（查看全部 / 全部流水 / 复制 cURL / 查看站点）：**高度统一、宽度自适应** */
.rg-dash .rg-actions > button {
  height: var(--rg-ctl-h);
  flex: 0 0 auto;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.rg-dash .rg-actions > .rg-pill {
  padding-left: clamp(5px, 2.6cqi, 10px);
  padding-right: clamp(5px, 2.6cqi, 10px);
}
/* 切换器内部按钮跟随外框高度。
   这里曾经写 calc(100% - 4px)，本意是「给外框的 2px padding + 1px 边框让位」，
   但百分比高度解析的是父级的**内容盒**，而内容盒已经把 padding 与边框减掉了 ——
   再减一次就是双重扣除：外框 22px → 内容盒 16px → 12px，实测切换器按钮
   offsetHeight 只有 12（声明 h-[22px]，被压掉一半），点按区域 24x12，
   在小屏上几乎点不准。改成 100% 后正好填满内容盒 16px。 */
/* §4.182：宽度从 clamp(15px, 8.5cqi, 24px) 改成固定 24px。
   原来窄卡里被压到 20.3px，加上内容盒高度只有 16.4px，切换器实际可点区域
   20×16.4 —— Lighthouse 的 target-size 审计判失败（WCAG 2.5.8 要求 24×24）。
   安全性：@container (max-width:230px) 会把整个 .no-drag 收掉，所以最窄能
   显示切换器的卡是 231px，内容宽 231-24=207px；5 个按钮 5*24+4(padding)+1.6(边框)
   =125.6px，放得下。 */
.rg-dash .rg-actions > .no-drag > button {
  height: 100%;
  width: 24px;
}
/* §4.182：内部按钮的命中区垂直外扩 4px。
   视觉尺寸不动（还是 24×16.4），但点按区域变成 24×24.4 —— WCAG 2.5.8 的
   24×24 最小目标达标。只做垂直外扩：同级按钮水平相邻，垂直扩不会互相重叠；
   .no-drag 与 .rg-actions 实测都是 overflow: visible，不会被裁。
   .rg-seg（15m/30m/60m）内部按钮同为 height:100% 的 16.4px，一并修。 */
.rg-dash .rg-actions > .no-drag > button,
.rg-dash .rg-actions .rg-seg > button {
  position: relative;
}
.rg-dash .rg-actions > .no-drag > button::after,
.rg-dash .rg-actions .rg-seg > button::after {
  content: '';
  position: absolute;
  inset: -4px 0;
  border-radius: inherit;
}
/* 分段控件（15m/30m/60m）里的文字按钮：窄卡里跟着收，不让它一家独占 141px。
   同上，原来是 calc(100% - 8px)：外框 22px → 内容盒 14px（padding 3px + 边框 1px）
   → 再减 8px = 6px，实测三个按钮全是 44x6，文字几乎贴着上下边。
   改成 100% 填满内容盒。 */
.rg-dash .rg-actions .rg-seg > button {
  height: 100%;
  padding-left: clamp(4px, 2.4cqi, 10px);
  padding-right: clamp(4px, 2.4cqi, 10px);
  font-size: clamp(10px, 2.5cqi, 12px);
}
/* §4.113 分段控件外框内边距 3px -> 2px（仅模块头内）。
   SegmentedControl 自带 p-[3px] + 1px 边框，放在 .rg-actions（高度写死 22px）
   里时内容盒只剩 22 - 6 - 1.6 = 14.4px，而按钮 line-height 是 15px，实测三个
   按钮 14.4 / scrollHeight 15，文字被纵向裁 1px，高亮底片也比同排的形态切换器
   （ModuleViews 用 p-[2px]，内容盒 16.4px）扁一截。这里只对齐内边距到 2px。 */
.rg-dash .rg-actions .rg-seg {
  padding: 2px;
}
/* —— 模块正文：与卡片同宽的流体字号（模块视图里的固定 text-[Npx] 都换成这些） —— */
.rg-dash .rg-t-hero {
  font-size: clamp(17px, 4.4cqi, 21px);
}
.rg-dash .rg-t-h {
  font-size: clamp(13px, 3.2cqi, 16px);
}
.rg-dash .rg-t-lg {
  font-size: clamp(11.5px, 2.6cqi, 13px);
}
.rg-dash .rg-t-md {
  font-size: clamp(10.5px, 2.3cqi, 12px);
}
/* §4.96 字脚下限抬到 10px：窄卡（3 栅格 160~256px）里 cqi 项本来就够不到，
   真正的生效值是下限。9 / 9.5px 在 125% 缩放屏上会糊成一团（实测首页有
   12 处 9~9.5px 的「活站率」「累计成功」等标签）。只抬下限，上限不动，
   宽卡上的观感完全不变。 */
.rg-dash .rg-t-sm {
  font-size: clamp(10px, 2cqi, 11px);
}
.rg-dash .rg-t-xs {
  font-size: clamp(10px, 1.8cqi, 10.5px);
}
/* —— 2×2 计数格：4 块数量恒定，列数不该交给 auto-fit ——
   早先 rg-grid-fit-sm 在 214px 卡宽下排成 2 列，4 块正好 2 行，看起来正常；
   但卡宽涨到 320px 时会变 3 列，第二行只剩 1 块孤零零挂在左边，
   再涨一档又变 4 列 —— 两次跳档。4 块固定写成 2 列 × 2 行，
   只在极宽（>= 620px）时才排一行 4 列，中间不出现 3 列这种残行。 */
.rg-dash .rg-grid-2 {
  grid-template-columns: repeat(2, minmax(0, 1fr));
}
@container (min-width: 620px) {
  .rg-dash .rg-grid-2 {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }
}

/* 网格最小列宽也随容器走：窄卡两列、宽卡三列，但列宽本身是渐变的，不会整块跳档 */
/* §4.174：下限 88 → 48px。88px 是按 960 窗口（卡 218px）标定的，871 主窗口下
   checkinCal 在 minW=4 只有 189px，正文 169px —— 88+88+8 塞不进去，auto-fit 直接
   掉成 1 列 × 2 行，「今日入账 / 普通余额」两块上下叠起来，正文自然高涨 55px，
   minH=12 的卡底部被整个切掉（实测 .rg-mbody 溢出 55px）。
   降到 48px 后 189px 仍是 2 列（实测 69.2 + 69.2），两块并排、量到的文本零截断；
   289px 以上 26cqi 就已经大于 48，宽度行为与旧值完全一致，宽卡不受影响。 */
.rg-dash .rg-grid-fit-sm {
  grid-template-columns: repeat(auto-fit, minmax(clamp(48px, 26cqi, 116px), 1fr));
}
.rg-dash .rg-grid-fit-md {
  grid-template-columns: repeat(auto-fit, minmax(clamp(112px, 34cqi, 148px), 1fr));
}
/* —— §4.176 客户端接入凭证的 API 地址行 ——
   卡被拖到 minW（4 列 = 189px 卡宽 / 正文 157px）时，左右两栏把 URL 列压到 63px，
   http://127.0.0.1:8788/v1 需要 139px，被截掉 76px，只剩协议头 —— 用户复制前根本分不清端口。
   5 列（237px）也只差 26px。所以 240px 以下改竖排：标签一行、URL 整行，
   正文 205px 里 139px 的 URL 完整呈现；240px 起仍是左右两栏（6 列 287px 起就零截断）。 */
@container (max-width: 240px) {
  .rg-dash .rg-kv-url {
    flex-direction: column;
    align-items: stretch;
    gap: 2px;
    /* 竖排后这一行从 39px 变成 57px，整卡自然高多 18px，h15（minH）下正文 218px
       只差 1px 就出竖向滚动条（实测 oy=1）。上下内边距从 10px 收到 6px 换回 8px。 */
    padding-top: 6px;
    padding-bottom: 6px;
  }
  .rg-dash .rg-kv-url > span {
    text-align: left;
  }
}
/* —— 常用运维 6 个按钮：列数只取 6 的因数，永不出现残缺行 ——
   6 个按钮数量恒定，用 auto-fit 时 760/900 宽会排出 4 列或 5 列，
   第二行只剩 2 个或 1 个按钮，右上角空一块 ——「像搭积木」就散在这里。
   两档（而不是三档）全部整除 6：
     < 540px   → 2 列 × 3 行
     >= 540px  → 3 列 × 2 行（默认 590px 落在这里）
   原来还有个「>= 1180px → 6 列」档，但根窗口三档尺寸（871 / 960 / 1340）
   下容器最宽只有 1475 - 侧栏 - 内边距 ≈ 1055px，永远够不到 1180，
   那条规则是死代码，删掉少一处维护。

   §4.176：3 列的起点从 460 抬到 540，并把 2 列档的按钮上下内边距降到 2px。
   两个问题一起修：
   ① 490px 是个「鞍点」—— 459 阈仍判 2 列，按钮宽 224px、说明列只剩 91px，
      「发送测试消息检查路由」(100) / 「从节点源同步新代理 IP」(102) 被截 10~12px；
      抬到 540 后 490 仍是 2 列但按钮 228px，说明列 95px，零截断。
   ② 默认 12 列（590px）在 h12（minH）下纵向溢出 9px：3 列 × 51px × 2 行
      + gap 8 + padding 24 = 164 > 正文 161。2 列档收到 2px 后按钮 36px，
      3 行 × (2+2+36~37) + gap 16 = 137，正文 161 余 24px。
      3 列档（>= 540px）本来就是 2 行 × 51 + gap 8 = 110，不需要收。
   实测 h12 各档：w6 cols2 oy=0 / w8 oy=0 / w10 oy=0（原鞍点）/ w11 cols3 oy=0
   / w12 cols3 oy=0（原溢出 9px）。 */
.rg-dash .ops-grid {
  grid-template-columns: repeat(3, minmax(0, 1fr));
}
@container (max-width: 539px) {
  .rg-dash .ops-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  /* 窄卡里按钮上下内边距从 8px 收到 2px：3 行 × (2+2+内容) 才装得进 161px 正文。
     §4.146 时收的是 4px，§4.176 实测 161px 正文下 8 行高总和仍差 3~4px，再收到 2px。 */
  .rg-dash .ops-grid > .ops-btn {
    padding-top: 2px;
    padding-bottom: 2px;
  }
}
/* —— KPI 五联卡：列数固定、密度按容器宽度连续收放 ——
   五项计数永远只有五张卡，所以列数写死 5 列（不再用 auto-fit 让宽度决定列数）。
   早先 auto-fit + minmax(clamp(92px,...)) 在默认 519px 宽下只排得下 4 列，
   第 5 张折到第二行 → 首屏就带一条纵向滚动条、底部留白 40px；
   而跨过某个宽度又突然变成 5 列，正是"像搭积木"的观感来源。

   height:100% + align-content:center 让这一行卡在正文高度里垂直居中：
   卡片被拖高时五张卡跟着等高（不再顶部堆着、底部空一大块），
   被拖矮时也不会溢出（配合下面两档容器查询逐级收内容）。 */
.rg-dash .kpi-grid {
  grid-template-columns: repeat(5, minmax(0, 1fr));
  /* 1fr 行高是必须的：只写 height:100% + align-content:center 时，唯一的隐式行
     仍是 min-content（实测 68.6px），五张卡被居中在 131px 高的正文里、
     上下各留 31px 空白，看起来像五个小胶囊飘在中间。
     行高跟着正文撑满后卡高 111px，上下留白回到 padding 本身的 10px。 */
  grid-auto-rows: 1fr;
  height: 100%;
  align-content: center;
  /* §4.79：网格本身也设成查询容器，专门给**卡片自己的 padding** 用。
     cqi 只能参照祖先容器、量不到自己：卡片自己是容器，所以它的 padding
     一直取的是模块（.react-grid-item，440~1200px）的 4cqi —— 换算出来
     永远大于 17px 的上限，于是无论卡片多窄，左右永远是 17px。
     960 最小窗口下五张卡各 123px 宽，左右 padding 就吃掉 34px（27%），
     正文只剩 89px，图标 / 分母 / 说明全被下面那条 132px 规则收掉。
     卡片内部字号不受影响：那些元素的最近容器仍是卡片自己。 */
  container-type: inline-size;
}
/* §4.84：数字放大后要把纵向余量腾出来。
   上下 padding 原本是 clamp(9px, 3.4cqi, 15px)，但 cqi 参照的是祖先网格
   （657~1119px），3.4cqi 换算 22~38px，永远撞 15px 上限 —— 等于写死 15px。
   收到 11px 后单卡省 8px；再把数字与说明的上边距从 6px 收到 4px，再省 4px。
   这 12px 全部给到字号，实测 960~1920 七档 slack 最低仍有 2px 以上、数字零截断。 */
.rg-dash .kpi-grid .rg-fluid-card {
  padding-top: 11px;
  padding-bottom: 11px;
}
/* 数字与说明的上边距从 Tailwind 的 mt-1.5（6px）收到 4px。只用内联样式覆盖、
   不动 Controls.tsx 里的 StatCard —— 那个组件还被其它 7 个模块复用，
   不能因为 KPI 卡要腾地方就把全站的 StatCard 一起改窄。 */
.rg-dash .kpi-grid .rg-fluid-num,
.rg-dash .kpi-grid .rg-fluid-hint {
  margin-top: 4px;
}
/* 左右内边距按**网格**宽度分三档（而不是继续用 cqi：见上面 container-type 的注释，
   cqi 在这个位置永远被 17px 上限截断，等于写死 17px）。
   实测 960 最小窗口网格 657px、每卡 123.5px：17px 边距吃掉 34px（27%）只剩 88px
   正文，标题和说明都要折行或截断；收到 11px 后正文 101px，「启用站点」一行放得下。
   1200 窗口网格 899px、每卡 167px：13px 边距给正文 141px，说明文字不必两行。
   1400 以上每卡 190px+，17px 才真正显得舒展。 */
@container (max-width: 720px) {
  .rg-dash .kpi-grid .rg-fluid-card {
    padding-left: 11px;
    padding-right: 11px;
  }
}
@container (min-width: 720.5px) and (max-width: 940px) {
  .rg-dash .kpi-grid .rg-fluid-card {
    padding-left: 13px;
    padding-right: 13px;
  }
}
/* 132px 以下：图标与「/ 分母」让位——「7,747 / 1.7 万」在 76px 卡宽里必然被截。
   说明文字**不整块收掉**，而是压成单行/双行 + 省略号：早先收掉的理由是
   「两行折行会把 KPI 正文顶出滚动条」，但实测那个 scrollHeight 溢出 20px
   来自装饰用的 .fx-aurora（绝对定位、比卡还高），卡片本身 overflow-hidden
   根本不出滚动条。说明文字留一行，卡片才不至于只剩「标签 + 数字」两行。
   实测（960 最小窗口，卡 123.5px / 正文 100px）：line-clamp:2 时五张卡
   slack 最小 3px，刚好装下；92px 以下（例如把 KPI 卡拖成 4 列）连单行也
   放不下，才真正收掉。 */
@container (max-width: 132px) {
  .rg-dash .kpi-grid .rg-fluid-icon,
  .rg-dash .kpi-grid .rg-fluid-den {
    display: none;
  }
}
/* §4.174：数字在**真正窄卡**里才降档。
   132px 这一档不能顺带降字号：871 主窗口的默认 12 列单卡就是 105.8px，
   它也会落进 132px 区间 —— 一并降档等于把 §4.84「大数字」的层次整个抹平，
   界面又回到「五个灰底小字块」。所以字号只对 86px 以下生效：
     871 主窗 minW=8 → 卡 65.6px、正文 43.6px：18px 的「9,999」要 48.1px，
       切掉最后半个字；15px 后 41.4px 刚好装下。
     960 窗 minW=8 → 卡 77.4px、正文 55.4px：18px 的「12.3 万」要 61.3px 差 6px，
       15px 后 51.6px 装下。
     1340 窗 minW=8 → 卡 127.6px、正文 105.6px：不触发，仍是 18px，
       「1,234 万」100px 也装得下（这条正是 132px 档不能降档的证据）。
   与 10.5px 的标签仍保持 1.43 倍层次，不会被读成两个同级小字。 */
/* §4.174：数字在**真正窄卡**里才降档。
   132px 那一档不能顺带降字号：871 主窗口的默认 12 列单卡就是 105.8px，
   它也会落进 132px 区间 —— 一并降档等于把 §4.84「大数字」的层次整个抹平，
   界面又回到「五个灰底小字块」。所以字号只对**正文极窄**的卡生效。

   阈值必须按**正文宽**算，不是卡宽：inline-size 容器查询量的是内容盒，
   卡 105.8px 的正文是 83.8px。最初把阈值写成 86px，结果连默认 12 列都命中，
   实测 8/10/12 三档全是 15px（默认观感直接被改坏）—— 容器查询最容易踩的坑。
   现在按正文宽分档，各宽度实测（15px 下墨迹：9,999 = 38.2px、12.3 万 = 48.8px、
   1,234 万 = 57.5px；18px 下：48.1 / 61.3 / —）：
     871 主窗 minW=9  卡 80 / 正文 58.0 → 命中：18px「9,999」48.1 装得下，
       但「12.3 万」61.3 差 3px；15px 下 48.8 装下。
     960 窗 minW=9    卡 99 / 正文 71.3 → 不命中：18px「12.3 万」61.3 装得下。
     871 主窗 w=10    卡 85.7 / 正文 63.7 → 不命中（同上，18px 够）。
     1340 窗默认 12 列 卡 105.8 / 正文 83.8 → 不命中，「1,234 万」100px 也装得下。
   60px 落在「58.0 命中、63.7 不命中」之间。
   15px 与 10.5px 的标签仍保持 1.43 倍层次，不会被读成两个同级小字。 */
@container (max-width: 60px) {
  .rg-dash .kpi-grid .rg-fluid-num {
    font-size: 15px;
  }
}
/* ellipsis 常驻兜底（不改变任何现有观感，只在真溢出时生效）：
   fmtCompact 超过「万」的 6 位数（如「1,234 万」100px）在默认窄窗里仍可能超出
   正文宽度，以前是靠卡片 overflow-hidden 硬切出半个字形，现在是省略号。 */
.rg-dash .kpi-grid .rg-fluid-num {
  overflow: hidden;
  text-overflow: ellipsis;
}
@container (max-width: 92px) {
  .rg-dash .kpi-grid .rg-fluid-hint {
    display: none;
  }
}
/* —— 热门调度 detail 行：3 栅格的极窄档收掉尾部箭头 ——
   §4.93 把 hot 的 minW 从 4 放开到 3 之后，960 宽（3 列 = 161px）下这一行的
   固定宽度刚好挤满：色点 8 + 间隙 4×8 + 三档 Pill 42 + 数字块 48 + 箭头 14
   = 150px，而行内可用的只有 139px（卡 161 − 正文左右各 10 − 行左右各 1.5），
   横向溢出 1px。差 1px 不是结构性溢出，但既然量到了就补掉。
   箭头在这里纯粹是装饰（点整行本来就能进详情），窄到 200px 以下时整段收起，
   连同它前面那个间隙一起释放 22px —— 宽卡不受影响，两档都留余量。 */
@container (max-width: 200px) {
  .rg-dash .hot-detail-chev {
    display: none;
  }
}
/* —— KPI 条形视图：五条等比占满正文，而不是按内容堆高 ——
   BarView 默认 space-y-2 + 每行 26px，五条算出来 162px，而卡片 h=10 的正文
   只有 123px（头部固定两行后矮了 8px）→ 多出 55px 滚动。
   这里把每行改成 flex:1 1 0 均分可用高度：卡被拖高时行距自然变松，
   被拖矮时也不会溢出，且不影响其它 7 个复用 BarView 的模块。 */
/* —— 正文纵向居中：把「留白不均」收成上下对称 ——
   .rg-mbody 是 ModuleShell 的正文层（min-h-0 flex-1 overflow-auto）。
   早先它只是块级滚动容器，内容一律贴顶：站点分级 351px 正文只用到 176px，
   底部空 164px；最近调用 237px 里用 94px，底部空 144px。卡片越高空得越多，
   整页看起来就是「留白不均、像搭积木拼出来」。
   现在正文是 flex 列，首尾子元素各吃一份 margin: auto —— 空间够时上下均分，
   空间不够时 auto 归零（**不是** justify-content:center，那个在溢出时会把
   顶部内容顶到滚动区外面，用户永远滚不上去）。 */
.rg-dash .rg-mbody {
  display: flex;
  flex-direction: column;
}
.rg-dash .rg-mbody > :first-child {
  margin-top: auto;
}
.rg-dash .rg-mbody > :last-child {
  margin-bottom: auto;
}

/* 只有一类正文**不参与**居中：高度 100% 的网格（KPI 五联卡）——
   它自己就撑满高度，再吃 margin: auto 会溢出。
   自带内滚的表格（例如最近调用）不需要排除：内容少时上下均分（实测 72/72），
   内容多到溢出时 margin: auto 自动归零，退回贴顶滚动，正是想要的行为。 */
.rg-dash .rg-mbody:has(> .kpi-grid) {
  display: block;
}
.rg-dash .rg-mbody:has(> .kpi-grid) > :first-child {
  margin-top: 0;
  margin-bottom: 0;
}

.rg-dash .kpi-bars {
  display: flex;
  height: 100%;
  flex-direction: column;
  gap: 4px;
}
.rg-dash .kpi-bars > div {
  display: flex;
  flex: 1 1 0;
  min-height: 0;
  flex-direction: column;
  justify-content: center;
}
.rg-dash .kpi-bars > div + div {
  margin-top: 0;
}

/* —— 锁定态的手柄必须看得出「按不动」 ——
   §4.191 把「图标」升级成了键盘入口：聚焦后方向键移动、Shift+方向键改尺寸。
   但它同时也是**唯一**能键盘操作卡片的东西，锁定时 ModuleShell 只写了
   data-disabled="1" / aria-disabled="true" 两个属性，全仓没有任何一条
   [data-disabled] / [aria-disabled] 选择器 —— 于是锁住布局后：
     视觉上 颜色仍是 text-muted/35，hover 照样 bg-elevated + text-ink 亮起来；
     行为上 scope.nudge 在 dash.locked 时直接 return，按键毫无反应。
   看上去完全可点、按下去却什么都不发生 —— 正是「交互没体现」那一类。
   这里只补视觉（cursor + 两档颜色），不动任何几何：18x18 的按钮盒子、
   图标 13px、圆角 5px 全部保持解锁态原样，锁/解锁之间的宽高实测不变。
   下面两条都写在 @layer 之外（本段 CSS 是 <style> 直接注入的），未分层规则
   天然压过 @layer utilities 里的 hover:bg-elevated / hover:text-ink，所以锁定
   之后连 hover 也不会再亮起来；:hover 那条是显式兜底，免得将来有人把这两条
   挪进 @layer 时被工具类反压。 */
.rg-dash .rg-grip[data-disabled='1'] {
  cursor: not-allowed;
  color: rgb(var(--c-muted) / 0.2);
}
.rg-dash .rg-grip[data-disabled='1']:hover {
  background-color: transparent;
  color: rgb(var(--c-muted) / 0.2);
}
/* 键盘用户仍要能聚焦到它（Tab 顺序里它还在），所以不写 pointer-events: none，
   也不用 disabled 属性 —— 那样会把可聚焦元素从无障碍树里摘掉，
   读屏反而听不到「调整某某位置与大小」这个名字。 */

/* —— 首屏入场：卡片按顺序依次浮起 ——
   之前默认动效里没有任何一次性的「入场」表现，用户打开首页时静态一片，
   自然觉得「动效根本没体现出来」。这里只跑一次（animation 不带 infinite），
   用 opacity + 独立的 translate 属性（不占用 transform，不与 RGL 的定位
   变换、FxCard 的 tilt 内联 transform 冲突），240ms 落在 200~260ms 区间。
   延迟阶梯是 24ms 一档递到第 6 个（120ms），第 7 个起统一 144ms ——
   再往后加延迟只会让「最后一块出现」明显慢于视线，反而拖沓。
   §4.160：缓动从 0.22,1,0.36,1 换成 easeOutCubic 0.33,1,0.68,1 ——
   与切页 fadeIn、弹层 sheetIn/drawerIn/cmdkIn/popIn 统一。原曲线前段太陡，
   24ms 的错峰延迟被「首帧就冲到 76%」吃掉大半，阶梯读不出先后；换成
   新曲线后每一档的起步速度一致、递进更均匀，14 块依次浮起才看得清。 */
@keyframes rgEnter {
  from {
    opacity: 0;
    translate: 0 10px;
  }
  to {
    opacity: 1;
    translate: 0 0;
  }
}
.rg-dash .react-grid-item {
  animation: rgEnter 240ms cubic-bezier(0.33, 1, 0.68, 1) both;
}
.rg-dash .react-grid-item:nth-child(2) {
  animation-delay: 24ms;
}
.rg-dash .react-grid-item:nth-child(3) {
  animation-delay: 48ms;
}
.rg-dash .react-grid-item:nth-child(4) {
  animation-delay: 72ms;
}
.rg-dash .react-grid-item:nth-child(5) {
  animation-delay: 96ms;
}
.rg-dash .react-grid-item:nth-child(6) {
  animation-delay: 120ms;
}
.rg-dash .react-grid-item:nth-child(n + 7) {
  animation-delay: 144ms;
}
/* 省电 / 减少动效 / 动效关闭时完全不跑入场 */
html[data-power-save='1'] .rg-dash .react-grid-item,
html[data-reduce-motion='1'] .rg-dash .react-grid-item,
html[data-fx='off'] .rg-dash .react-grid-item {
  animation: none;
}
/* §4.179：上面三态齐了，唯独漏了「窗口不可见」。实测 data-hidden='1' 下
   进首页 document.getAnimations() 仍有 rgEnter × 14 条 playState=running
   （overview total 20 / running 17，其余页只有 4~7 条残留 toast），
   最小化或切到别的应用时合成线程照样跑完 240ms + 144ms 延迟。
   这里用 animation-play-state: paused 而不是 animation: none —— 与
   index.css L1706-1727 那条 data-hidden 规则的既有约定一致：paused 只是
   定格，窗口切回来会从当前帧继续播完；换成 none 会让 14 块瞬间跳到
   终态（opacity 1），本该看到的入场直接消失。 */
html[data-hidden='1'] .rg-dash .react-grid-item {
  animation-play-state: paused;
}
`;
    document.head.appendChild(style);
  }, []);
}

export function OverviewPage({
  stats,
  ready,
  listen,
  series,
  seriesWin,
  onChangeSeriesWin,
  onNavigate,
  onInspect,
  onAction,
  onToast,
}: {
  stats: StatsResponse | null;
  ready: boolean;
  listen: string;
  series: SeriesBucket[];
  seriesWin: SeriesWin;
  onChangeSeriesWin: (w: SeriesWin) => void;
  onNavigate: (v: ViewKey) => void;
  onInspect: (gid: string) => void;
  onAction: (act: ActionKind) => void;
  onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void;
}) {
  useGridStyles();

  /* §4.101：RGL 的 useContainerWidth 默认 initialWidth = 1280，首帧就按 1280 布一版
     栅格，下一帧 ResizeObserver 才把真实宽度（窗口 1024 时约 743）写进来。那一版
     1280 宽的卡片会把外层滚动容器 `main > div` 的 scrollWidth 瞬时撑大（实测 1024
     宽时 334px、980 宽时 363px），于是每次点进「运行概览」都先闪过一条横向滚动条、
     再被 RGL 的 180ms transform 补间收回 —— 也就是「切页时抖一下」。
     传 initialWidth: 0 后首帧 width 就是 0，下面 `width > 0` 的分支根本不会渲染
     栅格，直接跳过那一版 1280 布局；同一次 React 提交里 measureWidth 已经把真实
     宽度设好，所以没有额外的一帧空白。 */
  const { width, mounted, containerRef } = useContainerWidth({
    measureBeforeMount: false,
    initialWidth: 0,
  });

  const [groups, setGroups] = useState<GroupRow[]>([]);
  const [ckExtra, setCkExtra] = useState<CheckinStatusResponse | null>(null);
  const [onlyFail, setOnlyFail] = useState(false);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  /** 「已复制」高亮的复位定时器。拿 ref 持有是为了卸载时能清掉：
      原来直接 `setTimeout(() => setCopiedKey(null), 1600)`，切页后定时器仍会
      触发一次对已卸载组件的 setState（React 18 不再警告，但纯属白跑）。 */
  const copiedTimer = useRef<number | null>(null);
  const [dash, setDash] = useState<DashboardState>(() => loadDashboard());
  const [manageOpen, setManageOpen] = useState(false);
  const [fxOpen, setFxOpen] = useState(false);
  const [motion] = useMotion();

  /**
   * 站点 / 签到明细：按面板上**实际存在的模块**决定要不要拉。
   *
   * 旧实现无视面板内容，固定 30s 两个请求：`/api/groups?limit=300`（300 条站点）
   * + `/api/checkin/status`。用户把相关模块全删掉后仍在白拉 —— 空闲功耗的浪费点。
   * 现在 `neededDeps` 只看 instances 的 deps 声明，模块增删会让 effect 重新跑，
   * 立刻补拉一次（新模块不用等下一个 30s 周期）。
   * 两个请求合并成一次 tick 并发发出，只占用一次唤醒。
   */
  const need = useMemo(() => neededDeps(dash.instances), [dash.instances]);
  const needGroups = need.groups;
  const needCheckin = need.checkin;

  /**
   * 轮询去重：两个接口的响应体都不小（groups 约 80 KB / 300 行，checkin 约 72 KB），
   * 而且面板上真正显示的是聚合数字。内容没变时 setState 会让 14 块模块全部重渲染
   * （其中 4 块内含 SVG 图），纯属白烧。这里比指纹，相同就不写。
   * 实测同一秒内连打两次，两份响应逐字节相同，所以去重是安全的。
   */
  const groupsSig = useRef('');
  const ckSig = useRef('');

  useEffect(() => {
    if (!ready) return;
    const pull = () => {
      if (needGroups) {
        void api<{ total?: number; data: GroupRow[] }>('/api/groups?limit=300')
          .then((d) => {
            const rows = d.data || [];
            const sig = JSON.stringify([d.total ?? 0, rows]);
            if (sig === groupsSig.current) return;
            groupsSig.current = sig;
            setGroups(rows);
          })
          .catch(() => {
            /* 保留上一份站点列表，不闪空 */
          });
      }
      if (needCheckin) {
        void api<CheckinStatusResponse>('/api/checkin/status')
          .then((d) => {
            const sig = JSON.stringify(d);
            if (sig === ckSig.current) return;
            ckSig.current = sig;
            setCkExtra(d);
          })
          .catch(() => {
            /* 保留上一份签到统计 */
          });
      }
    };
    // 两块都不需要就别设定时器，连 30s 的空唤醒也省掉
    if (!needGroups && !needCheckin) return;
    /**
     * 用统一调度器：可见有焦点 30s / 失焦 90s（上限 30s 会把它压回 30s，
     * 见 power.ts 的 delayFor）→ 实际是 30s；隐藏 180s。
     * 重点是「切回窗口立刻补一拍」，旧实现要等下一个 30s 整拍。
     */
    const tick = () => {
      if (document.hidden) return;
      pull();
    };
    tick();
    return startPolling(tick, 30_000);
  }, [ready, needGroups, needCheckin]);

  const copyItem = useCallback(
    (id: string, text: string, label: string) => {
      void navigator.clipboard.writeText(text).then(
        () => {
          setCopiedKey(id);
          onToast(`${label}已复制`);
          if (copiedTimer.current !== null) window.clearTimeout(copiedTimer.current);
          copiedTimer.current = window.setTimeout(() => {
            copiedTimer.current = null;
            setCopiedKey(null);
          }, 1600);
        },
        () => onToast('复制失败', 'bad')
      );
    },
    [onToast]
  );

  useEffect(() => {
    return () => {
      if (copiedTimer.current !== null) {
        window.clearTimeout(copiedTimer.current);
        copiedTimer.current = null;
      }
    };
  }, []);

  /** 所有积木变更都走这里：改状态 + 落盘 */
  const commit = useCallback((fn: (prev: DashboardState) => DashboardState) => {
    setDash((prev) => {
      const next = fn(prev);
      if (next !== prev) saveDashboard(next);
      return next;
    });
  }, []);

  /** 添加一块积木（同模板可多块；新块默认落在底部） */
  const onAdd = useCallback(
    (id: ModuleId) => {
      commit((prev) => addInstance(prev, id));
      onToast(`已添加「${MODULE_MAP.get(id)?.title ?? id}」`, 'ok');
    },
    [commit, onToast]
  );

  /** 移除某块积木（连同它的形态偏好一起清掉） */
  const onRemove = useCallback(
    (key: string) => {
      dropViewMode(key);
      commit((prev) => removeInstance(prev, key));
    },
    [commit]
  );

  /** 复制某块积木：位置与形态一起带走 */
  const onDuplicate = useCallback(
    (key: string) => {
      const next = duplicateInstance(dash, key);
      if (next === dash) return;
      const added = next.instances[next.instances.length - 1];
      if (!added || added.key === key) return;
      copyViewMode(key, added.key);
      setDash(next);
      saveDashboard(next);
    },
    [dash]
  );

  /** 模板 id 维度的移除：删掉该模板的第一块（兼容老的 onHide 语义） */
  const onHide = useCallback(
    (id: string) => {
      const hit = dash.instances.find((i) => i.id === id || i.key === id);
      if (hit) onRemove(hit.key);
    },
    [dash.instances, onRemove]
  );

  /** 给某块改自定义标题（空串 = 恢复模板标题） */
  const onRename = useCallback(
    (key: string, title: string) => {
      commit((prev) => ({
        ...prev,
        instances: prev.instances.map((i) =>
          i.key === key ? (title.trim() ? { ...i, title: title.trim() } : { key: i.key, id: i.id }) : i
        ),
      }));
    },
    [commit]
  );

  /** 顶层开关（锁定布局 / 3D 倾斜）也要落盘 */
  const toggleFlag = useCallback(
    (flag: 'locked' | 'tilt') => {
      commit((prev) => ({ ...prev, [flag]: !prev[flag] }));
    },
    [commit]
  );

  /** 给某块挑动效；`undefined` = 恢复「跟随全局默认」 */
  const onSetFx = useCallback(
    (key: string, fx: FxId[] | undefined) => {
      commit((prev) => ({
        ...prev,
        instances: prev.instances.map((i) => {
          if (i.key !== key) return i;
          const { fx: _drop, ...rest } = i;
          return fx && fx.length ? { ...rest, fx } : rest;
        }),
      }));
    },
    [commit]
  );

  /**
   * 拖拽 / 缩放的落盘回调。
   *
   * 三个必须做对的点：
   *
   * 1. **用第一参（当前断点的新布局），不用第二参。** RGL 2.4 的
   *    `handleLayoutChange` 里 `currentLayouts = layoutsRef.current` 是由
   *    `useEffect([layouts])` 同步的，可能比这次改动慢一帧 —— 实测第二参里的
   *    `layouts[断点]` 有时还是改之前的值（拖完存进去的仍是旧尺寸）。第一参
   *    是压缩器刚算完的最终布局，永远是最新的。
   *
   * 2. **四份断点一起写。** 断点已钉死在 `FIXED_BP`（见文件顶部注释），RGL 只会
   *    更新那一份；另外三份如果不同步，用户改窗口宽度（切片 / 全屏 / 换显示器）
   *    时就会拿到旧布局，卡片成片跳回去 —— 这正是「看着很别扭」的来源。
   *
   * 3. **内容没变就不写盘、不 setState。** RGL 在挂载、断点重排、窗口复位时都会
   *    回调一次；此时布局与内存里完全一致。以前无条件 `saveDashboard` + `setDash`
   *    等于每次挂载都重写一遍 localStorage 并触发整页重渲染。
   */
  const onLayoutChange = useCallback(
    (layout: Layout) => {
      if (!Array.isArray(layout)) return;
      // `moved` 是拖拽过程中的临时标记，存进 localStorage 只会让指纹抖动
      const clean: LayoutItem[] = layout.map(({ moved: _moved, ...it }) => it);
      setDash((prev) => {
        const keys = Object.keys(prev.layouts);
        const bps = keys.length ? keys : Object.keys(BREAKPOINTS);
        const nextLayouts: Layouts = { ...prev.layouts };
        for (const bp of bps) nextLayouts[bp] = clean.map((it) => ({ ...it }));
        if (JSON.stringify(nextLayouts) === JSON.stringify(prev.layouts)) return prev;
        const next = { ...prev, layouts: nextLayouts };
        saveDashboard(next);
        return next;
      });
    },
    []
  );

  /**
   * 缩放期间的实时尺寸气泡 + 落位收尾。
   *
   * 为什么直接写 DOM 而不是 setState：
   * RGL 在缩放过程中每一帧都会回调一次（鼠标每动 1px 就一次）。走 React state
   * 等于每帧整页重渲染，14 个模块里挂着图表的那些会掉帧；而这里要更新的只是
   * 一个两三个字的小标签。所以按 FxCard 的功耗纪律：事件里只改 DOM。
   *
   * 两件事：
   * 1. 写入「列 x 行」；若已顶到 minW/minH，换成中性色并补「· 最小」，
   *    把「拖了没反应」解释成「已经到底了」。
   * 2. onResizeStop 里给该卡加 220ms 的 rg-settled，让缩放中那层重阴影
   *    淡出，而不是一松手"啪"地消失。
   *
   * 注意第六个参数是**缩放把手那个 span**，不是整块卡片：
   * react-resizable 的 DraggableCore 把 nodeRef 挂在把手上，RGL 原样透传，
   * 所以直接 el.querySelector 永远拿不到气泡（实测气泡文本全程为空、回调静默返回）。
   * 必须先 closest 到 .react-grid-item 再往里找。
   */
  const gridItemOf = (el: HTMLElement | null): HTMLElement | null => {
    if (!el) return null;
    return ((el.closest('.react-grid-item') as HTMLElement | null) ?? el);
  };

  const onResize = useCallback(
    (_layout: Layout, _old: LayoutItem | null, next: LayoutItem | null, _ph: LayoutItem | null, _e: Event, el: HTMLElement | null) => {
      const item = gridItemOf(el);
      if (!next || !item) return;
      const bubble = item.querySelector('.rg-size-bubble') as HTMLElement | null;
      if (!bubble) return;
      // minW/minH 由渲染时写在气泡的 data-* 上，回调里直接读，避免再查 layout。
      const minW = Number(bubble.dataset.minw || 0);
      const minH = Number(bubble.dataset.minh || 0);
      const atMinW = minW > 0 && next.w <= minW;
      const atMinH = minH > 0 && next.h <= minH;
      const atMin = atMinW || atMinH;
      const text = `${next.w} × ${next.h}${atMin ? (atMinW && atMinH ? ' · 最小' : atMinW ? ' · 最窄' : ' · 最矮') : ''}`;
      if (bubble.textContent !== text) bubble.textContent = text;
      bubble.classList.toggle('rg-at-min', atMin);
    },
    []
  );

  /**
   * §4.192：鼠标拖动/缩放结束后的播报。
   *
   * §4.191 把键盘路径补齐了，键盘每次微调都会 toast 一句「已移到第 N 列第 M 行」；
   * 但鼠标路径至今是哑的 —— 拖完只是卡片停在某处，`.rg-size-bubble` 又是
   * `aria-hidden` 的纯视觉元素（且只在缩放期间出现，拖动完全没有）。读屏用户
   * 用鼠标/触控板拖完一块，听到的是「什么都没有」。
   *
   * 三条规矩：
   *   1. **位置没变就不播报**。RGL 在拖到原位、或者锁定/点击式误触时也会回调
   *      onDragStop，此时 newItem 与 oldItem 完全一致，播报等于噪音。
   *   2. **复用 Toaster**，不新加 live region。§4.191 的键盘播报走的同一条通道，
   *      全站只有一个播报出口，不会出现两个区域抢读。
   *   3. **文案与键盘路径逐字一致**，用户的肌肉记忆与读屏「预期」都不用分叉。
   */
  const labelOf = useCallback(
    (key: string) => {
      const inst = dash.instances.find((i) => i.key === key);
      if (!inst) return '这一块';
      return inst.title?.trim() || MODULE_MAP.get(inst.id)?.title || '这一块';
    },
    [dash.instances]
  );

  const onDragStop = useCallback(
    (_layout: Layout, oldItem: LayoutItem | null, next: LayoutItem | null, _ph: LayoutItem | null, _e: Event, el: HTMLElement | null) => {
      const item = gridItemOf(el);
      if (!item || !next) return;
      // §4.191 那个「缩放中」的重阴影在拖动里没有，这里只做播报。
      const same =
        oldItem != null && oldItem.x === next.x && oldItem.y === next.y && oldItem.w === next.w && oldItem.h === next.h;
      if (same) return;
      onToast(`「${labelOf(next.i)}」已移到第 ${next.x + 1} 列第 ${next.y + 1} 行`);
    },
    [labelOf, onToast]
  );

  const onResizeStop = useCallback(
    (_layout: Layout, oldItem: LayoutItem | null, next: LayoutItem | null, _ph: LayoutItem | null, _e: Event, el: HTMLElement | null) => {
      const item = gridItemOf(el);
      if (!item) return;
      item.classList.add('rg-settled');
      window.setTimeout(() => item.classList.remove('rg-settled'), 260);
      if (!next) return;
      const same =
        oldItem != null && oldItem.x === next.x && oldItem.y === next.y && oldItem.w === next.w && oldItem.h === next.h;
      if (same) return;
      /* 尺寸与位置可能同时变（拖右下角），此时两个都说反而啰嗦：尺寸变了优先报尺寸，
         位置只在纯移动时报 —— 与 onDragStop 的分工保持一致。 */
      const sized = oldItem != null && (oldItem.w !== next.w || oldItem.h !== next.h);
      onToast(
        sized
          ? `「${labelOf(next.i)}」已设为 ${next.w} 列 × ${next.h} 行`
          : `「${labelOf(next.i)}」已移到第 ${next.x + 1} 列第 ${next.y + 1} 行`
      );
    },
    [labelOf, onToast]
  );

  const usePreset = useCallback(
    (p: PresetId) => {
      /* 把内存里的 dash 传进去：applyPreset 需要「当前面板长什么样」才能保住
         用户已经摆好的位置，而 localStorage 可能是上一次 layoutChange 才写的。 */
      setDash((prev) => applyPreset(p, prev));
      setManageOpen(false);
      /* §4.190：四个按钮现在有 aria-pressed 了，但点下去画面会整片重排 ——
         视障用户只听到「按钮 已按下」，不知道实际发生了什么。补一句播报
         （Toaster 容器本身是 role=status + aria-live=polite）。 */
      onToast(`已切换到「${PRESETS.find((x) => x.id === p)?.name ?? p}」`);
    },
    [onToast]
  );

  const doReset = useCallback(() => {
    setDash(resetDashboard());
    resetViewModes();
    setManageOpen(false);
  }, []);

  /**
   * §4.191：键盘微调（方向键移动 / Shift+方向键改尺寸）。
   *
   * 为什么在 Overview 里做而不是在 ModuleShell 里：布局的唯一真相是
   * `dash.layouts`，而且必须**四份断点同时写**（见 onLayoutChange 第 2 条：
   * 只写 FIXED_BP 那一份，用户换窗口宽度时卡片会成片跳回旧位置）。这些都需要
   * setDash + saveDashboard，ModuleShell 拿不到。所以那里只把「按了什么键」
   * 翻译成 delta，这里负责约束与落盘。
   *
   * 约束都在这一处：
   *   · 横向夹在 [0, 12 - w]，纵向不小于 0（顶部不能负、右边不能出界）；
   *   · 改尺寸时 w/h 不低于该块的 minW/minH，且 w 不超过 12 栅格；
   *   · `dash.locked` 时整段拒绝（与 dragConfig.enabled 同一条规矩）。
   * 撞到边界不静默吞掉，而是播报「已到边界 / 已到最小」—— 否则用户按了没反应，
   * 会以为键盘方案坏了（这正是鼠标拖到 minW 时给气泡写「· 最小」的同一个道理）。
   */
  const nudge = useCallback(
    (key: string, delta: { dx?: number; dy?: number; dw?: number; dh?: number }) => {
      const cur = dash.layouts[FIXED_BP]?.find((it) => it.i === key);
      if (!cur) return;
      const name = dash.instances.find((i) => i.key === key);
      const label =
        name?.title?.trim() || (name ? MODULE_MAP.get(name.id)?.title : '') || '这一块';
      if (dash.locked) {
        onToast(`布局已锁定，先解锁才能调整「${label}」`, 'warn');
        return;
      }
      const cols = COLS[FIXED_BP];
      const minW = cur.minW ?? 1;
      const minH = cur.minH ?? 1;
      const next = { ...cur };
      let hitEdge = '';
      if (delta.dx) {
        const x = Math.min(Math.max(0, cur.x + delta.dx), Math.max(0, cols - cur.w));
        if (x === cur.x) hitEdge = delta.dx < 0 ? '已在最左' : '已在最右';
        next.x = x;
      }
      if (delta.dy) {
        const y = Math.max(0, cur.y + delta.dy);
        if (y === cur.y) hitEdge = '已在最上';
        next.y = y;
      }
      if (delta.dw) {
        const w = Math.min(Math.max(minW, cur.w + delta.dw), cols - next.x);
        if (w === cur.w) hitEdge = cur.w <= minW ? '已是最窄' : '已到右边界';
        next.w = w;
      }
      if (delta.dh) {
        const h = Math.max(minH, cur.h + delta.dh);
        if (h === cur.h) hitEdge = '已是最矮';
        next.h = h;
      }
      if (next.x === cur.x && next.y === cur.y && next.w === cur.w && next.h === cur.h) {
        onToast(`「${label}」${hitEdge || '无法继续调整'}`, 'warn');
        return;
      }
      setDash((prev) => {
        const bps = Object.keys(prev.layouts).length
          ? Object.keys(prev.layouts)
          : Object.keys(BREAKPOINTS);
        const nextLayouts: Layouts = { ...prev.layouts };
        for (const bp of bps) {
          nextLayouts[bp] = (prev.layouts[bp] ?? []).map((it) =>
            it.i === key ? { ...it, x: next.x, y: next.y, w: next.w, h: next.h } : it
          );
        }
        const state = { ...prev, layouts: nextLayouts };
        saveDashboard(state);
        return state;
      });
      const moved = delta.dx || delta.dy;
      onToast(
        moved
          ? `「${label}」已移到第 ${next.x + 1} 列第 ${next.y + 1} 行`
          : `「${label}」已设为 ${next.w} 列 × ${next.h} 行${hitEdge ? ` · ${hitEdge}` : ''}`
      );
    },
    [dash.layouts, dash.instances, dash.locked, onToast]
  );

  const ctx: OverviewCtx = useMemo(
    () => ({
      stats,
      ready,
      listen,
      series,
      seriesWin,
      onChangeSeriesWin,
      onNavigate,
      onInspect,
      onAction,
      onToast,
      groups,
      ckExtra,
      copiedKey,
      copyItem,
      onHide,
      onAdd,
    }),
    [
      stats,
      ready,
      listen,
      series,
      seriesWin,
      onChangeSeriesWin,
      onNavigate,
      onInspect,
      onAction,
      onToast,
      groups,
      ckExtra,
      copiedKey,
      copyItem,
      onHide,
      onAdd,
    ]
  );

  const renderModule = (id: ModuleId) => {
    switch (id) {
      case 'hero':
        return <HeroModule ctx={ctx} />;
      case 'kpi':
        return <KpiModule ctx={ctx} />;
      case 'traffic':
        return <TrafficModule ctx={ctx} />;
      case 'tiers':
        return <TiersModule ctx={ctx} />;
      case 'health':
        return <HealthModule ctx={ctx} />;
      case 'hot':
        return <HotModule ctx={ctx} />;
      case 'calls':
        return <CallsModule ctx={ctx} onlyFail={onlyFail} onToggleOnlyFail={setOnlyFail} />;
      case 'connect':
        return <ConnectModule ctx={ctx} />;
      case 'ops':
        return <OpsModule ctx={ctx} />;
      case 'modelRank':
        return <ModelRankModule ctx={ctx} />;
      case 'failRank':
        return <FailRankModule ctx={ctx} />;
      case 'checkinCal':
        return <CheckinCalModule ctx={ctx} />;
      case 'freeQuota':
        return <FreeQuotaModule ctx={ctx} />;
      case 'cost':
        return <CostModule ctx={ctx} />;
      default:
        return null;
    }
  };

  /** 每块积木：作用域里带上自己的 key，模块内部据此记住形态、改名、复制/移除 */
  const renderInstance = (inst: ModuleInstance) => (
    <InstanceScope.Provider
      value={{
        key: inst.key,
        id: inst.id,
        title: inst.title,
        setTitle: (t: string) => onRename(inst.key, t),
        remove: () => onRemove(inst.key),
        duplicate: () => onDuplicate(inst.key),
        nudge: (d) => nudge(inst.key, d),
        locked: dash.locked === true,
        fx: resolveFx(inst.fx, motion),
      }}
    >
      {renderModule(inst.id)}
    </InstanceScope.Provider>
  );

  const placedCount = useMemo(() => {
    const m = new Map<ModuleId, number>();
    for (const i of dash.instances) m.set(i.id, (m.get(i.id) ?? 0) + 1);
    return m;
  }, [dash.instances]);

  const idleTemplates = MODULES.filter((m) => !placedCount.has(m.id));

  /** 只保留当前实例的布局，防止删块后留下空位 */
  const layouts = useMemo(() => {
    const keys = new Set(dash.instances.map((i) => i.key));
    const base: Layouts = {};
    for (const [bp, list] of Object.entries(dash.layouts)) {
      base[bp] = list.filter((it) => keys.has(it.i));
    }
    return base;
  }, [dash.layouts, dash.instances]);

  /**
   * §4.190：当前命中的预设（没有命中就是 null）。
   *
   * 这一排四个按钮原来既没有 aria-pressed，激活的和未激活的视觉也完全一样 ——
   * 点过「极简视图」之后，用户没法从界面上看出自己现在处在哪一档，读屏器
   * 更是只念到四个普通按钮（「运维视图 按钮」「成本视图 按钮」…）。§4.185 给
   * 动效/锁定/模块管理补了状态，漏了这一排。
   *
   * 为什么不记「最近点过哪个」的 state：用户手动增删模块或拖过布局之后，
   * 面板已经不再是那档预设想表达的样子，此时仍亮着「极简视图」就是在撒谎。
   * 所以直接从 instances 的 id 集合反推 —— 集合与某档预设完全一致才算命中。
   * 四档的模块数各不相同（8 / 6 / 2 / 14），不存在两档同时命中的歧义。
   *
   * 同一模板的多份副本（用户复制过模块）不影响判定：比较的是 id 集合而不是
   * 实例数量，「全部模块 + 一份复制的 KPI」仍然算「全部模块」。
   */
  const activePreset = useMemo<PresetId | null>(() => {
    const have = new Set(dash.instances.map((i) => i.id));
    for (const p of PRESETS) {
      if (p.modules.length !== have.size) continue;
      if (p.modules.every((id) => have.has(id))) return p.id;
    }
    return null;
  }, [dash.instances]);

  return (
    <div className="space-y-3">
      {/*
        §4.94 首页页头。

        其余 11 个页面打开时都是「20px 粗体标题 + 12px 副标题 + 右侧动作区」，
        只有首页直接把卡片堆上来 —— 没有视觉起点，第一眼看到的就是一堆同级
        面板，这也是「界面太普通」最直接的一条。这里把首页补齐，并顺手把
        「预设 / 动效 / 锁定 / 重置」这四个页面级控制从下面的工具条搬到页头
        右侧：工具条留给「模块管理」这种只跟栅格编辑有关的开关，层级才分得开。

        标题必须用与其余页面**完全相同**的 class 串（20px / font-bold /
        tracking-tight / text-ink）：index.css 里那条 h1 的 accent 短柱用的是
        属性选择器整串匹配，class 串一致才能自动命中，不用再写一份样式。
        页头必须与 `.rg-dash` 是兄弟节点，不能包住栅格 —— 栅格宽度是靠
        容器 ref 测量的，多一层 flex 父级会改变测量结果。
      */}
      {/*
        §4.213：这一行的 7 个控件原来是全站唯一一组手写 26px 小号
        （`h-[26px] rounded-lg px-2 text-[11.5px]`），其余 11 页的页头动作区
        都是 32px 标准高度（`btn-apple-*` 实测 32.35px，`h-8` 的「刷新状态」
        32px）。后果有两个：
          · 首页页头 86px —— 十二页页头高度里唯一的孤值（其余 48/92/94），
            因为动作行只有 26px 高，比别的页矮 6px；
          · 26px 的可点区域低于本项目 32px 的按钮基线，四个预设按钮
            挤在一起时目标过小。
        统一到 `h-8`（32px）+ `rounded-[10px]`（与 `btn-apple-*` 同圆角）+
        `text-[12px]`（与 `h-8` 的「刷新状态」同字号）。图标按钮同步 26×26 → 32×32。
        实测：动作行 399×26 → 422×32，页头 86 → 92，十二页收敛为 48/92/94 三档；
        760/900/1300 宽下仍是单行 48（动作组变宽 22px 不影响换行临界点）。
      */}
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          <h1 className="text-[20px] font-bold tracking-tight text-ink">运行概览</h1>
          <p className="text-[12px] text-muted">
            站点、账号与流量的实时总览 · 布局与动效都按块定制
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          {PRESETS.map((p) => (
            <button
              key={p.id}
              type="button"
              onClick={() => usePreset(p.id)}
              title={p.desc}
              aria-pressed={activePreset === p.id}
              className={`inline-flex h-8 items-center rounded-[10px] border px-2 text-[12px] font-medium transition-[color,background-color,border-color,opacity,box-shadow,transform] ${
                activePreset === p.id
                  ? 'border-sky-400/60 bg-sky-500/10 text-sky-600 dark:text-sky-400'
                  : 'border-hairline/70 bg-elevated/70 text-muted hover:border-sky-400/50 hover:text-ink'
              }`}
            >
              {p.name}
            </button>
          ))}
          {/*
            §4.185：下面三个按钮（动效 / 锁定 / 模块管理）都有**可见的激活态**
            （sky 或 amber 的边框 + 底色 + 文字色），但原来一个 aria 状态都没有，
            读屏器只能读到一个普通按钮。实测点击锁定前后 title 从「锁定布局」变成
            「解锁布局」，DOM 里 aria-pressed / aria-expanded 全是 null —— 状态的
            唯一载体是 title 文案和图标颜色，纯视觉。补上：
              · 动效 / 模块管理 打开的是面板 → aria-expanded + aria-controls
              · 锁定是真正的双态开关 → aria-pressed
          */}
          <button
            type="button"
            onClick={() => setFxOpen(true)}
            title="逐块挑选动效（16 种，按功耗分级）"
            aria-expanded={fxOpen}
            aria-controls="rg-fx-picker"
            className={`inline-flex h-8 items-center gap-1 rounded-[10px] border px-2 text-[12px] font-medium transition-[color,background-color,border-color,opacity,box-shadow,transform] ${
              fxOpen
                ? 'border-sky-400/60 bg-sky-500/10 text-sky-600 dark:text-sky-400'
                : 'border-hairline/70 bg-elevated/70 text-muted hover:border-sky-400/50 hover:text-ink'
            }`}
          >
            <Sparkles size={14} />
            动效
          </button>
          <button
            type="button"
            onClick={() => toggleFlag('locked')}
            title={dash.locked ? '解锁布局（可拖拽/缩放）' : '锁定布局（防止误碰）'}
            aria-pressed={dash.locked === true}
            className={`grid h-8 w-8 place-items-center rounded-[10px] border transition-[color,background-color,border-color,opacity,box-shadow,transform] ${
              dash.locked
                ? 'border-amber-400/60 bg-amber-500/10 text-amber-600 dark:text-amber-400'
                : 'border-hairline/70 bg-elevated/70 text-muted hover:text-ink'
            }`}
          >
            {dash.locked ? <Lock size={14} /> : <Unlock size={14} />}
          </button>
          <button
            type="button"
            onClick={doReset}
            title="恢复默认布局"
            className="grid h-8 w-8 place-items-center rounded-[10px] border border-hairline/70 bg-elevated/70 text-muted transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:text-ink"
          >
            <RotateCcw size={14} />
          </button>
        </div>
      </header>

      {/*
        首次启动引导：没有任何分组时给出下一步，而不是让用户面对一屏 0。

        注意必须先确认 stats 已经到手再判断 —— 旧写法 `(stats?.totals?.groups || 0) === 0`
        在 stats 还是 null 的首帧同样成立，于是这张 148px 高的琥珀色卡片会先闪出来，
        等 /api/stats 回来才因为「站点数不为 0」被摘掉，整块网格被往下推了 148px 再弹回去。
        加上 `stats &&` 后，首帧到数据到达之间不再出现这张卡片，网格位置恒定。
      */}
      {/* §4.108：padding 体系收口。全站 .apple-card 63 处里页面级内容卡统一 p-4，
          紧凑单行条统一 px-4 py-3。下面这张空态卡原来是 p-3.5，是「内容卡却按
          紧凑条留白」的孤立一档 —— 卡里有 h2 + 说明 + 按钮三行，左右 14px 比
          同类卡窄 2px，标题的左边界与上下卡的正文对不齐。 */}
      {stats && (stats.totals?.groups || 0) === 0 && (
        <div className="apple-card space-y-2 border-amber-400/40 bg-amber-500/5 p-4">
          <div className="flex flex-wrap items-center gap-2">
            {/* §4.107：卡内标题统一到 14px。 */}
            <h2 className="text-[14px] font-semibold text-ink">还没有接入任何站点</h2>
            <span className="text-[11.5px] text-muted">当前是一份全新的空配置，只在本机运行，不含任何密钥</span>
          </div>
          <div className="flex flex-wrap gap-2">
            {isTauri() && (
              <button
                type="button"
                className="btn-apple-secondary"
                onClick={() => {
                  void (async () => {
                    try {
                      const ok = await switchConfigFile();
                      if (ok) onToast('正在切换到所选配置，应用即将重启…');
                    } catch (e: any) {
                      onToast(e?.message || String(e), 'bad');
                    }
                  })();
                }}
              >
                导入现有配置
              </button>
            )}
            <button
              type="button"
              className="btn-apple-secondary"
              onClick={() => onNavigate('groups')}
            >
              手动添加站点
            </button>
            <button
              type="button"
              className="btn-apple-secondary"
              onClick={() => onNavigate('subscriptions')}
            >
              用登录态反代接入
            </button>
          </div>
          <p className="text-[11.5px] leading-relaxed text-muted">
            已有旧配置（gateway_config.json）时点「导入现有配置」，选择后应用自动重启并沿用那份数据，
            不会复制、不会覆盖你原来的文件。
          </p>
        </div>
      )}

      {/*
        §4.94 模块管理工具条：页面级的四个控制（预设 / 动效 / 锁定 / 重置）
        已上移到页头右侧，这里只留「模块管理」这个跟栅格编辑直接相关的开关
        与说明文案。工具条比页头弱一级 —— 11.5px、muted，不再和标题抢注意力。
      */}
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={() => setManageOpen((v) => !v)}
          aria-expanded={manageOpen}
          aria-controls="rg-module-manage"
          className={`inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11.5px] font-medium transition-[color,background-color,border-color,opacity,box-shadow,transform] ${
            manageOpen
              ? 'border-sky-400/60 bg-sky-500/10 text-sky-600 dark:text-sky-400'
              : 'border-hairline/70 bg-elevated/70 text-muted hover:text-ink'
          }`}
        >
          <LayoutGrid size={13} />
          模块管理
          <span className="rounded-full bg-elevated px-1.5 text-[10px] font-semibold text-muted">
            {dash.instances.length} 块
          </span>
          {idleTemplates.length > 0 && (
            <span className="rounded-full bg-amber-500/20 px-1.5 text-[10px] font-semibold text-amber-600 dark:text-amber-400">
              {idleTemplates.length} 未放置
            </span>
          )}
        </button>
        <span className="text-[11px] text-muted">
          {dash.locked
            ? '布局已锁定：解锁后可拖拽/缩放 · 双击标题可改名'
            : '拖拽标题栏重排 · 四边四角缩放 · 双击标题改名'}
        </span>
      </div>

      {/* §4.108：模块管理面板同样是内容卡（h2「已放置 N 块」+ 胶囊列表），
          原来跟空态卡一样用 p-3.5，一起收到 p-4。 */}
      {manageOpen && (
        <div id="rg-module-manage" className="apple-card space-y-3 p-4" role="group" aria-label="模块管理">
          {/* §4.194：面板本身原来没有 role、没有名字 —— `aria-controls` 指过来之后
              读屏器只是落到一堆裸按钮上，不知道这是一块什么区域。这里补 role=group +
              aria-label；两个分区再用 aria-labelledby 各自认领自己的 h2，
              于是「已放置」与「积木库」在结构上分得开，而不是 42 个按钮连成一片。 */}
          {/* 已放置的积木：逐块列出，可单独移除或复制 */}
          <div className="space-y-2" role="group" aria-labelledby="rg-mm-placed">
            <div className="flex items-center justify-between">
              <h2 id="rg-mm-placed" className="text-[13px] font-semibold text-ink">已放置 {dash.instances.length} 块</h2>
              <span className="text-[11px] text-muted">同一模板放多块时，每块可以看不同的样子</span>
            </div>
            <div className="flex flex-wrap gap-1.5">
              {dash.instances.map((inst) => {
                const def = MODULE_MAP.get(inst.id);
                return (
                  <span
                    key={inst.key}
                    className="inline-flex items-center gap-1 rounded-lg border border-sky-400/40 bg-sky-500/8 py-1 pl-2 pr-1 text-[11.5px] text-ink"
                  >
                    <span className="font-medium">{inst.title?.trim() || def?.title || inst.id}</span>
                    {inst.title?.trim() && (
                      <span className="text-[10px] text-muted">{def?.title ?? inst.id}</span>
                    )}
                    {inst.key !== inst.id && (
                      <span className="font-mono text-[10px] text-muted">#{inst.key.split('-').slice(1).join('-')}</span>
                    )}
                    <button
                      type="button"
                      onClick={() => onDuplicate(inst.key)}
                      title="复制这一块（形态一起带走）"
                      /* §4.194：面板里这一排也是 14 个同名按钮，与卡片内同族。 */
                      aria-label={`复制「${inst.title?.trim() || def?.title || inst.id}」这一块`}
                      className="grid h-5 w-5 place-items-center rounded text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-ink"
                    >
                      <Copy size={11} />
                    </button>
                    <button
                      type="button"
                      onClick={() => onRemove(inst.key)}
                      title="移除这一块"
                      /* §4.194：同上，带上被移除的那一块标题。 */
                      aria-label={`移除「${inst.title?.trim() || def?.title || inst.id}」这一块`}
                      className="grid h-5 w-5 place-items-center rounded text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-ink"
                    >
                      <X size={11} />
                    </button>
                  </span>
                );
              })}
            </div>
          </div>

          <div className="h-px bg-hairline/60" />

          {/* 可添加的模板：每个模板显示已放数量，点一下就再放一块 */}
          <div className="space-y-2" role="group" aria-labelledby="rg-mm-lib">
            <div className="flex items-center justify-between">
              <h2 id="rg-mm-lib" className="text-[13px] font-semibold text-ink">积木库</h2>
              <span className="text-[11px] text-muted">共 {MODULES.length} 个模板 · 点一下再加一块</span>
            </div>
            <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-3 lg:grid-cols-4">
              {MODULES.map((m) => {
                const n = placedCount.get(m.id) ?? 0;
                return (
                  <button
                    key={m.id}
                    type="button"
                    onClick={() => onAdd(m.id)}
                    className={`group/card flex items-start gap-2 rounded-xl border px-2.5 py-1.5 text-left transition-[color,background-color,border-color,opacity,box-shadow,transform] ${
                      n > 0
                        ? 'border-hairline/60 bg-elevated/50 hover:border-sky-400/50'
                        : 'border-hairline/50 bg-elevated/30 hover:border-sky-400/50 hover:bg-elevated/60'
                    }`}
                  >
                    <span
                      className={`mt-1 grid h-4 w-4 shrink-0 place-items-center rounded-full ${
                        n > 0 ? 'bg-sky-500/15 text-sky-500' : 'bg-elevated text-muted/60'
                      }`}
                    >
                      {n > 0 ? (
                        <span className="text-[9px] font-bold leading-none">{n}</span>
                      ) : (
                        <Plus size={10} />
                      )}
                    </span>
                    <span className="min-w-0">
                      <span className="block truncate text-[12px] font-semibold text-ink">{m.title}</span>
                      <span className="block truncate text-[10.5px] text-muted">{m.desc}</span>
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        </div>
      )}

      {/* 逐块动效面板 */}
      {fxOpen && (
        <FxPicker
          instances={dash.instances}
          motion={motion}
          onSetFx={onSetFx}
          onClose={() => setFxOpen(false)}
        />
      )}

      {/* 栅格布局 */}
      <div ref={containerRef as React.Ref<HTMLDivElement>} className="rg-dash w-full">
        {mounted && width > 0 ? (
          <ResponsiveGridLayout
            width={width}
            layouts={layouts}
            // 关掉 RGL 的「按断点各存一份」：四断点共用同一份布局（见 lib/dashboard.ts）。
            // 不关的话它会在跨断点时自己生成/切换另一份布局，绕过我们的持久化。
            breakpoint={FIXED_BP}
            breakpoints={BREAKPOINTS}
            cols={COLS}
            rowHeight={ROW_HEIGHT}
            margin={GRID_MARGIN}
            containerPadding={[0, 0]}
            dragConfig={{ enabled: !dash.locked, handle: '.drag-handle', cancel: '.no-drag' }}
            resizeConfig={{
              enabled: !dash.locked,
              handles: ['n', 's', 'e', 'w', 'ne', 'nw', 'se', 'sw'],
            }}
            onLayoutChange={onLayoutChange}
            onDragStop={onDragStop}
            onResize={onResize}
            onResizeStop={onResizeStop}
          >
            {dash.instances.map((inst) => {
              const def = MODULE_MAP.get(inst.id);
              return (
                <div key={inst.key}>
                  {/* 动效层加在内层：外层被 react-grid-layout 用 transform 定位，
                      同一元素叠两个 transform 会互相覆盖。
                      外壳**不要**加 overflow-hidden：hoverLift 会把卡片上移 4px 并投阴影，
                      外壳裁切会让它变成"被切掉一条头"、阴影整块消失。裁切职责交给
                      .apple-card / .fx-layer 自己（它们都是 overflow-hidden）。 */}
                  <FxCard fx={resolveFx(inst.fx, motion)} className="h-full w-full">
                    {renderInstance(inst)}
                  </FxCard>
                  {/* 缩放时淡入的尺寸气泡；minW/minH 写进 data-*，供 onResize 判"已到底" */}
                  <span
                    className="rg-size-bubble"
                    aria-hidden
                    data-minw={def?.minW}
                    data-minh={def?.minH}
                  />
                </div>
              );
            })}
          </ResponsiveGridLayout>
        ) : (
          <div className="grid place-items-center py-16 text-[12px] text-muted">正在测量布局…</div>
        )}
      </div>
    </div>
  );
}
