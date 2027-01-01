// The screens of private messages: everyone one has written with, a conversation, and what
// keeps it private.
import { Fragment, type MouseEvent, useEffect, useLayoutEffect, useRef, useState } from 'react'
import './talks.css'
import { failure, host, type Picked } from './bridge'
import { FormatBar } from './FormatBar'
import { Icon } from './icons'
import { MailFile } from './MailFile'
import { act, addTo, canWrite, type Chat, codeWith, fits, keyOf, loadBefore, loadChat, markRead, pastedTo, type Post, send, takeOff, type Talk, usePrivate, waitingPCs, write, type Written } from './private'
import { Foot } from './Sidebar'
import { complain, open, openInbox, useLive, useStore } from './store'
import { Words } from './TextRoom'
import type { Person } from './types'
import { Avatar, Button, bytes, clock, Confirm, ContextMenu, cx, day, Empty, IconButton, Loading, Modal, nameColorOf } from './ui'

type Who = { id: number; name: string; username: string | null; avatar_url: string | null; there?: Person }
/** As they are on the server now, or as they were when they were still there. */
const whoOf = (id: number, people: Person[], talk?: Talk): Who => {
  const there = people.find((p) => p.id === id)
  return there ? { ...there, there } : { id, name: talk?.name ?? 'Someone who left', username: talk?.username ?? null, avatar_url: null }
}
const dotOf = (p?: Person) => !!p?.online && (p.away ? 'away' as const : 'online' as const)
const when = (at: number) => (new Date(at).toDateString() === new Date().toDateString() ? clock(new Date(at).toISOString()) : day(new Date(at).toISOString()))
const plural = (n: number, one: string, more = `${one}s`) => `${n} ${n === 1 ? one : more}`

export function Inbox({ server, user }: { server?: string; user?: number }) {
  const posts = usePrivate((s) => s.posts)
  const here = useStore((s) => s.servers.find((x) => x.id === (server ?? s.server)) ?? s.servers[0])
  const [making, setMaking] = useState(false)
  const [asked, setAsked] = useState('')
  const lives = useStore((s) => s.live)
  const servers = useStore((s) => s.servers)
  const talks = Object.entries(posts).flatMap(([id, post]) => post.people.map((t) => ({ id, t, who: whoOf(t.user, lives[id]?.people ?? [], t) })))
    .filter(({ who }) => who.name.toLowerCase().includes(asked.trim().toLowerCase())).sort((a, b) => b.t.at - a.t.at)
  const begun = server !== undefined && user !== undefined && !posts[server]?.people.some((p) => p.user === user) && !asked
  const row = (id: string, who: Who, t?: Talk) => (
    <button key={`${id}/${who.id}`} type="button" className={cx('talk', id === server && who.id === user && 'here', !!t?.unread && !t.muted && 'strong')} aria-current={(id === server && who.id === user) || undefined} onClick={() => openInbox(id, who.id)}>
      <Avatar server={id} who={who} size={38} dot={dotOf(who.there)} />
      <span><b>{who.name}</b><small>{servers.find((s) => s.id === id)?.name}</small></span>
      {t && <span className="when"><small>{when(t.at)}</small>{t.unread > 0 ? <span className={cx('count', t.muted && 'quiet')} aria-label={`${t.unread} unread`}>{t.unread > 99 ? '99+' : t.unread}</span> : t.trust === 'new' ? <span className="unsure" role="img" aria-label="New PC, not verified"><Icon name="warn" size={15} /></span> : t.muted && <Icon name="bellOff" size={15} />}</span>}
    </button>
  )
  return (
    <>
      <aside className="sidebar inbox" aria-label="Private messages">
        <header><h2>Private messages</h2><IconButton icon="plus" label="New private message" className="blue" onClick={() => setMaking(true)} /></header>
        <div className="inbox-find"><Icon name="search" size={16} /><input type="text" aria-label="Find a conversation" placeholder="Find a conversation" value={asked} onChange={(e) => setAsked(e.target.value)} /></div>
        <div className="scroll">
          {Object.entries(posts).filter(([, p]) => waitingPCs(p).length).map(([id, p]) => <Asks key={id} server={id} post={p} />)}
          {begun && row(server, whoOf(user, lives[server]?.people ?? []))}
          {talks.map(({ id, t, who }) => row(id, who, t))}
          {!talks.length && !begun && <p className="inbox-none">{asked ? 'Nobody by that name.' : 'Nobody yet. Write to someone with the plus above.'}</p>}
        </div>
        {here && <Foot server={here} />}
      </aside>
      {server !== undefined && user !== undefined && posts[server] ? <Conversation key={keyOf(server, user)} server={server} user={user} post={posts[server]} />
        : <main className="page"><Empty icon="lock" title="Just between two people">Private messages are encrypted on your PC. Nobody else can read them, and that includes whoever runs the server.</Empty></main>}
      {making && <NewTalk onClose={() => setMaking(false)} />}
    </>
  )
}

