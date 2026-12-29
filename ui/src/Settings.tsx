import { type FormEvent, type ReactNode, useEffect, useRef, useState } from 'react'
import { call, failure } from './bridge'
import { Icon } from './icons'
import { type Obs, useObsDownload } from './SharePicker'
import { ask, can, complain, go, leaveServer, note, refresh, saveSettings, type SettingsTab, useLive, useStore } from './store'
import { Button, bytes, Check, Confirm, cx, day, Field, Loading, Select, ServerIcon, TextField, useLoad } from './ui'
import { askDevices, soundChanged, soundOf, testMic, useVoice } from './voice'

export function SettingsPage({ server, tab }: { server: string; tab: SettingsTab }) {
  const { me, status } = useLive(server)
  const tabs: { value: SettingsTab; name: string }[] = [
    { value: 'voice', name: 'Voice and sound' }, { value: 'devices', name: 'Signed-in devices' }, { value: 'app', name: 'The app' },
    ...(me?.admin ? [{ value: 'server' as const, name: 'This server' }] : []),
    ...(can(me, 'manage_rooms') && status !== 'no_rooms' ? [{ value: 'rooms' as const, name: 'Rooms on this server' }] : []),
  ]
  return (
    <>
      <nav className="settings-nav" aria-label="Settings"><h2>Settings</h2>{tabs.map((t) => <button key={t.value} type="button" aria-current={t.value === tab || undefined} onClick={() => go({ at: 'settings', tab: t.value })}>{t.name}</button>)}</nav>
      <main className="page"><div className="scroll pad settings">
        {tab === 'voice' ? <VoiceTab /> : tab === 'devices' ? <Devices server={server} /> : tab === 'app' ? <AppTab server={server} /> : tab === 'server' ? <ServerTab key={server} server={server} /> : <RoomsTab server={server} />}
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
      <h1>Voice and sound</h1>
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
        <Check title="Remove background noise" hint="Cuts fans, keyboards and clicks" on={sound.noise} onChange={(noise) => void put({ noise })} />
        <Check title="Cancel echo" hint="For when you use speakers instead of a headset" on={sound.echo} onChange={(echo) => void put({ echo })} />
        <Check title="Even out your volume" hint="Brings you up when you're quiet and down when you shout" on={sound.gain} onChange={(gain) => void put({ gain })} />
      </div>
      <h3>Sounds</h3>
      <div className="card list">
        <Check title="New messages" hint="Unless you're looking at the room" on={settings.message_sounds !== false} onChange={(on) => void saveSettings({ message_sounds: on })} />
        <Check title="Joining and leaving voice" hint="You, and others in the room you're in" on={settings.voice_sounds !== false} onChange={(on) => void saveSettings({ voice_sounds: on })} />
      </div>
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

/** A picture made square and small, as the server keeps it, so that only that is sent. */
async function small(file: File): Promise<string> {
  const from = await createImageBitmap(file)
  const side = Math.min(from.width, from.height)
  const size = Math.min(side, 320)
  const canvas = Object.assign(document.createElement('canvas'), { width: size, height: size })
  const draw = canvas.getContext('2d')!
  draw.imageSmoothingQuality = 'high'
  draw.drawImage(from, (from.width - side) / 2, (from.height - side) / 2, side, side, 0, 0, size, size)
  from.close()
  return canvas.toDataURL('image/png').split(',')[1]
}

function ServerPicture({ server, name, picture, onChange }: { server: string; name: string; picture: string | null; onChange: (picture: string | null) => void }) {
  const chooser = useRef<HTMLInputElement>(null)
  const [busy, setBusy] = useState(false)
  const put = async (file: File | null) => {
    setBusy(true)
    try {
      const body = file && { picture: await small(file).catch(() => { throw 'That file isn\'t a picture Fireshare can read.' }) }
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
      <input ref={chooser} type="file" hidden accept="image/png,image/jpeg,image/webp,image/gif,image/avif" onChange={(e) => { const file = e.target.files?.[0]; e.target.value = ''; if (file) void put(file) }} />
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
