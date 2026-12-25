import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  root: 'ui',
  plugins: [react()],
  clearScreen: false,
  build: {
    outDir: '../dist',
    emptyOutDir: true,
    // WebView2 is always current; the oldest macOS this runs on has Safari 16.
    target: 'safari16',
  },
  server: {
    port: 5183,
    strictPort: true,
    // In a browser the core is a small server of its own: npm run bridge.
    proxy: {
      '/call': 'http://127.0.0.1:4519',
      '/events': 'http://127.0.0.1:4519',
      '/picture': 'http://127.0.0.1:4519',
    },
  },
  test: { include: ['test/**/*.test.ts'] },
});
