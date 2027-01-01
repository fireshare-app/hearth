// A video with the app's own controls: for a recording of this PC, and for a video in the library.
import { type KeyboardEvent, type PointerEvent, type ReactNode, type SyntheticEvent, useEffect, useRef, useState } from 'react'
import { useAwake, useFull } from './awake'
import { long } from './capture'
import { ContextMenu, cx, IconButton } from './ui'

/** As loud as the last one was, for as long as the app runs. */
let loud = { volume: 1, muted: false }

const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 2]

/** Where a video is, for what is beside it, and the way to somewhere else in it. */
export type Clock = { at: number; length: number; seek: (t: number) => void; tell: (at: number, length: number) => void; watch: (w: () => void) => () => void }
export function newClock(): Clock {
  const watchers = new Set<() => void>()
  const clock: Clock = {
    at: 0, length: 0, seek: () => {},
    tell: (at, length) => { clock.at = at; clock.length = length; watchers.forEach((w) => w()) },
    watch: (w) => { watchers.add(w); return () => void watchers.delete(w) },
  }
  return clock
}

type Props = {
  src: string; seconds: number; ratio?: number; className?: string; poster?: string
  /** Its picture, as the light around one of another shape. */
  glow?: string
  clock?: Clock; speeds?: boolean
  /** What is on the bar. `pct` is where a time is on it. */
  onBar?: (pct: (t: number) => string, length: number, seek: (t: number) => void) => ReactNode
  /** What is over the picture. */
  children?: ReactNode
  /** When it can't be played. Without it, that is said in its place. */
  onBad?: () => void
}

