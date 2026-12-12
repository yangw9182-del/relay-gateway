import { useCallback, useEffect, useRef, useState } from 'react';
import { Bolt, CalendarCheck, Globe, Network, RefreshCw, Terminal } from 'lucide-react';
import { ModuleShell } from './ModuleShell';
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
    {
      title: '一键签到',
      desc: '查看入账并立即触发签到',
      icon: CalendarCheck,
      run: () => onNavigate('checkin'),
    },
    { title: '测速出口', desc: '对代理节点批量测速', icon: Bolt, run: () => onAction('verify') },
    { title: '热重载配置', desc: '刷新 gateway_config.json', icon: RefreshCw, run: () => onAction('reload') },
    { title: '在线试调', desc: '发送测试消息检查路由', icon: Terminal, run: () => onAction('test') },
    { title: '拉取新出口', desc: '从节点源同步新代理 IP', icon: Globe, run: () => onAction('fetch') },
    {
      title: '全部换绑',
      desc: '清空账号当前绑定出口',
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
      sub="⌘K 打开完整命令板"
      bodyClass="p-3"
    >
      {/* 阈值 140px：模块 6 列宽（约 353px）时排成 2 列，按钮文字完整不截断；
          被拖到 4 列宽（232px）时自动退化成 1 列，靠 body 滚动兜底。 */}
      <div className="grid grid-cols-[repeat(auto-fit,minmax(140px,1fr))] gap-2">
        {quickOps.map((a) => {
          const Icon = a.icon;
          const isArmed = armed === a.title;
          return (
            <button
              key={a.title}
              type="button"
              onClick={() => run(a)}
              aria-pressed={a.confirm ? isArmed : undefined}
              className={`flex items-center gap-2.5 rounded-xl border px-2.5 py-2 text-left transition active:scale-[0.98] ${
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
                <span className="block truncate text-[12px] font-semibold text-ink">
                  {isArmed ? a.confirm : a.title}
                </span>
                <span className="block truncate text-[10.5px] text-muted">
                  {isArmed ? '再点一次立即执行，不可撤销' : a.desc}
                </span>
              </span>
            </button>
          );
        })}
      </div>
    </ModuleShell>
  );
}
