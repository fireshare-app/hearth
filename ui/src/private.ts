// Private messages, as the core has them (crates/core/src/private): the conversations are on
// this PC, and nothing here asks the server about them.
import { useSyncExternalStore } from 'react'
import { call, failure, type Failure, host, listen, type Picked } from './bridge'
import { plain, read, spaced } from './marks'
import { noticesOf, tells } from './notices'
import { complain, get, liveOf, note } from './store'
import type { Person } from './types'
import { chime, voice } from './voice'

export type OwnPC = { ed: string; name: string; seen_at?: string; here: boolean; trust: 'verified' | 'known' | 'new' | 'left_out'; /** Whether that PC let this one in as well. */ back: boolean; code: string[] }
export type Talk = { user: number; name: string | null; username: string | null; avatar_url: string | null; muted: boolean; verified_at: number | null; at: number; unread: number; trust: 'none' | 'known' | 'verified' | 'new' }
export type Post = { me: number; who: 'everyone' | 'known'; blocked: number[]; able: number[]; keep_days: number; max_text: number; pcs: OwnPC[]; people: Talk[]
  /** The largest file the server takes, or 0. Not there on one that knows of none. */
  files?: { max: number } }
/** How far a file is. One's own: "new", "ready" once it's encrypted, and "up" on the server. */
export type InFile = { name: string; size: number; kind: string | null; is: 'new' | 'ready' | 'up' | 'none' | 'ask' | 'wanted' | 'here' | 'bad' | 'gone' | 'removed'; why?: string | null }
export type Written = {
  n: number; id: string; is: 'text' | 'broken' | 'pc_added'; text?: string; file?: InFile; at: number; mine: boolean
  /** Written on this PC, and so it knows what became of it. */
  here: boolean
  state: '' | 'sending' | 'sent' | 'delivered' | 'failed' | 'expired'; why?: string | null
  /** From a PC of theirs that nobody vouched for. */
  doubt: boolean
}
export type About = { trust: Talk['trust']; pcs: number; new: { ed: string; at: number }[]; left_out: { ed: string; at: number }[]; waiting: number }
export type Chat = { list: Written[]; more: boolean; about: About | null }

type State = { posts: Record<string, Post>; failed: Record<string, string>; chats: Record<string, Chat>; drafts: Record<string, string>; /** What goes with the next message. */ files: Record<string, Picked[]>; /** How much of a file went or came, from 0 to 1. */ parts: Record<string, number> }
let state: State = { posts: {}, failed: {}, chats: {}, drafts: {}, files: {}, parts: {} }
const watchers = new Set<() => void>()
function set(change: Partial<State>) {
  state = { ...state, ...change }
  watchers.forEach((w) => w())
}
export function usePrivate<T>(pick: (s: State) => T): T {
  return useSyncExternalStore((w) => (watchers.add(w), () => void watchers.delete(w)), () => pick(state))
}
export const keyOf = (server: string, user: number) => `${server}/${user}`
export const partOf = (server: string, n: number) => `${server}/${n}`
export const ready = (server: string) => !!state.posts[server]

const ask = <T = null>(what: string, server: string, args: object = {}) => call<T>(`private_${what}`, { server, ...args })

// ---- what is there ---------------------------------------------------------------------------------

const asking = new Map<string, boolean>()
/** Several pieces of news at once are one look. */
async function look(server: string) {
  if (asking.has(server)) return void asking.set(server, true)
  asking.set(server, false)
  try { set({ posts: { ...state.posts, [server]: await ask<Post>('state', server) } }) } catch { /* It says so itself once it is ready. */ }
  const again = asking.get(server)
  asking.delete(server)
  if (again) await look(server)
}

