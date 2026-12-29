// The window a recording plays in: the picture at the left, and what there is to know and do at the right.
import { type KeyboardEvent, type PointerEvent, type SyntheticEvent, useEffect, useRef, useState } from 'react'
import { useAwake, useFull } from './awake'
import { call, failure, host, media } from './bridge'
import { type Told, when } from './CapturePages'
import { amount, type Codec, edit, long, nameOf, type Recording, target, useCapture } from './capture'
import { Short } from './CaptureSettings'
import { Icon } from './icons'
import { ask, complain, useStore } from './store'
import type { Game } from './types'
import { cx, IconButton, useLoad } from './ui'

const CODECS = { h264: 'H.264', hevc: 'HEVC', av1: 'AV1' }
/** A file that still goes by when it was made. */
const STAMP = /^\d{4}-\d\d-\d\d \d\d-\d\d-\d\d( \(\d+\))?\.\w+$/
const plain = (name: string) => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '')
export const gameOf = (i: Recording) => (i.folder === 'Desktop' ? 'Full screen' : i.game)

/** As loud as the last one was, for as long as the app runs. */
let loud = { volume: 1, muted: false }

/** The title, which becomes a field when it's clicked. */
function Title({ i }: { i: Recording }) {
  const named = !STAMP.test(i.file)
  const [text, setText] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const over = useRef(false)
  const close = () => { over.current = true; setText(null); setError(null) }
  const save = async () => {
    // Leaving the field saves as well, also when Enter just did.
    if (over.current || text === null) return
    if (!text.trim() || (named && text.trim() === i.title)) return close()
    over.current = true
    try { await call('capture_rename', { id: i.id, title: text }); close() } catch (e) { setError(failure(e).text); over.current = false }
  }
  if (text === null) {
    return <h2><button type="button" className={cx(!named && 'none')} title={named ? 'Rename' : undefined} onClick={() => { over.current = false; setText(named ? i.title : '') }}><span>{named ? i.title : 'Add a title'}</span><Icon name="pencil" size={16} /></button></h2>
  }
  const keys = (e: KeyboardEvent) => {
    e.stopPropagation()
    if (e.key === 'Enter') { e.preventDefault(); void save() } else if (e.key === 'Escape') { e.preventDefault(); close() }
  }
  return (
    <div className="naming">
      <input type="text" autoFocus aria-label={`Title of the ${i.kind}`} aria-invalid={!!error} placeholder="Title" maxLength={80} value={text} onFocus={(e) => e.currentTarget.select()} onChange={(e) => setText(e.target.value)} onBlur={() => void save()} onKeyDown={keys} />
      {error && <small role="alert">{error}</small>}
    </div>
  )
}

