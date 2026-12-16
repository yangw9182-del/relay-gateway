import React from 'react';
import type { LucideIcon } from 'lucide-react';

export function SegmentedControl<T extends string>({
  options,
  value,
  onChange,
  sliding = true,
  ariaLabel,
}: {
  options: { value: T; label: string }[];
  value: T;
  onChange: (v: T) => void;
  /**
   * §4.135 分组名。分段控件本质是「一组互斥的切换按钮」，不是页签 ——
   * 页签语义（role="tab"）要求配套的 tabpanel 与左右方向键漫游，
   * 这里多数用法只是筛选/切视图，硬套 tab 反而会让读屏期待一套不存在的交互。
   * 因此用 role="group" + 每个按钮 aria-pressed 表达「当前选中的是哪个」。
   * 传了 ariaLabel 就读成「链式诊断，分组，已按下」这类；不传也仍是合法分组。
   */
  ariaLabel?: string;
  /**
   * 滑块指示器：选中区块以 transform 平移，而不是「旧块瞬间消失、新块瞬间出现」。
   *
   * §4.123：原来是默认关，只有「监控与流水」的页签显式打开。结果是全站 23 处
   * 分段控件里 22 处切换时高亮块硬跳 —— 这是界面上出现频率最高的控件之一，
   * 硬跳读起来像「页面重绘了一下」，也是「动效没体现出来」的一部分。
   *
   * 打开后宽度由内容决定、位置由 ResizeObserver 量，纯绝对定位于 3px 内边距里，
   * 不参与布局；按钮的 z-[1] 保证文字永远在滑块之上。留 `sliding={false}` 作为
   * 逃生口（某些极窄容器里不需要滑动感时可显式关掉）。
   */
  sliding?: boolean;
}) {
  const wrapRef = React.useRef<HTMLDivElement>(null);
  const [bar, setBar] = React.useState<{ x: number; y: number; w: number; h: number } | null>(null);

  React.useLayoutEffect(() => {
    if (!sliding) return;
    const wrap = wrapRef.current;
    if (!wrap) return;
    const measure = () => {
      const el = wrap.querySelector<HTMLElement>(`[data-seg="${CSS.escape(value)}"]`);
      if (!el) return;
      // 量按钮自身的 offset 而不是「容器高度 - 内边距」：SegmentedControl 在外层
      // 会被 .rg-actions 改写 padding（3px → 2px）和按钮高度，硬编码内边距必然错位。
      setBar({ x: el.offsetLeft, y: el.offsetTop, w: el.offsetWidth, h: el.offsetHeight });
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(wrap);
    return () => ro.disconnect();
  }, [sliding, value, options.length]);

  return (
    <div
      ref={wrapRef}
      role="group"
      aria-label={ariaLabel}
      className="rg-seg relative inline-flex rounded-[10px] border border-hairline/60 bg-elevated/90 p-[3px]"
    >
      {/* §4.123 暗色下不能沿用 `bg-surface`：外框是 `bg-elevated/90`（暗色
          obsidian 下 rgb(32 32 38)），而 surface 只有 rgb(22 22 26) —— 选中块
          比轨道还暗，读起来是「按下去」而不是「浮起来」，加上 shadow-sm 在纯黑
          背景上根本看不见。改成 9% 白叠加（实测合成后约 rgb(53 53 60)），
          比轨道亮一档，配 ring-white/10 得到与浅色一致的「凸起卡片」语义。 */}
      {sliding && bar && (
        <span
          aria-hidden
          className="rg-seg-thumb pointer-events-none absolute left-0 top-0 rounded-[7px] bg-surface shadow-sm ring-1 ring-black/[0.05] transition-[transform,width] duration-200 ease-out dark:bg-white/[0.09] dark:ring-white/[0.10]"
          style={{ transform: `translate(${bar.x}px, ${bar.y}px)`, width: bar.w, height: bar.h }}
        />
      )}
      {options.map((opt) => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            data-seg={opt.value}
            aria-pressed={active}
            onClick={() => onChange(opt.value)}
            className={`relative z-[1] h-[26px] whitespace-nowrap rounded-[7px] px-2.5 text-[12px] transition-colors duration-200 ${
              active
                ? 'font-semibold text-ink'
                : 'font-medium text-muted hover:text-ink'
            }`}
          >
            {opt.label}
          </button>
        );
      })}
    </div>
  );
}

