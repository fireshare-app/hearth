import { type ButtonHTMLAttributes, useState } from 'react'
import { Icon } from './icons'
import { InviteDialog } from './Invite'
import { ask, can, go, isUnread, liveOf, open, type Page, set, useLive, useStore } from './store'
import { usePersonMenu } from './PersonMenu'
import { DeleteRoom, useRoomTools } from './RoomTools'
import { SharePicker } from './SharePicker'
import type { InVoice, Room, Server } from './types'
import { Avatar, Button, cx, IconButton, Modal, ServerIcon, TextField } from './ui'
import { deafen, join, leave, mute, showVoice, stopSharing, useVoice } from './voice'

export function Rail() {
  const servers = useStore((s) => s.servers)
  const now = useStore((s) => (s.adding ? null : s.server))
  const live = useStore((s) => s.live)
  return (
    <nav className="rail" aria-label="Servers">
      {servers.map((s) => {
        const l = live[s.id]
        const unread = !!l && l.rooms.some((r) => isUnread(l, r.id))
        return (
          <button key={s.id} type="button" title={s.name} aria-label={s.name + (unread ? ', unread messages' : '')} aria-current={s.id === now} onClick={() => open(s.id)} className={cx(!s.signed_in && 'out')}>
            <ServerIcon name={s.name} picture={s.picture} />{unread && s.id !== now && <i />}
          </button>
        )
      })}
      <button type="button" className="add" aria-label="Add a server" title="Add a server" onClick={() => set({ adding: { text: '' } })}><Icon name="plus" size={20} /></button>
    </nav>
  )
}

function Item({ page, icon, name, badge, strong, count, ...rest }: { page: Page; icon: string; name: string; badge?: boolean; strong?: boolean; count?: string } & ButtonHTMLAttributes<HTMLButtonElement>) {
  const at = useStore((s) => s.page)
  const here = at.at === page.at && ('room' in page ? 'room' in at && at.room === page.room : 'username' in page ? 'username' in at && at.username === page.username : true)
  return (
    <button type="button" className={cx('item', here && 'here', strong && 'strong')} aria-current={here || undefined} onClick={() => go(page)} {...rest}>
      <Icon name={icon} size={18} /><span>{name}</span>{badge && <i className="dot" aria-label="Unread" />}{count && <small>{count}</small>}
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
      <div className="voice-person" {...on(person.user)}>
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
      <button type="button" {...on} className={cx('item', here && 'here')} aria-current={here || undefined} onClick={() => { go({ at: 'voice', room: room.id }); void join(server, room.id) }}>
        <Icon name="speaker" size={18} /><span>{room.name}</span>{isUnread(live, room.id) && <i className="dot" aria-label="Unread" />}{people.length > 0 && <small>{people.length}/{room.people_limit}</small>}
      </button>
      {people.map((p) => <PersonInVoice key={p.user} server={server} room={room.id} person={p} />)}
    </div>
  )
}

function VoicePanel() {
  const v = useVoice()
  const room = useStore((s) => liveOf(s, v.server).rooms.find((r) => r.id === v.room)?.name)
  const mayShare = useStore((s) => can(liveOf(s, v.server).me, 'share_screen'))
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

export function Sidebar({ server }: { server: Server }) {
  const live = useLive(server.id)
  const v = useVoice()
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
          {(uploads > 0 || at === 'upload') && <Item page={{ at: 'upload' }} icon="upload" name="Uploads" count={uploads ? String(uploads) : undefined} />}
        </div>
        {me && <Item page={{ at: 'profile', username: me.username }} icon="user" name="My profile" />}
        {live.status !== 'no_rooms' && (
          <>
            {(text.length > 0 || manages) && section('Rooms', 'text')}
            <div className="rooms">{text.map((r, i) => <div key={r.id} data-room={r.id} className={look(r, i === text.length - 1)}><Item {...on(r)} page={{ at: 'text', room: r.id }} icon="hash" name={r.name} strong={isUnread(live, r.id)} badge={isUnread(live, r.id)} /></div>)}</div>
            {(voice.length > 0 || manages) && section('Voice', 'voice')}
            <div className="rooms">{voice.map((r, i) => <VoiceItem key={r.id} server={server.id} room={r} look={look(r, i === voice.length - 1)} on={on(r)} />)}</div>
          </>
        )}
      </div>
      <footer>
        {live.status === 'offline' && <p className="offline" role="status">Reconnecting to {server.name}…</p>}
        <VoicePanel />
        <div className="me">
          {me && <Avatar server={server.id} who={me} size={34} online={live.status === 'online'} />}
          <div><b>{me?.name ?? server.username}</b><small>{live.status === 'online' ? 'Online' : live.status === 'no_rooms' ? 'Signed in' : 'Connecting…'}</small></div>
          <IconButton icon={v.muted ? 'micOff' : 'mic'} label={v.muted ? 'Unmute' : 'Mute'} className={cx(v.muted && 'red')} onClick={() => mute()} />
          <IconButton icon={v.deaf ? 'deaf' : 'headphones'} label={v.deaf ? 'Hear again' : 'Stop hearing others'} className={cx(v.deaf && 'red')} onClick={() => deafen()} />
          <IconButton icon="gear" label="Settings" onClick={() => go({ at: 'settings', tab: 'voice' })} />
        </div>
      </footer>
      {extras}
      {inviting && <InviteDialog server={server} onClose={() => setInviting(false)} />}
      {making && <RoomDialog server={server.id} kind={making} onClose={() => setMaking(null)} />}
    </aside>
  )
}
