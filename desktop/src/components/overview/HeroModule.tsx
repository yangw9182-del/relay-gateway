import { Bolt, CalendarCheck, CopyPlus, GripVertical, KeyRound, RefreshCw, X, Zap } from 'lucide-react';
import { fmtMs } from '../../lib/format';
import { getEntryKey } from '../../lib/api';
import { Pill } from '../Controls';
import { CopyChip, EditableTitle } from './ModuleShell';
import { Aurora, Magnetic, StatusOrb } from '../Interactions';
import { useInstanceScope } from './InstanceContext';
import type { OverviewCtx } from './shared';

/** ① 控制总览：入口地址 / 密钥 / 快捷动作 */
export function HeroModule({ ctx }: { ctx: OverviewCtx }) {
  const { stats, listen, onAction, onNavigate, copiedKey, copyItem } = ctx;
  const scope = useInstanceScope();
  const entryKey = getEntryKey();
  const baseEndpoint = `http://${listen || '127.0.0.1:8788'}/v1`;
  const maskedEntryKey = entryKey
    ? entryKey.length > 10
      ? `${entryKey.slice(0, 6)}••${entryKey.slice(-4)}`
      : `${entryKey.slice(0, 3)}•••`
    : '';
  const stRes = stats?.selftest;

  return (
    <div className="apple-card rg-hero-card group relative flex h-full flex-col overflow-hidden">
      <div className="drag-handle flex shrink-0 cursor-grab items-center justify-between gap-2 px-3 py-1.5 active:cursor-grabbing">
        <GripVertical size={13} className="shrink-0 text-muted/25 transition group-hover:text-muted/70" />
        {/* 这组按钮原来是 shrink-0：卡片被拖窄到一个标题都放不下时，按钮组会
            顶出卡片右边界（父级 overflow-hidden 直接切掉一半图标）。
            改成可收缩 + min-w-0，窄卡下按钮先让位，而不是把布局顶破。 */}
        <div className="no-drag ml-auto flex min-w-0 items-center gap-1">
          {scope && (
            <button
              type="button"
              onClick={scope.duplicate}
              title="复制这一块（形态一起带走）"
              className="grid h-6 w-6 place-items-center rounded-md text-muted/50 opacity-0 transition hover:bg-elevated hover:text-ink group-hover:opacity-100"
            >
              <CopyPlus size={13} />
            </button>
          )}
          {scope && (
            <button
              type="button"
              onClick={scope.remove}
              title="移除这一块（可从「模块管理」加回来）"
              className="grid h-6 w-6 place-items-center rounded-md text-muted/50 transition hover:bg-elevated hover:text-ink"
            >
              <X size={13} />
            </button>
          )}
        </div>
      </div>
      <Aurora />
      {/* 默认 12 栅格 × h=10 时这块只有 181px，而标题 + 三行要点 + 按钮组在
          窄窗口下会折成两行、比可用高度多出 5px，卡片又是 overflow-hidden，
          于是按钮底边被切掉。用略紧的纵向间距把那 5px 收回，同时把 minH 抬到 10
          （见 dashboard.ts），避免用户把它压到连标题都放不下。
          这块**不走 ModuleShell**（自绘卡片），所以滚动层要自己加：以前没有
          overflow-y-auto，用户把高度压到 minH 以下或窗口很窄时，按钮组会被
          卡片本体的 overflow-hidden 直接切掉（实测最小尺寸下裁掉 52px，且没有任何
          滚动条提示）。加 overflow-y-auto 后退化成内部滚动，内容永远可达。
          下方 padding 收到 pb-1、外层 gap 收到 gap-1.5：默认宽度下按钮组会折到
          第二行，底边刚好落在可用高度 142px 处；若保留 p-4/p-5 的 16/20px
          下内边距 + gap-2，scrollHeight 会比 clientHeight 多 6px，平白挂出一条
          滚动条。收紧后刚好 142 == 142，默认布局不出现滚动条。
          内边距改用 cqi 而不是 `sm:` 前缀：`sm:` 判的是**视口**宽度，而这块卡片可以被
          拖到 6 栅格（约 360px）宽——视口仍是 1200px，于是 20px 的水平内边距照旧生效，
          窄卡里内容被挤到只剩 340px 可用宽度，按钮组折得比预期更碎。改成
          clamp(12px, 4cqi, 20px) 后，默认宽度（≥500px 卡宽）取到的仍是原来的 20px/12px，
          与上面的 142px 计算完全一致；卡被拖窄时才连续收敛到 12px。 */}
      <div className="relative flex min-h-0 flex-1 flex-wrap content-start items-start justify-between gap-1.5 overflow-y-auto overflow-x-hidden pb-1 pl-[clamp(12px,4cqi,20px)] pr-[clamp(12px,4cqi,20px)] pt-[clamp(9px,2.6cqi,12px)]">
        <div className="min-w-0 space-y-1.5">
          <EditableTitle value={scope?.title} fallback="控制总览" size="rg-t-hero rg-hero-title tracking-tight" />
          <div className="flex flex-wrap items-center gap-2">
            <Pill tone={stats ? 'ok' : 'warn'}>
              <StatusOrb ok={!!stats} />
              {stats ? '服务运行中' : '等待连接'}
            </Pill>
            <Pill tone="info">{stats?.settings?.balance_pool || 'round-robin'}</Pill>
            {stRes && (
              <Pill tone={stRes.ok ? 'ok' : 'bad'}>
                {stRes.ok ? `自检正常 · ${fmtMs(stRes.ms)}` : `自检异常 HTTP ${stRes.status}`}
              </Pill>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-2 rg-t-md text-muted">
            <span>接入地址</span>
            <CopyChip
              text={baseEndpoint}
              label="接口地址"
              copied={copiedKey === 'endpoint'}
              onCopy={(t, l) => copyItem('endpoint', t, l)}
            >
              {baseEndpoint}
            </CopyChip>
            <span>入口密钥</span>
            {entryKey ? (
              <CopyChip
                text={entryKey}
                label="入口密钥 KEY"
                copied={copiedKey === 'entrykey'}
                onCopy={(t, l) => copyItem('entrykey', t, l)}
              >
                <KeyRound size={11} className="text-sky-500" />
                {maskedEntryKey}
              </CopyChip>
            ) : (
              <span className="font-mono rg-t-md">无密码直连（免 Bearer）</span>
            )}
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button type="button" className="btn-apple-secondary" onClick={() => onAction('test')}>
            <Zap size={14} className="text-sky-500" />
            快速自检
          </button>
          <button type="button" className="btn-apple-secondary" onClick={() => onAction('verify')}>
            <Bolt size={14} className="text-amber-500" />
            测速出口池
          </button>
          <button type="button" className="btn-apple-secondary" onClick={() => onAction('reload')}>
            <RefreshCw size={14} />
            热重载
          </button>
          <Magnetic strength={5}>
            <button type="button" className="btn-apple-primary" onClick={() => onNavigate('checkin')}>
              <CalendarCheck size={14} />
              打开签到中心
            </button>
          </Magnetic>
        </div>
      </div>
    </div>
  );
}
