import { useState } from 'react'
import { host } from './bridge'
import { GamePicker, useGames } from './GamePicker'
import { Icon } from './icons'
import { TagPicker } from './Library'
import { addFiles, ask, can, cantWrite, changeSending, complain, dropUpload, has, mayPublish, type Sending, sortedInto, startUpload, useLive, useStore } from './store'
import type { Tag } from './types'
import { bytes, Button, Check, cx, Empty, Field, IconButton, Select, TextField, useLoad } from './ui'

export function progress(s: Sending): string {
  switch (s.state) {
    case 'draft': case 'added': return `${bytes(s.size)}, not sent yet`
    case 'waiting': return `Waiting, ${bytes(s.size)}`
    case 'done': return s.error ?? (s.postTo ? 'Uploaded. It\'s posted once the server has added it.' : 'Uploaded, now being added to the library')
    case 'failed': return s.error ?? 'That didn\'t work.'
    case 'going': {
      const seconds = (Date.now() - s.began) / 1000
      const left = s.sent > 0 && seconds > 3 ? ((s.size - s.sent) / s.sent) * seconds : null
      const time = left === null ? '' : left < 60 ? ', less than a minute left' : `, about ${Math.round(left / 60)} minute${Math.round(left / 60) === 1 ? '' : 's'} left`
      return s.sent >= s.size ? 'Finishing' : `${bytes(s.sent)} of ${bytes(s.size)}${time}`
    }
  }
}

export function UploadPage({ server }: { server: string }) {
  const live = useLive(server)
  const all = useStore((s) => s.sending)
  const list = all.filter((x) => x.server === server && x.state !== 'added')
  const [key, setKey] = useState<number | null>(null)
  const shown = list.find((s) => s.key === key) ?? list.find((s) => s.state === 'draft') ?? list[list.length - 1]
  const { data: room } = useLoad(() => ask<{ room_bytes: number | null }>(server, '/api/upload-room'), [server])
  const drafts = list.filter((s) => s.state === 'draft')
  const pick = () => host.pickFiles().then((f) => addFiles(server, f), complain)
  if (live.me && !can(live.me, 'upload')) return <main className="page"><Empty icon="upload" title="You can't upload here">Ask an administrator for permission.</Empty></main>
  return (
    <main className="page">
      <header className="page-head"><h1>Upload</h1><p />{room?.room_bytes != null && <small>{bytes(room.room_bytes)} free on this server</small>}</header>
      <div className="scroll pad upload">
        <div>
          <button type="button" className="drop" onClick={pick}><Icon name="upload" size={28} /><b>Drop clips and images here, or choose files</b><small>You can also drop them on Library at any time, or on a room to add them to your message there</small></button>
          <ul className="sending">
            {list.map((s) => (
              <li key={s.key} className={cx(s.key === shown?.key && 'on')}>
                <button type="button" onClick={() => setKey(s.key)}>
                  <Icon name={s.kind ?? 'video'} size={24} />
                  <span><b>{s.details.title || s.name}</b><small className={cx(s.error && 'error')}>{progress(s)}</small>{s.state === 'going' && <progress max={s.size} value={s.sent} aria-label="Uploaded" />}</span>
                  {s.state === 'going' && <em>{Math.floor((s.sent / s.size) * 100)}%</em>}{s.state === 'done' && <Icon name="check" />}
                </button>
                {s.state === 'failed' && <Button className="small" onClick={() => void startUpload(s.key)}>Try again</Button>}
                <IconButton icon="close" size={16} label={s.state === 'done' ? 'Take off the list' : 'Don\'t upload'} onClick={() => dropUpload(s.key)} />
              </li>
            ))}
          </ul>
          {drafts.length > 0 && <Button look="main" icon="upload" onClick={() => drafts.forEach((s) => void startUpload(s.key))}>Upload {drafts.length === 1 ? '1 file' : `${drafts.length} files`}</Button>}
          {list.length > 0 && <p className="hint with-icon"><Icon name="info" size={16} />Uploads carry on while you browse, chat or talk. If your connection drops, they pick up where they stopped.</p>}
        </div>
        {shown && <About key={shown.key} server={server} s={shown} />}
      </div>
    </main>
  )
}

