import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { host, listen, VOICE } from './bridge'
import { DropHint } from './Drop'
import { QuickFind } from './Find'
import { Icon } from './icons'
import { ImageDetails, Images, VideoDetails, Videos } from './Library'
import logo from './logo.png'
import { ProfilePage } from './Profile'
import { SettingsPage } from './Settings'
import { Rail, Sidebar } from './Sidebar'
import { get, type Page, set, useLive, useStore } from './store'
import { TextRoom } from './TextRoom'
import { cx, IconButton, Loading } from './ui'
import { UploadPage } from './Upload'
import { setFrame, useVoice } from './voice'
import { VoiceRoom } from './VoiceRoom'
import { Welcome } from './Welcome'

function TitleBar({ find }: { find?: () => void }) {
  return (
    <header className="title-bar" data-tauri-drag-region onDoubleClick={(e) => { if ((e.target as Element).hasAttribute('data-tauri-drag-region')) host.maximize() }}>
      <span className="brand" data-tauri-drag-region><img src={logo} alt="" data-tauri-drag-region draggable={false} />Fireshare</span>
      {find && <button type="button" className="find" onClick={find}><Icon name="search" size={15} />Find a clip, room or person <kbd>Ctrl K</kbd></button>}
      <span className="window-buttons" data-tauri-drag-region>
        <IconButton icon="minimize" label="Minimize" size={17} onClick={host.minimize} />
        <IconButton icon="maximize" label="Maximize" size={17} onClick={host.maximize} />
        <IconButton icon="close" label="Close" size={17} className="close" onClick={host.close} />
      </span>
    </header>
  )
}

function Screen({ server, page }: { server: string; page: Page }) {
  switch (page.at) {
    case 'text': return <TextRoom key={`${server}/${page.room}`} server={server} room={page.room} />
    case 'voice': return <VoiceRoom key={`${server}/${page.room}`} server={server} room={page.room} />
    case 'videos': return <Videos key={server} server={server} />
    case 'video': return <VideoDetails key={page.id} server={server} id={page.id} />
    case 'images': return <Images key={server} server={server} />
    case 'image': return <ImageDetails key={page.id} server={server} id={page.id} />
    case 'profile': return <ProfilePage key={`${server}/${page.username}`} server={server} username={page.username} />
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

/** The voice frame stays for as long as the app does: taking it out would end the call. It is
 *  laid over the place a watched screen goes, and out of sight otherwise. */
function VoiceFrame() {
  const ref = useRef<HTMLIFrameElement>(null)
  const { watching } = useVoice()
  useEffect(() => { setFrame(ref.current); return () => setFrame(null) }, [])
  useEffect(() => {
    let last = ''
    let id = 0
    const place = () => {
      const f = ref.current
      const spot = document.getElementById('watch-spot')
      const r = spot && !document.querySelector('dialog[open]') ? spot.getBoundingClientRect() : null
      const next = r ? `${r.left}px ${r.top}px ${r.width}px ${r.height}px` : ''
      if (f && next !== last) {
        last = next
        f.classList.toggle('shown', !!r)
        if (r) Object.assign(f.style, { left: `${r.left}px`, top: `${r.top}px`, width: `${r.width}px`, height: `${r.height}px` })
      }
      id = requestAnimationFrame(place)
    }
    if (watching) place()
    return () => { cancelAnimationFrame(id); ref.current?.classList.remove('shown') }
  }, [watching])
  return <iframe ref={ref} id="voice-frame" title="Shared screen" src={`${VOICE}/index.html`} allow="microphone; autoplay; speaker-selection; fullscreen" />
}

export function App() {
  const started = useStore((s) => s.started)
  const server = useStore((s) => s.servers.find((x) => x.id === s.server))
  const page = useStore((s) => s.page)
  const adding = useStore((s) => s.adding)
  const said = useStore((s) => s.note)
  const [finding, setFinding] = useState(false)

  useEffect(() => {
    let opened = 0 // The same link opened twice is asked about twice.
    const invited = () => void host.takeLink().then((text) => { if (text) set({ adding: { text, key: ++opened } }) })
    invited()
    const off = listen('link', invited)
    const key = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); if (get().server) setFinding(true) }
    }
    window.addEventListener('keydown', key)
    return () => { off(); window.removeEventListener('keydown', key) }
  }, [])

  const welcome = started && (adding || !server || !server.signed_in)
  return (
    <>
      <TitleBar find={server?.signed_in && !welcome ? () => setFinding(true) : undefined} />
      <div className="body">
        {started && server && <Rail />}
        {!started ? <main className="page"><Loading /></main>
          : welcome ? <Welcome key={adding ? `${adding.key ?? ''} ${adding.text}` : server?.id ?? 'first'} text={adding?.text ?? ''} again={adding ? adding.again : server} />
            : <><Sidebar server={server!} /><Screen server={server!.id} page={page} /></>}
      </div>
      <VoiceFrame />
      <DropHint />
      {finding && server && <QuickFind server={server.id} onClose={() => setFinding(false)} />}
      <div className="notes" role="status" aria-live="polite">{said && <div key={said.key} className={cx('note', said.bad && 'bad')}><Icon name={said.bad ? 'warn' : 'check'} size={17} />{said.text}</div>}</div>
    </>
  )
}


