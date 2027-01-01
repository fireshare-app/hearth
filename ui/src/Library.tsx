import { type ReactNode, useEffect, useRef, useState } from 'react'
import { Chips, FileFacts, GameLine, ImageFacts, Palette, useAround } from './About'
import { failure, host, media, thumb } from './bridge'
import { copyLink, download, downloadHint } from './Downloads'
import { GamePicker, sameGame, useGames } from './GamePicker'
import { Icon } from './icons'
import { bare } from './marks'
import { ImageGrid, VideoGrid } from './MediaGrid'
import { Caption, Dots, MomentList, type Moments, useMoments } from './Moments'
import { Picture, picturesOf } from './Picture'
import { type Clock, newClock, Screen } from './Screen'
import { addGame, ask, attach, back, can, cantWrite, complain, go, mineOr, note, set, useLive, useStore } from './store'
import type { Game, Image, Me, Tag, Uploader, Video } from './types'
import { Avatar, Button, Confirm, ContextMenu, cx, day, Empty, Field, IconButton, Loading, Select, Tabs, TextField, useLoad } from './ui'
import { Marked } from './TextRoom'

export type Sort = 'new' | 'old' | 'title' | 'views'
export const SORTS: { value: Sort; name: string }[] = [{ value: 'new', name: 'Newest' }, { value: 'old', name: 'Oldest' }, { value: 'title', name: 'Title' }, { value: 'views', name: 'Most viewed' }]

type Common = { title: string; game: string | null; tags: Tag[]; at: string; views: number; who?: string }
export function narrow<T>(all: T[], about: (t: T) => Common, find: string, game: string, sort: Sort): T[] {
  const words = find.toLowerCase().split(/\s+/).filter(Boolean)
  const fits = (c: Common) => (game === '' || c.game === game) && words.every((w) =>
    w[0] === '#' ? c.tags.some((t) => t.name.toLowerCase().startsWith(w.slice(1))) : `${c.title} ${c.game ?? ''} ${c.who ?? ''}`.toLowerCase().includes(w))
  const how: Record<Sort, (a: Common, b: Common) => number> = {
    new: (a, b) => b.at.localeCompare(a.at), old: (a, b) => a.at.localeCompare(b.at), title: (a, b) => a.title.localeCompare(b.title), views: (a, b) => b.views - a.views,
  }
  return all.map((t) => [t, about(t)] as const).filter(([, c]) => fits(c)).sort((a, b) => how[sort](a[1], b[1])).map(([t]) => t)
}

function Browse<T>({ title, all, error, reload, about, render, icon }: { title: string; icon: string; all: T[] | null; error: string | null; reload: () => void; about: (t: T) => Common; render: (t: T[]) => ReactNode }) {
  const [find, setFind] = useState('')
  const [game, setGame] = useState('')
  const [sort, setSort] = useState<Sort>('new')
  const games = [...new Set((all ?? []).map((t) => about(t).game).filter((g): g is string => !!g))].sort()
  const shown = all && narrow(all, about, find, game, sort)
  return (
    <main className="page">
      <header className="page-head">
        <h1>{title}</h1><p />
        <span className="search"><Icon name="search" size={16} /><input aria-label="Find" placeholder="Title, game or #tag" value={find} onChange={(e) => setFind(e.target.value)} /></span>
        <Select label="Game" value={game} onChange={setGame} options={[{ value: '', name: 'All games' }, ...games.map((g) => ({ value: g, name: g }))]} />
        <Select label="Order" value={sort} onChange={setSort} options={SORTS} />
      </header>
      <div className="scroll pad">
        {!shown ? <Loading error={error} retry={reload} /> : shown.length ? render(shown) : <Empty icon={icon} title={all?.length ? 'Nothing matches' : 'Nothing here yet'}>{!all?.length && 'Drop a clip on the window to add the first.'}</Empty>}
      </div>
    </main>
  )
}

export const aboutVideo = (v: Video): Common => ({ title: v.info.title ?? '', game: v.game_name ?? null, tags: v.tags ?? [], at: v.recorded_at ?? v.created_at ?? '', views: v.view_count, who: v.uploader?.name })
export const aboutImage = (i: Image): Common => ({ title: i.info.title ?? '', game: i.game?.name ?? null, tags: i.tags ?? [], at: i.created_at ?? '', views: i.view_count, who: i.uploader?.name })

