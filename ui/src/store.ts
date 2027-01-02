// Everything the screens show, and what changes it.
import { useSyncExternalStore } from 'react'
import { call, failure, type Failure, host, listen, type Picked, thumb } from './bridge'
import type { Chime } from '../voice/messages'
import type { CapPage } from './capture'
import { forgetKept } from './kept'
import { spaced } from './marks'
import { mentions } from './mentions'
import { type Kept, withNotices } from './notices'
import { goneFrom, missed, without } from './rooms'
import type { Attached, Game, InVoice, Me, Message, Person, Room, Route, Server, Uploader } from './types'

/** `message`: one to bring into view there. */
export type Page =
  | { at: 'text'; room: number; message?: number } | { at: 'voice'; room: number; chat?: true; message?: number } | { at: 'videos' } | { at: 'video'; id: string; /** To change those. */ details?: boolean }
  | { at: 'images' } | { at: 'image'; id: string; details?: boolean } | { at: 'profile'; username: string; tab?: ProfileTab } | { at: 'upload' }
  /** `by`: whose profile it was opened from. */
  | { at: 'games' } | { at: 'game'; id: number; by?: string }
  | { at: 'settings'; tab: SettingsTab } | { at: 'home' }
export type ProfileTab = 'videos' | 'images' | 'games'
export type SettingsTab = 'devices' | 'private' | 'server' | 'rooms'
/** The app's own settings. */
export type PrefsTab = 'general' | 'voice' | 'sounds' | 'updates'

export type Talk = { list: Message[]; quoted: Record<number, Message>; more: boolean; loaded: boolean }
export type Live = {
  status: 'connecting' | 'online' | 'offline' | 'no_rooms'
  /** Whether WebSockets are kept from the server, and how often connecting failed since it last worked. */
  blocked: boolean
  misses: number
  me: Me | null
  /** Why this version of the app and the server's can't work together. */
  unfit: Failure | null
  rooms: Room[]
  people: Person[]
  voice: Record<number, InVoice[]>
  /** The newest message in each room, and the newest this account has read. */
  newest: Record<number, number>
  read: Record<number, number>
  /** The unread messages in each room that mention this account. */
  mentions: Record<number, number[]>
  talk: Record<number, Talk>
  typing: Record<number, Record<number, number>>
  /** Goes up each time something is pinned or unpinned in a room. */
  pins: Record<number, number>
  /** The most a shared screen may be. A height of null: as large as the screen is. */
  share: { height: number | null; fps: number; mbps: number }
  routes: { share: Route; voice: Route }
  /** Who tells this PC how it is seen from outside, for connecting directly. */
  stun: string[]
  /** Whether the server goes by what apps say of who is in voice, also where sound goes over it too. */
  says: boolean
}

export type Sending = {
  key: number; id: number | null; server: string; file: number; name: string; size: number; kind: 'video' | 'image' | null
  details: { title?: string; folder?: string; game_id?: number; tag_ids: number[]; chat_only?: boolean; private?: boolean }
  /** The one picked for it. It's added to the server first if it isn't there. */
  game?: Game | null
  /** Whether it goes in a folder of that game's name, and not in the one in `details`. It does unless that was turned off. */
  sorted?: boolean
  postTo: number | null
  /** One of this PC's clips, by its number. */
  recording?: number
  /** Dropped in the room it is posted to, and seen to there. */
  inRoom: boolean
  /** What was written with it, and the message it answers. */
  text?: string; reply_to?: number
  /** The file sent just before it, which is posted first. */
  after?: number
  /** `added`: with the message being written in its room, and sent when that is. */
  state: 'draft' | 'added' | 'waiting' | 'going' | 'done' | 'failed'
  sent: number; began: number; error?: string
}

/** A message that isn't sent yet. Files of this PC that go with it are in `sending`. */
export type Writing = { text: string; media: Attached[] }

export type Settings = {
  /** The one game capture goes by, and that the app opens with. */
  home_server?: string
  /** `by_hand`: whether `least` says how loud the microphone has to be, in decibels, and not the app. */
  sound?: { mic?: string; speaker?: string; echo: boolean; noise: boolean; gain: boolean; by_hand?: boolean; least?: number }
  push_to_talk?: boolean; push_to_talk_key?: number; push_to_talk_name?: string
  /** From before each sound had a switch: what they said holds until that one is touched. */
  message_sounds?: boolean; voice_sounds?: boolean
  sounds?: Partial<Record<Chime, boolean>>; sound_volume?: number
  /** The names of someone's own files. */
  own_sounds?: Partial<Record<Chime, string>>
  chat_width?: number
  /** Clips in chats as a low row, and not as a large picture. */
  compact_clips?: boolean
  /** What links lead to, which the app asks each site for. Not there: yes. */
  link_previews?: boolean
  /** The previews someone hid here, the newest last. */
  hidden_previews?: string[]
  volumes?: Record<string, Record<number, number>>
  close_quits?: boolean; start_with_windows?: boolean
  /** Whether new versions are downloaded and installed without asking. On until turned off. */
  auto_update?: boolean
  share?: { height: number | null; fps: number }
  /** After how many minutes without a touch someone is shown as away. 0: never. */
  away_after?: number
  /** What notifications of private messages say. Both are on until turned off. */
  private_text?: boolean; private_hide?: boolean
  /** Whether being mentioned in a room is said. On until turned off. */
  mention_notes?: boolean
  /** Which servers are muted, and what each notifies about. */
  notices?: Kept
}

