import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5178,
    strictPort: true,
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'es2021',
    // 单包 978 KB 会在冷启动时一次性解析，拖慢首屏；按依赖边界切分后
    // 浏览器/Tauri WebView 可以并行解析，且改业务代码不会让 vendor 缓存失效。
    rollupOptions: {
      output: {
        manualChunks: {
          react: ['react', 'react-dom'],
          charts: ['recharts', 'uplot'],
          grid: ['react-grid-layout'],
          icons: ['lucide-react'],
        },
      },
    },
    chunkSizeWarningLimit: 900,
  },
});
