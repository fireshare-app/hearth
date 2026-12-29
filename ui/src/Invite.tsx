import { useState } from 'react'
import { failure } from './bridge'
import { Icon } from './icons'
import { ask, complain, note } from './store'
import type { Server } from './types'
import { Button, Check, Confirm, day, Field, Loading, Modal, Select, useLoad } from './ui'

type Invite = { id: number; note: string | null; uses: number; max_uses: number; expires_at: string; permissions: string[]; from: string | null; mine: boolean; accounts: string[] }
type May = { key: string; label: string; default: boolean }

const DAYS = [1, 7, 30].map((n) => ({ value: n, name: n === 1 ? '1 day' : `${n} days` }))
const USES = [1, 5, 10, 25].map((n) => ({ value: n, name: n === 1 ? '1 person' : `${n} people` }))

export function InviteDialog({ server, onClose }: { server: Server; onClose: () => void }) {
  const { data, error, reload } = useLoad(() => ask<{ invites: Invite[]; may_give: May[] }>(server.id, '/api/app/invites'), [server.id])
  const [days, setDays] = useState(7)
  const [uses, setUses] = useState(1)
  const [give, setGive] = useState<string[] | null>(null)
  const [choosing, setChoosing] = useState(false)
  const [link, setLink] = useState<string | null>(null)
  const [bad, setBad] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [ending, setEnding] = useState<Invite | null>(null)
  const active = data?.invites.filter((i) => i.uses < i.max_uses) ?? []
  const chosen = give ?? data?.may_give.filter((p) => p.default).map((p) => p.key) ?? []
  const make = async () => {
    setBusy(true)
    setBad(null)
    try {
      const { code } = await ask<{ code: string }>(server.id, '/api/app/invites', { method: 'POST', body: { days, max_uses: uses, permissions: chosen } })
      setLink(`${server.origin}/join#${code}`)
      reload()
    } catch (e) { setBad(failure(e).text) } finally { setBusy(false) }
  }
  const copy = () => navigator.clipboard.writeText(link!).then(() => note('Invite copied.'), () => note('It couldn\'t be copied. Select it and press Ctrl+C.', true))
  if (ending) {
    return <Confirm title="Revoke this invite?" text="Nobody else can join with it. Accounts it already made stay." yes="Revoke" onClose={() => { setEnding(null); reload() }}
      onYes={() => ask(server.id, `/api/app/invites/${ending.id}`, { method: 'DELETE' }).catch(complain)} />
  }
  return (
    <Modal title={`Invite people to ${server.name}`} about="Send them a link. They open it, pick a username and password, and they're in." onClose={onClose}>
      {!data ? <Loading error={error} retry={reload} /> : (
        <div className="stack">
          {link ? (
            <>
              <div className="row link-row"><input readOnly aria-label="Invite link" className="mono" value={link} onFocus={(e) => e.target.select()} /><Button look="main" onClick={copy}>Copy</Button></div>
              <p className="hint">Copy it now: it isn't shown again. Anyone with the link can use it, so send it privately.</p>
              <Button look="quiet" icon="plus" onClick={() => setLink(null)}>Make another</Button>
            </>
          ) : (
            <>
              <div className="row">
                <Field label="Works for">{(id) => <Select id={id} value={days} options={DAYS} onChange={setDays} />}</Field>
                <Field label="Uses">{(id) => <Select id={id} value={uses} options={USES} onChange={setUses} />}</Field>
              </div>
              <div className="card">
                <p className="with-icon"><Icon name="info" size={16} /><span>They get: {data.may_give.filter((p) => chosen.includes(p.key)).map((p) => p.label.toLowerCase()).join(', ') || 'an account that can only look'}. An invite can never make someone an administrator.</span></p>
                <Button look="quiet" className="small" onClick={() => setChoosing(!choosing)}>{choosing ? 'Done' : 'Change what they can do'}</Button>
                {choosing && data.may_give.map((p) => <Check key={p.key} title={p.label} on={chosen.includes(p.key)} onChange={(on) => setGive(on ? [...chosen, p.key] : chosen.filter((x) => x !== p.key))} />)}
              </div>
              {bad && <p className="error" role="alert">{bad}</p>}
              <Button look="main" busy={busy} onClick={make}>Create invite link</Button>
            </>
          )}
          {active.length > 0 && (
            <div className="invites">
              <h3>Active invites</h3>
              {active.map((i) => (
                <div key={i.id} className="row"><span>{i.max_uses - i.uses} of {i.max_uses} uses left, ends {day(i.expires_at)}{!i.mine && i.from && `, by ${i.from}`}{i.accounts.length > 0 && <small>Joined: {i.accounts.join(', ')}</small>}</span><Button look="danger" className="small" onClick={() => setEnding(i)}>Revoke</Button></div>
              ))}
            </div>
          )}
        </div>
      )}
    </Modal>
  )
}
