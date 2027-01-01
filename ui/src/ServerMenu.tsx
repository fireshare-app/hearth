// What a right click on a server's icon offers: muting it, and what it notifies about.
import { type MouseEvent, useState } from 'react'
import { Icon } from './icons'
import { type About, type Notices, noticesOf, withNotices } from './notices'
import { get, saveSettings, useStore } from './store'
import { ContextMenu } from './ui'

const ABOUT: { value: About; name: string; says: string }[] = [
  { value: 'all', name: 'All messages', says: 'Every new message' },
  { value: 'mentions', name: 'Only @ mentions', says: 'And private messages to you' },
  { value: 'none', name: 'Nothing', says: 'No sounds or notifications' },
]

type Open = { server: string; x: number; y: number; key: number }
let key = 0

/** `on` goes on a server's button, and `menu` anywhere beside them. */
export function useServerMenu() {
  const [open, setOpen] = useState<Open | null>(null)
  return {
    on: (server: string) => ({
      'aria-haspopup': 'menu' as const,
      onContextMenu: (e: MouseEvent) => { e.preventDefault(); setOpen({ server, x: e.clientX, y: e.clientY, key: ++key }) },
    }),
    menu: open && <ServerMenu key={open.key} server={open.server} at={open} onClose={() => setOpen((now) => (now === open ? null : now))} />,
  }
}

function ServerMenu({ server, at, onClose }: { server: string; at: Open; onClose: () => void }) {
  const name = useStore((s) => s.servers.find((x) => x.id === server)?.name)
  const kept = useStore((s) => s.settings.notices)
  const { muted, about } = noticesOf(kept, server)
  const choose = (change: Partial<Notices>) => { onClose(); void saveSettings({ notices: withNotices(get().settings.notices, server, change) }) }
  if (!name) return null
  return (
    <ContextMenu at={at} label={name} className="server-menu" onClose={onClose}>
      <button type="button" role="menuitem" onClick={() => choose({ muted: !muted })}>
        <Icon name={muted ? 'bell' : 'bellOff'} size={17} /><span>{muted ? 'Unmute server' : 'Mute server'}<small>{muted ? 'It\'s muted now' : 'Silent, and no red marks'}</small></span>
      </button>
      <hr />
      <div role="group" aria-labelledby="notify-about">
        <h3 id="notify-about">{muted ? 'Once unmuted, notify me about' : 'Notify me about'}</h3>
        {ABOUT.map((a) => (
          <button key={a.value} type="button" role="menuitemradio" aria-checked={a.value === about} onClick={() => choose({ about: a.value })}><span>{a.name}<small>{a.says}</small></span>{a.value === about && <Icon name="check" size={17} />}</button>
        ))}
      </div>
    </ContextMenu>
  )
}
