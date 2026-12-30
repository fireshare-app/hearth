// In place of a server whose version can't work with this app's: who has to update what.
import { useState } from 'react'
import { Docks } from './AppSettings'
import { host } from './bridge'
import { Icon } from './icons'
import { LeaveServer } from './Settings'
import { openPrefs, retry, useLive } from './store'
import type { Server } from './types'
import { Button, cx } from './ui'
import { useUpdate } from './updates'
import { useVoice } from './voice'

const HOW = 'https://github.com/fireshare-app/fireshare#installation'

export function Unfit({ server }: { server: Server }) {
  const { unfit } = useLive(server.id)
  const version = useUpdate().update?.version
  const talking = useVoice().state !== 'off'
  const [busy, setBusy] = useState(false)
  const [leaving, setLeaving] = useState(false)
  const app = unfit?.code === 'old_app'
  const theirs = !!unfit?.detail?.admin
  const again = async () => { setBusy(true); try { await retry(server.id) } finally { setBusy(false) } }
  return (
    <>
      <aside className="sidebar">
        <header><div><b>{server.name}</b><small className={cx(!server.encrypted && 'insecure')}><Icon name={server.encrypted ? 'lock' : 'unlocked'} size={12} />{server.shown}</small></div></header>
        <div className="scroll" />
        <Docks live={talking} />
      </aside>
      <main className="page middle">
        <div className="welcome">
          <h1>{app ? 'Update Hearth to use this server' : theirs ? 'Update Fireshare on this server' : 'This server needs an update'}</h1>
          <p className="lead">{app ? `${server.name} runs a newer Fireshare, which no longer works with this version of Hearth${version ? ` (${version})` : ''}.`
            : theirs ? `${server.name} runs a Fireshare that's too old for this version of Hearth. Nothing on it is lost.`
              : `${server.name} runs a Fireshare that's too old for this version of Hearth. Ask its owner to update it.`}</p>
          {app ? <Button look="main" onClick={() => openPrefs('updates')}>Go to updates</Button> : theirs && <Button look="main" onClick={() => host.openLink(HOW)}>How to update Fireshare</Button>}
          <Button busy={busy} onClick={() => void again()}>Check again</Button>
          <Button look="quiet" onClick={() => setLeaving(true)}>Sign out of this server</Button>
          <p className="hint">Your other servers still work. Hearth looks again every minute.</p>
        </div>
      </main>
      {leaving && <LeaveServer server={server.id} onClose={() => setLeaving(false)} />}
    </>
  )
}
