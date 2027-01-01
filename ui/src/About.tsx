// What a video or image in the library is: its game, its tags and collections, and its file.
import { useId, useState } from 'react'
import { host, media } from './bridge'
import { Icon } from './icons'
import { ask, go, has, note, useLive, useStore } from './store'
import type { Game, Image, Tag, Video } from './types'
import { bytes, pathOf, useLoad } from './ui'

/** What the server says about either, as far as this account may know it. Empty from one that doesn't have that. */
export type Around = {
  game?: (Game & { banner_url?: string | null; listed: boolean; videos: number; images: number }) | null
  collections?: { uuid: string; title: string }[]
  file?: { size: number | null; width: number | null; height: number | null; framerate: number | null; codec: string | null; name?: string; audio?: string[] }
  colors?: string[]
}
export function useAround(server: string, kind: 'video' | 'image', id: string, keys: unknown[]): Around {
  const there = has(useLive(server).me, 'media_context')
  return useLoad(() => (there ? ask<Around>(server, `/api/${kind}/${id}/context`).catch(() => ({})) : Promise.resolve({})), [server, kind, id, there, ...keys]).data ?? {}
}

const many = (n: number, what: string) => `${n.toLocaleString()} ${what}${n === 1 ? '' : 's'}`

/** Its game, with the way to the game's page. `game` is what is known of it without the server's count. */
export function GameLine({ server, around, game }: { server: string; around: Around; game: Game | null }) {
  const [bad, setBad] = useState<string[]>([])
  const now = around.game
  const of = now ?? game
  if (!of) return null
  const art = [of.hero_url, now?.banner_url].find((u) => u && !bad.includes(u))
  const count = now ? [now.videos && many(now.videos, 'video'), now.images && many(now.images, 'image')].filter(Boolean).join(', ') : ''
  const inside = <>{art ? <img src={media(server, pathOf(art))} alt="" draggable={false} onError={() => setBad((b) => [...b, art])} /> : <i><Icon name="pad" size={22} /></i>}<span><b>{of.name}</b>{count && <small>{count}</small>}</span></>
  return !of.steamgriddb_id || now?.listed === false ? <div className="game-line">{inside}</div>
    : <button type="button" className="game-line" title={of.name} onClick={() => go({ at: 'game', id: of.steamgriddb_id })}>{inside}<Icon name="next" size={18} /></button>
}

/** Its tags, and the collections it is in, which are on the website. */
export function Chips({ server, tags, around }: { server: string; tags: Tag[]; around: Around }) {
  const origin = useStore((s) => s.servers.find((x) => x.id === server)?.origin)
  const collections = around.collections ?? []
  if (!tags.length && !collections.length) return null
  return (
    <div className="tags">
      {tags.map((t) => <span key={t.id} className="tag-chip" style={{ background: t.color ?? undefined }}>{t.name}</span>)}
      {collections.map((c) => <button key={c.uuid} type="button" className="tag-chip collection" title={`In the collection ${c.title}. Opens on the website.`} onClick={() => host.openLink(`${origin}/collections/${c.uuid}`)}><Icon name="library" size={14} />{c.title}</button>)}
    </div>
  )
}

const SHAPES: [number, string][] = [[16 / 9, '16:9'], [21 / 9, '21:9'], [64 / 27, '21:9'], [32 / 9, '32:9'], [4 / 3, '4:3'], [3 / 2, '3:2'], [1, '1:1'], [9 / 16, '9:16'], [3 / 4, '3:4'], [2 / 3, '2:3'], [16 / 10, '16:10']]
const shapeOf = (w: number, h: number) => SHAPES.find(([r]) => Math.abs(r - w / h) / r < 0.02)?.[1]
const CODECS: Record<string, string> = { h264: 'H.264', hevc: 'H.265', h265: 'H.265', av1: 'AV1', vp8: 'VP8', vp9: 'VP9', mpeg4: 'MPEG-4', prores: 'ProRes' }
const typeOf = (extension: string) => extension.replace(/^\./, '').toUpperCase()

const soundOf = (tracks?: string[]) => {
  if (!tracks) return null
  const named = tracks.filter((t, i) => t !== `Track ${i + 1}`)
  return !tracks.length ? 'None' : named.length ? new Intl.ListFormat('en').format(tracks) : many(tracks.length, 'track')
}

export function FileFacts({ video, around }: { video: Video; around: Around }) {
  const [open, setOpen] = useState(true)
  const id = useId()
  const { file } = around
  const [w, h] = [file?.width || video.info.width, file?.height || video.info.height]
  const fps = Math.round(file?.framerate || video.info.framerate || 0)
  const facts = ([
    ['Resolution', w && h && `${w} × ${h}`, w && h && shapeOf(w, h)],
    ['Frame rate', fps > 0 && `${fps} fps`],
    ['Video format', file?.codec && (CODECS[file.codec] ?? file.codec.toUpperCase())],
    ['Audio', soundOf(file?.audio)],
    ['File size', file?.size && bytes(file.size)],
    ['File type', !file?.name && typeOf(video.extension)],
  ] as [string, string | 0 | false | null | undefined, string?][]).filter(([, is]) => is)
  return (
    <section className="file-facts" aria-label="File details">
      <button type="button" aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}><b>File details</b><Icon name="down" size={17} /></button>
      {open && (
        <dl id={id}>
          {facts.map(([name, is, more]) => <div key={name}><dt>{name}</dt><dd>{is}{more && <small>{more}</small>}</dd></div>)}
          {file?.name && <div className="whole"><dt>File name</dt><dd className="selectable">{file.name}</dd></div>}
        </dl>
      )}
    </section>
  )
}

/** An image's size, with its shape drawn, and its file in words. */
export function ImageFacts({ image }: { image: Image }) {
  const { width: w, height: h, file_size } = image.info
  if (!w || !h) return null
  const mp = w * h / 1e6
  const k = 34 / Math.max(w, h)
  const facts = [shapeOf(w, h), mp >= 0.1 && `${mp >= 10 ? Math.round(mp) : Number(mp.toFixed(1))} MP`, typeOf(image.extension), file_size && bytes(file_size)].filter(Boolean)
  return <div className="image-facts"><span><i style={{ width: Math.max(8, w * k), height: Math.max(8, h * k) }} /></span><div><b>{w} × {h}</b><small>{facts.join(', ')}</small></div></div>
}

/** Its main colors. A click copies one. */
export function Palette({ colors }: { colors?: string[] }) {
  if (!colors?.length) return null
  const copy = (c: string) => navigator.clipboard.writeText(c).then(() => note(`${c} copied.`), () => note('The color couldn\'t be copied.', true))
  return (
    <section className="palette" aria-label="Colors">
      <h3>Colors</h3>
      <div>{colors.map((c) => <button key={c} type="button" title={`Copy ${c}`} aria-label={`Copy ${c}`} onClick={() => void copy(c)}><i style={{ background: c }} /><small>{c.slice(1)}</small></button>)}</div>
    </section>
  )
}
