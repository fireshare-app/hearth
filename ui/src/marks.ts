// The little formatting there is in messages: **bold**, *italic*, ~~struck out~~, `code`,
// blocks of code between lines of ```, and quotes on lines that begin with "> ". Headings, lists, pictures and links under other words are
// left as they were typed, on purpose: nobody can shout with them, or hide where a link goes.
// What isn't clearly meant as formatting stays text too, such as 2*3*4, snake_case, C:\_old or -_-

export const LINK = /https?:\/\/[^\s<>"]+[^\s<>".,;:!?)\]'}]/g
const LINK_HERE = new RegExp(LINK.source, 'y')

export type Look = 'bold' | 'italic' | 'struck'
/** Where it is in the message, its signs included. */
type Place = { from: number; to: number }
export type Mark =
  /** `before` is the character in front of it in the message, if there is one. */
  | { is: 'text'; text: string; before: string }
  | { is: 'link' | 'code' | 'block'; text: string } & Place
  | { is: Look; in: Mark[] } & Place
  /** The places of what is in it are those in its own words, without the "> " of each line. */
  | { is: 'quote'; in: Mark[] } & Place

const LOOKS: Record<string, Look[]> = {
  '*': ['italic'], '**': ['bold'], '***': ['bold', 'italic'], _: ['italic'], __: ['bold'], ___: ['bold', 'italic'], '~~': ['struck'],
}

/** Part of a word, in a script that has spaces between its words. */
export const WORD = /\p{N}|(?![\p{sc=Han}\p{sc=Hiragana}\p{sc=Katakana}\p{sc=Hangul}\p{sc=Thai}])\p{L}/u
const SAYS = /[\p{L}\p{N}\p{Extended_Pictographic}]/u

/** How often the character at a place comes in a row there. */
function runAt(text: string, at: number) {
  let to = at + 1
  while (text[to] === text[at]) to++
  return to - at
}

type Found = { mark: Mark; to: number }

