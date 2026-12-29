// Everything the screens show, and what changes it.
import { useSyncExternalStore } from 'react'
import { call, failure, type Failure, listen, type Picked } from './bridge'
import type { InVoice, Me, Message, Person, Room, Server } from './types'

export type Page =
  | { at: 'text'; room: number } | { at: 'voice'; room: number } | { at: 'videos' } | { at: 'video'; id: string }
  | { at: 'images' } | { at: 'image'; id: string } | { at: 'profile'; username: string } | { at: 'upload' }
  | { at: 'settings'; tab: SettingsTab } | { at: 'home' }
export type SettingsTab = 'voice' | 'devices' | 'app' | 'rooms'

export type Talk = { list: Message[]; quoted: Record<number, Message>; more: boolean; loaded: boolean }
export type Live = {
  status: 'connecting' | 'online' | 'offline' | 'no_rooms'
  me: Me | null
  rooms: Room[]
  people: Person[]
  voice: Record<number, InVoice[]>
  /** The newest message in each room, and the newest this account has read. */
  newest: Record<number, number>
  read: Record<number, number>
  talk: Record<number, Talk>
  typing: Record<number, Record<number, number>>
  share: { height: number; fps: number; mbps: number }
}

export type Sending = {
  key: number; id: number | null; server: string; file: number; name: string; size: number; kind: 'video' | 'image' | null
  details: { title?: string; folder?: string; game_id?: number; tag_ids: number[] }
  postTo: number | null
  state: 'draft' | 'waiting' | 'going' | 'done' | 'failed'
  sent: number; began: number; error?: string
}

export type Settings = {
  last_server?: string
  sound?: { mic?: string; speaker?: string; echo: boolean; noise: boolean; gain: boolean }
  push_to_talk?: boolean; push_to_talk_key?: number; push_to_talk_name?: string
  volumes?: Record<string, Record<number, number>>
  close_quits?: boolean; start_with_windows?: boolean
  share?: { height: number; fps: number }
}

export type State = {
  started: boolean
  servers: Server[]
  server: string | null
  page: Page
  /** Adding a server, and the invite or address that was opened with. */
  adding: { text: string; again?: Server } | null
  live: Record<string, Live>
  sending: Sending[]
  settings: Settings
  note: { text: string; bad: boolean; key: number } | null
}

