import type { ViewKey } from '../types';

/**
 * §4.200 每个视图的中文名 —— 全站唯一来源。
 *
 * 之前这份名单只存在于 `components/Sidebar.tsx` 的 `GROUPS` 里（三组 12 项，
 * 每项带 `label`）。侧栏、命令面板（`App.tsx` 的 `paletteCommands`）各写一份，
 * 而**窗口标题从头到尾没人管**：`desktop/index.html` 只有静态
 * `<title>Relay Gateway</title>`，全仓 `document.title` 零命中 —— 实测十二页
 * 切过去标题全是同一个「Relay Gateway」。
 *
 * 后果是 WCAG 2.4.2（Page Titled）：读屏器按 `Insert+T` 读窗口标题时永远得到
 * 同一个字符串，用户在十二个页面之间跳来跳去也拿不到「现在在哪一页」这一
 * 最基本的信息。任务栏切换、窗口列表、无障碍的页面标题全都一样。
 *
 * 所以把名字提到 lib 里：`App.tsx` 用它写 `document.title`，`Sidebar.tsx`
 * 用它当导航文案 —— 一份表两处消费，以后加视图只改这里，不会再出现
 * 「侧栏有 12 项、命令面板只有 10 项」那种漏配（§4.197 就是这么漏的）。
 */
export const VIEW_TITLE: Record<ViewKey, string> = {
  overview: '运行概览',
  groups: '接入站点',
  accounts: '账号运维',
  subscriptions: '登录反代',
  clients: '接入客户端',
  models: '可用模型',
  logs: '监控与流水',
  callhistory: '调用历史',
  checkin: '签到中心',
  pool: '代理出口池',
  ecosystem: '生态与账本',
  plugins: '插件市场',
  settings: '设置与调试',
};

/** 应用名，窗口标题的后半段。与 `index.html` 静态 title 保持一致。 */
export const APP_TITLE = 'Relay Gateway';

/** 组合成窗口标题：`运行概览 · Relay Gateway`。 */
export function documentTitleFor(view: ViewKey): string {
  const label = VIEW_TITLE[view];
  return label ? `${label} · ${APP_TITLE}` : APP_TITLE;
}
