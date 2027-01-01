// Getting into a server: an invite or an address, then a new account or one that is there. Where
// an administrator has to approve a new one, the wait for that.
import { type FormEvent, useState } from 'react'
import { call, failure, host } from './bridge'
import { Icon } from './icons'
import logo from './logo.png'
import { checkWait, complain, joined, leaveServer, open, openPrefs, set, useStore, waitFor } from './store'
import type { Server } from './types'
import { Button, Check, ServerIcon, Tabs, TextField } from './ui'
import { NAME, nameError, SHOWN, shownError } from './names'

type Found = {
  kind: 'invite' | 'server'; origin: string; shown: string; encrypted: boolean; from: string | null; known: string | null
  info: { name: string; picture?: string | null; hearth: 'on' | 'unset'; voice: boolean; signup: 'off' | 'approval' | 'open' | '' }
}

/** The server an opened invite says it is from. Only for showing: the core reads the link itself. */
function serverOf(link: string) {
  try {
    const url = new URL(link)
    return new URL(url.searchParams.get('server') ?? link)
  } catch { return null }
}

export function Welcome({ text: first, again }: { text: string; again?: Server }) {
  const [text, setText] = useState(first)
  // An invite that was opened, until something else is to be typed. Any web page can open one,
  // so its server hears nothing from here before someone chooses to go on.
  const [opened, setOpened] = useState(() => serverOf(first))
  const mine = useStore((s) => s.servers.find((x) => x.signed_in && x.origin === opened?.origin))
  const [found, setFound] = useState<Found | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [old, setOld] = useState(false)
  const any = useStore((s) => s.servers.some((x) => x.signed_in || x.waiting))

  if (again?.waiting) return <Waiting server={again} />
  if (again && !found) {
    return <Account text={again.origin} again={again} found={{ kind: 'server', origin: again.origin, shown: again.shown, encrypted: again.encrypted, from: null, known: null, info: { name: again.name, picture: again.picture, hearth: 'on', voice: true, signup: '' } }}
      askAgain={async () => { try { setFound(await call<Found>('look', { text: again.origin })) } catch (e) { complain(e) } }} />
  }
  if (found) return <Account key="found" text={text} found={found} start={again && 'new'} back={() => setFound(null)} />

  const look = async (e?: FormEvent) => {
    e?.preventDefault()
    setBusy(true)
    setError(null)
    setOld(false)
    try {
      const f = await call<Found>('look', { text: text.trim() })
      if (f.known && f.kind === 'server') return open(f.known)
      setFound(f)
    } catch (e) {
      setError(failure(e).text)
      setOld(failure(e).code === 'old_app')
    } finally {
      setBusy(false)
    }
  }
  const newer = old && <Button onClick={() => openPrefs('updates')}>Go to updates</Button>
  if (opened) {
    return (
      <main className="page middle">
        <div className="welcome">
          <img src={logo} alt="" width={56} />
          <h1>{mine ? `You're already on ${mine.name}` : `You're invited to ${opened.host}`}</h1>
          <p className="lead">{mine ? `You're signed in to ${mine.shown} as ${mine.username}, so you don't need this invite. A new account made with it would take that one's place in this app.`
            : 'Continue only if you know who sent you this invite.'}</p>
          {error && <p className="error" role="alert">{error}</p>}
          {mine ? <Button look="main" onClick={() => open(mine.id)}>Open {mine.name}</Button> : <Button look="main" busy={busy} onClick={() => void look()}>{error ? 'Try again' : 'Continue'}</Button>}
          {newer}
          {mine && <Button busy={busy} onClick={() => void look()}>Make a new account</Button>}
          <Button look="quiet" onClick={() => { setOpened(null); setText(''); setError(null); setOld(false) }}>Use another invite or address</Button>
          {any && !mine && <Button look="quiet" onClick={() => set({ adding: null })}>Back</Button>}
        </div>
      </main>
    )
  }
  return (
    <main className="page middle">
      <form className="welcome" onSubmit={look}>
        <img src={logo} alt="" width={56} />
        <h1>Connect to a server</h1>
        <p className="lead">Paste the invite a friend sent you, or type a server's address.</p>
        <TextField label="Invite link or server address" autoFocus value={text} error={error} spellCheck={false} autoComplete="off" placeholder="clips.example.com"
          onChange={(e) => { setText(e.target.value); setError(null); setOld(false) }} />
        <Button look="main" type="submit" busy={busy} disabled={!text.trim()}>Continue</Button>
        {newer}
        <p className="hint">No server yet? <button type="button" className="as-link" onClick={() => host.openLink('https://github.com/fireshare-app/fireshare')}>See how to set one up</button></p>
        {any && <Button look="quiet" onClick={() => set({ adding: null })}>Back</Button>}
      </form>
    </main>
  )
}

