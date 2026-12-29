// The screen someone shares, with what goes over it.
import { useEffect, useRef } from 'react'
import { useAwake, useFull } from './awake'
import { VOICE } from './bridge'
import { Icon } from './icons'
import { useLive } from './store'
import { cx, IconButton } from './ui'
import { setFrame, setWatchVolume, useVoice } from './voice'
import { Controls } from './VoiceRoom'

export const toggleFull = () => window.dispatchEvent(new Event('stage-full'))

/** The voice frame stays for as long as the app does: taking it out would end the call. It is
 *  laid over the place a watched screen goes, and out of sight otherwise. */
export function Stage() {
  const stage = useRef<HTMLDivElement>(null)
  const frame = useRef<HTMLIFrameElement>(null)
  const v = useVoice()
  const { watching } = v
  const live = useLive(v.server)
  const { awake, wake, on } = useAwake()
  const { full, toggle } = useFull(stage)
  const own = !!watching && watching.user === live.me?.id
  useEffect(() => { setFrame(frame.current); return () => setFrame(null) }, [])
  useEffect(() => { window.addEventListener('stage-full', toggle); return () => window.removeEventListener('stage-full', toggle) }, [])
  useEffect(() => { if (full) wake() }, [full])
  useEffect(() => { if (!watching && full) void document.exitFullscreen().catch(() => {}) }, [watching, full])
  useEffect(() => {
    let last = ''
    let id = 0
    const place = () => {
      const s = stage.current
      const spot = document.getElementById('watch-spot')
      const r = spot && (document.fullscreenElement === s || !document.querySelector('dialog[open]')) ? spot.getBoundingClientRect() : null
      const next = r ? `${r.left}px ${r.top}px ${r.width}px ${r.height}px` : ''
      if (s && next !== last) {
        last = next
        s.classList.toggle('shown', !!r)
        Object.assign(s.style, r ? { left: `${r.left}px`, top: `${r.top}px`, width: `${r.width}px`, height: `${r.height}px` } : { left: '', top: '', width: '', height: '' })
      }
      id = requestAnimationFrame(place)
    }
    if (watching) place()
    return () => { cancelAnimationFrame(id); stage.current?.classList.remove('shown'); stage.current?.removeAttribute('style') }
  }, [watching])
  const name = live.people.find((p) => p.id === watching?.user)?.name ?? 'Someone'
  return (
    <div id="stage" ref={stage}>
      <iframe ref={frame} id="voice-frame" title="Shared screen" src={`${VOICE}/index.html`} allow="microphone; autoplay; speaker-selection" />
      {watching && (
        <div className={cx('over', full && 'full', full && !awake && 'asleep')} {...on} onDoubleClick={(e) => { if (!(e.target as Element).closest('.stay')) toggle() }}>
          {full && <p className="whose"><b>{own ? 'Your stream' : `${name} is sharing`}</b></p>}
          {!own && (
            <label className="sound-pill stay"><Icon name="speaker" /><span>Shared sound</span>
              <input type="range" min={0} max={1} step={0.05} value={v.watchVolume} onChange={(e) => setWatchVolume(+e.target.value)} /></label>
          )}
          {full && v.server && <div className="stay"><Controls server={v.server} over /></div>}
          {full && <IconButton icon="unfull" label="Leave full screen" className="leave-full stay" size={22} onClick={toggle} />}
        </div>
      )}
    </div>
  )
}
