// A clip or a picture from the library, inside a message, and choosing one to post.
import { type ReactNode, useState } from 'react'
import { media, thumb } from './bridge'
import { amount, long, nameOf, type Recording, useCapture } from './capture'
import { Icon } from './icons'
import { isGif, Picture, picturesOf } from './Picture'
import { ask, set, useLive, useStore } from './store'
import type { Attached, Game, Image, Video } from './types'
import { Button, cx, day, duration, Empty, IconButton, Loading, Modal, pathOf, SlidingTitle, Tabs, useLoad, useStretch } from './ui'
import { isLocked, popOut } from './Viewer'

/** A game the way the website's Games page shows one. */
export function GameArt({ server, game }: { server: string; game: Game }) {
  const [bad, setBad] = useState<string[]>([])
  // The addresses are there for every game, also where there is no such picture.
  const art = (url?: string | null) => (url && !bad.includes(url) ? { src: media(server, pathOf(url)), loading: 'lazy' as const, draggable: false, onError: () => setBad((b) => [...b, url]) } : null)
  const [hero, logo] = [art(game.hero_url), art(game.logo_url)]
  return <span className="game-art">{hero && <img className="hero" alt="" {...hero} />}{logo ? <img className="logo" alt={game.name} {...logo} /> : <b>{game.name}</b>}</span>
}

/** What a clip's card says about it, with its game's icon if there is one. */
function AboutClip({ server, video: v, by, compact }: { server: string; video: Video; by?: string | null; compact: boolean }) {
  const id = v.video_id
  const { data: game } = useLoad(() => ask<Game | null>(server, `/api/videos/${id}/game`).catch(() => null), [server, id], `${server}/game/${id}`)
  const [bad, setBad] = useState<string | null>(null)
  const src = game?.icon_url !== bad && game?.icon_url
  const icon = src && <img className="game-icon" src={media(server, pathOf(src))} alt="" loading="lazy" draggable={false} onError={() => setBad(src)} />
  const name = game?.name ?? v.game_name
  const who = by && v.uploader && v.uploader.username !== by && `by ${v.uploader.display_name || v.uploader.name}`
  const says = [!compact && name, who, `${v.view_count.toLocaleString()} ${v.view_count === 1 ? 'view' : 'views'}`, day(v.recorded_at ?? v.created_at)].filter(Boolean).join(' · ')
  const title = <SlidingTitle>{v.info.title}</SlidingTitle>
  return compact ? <span className="about">{title}{name && <span className="game">{icon}<small>{name}</small></span>}<small>{says}</small></span>
    : <span className="about">{icon}<span>{title}<small>{says}</small></span></span>
}

/** `by` is who posted it: whose clip it is is only said when it is someone else's.
 *  `compact` is a low row, also for someone who didn't choose that for every clip. */
export function MediaCard({ server, media: m, by, compact }: { server: string; media: Attached; by?: string | null; compact?: boolean }) {
  const low = useStore((s) => !!s.settings.compact_clips) || !!compact
  const look = cx('media-card slides', low && 'compact')
  const { data, error, reload } = useLoad<Video | Image | { not: string }>(() => ask<Video | Image>(server, `/api/${m.type}/details/${m.id}`)
    .catch((e) => { if (['gone', 'refused'].includes(e?.code)) return { not: e.code }; throw e }), [server, m.id])
  const what = m.type === 'video' ? 'Video' : 'Image'
  if (error && !data) return <button type="button" className="media-gone" title="Try again" onClick={reload}><Icon name="warn" size={18} />{what} didn't load</button>
  // As high as it will be, so that what is said around it stays where it is.
  if (!data) return m.type === 'video' ? <div className="media wide"><div className={look}><span className="picture" /></div></div> : <div className="media-card waiting" />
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
    <button type="button" className={look} onClick={() => view()}>
      <span className="picture"><img src={thumb(server, m)} alt="" loading="lazy" /><i><Icon name="play" size={24} /></i><b>{duration(data.info.duration).replace(/^0(?=\d:)/, '')}</b></span>
      <AboutClip server={server} video={data} by={by} compact={low} />
    </button>
    {over}
    </div>
  )
}

/** One that can be chosen: its picture, what it is called, and a line or two about it. */
function Choice({ src, time, hidden, title, about, state, onClick }: { src: string; time?: string; hidden?: boolean; title: string; about: string; state?: { text: string; here: boolean }; onClick: () => void }) {
  return (
    <button type="button" className="choice slides" onClick={onClick}>
      <span className="shot"><img src={src} alt="" loading="lazy" />{hidden && <i title="Private: only people who may see private media see it in the room"><Icon name="lock" size={13} />Private</i>}{time && <b>{time}</b>}</span>
      <span className="said"><SlidingTitle>{title}</SlidingTitle><small>{about}</small>{state && <small className={cx(!state.here && 'blue')}>{state.text}</small>}</span>
    </button>
  )
}

