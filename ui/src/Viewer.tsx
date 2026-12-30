// A clip or picture from a chat, over the whole app.
import { useEffect, useLayoutEffect, useRef } from 'react'
import { useAwake, useFull } from './awake'
import { failure, host, media } from './bridge'
import { download, downloadHint, Downloads } from './Downloads'
import { Locked, Player, waysOf } from './Library'
import { Picture, picturesOf } from './Picture'
import { ask, complain, go, set, useStore } from './store'
import type { Attached, Image, Video } from './types'
import { cx, IconButton, Loading, useLoad } from './ui'

export const isLocked = (d: Video | Image) => 'video_id' in d && !!d.info.has_password && !d.info.session_unlocked

/** Into a window of its own, which stays when the app goes elsewhere. */
export const popOut = (server: string, data: Video | Image, at = 0) => {
  const video = 'video_id' in data
  const { width, height, title } = data.info
  const most = Math.min(1, 1100 / (width || 1100), 720 / (height || 720))
  return host.popOut({
    title: title || (video ? 'Clip' : 'Picture'), width: Math.round((width || 960) * most), height: Math.round((height || 540) * most),
    video, at, ways: (video ? waysOf(data) : picturesOf(data)).map((w) => media(server, w)),
  }).catch((e) => complain(failure(e)))
}

export function Viewer() {
  const viewing = useStore((s) => s.viewing)
  return viewing && <Open key={`${viewing.server}/${viewing.media.id}`} {...viewing} />
}

function Open({ server, media: m, full: atOnce }: { server: string; media: Attached; full: boolean }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const stage = useRef<HTMLDivElement>(null)
  const { data, error, reload } = useLoad<Video | Image>(() => ask(server, `/api/${m.type}/details/${m.id}`), [server, m.id])
  const { awake, on } = useAwake()
  const { full, toggle } = useFull(stage)
  useLayoutEffect(() => { if (!dialog.current?.open) dialog.current?.showModal() }, [])
  // The click that opened it still counts as leave to fill the screen.
  useEffect(() => { if (atOnce && !document.fullscreenElement) toggle() }, [])
  const close = () => { if (document.fullscreenElement) void document.exitFullscreen().catch(() => {}); set({ viewing: null }) }
  const locked = !!data && isLocked(data)
  const out = async () => {
    if (!data) return
    await popOut(server, data, stage.current?.querySelector('video')?.currentTime)
    close()
  }
  return (
    <dialog ref={dialog} className="viewer" aria-label={data?.info.title ?? 'Clip'} onClose={close}>
      <div ref={stage} className={cx('show', !awake && !locked && !!data && 'asleep')} {...on}
        onClick={(e) => { if ((e.target as Element).classList.contains('bare')) close() }}>
        {!data ? <Loading error={error} retry={reload} />
          : 'image_id' in data ? <div className="bare" onDoubleClick={toggle}><Picture ways={picturesOf(data).map((w) => media(server, w))} alt={data.info.title} draggable={false} /></div>
            : locked ? <Locked server={server} id={m.id} onOpen={reload} /> : <Player server={server} video={data} />}
        <header>
          <h2>{data?.info.title}</h2>
          <span className="buttons stay">
            {data && !locked && <IconButton icon="download" label={downloadHint(data)} onClick={() => download(server, data)} />}
            {data && !locked && <IconButton icon="popout" label="Open in its own window" onClick={() => void out()} />}
            {data && !locked && <IconButton icon={full ? 'unfull' : 'full'} label={full ? 'Leave full screen' : 'Full screen'} onClick={toggle} />}
            {data && <IconButton icon="pencil" label="Edit details" onClick={() => { close(); go(m.type === 'video' ? { at: 'video', id: m.id } : { at: 'image', id: m.id }) }} />}
            <IconButton icon="close" label="Close" onClick={close} />
          </span>
        </header>
        {/* The app's own is behind this. */}
        <div className="corner"><Downloads /></div>
      </div>
    </dialog>
  )
}