/** The picture with its controls. The moments that were marked are on the bar, where they were. */
function Screen({ i, ratio }: { i: Recording; ratio: number }) {
  const stage = useRef<HTMLDivElement>(null)
  const video = useRef<HTMLVideoElement>(null)
  const { awake, wake, on } = useAwake()
  const { full, toggle } = useFull(stage)
  const [playing, setPlaying] = useState(false)
  const [at, setAt] = useState(0)
  const [length, setLength] = useState(i.seconds)
  const [sound, setSound] = useState(loud)
  const [over, setOver] = useState<number | null>(null)
  const [bad, setBad] = useState(false)
  useEffect(() => { loud = sound; if (video.current) { video.current.volume = sound.volume; video.current.muted = sound.muted } }, [sound])
  useEffect(() => {
    if (!playing) return
    let id = requestAnimationFrame(function tick() { if (video.current) setAt(video.current.currentTime); id = requestAnimationFrame(tick) })
    return () => cancelAnimationFrame(id)
  }, [playing])
  const play = () => { const v = video.current; if (v) v.paused ? void v.play().catch(() => {}) : v.pause() }
  const seek = (t: number) => { const x = Math.max(0, Math.min(length, t)); setAt(x); if (video.current) video.current.currentTime = x }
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
    <div ref={stage} className={cx('watch-screen', playing && !awake && 'asleep')} style={{ aspectRatio: ratio }} {...on} onKeyDown={(e) => { on.onKeyDown(); keys(e) }}>
      <img className="glow" src={media('local', `/${i.id}/picture`)} alt="" onLoad={(e) => e.currentTarget.classList.add('is')} />
      <video ref={video} src={media('local', `/${i.id}`)} autoPlay onClick={play} onDoubleClick={toggle} onError={() => setBad(true)}
        onPlay={() => setPlaying(true)} onPause={() => setPlaying(false)} onLoadedMetadata={(e: SyntheticEvent<HTMLVideoElement>) => { const v = e.currentTarget; v.volume = loud.volume; v.muted = loud.muted; if (Number.isFinite(v.duration)) setLength(v.duration) }} />
      {bad && <p>This PC can't play this format in the app. Another player may.</p>}
      <div className="watch-controls stay">
        <div ref={bar} className="watch-bar" role="slider" tabIndex={0} aria-label="Place in the video" aria-valuemin={0} aria-valuemax={Math.round(length)} aria-valuenow={Math.round(at)} aria-valuetext={long(at)} onPointerDown={grab} onPointerMove={(e) => setOver(place(e))} onPointerLeave={() => setOver(null)}>
          <i><b style={{ width: pct(at) }} /></i>
          {i.marks.filter((t) => t <= length).map((t) => <button key={t} type="button" aria-label={`To the moment marked at ${long(t)}`} style={{ left: pct(t) }} onClick={() => seek(t)}><Icon name="flag" size={13} /></button>)}
          <u style={{ left: pct(at) }} />
          {over !== null && <span style={{ left: `clamp(24px, ${pct(over)}, calc(100% - 24px))` }}>{long(over)}</span>}
        </div>
        <div className="watch-buttons">
          <IconButton icon={playing ? 'pause' : 'playing'} size={22} label={playing ? 'Pause' : 'Play'} onClick={play} />
          <span className="time"><b>{long(at)}</b> / {long(length)}</span><span className="gap" />
          <IconButton icon={quiet ? 'muted' : 'speaker'} size={20} label={quiet ? 'Sound on' : 'Sound off'} onClick={() => setSound((s) => (quiet ? { volume: s.volume || 1, muted: false } : { ...s, muted: true }))} />
          <input type="range" min={0} max={1} step={0.02} aria-label="Volume" value={quiet ? 0 : sound.volume} onKeyDown={(e) => e.stopPropagation()} onChange={(e) => setSound({ volume: +e.target.value, muted: false })} />
          <IconButton icon={full ? 'unfull' : 'full'} size={20} label={full ? 'Leave full screen' : 'Full screen'} onClick={toggle} />
        </div>
      </div>
    </div>
  )
}

/** Where it is besides here, and the way there. */
function Upload({ i, status, onClose }: { i: Recording; status: Told; onClose: () => void }) {
  const sending = useCapture((c) => c.sending[i.id])
  const to = i.send?.server ?? target(i.folder)
  const act = (name: string, on: () => void) => <button type="button" className="small-button" onClick={on}>{name}</button>
  const [title, text, button] =
    i.send?.code === 'game' ? ['Not uploaded yet', 'It needs a game first', act('Pick a game', () => { onClose(); status.act?.() })]
      : i.send?.why ? ['Not uploaded', i.send.why, status.act && act('Try again', status.act)]
        : i.send ? [`Uploading to ${nameOf(i.send.server)}`, sending ? `${amount(sending.sent)} of ${amount(sending.size)}` : 'Waiting for its turn', act('Stop', () => void call('capture_upload_stop', { id: i.id }).catch(complain))]
          : status.look === 'good' ? [status.text, 'Uploaded', status.act && act('Open', () => { onClose(); status.act!() })]
            : ['Only on this PC', to ? `Uploads to ${nameOf(to)}` : 'Not uploaded', status.act && act('Upload', status.act)]
  return (
    <div className="watch-row">
      <span className={status.look}><Icon name={status.look === 'good' ? 'check' : status.look === 'warm' ? 'warn' : 'upload'} size={19} /></span>
      <div className="grow"><b title={title}>{title}</b><small title={text}>{text}</small>{i.send && !i.send.why && <progress max={1} value={sending ? sending.sent / Math.max(1, sending.size) : 0} />}</div>
      {button}
    </div>
  )
}

