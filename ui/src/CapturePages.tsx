// Game capture's pages: what is recorded now, what was, and which server it goes by.
import { type ReactNode, useEffect, useRef, useState } from 'react'
import { call, failure, host, listen, media } from './bridge'
import { amount, type CapPage, captured, type CapSettings, edit, lately, long, nameOf, openCapture, press, type Recording, saveCapture, target, useCapture, useFollowedMic } from './capture'
import { GamesPage, KeysPage, QualityPage, SoundPage, StoragePage, UploadsPage } from './CaptureSettings'
import { ClipEditor } from './ClipEditor'
import { Icon } from './icons'
import { ask, can, complain, note, open, saveSettings, useStore } from './store'
import type { Me, Server } from './types'
import { SEEN, seenBy } from './Upload'
import { clock, Confirm, ContextMenu, cx, Field, IconButton, Loading, Modal, Select, ServerIcon, Tabs, TextField, useLoad } from './ui'
import { gameOf, Watch } from './Watch'
import { askDevices, leave, mute, showVoice, soundOf, useVoice } from './voice'

export type Screen = { id: string; name: string; width: number; height: number; primary: boolean }
/** The PC's screens, once what lists them is there. */
export const useScreens = (ready: boolean) => useLoad(() => (ready ? call<{ screens: Screen[] }>('share_sources').then((x) => { void call('share_close'); return x.screens }) : Promise.resolve([])), [ready]).data

export const useHome = () => useStore((s) => s.servers.find((x) => x.id === s.settings.home_server))

export const Info = ({ children, warm, icon = 'info' }: { children: ReactNode; warm?: boolean; icon?: string }) => <p className={cx('cap-info', warm && 'warm')} role={warm ? 'status' : undefined}><Icon name={icon} size={17} /><span>{children}</span></p>

/** "Today, 8:02 PM", or the day alone. */
export function when(seconds: number, time = true) {
  const d = new Date(seconds * 1000), now = new Date()
  const days = Math.round((new Date(now.toDateString()).getTime() - new Date(d.toDateString()).getTime()) / 864e5)
  const day = days === 0 ? 'Today' : days === 1 ? 'Yesterday' : d.toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: d.getFullYear() === now.getFullYear() ? undefined : 'numeric' })
  return time ? `${day}, ${clock(d.toISOString())}` : day
}

// ---- beside the pages ------------------------------------------------------------------------------

/** What is being recorded, wherever in the app one is. */
export function RecordingDock() {
  const live = useCapture((c) => c.now?.live)
  if (!live || (!live.file && !live.replay)) return null
  return (
    <div className="dock">
      <div>
        <b className={cx(!live.file && 'ready')}><i />{live.stopping ? 'Saving' : !live.file ? 'Replay ready' : live.started ? `Recording ${long(live.seconds)}` : 'Starting'}</b>
        <small>{live.screen ? 'Full screen' : live.game}</small>
      </div>
      {live.replay && <IconButton icon="replay" label="Clip the last moments" disabled={live.stopping} onClick={() => void press('clip')} />}
      {live.file && <IconButton icon="stop" label="Stop recording" className="red" disabled={live.stopping} onClick={() => void press(live.screen ? 'screen' : 'rec')} />}
    </div>
  )
}

export function VoiceDock() {
  const v = useVoice()
  const room = useStore((s) => s.live[v.server ?? '']?.rooms.find((r) => r.id === v.room)?.name)
  if (v.state === 'off') return null
  return (
    <div className="voice-panel">
      <button type="button" className="where" onClick={showVoice}>
        <b className={cx(v.state !== 'on' && 'waiting')}><Icon name="signal" size={15} />{v.state === 'on' ? 'Voice on' : v.state === 'joining' ? 'Joining…' : 'Reconnecting…'}</b>
        <small>{room}{v.ms != null && `, ${v.ms} ms`}</small>
      </button>
      <IconButton icon={v.muted ? 'micOff' : 'mic'} label={v.muted ? 'Unmute' : 'Mute'} className={cx(v.muted && 'red')} onClick={() => mute()} />
      <IconButton icon="hangup" label="Leave voice" className="red" onClick={() => void leave()} />
    </div>
  )
}

const GROUPS: { name: string; items: [CapPage, string, string][] }[] = [
  { name: 'Record', items: [['capture', 'camera', 'Capture'], ['sessions', 'film', 'Sessions'], ['clips', 'cut', 'Clips']] },
  { name: 'Settings', items: [['home', 'home', 'Home server'], ['qsession', 'sliders', 'Quality'], ['games', 'pad', 'Games'], ['uploads', 'upload', 'Uploads'], ['storage', 'folder', 'Storage'], ['sound', 'speaker', 'Sound'], ['keys', 'keys', 'Hotkeys']] },
]

