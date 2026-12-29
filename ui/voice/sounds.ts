// The app's own sounds. They play here because only this page knows the speakers that were chosen.
import type { Chime } from './messages'
import connected from './sounds/voice-connected.mp3?inline'
import disconnected from './sounds/voice-disconnected.mp3?inline'
import joined from './sounds/someone-joined.mp3?inline'
import message from './sounds/new-message.mp3?inline'

const VOLUME = 0.5

/** From inside the script: the page may load no files, only play what it holds. */
const held = (data: string) => URL.createObjectURL(new Blob([Uint8Array.from(atob(data.slice(data.indexOf(',') + 1)), (c) => c.charCodeAt(0))], { type: 'audio/mpeg' }))
const SOUNDS: Record<Chime, string> = { message: held(message), joined: held(joined), connected: held(connected), disconnected: held(disconnected) }

export async function play(chime: Chime, speaker?: string) {
  if (!Object.hasOwn(SOUNDS, chime)) return
  const audio = new Audio(SOUNDS[chime])
  audio.volume = VOLUME
  // Speakers that were unplugged: Windows' default, then.
  if (speaker) await audio.setSinkId(speaker).catch(() => {})
  await audio.play()
}
