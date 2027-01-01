// The pieces screens are made of.
import { type ButtonHTMLAttributes, type InputHTMLAttributes, type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from 'react'
import { media } from './bridge'
import { Icon } from './icons'
import { keep, keptOf } from './kept'

export const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(' ')

type Look = 'main' | 'plain' | 'quiet' | 'danger'
export function Button({ look = 'plain', icon, busy, children, className, ...rest }: { look?: Look; icon?: string; busy?: boolean } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button type="button" {...rest} disabled={rest.disabled || busy} className={cx('button', look, className)}>
      {icon && <Icon name={icon} size={17} />}{busy ? 'One moment…' : children}
    </button>
  )
}

export function IconButton({ icon, label, size = 19, className, ...rest }: { icon: string; label: string; size?: number } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return <button type="button" aria-label={label} title={label} {...rest} className={cx('icon-button', className)}><Icon name={icon} size={size} /></button>
}

export function Field({ label, hint, error, children }: { label: string; hint?: ReactNode; error?: string | null; children: (id: string) => ReactNode }) {
  const id = useId()
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      {children(id)}
      {error ? <p className="error" role="alert">{error}</p> : hint && <p className="hint">{hint}</p>}
    </div>
  )
}

export function TextField({ label, hint, error, ...rest }: { label: string; hint?: ReactNode; error?: string | null } & InputHTMLAttributes<HTMLInputElement>) {
  return <Field label={label} hint={hint} error={error}>{(id) => <input {...rest} id={id} aria-invalid={!!error} />}</Field>
}

export function Select<T extends string | number>({ value, options, onChange, label, id, disabled }: { value: T; options: { value: T; name: string }[]; onChange: (v: T) => void; label?: string; id?: string; disabled?: boolean }) {
  return (
    <span className="select">
      <select id={id} aria-label={label} disabled={disabled} value={value} onChange={(e) => onChange(options[e.target.selectedIndex].value)}>
        {/* What shows while the list is closed, so that a long name ends in dots. */}
        <button type="button"><span>{options.find((o) => o.value === value)?.name}</span></button>
        {options.map((o) => <option key={o.value} value={o.value}>{o.name}</option>)}
      </select>
      <Icon name="down" size={16} />
    </span>
  )
}

export function Check({ on, onChange, title, hint, disabled }: { on: boolean; onChange: (on: boolean) => void; title: string; hint?: ReactNode; disabled?: boolean }) {
  return (
    <label className={cx('check', disabled && 'off')}>
      <span><b>{title}</b>{hint && <small>{hint}</small>}</span>
      <input type="checkbox" checked={on} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
    </label>
  )
}

export function Tabs<T extends string>({ value, options, onChange, boxed }: { value: T; options: { value: T; name: string }[]; onChange: (v: T) => void; boxed?: boolean }) {
  return (
    <div className={boxed ? 'segments' : 'tabs'} role="tablist">
      {options.map((o) => <button key={o.value} type="button" role="tab" aria-selected={o.value === value} onClick={() => onChange(o.value)}>{o.name}</button>)}
    </div>
  )
}

export function Modal({ title, about, onClose, children, wide }: { title: string; about?: ReactNode; onClose: () => void; children: ReactNode; wide?: boolean }) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    if (!ref.current?.open) ref.current?.showModal()
    // autoFocus asks before the dialog shows, which does nothing, and then Close gets it.
    ref.current?.querySelector<HTMLElement>('[data-first]')?.focus()
  }, [])
  return (
    <dialog ref={ref} className={cx('modal', wide && 'wide')} aria-label={title} onClose={onClose} onMouseDown={(e) => { if (e.target === ref.current) ref.current?.close() }}>
      <div className="modal-in">
        <header><h2>{title}</h2><IconButton icon="close" label="Close" onClick={() => ref.current?.close()} /></header>
        {about && <p className="about">{about}</p>}
        {children}
      </div>
    </dialog>
  )
}

