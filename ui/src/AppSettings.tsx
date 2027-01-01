// The settings of the app itself, whichever server is open, or none.
import { type CSSProperties, useEffect, useRef, useState } from 'react'
import { type Chime, LOUDEST, QUIETEST } from '../voice/messages'
import { LINUX, MAC, call, host } from './bridge'
import { RecordingDock, VoiceDock } from './CapturePages'
import { useCapture } from './capture'
import { Icon } from './icons'
import { type Obs, useObsDownload } from './SharePicker'
import { isOn, loudOf, SOUNDS } from './sounds'
import { awayAfter, complain, note, openPrefs, type PrefsTab, saveSettings, useStore } from './store'
import { UpdateHistory } from './UpdateHistory'
import { busyWith, install, later, look, update, useLook, useUpdate } from './updates'
import { Button, bytes, Check, cx, Field, IconButton, Loading, Select, useLoad } from './ui'
import { askDevices, playSound, setOwnSound, soundChanged, soundOf, testMic, useVoice } from './voice'

const TABS: [PrefsTab, string, string][] = [['general', 'sliders', 'General'], ['voice', 'mic', 'Voice'], ['sounds', 'speaker', 'Sounds'], ['updates', 'download', 'Updates']]

export function PrefsSidebar({ tab }: { tab: PrefsTab }) {
  const { update } = useUpdate()
  const live = useVoice().state !== 'off'
  return (
    <aside className="sidebar prefs-side">
      <header><b>App settings</b><small>{update ? `Hearth ${update.version}` : 'Hearth'}</small></header>
      <div className="scroll">
        <nav aria-label="App settings">
          {TABS.map(([value, icon, name]) => (
            <button key={value} type="button" className={cx('item', tab === value && 'here')} aria-current={tab === value || undefined} onClick={() => openPrefs(value)}>
              <Icon name={icon} size={18} /><span>{name}</span>{value === 'updates' && update?.new && <i className="dot" aria-label="There's a newer version" />}
            </button>
          ))}
        </nav>
      </div>
      <Docks live={live} />
    </aside>
  )
}

export function Docks({ live }: { live: boolean }) {
  const recording = useCapture((c) => !!c.now?.live)
  return live || recording ? <footer><RecordingDock /><VoiceDock /></footer> : null
}

export function PrefsScreen({ tab }: { tab: PrefsTab }) {
  return <main className="page prefs"><div className="scroll pad settings">{tab === 'general' ? <GeneralTab /> : tab === 'voice' ? <VoiceTab /> : tab === 'sounds' ? <SoundsTab /> : <UpdatesTab />}</div></main>
}

const AWAY = [[5, '5 minutes'], [10, '10 minutes'], [15, '15 minutes'], [30, '30 minutes'], [60, '1 hour'], [0, 'Never']] as const

