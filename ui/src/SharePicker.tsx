// Choosing what to share: one window, or a whole screen with everything on it.
import { useEffect, useState } from 'react'
import { call, failure, host, listen } from './bridge'
import { Icon } from './icons'
import { get, liveOf, saveSettings, useStore } from './store'
import { bytes, Button, Check, cx, Loading, Modal, Tabs } from './ui'
import { share, voice } from './voice'

type Win = { handle: number; title: string; program: string; minimized: boolean }
type Scr = { id: string; name: string; width: number; height: number; primary: boolean }
type Source = { kind: 'window'; handle: number } | { kind: 'screen'; id: string }
type Item = { source: Source; name: string; about: string; minimized?: boolean }
const keyOf = (s: Source) => (s.kind === 'window' ? `w${s.handle}` : `s${s.id}`)

// Null: as large as what is shared.
const SIZES = [720, 1080, 1440, 2160, null]
const RATES = [15, 30, 60]
const sizeName = (height: number | null) => (height === null ? 'Source' : height === 2160 ? '4K' : `${height}p`)
/** What the core sends at, in Mbps, before the server's limit: `bitrate` in the share crate. */
const mbpsOf = (lines: number, fps: number) => (lines <= 720 ? 3 : lines <= 1080 ? 6 : lines <= 1440 ? 10 : 16) * (fps > 30 ? 1.5 : 1)
/** The lines of a 16:9 picture with as many pixels. */
const linesOf = (s: Scr) => Math.sqrt((s.width * s.height * 9) / 16)

/** The parts of OBS that share a screen, as they are on this PC. */
export type Obs = { by_page?: boolean; ready: boolean; size: number; needs_runtime?: boolean; version: string; outdated: boolean; busy: boolean }

/** Fetches them. `have` is how much is here, while that goes on. */
export function useObsDownload(onDone: () => void) {
  const [have, setHave] = useState<number | null>(null)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => listen<{ have: number }>('share_setup', (e) => setHave(e.have)), [])
  const fetch = async (again = false) => {
    setError(null)
    setHave((h) => h ?? 0)
    try { await call('share_setup', { again }); onDone() } catch (e) { setError(failure(e).text) } finally { setHave(null) }
  }
  return { have, error, fetch }
}

export function SharePicker({ onClose }: { onClose: () => void }) {
  const [ready, setReady] = useState<Obs | null>(null)
  const [error, setError] = useState<string | null>(null)
  const check = () => { setError(null); call<Obs>('share_ready').then(setReady, (e) => setError(failure(e).text)) }
  useEffect(check, [])
  const room = useStore((s) => liveOf(s, voice().server).rooms.find((r) => r.id === voice().room)?.name)
  return (
    <Modal wide title={`Share to ${room ?? 'the room'}`} onClose={onClose}>
      {!ready ? <Loading error={error} retry={check} />
        : ready.by_page ? <Pick byPage onClose={onClose} />
        : ready.needs_runtime ? (
          <div className="stack">
            <p>Sharing needs a part of Windows that isn't on this PC yet: Microsoft's Visual C++ runtime. Install it, then come back here.</p>
            <footer><Button onClick={check}>I installed it</Button><Button look="main" icon="external" onClick={() => host.openLink('https://aka.ms/vs/17/release/vc_redist.x64.exe')}>Get it from Microsoft</Button></footer>
          </div>
        ) : ready.ready ? <Pick onClose={onClose} /> : <Setup size={ready.size} onDone={check} />}
    </Modal>
  )
}

function Setup({ size, onDone }: { size: number; onDone: () => void }) {
  const { have, error, fetch } = useObsDownload(onDone)
  return (
    <div className="stack">
      <p>Hearth sends your screen with parts of OBS Studio, the free recording program. They are downloaded once, {bytes(size)}, from OBS's own releases, and checked before they're used. An OBS you already have isn't touched.</p>
      {have !== null && <progress max={size} value={have} aria-label="Download" />}
      {error && <p className="error" role="alert">{error}</p>}
      <footer><Button look="main" icon="upload" busy={have !== null} onClick={() => void fetch()}>Download</Button></footer>
    </div>
  )
}