type Answer = { server?: Server; needs_code?: boolean; step?: string }

function Account({ text, found, again, back, start, askAgain }: { text: string; found: Found; again?: Server; back?: () => void; start?: 'new'; askAgain?: () => Promise<void> }) {
  // Whether an administrator approves a new account first. Never one from an invite.
  const asks = found.kind === 'server' && found.info.signup === 'approval'
  const mayJoin = found.kind === 'invite' || asks || found.info.signup === 'open'
  const [way, setWay] = useState<'new' | 'have'>(found.kind === 'invite' || (start && mayJoin) ? 'new' : 'have')
  const no = useStore((s) => (again ? s.turnedDown[again.id] : undefined))
  const [username, setUsername] = useState(again?.username ?? '')
  const [shown, setShown] = useState('')
  const [password, setPassword] = useState('')
  const [twice, setTwice] = useState('')
  const [step, setStep] = useState<string | null>(null)
  const [code, setCode] = useState('')
  const [plain, setPlain] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<{ text: string; field?: string } | null>(null)
  const at = (field: string) => (error?.field === field ? error.text : null)

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    setError(null)
    const bad = way === 'new' && (nameError(username) ? { text: nameError(username)!, field: 'username' } : shownError(shown) ? { text: shownError(shown)!, field: 'display_name' } : null)
    if (bad) return setError(bad)
    if (way === 'new' && password !== twice) return setError({ text: 'The two passwords aren\'t the same.', field: 'twice' })
    setBusy(true)
    try {
      const common = { address: found.origin, plain_ok: plain }
      const answer = step ? await call<Answer>('sign_in_code', { ...common, step, code })
        : way === 'new' && found.kind === 'server' ? await call<Answer>('sign_up', { ...common, username, display_name: shown.trim(), password })
        : way === 'new' ? await call<Answer>('join', { link: text.trim(), plain_ok: plain, username, display_name: shown.trim(), password })
          : await call<Answer>('sign_in', { ...common, username, password })
      if (answer.needs_code) return setStep(answer.step ?? null)
      if (answer.server?.waiting) waitFor(answer.server)
      else if (answer.server) await joined(answer.server)
    } catch (e) {
      const f = failure(e)
      if (f.detail?.restart) setStep(null)
      setError({ text: f.text, field: typeof f.detail?.field === 'string' ? f.detail.field : undefined })
    } finally {
      setBusy(false)
    }
  }
  return (
    <main className="page middle">
      <form className="welcome" onSubmit={submit}>
        <div className="joining">
          <ServerIcon name={found.info.name} picture={found.info.picture} size={56} />
          <div>
            <h1>{way === 'new' ? 'Join' : 'Sign in to'} {found.info.name}</h1>
            <p className={found.encrypted ? 'secure' : 'insecure'}><Icon name={found.encrypted ? 'lock' : 'unlocked'} size={14} />{found.shown}</p>
          </div>
        </div>
        {found.from && <p className="lead">{found.from} invited you.</p>}
        {way === 'new' && asks && <p className="lead">Someone who runs this server approves new accounts. You get in once they do.</p>}
        {no !== undefined && <div className="card warn"><p>{no || 'Your account wasn\'t approved.'}</p>{askAgain && <Button onClick={() => void askAgain()}>Ask again</Button>}</div>}
        {step ? (
          <TextField label="Code from your authenticator app" autoFocus inputMode="numeric" autoComplete="one-time-code" maxLength={8} value={code} onChange={(e) => setCode(e.target.value)} />
        ) : (
          <>
            {mayJoin && <Tabs boxed value={way} onChange={(w) => { setWay(w); setError(null) }} options={[{ value: 'new', name: 'New account' }, { value: 'have', name: 'I have an account' }]} />}
            <TextField label="Username" autoFocus={!again} autoComplete="off" spellCheck={false} value={username} error={at('username')} maxLength={way === 'new' ? NAME.most : undefined} onChange={(e) => setUsername(e.target.value)}
              hint={way === 'new' ? `${NAME.least} to ${NAME.most} letters, numbers, dots, dashes or underscores. You sign in with it.` : undefined} />
            {way === 'new' && <TextField label="Display name (optional)" autoComplete="off" value={shown} error={at('display_name')} maxLength={SHOWN.most} hint="What others see. You can change it later." onChange={(e) => setShown(e.target.value)} />}
            <TextField label="Password" type="password" autoFocus={!!again} value={password} error={at('password')} onChange={(e) => setPassword(e.target.value)}
              hint={way === 'new' ? 'At least 8 characters. Don\'t reuse one from another site.' : undefined} />
            {way === 'new' && <TextField label="Password again" type="password" value={twice} error={at('twice')} onChange={(e) => setTwice(e.target.value)} />}
          </>
        )}
        {!found.encrypted && (
          <div className="card warn">
            <Check on={plain} onChange={setPlain} title="Connect without encryption" hint="Anyone on the same network could read your password and messages. Only do this on your own network." />
          </div>
        )}
        {error && !error.field && <p className="error" role="alert">{error.text}</p>}
        <Button look="main" type="submit" busy={busy} disabled={(!found.encrypted && !plain) || (step ? !code.trim() : !username || !password)}>
          {step ? 'Sign in' : way !== 'new' ? 'Sign in' : asks ? 'Ask to join' : 'Create account and join'}
        </Button>
        <p className="hint">Your account lives on this server. Its owner manages it, and nothing is sent to anyone else.</p>
        {(back || again) && <Button look="quiet" onClick={back ?? (() => set({ adding: { text: '' } }))}>{back ? 'Back' : 'Use another server'}</Button>}
      </form>
    </main>
  )
}

