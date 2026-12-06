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
        apple: {
          blue: '#007AFF',
          blueDark: '#0A84FF',
          green: '#34C759',
          greenDark: '#30D158',
          orange: '#FF9500',
          orangeDark: '#FF9F0A',
          red: '#FF3B30',
          redDark: '#FF453A',
          purple: '#AF52DE',
          purpleDark: '#BF5AF2',
        },
      },
    },
  },
  plugins: [],
};
