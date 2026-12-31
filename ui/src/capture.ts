// Game capture as the core tells of it. All that is recorded, kept and uploaded is the core's:
// this shows it, and passes on what someone presses.
import { useSyncExternalStore } from 'react'
import type { Chime } from '../voice/messages'
import { call, listen } from './bridge'
import { isOn } from './sounds'
import { complain, get as app, note, set as setApp } from './store'
import { playSound, soundOf, useVoice, voice } from './voice'

export type Begin = 'all' | 'replay' | 'none'
export type Codec = 'h264' | 'hevc' | 'av1'
export type Track = 'mix' | 'own'
export type Rate = 'cbr' | 'vbr' | 'cqp'
export type Keys = { rec: string; screen: string; clip: string; mark: string; mic: string }
export type FolderRule = { game: string | null; clips: boolean | null; sessions: boolean | null; to: string | null; remote: string | null; tags: string[] }
export type CapSettings = {
  folder: string | null; start: Begin; height: number; fps: number; mbps: number; codec: Codec; processor: boolean
  custom: boolean; rate: Rate; most: number; level: number; hdr: boolean
  replay_on: boolean; replay: number; exclusive: boolean; all_audio: boolean
  game_sound: boolean; game_loud: number; comm_sound: boolean; comm_loud: number; comm_track: Track; comm_device: string | null
  mic_sound: boolean; mic_loud: number; mic_track: Track; mic_device: string | null; mic_as_voice: boolean; clean: boolean
  voice_sound: boolean; voice_loud: number; voice_track: Track
  make_room: boolean; reserve: number; limit: number; note: boolean; screen: string | null
  rules: Record<string, Begin>; added: { name: string; program: string }[]; keys: Keys
  clip_same: boolean; clip_height: number; clip_fps: number; clip_mbps: number; clip_codec: Codec; clip_replays: boolean
  clip_custom: boolean; clip_constant: boolean; clip_level: number; clip_processor: boolean; clip_speed: 'fast' | 'medium' | 'slow'; clip_sound: number
  upload_to: string | null; up_clips: boolean; up_sessions: boolean; game_folders: boolean; private: boolean; playing: 'wait' | 'slow' | 'carry_on'; delete_sent: boolean
  folders: Record<string, FolderRule>
}
/** About how many Mbps a constant quality takes. Only known afterwards: the core has the same. */
const guess = (height: number, fps: number, codec: Codec, level: number) => Math.max(1, Math.round(height * height * 16 / 9 * fps * (codec === 'h264' ? 0.25 : 0.16) * 2 ** ((20 - level) / 6) / 1e6))
export const sessionMbps = (s: CapSettings) => (s.rate === 'cqp' ? guess(s.height, s.fps, s.codec, s.level) : s.mbps)
/** `most` is the height of the session, which a clip is never made bigger than. */
export const clipMbps = (s: CapSettings, most = 9999) => (s.clip_same ? sessionMbps(s) : s.clip_constant ? guess(Math.min(s.clip_height, most), s.clip_fps, s.clip_codec, s.clip_level) : s.clip_mbps)
export type Recording = {
  id: number; kind: 'session' | 'clip'; title: string; game: string; folder: string; file: string; when: number; seconds: number; size: number
  marks: number[]; kept: boolean; made: boolean; open: boolean; making: boolean; picture: boolean
  on: { server: string; video: string | null }[]
  send: { server: string; asked: boolean; private?: boolean | null; why: string | null; code: string | null; refused: boolean } | null
}
export type LiveNow = {
  screen: boolean; game: string; auto: boolean; file: boolean; started: boolean; replay: boolean; stopping: boolean; muted: boolean
  seconds: number; missed: number; frames: number; black: boolean
}
export type Space = { is: 'made'; drive: string; deleted: { game: string; when: number; size: number }[] } | { is: 'full'; drive: string; id: number | null } | { is: 'none'; drive: string }
export type CapState = { allowed: boolean; game: string | null; live: LiveNow | null; space: Space | null; ready: boolean; cutter: boolean; keys: Keys }
export type CapPage = 'capture' | 'sessions' | 'clips' | 'home' | 'qsession' | 'qclip' | 'games' | 'uploads' | 'storage' | 'sound' | 'keys' | 'edit'

type All = {
  now: CapState | null
  settings: CapSettings | null
  folder: string
  items: Recording[]
  picture: string | null
  sending: Record<number, { sent: number; size: number }>
  making: Record<number, number>
  /** What the editor has open. */
  editing: number | null
  keyError: boolean
}
let all: All = { now: null, settings: null, folder: '', items: [], picture: null, sending: {}, making: {}, editing: null, keyError: false }
const watchers = new Set<() => void>()
export const captured = () => all
function put(change: Partial<All>) {
  all = { ...all, ...change }
  watchers.forEach((w) => w())
}
export function useCapture<T>(pick: (a: All) => T): T {
  return useSyncExternalStore((w) => (watchers.add(w), () => void watchers.delete(w)), () => pick(all))
}

const serverName = (id: string) => app().servers.find((s) => s.id === id)?.name ?? 'the server'
const without = <T,>(from: Record<number, T>, id: number) => { const { [id]: _, ...rest } = from; return rest }

