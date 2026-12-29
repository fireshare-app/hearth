// Holds the microphone back while it is quieter than it has to be. It runs where the sound does,
// and not on a timer of the page: those slow down once the window is hidden behind a game.
// `hold` is that level in decibels, 'auto' for one kept above the sounds that are always there,
// or null to let everything by.

/** Sent this much late, in seconds, so that the start of a word isn't cut off. */
const AHEAD = 0.02
/** Open for this long after the last loud moment: the gaps between words. */
const LASTS = 0.3
/** Once open, it stays so down to this far below the level. */
const SLACK = 7
const OPENS = 0.005
const CLOSES = 0.08

/** Automatic: this far above the quietest there was lately, and never outside of these two. The
 *  first is also where someone is shown as talking (STARTS in voice.ts). */
const ABOVE = 12
const LEAST = -45
const MOST = -38
/** How fast the quietest is forgotten, in decibels a second: a fan that starts is known in seconds. */
const RISES = 3
/** Quieter than any room is: a microphone that is off, which says nothing of what is around. */
const NOTHING = -95

class Gate extends AudioWorkletProcessor {
  constructor(options) {
    super()
    this.hold = options.processorOptions.hold
    this.late = new Float32Array(Math.round(sampleRate * AHEAD))
    this.at = 0
    this.power = 0
    this.floor = LEAST - ABOVE
    this.until = 0
    this.gain = 0
    this.told = null
    this.on = true
    this.port.onmessage = ({ data }) => { if ('hold' in data) this.hold = data.hold; if (data.stop) this.on = false }
  }

  /** Whether it is loud enough now. */
  hears(heard, seconds) {
    let sum = 0
    for (const v of heard) sum += v * v
    this.power += (sum / heard.length - this.power) * (1 - Math.exp(-seconds / 0.01))
    const level = 10 * Math.log10(this.power + 1e-12)
    if (level > NOTHING) this.floor = Math.max(LEAST - ABOVE, Math.min(level, this.floor + RISES * seconds))
    if (this.hold === null) return true
    const least = this.hold === 'auto' ? Math.min(MOST, this.floor + ABOVE) : this.hold
    if (level > (currentTime < this.until ? least - SLACK : least)) this.until = currentTime + LASTS
    return currentTime < this.until
  }

  process([input], [output]) {
    const heard = input[0]
    const out = output[0]
    if (!heard) return this.on
    const open = this.hears(heard, heard.length / sampleRate)
    if (open !== this.told) this.port.postMessage({ open: this.told = open })
    const step = open ? 1 / (OPENS * sampleRate) : -1 / (CLOSES * sampleRate)
    for (let i = 0; i < heard.length; i++) {
      this.gain = Math.min(1, Math.max(0, this.gain + step))
      out[i] = this.late[this.at] * this.gain
      this.late[this.at] = heard[i]
      this.at = (this.at + 1) % this.late.length
    }
    return this.on
  }
}

registerProcessor('gate', Gate)