export function Videos({ server }: { server: string }) {
  const { data, error, reload } = useLoad(() => ask<{ videos: Video[] }>(server, '/api/videos', { query: { sort: 'updated_at desc' } }).then((r) => r.videos.filter((v) => v.available)), [server], `${server}/videos`)
  const games = useGames(server).data
  return <Browse title="Videos" icon="video" all={data} error={error} reload={reload} about={aboutVideo}
    render={(videos) => <VideoGrid server={server} videos={videos} games={games} />} />
}

export function Images({ server }: { server: string }) {
  const { data, error, reload } = useLoad(() => ask<{ images: Image[] }>(server, '/api/images').then((r) => r.images), [server], `${server}/images`)
  return <Browse title="Images" icon="image" all={data} error={error} reload={reload} about={aboutImage}
    render={(images) => <ImageGrid server={server} images={images} />} />
}

// ---- one of them -----------------------------------------------------------------------------

export function TagPicker({ server, tags, onChange, mayMake }: { server: string; tags: Tag[]; onChange: (t: Tag[]) => void; mayMake: boolean }) {
  const { data: all, reload } = useLoad(() => ask<Tag[]>(server, '/api/tags'), [server])
  const [adding, setAdding] = useState(false)
  const [text, setText] = useState('')
  const left = (all ?? []).filter((t) => !tags.some((x) => x.id === t.id) && t.name.toLowerCase().includes(text.toLowerCase()))
  const make = async () => {
    try {
      const tag = await ask<Tag>(server, '/api/tags', { method: 'POST', body: { name: text.trim() } })
      onChange([...tags, tag])
      setText('')
      reload()
    } catch (e) { complain(e) }
  }
  return (
    <div className="tags">
      {tags.map((t) => <span key={t.id} className="tag-chip" style={{ background: t.color ?? undefined }}>{t.name}<button type="button" aria-label={`Take off ${t.name}`} onClick={() => onChange(tags.filter((x) => x.id !== t.id))}><Icon name="close" size={13} /></button></span>)}
      <Button look="quiet" icon="plus" className="small" onClick={() => setAdding(!adding)}>Add</Button>
      {adding && (
        <div className="tag-list">
          <input autoFocus aria-label="Find a tag" placeholder="Find a tag" maxLength={12} value={text} onChange={(e) => setText(e.target.value)} />
          <div>{left.slice(0, 40).map((t) => <button key={t.id} type="button" className="tag-chip" style={{ background: t.color ?? undefined }} onClick={() => onChange([...tags, t])}>{t.name}</button>)}</div>
          {mayMake && text.trim() && !(all ?? []).some((t) => t.name.toLowerCase() === text.trim().toLowerCase()) && <Button className="small" onClick={make}>Make "{text.trim()}"</Button>}
        </div>
      )}
    </div>
  )
}

type Item = { kind: 'video' | 'image'; id: string; title: string; description: string; hidden: boolean; tags: Tag[]; game: Game | null; uploader: Uploader }

/** How a server says which game something is of: a picture's says more than that. */
type OfGame = Game | { game: Game } | null
const gameIn = (g: OfGame) => (g && 'game' in g ? g.game : g)

