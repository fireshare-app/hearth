// Being in voice: what the interface knows of it, and its side of the talk with the voice
// frame (voice/voice.ts), which does the actual talking.
import { useSyncExternalStore } from 'react'
import { type Chime, type Device, type Ended, type FromVoice, type Hold, QUIETEST, type Signal, type Sound, type ToVoice } from '../voice/messages'
import { NO_WAY } from '../voice/ways'
import { call, failure, host, listen, MAC, type OutWindow, VOICE } from './bridge'
import type { InVoice, Me, Message, Route } from './types'
import { leftover } from './leftover'
import { mentions, spoken } from './mentions'
import { noticesOf, tells } from './notices'
import { fileOf, isOn, keepFile, loudOf, MOST } from './sounds'
import { ask, complain, get, liveOf, note, open, saveSettings, tell } from './store'
import { shareByPage, startPageShare } from './pageShare'
import { type FromStream, STREAMS, type ToStream } from './streams'

export type Sharing = { state: 'starting' | 'live'; /** How many it goes straight to, and whether it goes over the server too. */ direct?: number; server?: boolean; height?: number; fps?: number; kbps?: number; dropped?: number; encoder?: string }
export type Watching = { user: number; state: 'waiting' | 'playing' | 'reconnecting'; width?: number; height?: number }
export type Voice = {
  server: string | null; room: number | null
  state: 'off' | 'joining' | 'on' | 'reconnecting'
  muted: boolean; deaf: boolean; talking: boolean
  speaking: number[]
  ms: number | null; over: 'udp' | 'tcp' | null
  /** Who can't be heard here, nor hears this PC: there is no direct way between them, and no other. */
  apart: number[]
  /** Whether the server's voice is reached from here, where being in a room doesn't hang on that.
   *  Null while that isn't known, and where it does, or there is none. */
  byServer: boolean | null
  mic: 'ok' | 'blocked' | 'none' | 'busy'
  watching: Watching | null; watchVolume: number
  sharing: Sharing | null
  mics: Device[]; speakers: Device[]; level: number | null
  /** The speakers Windows has for calls, where it turns other apps down for what is played. */
  calls?: string
  /** While the microphone is tested: whether it's loud enough to be sent. */
  open: boolean
}

