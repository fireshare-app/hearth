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
  const [picked, setPicked] = useState<Source | null>(null)
  // Unless they chose, as good as the server allows up to 1440p: more takes a fast connection at both ends.
  const [height, setHeight] = useState(liked && sizes.includes(liked.height) ? liked.height : sizes.filter((h) => h !== null && h <= 1440).pop() ?? 720)
  const [fps, setFps] = useState(liked && rates.includes(liked.fps) ? liked.fps : rates[rates.length - 1] ?? 15)
  const [sound, setSound] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const load = () => { setError(null); call<{ windows: Win[]; screens: Scr[] }>('share_sources').then(setFound, (e) => setError(failure(e).text)) }
  useEffect(() => { if (byPage) return; load(); return () => void call('share_close') }, [])

  const list: { source: Source; name: string; about: string }[] = !found ? [] : tab === 'window'
    ? found.windows.map((w) => ({ source: { kind: 'window', handle: w.handle }, name: w.title, about: w.program + (w.minimized ? ', minimized' : '') }))
    : found.screens.map((s) => ({ source: { kind: 'screen', id: s.id }, name: s.name, about: `${s.width} × ${s.height}${s.primary ? ', main screen' : ''}` }))

  // One picture at a time, so a PC with many windows isn't held up.
  useEffect(() => {
    let here = true
    void (async () => {
      for (const { source } of list) {
        if (!here || pictures[keyOf(source)]) continue
        const image = await call<string | null>('share_preview', { source }).catch(() => null)
        if (here && image?.startsWith('data:image/')) setPictures((p) => ({ ...p, [keyOf(source)]: image }))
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
  return (
    <>
      {byPage ? <p>Your desktop asks which window or screen to share next.</p>
        : <Tabs value={tab} onChange={(t) => { setTab(t); setPicked(null) }} options={[{ value: 'window', name: 'Apps' }, { value: 'screen', name: 'Screens' }]} />}
      {byPage ? null : !found ? <Loading error={error} retry={load} /> : (
        <div className="sources" role="radiogroup" aria-label="What to share">
          {!list.length && <p className="hint">No {tab === 'window' ? 'open windows were' : 'screens were'} found.</p>}
          {list.map(({ source, name, about }) => {
            const on = !!picked && keyOf(picked) === keyOf(source)
            return (
              <button key={keyOf(source)} type="button" role="radio" aria-checked={on} className={cx(on && 'on')} onClick={() => setPicked(source)}>
                <span className="picture">{pictures[keyOf(source)] ? <img src={pictures[keyOf(source)]} alt="" /> : <Icon name="screen" size={28} />}</span>
                <b>{name}{on && <Icon name="check" size={16} />}</b><small>{about}</small>
              </button>
            )
          })}
        </div>
      )}
      <div className="share-options">
        <div>
          <h3>Quality</h3>
          <div className="row" role="group" aria-label="Size">{sizes.map((h) => <Button key={String(h)} className={cx(h === height && 'on')} aria-pressed={h === height} title={h === null ? 'As large as what you share' : undefined} onClick={() => setHeight(h)}>{sizeName(h)}</Button>)}</div>
          <div className="row" role="group" aria-label="Frames a second">{rates.map((f) => <Button key={f} className={cx(f === fps && 'on')} aria-pressed={f === fps} onClick={() => setFps(f)}>{f} fps</Button>)}</div>
        </div>
        {byPage ? <p className="hint">Sound isn't shared from Linux yet.</p> : tab === 'window'
          ? <Check on={sound} onChange={setSound} title="Share the sound of this app" hint="Only this app. Your other apps stay private." />
          : <Check on={sound} onChange={setSound} title="Share this PC's sound" hint="Everything you hear, except your friends' voices." />}
      </div>
      {(byPage || tab === 'screen') && <p className="card warn"><Icon name="warn" size={18} />Everyone watching sees everything on {byPage ? 'a shared screen' : 'this screen'}, notifications and messages too.</p>}
      {error && (found || byPage) && <p className="error" role="alert">{error}</p>}
      <footer className="split">
        <p className="hint">{routes.share === 'server'
          ? `Uses about ${Math.round(mbps * 10) / 10} Mbps of your upload, and the same from the server for each person watching.`
          : `Goes straight to who watches, and uses about ${Math.round(mbps * 10) / 10} Mbps of your upload for each of them. Your IP address is visible to them.`}</p>
        <Button onClick={onClose}>Cancel</Button>
        <Button look="main" icon="share" busy={busy} disabled={!picked && !byPage} onClick={start}>Start sharing</Button>
      </footer>
    </>
  )
}
