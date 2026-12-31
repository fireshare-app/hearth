import { type FormEvent, useState } from 'react'
import { failure } from './bridge'
import { Icon } from './icons'
import { type Group, grouped, inWords, type May, working } from './permissions'
import { ask, can, complain, has, note, useLive } from './store'
import type { Server } from './types'
import { Button, Check, Confirm, cx, day, Field, IconButton, Loading, Modal, Select, Tabs, useLoad } from './ui'

type Invite = { id: number; note: string | null; uses: number; max_uses: number | null; expires_at: string | null; link?: string | null; on?: boolean; permissions: string[]; from: string | null; mine: boolean; accounts: string[] }
/** What a permanent link may end with, as it is typed. */
const ending = (typed: string) => typed.toLowerCase().replace(/\s/g, '-').replace(/[^a-z0-9_-]/g, '').slice(0, 32)
const copy = (link: string) => navigator.clipboard.writeText(link).then(() => note('Invite copied.'), () => note('It couldn\'t be copied. Select it and press Ctrl+C.', true))
const people = (n: number) => (n === 1 ? '1 person' : `${n} people`)

const DAYS = [1, 7, 30].map((n) => ({ value: n, name: n === 1 ? '1 day' : `${n} days` }))
const USES = [1, 5, 10, 25].map((n) => ({ value: n, name: people(n) }))

