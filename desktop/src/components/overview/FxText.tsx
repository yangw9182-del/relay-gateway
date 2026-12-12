import { useEffect, useRef, useState } from 'react';
import { useInstanceScope } from './InstanceContext';
import type { FxId } from '../../lib/motion';

const GLYPHS = 'ABCDEFGHJKLMNPQRSTUVWXYZ0123456789#$%&*+-=/<>';

function noise(n: number): string {
  let s = '';
  for (let i = 0; i < n; i += 1) s += GLYPHS[Math.floor(Math.random() * GLYPHS.length)];
  return s;
}

/**
 * 文字类动效（Text Scramble / Typewriter / Marquee）。
 *
 * 三者都只在标题变化时跑一次，不进 rAF 常驻循环：
 * - scramble：所有字符先跳随机码，再按从左到右逐位定格，总时长约 320ms；
 * - typewriter：逐字显示，每字 18ms，整句上限 420ms（长标题不会拖沓）；
 * - marquee：超出容器才滚，靠 CSS 的 `.fx-track` 位移，悬停暂停。
 *
 * 减少动效 / 动效关闭时直接出最终文本。
 */
export function FxText({
  text,
  fx,
  className = '',
}: {
  text: string;
  fx: FxId[];
  className?: string;
}) {
  const scramble = fx.includes('textScramble');
  const typing = fx.includes('typewriter');
  const marquee = fx.includes('marquee');
  const [shown, setShown] = useState(text);
  const timer = useRef<number | null>(null);

  useEffect(() => {
    if (typeof window === 'undefined') {
      setShown(text);
      return;
    }
    // 与 FxCard 一致：应用内「减少动效」开关优先，属性缺失才看系统偏好。
    const attr = document.documentElement.dataset.reduceMotion;
    const reduced =
      attr === '1'
        ? true
        : attr === '0'
          ? false
          : (window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false);
    if (reduced || (!scramble && !typing)) {
      setShown(text);
      return;
    }

    const total = Math.min(scramble ? 320 : text.length * 18, 420);
    const started = performance.now();
    const tick = () => {
      const p = Math.min(1, (performance.now() - started) / total);
      if (scramble) {
        // 已定格的位数随进度增长，其余位置抖随机码
        const keep = Math.floor(text.length * p);
        setShown(text.slice(0, keep) + noise(text.length - keep));
      } else {
        setShown(text.slice(0, Math.max(1, Math.ceil(text.length * p))));
      }
      if (p < 1) {
        timer.current = window.setTimeout(tick, scramble ? 42 : 18);
      } else {
        setShown(text);
      }
    };
    tick();
    return () => {
      if (timer.current) window.clearTimeout(timer.current);
      timer.current = null;
    };
  }, [text, scramble, typing]);

  if (marquee) {
    return (
      <span className={`fx-marquee block min-w-0 overflow-hidden ${className}`}>
        <span className="fx-track">{text}</span>
      </span>
    );
  }
  return <span className={`truncate ${className}`}>{shown}</span>;
}

/** 当前积木是否开了任一文字动效（避免无谓重渲染） */
export function useTextFx(): FxId[] {
  const scope = useInstanceScope();
  return scope?.fx ?? [];
}
