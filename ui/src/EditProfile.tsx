// Someone's own name, picture, banner and words about themselves.
import { useRef, useState } from 'react'
import { media } from './bridge'
import { Icon } from './icons'
import { dataOf, fitted, PICTURES } from './pictures'
import { ask, complain, note, setLive, useLive } from './store'
import type { Me, Profile } from './types'
import { Avatar, Button, Field, Loading, Modal, pathOf, TextField, useLoad } from './ui'

type Kind = 'avatar' | 'banner'
/** A new one as a data: URL, null to take it off, and undefined to leave it be. */
type Change = string | null | undefined
const SHAPE: Record<Kind, [number, number]> = { avatar: [512, 512], banner: [1920, 620] }

export function EditProfile({ server, username, onClose }: { server: string; username: string; onClose: () => void }) {
  const { data, error, reload } = useLoad(() => ask<Profile>(server, `/api/users/${username}/profile`), [server, username])
  return <Modal title="Edit profile" onClose={onClose}>{data ? <Form server={server} p={data} onClose={onClose} /> : <Loading error={error} retry={reload} />}</Modal>
}

function Form({ server, p, onClose }: { server: string; p: Profile; onClose: () => void }) {
  const [name, setName] = useState(p.display_name ?? '')
  const [bio, setBio] = useState(p.bio ?? '')
  const [looks, setLooks] = useState<Record<Kind, Change>>({ avatar: undefined, banner: undefined })
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const chooser = useRef<HTMLInputElement>(null)
  const kind = useRef<Kind>('avatar')
  // A server from before statuses doesn't take these from the app either.
  const takes = useLive(server).me?.status !== undefined

  const choose = (k: Kind) => { kind.current = k; chooser.current?.click() }
  const chosen = async (file: File) => {
    const k = kind.current
    setError(null)
    try { const url = await fitted(file, ...SHAPE[k]); setLooks((l) => ({ ...l, [k]: url })) } catch (e) { setError((e as { text: string }).text) }
  }
  const save = async () => {
    setBusy(true)
    setError(null)
    try {
      for (const k of ['avatar', 'banner'] as const) {
        const now = looks[k]
        if (now) await ask(server, k === 'avatar' ? '/api/app/my-picture' : '/api/app/my-banner', { method: 'PUT', body: { picture: dataOf(now) } })
        else if (now === null) await ask(server, `/api/account/${k}`, { method: 'DELETE' })
        // Done, so it isn't sent again if what follows fails.
        if (now !== undefined) setLooks((l) => ({ ...l, [k]: undefined }))
      }
      if (name !== (p.display_name ?? '') || bio !== (p.bio ?? '')) await ask(server, '/api/account/profile', { method: 'PUT', body: { display_name: name, bio } })
      await ask<Me>(server, '/api/app/me').then((me) => setLive(server, { me }), complain)
      note('Saved.')
      onClose()
    } catch (e) { setError((e as { text?: string }).text ?? 'That didn\'t work. Try again.') } finally { setBusy(false) }
  }
  const banner = looks.banner === undefined ? p.banner_url && media(server, pathOf(p.banner_url)) : looks.banner
  const face = looks.avatar === undefined ? p.avatar_url : looks.avatar
  // Without a banner of their own, the profile shows one from their most uploaded game.
  return (
    <form className="stack" onSubmit={(e) => { e.preventDefault(); void save() }}>
      <div className="look">
        <button type="button" className="banner" disabled={!takes} aria-label="Change your banner" onClick={() => choose('banner')}>{banner && <img src={banner} alt="" />}{takes && <span><Icon name="image" size={17} />Change banner</span>}</button>
        <button type="button" className="face" disabled={!takes} aria-label="Change your picture" onClick={() => choose('avatar')}><Avatar server={server} who={{ name: name || p.username, username: p.username, avatar_url: face }} size={84} />{takes && <span><Icon name="pencil" size={18} /></span>}</button>
        {takes ? (
          <div className="row">
            {face && <Button look="quiet" className="small" onClick={() => setLooks((l) => ({ ...l, avatar: null }))}>Remove picture</Button>}
            {banner && <Button look="quiet" className="small" onClick={() => setLooks((l) => ({ ...l, banner: null }))}>Remove banner</Button>}
          </div>
        ) : <p className="hint">This server needs an update before the app can change your picture and banner. Until then, use its website.</p>}
      </div>
      <TextField label="Display name" data-first value={name} placeholder={p.username} maxLength={64} onChange={(e) => setName(e.target.value)} />
      <Field label="About you">{(id) => <textarea id={id} rows={4} value={bio} maxLength={280} onChange={(e) => setBio(e.target.value)} />}</Field>
      {error && <p className="error" role="alert">{error}</p>}
      <input ref={chooser} type="file" hidden accept={PICTURES} onChange={(e) => { const file = e.target.files?.[0]; e.target.value = ''; if (file) void chosen(file) }} />
      <footer><Button onClick={onClose}>Cancel</Button><Button look="main" type="submit" busy={busy}>Save</Button></footer>
    </form>
  )
}