function Asks({ server, post }: { server: string; post: Post }) {
  const name = useStore((s) => s.servers.find((x) => x.id === server)?.name)
  const pcs = waitingPCs(post)
  const newer = pcs.find((p) => post.pcs.indexOf(p) > post.pcs.findIndex((x) => x.here))
  return (
    <button type="button" className="asks-in" onClick={() => open(server, { at: 'settings', tab: 'private' })}><Icon name="warn" size={18} />
      <span><b>{newer ? `${newer.name} wants to be added` : 'This PC isn\'t approved yet'}</b>{newer ? `It's signed in as you on ${name}.` : `Approve it, and your messages on ${name} come here too.`}</span></button>
  )
}

function NewTalk({ onClose }: { onClose: () => void }) {
  const posts = usePrivate((s) => s.posts)
  const lives = useStore((s) => s.live)
  const servers = useStore((s) => s.servers).filter((s) => posts[s.id])
  const [asked, setAsked] = useState('')
  // Who can get them may have changed since.
  useEffect(() => { for (const s of servers) void act('about', s.id) }, [])
  const list = servers.flatMap((s) => (lives[s.id]?.people ?? []).filter((p) => p.id !== posts[s.id].me && `${p.name} ${p.username}`.toLowerCase().includes(asked.trim().toLowerCase())).map((p) => {
    const blocked = posts[s.id].blocked.includes(p.id)
    const able = posts[s.id].able.includes(p.id)
    const says = blocked ? 'You blocked them' : !able ? 'Needs a newer version of Hearth first' : p.online ? (p.away ? 'Away' : 'Online') : 'Offline. It waits until they open Hearth'
    return { s, p, off: blocked || !able, says }
  })).sort((a, b) => +a.off - +b.off || +b.p.online - +a.p.online || a.p.name.localeCompare(b.p.name))
  return (
    <Modal title="New private message" about="Only you and the person you pick can read it. The server passes it on, and can't open it." onClose={onClose}>
      <div className="search"><Icon name="search" size={17} /><input type="text" data-first aria-label="Find a person" placeholder="Find a person" value={asked} onChange={(e) => setAsked(e.target.value)} /></div>
      <div className="whom">
        {list.map(({ s, p, off, says }) => (
          <button key={`${s.id}/${p.id}`} type="button" disabled={off} onClick={() => { onClose(); openInbox(s.id, p.id) }}>
            <Avatar server={s.id} who={p} size={38} dot={dotOf(p)} /><span><b>{p.name}</b><small>{servers.length > 1 && `${s.name}. `}{says}</small></span>{!off && <Icon name="next" size={17} />}
          </button>
        ))}
        {!list.length && <p className="inbox-none">{asked ? 'Nobody by that name.' : 'There\'s nobody else here yet.'}</p>}
      </div>
    </Modal>
  )
}

// ---- a conversation ------------------------------------------------------------------------------

