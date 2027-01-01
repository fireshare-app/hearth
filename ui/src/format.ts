// Formats what is selected while a message is written: puts the signs of marks.ts around it, or
// takes them off. What comes out is always read back first, so that no sign is left showing.
import { type Look, type Mark, plain, QUOTE_SIGN, read, WORD } from './marks.ts' // With its ending, for the tests.

export type Format = Look | 'quote' | 'code' | 'block'
/** A message being written, and what is selected in it. */
export type Written = { text: string; from: number; to: number }

/** The second is for where the first would touch one that is there already, as in ***a* b**. */
const SIGNS: Record<Look, string[]> = { bold: ['**', '__'], italic: ['*', '_'], struck: ['~~'] }
const isLook = (f: Format): f is Look => f in SIGNS

type Placed = Exclude<Mark, { is: 'text' }>
/** With what is in others, but not in quotes: that is formatted as a text of its own. */
const all = (marks: Mark[]): Placed[] => marks.flatMap((m) => (m.is === 'text' ? [] : 'in' in m && m.is !== 'quote' ? [m, ...all(m.in)] : [m]))

/** The one of that kind that all of it is in. */
const around = ({ text, from, to }: Written, f: Format) => all(read(text)).find((m) => m.is === f && m.from <= from && m.to >= to)

/** Where the signs of one are. */
function signsOf(text: string, m: Placed): [number, number][] {
  const own = text.slice(m.from, m.to)
  const [open, close] = m.is === 'block' ? [own.match(/^```(?:[ \t]*[\w+#.-]*[ \t]*\n(?=[^]*[^\s`]))?/)![0].length, own.match(/\n?[ \t]*```$/)![0].length]
    : m.is === 'code' ? Array(2).fill(own.match(/^`+/)![0].length) : Array(2).fill(m.is === 'italic' ? 1 : 2)
  return [[m.from, m.from + open], [m.to - close, m.to]]
}

/** Without those parts of it. What was selected stays so. */
function cut({ text, from, to }: Written, parts: [number, number][]): Written {
  const moved = (at: number) => at - parts.reduce((n, [a, b]) => n + Math.max(0, Math.min(at, b) - a), 0)
  const left = [...parts].sort(([a], [b]) => b - a).reduce((t, [a, b]) => t.slice(0, a) + t.slice(b), text)
  return { text: left, from: moved(from), to: moved(to) }
}

const off = (w: Written, m: Placed) => cut(w, signsOf(w.text, m))

/** Without the spaces at its ends. */
function trimmed({ text, from, to }: Written): Written {
  while (from < to && /\s/.test(text[from])) from++
  while (to > from && /\s/.test(text[to - 1])) to--
  return { text, from, to }
}

function widened({ text, from, to }: Written, part: RegExp): Written {
  while (from > 0 && part.test(text[from - 1])) from--
  while (to < text.length && part.test(text[to])) to++
  return { text, from, to }
}

/** With all of whatever it has only a part of. Nothing can begin or end within a link or code. */
function whole(w: Written): Written {
  let { from, to } = w
  for (const m of all(read(w.text))) {
    const [apart, meets] = [m.is === 'link' || m.is === 'code' || m.is === 'block', m.from < to && m.to > from]
    const holds = (m.from <= from && m.to >= to) || (from <= m.from && to >= m.to)
    if (meets && (apart || !holds)) [from, to] = [Math.min(from, m.from), Math.max(to, m.to)]
  }
  return { text: w.text, from, to }
}

function put({ text, from, to }: Written, open: string, close = open): Written {
  return { text: text.slice(0, from) + open + text.slice(from, to) + close + text.slice(to), from: from + open.length, to: to + open.length }
}

