// Makes a clip from a session. The session itself doesn't change: what is done here is written
// down, and the core makes a new file of it.
import { type KeyboardEvent, type PointerEvent as Point, useEffect, useMemo, useRef, useState } from 'react'
import { call, failure, media } from './bridge'
import { when } from './CapturePages'
import { amount, clipMbps, type Codec, long, openCapture, target, useCapture } from './capture'
import { SEEN } from './Upload'
import { tracksOf } from './CaptureSettings'
import { Icon } from './icons'
import { note, useStore } from './store'
import { cx, Empty, IconButton, Loading, Select } from './ui'

type About = { width: number; height: number; fps: number; codec: Codec | null; tracks: number; seconds: number; hdr: boolean }
type Tool = 'cut' | 'speed' | 'frame' | 'text' | 'audio' | 'color'
/** All that undo goes back over. */
type Cut = { a: number; b: number; speed: number; frame: '16:9' | '1:1' | '9:16'; text: string; loud: number[]; bright: number; contrast: number; saturate: number }
const TOOLS: [Tool, string, string][] = [['cut', 'Cut', 'cut'], ['speed', 'Speed', 'speed'], ['frame', 'Frame', 'frame'], ['text', 'Text', 'text'], ['audio', 'Audio', 'speaker'], ['color', 'Color', 'color']]
const SPAN = 90
const LEAST = 1

/** The clip's text as it will be on the video: the same drawing is shown here and laid over it. */
function draw(canvas: HTMLCanvasElement, text: string, width: number, height: number) {
  canvas.width = width
  canvas.height = height
  const c = canvas.getContext('2d')!
  c.clearRect(0, 0, width, height)
  if (!text.trim()) return
  const size = Math.round(Math.min(height * 0.054, width * 0.075))
  c.font = `700 ${size}px 'Inter Variable', 'Segoe UI', sans-serif`
  c.textAlign = 'center'
  c.textBaseline = 'alphabetic'
  const lines: string[] = []
  for (const word of text.trim().split(/\s+/)) {
    const last = lines[lines.length - 1]
    if (last !== undefined && c.measureText(`${last} ${word}`).width <= width * 0.88) lines[lines.length - 1] = `${last} ${word}`
    else lines.push(word)
  }
  c.fillStyle = '#fff'
  c.shadowColor = '#000'
  c.shadowBlur = size * 0.25
  c.shadowOffsetY = size * 0.08
  lines.slice(-4).forEach((line, i, all) => c.fillText(line, width / 2, height * 0.91 - (all.length - 1 - i) * size * 1.2, width * 0.94))
}

export function ClipEditor() {
  const id = useCapture((c) => c.editing)
  const item = useCapture((c) => c.items.find((i) => i.id === c.editing))
  const [about, setAbout] = useState<About | null>(null)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    if (id === null) return
    call<About>('capture_edit', { id }).then(setAbout, (e) => setError(failure(e).text))
    return () => void call('capture_edit_over').catch(() => {})
  }, [id])
  if (id === null || !item) return <Empty icon="cut" title="That recording isn't there any more"><button type="button" className="link-button" onClick={() => openCapture('sessions')}>To Sessions</button></Empty>
  if (!about) return error ? <Empty icon="warn" title={error}><button type="button" className="link-button" onClick={() => openCapture('sessions')}>To Sessions</button></Empty> : <Loading />
  return <Editor key={id} about={about} item={item} />
}

