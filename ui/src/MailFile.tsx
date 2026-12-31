// A file in a private message. It is encrypted on this PC too, and what is shown of it is opened
// by the core a part at a time. Nothing of it is ever run or opened by itself.
import { useLayoutEffect, useRef, useState } from 'react'
import { media } from './bridge'
import { Icon } from './icons'
import { act, type InFile, partOf, saveFile, usePrivate, type Written } from './private'
import { Button, bytes, cx, IconButton } from './ui'

/** Whether all of it is on this PC. */
const isHere = (f: InFile) => f.is === 'here' || f.is === 'ready' || f.is === 'up'

export function MailFile({ server, user, m, name }: { server: string; user: number; m: Written; name: string }) {
  const f = m.file!
  const part = usePrivate((s) => s.parts[partOf(server, m.n)])
  const [bad, setBad] = useState(false)
  const [open, setOpen] = useState(false)
  const src = media('private', `/${server}/${m.n}`)
  const does = (what: string) => () => void act(`file_${what}`, server, { user, n: m.n })
  const leaving = m.here && m.state === 'sending'
  const coming = !m.here && f.is === 'wanted'
  const shows = isHere(f) && f.kind && !bad ? (f.kind.startsWith('image/') ? 'image' : 'video') : null
  const how = leaving ? (part === undefined ? (f.is === 'new' ? 'Encrypting' : 'Waiting to be sent') : `${Math.floor(part * 100)}% sent`)
    : coming ? (part === undefined ? 'Waiting to be downloaded' : `${Math.floor(part * 100)}% downloaded`) : null
  return (
    <div className="mail-file">
      {shows === 'image' && <button type="button" className="shown" aria-label={`Open ${f.name}`} onClick={() => setOpen(true)}><img src={src} alt={f.name} onError={() => setBad(true)} /></button>}
      {shows === 'video' && <video className="shown" src={src} controls preload="metadata" playsInline disablePictureInPicture controlsList="nodownload noremoteplayback" aria-label={f.name} onError={() => setBad(true)} />}
      <div className={cx('file-card', shows && 'under')}>
        {!shows && <Icon name={f.kind?.startsWith('image/') ? 'image' : f.kind ? 'video' : 'file'} size={26} />}
        <div>
          <b title={f.name}>{f.name}</b>
          <small>{bytes(f.size)}{how && ` · ${how}`}</small>
          {how && <progress max={1} value={part ?? 0} aria-label={leaving ? `Sending ${f.name}` : `Downloading ${f.name}`} />}
        </div>
        {leaving && <IconButton icon="close" size={17} label={`Stop sending ${f.name}`} onClick={does('stop')} />}
        {coming && <IconButton icon="close" size={17} label={`Stop downloading ${f.name}`} onClick={does('stop')} />}
        {(f.is === 'ask' || f.is === 'bad') && !m.here && <Button className="small" icon="download" title={`Download ${f.name}`} onClick={does('get')}>{f.is === 'bad' ? 'Try again' : 'Download'}</Button>}
        {isHere(f) && !leaving && <Button className="small" icon="download" title={`Save ${f.name} in Downloads`} onClick={() => void saveFile(server, m.n)}>Save</Button>}
        {/* One that wasn't sent has "Delete" beside why. */}
        {!leaving && !coming && m.state !== 'failed' && !['none', 'gone', 'removed', 'new'].includes(f.is) && <IconButton icon="trash" size={17} label={`Delete ${f.name} from this PC`} onClick={does('remove')} />}
      </div>
      <Why f={f} m={m} name={name} shows={!!shows} />
      {open && <Large src={src} name={f.name} onClose={() => setOpen(false)} />}
    </div>
  )
}

/** What there is to know before doing anything with it. */
function Why({ f, m, name, shows }: { f: InFile; m: Written; name: string; shows: boolean }) {
  const words = f.is === 'none' ? 'This PC couldn\'t get files yet when it was sent.'
    : f.is === 'gone' ? `The server doesn't have it any more. Ask ${m.mine ? 'for it on your other PC' : `${name} to send it again`}.`
      : f.is === 'bad' ? 'It was damaged or changed on its way, so it wasn\'t opened.'
        : f.is === 'removed' ? 'Deleted from this PC.'
          : f.is === 'ask' ? f.why ?? (m.doubt ? 'It isn\'t downloaded by itself, because nobody approved the PC it\'s from.' : null)
            : f.is === 'here' && !m.mine && !shows ? `Hearth can't check files in private messages. Open it only if you trust ${name}.` : null
  return words && <p className={cx('became', ['bad', 'gone'].includes(f.is) && 'bad')}>{words}</p>
}

function Large({ src, name, onClose }: { src: string; name: string; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null)
  useLayoutEffect(() => { if (!dialog.current?.open) dialog.current?.showModal() }, [])
  return (
    <dialog ref={dialog} className="viewer" aria-label={name} onClose={onClose}>
      <div className="show" onClick={(e) => { if ((e.target as Element).classList.contains('bare')) onClose() }}>
        <div className="bare"><img src={src} alt={name} draggable={false} /></div>
        <header><h2>{name}</h2><span className="buttons stay"><IconButton icon="close" label="Close" onClick={onClose} /></span></header>
      </div>
    </dialog>
  )
}