export async function loadChat(server: string, user: number) {
  const key = keyOf(server, user)
  const [got, about] = await Promise.all([ask<{ messages: Written[]; more: boolean }>('messages', server, { user }), ask<About>('person', server, { user }).catch(() => null)])
  const now = state.chats[key]
  const first = got.messages[0]?.n ?? Infinity
  // What was scrolled back to stays, unless there is a gap between.
  const older = now?.list.filter((m) => m.n < first) ?? []
  set({ chats: { ...state.chats, [key]: { list: [...older, ...got.messages], more: older.length ? now.more : got.more, about } } })
}
export async function loadBefore(server: string, user: number) {
  const key = keyOf(server, user)
  const now = state.chats[key]
  if (!now?.more || !now.list.length) return
  const got = await ask<{ messages: Written[]; more: boolean }>('messages', server, { user, before: now.list[0].n })
  const chat = state.chats[key]
  if (chat) set({ chats: { ...state.chats, [key]: { ...chat, list: [...got.messages.filter((m) => m.n < chat.list[0].n), ...chat.list], more: got.more } } })
}

const isOpen = (server: string, user?: number) => { const { inbox, adding } = get(); return !adding && inbox?.server === server && (user === undefined || inbox.user === user) }
/** Of those that were opened, the one on screen is kept up to date, and the others are read again when they are. */
function changed(server: string, user?: number) {
  const { inbox } = get()
  if (inbox?.user !== undefined && isOpen(server, user)) void loadChat(server, inbox.user).catch(() => {})
  void look(server)
}

export function markRead(server: string, user: number) {
  const post = state.posts[server]
  if (!post?.people.some((p) => p.user === user && p.unread)) return
  set({ posts: { ...state.posts, [server]: { ...post, people: post.people.map((p) => (p.user === user ? { ...p, unread: 0 } : p)) } } })
  void ask('read', server, { user }).then(() => look(server), complain)
}

// ---- what is done -----------------------------------------------------------------------------------

export const write = (server: string, user: number, text: string) => set({ drafts: { ...state.drafts, [keyOf(server, user)]: text } })
export async function send(server: string, user: number) {
  const key = keyOf(server, user)
  const text = spaced((state.drafts[key] ?? '').trim(), state.posts[server]?.max_text ?? 0)
  // What is too large stays, with why.
  const files = (state.files[key] ?? []).filter((f) => fits(server, f))
  if (!text && !files.length) return
  write(server, user, '')
  setFiles(key, (now) => now.filter((f) => !files.includes(f)))
  try {
    if (text) await ask('send', server, { user, text })
  } catch (e) {
    complain(e)
    if (!state.drafts[key]) write(server, user, text)
    setFiles(key, (now) => [...files, ...now])
    return changed(server, user)
  }
  // Each is a message of its own.
  for (const [i, f] of files.entries()) {
    try { await ask('file_send', server, { user, file: f.file }) } catch (e) {
      complain(e)
      setFiles(key, (now) => [...files.slice(i), ...now])
      break
    }
  }
  changed(server, user)
}

const setFiles = (key: string, how: (now: Picked[]) => Picked[]) => set({ files: { ...state.files, [key]: how(state.files[key] ?? []) } })
export const largest = (server: string) => state.posts[server]?.files?.max ?? 0
export const fits = (server: string, f: Picked) => f.size > 0 && f.size <= largest(server)
function takesFiles(server: string) {
  if (!largest(server)) note(state.posts[server]?.files ? 'This server takes no files in private messages.' : 'This server needs a newer version of Fireshare before you can send files in private messages.', true)
  return largest(server) > 0
}
/** Puts files with what is being written to someone. */
export function addTo(server: string, user: number, files: Picked[]) {
  if (files.length && takesFiles(server)) setFiles(keyOf(server, user), (now) => [...now, ...files])
}
export const takeOff = (server: string, user: number, file: number) => setFiles(keyOf(server, user), (now) => now.filter((f) => f.file !== file))
/** What was copied: files, or else a picture that is no file. */
export async function pastedTo(server: string, user: number, copied: File) {
  if (!takesFiles(server)) return
  try {
    const files = await host.pasteFiles()
    addTo(server, user, files.length ? files : (await host.pastePicture(copied)).map((f) => ({ ...f, name: 'Picture.png' })))
  } catch (e) { complain(e) }
}
/** The file as it was sent, into Windows' folder for downloads. */
export const saveFile = (server: string, n: number) => ask('file_save', server, { n }).catch(complain)
/** Does something about someone, and shows what that made of it. */
export async function act(what: string, server: string, args: { user?: number } & Record<string, unknown> = {}): Promise<boolean> {
  try { await ask(what, server, args) } catch (e) { complain(e); return false }
  if (what === 'delete' && args.user !== undefined) {
    const { [keyOf(server, args.user)]: _, ...chats } = state.chats
    set({ chats })
    await look(server)
  } else changed(server, args.user)
  return true
}
export const codeWith = (server: string, user: number, ed?: string) => ask<string[]>('code', server, { user, ed })

