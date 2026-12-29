// The app's sounds that aren't recordings, worked out here when first played. They follow the
// four that are: nearly pure notes of one scale (A C D E G) between 145 and 660 Hz, that start
// softly, often with a lower one underneath. Nothing here goes higher, since that gets annoying.
import type { Chime } from './messages'

const RATE = 44_100

/** Hertz, when it starts and how long it rings in seconds, and how loud. */
type Note = [pitch: number, at: number, ring: number, loud?: number]
type Sound = {
  notes: Note[]
  /** A tap on wood rather than a note that blooms: for what is short or often heard. */
  wood?: true
  /** Its loudest tenth of a second, in dB. The recordings are at -16 to -18. */
  level?: number
}

export const SOUNDS = {
  // Someone joining is a recording that goes up to A; this goes back down from it.
  left: { notes: [[440, 0, 0.45, 0.8], [220, 0, 0.45, 0.8], [330, 0.17, 0.8], [147, 0.17, 0.8]] },
  lost: { notes: [[196, 0, 0.3], [392, 0, 0.2, 0.25], [196, 0.22, 0.3], [392, 0.22, 0.2, 0.25], [165, 0.44, 0.9], [330, 0.44, 0.6, 0.3]] },
  muted: { notes: [[392, 0, 0.16, 0.8], [262, 0.09, 0.34]], level: -20 }, unmuted: { notes: [[262, 0, 0.16, 0.8], [392, 0.09, 0.34]], level: -20 },
  deafened: { notes: [[330, 0, 0.2], [220, 0.09, 0.2], [165, 0.18, 0.45]], level: -19 }, undeafened: { notes: [[165, 0, 0.2], [220, 0.09, 0.2], [330, 0.18, 0.45]], level: -19 },
  talk_on: { notes: [[294, 0, 0.09]], wood: true, level: -25 }, talk_off: { notes: [[196, 0, 0.09]], wood: true, level: -25 },
  live: { notes: [[220, 0, 0.5], [262, 0.11, 0.5], [330, 0.22, 0.5], [440, 0.33, 1.1], [220, 0.33, 1.1, 0.7]] },
  ended: { notes: [[440, 0, 0.45], [330, 0.13, 0.45], [262, 0.26, 0.45], [220, 0.39, 1], [147, 0.39, 1, 0.6]] },
  someone_live: { notes: [[392, 0, 0.16], [392, 0.13, 0.16], [523, 0.26, 0.6], [262, 0.26, 0.6, 0.6]] },
  someone_ended: { notes: [[392, 0, 0.22], [330, 0.12, 0.22], [262, 0.24, 0.4]], wood: true, level: -19 },
  watched: { notes: [[523, 0, 0.6, 0.6], [262, 0, 0.6]], level: -21 }, unwatched: { notes: [[294, 0, 0.5, 0.8], [147, 0, 0.5]], level: -21 },
  uploaded: { notes: [[294, 0, 0.35], [440, 0.12, 0.4], [587, 0.24, 0.9, 0.7], [294, 0.24, 0.9, 0.7]] },
  // These are heard over a game, so they are short, and as clear as the loudest here.
  record_on: { notes: [[262, 0, 0.2, 0.8], [392, 0.11, 0.55], [196, 0.11, 0.55, 0.6]], level: -16 }, record_off: { notes: [[392, 0, 0.2, 0.8], [262, 0.11, 0.55], [131, 0.11, 0.55, 0.6]], level: -16 },
  clipped: { notes: [[440, 0, 0.12], [587, 0.07, 0.4, 0.8]], level: -17 },
  record_failed: { notes: [[220, 0, 0.24], [165, 0, 0.24, 0.7], [220, 0.2, 0.24], [165, 0.2, 0.24, 0.7], [165, 0.4, 0.8], [131, 0.4, 0.8, 0.7]], wood: true, level: -16 },
  upload_failed: { notes: [[220, 0, 0.22], [156, 0, 0.22, 0.7], [208, 0.2, 0.7], [147, 0.2, 0.7, 0.7]], wood: true },
} satisfies Partial<Record<Chime, Sound>>

export function waveOf({ notes, wood, level = -17 }: Sound): Float32Array {
  const wave = new Float32Array(Math.ceil(Math.max(...notes.map(([, at, ring]) => at + ring)) * RATE))
  const attack = wood ? 0.004 : 0.014
  for (const [pitch, at, ring, loud = 1] of notes) {
    const from = Math.round(at * RATE)
    const long = Math.round(ring * RATE)
    for (let i = 0; i < long; i++) {
      const t = i / RATE
      const turn = 2 * Math.PI * pitch * t
      const rise = t < attack ? 0.5 - 0.5 * Math.cos((Math.PI * t) / attack) : 1
      const fall = Math.exp((-6 * t) / ring) * Math.min(1, (long - i) / (0.02 * RATE))
      const over = wood ? 0.16 * Math.sin(3 * turn) * Math.exp(-45 * t) : 0.1 * Math.sin(2 * turn)
      wave[from + i] += loud * rise * fall * (Math.sin(turn) + over)
    }
  }
  // As loud as it should be, and never over the top.
  const part = RATE / 10
  let most = 0
  let peak = 0
  for (let i = 0; i < wave.length; i += part / 4) {
    let sum = 0
    for (const v of wave.subarray(i, i + part)) { sum += v * v; peak = Math.max(peak, Math.abs(v)) }
    most = Math.max(most, Math.sqrt(sum / part))
  }
  const by = Math.min(10 ** (level / 20) / most, 0.9 / peak)
  return wave.map((v) => v * by)
}

function wav(wave: Float32Array): Blob {
  const view = new DataView(new ArrayBuffer(44 + wave.length * 2))
  const text = (at: number, s: string) => [...s].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)))
  text(0, 'RIFF'); view.setUint32(4, 36 + wave.length * 2, true); text(8, 'WAVEfmt ')
  view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true)
  view.setUint32(24, RATE, true); view.setUint32(28, RATE * 2, true); view.setUint16(32, 2, true); view.setUint16(34, 16, true)
  text(36, 'data'); view.setUint32(40, wave.length * 2, true)
  wave.forEach((v, i) => view.setInt16(44 + i * 2, Math.max(-1, Math.min(1, v)) * 32767, true))
  return new Blob([view], { type: 'audio/wav' })
}

export const tones = (sound: keyof typeof SOUNDS) => URL.createObjectURL(wav(waveOf(SOUNDS[sound])))