export function AppleSwitch({
  checked,
  onChange,
  label,
  disabled,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  /**
   * §4.201 可访问名，**必填**。
   *
   * 原来是 `label?: string` + `aria-label={label || 'toggle'}` —— 一个英文兜底。
   * 全站 19 个开关里有 18 个传了中文名，唯一漏掉的「登录反代 → 账号列表」
   * （§4.201 实测）在中文界面里被读成英文 “toggle”，周围全是「启用 xxx」
   * 的中文名，读到它等于换了个语言。更要紧的是这个兜底本身会**掩盖漏传**：
   * 加一个新开关忘了传 label，`tsc` 什么都不说，缺陷静默发生。
   *
   * 改成必填后，漏传会在编译期报错 —— 和 §4.194~§4.199 同一思路：
   * 名字不该靠运行时兜底去猜。
   */
  label: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      /* §4.215：开关是 41×23，高度差 1px 到 24 —— 但这一批里唯一横向已达标、
         只差纵向的控件，统一走 rg-hit24 把命中区撑到 24px（视觉仍是 41×23）。 */
      className={`rg-hit24 relative h-[23px] w-[41px] shrink-0 rounded-full transition-colors duration-200 ${
        checked ? 'bg-emerald-500' : 'bg-black/[0.15] dark:bg-white/[0.18]'
      } ${disabled ? 'cursor-not-allowed opacity-50' : ''}`}
    >
      <span
        /* §4.237：`rg-switch-thumb` 供 index.css 在省电/关动效下把这条 200ms
           位移过渡整个摘掉（translate-x 是位移，按 L1744 的省电语义应停）。 */
        className={`rg-switch-thumb absolute left-[2px] top-[2px] h-[19px] w-[19px] rounded-full bg-white shadow-[0_2px_5px_rgba(0,0,0,0.22)] transition-transform duration-200 ${
          checked ? 'translate-x-[18px]' : 'translate-x-0'
        }`}
      />
    </button>
  );
}

export function AppleCheckbox({
  checked,
  onChange,
  label,
  ariaLabel,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  ariaLabel?: string;
}) {
  /* §4.131：视觉框是草图（sr-only 的 input + 16×16 的 span），无障碍名完全靠外层
     <label> 的 textContent。所以 label="" 的场合（表头全选、表格行内勾选）
     读屏只会念「复选框」，听不出勾的是谁。这里给 input 一个显式的 aria-label
     兜底：没传 ariaLabel 就用 label，两者都空时由调用方负责给文案。 */
  const name = ariaLabel || label;
  return (
    /* §4.151：`hover:text-ink` 没有配 transition，勾选框标签是硬切颜色。
       全站 12 页共 7 处（首页「只看失败」、签到页 5 个开关、接入站点 2 个）。
       加 150ms 颜色过渡：微交互档，只动 color，不动布局。 */
    <label className="inline-flex cursor-pointer select-none items-center gap-1.5 whitespace-nowrap text-[12px] font-medium text-muted transition-colors duration-150 hover:text-ink">
      <input
        type="checkbox"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
        aria-label={name || undefined}
        className="sr-only"
      />
      <span
        className={`grid h-4 w-4 place-items-center rounded-[5px] border transition-[color,background-color,border-color] ${
          checked
            ? 'border-zinc-900 bg-zinc-900 text-white dark:border-sky-400 dark:bg-sky-400 dark:text-zinc-950'
            : 'border-hairline bg-surface'
        }`}
      >
        {checked && (
          <svg viewBox="0 0 12 12" className="h-2.5 w-2.5 fill-none stroke-current stroke-[2.2]">
            <path d="M2.5 6.2 5 8.7 9.5 3.5" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        )}
      </span>
      <span>{label}</span>
    </label>
  );
}

