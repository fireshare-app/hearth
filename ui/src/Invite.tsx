import { useState } from 'react'
import { failure } from './bridge'
import { Icon } from './icons'
import { ask, complain, note } from './store'
import type { Server } from './types'
import { Button, Check, Confirm, day, Field, IconButton, Loading, Modal, Select, Tabs, TextField, useLoad } from './ui'

type Invite = { id: number; note: string | null; uses: number; max_uses: number | null; expires_at: string | null; link?: string | null; on?: boolean; permissions: string[]; from: string | null; mine: boolean; accounts: string[] }
/** What a permanent link may end with, as it is typed. */
const ending = (typed: string) => typed.toLowerCase().replace(/\s/g, '-').replace(/[^a-z0-9_-]/g, '').slice(0, 32)
const copy = (link: string) => navigator.clipboard.writeText(link).then(() => note('Invite copied.'), () => note('It couldn\'t be copied. Select it and press Ctrl+C.', true))
type May = { key: string; label: string; default: boolean }

const DAYS = [1, 7, 30].map((n) => ({ value: n, name: n === 1 ? '1 day' : `${n} days` }))
const USES = [1, 5, 10, 25].map((n) => ({ value: n, name: n === 1 ? '1 person' : `${n} people` }))

export function InviteDialog({ server, onClose }: { server: Server; onClose: () => void }) {
  const { data, error, reload } = useLoad(() => ask<{ invites: Invite[]; may_give: May[] }>(server.id, '/api/app/invites'), [server.id])
  const [days, setDays] = useState(7)
  const [uses, setUses] = useState(1)
  const [give, setGive] = useState<string[] | null>(null)
  const [choosing, setChoosing] = useState(false)
  const [kind, setKind] = useState<'temporary' | 'permanent'>('temporary')
  const [end, setEnd] = useState('')
  const [link, setLink] = useState<string | null>(null)
  const [bad, setBad] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [last, setLast] = useState<Invite | null>(null)
  const permanent = data?.invites.filter((i) => i.link) ?? []
  const active = data?.invites.filter((i) => !i.link && i.uses < i.max_uses!) ?? []
  const at = (code: string) => `${server.origin}/join#${code}`
  const chosen = give ?? data?.may_give.filter((p) => p.default).map((p) => p.key) ?? []
  const make = async () => {
    setBusy(true)
    setBad(null)
    try {
      const { code } = await ask<{ code: string }>(server.id, '/api/app/invites', { method: 'POST', body: { permissions: chosen, ...(kind === 'permanent' ? { link: end } : { days, max_uses: uses }) } })
      setLink(at(code))
      setEnd('')
      reload()
    } catch (e) { setBad(failure(e).text) } finally { setBusy(false) }
  }
  const turn = (i: Invite, on: boolean) => ask(server.id, `/api/app/invites/${i.id}`, { method: 'PUT', body: { on } }).catch(complain).then(reload)
  if (last) {
    return <Confirm title={last.link ? 'Delete this link?' : 'Revoke this invite?'} text="Nobody else can join with it. Accounts it already made stay." yes={last.link ? 'Delete' : 'Revoke'} onClose={() => { setLast(null); reload() }}
      onYes={() => ask(server.id, `/api/app/invites/${last.id}`, { method: 'DELETE' }).catch(complain)} />
  }
  return (
    <Modal title={`Invite people to ${server.name}`} about="Send them a link. They open it, pick a username and password, and they're in." onClose={onClose}>
      {!data ? <Loading error={error} retry={reload} /> : (
        <div className="stack">
          {link ? (
            <>
              <div className="row link-row"><input readOnly aria-label="Invite link" className="mono" value={link} onFocus={(e) => e.target.select()} /><Button look="main" onClick={() => copy(link)}>Copy</Button></div>
              <p className="hint">{kind === 'permanent' ? 'It works until you turn it off below. Anyone with the link can join.' : 'Copy it now: it isn\'t shown again. Anyone with the link can use it, so send it privately.'}</p>
              <Button look="quiet" icon="plus" onClick={() => setLink(null)}>Make another</Button>
            </>
          ) : (
            <>
              <Tabs boxed value={kind} onChange={(k) => { setKind(k); setBad(null) }} options={[{ value: 'temporary', name: 'Temporary' }, { value: 'permanent', name: 'Permanent' }]} />
              {kind === 'permanent' ? (
                <TextField label="End of the link" spellCheck={false} autoComplete="off" placeholder="our-crew" value={end} onChange={(e) => { setEnd(ending(e.target.value)); setBad(null) }}
                  hint={<><span className="mono link-shown">{at(end || 'our-crew')}</span>Any number of people can join with it until you turn it off. Someone could guess it, so don't make it too obvious.</>} />
              ) : <div className="row">
                <Field label="Works for">{(id) => <Select id={id} value={days} options={DAYS} onChange={setDays} />}</Field>
                <Field label="Uses">{(id) => <Select id={id} value={uses} options={USES} onChange={setUses} />}</Field>
              </div>}
              <div className="card">
                <p className="with-icon"><Icon name="info" size={16} /><span>They get: {data.may_give.filter((p) => chosen.includes(p.key)).map((p) => p.label.toLowerCase()).join(', ') || 'an account that can only look'}. An invite can never make someone an administrator.</span></p>
                <Button look="quiet" className="small" onClick={() => setChoosing(!choosing)}>{choosing ? 'Done' : 'Change what they can do'}</Button>
                {choosing && data.may_give.map((p) => <Check key={p.key} title={p.label} on={chosen.includes(p.key)} onChange={(on) => setGive(on ? [...chosen, p.key] : chosen.filter((x) => x !== p.key))} />)}
              </div>
              {bad && <p className="error" role="alert">{bad}</p>}
              <Button look="main" busy={busy} disabled={kind === 'permanent' && end.length < 3} onClick={make}>Create invite link</Button>
            </>
          )}
          {permanent.length > 0 && (
            <div className="invites">
              <h3>Permanent links</h3>
              {permanent.map((i) => (
                <div key={i.id} className="permanent">
                  <Check on={i.on !== false} onChange={(on) => void turn(i, on)} title={`#${i.link}`} hint={`${i.on === false ? 'Off, nobody can join with it' : 'On'}. ${i.uses === 1 ? '1 person' : `${i.uses} people`} joined${!i.mine && i.from ? `, made by ${i.from}` : ''}.`} />
                  <IconButton icon="copy" label={`Copy the link ending in ${i.link}`} onClick={() => copy(at(i.link!))} />
                  <IconButton icon="trash" label={`Delete the link ending in ${i.link}`} onClick={() => setLast(i)} />
                </div>
              ))}
            </div>
          )}
          {active.length > 0 && (
            <div className="invites">
              <h3>Temporary links</h3>
              {active.map((i) => (
                <div key={i.id} className="row"><span>{i.max_uses! - i.uses} of {i.max_uses} uses left, ends {day(i.expires_at!)}{!i.mine && i.from && `, by ${i.from}`}{i.accounts.length > 0 && <small>Joined: {i.accounts.join(', ')}</small>}</span><Button look="danger" className="small" onClick={() => setLast(i)}>Revoke</Button></div>
              ))}
            </div>
          )}
        </div>
      )}
    </Modal>
  )
}
