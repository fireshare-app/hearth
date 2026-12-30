// The few words over a game. What they are is in the address: it can ask the app for nothing.
import '../voice/freeze'
import './over.css'

const [note, words] = [document.getElementById('note')!, document.querySelector('span')!]
function say() {
  const [look, ...text] = decodeURIComponent(location.hash.slice(1)).split(' ')
  note.className = look
  words.textContent = text.join(' ')
}
window.addEventListener('hashchange', say)
say()
