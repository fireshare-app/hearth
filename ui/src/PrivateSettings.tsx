// What one account on a server has set about private messages, and its PCs that can read them.
import { type ReactNode, useEffect, useState } from 'react'
import { Icon } from './icons'
import { Code } from './Talks'
import { act, type OwnPC, usePrivate } from './private'
import { ask, complain, note, saveSettings, useLive, useStore } from './store'
import { Avatar, Button, bytes, Check, Confirm, day, Loading, Modal, Select, useLoad } from './ui'

const WHO = [{ value: 'everyone' as const, name: 'Everyone here' }, { value: 'known' as const, name: 'People you\'ve written to' }]

export function PrivateTab({ server }: { server: string }) {
  const post = usePrivate((s) => s.posts[server])
  const wrong = usePrivate((s) => s.failed[server])
  const settings = useStore((s) => s.settings)
  const { me, people } = useLive(server)
  const [comparing, setComparing] = useState<OwnPC | null>(null)
  const [removing, setRemoving] = useState<OwnPC | null>(null)
  // One that signed in or was approved since shows without waiting for the server to say so.
  useEffect(() => { void act('look', server) }, [server])
  if (!post) return <Loading error={wrong} />
  const here = post.pcs.findIndex((p) => p.here)
  const newer = (p: OwnPC) => post.pcs.indexOf(p) > here
  const open = post.pcs.filter((p) => !p.here && p.trust !== 'verified')
  return (
    <>
      <h1>Private messages</h1>
      <div className="card list">
        <div className="row line-item"><span><b>Who can message you</b><small>Someone you wrote to can always write back</small></span><Select label="Who can message you" value={post.who} options={WHO} onChange={(who) => void act('who', server, { who })} /></div>
        <Check title="Show the message in notifications" hint="Otherwise they only say who it's from. On every server." on={settings.private_text !== false} onChange={(on) => void saveSettings({ private_text: on })} />
        <Check title="Hide them while you share your screen" hint="Notifications then don't say who wrote or what. On every server." on={settings.private_hide !== false} onChange={(on) => void saveSettings({ private_hide: on })} />
      </div>

      <h3>PCs that can read your messages</h3>
      <div className="card list">
        {open.map((p) => (
          <div key={p.ed} className="row line-item asking"><Icon name="warn" />
            <span><b>{newer(p) ? `${p.name} wants to be added` : `Approve this PC on ${p.name}`}</b><small>{newer(p) ? 'It\'s signed in as you. Refuse it if that wasn\'t you, then change your password.' : 'Compare the code on both, and your messages come here too. Remove it if you don\'t have it any more.'}</small></span>
            <span className="row pair"><Button look="danger" className="small" onClick={() => setRemoving(p)}>{newer(p) ? 'Refuse' : 'Remove'}</Button><Button look="main" className="small" onClick={() => setComparing(p)}>{newer(p) ? 'Approve' : 'Compare codes'}</Button></span></div>
        ))}
        {post.pcs.filter((p) => p.here || p.trust === 'verified').map((p) => (
          <div key={p.ed} className="row line-item"><Icon name="screen" />
            <span><b>{p.name}{p.here && ' (this one)'}</b><small>{p.here ? 'What you write and get is kept here' : p.back ? `Approved.${p.seen_at ? ` Last here ${day(p.seen_at)}` : ''}` : `Now approve this PC there too: open these settings on ${p.name}`}</small></span>
            {!p.here && <Button look="danger" className="small" onClick={() => setRemoving(p)}>Remove</Button>}</div>
        ))}
      </div>
      <p className="lead">A new PC gets nothing until you approve it on one you already use. Older messages stay where they are.</p>

      {post.blocked.length > 0 && <>
        <h3>Blocked people</h3>
        <div className="card list">{post.blocked.map((id) => {
          const p = people.find((x) => x.id === id)
          return <div key={id} className="row line-item"><Avatar server={server} who={p ?? { name: 'Someone who left' }} size={34} /><span><b>{p?.name ?? 'Someone who left'}</b><small>Can't message you, and isn't told</small></span><Button className="small" onClick={() => void act('block', server, { user: id, on: false })}>Unblock</Button></div>
        })}</div>
      </>}
      {me?.admin && <Limits server={server} />}
      {comparing && <OwnCode server={server} pc={comparing} newer={newer(comparing)} onClose={() => setComparing(null)} />}
      {removing && <Confirm title={`Remove ${removing.name}?`} text="It's signed out of this server and gets no more private messages. What is on it already stays there until someone signs out on it." yes="Remove" onClose={() => setRemoving(null)} onYes={() => act('remove', server, { ed: removing.ed })} />}
    </>
  )
}