export type State = {
  started: boolean
  servers: Server[]
  server: string | null
  page: Page
  /** Game capture's page, while that is open and not a server. */
  capture: CapPage | null
  /** The app's settings, while those are open and not a server. */
  prefs: PrefsTab | null
  /** Private messages, while those are open and not a server: with whom, if with anyone. */
  inbox: { server?: string; user?: number } | null
  /** Where the clip or picture on screen was opened from. */
  from: Page | null
  /** Adding a server, and the invite or address that was opened with. */
  adding: { text: string; again?: Server; key?: number } | null
  /** The servers whose administrator didn't approve an account, and what the server said. */
  turnedDown: Record<string, string>
  live: Record<string, Live>
  sending: Sending[]
  /** What is being written in each room, by `server/room`. */
  writing: Record<string, Writing>
  settings: Settings
  /** What is open over the app, and whether it is to fill the screen. */
  viewing: { server: string; media: Attached; full: boolean } | null
  /** Whether the library shows a video or image without what is beside it. */
  theater: boolean
  note: { text: string; bad: boolean; key: number } | null
  /** What went wrong with what is being written in a room, said at its message field. `at` is its `server/room`. */
  fieldNote: { at: string; text: string; key: number } | null
}

let state: State = {
  started: false, servers: [], server: null, page: { at: 'home' }, capture: null, prefs: null, inbox: null, from: null, adding: null, turnedDown: {}, live: {}, sending: [], writing: {}, settings: {}, viewing: null, theater: false, note: null, fieldNote: null,
}
const watchers = new Set<() => void>()

export const get = () => state
export function set(change: Partial<State> | ((s: State) => Partial<State>)) {
  state = { ...state, ...(typeof change === 'function' ? change(state) : change) }
  watchers.forEach((w) => w())
}
export function useStore<T>(pick: (s: State) => T): T {
  return useSyncExternalStore((w) => (watchers.add(w), () => void watchers.delete(w)), () => pick(state))
}

const NOTHING: Live = {
  status: 'connecting', blocked: false, misses: 0, me: null, unfit: null, rooms: [], people: [], voice: {}, newest: {}, read: {}, mentions: {}, talk: {}, typing: {}, pins: {},
  share: { height: 1080, fps: 60, mbps: 8 },
  // A server from before there was a choice says nothing of it.
  routes: { share: 'server', voice: 'server' }, stun: [], says: false,
}
export const liveOf = (s: State, id: string | null): Live => (id && s.live[id]) || NOTHING
export const useLive = (id: string | null) => useStore((s) => liveOf(s, id))
export function setLive(id: string, change: Partial<Live> | ((l: Live) => Partial<Live>)) {
  const now = liveOf(state, id)
  set({ live: { ...state.live, [id]: { ...now, ...(typeof change === 'function' ? change(now) : change) } } })
}

let noteKey = 0
export function note(text: string, bad = false) {
  const key = ++noteKey
  set({ note: { text, bad, key } })
  setTimeout(() => { if (state.note?.key === key) set({ note: null }) }, bad ? 7000 : 3500)
}
export const complain = (e: unknown) => note(failure(e).text, true)

/** The message fields on screen, by `server/room`. */
const fields = new Set<string>()
export function showField(server: string, room: number) {
  const at = `${server}/${room}`
  fields.add(at)
  return () => { fields.delete(at); if (state.fieldNote?.at === at) set({ fieldNote: null }) }
}
export const closeFieldNote = (key: number) => { if (state.fieldNote?.key === key) set({ fieldNote: null }) }
/** Says what went wrong at a room's message field, or where the rest is said when that isn't on screen. */
export function noteAt(server: string, room: number, text: string) {
  const at = `${server}/${room}`
  const key = ++noteKey
  set({ fieldNote: { at, text, key } })
  // The room may only just be opening.
  setTimeout(() => { if (!fields.has(at) && state.fieldNote?.key === key) { set({ fieldNote: null }); note(text, true) } }, 100)
}

// ---- asking a server ------------------------------------------------------------------------

type Ask = { method?: 'GET' | 'POST' | 'PUT' | 'DELETE'; query?: Record<string, string>; body?: unknown }
export async function ask<T>(server: string, path: string, { method = 'GET', query, body }: Ask = {}): Promise<T> {
  const answer = await call<T>('ask', { server, method, path, query: Object.entries(query ?? {}), body: body ?? null })
  // A clip that was deleted or renamed isn't shown as it was, not even for a moment.
  if (method !== 'GET' && /^\/api\/(videos?|images?)\/(details|delete|[^/]+\/(game|tags))\b/.test(path)) forgetKept(server)
  return answer
}

/** Whether the server can do it: an older one can't. */
export const has = (me: Me | null, feature: NonNullable<Me['features']>[number]) => !!me?.features?.includes(feature)
/** What these were part of on a server from before it had room_permissions. */
const PART_OF: Record<string, string> = { write_in_rooms: 'use_rooms', use_voice: 'use_rooms', manage_hearth: 'manage_rooms', permanent_invites: 'invite_people' }
/** Moderating rooms isn't asked here: `me.moderator` is that, on every server. */
export const can = (me: Me | null, permission: string) => !!me && (me.admin || me.permissions.includes((!has(me, 'room_permissions') && PART_OF[permission]) || permission))
/** Whether someone may do that to what `who` uploaded: to anyone's, or to their own. */
export const mineOr = (me: Me | null, who: Uploader, any: string, own: string) =>
  !!me && (me.admin || me.permissions.includes(any) || (me.permissions.includes(own) && who?.username === me.username))
