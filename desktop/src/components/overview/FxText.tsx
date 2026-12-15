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
  const box = useRef<HTMLSpanElement>(null);
  const track = useRef<HTMLSpanElement>(null);

  // 跑马灯位移量必须实测：CSS 里 `--fx-shift` 一直没人写，等于永远 0px，
  // 动画空转（这正是「动效根本没体现」的一条）。这里量出溢出宽度再写变量。
  useEffect(() => {
    if (!marquee) return;
    const outer = box.current;
    const inner = track.current;
    if (!outer || !inner) return;
    const measure = () => {
      const over = Math.max(0, inner.scrollWidth - outer.clientWidth);
      outer.style.setProperty('--fx-shift', `${over}px`);
      // 没有溢出就不滚，省一层合成
      outer.classList.toggle('fx-overflow', over > 2);
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(outer);
    ro.observe(inner);
    return () => ro.disconnect();
  }, [marquee, text]);

  const [off, setOff] = useState(false);
  useEffect(() => {
    if (typeof window === 'undefined') return;
    const sync = () => {
      const el = document.documentElement;
      // §4.156：补上省电模式。此前只读 reduce-motion 与 fx=off，
      // 于是「省电模式」下打字机与乱码解码照旧每帧重渲染整段文字。
      if (el.dataset.reduceMotion === '1' || el.dataset.fx === 'off' || el.dataset.powerSave === '1') {
        setOff(true);
        return;
      }
      if (el.dataset.reduceMotion === '0') {
        setOff(false);
        return;
      }
      setOff(window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false);
    };
    sync();
    window.addEventListener('rg:motion', sync);
    window.addEventListener('rg:reduce-motion', sync);
    return () => {
      window.removeEventListener('rg:motion', sync);
      window.removeEventListener('rg:reduce-motion', sync);
    };
  }, []);

  useEffect(() => {
    if (typeof window === 'undefined') {
      setShown(text);
      return;
    }
    if (off || (!scramble && !typing)) {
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
  }, [text, scramble, typing, off]);

  if (marquee) {
    return (
      <span ref={box} className={`fx-marquee block min-w-0 overflow-hidden ${className}`}>
        <span ref={track} className="fx-track">
          {text}
        </span>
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