export type PillTone = 'neutral' | 'ok' | 'warn' | 'bad' | 'info' | 'purple';

export function Pill({
  tone = 'neutral',
  children,
}: {
  tone?: PillTone;
  children: React.ReactNode;
}) {
  const styles: Record<PillTone, string> = {
    /* §4.104：700 档在同色系 12~15% 浅底上只有 4.5 上下（amber 4.51 /
       emerald 4.81 / rose 5.16），四套浅色主题里 graphite 与 sand 还会更低。
       统一抬到 800 档（6.3~7.7），暗色仍是 300 档。 */
    neutral: 'bg-black/[0.055] text-muted dark:bg-white/[0.08] dark:text-muted',
    ok: 'bg-emerald-500/[0.12] text-emerald-800 dark:bg-emerald-500/20 dark:text-emerald-300',
    warn: 'bg-amber-500/[0.14] text-amber-800 dark:bg-amber-500/20 dark:text-amber-300',
    bad: 'bg-rose-500/[0.12] text-rose-800 dark:bg-rose-500/20 dark:text-rose-300',
    info: 'bg-sky-500/[0.12] text-sky-800 dark:bg-sky-500/20 dark:text-sky-300',
    purple: 'bg-violet-500/[0.12] text-violet-800 dark:bg-violet-500/20 dark:text-violet-300',
  };
  return (
    <span
      className={`rg-tag inline-flex h-[21px] items-center gap-1 whitespace-nowrap rounded-full px-2.5 text-[11px] font-semibold ${styles[tone]}`}
    >
      {children}
    </span>
  );
}

