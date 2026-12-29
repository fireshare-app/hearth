// The app's own sounds. They play here because only this page knows the speakers that were chosen.
import type { Chime } from './messages'
import connected from './sounds/voice-connected.mp3?inline'
import disconnected from './sounds/voice-disconnected.mp3?inline'
import joined from './sounds/someone-joined.mp3?inline'
import message from './sounds/new-message.mp3?inline'
import { tones } from './tones'

/** The longest a sound of someone's own may be, in seconds. */
const LONGEST = 15

/** From inside the script: the page may load no files, only play what it holds. */
const held = (data: string) => URL.createObjectURL(new Blob([Uint8Array.from(atob(data.slice(data.indexOf(',') + 1)), (c) => c.charCodeAt(0))], { type: 'audio/mpeg' }))

const MAKE: Record<Chime, () => string> = {
  message: () => held(message),
  connected: () => held(connected), disconnected: () => held(disconnected), lost: () => tones([[392, 0, 0.3], [294, 0.16, 0.5]]),
  joined: () => held(joined), left: () => held(disconnected),
  muted: () => tones([[587, 0, 0.12], [392, 0.075, 0.2]]), unmuted: () => tones([[392, 0, 0.12], [587, 0.075, 0.2]]),
  deafened: () => tones([[440, 0, 0.12], [330, 0.075, 0.12], [220, 0.15, 0.28]]), undeafened: () => tones([[220, 0, 0.12], [330, 0.075, 0.12], [440, 0.15, 0.28]]),
  talk_on: () => tones([[988, 0, 0.06, 0.7]]), talk_off: () => tones([[659, 0, 0.06, 0.7]]),
  live: () => tones([[523, 0, 0.3], [659, 0.09, 0.3], [784, 0.18, 0.3], [1047, 0.27, 0.7]]),
  ended: () => tones([[784, 0, 0.3], [659, 0.1, 0.3], [523, 0.2, 0.6]]),
  someone_live: () => tones([[784, 0, 0.25, 0.8], [1047, 0.12, 0.5, 0.8]]), someone_ended: () => tones([[1047, 0, 0.25, 0.6], [784, 0.12, 0.45, 0.6]]),
  watched: () => tones([[1319, 0, 0.28, 0.7]]), unwatched: () => tones([[880, 0, 0.22, 0.6]]),
  uploaded: () => tones([[659, 0, 0.25], [988, 0.12, 0.6]]), upload_failed: () => tones([[233, 0, 0.2], [185, 0.17, 0.45]]),
}
const made: Partial<Record<Chime, string>> = {}
const own: Partial<Record<Chime, string>> = {}
const isChime = (c: string): c is Chime => Object.hasOwn(MAKE, c)

export async function play(chime: Chime, volume: number, speaker?: string) {
  if (!isChime(chime)) return
  const audio = new Audio(own[chime] ?? (made[chime] ??= MAKE[chime]()))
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
