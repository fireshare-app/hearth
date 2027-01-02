import { type PointerEvent, useEffect, useState } from 'react'
import { whyApart } from '../voice/ways'
import { MAC } from './bridge'
import { Icon } from './icons'
import { usePersonMenu } from './PersonMenu'
import { PinsButton, useShown } from './Pins'
import { RoomDialog } from './Sidebar'
import { SharePicker } from './SharePicker'
import { toggleFull } from './Stage'
import { can, get, isUnread, saveSettings, useLive, useStore } from './store'
import { Composer, MessageList } from './TextRoom'
import { Avatar, Button, cx, Empty, IconButton } from './ui'
import { deafen, goWatch, join, leave, mute, popOutScreen, stopSharing, unwatch, useVoice } from './voice'

/** `over` a screen that fills this one, where there is no choosing what to share. */
export function Controls({ server, over }: { server: string; over?: boolean }) {
  const v = useVoice()
  const { me } = useLive(server)
  const [picking, setPicking] = useState(false)
  return (
    <>
    <div className="controls">
      <IconButton icon={v.muted ? 'micOff' : 'mic'} size={22} label={v.muted ? 'Unmute' : 'Mute'} className={cx(v.muted && 'off')} onClick={() => mute()} />
      <IconButton icon={v.deaf ? 'deaf' : 'headphones'} size={22} label={v.deaf ? 'Hear again' : 'Stop hearing others'} className={cx(v.deaf && 'off')} onClick={() => deafen()} />
      {can(me, 'share_screen') && !MAC && (!over || v.sharing) && <IconButton icon="share" size={22} label={v.sharing ? 'Stop sharing' : 'Share your screen'} className={cx(v.sharing && 'on')} disabled={v.state !== 'on'} onClick={() => (v.sharing ? void stopSharing() : setPicking(true))} />}
      <IconButton icon="hangup" size={24} label="Leave voice" className="hangup" onClick={() => void leave()} />
    </div>
    {picking && <SharePicker onClose={() => setPicking(false)} />}
    </>
  )
}

const NARROW = 240
const WIDE = 640
/** What the servers, the sidebar and the room itself need. As in style.css. */
const REST = 700

/** The chat's left edge, to drag or to move with the arrow keys. */
function Edge({ width, onWidth, onDone }: { width: number; onWidth: (w: number) => void; onDone: (w: number) => void }) {
  const fit = (w: number) => Math.round(Math.max(Math.min(w, WIDE, innerWidth - REST), NARROW))
  const at = (e: PointerEvent) => fit(e.currentTarget.parentElement!.getBoundingClientRect().right - e.clientX)
  return (
    <div className="edge" role="separator" aria-orientation="vertical" aria-label="Width of the chat" aria-valuemin={NARROW} aria-valuemax={WIDE} aria-valuenow={width} tabIndex={0}
      onPointerDown={(e) => { if (e.button === 0) { e.preventDefault(); e.currentTarget.setPointerCapture(e.pointerId) } }}
      onPointerMove={(e) => { if (e.currentTarget.hasPointerCapture(e.pointerId)) onWidth(at(e)) }}
      onPointerUp={(e) => { if (e.currentTarget.hasPointerCapture(e.pointerId)) onDone(at(e)) }}
      onDoubleClick={() => { onWidth(300); onDone(300) }}
      onKeyDown={(e) => {
        const by = { ArrowLeft: 20, ArrowRight: -20 }[e.key]
        if (by) { e.preventDefault(); onWidth(fit(width + by)); onDone(fit(width + by)) }
      }} />
  )
}

