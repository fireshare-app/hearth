// A clip or a picture from the library, inside a message, and choosing one to post.
import { useState } from 'react'
import { media as mediaUrl } from './bridge'
import { Icon } from './icons'
import { ask, go } from './store'
import type { Attached, Image, Video } from './types'
import { duration, Loading, Modal, Tabs, useLoad } from './ui'

export const thumb = (server: string, m: Attached) => mediaUrl(server, m.type === 'video' ? `/_content/derived/${m.id}/thumbnail` : `/_content/derived/${m.id}/thumbnail.webp`)

export function MediaCard({ server, media: m }: { server: string; media: Attached }) {
  const { data, error } = useLoad<Video | Image>(() => ask(server, `/api/${m.type}/details/${m.id}`), [server, m.id])
  if (error) return <div className="media-card gone"><Icon name="lock" size={18} />This {m.type === 'video' ? 'clip' : 'image'} is gone, or you can't see it.</div>
  if (!data) return <div className="media-card" />
  if ('image_id' in data) {
    return <button type="button" className="media-image" aria-label={data.info.title} onClick={() => go({ at: 'image', id: m.id })}><img src={thumb(server, m)} alt={data.info.title} loading="lazy" /></button>
  }
  return (
    <button type="button" className="media-card" onClick={() => go({ at: 'video', id: m.id })}>
      <span className="picture"><img src={thumb(server, m)} alt="" loading="lazy" /><i><Icon name="play" size={18} /></i><b>{duration(data.info.duration)}</b></span>
      <span className="about"><b>{data.info.title}</b>{data.game_name && <small>{data.game_name}</small>}<small><Icon name="eye" size={14} />{data.view_count} views</small></span>
    </button>
  )
}

export function ClipPicker({ server, onPick, onClose }: { server: string; onPick: (m: Attached) => void; onClose: () => void }) {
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
      <div className="row"><Tabs value={kind} onChange={setKind} options={[{ value: 'video', name: 'Videos' }, { value: 'image', name: 'Images' }]} /><input aria-label="Find" placeholder="Find by title" value={find} onChange={(e) => setFind(e.target.value)} /></div>
      {!shown ? <Loading error={error} retry={reload} /> : (
        <div className="pick-grid">{shown.map((x) => <button key={x.id} type="button" onClick={() => onPick({ type: x.type, id: x.id })}><img src={thumb(server, x)} alt="" loading="lazy" /><span>{x.title}</span></button>)}</div>
      )}
    </Modal>
  )
}