export function CaptureSidebar({ page }: { page: CapPage }) {
  const home = useHome()
  const items = useCapture((c) => c.items)
  const live = useCapture((c) => !!c.now?.live)
  const talking = useVoice().state !== 'off'
  const count = (p: CapPage) => (p === 'sessions' || p === 'clips' ? items.filter((i) => i.kind === (p === 'sessions' ? 'session' : 'clip')).length : 0)
  return (
    <aside className="sidebar capturing">
      <header><b>Game capture</b><small>{home ? `Home server: ${home.name}` : 'No home server yet'}</small></header>
      <div className="scroll">
        {GROUPS.map((g) => (
          <section key={g.name}>
            <h3>{g.name}</h3>
            {g.items.map(([p, icon, name]) => {
              const here = !!home && (page === p || (p === 'qsession' && page === 'qclip'))
              return <button key={p} type="button" disabled={!home} className={cx('item', here && 'here')} aria-current={here || undefined} onClick={() => openCapture(p)}><Icon name={icon} size={18} /><span>{name}</span>{home && count(p) > 0 && <small>{count(p)}</small>}</button>
            })}
          </section>
        ))}
      </div>
      {(live || talking) && <footer><RecordingDock /><VoiceDock /></footer>}
    </aside>
  )
}

// ---- which page -----------------------------------------------------------------------------------

export function CaptureScreen({ page }: { page: CapPage }) {
  const home = useHome()
  const settings = useCapture((c) => c.settings)
  const known = useCapture((c) => !!c.now)
  const follow = useFollowedMic()
  const mic = useStore(() => soundOf().mic)
  const mics = useVoice().mics
  useEffect(() => { if (settings?.mic_sound && settings.mic_as_voice) askDevices() }, [settings?.mic_sound, settings?.mic_as_voice])
  useEffect(follow, [mic, mics, settings?.mic_as_voice])
  if (!settings || !known) return <main className="cap"><Loading /></main>
  if (!home) return <main className="cap"><Setup /></main>
  switch (page) {
    case 'capture': return <main className="cap"><CapturePage s={settings} /></main>
    case 'sessions': case 'clips': return <main className="cap"><Library key={page} kind={page === 'sessions' ? 'session' : 'clip'} /></main>
    case 'home': return <main className="cap"><HomePage home={home} s={settings} /></main>
    case 'qsession': case 'qclip': return <main className="cap"><QualityPage s={settings} of={page} /></main>
    case 'games': return <main className="cap"><GamesPage s={settings} home={home} /></main>
    case 'uploads': return <main className="cap"><UploadsPage s={settings} home={home} /></main>
    case 'storage': return <main className="cap"><StoragePage s={settings} /></main>
    case 'sound': return <main className="cap"><SoundPage s={settings} /></main>
    case 'keys': return <main className="cap"><KeysPage s={settings} /></main>
    case 'edit': return <main className="cap"><ClipEditor /></main>
  }
}

// ---- the home server ------------------------------------------------------------------------------

type Facts = { covers: boolean | null; may: boolean | null }
/** What a server brings to game capture. An older one doesn't say whether it has SteamGridDB, but its games tell. */
export function useFacts(server: Server | undefined): Facts {
  const id = server?.id
  const { data } = useLoad<Facts>(async () => {
    if (!id || !server?.signed_in) return { covers: null, may: null }
    const me = await ask<Me>(id, '/api/app/me')
    const covers = me.steamgriddb ?? await ask<unknown[]>(id, '/api/games').then((g) => g.length > 0, () => false)
    return { covers, may: can(me, 'upload') }
  }, [id, server?.signed_in])
  return data ?? { covers: null, may: null }
}

const Fact = ({ good, children }: { good: boolean; children: ReactNode }) => <span className="cap-fact"><span className={good ? 'good' : 'warm'}><Icon name={good ? 'check' : 'warn'} size={17} /></span>{children}</span>