function SideChat({ server, room, name }: { server: string; room: number; name: string }) {
  const [width, setWidth] = useState(get().settings.chat_width ?? 300)
  const [shown, show] = useShown(server, room)
  return (
    <aside className="side-chat" style={{ width }}>
      <Edge width={width} onWidth={setWidth} onDone={(chat_width) => void saveSettings({ chat_width })} />
      <header><h2>Room chat</h2><PinsButton server={server} room={room} name={name} onShow={show} /></header>
      <MessageList server={server} room={room} small shown={shown} onShow={show} />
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
  // The sidebar's chat button shows it again when it was hidden here.
  const page = useStore((s) => s.page)
  useEffect(() => { if (page.at === 'voice' && page.chat) setChat(true) }, [page])
  const room = live.rooms.find((r) => r.id === id)
  const people = live.voice[id] ?? []
  const joins = can(live.me, 'use_voice')
  const here = v.server === server && v.room === id && v.state !== 'off'
  if (!room) return <main className="page"><Empty icon="speaker" title="That room is gone" /></main>
  const nameOf = (user: number) => live.people.find((p) => p.id === user)?.name ?? 'Someone'
  const chatButton = <IconButton icon="chat" label={chat ? 'Hide chat' : 'Show chat'} className={cx((chat || isUnread(live, id)) && 'blue')} onClick={() => setChat(!chat)} />
  const faceOf = (user: number) => live.people.find((p) => p.id === user) ?? { name: 'Someone' }

  if (here && v.watching) {
    const { user, state, height } = v.watching
    const own = user === live.me?.id
    const count = people.filter((p) => p.watching && !(own && p.user === user)).length
    const seen = own ? (count ? `${count} watching` : 'nobody watching yet') : `${count || 1} watching`
    return (
      <>
      <main className="page watch">
        <header className="page-head">
          <IconButton icon="back" label="Back to the room" onClick={unwatch} />
          <Avatar server={server} who={faceOf(user)} size={32} />
          <div><h1>{own ? 'Your stream' : `${nameOf(user)} is sharing`}</h1><p>{state === 'playing' ? [height && `${height}p`, seen].filter(Boolean).join(', ') : state === 'waiting' ? 'Connecting…' : 'Reconnecting…'}</p></div>
          {chatButton}
          <IconButton icon="popout" label="Open in its own window" onClick={() => void popOutScreen(user)} />
          <IconButton icon="full" label="Full screen" onClick={toggleFull} />
        </header>
        <div id="watch-spot">{state === 'waiting' && <div className="loading" />}</div>
        <Controls server={server} />
      </main>
      {chat && <SideChat server={server} room={id} name={room.name} />}
      </>
    )
  }
  return (
    <>
    <main className="page voice">
      <header className="page-head">
        <Icon name="speaker" /><h1>{room.name}</h1>
        {live.routes.voice !== 'server' ? <p title="Voice and shared screens go straight between your PCs here, and not through the server.">People here can see your IP address</p>
          : <p title="Shared screens go straight between your PCs here. Who shares and who watches can see each other's IP address.">{live.routes.share !== 'server' && 'Sharing and watching show your IP address'}</p>}
        {here && v.state === 'on' && <span className={cx('line', (v.over === 'tcp' || v.apart.length > 0) && 'poor')} title={v.apart.length ? `${v.apart.map(nameOf).join(', ')}: ${whyApart(v.byServer)}` : v.over === 'tcp' ? 'Voice goes over TCP, because UDP port 7882 can\'t be reached. It may stutter.' : undefined}><Icon name="signal" size={16} /><span>{v.apart.length ? 'Not everyone hears you' : v.over === 'tcp' ? 'Slow route' : live.routes.voice === 'direct' || v.byServer === false ? 'Direct' : live.says && v.byServer === null ? (v.ms == null ? 'Connecting…' : 'Direct') : 'Good connection'}{v.ms != null && ','}</span>{v.ms != null && `${v.ms} ms`}</span>}
        {can(live.me, 'manage_rooms') && <IconButton icon="gear" label="Room settings" onClick={() => setEditing(true)} />}
        {chatButton}
      </header>
      {people.length > 0 ? (
        <div className={cx('tiles', `n${Math.min(people.length, 10)}`)}>
          {people.map((p) => {
            const me = p.user === live.me?.id
            return (
              <div key={p.user} {...on(p.user)} className={cx('tile', here && v.speaking.includes(p.user) && 'speaking', p.sharing && 'sharing')}>
                <Avatar server={server} who={faceOf(p.user)} size={people.length > 4 ? 84 : 112} />
                {p.sharing && joins && <IconButton icon="eye" size={22} className="watch-button" label={me ? 'View your stream' : `Watch ${nameOf(p.user)}'s stream`} onClick={() => goWatch(server, id, p.user)} />}
                {p.sharing && <b className="live">LIVE</b>}
                {me && v.sharing && <p className="yours" title={v.sharing.encoder && `Encoded by ${v.sharing.encoder}`}>{v.sharing.state === 'live' ? [`${v.sharing.height}p`, v.sharing.kbps && `${(v.sharing.kbps / 1000).toFixed(1)} Mbps`].filter(Boolean).join(', ') : 'Starting to share…'}</p>}
                <span className="tag">{nameOf(p.user)}{p.muted && <Icon name="micOff" size={16} />}{here && v.apart.includes(p.user) && <span title={whyApart(v.byServer)}><Icon name="warn" size={16} /></span>}</span>
              </div>
            )
          })}
        </div>
      ) : <Empty icon="speaker" title={here ? 'Joining…' : 'Nobody is here'}>{!here && joins && 'Join, and your friends see you\'re in.'}</Empty>}
      {here ? <Controls server={server} /> : <div className="controls">{joins ? <Button look="main" icon="speaker" onClick={() => void join(server, id)}>Join voice</Button> : <p>You can't join voice here.</p>}</div>}
      {menu}
      {editing && <RoomDialog server={server} room={room} kind="voice" onClose={() => setEditing(false)} />}
    </main>
    {chat && <SideChat server={server} room={id} name={room.name} />}
    </>
  )
}