/** Why someone can't write in rooms now, or null when they can. */
export const cantWrite = (me: Me | null) => (me?.restriction ? (me.restriction.kind === 'ban' ? 'You\'re banned from chat here.' : 'You\'re timed out, and can read but not write.')
  : me && !can(me, 'write_in_rooms') ? 'You can read here, but not write.' : null)

// ---- servers ----------------------------------------------------------------------------------

export async function start() {
  listen<{ server: string; is: string; message?: Incoming; blocked?: boolean }>('rooms', (e) => heard(e.server, e.is, e.message, e.blocked))
  listen<{ server: string }>('signed_out', ({ server }) => {
    const s = state.servers.find((x) => x.id === server)
    set({ servers: state.servers.map((x) => (x.id === server ? { ...x, signed_in: false } : x)) })
    if (s) note(`You were signed out of ${s.name}.`, true)
  })
  listen<{ server: string; error: Failure }>('unfit', ({ server, error }) => {
    setLive(server, { ...NOTHING, unfit: error })
    lookAgain(server)
  })
  listen<{ id: number; is: string; sent?: number; error?: Failure }>('upload', uploadNews)
  const [servers, settings] = await Promise.all([call<Server[]>('servers'), call<Settings>('settings')])
  set({ started: true, servers, settings, server: firstOf(servers, settings) })
  servers.filter((s) => s.signed_in).forEach((s) => void connect(s.id))
  servers.filter((s) => s.waiting).forEach((s) => void checkWait(s.id))
}

/** What the app opens with: the home server, or the first on the list. Never game capture. */
export const firstOf = (servers: Server[], settings: Settings) => (servers.find((s) => s.id === settings.home_server) ?? servers[0])?.id ?? null

/** Takes up the name and picture the server goes by now, which its administrator can change.
 *  Also whether its version still works with this app: when it doesn't, 'unfit' says so. */
export async function refresh(id: string): Promise<'fits' | 'unfit' | 'unknown'> {
  try {
    const now = await call<Server>('server_refresh', { server: id })
    set({ servers: state.servers.map((s) => (s.id === id ? { ...s, name: now.name, picture: now.picture } : s)) })
    return 'fits'
  } catch (e) { return isUnfit(failure(e)) ? 'unfit' : 'unknown' }
}
const isUnfit = (f: Failure) => f.code === 'old_app' || f.code === 'old_server'

const looks = new Map<string, ReturnType<typeof setTimeout>>()
/** Goes on asking a server that didn't fit, until it was updated. */
function lookAgain(id: string) {
  clearTimeout(looks.get(id))
  looks.set(id, setTimeout(() => void retry(id), 60000))
}
export async function retry(id: string) {
  if (!state.servers.some((s) => s.id === id && s.signed_in) || !liveOf(state, id).unfit) return
  const now = await refresh(id)
  if (now === 'unknown') return lookAgain(id)
  if (now === 'unfit') return // It was said again, and is looked at again.
  clearTimeout(looks.get(id))
  await connect(id)
}

export async function connect(id: string) {
  setLive(id, { ...NOTHING })
  const fits = refresh(id)
  try {
    const me = await ask<Me>(id, '/api/app/me')
    if (await fits === 'unfit') return
    // A server whose owner hasn't turned rooms on. The connection goes on trying, and gets
    // through once they are.
    setLive(id, has(me, 'rooms') ? { me } : { me, status: 'no_rooms' })
    await call('rooms_open', { server: id })
  } catch (e) {
    const f = failure(e)
    if (f.code === 'signed_out' || isUnfit(f) || await fits === 'unfit') return
    setLive(id, { status: 'offline' })
    // The rooms connection tries again by itself, once there has been one.
    setTimeout(() => { if (state.servers.some((s) => s.id === id && s.signed_in) && !liveOf(state, id).me) void connect(id) }, 15000)
  }
}

export function open(server: string, page: Page = { at: 'home' }) {
  set({ server, page, capture: null, prefs: null, inbox: null, from: null, adding: null })
}
const isMedia = (p: Page) => p.at === 'video' || p.at === 'image'
export const go = (page: Page) => set((s) => ({ page, capture: null, prefs: null, inbox: null, from: !isMedia(page) ? null : isMedia(s.page) ? s.from : s.page }))
export const openPrefs = (prefs: PrefsTab = 'general') => set({ prefs, capture: null, inbox: null, adding: null })
export const openInbox = (server?: string, user?: number) => set({ inbox: { server, user }, capture: null, prefs: null, adding: null })
const above = (p: Page): Page => (p.at !== 'game' ? { at: p.at === 'image' ? 'images' : 'videos' } : p.by ? { at: 'profile', username: p.by, tab: 'games' } : { at: 'games' })
/** From a clip, picture or game to where it was opened. */
export const back = () => set((s) => ({ page: s.from ?? above(s.page), from: null }))

export async function joined(server: Server) {
  forgetKept(server.id)
  const { [server.id]: _, ...turnedDown } = state.turnedDown
  set({ turnedDown, servers: [...state.servers.filter((s) => s.id !== server.id), server] })
  open(server.id)
  await connect(server.id)
}

