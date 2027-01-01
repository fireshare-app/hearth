import { useState } from 'react'
import { WriteTo } from './Talks'
import { media } from './bridge'
import { EditProfile } from './EditProfile'
import { GameGrid, useHasGames } from './Games'
import { useGames } from './GamePicker'
import { ImageGrid, VideoGrid } from './MediaGrid'
import { ask, type ProfileTab } from './store'
import type { Game, Image, Profile, Video } from './types'
import { Avatar, Button, Empty, Loading, pathOf, Tabs, useLoad } from './ui'

export function ProfilePage({ server, username, first = 'videos' }: { server: string; username: string; first?: ProfileTab }) {
  const [picked, setTab] = useState(first)
  const hasGames = useHasGames(server)
  const tab = picked === 'games' && !hasGames ? 'videos' : picked
  const [editing, setEditing] = useState(false)
  const at = `/api/users/${username}`
  const { data: p, error, reload } = useLoad(() => ask<Profile>(server, `${at}/profile`), [server, username], `${server}${at}`)
  const videos = useLoad(() => ask<{ videos: Video[] }>(server, `${at}/videos`).then((r) => r.videos), [server, username], `${server}${at}/videos`)
  const images = useLoad(() => ask<{ images: Image[] }>(server, `${at}/images`).then((r) => r.images), [server, username], `${server}${at}/images`)
  const played = useLoad(() => (hasGames ? ask<Game[]>(server, `${at}/games`) : Promise.resolve(null)), [server, username, hasGames], hasGames ? `${server}${at}/games` : undefined)
  const games = useGames(server).data
  if (!p) return <main className="page"><Loading error={error} retry={reload} /></main>
  const list = { videos, images, games: played }[tab]
  return (
    <main className="page">
      <div className="scroll">
        <div className="banner">{p.banner_url && <img src={media(server, pathOf(p.banner_url))} alt="" />}</div>
        <div className="pad profile">
          <div className="who">
            <Avatar server={server} who={p} size={108} play />
            <div><h1>{p.name}</h1><p>@{p.username}</p></div>
            {p.is_self ? <Button icon="pencil" onClick={() => setEditing(true)}>Edit profile</Button> : <WriteTo server={server} username={p.username} />}
          </div>
          <div className="bio"><p className="selectable">{p.bio}</p><dl>{([['videos', p.stats.videos], ['images', p.stats.images], ...(hasGames ? [['games', p.stats.games ?? 0]] as const : []), ['views', p.stats.total_views]] as const).map(([k, n]) => <div key={k}><dt>{n.toLocaleString()}</dt><dd>{k}</dd></div>)}</dl></div>
          <Tabs value={tab} onChange={setTab} options={[{ value: 'videos', name: 'Videos' }, { value: 'images', name: 'Images' }, ...(hasGames ? [{ value: 'games', name: 'Games' } as const] : [])]} />
          {!list.data ? <Loading error={list.error} retry={list.reload} /> : !list.data.length ? <Empty icon={{ videos: 'video', images: 'image', games: 'pad' }[tab]} title={`No ${tab} yet`} />
            : tab === 'videos' ? <VideoGrid server={server} videos={videos.data!} games={games} by={false} /> : tab === 'images' ? <ImageGrid server={server} images={images.data!} by={false} /> : <GameGrid server={server} games={played.data!} by={p.username} />}
        </div>
      </div>
      {editing && <EditProfile server={server} username={p.username} onClose={() => { setEditing(false); reload() }} />}
    </main>
  )
}