export function StatCard({
  label,
  value,
  hint,
  tone = 'slate',
  icon: Icon,
  onClick,
  compact = false,
  aurora = false,
  className = '',
}: {
  label: string;
  value: React.ReactNode;
  hint?: React.ReactNode;
  tone?: 'slate' | 'green' | 'amber' | 'red' | 'blue' | 'violet';
  icon?: LucideIcon;
  onClick?: () => void;
  /** 紧凑排版：模块被拖窄、一行要塞多张卡时用（标题/数值都不会折行）。 */
  compact?: boolean;
  /* §4.210：网格项级别的类（目前只用于 `col-span-*`）。统计卡自己不知道
     所在网格有几列，而「最后一张卡在 2 列布局里落单」必须由网格项解决。 */
  className?: string;
  /** 极光底纹：给数值卡加一层缓慢流动的渐变光，用于突出关键指标。默认关。 */
  aurora?: boolean;
}) {
  const barCls: Record<string, string> = {
    slate: 'bg-zinc-400 dark:bg-zinc-500',
    green: 'bg-emerald-500',
    amber: 'bg-amber-500',
    red: 'bg-rose-500',
    blue: 'bg-sky-500',
    violet: 'bg-violet-500',
  };
  const iconCls: Record<string, string> = {
    slate: 'bg-elevated text-muted',
    green: 'bg-emerald-500/[0.12] text-emerald-600 dark:bg-emerald-500/[0.18] dark:text-emerald-300',
    amber: 'bg-amber-500/[0.12] text-amber-600 dark:bg-amber-500/[0.18] dark:text-amber-300',
    red: 'bg-rose-500/[0.12] text-rose-600 dark:bg-rose-500/[0.18] dark:text-rose-300',
    blue: 'bg-sky-500/[0.12] text-sky-600 dark:bg-sky-500/[0.18] dark:text-sky-300',
    violet: 'bg-violet-500/[0.12] text-violet-600 dark:bg-violet-500/[0.18] dark:text-violet-300',
  };
  const valCls: Record<string, string> = {
    slate: 'text-ink',
    green: 'text-emerald-600 dark:text-emerald-400',
    amber: 'text-amber-600 dark:text-amber-400',
    red: 'text-rose-600 dark:text-rose-400',
    blue: 'text-sky-600 dark:text-sky-400',
    violet: 'text-violet-600 dark:text-violet-400',
  };

  /* §4.129：这张卡带 onClick 时视觉上就是「一个可点的按钮」（指针变手型、悬停上浮），
     但它原来只是个 div —— 键盘 Tab 永远停不到它，Enter / Space 也按不动。
     全站扫描「cursor:pointer 却不是 button/a/label」共命中三类，这里是最主要的一类
     （账号运维 4 张统计卡都是「点一下切到对应筛选」，只能拿鼠标点）。
     只在有 onClick 时才补语义，纯展示的指标卡不加，免得 Tab 序列里凭空多出停不住的空档。
     Space 要 preventDefault，否则页面会跟着往下滚。 */
  const interactive = typeof onClick === 'function';
  return (
    <div
      onClick={onClick}
      {...(interactive
        ? {
            role: 'button',
            tabIndex: 0,
            onKeyDown: (e: React.KeyboardEvent<HTMLDivElement>) => {
              if (e.key === 'Enter' || e.key === ' ' || e.key === 'Spacebar') {
                e.preventDefault();
                onClick?.();
              }
            },
          }
        : null)}
      /* §4.115：把 tone 暴露成属性，让 index.css 能给每张卡一层同色系的角落注色。
         纯 CSS 无法从 className 里「读」出 tone（`bg-sky-500` 那类类名只挂在色条上），
         所以这里显式落一个 data-tone。 */
      data-tone={tone}
      className={`apple-card rg-fluid-card relative flex min-w-0 flex-col overflow-hidden ${
        compact ? 'rg-compact' : ''
      } ${onClick ? 'cursor-pointer hover:shadow-soft-lg' : ''} ${className}`}
    >
      <div className={`absolute left-0 w-[3px] rounded-r-full ${barCls[tone]} rg-fluid-bar`} />
      {aurora && (
        <span aria-hidden className="fx-aurora opacity-[0.55]">
          <span className="fx-aurora-a" />
          <span className="fx-aurora-b" />
        </span>
      )}
      <div className="relative flex min-w-0 items-center justify-between gap-2">
        <span className="rg-fluid-label truncate font-medium text-muted">{label}</span>
        {Icon && (
          <span
            className={`rg-fluid-icon grid shrink-0 place-items-center rounded-lg ${iconCls[tone]} ${
              compact ? 'h-6 w-6' : 'h-7 w-7'
            }`}
          >
            <Icon size={compact ? 12.5 : 14} strokeWidth={2} />
          </span>
        )}
      </div>
      {/* 数值行不换行：卡片被拖窄时字号按容器宽度连续缩小，
          而不是在某个像素阈值上突然从 23px 跳到 19px（那才是"搭积木"的观感来源）。 */}
      <div
        className={`rg-fluid-num mt-1.5 whitespace-nowrap font-bold leading-none tracking-tight tabular-nums ${valCls[tone]}`}
      >
        {value}
      </div>
      {hint && <div className="rg-fluid-hint mt-1.5 line-clamp-2 leading-snug text-muted">{hint}</div>}
    </div>
  );
}

/**
 * 列表「三态」的加载态。
 *
 * 之前各页只写了 `catch { /* ignore *\/ }` + `EmptyState`，首屏请求还在飞的时候
 * 用户看到的是「没有匹配的站点」——把「还没加载完」和「确实没有数据」混成一句话，
 * 用户会以为筛选条件写错了。这里统一给一个轻量占位（不用骨架屏，避免布局跳动）。
 */
