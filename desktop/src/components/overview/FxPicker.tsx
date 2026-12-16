import { useEffect, useMemo, useRef, useState } from 'react';
import { Check, Gauge, Sparkles, Zap } from 'lucide-react';
import type { ModuleInstance } from '../../lib/dashboard';
import { MODULE_MAP } from '../../lib/dashboard';
import { useModalFocus } from '../../lib/modal-focus';
import {
  FX_DEFS,
  FX_MAP,
  DEFAULT_FX,
  resolveFx,
  type FxId,
  type MotionConfig,
} from '../../lib/motion';

const FX_PRESETS: { id: string; name: string; desc: string; fx: FxId[] }[] = [
  {
    id: 'clean',
    name: '清爽',
    desc: '只留零功耗的位移与缓动，接近原生系统感',
    fx: ['hoverLift', 'easing', 'countUp'],
  },
  {
    id: 'tech',
    name: '科技',
    desc: '聚光灯 + 边框流光 + 倾斜，未来感 AI 产品风',
    fx: ['spotlight', 'borderBeam', 'tilt', 'magnetic', 'textScramble', 'countUp', 'hoverLift', 'easing'],
  },
  {
    id: 'minimal',
    name: '极简',
    desc: '几乎不动，只在悬停时给一点点反馈',
    fx: ['hoverLift', 'easing'],
  },
];

/**
 * 逐块动效选择面板。
 *
 * 三档功耗标签直接抄自注册表：瞬时（cost 1）/ 交互（cost 2）/ 常驻循环（cost 3）。
 * 省电模式下列出但仍标灰，「点亮了也不会跑」比「选项消失」更不容易让用户困惑。
 *
 * 选择结果写到实例的 `fx` 上；未选择（`undefined`）表示「跟随全局默认」，
 * 这样以后在设置里改默认值，没动过的块会跟着变。
 */