function ServerChoice({ server, on, now, onPick }: { server: Server; on: boolean; now: boolean; onPick: () => void }) {
  const { covers, may } = useFacts(server)
  return (
    <button type="button" className="cap-choice cap-server" aria-pressed={on} disabled={!server.signed_in} onClick={onPick}>
      <ServerIcon name={server.name} picture={server.picture} />
      <span className="grow"><b>{server.name}</b><small>{server.shown}{now && ', your home server now'}</small>
        {!server.signed_in && <Fact good={false}>{server.waiting ? 'Your account there waits for approval.' : 'You\'re signed out there.'}</Fact>}
        {covers !== null && (covers ? <Fact good>Has game covers, from SteamGridDB</Fact> : <Fact good={false}>No game covers. SteamGridDB isn't set up there.</Fact>)}
        {may !== null && (may ? <Fact good>You can upload there</Fact> : <Fact good={false}>You can't upload there. Ask an administrator.</Fact>)}
      </span>
    </button>
  )
}

const makeHome = async (server: Server) => {
  await saveSettings({ home_server: server.id })
  note(`${server.name} is your home server.`)
}

function Setup() {
  const servers = useStore((s) => s.servers)
  const s = useCapture((c) => c.settings)
  const [picked, setPicked] = useState<string | null>(null)
  const [hidden, setHidden] = useState(!!s?.private)
  const chosen = servers.find((s) => s.id === picked) ?? servers.find((s) => s.signed_in)
  const use = async (server: Server) => {
    if (hidden !== !!s?.private) await saveCapture({ private: hidden })
    await makeHome(server)
    openCapture()
  }
  return (
    <div className="cap-scroll" style={{ padding: '56px 40px' }}>
      <div className="cap-settings cap-setup">
        <Icon name="home" size={38} />
        <h1>Choose your home server</h1>
        <p className="lead">Game capture works with one of your servers. Game names and covers come from it, and your clips go there unless you pick another.</p>
        <div className="cap-choices">{servers.map((s) => <ServerChoice key={s.id} server={s} on={s === chosen} now={false} onPick={() => setPicked(s.id)} />)}</div>
        <div className="cap-card"><div className="cap-row w210"><div className="grow"><b>Who can see your clips</b><small>{s?.up_clips === false ? 'For the ones you upload.' : 'Clips upload on their own once saved.'} {hidden ? 'Private ones are for you and people who may see private media.' : 'Public ones are for everyone on the server.'}</small></div><Select label="Who can see your clips" value={hidden ? 'private' : 'public'} onChange={(v) => setHidden(v === 'private')} options={SEEN} /></div></div>
        {chosen ? <button type="button" className="plain-button main large" onClick={() => void use(chosen)}>Use {chosen.name}</button> : <Info warm icon="warn">Sign in to a server first.</Info>}
        <small>You can change both later in Settings. Your other servers work as before.</small>
      </div>
    </div>
  )
}

function HomePage({ home, s }: { home: Server; s: CapSettings }) {
  const servers = useStore((x) => x.servers)
  const [picked, setPicked] = useState<string | null>(null)
  const { covers } = useFacts(home)
  const chosen = servers.find((x) => x.id === picked)
  const next = useFacts(chosen)
  const to = s.upload_to && s.upload_to !== home.id ? servers.find((x) => x.id === s.upload_to) : null
  return (
    <div className="cap-scroll settle"><div className="cap-settings">
      <h1>Home server</h1>
      {!chosen ? <>
        <div className="cap-card cap-at"><ServerIcon name={home.name} picture={home.picture} size={56} /><div className="grow"><b>{home.name}</b><small>{home.shown}, {home.signed_in ? `signed in as ${home.username}` : 'signed out'}</small></div><button type="button" className="plain-button" onClick={() => setPicked(home.id)}>Change</button></div>
        <h2>What it's used for</h2>
        <div className="cap-card">
          <div className="cap-row"><span className={covers === false ? 'warm' : 'good'}><Icon name={covers === false ? 'warn' : 'check'} size={20} /></span><div className="grow"><b>Game names and covers</b><small>{covers === false ? 'No covers. An administrator can set up SteamGridDB on its website.' : 'From SteamGridDB, with the key this server has. Games its people added are found too.'}</small></div></div>
          <div className="cap-row"><span className="good"><Icon name="check" size={20} /></span><div className="grow"><b>Uploads</b><small>{to ? `New clips go to ${to.name} instead` : (s.up_clips ? 'Clips go here automatically' : 'Clips go here when you upload one') + (s.up_sessions ? ', and so do full sessions' : '. Full sessions stay on this PC.')}</small></div><button type="button" className="small-button" aria-label="Upload settings" onClick={() => openCapture('uploads')}>Change</button></div>
          <KeptThere />
        </div>
        <Info icon="screen">The recordings folder, sound devices and hotkeys stay on this PC.</Info>
      </> : <>
        <div className="cap-choices">{servers.map((x) => <ServerChoice key={x.id} server={x} on={x.id === picked} now={x.id === home.id} onPick={() => setPicked(x.id)} />)}</div>
        {chosen.id !== home.id && (
          <div className="cap-card cap-tracks"><b>If you change to {chosen.name}</b>
            <ul className="cap-list"><li>New clips go there. What's on {home.name} stays there.</li><li>Your folders are matched with its games again.</li><li>{next.covers === false ? 'Games show without covers until its administrator sets up SteamGridDB.' : 'Game covers come from there.'}</li></ul></div>
        )}
        <div className="cap-buttons"><button type="button" className="plain-button" onClick={() => setPicked(null)}>Cancel</button><button type="button" className="plain-button main" disabled={chosen.id === home.id} onClick={() => void makeHome(chosen).then(() => setPicked(null))}>Make it my home server</button></div>
      </>}
    </div></div>
  )
}

/** Whether the settings are with the account there, and the offer to take up what another PC left. */
function KeptThere() {
  const { data, reload } = useLoad(() => call<{ can: boolean; other: boolean }>('capture_kept'), [])
  const take = async () => {
    try { await call('capture_take_kept'); note('This PC has the settings from your other one now.') } catch (e) { complain(e) }
    reload()
  }
  const good = data?.can !== false
  return (
    <div className="cap-row"><span className={good ? 'good' : 'warm'}><Icon name={good ? 'check' : 'warn'} size={20} /></span><div className="grow"><b>Your capture settings</b><small>{good
      ? data?.other ? 'Your other PC left its settings there. This one still has its own.' : 'Quality, game rules, uploads and matched folders are kept with your account there, so another PC starts with the same'
      : 'They stay on this PC. This server has to be updated before it can keep them.'}</small></div>{data?.other && <button type="button" className="small-button" onClick={() => void take()}>Use those</button>}</div>
  )
}

// ---- capture --------------------------------------------------------------------------------------

type Obs = { recording_ready: boolean; more: number; needs_runtime?: boolean }

/** What recording needs that isn't on this PC yet. */
function Download() {
  const ready = useCapture((c) => !!c.now?.ready && c.now.cutter)
  const { data: obs, reload } = useLoad(() => call<Obs>('share_ready'), [ready])
  const { data: cutter } = useLoad(() => call<number>('capture_ffmpeg_size'), [])
  const [have, setHave] = useState<number | null>(null)
  const [error, setError] = useState<string | null>(null)
  if (ready || !obs || cutter === null) return null
  if (obs.needs_runtime) {
    return (
      <div className="cap-card cap-space warned"><span className="warm"><Icon name="warn" size={20} /></span><div className="grow"><b>A part of Windows is missing</b><small>Recording needs Microsoft's Visual C++ runtime. Install it, then come back here.</small></div>
        <button type="button" className="small-button" onClick={() => host.openLink('https://aka.ms/vs/17/release/vc_redist.x64.exe')}>Get it from Microsoft</button><button type="button" className="small-button" onClick={reload}>I installed it</button></div>
    )
  }
  const first = captured().now?.ready ? 0 : obs.more
  const size = first + (captured().now?.cutter ? 0 : cutter)
  const fetch = async () => {
    setError(null)
    setHave(0)
    const off = listen<{ have: number; what?: string }>('share_setup', (e) => setHave(e.what ? first + e.have : e.have))
    try {
      if (first) await call('share_setup', { again: false })
      await call('capture_ffmpeg')
    } catch (e) { setError(failure(e).text) } finally { off(); setHave(null); reload() }
  }
  return (
    <div role="status" className="cap-card cap-space"><span className="blue"><Icon name="info" size={20} /></span><div className="grow"><b>Recording needs a download first</b>
      <small>{error ?? `Parts of OBS Studio and FFmpeg, the free programs that record and cut video: ${amount(size)}, once. They come from their own releases, and are checked before they're used.`}</small>
      {have !== null && <progress max={size} value={have} aria-label="Download" />}</div>
      <button type="button" className="small-button" disabled={have !== null} onClick={() => void fetch()}>{have !== null ? `${Math.floor((have / size) * 100)}%` : error ? 'Try again' : 'Download'}</button></div>
  )
}

function SpaceNote() {
  const space = useCapture((c) => c.now?.space)
  if (!space) return null
  const text = space.is === 'made'
    ? `${space.drive} was almost full, so ${space.deleted.length === 1 ? 'the oldest session was' : `the ${space.deleted.length} oldest sessions were`} deleted: ${space.deleted.map((d) => `${d.game}, ${when(d.when, false)}, ${amount(d.size)}`).join('; ')}.`
    : space.is === 'full' ? `${space.drive} is almost full, and no older session could be deleted. The next recording replaces this one, unless you free up space or keep it too.`
      : `${space.drive} is almost full, and no session may be deleted. Free up some space, or change what is kept.`
  const warned = space.is !== 'made'
  return (
    <div role="status" className={cx('cap-card cap-space', warned && 'warned')}><span className={warned ? 'warm' : 'good'}><Icon name={warned ? 'warn' : 'check'} size={20} /></span>
      <div className="grow"><b>{space.is === 'made' ? 'Made room for this recording' : space.is === 'full' ? 'Recording stopped and saved' : 'Nothing can be recorded'}</b><small>{text}</small></div>
      <button type="button" className="small-button" onClick={() => openCapture('storage')}>Storage settings</button><IconButton icon="close" size={17} label="Close this message" onClick={() => void call('capture_space_seen')} /></div>
  )
}

/** The running game, now and then, while nothing records it. */
function usePreview(on: boolean, game: string | null | undefined) {
  const [picture, setPicture] = useState<string | null>(null)
  useEffect(() => {
    setPicture(null)
    if (!on || !game) return
    let here = true
    void (async () => {
      while (here) {
        if (!document.hidden) {
          const source = await call<unknown>('capture_window').catch(() => null)
          const image = source && here ? await call<string | null>('share_preview', { source }).catch(() => null) : null
          if (here && image?.startsWith('data:image/')) setPicture(image)
        }
        await new Promise((done) => setTimeout(done, 5000))
      }
    })()
    return () => { here = false; void call('share_close').catch(() => {}) }
  }, [on, game])
  return picture
}

/** Whether anyone can see this page, which is asked every second while `on`. */
function useInSight(on: boolean) {
  const [seen, setSeen] = useState(false)
  useEffect(() => {
    if (!on) return setSeen(false)
    let here = true
    const look = () => void (document.hidden ? Promise.resolve(false) : host.inSight()).catch(() => true).then((x) => { if (here) setSeen(x) })
    look()
    const timer = setInterval(look, 1000)
    document.addEventListener('visibilitychange', look)
    window.addEventListener('focus', look)
    return () => { here = false; clearInterval(timer); document.removeEventListener('visibilitychange', look); window.removeEventListener('focus', look) }
  }, [on])
  return seen
}

/** What is being recorded, as it happens. Each picture is asked for once the last one is there, so none pile up,
 *  and drawn over it, so that nothing flashes in between. */
function LivePicture({ alt }: { alt: string }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const on = canvas.current!, it = new Image()
    let timer = 0
    const next = () => { it.src = media('local', `/live/${performance.now()}`) }
    it.onload = () => {
      if (on.width !== it.naturalWidth || on.height !== it.naturalHeight) Object.assign(on, { width: it.naturalWidth, height: it.naturalHeight })
      on.getContext('2d')?.drawImage(it, 0, 0)
      next()
    }
    it.onerror = () => { timer = window.setTimeout(next, 500) }
    next()
    void call('capture_watch', { on: true }).catch(() => {})
    return () => { it.onload = it.onerror = null; clearTimeout(timer); void call('capture_watch', { on: false }).catch(() => {}) }
  }, [])
  return <canvas ref={canvas} role="img" aria-label={alt} />
}

function CapturePage({ s }: { s: CapSettings }) {
  const now = useCapture((c) => c.now)!
  const latest = useCapture((c) => c.items).filter((i) => i.kind === 'session' && !i.open).slice(0, 3)
  const { live, game, keys } = now
  const file = !!live?.file
  const seen = useInSight(s.preview && !!live)
  const preview = usePreview(s.preview && !live && now.ready, game)
  const screens = useScreens(now.ready)
  const auto = s.start !== 'none'
  const waiting = !live && !game
  const rule = game ? s.rules[game] ?? s.start : s.start
  const screenName = (() => { const x = screens?.find((y) => (s.screen ? y.id === s.screen : y.primary)); return x && !x.primary ? x.name : 'Main screen' })()
  const about = live ? (live.screen ? `Everything on ${screenName === 'Main screen' ? 'the main screen' : screenName}` : !live.file ? 'Keeping the last moments ready' : live.auto ? 'Started automatically when the game did' : 'You started this one')
    : game ? `${game} is running` : auto ? 'Ready for your next game' : 'Automatic recording is off'
  const under = (key: string) => <span className="under-text">{key || 'No key'}</span>
  const shows = live?.screen ? 'What the screen shows' : 'What the game shows'
  const line = (name: string, k: 'game_sound' | 'comm_sound' | 'mic_sound' | 'voice_sound') => <label className="cap-line"><span>{name}</span><input type="checkbox" checked={s[k]} onChange={(e) => void saveCapture({ [k]: e.target.checked })} /></label>
  return (
    <>
      <header className="cap-head"><h1>Capture</h1><p>{about}</p></header>
      <div className="cap-scroll"><div className="cap-two">
        <section aria-label="What is being captured">
          <Download />
          <SpaceNote />
          {waiting ? (
            <div className="cap-card cap-empty"><Icon name="pad" size={40} /><h2>No game is running</h2><p>{auto ? s.start === 'all' ? 'Launch one and recording starts automatically. It stops when you quit.' : 'Launch one and its last moments are kept ready to clip.' : 'Launch one to record it, or record the full screen now.'}</p></div>
          ) : (
            <div className={cx('cap-view', file && 'on', !s.preview && 'shut')}>
              {s.preview && (live ? seen && <LivePicture alt={shows} /> : preview && <img src={preview} alt={shows} />)}
              {live?.black && <span className="black">The game's window shows nothing that can be recorded.{s.exclusive ? ' It\'s recorded from the screen while it\'s in front.' : ' Turn on exclusive full screen under Games, or set the game to borderless.'}</span>}
              <span className="pill"><i />{!live ? 'Not recording' : live.stopping ? 'Saving' : !file ? `Keeping the last ${lately(s.replay)}` : live.started ? `Recording ${long(live.seconds)}` : 'Starting'}</span>
              <span className="what">{live?.screen ? screenName : live?.game ?? game}</span>
              <button type="button" onClick={() => void saveCapture({ preview: !s.preview })}><Icon name={s.preview ? 'eye-off' : 'eye'} size={17} />{s.preview ? 'Hide preview' : 'Show preview'}</button>
            </div>
          )}
          <div className="cap-big">
            {live && file && <button type="button" className="end" disabled={live.stopping} onClick={() => void press(live.screen ? 'screen' : 'rec')}><Icon name="stop" /><span><span>Stop</span>{under(live.screen ? keys.screen : keys.rec)}</span></button>}
            {(live ? !file && !live.screen : !!game) && <button type="button" className="rec" disabled={!now.ready || live?.stopping} onClick={() => void press('rec')}><Icon name="dot" /><span><span>Record {game ?? live?.game}</span>{under(keys.rec)}</span></button>}
            {live?.replay && <button type="button" disabled={live.stopping} onClick={() => void press('clip')}><Icon name="replay" /><span><span>Clip last {lately(s.replay)}</span>{under(keys.clip)}</span></button>}
            {live && file && <button type="button" disabled={!live.started || live.stopping} onClick={() => void press('mark')}><Icon name="flag" /><span><span>Mark</span>{under(keys.mark)}</span></button>}
            {!live && <button type="button" className={cx(!game && 'rec')} disabled={!now.ready} onClick={() => void press('screen')}><Icon name="screen" /><span><span>Record full screen</span>{under(keys.screen)}</span></button>}
          </div>
          {latest.length > 0 && <>
            <div className="cap-latest"><h2>Latest sessions</h2><button type="button" className="link-button" onClick={() => openCapture('sessions')}>See all</button></div>
            <div className="cap-grid few">{latest.map((i) => <Card key={i.id} i={i} />)}</div>
          </>}
        </section>
        <section aria-label="Capture options">
          <label className="cap-card cap-row" style={{ padding: '14px 16px' }}><span className="grow"><b>Record games automatically</b><small>{auto ? s.start === 'all' ? 'Starts when a game does, and stops when you quit it' : 'Only the last moments, until you press the key' : 'You start every recording yourself'}{game && rule !== s.start ? `. ${game} has a rule of its own.` : ''}</small></span><input type="checkbox" checked={auto} onChange={(e) => void saveCapture({ start: e.target.checked ? 'all' : 'none' })} /></label>
          <div className="cap-card pad">
            <h2 style={{ marginBottom: 9 }}>Full screen recording</h2>
            <Select label="Screen to record" value={s.screen && screens?.some((x) => x.id === s.screen) ? s.screen : screens?.find((x) => x.primary)?.id ?? ''} disabled={!screens?.length}
              options={screens?.length ? screens.map((x) => ({ value: x.id, name: `${x.primary ? 'Main screen' : x.name}, ${x.width} × ${x.height}` })) : [{ value: '', name: 'Main screen' }]}
              onChange={(id) => void saveCapture({ screen: screens?.find((x) => x.id === id)?.primary ? null : id })} />
            <p style={{ margin: '8px 0 0' }}><small>Everything on it is recorded, notifications and messages too.</small></p>
          </div>
          <div className="cap-card pad">
            <h2 style={{ marginBottom: 4 }}>Sound</h2>
            {line(s.all_audio ? 'All system audio' : 'The game', 'game_sound')}{line('Communication device', 'comm_sound')}{line('Your microphone', 'mic_sound')}{line('Friends in Hearth voice', 'voice_sound')}
          </div>
          <div className="cap-card">
            <div className="cap-pair"><div className="grow"><b>Sessions</b><small>{s.height}p, {s.fps} fps, {s.rate === 'cqp' ? `quality ${s.level}` : `${s.mbps} Mbps`}{s.hdr && ', HDR'}</small></div><button type="button" className="small-button" aria-label="Change the quality of sessions" onClick={() => openCapture('qsession')}>Change</button></div>
            <div className="cap-pair"><div className="grow"><b>Clips</b><small>{s.clip_same ? 'Same as the session' : `${s.clip_height}p, ${s.clip_fps} fps, ${s.clip_constant ? `quality ${s.clip_level}` : `${s.clip_mbps} Mbps`}`}</small></div><button type="button" className="small-button" aria-label="Change the quality of clips" onClick={() => openCapture('qclip')}>Change</button></div>
          </div>
        </section>
      </div></div>
    </>
  )
}

// ---- what was recorded ----------------------------------------------------------------------------

export type Told = { text: string; look: 'good' | 'warm' | 'blue' | ''; icon: string; act?: () => void; tip: string }
function useStatus(i: Recording, ask: () => void): Told {
  const sending = useCapture((c) => c.sending[i.id])
  const made = useCapture((c) => c.making[i.id])
  const servers = useStore((s) => s.servers)
  const name = (id: string) => servers.find((s) => s.id === id)?.name ?? 'a server you left'
  if (i.open && !i.making) return { text: 'Being recorded', look: 'warm', icon: 'dot', tip: 'Being recorded' }
  if (i.making) return { text: made === undefined ? 'Waiting to be made' : `Being made, ${Math.floor(made * 100)}%`, look: 'blue', icon: 'cut', tip: 'Being made' }
  if (i.send?.code === 'game') return { text: 'Waits until you pick its game', look: 'warm', icon: 'warn', act: () => openCapture('uploads'), tip: 'Pick its game' }
  if (i.send?.why) return { text: i.send.why, look: 'warm', icon: 'warn', act: () => void upload(i, servers.some((s) => s.id === i.send!.server) ? i.send!.server : null), tip: `${i.send.why} Click to try again.` }
  if (i.send) return { text: sending ? `Uploading, ${Math.floor((sending.sent / Math.max(1, sending.size)) * 100)}%` : 'Waiting to upload', look: 'blue', icon: 'upload', tip: `Going to ${name(i.send.server)}` }
  const on = i.on.find((o) => servers.some((s) => s.id === o.server))
  if (on) return { text: `On ${name(on.server)}`, look: 'good', icon: 'check', act: on.video ? () => open(on.server, { at: 'video', id: on.video! }) : undefined, tip: on.video ? `Show it on ${name(on.server)}` : `On ${name(on.server)}` }
  const to = target(i.folder)
  return { text: 'On this PC', look: '', icon: 'upload', act: ask, tip: to ? `Upload to ${name(to)}` : 'Upload' }
}

/** Without saying who can see it, it is as chosen for it before. */
async function upload(i: Recording, server: string | null, hidden?: boolean) {
  const to = server ?? target(i.folder)
  if (await call('capture_upload', { id: i.id, server: to, private: hidden ?? null }).catch(complain)) note(`Uploading to ${nameOf(to ?? '')}.`)
}

export function Card({ i }: { i: Recording }) {
  const session = i.kind === 'session'
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null)
  const [now, setNow] = useState<'play' | 'rename' | 'upload' | 'delete' | null>(null)
  const [bad, setBad] = useState(false)
  const [to, setTo] = useState<string | null>(null)
  const ask = (server: string | null) => { setTo(server); setNow('upload') }
  const status = useStatus(i, () => ask(null))
  const cutter = useCapture((c) => !!c.now?.cutter)
  const servers = useStore((s) => s.servers).filter((s) => s.signed_in)
  const idle = !i.open && !i.making
  const label = `${i.title}, ${when(i.when, session)}`
  return (
    <article className="cap-card rec-card" onContextMenu={(e) => { e.preventDefault(); setMenu({ x: e.clientX, y: e.clientY }) }}>
      <div className="rec-picture">
        <button type="button" aria-label={`Play ${label}`} disabled={!idle} onClick={() => setNow('play')}>{!bad && (i.picture || (cutter && idle)) ? <img src={media('local', `/${i.id}/picture`)} alt="" loading="lazy" draggable={false} onError={() => setBad(true)} /> : <Icon name="video" size={34} />}</button>
        {!i.open && <b className="rec-time">{long(i.seconds)}</b>}
        {session && <button type="button" className="rec-keep" aria-label={`Keep ${label}`} aria-pressed={i.kept} title={i.kept ? 'Kept. Never deleted to make room.' : 'Keep. Don\'t delete it to make room.'} onClick={() => void call('capture_keep', { id: i.id, on: !i.kept }).catch(complain)}><Icon name={i.kept ? 'lock' : 'unlocked'} size={17} /></button>}
      </div>
      <div className="rec-about">
        <b title={i.title}>{i.title}</b><small>{session ? `${i.title === gameOf(i) ? '' : `${gameOf(i)}, `}${when(i.when)}` : i.game}</small>
        <div>
          <div><small>{i.open ? 'Not finished yet' : amount(i.size)}{!session && `, ${when(i.when, false)}`}</small><small className={status.look} title={status.text}>{status.text}</small></div>
          {session && <IconButton icon="cut" label={`Make a clip from ${label}`} title="Make a clip" className="blue" disabled={!idle} onClick={() => edit(i.id)} />}
          <IconButton icon={status.icon} label={status.act && status.icon === 'upload' ? `Upload ${i.title}` : status.text} title={status.tip} className={status.look || 'blue'} disabled={!status.act && status.look !== 'good'} onClick={status.act} />
        </div>
      </div>
      {menu && (
        <ContextMenu at={menu} label={i.title} onClose={() => setMenu(null)}>
          <button type="button" role="menuitem" disabled={!idle} onClick={() => { setMenu(null); setNow('play') }}><Icon name="playing" size={17} />Play</button>
          <button type="button" role="menuitem" disabled={!idle} onClick={() => { setMenu(null); edit(i.id) }}><Icon name="cut" size={17} />Make a clip</button>
          {i.send && !i.making ? <button type="button" role="menuitem" onClick={() => { setMenu(null); void call('capture_upload_stop', { id: i.id }).catch(complain) }}><Icon name="close" size={17} />Don't upload it</button>
            : idle && servers.filter((s) => !i.on.some((o) => o.server === s.id)).map((s) => <button key={s.id} type="button" role="menuitem" onClick={() => { setMenu(null); ask(s.id) }}><Icon name="upload" size={17} />Upload to {s.name}</button>)}
          <button type="button" role="menuitem" disabled={!idle} onClick={() => { setMenu(null); setNow('rename') }}><Icon name="pencil" size={17} />Rename</button>
          <button type="button" role="menuitem" onClick={() => { setMenu(null); void host.showRecording(i.id).catch(complain) }}><Icon name="folder" size={17} />Show in its folder</button>
          <hr />
          <button type="button" role="menuitem" className="bad" disabled={!idle} onClick={() => { setMenu(null); setNow('delete') }}><Icon name="trash" size={17} />Delete</button>
        </ContextMenu>
      )}
      {now === 'play' && <Watch i={i} status={status} onDelete={() => setNow('delete')} onClose={() => setNow(null)} />}
      {now === 'upload' && <SendOut i={i} to={to} onClose={() => setNow(null)} />}
      {now === 'rename' && <Rename i={i} onClose={() => setNow(null)} />}
      {now === 'delete' && <Confirm title={`Delete "${i.title}"?`} text={`It goes to the recycle bin.${i.on.length ? ' What\'s on a server stays there.' : ''}`} yes="Delete" onClose={() => setNow(null)} onYes={() => call('capture_delete', { id: i.id }).catch(complain)} />}
    </article>
  )
}

