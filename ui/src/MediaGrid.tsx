// The library's videos and images: the picture is the whole card, in columns that fit their shapes.
import { type ReactNode, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { media, thumb } from './bridge'
import { copyLink, download, downloadHint, useCardMenu } from './Downloads'
import { Icon } from './icons'
import { ask, complain, go, mineOr, note, set, useLive, useStore } from './store'
import type { Game, Image, Video } from './types'
import { Avatar, cx, day, duration, IconButton, pathOf, shortDay, useStretch } from './ui'
import { isLocked } from './Viewer'

const GAP = 12
/** The narrowest a column may be. */
const COLUMN = 322

/** A card's shape, as width over height: its picture's own, but a long screenshot would fill the
 *  page, and a very wide one has no room for its title. */
const shape = (width: number, height: number) => (width && height ? Math.min(2.2, Math.max(0.4, width / height)) : 16 / 9)

/** Each goes into the shortest column so far, the leftmost of equals: videos of one shape read from
 *  left to right as in a grid, and others still fit closely. */
function Waterfall<T extends Video | Image>({ items, card }: { items: T[]; card: (item: T) => ReactNode }) {
  const ref = useRef<HTMLDivElement>(null)
  const [count, setCount] = useState(0)
  useLayoutEffect(() => {
    const measure = () => { const width = ref.current!.clientWidth; if (width) setCount(Math.max(1, Math.floor((width + GAP) / (COLUMN + GAP)))) }
    measure()
    const seen = new ResizeObserver(measure)
    seen.observe(ref.current!)
    return () => seen.disconnect()
  }, [])
  const columns = useMemo(() => {
    const all = Array.from({ length: count }, () => ({ height: 0, items: [] as T[] }))
    if (count) for (const item of items) {
      const to = all.reduce((a, b) => (b.height < a.height - 0.01 ? b : a))
      to.items.push(item)
      // In widths of a column, so that nothing moves while their number stays.
      to.height += 1 / shape(item.info.width, item.info.height) + GAP / COLUMN
    }
    return all
  }, [items, count])
  return <div ref={ref} className="waterfall">{columns.map((c, n) => <div key={n}>{c.items.map(card)}</div>)}</div>
}

type Of = { server: string; game?: Game | null; /** Not on a profile, where all are the same person's. */ by: boolean; hidden: boolean; onHide: (hidden: boolean) => void; onMenu: ReturnType<ReturnType<typeof useCardMenu>['on']> }

function Card({ server, item, game, by, hidden, onHide, onMenu }: Of & { item: Video | Image }) {
  const { me } = useLive(server)
  const here = useStore((s) => (s.page.at === 'game' ? s.page.id : null))
  const video = 'video_id' in item ? item : null
  const m = 'video_id' in item ? { type: 'video' as const, id: item.video_id } : { type: 'image' as const, id: item.image_id }
  const { info, uploader } = item
  const title = info.title || 'Untitled'
  // Its picture's shape, where that isn't the one it is listed with.
  const [really, setReally] = useState<number | null>(null)
  const [badIcon, setBadIcon] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const at = video ? video.recorded_at ?? video.created_at : item.created_at
  const name = game?.name ?? video?.game_name
  const icon = game?.icon_url && game.icon_url !== badIcon ? game.icon_url : null
  const about = <>{icon && <img src={media(server, pathOf(icon))} alt="" loading="lazy" onError={() => setBadIcon(icon)} />}<span>{name}</span></>
  const views = `${item.view_count.toLocaleString()} ${item.view_count === 1 ? 'view' : 'views'}`
  const open = (details?: true) => { if (details) set({ theater: false }); go({ at: m.type, id: m.id, details }) }
  const hide = async () => {
    setBusy(true)
    try {
      await ask(server, `/api/${m.type}/details/${m.id}`, { method: 'PUT', body: { private: !hidden } })
      onHide(!hidden)
      note(hidden ? 'Everyone who can open this server finds it now.' : 'Only people who may see private media find it now.')
    } catch (e) { complain(e) } finally { setBusy(false) }
  }
  return (
    <article className="shot-card" style={{ aspectRatio: really ?? shape(info.width, info.height) }} {...onMenu}>
      <img className="fills" src={thumb(server, m)} alt="" loading="lazy" draggable={false} onLoad={(e) => {
        // A video from an upright phone can be listed as wide, and its picture comes out tall.
        const { naturalWidth: w, naturalHeight: h } = e.currentTarget
        if (w && h && (!info.width || !info.height || w > h !== info.width > info.height)) setReally(shape(w, h))
      }} />
      <button type="button" className="opens" aria-label={`Open ${title}`} onClick={() => open()} />
      <span className="chips">
        {hidden && <i className="private"><Icon name="eye-off" size={14} />Private</i>}
        {video?.info.has_password && <i><Icon name="lock" size={13} />Password</i>}
        {video && <i>{duration(video.info.duration)}</i>}
      </span>
      <div className="foot">
        <h3>{title}</h3>
        <div className="meta">
          {name && (game && game.steamgriddb_id !== here ? <button type="button" className="game" title={name} onClick={() => go({ at: 'game', id: game.steamgriddb_id })}>{about}</button> : <span className="game" title={name}>{about}</span>)}
          <span title={views}><Icon name="eye" size={15} />{item.view_count.toLocaleString()}</span>
          {at && <time title={day(at)}>{shortDay(at)}</time>}
          {by && uploader && <button type="button" className="by" title={uploader.name} aria-label={`${uploader.name}'s profile`} onClick={() => go({ at: 'profile', username: uploader.username })}><Avatar server={server} who={uploader} size={22} /></button>}
        </div>
        <div className="acts"><div><div>
          <button type="button" className="copy" onClick={() => void copyLink(server, m.type, m.id)}><Icon name="link" size={17} />Copy link</button>
          {mineOr(me, uploader, 'edit_any', 'edit_own') && <>
            <IconButton icon={hidden ? 'eye-off' : 'eye'} size={18} label={hidden ? 'Make public' : 'Make private'} className={cx(hidden && 'private')} disabled={busy} onClick={() => void hide()} />
            <IconButton icon="pencil" size={18} label="Edit details" onClick={() => open(true)} />
          </>}
          {!isLocked(item) && <IconButton icon="download" size={18} label={downloadHint(item)} onClick={() => download(server, item)} />}
        </div></div></div>
      </div>
    </article>
  )
}

function Cards<T extends Video | Image>({ server, items, by = true, gameOf }: { server: string; items: T[]; by?: boolean; gameOf: (item: T) => Game | null | undefined }) {
  const { count, end } = useStretch(items.length, [items])
  const { on, menu } = useCardMenu(server)
  // Made public or private here, until the list is loaded again.
  const [hidden, setHidden] = useState<Record<string, boolean>>({})
  const shown = useMemo(() => items.slice(0, count), [items, count])
  return (
    <>
      <Waterfall items={shown} card={(item) => {
        const id = 'video_id' in item ? item.video_id : item.image_id
        return <Card key={id} server={server} item={item} game={gameOf(item)} by={by} hidden={hidden[id] ?? item.info.private} onHide={(now) => setHidden((h) => ({ ...h, [id]: now }))} onMenu={on(item)} />
      }} />
      {end}
      {menu}
    </>
  )
}

export const VideoGrid = ({ games, videos, ...rest }: { server: string; videos: Video[]; games?: Game[] | null; by?: boolean }) =>
  <Cards {...rest} items={videos} gameOf={(v) => games?.find((g) => g.id === v.game_id)} />

export const ImageGrid = ({ images, ...rest }: { server: string; images: Image[]; by?: boolean }) =>
  <Cards {...rest} items={images} gameOf={(i) => i.game} />
