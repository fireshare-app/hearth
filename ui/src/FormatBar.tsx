// A small bar over what is selected in a message being written, to format it with.
import { type RefObject, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { MAC } from './bridge'
import { type Format, isOn, toggle, type Written } from './format'
import { Icon } from './icons'
import { note } from './store'
import { cx } from './ui'

const CTRL = MAC ? '⌘' : 'Ctrl+'
const ALL: { f: Format; icon: string; name: string; keys?: string }[] = [
  { f: 'bold', icon: 'bold', name: 'Bold', keys: `${CTRL}B` },
  { f: 'italic', icon: 'italic', name: 'Italic', keys: `${CTRL}I` },
  { f: 'struck', icon: 'struck', name: 'Strikethrough', keys: MAC ? '⇧⌘X' : 'Ctrl+Shift+X' },
  { f: 'quote', icon: 'quote', name: 'Quote' },
  { f: 'code', icon: 'code', name: 'Code', keys: `${CTRL}E` },
  { f: 'block', icon: 'code-block', name: 'Code block' },
]
const asked = (e: KeyboardEvent): Format | undefined => {
  if (!(MAC ? e.metaKey : e.ctrlKey) || e.altKey) return
  const key = e.key.toLowerCase()
  return e.shiftKey ? ({ x: 'struck' } as const)[key as 'x'] : ({ b: 'bold', i: 'italic', e: 'code' } as const)[key as 'b']
}

/** Where the first line of what is selected is on the screen. A field doesn't tell, so the same
 *  text is laid out the same way beside it for a moment. */
function placeOf(box: HTMLTextAreaElement, { text, from, to }: Written) {
  const style = getComputedStyle(box)
  const copy = document.createElement('div')
  for (const p of ['font', 'letterSpacing', 'padding', 'tabSize'] as const) copy.style[p] = style[p]
  Object.assign(copy.style, { position: 'fixed', top: '0', left: '0', visibility: 'hidden', boxSizing: 'border-box', width: `${box.clientWidth}px`, whiteSpace: 'pre-wrap', overflowWrap: 'break-word' })
  const part = document.createElement('span')
  part.textContent = text.slice(from, to)
  copy.append(text.slice(0, from), part, text.slice(to))
  document.body.append(copy)
  const line = [...part.getClientRects()].find((r) => r.width > 0) ?? part.getBoundingClientRect()
  copy.remove()
  const field = box.getBoundingClientRect()
  const top = field.top + box.clientTop + line.top - box.scrollTop
  // Scrolled out of the field, it's at the edge where it went.
  const within = (y: number) => Math.max(field.top, Math.min(y, field.bottom))
  return { x: field.left + box.clientLeft + line.left + line.width / 2, top: within(top), bottom: within(top + line.height) }
}

/** Puts it in the field as if it were typed, so that Ctrl+Z takes it back. */
function write(box: HTMLTextAreaElement, next: Written) {
  const was = box.value
  if (next.text.length > box.maxLength && box.maxLength >= 0) return note('There\'s no room left in this message for that.', true)
  let [start, end] = [0, 0]
  while (start < was.length && was[start] === next.text[start]) start++
  while (end < Math.min(was.length, next.text.length) - start && was.at(-1 - end) === next.text.at(-1 - end)) end++
  box.focus()
  box.setSelectionRange(start, was.length - end)
  const put = next.text.slice(start, next.text.length - end)
  document.execCommand(put ? 'insertText' : 'delete', false, put)
  box.setSelectionRange(next.from, next.to)
}

export function FormatBar({ box }: { box: RefObject<HTMLTextAreaElement | null> }) {
  const [at, setAt] = useState<(Written & ReturnType<typeof placeOf>) | null>(null)
  const ref = useRef<HTMLDivElement>(null)
  const act = (f: Format) => {
    const b = box.current
    const next = b && toggle({ text: b.value, from: b.selectionStart, to: b.selectionEnd }, f)
    if (next) write(b, next)
  }

  useEffect(() => {
    let dragging = false
    const look = () => {
      const b = box.current
      if (!b || dragging || document.activeElement !== b || !b.value.slice(b.selectionStart, b.selectionEnd).trim()) return setAt(null)
      const now = { text: b.value, from: b.selectionStart, to: b.selectionEnd }
      setAt({ ...now, ...placeOf(b, now) })
    }
    const down = (e: PointerEvent) => { if (e.target === box.current) { dragging = true; setAt(null) } }
    // A click on what was selected lets go of it only after this.
    const up = () => { if (dragging) { dragging = false; setTimeout(look) } }
    const key = (e: KeyboardEvent) => {
      const f = document.activeElement === box.current ? asked(e) : undefined
      if (f) { e.preventDefault(); act(f) }
    }
    const on: [EventTarget, string, (e: never) => void][] = [
      [document, 'selectionchange', look], [document, 'focusin', look], [document, 'focusout', look], [document, 'keydown', key],
      [window, 'pointerdown', down], [window, 'pointerup', up], [window, 'pointercancel', up], [window, 'resize', look], [window, 'scroll', look],
    ]
    for (const [where, what, then] of on) where.addEventListener(what, then as EventListener, true)
    return () => { for (const [where, what, then] of on) where.removeEventListener(what, then as EventListener, true) }
  }, [])

  const can = useMemo(() => at && ALL.map(({ f }) => ({ on: isOn(at, f), off: !toggle(at, f) })), [at?.text, at?.from, at?.to])
  useLayoutEffect(() => {
    const bar = ref.current
    if (!at || !bar) return
    if (!bar.matches(':popover-open')) bar.showPopover()
    const { width, height } = bar.getBoundingClientRect()
    bar.style.left = `${Math.max(8, Math.min(at.x - width / 2, innerWidth - width - 8))}px`
    bar.style.top = `${at.top - height - 6 >= 8 ? at.top - height - 6 : at.bottom + 6}px`
  }, [at])
  if (!at || !can) return null
  return (
    // The field stays the one that is written in.
    <div ref={ref} popover="manual" role="toolbar" aria-label="Format what is selected" className="format-bar" onMouseDown={(e) => e.preventDefault()}>
      {ALL.map(({ f, icon, name, keys }, i) => (
        <button key={f} type="button" tabIndex={-1} aria-label={name} title={keys ? `${name} (${keys})` : name} aria-pressed={can[i].on} disabled={can[i].off} className={cx(can[i].on && 'on')} onClick={() => act(f)}><Icon name={icon} size={17} /></button>
      ))}
    </div>
  )
}
