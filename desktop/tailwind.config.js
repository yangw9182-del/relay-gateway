/** @type {import('tailwindcss').Config} */
export default {
  darkMode: 'class',
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    extend: {
      fontFamily: {
        sans: [
          '-apple-system',
          'BlinkMacSystemFont',
          '"SF Pro Text"',
          '"SF Pro Display"',
          '"PingFang SC"',
          '"Hiragino Sans GB"',
          '"Microsoft YaHei UI"',
          '"Microsoft YaHei"',
          'sans-serif',
        ],
        mono: [
          '"SF Mono"',
          'ui-monospace',
          'SFMono-Regular',
          'Menlo',
          'Consolas',
          '"Cascadia Mono"',
          'monospace',
        ],
      },
      colors: {
        canvas: 'rgb(var(--c-canvas) / <alpha-value>)',
        surface: 'rgb(var(--c-surface) / <alpha-value>)',
        elevated: 'rgb(var(--c-elevated) / <alpha-value>)',
        sidebar: 'rgb(var(--c-sidebar) / <alpha-value>)',
        ink: 'rgb(var(--c-ink) / <alpha-value>)',
        muted: 'rgb(var(--c-muted) / <alpha-value>)',
        hairline: 'rgb(var(--c-border) / <alpha-value>)',
        accent: 'rgb(var(--c-accent) / <alpha-value>)',
      },
      /*
       * §4.73：`soft` 原为 0.04 / 0.06 的极淡两层，白卡浮在 244 245 248 的画布上
       * 几乎读不出「高度」，整屏看着像一张平铺的纸（用户说的「太普通」有一半来自这里）。
       * 现在近影收紧、远影加深并加大扩散，白卡才有真正的「离开底面」的层次。
       * `soft-lg` 同步加深，hover 时的提升幅度才和静态层次成比例。
       */
      boxShadow: {
        soft: '0 1px 2px rgba(15, 23, 42, 0.06), 0 10px 26px -12px rgba(15, 23, 42, 0.16)',
        'soft-lg': '0 2px 6px rgba(15, 23, 42, 0.07), 0 18px 40px -14px rgba(15, 23, 42, 0.24)',
      },
    },
  },
  plugins: [],
};
