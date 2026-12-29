import { defineConfig } from 'vite'

// The voice frame: three files with fixed names, which src-tauri/src/protocols.rs serves.
export default defineConfig({
  cacheDir: '../node_modules/.vite-voice',
  root: 'voice',
  base: './',
  publicDir: false,
  server: { port: 5174, strictPort: true, host: '127.0.0.1' },
  build: {
    outDir: '../dist/voice',
    emptyOutDir: true,
    target: 'chrome120',
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    rollupOptions: { output: { entryFileNames: 'voice.js', assetFileNames: 'voice.[ext]', codeSplitting: false } },
  },
})
