import { type ButtonHTMLAttributes, type KeyboardEvent, type ReactNode, useRef, useState } from 'react'
import { RecordingDock } from './CapturePages'
import { host, LINUX, MAC } from './bridge'
import { openCapture, useCapture } from './capture'
import { EditProfile } from './EditProfile'
import { useHasGames } from './Games'
import { Icon } from './icons'
import { InviteDialog } from './Invite'
import { markOf, noticesOf } from './notices'
import { ask, can, go, has, isUnread, liveOf, mentionsIn, open, openInbox, openPrefs, type Page, set, setLive, tell, useLive, useStore } from './store'
import { usePersonMenu } from './PersonMenu'
import { lastTalk, unreadOf, usePrivate, waitingPCs } from './private'
import { roomTrouble } from './rooms'
import { DeleteRoom, useRoomTools } from './RoomTools'
import { useServerMenu } from './ServerMenu'
import { SharePicker } from './SharePicker'
import type { InVoice, Room, Server, Status } from './types'
import { useUpdate } from './updates'
import { Avatar, Button, ContextMenu, cx, IconButton, Modal, ServerIcon, TextField } from './ui'
import { deafen, goWatch, join, leave, mute, showVoice, stopSharing, useVoice } from './voice'

export function Rail() {
  const servers = useStore((s) => s.servers)
  const now = useStore((s) => (s.adding || s.capture || s.prefs || s.inbox ? null : s.server))
  const capture = useStore((s) => !!s.capture && !s.adding)
  const prefs = useStore((s) => !!s.prefs && !s.adding)
  const inbox = useStore((s) => !!s.inbox && !s.adding)
  const posts = usePrivate((s) => s.posts)
  const written = unreadOf(posts)
  const asks = Object.values(posts).some((p) => waitingPCs(p).length)
  const newer = useUpdate().update?.new
  const home = useStore((s) => s.settings.home_server)
  const recording = useCapture((c) => !!c.now?.live?.file)
  const live = useStore((s) => s.live)
  const kept = useStore((s) => s.settings.notices)
  const { on, menu } = useServerMenu()
  return (
    <><nav className="rail" aria-label="Capture, servers and settings">
      {servers.length > 0 && !LINUX && !MAC && <><button type="button" className="capture" title="Game capture" aria-label={recording ? 'Game capture, recording' : 'Game capture'} aria-current={capture} onClick={() => openCapture()}><Icon name="camera" size={24} />{recording && <b>REC</b>}</button>
      {!Object.keys(posts).length && <hr />}</>}
      {Object.keys(posts).length > 0 && <><button type="button" className="capture" title="Private messages" aria-label={`Private messages${written ? `, ${written} unread` : asks ? ', a PC waits to be approved' : ''}`} aria-current={inbox} onClick={() => openInbox(...lastTalk(posts))}><Icon name="chat" size={24} />{written > 0 ? <em>{written > 99 ? '99+' : written}</em> : asks && <em className="asks">!</em>}</button>
      <hr /></>}
      {servers.map((s) => {
        const l = live[s.id]
        const unread = !!l && l.rooms.some((r) => isUnread(l, r.id))
        const named = l ? mentionsIn(l) : 0
        const notices = noticesOf(kept, s.id)
        const mark = s.id !== now && markOf(notices, unread, named)
        const is = (s.id === home ? ', your home server' : '') + (notices.muted ? ', muted' : '')
        return (
          <button key={s.id} type="button" title={s.name + is + (s.waiting ? ', waiting for approval' : '') + (l?.unfit ? ', needs an update' : '')} aria-label={s.name + is + (named ? `, mentions you ${named === 1 ? 'once' : `${named} times`}` : unread && !notices.muted ? ', unread messages' : '') + (s.waiting ? ', waiting for approval' : '') + (l?.unfit ? ', needs an update' : '')} aria-current={s.id === now} onClick={() => open(s.id)} {...on(s.id)} className={cx((!s.signed_in || l?.unfit) && 'out', notices.muted && 'hushed')}>
            <ServerIcon name={s.name} picture={s.picture} />{s.id === home && <span className="home"><Icon name="home" size={14} /></span>}{notices.muted && <span className="bell"><Icon name="bellOff" size={14} /></span>}{mark && (mark.count ? <em className={cx(mark.quiet && 'quiet')}>{mark.count > 99 ? '99+' : mark.count}</em> : <i className={cx(mark.quiet && 'quiet')} />)}
          </button>
        )
      })}
      <button type="button" className="add" aria-label="Add a server" title="Add a server" onClick={() => set({ adding: { text: '' } })}><Icon name="plus" size={20} /></button>
      <div className="cog"><button type="button" title="App settings" aria-label={newer ? 'App settings, there\'s a newer version' : 'App settings'} aria-current={prefs} onClick={() => openPrefs()}><Icon name="gear" size={23} />{newer && <i />}</button></div>
    </nav>{menu}</>
  )
}