type Note = { what: string; id?: number; title?: string; server?: string; to?: string | null; seconds?: number; text?: string; full?: boolean; drive?: string }
const CHIMES: Record<string, Chime> = { started: 'record_on', stopped: 'record_off', clipped: 'clipped', marked: 'clipped', failed: 'record_failed' }

/** What happened is heard, and said here where someone looks at the app. */
function told(n: Note) {
  const chime = CHIMES[n.what]
  if (chime && isOn(chime)) playSound(chime)
  switch (n.what) {
    case 'stopped': return note(`Saved to Sessions, ${long(n.seconds ?? 0)}.`)
    case 'clipped': return note(`Clipped the last ${lately(n.seconds ?? 0)}.`)
    case 'marked': return note(`Marked at ${long(n.seconds ?? 0)}.`)
    case 'made': return note(n.to ? `Clip saved. Uploading to ${serverName(n.to)}.` : 'Clip saved.')
    case 'sent': put({ sending: without(all.sending, n.id!) }); return note(`"${n.title}" is on ${serverName(n.server!)}.`)
    // The page says the rest of it.
    case 'failed': return note(n.full ? `${n.drive} is almost full. The recording stopped and is saved.` : n.text ?? 'Something went wrong.', true)
  }
}

export const long = (s: number) => {
  const n = Math.max(0, Math.floor(s)), two = (x: number) => String(x).padStart(2, '0')
  return n >= 3600 ? `${Math.floor(n / 3600)}:${two(Math.floor(n / 60) % 60)}:${two(n % 60)}` : `${two(Math.floor(n / 60))}:${two(n % 60)}`
}
/** "30 seconds", "minute", "2 minutes", as it goes after "the last". */
export const lately = (s: number) => (s < 59.5 ? `${Math.round(s)} seconds` : s < 90 ? 'minute' : `${Math.round(s / 60)} minutes`)
export const amount = (bytes: number) => {
  const short = (n: number) => (n >= 99.95 ? String(Math.round(n)) : n.toFixed(1).replace('.0', ''))
  return bytes >= 999.5e9 ? `${short(bytes / 1e12)} TB` : bytes >= 999.5e6 ? `${short(bytes / 1e9)} GB` : `${Math.round(bytes / 1e6)} MB`
}

let asking: Promise<void> | null = null
export function loadLibrary(): Promise<void> {
  // Many things may change at once, and one look finds them all.
  asking ??= new Promise((done) => setTimeout(done, 60)).then(() => { asking = null; return call<{ folder: string; items: Recording[] }>('capture_library') })
    .then(({ folder, items }) => put({ folder, items, making: Object.fromEntries(Object.entries(all.making).filter(([id]) => items.some((i) => i.id === +id && i.making))) }), () => {})
  return asking
}

export async function startCapture() {
  listen<{ is: string; about: unknown }>('capture', ({ is, about }) => {
    switch (is) {
      case 'state': {
        const now = about as CapState
        put({ now, ...(!now.live && { picture: null }) })
        return
      }
      case 'settings': return put({ settings: about as CapSettings })
      case 'going': return all.now?.live ? put({ now: { ...all.now, live: { ...all.now.live, ...(about as { seconds: number; frames: number; missed: number }) } } }) : undefined
      case 'picture': return put({ picture: about as string })
      case 'library': return void loadLibrary()
      case 'sending': { const s = about as { id: number; sent: number; size: number }; return put({ sending: { ...all.sending, [s.id]: s } }) }
      case 'making': { const m = about as { id: number; at: number }; return put({ making: { ...all.making, [m.id]: m.at } }) }
      case 'note': return told(about as Note)
    }
  })
  const [now, settings] = await Promise.all([call<CapState>('capture_state'), call<CapSettings>('capture_settings')])
  put({ now, settings })
  void loadLibrary()
}

export async function saveCapture(change: Partial<CapSettings>) {
  if (!all.settings) return
  put({ settings: { ...all.settings, ...change } })
  // What the core makes of it counts.
  await call<CapSettings>('capture_save', change).then((settings) => put({ settings }), complain)
}

/** Recording uses microphones by name, and the voice rooms' by a number only the browser knows. */
export function useFollowedMic() {
  const mics = useVoice().mics
  return () => {
    const s = all.settings
    if (!s?.mic_as_voice) return
    const name = mics.find((m) => m.id === soundOf().mic)?.name ?? null
    if (mics.length && name !== s.mic_device) void saveCapture({ mic_device: name })
  }
}

export const press = (what: keyof Keys) => call('capture_press', { what }).catch(complain)
export const openCapture = (page: CapPage = 'capture') => setApp({ capture: page, prefs: null, inbox: null, adding: null })
export function edit(id: number) {
  put({ editing: id })
  openCapture('edit')
}

/** The server a recording goes to that nothing else was said of. */
export function target(folder?: string): string | null {
  const s = all.settings
  return (folder && s?.folders[folder]?.to) || s?.upload_to || app().settings.home_server || null
}
export const nameOf = serverName
export const inVoice = () => voice().state !== 'off'
