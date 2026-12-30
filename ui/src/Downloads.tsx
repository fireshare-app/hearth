// Clips and pictures being saved on this PC, and what can be saved by a right click on one.
import { type MouseEvent, type ReactNode, useSyncExternalStore, useState } from 'react'
import { call, failure, type Failure, host, listen } from './bridge'
import { Icon } from './icons'
import { complain, get as app, go, note } from './store'
import type { Image, Video } from './types'
import { Button, bytes, ContextMenu, cx, IconButton } from './ui'

type Download = { id: number; is: 'going' | 'done' | 'failed'; title: string; have?: number; size?: number | null; error?: Failure }
let all: Download[] = []
const watchers = new Set<() => void>()
const put = (next: Download[]) => { all = next; watchers.forEach((w) => w()) }
const useDownloads = () => useSyncExternalStore((w) => (watchers.add(w), () => void watchers.delete(w)), () => all)
export const saving = () => all.some((d) => d.is === 'going')

/** What each was asked for with, to try it again. Those taken off the list aren't heard of again. */
const asked = new Map<number, object>()
const gone = new Set<number>()
const drop = (id: number) => { gone.add(id); asked.delete(id); put(all.filter((d) => d.id !== id)) }

export function startDownloads() {
  listen<Download>('download', (d) => {
    if (gone.has(d.id)) return
    put(all.some((x) => x.id === d.id) ? all.map((x) => (x.id === d.id ? { ...x, ...d } : x)) : [...all, d])
    if (d.is === 'done') setTimeout(() => drop(d.id), 9000)
  })
}

async function ask(what: object) {
  try { asked.set(await call<number>('download', what), what) } catch (e) { complain(e) }
}
/** The file as it was uploaded, into Windows' folder for downloads. */
export function download(server: string, d: Video | Image) {
  const video = 'video_id' in d
  void ask({ server, type: video ? 'video' : 'image', id: video ? d.video_id : d.image_id, title: d.info.title ?? '', extension: d.extension })
}
export const downloadHint = (d: Video | Image) => `Download (${d.extension.toLowerCase()})`

export const copyLink = (server: string, kind: 'video' | 'image', id: string) => {
  const origin = app().servers.find((s) => s.id === server)?.origin
  return navigator.clipboard.writeText(`${origin}/${kind === 'video' ? 'w' : 'i'}/${id}`).then(() => note('Link copied.'), () => note('The link couldn\'t be copied.', true))
}

function How({ d }: { d: Download }) {
  if (d.is === 'done') return <small>Saved in Downloads</small>
  if (d.is === 'failed') return <small className="error">{d.error?.text ?? 'That didn\'t work.'}</small>
  return (
    <>
      <small>{d.have ? `${bytes(d.have)}${d.size ? ` of ${bytes(d.size)}` : ''}` : 'Starting'}</small>
      <progress max={d.size || undefined} value={d.size ? d.have : undefined} aria-label={`Downloading ${d.title}`} />
    </>
  )
}

/** In the corner, for as long as there are any. */
export function Downloads() {
  const list = useDownloads()
  if (!list.length) return null
  return (
    <section className="downloads" aria-label="Downloads">
      {list.map((d) => (
        <div key={d.id} className={cx('download', d.is)}>
          <Icon name={d.is === 'done' ? 'check' : d.is === 'failed' ? 'warn' : 'download'} />
          <div role={d.is === 'going' ? undefined : 'status'}><b title={d.title}>{d.title}</b><How d={d} /></div>
          {d.is === 'done' && <Button className="small" onClick={() => host.showDownload(d.id).then(() => drop(d.id), (e) => complain(failure(e)))}>Show in folder</Button>}
          {d.is === 'failed' && asked.has(d.id) && <Button className="small" onClick={() => { const what = asked.get(d.id)!; drop(d.id); void ask(what) }}>Try again</Button>}
          <IconButton icon="close" size={16} label={d.is === 'going' ? `Stop downloading ${d.title}` : 'Close'} onClick={() => { if (d.is === 'going') void call('download_stop', { id: d.id }).catch(complain); drop(d.id) }} />
        </div>
      ))}
    </section>
  )
}

let key = 0
/** What a right click on a card in the library offers. `on` goes on the card, and `menu` beside them all. */
export function useCardMenu(server: string): { on: (d: Video | Image) => { onContextMenu: (e: MouseEvent) => void }; menu: ReactNode } {
  const [at, setAt] = useState<{ d: Video | Image; x: number; y: number; key: number } | null>(null)
  const close = () => setAt((now) => (now === at ? null : now))
  const item = (icon: string, name: string, act: () => void) => <button type="button" role="menuitem" onClick={() => { close(); act() }}><Icon name={icon} size={17} />{name}</button>
  const about = (d: Video | Image) => ('video_id' in d ? { at: 'video' as const, id: d.video_id } : { at: 'image' as const, id: d.image_id })
  return {
    on: (d) => ({ onContextMenu: (e) => { e.preventDefault(); setAt({ d, x: e.clientX, y: e.clientY, key: ++key }) } }),
    menu: at && (
      <ContextMenu key={at.key} at={at} label={at.d.info.title || 'Untitled'} onClose={close}>
        {item('image_id' in at.d ? 'eye' : 'play', 'Open', () => go(about(at.d)))}
        {item('download', 'Download', () => download(server, at.d))}
        {item('link', 'Copy link', () => void copyLink(server, about(at.d).at, about(at.d).id))}
      </ContextMenu>
    ),
  }
}
