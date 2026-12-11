import { Bolt, CalendarCheck, Globe, Network, RefreshCw, Terminal } from 'lucide-react';
import { ModuleShell } from './ModuleShell';
import type { OverviewCtx } from './shared';

/** ⑨ 常用运维：6 个一键动作 */
export function OpsModule({ ctx }: { ctx: OverviewCtx }) {
  const { onHide, onNavigate, onAction } = ctx;

  const quickOps = [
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
    { title: '全部换绑', desc: '清空账号当前绑定出口', icon: Network, run: () => onAction('rebind') },
  ];

  return (
    <ModuleShell
      title="常用运维"
      sub="⌘K 打开完整命令板"
      bodyClass="p-3"
      onHide={() => onHide('ops')}
    >
      {/* 阈值 140px：模块 6 列宽（约 353px）时排成 2 列，按钮文字完整不截断；
          被拖到 4 列宽（232px）时自动退化成 1 列，靠 body 滚动兜底。 */}
      <div className="grid grid-cols-[repeat(auto-fit,minmax(140px,1fr))] gap-2">
        {quickOps.map((a) => {
          const Icon = a.icon;
          return (
            <button
              key={a.title}
              type="button"
              onClick={a.run}
              className="flex items-center gap-2.5 rounded-xl border border-hairline/65 bg-elevated/60 px-2.5 py-2 text-left transition hover:border-sky-400/40 hover:bg-elevated active:scale-[0.98]"
            >
              <span className="grid h-7 w-7 shrink-0 place-items-center rounded-lg bg-surface text-sky-500 shadow-sm ring-1 ring-hairline/70">
                <Icon size={14} />
              </span>
              <span className="min-w-0">
                <span className="block truncate text-[12px] font-semibold text-ink">{a.title}</span>
                <span className="block truncate text-[10.5px] text-muted">{a.desc}</span>
              </span>
            </button>
          );
        })}
      </div>
    </ModuleShell>
  );
}
