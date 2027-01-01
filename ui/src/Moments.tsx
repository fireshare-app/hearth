// Times in a video worth going to, with a few words each: beside it, on its bar and over its picture.
import { type FormEvent, useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { failure } from './bridge'
import type { Clock } from './Screen'
import { ask, complain, has, useLive } from './store'
import { Button, Confirm, cx, IconButton } from './ui'

/** One of kind 'comment' is a comment that starts with a time, and is changed as that. */
export type Moment = { kind: 'video' | 'comment'; id: number; at: number; text: string; name: string | null; can_edit: boolean }
export type Moments = { all: Moment[]; mayAdd: boolean; reload: () => void; add: (at: number, text: string) => Promise<void>; change: (id: number, to: { at: number; text: string }) => Promise<void>; remove: (id: number) => Promise<void> }

const keyOf = (m: Moment) => `${m.kind}-${m.id}`
const two = (n: number) => String(n).padStart(2, '0')
/** "3:48", or "1:02:03". */
const timeOf = (t: number) => { const n = Math.max(0, Math.floor(t)), m = Math.floor(n / 60); return m >= 60 ? `${Math.floor(m / 60)}:${two(m % 60)}:${two(n % 60)}` : `${m}:${two(n % 60)}` }
/** The seconds in "75", "1:15" or "1:02:03", or null when it's none of those. */
const readTime = (text: string) => {
  const parts = text.trim().split(':')
  return parts.length > 3 || parts.some((p) => !/^\d+$/.test(p)) ? null : parts.reduce((all, p) => all * 60 + Number(p), 0)
}

/** The one that is playing, for a few seconds: longer in a long video, where they are further apart. */
const playing = (all: Moment[], { at, length }: Clock) => {
  const span = Math.min(6, Math.max(3, length * 0.02))
  // A player asked to go to 72 can say that it is at 71.99.
  return all.findLast((m) => at >= m.at - 0.05 && at < m.at + span)
}
function usePlaying(all: Moment[], clock: Clock) {
  const key = useSyncExternalStore(clock.watch, () => { const m = playing(all, clock); return m ? keyOf(m) : null })
  return key === null ? undefined : all.find((m) => keyOf(m) === key)
}

/** Null on a server that doesn't have them. `open`: no longer, or never, behind a password. */
export function useMoments(server: string, video: string, open: boolean): Moments | null {
  const there = has(useLive(server).me, 'moments')
  const [got, setGot] = useState<{ moments: Moment[]; can_add: boolean }>({ moments: [], can_add: false })
  const turn = useRef(0)
  const reload = useCallback(async () => {
    const mine = ++turn.current
    // Left as it was when that fails: there's a video to watch either way.
    const now = there && open && await ask<typeof got>(server, `/api/video/${video}/moments`).catch(() => null)
    if (now && mine === turn.current) setGot(now)
  }, [server, video, there, open])
  useEffect(() => { void reload(); return () => { turn.current++ } }, [reload])
  if (!there) return null
  const then = (what: Promise<unknown>) => what.then(reload)
  return {
    all: got.moments, mayAdd: got.can_add, reload: () => void reload(),
    add: (at, text) => then(ask(server, `/api/video/${video}/moments`, { method: 'POST', body: { at, text } })),
    change: (id, to) => then(ask(server, `/api/moments/${id}`, { method: 'PUT', body: to })),
    remove: (id) => then(ask(server, `/api/moments/${id}`, { method: 'DELETE' })),
  }
}

/** A dot for each, on the video's bar. */
export function Dots({ all, clock, pct, length }: { all: Moment[]; clock: Clock; pct: (t: number) => string; length: number }) {
  const now = usePlaying(all, clock)
  return all.filter((m) => m.at <= length + 0.5).map((m) => <em key={keyOf(m)} className={cx(m === now && 'on')} style={{ left: pct(Math.min(m.at, length)) }} />)
}

/** The words of the one that is playing, over the picture. */
export function Caption({ all, clock }: { all: Moment[]; clock: Clock }) {
  const now = usePlaying(all, clock)
  return now ? <div className="moment-said"><p>{now.name && <b>{now.name}</b>} {now.text}</p></div> : null
}

/** Writing a new one, or changing one. */
function Write({ at, text, yes, onSave, onRemove, onClose }: { at: number; text: string; yes: string; onSave: (at: number, text: string) => Promise<void>; onRemove?: () => void; onClose: () => void }) {
  const [time, setTime] = useState(timeOf(at))
  const [words, setWords] = useState(text)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const save = async (e: FormEvent) => {
    e.preventDefault()
    const seconds = readTime(time)
    if (seconds === null) return setError('Write the time as 1:20.')
    setBusy(true)
    // The exact time stays when only the words were changed.
    try { await onSave(time === timeOf(at) ? at : seconds, words.trim()); onClose() } catch (x) { setError(failure(x).text); setBusy(false) }
  }
  return (
    <form className="moment-form" onSubmit={save} onKeyDown={(e) => { if (e.key === 'Escape') { e.preventDefault(); onClose() } }}>
      <input type="text" aria-label="Time" inputMode="numeric" value={time} onChange={(e) => setTime(e.target.value)} />
      <input type="text" aria-label="What happens" placeholder="What happens here" autoFocus maxLength={100} value={words} onChange={(e) => setWords(e.target.value)} />
      {error && <p className="error" role="alert">{error}</p>}
      <div>
        <Button look="main" className="small" type="submit" busy={busy} disabled={!words.trim()}>{yes}</Button>
        <Button className="small" onClick={onClose}>Cancel</Button>
        {onRemove && <IconButton icon="trash" size={17} label="Remove" className="red" disabled={busy} onClick={onRemove} />}
      </div>
    </form>
  )
}

function AddHere({ clock, onAdd }: { clock: Clock; onAdd: (at: number) => void }) {
  const at = useSyncExternalStore(clock.watch, () => Math.floor(clock.at))
  return <button type="button" className="add-here" onClick={() => onAdd(at)}>Add at {timeOf(at)}</button>
}

/** All of them in order. Whoever may edit the video adds their own, and nobody else is shown that there are none. */
export function MomentList({ moments, clock }: { moments: Moments; clock: Clock }) {
  const { all, mayAdd } = moments
  const [adding, setAdding] = useState<number | null>(null)
  const [editing, setEditing] = useState<string | null>(null)
  const [removing, setRemoving] = useState<Moment | null>(null)
  const now = usePlaying(all, clock)
  if (!mayAdd && !all.length) return null
  return (
    <section className="moments" aria-label="Moments">
      <header><h3>Moments</h3>{mayAdd && adding === null && <AddHere clock={clock} onAdd={(at) => { setEditing(null); setAdding(at) }} />}</header>
      {adding !== null && <Write at={adding} text="" yes="Add" onSave={moments.add} onClose={() => setAdding(null)} />}
      {all.map((m) => {
        const key = keyOf(m)
        const mine = m.kind === 'video' && m.can_edit
        if (editing === key) return <Write key={key} at={m.at} text={m.text} yes="Save" onSave={(at, text) => moments.change(m.id, { at, text })} onRemove={() => setRemoving(m)} onClose={() => setEditing(null)} />
        return (
          <div key={key} className={cx('moment', m === now && 'on', mine && 'mine')}>
            <button type="button" title={m.text} onClick={() => clock.seek(m.at)}><time>{timeOf(m.at)}</time><span>{m.text}</span><small>{m.name}</small></button>
            {mine && <IconButton icon="pencil" size={16} label={`Edit "${m.text}"`} onClick={() => { setAdding(null); setEditing(key) }} />}
          </div>
        )
      })}
      {removing && <Confirm title="Remove this moment?" text={`"${removing.text}" is removed from the video for everyone.`} yes="Remove" onClose={() => setRemoving(null)} onYes={() => moments.remove(removing.id).then(() => setEditing(null), complain)} />}
    </section>
  )
}
