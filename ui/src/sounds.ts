// What makes a sound, whether it does, and the files someone chose for theirs. The voice frame
// plays them: it alone knows the speakers.
import type { Chime } from '../voice/messages'
import { get, type Settings } from './store'

type About = { chime: Chime; name: string; when: string }
export const SOUNDS: { title: string; list: About[] }[] = [
  { title: 'Messages and uploads', list: [
    { chime: 'message', name: 'New message', when: 'Unless you\'re looking at the room' },
    { chime: 'uploaded', name: 'Upload finished', when: 'A file of yours is on the server' },
    { chime: 'upload_failed', name: 'Upload failed', when: 'A file of yours didn\'t get there' },
  ] },
  { title: 'You in voice', list: [
    { chime: 'connected', name: 'You join', when: 'Also when a lost connection is back' },
    { chime: 'disconnected', name: 'You leave', when: 'Or someone takes you out' },
    { chime: 'lost', name: 'Connection lost', when: 'The app tries to get back in' },
    { chime: 'muted', name: 'Mute', when: 'Your microphone goes off' },
    { chime: 'unmuted', name: 'Unmute', when: 'Your microphone is on again' },
    { chime: 'deafened', name: 'Deafen', when: 'You stop hearing the room' },
    { chime: 'undeafened', name: 'Undeafen', when: 'You hear the room again' },
    { chime: 'talk_on', name: 'Push to talk, pressed', when: 'Others hear you from now on' },
    { chime: 'talk_off', name: 'Push to talk, let go', when: 'Others don\'t hear you anymore' },
  ] },
  { title: 'Others in your voice room', list: [
    { chime: 'joined', name: 'Someone joins', when: 'The room you\'re in' },
    { chime: 'left', name: 'Someone leaves', when: 'The room you\'re in' },
  ] },
  { title: 'Screen sharing', list: [
    { chime: 'live', name: 'You go live', when: 'Your screen can be watched' },
    { chime: 'ended', name: 'You stop sharing', when: 'Or your share is cut off' },
    { chime: 'someone_live', name: 'Someone goes live', when: 'In the room you\'re in' },
    { chime: 'someone_ended', name: 'Someone stops sharing', when: 'In the room you\'re in' },
    { chime: 'watched', name: 'Someone starts watching', when: 'While you\'re the one sharing' },
    { chime: 'unwatched', name: 'Someone stops watching', when: 'While you\'re the one sharing' },
  ] },
  { title: 'Game capture', list: [
    { chime: 'record_on', name: 'Recording starts', when: 'Once it\'s really recording' },
    { chime: 'record_off', name: 'Recording stops', when: 'Once the file is saved' },
    { chime: 'clipped', name: 'Clip saved, or moment marked', when: 'After you press its keys' },
    { chime: 'record_failed', name: 'Something went wrong', when: 'It couldn\'t start, or had to stop' },
  ] },
]

/** Quiet until turned on: they would sound each time a key is pressed. */
const QUIET: Chime[] = ['talk_on', 'talk_off']
/** What the two switches there were before went for. */
const before = (c: Chime, s: Settings) => (c === 'message' ? s.message_sounds : (['connected', 'disconnected', 'joined', 'left'] as Chime[]).includes(c) ? s.voice_sounds : undefined)
export const isOn = (c: Chime, s = get().settings) => s.sounds?.[c] ?? before(c, s) ?? !QUIET.includes(c)
export const loudOf = (s = get().settings) => s.sound_volume ?? 0.5

// ---- the files, which stay on this PC ------------------------------------------------------------

export const MOST = 5 * 1024 * 1024
const files = async <T>(mode: IDBTransactionMode, act: (store: IDBObjectStore) => IDBRequest<T>) => {
  const db = await new Promise<IDBDatabase>((done, no) => {
    const r = indexedDB.open('sounds', 1)
    r.onupgradeneeded = () => r.result.createObjectStore('own')
    r.onsuccess = () => done(r.result)
    r.onerror = () => no(r.error)
  })
  try {
    return await new Promise<T>((done, no) => {
      const t = db.transaction('own', mode)
      const r = act(t.objectStore('own'))
      t.oncomplete = () => done(r.result)
      t.onerror = t.onabort = () => no(t.error)
    })
  } finally { db.close() }
}
export const fileOf = (c: Chime) => files<ArrayBuffer | undefined>('readonly', (s) => s.get(c))
export const keepFile = (c: Chime, data: ArrayBuffer | null) => files('readwrite', (s) => (data ? s.put(data, c) : s.delete(c)) as IDBRequest<unknown>)