function Conversation({ server, user, post }: { server: string; user: number; post: Post }) {
  const live = useLive(server)
  const talk = post.people.find((p) => p.user === user)
  const who = whoOf(user, live.people, talk)
  const chat = usePrivate((s) => s.chats[keyOf(server, user)])
  const wrong = usePrivate((s) => s.failed[server])
  const [error, setError] = useState<string | null>(null)
  const [details, setDetails] = useState(true)
  const [comparing, setComparing] = useState<{ ed?: string } | null>(null)
  const load = () => { setError(null); loadChat(server, user).catch((e) => setError(failure(e).text)) }
  useEffect(load, [server, user])
  // What it takes to write to them may have changed since the app connected.
  useEffect(() => { if (!post.able.includes(user)) void act('about', server) }, [])
  const room = live.rooms.find((r) => live.voice[r.id]?.some((x) => x.user === user))
  const about = chat?.about
  const trust = about?.trust ?? talk?.trust ?? 'none'
  const blocked = post.blocked.includes(user)
  const able = post.able.includes(user) || trust !== 'none'
  return (
    <>
      <main className="page chat">
        <header className="page-head talk-head">
          <Avatar server={server} who={who} size={34} dot={dotOf(who.there)} />
          <div><h1>{who.name}</h1><small>{!who.there ? 'Not on this server any more' : room ? `In ${room.name}` : who.there.online ? (who.there.away ? 'Away' : 'Online') : 'Offline'}</small></div>
          {trust !== 'none' && <button type="button" className={cx('shielded', trust === 'verified' && 'good', trust === 'new' && 'warn')} title="How this conversation is protected" onClick={() => setComparing({ ed: about?.new[0]?.ed })}>
            <Icon name={trust === 'verified' ? 'shield' : trust === 'new' ? 'warn' : 'lock'} size={16} /><span>{trust === 'verified' ? 'Encrypted and verified' : trust === 'new' ? 'New PC, not verified' : 'Encrypted'}</span></button>}
          <IconButton icon="info" label={details ? 'Hide what this conversation is' : 'About this conversation'} className={cx(details && 'blue')} onClick={() => setDetails(!details)} />
        </header>
        {wrong && <p className="offline" role="alert">{wrong}</p>}
        {!chat ? <div className="messages"><Loading error={error} retry={load} /></div>
          : <Mails server={server} user={user} post={post} chat={chat} who={who} me={live.me} able={able} onCompare={(ed) => setComparing({ ed })} />}
        {!who.there ? <div className="composer held">They're no longer on this server.</div>
          : blocked ? <div className="composer held"><span>You blocked {who.name}.</span><Button look="quiet" onClick={() => void act('block', server, { user, on: false })}>Unblock</Button></div>
            : !able ? <div className="composer held">{who.name} needs a newer version of Hearth before you can write to them.</div>
              : <Writer server={server} user={user} name={who.name} most={post.max_text} largest={post.files?.max ?? 0} pcs={trust === 'new' ? about?.pcs ?? null : null} />}
      </main>
      {details && <Details server={server} post={post} who={who} talk={talk} chat={chat} blocked={blocked} onCompare={(ed) => setComparing({ ed })} />}
      {comparing && <Compare server={server} user={user} name={who.name} ed={comparing.ed} onClose={() => setComparing(null)} />}
    </>
  )
}

