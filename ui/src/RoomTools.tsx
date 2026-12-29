// What someone who manages the rooms can do with them in the sidebar: a menu on a right
// click, and dragging one to another place in its list.
import { type MouseEvent, type PointerEvent, useState } from 'react'
import { Icon } from './icons'
import { ask, complain, get, go, liveOf, setLive } from './store'
import { RoomDialog } from './Sidebar'
import type { Room } from './types'
import { Confirm, ContextMenu } from './ui'

export function DeleteRoom({ server, room, onClose }: { server: string; room: Room; onClose: () => void }) {
  const done = () => { const { page } = get(); if ('room' in page && page.room === room.id) go({ at: 'home' }) }
  return <Confirm title={`Delete ${room.name}?`} text={room.kind === 'text' ? 'Everything said in it is deleted for everyone.' : 'Whoever is in it is disconnected.'} yes="Delete room" onClose={onClose}
    onYes={() => ask(server, `/api/rooms/${room.id}`, { method: 'DELETE' }).then(done).catch(complain)} />
}

/** Puts a room before another of its kind, or last. */
async function place(server: string, id: number, before: number | null) {
  const { rooms } = liveOf(get(), server)
  const room = rooms.find((r) => r.id === id)
  if (!room) return
  const list = rooms.filter((r) => r.kind === room.kind && r.id !== id)
  const at = list.findIndex((r) => r.id === before)
  list.splice(at < 0 ? list.length : at, 0, room)
  const others = rooms.filter((r) => r.kind !== room.kind)
  const next = room.kind === 'text' ? [...list, ...others] : [...others, ...list]
  // Shown at once; the server tells everyone, this app included.
  setLive(server, { rooms: next })
  try {
    await ask(server, '/api/rooms/order', { method: 'PUT', body: { ids: next.map((r) => r.id) } })
  } catch (e) {
    setLive(server, (l) => (l.rooms === next ? { rooms } : {}))
    complain(e)
  }
}

type Menu = { room: Room; x: number; y: number; key: number }
/** `before`: null is after the last, undefined is where it already is. */
type Drag = { id: number; before?: number | null }
let key = 0

/** `on` goes on a room's button, `look` on the row around it (a child of the list, with its
 *  id in data-room), and `extras` anywhere beside them. */
export function useRoomTools(server: string, manages: boolean) {
  const [menu, setMenu] = useState<Menu | null>(null)
  const [act, setAct] = useState<{ do: 'edit' | 'delete'; room: Room } | null>(null)
  const [drag, setDrag] = useState<Drag | null>(null)

  // Not the browser's own dragging: the window takes that for files from outside.
  const press = (e: PointerEvent<HTMLButtonElement>, id: number) => {
    if (e.button !== 0 || !e.isPrimary) return
    const button = e.currentTarget
    const row = button.closest<HTMLElement>('[data-room]')!
    const scroller = button.closest<HTMLElement>('.scroll')
    const from = e.clientY
    let now: Drag | null = null
    const move = (e: globalThis.PointerEvent) => {
      if (!now) {
        if (Math.abs(e.clientY - from) < 6) return
        button.setPointerCapture(e.pointerId)
        document.body.classList.add('moving-room')
      }
      if (scroller) {
        const box = scroller.getBoundingClientRect()
        if (e.clientY < box.top + 24) scroller.scrollTop -= 10
        else if (e.clientY > box.bottom - 24) scroller.scrollTop += 10
      }
      const rows = [...row.parentElement!.querySelectorAll<HTMLElement>(':scope > [data-room]')]
      const under = rows.findIndex((r) => { const box = r.getBoundingClientRect(); return e.clientY < box.top + box.height / 2 })
      const at = under < 0 ? rows.length : under
      const own = rows.indexOf(row)
      now = { id, before: at === own || at === own + 1 ? undefined : at === rows.length ? null : Number(rows[at].dataset.room) }
      setDrag(now)
    }
    const stop = () => end(true)
    const end = (held: boolean) => {
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerup', drop)
      window.removeEventListener('pointercancel', stop)
      window.removeEventListener('blur', stop)
      window.removeEventListener('keydown', escape, true)
      document.body.classList.remove('moving-room')
      if (!now) return
      now = null
      setDrag(null)
      // Letting go isn't a click on the room, also when that comes after Esc.
      const eat = (e: Event) => { e.stopPropagation(); e.preventDefault() }
      const free = () => window.removeEventListener('click', eat, true)
      window.addEventListener('click', eat, true)
      if (!held) return void setTimeout(free)
      window.addEventListener('pointerup', () => setTimeout(free), { once: true })
      window.addEventListener('pointerdown', free, { once: true })
    }
    const drop = () => {
      const to = now?.before
      end(false)
      if (to !== undefined) void place(server, id, to)
    }
    const escape = (e: KeyboardEvent) => { if (e.key === 'Escape' && now) { e.preventDefault(); e.stopPropagation(); stop() } }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', drop)
    window.addEventListener('pointercancel', stop)
    window.addEventListener('blur', stop)
    window.addEventListener('keydown', escape, true)
  }

  const item = (icon: string, name: string, what: 'edit' | 'delete') => (
    <button type="button" role="menuitem" className={what === 'delete' ? 'bad' : undefined} onClick={() => { setAct({ do: what, room: menu!.room }); setMenu(null) }}><Icon name={icon} size={17} />{name}</button>
  )
  return {
    on: (room: Room) => (manages ? {
      onContextMenu: (e: MouseEvent) => { e.preventDefault(); setMenu({ room, x: e.clientX, y: e.clientY, key: ++key }) },
      onPointerDown: (e: PointerEvent<HTMLButtonElement>) => press(e, room.id),
    } : {}),
    look: (room: Room, last: boolean) => (!drag ? undefined : drag.id === room.id ? 'moved' : drag.before === room.id ? 'drop-before' : drag.before === null && last ? 'drop-after' : undefined),
    extras: (
      <>
        {menu && <ContextMenu key={menu.key} at={menu} label={menu.room.name} onClose={() => setMenu((now) => (now === menu ? null : now))}>{item('pencil', 'Rename', 'edit')}{item('trash', 'Delete room', 'delete')}</ContextMenu>}
        {act?.do === 'edit' && <RoomDialog server={server} room={act.room} kind={act.room.kind} onClose={() => setAct(null)} />}
        {act?.do === 'delete' && <DeleteRoom server={server} room={act.room} onClose={() => setAct(null)} />}
      </>
    ),
  }
}
