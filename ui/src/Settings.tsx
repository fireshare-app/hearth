import { type FormEvent, type ReactNode, useRef, useState } from 'react'
import { failure } from './bridge'
import { Icon } from './icons'
import { PrivateTab } from './PrivateSettings'
import { dataOf, fitted, PICTURES } from './pictures'
import { ask, can, complain, go, has, leaveServer, note, refresh, type SettingsTab, useLive, useStore } from './store'
import type { Route } from './types'
import { Button, Confirm, cx, day, Loading, Select, ServerIcon, TextField, useLoad } from './ui'
import { useVoice } from './voice'

/** What is about one server, and the account on it. The app's own settings are in AppSettings. */
export function SettingsPage({ server, tab }: { server: string; tab: SettingsTab }) {
  const { me, status } = useLive(server)
  const tabs: { value: SettingsTab; name: string }[] = [
    { value: 'devices', name: 'Your sign-in' },
    ...(has(me, 'private') ? [{ value: 'private' as const, name: 'Private messages' }] : []),
    ...(me?.admin ? [{ value: 'server' as const, name: 'This server' }] : []),
    ...(can(me, 'manage_hearth') && status !== 'no_rooms' ? [{ value: 'rooms' as const, name: 'Limits' }] : []),
  ]
  return (
    <>
      <nav className="settings-nav" aria-label="Server settings"><h2>Server settings</h2>{tabs.map((t) => <button key={t.value} type="button" aria-current={t.value === tab || undefined} onClick={() => go({ at: 'settings', tab: t.value })}>{t.name}</button>)}</nav>
      <main className="page"><div className="scroll pad settings">
        {tab === 'devices' ? <Devices key={server} server={server} /> : tab === 'private' ? <PrivateTab key={server} server={server} /> : tab === 'server' ? <ServerTab key={server} server={server} /> : <RoomsTab server={server} />}
      </div></main>
    </>
  )
}

export function LeaveServer({ server, onClose }: { server: string; onClose: () => void }) {
  const here = useStore((s) => s.servers.find((x) => x.id === server))
  const { me, unfit } = useLive(server)
  // One that doesn't fit doesn't say whether it has private messages.
  const lost = has(me, 'private') ? ' Your private messages are only on your PCs, so this deletes them from this one.' : unfit ? ' If you have private messages there, this deletes them from this PC.' : ''
  return <Confirm title={`Sign out of ${here?.name}?`} text={`It's taken off this PC. Your account and everything in it stay on the server.${lost}`} yes="Sign out" onClose={onClose} onYes={() => leaveServer(server).catch(complain)} />
}