export function InviteDialog({ server, onClose }: { server: Server; onClose: () => void }) {
  const { me } = useLive(server.id)
  const lasting = can(me, 'permanent_invites')
  const { data, error, reload } = useLoad(() => ask<{ invites: Invite[]; may_give: May[] }>(server.id, '/api/app/invites'), [server.id])
  const [days, setDays] = useState(7)
  const [uses, setUses] = useState(1)
  const [give, setGive] = useState<string[] | null>(null)
  /** Null until what they can do was looked at, which is where to go on after. */
  const [choosing, setChoosing] = useState<boolean | null>(null)
  const [tab, setTab] = useState<'temporary' | 'permanent'>('temporary')
  const kind = lasting ? tab : 'temporary'
  const [end, setEnd] = useState('')
  const [made, setMade] = useState<{ id: number; link: string } | null>(null)
  const [bad, setBad] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [last, setLast] = useState<Invite | null>(null)
  const permanent = data?.invites.filter((i) => i.link) ?? []
  const active = data?.invites.filter((i) => !i.link && i.uses < i.max_uses!) ?? []
  const at = (code: string) => `${server.origin}/join#${code}`
  const groups = grouped(data?.may_give ?? [], has(me, 'room_permissions'))
  const picked = give ?? data?.may_give.filter((p) => p.default).map((p) => p.key) ?? []
  const chosen = working(groups, picked)
  const make = async (e: FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setBad(null)
    try {
      const { code, invite } = await ask<{ code: string; invite: Invite }>(server.id, '/api/app/invites', { method: 'POST', body: { permissions: chosen, ...(kind === 'permanent' ? { link: end } : { days, max_uses: uses }) } })
      setMade({ id: invite.id, link: at(code) })
      setEnd('')
      reload()
    } catch (e) { setBad(failure(e).text) } finally { setBusy(false) }
  }
  const turn = (i: Invite, on: boolean) => ask(server.id, `/api/app/invites/${i.id}`, { method: 'PUT', body: { on } }).catch(complain).then(reload)
  if (last) {
    return <Confirm title={last.link ? 'Delete this link?' : 'Revoke this invite?'} text="Nobody else can join with it. Accounts it already made stay." yes={last.link ? 'Delete' : 'Revoke'} onClose={() => { setLast(null); reload() }}
      onYes={() => ask(server.id, `/api/app/invites/${last.id}`, { method: 'DELETE' }).then(() => { if (made?.id === last.id) setMade(null) }, complain)} />
  }
  if (choosing) return <WhatTheyCanDo groups={groups} chosen={chosen} onChange={(key, on) => setGive(on ? [...picked, key] : picked.filter((x) => x !== key))} onClose={() => setChoosing(false)} />
  return (
    <Modal key="invite" title={`Invite people to ${server.name}`} about="Send them a link. They open it, pick a username and password, and they're in." onClose={onClose}>
      {!data ? <Loading error={error} retry={reload} /> : (
        <>
          {made ? (
            <div className="stack">
              <div className="card made">
                <p className="with-icon"><Icon name="check" size={17} /><b>Your link is ready</b></p>
                <div className="row"><input readOnly aria-label="Invite link" className="mono" value={made.link} onFocus={(e) => e.target.select()} /><Button look="main" icon="copy" onClick={() => copy(made.link)}>Copy</Button></div>
                <p className="hint">{kind === 'permanent' ? 'Anyone with the link can join, until you turn it off.' : `It works for ${days === 1 ? '1 day' : `${days} days`}, for ${people(uses)}. Copy it now: it isn't shown again. Anyone with the link can use it, so send it privately.`}</p>
              </div>
              <Button look="quiet" icon="plus" onClick={() => setMade(null)}>Make another</Button>
            </div>
          ) : (
            <form className="stack inviting" onSubmit={make}>
              {lasting && <Tabs boxed value={kind} onChange={(k) => { setTab(k); setBad(null) }} options={[{ value: 'temporary', name: 'Temporary' }, { value: 'permanent', name: 'Permanent' }]} />}
              {kind === 'permanent' ? (
                <Field label="End of the link" hint="Any number of people can join with it until you turn it off. Someone could guess it, so don't make it too obvious.">
                  {(id) => (
                    <div className="address">
                      <span>{server.origin.replace(/^https?:\/\//, '')}</span><span>/join#</span>
                      <input id={id} spellCheck={false} autoComplete="off" placeholder="our-crew" value={end} onChange={(e) => { setEnd(ending(e.target.value)); setBad(null) }} />
                    </div>
                  )}
                </Field>
              ) : <div className="row">
                <Field label="Works for">{(id) => <Select id={id} value={days} options={DAYS} onChange={setDays} />}</Field>
                <Field label="How many can join">{(id) => <Select id={id} value={uses} options={USES} onChange={setUses} />}</Field>
              </div>}
              <div className="card they-can">
                <header><h3>What they can do</h3>{groups.length > 0 && <Button className="small" data-first={choosing === false || undefined} onClick={() => setChoosing(true)}>Change</Button>}</header>
                {groups.map((g) => {
                  const on = g.all.filter((p) => chosen.includes(p.key))
                  return <p key={g.name}><Icon name={g.icon} size={16} /><b>{g.name}</b><span>{on.length ? inWords(on) : g.none}</span></p>
                })}
                {groups.length === 0 && <p><Icon name="eye" size={16} /><span>Only look around the library</span></p>}
              </div>
              {bad && <p className="error" role="alert">{bad}</p>}
              <Button type="submit" look="main" busy={busy} disabled={kind === 'permanent' && end.length < 3}>Create invite link</Button>
            </form>
          )}
          {permanent.length + active.length > 0 && (
            <div className="invites">
              <h3>Invite links</h3>
              <div className="card list">
                {permanent.map((i) => {
                  // It goes by what its maker may do, so theirs stopped with that.
                  const stopped = i.mine && !lasting
                  const off = i.on === false || stopped
                  return (
                    <div key={i.id} className={cx('invite', off && 'off')}>
                      <Icon name="link" size={17} />
                      <span><b title={at(i.link!)}>#{i.link}</b><small>{stopped ? 'Stopped, because you can\'t make permanent links any more' : off ? 'Off, nobody can join with it' : 'Permanent'}{!i.mine && i.from ? `, made by ${i.from}` : ''}. {i.uses ? `${people(i.uses)} joined.` : !off && 'Nobody has joined yet.'}</small></span>
                      {!off && <Button className="small" aria-label={`Copy the link ending in ${i.link}`} onClick={() => copy(at(i.link!))}>Copy</Button>}
                      {!stopped && <Button className="small" aria-label={`Turn ${off ? 'on' : 'off'} the link ending in ${i.link}`} onClick={() => void turn(i, off)}>Turn {off ? 'on' : 'off'}</Button>}
                      <IconButton icon="trash" size={17} label={`Delete the link ending in ${i.link}`} onClick={() => setLast(i)} />
                    </div>
                  )
                })}
                {active.map((i) => (
                  <div key={i.id} className="invite">
                    <Icon name="clock" size={17} />
                    <span>
                      <b>{i.max_uses === 1 ? 'For 1 person' : `${i.max_uses! - i.uses} of ${i.max_uses} uses left`}</b>
                      <small>Ends {day(i.expires_at!)}{!i.mine && i.from ? `, made by ${i.from}` : ''}.{i.accounts.length > 0 && ` Joined: ${i.accounts.join(', ')}.`}</small>
                    </span>
                    <Button look="danger" className="small" onClick={() => setLast(i)}>Revoke</Button>
                  </div>
                ))}
              </div>
            </div>
          )}
        </>
      )}
    </Modal>
  )
}

/** In place of the invite, which is as it was when this closes. */
function WhatTheyCanDo({ groups, chosen, onChange, onClose }: { groups: Group[]; chosen: string[]; onChange: (key: string, on: boolean) => void; onClose: () => void }) {
  return (
    <Modal key="may" title="What they can do" about="For everyone who joins with this link. An invite can never make someone an administrator." onClose={onClose}>
      {groups.map((g) => (
        <section key={g.name} className="may">
          <h3><Icon name={g.icon} size={16} />{g.name}</h3>
          <div className="card list">
            {g.all.map((p) => {
              const lacks = g.all.find((x) => x.key === p.needs && !chosen.includes(x.key))
              return <Check key={p.key} title={p.name} hint={lacks ? `Needs "${lacks.name}"` : p.about} disabled={!!lacks} on={chosen.includes(p.key)} onChange={(on) => onChange(p.key, on)} />
            })}
          </div>
        </section>
      ))}
      <footer className="stays"><Button look="main" onClick={onClose}>Done</Button></footer>
    </Modal>
  )
}
