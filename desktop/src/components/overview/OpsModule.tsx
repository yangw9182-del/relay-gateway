import { useCallback, useEffect, useRef, useState } from 'react';
import { Bolt, CalendarCheck, Globe, Network, RefreshCw, Terminal } from 'lucide-react';
import { ModuleShell } from './ModuleShell';
import { KBD_PALETTE } from '../../lib/platform';
import type { OverviewCtx } from './shared';

/**
 * ⑨ 常用运维：6 个一键动作。
 *
 * 「全部换绑」会清掉所有账号当前的绑定出口，属于不可撤销的批量动作，
 * 因此单独标记 `confirm`：第一次点击只「武装」（卡片变红、文案换成确认语），
 * 3.2 秒内再点一次才真正执行，超时/点到别的卡片自动解除。
 * 其余 5 项都是幂等只读或可重跑动作，保持一键。
 */
export function OpsModule({ ctx }: { ctx: OverviewCtx }) {
  const { onNavigate, onAction } = ctx;

  const quickOps: Array<{
    title: string;
    desc: string;
    icon: typeof Bolt;
    run: () => void;
    confirm?: string;
  }> = [
    /* §4.176：说明文案统一收到 4~6 个汉字。卡片被拖到 minW（6 列 = 289px 卡宽）时
       2 列布局的说明列只有 64px，原来那批 8~10 字文案（「对代理节点批量测速」94.5px、
       「发送测试消息检查路由」105px）会被 truncate 吃掉一半。现在每条都 ≤63px：
       入账并签到 52.5 / 节点批量测速 63 / 刷新配置文件 63 / 发消息验路由 63 /
       同步新出口 52.5 / 清空账号出口 63。标题保留原词，语义由 title 承担。 */
    {
      title: '一键签到',
      desc: '入账并签到',
      icon: CalendarCheck,
      run: () => onNavigate('checkin'),
    },
    { title: '测速出口', desc: '节点批量测速', icon: Bolt, run: () => onAction('verify') },
    { title: '热重载配置', desc: '刷新配置文件', icon: RefreshCw, run: () => onAction('reload') },
    { title: '在线试调', desc: '发消息验路由', icon: Terminal, run: () => onAction('test') },
    { title: '拉取新出口', desc: '同步新出口', icon: Globe, run: () => onAction('fetch') },
    {
      title: '全部换绑',
      desc: '清空账号出口',
      icon: Network,
      run: () => onAction('rebind'),
      confirm: '确认全部换绑',
    },
  ];

  const [armed, setArmed] = useState<string | null>(null);
  const timer = useRef<number | null>(null);

  const clearTimer = useCallback(() => {
    if (timer.current !== null) {
      window.clearTimeout(timer.current);
      timer.current = null;
    }
  }, []);

  useEffect(() => () => clearTimer(), [clearTimer]);

  const run = (a: (typeof quickOps)[number]) => {
    if (!a.confirm) {
      clearTimer();
      setArmed(null);
      a.run();
      return;
    }
    if (armed !== a.title) {
      clearTimer();
      setArmed(a.title);
      timer.current = window.setTimeout(() => setArmed(null), 3200);
      return;
    }
    clearTimer();
    setArmed(null);
    a.run();
  };

  return (
    <ModuleShell
      title="常用运维"
      sub={`${KBD_PALETTE} 打开完整命令板`}
      bodyClass="p-3"
    >
      {/* 6 个按钮，数量恒定 —— 列数不交给 auto-fit。
          早先 auto-fit + minmax(clamp(112px,34cqi,148px),1fr) 在 760/900 宽下会排出
          4 列或 5 列，于是第二行只剩 2 个或 1 个按钮（Ragged last row），
          看起来像「搭积木」散了一角。这里按容器宽度只保留三种**能整除 6** 的档：
          2 列（<380px，低于主窗口下界，仅兜底）、3 列（默认 519px）、6 列（宽卡一行）。
          三档全部整除 6，任何宽度下都不会出现残缺行。 */}
      <div className="grid rg-grid-fit-md ops-grid gap-2">
        {quickOps.map((a) => {
          const Icon = a.icon;
          const isArmed = armed === a.title;
          return (
            <button
              key={a.title}
              type="button"
              onClick={() => run(a)}
              aria-pressed={a.confirm ? isArmed : undefined}
              className={`ops-btn flex items-center gap-2.5 rounded-xl border px-2.5 py-2 text-left transition-[color,background-color,border-color,opacity,box-shadow,transform] active:scale-[0.98] ${
                isArmed
                  ? 'border-rose-500/50 bg-rose-500/10'
                  : 'border-hairline/65 bg-elevated/60 hover:border-sky-400/40 hover:bg-elevated'
              }`}
            >
              <span
                className={`grid h-7 w-7 shrink-0 place-items-center rounded-lg bg-surface shadow-sm ring-1 ring-hairline/70 ${
                  isArmed ? 'text-rose-500' : 'text-sky-500'
                }`}
              >
                <Icon size={14} />
              </span>
              <span className="min-w-0">
                <span className="block truncate rg-t-md font-semibold text-ink">
                  {isArmed ? a.confirm : a.title}
                </span>
                <span className="block truncate rg-t-xs text-muted">
                  {isArmed ? '再点确认（不可撤销）' : a.desc}
                </span>
              </span>
            </button>
          );
        })}
      </div>
    </ModuleShell>
  );
}
