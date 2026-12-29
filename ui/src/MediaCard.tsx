// A clip or a picture from the library, inside a message, and choosing one to post.
import { useState } from 'react'
import { media, thumb } from './bridge'
import { Icon } from './icons'
import { isGif, Picture, picturesOf } from './Picture'
import { ask, set } from './store'
import type { Attached, Image, Video } from './types'
import { Button, duration, IconButton, Loading, Modal, SlidingTitle, Tabs, useLoad } from './ui'
import { isLocked, popOut } from './Viewer'

export function MediaCard({ server, media: m }: { server: string; media: Attached }) {
  const { data, error, reload } = useLoad<Video | Image | { not: string }>(() => ask<Video | Image>(server, `/api/${m.type}/details/${m.id}`)
    .catch((e) => { if (['gone', 'refused'].includes(e?.code)) return { not: e.code }; throw e }), [server, m.id])
  const what = m.type === 'video' ? 'Video' : 'Image'
  if (error && !data) return <button type="button" className="media-gone" title="Try again" onClick={reload}><Icon name="warn" size={18} />{what} didn't load</button>
  if (!data) return <div className="media-card" />
  if ('not' in data) return <div className="media-gone">{data.not === 'gone' ? <><Icon name="trash" size={18} />{what} deleted</> : <><Icon name="lock" size={18} />{what} is private</>}</div>
  const view = (full = false) => set({ viewing: { server, media: m, full } })
  const over = (
    <span className="buttons">
      {!isLocked(data) && <IconButton icon="popout" size={17} label="Open in its own window" onClick={() => void popOut(server, data)} />}
      <IconButton icon="full" size={17} label="Full screen" onClick={() => view(true)} />
    </span>
  )
  if ('image_id' in data) {
    return <div className="media"><button type="button" className="media-image" aria-label={data.info.title} onClick={() => view()}><Picture ways={isGif(data) ? [...picturesOf(data).map((w) => media(server, w)), thumb(server, m)] : [thumb(server, m), media(server, `/api/image/thumbnail?id=${m.id}`)]} alt={data.info.title} loading="lazy" /></button>{over}</div>
  }
  return (
    <div className="media wide">
    <button type="button" className="media-card slides" onClick={() => view()}>
      <span className="picture"><img src={thumb(server, m)} alt="" loading="lazy" /><i><Icon name="play" size={18} /></i><b>{duration(data.info.duration)}</b></span>
      <span className="about"><SlidingTitle>{data.info.title}</SlidingTitle>{data.game_name && <small>{data.game_name}</small>}<small><Icon name="eye" size={14} />{data.view_count} views</small></span>
    </button>
    {over}
    </div>
  )
}

export function ClipPicker({ server, onPick, onUpload, onClose }: { server: string; onPick: (m: Attached) => void; onUpload?: () => void; onClose: () => void }) {
  const [kind, setKind] = useState<'video' | 'image'>('video')
  const [find, setFind] = useState('')
  const { data, error, reload } = useLoad(async () => {
    const [v, i] = await Promise.all([
      ask<{ videos: Video[] }>(server, '/api/videos', { query: { sort: 'updated_at desc' } }), ask<{ images: Image[] }>(server, '/api/images')])
    return [...v.videos.map((x) => ({ type: 'video' as const, id: x.video_id, title: x.info.title })), ...i.images.map((x) => ({ type: 'image' as const, id: x.image_id, title: x.info.title }))]
  }, [server])
  const shown = data?.filter((x) => x.type === kind && (x.title ?? '').toLowerCase().includes(find.toLowerCase())).slice(0, 60)
  return (
    <Modal wide title="Post from the library" onClose={onClose}>
      <div className="row"><Tabs value={kind} onChange={setKind} options={[{ value: 'video', name: 'Videos' }, { value: 'image', name: 'Images' }]} /><input aria-label="Find" placeholder="Find by title" value={find} onChange={(e) => setFind(e.target.value)} />{onUpload && <Button icon="upload" onClick={onUpload}>Upload a file</Button>}</div>
      {!shown ? <Loading error={error} retry={reload} /> : (
        <div className="pick-grid">{shown.map((x) => <button key={x.id} type="button" onClick={() => onPick({ type: x.type, id: x.id })}><img src={thumb(server, x)} alt="" loading="lazy" /><span>{x.title}</span></button>)}</div>
      )}
    </Modal>
  )
}
