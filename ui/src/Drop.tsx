// Files dragged over the window from outside: where letting go would put them, and that.
import { useEffect, useState } from 'react'
import { listen, type Picked } from './bridge'
import { addTo, canWrite, isBlocked, largest, personIn } from './private'
import { addFiles, can, cantWrite, get, go, liveOf, note, noteAt } from './store'
import { cx } from './ui'

type Point = [number, number]
type Box = { left: number; top: number; width: number; height: number }
/** A room to post in, or null for the upload page, or else someone to send it to. `no` is why it can't be. */
type Place = { room: number | null; to?: { server: string; user: number }; words: string; no: string | null; box: Box; big: boolean }

const boxOf = (e: Element): Box => { const { left, top, width, height } = e.getBoundingClientRect(); return { left, top, width, height } }

/** Windows counts in the screen's own pixels, and a page in its own. */
function placeAt([x, y]: Point): Place | null {
  const { server, page, adding, inbox } = get()
  // What is meant for one person must not end up in a room.
  if (inbox && !adding) return inTalk(inbox)
  const live = liveOf(get(), server)
  const side = document.querySelector('.sidebar')?.getBoundingClientRect()
  if (!server || adding || !live.me || !side) return null
  const at = document.elementFromPoint(x / devicePixelRatio, y / devicePixelRatio)
  const row = at?.closest<HTMLElement>('.sidebar [data-room]')
  const library = at?.closest('.library')
  const id = row ? Number(row.dataset.room) : !library && 'room' in page ? page.room : null
  const room = live.rooms.find((r) => r.id === id)
  const words = room ? `Add to your message in ${room.kind === 'text' ? '#' : ''}${room.name}` : 'Upload to the library'
  const no = !can(live.me, 'upload') ? 'You can\'t upload here. Ask an administrator for permission.' : room && live.me.restriction ? 'You can\'t post in rooms right now.' : room && cantWrite(live.me) ? 'You can\'t write in rooms here.' : null
  const small = row?.querySelector('.item') ?? library
  return {
    room: room?.id ?? null, words, no, big: !small,
    box: small ? boxOf(small) : { left: side.right, top: side.top, width: innerWidth - side.right, height: side.height },
  }
}

function inTalk({ server, user }: { server?: string; user?: number }): Place | null {
  const chat = document.querySelector('.page.chat')
  const person = server !== undefined && user !== undefined && canWrite(server, user) && personIn(server, user)
  if (!chat || !person || isBlocked(server!, user!)) return null
  const no = largest(server!) ? null : 'You can\'t send files in private messages on this server.'
  return { room: null, to: { server: server!, user: user! }, words: `Add to your private message to ${person.name}`, no, box: boxOf(chat), big: true }
}

function drop(files: Picked[], at: Point) {
  const { server, page } = get()
  const place = placeAt(at)
  if (place?.to) return addTo(place.to.server, place.to.user, files)
  if (!server || !place) return
  if (place.no) return place.room === null ? note(place.no, true) : noteAt(server, place.room, place.no)
  const room = liveOf(get(), server).rooms.find((r) => r.id === place.room)
  if (room && files.some((f) => f.kind) && !('room' in page && page.room === room.id)) go({ at: room.kind, room: room.id })
  addFiles(server, files, place.room)
}

export function DropHint() {
  const [place, setPlace] = useState<Place | null>(null)
  useEffect(() => {
    const off = [
      listen<Point | null>('dragging', (at) => setPlace(at && placeAt(at))),
      listen<{ files: Picked[]; at: Point }>('files', ({ files, at }) => { setPlace(null); drop(files, at) }),
    ]
    return () => off.forEach((f) => f())
  }, [])
  if (!place) return null
  return <div className={cx('drop-hint', place.big && 'big', place.no && 'no')} style={place.box}><b>{place.no ?? place.words}</b></div>
}
