import { useState } from 'react'
import { media } from './bridge'
import { EditProfile } from './EditProfile'
import { ImageGrid, useGames, VideoGrid } from './Library'
import { ask } from './store'
import type { Image, Profile, Video } from './types'
import { Avatar, Button, Empty, Loading, pathOf, Tabs, useLoad } from './ui'

export function ProfilePage({ server, username }: { server: string; username: string }) {
  const [tab, setTab] = useState<'videos' | 'images'>('videos')
  const [editing, setEditing] = useState(false)
  const at = `/api/users/${username}`
  const { data: p, error, reload } = useLoad(() => ask<Profile>(server, `${at}/profile`), [server, username], `${server}${at}`)
  const videos = useLoad(() => ask<{ videos: Video[] }>(server, `${at}/videos`).then((r) => r.videos), [server, username], `${server}${at}/videos`)
  const images = useLoad(() => ask<{ images: Image[] }>(server, `${at}/images`).then((r) => r.images), [server, username], `${server}${at}/images`)
  const games = useGames(server)
  if (!p) return <main className="page"><Loading error={error} retry={reload} /></main>
  const list = tab === 'videos' ? videos : images
  return (
    <main className="page">
      <div className="scroll">
        <div className="banner">{p.banner_url && <img src={media(server, pathOf(p.banner_url))} alt="" />}</div>
        <div className="pad profile">
          <div className="who">
            <Avatar server={server} who={p} size={108} />
            <div><h1>{p.name}</h1><p>@{p.username}</p></div>
            {p.is_self && <Button icon="pencil" onClick={() => setEditing(true)}>Edit profile</Button>}
          </div>
          <div className="bio"><p className="selectable">{p.bio}</p><dl>{([['videos', p.stats.videos], ['images', p.stats.images], ['views', p.stats.total_views]] as const).map(([k, n]) => <div key={k}><dt>{n.toLocaleString()}</dt><dd>{k}</dd></div>)}</dl></div>
          <Tabs value={tab} onChange={setTab} options={[{ value: 'videos', name: 'Videos' }, { value: 'images', name: 'Images' }]} />
          {!list.data ? <Loading error={list.error} retry={list.reload} /> : !list.data.length ? <Empty icon={tab === 'videos' ? 'video' : 'image'} title={`No ${tab} yet`} />
            : tab === 'videos' ? <VideoGrid server={server} videos={videos.data!} games={games} /> : <ImageGrid server={server} images={images.data!} />}
        </div>
      </div>
      {editing && <EditProfile server={server} username={p.username} onClose={() => { setEditing(false); reload() }} />}
    </main>
  )
}