function Mails({ server, user, post, chat, who, me, able, onCompare }: { server: string; user: number; post: Post; chat: Chat; who: Who; me: Person | { name: string; username: string; avatar_url: string | null } | null; able: boolean; onCompare: (ed?: string) => void }) {
  const box = useRef<HTMLDivElement>(null)
  const atEnd = useRef(true)
  const top = useRef(0)
  const older = useRef<{ height: number } | null>(null)
  const unread = post.people.find((p) => p.user === user)?.unread ?? 0
  useLayoutEffect(() => {
    const b = box.current!
    if (older.current) {
      b.scrollTop += b.scrollHeight - older.current.height
      older.current = null
    } else if (atEnd.current) b.scrollTop = b.scrollHeight
  }, [chat])
  const some = chat.list.length > 0
  useEffect(() => {
    const o = new ResizeObserver(() => { if (atEnd.current && box.current) box.current.scrollTop = box.current.scrollHeight })
    o.observe(box.current!)
    // A picture has its height only once it is there.
    if (box.current!.firstElementChild) o.observe(box.current!.firstElementChild)
    return () => o.disconnect()
  }, [some])
  useEffect(() => {
    const seen = () => { if (atEnd.current && document.hasFocus() && unread) markRead(server, user) }
    seen()
    window.addEventListener('focus', seen)
    return () => window.removeEventListener('focus', seen)
  }, [unread, chat])
  const scrolled = () => {
    const b = box.current!
    if (b.scrollHeight - b.scrollTop - b.clientHeight < 60) atEnd.current = true
    else if (b.scrollTop < top.current) atEnd.current = false
    top.current = b.scrollTop
    if (atEnd.current && document.hasFocus() && unread) markRead(server, user)
    if (b.scrollTop < 200 && chat.more && !older.current) {
      older.current = { height: b.scrollHeight }
      loadBefore(server, user).catch((e) => { older.current = null; complain(e) })
    }
  }
  const stranger = chat.about?.new[0]
  const lastMine = chat.list.findLast((m) => m.mine && m.here)?.n
  let before: Written | null = null
  return (
    <div className="messages private-list" ref={box} onScroll={scrolled}>
      {!chat.list.length && !stranger ? <First who={who} server={server} days={post.keep_days} able={able} onCompare={() => onCompare()} /> : (
        <div>
          {chat.list.map((m) => {
            const last = before
            before = m
            const newDay = !last || new Date(last.at).toDateString() !== new Date(m.at).toDateString()
            const follows = !newDay && last.is !== 'pc_added' && last.mine === m.mine && last.doubt === m.doubt && m.at - last.at < 5 * 60e3 && !(last.here && ['failed', 'expired'].includes(last.state))
            const by = m.mine ? me : who
            return (
              <Fragment key={m.n}>
                {newDay && <div className="day"><span>{new Date(m.at).toDateString() === new Date().toDateString() ? 'Today' : new Date(m.at).toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' })}</span></div>}
                {m.is === 'pc_added' ? <p className="happened"><Icon name="screen" size={15} />{who.name} added a PC, and approved it from another of theirs</p> : (
                  <article className={cx('message mail', follows && 'follows')}>
                    {!follows && <span className="face"><Avatar server={server} who={by ?? {}} size={40} /></span>}
                    <div className="said">
                      {!follows && <p className="by"><b style={{ color: nameColorOf(by?.username ?? by?.name) }}>{by?.name ?? 'You'}</b> <time>{clock(new Date(m.at).toISOString())}</time></p>}
                      {m.is === 'broken' ? <p className="broken">A message couldn't be opened here. Ask {who.name} to send it again.</p> : m.file ? <MailFile server={server} user={user} m={m} name={who.name} /> : <p className="text selectable"><Words text={m.text ?? ''} /></p>}
                      {m.doubt && !follows && <p className="became bad"><Icon name="warn" size={14} />From the new PC that nobody approved. It may not be {who.name}.</p>}
                      {m.mine && m.here && (m.n === lastMine || ['failed', 'expired'].includes(m.state)) && <Became server={server} user={user} m={m} who={who} days={post.keep_days} />}
                    </div>
                  </article>
                )}
              </Fragment>
            )
          })}
          {stranger && (
            <section className="stranger" aria-label={`${who.name} is signed in on a new PC`}><Icon name="warn" size={22} /><div>
              <h2>{who.name} is signed in on a new PC</h2>
              <p>None of {who.name}'s other PCs approved it. That happens when someone reinstalls Windows, but also when somebody else gets into their account. Ask {who.name} in person or on a call, then compare codes.</p>
              <p>Until you decide, the new PC gets nothing you write here.</p>
              <footer><Button look="main" icon="shield" onClick={() => onCompare(stranger.ed)}>Compare codes</Button><Button onClick={() => void act('leave_out', server, { user, ed: stranger.ed })}>Leave the new PC out</Button></footer>
            </div></section>
          )}
        </div>
      )}
    </div>
  )
}

/** What became of something written here. */
function Became({ server, user, m, who, days }: { server: string; user: number; m: Written; who: Who; days: number }) {
  // A file that was never made ready isn't known here any more, and has to be chosen again.
  const again = (name: string) => <>{!['new', 'removed'].includes(m.file?.is ?? '') && <button type="button" onClick={() => void act('retry', server, { user, id: m.id })}>{name}</button>}<button type="button" onClick={() => void act('drop', server, { user, id: m.id })}>Delete</button></>
  switch (m.state) {
    case 'sending': return m.file ? null : <p className="became" role="status"><Icon name="clock" size={14} />Sending</p>
    case 'sent': return <p className="became" role="status"><Icon name={who.there?.online ? 'check' : 'clock'} size={14} />{who.there?.online ? 'Sent' : `Waiting for ${who.name}. The server keeps it until ${new Date(m.at + days * 864e5).toLocaleDateString(undefined, { month: 'long', day: 'numeric' })}.`}</p>
    case 'delivered': return <p className="became" role="status"><Icon name="check" size={14} />Delivered</p>
    case 'failed': return <p className="became bad" role="status"><Icon name="warn" size={14} />{m.why ?? 'Not sent.'} {again('Try again')}</p>
    case 'expired': return <p className="became bad" role="status"><Icon name="warn" size={14} />{who.name} didn't pick it up in time, so the server deleted it. {again('Send again')}</p>
  }
}

function First({ who, server, days, able, onCompare }: { who: Who; server: string; days: number; able: boolean; onCompare: () => void }) {
  return (
    <div className="first-words">
      <Avatar server={server} who={who} size={84} />
      <h2>Say something to {who.name}</h2>
      <p>This is private, just between you two.</p>
      <ul className="points">
        <li><Icon name="lock" size={20} /><span><b>Nobody else can read it</b><small>It's locked on your PC and opened on theirs. Whoever runs this server can see that you two talk, not what you say.</small></span></li>
        <li><Icon name="clock" size={20} /><span><b>{who.name} doesn't have to be online</b><small>A locked copy waits on the server for up to {plural(days, 'day')}, and is deleted once {who.name} has it.</small></span></li>
        <li><Icon name="screen" size={20} /><span><b>It's kept on your PCs only</b><small>If you sign in on a new PC, older messages and files aren't there.</small></span></li>
      </ul>
      {able && <Button look="quiet" icon="shield" onClick={onCompare}>Compare codes</Button>}
    </div>
  )
}

const NONE: Picked[] = []

function Writer({ server, user, name, most, largest, pcs }: { server: string; user: number; name: string; most: number; largest: number; pcs: number | null }) {
  const text = usePrivate((s) => s.drafts[keyOf(server, user)] ?? '')
  const files = usePrivate((s) => s.files[keyOf(server, user)] ?? NONE)
  const box = useRef<HTMLTextAreaElement>(null)
  useEffect(() => box.current?.focus(), [files.length])
  useEffect(() => {
    const paste = (e: ClipboardEvent) => {
      const file = e.clipboardData?.files[0]
      // Cells of a spreadsheet, say, come as words and also as a picture of them: the words are meant.
      if (!file || e.clipboardData?.getData('text/plain') || document.querySelector('dialog[open]')) return
      if (e.target !== box.current && (e.target as Element).closest?.('input, textarea')) return
      e.preventDefault()
      void pastedTo(server, user, file)
    }
    window.addEventListener('paste', paste)
    return () => window.removeEventListener('paste', paste)
  }, [server, user])
  const empty = !text.trim() && !files.some((f) => fits(server, f))
  const say = () => { if (!empty) void send(server, user) }
  const choose = () => void host.pickFiles(true).then((f) => addTo(server, user, f), complain)
  return (
    <div className="composer">
      {files.length > 0 && (
        <ul className="with">
          {files.map((f) => {
            const good = fits(server, f)
            return (
              <li key={f.file}>
                <div className={cx('file', !good && 'bad')}><Icon name={good ? f.kind ?? 'file' : 'warn'} size={24} />
                  <span><b title={f.name}>{f.name}</b><small>{good ? bytes(f.size) : !f.size ? 'This file is empty.' : !largest ? 'This server takes no files in private messages any more.' : `Too large, at ${bytes(f.size)}. This server takes up to ${Math.floor(largest / 1048576)} MB in a private message.`}</small></span></div>
                <IconButton icon="close" label={`Take off ${f.name}`} onClick={() => takeOff(server, user, f.file)} />
              </li>
            )
          })}
        </ul>
      )}
      {pcs !== null && <p className="goes-to"><Icon name="lock" size={14} />{pcs ? `Goes to the ${pcs === 1 ? 'PC' : `${pcs} PCs`} of ${name}'s you already know` : `Decide about ${name}'s new PC before you write`}</p>}
      <div className="write">
        {largest > 0 && <IconButton icon="plus" label="Add a file" onClick={choose} />}
        <textarea ref={box} rows={1} aria-label={`Message ${name}`} placeholder={`Message ${name}`} maxLength={most} value={text} onChange={(e) => write(server, user, e.target.value)}
          onKeyDown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); say() } }} />
        <FormatBar box={box} />
        <IconButton icon="send" label="Send" className="go" disabled={empty || pcs === 0} onClick={say} />
      </div>
    </div>
  )
}