export function FxPicker({
  instances,
  motion,
  onSetFx,
  onClose,
}: {
  instances: ModuleInstance[];
  motion: MotionConfig;
  onSetFx: (key: string, fx: FxId[] | undefined) => void;
  onClose: () => void;
}) {
  const [target, setTarget] = useState<string>(instances[0]?.key ?? '');
  const inst = instances.find((i) => i.key === target) ?? instances[0];
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      if (!box.current?.contains(e.target as Node)) onClose();
    };
    // 捕获阶段挂，避免被卡片自己的拖拽处理器吞掉
    document.addEventListener('mousedown', onDown, true);
    return () => document.removeEventListener('mousedown', onDown, true);
  }, [onClose]);

  /* §4.181：Esc / Tab 陷阱 / 首帧聚焦 / 关闭后归还焦点，全部交给 §4.132 那个
     已经踩平了坑的 useModalFocus。
     这里原来是一份手写实现，有两处实测确认的缺陷：
     ① effect 依赖 `onClose`，而调用方 Overview 传的是内联箭头
        `onClose={() => setFxOpen(false)}` —— 每次点任意 fx 开关都会重渲染、
        生成新函数、effect 重跑 → 重新挂 30ms 定时器 → 把焦点从刚激活的开关
        抢回面板容器 `box`，下一个 Tab 从「关闭」按钮重头开始。键盘用户点一下
        开关就迷路一次。
     ② cleanup 里只 clearTimeout + 摘监听，没有归还焦点。点「关闭」、点遮罩、
        按 Esc 三条路径实测 document.activeElement 全落到 BODY。 */
  useModalFocus(box, onClose, true);

  const chosen = useMemo<FxId[]>(
    () => (inst ? resolveFx(inst.fx, motion) : []),
    [inst, motion]
  );

  if (!inst) return null;
  const def = MODULE_MAP.get(inst.id);

  /* §4.223：一键组合那三颗按钮也要能显示「当前是哪一套」。
     判等用的是**声明配置** rawFx（inst.fx ?? DEFAULT_FX），不是上面那个
     chosen —— chosen 过了 resolveFx 的省电过滤，会把 cost 3 的常驻动画
     （borderBeam / shimmer / marquee）剔掉。要是拿 chosen 去比，「科技」
     这套在省电模式下永远匹配不上，按钮就会熄灭，用户会以为自己没点过。
     这里只反映「配置里存了什么」，和右上角那句话的语义一致。 */
  const rawFx = inst.fx ?? DEFAULT_FX;

  const toggle = (id: FxId) => {
    const raw = rawFx;
    const next = raw.includes(id) ? raw.filter((x) => x !== id) : [...raw, id];
    onSetFx(inst.key, next.length ? next : undefined);
  };

  return (
    <div className="fixed inset-0 z-[60]" role="dialog" aria-modal="true" aria-label="积木动效">
      {/* §4.128：遮罩独立淡入（160ms），面板从「动效」按钮那一角弹出（220ms）。
          之前这两层和 CommandPalette 一样是同一帧硬切，点按钮的瞬间面板已经在那了，
          没有任何「打开」的过渡感。 */}
      <div className="rg-veil absolute inset-0 bg-black/25 backdrop-blur-[2px]" onClick={onClose} />
      <div
        ref={box}
        id="rg-fx-picker"
        tabIndex={-1}
        className="rg-pop-panel apple-card absolute right-4 top-16 flex max-h-[76vh] w-[420px] flex-col overflow-hidden shadow-soft-lg outline-none"
      >
        <header className="flex shrink-0 items-center justify-between gap-2 border-b border-hairline/70 px-3.5 py-2.5">
          <div className="flex items-center gap-1.5">
            <Sparkles size={13.5} className="text-sky-500" />
            {/* §4.107：卡内标题统一到 14px（全站「页面级卡内 h3」的多数档是 14px，
                13.5px 这一档只在这 4 处零散出现，属于手写漂移）。 */}
            <h2 className="text-[14px] font-semibold text-ink">积木动效</h2>
            <span className="text-[11px] text-muted">按块挑选，互不影响</span>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-md px-2 py-0.5 text-[11.5px] text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-ink"
          >
            关闭
          </button>
        </header>

        <div className="min-h-0 flex-1 overflow-auto p-3.5">
          {/* 选择哪一块 */}
          <div className="mb-3 flex flex-wrap gap-1.5">
            {instances.map((i) => {
              const title = i.title?.trim() || MODULE_MAP.get(i.id)?.title || i.id;
              const on = i.key === inst.key;
              return (
                <button
                  key={i.key}
                  type="button"
                  onClick={() => setTarget(i.key)}
                  aria-pressed={on}
                  className={`rounded-lg border px-2 py-1 text-[11.5px] transition-[color,background-color,border-color,opacity,box-shadow,transform] ${
                    on
                      ? 'border-sky-400/70 bg-sky-500/10 font-semibold text-sky-600 dark:text-sky-400'
                      : 'border-hairline/70 bg-elevated/60 text-muted hover:text-ink'
                  }`}
                >
                  {title}
                </button>
              );
            })}
          </div>

          <div className="mb-2 flex items-center justify-between text-[11px] text-muted">
            <span>
              当前：<span className="font-medium text-ink">{def?.title ?? inst.id}</span>
              {inst.fx ? '（已自定义）' : '（跟随全局默认）'}
            </span>
            <button
              type="button"
              onClick={() => onSetFx(inst.key, undefined)}
              className="rounded-md px-1.5 py-0.5 transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:bg-elevated hover:text-ink"
            >
              恢复默认
            </button>
          </div>

          <div className="mb-2 flex flex-wrap items-center gap-1.5">
            <span className="text-[10.5px] text-muted">一键组合</span>
            {FX_PRESETS.map((p) => {
              /* §4.223：三颗预设原来点下去自身一点变化都没有 —— 只有下方的
                 FX 卡片在动，回头看不出当前生效的是哪一套，读屏器也只能读到
                 三个普通按钮。同一个面板里「选哪一块」（L135）和 16 颗 FX 卡片
                 （L199）都写了 aria-pressed + 天蓝激活态，只有这一排没有。
                 这里补齐：集合完全相等才算「就是这一套」，手动改过任何一个
                 开关就三颗全灭，正好对应右上角那句「（已自定义）」。 */
              const on =
                p.fx.length === rawFx.length && p.fx.every((x) => rawFx.includes(x));
              return (
                <button
                  key={p.id}
                  type="button"
                  title={p.desc}
                  aria-pressed={on}
                  onClick={() => onSetFx(inst.key, p.fx)}
                  className={`rounded-lg border px-2 py-0.5 text-[11px] font-medium transition-[color,background-color,border-color,opacity,box-shadow,transform] ${
                    on
                      ? 'border-sky-400/70 bg-sky-500/10 font-semibold text-sky-600 dark:text-sky-400'
                      : 'border-hairline/70 bg-elevated/60 text-muted hover:border-sky-400/50 hover:bg-sky-500/[0.06] hover:text-sky-600 dark:hover:text-sky-400'
                  }`}
                >
                  {p.name}
                </button>
              );
            })}
            <button
              type="button"
              title="把当前这块的组合套到所有积木上"
              onClick={() => {
                const src = (inst.fx ?? chosen).slice();
                instances.forEach((i) => onSetFx(i.key, src.length ? src : undefined));
              }}
              className="ml-auto rounded-lg border border-sky-400/50 bg-sky-500/[0.08] px-2 py-0.5 text-[11px] font-semibold text-sky-600 transition-[color,background-color,border-color,opacity,box-shadow,transform] hover:bg-sky-500/[0.14] dark:text-sky-400"
            >
              套用到全部
            </button>
          </div>

          <div className="grid grid-cols-2 gap-1.5">
            {FX_DEFS.map((f) => {
              const on = chosen.includes(f.id);
              const manuallyOn = (inst.fx ?? DEFAULT_FX).includes(f.id);
              const skipped = on !== manuallyOn;
              return (
                <button
                  key={f.id}
                  type="button"
                  onClick={() => toggle(f.id)}
                  title={f.desc}
                  aria-pressed={on}
                  className={`flex items-start gap-1.5 rounded-xl border px-2 py-1.5 text-left transition-[color,background-color,border-color,opacity,box-shadow,transform] ${
                    on
                      ? 'border-sky-400/60 bg-sky-500/[0.07]'
                      : 'border-hairline/60 bg-elevated/40 hover:border-sky-400/40 hover:bg-elevated/70'
                  }`}
                >
                  <span
                    className={`mt-0.5 grid h-3.5 w-3.5 shrink-0 place-items-center rounded-full ${
                      on ? 'bg-sky-500 text-white' : 'border border-hairline bg-surface text-transparent'
                    }`}
                  >
                    <Check size={9} strokeWidth={3.5} />
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="flex items-center gap-1">
                      <span className="truncate text-[11.5px] font-medium text-ink">{f.name}</span>
                      <CostTag cost={f.cost} />
                    </span>
                    <span className="mt-0.5 block text-[10px] leading-snug text-muted line-clamp-2">
                      {skipped && motion.powerSaver ? '省电模式已暂停常驻动画' : f.desc}
                    </span>
                  </span>
                </button>
              );
            })}
          </div>

          <p className="mt-3 rounded-lg bg-elevated/60 px-2 py-1.5 text-[10.5px] leading-relaxed text-muted">
            常驻循环动画（<Zap size={9} className="inline" /> 标记）会长期占用合成线程；笔记本用电池时建议只留
            「缓动」「悬停上浮」「数字递增」。全局开关在「设置 → 动效与性能」。
          </p>
        </div>
      </div>
    </div>
  );
}

/** 功耗标签：1 瞬时 / 2 交互 / 3 常驻 */
function CostTag({ cost }: { cost: 1 | 2 | 3 }) {
  if (cost === 3) {
    return (
      <span className="inline-flex shrink-0 items-center gap-0.5 rounded bg-amber-500/15 px-1 text-[9px] font-semibold text-amber-600 dark:text-amber-400">
        <Zap size={7.5} strokeWidth={3} />
        常驻
      </span>
    );
  }
  if (cost === 2) {
    return (
      <span className="inline-flex shrink-0 items-center gap-0.5 rounded bg-sky-500/12 px-1 text-[9px] font-semibold text-sky-600 dark:text-sky-400">
        <Gauge size={7.5} strokeWidth={3} />
        交互
      </span>
    );
  }
  return (
    <span className="inline-flex shrink-0 items-center gap-0.5 rounded bg-emerald-500/12 px-1 text-[9px] font-semibold text-emerald-600 dark:text-emerald-400">
      瞬时
    </span>
  );
}
