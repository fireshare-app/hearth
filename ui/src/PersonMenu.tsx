// What a right click on someone in voice offers.
import { type MouseEvent, type ReactNode, useState } from 'react'
import { Icon } from './icons'
import { canWrite } from './private'
import { ask, can, complain, go, openInbox, tell, useLive } from './store'
import type { InVoice } from './types'
import { ContextMenu, cx } from './ui'
import { goWatch, popOutScreen, setVolume, useVoice, volumeOf } from './voice'

type Open = { user: number; x: number; y: number; key: number }
let key = 0

/** `on` goes on whatever stands for a person, and `menu` anywhere beside it. */
export function usePersonMenu(server: string, room: number) {
  const live = useLive(server)
  const [open, setOpen] = useState<Open | null>(null)
  // Someone who leaves meanwhile takes the menu along.
  const person = open && live.voice[room]?.find((p) => p.user === open.user)
  return {
    on: (user: number) => ({
      tabIndex: 0, 'aria-haspopup': 'menu' as const,
      onContextMenu: (e: MouseEvent) => { e.preventDefault(); setOpen({ user, x: e.clientX, y: e.clientY, key: ++key }) },
    }),
    menu: open && person && <PersonMenu key={open.key} server={server} room={room} person={person} at={open} onClose={() => setOpen((now) => (now === open ? null : now))} />,
  }
}

function PersonMenu({ server, room, person, at, onClose }: { server: string; room: number; person: InVoice; at: Open; onClose: () => void }) {
  const live = useLive(server)
  const v = useVoice()
  const [volume, setMine] = useState(volumeOf(person.user))
  const who = live.people.find((p) => p.id === person.user)
  const here = v.server === server && v.room === room && v.state !== 'off'
  const me = live.me?.id === person.user
  const item = (icon: string, name: ReactNode, act: () => void, bad = false) => (
    <button type="button" role="menuitem" className={cx(bad && 'bad')} onClick={() => { onClose(); act() }}><Icon name={icon} size={17} />{name}</button>
  )
  return (
    <ContextMenu at={at} label={who?.name ?? 'Someone'} onClose={onClose}>
      {here && !me && (
        <label className="volume">
          <span>Volume for you<b>{Math.round(volume * 100)}%</b></span>
          <input type="range" min={0} max={2} step={0.05} value={volume} list="volumes" onChange={(e) => { setMine(+e.target.value); setVolume(person.user, +e.target.value) }} />
          <datalist id="volumes"><option value="1" /></datalist>
          {volume > 1 && <small>Louder than they come in</small>}
        </label>
      )}
      {person.sharing && can(live.me, 'use_voice') && item('eye', me ? 'View your stream' : 'Watch their screen', () => goWatch(server, room, person.user))}
      {person.sharing && here && v.state === 'on' && item('popout', me ? 'Your stream in its own window' : 'Their screen in its own window', () => void popOutScreen(person.user))}
      {who && item('user', 'Profile', () => go({ at: 'profile', username: who.username }))}
      {!me && who && canWrite(server, who.id) && item('lock', 'Private message', () => openInbox(server, who.id))}
      {!me && live.me?.moderator && item('hangup', 'Remove from voice', () => void (live.says || live.routes.voice === 'direct' ? tell(server, { type: 'mod', action: 'kick', user: person.user }) : ask(server, `/api/rooms/${room}/voice/${person.user}`, { method: 'DELETE' })).catch(complain), true)}
    </ContextMenu>
  )
}