function OwnCode({ server, pc, newer, onClose }: { server: string; pc: OwnPC; newer: boolean; onClose: () => void }) {
  return (
    <Modal title={newer ? `Is ${pc.name} yours?` : `Compare codes with ${pc.name}`} onClose={onClose}>
      <p className="lead">On {pc.name}, open Hearth, then this server's settings and Private messages. Check that it shows the same code, and choose "They match" on both PCs.</p>
      <Code code={pc.code} />
      <p className="aside"><Icon name="info" size={16} /><span>If the codes differ, that isn't the PC in front of you. Don't approve it.</span></p>
      <footer><Button onClick={onClose}>Not now</Button><Button look="main" onClick={async () => { if (await act('approve', server, { ed: pc.ed })) { note(`${pc.name} is approved.`); onClose() } }}>They match</Button></footer>
    </Modal>
  )
}

type Settings = { settings: { private_waiting_mb: number; private_keep_days: number }; private_waiting_now: number; locked: string[] }
const WAITING = [{ value: 100, name: '100 MB' }, { value: 250, name: '250 MB' }, { value: 500, name: '500 MB' }, { value: 1000, name: '1 GB' }, { value: 5000, name: '5 GB' }]
const DAYS = [{ value: 3, name: '3 days' }, { value: 7, name: '7 days' }, { value: 14, name: '14 days' }, { value: 30, name: '30 days' }]

function Limits({ server }: { server: string }) {
  const { data, setData } = useLoad(() => ask<Settings>(server, '/api/hearth/settings'), [server])
  if (!data) return null
  const put = (body: Partial<Settings['settings']>) => ask<Settings>(server, '/api/hearth/settings', { method: 'PUT', body }).then((d) => { setData(d); note('Saved.') }, complain)
  const row = (title: string, hint: string, key: string, control: ReactNode) => <div className="row line-item"><span><b>{title}</b><small>{data.locked.includes(key) ? 'Set in the server\'s own configuration' : hint}</small></span>{control}</div>
  const with_ = (list: { value: number; name: string }[], now: number, name: string) => (list.some((x) => x.value === now) ? list : [...list, { value: now, name }])
  const { private_waiting_mb: mb, private_keep_days: days } = data.settings
  return (
    <>
      <h3>For everyone on this server</h3>
      <p className="lead">Only administrators see this. Private messages are deleted from the server once they're delivered. These limits are for what is still waiting.</p>
      <div className="card list">
        {row('Waiting for each person', 'What someone sent that hasn\'t been picked up yet', 'private_waiting_mb', <Select label="Waiting for each person" value={mb} options={with_(WAITING, mb, `${mb} MB`)} disabled={data.locked.includes('private_waiting_mb')} onChange={(private_waiting_mb) => void put({ private_waiting_mb })} />)}
        {row('Keep what isn\'t picked up', 'Deleted after that, and the sender is told', 'private_keep_days', <Select label="Keep what isn't picked up" value={days} options={with_(DAYS, days, `${days} days`)} disabled={data.locked.includes('private_keep_days')} onChange={(private_keep_days) => void put({ private_keep_days })} />)}
      </div>
      <p className="aside"><Icon name="info" size={16} /><span>Waiting now: {data.private_waiting_now ? bytes(data.private_waiting_now) : 'nothing'}. You can't see what it is.</span></p>
    </>
  )
}