type Answered = { is: 'waiting' } | { is: 'in' | 'password' | 'over'; server: Server; text?: string | null }
const waits = new Map<string, ReturnType<typeof setTimeout>>()
/** An account was asked for. The server is on the list from now on, and asked until someone answers. */
export function waitFor(server: Server) {
  const { [server.id]: _, ...turnedDown } = state.turnedDown
  set({ turnedDown, servers: [...state.servers.filter((s) => s.id !== server.id), server] })
  open(server.id)
  askAgain(server.id)
}
function askAgain(id: string) {
  clearTimeout(waits.get(id))
  waits.set(id, setTimeout(() => void checkWait(id), 20000))
}
/** Whether an administrator has answered: then it's signed in to, wherever in the app someone is.
 *  While nobody has, or the server can't be asked, it says so. */
export async function checkWait(id: string): Promise<string | void> {
  clearTimeout(waits.get(id))
  const waiting = () => state.servers.some((s) => s.id === id && s.waiting)
  if (!waiting()) return
  let now: Answered
  try { now = await call<Answered>('sign_up_check', { server: id }) } catch (e) { askAgain(id); return failure(e).text }
  if (now.is === 'waiting') { askAgain(id); return 'Nobody has answered yet.' }
  if (!waiting()) { // Someone took the server off the list meanwhile, and doesn't want to be in.
    if (now.is === 'in') void call('sign_out', { server: now.server.id }).catch(() => {})
    return
  }
  const { server, is, text } = now
  set({ servers: state.servers.map((s) => (s.id === id ? server : s)), turnedDown: is === 'over' ? { ...state.turnedDown, [id]: text ?? '' } : state.turnedDown })
  if (is === 'over') return note(`${server.name} didn't approve your account.`, true)
  note(is === 'in' ? `You're in. ${server.name} approved your account.` : `${server.name} approved your account. Sign in to open it.`)
  if (is === 'in') {
    forgetKept(id)
    await connect(id)
  }
}

export async function leaveServer(id: string) {
  const { told } = await call<{ told: boolean }>('sign_out', { server: id })
  forgetKept(id)
  const servers = state.servers.filter((s) => s.id !== id)
  const { [id]: _, ...live } = state.live
  set({
    servers, live, server: firstOf(servers, state.settings), page: { at: 'home' }, from: null, inbox: state.inbox?.server === id ? null : state.inbox,
    sending: state.sending.filter((s) => s.server !== id || s.state !== 'added'),
    writing: Object.fromEntries(Object.entries(state.writing).filter(([at]) => !at.startsWith(`${id}/`))),
  })
  if (state.settings.notices?.[id]) void saveSettings({ notices: withNotices(state.settings.notices, id, { muted: false, about: 'all' }) })
  if (!told) note('The server couldn\'t be told. Remove this device in its account settings when it\'s back.', true)
}

export async function saveSettings(change: Partial<Settings>) {
  set({ settings: { ...state.settings, ...change } })
  await call('settings_save', Object.fromEntries(Object.entries(change).map(([k, v]) => [k, v ?? null]))).catch(complain)
}

/** The settings are one small file: past this many, the ones hidden first show again. */
const MOST_HIDDEN = 400
/** Hides the preview of one link in one message, on this PC only, or shows it again. */
export function hidePreview(which: string, hide: boolean) {
  const others = (state.settings.hidden_previews ?? []).filter((x) => x !== which)
  void saveSettings({ hidden_previews: hide ? [...others, which].slice(-MOST_HIDDEN) : others })
}

// ---- rooms --------------------------------------------------------------------------------------

type Incoming = {
  type: string; nonce?: string; message?: Message; quoted?: Message; id?: number; room?: number; user?: number; code?: string; text?: string
  rooms?: Room[]; people?: Person[]; voice?: Record<number, InVoice[]>; me?: Me
  routes?: Live['routes']; stun?: string[]; says?: boolean
  reactions?: Message['reactions']; pinned?: boolean
}

const pending = new Map<string, (error: string | null) => void>()

/** Takes up which rooms there are. What was kept of a deleted one goes with it, also what was being
 *  written there: an older server gives its number to the next room, which would show all of it. */
function roomsNow(id: string, rooms: Room[]) {
  const l = liveOf(state, id)
  const gone = goneFrom(l.rooms, rooms)
  if (!gone.length) return setLive(id, { rooms })
  setLive(id, { rooms, talk: without(l.talk, gone), newest: without(l.newest, gone), read: without(l.read, gone), mentions: without(l.mentions, gone), typing: without(l.typing, gone), pins: without(l.pins, gone) })
  set({
    writing: Object.fromEntries(Object.entries(state.writing).filter(([at]) => !gone.some((room) => at === `${id}/${room}`))),
    sending: state.sending.filter((s) => s.server !== id || !s.inRoom || !gone.includes(s.postTo!) || (s.state !== 'added' && s.state !== 'draft')),
  })
}

