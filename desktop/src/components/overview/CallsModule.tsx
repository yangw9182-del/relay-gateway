import { ChevronRight } from 'lucide-react';
import { fmtMs } from '../../lib/format';
import { AppleCheckbox, Pill } from '../Controls';
import { CallsTable } from '../CallsTable';
import { ModuleShell } from './ModuleShell';
import type { OverviewCtx } from './shared';

/** ⑦ 最近调用：实时明细（只看失败可选） */
export function CallsModule({
  ctx,
  onlyFail,
  onToggleOnlyFail,
}: {
  ctx: OverviewCtx;
  onlyFail: boolean;
  onToggleOnlyFail: (v: boolean) => void;
}) {
  const { stats, onNavigate, onInspect } = ctx;
  const allCalls = stats?.calls || [];
  const calls = allCalls.filter((c) => !onlyFail || !c.ok).slice(0, 20);
  const recentOk = allCalls.filter((c) => c.ok).length;
  const recentFail = allCalls.length - recentOk;
  const recentAvgMs = allCalls.length
    ? Math.round(allCalls.reduce((a, c) => a + (c.ms || 0), 0) / allCalls.length)
    : 0;

  return (
    <ModuleShell
      title="最近调用"
      bodyClass="p-0"
      actions={
        <>
          {allCalls.length > 0 && (
            <div className="flex items-center gap-1 font-mono rg-t-xs">
              <Pill tone="ok">✓{recentOk}</Pill>
              {recentFail > 0 && <Pill tone="bad">✗{recentFail}</Pill>}
              <span className="text-muted">均{fmtMs(recentAvgMs)}</span>
            </div>
          )}
          <AppleCheckbox checked={onlyFail} onChange={onToggleOnlyFail} label="只看失败" />
          {/* §4.180：这个跳转按钮一直漏了 `rg-navbtn` 标记类。
              其余模块的「查看全部 ›」都是 `btn-apple-ghost rg-navbtn`，
              而 `.rg-dash .rg-actions` 是 flex-wrap: nowrap + overflow: visible
              （§4.127 为焦点环改的），窄卡里靠容器查询逐级 display: none 收按钮；
              没有这个类，400px 那条规则收不住它 —— 实测 139px 卡（minW=3）里
              它连同后面的移除图标一路顶出卡片右边界 26px（card scrollWidth 164
              vs clientWidth 137），多出来的宽度还让整块出现横向滚动条。 */}
          <button
            type="button"
            onClick={() => onNavigate('logs')}
            className="rg-navbtn inline-flex items-center gap-0.5 rg-t-md font-medium text-sky-500 underline decoration-transparent transition-colors duration-150 hover:decoration-current"
          >
            全部流水 <ChevronRight size={13} />
          </button>
        </>
      }
    >
      <div className="max-h-full overflow-auto">
        <CallsTable label="最近调用" rows={calls} compact onInspectSite={onInspect} />
      </div>
    </ModuleShell>
  );
}