/** An account was asked for, and someone has to approve it. The app goes on asking by itself. */
function Waiting({ server }: { server: Server }) {
  const [busy, setBusy] = useState(false)
  const [said, setSaid] = useState('')
  return (
    <main className="page middle">
      <div className="welcome">
        <div className="joining">
          <ServerIcon name={server.name} picture={server.picture} size={56} />
          <div>
            <h1>Waiting for {server.name}</h1>
            <p className={server.encrypted ? 'secure' : 'insecure'}><Icon name={server.encrypted ? 'lock' : 'unlocked'} size={14} />{server.shown}</p>
          </div>
        </div>
        <p className="lead">You asked for an account called <b>{server.username}</b>. Someone who runs this server has to approve it.</p>
        <p>You don't have to stay here. Hearth checks by itself and signs you in once you're approved, also after you close and open it again.</p>
        <Button look="main" busy={busy} onClick={() => { setBusy(true); setSaid(''); void checkWait(server.id).then((text) => { setBusy(false); setSaid(text ?? '') }) }}>Check now</Button>
        {said && <p role="status">{said}</p>}
        <Button look="quiet" onClick={() => leaveServer(server.id).catch(complain)}>Stop waiting</Button>
        <p className="hint">If you stop, your request stays with the server. You can still sign in later with the password you chose.</p>
      </div>
    </main>
  )
}
