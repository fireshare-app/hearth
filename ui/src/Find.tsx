import { useState } from 'react'
import { Icon } from './icons'
import { ask, can, go, type Page, useLive } from './store'
import type { Image, Video } from './types'
import { cx, Modal, useLoad } from './ui'
import { join } from './voice'

type Hit = { key: string; icon: string; name: string; about: string; page: Page; then?: () => void }

export function QuickFind({ server, onClose }: { server: string; onClose: () => void }) {
  const live = useLive(server)
  const [text, setText] = useState('')
  const [at, setAt] = useState(0)
  const { data } = useLoad(async () => {
    const [v, i] = await Promise.all([
      ask<{ videos: Video[] }>(server, '/api/videos', { query: { sort: 'updated_at desc' } }), ask<{ images: Image[] }>(server, '/api/images')])
    return [
      ...v.videos.map((x): Hit => ({ key: `v${x.video_id}`, icon: 'video', name: x.info.title, about: x.game_name ?? 'Video', page: { at: 'video', id: x.video_id } })),
      ...i.images.map((x): Hit => ({ key: `i${x.image_id}`, icon: 'image', name: x.info.title, about: x.game?.name ?? 'Image', page: { at: 'image', id: x.image_id } }))]
  }, [server])
  const all: Hit[] = [
    ...live.rooms.map((r): Hit => ({ key: `r${r.id}`, icon: r.kind === 'text' ? 'hash' : 'speaker', name: r.name, about: r.kind === 'text' ? 'Room' : 'Voice room', page: { at: r.kind, room: r.id }, then: r.kind === 'voice' ? () => void join(server, r.id) : undefined })),
    ...live.people.map((p): Hit => ({ key: `p${p.id}`, icon: 'user', name: p.name, about: `@${p.username}`, page: { at: 'profile', username: p.username } })),
    ...(can(live.me, 'upload') ? [{ key: 'upload', icon: 'upload', name: 'Upload files', about: 'Library', page: { at: 'upload' } } as Hit] : []),
    ...(data ?? []),
  ]
  const words = text.toLowerCase().split(/\s+/).filter(Boolean)
  const hits = all.filter((h) => words.every((w) => `${h.name} ${h.about}`.toLowerCase().includes(w))).slice(0, 12)
  const open = (h?: Hit) => { if (h) { go(h.page); h.then?.(); onClose() } }
  return (
    <Modal title="Find" onClose={onClose}>
      <input data-first aria-label="Find a clip, room or person" placeholder="A clip, room or person" value={text} onChange={(e) => { setText(e.target.value); setAt(0) }}
        onKeyDown={(e) => {
          if (e.key === 'ArrowDown') { e.preventDefault(); setAt((n) => Math.min(n + 1, hits.length - 1)) }
          if (e.key === 'ArrowUp') { e.preventDefault(); setAt((n) => Math.max(n - 1, 0)) }
          if (e.key === 'Enter') open(hits[at])
        }} />
      <div className="hits">{hits.map((h, i) => <button key={h.key} type="button" className={cx('item', i === at && 'here')} onClick={() => open(h)}><Icon name={h.icon} size={18} /><span>{h.name}</span><small>{h.about}</small></button>)}{!hits.length && <p className="hint">Nothing matches.</p>}</div>
    </Modal>
  )
}
