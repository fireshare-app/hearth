import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// Every script and style is a file of its own: the page's policy allows none written in it.
export default defineConfig({
  plugins: [react()],
  server: { port: 5173, strictPort: true, host: '127.0.0.1' },
  build: {
    outDir: 'dist/app',
    emptyOutDir: true,
    target: 'chrome120',
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    rollupOptions: { input: ['index.html', 'bar.html', 'popout.html', 'note.html'] },
  },
})
