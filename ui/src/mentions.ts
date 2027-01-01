// "@username" in what is said in rooms. A username never changes, so that is what a message
// holds, and it shows as the name its person goes by now.
import { plain, read } from './marks'
import type { Person } from './types'

/** As in the server's api/rooms.py. */
const MENTION = /(?<![A-Za-z0-9_./@-])@([A-Za-z0-9](?:[A-Za-z0-9_.-]*[A-Za-z0-9])?)/g
const LINKS = /https?:\/\/[^\s<>"]+/g

const known = (people: Person[], username: string) => people.find((p) => p.username.toLowerCase() === username.toLowerCase())

/** Text without links, in pieces: words, and the people mentioned between them. `before` is the
 *  character in front of it in the message. */
export function split(text: string, people: Person[], before = ''): (string | Person)[] {
  const out: (string | Person)[] = []
  let from = 0
  for (const m of text.matchAll(MENTION)) {
    if (!m.index && /[A-Za-z0-9_./@-]/.test(before)) continue
    const who = known(people, m[1])
    if (!who) continue
    out.push(text.slice(from, m.index), who)
    from = m.index + m[0].length
  }
  out.push(text.slice(from))
  return out.filter((x) => x !== '')
}

/** A message as plain words, for where nothing in it can be clicked or formatted. */
export const spoken = (text: string, people: Person[]) =>
  plain(read(text), (words, before) => split(words, people, before).map((x) => (typeof x === 'string' ? x : `@${x.name}`)).join(''))

export const mentions = (text: string | undefined, username: string | undefined) =>
  !!text && !!username && [...text.replace(LINKS, ' ').matchAll(MENTION)].some((m) => m[1].toLowerCase() === username.toLowerCase())

// ---- while writing ---------------------------------------------------------------------------------

/** The "@" being written right before the caret, and what follows it so far. */
export function asked(text: string, caret: number): { from: number; name: string } | null {
  const m = text.slice(0, caret).match(/(?<![A-Za-z0-9_./@-])@([\p{L}\p{N}_.-]{0,32})$/u)
  return m && { from: m.index!, name: m[1] }
}

const MOST = 8
/** Whom that could be: names that begin with it first, and of those who is online. */
export function fitting(people: Person[], name: string, me: number | undefined): Person[] {
  const q = name.toLowerCase()
  const rank = (p: Person) => {
    const [user, shown] = [p.username.toLowerCase(), p.name.toLowerCase()]
    if (user === q) return 0
    if (user.startsWith(q) || shown.split(/\s+/).some((w) => w.startsWith(q))) return 1
    return user.includes(q) || shown.includes(q) ? 2 : 3
  }
  return people.filter((p) => p.id !== me).map((p) => ({ p, at: rank(p) })).filter((x) => x.at < 3)
    .sort((a, b) => a.at - b.at || +b.p.online - +a.p.online || a.p.name.localeCompare(b.p.name)).slice(0, MOST).map((x) => x.p)
}
