// What is pinned in a room, and finding it back in the chat.
import { useEffect, useState } from 'react'
import { Said } from './LinkCards'
import { ask, can, complain, has, note, reach, tellOr, useLive, useStore } from './store'
import type { Message } from './types'
import { Avatar, Button, clock, day, Empty, IconButton, Loading, Modal, useLoad } from './ui'

/** A message to bring into view. A new one each time, so the same can be asked for twice. */
export type Shown = { id: number }

/** Pages that brought a message along which was looked for already. */
const looked = new WeakSet<object>()

export function useShown(server: string, room: number) {
  const [shown, setShown] = useState<(Shown & { of: string }) | null>(null)
  const of = `${server}/${room}`
  const show = (id: number) => reach(server, room, id).then((there) => (there ? setShown({ id, of }) : note('That message isn\'t there any more.', true)), complain)
  // A notification opens the room at the message it's about.
  const page = useStore((s) => s.page)
  const loaded = !!useLive(server).talk[room]?.loaded
  useEffect(() => {
    if (!loaded || looked.has(page) || !('message' in page) || !page.message || page.room !== room) return
    looked.add(page)
    void show(page.message)
  }, [page, loaded, room])
  return [shown?.of === of ? shown : null, show] as const
}

export function PinsButton({ server, room, name, onShow }: { server: string; room: number; name: string; onShow: (id: number) => void }) {
  const { me } = useLive(server)
  const [open, setOpen] = useState(false)
  if (!has(me, 'pins')) return null
  return (
    <>
      <IconButton icon="pin" label="Pinned messages" onClick={() => setOpen(true)} />
      {open && <Pins server={server} room={room} name={name} onClose={() => setOpen(false)} onShow={(id) => { setOpen(false); onShow(id) }} />}
    </>
  )
}

function Pins({ server, room, name, onShow, onClose }: { server: string; room: number; name: string; onShow: (id: number) => void; onClose: () => void }) {
  const live = useLive(server)
  const { data, error, reload } = useLoad(() => ask<{ messages: Message[] }>(server, `/api/rooms/${room}/pins`), [server, room, live.pins[room]])
  const mayPin = !!live.me && !live.me.restriction && (live.me.moderator || can(live.me, 'manage_rooms'))
  return (
    <Modal wide title={`Pinned in ${name}`} onClose={onClose}>
      {!data ? <Loading error={error} retry={reload} /> : !data.messages.length ? <Empty icon="pin" title="Nothing pinned yet">{mayPin ? 'Right-click a message to pin it here.' : 'Moderators can pin messages here.'}</Empty> : (
        <div className="pins small">
          {data.messages.map((m) => (
            <article key={m.id}>
              <Avatar server={server} who={{ name: m.name ?? '', username: m.username, avatar_url: m.avatar_url }} size={34} />
              <div className="said">
                <p className="by"><b>{m.name}</b> <time>{day(m.at)}, {clock(m.at)}</time></p>
                <Said server={server} m={m} />
                <div className="row"><Button className="small" onClick={() => onShow(m.id)}>Show in chat</Button>{mayPin && <Button className="small" look="quiet" onClick={() => void tellOr(server, { type: 'pin', id: m.id, on: false })}>Unpin</Button>}</div>
              </div>
            </article>
          ))}
        </div>
      )}
    </Modal>
  )
}
