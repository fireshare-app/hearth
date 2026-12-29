// Being in voice: what the interface knows of it, and its side of the talk with the voice
// frame (voice/voice.ts), which does the actual talking.
import { useSyncExternalStore } from 'react'
import type { Chime, Device, Ended, FromVoice, Sound, ToVoice } from '../voice/messages'
import { call, failure, host, listen, VOICE } from './bridge'
import type { InVoice, Message } from './types'
import { ask, complain, get, liveOf, note, open, saveSettings } from './store'

export type Sharing = { state: 'starting' | 'live'; height?: number; fps?: number; kbps?: number; dropped?: number; encoder?: string }
export type Watching = { user: number; state: 'waiting' | 'playing' | 'reconnecting'; width?: number; height?: number }
export type Voice = {
  server: string | null; room: number | null
  state: 'off' | 'joining' | 'on' | 'reconnecting'
  muted: boolean; deaf: boolean; talking: boolean
  speaking: number[]
  ms: number | null; over: 'udp' | 'tcp' | null
  mic: 'ok' | 'blocked' | 'none' | 'busy'
  watching: Watching | null; watchVolume: number
  sharing: Sharing | null
  mics: Device[]; speakers: Device[]; level: number | null
}

let v: Voice = {
  server: null, room: null, state: 'off', muted: false, deaf: false, talking: false, speaking: [], ms: null, over: null, mic: 'ok',
  watching: null, watchVolume: 1, sharing: null, mics: [], speakers: [], level: null,
}
const watchers = new Set<() => void>()
function set(change: Partial<Voice>) {
  v = { ...v, ...change }
  watchers.forEach((w) => w())
}
export const voice = () => v
export const useVoice = () => useSyncExternalStore((w) => (watchers.add(w), () => void watchers.delete(w)), () => v)

let frame: HTMLIFrameElement | null = null
let isReady = false
let isUnsafe = false
const UNSAFE = 'Voice is turned off in this build, because its frame isn\'t kept apart from the app. Please report this.'
let waiting: ToVoice[] = []
export const setFrame = (f: HTMLIFrameElement | null) => { frame = f }
function say(m: ToVoice) {
  if (!isReady) return void waiting.push(m)
  frame?.contentWindow?.postMessage(m, VOICE)
}

export const soundOf = (): Sound => ({ echo: true, noise: true, gain: true, ...get().settings.sound })
const usesKey = () => !!get().settings.push_to_talk && !!get().settings.push_to_talk_key
/** Whether nothing of the microphone goes out now. */
const silent = () => v.muted || v.deaf || (usesKey() && !v.talking)
const volumesHere = () => (v.server && get().settings.volumes?.[v.server]) || {}

const socket = (server: string) => {
  const s = get().servers.find((x) => x.id === server)
  return s ? `${s.origin.replace(/^http/, 'ws')}/_voice` : ''
}

export async function join(server: string, room: number) {
  if (isUnsafe) return note(UNSAFE, true)
  if (v.server === server && v.room === room && v.state !== 'off') return
  if (v.state !== 'off') await leave(true)
  set({ server, room, state: 'joining', speaking: [], ms: null, over: null, mic: 'ok', watching: null })
  tries = 0
  setTimeout(() => {
    if (isReady || v.state === 'off') return
    off()
    note('The voice part of the app didn\'t start. Close Fireshare and open it again.', true)
  }, 10000)
  await enter()
}

let tries = 0
/** Whether this room was got into, and who else is in it as far as was last heard. */
let was = false
let there: number[] | null = null
async function enter() {
  const { server, room } = v
  if (!server || !room) return
  const still = () => v.server === server && v.room === room && v.state !== 'off'
  try {
    const pass = await ask<{ token: string }>(server, `/api/rooms/${room}/voice`, { method: 'POST' })
    if (!still()) return
    say({ do: 'join', url: socket(server), token: pass.token, sound: soundOf(), muted: silent(), deaf: v.deaf, volumes: { ...volumesHere() } })
  } catch (e) {
    if (!still()) return
    // A server that restarts is given a little time; one that says no isn't asked again.
    if (tries > 0 && failure(e).code === 'offline') return again()
    off()
    complain(e)
  }
}
function again() {
  if (++tries > 6) {
    off()
    return note('Voice was cut off, and joining again didn\'t work.', true)
  }
  set({ state: 'reconnecting' })
  setTimeout(() => void enter(), 1000 * Math.min(tries * 2, 10))
}

