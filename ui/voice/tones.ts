// The app's sounds that aren't recordings: short notes, worked out here when first played.
const RATE = 44_100

/** Hertz, when it starts and how long it rings in seconds, and how loud. */
type Note = [pitch: number, at: number, ring: number, loud?: number]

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

/** Like a small mallet on wood: it starts at once, dies away, and has little above its pitch. */
export function tones(notes: Note[]): string {
  const wave = new Float32Array(Math.ceil(Math.max(...notes.map(([, at, ring]) => at + ring)) * RATE))
  for (const [pitch, at, ring, loud = 1] of notes) {
    const from = Math.round(at * RATE)
    const long = Math.round(ring * RATE)
    for (let i = 0; i < long; i++) {
      const t = i / RATE
      const shape = Math.min(1, t / 0.004) * Math.exp((-5 * t) / ring) * Math.min(1, (long - i) / (0.01 * RATE))
      const turn = 2 * Math.PI * pitch * t
      wave[from + i] += loud * 0.42 * shape * (Math.sin(turn) + 0.22 * Math.sin(2 * turn) + 0.08 * Math.sin(4 * turn) * Math.exp(-30 * t))
    }
  }
  return URL.createObjectURL(wav(wave))
}