export const SEEN: { value: 'public' | 'private'; name: string }[] = [{ value: 'public', name: 'Public' }, { value: 'private', name: 'Private' }]
export const seenBy = (hidden: boolean | undefined) => (hidden === undefined ? 'The server\'s owner decided whether new uploads start public or private.'
  : hidden ? 'Only people with an account that may see private media find it. A link to it still opens.' : 'Everyone who can open this server sees it, in a room and in its library.')

/** What can be said about a file before it is sent. */
export function Fields({ server, s }: { server: string; s: Sending }) {
  const { me } = useLive(server)
  const games = useGames(server).data
  const { data: folders } = useLoad(() => ask<{ folders: string[]; default_folder: string | null }>(server, s.kind === 'image' ? '/api/upload/image/folders' : '/api/upload-folders'), [server, s.kind])
  const [tags, setTags] = useState<Tag[]>([])
  const fixed = s.state !== 'draft' && s.state !== 'failed'
  const sorted = sortedInto(s)
  const put = (c: Partial<Sending['details']>) => changeSending(s.key, { details: { ...s.details, ...c } })
  return (
    <>
      <TextField label="Title" value={s.details.title ?? ''} maxLength={200} onChange={(e) => put({ title: e.target.value })} />
      <GamePicker server={server} games={games} value={s.game ?? null} disabled={fixed} onChange={(game) => changeSending(s.key, { game })} />
      {s.game && <Check on={s.sorted !== false} disabled={fixed} onChange={(sorted) => changeSending(s.key, { sorted })} title="Auto-sort into game folder" />}
      {sorted ? <TextField label="Folder" disabled value={sorted.name} /> : !!folders?.folders.length && <Field label="Folder">{(id) => <Select id={id} disabled={fixed} value={s.details.folder ?? folders.default_folder ?? folders.folders[0]} onChange={(folder) => put({ folder })} options={folders.folders.map((f) => ({ value: f, name: f }))} />}</Field>}
      {can(me, 'manage_tags') && <div className="field"><label>Tags</label><TagPicker server={server} tags={tags} mayMake onChange={(t) => { setTags(t); put({ tag_ids: t.map((x) => x.id) }) }} /></div>}
      {has(me, 'private_uploads') && (
        <Field label="Who can see it" hint={seenBy(s.details.private)}>
          {(id) => <Select id={id} disabled={fixed} value={s.details.private === undefined ? 'server' : s.details.private ? 'private' : 'public'} onChange={(v) => put({ private: v === 'server' ? undefined : v === 'private' })} options={[
            ...(s.details.private === undefined || !s.inRoom ? [{ value: 'server', name: 'As the server is set' }] : []),
            ...(mayPublish(me) ? [{ value: 'public', name: 'Public' }] : []), { value: 'private', name: 'Private' },
          ]} />}
        </Field>
      )}
      {has(me, 'chat_only') && (
        <Check on={!!s.details.chat_only} disabled={fixed} onChange={(chat_only) => put({ chat_only })} title="Keep it out of the website" hint="It's seen in the app, and left out of Home, Videos and Images on the website. An administrator can add it there later." />
      )}
    </>
  )
}

function About({ server, s }: { server: string; s: Sending }) {
  const live = useLive(server)
  const rooms = live.rooms.filter((r) => (r.kind === 'text' && !cantWrite(live.me)) || r.id === s.postTo)
  // In a room it is for everyone there, unless its privacy was chosen already.
  const post = (on: boolean) => changeSending(s.key, { postTo: on ? rooms[0].id : null, ...(on && s.details.private === undefined && has(live.me, 'private_uploads') && mayPublish(live.me) && { details: { ...s.details, private: false } }) })
  const fixed = s.state !== 'draft' && s.state !== 'failed'
  return (
    <fieldset className="card stack about-upload" disabled={fixed}>
      <h2>{s.details.title || s.name}</h2>
      <Fields server={server} s={s} />
      {rooms.length > 0 && (
        <>
          <Check on={s.postTo !== null} disabled={fixed} onChange={post} title="Post it when it's ready" />
          {s.postTo !== null && <Select label="Room" disabled={fixed} value={s.postTo} onChange={(postTo) => changeSending(s.key, { postTo })} options={rooms.map((r) => ({ value: r.id, name: `#${r.name}` }))} />}
        </>
      )}
    </fieldset>
  )
}