/** The details beside a video or picture, which whoever may change them can. */
function Details({ server, item, mayEdit, mayDelete, onSaved }: { server: string; item: Item; mayEdit: boolean; mayDelete: boolean; onSaved: () => void }) {
  const { me } = useLive(server)
  const games = useGames(server).data
  const [title, setTitle] = useState(item.title)
  const [about, setAbout] = useState(item.description)
  const [hidden, setHidden] = useState(item.hidden)
  const [tags, setTags] = useState(item.tags)
  const [game, setGame] = useState(item.game)
  const [busy, setBusy] = useState(false)
  const [deleting, setDeleting] = useState(false)
  const mayTag = can(me, 'manage_tags')
  const mayGame = can(me, 'manage_games') || (item.kind === 'video' && mayEdit)
  const list = item.kind === 'video' ? 'videos' : 'images'
  const changed = title !== item.title || about !== item.description || hidden !== item.hidden || !sameGame(game, item.game) || tags.map((t) => t.id).join() !== item.tags.map((t) => t.id).join()

  const save = async () => {
    setBusy(true)
    try {
      if (mayEdit) await ask(server, `/api/${item.kind}/details/${item.id}`, { method: 'PUT', body: { title: title.trim(), description: about, private: hidden } })
      if (!sameGame(game, item.game)) await ask(server, `/api/${list}/${item.id}/game`, game ? { method: 'POST', body: { game_id: await addGame(server, game) } } : { method: 'DELETE' })
      for (const t of tags) if (!item.tags.some((x) => x.id === t.id)) await ask(server, `/api/${list}/${item.id}/tags`, { method: 'POST', body: { tag_id: t.id } })
      for (const t of item.tags) if (!tags.some((x) => x.id === t.id)) await ask(server, `/api/${list}/${item.id}/tags/${t.id}`, { method: 'DELETE' })
      note('Saved.')
    } catch (e) { complain(e) } finally { setBusy(false); onSaved() }
  }
  return (
    <>
      <div className="scroll stack">
        <TextField label="Title" value={title} disabled={!mayEdit} maxLength={200} onChange={(e) => setTitle(e.target.value)} />
        <Field label="Description">{(id) => <textarea id={id} rows={3} disabled={!mayEdit} placeholder={mayEdit ? 'What happened here?' : ''} value={about} onChange={(e) => setAbout(e.target.value)} />}</Field>
        <GamePicker server={server} games={games} value={game} onChange={setGame} disabled={!mayGame} hint={mayGame ? undefined : 'You don\'t have permission to change this.'} />
        <div className="field"><label>Tags</label>
          {mayTag ? <TagPicker server={server} tags={tags} onChange={setTags} mayMake /> : <div className="tags">{tags.map((t) => <span key={t.id} className="tag-chip" style={{ background: t.color ?? undefined }}>{t.name}</span>)}{!tags.length && <span className="hint">None</span>}</div>}
        </div>
        {mayEdit && (
          <div className="field"><label>Who can find it</label>
            <Tabs boxed value={hidden ? 'private' : 'public'} onChange={(x) => setHidden(x === 'private')} options={[{ value: 'public', name: 'Public' }, { value: 'private', name: 'Private' }]} />
            <p className="hint">{hidden ? 'Only people with an account that may see private media find it. A link to it still opens.' : 'Shows in the library for everyone who can open this server.'}</p>
          </div>
        )}
      </div>
      {(mayEdit || mayTag || mayGame || mayDelete) && (
        <footer>
          <Button look="main" busy={busy} disabled={!changed || (mayEdit && !title.trim())} onClick={save}>Save</Button>
          {mayDelete && <IconButton icon="trash" label="Delete" className="bordered red" onClick={() => setDeleting(true)} />}
        </footer>
      )}
      {deleting && <Confirm title={`Delete ${item.title}?`} text="It's removed from the server for everyone." yes="Delete" onClose={() => setDeleting(false)}
        onYes={() => ask(server, `/api/${item.kind}/delete/${item.id}`, { method: 'DELETE' }).then(() => { note('Deleted.'); back() }).catch(complain)} />}
    </>
  )
}

/** `file` is what can be downloaded, unless it's locked. */
function Actions({ server, kind, id, file }: { server: string; kind: 'video' | 'image'; id: string; file: Video | Image | null }) {
  const live = useLive(server)
  const [choosing, setChoosing] = useState<{ x: number; y: number } | null>(null)
  const rooms = live.rooms.filter((r) => r.kind === 'text')
  // It waits there with what is being written, to be sent with that.
  const post = (room: number) => { attach(server, room, { type: kind, id }); go({ at: 'text', room }) }
  return (
    <>
      {live.status === 'online' && !cantWrite(live.me) && rooms.length > 0 && <Button icon="hash" className="shrinks" title="Post to a room" aria-haspopup={rooms.length > 1 ? 'menu' : undefined} onClick={(e) => {
        if (rooms.length === 1) return post(rooms[0].id)
        const { left, bottom } = e.currentTarget.getBoundingClientRect()
        setChoosing({ x: left, y: bottom + 4 })
      }}><span>Post to a room</span></Button>}
      <Button icon="link" className="shrinks" title="Copy link" onClick={() => void copyLink(server, kind, id)}><span>Copy link</span></Button>
      {file && <Button icon="download" className="shrinks" title={downloadHint(file)} onClick={() => download(server, file)}><span>Download</span></Button>}
      {choosing && (
        <ContextMenu at={choosing} label="Post to a room" className="rooms-menu" onClose={() => setChoosing(null)}>
          {rooms.map((r) => <button key={r.id} type="button" role="menuitem" onClick={() => post(r.id)}><Icon name="hash" size={17} /><span>{r.name}</span></button>)}
        </ContextMenu>
      )}
    </>
  )
}

