// The way to the app's core. In the app that is Tauri. While developing in a browser it is
// `cargo run -p fireshare-core --example bridge`, which does the same over HTTP.
import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen as tauriListen } from '@tauri-apps/api/event'
import { getCurrentWindow, Window } from '@tauri-apps/api/window'
import type { Stream } from './streams'

export type Failure = { code: string; text: string; detail?: Record<string, unknown> }
/** A clip or picture for a window of its own, or a shared screen. `ways` are where to get it, the best first. */
export type PopOut = { title: string; width: number; height: number } & ({ video: boolean; ways: string[]; at: number } | { stream: Stream })
/** What the interface can do with a window it opened. */
export type OutWindow = { close: () => void; onTop: (on: boolean) => Promise<void> }
/** The program that hears keys in games that run as administrator. "none" where there can't be one. */
export type KeyHelper = 'none' | 'off' | 'starting' | 'on' | 'old' | 'failed'
export type Picked = { file: number; name: string; size: number; kind: 'video' | 'image' | null; title?: string }

/** Built with `--mode bridge`, it runs in a browser too: that is Hearth for Linux. */
const DEV = import.meta.env.DEV || import.meta.env.MODE === 'bridge'
const inApp = isTauri()
const WINDOWS = navigator.userAgent.includes('Windows')
/** Hearth for Linux, in a browser's window, which has no recording or start with the system. */
export const LINUX = !inApp && navigator.userAgent.includes('Linux')
/** Hearth for Mac, which can't share a screen, record games or see keys outside its window yet. */
export const MAC = inApp && navigator.userAgent.includes('Mac OS')
const BRIDGE = 'http://127.0.0.1:5175'

export function failure(e: unknown): Failure {
  if (e && typeof e === 'object' && 'text' in e && 'code' in e) return e as Failure
  return { code: 'app', text: typeof e === 'string' && e ? e : 'Something in the app went wrong. Try again.' }
}

async function overHttp<T>(what: string, args: object): Promise<T> {
  const r = await fetch(`${BRIDGE}/call/${what}`, { method: 'POST', credentials: 'include', headers: { 'content-type': 'application/json' }, body: JSON.stringify(args) })
  const v = await r.json()
  if (!r.ok) throw v
  return v
}

export function call<T = null>(what: string, args: object = {}): Promise<T> {
  return DEV && !inApp ? overHttp(what, args) : invoke<T>('call', { what, args })
}

let source: EventSource | undefined
export function listen<T>(event: string, heard: (payload: T) => void): () => void {
  if (DEV && !inApp) {
    source ??= new EventSource(`${BRIDGE}/events`, { withCredentials: true })
    const on = (e: MessageEvent) => heard(JSON.parse(e.data))
    source.addEventListener(event, on)
    return () => source?.removeEventListener(event, on)
  }
  const off = tauriListen<T>(event, (e) => heard(e.payload))
  return () => void off.then((f) => f())
}

/** A picture or video of a server's, by its path there. */
export function media(server: string, path: string): string {
  if (DEV && !inApp) return `${BRIDGE}/media/${server}${path}`
  return `${WINDOWS ? 'http://fsmedia.localhost' : 'fsmedia://localhost'}/${server}${path}`
}

export const thumb = (server: string, m: { type: 'video' | 'image'; id: string }) => media(server, `/_content/derived/${m.id}/thumbnail${m.type === 'image' ? '.webp' : ''}`)

export const VOICE = DEV && !inApp ? 'http://127.0.0.1:5174' : WINDOWS ? 'http://fsvoice.frame.localhost' : 'fsvoice://frame.localhost'