function heard(id: string, is: string, m?: Incoming, blocked = false) {
  if (is === 'offline') {
    pending.forEach((done) => done('Not sent: the server can\'t be reached.'))
    pending.clear()
    return setLive(id, (l) => ({ ...missed(l, blocked), voice: {} }))
  }
  if (is === 'no_rooms') return setLive(id, { status: 'no_rooms' })
  if (is !== 'message' || !m) return
  if (['message', 'edited', 'deleted', 'reactions', 'pinned'].includes(m.type)) {
    for (const d of during) if (d.id === id && d.room === (m.room ?? m.message?.room)) d.said.push(m)
  }
  switch (m.type) {
    case 'hello':
      if (liveOf(state, id).status === 'offline') void refresh(id)
      roomsNow(id, m.rooms ?? [])
      setLive(id, { status: 'online', blocked: false, misses: 0, me: m.me ?? null, people: m.people ?? [], voice: m.voice ?? {}, routes: m.routes ?? NOTHING.routes, stun: m.stun ?? [], says: m.says === true })
      if (left) sayLeft(id)
      return void catchUp(id)
    case 'rooms': return roomsNow(id, m.rooms ?? [])
    case 'people': return setLive(id, { people: m.people ?? [] })
    case 'voice': return setLive(id, { voice: m.voice ?? {} })
    case 'me': return setLive(id, { me: m.me ?? null })
    case 'message': {
      const msg = m.message!
      settle(m.nonce, null)
      setLive(id, (l) => {
        const talk = l.talk[msg.room]
        const { [msg.user ?? 0]: _, ...typing } = l.typing[msg.room] ?? {}
        return {
          newest: { ...l.newest, [msg.room]: Math.max(l.newest[msg.room] ?? 0, msg.id) },
          ...(msg.user === l.me?.id ? readTo(l, msg.room, msg.id) : named(l, msg)),
          talk: talk?.loaded ? { ...l.talk, [msg.room]: { ...talk, list: put(talk.list, msg), quoted: m.quoted ? { ...talk.quoted, [m.quoted.id]: m.quoted } : talk.quoted } } : l.talk,
          typing: { ...l.typing, [msg.room]: typing },
        }
      })
      return
    }
    case 'edited':
      setLive(id, (l) => named(l, m.message!))
      return change(id, m.message!.room, (list) => list.map((x) => (x.id === m.message!.id ? m.message! : x)))
    case 'deleted':
      setLive(id, (l) => unnamed(l, m.room!, (x) => x !== m.id))
      return change(id, m.room!, (list) => list.map((x) => (x.id === m.id ? { id: x.id, room: x.room, at: x.at, deleted: true } : x)))
    case 'reactions': return change(id, m.room!, (list) => list.map((x) => (x.id === m.id ? { ...x, reactions: m.reactions } : x)))
    case 'pinned':
      setLive(id, (l) => ({ pins: { ...l.pins, [m.room!]: (l.pins[m.room!] ?? 0) + 1 } }))
      return change(id, m.room!, (list) => list.map((x) => (x.id === m.id ? { ...x, pinned: m.pinned } : x)))
    case 'read': return setLive(id, (l) => readTo(l, m.room!, m.id!))
    case 'typing': return setLive(id, (l) => ({ typing: { ...l.typing, [m.room!]: { ...l.typing[m.room!], [m.user!]: Date.now() } } }))
    case 'error':
      if (!settle(m.nonce, m.text ?? 'Not sent.')) note(m.text ?? 'That didn\'t work.', true)
  }
}

const put = (list: Message[], m: Message) => (list.some((x) => x.id === m.id) ? list : [...list, m].sort((a, b) => a.id - b.id))
function change(id: string, room: number, how: (l: Message[]) => Message[]) {
  // What a reply shows of an older message changes with it.
  setLive(id, (l) => (l.talk[room] ? { talk: { ...l.talk, [room]: { ...l.talk[room], list: how(l.talk[room].list), quoted: Object.fromEntries(how(Object.values(l.talk[room].quoted)).map((x) => [x.id, x])) } } } : {}))
}
const unnamed = (l: Live, room: number, stays: (id: number) => boolean) => (l.mentions[room]?.length ? { mentions: { ...l.mentions, [room]: l.mentions[room].filter(stays) } } : {})
/** Keeps count of the unread messages that mention this account: an edit can add one, or take one away. */
function named(l: Live, m: Message): Partial<Live> {
  const now = l.mentions[m.room] ?? []
  const is = m.user !== l.me?.id && m.id > (l.read[m.room] ?? 0) && mentions(m.text, l.me?.username)
  if (is === now.includes(m.id)) return {}
  return { mentions: { ...l.mentions, [m.room]: is ? [...now, m.id] : now.filter((x) => x !== m.id) } }
}
function readTo(l: Live, room: number, id: number): Partial<Live> {
  const read = Math.max(l.read[room] ?? 0, id)
  return { read: { ...l.read, [room]: read }, ...unnamed(l, room, (x) => x > read) }
}
function settle(nonce: string | undefined, error: string | null) {
  const done = nonce && pending.get(nonce)
  if (!done) return false
  pending.delete(nonce)
  done(error)
  return true
}

/** After connecting, also again: what was said meanwhile. */
async function catchUp(id: string) {
  try {
    const all = await ask<{ rooms: Room[]; share: Live['share'] }>(id, '/api/rooms')
    setLive(id, (l) => ({
      newest: Object.fromEntries(all.rooms.map((r) => [r.id, r.newest ?? 0])), read: Object.fromEntries(all.rooms.map((r) => [r.id, r.read ?? 0])), share: all.share,
      mentions: Object.fromEntries(all.rooms.map((r) => [r.id, r.mentions ?? (l.mentions[r.id] ?? []).filter((x) => x > (r.read ?? 0))])),
    }))
    for (const room of Object.keys(liveOf(state, id).talk)) void loadTalk(id, Number(room))
  } catch { /* the next connection asks again */ }
}

type Pageful = { messages: Message[]; quoted: Message[]; more: boolean }
const quotes = (p: Pageful) => Object.fromEntries(p.quoted.map((m) => [m.id, m]))