/** More room for what a page shows: without what is beside it, or all of the screen. `area` is what
 *  holds the video or image, and `ready` whether there is one to show. */
function Room({ area, ready }: { area: { current: HTMLElement | null }; ready: boolean }) {
  const theater = useStore((s) => s.theater)
  // With its controls around it, whose own button leads back.
  const fill = () => void area.current?.querySelector('.watch-screen, img')?.requestFullscreen().catch(() => {})
  return (
    <>
      <IconButton icon="theater" label={theater ? 'Leave theater mode' : 'Theater mode'} aria-pressed={theater} className="bordered" onClick={() => set({ theater: !theater })} />
      {ready && <IconButton icon="full" label="Full screen" className="bordered" onClick={fill} />}
    </>
  )
}

type Remark = { id: number; at: string; /** The second of the video it starts with. */ moment?: number | null; deleted?: boolean; text?: string; name?: string; username?: string | null; avatar_url?: string | null; can_delete?: boolean; replies?: Remark[] }
type Remarks = { state: string; comments: Remark[]; total?: number; more?: boolean }
/** A server that has none, or is too old to, says so as one where they're turned off. */
const remarks = (server: string, id: string) => ask<Remarks>(server, `/api/video/${id}/comments`)
  .catch((e): Remarks => { if (['gone', 'refused'].includes(failure(e).code)) return { state: 'off', comments: [] }; throw e })
/** With those that come after the last of them. */
async function further(server: string, id: string, has: Remarks): Promise<Remarks> {
  const next = await ask<Remarks>(server, `/api/video/${id}/comments`, { query: { after: String(has.comments.at(-1)!.id) } })
  return { ...has, comments: [...has.comments, ...next.comments], more: !!next.more && next.comments.length > 0 }
}

/** The newest comments, and older ones as they are asked for. */
function useRemarks(server: string, id: string) {
  const reached = useRef(0)
  const { data, error, reload, setData } = useLoad(async () => {
    let all = await remarks(server, id)
    // Again after one was written or deleted: as far back as was read before.
    while (all.more && all.comments.length < reached.current) all = await further(server, id, all)
    return all
  }, [server, id])
  const now = useRef(data)
  now.current = data
  reached.current = data?.comments.length ?? 0
  const older = async () => {
    const from = now.current
    if (!from?.comments.length) return
    const all = await further(server, id, from)
    // Not onto a list that ends elsewhere by now: that one asks for itself.
    const last = from.comments.length
    if (now.current?.comments.at(-1)?.id === from.comments[last - 1].id) setData({ ...now.current, comments: [...now.current.comments, ...all.comments.slice(last)], more: all.more })
  }
  return { data, error, reload, older }
}

/** The end of what there is so far: gets more once it is nearly in sight. */
function Older({ load }: { load: () => Promise<void> }) {
  const ref = useRef<HTMLDivElement>(null)
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    if (failed) return
    const o = new IntersectionObserver((e) => {
      if (!e.some((x) => x.isIntersecting)) return
      o.disconnect()
      load().catch((x) => { complain(x); setFailed(true) })
    }, { root: ref.current!.closest('.scroll'), rootMargin: '300px' })
    o.observe(ref.current!)
    return () => o.disconnect()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [failed])
  return <div ref={ref} className="older">{failed ? <Button className="small" onClick={() => setFailed(false)}>Load older comments</Button> : <Loading />}</div>
}

