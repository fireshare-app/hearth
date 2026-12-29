// What a right click on a message offers, for its words and for the clip or picture in it.
import { QUICK } from './emoji'
import { Icon } from './icons'
import { host } from './bridge'
import { ask, complain, go, note, set, tellOr, useStore } from './store'
import type { Attached, Image, Message, Video } from './types'
import { ContextMenu, cx } from './ui'
import { isLocked, popOut } from './Viewer'

/** `media` is the clip or picture in it that can be opened, `link` the one clicked on, and `picked` the words that were selected. */
export type MenuAt = { x: number; y: number; key: number; media: Attached | null; link: string | null; picked: string }

const copy = (text: string, done: string) => navigator.clipboard.writeText(text).then(() => note(done), () => note('That couldn\'t be copied.', true))

type Act = (() => void) | undefined
export function MessageMenu({ server, m, at, mayPin, onReact, onReply, onEdit, onModerate, onDelete, onClose }: {
  server: string; m: Message; at: MenuAt; mayPin: boolean; onReact?: (emoji: string | null) => void
  onReply: Act; onEdit: Act; onModerate: Act; onDelete: Act; onClose: () => void
}) {
  const origin = useStore((s) => s.servers.find((x) => x.id === server)?.origin)
  const item = (icon: string, name: string, act: () => void, bad = false) => (
    <button type="button" role="menuitem" className={cx(bad && 'bad')} onClick={() => { onClose(); act() }}><Icon name={icon} size={17} />{name}</button>
  )
  const { media } = at
  const what = media?.type === 'video' ? 'clip' : 'image'
  const page = media && `${origin}/${media.type === 'video' ? 'w' : 'i'}/${media.id}`
  const out = async () => {
    try {
      const data = await ask<Video | Image>(server, `/api/${media!.type}/details/${media!.id}`)
      if (isLocked(data)) set({ viewing: { server, media: media!, full: false } })
      else await popOut(server, data)
    } catch (e) { complain(e) }
  }
  return (
    <ContextMenu at={at} label={m.name ?? 'Message'} onClose={onClose}>
      {onReact && (
        <div className="quick">
          {QUICK.slice(0, 5).map((e) => <button key={e} type="button" role="menuitem" aria-label={`React with ${e}`} onClick={() => { onClose(); onReact(e) }}><span className="emoji">{e}</span></button>)}
          <button type="button" role="menuitem" aria-label="More emoji" title="More emoji" onClick={() => { onClose(); onReact(null) }}><Icon name="smile" size={17} /></button>
        </div>
      )}
      {media && page && (
        <>
          {item(what === 'clip' ? 'play' : 'eye', what === 'clip' ? 'Play' : 'View', () => set({ viewing: { server, media, full: false } }))}
          {item('popout', 'Open in its own window', () => void out())}
          {item('library', 'Show details', () => go({ at: media.type, id: media.id }))}
          {item('external', 'Open in Fireshare', () => host.openLink(page))}
          {item('link', `Copy link to ${what}`, () => void copy(page, 'Link copied.'))}
          <hr />
        </>
      )}
      {at.link && item('external', 'Open link', () => host.openLink(at.link!))}
      {at.link && item('link', 'Copy link', () => void copy(at.link!, 'Link copied.'))}
      {at.picked ? item('copy', 'Copy selected text', () => void copy(at.picked, 'Copied.')) : !!m.text && item('copy', 'Copy text', () => void copy(m.text!, 'Copied.'))}
      {onReply && item('reply', 'Reply', onReply)}
      {mayPin && (m.pinned ? item('unpin', 'Unpin', () => void tellOr(server, { type: 'pin', id: m.id, on: false })) : item('pin', 'Pin to this room', () => void tellOr(server, { type: 'pin', id: m.id, on: true })))}
      {m.username && item('user', 'Profile', () => go({ at: 'profile', username: m.username! }))}
      {onEdit && item('pencil', 'Edit', onEdit)}
      {onModerate && item('warn', 'Moderate', onModerate)}
      {onDelete && item('trash', 'Delete message', onDelete, true)}
    </ContextMenu>
  )
}