/** `quiet` when another room is joined right after, which has a sound of its own. */
function off(quiet = false) {
  if (!quiet && was) chime('disconnected')
  was = false
  there = null
  if (v.sharing) void stopSharing()
  say({ do: 'leave' })
  host.inVoice(false)
  set({ server: null, room: null, state: 'off', speaking: [], watching: null, ms: null, over: null, talking: false })
}
export async function leave(quiet = false) {
  const { server, room } = v
  off(quiet)
  const me = server && liveOf(get(), server).me
  // So it is over for the others at once, also when this app's line is slow to close.
  if (server && room && me) await ask(server, `/api/rooms/${room}/voice/${me.id}`, { method: 'DELETE' }).catch(() => {})
}

export function mute(on = !v.muted) {
  set({ muted: on, deaf: on ? v.deaf : false })
  apply()
}
export function deafen(on = !v.deaf) {
  set({ deaf: on })
  apply()
}
function apply() {
  say({ do: 'deafen', on: v.deaf })
  say({ do: 'mute', on: silent() })
}
export function setVolume(user: number, value: number) {
  if (!v.server) return
  say({ do: 'volume', user, value })
  const all = get().settings.volumes ?? {}
  void saveSettings({ volumes: { ...all, [v.server]: { ...all[v.server], [user]: value } } })
}
export const volumeOf = (user: number) => volumesHere()[user] ?? 1

/** After a change in the settings of sound or of push to talk. */
export function soundChanged() {
  say({ do: 'sound', sound: soundOf() })
  apply()
}
export const testMic = (on: boolean) => {
  if (!on) set({ level: null })
  say({ do: 'test', on, sound: soundOf() })
}
export const askDevices = () => say({ do: 'devices' })

export async function watch(user: number) {
  const { server, room } = v
  if (!server || !room) return
  set({ watching: { user, state: 'waiting' } })
  try {
    const pass = await ask<{ token: string }>(server, `/api/rooms/${room}/watch`, { method: 'POST' })
    if (v.watching?.user === user) say({ do: 'watch', url: socket(server), token: pass.token, user, volume: v.watchVolume })
  } catch (e) {
    set({ watching: null })
    complain(e)
  }
}
export function unwatch() {
  say({ do: 'unwatch' })
  set({ watching: null })
}
export function setWatchVolume(value: number) {
  set({ watchVolume: value })
  say({ do: 'watch_volume', value })
}

// ---- sharing -----------------------------------------------------------------------------------

type ShareNews = { server: string; room: number; event: { event: string; reason?: string; text?: string; width?: number; height?: number; fps?: number; kbps?: number; dropped?: number; encoder?: string } }

export async function share(what: { source: object; sound: string; height: number; fps: number; cursor: boolean }) {
  if (!v.server || !v.room) return
  set({ sharing: { state: 'starting' } })
  try {
    await call('share_start', { server: v.server, room: v.room, ...what })
  } catch (e) {
    set({ sharing: null })
    throw e
  }
}
export const stopSharing = () => call('share_stop').catch(complain)

function shareNews({ event: e }: ShareNews) {
  switch (e.event) {
    case 'starting': return set({ sharing: { state: 'starting', encoder: e.encoder } })
    case 'live': return set({ sharing: { state: 'live', height: e.height, fps: e.fps, encoder: e.encoder } })
    case 'stats': if (v.sharing) set({ sharing: { ...v.sharing, kbps: e.kbps, dropped: e.dropped } }); return
    case 'log': return console.info('share:', e.text)
    case 'stopped':
      set({ sharing: null })
      if (e.reason !== 'asked') note(e.text || 'Sharing stopped.', e.reason !== 'source_closed')
  }
}

// ---- sounds --------------------------------------------------------------------------------------