function Comments({ server, id, data, error, reload, older }: { older: () => Promise<void>; server: string; id: string; data: Remarks | null; error: string | null; reload: () => void }) {
  const [text, setText] = useState('')
  const [busy, setBusy] = useState(false)
  const list = useRef<HTMLDivElement>(null) // The newest is at its top.
  if (!data) return <Loading error={error} retry={reload} />
  const send = async () => {
    if (!text.trim() || busy) return
    setBusy(true)
    try { await ask(server, `/api/video/${id}/comments`, { method: 'POST', body: { text } }); setText(''); reload(); list.current?.scrollTo({ top: 0 }) } catch (e) { complain(e) } finally { setBusy(false) }
  }
  const one = (c: Remark): ReactNode => (
    <div key={c.id} className="comment">
      {c.deleted ? <p className="gone">A comment was deleted</p> : (
        <>
          <Avatar server={server} who={c} size={30} />
          <div><p><b>{c.name}</b> <time>{day(c.at)}</time></p><p className="selectable"><Marked marks={bare(c.text ?? '')} /></p></div>
          {c.can_delete && <IconButton icon="trash" size={15} label="Delete comment" onClick={() => ask(server, `/api/comments/${c.id}`, { method: 'DELETE' }).then(reload, complain)} />}
        </>
      )}
      {!!c.replies?.length && <div className="replies">{c.replies.map(one)}</div>}
    </div>
  )
  return (
    <>
      <div ref={list} className="scroll comments">{data.comments.length ? data.comments.map(one) : <Empty icon="chat" title="No comments yet" />}{data.more && <Older key={data.comments.at(-1)?.id} load={older} />}</div>
      <form className="write" onSubmit={(e) => { e.preventDefault(); void send() }}>
        <textarea rows={1} aria-label="Add a comment" placeholder="Add a comment" value={text} maxLength={2000} onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); void send() } }} />
        <IconButton icon="send" label="Comment" className="go" type="submit" disabled={!text.trim() || busy} />
      </form>
    </>
  )
}

type SideTab = 'about' | 'comments' | 'edit'

/** Whether someone can change anything of it, and so gets the tab for that. */
const mayChange = (me: Me | null, mayEdit: boolean, mayDelete: boolean) =>
  mayEdit || mayDelete || can(me, 'manage_tags') || can(me, 'manage_games')

/** Beside a video or image: what it is, what is said of it, and changing it. Those that are there
 *  all stay, so that nothing typed in one is lost by a look at another. */
function Side({ first, about, comments, count, edit }: { first: SideTab; about: ReactNode; comments?: ReactNode; count?: number; edit?: ReactNode }) {
  const theater = useStore((s) => s.theater)
  const [picked, setTab] = useState(first)
  const options = [{ value: 'about' as const, name: 'Details' }, ...(comments ? [{ value: 'comments' as const, name: count ? `Comments (${count})` : 'Comments' }] : []), ...(edit ? [{ value: 'edit' as const, name: 'Edit' }] : [])]
  const tab = options.some((o) => o.value === picked) ? picked : 'about'
  return (
    <aside className="details" hidden={theater}>
      {options.length > 1 ? <Tabs value={tab} onChange={setTab} options={options} /> : <h2>Details</h2>}
      <div className="side-tab" hidden={tab !== 'about'}><div className="scroll about-it">{about}</div></div>
      {comments && <div className="side-tab" hidden={tab !== 'comments'}>{comments}</div>}
      {edit && <div className="side-tab" hidden={tab !== 'edit'}>{edit}</div>}
    </aside>
  )
}