/** What is unread in a room: how often it mentions one, or only that there is something. */
function Unread({ server, room }: { server: string; room: number }) {
  const live = useLive(server)
  const named = mentionsIn(live, room)
  if (named) return <em className="named" aria-label={`Mentions you ${named === 1 ? 'once' : `${named} times`}`}>{named > 99 ? '99+' : named}</em>
  return isUnread(live, room) && <i className="dot" aria-label="Unread" />
}

function Item({ page, icon, name, badge, strong, count, ...rest }: { page: Page; icon: string; name: string; badge?: ReactNode; strong?: boolean; count?: string } & ButtonHTMLAttributes<HTMLButtonElement>) {
  const at = useStore((s) => s.page)
  const here = at.at === page.at && ('room' in page ? 'room' in at && at.room === page.room : true)
  return (
    <button type="button" className={cx('item', here && 'here', strong && 'strong')} aria-current={here || undefined} onClick={() => go(page)} {...rest}>
      <Icon name={icon} size={18} /><span>{name}</span>{badge}{count && <small>{count}</small>}
    </button>
  )
}

function PersonInVoice({ server, room, person }: { server: string; room: number; person: InVoice }) {
  const live = useLive(server)
  const v = useVoice()
  const { on, menu } = usePersonMenu(server, room)
  const who = live.people.find((p) => p.id === person.user)
  const here = v.server === server && v.room === room
  const name = who?.name ?? 'Someone'
  return (
    <>
      <div className={cx('voice-person', person.sharing && 'sharing')} {...on(person.user)}
        {...(person.sharing && can(live.me, 'use_voice') && {
          title: person.user === live.me?.id ? 'View your stream' : `Watch ${name}'s stream`,
          onClick: () => goWatch(server, room, person.user),
          onKeyDown: (e: KeyboardEvent) => { if (e.key === 'Enter') goWatch(server, room, person.user) },
        })}>
        <Avatar server={server} who={who ?? { name }} size={22} speaking={here && v.speaking.includes(person.user)} />
        <span>{name}</span>
        {person.muted && <Icon name="micOff" size={15} />}
        {person.sharing && <b className="live">LIVE</b>}
      </div>
      {menu}
    </>
  )
}

function VoiceItem({ server, room, look, on }: { server: string; room: Room; look?: string; on: ButtonHTMLAttributes<HTMLButtonElement> }) {
  const live = useLive(server)
  const at = useStore((s) => s.page)
  const people = live.voice[room.id] ?? []
  const here = at.at === 'voice' && at.room === room.id
  return (
    <div data-room={room.id} className={look}>
      <div className="voice-room">
        <button type="button" {...on} className={cx('item', here && 'here')} aria-current={here || undefined} onClick={() => { go({ at: 'voice', room: room.id }); if (can(live.me, 'use_voice')) void join(server, room.id) }}>
          <Icon name="speaker" size={18} /><span>{room.name}</span><Unread server={server} room={room.id} />{people.length > 0 && <small>{people.length}/{room.people_limit}</small>}
        </button>
        <IconButton icon="chat" size={17} label={`Open the chat of ${room.name}`} title="Open chat" onContextMenu={on.onContextMenu} onClick={() => go({ at: 'voice', room: room.id, chat: true })} />
      </div>
      {people.map((p) => <PersonInVoice key={p.user} server={server} room={room.id} person={p} />)}
    </div>
  )
}

export function VoicePanel() {
  const v = useVoice()
  const room = useStore((s) => liveOf(s, v.server).rooms.find((r) => r.id === v.room)?.name)
  const mayShare = useStore((s) => !MAC && can(liveOf(s, v.server).me, 'share_screen'))
  const [sharing, setSharing] = useState(false)
  if (v.state === 'off') return null
  return (
    <div className="voice-panel">
      <button type="button" className="where" onClick={showVoice}>
        <b className={cx(v.state !== 'on' && 'waiting')}><Icon name="signal" size={15} />{v.state === 'on' ? 'Voice on' : v.state === 'joining' ? 'Joining…' : 'Reconnecting…'}</b>
        <small>{room}{v.ms != null && `, ${v.ms} ms`}</small>
      </button>
      {mayShare && <IconButton icon="share" label={v.sharing ? 'Stop sharing' : 'Share your screen'} className={cx(v.sharing && 'on')} disabled={v.state !== 'on'} onClick={() => (v.sharing ? void stopSharing() : setSharing(true))} />}
      <IconButton icon="hangup" label="Leave voice" className="red" onClick={() => void leave()} />
      {sharing && <SharePicker onClose={() => setSharing(false)} />}
    </div>
  )
}

