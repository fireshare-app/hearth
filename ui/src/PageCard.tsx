// What a link to some page is of: its picture, its name and a few words, and the video in it.
import { useState } from 'react'
import { host, MAC, media } from './bridge'
import { Icon } from './icons'
import { cx } from './ui'

/** `in` is "frame" for a site's own player, and "file" for a video the app plays itself. */
export type PageInfo = {
  kind: 'page' | 'picture' | 'film'; link: string; shown: string; site: string; title: string; by: string; about: string
  picture: string | null; wide: boolean; ratio: number; plays: { in: 'frame' | 'file'; at: string } | null
}

const at = (key: string) => media('page', `/${key}`)

/** Nothing of a site's player is loaded until someone chooses to play it. On a Mac it opens in the
 *  browser: the app's window lets no other site in there, not even in a frame (`is_ours`). */
function Playing({ page }: { page: PageInfo }) {
  const [bad, setBad] = useState(false)
  const plays = page.plays!
  if (bad) return <span className="player bad"><Icon name="warn" size={22} />This video can't be played here<button type="button" className="as-link" onClick={() => host.openLink(page.link)}>Open in your browser</button></span>
  return plays.in === 'frame'
    // It gets a page of its own and no more: it can't open windows or lead this one elsewhere.
    ? <iframe className="player" title={page.title} src={plays.at} allow="autoplay; fullscreen; encrypted-media; picture-in-picture" referrerPolicy="strict-origin-when-cross-origin" sandbox="allow-scripts allow-same-origin allow-presentation" />
    : <video className="player" src={at(plays.at)} poster={page.picture ? at(page.picture) : undefined} controls autoPlay playsInline disablePictureInPicture controlsList="nodownload noremoteplayback" onError={() => setBad(true)} />
}

export function PageCard({ page }: { page: PageInfo }) {
  const [bad, setBad] = useState(false)
  const [playing, setPlaying] = useState(false)
  const show = () => host.openLink(page.link)
  const src = page.picture && !bad ? at(page.picture) : null
  if (page.kind === 'picture') return src && <button type="button" className="media-image page-image" data-link={page.link} title={`Open ${page.link}`} onClick={show}><img src={src} alt={page.title} loading="lazy" onError={() => setBad(true)} /></button>

  const picture = src && <img src={src} alt="" loading="lazy" draggable={false} onError={() => setBad(true)} />
  const large = !!page.plays || (page.wide && !!src)
  return (
    <div className={cx('page-card', large ? 'large' : 'low', page.plays && page.ratio < 1 && 'tall')} data-link={page.link}>
      {page.plays ? (
        <span className="picture" style={{ aspectRatio: page.ratio }}>
          {playing ? <Playing page={page} /> : <button type="button" aria-label={`Play ${page.title}`} onClick={() => (MAC && page.plays!.in === 'frame' ? show() : setPlaying(true))}>{picture}<i><Icon name="playing" size={28} /></i></button>}
        </span>
      ) : large && <button type="button" className="picture" tabIndex={-1} aria-hidden="true" onClick={show}>{picture}</button>}
      <button type="button" className="words" title={`Open ${page.link}`} onClick={show}>
        <span className="from"><Icon name="globe" size={14} />{page.site && page.site.toLowerCase() !== page.shown && <b>{page.site}</b>}<small>{page.shown}</small><Icon name="external" size={14} /></span>
        <b className="title">{page.title}</b>
        {page.by && <small className="by-whom">{page.by}</small>}
        {page.about && <small className="about">{page.about}</small>}
      </button>
      {!large && src && <button type="button" className="picture" tabIndex={-1} aria-hidden="true" onClick={show}>{picture}</button>}
    </div>
  )
}