function GeneralTab() {
  const settings = useStore((s) => s.settings)
  return (
    <>
      <h1>General</h1>
      <div className="card list">
        {!LINUX && <><Check title={MAC ? 'Open when you sign in' : 'Start with Windows'} hint={MAC ? 'Opens quietly, with its icon in the menu bar' : 'Opens quietly beside the clock'} on={!!settings.start_with_windows} onChange={(on) => void saveSettings({ start_with_windows: on })} />
        <Check title="Keep running when closed" hint={`Stay in voice and get messages. Quit it from its icon ${MAC ? 'in the menu bar' : 'beside the clock'}.`} on={!settings.close_quits} onChange={(on) => void saveSettings({ close_quits: !on })} /></>}
        {!MAC && <div className="row line-item">
          <span><b>Show me as away</b><small>After this long without touching the keyboard, mouse or controller, or talking in voice</small></span>
          <Select label="Show me as away" value={awayAfter(settings)} options={AWAY.map(([value, name]) => ({ value: value as number, name }))} onChange={(away_after) => void saveSettings({ away_after })} />
        </div>}
      </div>
      <h3>Chat</h3>
      <div className="card list">
        <Check title="Tell me when I'm mentioned" hint={`${LINUX || MAC ? 'Plays a sound' : 'Shows a notification'} when someone writes @ and your username in a room you're not looking at`} on={settings.mention_notes !== false} onChange={(on) => void saveSettings({ mention_notes: on })} />
        <Check title="Compact clips" hint="Show clips in chats as a small row, not a large picture" on={!!settings.compact_clips} onChange={(on) => void saveSettings({ compact_clips: on })} />
        <Check title="Link previews" hint="Show the title, picture and video of links in chats. Hearth gets these from each site, which can see your IP address." on={settings.link_previews ?? true} onChange={(on) => void saveSettings({ link_previews: on })} />
      </div>
      <p className="hint">To mute one server, or choose what it notifies you about, right-click its icon on the left.</p>
      <h3>Screen sharing</h3>
      {MAC ? <p className="hint">Sharing your screen from a Mac isn't possible yet. You can watch what others share.</p> : <ObsCard />}
    </>
  )
}

function UpdatesTab() {
  const settings = useStore((s) => s.settings)
  const now = useLook()
  useVoice() // What closing the app would cut off.
  if (!now) return <Loading />
  const busy = now.is === 'ready' ? busyWith() : null
  const says = !now.able ? 'This version can\'t update itself. Download a newer one to update it.'
    : now.error ? now.error.text
      : { unknown: 'Not looked for a newer version yet.', looking: 'Looking for a newer version…', newest: 'You have the newest version.', found: `Version ${now.new} is available.`, fetching: `Downloading version ${now.new}. ${now.size ? `${bytes(now.have)} of ${bytes(now.size)}` : ''}`,
        ready: `Version ${now.new} is downloaded. ${busy ? `${busy} Updating closes the app for a moment.` : 'Hearth closes for a moment to install it.'}` }[now.is]
  return (
    <>
      <h1>Updates</h1>
      <div className="card list">
        <div className="row line-item">
          <Icon name="download" />
          <span><b>Hearth {now.version}</b><small className={cx(now.able && now.error && 'error')} role={now.able && now.error ? 'alert' : 'status'}>{says}</small>
            {now.is === 'fetching' && <progress max={now.size || undefined} value={now.size ? now.have : undefined} aria-label="Download" />}</span>
          {now.able && (now.is === 'found' ? <Button look="main" onClick={() => void update()}>Update now</Button>
            : now.is === 'ready' ? <Button look="main" onClick={() => void install()}>Restart and update</Button>
              : <Button busy={now.is === 'looking' || now.is === 'fetching'} onClick={() => void look()}>Check for updates</Button>)}
        </div>
        <Check title="Update automatically" hint="Downloads new versions by itself, and installs them the next time you open the app" disabled={!now.able} on={now.able && settings.auto_update !== false}
          onChange={(on) => { void saveSettings({ auto_update: on }); if (on && now.is === 'found') void call('update_fetch').catch(() => {}) }} />
      </div>
      {now.able && <p className="hint">Hearth looks for a newer version when it opens, on GitHub. Each one is checked to be from its makers before it's installed.</p>}
      <UpdateHistory now={now} />
    </>
  )
}

/** Says that there is a newer version, once each time the app is opened. */
export function UpdateNote() {
  const { update: now, later: put } = useUpdate()
  const auto = useStore((s) => s.settings.auto_update !== false)
  const there = useStore((s) => s.prefs === 'updates')
  if (!now?.new || there || put === now.new || !(now.is === 'ready' || now.is === 'fetching' || (now.is === 'found' && !auto)) || (auto && now.is === 'fetching')) return null
  return (
    <section className="update-note" role="status" aria-label="Update">
      <Icon name="download" />
      <div>
        <b>{now.is === 'ready' ? `Hearth ${now.new} is ready` : `Hearth ${now.new} is available`}</b>
        <small>{now.is === 'fetching' ? 'Downloading…' : now.is === 'ready' && auto ? 'It\'s installed the next time you open the app.' : 'The app closes for a moment to update.'}</small>
        {now.is === 'fetching' ? <progress max={now.size || undefined} value={now.size ? now.have : undefined} aria-label="Download" /> : (
          <footer>
            <Button look="main" className="small" onClick={() => void (now.is === 'ready' ? install() : update())}>{now.is === 'ready' ? 'Restart now' : 'Update'}</Button>
            <Button look="quiet" className="small" onClick={() => openPrefs('updates')}>What's new</Button>
            <Button look="quiet" className="small" onClick={later}>Later</Button>
          </footer>
        )}
      </div>
    </section>
  )
}

/** What Windows calls a key, from what the browser does. Mouse buttons that go back and
 *  forward are the favourites for talking; the first two buttons are no use for it. */
function KeyPicker({ value, onPick }: { value?: string; onPick: (code: number, name: string) => void }) {
  const [asking, setAsking] = useState(false)
  useEffect(() => {
    if (!asking) return
    const key = (e: KeyboardEvent) => {
      e.preventDefault()
      e.stopPropagation()
      setAsking(false)
      if (e.key !== 'Escape' && e.keyCode > 7 && e.keyCode < 255) onPick(e.keyCode, e.key === ' ' ? 'Space' : e.key.length === 1 ? e.key.toUpperCase() : e.code.replace(/([a-z])([A-Z])/g, '$1 $2'))
    }
    const mouse = (e: MouseEvent) => {
      const button = { 1: [4, 'Middle mouse button'], 3: [5, 'Mouse button 4'], 4: [6, 'Mouse button 5'] }[e.button] as [number, string] | undefined
      setAsking(false)
      if (button) { e.preventDefault(); onPick(...button) }
    }
    window.addEventListener('keydown', key, true)
    window.addEventListener('mousedown', mouse, true)
    return () => { window.removeEventListener('keydown', key, true); window.removeEventListener('mousedown', mouse, true) }
  }, [asking])
  return <Button onClick={() => setAsking(true)}>{asking ? 'Press a key or mouse button…' : value ? `Key: ${value}` : 'Choose a key'}</Button>
}

/** The browser opens these speakers as a call and can't be told not to, but Windows can. */
function CallsNote() {
  const [quiet, setQuiet] = useState(false)
  useEffect(() => {
    const look = () => void host.callsQuiet().then(setQuiet, () => {})
    look()
    window.addEventListener('focus', look)
    return () => window.removeEventListener('focus', look)
  }, [])
  return quiet && (
    <div className="calls-note" role="status">
      <p className="hint">Windows uses these speakers for calls, and turns your other apps down whenever Hearth plays something on them. To stop that, pick other speakers, or choose "Do nothing" on the Communications tab of Windows' sound settings.</p>
      <Button onClick={() => void host.callsQuiet(true).catch(complain)}>Open sound settings</Button>
    </div>
  )
}

function VoiceTab() {
  const settings = useStore((s) => s.settings)
  const v = useVoice()
  const sound = soundOf()
  const testing = v.level !== null
  useEffect(() => { askDevices(); return () => testMic(false) }, [])
  const put = async (change: Partial<typeof sound>) => {
    await saveSettings({ sound: { ...sound, ...change } })
    soundChanged()
    if (testing) testMic(true)
  }
  /** Heard at once, also by a test that runs. */
  const hold = async (change: { by_hand?: boolean; least?: number }) => { await saveSettings({ sound: { ...sound, ...change } }); soundChanged() }
  const open = !settings.push_to_talk || !settings.push_to_talk_key
  const talk = async (change: Parameters<typeof saveSettings>[0]) => { await saveSettings(change); soundChanged() }
  const list = (all: { id: string; name: string }[]) => [{ value: '', name: MAC ? 'Your Mac\'s default' : 'Windows\' default' }, ...all.map((d) => ({ value: d.id, name: d.name }))]
  return (
    <>
      <h1>Voice</h1>
      <div className="row two">
        <Field label="Microphone">{(id) => <Select id={id} value={sound.mic ?? ''} options={list(v.mics)} onChange={(mic) => void put({ mic: mic || undefined })} />}</Field>
        <Field label="Speakers">{(id) => <Select id={id} value={sound.speaker ?? ''} options={list(v.speakers)} onChange={(speaker) => void put({ speaker: speaker || undefined })} />}</Field>
      </div>
      {!!sound.speaker && sound.speaker === v.calls && <CallsNote />}
      <div className="row"><Button onClick={() => testMic(!testing)}>{testing ? 'Stop the test' : 'Test microphone'}</Button><meter className={cx(!v.open && 'held')} min={0} max={1} value={v.level ?? 0} aria-label="How loud you are" />{testing && open && <span className="sent">{v.open ? 'Sent' : 'Held back'}</span>}</div>
      <h3>When to send your voice</h3>
      {!MAC && (
      <div className="choices" role="radiogroup" aria-label="When to send your voice">
        <button type="button" role="radio" aria-checked={!settings.push_to_talk} onClick={() => void talk({ push_to_talk: false })}><b>When I talk</b><small>Your microphone is open, and silence isn't sent</small></button>
        <button type="button" role="radio" aria-checked={!!settings.push_to_talk} onClick={() => void talk({ push_to_talk: true })}><b>Push to talk</b><small>Only while you hold a key, in any game</small></button>
      </div>
      )}
      {settings.push_to_talk && <KeyPicker value={settings.push_to_talk_name} onPick={(push_to_talk_key, push_to_talk_name) => void talk({ push_to_talk_key, push_to_talk_name })} />}
      {settings.push_to_talk && !settings.push_to_talk_key && <p className="hint">Until you choose a key, your microphone stays open.</p>}
      {open && (
        <div className="card list">
          <Check title="Adjust sensitivity automatically" hint="Holds back what's quieter than you, so the others don't hear everything around you" on={!sound.by_hand}
            onChange={(auto) => { void hold({ by_hand: !auto }); if (!auto && !testing) testMic(true) }} />
          {sound.by_hand && <Sensitivity value={sound.least} level={v.level} onChange={(least) => void hold({ least })} />}
        </div>
      )}
      <div className="card list">
        <Check title="Remove background noise" hint="Silences fans, and turns keyboards and clicks down" on={sound.noise} onChange={(noise) => void put({ noise })} />
        <Check title="Cancel echo" hint="For when you use speakers instead of a headset" on={sound.echo} onChange={(echo) => void put({ echo })} />
        <Check title="Even out your volume" hint="Brings you up when you're quiet and down when you shout" on={sound.gain} onChange={(gain) => void put({ gain })} />
      </div>
    </>
  )
}

/** How loud the microphone has to be. While it's tested, the bar fills up to how loud it is. */
function Sensitivity({ value, level, onChange }: { value: number; level: number | null; onChange: (v: number) => void }) {
  const all = value <= QUIETEST
  return (
    <div className="sensitivity">
      <div className={cx('scale', level !== null && 'measured')} style={{ '--at': (value - QUIETEST) / (LOUDEST - QUIETEST), '--now': level ?? 1 } as CSSProperties}>
        <i /><i />
        <input type="range" min={QUIETEST} max={LOUDEST} step={1} value={value} aria-label="Sensitivity" aria-valuetext={all ? 'Everything is sent' : `Sent from ${value} decibels`} onChange={(e) => onChange(+e.target.value)} />
      </div>
      <small>{all ? 'Everything is sent.' : level === null ? 'Only sounds in the green part are sent. Test your microphone to see where your voice is.' : 'Talk as you do in a game. Put the slider just under where your voice gets to, and over the sounds around you.'}</small>
    </div>
  )
}

/** Every sound the app makes: whether it does, and someone's own file in its place. */
function SoundsTab() {
  const settings = useStore((s) => s.settings)
  const [wrong, setWrong] = useState<{ chime: Chime; text: string } | null>(null)
  const file = useRef<HTMLInputElement>(null)
  const picking = useRef<Chime>('message')
  const put = async (chime: Chime, own: File | null) => {
    const text = await setOwnSound(chime, own)
    setWrong(text ? { chime, text } : null)
    if (own && !text) playSound(chime)
  }
  return (
    <>
      <h1>Sounds</h1>
      <p className="lead">Use a sound of your own for anything here: an MP3, WAV, OGG or M4A file of up to 15 seconds. Only you hear it, on this PC.</p>
      <div className="card"><label className="slider wide"><Icon name="speaker" /><span>How loud</span>
        <input type="range" min={0.05} max={1} step={0.05} value={loudOf(settings)} onChange={(e) => void saveSettings({ sound_volume: +e.target.value })} onPointerUp={() => playSound('message')} />
        <b>{Math.round(loudOf(settings) * 100)}%</b></label></div>
      <input ref={file} type="file" accept="audio/*" hidden onChange={(e) => { const own = e.target.files?.[0]; e.target.value = ''; if (own) void put(picking.current, own) }} />
      {SOUNDS.map(({ title, list }) => (
        <section key={title} className="stack tight" aria-label={title}>
          <h3>{title}</h3>
          <div className="card list">
            {list.map(({ chime, name, when }) => {
              const own = settings.own_sounds?.[chime]
              return (
                <div key={chime} className="row sound">
                  <IconButton icon="play" label={`Play: ${name}`} size={16} onClick={() => playSound(chime)} />
                  <span><b>{name}</b>{wrong?.chime === chime ? <small className="error" role="alert">{wrong.text}</small> : <small>{own ?? when}</small>}</span>
                  {own && <Button look="quiet" className="small" onClick={() => void put(chime, null)}>Use the app's</Button>}
                  <Button className="small" onClick={() => { picking.current = chime; file.current?.click() }}>{own ? 'Change' : 'Use my own'}</Button>
                  <input type="checkbox" aria-label={name} checked={isOn(chime, settings)} onChange={(e) => void saveSettings({ sounds: { ...settings.sounds, [chime]: e.target.checked } })} />
                </div>
              )
            })}
          </div>
        </section>
      ))}
    </>
  )
}

/** The parts of OBS that share a screen: which version is here, and getting it again. */
function ObsCard() {
  const { data, error: failed, reload } = useLoad(() => call<Obs>('share_ready'), [])
  const { have, error, fetch } = useObsDownload(() => { reload(); note('OBS is ready.') })
  // One that was begun before this page was opened is waited for.
  const busy = !!data?.busy
  useEffect(() => { if (busy) void fetch() }, [busy])
  if (!data) return failed ? <p className="error" role="alert">{failed}</p> : null
  if (data.by_page) return <p className="hint">On Linux your desktop asks what to share, and the browser sends it.</p>
  const going = have !== null
  return (
    <>
    <div className="card list">
      <div className="row line-item">
        <Icon name="screen" />
        <span>
          <b>OBS {data.version}</b>
          {going ? <><small>{bytes(have)} of {bytes(data.size)}</small><progress max={data.size} value={have} aria-label="Download" /></>
            : <small className={cx(error && 'error')} role={error ? 'alert' : undefined}>{error ?? (data.ready ? 'Ready. If sharing doesn\'t work, download it again.'
              : data.outdated ? 'This PC has an older version. Update it, or it\'s done when you next share.' : `Not on this PC yet. It's downloaded when you first share, ${bytes(data.size)}.`)}</small>}
        </span>
        <Button busy={going} onClick={() => void fetch(data.ready)}>{data.ready ? 'Download again' : data.outdated ? 'Update' : 'Download'}</Button>
      </div>
    </div>
    <p className="hint">Hearth shares your screen with parts of OBS Studio. A new version of it comes with an update of Hearth. An OBS you installed yourself isn't touched.</p>
    </>
  )
}