function on(w: Written, look: Look): Written | null {
  const now = trimmed(w)
  const says = plain(read(w.text))
  // Signs in the middle of a word are only text, and so are some beside a slash, say.
  for (const wider of [now, widened(now, WORD), widened(now, /\S/)].map(whole)) {
    const inside = all(read(wider.text)).filter((m) => m.is === look && m.from >= wider.from && m.to <= wider.to)
    const clean = cut(wider, inside.flatMap((m) => signsOf(wider.text, m)))
    for (const sign of SIGNS[look]) {
      const next = put(clean, sign)
      if (around(next, look) && plain(read(next.text)) === says) return next
    }
  }
  return null
}

function code(w: Written): Written | null {
  const now = trimmed(w)
  for (const wider of [now, widened(now, WORD)]) {
    const words = wider.text.slice(wider.from, wider.to)
    const next = put(wider, words.includes('`') ? '``' : '`')
    const made = around(next, 'code')
    if (made && 'text' in made && made.text === words) return next
  }
  return null
}

function block(w: Written): Written | null {
  let now = w
  // Nothing else can be around a block.
  for (const f of ['bold', 'italic', 'struck', 'code'] as const) {
    const m = around(now, f)
    if (m) now = off(now, m)
  }
  now = whole(trimmed(now))
  // The first line stays as far in as it was.
  while (/[ \t]/.test(now.text[now.from - 1] ?? '')) now = { ...now, from: now.from - 1 }
  if (now.from > 0 && now.text[now.from - 1] !== '\n') now = trimmed(now)
  if (now.text.slice(now.from, now.to).includes('```')) return null
  const before = now.from > 0 && now.text[now.from - 1] !== '\n' ? '\n' : ''
  const after = now.to < now.text.length && now.text[now.to] !== '\n' ? '\n' : ''
  const next = put(now, `${before}\`\`\`\n`, `\n\`\`\`${after}`)
  return around(next, 'block') ? next : null
}

// ---- quotes ----------------------------------------------------------------------------------------

type Quote = Extract<Mark, { is: 'quote' }>
const quotesIn = (text: string) => read(text).filter((m) => m.is === 'quote')
const quoteOf = (w: Written) => quotesIn(w.text).find((q) => q.from <= w.from && q.to >= w.to)
const quoteSigns = (text: string, q: Quote) =>
  [...text.slice(q.from, q.to).matchAll(QUOTE_SIGN)].map((m): [number, number] => [q.from + m.index, q.from + m.index + m[0].length])

/** With "> " where those lines begin. */
function signed({ text, from, to }: Written, lines: number[]): Written {
  const before = (at: number) => 2 * lines.filter((l) => l <= at).length
  const left = [...lines].reverse().reduce((t, at) => `${t.slice(0, at)}> ${t.slice(at)}`, text)
  return { text: left, from: from + before(from), to: to + before(to) }
}
const linesOf = (text: string, from = 0, to = text.length) => [from, ...[...text.slice(from, to).matchAll(/\n/g)].map((m) => from + m.index + 1)]

/** What a quote says, as if that were all there is. */
const innerOf = (w: Written, q: Quote) =>
  cut({ text: w.text.slice(q.from, q.to), from: w.from - q.from, to: w.to - q.from }, quoteSigns(w.text, q).map(([a, b]) => [a - q.from, b - q.from]))

function inQuote(w: Written, q: Quote, act: (inner: Written) => Written | null): Written | null {
  const next = act(innerOf(w, q))
  const back = next && signed(next, linesOf(next.text))
  return back && { text: w.text.slice(0, q.from) + back.text + w.text.slice(q.to), from: q.from + back.from, to: q.from + back.to }
}

/** Whole lines are quoted, with all of what goes on in the next ones. */
function quote(w: Written): Written | null {
  const marks = all(read(w.text))
  let { from, to } = w
  for (let was = ''; was !== `${from} ${to}`;) {
    was = `${from} ${to}`
    for (const m of marks) if (m.from < to && m.to > from) [from, to] = [Math.min(from, m.from), Math.max(to, m.to)]
    from = w.text.slice(0, from).lastIndexOf('\n') + 1
    const end = w.text.indexOf('\n', to)
    to = end < 0 ? w.text.length : end
  }
  const quotes = marks.filter((m) => m.is === 'quote')
  const next = signed(w, linesOf(w.text, from, to).filter((l) => !quotes.some((q) => q.from <= l && q.to >= l)))
  return isOn(next, 'quote') ? next : null
}