/** Where a recording goes, and who can see it there. */
function SendOut({ i, to, onClose }: { i: Recording; to: string | null; onClose: () => void }) {
  const servers = useStore((s) => s.servers).filter((s) => s.signed_in && !i.on.some((o) => o.server === s.id))
  const [picked, setPicked] = useState(to ?? target(i.folder))
  const [hidden, setHidden] = useState(!!captured().settings?.private)
  const server = servers.find((s) => s.id === picked) ?? servers[0]
  return (
    <Modal title={`Upload the ${i.kind}`} onClose={onClose}>
      <form className="stack" onSubmit={(e) => { e.preventDefault(); onClose(); void upload(i, server.id, hidden) }}>
        <p>{i.title}</p>
        {server ? <>
          <Field label="Upload to">{(id) => <Select id={id} value={server.id} onChange={setPicked} options={servers.map((s) => ({ value: s.id, name: s.name }))} />}</Field>
          <div className="field"><label>Who can see it</label>
            <Tabs boxed value={hidden ? 'private' : 'public'} onChange={(v) => setHidden(v === 'private')} options={SEEN} />
            <p className="hint">{seenBy(hidden)}</p>
          </div>
        </> : <p className="hint">Sign in to a server first.</p>}
        <footer><button type="submit" className="button main" disabled={!server}>Upload</button></footer>
      </form>
    </Modal>
  )
}

