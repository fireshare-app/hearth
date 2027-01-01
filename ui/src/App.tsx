import { useEffect, useLayoutEffect, useState } from 'react'
import { PrefsScreen, PrefsSidebar, UpdateNote } from './AppSettings'
import { host, listen, MAC } from './bridge'
import { CaptureScreen, CaptureSidebar } from './CapturePages'
import { type CapPage, openCapture } from './capture'
import { Downloads } from './Downloads'
import { DropHint } from './Drop'
import { QuickFind } from './Find'
import { GamePage, Games } from './Games'
import logo from './flame.svg'
import { Icon } from './icons'
import { ImageDetails, Images, VideoDetails, Videos } from './Library'
import { Opening } from './Opening'
import { ready } from './private'
import { Inbox } from './Talks'
import { ProfilePage } from './Profile'
import { SettingsPage } from './Settings'
import { Rail, Sidebar } from './Sidebar'
import { Stage } from './Stage'
import { get, liveOf, openInbox, openRoom, type Page, set, useLive, useStore } from './store'
import { TextRoom } from './TextRoom'
import { cx, IconButton, Loading } from './ui'
import { Unfit } from './Unfit'
import { UploadPage } from './Upload'
import { VoiceRoom } from './VoiceRoom'
import { Viewer } from './Viewer'
import { Welcome } from './Welcome'

function TitleBar({ find, opening }: { find?: () => void; opening: boolean }) {
  return (
    <header className="title-bar" style={MAC ? { paddingLeft: 80 } : undefined} data-tauri-drag-region onDoubleClick={(e) => { if ((e.target as Element).hasAttribute('data-tauri-drag-region')) host.maximize() }}>
      <span className="brand" data-tauri-drag-region><img src={logo} alt="" className={cx(opening && 'away')} data-tauri-drag-region draggable={false} />Hearth</span>
      {find && <button type="button" className="find" onClick={find}><Icon name="search" size={15} />Find a clip, room or person <kbd>Ctrl K</kbd></button>}
      <span className="window-buttons" data-tauri-drag-region>
        {!MAC && <><IconButton icon="minimize" label="Minimize" size={17} onClick={host.minimize} />
        <IconButton icon="maximize" label="Maximize" size={17} onClick={host.maximize} />
        <IconButton icon="close" label="Close" size={17} className="close" onClick={host.close} /></>}
      </span>
    </header>
  )
}

function Screen({ server, page }: { server: string; page: Page }) {
  switch (page.at) {
    case 'text': return <TextRoom key={`${server}/${page.room}`} server={server} room={page.room} />
    case 'voice': return <VoiceRoom key={`${server}/${page.room}`} server={server} room={page.room} />
    case 'videos': return <Videos key={server} server={server} />
    case 'video': return <VideoDetails key={page.id} server={server} id={page.id} details={page.details} />
    case 'images': return <Images key={server} server={server} />
    case 'image': return <ImageDetails key={page.id} server={server} id={page.id} details={page.details} />
    case 'profile': return <ProfilePage key={`${server}/${page.username}`} server={server} username={page.username} first={page.tab} />
    case 'games': return <Games key={server} server={server} />
    case 'game': return <GamePage key={`${server}/${page.id}`} server={server} id={page.id} />
    case 'upload': return <UploadPage key={server} server={server} />
    case 'settings': return <SettingsPage server={server} tab={page.tab} />
    case 'home': return <Home key={server} server={server} />
  }
}

/** The first text room, and that one from then on, wherever it is moved to. */
function Home({ server }: { server: string }) {
  const live = useLive(server)
  const first = live.rooms.find((r) => r.kind === 'text')?.id
  useLayoutEffect(() => { if (first !== undefined && get().page.at === 'home') set({ page: { at: 'text', room: first } }) }, [first])
  if (first !== undefined || live.status === 'connecting') return <main className="page"><Loading /></main>
  return <Videos server={server} />
}

export function App() {
  const started = useStore((s) => s.started)
  const server = useStore((s) => s.servers.find((x) => x.id === s.server))
  const unfit = !!useLive(server?.id ?? null).unfit
  const page = useStore((s) => s.page)
  const adding = useStore((s) => s.adding)
  const capture = useStore((s) => s.capture)
  const prefs = useStore((s) => s.prefs)
  const inbox = useStore((s) => s.inbox)
  const said = useStore((s) => s.note)
  const [finding, setFinding] = useState(false)
  const [opening, setOpening] = useState(() => !document.hidden) // Not when it starts with Windows, beside the clock.

  useEffect(() => {
    let opened = 0 // The same link opened twice is asked about twice.
    const invited = () => void host.takeLink().then((text) => { if (text) set({ adding: { text, key: ++opened } }) })
    invited()
    const off = listen('link', invited)
    const offPage = listen<CapPage>('capture_page', openCapture)
    const offInbox = listen<{ server: string; user: number }>('open_private', ({ server, user }) => { if (ready(server)) openInbox(server, user) })
    const offRoom = listen<{ server: string; room: number; message: number }>('open_room', ({ server, room, message }) => openRoom(server, room, message))
    const key = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); if (get().server && !liveOf(get(), get().server).unfit) setFinding(true) }
    }
    window.addEventListener('keydown', key)
    return () => { off(); offPage(); offInbox(); offRoom(); window.removeEventListener('keydown', key) }
  }, [])

  const welcome = started && (adding || (!prefs && !inbox && (!server || (!server.signed_in && !capture))))
  return (
    <>
      <TitleBar find={server?.signed_in && !welcome && !unfit ? () => setFinding(true) : undefined} opening={opening} />
      <div className="body">
        {started && <Rail />}
        {!started ? <main className="page">{!opening && <Loading />}</main>
          : welcome ? <Welcome key={adding ? `${adding.key ?? ''} ${adding.text}` : server?.id ?? 'first'} text={adding?.text ?? ''} again={adding ? adding.again : server} />
            : prefs ? <><PrefsSidebar tab={prefs} /><PrefsScreen key={prefs} tab={prefs} /></>
              : inbox ? <Inbox server={inbox.server} user={inbox.user} />
              : capture ? <>{capture !== 'edit' && <CaptureSidebar page={capture} />}<CaptureScreen page={capture} /></>
                : unfit ? <Unfit key={server!.id} server={server!} />
                : <><Sidebar server={server!} /><Screen server={server!.id} page={page} /></>}
      </div>
      {opening && <Opening ready={started} onDone={() => setOpening(false)} />}
      <Stage />
      <Viewer />
      <DropHint />
      <div className="corner"><Downloads /><UpdateNote /></div>
      {finding && server && !unfit && <QuickFind server={server.id} onClose={() => setFinding(false)} />}
      <div className="notes" role="status" aria-live="polite">{said && <div key={said.key} className={cx('note', said.bad && 'bad')}><Icon name={said.bad ? 'warn' : 'check'} size={17} />{said.text}</div>}</div>
    </>
  )
}


