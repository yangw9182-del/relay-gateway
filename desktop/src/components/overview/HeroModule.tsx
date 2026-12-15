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
        <GripVertical size={13} className="shrink-0 text-muted/25 transition-[color,background-color,border-color,opacity,box-shadow,transform] group-hover:text-muted/70" />
        {/* 这组按钮原来是 shrink-0：卡片被拖窄到一个标题都放不下时，按钮组会
            顶出卡片右边界（父级 overflow-hidden 直接切掉一半图标）。
            改成可收缩 + min-w-0，窄卡下按钮先让位，而不是把布局顶破。 */}
        <div className="no-drag ml-auto flex min-w-0 items-center gap-1">
          {scope && (
            <button
              type="button"
              onClick={scope.duplicate}
              title="复制这一块（形态一起带走）"
              /* §4.194：与 ModuleShell 同族缺陷。这块不走 ModuleShell（自绘卡片），
                 所以标题只能写死模板名 —— hero 的标题不支持自定义。 */
              aria-label="复制「控制总览」这一块"
              className="grid h-6 w-6 place-items-center rounded-md text-muted/50 opacity-0 transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:bg-elevated hover:text-ink focus-visible:pointer-events-auto focus-visible:opacity-100 group-hover:opacity-100"
            >
              <CopyPlus size={13} />
            </button>
          )}
          {scope && (
            <button
              type="button"
              onClick={scope.remove}
              title="移除这一块（可从「模块管理」加回来）"
              /* §4.194：见上，去掉「移除」这一类重名的最危险一条（错点会丢整块布局）。 */
              aria-label="移除「控制总览」这一块"
              className="grid h-6 w-6 place-items-center rounded-md text-muted/50 transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:bg-elevated hover:text-ink"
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
      {/* §4.204：`rg-hero-body` 是给 index.css 里那条容器查询留的锚点。
          上面的 overflow-y-auto 只保证「内容可达」，不保证「不用滚」。实测把卡宽
          从 590 一路压到 290（hero 的 minW 就是 6 栅格，289px 是用户真能拖到的
          宽度），正文溢出 53~55px —— 这块卡天生只有 142px 可用高，而左右两块在
          窄宽下必然各占一行：右列是 shrink-0 的 clamp(220px,…)，左块又有 110px
          下限，220 + 110 + 6 大于 289，flex-wrap 只能折行，104 + 6 + 73 = 183。
          于是窄卡里常年挂着一根内部滚动条，正是「缩小放大看着很别扭」的来源。
          修法在 CSS：容器查询 ≤560px 时右列从 2×2 改成 4 列单行（折行消失）、
          纵向间距收到 3px，17 档宽度实测溢出全为 0。这里只负责提供类名。 */}
      <div className="rg-hero-body relative flex min-h-0 flex-1 flex-wrap content-start items-start justify-between gap-1.5 overflow-y-auto overflow-x-hidden pb-1 pl-[clamp(12px,4cqi,20px)] pr-[clamp(12px,4cqi,20px)] pt-[clamp(9px,2.6cqi,12px)]">
        {/* 左块显式 flex-1 basis-0：原来是默认 flex:0 1 auto（basis=内容宽 462px），
            在 960 宽（hero 卡 679px）下 462 + 右列 258 + 6 间隙 > 可用 655px，
            于是右列被整体折到第二行 —— 卡片内部 142px 高装不下，scrollHeight
            183 平白挂出滚动条，右侧按钮面板也不在标题这一行。
            basis-0 后左块吃掉剩余宽度（960 下 373px、1440 下 681px），
            实测五档均 142 == 142、横向 0 溢出，左块内容无截断。

            §4.177：min-w-0 改成 min-w-[110px]。hero 的 minW 是 6，871 主窗下 6 栅格
            只有 289px 卡宽、正文 249px，而右侧动作区是 shrink-0 的
            `clamp(220px, 38cqi, 430px)` —— 220 + 6 间隙把左块挤到只剩 **29px**。
            标题「控制总览」是 `truncate`，29px 里 clientWidth 归零（实测 cw 0 / sw 66），
            于是卡头标题整个消失；同时 4 个字被逐字折行，内容自然高冲到 256px，
            正文 142px 溢出 **114px**。给左块一个 110px 的下限后，220 + 110 + 6 放不进
            249px，动作区改为折到第二行（这是它本来设计就支持的 flex-wrap 行为），
            标题拿到 255px 完整显示，溢出同时从 114px 降到 53px（h10）/15px（h12）——
            折行虽然多占一行，但比逐字折行省得多。宽卡不受影响（w12 左块 318px、
            oy 仍 0）。 */}
        <div className="rg-hero-left min-w-[110px] flex-1 basis-0 space-y-1.5">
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

        {/* 右侧动作区：原来是单行 4 个按钮（高 32px），而左侧内容块高 88px
            —— 实测卡片内部 142px 高，「按钮下方 56px」一直是空的，中间
            还有 242px 横向空白，整张 hero 卡看着发虚。
            改成 2×2 网格填满右列的 88px：每个按钮拉到整列宽、居中，形成
            一块明确的「操作面板」，右侧不再有大片死区。窄卡（hero minW 6，
            960 宽下 679px）左块会先换行，这个网格退化成两列仍成立。 */}
        {/* §4.114：加 `rg-hero-actions` 便于 index.css 只针对这 4 个按钮做底色微调
            （卡面注色后，纯白 secondary 按钮需要退到 elevated 才立得住）。 */}
        <div className="rg-hero-actions grid w-[clamp(220px,38cqi,430px)] shrink-0 grid-cols-2 content-center gap-2 self-stretch">
          <button type="button" className="btn-apple-secondary w-full justify-center" onClick={() => onAction('test')}>
            <Zap size={14} className="text-sky-500" />
            快速自检
          </button>
          <button type="button" className="btn-apple-secondary w-full justify-center" onClick={() => onAction('verify')}>
            <Bolt size={14} className="text-amber-500" />
            {/* §4.177：「测速出口池」5 个字实测 62.5px，加上 14px 图标、6px gap、
                左右 14px 内边距 = 110.5px，而动作区每格只有 108px —— 图标被压成
                12px（比同排三个窄 2px，视觉上略歪）。收到四个字（50px）后留 10px
                余量，图标稳在 14px；文案与「常用运维」卡里的同名动作「测速出口」
                对齐，不再一处叫「测速出口池」一处叫「测速出口」。 */}
            测速出口
          </button>
          <button type="button" className="btn-apple-secondary w-full justify-center" onClick={() => onAction('reload')}>
            <RefreshCw size={14} />
            热重载
          </button>
          {/* §4.177：这一格的文案原来写「打开签到中心」。
              hero 的 2×2 动作区是 `clamp(220px, 38cqi, 430px)`，871 主窗下每格只有
              108px；`btn-apple-primary` 左右各 14px 内边距 + 6px gap + 14px 图标，
              留给文字只剩 60px，而「打开签到中心」实测 75px —— lucide 的 svg 默认
              `flex-shrink: 1`，于是被压成 **0 宽**：四个按钮里唯独这一个没有图标，
              左边缘比同排三个各空出 20px，看着像漏了一个。其余三个
              （快速自检 50 / 测速出口池 62.5 / 热重载 37.5）都装得下。
              收到四个字（50px）后图标回归 14px，仍能表达「进签到页」；这也和
              同排三个的命名长度对齐。 */}
          <Magnetic strength={5} className="w-full">
            <button type="button" className="btn-apple-primary w-full justify-center" onClick={() => onNavigate('checkin')}>
              <CalendarCheck size={14} />
              签到中心
            </button>
          </Magnetic>
        </div>
      </div>
    </div>
  );
}
