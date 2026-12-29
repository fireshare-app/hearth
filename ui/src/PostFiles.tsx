// Files put in a room: what they are called and where they go, and then how far they are.
import { useState } from 'react'
import { media } from './bridge'
import { amount, long, useCapture } from './capture'
import { Icon } from './icons'
import { dropUpload, type Sending, startUpload, useStore } from './store'
import { Avatar, Button, bytes, clock, cx, IconButton, Modal, nameColorOf, SlidingTitle } from './ui'
import { Fields, progress } from './Upload'

export function PostFiles({ server, room, name }: { server: string; room: number; name: string }) {
  const files = useStore((s) => s.sending).filter((s) => s.inRoom && s.server === server && s.postTo === room)
  const drafts = files.filter((s) => s.state === 'draft')
  const going = files.filter((s) => s.state !== 'draft')
  const many = drafts.length > 1
  return (
    <>
      {going.length > 0 && <ul className="sending posting">{going.map((s) => (s.recording ? <Clip key={s.key} s={s} id={s.recording} /> : <Going key={s.key} s={s} />))}</ul>}
      {drafts.length > 0 && (
        <Modal title={many ? `Post ${drafts.length} files to ${name}` : `Post to ${name}`} onClose={() => drafts.forEach((s) => dropUpload(s.key))}>
          <div className="stack">
            <div className="post-files">
              {drafts.map((s) => (
                <fieldset key={s.key} className={cx('stack', many && 'card')}>
                  <div className="post-file"><Icon name={s.kind ?? 'video'} size={22} /><span><b>{s.name}</b><small>{bytes(s.size)}</small></span>{many && <IconButton icon="close" size={16} label={`Leave out ${s.name}`} onClick={() => dropUpload(s.key)} />}</div>
                  <Fields server={server} s={s} />
                </fieldset>
              ))}
            </div>
            <footer><p className="hint">It's posted here as soon as the server has it. You can carry on meanwhile.</p><Button look="main" icon="upload" onClick={() => drafts.forEach((s) => void startUpload(s.key))}>Upload and post</Button></footer>
          </div>
        </Modal>
      )}
    </>
  )
}

/** One of this PC's clips on its way, as it will be in the room. */
function Clip({ s, id }: { s: Sending; id: number }) {
  const r = useCapture((c) => c.items.find((i) => i.id === id))
  const me = useStore((x) => x.live[s.server]?.me)
  const [at] = useState(() => new Date().toISOString())
  const pct = `${Math.floor((s.sent / Math.max(1, s.size)) * 100)}%`
  return (
    <li className="coming">
      {me && <Avatar server={s.server} who={me} size={40} />}
      <div className="said">
      {me && <p className="by"><b style={{ color: nameColorOf(me.username) }}>{me.name}</b> <time>{clock(at)}</time></p>}
      <div className="coming-card slides"><span className="shot"><img src={media('local', `/${id}/picture`)} alt="" />{r && <b>{long(r.seconds)}</b>}</span>
        <div><SlidingTitle>{s.details.title || s.name}</SlidingTitle>{r && <small>{r.game}</small>}
          <div className="far"><span className={cx(s.error && 'error')}><em>{s.error ?? (s.state === 'done' ? 'Uploaded. It\'s posted once the server has added it.' : `Uploading ${amount(s.size)}`)}</em>{s.state === 'going' && <em>{pct}</em>}</span>{s.state !== 'done' && !s.error && <progress max={s.size} value={s.sent} aria-label="Upload" />}</div></div></div>
      <p className="still">{s.error ? 'It isn\'t posted. ' : 'Only you see this until it\'s uploaded. '}{s.state === 'failed' && <button type="button" onClick={() => void startUpload(s.key)}>Try again</button>} {(s.error || s.state !== 'done') && <button type="button" onClick={() => dropUpload(s.key)}>{s.error ? 'Take off' : 'Cancel'}</button>}</p>
      </div>
    </li>
  )
}

function Going({ s }: { s: Sending }) {
  const bad = !!s.error
  return (
    <li>
      <Icon name={s.kind ?? 'video'} size={22} />
      <span><b>{s.details.title || s.name}</b><small className={cx(bad && 'error')}>{progress(s)}</small>{s.state === 'going' && <progress max={s.size} value={s.sent} aria-label="Uploaded" />}</span>
      {s.state === 'going' && <em>{Math.floor((s.sent / s.size) * 100)}%</em>}
      {s.state === 'failed' && <Button className="small" onClick={() => void startUpload(s.key)}>Try again</Button>}
      {(bad || s.state !== 'done') && <IconButton icon="close" size={16} label={bad ? 'Take off the list' : 'Don\'t upload'} onClick={() => dropUpload(s.key)} />}
    </li>
  )
}