/* 三态（加载/错误/空）的公共外壳。
 *
 * 之前三条各自写 `grid place-items-center px-4 py-14`（py-10），高度由内容撑开、
 * 在卡片正文里**贴着顶部**，卡片一被拉高，下面就是大片空白
 * （实测「请求吞吐趋势」正文 313px 里只用了 142px，底部留白 160px；
 *   「最近调用」237px 里用 124px，留白 114px）—— 这就是用户说的「留白不均」。
 *
 * 现在统一成：宽度撑满、高度至少占满父级（`min-h-full`），纵向居中。
 * 父级是块级（`.overflow-auto` 正文层）时靠 min-h-full 生效；
 * 父级是 flex 列时靠 flex-1 生效。两个一起写，两种宿主都居中，
 * 页面级（父级高度 auto）则退化成原来的自然高度，不会多出空白。
 *
 * `py` 保留一点上下垫距：卡片被拖到极矮时三态文字不会贴边。
 *
 * §4.74：加 `rg-state`。居中解决了「贴顶」，但空态本身还是一大片纯白——首页 14 块里
 * 请求吞吐/最近调用/免费模型在无数据时就是 300px 纯白 + 两行小字，放大屏上像没铺完。
 * `rg-state` 在正中央铺一层极淡的点阵（CSS 伪元素 + 径向遮罩，向四周淡出），
 * 给空白一点「纹理尺度」：既不是纯白，也不会干扰文字对比，0 额外 DOM、0 额外动画。 */
const STATE_SHELL =
  'rg-state flex min-h-full w-full flex-1 flex-col items-center justify-center gap-2 px-4 py-6 text-center';

export function LoadingState({ text = '加载中…' }: { text?: string }) {
  return (
    <div className={STATE_SHELL}>
      <span className="h-4 w-4 animate-spin rounded-full border-2 border-hairline border-t-sky-500" />
      <span className="text-[12px] text-muted">{text}</span>
    </div>
  );
}

/** 列表「三态」的错误态：带重试回调，别让用户只剩刷新整页这一条路 */
export function ErrorState({
  title = '加载失败',
  desc,
  onRetry,
}: {
  title?: string;
  desc: string;
  onRetry?: () => void;
}) {
  return (
    <div className={STATE_SHELL}>
      <b className="text-[13px] font-semibold text-rose-700 dark:text-rose-400">{title}</b>
      <span className="max-w-sm text-[12px] text-muted">{desc}</span>
      {onRetry && (
        <button
          type="button"
          className="btn-apple-ghost mt-1 text-[12px]"
          onClick={onRetry}
          /* §4.196：全站 13 个页面的错误态共用这一颗按钮，文案固定是「重试」。
             一页里同时出现多个错误态时（实测设置页 3 个、生态页潜在 6 个），
             读屏器的按钮列表里就是若干个一模一样的「重试」，分不清在重试哪一块
             —— 与 §4.194 的图标按钮、§4.195 的复制路径是同一族的「名字有但不唯一」。
             这里用 `desc` 做限定词：每个调用点的 desc 都是为那一处写的、天然唯一
             （「子 Key 列表加载失败…」「保险库状态读取失败…」）。
             不用 `title` 是因为它默认值恒为「加载失败」，绝大多数调用方不传，
             拼出来还是一串同名；desc 才是真正带上下文的那一个。 */
          aria-label={`重试：${desc}`}
        >
          重试
        </button>
      )}
    </div>
  );
}

export function EmptyState({
  title,
  desc,
  action,
}: {
  title: string;
  desc: string;
  action?: React.ReactNode;
}) {
  return (
    <div className={STATE_SHELL}>
      <b className="text-[13px] font-semibold text-ink/80">{title}</b>
      <span className="max-w-xs text-[12px] text-muted">{desc}</span>
      {action && <div className="mt-1">{action}</div>}
    </div>
  );
}

export function KvRow({ label, value, className }: { label: string; value: React.ReactNode; className?: string }) {
  return (
    <div className={`flex items-center justify-between gap-3 border-b border-hairline/55 py-2.5 text-[12.5px] last:border-b-0 ${className || ''}`}>
      <span className="shrink-0 text-muted">{label}</span>
      <span className="min-w-0 text-right text-ink">{value}</span>
    </div>
  );
}