type Device = { id: number; name: string; this: boolean; last_used_at?: string; created_at?: string; last_ip?: string }
function Devices({ server }: { server: string }) {
  const { data, error, reload } = useLoad(() => ask<{ devices: Device[] }>(server, '/api/app/sessions').then((r) => r.devices), [server])
  const here = useStore((s) => s.servers.find((x) => x.id === server))
  const [leaving, setLeaving] = useState(false)
  return (
    <>
      <h1>Your sign-in</h1>
      <div className="card list"><div className="row line-item"><span><b>Signed in as {here?.username}</b><small>{here?.shown}</small></span><Button look="danger" onClick={() => setLeaving(true)}>Sign out</Button></div></div>
      {leaving && <LeaveServer server={server} onClose={() => setLeaving(false)} />}
      <h3>Signed-in devices</h3>
      <p className="lead">Where your account on this server is signed in with the app. Sign out one you don't know, then change your password on the website.</p>
      {!data ? <Loading error={error} retry={reload} /> : <div className="card list">
        {data.map((d) => (
          <div key={d.id} className="row line-item"><Icon name="screen" /><span><b>{d.name}{d.this && ' (this one)'}</b><small>{[d.last_used_at && `Last used ${day(d.last_used_at)}`, d.last_ip].filter(Boolean).join(', ')}</small></span>
            {!d.this && <Button look="danger" className="small" onClick={() => ask(server, `/api/app/sessions/${d.id}`, { method: 'DELETE' }).then(reload, complain)}>Sign out</Button>}</div>
        ))}
      </div>}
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

/** What a server gets by an update of Fireshare. Not here: what its owner can also have turned off. */
const NEWER = { chat_only: 'files that stay out of the website', reactions: 'reactions', pins: 'pinned messages', mentions: 'mentions you missed while you were offline', animated_pictures: 'moving profile pictures', private_uploads: 'private uploads', capture: 'the same capture settings on all your PCs', room_permissions: 'separate permissions for writing, voice, private messages and moderating', moments: 'moments in videos', media_context: 'colors and the full file details of videos and images' } as const

function Older({ server }: { server: string }) {
  const { me } = useLive(server)
  const lacks = me ? (Object.keys(NEWER) as (keyof typeof NEWER)[]).filter((f) => !has(me, f)).map((f) => NEWER[f]) : []
  if (!lacks.length) return null
  return <div className="card warn"><Icon name="info" /><span>Update Fireshare on this server to get {new Intl.ListFormat('en').format(lacks)}.</span></div>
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
      <Older server={server} />
      {data.picture !== undefined && <ServerPicture server={server} name={data.shown} picture={data.picture} onChange={(picture) => setData({ ...data, picture })} />}
      <form className="stack" onSubmit={save}>
        <TextField label="Server name" maxLength={48} placeholder={data.default} disabled={data.locked} value={typed} error={error} onChange={(e) => { setName(e.target.value); setError(null) }}
          hint={data.locked ? 'Set in the server\'s own configuration.' : `What everyone sees in the app. The website doesn't change. Leave it empty to use "${data.default}".`} />
        <div className="row"><Button look="main" type="submit" busy={busy} disabled={data.locked || typed.trim() === data.name}>Save</Button></div>
      </form>
    </>
  )
}

type Limits = { max_people: number; max_shares: number; share_size: string; share_fps: number; share_mbps: number; keep_messages_days: number }
type HearthSettings = { settings: Limits; sizes: string[]; fps: number[]; max_people: number; voice: boolean; screen_share: boolean; locked: string[] }
const KEEP = [{ value: 0, name: 'Forever' }, { value: 30, name: '30 days' }, { value: 90, name: '90 days' }, { value: 365, name: '1 year' }]
const SIZE_NAMES: Record<string, string> = { '2160p': '4K', source: 'As large as the screen' }

function RoomsTab({ server }: { server: string }) {
  const { data, error, reload, setData } = useLoad(() => ask<HearthSettings>(server, '/api/hearth/settings'), [server])
  if (!data) return <Loading error={error} retry={reload} />
  const s = data.settings
  const put = (body: Partial<Limits>) => ask<HearthSettings>(server, '/api/hearth/settings', { method: 'PUT', body }).then((d) => { setData(d); note('Saved.') }, complain)
  const row = (title: string, hint: string, key: string, control: ReactNode) => <div className="row line-item"><span><b>{title}</b><small>{data.locked.includes(key) ? 'Set in the server\'s own configuration' : hint}</small></span>{control}</div>
  const with_ = (list: { value: number; name: string }[], now: number, name: string) => (list.some((x) => x.value === now) ? list : [...list, { value: now, name }])
  return (
    <>
      <h1>Limits</h1>
      <p className="lead">For everyone on this server. What each account may do here is set on the website, under Users.</p>
      <div className="card list">
        {data.screen_share && <>
          {row('Largest shared screen', 'A larger one is made smaller before it\'s sent', 'share_size', <Select label="Largest shared screen" disabled={data.locked.includes('share_size')} value={s.share_size} options={data.sizes.map((v) => ({ value: v, name: SIZE_NAMES[v] ?? v }))} onChange={(share_size) => void put({ share_size })} />)}
          {row('Highest frame rate', 'Of a shared screen', 'share_fps', <Select label="Highest frame rate" disabled={data.locked.includes('share_fps')} value={s.share_fps} options={data.fps.map((n) => ({ value: n, name: `${n} fps` }))} onChange={(share_fps) => void put({ share_fps })} />)}
          {row('Most a share may send', 'In megabits a second. Every person watching uses this much of the server\'s upload', 'share_mbps', <Select label="Most a share may send" disabled={data.locked.includes('share_mbps')} value={s.share_mbps} options={with_([4, 6, 8, 12, 20, 30].map((n) => ({ value: n, name: `${n} Mbps` })), s.share_mbps, `${s.share_mbps} Mbps`)} onChange={(share_mbps) => void put({ share_mbps })} />)}
          {row('Screens shared at once', 'In every room together', 'max_shares', <Select label="Screens shared at once" disabled={data.locked.includes('max_shares')} value={s.max_shares} options={with_([0, 1, 2, 3, 5, 10].map((n) => ({ value: n, name: n ? String(n) : 'No limit' })), s.max_shares, String(s.max_shares))} onChange={(max_shares) => void put({ max_shares })} />)}
        </>}
        {data.voice && row('People in a voice room', 'The most there can be at once', 'max_people', <Select label="People in a voice room" disabled={data.locked.includes('max_people')} value={s.max_people} options={with_([5, 10, 15, 25].map((n) => ({ value: n, name: String(n) })), s.max_people, String(s.max_people))} onChange={(max_people) => void put({ max_people })} />)}
        {row('Keep messages for', 'Older messages are deleted for good', 'keep_messages_days', <Select label="Keep messages for" disabled={data.locked.includes('keep_messages_days')} value={s.keep_messages_days} options={with_(KEEP, s.keep_messages_days, `${s.keep_messages_days} days`)} onChange={(keep_messages_days) => void put({ keep_messages_days })} />)}
      </div>
      {data.voice && <Connection server={server} />}
    </>
  )
}

function Connection({ server }: { server: string }) {
  const here = useStore((s) => s.servers.find((x) => x.id === server))
  const { data, error, reload } = useLoad(() => ask<{ running: boolean; error: string | null; udp_port: number; tcp_port: number; routes?: { voice: Route } }>(server, '/api/hearth/check'), [server])
  const v = useVoice()
  const talking = v.server === server && v.state === 'on'
  const direct = data?.routes?.voice === 'direct'
  const line = (state: 'good' | 'bad' | 'open', title: string, text: ReactNode) => (
    <div className={cx('row line-item', state)}><Icon name={state === 'good' ? 'check' : state === 'bad' ? 'warn' : 'info'} /><span><b>{title}</b><small>{text}</small></span></div>
  )
  return (
    <>
      <h3 className="with-button">Voice connection check<Button className="small" onClick={reload}>Check again</Button></h3>
      {!data ? <Loading error={error} retry={reload} /> : (
        <div className="card list">
          {here?.encrypted ? line('good', 'Encrypted sign-in and chat', 'The server is reached over HTTPS with a valid certificate.') : line('bad', 'Sign-in and chat aren\'t encrypted', 'Put the server behind HTTPS before people join from outside your network.')}
          {direct ? line('good', 'Voice goes straight between people\'s PCs', 'This server only introduces them to each other, and needs no ports for it.') : data.running ? line('good', 'The voice server is running', 'It answers on that machine.') : line('bad', 'The voice server isn\'t running', data.error)}
          {direct ? talking && (v.apart.length ? line('bad', 'Not everyone can be connected to', 'Someone\'s network lets no direct connection in. Only voice over the server would reach them.') : line('good', 'Voice gets through', v.ms != null ? `Directly, ${v.ms} ms.` : 'Nobody else is in the room.')) : !talking ? line('open', 'Whether voice gets through', 'Join a voice room, ideally from outside the server\'s network, and look here again.')
            : v.apart.length ? line('bad', 'Not everyone hears each other', 'Two people\'s networks let no direct connection through, and one of them can\'t reach this server\'s voice ports. Open those to help them.')
            : v.byServer === false ? line('good', 'Voice goes straight between people\'s PCs', `This PC can't reach the server's voice ports (${data.udp_port} UDP, ${data.tcp_port} TCP). That's fine for people who can connect directly. Open the ports for those who can't.`)
            : v.over === 'udp' ? line('good', 'Voice gets through directly', `Over UDP${v.ms != null ? `, ${v.ms} ms` : ''}.`)
              : v.over === 'tcp' ? line('bad', 'Voice falls back to TCP', `It may stutter. Forward UDP port ${data.udp_port} to the server, and publish it in the compose file: "${data.udp_port}:${data.udp_port}/udp".`)
                : line('open', 'Whether voice gets through', 'Measuring…')}
        </div>
      )}
      <p className="hint with-icon"><Icon name="info" size={16} />{direct ? 'People in a voice room can see each other\'s IP address.' : 'Voice goes straight to this server, so people in a room can learn its public IP address, even behind Cloudflare.'}</p>
    </>
  )
}