/** The code between two ```, without the name of its language. */
function codeOf(inner: string) {
  if (!inner.includes('\n')) return inner.trim()
  const code = inner.replace(/^[ \t]*[\w+#.-]*[ \t]*\n/, '').replace(/^(?:[ \t]*\n)+/, '').trimEnd()
  return code || inner.trim()
}

/** Lines that begin with "> ". Those of it with nothing more to them can be only ">". */
const QUOTED = />[ \t]+[^\s][^\n]*(?:\n>(?:[ \t][^\n]*)?(?=\n|$))*/y
export const QUOTE_SIGN = /^>[ \t]?/gm

/** A quote that begins right there. There are none within others. */
function quoteAt(text: string, at: number): Found | null {
  if (text[at] !== '>' || (at > 0 && text[at - 1] !== '\n')) return null
  QUOTED.lastIndex = at
  const own = QUOTED.exec(text)?.[0]
  if (!own) return null
  const words = own.replace(QUOTE_SIGN, '').trimEnd()
  const to = at + own.length
  // As with a block, the end of its last line would leave an empty one.
  return { mark: { is: 'quote', in: parse(words, 0, words.length, [], true), from: at, to }, to: to + (text[to] === '\n' ? 1 : 0) }
}

/** A link or code that begins right there. Nothing in those is formatting. */
function wholeAt(text: string, at: number): Found | null {
  if (text[at] === 'h') {
    LINK_HERE.lastIndex = at
    const link = LINK_HERE.exec(text)?.[0]
    return link ? { mark: { is: 'link', text: link, from: at, to: at + link.length }, to: at + link.length } : null
  }
  if (text[at] !== '`') return null
  const run = runAt(text, at)
  const from = at + run
  if (run === 3) {
    const end = text.indexOf('```', from)
    const code = end < 0 ? '' : codeOf(text.slice(from, end))
    // A block is on lines of its own already: the end of the line it closes on would leave an empty one.
    return code ? { mark: { is: 'block', text: code, from: at, to: end + 3 }, to: end + 3 + (text[end + 3] === '\n' ? 1 : 0) } : null
  }
  // Some write it as an apostrophe.
  if (run > 3 || WORD.test(text[at - 1] ?? '')) return null
  for (let i = from; i < text.length && text[i] !== '\n';) {
    if (text[i] !== '`') { i++; continue }
    const ends = runAt(text, i)
    if (ends !== run) { i += ends; continue }
    const code = text.slice(from, i)
    return code.trim() ? { mark: { is: 'code', text: code.replace(/^ (.*) $/, '$1'), from: at, to: i + run }, to: i + run } : null
  }
  return null
}

function opens(text: string, at: number, run: number) {
  const before = text[at - 1] ?? ''
  const after = text[at + run] ?? ' '
  // Paths, and for "_" faces as well.
  return !/[\s)\]},;]/.test(after) && !WORD.test(before) && !(text[at] === '_' ? /[\\/^=<>.:;@#-]/ : /[\\/]/).test(before)
}
const closes = (text: string, at: number, run: number) => !/[\s([{]/.test(text[at - 1]) && !WORD.test(text[at + run] ?? '')

/** What is bold, italic or struck out from there on. `none` knows up to where nothing closes which. */
function lookAt(text: string, at: number, inside: Look[], none: Map<string, number>): Found | null {
  const run = runAt(text, at)
  const by = text.slice(at, at + run)
  const looks = LOOKS[by]
  const from = at + run
  if (!looks || looks.some((l) => inside.includes(l)) || !opens(text, at, run) || (none.get(by) ?? 0) > from) return null
  let i = from
  while (i < text.length) {
    const whole = wholeAt(text, i)
    if (whole?.mark.is === 'block') break
    if (whole) {
      // In **https://example.com** the link ends where the bold does.
      const over = whole.mark.is === 'link' ? whole.mark.text.match(/[*_~]*$/)![0].length : 0
      i = whole.to - over
      continue
    }
    if (text[i] === '\n' && /^\n(?:[ \t]*\n|>[ \t]+\S)/.test(text.slice(i, i + 80))) break
    if (text[i] !== by[0]) { i++; continue }
    const ends = runAt(text, i)
    // In **one *two*** the last two are this one's.
    if ((ends === run || (ends === 3 && run < 3)) && closes(text, i, ends)) {
      const end = i + ends - run
      if (!(run === 1 ? SAYS : /[^\s*_~]/).test(text.slice(from, end))) return null
      const within = parse(text, from, end, [...inside, ...looks])
      const to = end + run
      // Of three signs, the outer two are for bold.
      const mark = looks.reduceRight<Mark[]>((list, is, i) => [{ is, in: list, from: at + i * 2, to: to - i * 2 }], within)[0]
      return { mark, to }
    }
    i += ends
  }
  none.set(by, i)
  return null
}

function parse(all: string, from: number, end: number, inside: Look[], quoted = false): Mark[] {
  const text = all.slice(0, end)
  const none = new Map<string, number>()
  const out: Mark[] = []
  let [at, said] = [from, from]
  const say = () => { if (at > said) out.push({ is: 'text', text: text.slice(said, at), before: text[said - 1] ?? '' }) }
  while (at < end) {
    const look = '*_~'.includes(text[at])
    const found = look ? lookAt(text, at, inside, none) : wholeAt(text, at) ?? (quoted || inside.length ? null : quoteAt(text, at))
    if (found) {
      say()
      out.push(found.mark)
      at = said = found.to
    } else at += look || text[at] === '`' ? runAt(text, at) : 1
  }
  say()
  return out
}

export const read = (text: string) => parse(text, 0, text.length, [])

/** Tabs as spaces, while writing: on the way to others a tab is lost, and with it how code is indented. */
export function spaced(text: string, most: number) {
  const wide = text.replace(/\t/g, '    ')
  return wide.length <= most ? wide : text.replace(/\t/g, ' ')
}

/** Only its links, for what Fireshare's website shows as it was typed. */
export function bare(text: string): Mark[] {
  const out: Mark[] = []
  let from = 0
  const say = (to: number) => { if (to > from) out.push({ is: 'text', text: text.slice(from, to), before: text[from - 1] ?? '' }) }
  for (const m of text.matchAll(LINK)) {
    say(m.index)
    out.push({ is: 'link', text: m[0], from: m.index, to: m.index + m[0].length })
    from = m.index + m[0].length
  }
  say(text.length)
  return out
}

export const linksIn = (marks: Mark[]): string[] => [...new Set(marks.flatMap((m) => ('in' in m ? linksIn(m.in) : m.is === 'link' ? [m.text] : [])))]

/** The same without some of its links, and without the gaps they would leave. A quote stays whole. */
export function without(marks: Mark[], links: Set<string>): Mark[] {
  const left = (list: Mark[]) => {
    const out: Mark[] = []
    for (const m of list) {
      if (m.is === 'link' && links.has(m.text)) continue
      const last = out.at(-1)
      if (m.is === 'text' && last?.is === 'text') out[out.length - 1] = { ...last, text: last.text + m.text }
      else if (!('in' in m) || m.is === 'quote') out.push(m)
      else {
        const within = left(m.in)
        if (within.some((x) => x.is !== 'text' || x.text.trim())) out.push({ ...m, in: within })
      }
    }
    return out.map((m) => (m.is === 'text' ? { ...m, text: m.text.replace(/[ \t]+\n/g, '\n').replace(/\n{3,}/g, '\n\n') } : m))
  }
  return left(marks).map((m, i, all) => {
    if (m.is !== 'text') return m
    const text = i ? m.text : m.text.trimStart()
    return { ...m, text: i === all.length - 1 ? text.trimEnd() : text }
  }).filter((m) => m.is !== 'text' || m.text)
}

/** The words alone, for where there is no formatting. */
export const plain = (marks: Mark[], words = (text: string, _before: string) => text): string =>
  marks.map((m, i) => {
    const says = 'in' in m ? plain(m.in, words) : m.is === 'text' ? words(m.text, m.before) : m.text
    const own = m.is === 'quote' ? `“${says}”` : says
    return (m.is === 'quote' || m.is === 'block') && i < marks.length - 1 ? `${own}\n` : own
  }).join('')