/** What only the window can do. In a browser these do nothing, or the nearest thing. */
export const host = {
  /** `any`: not only clips and pictures. */
  pickFiles: (any = false) => (DEV && !inApp ? overHttp<Picked[]>('dev_pick_files', {}) : invoke<Picked[]>('pick_files', { any })),
  /** The files that were copied, in Explorer say: a browser has no way to ask. */
  pasteFiles: () => (DEV && !inApp ? Promise.resolve<Picked[]>([]) : invoke<Picked[]>('paste_files')),
  /** A copied picture that is no file. */
  pastePicture: async (picture: Blob): Promise<Picked[]> => {
    const bytes = new Uint8Array(await picture.arrayBuffer())
    if (!DEV || inApp) return invoke('paste_picture', bytes)
    const r = await fetch(`${BRIDGE}/call/dev_paste_picture`, { method: 'POST', credentials: 'include', body: bytes })
    if (!r.ok) throw await r.json()
    return r.json()
  },
  openLink: (url: string) => (DEV && !inApp ? void window.open(url, '_blank', 'noopener') : void invoke('open_link', { url })),
  popOut: async ({ width, height, ...shown }: PopOut): Promise<OutWindow> => {
    const about = encodeURIComponent(JSON.stringify(shown))
    if (!inApp) {
      const opened = window.open(`/popout.html#${about}`, '_blank', `popup,width=${width},height=${height}`)
      return { close: () => opened?.close(), onTop: async () => {} }
    }
    const label = await invoke<string>('pop_out', { title: shown.title, about, width, height })
    // Named without looking for it: it may be closed by then, which is just as well.
    const it = new Window(label, { skip: true } as object)
    return { close: () => void it.close().catch(() => {}), onTop: (on) => it.setAlwaysOnTop(on) }
  },
  takeLink: () => (inApp ? invoke<string | null>('take_link') : Promise.resolve(null)),
  /** Windows' own dialogs. False when someone thought better of it. */
  pickRecordingsFolder: () => (DEV && !inApp ? overHttp<boolean>('dev_capture_folder', {}) : invoke<boolean>('capture_pick', { what: 'folder' })),
  addGame: () => (DEV && !inApp ? overHttp<boolean>('dev_capture_game', {}) : invoke<boolean>('capture_pick', { what: 'game' })),
  openRecordings: (inside: string, folder: string) => (inApp ? invoke<null>('capture_open', { inside, folder }) : Promise.resolve(null)),
  showRecording: (id: number) => (inApp ? invoke<null>('capture_show', { id }) : Promise.resolve(null)),
  showDownload: (id: number) => (inApp ? invoke<null>('download_show', { id }) : overHttp<unknown>('dev_show_download', { id })),
  /** A notification of the system's own, which opens the conversation. */
  notify: (title: string, text: string, server: string, user: number) => { if (inApp) void invoke('notify', { title, text, server, user }) },
  /** The same for a room, opened at one of its messages. */
  notifyRoom: (title: string, text: string, at: { server: string; room: number; message: number }) => { if (inApp) void invoke('notify_room', { title, text, ...at }) },
  inVoice: (on: boolean) => { if (inApp) void invoke('in_voice', { on }) },
  /** With nothing to do it tells how the helper stands. Windows asks the person before "on" and "off". */
  keyHelper: (act: 'on' | 'off' | 'again' | '' = ''): Promise<KeyHelper> => (inApp ? invoke<KeyHelper>('key_helper', { act }) : Promise.resolve('none')),
  /** Whether Windows turns other apps down during calls. `open`: also opens its settings at that. */
  callsQuiet: (open = false) => (inApp ? invoke<boolean>('calls_quiet', { open }) : Promise.resolve(WINDOWS)),
  /** Whether any of the window can be seen: a game may be over all of it, which a page isn't told. */
  inSight: () => (inApp ? invoke<boolean>('in_sight') : Promise.resolve(true)),
  minimize: () => { if (inApp) void getCurrentWindow().minimize() },
  maximize: () => { if (inApp) void getCurrentWindow().toggleMaximize() },
  close: () => { if (inApp) void getCurrentWindow().close() },
}