export function Screen({ src, seconds, ratio, className, poster, glow, clock, speeds, onBar, children, onBad }: Props) {
  const stage = useRef<HTMLDivElement>(null)
  const video = useRef<HTMLVideoElement>(null)
  const { awake, wake, on } = useAwake()
  const { full, toggle } = useFull(stage)
  const [playing, setPlaying] = useState(false)
  const [waiting, setWaiting] = useState(false)
  const [at, setAt] = useState(0)
  const [length, setLength] = useState(seconds)
  const [sound, setSound] = useState(loud)
  const [speed, setSpeed] = useState(1)
  const [choosing, setChoosing] = useState<{ x: number; y: number; above: true } | null>(null)
  const [over, setOver] = useState<number | null>(null)
  const [bad, setBad] = useState(false)
  useEffect(() => { loud = sound; if (video.current) { video.current.volume = sound.volume; video.current.muted = sound.muted } }, [sound])
  useEffect(() => { if (video.current) video.current.playbackRate = speed }, [speed])
  useEffect(() => {
    if (!playing) return
    let id = requestAnimationFrame(function tick() { if (video.current) setAt(video.current.currentTime); id = requestAnimationFrame(tick) })
    return () => cancelAnimationFrame(id)
  }, [playing])
  useEffect(() => clock?.tell(at, length), [clock, at, length])
  const play = () => { const v = video.current; if (v) v.paused ? void v.play().catch(() => {}) : v.pause() }
  const seek = (t: number) => { const x = Math.max(0, Math.min(length, t)); setAt(x); if (video.current) video.current.currentTime = x }
  useEffect(() => { if (clock) clock.seek = (t) => { seek(t); void video.current?.play().catch(() => {}) } })
  const bar = useRef<HTMLDivElement>(null)
  const place = (e: { clientX: number }) => { const box = bar.current!.getBoundingClientRect(); return Math.max(0, Math.min(1, (e.clientX - box.left) / box.width)) * length }
  const grab = (e: PointerEvent) => {
    if ((e.target as Element).closest('button')) return
    e.preventDefault()
    bar.current!.focus()
    seek(place(e))
    const go = (x: globalThis.PointerEvent) => { seek(place(x)); setOver(place(x)) }
    const end = () => { window.removeEventListener('pointermove', go); window.removeEventListener('pointerup', end) }
    window.addEventListener('pointermove', go)
    window.addEventListener('pointerup', end)
  }
  const keys = (e: KeyboardEvent) => {
    const by = { ArrowLeft: -5, ArrowRight: 5 }[e.key]
    if (by) seek(at + by)
    else if (e.key === ' ' && !(e.target as Element).matches('button')) play()
    else if (e.key.toLowerCase() === 'f') toggle()
    else if (e.key.toLowerCase() === 'm') setSound((s) => ({ ...s, muted: !s.muted }))
    else return
    e.preventDefault()
    wake()
  }
  const pct = (t: number) => `${(t / Math.max(0.1, length)) * 100}%`
  const quiet = sound.muted || sound.volume === 0
  return (
    <div ref={stage} tabIndex={-1} className={cx('watch-screen', className, playing && !awake && 'asleep')} style={{ aspectRatio: ratio }} {...on} onKeyDown={(e) => { on.onKeyDown(); keys(e) }}>
      {glow && <img className="glow" src={glow} alt="" onLoad={(e) => e.currentTarget.classList.add('is')} />}
      <video ref={video} src={src} poster={poster} autoPlay disablePictureInPicture onClick={play} onDoubleClick={toggle} onError={() => (onBad ? onBad() : setBad(true))}
        onPlay={() => setPlaying(true)} onPause={() => setPlaying(false)} onWaiting={() => setWaiting(true)} onPlaying={() => setWaiting(false)} onSeeked={() => setWaiting(false)}
        // Also while nothing is drawn, as in a window that is hidden.
        onTimeUpdate={(e) => setAt(e.currentTarget.currentTime)}
        onLoadedMetadata={(e: SyntheticEvent<HTMLVideoElement>) => { const v = e.currentTarget; v.volume = loud.volume; v.muted = loud.muted; v.playbackRate = speed; if (Number.isFinite(v.duration)) setLength(v.duration) }} />
      {bad && <p>This PC can't play this format in the app. Another player may.</p>}
      {waiting && playing && <div className="loading" role="status" aria-label="Loading" />}
      {children}
      <div className="watch-controls stay">
        <div ref={bar} className="watch-bar" role="slider" tabIndex={0} aria-label="Place in the video" aria-valuemin={0} aria-valuemax={Math.round(length)} aria-valuenow={Math.round(at)} aria-valuetext={long(at)} onPointerDown={grab} onPointerMove={(e) => setOver(place(e))} onPointerLeave={() => setOver(null)}>
          <i><b style={{ width: pct(at) }} /></i>
          {onBar?.(pct, length, seek)}
          <u style={{ left: pct(at) }} />
          {over !== null && <span style={{ left: `clamp(24px, ${pct(over)}, calc(100% - 24px))` }}>{long(over)}</span>}
        </div>
        <div className="watch-buttons">
          <IconButton icon={playing ? 'pause' : 'playing'} size={22} label={playing ? 'Pause' : 'Play'} onClick={play} />
          <span className="time"><b>{long(at)}</b> / {long(length)}</span><span className="gap" />
          {speeds && <button type="button" className="speed" aria-haspopup="menu" aria-label={`Speed: ${speed}×`} title="Speed" onClick={(e) => { const { left, top } = e.currentTarget.getBoundingClientRect(); setChoosing({ x: left, y: top - 4, above: true }) }}>{speed}×</button>}
          <IconButton icon={quiet ? 'muted' : 'speaker'} size={20} label={quiet ? 'Sound on' : 'Sound off'} onClick={() => setSound((s) => (quiet ? { volume: s.volume || 1, muted: false } : { ...s, muted: true }))} />
          <input type="range" min={0} max={1} step={0.02} aria-label="Volume" value={quiet ? 0 : sound.volume} onKeyDown={(e) => e.stopPropagation()} onChange={(e) => setSound({ volume: +e.target.value, muted: false })} />
          <IconButton icon={full ? 'unfull' : 'full'} size={20} label={full ? 'Leave full screen' : 'Full screen'} onClick={toggle} />
        </div>
        {choosing && (
          <ContextMenu at={choosing} label="Speed" onClose={() => setChoosing(null)}>
            {SPEEDS.map((s) => <button key={s} type="button" role="menuitemradio" aria-checked={s === speed} onClick={() => { setSpeed(s); setChoosing(null) }}>{s === 1 ? 'Normal' : `${s}×`}</button>)}
          </ContextMenu>
        )}
      </div>
    </div>
  )
}