const chime = (chime: Chime) => {
  if (get().settings[chime === 'message' ? 'message_sounds' : 'voice_sounds'] !== false) say({ do: 'play', chime, speaker: soundOf().speaker })
}
const others = (all: Record<number, InVoice[]>) => ((v.room && all[v.room]) || []).map((p) => p.user).filter((u) => u !== (v.server && liveOf(get(), v.server).me?.id))

let last = 0
type News = { server: string; is: string; message?: { type: string; message?: Message; voice?: Record<number, InVoice[]> } }
function roomsNews({ server, is, message: m }: News) {
  // Whoever came or went while the server couldn't be reached isn't news once it can.
  if (is === 'offline' && server === v.server) there = null
  if (is !== 'message' || !m) return
  if (m.type === 'message' && m.message) {
    const { room, user } = m.message
    const s = get()
    const seen = document.hasFocus() && s.server === server && !s.adding && 'room' in s.page && s.page.room === room
    if (seen || user === liveOf(s, server).me?.id || Date.now() - last < 1000) return
    last = Date.now()
    chime('message')
  }
  if ((m.type === 'hello' || m.type === 'voice') && server === v.server && was) {
    const now = others(m.voice ?? {})
    if (there && now.some((u) => !there!.includes(u))) chime('joined')
    if (there?.some((u) => !now.includes(u))) chime('disconnected')
    there = now
  }
}

// ---- the frame's news ----------------------------------------------------------------------------

const ENDED: Record<Ended, string> = {
  removed: 'You were removed from the voice room.', elsewhere: 'You joined voice on another device, so it ended here.',
  lost: 'Voice was cut off.', failed: 'Voice can\'t be reached. The server\'s owner may need to open its voice ports.',
}

export function begin() {
  listen<News>('rooms', roomsNews)
  listen<ShareNews>('share', shareNews)
  listen<boolean>('talk', (down) => { set({ talking: down }); apply() })
  window.addEventListener('message', (e: MessageEvent<FromVoice>) => {
    if (!frame || e.source !== frame.contentWindow || e.origin !== new URL(VOICE).origin && e.origin !== VOICE) return
    const m = e.data
    switch (m?.is) {
      case 'ready':
        isReady = true
        waiting.forEach(say)
        waiting = []
        return askDevices()
      case 'unsafe':
        isUnsafe = true
        if (v.state !== 'off') { off(); note(UNSAFE, true) }
        return
      case 'voice':
        if (v.state === 'off') return
        if (m.state === 'connected') {
          tries = 0
          host.inVoice(true)
          if (!was) {
            was = true
            there = v.server ? others(liveOf(get(), v.server).voice) : null
            chime('connected')
          }
          return set({ state: 'on' })
        }
        if (m.state !== 'ended') return set({ state: 'reconnecting' })
        set({ watching: null, speaking: [] })
        if (m.why === 'lost' || (m.why === 'failed' && tries > 0)) return again()
        off()
        return note(ENDED[m.why], true)
      case 'speaking': return set({ speaking: m.users })
      case 'line': return set({ ms: m.ms, over: m.over })
      case 'mic':
        set({ mic: m.ok ? 'ok' : m.why ?? 'none' })
        if (!m.ok) note({ blocked: 'Windows doesn\'t let Fireshare use the microphone. Allow it in Windows\' privacy settings.', busy: 'Another program is keeping the microphone to itself.', none: 'No microphone was found. You can still listen.' }[m.why ?? 'none'], true)
        return
      case 'watch':
        if (v.watching?.user !== m.user) return
        if (m.state !== 'ended') return set({ watching: { user: m.user, state: m.state, width: m.width, height: m.height } })
        set({ watching: null })
        if (m.why !== 'removed') note(m.why === 'over' ? 'They stopped sharing.' : 'The shared screen was cut off.', m.why !== 'over')
        return
      case 'devices': return set({ mics: m.mics, speakers: m.speakers })
      case 'level': return set({ level: m.value })
    }
  })
}

export const showVoice = () => { if (v.server && v.room) open(v.server, { at: 'voice', room: v.room }) }