function Details({ server, post, who, talk, chat, blocked, onCompare }: { server: string; post: Post; who: Who; talk?: Talk; chat?: Chat; blocked: boolean; onCompare: (ed?: string) => void }) {
  const [asking, setAsking] = useState<'delete' | 'block' | null>(null)
  const about = chat?.about
  const mine = post.pcs.filter((p) => p.here || p.trust === 'verified').length
  return (
    <aside className="about-talk" aria-label="About this conversation">
      <header><Avatar server={server} who={who} size={76} dot={dotOf(who.there)} /><h2>{who.name}</h2>{who.username && <small>@{who.username}</small>}
        {who.there && <Button className="small" icon="user" onClick={() => open(server, { at: 'profile', username: who.username! })}>Profile</Button>}</header>
      {about && about.trust !== 'none' && <ul className="facts">
        {about.trust === 'verified' ? <li className="good"><Icon name="shield" size={18} /><span><b>Verified</b><small>{talk?.verified_at ? `You compared codes on ${day(new Date(talk.verified_at).toISOString())}` : 'You compared codes'}</small></span></li>
          : about.trust === 'new' ? <li className="warn"><Icon name="warn" size={18} /><span><b>A new PC, not verified</b><small>Compare codes to be sure it's {who.name}</small><button type="button" onClick={() => onCompare(about.new[0]?.ed)}>Compare codes</button></span></li>
            : <li><Icon name="lock" size={18} /><span><b>Encrypted, not verified</b><small>Compare codes to be sure it's {who.name}</small><button type="button" onClick={() => onCompare()}>Compare codes</button></span></li>}
        <li><Icon name="screen" size={18} /><span><b>On {about.pcs} of {who.name}'s PCs and {mine} of yours</b><small>{about.pcs + mine > 2 ? 'New messages go to each of them' : 'Nowhere else'}</small></span></li>
        {about.left_out.map((p) => <li key={p.ed}><Icon name="block" size={18} /><span><b>A PC you left out</b><small>First seen {day(new Date(p.at).toISOString())}</small><button type="button" onClick={() => onCompare(p.ed)}>Compare codes</button></span></li>)}
        <li><Icon name={about.waiting ? 'clock' : 'check'} size={18} /><span><b>{about.waiting ? `${plural(about.waiting, 'message')} waiting on the server` : 'Nothing waiting on the server'}</b><small>Each message is deleted there once it's delivered</small></span></li>
      </ul>}
      <footer>
        {talk && <button type="button" onClick={() => void act('mute', server, { user: who.id, on: !talk.muted })}><Icon name={talk.muted ? 'bell' : 'bellOff'} size={17} />{talk.muted ? 'Unmute' : 'Mute'}</button>}
        {talk && <button type="button" onClick={() => setAsking('delete')}><Icon name="trash" size={17} />Delete from this PC</button>}
        {who.there && <button type="button" className={cx(!blocked && 'bad')} onClick={() => (blocked ? void act('block', server, { user: who.id, on: false }) : setAsking('block'))}><Icon name="block" size={17} />{blocked ? 'Unblock' : 'Block'} {who.name}</button>}
      </footer>
      {asking === 'delete' && <Confirm title={`Delete everything with ${who.name}?`} text={`It's deleted from this PC and can't be brought back. ${who.name} and your other PCs keep their copies.`} yes="Delete" onClose={() => setAsking(null)} onYes={async () => { if (await act('delete', server, { user: who.id })) openInbox() }} />}
      {asking === 'block' && <BlockDialog server={server} user={who.id} name={who.name} onClose={() => setAsking(null)} />}
    </aside>
  )
}

const BlockDialog = ({ server, user, name, onClose }: { server: string; user: number; name: string; onClose: () => void }) => (
  <Confirm title={`Block ${name}?`} text={`${name} can't send you private messages any more, and isn't told. You still see each other in rooms.`} yes="Block" onClose={onClose} onYes={() => act('block', server, { user, on: true })} />
)

export const Code = ({ code }: { code: string[] | null }) => <div className={cx('code', code?.length === 6 && 'six')} role="img" aria-label={code ? `The code: ${code.join(' ')}` : 'The code is made'}>{code?.map((c, i) => <span key={i}>{c}</span>)}</div>

function Compare({ server, user, name, ed, onClose }: { server: string; user: number; name: string; ed?: string; onClose: () => void }) {
  const [code, setCode] = useState<string[] | null>(null)
  const [differs, setDiffers] = useState(false)
  useEffect(() => { codeWith(server, user, ed).then(setCode, (e) => { complain(e); onClose() }) }, [])
  if (differs) {
    return (
      <Modal title="The codes are different" onClose={onClose}>
        <p className="lead">Look again, and check that both of you have your conversation with each other open. If they really differ, somebody may be reading along, or {name} has another PC that isn't approved yet.</p>
        <p className="aside"><Icon name="info" size={16} /><span>{ed ? 'Until the codes match, the new PC gets nothing you write.' : 'Don\'t write anything here that nobody else may know until the codes match.'}</span></p>
        <footer>{ed && <Button look="danger" onClick={() => { void act('leave_out', server, { user, ed }); onClose() }}>Leave the new PC out</Button>}<Button look="main" onClick={() => setDiffers(false)}>Compare again</Button></footer>
      </Modal>
    )
  }
  return (
    <Modal title={`Compare codes with ${name}`} onClose={onClose}>
      <p className="lead">Call {name} or meet up, and check that the code on their screen is the same as this one. If it is, nobody is reading along, and that includes whoever runs this server.</p>
      <Code code={code} />
      <p className="aside"><Icon name="info" size={16} /><span>Don't send the code in a room on this server. {name} finds theirs in the same place, in their conversation with you.</span></p>
      <footer><Button look="danger" onClick={() => setDiffers(true)}>They're different</Button><Button look="main" disabled={!code} onClick={async () => { if (await act('match', server, { user, ed, code })) onClose() }}>They match</Button></footer>
    </Modal>
  )
}

// ---- from elsewhere in the app ---------------------------------------------------------------------

type Open = { p: Person; x: number; y: number; key: number }
let key = 0
/** What a right click on someone in a list of people offers. */
export function usePeopleMenu(server: string) {
  const [at, setAt] = useState<Open | null>(null)
  const [blocking, setBlocking] = useState<Person | null>(null)
  const post = usePrivate((s) => s.posts[server])

  const item = (icon: string, name: string, on: () => void, bad = false) => <button type="button" role="menuitem" className={cx(bad && 'bad')} onClick={() => { setAt(null); on() }}><Icon name={icon} size={17} />{name}</button>
  const p = at?.p
  return {
    on: (p: Person) => ({ onContextMenu: (e: MouseEvent) => { e.preventDefault(); setAt({ p, x: e.clientX, y: e.clientY, key: ++key }) } }),
    menu: <>
      {at && p && <ContextMenu key={at.key} at={at} label={p.name} onClose={() => setAt((now) => (now === at ? null : now))}>
        {canWrite(server, p.id) && item('lock', 'Private message', () => openInbox(server, p.id))}
        {item('user', 'Profile', () => open(server, { at: 'profile', username: p.username }))}
        {post && post.me !== p.id && <><hr />{post.blocked.includes(p.id) ? item('block', 'Unblock', () => void act('block', server, { user: p.id, on: false })) : item('block', 'Block', () => setBlocking(p), true)}</>}
      </ContextMenu>}
      {blocking && <BlockDialog server={server} user={blocking.id} name={blocking.name} onClose={() => setBlocking(null)} />}
    </>,
  }
}

/** On someone's profile. */
export function WriteTo({ server, username }: { server: string; username: string }) {
  const post = usePrivate((s) => s.posts[server])
  const who = useLive(server).people.find((p) => p.username === username)
  return post && who && who.id !== post.me ? <Button icon="lock" onClick={() => openInbox(server, who.id)}>Private message</Button> : null
}
