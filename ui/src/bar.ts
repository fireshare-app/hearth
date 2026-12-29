// The bar that is on top of everything while sharing.
import { invoke } from '@tauri-apps/api/core'
import './bar.css'

const button = document.getElementById('stop') as HTMLButtonElement
button.addEventListener('click', () => {
  button.disabled = true
  button.textContent = 'Stopping…'
  void invoke('stop_sharing')
})