/** `byPage`: the desktop asks what to share, and there is no sound with it. */
function Pick({ byPage, onClose }: { byPage?: boolean; onClose: () => void }) {
  const { share: most, routes } = liveOf(get(), voice().server)
  const sizes = SIZES.filter((h) => most.height === null || (h !== null && h <= most.height))
  const rates = RATES.filter((f) => f <= most.fps)
  const liked = get().settings.share
  const [tab, setTab] = useState<'window' | 'screen'>('window')
  const [found, setFound] = useState<{ windows: Win[]; screens: Scr[] } | null>(null)
  const [pictures, setPictures] = useState<Record<string, string>>({})
  /** By window. */
  const [icons, setIcons] = useState<Record<number, string>>({})
  const [picked, setPicked] = useState<Source | null>(null)
  // Unless they chose, as good as the server allows up to 1440p: more takes a fast connection at both ends.
  const [height, setHeight] = useState(liked && sizes.includes(liked.height) ? liked.height : sizes.filter((h) => h !== null && h <= 1440).pop() ?? 720)
  const [fps, setFps] = useState(liked && rates.includes(liked.fps) ? liked.fps : rates[rates.length - 1] ?? 15)
  const [sound, setSound] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const load = () => { setError(null); call<{ windows: Win[]; screens: Scr[] }>('share_sources').then(setFound, (e) => setError(failure(e).text)) }
  useEffect(() => { if (byPage) return; load(); return () => void call('share_close') }, [])

  const list: Item[] = !found ? [] : tab === 'window'
    ? found.windows.map((w) => ({ source: { kind: 'window', handle: w.handle }, name: w.title, about: w.program, minimized: w.minimized }))
    : found.screens.map((s) => ({ source: { kind: 'screen', id: s.id }, name: s.name, about: `${s.width} × ${s.height}${s.primary ? ', main screen' : ''}` }))
  const [seen, minimized] = [list.filter((x) => !x.minimized), list.filter((x) => x.minimized)]

  // One at a time, so a PC with many windows isn't held up: the icons, which take no time, and
  // then the pictures. One that can't be pictured isn't asked again, and a minimized one never is.
  useEffect(() => {
    let here = true
    void (async () => {
      for (const { source } of list) {
        if (!here || source.kind !== 'window' || source.handle in icons) continue
        const image = await call<string | null>('share_icon', { handle: source.handle }).catch(() => null)
        if (here) setIcons((i) => ({ ...i, [source.handle]: image?.startsWith('data:image/') ? image : '' }))
      }
      for (const { source } of seen) {
        if (!here || keyOf(source) in pictures) continue
        const image = await call<string | null>('share_preview', { source }).catch(() => null)
        if (here) setPictures((p) => ({ ...p, [keyOf(source)]: image?.startsWith('data:image/') ? image : '' }))
      }
    })()
    return () => { here = false }
  }, [found, tab])

  const start = async () => {
    if (!picked && !byPage) return
    setBusy(true)
    setError(null)
    void saveSettings({ share: { height, fps } })
    try {
      if (!picked) await share({ source: { kind: 'screen', id: '' }, sound: 'none', height, fps, cursor: true }, true)
      else await share({ source: picked, sound: !sound ? 'none' : picked.kind === 'window' ? 'program' : 'everything', height, fps, cursor: true })
      onClose()
    } catch (e) { setError(failure(e).text); setBusy(false) }
  }
  // Above 1440p it goes by the size of what is shared, which a window doesn't say.
  const screens: Scr[] = byPage ? [{ id: '', name: '', primary: true, width: screen.width * devicePixelRatio, height: screen.height * devicePixelRatio }] : found?.screens ?? []
  const largest = Math.max(1080, ...(picked?.kind === 'screen' ? screens.filter((s) => s.id === picked.id) : screens).map(linesOf))
  const lines = height !== null && height <= 1440 ? height : Math.min(height ?? Infinity, largest - 8)
  const mbps = Math.min(most.mbps, mbpsOf(lines, fps))
  const upload = `About ${Math.round(mbps * 10) / 10} Mbps of your upload`
  const choice = ({ source, name, about, minimized }: Item) => {
    const key = keyOf(source)
    const on = !!picked && keyOf(picked) === key
    const icon = source.kind === 'window' && icons[source.handle]
    const face = (size: number) => (icon ? <img className="app-icon" src={icon} alt="" width={size} height={size} /> : <Icon name="screen" size={size} />)
    return (
      <button key={key} type="button" role="radio" aria-checked={on} title={name} className={cx(minimized && 'low')} onClick={() => setPicked(source)}>
        {minimized ? face(24) : (
          <span className="picture">{pictures[key] ? <img src={pictures[key]} alt="" /> : <>{face(36)}{pictures[key] === '' && <small>No preview</small>}</>}</span>
        )}
        <span className="said"><b>{name}</b><small>{!minimized && icon && face(16)}<span>{about}</span></small></span>
        {on && <span className="tick"><Icon name="check" size={14} /></span>}
      </button>
    )
  }
  return (
    <>
      {byPage ? <p>Your desktop asks which window or screen to share next.</p>
        : <Tabs value={tab} onChange={(t) => { setTab(t); setPicked(null) }} options={[{ value: 'window', name: 'Apps' }, { value: 'screen', name: 'Screens' }]} />}
      {!byPage && (
        <div className="sources">
          {!found ? <Loading error={error} retry={load} /> : (
            <div role="radiogroup" aria-label="What to share">
              {tab === 'screen' && <SeesAll what="this screen" />}
              {!list.length && <p className="hint">No {tab === 'window' ? 'open windows were' : 'screens were'} found.</p>}
              {!!seen.length && <div className={cx('grid', tab === 'screen' && 'two')}>{seen.map(choice)}</div>}
              {!!minimized.length && <><h3>Minimized</h3><div className="grid">{minimized.map(choice)}</div></>}
            </div>
          )}
        </div>
      )}
      {byPage && <SeesAll what="a shared screen" />}
      <div className="share-tray">
        <div className="share-options">
          <div>
            <h3>Resolution</h3>
            <div className="segments" role="group" aria-label="Resolution">{sizes.map((h) => <button key={String(h)} type="button" aria-pressed={h === height} title={h === null ? 'As large as what you share' : undefined} onClick={() => setHeight(h)}>{sizeName(h)}</button>)}</div>
          </div>
          <div>
            <h3>Frames a second</h3>
            <div className="segments" role="group" aria-label="Frames a second">{rates.map((f) => <button key={f} type="button" aria-pressed={f === fps} onClick={() => setFps(f)}>{f}</button>)}</div>
          </div>
          {byPage ? <p className="hint">Sound isn't shared from Linux yet.</p> : tab === 'window'
            ? <Check on={sound} onChange={setSound} title="Share this app's sound" hint="Your other apps stay private" />
            : <Check on={sound} onChange={setSound} title="Share this PC's sound" hint="All but your friends' voices" />}
        </div>
        {error && (found || byPage) && <p className="error" role="alert">{error}</p>}
        <footer>
          <p className="hint">{routes.share === 'server'
            ? `${upload}. The server sends as much again to each person watching.`
            : `${upload} for each person watching. It goes straight to them, so they can see your IP address.`}</p>
          <Button onClick={onClose}>Cancel</Button>
          <Button look="main" icon="share" busy={busy} disabled={!picked && !byPage} onClick={start}>Start sharing</Button>
        </footer>
      </div>
    </>
  )
}

const SeesAll = ({ what }: { what: string }) => <p className="card warn"><Icon name="warn" size={18} />Everyone watching sees everything on {what}, notifications and messages too.</p>