export function RoomDialog({ server, room, kind, onClose }: { server: string; room?: Room; kind: 'text' | 'voice'; onClose: () => void }) {
  const [name, setName] = useState(room?.name ?? '')
  const [topic, setTopic] = useState(room?.topic ?? '')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [deleting, setDeleting] = useState(false)
  const save = async () => {
    setBusy(true)
    try {
      await ask(server, room ? `/api/rooms/${room.id}` : '/api/rooms', { method: room ? 'PUT' : 'POST', body: { name, topic, ...(room ? {} : { kind }) } })
      onClose()
    } catch (e) { setError((e as { text: string }).text) } finally { setBusy(false) }
  }
  if (deleting && room) {
    return <DeleteRoom server={server} room={room} onClose={onClose} />
  }
  return (
    <Modal title={room ? 'Room settings' : kind === 'text' ? 'New text room' : 'New voice room'} onClose={onClose}>
      <form className="stack" onSubmit={(e) => { e.preventDefault(); void save() }}>
        <TextField label="Name" data-first maxLength={48} value={name} error={error} onChange={(e) => setName(e.target.value)} />
        {kind === 'text' && <TextField label="Topic" maxLength={200} value={topic} onChange={(e) => setTopic(e.target.value)} />}
        <footer>{room && <Button look="danger" onClick={() => setDeleting(true)}>Delete room</Button>}<Button look="main" type="submit" busy={busy} disabled={!name.trim()}>{room ? 'Save' : 'Create room'}</Button></footer>
      </form>
    </Modal>
  )
}

const STATUSES: { value: Status; name: string; about: string; dot: 'online' | 'away' | 'hidden' }[] = [
  { value: 'online', name: 'Online', about: '', dot: 'online' },
  { value: 'away', name: 'Away', about: '', dot: 'away' },
  { value: 'invisible', name: 'Appear offline', about: 'Voice rooms still show you', dot: 'hidden' },
]

/** Who one is here, and with a click what that shows and can be made. */
function MyArea({ server }: { server: Server }) {
  const { me, status } = useLive(server.id)
  const ref = useRef<HTMLButtonElement>(null)
  const [at, setAt] = useState<{ x: number; y: number; above: true } | null>(null)
  const [editing, setEditing] = useState(false)
  const closed = useRef(0)
  const mine = STATUSES.find((s) => s.value === me?.status) ?? STATUSES[0]
  const online = status === 'online'
  const trouble = useStore((s) => roomTrouble(liveOf(s, server.id)))
  const choose = (value: Status) => {
    setAt(null)
    if (me) setLive(server.id, { me: { ...me, status: value } })
    void tell(server.id, { type: 'status', status: value })
  }
  const show = () => {
    const r = ref.current!.getBoundingClientRect()
    // The click that closed it was on this button too.
    if (Date.now() - closed.current > 250) setAt({ x: r.left, y: r.top - 8, above: true })
  }
  return (
    <>
      <button ref={ref} type="button" className="myself" disabled={!me} aria-haspopup="menu" title="Status and profile" onClick={show}>
        {me && <Avatar server={server.id} who={me} size={34} dot={online && mine.dot} />}
        <span><b>{me?.name ?? server.username}</b><small>{online ? mine.name : status === 'no_rooms' ? 'Signed in' : trouble ? 'Offline' : 'Connecting…'}</small></span>
      </button>
      {at && me && (
        <ContextMenu at={at} label={me.name} onClose={() => { closed.current = Date.now(); setAt(null) }}>
          {online && me.status && <div className="statuses">{STATUSES.map((s) => (
            <button key={s.value} type="button" role="menuitemradio" aria-checked={s === mine} onClick={() => choose(s.value)}><i className={cx('status', s.dot)} /><span>{s.name}{s.about && <small>{s.about}</small>}</span>{s === mine && <Icon name="check" size={16} />}</button>
          ))}</div>}
          <button type="button" role="menuitem" onClick={() => { setAt(null); setEditing(true) }}><Icon name="pencil" size={17} />Change name or picture</button>
          <button type="button" role="menuitem" onClick={() => { setAt(null); open(server.id, { at: 'profile', username: me.username }) }}><Icon name="user" size={17} />My profile</button>
        </ContextMenu>
      )}
      {editing && me && <EditProfile server={server.id} username={me.username} onClose={() => setEditing(false)} />}
    </>
  )
}

const GamesItem = ({ server }: { server: string }) => useHasGames(server) && <Item page={{ at: 'games' }} icon="pad" name="Games" />