/** What is said of a room while its messages are on their way. The answer may be from before it. */
const during = new Set<{ id: string; room: number; said: Incoming[] }>()

export async function loadTalk(id: string, room: number) {
  const now = { id, room, said: [] as Incoming[] }
  during.add(now)
  try {
    const p = await ask<Pageful>(id, `/api/rooms/${room}/messages`)
    // The room can have been deleted while they were on their way.
    setLive(id, (l) => (l.rooms.some((r) => r.id === room) ? { talk: { ...l.talk, [room]: { list: p.messages, quoted: quotes(p), more: p.more, loaded: true } } } : {}))
  } finally { during.delete(now) }
  for (const m of now.said) heard(id, 'message', m)
}
export async function loadOlder(id: string, room: number) {
  const talk = liveOf(state, id).talk[room]
  if (!talk?.more || !talk.list.length) return
  const p = await ask<Pageful>(id, `/api/rooms/${room}/messages`, { query: { before: String(talk.list[0].id) } })
  // Asked for twice at once, by scrolling and by looking for a message, it comes twice.
  setLive(id, (l) => (l.talk[room]?.list.length ? { talk: { ...l.talk, [room]: { ...l.talk[room], list: [...p.messages.filter((m) => m.id < l.talk[room].list[0].id), ...l.talk[room].list], quoted: { ...quotes(p), ...l.talk[room].quoted }, more: p.more } } } : {}))
}

export const tell = (server: string, message: object) => call<boolean>('rooms_send', { server, message })

// ---- away ------------------------------------------------------------------------------------------

export const awayAfter = (s: Settings) => s.away_after ?? 10
let left = false
/** Whether nobody is at the PC now. The server shows someone as away once that is so on every
 *  device they are connected with, and forgets it with the connection. */
export function leftPC(now: boolean) {
  if (now === left) return
  left = now
  for (const s of state.servers) if (liveOf(state, s.id).status === 'online') sayLeft(s.id)
}
const sayLeft = (id: string) => void tell(id, { type: 'idle', idle: left }).catch(() => {})

/** For what shows once the server has done it: says so when it can't be asked. */
export async function tellOr(server: string, message: object) {
  if (!(await tell(server, message).catch(() => false))) note('The server can\'t be reached. Try again in a moment.', true)
}

/** Loads further back until a message is there. False when it isn't any more. */
export async function reach(server: string, room: number, id: number): Promise<boolean> {
  for (;;) {
    const talk = liveOf(state, server).talk[room]
    if (talk?.list.some((m) => m.id === id)) return true
    if (!talk?.more || !talk.list.length || talk.list[0].id < id) return false
    await loadOlder(server, room)
    if (liveOf(state, server).talk[room]?.list[0].id === talk.list[0].id) return false
  }
}

/** Null when it was sent, else why not. */
export async function sendMessage(server: string, room: number, text: string, extra: { reply_to?: number; media?: { type: string; id: string } } = {}): Promise<string | null> {
  const nonce = crypto.randomUUID()
  const answer = new Promise<string | null>((done) => {
    pending.set(nonce, done)
    setTimeout(() => settle(nonce, 'Not sent: the server didn\'t answer.'), 10000)
  })
  if (!(await tell(server, { type: 'send', room, text, nonce, ...extra }).catch(() => false))) settle(nonce, 'Not sent: the server can\'t be reached.')
  return answer
}

const EMPTY: Writing = { text: '', media: [] }
export const writingIn = (s: State, server: string, room: number) => s.writing[`${server}/${room}`] ?? EMPTY
export function write(server: string, room: number, how: (now: Writing) => Partial<Writing>) {
  const now = writingIn(state, server, room)
  set({ writing: { ...state.writing, [`${server}/${room}`]: { ...now, ...how(now) } } })
}
/** Puts something of the library with what is being written in a room. */
export const attach = (server: string, room: number, m: Attached) =>
  write(server, room, ({ media }) => ({ media: media.some((x) => x.type === m.type && x.id === m.id) ? media : [...media, m] }))

const waitsIn = (server: string, room: number) => (s: Sending) => s.state === 'added' && s.server === server && s.postTo === room

/** Sends what is written in a room, with all that was put with it. A message holds one clip or
 *  picture: the words go with the first, and the others follow in messages of their own. */
export async function sendWritten(server: string, room: number, reply_to?: number) {
  const { text, media } = writingIn(state, server, room)
  const words = spaced(text.trim(), 2000)
  const files = state.sending.some(waitsIn(server, room))
  if (!words && !media.length && !files) return
  write(server, room, () => EMPTY)
  if (!media.length && files) return sendFiles(server, room, words, reply_to)
  const all = media.length ? media : [undefined]
  for (const [i, one] of all.entries()) {
    const error = await sendMessage(server, room, i ? '' : words, { reply_to: i ? undefined : reply_to, media: one })
    if (error) {
      noteAt(server, room, error)
      // Back where it was, unless something new is being written.
      return write(server, room, (now) => ({ text: now.text || (i ? '' : text), media: [...media.slice(i), ...now.media] }))
    }
  }
  if (files) await sendFiles(server, room)
}

async function sendFiles(server: string, room: number, text?: string, reply_to?: number) {
  const keys = state.sending.filter(waitsIn(server, room)).map((s) => s.key)
  // All at once, so that none can be sent a second time.
  set({ sending: state.sending.map((s) => (keys.includes(s.key) ? { ...s, state: 'waiting', ...(s.key === keys[0] ? { text, reply_to } : { after: keys[keys.indexOf(s.key) - 1] }) } : s)) })
  for (const key of keys) await startUpload(key)
}

