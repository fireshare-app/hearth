// Emoji on messages: the ones there, and choosing another.
import { useEffect, useRef, useState } from 'react'
import { EMOJI } from './emoji'
import { Icon } from './icons'
import { tellOr, useLive } from './store'
import type { Message } from './types'
import { ContextMenu, cx } from './ui'

/** Puts one on or takes it off again. With `on`, only ever puts it on. */
export function react(server: string, m: Message, me: number, emoji: string, on = false) {
  const mine = !!m.reactions?.find((r) => r.emoji === emoji)?.users.includes(me)
  if (!(on && mine)) void tellOr(server, { type: 'react', id: m.id, emoji, on: !mine })
}

export function Reactions({ server, m, may, onMore }: { server: string; m: Message; may: boolean; onMore: (x: number, y: number) => void }) {
  const live = useLive(server)
  const me = live.me?.id ?? 0
  const names = (users: number[]) => {
    const known = users.map((u) => (u === me ? 'You' : live.people.find((p) => p.id === u)?.name)).filter(Boolean)
    const shown = known.slice(0, 12)
    const rest = users.length - shown.length
    return shown.join(', ') + (rest ? `${shown.length ? ' and ' : ''}${rest} ${shown.length ? 'more' : 'people'}` : '')
  }
  return (
    <div className="reactions">
      {m.reactions?.map((r) => (
        <button key={r.emoji} type="button" aria-pressed={r.users.includes(me)} title={names(r.users)} aria-label={`${r.emoji}, ${r.users.length}: ${names(r.users)}`} disabled={!may}
          className={cx(r.users.includes(me) && 'mine')} onClick={() => react(server, m, me, r.emoji)}><span className="emoji">{r.emoji}</span>{r.users.length}</button>
      ))}
      {may && <button type="button" className="add" aria-label="Add a reaction" title="Add a reaction" onClick={(e) => { const at = e.currentTarget.getBoundingClientRect(); onMore(at.left, at.bottom + 4) }}><Icon name="smile" size={15} /></button>}
    </div>
  )
}

export function EmojiPicker({ at, onPick, onClose }: { at: { x: number; y: number }; onPick: (emoji: string) => void; onClose: () => void }) {
  const [find, setFind] = useState('')
  const box = useRef<HTMLInputElement>(null)
  useEffect(() => box.current?.focus(), [])
  const words = find.toLowerCase().split(/\s+/).filter(Boolean)
  const shown = EMOJI.filter(([, about]) => words.every((w) => about.includes(w)))
  const pick = (emoji: string) => { onClose(); onPick(emoji) }
  return (
    <ContextMenu at={at} label="React" className="picker" onClose={onClose}>
      <input ref={box} aria-label="Find an emoji" placeholder="Find an emoji" value={find} onChange={(e) => setFind(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter' && shown.length) pick(shown[0][0]) }} />
      <div className="emojis">
        {shown.map(([emoji, about]) => <button key={emoji} type="button" title={about.split(',')[0]} aria-label={about.split(',')[0]} onClick={() => pick(emoji)}><span className="emoji">{emoji}</span></button>)}
        {!shown.length && <p>Nothing matches</p>}
      </div>
    </ContextMenu>
  )
}