/** Voice, and who one is here, under any list of a server's. */
export function Foot({ server }: { server: Server }) {
  const live = useLive(server.id)
  const v = useVoice()
  return (
    <footer>
      {live.status === 'offline' && !roomTrouble(live) && <p className="offline" role="status">Reconnecting to {server.name}…</p>}
      <RecordingDock />
      <VoicePanel />
      <div className="me">
        <MyArea key={server.id} server={server} />
        <IconButton icon={v.muted ? 'micOff' : 'mic'} label={v.muted ? 'Unmute' : 'Mute'} className={cx(v.muted && 'red')} onClick={() => mute()} />
        <IconButton icon={v.deaf ? 'deaf' : 'headphones'} label={v.deaf ? 'Hear again' : 'Stop hearing others'} className={cx(v.deaf && 'red')} onClick={() => deafen()} />
        <IconButton icon="sliders" label="Server settings" onClick={() => open(server.id, { at: 'settings', tab: 'devices' })} />
      </div>
    </footer>
  )
}

const PROXY_HELP = 'https://docs.fireshare.net/reference/hearth/#behind-a-reverse-proxy'

/** Why the rooms aren't there, and what whoever runs the server can do about it. */
function RoomTrouble({ server }: { server: Server }) {
  const live = useLive(server.id)
  const why = roomTrouble(live)
  if (!why) return null
  const says = why === 'blocked'
    ? live.me?.admin ? 'The reverse proxy in front of this server is blocking WebSockets, which rooms need. Turn them on in its settings.'
      : `${server.name} is blocking the connection that rooms need. Ask whoever runs it to turn on WebSockets in their reverse proxy.`
    : live.me?.admin ? 'If this server is behind a reverse proxy, check that WebSockets are turned on there.'
      : `If this goes on, tell whoever runs ${server.name}.`
  return (
    <div className="room-trouble" role="status">
      <b><Icon name="warn" size={16} />Rooms can't connect</b>
      <p>{says} Hearth keeps trying.</p>
      {live.me?.admin && <Button className="small" icon="external" onClick={() => host.openLink(PROXY_HELP)}>How to fix it</Button>}
    </div>
  )
}

export function Sidebar({ server }: { server: Server }) {
  const live = useLive(server.id)
  const [inviting, setInviting] = useState(false)
  const [making, setMaking] = useState<'text' | 'voice' | null>(null)
  const { me } = live
  const text = live.rooms.filter((r) => r.kind === 'text')
  const voice = live.rooms.filter((r) => r.kind === 'voice')
  const manages = can(me, 'manage_rooms')
  const at = useStore((s) => s.page.at)
  const uploads = useStore((s) => s.sending.filter((x) => x.server === server.id && !x.inRoom && x.state !== 'done').length)
  const { on, look, extras } = useRoomTools(server.id, manages)
  const section = (name: string, kind: 'text' | 'voice') => (
    <h3>{name}{manages && <IconButton icon="plus" size={16} label={kind === 'text' ? 'New text room' : 'New voice room'} onClick={() => setMaking(kind)} />}</h3>
  )
  return (
    <aside className="sidebar">
      <header>
        <div><b>{server.name}</b><small className={cx(!server.encrypted && 'insecure')}><Icon name={server.encrypted ? 'lock' : 'unlocked'} size={12} />{server.shown}</small></div>
        {can(me, 'invite_people') && <IconButton icon="people" label="Invite people" className="blue" onClick={() => setInviting(true)} />}
      </header>
      <div className="scroll">
        <div className="library">
          <h3>Library</h3>
          <Item page={{ at: 'videos' }} icon="video" name="Videos" />
          <Item page={{ at: 'images' }} icon="image" name="Images" />
          <GamesItem key={server.id} server={server.id} />
          {(uploads > 0 || at === 'upload') && <Item page={{ at: 'upload' }} icon="upload" name="Uploads" count={uploads ? String(uploads) : undefined} />}
        </div>
        <RoomTrouble server={server} />
        {live.status !== 'no_rooms' && (
          <>
            {(text.length > 0 || manages) && section('Rooms', 'text')}
            <div className="rooms">{text.map((r, i) => <div key={r.id} data-room={r.id} className={look(r, i === text.length - 1)}><Item {...on(r)} page={{ at: 'text', room: r.id }} icon="hash" name={r.name} strong={isUnread(live, r.id)} badge={<Unread server={server.id} room={r.id} />} /></div>)}</div>
            {(voice.length > 0 || (manages && has(me, 'voice'))) && section('Voice', 'voice')}
            <div className="rooms">{voice.map((r, i) => <VoiceItem key={r.id} server={server.id} room={r} look={look(r, i === voice.length - 1)} on={on(r)} />)}</div>
          </>
        )}
      </div>
      <Foot server={server} />
      {extras}
      {inviting && <InviteDialog server={server} onClose={() => setInviting(false)} />}
      {making && <RoomDialog server={server.id} kind={making} onClose={() => setMaking(null)} />}
    </aside>
  )
}