function Editor({ about, item }: { about: About; item: NonNullable<ReturnType<typeof useItem>> }) {
  const s = useCapture((c) => c.settings)!
  const servers = useStore((x) => x.servers).filter((x) => x.signed_in)
  const length = about.seconds
  const span = Math.min(SPAN, length)
  // At its last mark, if there is one: that is likely what it was opened for.
  const start = Math.max(0, Math.min(length - Math.min(30, length), (item.marks[item.marks.length - 1] ?? Math.min(15, length)) - 15))
  const [cut, setCut] = useState<Cut>({ a: start, b: Math.min(length, start + 30), speed: 1, frame: '16:9', text: '', loud: Array.from({ length: about.tracks }, () => 100), bright: 100, contrast: 100, saturate: 100 })
  const [from, setFrom] = useState(Math.max(0, Math.min(length - span, start - 30)))
  const [at, setAt] = useState(start)
  const [playing, setPlaying] = useState(false)
  const [tool, setTool] = useState<Tool>('cut')
  const [title, setTitle] = useState('')
  const [quality, setQuality] = useState<'set' | 'same' | 'small'>('set')
  const home = target(item.folder)
  const [uploads, setUploads] = useState(s.folders[item.folder]?.clips ?? s.up_clips)
  const [to, setTo] = useState(servers.some((x) => x.id === home) ? home! : servers[0]?.id ?? '')
  const [hidden, setHidden] = useState(s.private)
  const [busy, setBusy] = useState(false)
  const more = length > span
  const [whole, setWhole] = useState<number[]>([])
  const [wave, setWave] = useState<number[]>([])
  const [past, setPast] = useState<Cut[]>([])
  const [future, setFuture] = useState<Cut[]>([])
  const last = useRef({ key: '', time: 0 })
  const video = useRef<HTMLVideoElement>(null)
  const words = useRef<HTMLCanvasElement>(null)
  const strip = useRef<HTMLDivElement>(null)
  const now = useRef(cut)
  now.current = cut

  useEffect(() => { if (more) call<number[]>('capture_wave', { id: item.id }).then(setWhole, () => {}) }, [item.id, more])
  // The sound of the very stretch the pictures below it show.
  useEffect(() => {
    let here = true
    setWave([])
    const wait = setTimeout(() => void call<number[]>('capture_wave', { id: item.id, from, seconds: span }).then((w) => here && setWave(w), () => {}), 120)
    return () => { here = false; clearTimeout(wait) }
  }, [item.id, from, span])

  /** Changes something. Many small steps of the same thing, as a slider makes, are undone as one. */
  const change = (next: Partial<Cut>) => {
    const key = Object.keys(next).join()
    if (key !== last.current.key || Date.now() - last.current.time > 800) setPast((p) => [...p.slice(-99), now.current])
    last.current = { key, time: Date.now() }
    setFuture([])
    setCut({ ...now.current, ...next })
  }
  const step = (back: boolean) => {
    const [list, other, setList, setOther] = back ? [past, future, setPast, setFuture] as const : [future, past, setFuture, setPast] as const
    const next = list[list.length - 1]
    if (!next) return
    setList(list.slice(0, -1))
    setOther([...other, now.current])
    setCut(next)
    last.current.key = ''
    show(next.a, next.b)
  }
  const seek = (t: number) => { const x = Math.max(0, Math.min(length - 0.05, t)); setAt(x); if (video.current) video.current.currentTime = x }
  const pause = () => { video.current?.pause(); setPlaying(false) }
  /** Has the strip show that stretch. */
  const show = (a: number, b: number) => setFrom((f) => (a >= f && b <= f + span ? f : Math.max(0, Math.min(length - span, (a + b) / 2 - span / 2))))
  const move = (which: 'a' | 'b', t: number) => {
    pause()
    const { a, b } = now.current
    const x = which === 'a' ? Math.max(0, Math.min(t, b - LEAST)) : Math.min(length, Math.max(t, a + LEAST))
    change({ [which]: x })
    show(which === 'a' ? x : a, which === 'a' ? b : x)
    seek(x)
  }
  /** Follows the pointer along the tracks. */
  const follow = (act: (t: number) => void, atOnce = false) => (e: Point) => {
    e.preventDefault()
    const box = strip.current!.getBoundingClientRect()
    const go = (x: { clientX: number }) => act(Math.max(from, Math.min(from + span, from + ((x.clientX - box.left) / box.width) * span)))
    if (atOnce) go(e)
    const end = () => { window.removeEventListener('pointermove', go); window.removeEventListener('pointerup', end) }
    window.addEventListener('pointermove', go)
    window.addEventListener('pointerup', end)
  }
  const nudge = (which: 'a' | 'b') => (e: KeyboardEvent) => {
    const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key]
    if (!by) return
    e.preventDefault()
    e.stopPropagation()
    move(which, now.current[which] + by * (e.shiftKey ? 0.1 : 1))
  }
  const look = (f: number) => {
    const next = Math.max(0, Math.min(length - span, f))
    const long = Math.min(30, length)
    const a = Math.max(0, Math.min(length - long, next + span / 2))
    pause()
    setFrom(next)
    change({ a, b: a + long })
    seek(a)
  }
  /** To the very moment. The clip comes along when it isn't in there, or Play would leave it again. */
  const moment = (t: number) => {
    pause()
    let { a, b } = now.current
    if (t < a || t > b - 0.1) {
      const long = b - a
      a = Math.max(0, Math.min(length - long, t - long / 2))
      b = a + long
      change({ a, b })
      show(a, b)
    }
    show(t, t)
    seek(t)
  }
  const play = () => {
    const v = video.current
    if (!v) return
    if (playing) return pause()
    const { a, b } = now.current
    if (at < a || at >= b - 0.1) seek(a)
    void v.play().then(() => setPlaying(true), () => {})
  }

  // Where it is, and an end to it at the end of the clip.
  useEffect(() => {
    if (!playing) return
    let id = 0
    const tick = () => {
      const v = video.current
      if (v) {
        setAt(v.currentTime)
        if (v.currentTime >= now.current.b) { v.pause(); setPlaying(false); setAt(now.current.b) }
      }
      id = requestAnimationFrame(tick)
    }
    id = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(id)
  }, [playing])
  useEffect(() => {
    const v = video.current
    if (!v) return
    v.playbackRate = cut.speed
    v.volume = Math.min(1, (cut.loud[0] ?? 100) / 100)
  }, [cut.speed, cut.loud])

  // The part of the picture that stays.
  const shape = about.width / about.height
  const ratio = cut.frame === '16:9' ? shape : cut.frame === '1:1' ? 1 : 9 / 16
  const [kept, wide] = ratio <= shape ? [about.height, false] : [about.width, true]
  const frame = wide ? { w: kept, h: kept / ratio } : { w: kept * ratio, h: kept }
  useEffect(() => { if (words.current) draw(words.current, cut.text, Math.round(frame.w), Math.round(frame.h)) }, [cut.text, cut.frame])

  const played = (cut.b - cut.a) / cut.speed
  const same = quality === 'same' || (quality === 'set' && s.clip_same)
  const only = cut.speed === 1 && !cut.text.trim() && cut.frame === '16:9' && cut.bright === 100 && cut.contrast === 100 && cut.saturate === 100
  const real = item.size > 0 && about.seconds > 0 ? Math.max(1, Math.round(item.size * 8 / about.seconds / 1e6)) : s.mbps
  const [height, mbps] = same ? [about.height, real] : quality === 'small' ? [720, 5] : [s.clip_height, clipMbps(s, about.height)]
  const constant = !same && quality === 'set' && s.clip_constant

  const save = async () => {
    setBusy(true)
    pause()
    try {
      const canvas = document.createElement('canvas')
      if (cut.text.trim()) draw(canvas, cut.text, Math.round(frame.w), Math.round(frame.h))
      await call('capture_clip', {
        id: item.id, title, from: cut.a, to: cut.b, speed: cut.speed, frame: cut.frame, loud: cut.loud, bright: cut.bright, contrast: cut.contrast, saturate: cut.saturate, quality,
        text: cut.text.trim() ? canvas.toDataURL('image/png') : null, upload: uploads && to ? to : null, private: hidden,
      })
      note('The clip is being made.')
      openCapture('clips')
    } catch (e) { note(failure(e).text, true) } finally { setBusy(false) }
  }

  const keys = (e: KeyboardEvent) => {
    const on = e.target as HTMLElement
    if (on.matches('input, select, textarea')) return
    if (e.key === ' ' && !on.matches('button')) { e.preventDefault(); play() }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') { e.preventDefault(); step(!e.shiftKey) }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'y') { e.preventDefault(); step(false) }
  }
  const pct = (t: number) => `${((t - from) / span) * 100}%`
  const bars = (w: number[]) => Array.from({ length: 120 }, (_, i) => <span key={i} style={{ height: `${Math.max(6, (w[i] ?? 0) * 0.92)}%` }} />)
  const flags = (marks: number[], place: (t: number) => string) => marks.length > 0 && <div className="ed-flags">{marks.map((t) => <button key={t} type="button" aria-label={`Marked at ${long(t)}`} title={`Marked at ${long(t)}`} className={cx(Math.abs(at - t) < 0.05 && 'in')} style={{ left: place(t) }} onClick={() => moment(t)}><Icon name="flag" size={15} /></button>)}</div>
  const total = (t: number) => `${(t / length) * 100}%`
  const film = useMemo(() => Array.from({ length: 8 }, (_, i) => Math.floor(Math.min(length - 0.5, from + (i + 0.5) * (span / 8)))), [from, span, length])
  const names = tracksOf(s)
  const heard = Array.from({ length: about.tracks }, (_, i) => (names.length === about.tracks ? names[i] : about.tracks === 1 ? 'The sound' : `Track ${i + 1}`))
  const fps = Math.round(about.fps)
  const seconds = (n: number) => (Math.abs(n - Math.round(n)) < 0.05 ? long(Math.round(n)) : `${long(n)}.${Math.floor((n % 1) * 10)}`)
  const slider = (label: string, k: 'bright' | 'contrast' | 'saturate', min: number, max: number) => <label className="cap-field"><span className="ends">{label}<span>{cut[k]}%</span></span><input type="range" min={min} max={max} value={cut[k]} onChange={(e) => change({ [k]: +e.target.value })} /></label>
  const pick = (name: string, on: boolean, act: () => void, note?: string) => <button key={name} type="button" className={cx('cap-choice', !note && 'middle')} aria-pressed={on} onClick={act}><b>{name}</b>{note && <small>{note}</small>}</button>

  return (
    <div className="ed" onKeyDown={keys} tabIndex={-1}>
      <header className="cap-head ed-head">
        <button type="button" className="ed-back" onClick={() => openCapture(item.kind === 'clip' ? 'clips' : 'sessions')}><Icon name="back" />{item.kind === 'clip' ? 'Clips' : 'Sessions'}</button><i />
        <div><h1>{item.title}, {when(item.when).replace(/^(Today|Yesterday), /, (_, d: string) => `${d.toLowerCase()} at `)}</h1><small>{long(length)} long, {about.height}p, {fps} fps. The {item.kind === 'clip' ? 'clip' : 'session'} itself doesn't change.</small></div>
        <IconButton icon="undo" label="Undo" disabled={!past.length} onClick={() => step(true)} /><IconButton icon="redo" label="Redo" disabled={!future.length} onClick={() => step(false)} />
      </header>
      <div className="ed-body">
        <nav aria-label="Editing tools">{TOOLS.map(([t, name, icon]) => <button key={t} type="button" aria-pressed={tool === t} onClick={() => setTool(t)}><Icon name={icon} size={21} />{name}</button>)}</nav>
        <div className="ed-middle">
          <div className="ed-stage"><div className="ed-picture" style={{ aspectRatio: `${about.width} / ${about.height}` }}>
            <video ref={video} src={media('local', `/${item.id}`)} preload="auto" style={{ filter: `brightness(${cut.bright}%) contrast(${cut.contrast}%) saturate(${cut.saturate}%)` }} onLoadedMetadata={(e) => { e.currentTarget.currentTime = at }} onClick={play} onPause={() => setPlaying(false)} />
            <div className="ed-frame" style={{ width: `${(frame.w / about.width) * 100}%`, height: `${(frame.h / about.height) * 100}%` }}><canvas ref={words} aria-hidden="true" /></div>
          </div></div>
          <div className="ed-play">
            <b>{long(at)}</b>
            <div><IconButton icon="first" label="To the start of the clip" onClick={() => { pause(); seek(cut.a) }} /><button type="button" className="ed-go" aria-label={playing ? 'Pause' : 'Play the clip'} onClick={play}><Icon name={playing ? 'pause' : 'playing'} size={21} /></button><IconButton icon="last" label="To the end of the clip" onClick={() => { pause(); seek(cut.b) }} /></div>
            <span role="group" aria-label="Clip length">{[15, 30, 60, 90].map((n) => (
              <button key={n} type="button" aria-pressed={Math.abs(cut.b - cut.a - n) < 0.05} disabled={n > length} onClick={() => { const b = Math.min(length, Math.max(cut.b, from + n)); pause(); change({ a: Math.max(0, b - n), b }); show(b - n, b); seek(b - n) }}>{n} s</button>
            ))}</span>
          </div>
          <section aria-label="Timeline" className="ed-time">
            {more && <div className="ed-whole">
              <div className="ed-over"><b>Whole {item.kind === 'clip' ? 'clip' : 'session'}</b><span>{long(length)}</span></div>
              {flags(item.marks, total)}
              <div className="ed-wave" onPointerDown={(e) => { const box = e.currentTarget.getBoundingClientRect(); look(((e.clientX - box.left) / box.width) * length - span / 2) }}>{bars(whole)}<i style={{ left: total(from), width: `${Math.max(1.6, (span / length) * 100)}%` }} /><b className="ed-now" style={{ left: total(at) }} /></div>
            </div>}
            <div className="ed-over"><b>{more ? 'This part' : `Whole ${item.kind === 'clip' ? 'clip' : 'session'}`}</b><span>{item.marks.length ? 'Flags are moments you marked. Click one to go there' : ''}</span></div>
            {flags(item.marks.filter((t) => t >= from && t <= from + span), pct)}
            <div className="ed-strip" ref={strip}>
              <div className="ed-tracks" onPointerDown={follow((t) => { pause(); seek(t) }, true)}>
                <div className="ed-wave">{bars(wave)}</div>
                <div className="ed-film">{film.map((t, i) => <img key={i} src={media('local', `/${item.id}/at/${t}`)} alt="" draggable={false} />)}</div>
              </div>
              <span className="off" style={{ left: 0, width: pct(cut.a) }} /><span className="off" style={{ right: 0, left: pct(cut.b) }} />
              <span className="on" style={{ left: pct(cut.a), right: `${100 - ((cut.b - from) / span) * 100}%` }} />
              <button type="button" className="ed-a" aria-label="Start of the clip" style={{ left: pct(cut.a) }} onPointerDown={follow((t) => move('a', t))} onKeyDown={nudge('a')}><i /></button>
              <button type="button" className="ed-b" aria-label="End of the clip" style={{ right: `${100 - ((cut.b - from) / span) * 100}%` }} onPointerDown={follow((t) => move('b', t))} onKeyDown={nudge('b')}><i /></button>
              <span className="ed-now" style={{ left: pct(at) }} />
            </div>
            <div className="ed-ends">
              {more && <IconButton icon="back" label="Look earlier" disabled={from <= 0} onClick={() => look(from - 60)} />}<span>{long(from)}</span><b>{long(cut.a)} to {long(cut.b)}</b><span>{long(from + span)}</span>
              {more && <IconButton icon="next" label="Look later" disabled={from + span >= length} onClick={() => look(from + 60)} />}
            </div>
          </section>
        </div>
        <aside>
          <div className="ed-tool">
            <h2>{tool === 'cut' ? 'New clip' : TOOLS.find((t) => t[0] === tool)![1]}</h2>
            {tool === 'cut' && <>
              <label className="cap-field">Title<input type="text" maxLength={80} placeholder={item.title} value={title} onChange={(e) => setTitle(e.target.value)} /></label>
              <div className="ed-two">
                {(['a', 'b'] as const).map((w) => <div key={w} className="cap-field">{w === 'a' ? 'Start' : 'End'}<div className="ed-step"><span>{seconds(cut[w])}</span><button type="button" aria-label={`${w === 'a' ? 'Start' : 'End'} one second earlier`} onClick={() => move(w, cut[w] - 1)}>−</button><button type="button" aria-label={`${w === 'a' ? 'Start' : 'End'} one second later`} onClick={() => move(w, cut[w] + 1)}>+</button></div></div>)}
              </div>
              <div className="ed-here"><button type="button" className="plain-button" onClick={() => move('a', at)}>Start here</button><button type="button" className="plain-button" onClick={() => move('b', at)}>End here</button></div>
            </>}
            {tool === 'speed' && <><div className="ed-two">{([[0.25, '0.25×'], [0.5, '0.5×'], [1, 'Normal'], [2, '2×']] as [number, string][]).map(([v, name]) => pick(name, cut.speed === v, () => change({ speed: v })))}</div><small>Record at 120 fps for the smoothest slow motion.</small></>}
            {tool === 'frame' && <div className="cap-choices">{([['16:9', 'Wide', 'As it was recorded, 16:9'], ['1:1', 'Square', '1:1'], ['9:16', 'Tall', 'For phones, 9:16']] as [Cut['frame'], string, string][]).map(([v, name, text]) => pick(name, cut.frame === v, () => change({ frame: v }), v === '16:9' && Math.abs(shape - 16 / 9) > 0.02 ? 'As it was recorded' : text))}</div>}
            {tool === 'text' && <label className="cap-field">Text on the clip<input type="text" placeholder="Type something" maxLength={200} value={cut.text} onChange={(e) => change({ text: e.target.value })} /></label>}
            {tool === 'audio' && (heard.length ? <>{heard.map((name, i) => <label key={i} className="cap-field"><span className="ends">{name}<span>{cut.loud[i]}%</span></span><input type="range" min={0} max={100} value={cut.loud[i]} onChange={(e) => change({ loud: cut.loud.map((l, n) => (n === i ? +e.target.value : l)) })} /></label>)}
              <small>One slider for each track in the session.{heard.length > 1 ? ' You hear the first one here, and the clip gets them all.' : ''} Choose what gets its own in Settings, Sound.</small></> : <small>There is no sound in this one.</small>)}
            {tool === 'color' && <>{slider('Brightness', 'bright', 50, 150)}{slider('Contrast', 'contrast', 50, 150)}{slider('Saturation', 'saturate', 0, 200)}</>}
          </div>
          <div className="ed-save">
            <label className="cap-field">Quality<Select value={quality} onChange={setQuality} options={[{ value: 'set', name: 'As in settings' }, { value: 'same', name: 'Same as the session' }, { value: 'small', name: 'Small, 720p' }]} /></label>
            <div className="ed-upload"><label><input type="checkbox" checked={uploads && !!to} disabled={!to} onChange={(e) => setUploads(e.target.checked)} />Upload to</label><Select label="Server for this clip" value={to} disabled={!servers.length} onChange={setTo} options={servers.length ? servers.map((x) => ({ value: x.id, name: x.name })) : [{ value: '', name: 'Signed out' }]} /></div>
            {uploads && to && <label className="cap-field">Who can see it<Select value={hidden ? 'private' : 'public'} onChange={(v) => setHidden(v === 'private')} options={SEEN} /></label>}
            <small><b>{Math.round(played)} seconds</b>, about {amount(played * mbps / 8 * 1e6)} at {Math.min(height, about.height)}p, {constant ? `quality ${s.clip_level}` : `${mbps} Mbps`}{about.hdr && !(same && only) && ', in normal colors instead of HDR'}{same && only && '. Only cut, so it\'s quick, and may start up to 2 seconds early'}</small>
            <button type="button" className="plain-button main ed-done" disabled={busy} onClick={() => void save()}>Save clip</button>
          </div>
        </aside>
      </div>
    </div>
  )
}
const useItem = () => useCapture((c) => c.items.find((i) => i.id === c.editing))
