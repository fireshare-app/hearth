// What a message shows: its words, in place of a link to a clip or picture that itself, and
// what its other links are of.
import { type ReactNode, useEffect, useState } from 'react'
import { call, host, media } from './bridge'
import { Icon } from './icons'
import { MediaCard } from './MediaCard'
import { PageCard, type PageInfo } from './PageCard'
import { hidePreview, open, useStore } from './store'
import { LINK, Words } from './TextRoom'
import type { Attached, Message } from './types'
import { IconButton, SlidingTitle } from './ui'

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

const isPage = (c: Card | PageInfo): c is PageInfo => 'plays' in c

const looked = new Map<string, Promise<Card | PageInfo | null>>()
/** Asked for once each time the app runs, unless there was nothing to be had. */
function look(link: string) {
  const found = looked.get(link) ?? call<Card | PageInfo>('link_card', { link }).catch(() => { looked.delete(link); return null })
  looked.set(link, found)
  return found
}

function useCards(links: string[]) {
  const [cards, setCards] = useState<Record<string, Card | PageInfo>>({})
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

/** Names the preview of a link in a message, in a few letters: links can be long. */
const nameOf = (server: string, m: Message, link: string) => `${server}/${m.id}/${[...link].reduce((a, c) => (a * 31 + c.charCodeAt(0)) >>> 0, 7).toString(36)}`

/** A preview, with a button beside it to hide it, where it covers nothing of a player. */
function Preview({ which, link, card }: { which: string; link: string; card: Card | PageInfo }) {
  const hidden = useStore((s) => !!s.settings.hidden_previews?.includes(which))
  if (hidden) return <button type="button" className="preview-hidden" title={`Show the preview of ${link}`} onClick={() => hidePreview(which, false)}><Icon name="eye" size={15} />Show preview<small>{card.shown}</small></button>
  return (
    <div className="preview">
      {isPage(card) ? <PageCard page={card} /> : <FarCard card={card} />}
      <IconButton icon="close" size={15} label="Hide preview, only for you" onClick={() => hidePreview(which, true)} />
    </div>
  )
}

/** `before` goes in front of the words, and is there without them too. */
export function Said({ server, m, before }: { server: string; m: Message; before?: ReactNode }) {
  const origin = useStore((s) => s.servers.find((x) => x.id === server)?.origin)
  const text = m.text ?? ''
  const previews = useStore((s) => s.settings.link_previews ?? true)
  const links = [...new Set([...text.matchAll(LINK)].map((x) => x[0]))].filter((link) => URL.canParse(link))
  const here = links.flatMap((link) => { const page = pageOf(link); return page && page.origin === origin && page.kind !== 'some' ? [{ link, ...page }] : [] }).slice(0, MOST)
  const far = previews ? links.filter((link) => new URL(link).origin !== origin).slice(0, MOST - here.length) : []
  const cards = useCards(far)
  const hidden = useStore((s) => s.settings.hidden_previews)
  const found = far.flatMap((link) => (cards[link] ? [{ link, card: cards[link], which: nameOf(server, m, link) }] : []))

  // A link to a clip gives way to its card once there is one. To a page it stays: where that goes is for the link to say.
  const shown = new Set([...here.map((p) => p.link), ...found.filter((f) => !isPage(f.card) && !hidden?.includes(f.which)).map((f) => f.link)])
  const words = shown.size ? text.replace(LINK, (link) => (shown.has(link) ? '' : link)).replace(/[ \t]+\n/g, '\n').replace(/\n{3,}/g, '\n\n').trim() : text
  const own = here.map((p): Attached => ({ type: p.kind as Attached['type'], id: p.id })).filter((a, i, list) => a.id !== m.media?.id && list.findIndex((b) => b.id === a.id) === i)
  return (
    <>
      {(words || before || (text && m.edited_at)) && <p className="text selectable">{before}<Words text={words} server={server} />{m.edited_at && <small> (edited)</small>}</p>}
      {m.media && <MediaCard server={server} media={m.media} by={m.username} />}
      {own.map((a) => <MediaCard key={a.id} server={server} media={a} by={m.username} />)}
      {found.map((f) => <Preview key={f.link} {...f} />)}
    </>
  )
}
