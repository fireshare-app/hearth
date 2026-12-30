// Whether someone is at this PC. The app says how long it hasn't been touched (idle.rs); who
// talks in a voice room is there all the same.
import { listen } from './bridge'
import { awayAfter, get, leftPC, liveOf } from './store'
import { voice } from './voice'

let talked = 0

export function startAway() {
  // Comes every two seconds from the first minute on, and as 0 once the PC is touched again.
  listen<number>('idle', (seconds) => {
    const { server, speaking } = voice()
    const me = liveOf(get(), server).me?.id
    if (me !== undefined && speaking.includes(me)) talked = Date.now()
    const after = awayAfter(get().settings) * 60
    leftPC(after > 0 && Math.min(seconds, (Date.now() - talked) / 1000) >= after)
  })
}