export function markRead(server: string, room: number) {
  const l = liveOf(state, server)
  const newest = l.newest[room] ?? 0
  if (newest <= (l.read[room] ?? 0)) return
  setLive(server, readTo(l, room, newest))
  void tell(server, { type: 'read', room, id: newest })
}
export const isUnread = (l: Live, room: number) => (l.newest[room] ?? 0) > (l.read[room] ?? 0)
/** How many unread messages mention this account, in one room or in all there are. */
export const mentionsIn = (l: Live, room?: number) => l.rooms.filter((r) => room === undefined || r.id === room).reduce((n, r) => n + (l.mentions[r.id]?.length ?? 0), 0)
/** Opens a room, at one of its messages. */
export function openRoom(server: string, room: number, message?: number) {
  const kind = liveOf(state, server).rooms.find((r) => r.id === room)?.kind
  if (kind) open(server, kind === 'text' ? { at: 'text', room, message } : { at: 'voice', room, chat: true, message })
}

// ---- uploads -------------------------------------------------------------------------------------

const mayUpload = (server: string, room: number) => {
  const may = can(liveOf(state, server).me, 'upload')
  if (!may) noteAt(server, room, 'You can\'t upload here. Ask an administrator for permission.')
  return may
}
/** What was copied: files, which only the app can tell, or else a picture of no file. */
export async function pasted(server: string, room: number, copied: File) {
  if (!mayUpload(server, room)) return
  try {
    const files = await host.pasteFiles()
    if (files.length) return addFiles(server, files, room)
    const title = `Picture, ${new Date().toLocaleString(undefined, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' })}`
    addFiles(server, (await host.pastePicture(copied)).map((f) => ({ ...f, title })), room)
  } catch (e) { noteAt(server, room, failure(e).text) }
}

let sendKey = 0
export function addFiles(server: string, files: Picked[], room: number | null = null) {
  if (room !== null && files.length && !mayUpload(server, room)) return
  const good = files.filter((f) => f.kind)
  // What is said in a room is for everyone there, and so is what is shown with it. Elsewhere the server's own setting holds.
  const { me } = liveOf(state, server)
  const shown = room !== null && has(me, 'private_uploads') && mayPublish(me) ? { private: false } : {}
  // It was meant for the room, so the website's library doesn't get it too unless that is asked for.
  const kept = room !== null && has(me, 'chat_only') ? { chat_only: true } : {}
  if (good.length < files.length) {
    const why = 'Hearth takes MP4, MOV, WebM, JPG, PNG, WebP, GIF and AVIF files. The others were left out.'
    if (room === null) note(why, true)
    else noteAt(server, room, why)
  }
  if (!good.length) return
  const added: Sending[] = good.map((f) => ({
    key: ++sendKey, id: null, server, file: f.file, name: f.name, size: f.size, kind: f.kind, postTo: room, inRoom: room !== null, sent: 0, began: 0, state: 'draft',
    details: { title: f.title ?? f.name.replace(/\.[^.]+$/, ''), tag_ids: [], ...shown, ...kept },
  }))
  set({ sending: [...state.sending, ...added], ...(room === null && { page: { at: 'upload' }, from: null }) })
}

/** Whether one may show what they upload to everyone. It takes the same right as changing it later. */
export const mayPublish = (me: Me | null) => can(me, 'edit_own') || can(me, 'edit_any')

/** Puts one of this PC's clips with what is being written in a room. Who can see it is on it there, to change. */
export async function addRecording(server: string, room: number, id: number, title: string, hidden: boolean) {
  if (!mayUpload(server, room)) return
  try {
    const last = sendKey
    addFiles(server, (await call<Picked[]>('upload_recording', { id })).map((f) => ({ ...f, title })), room)
    for (const s of state.sending.filter((x) => x.key > last && x.server === server)) changeSending(s.key, { recording: id, state: 'added', ...(hidden && s.details.private === false && { details: { ...s.details, private: true } }) })
  } catch (e) { noteAt(server, room, failure(e).text) }
}
export const changeSending = (key: number, c: Partial<Sending>) => set({ sending: state.sending.map((s) => (s.key === key ? { ...s, ...c } : s)) })

/** The game's number on the server, which gets it and its pictures from SteamGridDB if it's new there. */
export async function addGame(server: string, { id, steamgriddb_id, name, release_date }: Game): Promise<number> {
  return id ?? (await ask<{ id: number }>(server, '/api/games', { method: 'POST', body: { steamgriddb_id, name, release_date } })).id
}

/** The game whose folder it goes in, if it does. */
export const sortedInto = (s: Sending) => (s.sorted === false ? null : s.game ?? null)