/** Its comments come and go with the server's choice to have any. */
function VideoSide({ server, id, moments, ...rest }: { server: string; id: string; moments: Moments | null; first: SideTab; about: ReactNode; edit?: ReactNode }) {
  const { data, error, reload, older } = useRemarks(server, id)
  // One that starts with a time is a moment of the video too.
  const timed = data?.comments.filter((c) => c.moment != null).map((c) => `${c.id}:${c.text}`).join('\n')
  const before = useRef(timed)
  useEffect(() => {
    if (before.current !== undefined && timed !== before.current) moments?.reload()
    before.current = timed
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [timed])
  const on = !data || data.state === 'on'
  return <Side {...rest} count={data?.total ?? data?.comments.length} comments={on && <Comments server={server} id={id} data={data} error={error} reload={reload} older={older} />} />
}

/** The original first. One this PC can't play (HEVC, say) falls back to the copies there are. */
export const waysOf = ({ video_id: id, extension, info }: Video) => [
  `/_content/video/${id}${extension}`,
  ...(['1080p', '720p', '480p'] as const).filter((q) => info[`has_${q}`]).map((q) => `/_content/derived/${id}/${id}-${q}.mp4`),
]

/** Counts a view once enough of it was seen. */
function useCounted(server: string, { video_id: id, info }: Video) {
  const counted = useRef(false)
  return (at: number) => {
    if (counted.current || at < Math.min(5, info.duration / 2)) return
    counted.current = true
    ask(server, '/api/video/view', { method: 'POST', body: { video_id: id } }).catch(() => {})
  }
}

const Unplayable = () => <div className="player"><Empty icon="video" title="This video can't be played in the app">Open its link in a browser instead.</Empty></div>

/** On its own page, with its moments on the bar. */
function PagePlayer({ server, video, clock, moments }: { server: string; video: Video; clock: Clock; moments: Moments | null }) {
  const ways = waysOf(video)
  const [way, setWay] = useState(0)
  const seen = useCounted(server, video)
  useEffect(() => clock.watch(() => { if (clock.at > 0) seen(clock.at) }), [clock])
  if (way >= ways.length) return <Unplayable />
  const all = moments?.all ?? []
  return (
    <Screen key={way} className="player" src={media(server, ways[way])} poster={thumb(server, { type: 'video', id: video.video_id })} seconds={video.info.duration} clock={clock} speeds onBad={() => setWay(way + 1)}
      onBar={(pct, length) => <Dots all={all} clock={clock} pct={pct} length={length} />}>
      <Caption all={all} clock={clock} />
    </Screen>
  )
}

export function Player({ server, video }: { server: string; video: Video }) {
  const id = video.video_id
  const ways = waysOf(video)
  const [way, setWay] = useState(0)
  const seen = useCounted(server, video)
  if (way >= ways.length) return <Unplayable />
  return (
    <div className="player">
      <video key={way} controls autoPlay controlsList="nodownload noremoteplayback" disablePictureInPicture src={media(server, ways[way])} poster={thumb(server, { type: 'video', id })} onError={() => setWay(way + 1)}
        onTimeUpdate={(e) => seen(e.currentTarget.currentTime)} />
    </div>
  )
}

export function Locked({ server, id, onOpen }: { server: string; id: string; onOpen: () => void }) {
  const [password, setPassword] = useState('')
  const [error, setError] = useState<string | null>(null)
  return (
    <div className="player">
      <form className="locked" onSubmit={(e) => {
        e.preventDefault()
        ask(server, `/api/video/${id}/unlock`, { method: 'POST', body: { password } }).then(onOpen, (e) => setError(failure(e).text))
      }}>
        <Icon name="lock" size={30} /><TextField label="This video needs a password" type="password" autoFocus value={password} error={error} onChange={(e) => setPassword(e.target.value)} />
        <Button look="main" type="submit" disabled={!password}>Unlock</Button>
      </form>
    </div>
  )
}

function AddedBy({ server, who, about, children }: { server: string; who: Uploader; about: string; children?: ReactNode }) {
  return (
    <div className="uploader">
      {who && <button type="button" onClick={() => go({ at: 'profile', username: who.username })}><Avatar server={server} who={who} size={38} /></button>}
      <div><b>{who?.name ?? 'Added from the server'}</b><small>{about}</small></div>{children}
    </div>
  )
}

/** `details`: opened to change those. */
export function VideoDetails({ server, id, details }: { server: string; id: string; details?: boolean }) {
  const { me } = useLive(server)
  const origin = useStore((s) => s.servers.find((x) => x.id === server)?.origin)
  const { data: v, error, reload } = useLoad(async () => {
    const [video, tags] = await Promise.all([ask<Video>(server, `/api/video/details/${id}`), ask<Tag[]>(server, `/api/videos/${id}/tags`).catch(() => null)])
    const game = await ask<OfGame>(server, `/api/videos/${id}/game`).catch(() => null)
    return { ...video, tags: tags ?? video.tags ?? [], game: gameIn(game) }
  }, [server, id])
  const [turn, setTurn] = useState(0)
  const area = useRef<HTMLDivElement>(null)
  const [clock] = useState(newClock)
  const locked = !!v?.info.has_password && !v.info.session_unlocked
  const moments = useMoments(server, id, !!v && !locked)
  const around = useAround(server, 'video', id, [turn, locked])
  if (!v) return <main className="page"><header className="page-head"><IconButton icon="back" label="Back" onClick={back} /></header><Loading error={error} retry={reload} /></main>
  const mayDelete = mineOr(me, v.uploader, 'delete_any', 'delete_own')
  return (
    <>
      <main className="page">
        <header className="page-head"><IconButton icon="back" label="Back" onClick={back} /><h1>{v.info.title}</h1><p /><Actions server={server} kind="video" id={id} file={locked ? null : v} /><Room area={area} ready={!locked} /></header>
        <div ref={area} className="scroll video-page">
          {locked ? <Locked server={server} id={id} onOpen={reload} /> : <PagePlayer server={server} video={v} clock={clock} moments={moments} />}
          <div className="pad">
            <AddedBy server={server} who={v.uploader} about={`${day(v.recorded_at ?? v.created_at)}, ${v.view_count} ${v.view_count === 1 ? 'view' : 'views'}`}>
              {v.can_edit && <Button icon="external" onClick={() => host.openLink(`${origin}/w/${id}`)}>Open on the website</Button>}
            </AddedBy>
          </div>
        </div>
      </main>
      <VideoSide server={server} id={id} moments={moments} first={details ? 'edit' : 'about'}
        about={<>
          {v.info.description && <p className="selectable">{v.info.description}</p>}
          {moments && !locked && <MomentList moments={moments} clock={clock} />}
          <GameLine server={server} around={around} game={v.game} />
          <Chips server={server} tags={v.tags} around={around} />
          <FileFacts video={v} around={around} />
        </>}
        edit={mayChange(me, !!v.can_edit, mayDelete) && <Details key={`${id}/${turn}`} server={server} mayEdit={!!v.can_edit} mayDelete={mayDelete} onSaved={() => { reload(); setTimeout(() => setTurn((t) => t + 1), 600) }}
          item={{ kind: 'video', id, title: v.info.title ?? '', description: v.info.description ?? '', hidden: v.info.private, tags: v.tags, game: v.game, uploader: v.uploader }} />} />
    </>
  )
}

export function ImageDetails({ server, id, details }: { server: string; id: string; details?: boolean }) {
  const { me } = useLive(server)
  const { data: i, error, reload } = useLoad(async () => {
    // The list has the game and the tags with each; the picture's own answer may not.
    const image = await ask<Image>(server, `/api/image/details/${id}`)
    const game = await ask<OfGame>(server, `/api/images/${id}/game`).catch(() => null)
    return { ...image, tags: image.tags ?? [], game: gameIn(game) }
  }, [server, id])
  const [turn, setTurn] = useState(0)
  const area = useRef<HTMLDivElement>(null)
  const around = useAround(server, 'image', id, [turn])
  if (!i) return <main className="page"><header className="page-head"><IconButton icon="back" label="Back" onClick={back} /></header><Loading error={error} retry={reload} /></main>
  const mayEdit = mineOr(me, i.uploader, 'edit_any', 'edit_own')
  const mayDelete = mineOr(me, i.uploader, 'delete_any', 'delete_own')
  return (
    <>
      <main className="page">
        <header className="page-head"><IconButton icon="back" label="Back" onClick={back} /><h1>{i.info.title}</h1><p /><Actions server={server} kind="image" id={id} file={i} /><Room area={area} ready /></header>
        <div ref={area} className={cx('scroll', 'picture-page')} onDoubleClick={() => void document.exitFullscreen().catch(() => {})}><Picture ways={picturesOf(i).map((w) => media(server, w))} alt={i.info.title} /></div>
      </main>
      <Side first={details ? 'edit' : 'about'}
        about={<>
          <AddedBy server={server} who={i.uploader} about={day(i.created_at)} />
          {i.info.description && <p className="selectable">{i.info.description}</p>}
          <ImageFacts image={i} />
          <Palette colors={around.colors} />
          <GameLine server={server} around={around} game={i.game} />
          <Chips server={server} tags={i.tags} around={around} />
        </>}
        edit={mayChange(me, mayEdit, mayDelete) && <Details key={`${id}/${turn}`} server={server} mayEdit={mayEdit} mayDelete={mayDelete} onSaved={() => { reload(); setTimeout(() => setTurn((t) => t + 1), 600) }}
          item={{ kind: 'image', id, title: i.info.title ?? '', description: i.info.description ?? '', hidden: i.info.private, tags: i.tags, game: i.game, uploader: i.uploader }} />} />
    </>
  )
}