// ---- all of them -----------------------------------------------------------------------------------

/** A part of a message that is read the same without the rest of it: a block of code, what a
 *  quote says, or a paragraph between those. `w` is that part alone, from `start` to `end`. */
type Piece = { is: 'block' | 'quote' | 'paragraph'; start: number; end: number; w: Written }

/** Those that something is selected in. */
function pieces({ text, from, to }: Written): Piece[] {
  const out: Piece[] = []
  const add = (is: Piece['is'], start: number, end: number, q?: Quote) => {
    const now = trimmed({ text, from: Math.max(from, start), to: Math.min(to, end) })
    if (now.from < now.to) out.push({ is, start, end, w: q ? innerOf(now, q) : { text: text.slice(start, end), from: now.from - start, to: now.to - start } })
  }
  let at = 0
  const paragraphs = (end: number) => {
    const first = at
    for (const m of text.slice(first, end).matchAll(/\n[ \t]*\n|$/g)) {
      add('paragraph', at, first + m.index)
      at = first + m.index + m[0].length
    }
  }
  for (const m of read(text)) {
    if (m.is !== 'quote' && m.is !== 'block') continue
    paragraphs(m.from)
    add(m.is, m.from, m.to, m.is === 'quote' ? m : undefined)
    at = m.to
  }
  paragraphs(text.length)
  return out
}

export function isOn(w: Written, f: Format): boolean {
  const all = pieces(w)
  if (f === 'quote') return all.length > 0 && all.every((p) => p.is === 'quote')
  if (!isLook(f)) {
    const now = trimmed(w)
    const q = quoteOf(now)
    return q ? isOn(innerOf(now, q), f) : !!around(now, f)
  }
  // Code has no looks.
  const parts = all.filter((p) => p.is !== 'block')
  return parts.length > 0 && parts.every((p) => (p.is === 'quote' ? isOn(p.w, f) : around(p.w, f)))
}

/** Bold, italic or struck out, or no longer so. */
function look(w: Written, f: Look, wanted: boolean): Written | null {
  const one = (p: Piece): Written | null => {
    if (p.is === 'block') return null
    if (p.is === 'quote') {
      const next = look(p.w, f, wanted)
      return next && signed(next, linesOf(next.text))
    }
    const m = around(p.w, f)
    return wanted ? (m ? null : on(p.w, f)) : m ? off(p.w, m) : null
  }
  const parts = pieces(w)
  let next: Written | null = null
  // From the last, so that the places of those before it stay right.
  for (const p of parts.reverse()) {
    const now = one(p)
    const text: string = next?.text ?? w.text
    if (now) next = { text: text.slice(0, p.start) + now.text + text.slice(p.end), from: p.start + now.from, to: p.start + now.to }
  }
  // With more than one, all of it stays selected.
  return next && parts.length > 1 ? { text: next.text, from: w.from, to: w.to + next.text.length - w.text.length } : next
}

/** With that format, or without it if all of it had that. Null where it can't have it. */
export function toggle(w: Written, f: Format): Written | null {
  const now = trimmed(w)
  if (now.from === now.to) return null
  const was = isOn(w, f)
  if (f === 'quote') {
    if (!was) return quote(now)
    return cut(now, quotesIn(w.text).filter((q) => q.from < now.to && q.to > now.from).flatMap((q) => quoteSigns(w.text, q)))
  }
  if (isLook(f)) return look(w, f, !was)
  const q = quoteOf(now)
  if (q) return inQuote(now, q, (inner) => toggle(inner, f))
  if (was) return off(now, around(now, f)!)
  return f === 'block' || w.text.slice(now.from, now.to).includes('\n') ? block(w) : code(w)
}
