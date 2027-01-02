import { Fragment, type ReactNode, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { failure, host } from './bridge'
import { captured } from './capture'
import { FormatBar } from './FormatBar'
import { Icon } from './icons'
import { Said } from './LinkCards'
import { type Mark, read, spaced } from './marks'
import { ClipPicker, MediaCard } from './MediaCard'
import { asked, fitting, mentions, split, spoken } from './mentions'
import { MessageMenu, type MenuAt } from './MessageMenu'
import { PinsButton, useShown, type Shown } from './Pins'
import { PostFiles, Waiting } from './PostFiles'
import { usePeopleMenu } from './Talks'
import { EmojiPicker, Reactions, react } from './Reactions'
import { roomTrouble, typingLine } from './rooms'
import { RoomDialog } from './Sidebar'
import { addFiles, addRecording, attach, can, cantWrite, closeFieldNote, complain, dropUpload, go, has, isUnread, liveOf, loadOlder, loadTalk, markRead, note, noteAt, pasted, sendWritten, showField, tell, useLive, useStore, write, writingIn } from './store'
import type { Attached, Message, Person } from './types'
import { Avatar, Button, clock, Confirm, cx, Empty, IconButton, Loading, Modal, nameColorOf, Select } from './ui'
import { goWatch } from './voice'

const NOBODY: Person[] = []

function CodeBlock({ code }: { code: string }) {
  const copy = () => navigator.clipboard.writeText(code).then(() => note('Code copied.'), () => note('The code couldn\'t be copied.', true))
  return <code className="block">{code}<IconButton icon="copy" size={16} label="Copy code" onClick={copy} /></code>
}

/** What a message says, with its formatting. What a link shows is where it goes, always. With a
 *  server, also who of its people is mentioned. */
export function Marked({ marks, server }: { marks: Mark[]; server?: string }) {
  const people = useStore((s) => (server ? liveOf(s, server).people : NOBODY))
  const me = useStore((s) => (server ? liveOf(s, server).me?.id : undefined))
  const show = (m: Mark, key: number): ReactNode => {
    switch (m.is) {
      case 'bold': return <strong key={key}>{m.in.map(show)}</strong>
      case 'italic': return <em key={key}>{m.in.map(show)}</em>
      case 'struck': return <s key={key}>{m.in.map(show)}</s>
      case 'link': return <button key={key} type="button" className="as-link" onClick={() => host.openLink(m.text)}>{m.text}</button>
      case 'code': return <code key={key}>{m.text}</code>
      case 'block': return <CodeBlock key={key} code={m.text} />
      case 'quote': return <span key={key} role="blockquote" className="quote">{m.in.map(show)}</span>
      case 'text': return <Fragment key={key}>{split(m.text, people, m.before).map((x, i) => (typeof x === 'string' ? x
        : <button key={i} type="button" className={cx('mention', x.id === me && 'of-me')} title={`@${x.username}`} onClick={() => go({ at: 'profile', username: x.username })}>@{x.name}</button>))}</Fragment>
    }
  }
  return <>{marks.map(show)}</>
}

export function Words({ text, server }: { text: string; server?: string }) {
  return <Marked marks={useMemo(() => read(text), [text])} server={server} />
}

function People({ server }: { server: string }) {
  const { on, menu } = usePeopleMenu(server)
  const live = useLive(server)
  const roomOf = (p: Person) => live.rooms.find((r) => live.voice[r.id]?.some((x) => x.user === p.id))
  const sharesIn = (p: Person) => live.rooms.find((r) => live.voice[r.id]?.some((x) => x.user === p.id && x.sharing))
  const where = (p: Person) => {
    const room = roomOf(p)
    if (room) return sharesIn(p) ? `Sharing in ${room.name}` : `In ${room.name}`
    return p.away ? 'Away' : p.role === 'admin' ? 'Administrator' : p.role === 'mod' ? 'Moderator' : null
  }
  const group = (name: string, list: Person[]) => list.length > 0 && (
    <>
      <h3>{name}, {list.length}</h3>
      {list.map((p) => {
        const sharing = sharesIn(p)
        return (
          <button key={p.id} type="button" {...on(p)} className={cx('person', !p.online && 'off')} title={sharing && `Watch ${p.name}'s stream`} onClick={() => (sharing ? goWatch(server, sharing.id, p.id) : go({ at: 'profile', username: p.username }))}>
            <Avatar server={server} who={p} size={34} dot={p.online && (p.away ? 'away' : 'online')} /><span><b>{p.name}</b>{where(p) && <small>{where(p)}</small>}</span>{sharing && <b className="live">LIVE</b>}
          </button>
        )
      })}
    </>
  )
  return <aside className="people">{menu}{group('Online', live.people.filter((p) => p.online))}{group('Offline', live.people.filter((p) => !p.online))}</aside>
}

const TIMES = [{ value: 60, name: '1 minute' }, { value: 300, name: '5 minutes' }, { value: 600, name: '10 minutes' }, { value: 3600, name: '1 hour' }, { value: 86400, name: '1 day' }]

function Moderate({ server, m, onClose }: { server: string; m: Message; onClose: () => void }) {
  const [seconds, setSeconds] = useState(600)
  const act = (message: object) => { void tell(server, { type: 'mod', user: m.user, ...message }); onClose() }
  return (
    <Modal title={`Moderate ${m.name}`} about="Holds in every room, in voice, in comments and in live chat." onClose={onClose}>
      <div className="stack">
        <div className="row"><Select label="For how long" value={seconds} options={TIMES} onChange={setSeconds} /><Button onClick={() => act({ action: 'timeout', seconds })}>Time out</Button></div>
        <footer><Button onClick={() => act({ action: 'lift' })}>Lift timeouts</Button><Button look="danger" onClick={() => act({ action: 'ban' })}>Ban, and delete the last day</Button></footer>
      </div>
    </Modal>
  )
}

/** The clip or picture that a card on the page is of. */
function mediaOf(card: Element | null): Attached | null {
  const [type, id] = (card as HTMLElement | null)?.dataset.media?.split('/') ?? []
  return id ? { type: type as Attached['type'], id } : null
}

/** What a message answers, above it: who wrote that, on the line from their picture to the one
 *  below. A click shows it in the chat. */
function Answers({ server, to, people, onShow }: { server: string; to: Message | null; people: Person[]; onShow?: () => void }) {
  if (!to || to.deleted) return <p className="answers none"><i><Icon name="reply" size={11} /></i><span>The message was deleted</span></p>
  return (
    <button type="button" className="answers" title="Show the message" disabled={!onShow} onClick={onShow}>
      <Avatar server={server} who={to} size={18} />
      <b style={{ color: nameColorOf(to.username ?? to.name) }}>{to.name}</b>
      {to.text ? <span>{spoken(to.text, people).slice(0, 200)}</span> : <em>{to.media?.type === 'image' ? 'An image' : 'A clip'}</em>}
      {to.text && to.media && <Icon name={to.media.type} size={14} />}
    </button>
  )
}

export function MessageList({ server, room, onReply, onShow, small, shown }: { server: string; room: number; onReply?: (m: Message) => void; onShow?: (id: number) => void; small?: boolean; shown?: Shown | null }) {
  const live = useLive(server)
  const talk = live.talk[room]
  const box = useRef<HTMLDivElement>(null)
  const atEnd = useRef(true)
  const top = useRef(0)
  const older = useRef<{ height: number } | null>(null)
  const edit = useRef<HTMLTextAreaElement>(null)
  const [editing, setEditing] = useState<{ id: number; text: string } | null>(null)
  const [asking, setAsking] = useState<{ what: 'delete' | 'moderate'; m: Message } | null>(null)
  const [menu, setMenu] = useState<(MenuAt & { id: number }) | null>(null)
  const [picking, setPicking] = useState<{ id: number; x: number; y: number } | null>(null)
  const [error, setError] = useState<string | null>(null)
  const load = () => { setError(null); loadTalk(server, room).catch((e) => setError(e.text)) }
  useEffect(() => { if (!talk) load() }, [server, room])

  useLayoutEffect(() => {
    const b = box.current
    if (!b) return
    if (older.current) {
      b.scrollTop += b.scrollHeight - older.current.height
      older.current = null
    } else if (atEnd.current) b.scrollTop = b.scrollHeight
  }, [talk])
  // Pictures come in later and make the list longer, and what is below it makes it shorter.
  useEffect(() => {
    const inner = box.current?.firstElementChild
    if (!inner) return
    const o = new ResizeObserver(() => { if (atEnd.current && box.current) box.current.scrollTop = box.current.scrollHeight })
    o.observe(inner)
    o.observe(box.current!)
    return () => o.disconnect()
  }, [!!talk])
  useEffect(() => {
    const seen = () => { if (atEnd.current && document.hasFocus() && isUnread(live, room)) markRead(server, room) }
    seen()
    window.addEventListener('focus', seen)
    return () => window.removeEventListener('focus', seen)
  }, [live.newest[room], live.read[room], talk])

  // A message that was asked for is brought into view, and stands out for a moment.
  useEffect(() => {
    const found = shown && box.current?.querySelector(`[data-id="${shown.id}"]`)
    if (!found) return
    found.scrollIntoView({ block: 'center' })
    const b = box.current!
    atEnd.current = b.scrollHeight - b.scrollTop - b.clientHeight < 60
    found.classList.add('found')
    const t = setTimeout(() => found.classList.remove('found'), 2200)
    return () => { clearTimeout(t); found.classList.remove('found') }
  }, [shown])

  if (!talk) return <div className="messages"><Loading error={error} retry={load} /></div>
  const scrolled = () => {
    const b = box.current!
    // Only scrolling up leaves the end: a picture that loads moves the end away by itself.
    if (b.scrollHeight - b.scrollTop - b.clientHeight < 60) atEnd.current = true
    else if (b.scrollTop < top.current) atEnd.current = false
    top.current = b.scrollTop
    if (atEnd.current && document.hasFocus()) markRead(server, room)
    if (b.scrollTop < 200 && talk.more && !older.current) {
      older.current = { height: b.scrollHeight }
      loadOlder(server, room).catch((e) => { older.current = null; complain(e) })
    }
  }
  const find = (id: number) => talk.list.find((m) => m.id === id) ?? talk.quoted[id] ?? null
  const mod = !!live.me?.moderator
  const writes = !cantWrite(live.me)
  const reacts = has(live.me, 'reactions') && writes
  const mayPin = has(live.me, 'pins') && !live.me?.restriction && (mod || can(live.me, 'manage_rooms'))
  // As it is now: it can change, or go, while its menu is open.
  const about = menu && talk.list.find((m) => m.id === menu.id && !m.deleted)
  let before: Message | null = null
  return (
    <div className={cx('messages', small && 'small')} ref={box} onScroll={scrolled}>
      <div>
        {!talk.list.length && <Empty icon="hash" title="Nothing here yet">{writes && 'Say something, or post a clip.'}</Empty>}
        {talk.list.map((m) => {
          const last = before
          before = m
          const newDay = !small && (!last || new Date(last.at).toDateString() !== new Date(m.at).toDateString())
          const follows = !newDay && last && !last.deleted && !m.deleted && last.user === m.user && !m.reply_to && +new Date(m.at) - +new Date(last.at) < 5 * 60e3
          const mine = m.user === live.me?.id
          return (
            <Fragment key={m.id}>
              {newDay && <div className="day"><span>{new Date(m.at).toDateString() === new Date().toDateString() ? 'Today' : new Date(m.at).toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' })}</span></div>}
              {m.deleted ? <p className="gone">A message was deleted</p> : (
                <article data-id={m.id} className={cx('message', follows && 'follows', !!m.reply_to && 'answering', !mine && mentions(m.text, live.me?.username) && 'names-me', (menu?.id === m.id || picking?.id === m.id) && 'open')}
                  onContextMenu={(e) => {
                    if ((e.target as Element).closest('input, textarea, .context-menu, dialog')) return
                    e.preventDefault()
                    const on = e.target as Element
                    setMenu({ id: m.id, x: e.clientX, y: e.clientY, key: Date.now(), media: mediaOf(on.closest('.media') ?? e.currentTarget.querySelector('.media')),
                      link: on.closest('.as-link')?.textContent ?? on.closest<HTMLElement>('[data-link]')?.dataset.link ?? null, picked: e.currentTarget.contains(getSelection()?.anchorNode ?? null) ? getSelection()!.toString().trim() : '' })
                  }}>
                  {!follows && <button type="button" className="face" aria-label={`${m.name}'s profile`} disabled={!m.username} onClick={() => m.username && go({ at: 'profile', username: m.username })}><Avatar server={server} who={m} size={small ? 26 : 40} /></button>}
                  <div className="said">
                    {m.reply_to && <Answers server={server} to={find(m.reply_to)} people={live.people} onShow={onShow && (() => onShow(m.reply_to!))} />}
                    {!follows && !small && <p className="by"><b style={{ color: nameColorOf(m.username ?? m.name) }}>{m.name}</b> <time>{clock(m.at)}</time></p>}
                    {editing?.id === m.id ? (
                      <textarea ref={edit} className="editing" autoFocus rows={1} aria-label="Edit message" maxLength={2000} value={editing.text} onChange={(e) => setEditing({ id: m.id, text: e.target.value })}
                        onFocus={(e) => e.currentTarget.setSelectionRange(editing.text.length, editing.text.length)}
                        onKeyDown={(e) => {
                          if (e.key === 'Escape') setEditing(null)
                          if (e.key !== 'Enter' || e.shiftKey || e.nativeEvent.isComposing) return
                          e.preventDefault()
                          void tell(server, { type: 'edit', id: m.id, text: spaced(editing.text, 2000) })
                          setEditing(null)
                        }} />
                    ) : null}
                    {editing?.id === m.id ? m.media && <MediaCard server={server} media={m.media} by={m.username} />
                      : <Said server={server} m={m} before={small && !follows && <><b title={clock(m.at)} style={{ color: nameColorOf(m.username ?? m.name) }}>{m.name}</b> </>} />}
                    {!!m.reactions?.length && <Reactions server={server} m={m} may={reacts} onMore={(x, y) => setPicking({ id: m.id, x, y })} />}
                  </div>
                  {m.pinned && <span className="pinned" title="Pinned"><Icon name="pin" size={13} /></span>}
                  <div className="tools">
                    {reacts && <IconButton icon="smile" label="React" size={16} onClick={(e) => setPicking({ id: m.id, x: e.clientX, y: e.clientY })} />}
                    {onReply && writes && <IconButton icon="reply" label="Reply" size={16} onClick={() => onReply(m)} />}
                    {mine && writes && !!m.text && <IconButton icon="pencil" label="Edit" size={16} onClick={() => setEditing({ id: m.id, text: m.text ?? '' })} />}
                    {!mine && mod && m.user && <IconButton icon="warn" label="Moderate" size={16} onClick={() => setAsking({ what: 'moderate', m })} />}
                    {(mine || mod) && <IconButton icon="trash" label="Delete" size={16} onClick={() => setAsking({ what: 'delete', m })} />}
                    <IconButton icon="more" label="More" size={16} aria-haspopup="menu" onClick={(e) => {
                      const { left, bottom } = e.currentTarget.getBoundingClientRect()
                      const all = e.currentTarget.closest('article')!
                      setMenu({ id: m.id, x: left, y: bottom + 4, key: Date.now(), media: mediaOf(all.querySelector('.media')), link: all.querySelector<HTMLElement>('[data-link]')?.dataset.link ?? null, picked: '' })
                    }} />
                  </div>
                </article>
              )}
            </Fragment>
          )
        })}
      </div>
      {editing && <FormatBar box={edit} />}
      {menu && about && (
        <MessageMenu key={menu.key} server={server} m={about} at={menu} onClose={() => setMenu((now) => (now === menu ? null : now))}
          onReact={reacts ? (emoji) => (emoji ? react(server, about, live.me!.id, emoji) : setPicking({ id: about.id, x: menu.x, y: menu.y })) : undefined}
          onReply={onReply && writes ? () => onReply(about) : undefined} mayPin={mayPin}
          onEdit={about.user === live.me?.id && writes && about.text ? () => setEditing({ id: about.id, text: about.text ?? '' }) : undefined}
          onModerate={mod && about.user && about.user !== live.me?.id ? () => setAsking({ what: 'moderate', m: about }) : undefined}
          onDelete={mod || about.user === live.me?.id ? () => setAsking({ what: 'delete', m: about }) : undefined} />
      )}
      {picking && <EmojiPicker key={`${picking.id}/${picking.x}/${picking.y}`} at={picking} onClose={() => setPicking((now) => (now === picking ? null : now))} onPick={(emoji) => {
        const m = talk.list.find((x) => x.id === picking.id)
        if (m && live.me) react(server, m, live.me.id, emoji, true)
      }} />}
      {asking?.what === 'delete' && <Confirm title="Delete this message?" text={asking.m.text?.slice(0, 200) || 'The clip stays in the library.'} yes="Delete" onClose={() => setAsking(null)} onYes={() => void tell(server, { type: 'delete', id: asking.m.id })} />}
      {asking?.what === 'moderate' && <Moderate server={server} m={asking.m} onClose={() => setAsking(null)} />}
    </div>
  )
}

/** What went wrong with the message being written. It slides out from behind the field, and goes by itself. */
function FieldNote({ text, onGone, onClose }: { text: string; onGone: () => void; onClose: () => void }) {
  const [leaving, setLeaving] = useState(false)
  useEffect(() => { const t = setTimeout(() => setLeaving(true), 15_000); return () => clearTimeout(t) }, [])
  return (
    <div className={cx('field-note', leaving && 'leaving')} role="alert" onAnimationEnd={() => { if (leaving) onGone() }}>
      <div><p><Icon name="warn" size={17} /><span>{text}</span><IconButton icon="close" size={16} label="Close" onClick={() => { setLeaving(true); onClose() }} /></p></div>
    </div>
  )
}

export function Composer({ server, room, name, reply, onReplied }: { server: string; room: number; name: string; reply?: Message | null; onReplied?: () => void }) {
  const live = useLive(server)
  const { text, media } = useStore((s) => writingIn(s, server, room))
  const files = useStore((s) => s.sending).filter((s) => s.state === 'added' && s.server === server && s.postTo === room)
  const [picking, setPicking] = useState(false)
  const typed = useRef(0)
  const box = useRef<HTMLTextAreaElement>(null)
  useEffect(() => { if (reply) box.current?.focus() }, [reply])
  const [caret, setCaret] = useState<number | null>(null)
  const [pick, setPick] = useState(0)
  /** Where an "@" is that nobody is wanted for. */
  const [not, setNot] = useState<number | null>(null)
  const listId = useId()
  const at = caret === null ? null : asked(text, caret)
  const who = at && at.from !== not ? fitting(live.people, at.name, live.me?.id) : NOBODY
  const picked = Math.min(pick, who.length - 1)
  useEffect(() => setPick(0), [at?.from, at?.name])
  useEffect(() => { if (!at) setNot(null) }, [!at])
  // After the name that was put in, which is only there once it shows.
  const goTo = useRef<number | null>(null)
  useLayoutEffect(() => {
    if (goTo.current === null) return
    box.current?.setSelectionRange(goTo.current, goTo.current)
    goTo.current = null
  }, [text])
  const mention = (p: Person) => {
    if (!at) return
    const rest = text.slice(at.from + 1 + at.name.length)
    const put = `@${p.username}${rest.startsWith(' ') ? '' : ' '}`
    goTo.current = at.from + put.length + (rest.startsWith(' ') ? 1 : 0)
    setCaret(goTo.current)
    write(server, room, () => ({ text: text.slice(0, at.from) + put + rest }))
    box.current?.focus()
  }
  // Something was put with it: what there is to say about that comes next.
  const count = media.length + files.length
  useEffect(() => { if (count) box.current?.focus() }, [count])
  const held = cantWrite(live.me)
  const wrong = useStore((s) => (s.fieldNote?.at === `${server}/${room}` ? s.fieldNote : null))
  useLayoutEffect(() => (held ? undefined : showField(server, room)), [server, room, !held])
  useEffect(() => {
    if (held) return
    const paste = (e: ClipboardEvent) => {
      const file = e.clipboardData?.files[0]
      // Cells of a spreadsheet, say, come as words and also as a picture of them: the words are meant.
      if (!file || e.clipboardData?.getData('text/plain') || document.querySelector('dialog[open]')) return
      // Another box that is being written in, such as an edit, isn't for files.
      if (e.target !== box.current && (e.target as Element).closest?.('input, textarea')) return
      e.preventDefault()
      void pasted(server, room, file)
    }
    window.addEventListener('paste', paste)
    return () => window.removeEventListener('paste', paste)
  }, [server, room, !held])
  const empty = !text.trim() && !count
  const send = () => {
    if (empty) return
    void sendWritten(server, room, reply?.id)
    onReplied?.()
  }
  if (held) return <div className="composer held">{held}</div>
  const upload = () => { setPicking(false); host.pickFiles().then((f) => addFiles(server, f, room), (e) => noteAt(server, room, failure(e).text)) }
  return (
    <>
    <PostFiles server={server} room={room} name={name} />
    {wrong && <FieldNote key={wrong.key} text={wrong.text} onGone={() => closeFieldNote(wrong.key)} onClose={() => box.current?.focus()} />}
    <div className="composer">
      {who.length > 0 && (
        <ul id={listId} className="mentioning" role="listbox" aria-label="People to mention" onMouseDown={(e) => e.preventDefault()}>
          {who.map((p, i) => (
            <li key={p.id} id={`${listId}-${i}`} role="option" aria-selected={i === picked} onMouseMove={() => setPick(i)} onClick={() => mention(p)}>
              <Avatar server={server} who={p} size={26} dot={p.online && (p.away ? 'away' : 'online')} /><b>{p.name}</b><small>@{p.username}</small>
            </li>
          ))}
        </ul>
      )}
      {reply && <p className="replying"><Icon name="reply" size={14} />Replying to <b>{reply.name}</b><IconButton icon="close" size={14} label="Don't reply" onClick={onReplied} /></p>}
      {count > 0 && (
        <ul className="with">
          {media.map((m) => <li key={`${m.type}/${m.id}`}><MediaCard server={server} media={m} compact /><IconButton icon="close" label="Take off" onClick={() => write(server, room, (now) => ({ media: now.media.filter((x) => x !== m) }))} /></li>)}
          {files.map((s) => <li key={s.key}><Waiting s={s} /><IconButton icon="close" label={`Take off ${s.details.title || s.name}`} onClick={() => dropUpload(s.key)} /></li>)}
        </ul>
      )}
      <div className="write">
        <IconButton icon="plus" label="Add a clip or image" onClick={() => setPicking(true)} />
        <textarea ref={box} rows={1} aria-label={`Message ${name}`} placeholder={`Message ${name}`} maxLength={2000} value={text}
          role="combobox" aria-autocomplete="list" aria-expanded={who.length > 0} aria-controls={who.length ? listId : undefined} aria-activedescendant={who.length ? `${listId}-${picked}` : undefined}
          onSelect={(e) => setCaret(e.currentTarget.selectionStart === e.currentTarget.selectionEnd ? e.currentTarget.selectionStart : null)}
          onBlur={() => setCaret(null)}
          onChange={(e) => {
            const text = e.target.value
            setCaret(e.target.selectionStart)
            write(server, room, () => ({ text }))
            if (Date.now() - typed.current > 3000) { typed.current = Date.now(); void tell(server, { type: 'typing', room }) }
          }}
          onKeyDown={(e) => {
            if (who.length && !e.nativeEvent.isComposing) {
              const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
              if (step) { e.preventDefault(); return setPick((picked + step + who.length) % who.length) }
              if (e.key === 'Escape') { e.preventDefault(); return setNot(at!.from) }
              // A name that is written out already needs no picking.
              const whole = picked === 0 && who[0].username.toLowerCase() === at!.name.toLowerCase()
              if ((e.key === 'Tab' && !e.shiftKey) || (e.key === 'Enter' && !e.shiftKey && !whole)) { e.preventDefault(); return mention(who[picked]) }
            }
            if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); send() }
            if (e.key === 'Escape') onReplied?.()
          }} />
        <FormatBar box={box} />
        <IconButton icon="send" label="Send" className="go" disabled={empty || live.status !== 'online'} onClick={send} />
      </div>
      {picking && <ClipPicker server={server} name={name} onUpload={can(live.me, 'upload') ? upload : undefined} onRecording={can(live.me, 'upload') ? (r) => { setPicking(false); void addRecording(server, room, r.id, r.title, !!captured().settings?.private) } : undefined} onClose={() => setPicking(false)} onPick={(m) => { attach(server, room, m); setPicking(false); box.current?.focus() }} />}
    </div>
    </>
  )
}

function Typing({ server, room }: { server: string; room: number }) {
  const live = useLive(server)
  const [, tick] = useState(0)
  useEffect(() => { const t = setInterval(() => tick((n) => n + 1), 1500); return () => clearInterval(t) }, [])
  const names = Object.entries(live.typing[room] ?? {}).filter(([, at]) => Date.now() - at < 5000).flatMap(([id]) => live.people.find((p) => p.id === +id)?.name ?? [])
  return <p className="typing" aria-live="polite">{typingLine(names)}</p>
}

export function TextRoom({ server, room: id }: { server: string; room: number }) {
  const live = useLive(server)
  const [reply, setReply] = useState<Message | null>(null)
  const [people, setPeople] = useState(true)
  const [editing, setEditing] = useState(false)
  const [shown, show] = useShown(server, id)
  const room = live.rooms.find((r) => r.id === id)
  if (!room) return <main className="page">{live.status === 'connecting' ? <Loading /> : roomTrouble(live) ? <Empty icon="warn" title="Rooms can't connect" /> : <Empty icon="hash" title="That room is gone" />}</main>
  return (
    <>
      <main className="page chat">
        <header className="page-head">
          <Icon name="hash" /><h1>{room.name}</h1><p>{room.topic}</p>
          {can(live.me, 'manage_rooms') && <IconButton icon="gear" label="Room settings" onClick={() => setEditing(true)} />}
          <PinsButton server={server} room={id} name={`#${room.name}`} onShow={show} />
          <IconButton icon="people" label={people ? 'Hide people' : 'Show people'} className={cx(people && 'blue')} onClick={() => setPeople(!people)} />
        </header>
        <MessageList server={server} room={id} onReply={setReply} shown={shown} onShow={show} />
        <Typing server={server} room={id} />
        <Composer server={server} room={id} name={`#${room.name}`} reply={reply} onReplied={() => setReply(null)} />
      </main>
      {people && <People server={server} />}
      {editing && <RoomDialog server={server} room={room} kind="text" onClose={() => setEditing(false)} />}
    </>
  )
}