/** Whether there are private messages with someone at all: not with oneself, nor on a server without them. */
export const canWrite = (server: string, user: number) => !!state.posts[server] && state.posts[server].me !== user
export const isBlocked = (server: string, user: number) => !!state.posts[server]?.blocked.includes(user)
export const personIn = (server: string, user: number): Person | undefined => liveOf(get(), server).people.find((p) => p.id === user)
export const waitingPCs = (post?: Post) => post?.pcs.filter((p) => !p.here && (p.trust === 'new' || (p.trust === 'verified' && !p.back))) ?? []
export const unreadOf = (posts: Record<string, Post>) => Object.values(posts).flatMap((p) => p.people).filter((p) => !p.muted).reduce((n, p) => n + p.unread, 0)

/** Where the inbox opens: with the conversation that has something new, or else the latest. */
export function lastTalk(posts: Record<string, Post>): [string?, number?] {
  const all = Object.entries(posts).flatMap(([server, p]) => p.people.map((t) => ({ server, ...t }))).sort((a, b) => +!!b.unread - +!!a.unread || b.at - a.at)
  return all[0] ? [all[0].server, all[0].user] : []
}

// ---- news ---------------------------------------------------------------------------------------------

type News = { server: string; is: string; n?: number; part?: number; user?: number; users?: number[]; mine?: boolean; quiet?: boolean; text?: string; error?: Failure; gone?: boolean }

function say(server: string, user: number, text: string) {
  const { settings } = get()
  if ((document.hasFocus() && isOpen(server, user)) || !tells(noticesOf(settings.notices, server), true)) return
  chime('message')
  if (document.hasFocus()) return
  const name = personIn(server, user)?.name ?? state.posts[server]?.people.find((p) => p.user === user)?.name ?? 'Someone'
  // Others can see it on the screen that is shared.
  if (voice().sharing && settings.private_hide !== false) return host.notify('New private message', 'Hidden, because others can see your screen', server, user)
  host.notify(name, settings.private_text !== false && text ? plain(read(text)) : 'Sent you a private message', server, user)
}

export function startPrivate() {
  listen<News>('private', ({ server, is, n, part, user, users, mine, quiet, text, error, gone }) => {
    if (is === 'file') return set({ parts: { ...state.parts, [partOf(server, n!)]: Math.min(1, part ?? 0) } })
    if (is === 'off' && gone) return forgetPrivate(server)
    if (is === 'off') {
      const { [server]: _, ...posts } = state.posts
      return set({ posts })
    }
    if (is === 'failed') return set({ failed: { ...state.failed, [server]: failure(error).text } })
    if (state.failed[server]) { const { [server]: _, ...failed } = state.failed; set({ failed }) }
    if (is === 'message' && !mine && !quiet) say(server, user!, text ?? '')
    if (is === 'pcs') { if (!users?.includes(get().inbox?.user ?? -1) && !users?.includes(state.posts[server]?.me ?? -1)) return void look(server); return changed(server) }
    changed(server, user)
  })
  for (const over of ['signed_out', 'unfit']) listen<{ server: string }>(over, ({ server }) => {
    const { [server]: _, ...posts } = state.posts
    set({ posts })
  })
}
function forgetPrivate(server: string) {
  const { [server]: _, ...posts } = state.posts
  const left = <T,>(all: Record<string, T>) => Object.fromEntries(Object.entries(all).filter(([k]) => !k.startsWith(`${server}/`)))
  set({ posts, chats: left(state.chats), drafts: left(state.drafts), files: left(state.files), parts: left(state.parts) })
}
