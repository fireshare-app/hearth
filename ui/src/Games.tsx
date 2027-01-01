// The server's games, and what there is of each.
import { useState } from 'react'
import { useGames } from './GamePicker'
import { Icon } from './icons'
import { aboutImage, aboutVideo, narrow, type Sort, SORTS } from './Library'
import { GameArt } from './MediaCard'
import { ImageGrid, VideoGrid } from './MediaGrid'
import { ask, back, go, useLive } from './store'
import type { Game, Image, Video } from './types'
import { Empty, IconButton, Loading, Select, Tabs, useLoad, useStretch } from './ui'

/** Whether to show games at all: they come from SteamGridDB. An older server doesn't say whether it has that, but its games tell. */
export function useHasGames(server: string): boolean {
  const { me } = useLive(server)
  const unsure = !!me && me.steamgriddb === undefined
  const { data } = useLoad(() => (unsure ? ask<Game[]>(server, '/api/games') : Promise.resolve(null)), [server, unsure], unsure ? `${server}/games` : undefined)
  return me?.steamgriddb ?? !!data?.length
}

const many = (n: number | undefined, what: string) => (n ? `${n.toLocaleString()} ${what}${n === 1 ? '' : 's'}` : '')

/** `by` is whose profile they are on, to go back to. */
export function GameGrid({ server, games, by }: { server: string; games: Game[]; by?: string }) {
  const { count, end } = useStretch(games.length, [games])
  return (
    <>
      <div className="grid">
        {games.slice(0, count).map((g) => {
          const has = [many(g.video_count, 'video'), many(g.image_count, 'image')].filter(Boolean).join(', ')
          return (
            <button key={g.steamgriddb_id} type="button" className="game-card" title={g.name} onClick={() => go({ at: 'game', id: g.steamgriddb_id, by })}>
              <GameArt server={server} game={g} />{has && <small>{has}</small>}
            </button>
          )
        })}
      </div>
      {end}
    </>
  )
}

export function Games({ server }: { server: string }) {
  const { data, error, reload } = useGames(server)
  const [find, setFind] = useState('')
  const shown = data?.filter((g) => g.name.toLowerCase().includes(find.trim().toLowerCase())).sort((a, b) => a.name.localeCompare(b.name))
  return (
    <main className="page">
      <header className="page-head">
        <h1>Games</h1><p />
        <span className="search"><Icon name="search" size={16} /><input aria-label="Find a game" placeholder="Find a game" value={find} onChange={(e) => setFind(e.target.value)} /></span>
      </header>
      <div className="scroll pad">
        {!shown ? <Loading error={error} retry={reload} /> : shown.length ? <GameGrid server={server} games={shown} />
          : <Empty icon="pad" title={data?.length ? 'Nothing matches' : 'No games yet'}>{!data?.length && 'A game shows up here once a video or image has it.'}</Empty>}
      </div>
    </main>
  )
}

export function GamePage({ server, id }: { server: string; id: number }) {
  const at = `/api/games/${id}`
  const game = useGames(server).data?.find((g) => g.steamgriddb_id === id)
  const videos = useLoad(() => ask<Video[]>(server, `${at}/videos`).then((all) => all.filter((v) => v.available)), [server, id], `${server}${at}/videos`)
  const images = useLoad(() => ask<Image[]>(server, `${at}/images`), [server, id], `${server}${at}/images`)
  const [picked, setPicked] = useState<'videos' | 'images' | null>(null)
  const [find, setFind] = useState('')
  const [sort, setSort] = useState<Sort>('new')
  // One with nothing but pictures opens on those.
  const tab = picked ?? (videos.data?.length === 0 && images.data?.length ? 'images' : 'videos')
  const list = tab === 'videos' ? videos : images
  const named = (name: string, all: unknown[] | null) => (all ? `${name} (${all.length})` : name)
  const shownVideos = narrow(videos.data ?? [], aboutVideo, find, '', sort)
  const shownImages = narrow(images.data ?? [], aboutImage, find, '', sort)
  return (
    <main className="page">
      <header className="page-head">
        <IconButton icon="back" label="Back" onClick={back} /><h1>{game?.name ?? 'Game'}</h1><p />
        <span className="search"><Icon name="search" size={16} /><input aria-label="Find" placeholder="Title or #tag" value={find} onChange={(e) => setFind(e.target.value)} /></span>
        <Select label="Order" value={sort} onChange={setSort} options={SORTS} />
      </header>
      <div className="scroll">
        <div className="banner low">{game && <GameArt server={server} game={game} />}</div>
        <div className="pad game-page">
          <Tabs value={tab} onChange={setPicked} options={[{ value: 'videos', name: named('Videos', videos.data) }, { value: 'images', name: named('Images', images.data) }]} />
          {!list.data ? <Loading error={list.error} retry={list.reload} />
            : !(tab === 'videos' ? shownVideos : shownImages).length ? <Empty icon={tab === 'videos' ? 'video' : 'image'} title={list.data.length ? 'Nothing matches' : `No ${tab} yet`} />
              : tab === 'videos' ? <VideoGrid server={server} videos={shownVideos} games={game && [game]} /> : <ImageGrid server={server} images={shownImages} />}
        </div>
      </div>
    </main>
  )
}
