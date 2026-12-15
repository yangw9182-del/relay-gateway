/**
 * §4.162 快捷键文案的平台自适应。
 *
 * 起因：`App.tsx` 的全局 keydown 从 §4.151 起就是「meta 或 ctrl 都算 mod」，
 * 所以 Windows 上按 Ctrl+K 确实能开命令面板、按 Alt+T 确实能轮换主题。
 * 但界面上的提示全是 macOS 符号：顶栏搜索框里写 `⌘K`、命令面板按钮的
 * title 写 `命令面板 (⌘K)`、刷新按钮写 `热重载配置 (⇧⌘R)`、主题按钮写
 * `(⌥T)`、设置页写「快捷键 ⌥T 也可随时轮换」、首页运维模块小字写
 * `⌘K 打开完整命令面板`。
 *
 * 这个桌面端的主力平台是 Windows（`crates/gw-desktop` 的 Tauri 窗口，
 * 默认 1340×860），用户看到的提示键与实际要按的键不一致 —— 按 ⌘K 的手势
 * 在 Windows 键盘上根本不存在，最后只会得出「快捷键不能用」的结论。
 * 对照物：VS Code / Chrome / Figma 的 Windows 版都写 `Ctrl+K`。
 *
 * 做法：只做**展示层**映射，事件判定不动（仍然 meta || ctrl）。
 * 默认返回 macOS 风格，仅在明确识别到非 mac 平台时才降级成文字键名 ——
 * 因为 macOS 的 ⌘/⌥/⇧ 是单字符，塞进 10px 的 kbd 里最紧凑；而
 * `Ctrl`/`Alt`/`Shift` 是多字符，必须靠组合串（`Ctrl+K`）才不歧义。
 *
 * 修饰键顺序按各平台惯例，不是简单拼接：
 *   macOS   → ⌃ ⌥ ⇧ ⌘ K（Control, Option, Shift, Command 的固有顺序，
 *             所以重载是 `⇧⌘R` 而不是 `⌘⇧R`）
 *   Windows → Ctrl+Alt+Shift+K（修饰键在前、主键在最后）
 *
 * 为什么要 `userAgentData` 优先：Chromium 的 `navigator.platform` 在
 * Windows 上返回 `Win32`、在 Intel macOS 上返回 `MacIntel`，但 Apple
 * Silicon 上 Safari 的 `userAgentData.platform` 返回 `macOS`。取「任一
 * 命中 mac 即视为 mac」，宁可保留 ⌘ 也不要在 Mac 上误显示 Ctrl。
 */

const uaData = (navigator as unknown as { userAgentData?: { platform?: string } }).userAgentData;
const rawPlatform = uaData?.platform || navigator.platform || '';
const rawUA = navigator.userAgent || '';

/** 是否 macOS / iOS 系（含 iPadOS 的 "MacIntel" 伪装）。 */
export const isMac = /mac|iphone|ipad|ipod/i.test(rawPlatform) || /mac os x|iphone|ipad/i.test(rawUA);

/** 修饰键展示名：macOS 用符号，其余平台用键名。 */
export const MOD_LABEL = isMac ? '⌘' : 'Ctrl';
export const ALT_LABEL = isMac ? '⌥' : 'Alt';
export const SHIFT_LABEL = isMac ? '⇧' : 'Shift';

type Combo = { mod?: boolean; alt?: boolean; shift?: boolean; key: string };

/**
 * 拼一条快捷键提示。修饰键顺序按平台惯例固定，调用方只声明「用了哪些」，
 * 不用关心先后 —— 否则每处调用都可能写出 `⌘⇧R` 这种与系统习惯相反的串。
 */
export function shortcut(c: Combo): string {
  const seq = isMac
    ? [c.alt && ALT_LABEL, c.shift && SHIFT_LABEL, c.mod && MOD_LABEL]
    : [c.mod && MOD_LABEL, c.alt && ALT_LABEL, c.shift && SHIFT_LABEL];
  const keys = [...seq.filter(Boolean), c.key] as string[];
  return keys.join(isMac ? '' : '+');
}

/** 常用三条，供多处复用，避免各写一遍顺序。 */
export const KBD_PALETTE = shortcut({ mod: true, key: 'K' });
export const KBD_RELOAD = shortcut({ mod: true, shift: true, key: 'R' });
export const KBD_THEME = shortcut({ alt: true, key: 'T' });
