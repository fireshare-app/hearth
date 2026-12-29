// What a message shows: its words, and in place of a link to a clip or picture, that itself.
import { type ReactNode, useEffect, useState } from 'react'
import { call, host, media } from './bridge'
import { Icon } from './icons'
import { MediaCard } from './MediaCard'
import { open, useStore } from './store'
import { LINK, Words } from './TextRoom'
import type { Attached, Message } from './types'
import { SlidingTitle } from './ui'

/** The most that one message shows. The links after those stay links. */
const MOST = 4

type Card = { kind: 'video' | 'image'; id: string; title: string; about: string; site: string; shown: string; origin: string; link: string; picture: string }

const PAGES: Record<string, 'video' | 'image' | 'some'> = { w: 'video', watch: 'video', i: 'image', image: 'image', s: 'some' }
/** What a link to a clip's or picture's page on some Fireshare server is of, by its looks alone. */
function pageOf(link: string): { origin: string; kind: 'video' | 'image' | 'some'; id: string } | null {
  const url = URL.canParse(link) ? new URL(link) : null
  const [, what, id] = url?.pathname.match(/^\/(w|watch|i|image|s)\/([\w-]{6,64})\/?$/) ?? []
  return url && what ? { origin: url.origin, kind: PAGES[what], id } : null
}

const looked = new Map<string, Promise<Card | null>>()
/** Asked for once each time the app runs, unless there was nothing to be had. */
function look(link: string) {
  const found = looked.get(link) ?? call<Card>('link_card', { link }).catch(() => { looked.delete(link); return null })
  looked.set(link, found)
  return found
}

function useCards(links: string[]) {
  const [cards, setCards] = useState<Record<string, Card>>({})
  const key = links.join(' ')
  useEffect(() => {
    let here = true
    for (const link of links) void look(link).then((card) => { if (here && card) setCards((c) => ({ ...c, [link]: card })) })
    return () => { here = false }
  }, [key])
  return cards
}

/** One from another server, which says so before anything else. */
function FarCard({ card }: { card: Card }) {
  const [bad, setBad] = useState(false)
  const server = useStore((s) => s.servers.find((x) => x.origin === card.origin))
  const show = () => (server?.signed_in ? open(server.id, { at: card.kind, id: card.id }) : host.openLink(card.link))
  return (
    <button type="button" className="far-card slides" data-link={card.link} title={server?.signed_in ? `Open in ${server.name}` : `Open ${card.link}`} onClick={show}>
      <span className="from"><Icon name="globe" size={15} /><b>{card.shown}</b><small>Another server</small><Icon name={server?.signed_in ? 'library' : 'external'} size={15} /></span>
      <span className="what">
        <span className="picture">{bad ? <Icon name={card.kind} size={26} /> : <img src={media('link', `/${card.picture}`)} alt="" loading="lazy" onError={() => setBad(true)} />}{card.kind === 'video' && <i><Icon name="play" size={16} /></i>}</span>
        <span className="about"><SlidingTitle>{card.title}</SlidingTitle>{card.about && <small>{card.about}</small>}</span>
      </span>
    </button>
  )
}

/** `before` goes in front of the words, and is there without them too. */
export function Said({ server, m, before }: { server: string; m: Message; before?: ReactNode }) {
  const origin = useStore((s) => s.servers.find((x) => x.id === server)?.origin)
  const text = m.text ?? ''
  const all = [...new Set([...text.matchAll(LINK)].map((x) => x[0]))].flatMap((link) => { const page = pageOf(link); return page ? [{ link, ...page }] : [] })
  const here = all.filter((p) => p.origin === origin && p.kind !== 'some').slice(0, MOST)
  const far = all.filter((p) => p.origin !== origin && p.link.startsWith('https:')).slice(0, MOST - here.length)
  const cards = useCards(far.map((p) => p.link))

  // A link gives way to its card once there is one.
  const shown = new Set([...here.map((p) => p.link), ...far.filter((p) => cards[p.link]).map((p) => p.link)])
  const words = shown.size ? text.replace(LINK, (link) => (shown.has(link) ? '' : link)).replace(/[ \t]+\n/g, '\n').replace(/\n{3,}/g, '\n\n').trim() : text
  const own = here.map((p): Attached => ({ type: p.kind as Attached['type'], id: p.id })).filter((a, i, list) => a.id !== m.media?.id && list.findIndex((b) => b.id === a.id) === i)
  return (
    <>
      {(words || before || (text && m.edited_at)) && <p className="text selectable">{before}<Words text={words} />{m.edited_at && <small> (edited)</small>}</p>}
      {m.media && <MediaCard server={server} media={m.media} by={m.username} />}
      {own.map((a) => <MediaCard key={a.id} server={server} media={a} by={m.username} />)}
      {far.map((p) => cards[p.link] && <FarCard key={p.link} card={cards[p.link]} />)}
    </>
  )
}