let state: State = {
  started: false, servers: [], server: null, page: { at: 'home' }, adding: null, live: {}, sending: [], settings: {}, note: null,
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
  status: 'connecting', me: null, rooms: [], people: [], voice: {}, newest: {}, read: {}, talk: {}, typing: {},
  share: { height: 1080, fps: 60, mbps: 8 },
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

// ---- asking a server ------------------------------------------------------------------------

type Ask = { method?: 'GET' | 'POST' | 'PUT' | 'DELETE'; query?: Record<string, string>; body?: unknown }
export function ask<T>(server: string, path: string, { method = 'GET', query, body }: Ask = {}): Promise<T> {
  return call<T>('ask', { server, method, path, query: Object.entries(query ?? {}), body: body ?? null })
}

export const can = (me: Me | null, permission: string) => !!me && (me.admin || me.permissions.includes(permission))

// ---- servers ----------------------------------------------------------------------------------

export async function start() {
  listen<{ server: string; is: string; message?: Incoming }>('rooms', (e) => heard(e.server, e.is, e.message))
  listen<{ server: string }>('signed_out', ({ server }) => {
    const s = state.servers.find((x) => x.id === server)
    set({ servers: state.servers.map((x) => (x.id === server ? { ...x, signed_in: false } : x)) })
    if (s) note(`You were signed out of ${s.name}.`, true)
  })
  listen<{ id: number; is: string; sent?: number; error?: Failure }>('upload', uploadNews)
  const [servers, settings] = await Promise.all([call<Server[]>('servers'), call<Settings>('settings')])
  const first = servers.find((s) => s.id === settings.last_server) ?? servers[0]
  set({ started: true, servers, settings, server: first?.id ?? null })
  servers.filter((s) => s.signed_in).forEach((s) => void connect(s.id))
}

export async function connect(id: string) {
  setLive(id, { ...NOTHING })
  try {
    const me = await ask<Me>(id, '/api/app/me')
    setLive(id, { me })
    await call('rooms_open', { server: id })
  } catch (e) {
    const f = failure(e)
    if (f.code === 'signed_out') return
    setLive(id, { status: 'offline' })
    // The rooms connection tries again by itself, once there has been one.
    setTimeout(() => { if (state.servers.some((s) => s.id === id && s.signed_in) && !liveOf(state, id).me) void connect(id) }, 15000)
  }
}

export function open(server: string, page: Page = { at: 'home' }) {
  set({ server, page, adding: null })
  void saveSettings({ last_server: server })
}
export const go = (page: Page) => set({ page })

export async function joined(server: Server) {
  set({ servers: [...state.servers.filter((s) => s.id !== server.id), server] })
  open(server.id)
  await connect(server.id)
}

export async function leaveServer(id: string) {
  const { told } = await call<{ told: boolean }>('sign_out', { server: id })
  const servers = state.servers.filter((s) => s.id !== id)
  const { [id]: _, ...live } = state.live
  set({ servers, live, server: servers[0]?.id ?? null, page: { at: 'home' } })
  if (!told) note('The server couldn\'t be told. Remove this device in its account settings when it\'s back.', true)
}

export async function saveSettings(change: Partial<Settings>) {
  set({ settings: { ...state.settings, ...change } })
  await call('settings_save', Object.fromEntries(Object.entries(change).map(([k, v]) => [k, v ?? null]))).catch(complain)
}

// ---- rooms --------------------------------------------------------------------------------------

type Incoming = {
  type: string; nonce?: string; message?: Message; id?: number; room?: number; user?: number; code?: string; text?: string
  rooms?: Room[]; people?: Person[]; voice?: Record<number, InVoice[]>; me?: Me
}

const pending = new Map<string, (error: string | null) => void>()

function heard(id: string, is: string, m?: Incoming) {
  if (is === 'offline') {
    pending.forEach((done) => done('Not sent: the server can\'t be reached.'))
    pending.clear()
    return setLive(id, (l) => ({ status: l.status === 'connecting' ? 'connecting' : 'offline', voice: {} }))
  }
  if (is === 'no_rooms') return setLive(id, { status: 'no_rooms' })
  if (is !== 'message' || !m) return
  switch (m.type) {
    case 'hello':
      setLive(id, { status: 'online', me: m.me ?? null, rooms: m.rooms ?? [], people: m.people ?? [], voice: m.voice ?? {} })
      return void catchUp(id)
    case 'rooms': return setLive(id, { rooms: m.rooms ?? [] })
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
          read: msg.user === l.me?.id ? { ...l.read, [msg.room]: msg.id } : l.read,
          talk: talk?.loaded ? { ...l.talk, [msg.room]: { ...talk, list: put(talk.list, msg) } } : l.talk,
          typing: { ...l.typing, [msg.room]: typing },
        }
      })
      return
    }
    case 'edited': return change(id, m.message!.room, (list) => list.map((x) => (x.id === m.message!.id ? m.message! : x)))
    case 'deleted': return change(id, m.room!, (list) => list.map((x) => (x.id === m.id ? { id: x.id, room: x.room, at: x.at, deleted: true } : x)))
    case 'read': return setLive(id, (l) => ({ read: { ...l.read, [m.room!]: Math.max(l.read[m.room!] ?? 0, m.id!) } }))
    case 'typing': return setLive(id, (l) => ({ typing: { ...l.typing, [m.room!]: { ...l.typing[m.room!], [m.user!]: Date.now() } } }))
    case 'error':
      if (!settle(m.nonce, m.text ?? 'Not sent.')) note(m.text ?? 'That didn\'t work.', true)
  }
}

const put = (list: Message[], m: Message) => (list.some((x) => x.id === m.id) ? list : [...list, m].sort((a, b) => a.id - b.id))
function change(id: string, room: number, how: (l: Message[]) => Message[]) {
  setLive(id, (l) => (l.talk[room] ? { talk: { ...l.talk, [room]: { ...l.talk[room], list: how(l.talk[room].list) } } } : {}))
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
    setLive(id, { newest: Object.fromEntries(all.rooms.map((r) => [r.id, r.newest ?? 0])), read: Object.fromEntries(all.rooms.map((r) => [r.id, r.read ?? 0])), share: all.share })
    for (const room of Object.keys(liveOf(state, id).talk)) void loadTalk(id, Number(room))
  } catch { /* the next connection asks again */ }
}

type Pageful = { messages: Message[]; quoted: Message[]; more: boolean }
const quotes = (p: Pageful) => Object.fromEntries(p.quoted.map((m) => [m.id, m]))

export async function loadTalk(id: string, room: number) {
  const p = await ask<Pageful>(id, `/api/rooms/${room}/messages`)
  setLive(id, (l) => ({ talk: { ...l.talk, [room]: { list: p.messages, quoted: quotes(p), more: p.more, loaded: true } } }))
}
export async function loadOlder(id: string, room: number) {
  const talk = liveOf(state, id).talk[room]
  if (!talk?.more || !talk.list.length) return
  const p = await ask<Pageful>(id, `/api/rooms/${room}/messages`, { query: { before: String(talk.list[0].id) } })
  setLive(id, (l) => ({ talk: { ...l.talk, [room]: { ...l.talk[room], list: [...p.messages, ...l.talk[room].list], quoted: { ...quotes(p), ...l.talk[room].quoted }, more: p.more } } }))
}