let v: Voice = {
  server: null, room: null, state: 'off', muted: false, deaf: false, talking: false, speaking: [], ms: null, over: null, apart: [], byServer: null, mic: 'ok',
  watching: null, watchVolume: 1, sharing: null, mics: [], speakers: [], level: null, open: true,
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

export const soundOf = () => ({ echo: true, noise: true, gain: true, by_hand: false, least: -45, ...get().settings.sound })
const usesKey = () => !!get().settings.push_to_talk && !!get().settings.push_to_talk_key
/** With a key to hold, that alone says what is sent. At the slider's quiet end, everything is. */
const holdOf = ({ by_hand, least }: ReturnType<typeof soundOf>): Hold => (usesKey() ? null : !by_hand ? 'auto' : least <= QUIETEST ? null : least)
const toSend = (): Sound => { const { by_hand: _, least: __, ...sound } = soundOf(); return { ...sound, hold: holdOf(soundOf()) } }
/** Whether nothing of the microphone goes out now. */
const silent = () => v.muted || v.deaf || (usesKey() && !v.talking)
const volumesHere = () => (v.server && get().settings.volumes?.[v.server]) || {}

const socket = (server: string) => {
  const s = get().servers.find((x) => x.id === server)
  return s ? `${s.origin.replace(/^http/, 'ws')}/_voice` : ''
}

/** Whose screen to show once in the room. */
let wanted: number | null = null

export async function join(server: string, room: number, andWatch: number | null = null) {
  if (isUnsafe) return note(UNSAFE, true)
  if (v.server === server && v.room === room && v.state !== 'off') {
    wanted = andWatch ?? wanted
    if (v.state === 'on') watchWanted()
    return
  }
  if (v.state !== 'off') await leave(true)
  wanted = andWatch
  set({ server, room, state: 'joining', speaking: [], ms: null, over: null, apart: [], byServer: null, mic: 'ok', watching: null })
  holdPlace(server)
  withServer = true
  tries = 0
  setTimeout(() => {
    if (isReady || v.state === 'off') return
    off()
    note('The voice part of the app didn\'t start. Close Hearth and open it again.', true)
  }, 10000)
  await enter()
}

function watchWanted() {
  const user = wanted
  wanted = null
  if (!user || !v.server || !v.room || v.watching?.user === user) return
  const person = liveOf(get(), v.server).voice[v.room]?.find((p) => p.user === user)
  if (person && !person.sharing) return note('They stopped sharing.')
  void watch(user)
}

/** From wherever it is asked: goes to the room, gets into it if need be, and shows the screen. */
export function goWatch(server: string, room: number, user: number) {
  open(server, { at: 'voice', room })
  void join(server, room, user)
}

let tries = 0
/** Whether the service keeps who is in the room by what each app tells it, and not by whom LiveKit
 *  has. So it is where voice goes only from app to app, and on newer servers where it may. */
let says = false
/** Whether LiveKit has a part in it. */
let withServer = true
const sayVoice = () => { if (says && v.server && v.room) void tell(v.server, { type: 'voice', on: true, room: v.room, muted: v.muted || v.deaf }).catch(() => {}) }
/** Whether this room was got into, and who else is in it as far as was last heard. */
let was = false
let there: InVoice[] | null = null
type Pass = { token?: string; route?: Route; stun?: string[]; says?: boolean }
const askPass = (server: string, room: number) => ask<Pass>(server, `/api/rooms/${room}/voice`, { method: 'POST', body: { direct: true, says: true } })
const wayOf = (server: string, { token }: Pass) => (token ? { url: socket(server), token } : {})
/** For another try at the server's way. Without a pass, the frame asks again later. */
async function passAgain() {
  const { server, room } = v
  if (!server || !room) return
  const pass = await askPass(server, room).catch(() => ({}))
  if (v.server === server && v.room === room) say({ do: 'server', ...wayOf(server, pass) })
}
async function enter() {
  const { server, room } = v
  if (!server || !room) return
  const still = () => v.server === server && v.room === room && v.state !== 'off'
  try {
    const pass = await askPass(server, room)
    if (!still()) return
    const { me, voice } = liveOf(get(), server)
    const direct = pass.route && pass.route !== 'server' && me ? { me: me.id, stun: pass.stun ?? [], people: (voice[room] ?? []).map((p) => p.user) } : undefined
    withServer = pass.route !== 'direct'
    says = pass.says === true || !withServer
    sayVoice()
    say({ do: 'join', ...wayOf(server, pass), direct, both: says && withServer, sound: toSend(), muted: silent(), deaf: v.deaf, volumes: { ...volumesHere() } })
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

/** Held for as long as this window is in voice. Hearth for Linux can have two windows, which are one
 *  device to the server, and the one that isn't in voice must not give up the other's place. */
const placeOf = (server: string) => `voice ${server}`
let letGo = () => {}
function holdPlace(server: string) {
  const over = new Promise<void>((done) => { letGo = done })
  void navigator.locks?.request(placeOf(server), () => over)
}

/** Takes back what the server still has of this app from before, and isn't so any more. */
async function tidyUp(server: string, voice: Record<number, InVoice[]>, me?: number) {
  const inVoice = () => v.server === server
  const before = inVoice()
  // While a room is only being joined, what there is may be another PC's. It is looked at again once in it.
  if (before && !was) return
  const old = leftover(voice, me, before, [...direct.values()].filter((d) => d.server === server).map((d) => d.user))
  if (!old.length) return
  if (!before) {
    const { held } = await navigator.locks?.query() ?? {}
    // A room may have been joined meanwhile.
    if (inVoice() || held?.some((l) => l.name === placeOf(server))) return
  }
  for (const m of old) void tell(server, m).catch(() => {})
}

/** `quiet` when another room is joined right after, which has a sound of its own. */
function off(quiet = false) {
  if (!quiet && was) chime('disconnected')
  was = false
  there = null
  wanted = null
  if (v.sharing) void stopSharing()
  popIn()
  stopDirect('app')
  say({ do: 'leave' })
  if (says && v.server) void tell(v.server, { type: 'voice', on: false }).catch(() => {})
  says = false
  letGo()
  host.inVoice(false)
  set({ server: null, room: null, state: 'off', speaking: [], watching: null, ms: null, over: null, apart: [], byServer: null, talking: false })
}
export async function leave(quiet = false) {
  const { server, room } = v
  off(quiet)
  const me = server && liveOf(get(), server).me
  // So it is over for the others at once, also when this app's line is slow to close.
  if (server && room && me && withServer) await ask(server, `/api/rooms/${room}/voice/${me.id}`, { method: 'DELETE' }).catch(() => {})
}

export function mute(on = !v.muted) {
  if (on !== v.muted) chime(on ? 'muted' : 'unmuted')
  set({ muted: on, deaf: on ? v.deaf : false })
  apply()
  sayVoice()
}
export function deafen(on = !v.deaf) {
  if (on !== v.deaf) chime(on ? 'deafened' : 'undeafened')
  set({ deaf: on })
  apply()
  sayVoice()
}
function apply() {
  say({ do: 'deafen', on: v.deaf })
  tellOut({ say: [{ do: 'deafen', on: v.deaf }] })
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
  say({ do: 'sound', sound: toSend() })
  tellOut({ say: [{ do: 'sound', sound: toSend() }] })
  apply()
}
export const testMic = (on: boolean) => {
  if (!on) set({ level: null })
  say({ do: 'test', on, sound: toSend() })
}
export const askDevices = () => say({ do: 'devices' })

const isMe = (user: number) => !!v.server && liveOf(get(), v.server).me?.id === user

const APART = 'Your PC and theirs can\'t connect directly, and this server doesn\'t pass screens on.'

/** Straight from their app, unless that isn't done here or, with `byServer`, didn't work. */
async function watchPass(server: string, room: number, user: number, byServer = false): Promise<ToVoice> {
  const { routes, stun } = liveOf(get(), server)
  const volume = isMe(user) ? 0 : v.watchVolume // one's own is heard already
  if (routes.share !== 'server' && !byServer) return { do: 'watch', stun, only: v.byServer === false, user, volume }
  if (routes.share === 'direct') throw { code: 'apart', text: APART }
  // It would only be waited for.
  if (v.byServer === false) throw { code: 'apart', text: NO_WAY }
  const { token } = await ask<{ token: string }>(server, `/api/rooms/${room}/watch`, { method: 'POST', body: { user, says: true } })
  return { do: 'watch', url: socket(server), token, again: routes.share !== 'server', user, volume }
}

/** Whose screens come directly now, and to where: this window's frame, or a window of their own.
 *  The server counts those who watch over it by itself, and has to be told of these. */
const direct = new Map<string, { server: string; user: number }>()
function sayWatch(server: string, user: number, on: boolean) { void tell(server, { type: 'watch', on, user }).catch(() => {}) }
function startDirect(where: string, server: string, user: number) {
  if (direct.get(where)?.user === user) return
  stopDirect(where)
  direct.set(where, { server, user })
  sayWatch(server, user, true)
}
function stopDirect(where: string) {
  const it = direct.get(where)
  direct.delete(where)
  if (it && ![...direct.values()].some((d) => d.server === it.server && d.user === it.user)) sayWatch(it.server, it.user, false)
}

/** Whether the screen shown in this window was asked for directly. */
let comesDirectly = false

export async function watch(user: number, byServer = false) {
  const { server, room } = v
  if (!server || !room) return
  popIn(user)
  stopDirect('app')
  set({ watching: { user, state: 'waiting' } })
  try {
    const pass = await watchPass(server, room, user, byServer)
    if (v.watching?.user !== user) return
    comesDirectly = 'stun' in pass
    say(pass)
  } catch (e) {
    set({ watching: null })
    complain(e)
  }
}
export function unwatch() {
  say({ do: 'unwatch' })
  stopDirect('app')
  set({ watching: null })
}
export function setWatchVolume(value: number) {
  set({ watchVolume: value })
  say({ do: 'watch_volume', value })
}

// ---- shared screens in windows of their own ------------------------------------------------------

/** Each has a voice frame that only watches, and asks here for a pass: also again, when its line was cut. */
const out = new Map<string, { server: string; room: number; user: number; window?: OutWindow }>()
const streams = new BroadcastChannel(STREAMS)
const tellOut = (m: ToStream) => streams.postMessage(m)

export async function popOutScreen(user: number) {
  const { server, room, watching } = v
  if (!server || !room) return
  popIn(user)
  const { width = 1920, height = 1080 } = watching?.user === user ? watching : {}
  const fit = Math.min(1, 1100 / width, 720 / height)
  const own = isMe(user)
  const name = liveOf(get(), server).people.find((p) => p.id === user)?.name ?? 'Someone'
  const key = crypto.randomUUID()
  out.set(key, { server, room, user })
  try {
    const window = await host.popOut({ title: own ? 'Your stream' : `${name}'s screen`, width: Math.round(width * fit), height: Math.round(height * fit), stream: { key, own, volume: v.watchVolume } })
    const it = out.get(key)
    // Voice was left while the window opened.
    if (!it) return window.close()
    it.window = window
  } catch (e) {
    out.delete(key)
    return complain(e)
  }
  if (v.watching?.user === user) unwatch()
}

/** Closes the window someone's screen is in, or all of them. */
function popIn(user?: number) {
  for (const [key, it] of out) {
    if (user !== undefined && it.user !== user) continue
    out.delete(key)
    stopDirect(key)
    it.window?.close()
  }
}

/** Of those windows, the ones that were told to watch directly. */
const outDirect = new Set<string>()
const signalTo = (server: string, to: number, data: Signal) => void tell(server, { type: 'signal', to, data }).catch(() => {})

async function asked({ ask: key, onTop, signal, direct: comes, server: byServer }: FromStream) {
  const it = out.get(key)
  // To the one whose screen it was opened for, and nobody else.
  if (signal) return it && signalTo(it.server, it.user, signal)
  if (comes !== undefined) {
    if (it && comes && outDirect.has(key)) startDirect(key, it.server, it.user)
    else stopDirect(key)
    return
  }
  // Left as it is when it can't be done, and the button with it.
  if (onTop !== undefined) return it?.window?.onTop(onTop).then(() => tellOut({ key, onTop }), (e) => console.warn('on top:', e))
  if (!it) return tellOut({ key, wrong: 'Open it from the voice room again.' })
  try {
    const pass = await watchPass(it.server, it.room, it.user, byServer)
    if ('stun' in pass) outDirect.add(key)
    else outDirect.delete(key)
    if (out.has(key)) tellOut({ key, say: [{ do: 'sound', sound: toSend() }, { do: 'deafen', on: v.deaf }, pass] })
  } catch (e) {
    tellOut({ key, wrong: failure(e).text })
  }
}

// ---- sharing -----------------------------------------------------------------------------------

type ShareNews = { server: string; room: number; event: { event: string; direct?: number; server?: boolean; reason?: string; text?: string; width?: number; height?: number; fps?: number; kbps?: number; dropped?: number; encoder?: string } }

export async function share(what: { source: object; sound: string; height: number | null; fps: number; cursor: boolean }, byPage = false) {
  const { server, room } = v
  if (!server || !room) return
  set({ sharing: { state: 'starting' } })
  const start = () => call<{ height: number; fps: number; kbps: number }>('share_start', { server, room, ...what })
  try {
    if (byPage) await shareByPage(server, what.fps, start)
    else await start()
  } catch (e) {
    set({ sharing: null })
    throw e
  }
  sayReach()
}
/** Who shares sends to more people directly while the server can't pass it on. */
const sayReach = () => { if (v.sharing && v.byServer !== null) void call('share_reach', { server: v.byServer }).catch(() => {}) }
export const stopSharing = () => call('share_stop').catch(complain)

function shareNews({ event: e }: ShareNews) {
  switch (e.event) {
    case 'starting': return set({ sharing: { state: 'starting', encoder: e.encoder } })
    case 'sending': if (v.sharing) set({ sharing: { ...v.sharing, direct: e.direct, server: e.server } }); return
    case 'live':
      if (v.sharing?.state !== 'live') chime('live')
      return set({ sharing: { ...v.sharing, state: 'live', height: e.height, fps: e.fps, encoder: e.encoder } })
    case 'stats': if (v.sharing) set({ sharing: { ...v.sharing, kbps: e.kbps, dropped: e.dropped } }); return
    case 'log': return console.info('share:', e.text)
    case 'stopped':
      if (v.sharing?.state === 'live') chime('ended')
      set({ sharing: null })
      if (e.reason !== 'asked') note(e.text || 'Sharing stopped.', e.reason !== 'source_closed')
  }
}

// ---- sounds --------------------------------------------------------------------------------------

export const playSound = (chime: Chime) => say({ do: 'play', chime, volume: loudOf(), speaker: soundOf().speaker })
export const chime = (c: Chime) => { if (isOn(c)) playSound(c) }
const others = (all: Record<number, InVoice[]>) => ((v.room && all[v.room]) || []).filter((p) => !isMe(p.user))

/** Whoever waits to hear if the frame takes a sound. */
const taking = new Map<Chime, (wrong: 'bad' | 'long' | null) => void>()
/** Puts someone's own file in place of a sound, or with null the app's again. Null when done, else why not. */
export async function setOwnSound(c: Chime, file: File | null): Promise<string | null> {
  if (file && file.size > MOST) return 'That file is too large. Use one of up to 5 MB.'
  const data = file && await file.arrayBuffer().catch(() => null)
  if (file && !data) return 'That file can\'t be read.'
  const wrong = await new Promise<'bad' | 'long' | null | 'late'>((done) => {
    taking.set(c, done)
    say({ do: 'own_sound', chime: c, data })
    setTimeout(() => done('late'), 10000)
  })
  taking.delete(c)
  if (wrong) return { bad: 'That file isn\'t a sound the app can play. Use an MP3, WAV, OGG or M4A file.', long: 'That sound is too long. Use one of up to 15 seconds.', late: 'The sound couldn\'t be tried. Close Hearth and open it again.' }[wrong]
  try { await keepFile(c, data) } catch { return 'The sound couldn\'t be saved, so it\'s used until you close Hearth.' }
  const { [c]: _, ...rest } = get().settings.own_sounds ?? {}
  await saveSettings({ own_sounds: file ? { ...rest, [c]: file.name } : rest })
  return null
}
async function ownSounds() {
  for (const c of Object.keys(get().settings.own_sounds ?? {}) as Chime[]) {
    const data = await fileOf(c).catch(() => null)
    if (data) say({ do: 'own_sound', chime: c, data })
  }
}

type Sent = { is: string; error?: { detail?: { error?: unknown } } }
/** A video the server had already is no failure: it is posted all the same. */
const uploadNews = ({ is, error }: Sent) => { if (is === 'done') chime('uploaded'); else if (is === 'failed' && error?.detail?.error !== 'duplicate') chime('upload_failed') }

/** What is different about the others in the room, a sound for each kind of it. */
function hearOf(old: InVoice[], now: InVoice[]) {
  const both = now.flatMap((p) => { const o = old.find((x) => x.user === p.user); return o ? [[o, p] as const] : [] })
  if (now.length > both.length) chime('joined')
  if (old.length > both.length) chime('left')
  if (both.some(([o, p]) => !o.sharing && p.sharing)) chime('someone_live')
  if (both.some(([o, p]) => o.sharing && !p.sharing)) chime('someone_ended')
  // The server says who watches, and not whom. With one screen to watch there is no doubt.
  if (v.sharing?.state !== 'live' || [...old, ...now].some((p) => p.sharing)) return
  if (both.some(([o, p]) => !o.watching && p.watching)) chime('watched')
  if (both.some(([o, p]) => o.watching && !p.watching)) chime('unwatched')
}

/** What the service says that has to do with going from app to app. */
function directNews(server: string, m: NonNullable<News['message']>) {
  if (m.type === 'share_end' && m.text && server === v.server) return note(m.text, true)
  if (m.type === 'voice_end' && server === v.server && says) {
    off()
    return note(m.why === 'refused' && m.text ? m.text : m.why === 'elsewhere' ? ENDED.elsewhere : ENDED.removed, true)
  }
  if (m.type === 'signal' && m.from && m.data) {
    if (server === v.server) say({ do: 'signal', from: m.from, data: m.data })
    for (const [key, it] of out) if (it.server === server && it.user === m.from) tellOut({ key, say: [{ do: 'signal', from: m.from, data: m.data }] })
    return
  }
  if (m.type !== 'hello' && m.type !== 'voice') return
  if (m.type === 'hello') {
    // It may have forgotten while there was no connection.
    for (const d of direct.values()) if (d.server === server) sayWatch(server, d.user, true)
    if (server === v.server && says && v.state !== 'joining') {
      sayVoice()
      set({ state: 'on' })
    }
    void tidyUp(server, m.voice ?? {}, m.me?.id)
  }
  if (server !== v.server || !v.room) return
  const here = m.voice?.[v.room] ?? []
  // A service that started again doesn't know yet who is here.
  if (!here.some((p) => isMe(p.user))) return
  say({ do: 'people', users: here.map((p) => p.user) })
  const shares = (user: number) => here.some((p) => p.user === user && p.sharing)
  for (const [where, d] of direct) {
    if (d.server !== server || shares(d.user)) continue
    if (where === 'app') say({ do: 'watch_over', user: d.user })
    else tellOut({ key: where, say: [{ do: 'watch_over', user: d.user }] })
  }
  // Over the server a screen may be gone for a moment only, so this has the last word there too.
  if (liveOf(get(), server).routes.share === 'server') return
  const over = (user: number) => !isMe(user) && !shares(user)
  if (server === v.server && v.watching && !comesDirectly && over(v.watching.user)) say({ do: 'watch_over', user: v.watching.user })
  for (const [key, it] of out) if (it.server === server && !outDirect.has(key) && over(it.user)) tellOut({ key, say: [{ do: 'watch_over', user: it.user }] })
}

/** Someone wrote one's name in a room that isn't being looked at. */
function sayMention(server: string, m: Message) {
  chime('message')
  if (document.hasFocus()) return
  const s = get()
  const at = { server, room: m.room, message: m.id }
  // Others can see it on the screen that is shared.
  if (v.sharing && s.settings.private_hide !== false) return host.notifyRoom('You were mentioned', 'Hidden, because others can see your screen', at)
  const { rooms, people } = liveOf(s, server)
  const room = rooms.find((r) => r.id === m.room)
  host.notifyRoom(`${m.name ?? 'Someone'} mentioned you${room ? ` in ${room.kind === 'text' ? '#' : ''}${room.name}` : ''}`, spoken(m.text ?? '', people), at)
}

let last = 0
type News = { server: string; is: string; message?: { type: string; message?: Message; voice?: Record<number, InVoice[]>; me?: Me; from?: number; data?: Signal; why?: string; text?: string } }
function roomsNews({ server, is, message: m }: News) {
  // Whoever came or went while the server couldn't be reached isn't news once it can.
  if (is === 'offline' && server === v.server) {
    there = null
    if (says && v.state === 'on') set({ state: 'reconnecting' })
  }
  if (is === 'no_rooms' && server === v.server && says) return off()
  if (is !== 'message' || !m) return
  directNews(server, m)
  if (m.type === 'message' && m.message) {
    const { room, user } = m.message
    const s = get()
    const { me } = liveOf(s, server)
    const seen = document.hasFocus() && s.server === server && !s.adding && !s.inbox && !s.prefs && !s.capture && 'room' in s.page && s.page.room === room
    if (seen || user === me?.id) return
    const forMe = mentions(m.message.text, me?.username)
    if (!tells(noticesOf(s.settings.notices, server), forMe)) return
    const named = forMe && s.settings.mention_notes !== false
    if (!named && Date.now() - last < 1000) return
    last = Date.now()
    if (named) return sayMention(server, m.message)
    chime('message')
  }
  if ((m.type === 'hello' || m.type === 'voice') && server === v.server && was) {
    const now = others(m.voice ?? {})
    if (there) hearOf(there, now)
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
  listen<{ server: string }>('signed_out', ({ server }) => { if (server === v.server && says) off() })
  listen<{ server: string }>('unfit', ({ server }) => { if (server === v.server) off() })
  listen<ShareNews>('share', shareNews)
  startPageShare()
  listen<Sent>('upload', uploadNews)
  listen<boolean>('talk', (down) => {
    if (down !== v.talking && v.state === 'on' && usesKey() && !v.muted && !v.deaf) chime(down ? 'talk_on' : 'talk_off')
    set({ talking: down })
    apply()
  })
  streams.addEventListener('message', ({ data: m }: MessageEvent<FromStream | ToStream>) => { if ('ask' in m) void asked(m) })
  window.addEventListener('message', (e: MessageEvent<FromVoice>) => {
    if (!frame || e.source !== frame.contentWindow || e.origin !== new URL(VOICE).origin && e.origin !== VOICE) return
    const m = e.data
    switch (m?.is) {
      case 'ready':
        isReady = true
        waiting.forEach(say)
        waiting = []
        void ownSounds()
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
            const { voice, me } = liveOf(get(), v.server)
            there = v.server ? others(voice) : null
            if (v.server) void tidyUp(v.server, voice, me?.id)
            chime('connected')
          }
          set({ state: 'on' })
          return watchWanted()
        }
        if (m.state !== 'ended') return set({ state: 'reconnecting' })
        set({ watching: null, speaking: [] })
        if (m.why === 'lost' || (m.why === 'failed' && tries > 0)) {
          if (was) chime('lost')
          was = false
          return again()
        }
        off()
        return note(ENDED[m.why], true)
      case 'speaking': return set({ speaking: m.users })
      case 'line': return set({ ms: m.ms, over: m.over })
      case 'apart': return set({ apart: m.users })
      case 'server':
        if (v.state === 'off') return
        set({ byServer: m.on })
        return sayReach()
      case 'pass': return void passAgain()
      case 'signal': return v.server ? signalTo(v.server, m.to, m.data) : undefined
      case 'mic':
        set({ mic: m.ok ? 'ok' : m.why ?? 'none' })
        if (!m.ok) note({ blocked: MAC ? 'macOS doesn\'t let Hearth use the microphone. Allow it in System Settings, under Privacy & Security.' : 'Windows doesn\'t let Hearth use the microphone. Allow it in Windows\' privacy settings.', busy: 'Another program is keeping the microphone to itself.', none: 'No microphone was found. You can still listen.' }[m.why ?? 'none'], true)
        return
      case 'watch':
        if (v.watching?.user !== m.user) return
        if (m.state === 'playing' && v.server && comesDirectly) startDirect('app', v.server, m.user)
        if (m.state !== 'ended') return set({ watching: { user: m.user, state: m.state, width: m.width, height: m.height } })
        stopDirect('app')
        if (m.why === 'direct') return void watch(m.user, true)
        set({ watching: null })
        if (m.why !== 'removed' && !(m.why === 'over' && isMe(m.user))) note(m.why === 'over' ? 'They stopped sharing.' : m.why === 'never' ? NO_WAY : 'The shared screen was cut off.', m.why !== 'over')
        return
      case 'devices': return set({ mics: m.mics, speakers: m.speakers, calls: m.calls })
      case 'level': return set({ level: m.value, open: m.open })
      case 'own_sound': return taking.get(m.chime)?.(m.wrong)
    }
  })
}

export const showVoice = () => { if (v.server && v.room) open(v.server, { at: 'voice', room: v.room }) }