const about = (game: string | null | undefined, at: string | null) => [game, day(at)].filter(Boolean).join(', ')

/** What to post in a room: what is on one's own profile, or a clip of this PC. Anything else is
 *  posted from its own page. `name` is the room's. `onRecording` is for one that isn't on this server yet. */
export function ClipPicker({ server, name, onPick, onUpload, onRecording, onClose }: { server: string; name: string; onPick: (m: Attached) => void; onUpload?: () => void; onRecording?: (r: Recording) => void; onClose: () => void }) {
  const here = useStore((s) => s.servers.find((x) => x.id === server)?.name ?? 'this server')
  const username = useLive(server).me?.username
  const [kind, setKind] = useState<'video' | 'image' | 'pc'>('video')
  const servers = useStore((s) => s.servers)
  const clips = useCapture((c) => c.items).filter((i) => i.kind === 'clip' && !i.open && !i.making)
  const [find, setFind] = useState('')
  const at = `/api/users/${username}`
  // Kept as the profile's page keeps them, so they are there at once.
  const videos = useLoad(async () => (username ? (await ask<{ videos: Video[] }>(server, `${at}/videos`)).videos : null), [server, username], username && `${server}${at}/videos`)
  const images = useLoad(async () => (username ? (await ask<{ images: Image[] }>(server, `${at}/images`)).images : null), [server, username], username && `${server}${at}/images`)
  const words = find.toLowerCase().split(/\s+/).filter(Boolean)
  const fits = (...text: (string | null | undefined)[]) => { const all = text.join(' ').toLowerCase(); return words.every((w) => all.includes(w)) }

  const all: ReactNode[] | null | undefined = kind === 'video' ? videos.data?.filter((v) => fits(v.info.title, v.game_name)).map((v) => (
    <Choice key={v.video_id} src={thumb(server, { type: 'video', id: v.video_id })} time={duration(v.info.duration)} hidden={v.info.private} title={v.info.title} about={about(v.game_name, v.recorded_at ?? v.created_at)} onClick={() => onPick({ type: 'video', id: v.video_id })} />
  )) : kind === 'image' ? images.data?.filter((i) => fits(i.info.title, i.game?.name)).map((i) => (
    <Choice key={i.image_id} src={thumb(server, { type: 'image', id: i.image_id })} hidden={i.info.private} title={i.info.title} about={about(i.game?.name, i.created_at)} onClick={() => onPick({ type: 'image', id: i.image_id })} />
  )) : clips.filter((i) => fits(i.title, i.game)).map((i) => {
    const on = i.on.find((o) => o.server === server)
    const other = i.on.find((o) => servers.some((s) => s.id === o.server))
    return (
      <Choice key={i.id} src={media('local', `/${i.id}/picture`)} time={long(i.seconds)} title={i.title} about={i.game} onClick={() => (on?.video ? onPick({ type: 'video', id: on.video }) : onRecording?.(i))}
        state={{ here: !!on, text: on ? `On ${here}` : i.send?.server === server && !i.send.why ? 'Uploading now' : `${other ? `On ${nameOf(other.server)}, not here` : 'Only on this PC'}, ${amount(i.size)}` }} />
    )
  })
  const { count, end } = useStretch(all?.length ?? 0, [kind, find])
  const list = kind === 'image' ? images : videos
  const what = kind === 'image' ? 'images' : 'videos'
  const tab = (value: typeof kind, name: string, n?: number) => ({ value, name: n ? `${name} (${n.toLocaleString()})` : name })
  return (
    <Modal wide title={`Add to your message in ${name}`} onClose={onClose}>
      <div className="row pick-row">
        <span className="search"><Icon name="search" size={16} /><input data-first aria-label="Find" placeholder="Title or game" value={find} onChange={(e) => setFind(e.target.value)} /></span>
        {onUpload && <Button icon="upload" onClick={onUpload}>Upload a file</Button>}
      </div>
      <Tabs value={kind} onChange={setKind} options={[tab('video', 'Your videos', videos.data?.length), tab('image', 'Your images', images.data?.length), ...(onRecording && clips.length ? [tab('pc', 'Clips on this PC', clips.length)] : [])]} />
      <div className="picks" key={kind}>
        {!all ? <Loading error={list.error} retry={list.reload} /> : all.length ? <><div className="pick-grid">{all.slice(0, count)}</div>{end}</>
          : words.length ? <Empty icon="search" title="Nothing matches">Try another title or game.</Empty> : <Empty icon={kind === 'image' ? 'image' : 'video'} title={`No ${what} on your profile yet`}>{onUpload && 'Upload a file to post your first.'}</Empty>}
      </div>
      <p className="pick-hint"><Icon name="info" size={17} />{kind === 'pc' ? `A clip that isn't on ${here} yet is uploaded there once you send your message.` : `These are the ${what} on your profile. To post someone else's, open it in ${kind === 'image' ? 'Images' : 'Videos'} and choose Post to a room.`}</p>
    </Modal>
  )
}
