import { createRoot } from 'react-dom/client'
import '@fontsource-variable/inter/wght.css'
import './style.css'
import { App } from './App'
import { start } from './store'
import { startUpdates } from './updates'
import { begin } from './voice'

// Nothing dropped on the window is opened in it, and the browser's own menu has no use here.
for (const type of ['dragover', 'drop'] as const) window.addEventListener(type, (e) => e.preventDefault())
window.addEventListener('contextmenu', (e) => { if (!(e.target as Element).closest('input, textarea, .selectable')) e.preventDefault() })

begin()
createRoot(document.getElementById('root')!).render(<App />)
void start()
void startUpdates()
