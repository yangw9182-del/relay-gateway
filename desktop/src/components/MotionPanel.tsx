import { useState, type ReactNode } from 'react';
import { Accessibility, BatteryCharging, Check, Droplets, Sparkles, Wind } from 'lucide-react';
import { AppleSwitch } from './Controls';
import { FX_DEFS, DEFAULT_FX, lowPowerDevice, systemReduceMotion, type FxId } from '../lib/motion';
import { useMotion } from '../lib/use-motion';
import { getReduceMotion, setReduceMotion } from '../lib/themes';

/**
 * 设置页「动效与性能」卡片。
 *
 * 这里的三组开关决定整个应用的行为，首页每块积木的选择都以它为上限：
 * - 动效总开关：关掉后只剩必要的 150ms 过渡（适合远程桌面 / 录屏）；
 * - 省电模式：停掉「常驻循环」类动画（边缘流光、流光扫过、跑马灯）与指针光效；
 * - 玻璃拟态：backdrop-blur 很吃 GPU，默认关，开了才有毛玻璃。
 *
 * 「新积木默认动效」只影响之后新增的块；已经摆好的块如果没单独选过，也会跟着变。
 */
export function MotionSettingsCard({ onToast }: { onToast: (msg: string, kind?: 'ok' | 'warn' | 'bad') => void }) {
  const [motion, setMotion] = useMotion();
  const [advanced, setAdvanced] = useState(false);
  // 减少动效走 themes.ts 的体系（写 html[data-reduce-motion]），与上面三个 motion 开关分开存。
  const [reduceMotion, setReduceState] = useState(() => getReduceMotion());
  const patchReduce = (on: boolean) => {
    setReduceMotion(on);
    setReduceState(on);
    onToast(on ? '已开启减少动效（跟随系统时也生效）' : '已恢复标准动效', on ? 'warn' : 'ok');
  };

  const patch = (next: Partial<typeof motion>, tip?: string) => {
    setMotion({ ...motion, ...next });
    if (tip) onToast(tip);
  };

  const toggleDefault = (id: FxId) => {
    const has = motion.defaults.includes(id);
    const next = has ? motion.defaults.filter((x) => x !== id) : [...motion.defaults, id];
    patch({ defaults: next.length ? next : DEFAULT_FX });
  };

  return (
    <div className="apple-card overflow-hidden">
      <div className="flex items-center justify-between border-b border-hairline/70 px-4 py-3">
        <div className="flex items-center gap-2">
          <Sparkles size={15} className="text-sky-500" />
          <h2 className="text-[14px] font-semibold text-ink">动效与性能</h2>
          <span className="text-[11.5px] text-muted">16 种可选，按块生效；全部动画只改 transform / opacity</span>
        </div>
        <span className="rounded-full bg-elevated px-2 py-0.5 text-[10.5px] font-semibold text-muted">
          {motion.enabled ? (motion.powerSaver ? '省电' : '标准') : '已关闭'}
        </span>
      </div>

      <div className="divide-y divide-hairline/50">
        <Row
          icon={<Sparkles size={13.5} className="text-sky-500" />}
          title="界面动效"
          desc="关掉后只保留必要的 150ms 过渡；适合远程桌面或录屏"
          on={motion.enabled}
          onToggle={() => patch({ enabled: !motion.enabled }, motion.enabled ? '动效已关闭' : '动效已开启')}
        />
        <Row
          icon={<BatteryCharging size={13.5} className="text-emerald-500" />}
          title="省电模式"
          desc={`停掉常驻循环动画与指针光效${lowPowerDevice() ? '（本机硬件建议开启）' : ''}`}
          on={motion.powerSaver}
          onToggle={() => patch({ powerSaver: !motion.powerSaver })}
        />
        <Row
          icon={<Droplets size={13.5} className="text-indigo-500 dark:text-indigo-300" />}
          title="玻璃拟态"
          desc="卡片半透明 + 背景模糊；GPU 开销较大，低配机器建议关闭"
          on={motion.glass}
          onToggle={() => patch({ glass: !motion.glass })}
        />
        <Row
          icon={<Accessibility size={13.5} className="text-muted" />}
          title="减少动效"
          desc={`停掉全部入场与循环动画，只保留状态切换（默认跟随系统设置${systemReduceMotion() ? '：当前系统已开启' : ''}）`}
          on={reduceMotion}
          onToggle={() => patchReduce(!reduceMotion)}
        />
      </div>

      <div className="border-t border-hairline/60 px-4 py-3">
        <div className="mb-2 flex items-center justify-between">
          <div className="flex items-center gap-1.5">
            <Wind size={13.5} className="text-muted" />
            <span className="text-[12.5px] font-semibold text-ink">新积木默认动效</span>
            <span className="text-[11px] text-muted">已选 {motion.defaults.length} 项</span>
          </div>
          <button
            type="button"
            onClick={() => setAdvanced((v) => !v)}
            /* §4.215：20.5px 高的折叠开关，命中区纵向撑到 24px。 */
            className="rg-hit24 rounded-md px-1.5 py-0.5 text-[11px] text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-ink"
          >
            {advanced ? '收起' : '全部 16 项'}
          </button>
        </div>

        <div className="flex flex-wrap gap-1.5">
          {(advanced ? FX_DEFS : FX_DEFS.filter((f) => motion.defaults.includes(f.id) || f.cost === 1)).map((f) => {
            const on = motion.defaults.includes(f.id);
            const muted = motion.powerSaver && f.cost === 3;
            return (
              <button
                key={f.id}
                type="button"
                onClick={() => toggleDefault(f.id)}
                title={f.desc + (muted ? '（省电模式下不会运行）' : '')}
                className={`inline-flex items-center gap-1 rounded-lg border px-2 py-1 text-[11.5px] transition-[color,background-color,border-color,opacity,box-shadow,transform] ${
                  on
                    ? 'border-sky-400/60 bg-sky-500/10 font-medium text-sky-600 dark:text-sky-400'
                    : 'border-hairline/70 bg-elevated/60 text-muted hover:text-ink'
                } ${muted && on ? 'opacity-60' : ''}`}
              >
                {on && <Check size={10} strokeWidth={3} />}
                {f.name.split(' ')[0]}
              </button>
            );
          })}
        </div>

        <p className="mt-2.5 text-[10.5px] leading-relaxed text-muted">
          每块积木的动效可在首页「动效」面板里单独调整；没单独选过的块跟随这里的默认值。
          系统开启「减少动态效果」时，全部动画自动降级。
        </p>
      </div>
    </div>
  );
}