/** What can be done with something that was right-clicked, beside where that was. */
export function ContextMenu({ at, label, className, onClose, children }: { at: { x: number; y: number; above?: boolean }; label: string; className?: string; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const menu = ref.current!
    if (!menu.matches(':popover-open')) menu.showPopover()
    const { width, height } = menu.getBoundingClientRect()
    menu.style.left = `${Math.max(8, Math.min(at.x, innerWidth - width - 8))}px`
    menu.style.top = `${Math.max(8, Math.min(at.above ? at.y - height : at.y, innerHeight - height - 8))}px`
    menu.focus()
  }, [])
  // A click in the voice frame, or in another program, isn't seen here otherwise.
  useEffect(() => { window.addEventListener('blur', onClose); return () => window.removeEventListener('blur', onClose) }, [onClose])
  return (
    <div ref={ref} popover="auto" role="menu" tabIndex={-1} aria-label={label} className={cx('context-menu', className)} onContextMenu={(e) => { e.preventDefault(); e.stopPropagation() }}
      onToggle={(e) => { if (e.newState === 'closed') onClose() }}
      onKeyDown={(e) => {
        if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
        e.preventDefault()
        const all = [...ref.current!.querySelectorAll<HTMLElement>('button, input')]
        const now = all.indexOf(document.activeElement as HTMLElement)
        all[e.key === 'ArrowDown' ? (now + 1) % all.length : now <= 0 ? all.length - 1 : now - 1]?.focus()
      }}>
      <h2>{label}</h2>
      {children}
    </div>
  )
}

/** Something that can't be taken back is asked about first. */
/** A title on one line. One that is too long slides to its end and back while the mouse is on
 *  the card it's in (`.slides`). */
export function SlidingTitle({ children }: { children: string }) {
  const ref = useRef<HTMLElement>(null)
  useEffect(() => {
    const [box, text] = [ref.current!, ref.current!.firstElementChild as HTMLElement]
    const measure = () => {
      const over = text.getBoundingClientRect().width - box.clientWidth
      box.classList.toggle('long', over > 1)
      box.style.setProperty('--over', `${-Math.ceil(over)}px`)
      // As fast for a long one as for a short one, with time to read both ends.
      box.style.setProperty('--time', `${(1.4 + over / 60).toFixed(1)}s`)
    }
    const seen = new ResizeObserver(measure)
    seen.observe(box)
    seen.observe(text)
    return () => seen.disconnect()
  }, [])
  return <b ref={ref} className="sliding"><span>{children}</span></b>
}

export function Confirm({ title, text, yes, onYes, onClose }: { title: string; text: string; yes: string; onYes: () => Promise<unknown> | void; onClose: () => void }) {
  const [busy, setBusy] = useState(false)
  return (
    <Modal title={title} about={text} onClose={onClose}>
      <footer><Button onClick={onClose}>Cancel</Button><Button look="danger" busy={busy} onClick={async () => { setBusy(true); await onYes(); onClose() }}>{yes}</Button></footer>
    </Modal>
  )
}

const initials = (name: string) => name.split(/\s+/).filter(Boolean).slice(0, 2).map((w) => [...w][0]).join('').toUpperCase() || '?'
/** Behind white letters, and the same colors brighter for names, which are read on a dark page. */
const HUES = ['#5b8def', '#c95be0', '#e0705b', '#3fae7a', '#c99a2e', '#4fb0c6', '#8f7bf0', '#d65b8f']
const BRIGHT = ['#7fabff', '#df85f2', '#f78f7a', '#58d198', '#ecbb4b', '#6bcfe5', '#ab9bff', '#f380ae']
const hueOf = (id: number | string | null | undefined) => [...String(id ?? 0)].reduce((a, c) => (a * 31 + c.charCodeAt(0)) >>> 0, 7) % HUES.length
export const colorOf = (id: number | string | null | undefined) => HUES[hueOf(id)]
export const nameColorOf = (id: number | string | null | undefined) => BRIGHT[hueOf(id)]

/** What someone's picture moves in when the mouse is on it: their message, or their card. */
const CARDS = 'article, .coming, .comment, .person, .voice-person, .myself, .tile, .shot-card, .uploader'

/** A picture that moves stands still until the mouse is on the card it's in. With `play` it
 *  always moves. */
export function Avatar({ server, who, size = 36, dot, speaking, play }: { play?: boolean; server: string; who: { name?: string; username?: string | null; avatar_url?: string | null }; size?: number; dot?: 'online' | 'away' | 'hidden' | false; speaking?: boolean }) {
  const [bad, setBad] = useState<string | null>(null)
  const name = who.name || who.username || '?'
  const url = who.avatar_url
  const moves = !!url && /[?&]animated=1\b/.test(url)
  const ref = useRef<HTMLSpanElement>(null)
  const [over, setOver] = useState(false)
  // The one that is there, so that the still one stays until then.
  const [ready, setReady] = useState<string | null>(null)
  useEffect(() => {
    if (!moves || play) return
    const card = ref.current!.closest(CARDS) ?? ref.current!
    const [enter, leave] = [() => setOver(true), () => { setOver(false); setReady(null) }]
    // It can come up under the mouse, as a new message does.
    if (card.matches(':hover')) enter()
    card.addEventListener('mouseenter', enter)
    card.addEventListener('mouseleave', leave)
    return () => { card.removeEventListener('mouseenter', enter); card.removeEventListener('mouseleave', leave); leave() }
  }, [moves, play])
  const moving = moves && (play || over) ? media(server, `${pathOf(url)}&play=1`) : null
  return (
    <span ref={ref} className={cx('avatar', speaking && 'speaking')} style={{ width: size, height: size, fontSize: size * 0.38, background: url && bad !== url ? undefined : colorOf(who.username ?? name) }}>
      {url && bad !== url ? <img className={cx(!!moving && ready === moving && 'under')} src={url.startsWith('data:') ? url : media(server, pathOf(url))} alt="" onError={() => setBad(url)} /> : initials(name)}
      {moving && bad !== url && <img key={moving} className={cx('moving', ready !== moving && 'under')} src={moving} alt="" onLoad={() => setReady(moving)} />}
      {dot && <i className={dot} />}
    </span>
  )
}