function Rename({ i, onClose }: { i: Recording; onClose: () => void }) {
  const [title, setTitle] = useState(i.title)
  const [error, setError] = useState<string | null>(null)
  return (
    <Modal title={`Rename the ${i.kind}`} onClose={onClose}>
      <form className="stack" onSubmit={(e) => { e.preventDefault(); call('capture_rename', { id: i.id, title }).then(onClose, (x) => setError(failure(x).text)) }}>
        <TextField label="Title" data-first maxLength={80} value={title} error={error} onChange={(e) => setTitle(e.target.value)} />
        <footer><button type="submit" className="button main" disabled={!title.trim()}>Rename</button></footer>
      </form>
    </Modal>
  )
}

function Library({ kind }: { kind: 'session' | 'clip' }) {
  const all = useCapture((c) => c.items).filter((i) => i.kind === kind)
  const folder = useCapture((c) => c.folder)
  const [find, setFind] = useState('')
  const [game, setGame] = useState('')
  useEffect(() => { void call('capture_library').then((l) => l, () => {}) }, [])
  const games = [...new Set(all.map((i) => i.folder))].sort((a, b) => a.localeCompare(b))
  const words = find.trim().toLowerCase()
  const shown = all.filter((i) => (!game || i.folder === game) && `${i.title} ${i.game}`.toLowerCase().includes(words))
  const inside = kind === 'session' ? 'sessions' : 'clips'
  return (
    <>
      <header className="cap-head"><h1>{kind === 'session' ? 'Sessions' : 'Clips'}</h1><p className="path" title={folder}>{folder}\{inside}{game && `\\${game}`}</p>
        <IconButton icon="folder" label="Open the folder" onClick={() => void host.openRecordings(inside, game).catch(complain)} />
        <label className="search"><Icon name="search" size={16} /><input type="text" aria-label="Find" placeholder="Title or game" value={find} onChange={(e) => setFind(e.target.value)} /></label>
        <span className="w180"><Select label="Game" value={games.includes(game) ? game : ''} onChange={setGame} options={[{ value: '', name: 'All games' }, ...games.map((g) => ({ value: g, name: g }))]} /></span>
      </header>
      <div className="cap-scroll">
        <div className="cap-grid">{shown.map((i) => <Card key={i.id} i={i} />)}</div>
        {!shown.length && <p className="cap-none">{all.length ? 'Nothing matches.' : kind === 'session' ? 'Nothing is recorded yet. What you record shows up here.' : 'No clips yet. Make one from a session, or press the key for the last moments while you play.'}</p>}
      </div>
    </>
  )
}

