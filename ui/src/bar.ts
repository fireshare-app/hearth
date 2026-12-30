// The bar that is on top of everything while sharing, until it's hidden.
import '../voice/freeze'
import { invoke } from '@tauri-apps/api/core'
import '@fontsource-variable/inter/wght.css'
import './bar.css'

const button = (id: string) => document.getElementById(id) as HTMLButtonElement
const stop = button('stop')
stop.addEventListener('click', () => {
  stop.disabled = true
  stop.textContent = 'Stopping…'
  // The bar goes away with the share. If that goes on, it can be tried again.
  invoke('stop_sharing').catch(() => {
    stop.disabled = false
    stop.textContent = 'Stop sharing'
  })
})
button('hide').addEventListener('click', () => void invoke('hide_bar'))
