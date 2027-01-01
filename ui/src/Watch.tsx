// The window a recording plays in: the picture at the left, and what there is to know and do at the right.
import { type KeyboardEvent, useEffect, useRef, useState } from 'react'
import { call, failure, host, media } from './bridge'
import { type Told, when } from './CapturePages'
import { amount, type Codec, edit, long, nameOf, type Recording, target, useCapture } from './capture'
import { Short } from './CaptureSettings'
import { Icon } from './icons'
import { Screen } from './Screen'
import { ask, complain, useStore } from './store'
import type { Game } from './types'
import { cx, IconButton, useLoad } from './ui'

const CODECS = { h264: 'H.264', hevc: 'HEVC', av1: 'AV1' }
/** A file that still goes by when it was made. */
const STAMP = /^\d{4}-\d\d-\d\d \d\d-\d\d-\d\d( \(\d+\))?\.\w+$/
const plain = (name: string) => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '')
export const gameOf = (i: Recording) => (i.folder === 'Desktop' ? 'Full screen' : i.game)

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

/** The moments that were marked are on the bar, where they were. */
const Shown = ({ i, ratio }: { i: Recording; ratio: number }) => (
  <Screen src={media('local', `/${i.id}`)} glow={media('local', `/${i.id}/picture`)} seconds={i.seconds} ratio={ratio} onBar={(pct, length, seek) =>
    i.marks.filter((t) => t <= length).map((t) => <button key={t} type="button" aria-label={`To the moment marked at ${long(t)}`} style={{ left: pct(t) }} onClick={() => seek(t)}><Icon name="flag" size={13} /></button>)} />
)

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
        <Shown i={i} ratio={file ? file.width / file.height : 16 / 9} />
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