export const ServerIcon = ({ name, picture, size = 46 }: { name: string; picture?: string | null; size?: number }) => (
  <span className={cx('server-icon', picture && 'picture')} style={{ width: size, height: size, fontSize: size * 0.35 }}>{picture ? <img src={picture} alt="" draggable={false} /> : initials(name)}</span>
)

/** A server may write its own address in front of a path. It is only ever asked itself. */
export function pathOf(url: string): string {
  if (!/^https?:/.test(url)) return url
  try { const u = new URL(url); return u.pathname + u.search } catch { return '/' }
}

export const Empty = ({ icon, title, children }: { icon: string; title: string; children?: ReactNode }) => (
  <div className="empty"><Icon name={icon} size={34} /><h2>{title}</h2>{children && <p>{children}</p>}</div>
)

export function duration(s: number) {
  const n = Math.max(0, Math.floor(s || 0))
  const two = (x: number) => String(x).padStart(2, '0')
  return n >= 3600 ? `${Math.floor(n / 3600)}:${two(Math.floor(n / 60) % 60)}:${two(n % 60)}` : `${two(Math.floor(n / 60))}:${two(n % 60)}`
}
export function bytes(n: number) {
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`
  if (n >= 1e6) return `${Math.round(n / 1e6)} MB`
  return `${Math.max(1, Math.round(n / 1e3))} KB`
}
export const day = (iso: string | null | undefined) => {
  if (!iso) return ''
  const d = new Date(iso)
  return d.toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: d.getFullYear() === new Date().getFullYear() ? undefined : 'numeric' })
}
/** The same with less: the day, or the month of another year. */
export const shortDay = (iso: string) => {
  const d = new Date(iso)
  return d.toLocaleDateString(undefined, d.getFullYear() === new Date().getFullYear() ? { month: 'short', day: 'numeric' } : { month: 'short', year: 'numeric' })
}
export const clock = (iso: string) => new Date(iso).toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })

/** Loads something for a screen, and again when `keys` change. */
/** With `as`, "<server>/<what>", what came the last time is there until the newest is. */
export function useLoad<T>(load: () => Promise<T>, keys: unknown[], as?: string): { data: T | null; error: string | null; reload: () => void; setData: (d: T) => void } {
  const [got, setGot] = useState<{ data: T | null; error: string | null }>(() => ({ data: keptOf<T>(as), error: null }))
  const [turn, setTurn] = useState(0)
  useEffect(() => {
    let here = true
    load().then((data) => { if (here) { keep(as, data); setGot({ data, error: null }) } }, (e) => here && setGot((g) => ({ data: g.data, error: e?.text ?? 'That didn\'t load. Try again.' })))
    return () => { here = false }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...keys, turn])
  return { ...got, reload: () => setTurn((t) => t + 1), setData: (data) => setGot({ data, error: null }) }
}

const STEP = 48

/** Shows a long list a stretch at a time, as it is scrolled. */
export function useStretch(length: number, keys: unknown[]) {
  const [count, setCount] = useState(STEP)
  const end = useRef<HTMLDivElement>(null)
  useEffect(() => setCount(STEP), keys)
  useEffect(() => {
    if (!end.current || count >= length) return
    const o = new IntersectionObserver((e) => { if (e[0].isIntersecting) setCount((c) => c + STEP) }, { rootMargin: '600px' })
    o.observe(end.current)
    return () => o.disconnect()
  }, [count, length, ...keys])
  return { count, end: <div ref={end} /> }
}

export const Loading = ({ error, retry }: { error?: string | null; retry?: () => void }) =>
  error ? <div className="empty"><Icon name="warn" size={34} /><h2>{error}</h2>{retry && <Button onClick={retry}>Try again</Button>}</div> : <div className="loading" role="status" aria-label="Loading" />
