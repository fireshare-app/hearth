// The app's own sounds. They play here because only this page knows the speakers that were chosen.
import type { Chime } from './messages'
import connected from './sounds/voice-connected.wav?inline'
import disconnected from './sounds/voice-disconnected.mp3?inline'
import joined from './sounds/someone-joined.mp3?inline'
import message from './sounds/new-message.mp3?inline'
import { SOUNDS, tones } from './tones'

/** The longest a sound of someone's own may be, in seconds. */
const LONGEST = 15

/** From inside the script: the page may load no files, only play what it holds. */
const held = (data: string) => URL.createObjectURL(new Blob([Uint8Array.from(atob(data.slice(data.indexOf(',') + 1)), (c) => c.charCodeAt(0))], { type: data.slice(5, data.indexOf(';')) }))

const RECORDED = { message, connected, disconnected, joined }
const isRecorded = (c: Chime): c is keyof typeof RECORDED => Object.hasOwn(RECORDED, c)
const make = (c: Chime) => (isRecorded(c) ? held(RECORDED[c]) : tones(c))
const made: Partial<Record<Chime, string>> = {}
const own: Partial<Record<Chime, string>> = {}
const isChime = (c: string): c is Chime => Object.hasOwn(RECORDED, c) || Object.hasOwn(SOUNDS, c)

export async function play(chime: Chime, volume: number, speaker?: string) {
  if (!isChime(chime)) return
  const audio = new Audio(own[chime] ?? (made[chime] ??= make(chime)))
  audio.volume = Math.min(1, Math.max(0, volume))
  // Speakers that were unplugged: Windows' default, then.
  if (speaker) await audio.setSinkId(speaker).catch(() => {})
  await audio.play()
}

/** Someone's own sound in place of one, or the app's again. Null when that is done, else why not. */
export async function setOwn(chime: Chime, data: ArrayBuffer | null): Promise<'bad' | 'long' | null> {
  if (!isChime(chime)) return 'bad'
  if (data) {
    // Decoding takes the buffer away, so that gets a copy.
    const heard = await new OfflineAudioContext(1, 1, 44_100).decodeAudioData(data.slice(0)).catch(() => null)
    if (!heard?.duration) return 'bad'
    if (heard.duration > LONGEST) return 'long'
  }
  const old = own[chime]
  if (data) own[chime] = URL.createObjectURL(new Blob([data]))
  else delete own[chime]
  if (old) URL.revokeObjectURL(old)
  return null
}
