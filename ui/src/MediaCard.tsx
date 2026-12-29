// A clip or a picture from the library, inside a message, and choosing one to post.
import { type ReactNode, useState } from 'react'
import { media, thumb } from './bridge'
import { Icon } from './icons'
import { isGif, Picture, picturesOf } from './Picture'
import { ask, set, useLive } from './store'
import type { Attached, Image, Video } from './types'
import { Button, day, duration, Empty, IconButton, Loading, Modal, SlidingTitle, Tabs, useLoad, useStretch } from './ui'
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
    return <div className="media" data-media={`image/${m.id}`}><button type="button" className="media-image" aria-label={data.info.title} onClick={() => view()}><Picture ways={isGif(data) ? [...picturesOf(data).map((w) => media(server, w)), thumb(server, m)] : [thumb(server, m), media(server, `/api/image/thumbnail?id=${m.id}`)]} alt={data.info.title} loading="lazy" /></button>{over}</div>
  }
  return (
    <div className="media wide" data-media={`video/${m.id}`}>
    <button type="button" className="media-card slides" onClick={() => view()}>
      <span className="picture"><img src={thumb(server, m)} alt="" loading="lazy" /><i><Icon name="play" size={18} /></i><b>{duration(data.info.duration)}</b></span>
      <span className="about"><SlidingTitle>{data.info.title}</SlidingTitle>{data.game_name && <small>{data.game_name}</small>}<small><Icon name="eye" size={14} />{data.view_count} views</small></span>
    </button>
    {over}
    </div>
  )
}

/** One that can be chosen: its picture, what it is called, and a line or two about it. */
function Choice({ src, time, hidden, title, about, onClick }: { src: string; time?: string; hidden?: boolean; title: string; about: string; onClick: () => void }) {
  return (
    <button type="button" className="choice slides" onClick={onClick}>
      <span className="shot"><img src={src} alt="" loading="lazy" />{hidden && <i title="Private: only people who may see private media see it in the room"><Icon name="lock" size={13} />Private</i>}{time && <b>{time}</b>}</span>
      <span className="said"><SlidingTitle>{title}</SlidingTitle><small>{about}</small></span>
    </button>
  )
}

const about = (game: string | null | undefined, at: string | null) => [game, day(at)].filter(Boolean).join(', ')

/** What to post in a room: what is on one's own profile. Anything else is posted from its own
 *  page. `name` is the room's. */
export function ClipPicker({ server, name, onPick, onUpload, onClose }: { server: string; name: string; onPick: (m: Attached) => void; onUpload?: () => void; onClose: () => void }) {
  const username = useLive(server).me?.username
  const [kind, setKind] = useState<'video' | 'image'>('video')
  const [find, setFind] = useState('')
  const at = `/api/users/${username}`
  // Kept as the profile's page keeps them, so they are there at once.
  const videos = useLoad(async () => (username ? (await ask<{ videos: Video[] }>(server, `${at}/videos`)).videos : null), [server, username], username && `${server}${at}/videos`)
  const images = useLoad(async () => (username ? (await ask<{ images: Image[] }>(server, `${at}/images`)).images : null), [server, username], username && `${server}${at}/images`)
  const words = find.toLowerCase().split(/\s+/).filter(Boolean)
  const fits = (...text: (string | null | undefined)[]) => { const all = text.join(' ').toLowerCase(); return words.every((w) => all.includes(w)) }

  const all: ReactNode[] | null | undefined = kind === 'video' ? videos.data?.filter((v) => fits(v.info.title, v.game_name)).map((v) => (
    <Choice key={v.video_id} src={thumb(server, { type: 'video', id: v.video_id })} time={duration(v.info.duration)} hidden={v.info.private} title={v.info.title} about={about(v.game_name, v.recorded_at ?? v.created_at)} onClick={() => onPick({ type: 'video', id: v.video_id })} />
  )) : images.data?.filter((i) => fits(i.info.title, i.game?.name)).map((i) => (
    <Choice key={i.image_id} src={thumb(server, { type: 'image', id: i.image_id })} hidden={i.info.private} title={i.info.title} about={about(i.game?.name, i.created_at)} onClick={() => onPick({ type: 'image', id: i.image_id })} />
  ))
  const { count, end } = useStretch(all?.length ?? 0, [kind, find])
  const list = kind === 'image' ? images : videos
  const what = kind === 'image' ? 'images' : 'videos'
  const tab = (value: typeof kind, name: string, n?: number) => ({ value, name: n ? `${name} (${n.toLocaleString()})` : name })
  return (
    <Modal wide title={`Post to ${name}`} onClose={onClose}>
      <div className="row pick-row">
        <span className="search"><Icon name="search" size={16} /><input data-first aria-label="Find" placeholder="Title or game" value={find} onChange={(e) => setFind(e.target.value)} /></span>
        {onUpload && <Button icon="upload" onClick={onUpload}>Upload a file</Button>}
      </div>
      <Tabs value={kind} onChange={setKind} options={[tab('video', 'Your videos', videos.data?.length), tab('image', 'Your images', images.data?.length)]} />
      <div className="picks" key={kind}>
        {!all ? <Loading error={list.error} retry={list.reload} /> : all.length ? <><div className="pick-grid">{all.slice(0, count)}</div>{end}</>
          : words.length ? <Empty icon="search" title="Nothing matches">Try another title or game.</Empty> : <Empty icon={kind === 'image' ? 'image' : 'video'} title={`No ${what} on your profile yet`}>{onUpload && 'Upload a file to post your first.'}</Empty>}
      </div>
      <p className="pick-hint"><Icon name="info" size={17} />{`These are the ${what} on your profile. To post someone else's, open it in ${kind === 'image' ? 'Images' : 'Videos'} and choose Post to a room.`}</p>
    </Modal>
  )
}
