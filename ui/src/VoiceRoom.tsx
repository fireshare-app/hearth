import { useEffect, useState } from 'react'
import { Icon } from './icons'
import { usePersonMenu } from './PersonMenu'
import { RoomDialog } from './Sidebar'
import { SharePicker } from './SharePicker'
import { can, isUnread, useLive, useStore } from './store'
import { Composer, MessageList } from './TextRoom'
import { Avatar, Button, cx, Empty, IconButton } from './ui'
import { deafen, join, leave, mute, setWatchVolume, stopSharing, unwatch, useVoice, watch } from './voice'

function Controls({ server }: { server: string }) {
  const v = useVoice()
  const { me } = useLive(server)
  const [picking, setPicking] = useState(false)
  return (
    <div className="controls">
      <IconButton icon={v.muted ? 'micOff' : 'mic'} size={22} label={v.muted ? 'Unmute' : 'Mute'} className={cx(v.muted && 'off')} onClick={() => mute()} />
      <IconButton icon={v.deaf ? 'deaf' : 'headphones'} size={22} label={v.deaf ? 'Hear again' : 'Stop hearing others'} className={cx(v.deaf && 'off')} onClick={() => deafen()} />
      {can(me, 'share_screen') && <IconButton icon="share" size={22} label={v.sharing ? 'Stop sharing' : 'Share your screen'} className={cx(v.sharing && 'on')} disabled={v.state !== 'on'} onClick={() => (v.sharing ? void stopSharing() : setPicking(true))} />}
      <IconButton icon="hangup" size={24} label="Leave voice" className="hangup" onClick={() => void leave()} />
      {picking && <SharePicker onClose={() => setPicking(false)} />}
    </div>
  )
}

function SideChat({ server, room, name }: { server: string; room: number; name: string }) {
  return (
    <aside className="side-chat">
      <header><h2>Room chat</h2></header>
      <MessageList server={server} room={room} small />
      <Composer server={server} room={room} name={name} />
    </aside>
  )
}

export function VoiceRoom({ server, room: id }: { server: string; room: number }) {
  const live = useLive(server)
  const v = useVoice()
  const { on, menu } = usePersonMenu(server, id)
  const [editing, setEditing] = useState(false)
  const [chat, setChat] = useState(true)
  // Files for the room are asked about in its chat.
  const files = useStore((s) => s.sending.some((x) => x.inRoom && x.server === server && x.postTo === id && x.state === 'draft'))
  useEffect(() => { if (files) setChat(true) }, [files])
  const room = live.rooms.find((r) => r.id === id)
  const people = live.voice[id] ?? []
  const here = v.server === server && v.room === id && v.state !== 'off'
  if (!room) return <main className="page"><Empty icon="speaker" title="That room is gone" /></main>
  const nameOf = (user: number) => live.people.find((p) => p.id === user)?.name ?? 'Someone'
  const chatButton = <IconButton icon="chat" label={chat ? 'Hide chat' : 'Show chat'} className={cx((chat || isUnread(live, id)) && 'blue')} onClick={() => setChat(!chat)} />
  const faceOf = (user: number) => live.people.find((p) => p.id === user) ?? { name: 'Someone' }

  if (here && v.watching) {
    const { user, state, height } = v.watching
    const count = people.filter((p) => p.watching).length
    return (
      <>
      <main className="page watch">
        <header className="page-head">
          <IconButton icon="back" label="Back to the room" onClick={unwatch} />
          <Avatar server={server} who={faceOf(user)} size={34} />
          <div><h1>{nameOf(user)} is sharing</h1><p>{state === 'playing' ? [height && `${height}p`, `${count || 1} watching`].filter(Boolean).join(', ') : state === 'waiting' ? 'Connecting…' : 'Reconnecting…'}</p></div>
          {chatButton}
          <IconButton icon="full" label="Full screen" onClick={() => void document.getElementById('voice-frame')?.requestFullscreen()} />
        </header>
        <div id="watch-spot">{state === 'waiting' && <div className="loading" />}</div>
        <div className="below">
          <label className="slider"><Icon name="speaker" />Shared sound<input type="range" min={0} max={1} step={0.05} value={v.watchVolume} onChange={(e) => setWatchVolume(+e.target.value)} /></label>
          <div className="faces">{people.map((p) => <span key={p.user} {...on(p.user)} className={cx('chip', v.speaking.includes(p.user) && 'speaking')}><Avatar server={server} who={faceOf(p.user)} size={24} />{nameOf(p.user)}{p.muted && <Icon name="micOff" size={14} />}</span>)}</div>
          <Controls server={server} />
        </div>
        {menu}
      </main>
      {chat && <SideChat server={server} room={id} name={room.name} />}
      </>
    )
  }
  return (
    <>
    <main className="page voice">
      <header className="page-head">
        <Icon name="speaker" /><h1>{room.name}</h1><p />
        {here && v.state === 'on' && <span className={cx('line', v.over === 'tcp' && 'poor')} title={v.over === 'tcp' ? 'Voice goes over TCP, because UDP port 7882 can\'t be reached. It may stutter.' : undefined}><Icon name="signal" size={16} />{v.over === 'tcp' ? 'Slow route' : 'Good connection'}{v.ms != null && `, ${v.ms} ms`}</span>}
        {can(live.me, 'manage_rooms') && <IconButton icon="gear" label="Room settings" onClick={() => setEditing(true)} />}
        {chatButton}
      </header>
      {people.length > 0 ? (
        <div className={cx('tiles', `n${Math.min(people.length, 10)}`)}>
          {people.map((p) => {
            const me = p.user === live.me?.id
            return (
              <div key={p.user} {...on(p.user)} className={cx('tile', here && v.speaking.includes(p.user) && 'speaking')}>
                <Avatar server={server} who={faceOf(p.user)} size={96} />
                {p.sharing && <b className="live">LIVE</b>}
                {p.sharing && !me && here && v.state === 'on' && <Button look="main" icon="eye" className="watch-button" onClick={() => void watch(p.user)}>Watch</Button>}
                {me && v.sharing && <p className="yours">{v.sharing.state === 'live' ? `You're sharing in ${v.sharing.height}p${v.sharing.kbps ? `, ${(v.sharing.kbps / 1000).toFixed(1)} Mbps` : ''}${v.sharing.encoder ? `, encoded by ${v.sharing.encoder}` : ''}` : 'Starting to share…'}</p>}
                <span className="tag">{nameOf(p.user)}{p.muted && <Icon name="micOff" size={15} />}</span>
              </div>
            )
          })}
        </div>
      ) : <Empty icon="speaker" title={here ? 'Joining…' : 'Nobody is here'}>{!here && 'Join, and your friends see you\'re in.'}</Empty>}
      {here ? <Controls server={server} /> : <div className="controls"><Button look="main" icon="speaker" onClick={() => void join(server, id)}>Join voice</Button></div>}
      {menu}
      {editing && <RoomDialog server={server} room={room} kind="voice" onClose={() => setEditing(false)} />}
    </main>
    {chat && <SideChat server={server} room={id} name={room.name} />}
    </>
  )
}