function Row({
  icon,
  title,
  desc,
  on,
  onToggle,
}: {
  icon: ReactNode;
  title: string;
  desc: string;
  on: boolean;
  onToggle: () => void;
}) {
  return (
    <div className="flex items-center justify-between gap-3 px-4 py-2.5">
      <div className="flex min-w-0 items-start gap-2">
        <span className="mt-0.5 shrink-0">{icon}</span>
        <div className="min-w-0">
          <div className="text-[12.5px] font-medium text-ink">{title}</div>
          <div className="text-[10.5px] leading-snug text-muted">{desc}</div>
        </div>
      </div>
      {/* §4.109：这里原来手写了一个 38x22 的开关，旋钮 span 没有 `left-[2px]`，
          只在 translate-x 上给位移 —— 于是旋钮的静态位置落在 track 右侧 21px，
          开启时 translate 再推 18px，实测旋钮右边界比按钮右边界多出 17px，
          既撑出滚动宽度（scrollWidth 55 / clientWidth 38），也让开关在行内看起来
          「歪到框外」。同时它用 bg-sky-500，与 Controls.tsx 的 AppleSwitch
          （bg-emerald-500、41x23）配色不一致 —— 同一个应用两套开关。
          直接改用 AppleSwitch：一处统一尺寸/配色/无障碍标签。 */}
      <AppleSwitch checked={on} onChange={() => onToggle()} label={title} />
    </div>
  );
}