export async function startUpload(key: number) {
  const s = state.sending.find((x) => x.key === key)
  if (!s) return
  changeSending(key, { state: 'waiting', sent: 0, error: undefined })
  if (s.postTo && has(liveOf(state, s.server).me, 'known_files')) {
    // Not finding out is no trouble: then it is sent, and the server says so.
    const id = await call<string | null>('upload_known', { server: s.server, file: s.file, details: s.details }).catch(() => null)
    if (!state.sending.some((x) => x.key === key)) return
    if (id) return postExisting(s, id)
  }
  const before = s.postTo ? await mineOf(s).catch(() => null) : null
  try {
    const game = s.game && { ...s.game, id: await addGame(s.server, s.game) }
    // It can be taken off while the server gets the game.
    if (!state.sending.some((x) => x.key === key)) return
    changeSending(key, { game })
    const details = { ...s.details, game_id: game?.id, folder: sortedInto(s)?.name ?? s.details.folder }
    if (before) known.set(key, before)
    changeSending(key, { id: await call<number>('upload', { server: s.server, file: s.file, details }) })
  } catch (e) {
    changeSending(key, { state: 'failed', error: failure(e).text })
  }
}
export function dropUpload(key: number) {
  const s = state.sending.find((x) => x.key === key)
  if (s?.id != null && (s.state === 'waiting' || s.state === 'going')) void call('upload_stop', { id: s.id })
  set({ sending: state.sending.filter((x) => x.key !== key) })
  // What was written with it isn't lost with it.
  if (s?.text && s.postTo) write(s.server, s.postTo, (now) => ({ text: now.text || s.text }))
}
function postExisting(s: Sending, id: string) {
  changeSending(s.key, { state: 'done', sent: s.size })
  note(`That ${s.kind === 'video' ? 'video' : 'image'} was on the server already, so that one is posted.`)
  void post(s.key, id, true)
}
function uploadNews(e: { id: number; is: string; sent?: number; error?: Failure }) {
  // The first news can come before the answer that says which one it is about.
  const s = state.sending.find((x) => x.id === e.id)
  if (!s) return void setTimeout(() => { if (state.sending.some((x) => x.id === e.id)) uploadNews(e) }, 100)
  if (e.is === 'going' && s.state !== 'done') changeSending(s.key, { state: 'going', sent: e.sent ?? 0, began: s.began || Date.now() })
  if (e.is === 'failed') {
    const { detail, text } = e.error ?? {}
    // The server has this file already, and says which it is: as good as a new one to post.
    const twin = detail?.error === 'duplicate' && (s.kind === 'video' ? detail.video_id : detail.image_id)
    if (s.postTo && typeof twin === 'string') return postExisting(s, twin)
    changeSending(s.key, { state: 'failed', error: typeof detail?.message === 'string' ? detail.message : text })
  }
  if (e.is === 'done') {
    changeSending(s.key, { state: 'done', sent: s.size })
    if (s.postTo) void postWhenReady(s.key)
  }
}

const known = new Map<number, Set<string>>()
/** What was posted from here, so that two files that arrive together aren't taken for each other. */
const posted = new Set<string>()
type Mine = { id: string; title: string }
async function listMine(s: Sending): Promise<Mine[]> {
  const me = liveOf(state, s.server).me?.username
  return s.kind === 'video'
    ? (await ask<{ videos: { video_id: string; info: { title: string } }[] }>(s.server, `/api/users/${me}/videos`)).videos.map((v) => ({ id: v.video_id, title: v.info.title }))
    : (await ask<{ images: { image_id: string; info: { title: string } }[] }>(s.server, `/api/users/${me}/images`)).images.map((v) => ({ id: v.image_id, title: v.info.title }))
}
const mineOf = async (s: Sending) => new Set((await listMine(s)).map((m) => m.id))
const plain = (title = '') => title.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '') || title.trim()

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms))
function notPosted(key: number, why: string) {
  changeSending(key, { error: why })
  note(why, true)
}

/** The server adds a new file to its library a little later, and doesn't say as which. It is
 *  the one that wasn't there before, by the title it was sent with. */
async function postWhenReady(key: number) {
  const before = known.get(key)
  known.delete(key)
  if (!before) return notPosted(key, 'Uploaded, but it couldn\'t be posted. Post it from its page.')
  for (let i = 0; i < 60; i++) {
    await wait(Math.min(4000, 1000 * (i + 1)))
    const s = state.sending.find((x) => x.key === key)
    if (!s?.postTo) return
    // Named after its file, if the server came across it by itself first.
    const names = [s.details.title, s.name.replace(/\.[^.]+$/, '')].map(plain).filter(Boolean)
    const fresh = (await listMine(s).catch(() => [])).filter((m) => !before.has(m.id) && !posted.has(`${s.server}/${m.id}`) && names.includes(plain(m.title)))
    if (fresh.length === 1) return post(key, fresh[0].id)
    if (fresh.length > 1) return notPosted(key, 'Several files with that title arrived at once, so it wasn\'t posted. Post it from its page.')
  }
  notPosted(key, 'Uploaded, but the server is still adding it. Post it from its page when it\'s there.')
}

async function post(key: number, id: string, there = false) {
  const s = state.sending.find((x) => x.key === key)
  if (!s?.postTo) return
  posted.add(`${s.server}/${id}`)
  // Its picture is made a little after it: without one, everyone in the room would see a gap.
  for (let i = 0; !there && i < 15 && !(await hasPicture(s, id)); i++) await wait(2000)
  // One that went wrong isn't waited for.
  while (s.after && state.sending.some((x) => x.key === s.after && !x.error)) await wait(300)
  const error = await sendMessage(s.server, s.postTo, s.text ?? '', { reply_to: s.reply_to, media: { type: s.kind!, id } })
  if (error) return notPosted(key, error)
  if (s.inRoom) set({ sending: state.sending.filter((x) => x.key !== key) })
}
const hasPicture = (s: Sending, id: string) => new Promise<boolean>((done) => {
  const image = new Image()
  image.onload = () => done(true)
  image.onerror = () => done(false)
  image.src = thumb(s.server, { type: s.kind!, id })
})