export function Watch({ i, status, onDelete, onClose }: { i: Recording; status: Told; onDelete: () => void; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  const session = i.kind === 'session'
  const home = useStore((s) => s.servers.find((x) => x.id === s.settings.home_server))
  const { data: file } = useLoad(() => call<{ width: number; height: number; fps: number; codec: Codec | null; tracks: number; hdr: boolean }>('capture_about', { id: i.id }).catch(() => null), [i.id])
  const { data: games } = useLoad(() => (home?.signed_in ? ask<Game[]>(home.id, '/api/games').catch(() => []) : Promise.resolve([])), [home?.id], home && `${home.id}/games`)
  const wanted = useCapture((c) => c.settings?.folders[i.folder]?.game) ?? i.game
  const icon = games?.find((g) => plain(g.name) === plain(wanted))?.icon_url
  useEffect(() => { if (!dialog.current?.open) dialog.current?.showModal() }, [])
  const close = () => dialog.current?.close()
  const mbps = i.seconds > 0 ? Math.max(1, Math.round(i.size * 8 / i.seconds / 1e6)) : 0
  const facts: [string, string][] = [
    [long(i.seconds), 'Length'],
    [amount(i.size), 'File size'],
    file ? [`${file.height}p, ${Math.round(file.fps)} fps`, `${file.width} × ${file.height}`] : ['…', 'Picture'],
    file ? [(file.codec ? CODECS[file.codec] : 'Another format') + (file.hdr ? ', HDR' : ''), `${mbps} Mbps${file.tracks > 1 ? `, ${file.tracks} tracks` : file.tracks ? '' : ', no sound'}`] : ['…', 'Format'],
  ]
  return (
    <dialog ref={dialog} className="modal watch" aria-label={i.title} onClose={onClose} onMouseDown={(e) => { if (e.target === dialog.current) close() }}>
      <div className="watch-in">
        <Screen i={i} ratio={file ? file.width / file.height : 16 / 9} />
        <aside>
          <header>
            {home && <Short server={home.id} name={gameOf(i)} icon={icon} />}
            <div className="grow"><b title={gameOf(i)}>{gameOf(i)}</b><small>{session ? 'Session' : 'Clip'}, {when(i.when).replace(/^(Today|Yesterday)/, (d) => d.toLowerCase())}</small></div>
            <IconButton icon="close" label="Close" onClick={close} />
          </header>
          <div className="watch-about">
            <Title i={i} />
            <dl>{facts.map(([is, name], n) => <div key={n}><dd>{is}</dd><dt>{name}</dt></div>)}</dl>
            <div className="watch-rows">
              <Upload i={i} status={status} onClose={onClose} />
              {session && <label className="watch-row"><span className={cx(i.kept && 'blue')}><Icon name={i.kept ? 'lock' : 'unlocked'} size={19} /></span><div className="grow"><b>Keep this session</b><small>Never deleted to make room</small></div><input type="checkbox" checked={i.kept} onChange={() => void call('capture_keep', { id: i.id, on: !i.kept }).catch(complain)} /></label>}
              <button type="button" className="watch-row" onClick={() => void host.showRecording(i.id).catch(complain)}><span><Icon name="folder" size={19} /></span><div className="grow"><b>Show in its folder</b><small title={i.file}>{i.file}</small></div><span><Icon name="next" size={17} /></span></button>
            </div>
          </div>
          <footer>
            <button type="button" className="plain-button main" onClick={() => { onClose(); edit(i.id) }}><Icon name="cut" size={18} />Make a clip</button>
            <IconButton icon="trash" size={19} label="Delete" onClick={onDelete} />
          </footer>
        </aside>
      </div>
    </dialog>
  )
}
