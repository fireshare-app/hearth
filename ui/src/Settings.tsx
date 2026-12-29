import { type FormEvent, type ReactNode, useEffect, useRef, useState } from 'react'
import type { Chime } from '../voice/messages'
import { call, failure } from './bridge'
import { Icon } from './icons'
import { dataOf, fitted, PICTURES } from './pictures'
import { type Obs, useObsDownload } from './SharePicker'
import { isOn, loudOf, SOUNDS } from './sounds'
import { ask, can, complain, go, leaveServer, note, refresh, saveSettings, type SettingsTab, useLive, useStore } from './store'
import { Button, bytes, Check, Confirm, cx, day, Field, IconButton, Loading, Select, ServerIcon, TextField, useLoad } from './ui'
import { askDevices, playSound, setOwnSound, soundChanged, soundOf, testMic, useVoice } from './voice'

export function SettingsPage({ server, tab }: { server: string; tab: SettingsTab }) {
  const { me, status } = useLive(server)
  const tabs: { value: SettingsTab; name: string }[] = [
    { value: 'voice', name: 'Voice' }, { value: 'sounds', name: 'Sounds' }, { value: 'devices', name: 'Signed-in devices' }, { value: 'app', name: 'The app' },
    ...(me?.admin ? [{ value: 'server' as const, name: 'This server' }] : []),
    ...(can(me, 'manage_rooms') && status !== 'no_rooms' ? [{ value: 'rooms' as const, name: 'Rooms on this server' }] : []),
  ]
  return (
    <>
      <nav className="settings-nav" aria-label="Settings"><h2>Settings</h2>{tabs.map((t) => <button key={t.value} type="button" aria-current={t.value === tab || undefined} onClick={() => go({ at: 'settings', tab: t.value })}>{t.name}</button>)}</nav>
      <main className="page"><div className="scroll pad settings">
        {tab === 'voice' ? <VoiceTab /> : tab === 'sounds' ? <SoundsTab /> : tab === 'devices' ? <Devices server={server} /> : tab === 'app' ? <AppTab server={server} /> : tab === 'server' ? <ServerTab key={server} server={server} /> : <RoomsTab server={server} />}
      </div></main>
    </>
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
  const talk = async (change: Parameters<typeof saveSettings>[0]) => { await saveSettings(change); soundChanged() }
  const list = (all: { id: string; name: string }[]) => [{ value: '', name: 'Windows\' default' }, ...all.map((d) => ({ value: d.id, name: d.name }))]
  return (
    <>
      <h1>Voice</h1>
      <div className="row two">
        <Field label="Microphone">{(id) => <Select id={id} value={sound.mic ?? ''} options={list(v.mics)} onChange={(mic) => void put({ mic: mic || undefined })} />}</Field>
        <Field label="Speakers">{(id) => <Select id={id} value={sound.speaker ?? ''} options={list(v.speakers)} onChange={(speaker) => void put({ speaker: speaker || undefined })} />}</Field>
      </div>
      <div className="row"><Button onClick={() => testMic(!testing)}>{testing ? 'Stop the test' : 'Test microphone'}</Button><meter min={0} max={1} value={v.level ?? 0} aria-label="How loud you are" /></div>
      <h3>When to send your voice</h3>
      <div className="choices" role="radiogroup" aria-label="When to send your voice">
        <button type="button" role="radio" aria-checked={!settings.push_to_talk} onClick={() => void talk({ push_to_talk: false })}><b>When I talk</b><small>Your microphone is open, and silence isn't sent</small></button>
        <button type="button" role="radio" aria-checked={!!settings.push_to_talk} onClick={() => void talk({ push_to_talk: true })}><b>Push to talk</b><small>Only while you hold a key, in any game</small></button>
      </div>
      {settings.push_to_talk && <KeyPicker value={settings.push_to_talk_name} onPick={(push_to_talk_key, push_to_talk_name) => void talk({ push_to_talk_key, push_to_talk_name })} />}
      {settings.push_to_talk && !settings.push_to_talk_key && <p className="hint">Until you choose a key, your microphone stays open.</p>}
      <div className="card list">
        <Check title="Remove background noise" hint="Silences fans, and turns keyboards and clicks down" on={sound.noise} onChange={(noise) => void put({ noise })} />
        <Check title="Cancel echo" hint="For when you use speakers instead of a headset" on={sound.echo} onChange={(echo) => void put({ echo })} />
        <Check title="Even out your volume" hint="Brings you up when you're quiet and down when you shout" on={sound.gain} onChange={(gain) => void put({ gain })} />
      </div>
    </>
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

type Device = { id: number; name: string; this: boolean; last_used_at?: string; created_at?: string; last_ip?: string }
function Devices({ server }: { server: string }) {
  const { data, error, reload } = useLoad(() => ask<{ devices: Device[] }>(server, '/api/app/sessions').then((r) => r.devices), [server])
  if (!data) return <Loading error={error} retry={reload} />
  return (
    <>
      <h1>Signed-in devices</h1>
      <p className="lead">Where your account on this server is signed in with the app. Sign out one you don't know, then change your password on the website.</p>
      <div className="card list">
        {data.map((d) => (
          <div key={d.id} className="row line-item"><Icon name="screen" /><span><b>{d.name}{d.this && ' (this one)'}</b><small>{[d.last_used_at && `Last used ${day(d.last_used_at)}`, d.last_ip].filter(Boolean).join(', ')}</small></span>
            {!d.this && <Button look="danger" className="small" onClick={() => ask(server, `/api/app/sessions/${d.id}`, { method: 'DELETE' }).then(reload, complain)}>Sign out</Button>}</div>
        ))}
      </div>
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
  const going = have !== null
  return (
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
  )
}

function AppTab({ server }: { server: string }) {
  const settings = useStore((s) => s.settings)
  const here = useStore((s) => s.servers.find((x) => x.id === server))
  const [leaving, setLeaving] = useState(false)
  return (
    <>
      <h1>The app</h1>
      <div className="card list">
        <Check title="Start with Windows" hint="Opens quietly beside the clock" on={!!settings.start_with_windows} onChange={(on) => void saveSettings({ start_with_windows: on })} />
        <Check title="Keep running when closed" hint="Stay in voice and get messages. Quit it from its icon beside the clock." on={!settings.close_quits} onChange={(on) => void saveSettings({ close_quits: !on })} />
      </div>
      <h3>Screen sharing</h3>
      <ObsCard />
      <p className="hint">Fireshare shares your screen with parts of OBS Studio. A new version of it comes with an update of Fireshare. An OBS you installed yourself isn't touched.</p>
      <h3>{here?.name}</h3>
      <div className="card list"><div className="row line-item"><span><b>Signed in as {here?.username}</b><small>{here?.shown}</small></span><Button look="danger" onClick={() => setLeaving(true)}>Sign out</Button></div></div>
      {leaving && <Confirm title={`Sign out of ${here?.name}?`} text="It's taken off this PC. Your account and everything in it stay on the server." yes="Sign out" onClose={() => setLeaving(false)} onYes={() => leaveServer(server).catch(complain)} />}
    </>
  )
}

type Named = { picture?: string | null; name: string; shown: string; default: string; locked: boolean }

function ServerPicture({ server, name, picture, onChange }: { server: string; name: string; picture: string | null; onChange: (picture: string | null) => void }) {
  const chooser = useRef<HTMLInputElement>(null)
  const [busy, setBusy] = useState(false)
  const put = async (file: File | null) => {
    setBusy(true)
    try {
      const body = file && { picture: dataOf(await fitted(file, 320, 320, 'image/png')) }
      const now = await ask<{ picture: string | null }>(server, '/api/app/server-picture', body ? { method: 'PUT', body } : { method: 'DELETE' })
      onChange(now.picture)
      await refresh(server)
      note('Saved.')
    } catch (e) { complain(e) } finally { setBusy(false) }
  }
  return (
    <div className="server-picture">
      <ServerIcon name={name} picture={picture} size={72} />
      <div>
        <b>Server picture</b>
        <small>What everyone sees in the app. The website doesn't change.</small>
        <div className="row">
          <Button busy={busy} onClick={() => chooser.current?.click()}>{picture ? 'Change picture' : 'Choose a picture'}</Button>
          {picture && <Button look="quiet" disabled={busy} onClick={() => void put(null)}>Remove</Button>}
        </div>
      </div>
      <input ref={chooser} type="file" hidden accept={PICTURES} onChange={(e) => { const file = e.target.files?.[0]; e.target.value = ''; if (file) void put(file) }} />
    </div>
  )
}

function ServerTab({ server }: { server: string }) {
  const [name, setName] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const { data, error: failed, reload, setData } = useLoad(() => ask<Named>(server, '/api/app/server-name').catch((e) => {
    // Only administrators get here, so one that refuses doesn't know the question yet.
    throw ['refused', 'gone'].includes(failure(e).code) ? { text: 'Update Fireshare on this server to change its name here.' } : e
  }), [server])
  if (!data) return <Loading error={failed} retry={reload} />
  const typed = name ?? data.name
  const save = async (e: FormEvent) => {
    e.preventDefault()
    setBusy(true)
    try {
      setData(await ask<Named>(server, '/api/app/server-name', { method: 'PUT', body: { name: typed } }))
      setName(null)
      await refresh(server)
      note('Saved.')
    } catch (e) { setError(failure(e).text) } finally { setBusy(false) }
  }
  return (
    <>
      <h1>This server</h1>
      {data.picture !== undefined && <ServerPicture server={server} name={data.shown} picture={data.picture} onChange={(picture) => setData({ ...data, picture })} />}
      <form className="stack" onSubmit={save}>
        <TextField label="Server name" maxLength={48} placeholder={data.default} disabled={data.locked} value={typed} error={error} onChange={(e) => { setName(e.target.value); setError(null) }}
          hint={data.locked ? 'Set in the server\'s own configuration.' : `What everyone sees in the app. The website doesn't change. Leave it empty to use "${data.default}".`} />
        <div className="row"><Button look="main" type="submit" busy={busy} disabled={data.locked || typed.trim() === data.name}>Save</Button></div>
      </form>
    </>
  )
}

type RoomSettings = { settings: { max_people: number; share_height: number; share_fps: number; share_mbps: number; keep_messages_days: number }; max_people: number; locked: string[] }
const KEEP = [{ value: 0, name: 'Forever' }, { value: 30, name: '30 days' }, { value: 90, name: '90 days' }, { value: 365, name: '1 year' }]
const QUALITY = [[720, 30], [720, 60], [1080, 30], [1080, 60], [1440, 60]].map(([h, f]) => ({ value: `${h}/${f}`, name: `${h}p, ${f} fps` }))

function RoomsTab({ server }: { server: string }) {
  const { data, error, reload, setData } = useLoad(() => ask<RoomSettings>(server, '/api/rooms/settings'), [server])
  if (!data) return <Loading error={error} retry={reload} />
  const s = data.settings
  const put = (body: Partial<RoomSettings['settings']>) => ask<RoomSettings>(server, '/api/rooms/settings', { method: 'PUT', body }).then((d) => { setData(d); note('Saved.') }, complain)
  const row = (title: string, hint: string, key: string, control: ReactNode) => <div className="row line-item"><span><b>{title}</b><small>{data.locked.includes(key) ? 'Set in the server\'s own configuration' : hint}</small></span>{control}</div>
  const with_ = (list: { value: number; name: string }[], now: number, name: string) => (list.some((x) => x.value === now) ? list : [...list, { value: now, name }])
  return (
    <>
      <h1>Rooms</h1>
      <p className="lead">For everyone on this server. Who may use rooms, share a screen or invite people is set with each account, on the website.</p>
      <div className="card list">
        {row('Highest screen share quality', 'Every person watching uses this much of the server\'s upload', 'share_height', <Select label="Highest screen share quality" disabled={data.locked.includes('share_height') || data.locked.includes('share_fps')} value={`${s.share_height}/${s.share_fps}`} options={QUALITY} onChange={(q) => { const [share_height, share_fps] = q.split('/').map(Number); void put({ share_height, share_fps }) }} />)}
        {row('Most a share may send', 'In megabits a second, for each person watching', 'share_mbps', <Select label="Most a share may send" disabled={data.locked.includes('share_mbps')} value={s.share_mbps} options={with_([4, 6, 8, 12, 20].map((n) => ({ value: n, name: `${n} Mbps` })), s.share_mbps, `${s.share_mbps} Mbps`)} onChange={(share_mbps) => void put({ share_mbps })} />)}
        {row('People in a voice room', 'The most there can be at once', 'max_people', <Select label="People in a voice room" disabled={data.locked.includes('max_people')} value={s.max_people} options={with_([5, 10, 15, 25].map((n) => ({ value: n, name: String(n) })), s.max_people, String(s.max_people))} onChange={(max_people) => void put({ max_people })} />)}
        {row('Keep messages for', 'Older messages are deleted for good', 'keep_messages_days', <Select label="Keep messages for" disabled={data.locked.includes('keep_messages_days')} value={s.keep_messages_days} options={with_(KEEP, s.keep_messages_days, `${s.keep_messages_days} days`)} onChange={(keep_messages_days) => void put({ keep_messages_days })} />)}
      </div>
      <Connection server={server} />
    </>
  )
}

function Connection({ server }: { server: string }) {
  const here = useStore((s) => s.servers.find((x) => x.id === server))
  const { data, error, reload } = useLoad(() => ask<{ running: boolean; error: string | null; udp_port: number; tcp_port: number }>(server, '/api/rooms/check'), [server])
  const v = useVoice()
  const talking = v.server === server && v.state === 'on'
  const line = (state: 'good' | 'bad' | 'open', title: string, text: ReactNode) => (
    <div className={cx('row line-item', state)}><Icon name={state === 'good' ? 'check' : state === 'bad' ? 'warn' : 'info'} /><span><b>{title}</b><small>{text}</small></span></div>
  )
  return (
    <>
      <h3 className="with-button">Voice connection check<Button className="small" onClick={reload}>Check again</Button></h3>
      {!data ? <Loading error={error} retry={reload} /> : (
        <div className="card list">
          {here?.encrypted ? line('good', 'Encrypted sign-in and chat', 'The server is reached over HTTPS with a valid certificate.') : line('bad', 'Sign-in and chat aren\'t encrypted', 'Put the server behind HTTPS before people join from outside your network.')}
          {data.running ? line('good', 'The voice server is running', 'It answers on that machine.') : line('bad', 'The voice server isn\'t running', data.error)}
          {!talking ? line('open', 'Whether voice gets through', 'Join a voice room, ideally from outside the server\'s network, and look here again.')
            : v.over === 'udp' ? line('good', 'Voice gets through directly', `Over UDP${v.ms != null ? `, ${v.ms} ms` : ''}.`)
              : v.over === 'tcp' ? line('bad', 'Voice falls back to TCP', `It may stutter. Forward UDP port ${data.udp_port} to the server, and publish it in the compose file: "${data.udp_port}:${data.udp_port}/udp".`)
                : line('open', 'Whether voice gets through', 'Measuring…')}
        </div>
      )}
      <p className="hint with-icon"><Icon name="info" size={16} />Voice goes straight to this server, so people in a room can learn its public IP address, even behind Cloudflare.</p>
    </>
  )
}