export const tell = (server: string, message: object) => call<boolean>('rooms_send', { server, message })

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

export function markRead(server: string, room: number) {
  const l = liveOf(state, server)
  const newest = l.newest[room] ?? 0
  if (newest <= (l.read[room] ?? 0)) return
  setLive(server, { read: { ...l.read, [room]: newest } })
  void tell(server, { type: 'read', room, id: newest })
}
export const isUnread = (l: Live, room: number) => (l.newest[room] ?? 0) > (l.read[room] ?? 0)

// ---- uploads -------------------------------------------------------------------------------------

let sendKey = 0
export function addFiles(server: string, files: Picked[]) {
  const good = files.filter((f) => f.kind)
  if (good.length < files.length) note('Fireshare takes MP4, MOV, WebM, JPG, PNG, WebP, GIF and AVIF files. The others were left out.', true)
  if (!good.length) return
  const added: Sending[] = good.map((f) => ({
    key: ++sendKey, id: null, server, file: f.file, name: f.name, size: f.size, kind: f.kind, postTo: null, sent: 0, began: 0, state: 'draft',
    details: { title: f.name.replace(/\.[^.]+$/, ''), tag_ids: [] },
  }))
  set({ sending: [...state.sending, ...added], page: { at: 'upload' } })
}
export const changeSending = (key: number, c: Partial<Sending>) => set({ sending: state.sending.map((s) => (s.key === key ? { ...s, ...c } : s)) })

export async function startUpload(key: number) {
  const s = state.sending.find((x) => x.key === key)
  if (!s) return
  changeSending(key, { state: 'waiting', sent: 0, error: undefined })
  const before = s.postTo ? await mineOf(s).catch(() => null) : null
  try {
    if (before) known.set(key, before)
    changeSending(key, { id: await call<number>('upload', { server: s.server, file: s.file, details: s.details }) })
  } catch (e) {
    changeSending(key, { state: 'failed', error: failure(e).text })
  }
}
export function dropUpload(key: number) {
  const s = state.sending.find((x) => x.key === key)
  if (s?.id != null && (s.state === 'waiting' || s.state === 'going')) void call('upload_stop', { id: s.id })
  set({ sending: state.sending.filter((x) => x.key !== key) })
}
function uploadNews(e: { id: number; is: string; sent?: number; error?: Failure }) {
  // The first news can come before the answer that says which one it is about.
  const s = state.sending.find((x) => x.id === e.id)
  if (!s) return void setTimeout(() => { if (state.sending.some((x) => x.id === e.id)) uploadNews(e) }, 100)
  if (e.is === 'going' && s.state !== 'done') changeSending(s.key, { state: 'going', sent: e.sent ?? 0, began: s.began || Date.now() })
  if (e.is === 'failed') changeSending(s.key, { state: 'failed', error: e.error?.text })
  if (e.is === 'done') {
    changeSending(s.key, { state: 'done', sent: s.size })
    if (s.postTo) void postWhenReady(s.key)
  }
}

const known = new Map<number, Set<string>>()
async function mineOf(s: Sending): Promise<Set<string>> {
  const me = liveOf(state, s.server).me?.username
  const list = s.kind === 'video'
    ? (await ask<{ videos: { video_id: string; uploader: { username: string } | null }[] }>(s.server, `/api/users/${me}/videos`)).videos.map((v) => v.video_id)
    : (await ask<{ images: { image_id: string }[] }>(s.server, `/api/users/${me}/images`)).images.map((v) => v.image_id)
  return new Set(list)
}
/** The server adds a new file to its library a little later. */
async function postWhenReady(key: number) {
  const before = known.get(key)
  known.delete(key)
  if (!before) return note('Uploaded, but it couldn\'t be posted. Post it from its page.', true)
  for (let i = 0; i < 60; i++) {
    await new Promise((r) => setTimeout(r, 4000))
    const s = state.sending.find((x) => x.key === key)
    if (!s?.postTo) return
    const fresh = [...(await mineOf(s).catch(() => before))].filter((id) => !before.has(id))
    if (fresh.length === 1) {
      const error = await sendMessage(s.server, s.postTo, '', { media: { type: s.kind!, id: fresh[0] } })
      return error ? note(error, true) : undefined
    }
    if (fresh.length > 1) return note('Several clips arrived at once, so none was posted by itself. Post yours from its page.', true)
  }
}
