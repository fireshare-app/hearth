// What each version of the app brought, on the Updates page: also the ones someone went past.
import { type ReactNode, useEffect, useState } from 'react'
import { call, host } from './bridge'
import { Icon } from './icons'
import { day, Loading, useLoad } from './ui'
import type { Update } from './updates'

type Past = { version: string; at: string | null; notes: string; link: string }

const ALL = 'https://github.com/fireshare-app/hearth/releases'
/** As many as the core asks for. There may be older ones after those. */
const MOST = 30

/** Notes of a release are lines: "- " begins a point, and a line right above those names them. */
function Notes({ text }: { text: string }) {
  const out: ReactNode[] = []
  let points: string[] = []
  const list = () => { if (points.length) out.push(<ul key={out.length}>{points.map((p, i) => <li key={i}>{p}</li>)}</ul>); points = [] }
  const lines = text.split('\n').map((l) => l.trim())
  lines.forEach((line, i) => {
    if (line.startsWith('- ')) return points.push(line.slice(2))
    list()
    if (line) out.push(lines[i + 1]?.startsWith('- ') ? <h4 key={out.length}>{line}</h4> : <p key={out.length}>{line}</p>)
  })
  list()
  return <div className="notes-of selectable">{out.length ? out : <p>Nothing was written about this version.</p>}</div>
}

export function UpdateHistory({ now }: { now: Update }) {
  const { data, error, reload } = useLoad(() => call<Past[]>('update_history'), [now.new])
  // A version that was just found is told of too when the rest can't be had.
  const found: Past[] = now.new && !data?.some((v) => v.version === now.new) ? [{ version: now.new, at: null, notes: now.notes ?? '', link: ALL }] : []
  const all = [...found, ...(data ?? [])]
  const first = all[0]?.version
  const [open, setOpen] = useState<string[]>([])
  useEffect(() => { if (first) setOpen((o) => [...o, first]) }, [first])
  return (
    <>
      <h3>Update history</h3>
      {all.length > 0 && (
        <div className="card list past">
          {all.map((v) => {
            const shown = open.includes(v.version)
            return (
              <section key={v.version}>
                <button type="button" aria-expanded={shown} onClick={() => setOpen(shown ? open.filter((x) => x !== v.version) : [...open, v.version])}>
                  <Icon name="next" size={17} /><b>Hearth {v.version}</b>
                  {v.version === now.version ? <em>You have this</em> : v.version === now.new && <em className="new">New</em>}
                  <time>{day(v.at)}</time>
                </button>
                {shown && <Notes text={v.notes} />}
              </section>
            )
          })}
        </div>
      )}
      {!data && <Loading error={error} retry={reload} />}
      {(data?.length ?? 0) >= MOST && <p className="hint"><button type="button" className="as-link" onClick={() => host.openLink(ALL)}>See older versions on GitHub</button></p>}
    </>
  )
}
