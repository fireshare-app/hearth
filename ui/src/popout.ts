// A clip, a picture or someone's shared screen in a window of its own. What it shows is in its
// address, and it can call none of the app's commands.
import '../voice/freeze'
import type { FromVoice, ToVoice } from '../voice/messages'
import { NO_WAY } from '../voice/ways'
import { VOICE } from './bridge'
import { type FromStream, type Stream, STREAMS, type ToStream } from './streams'
import './popout.css'

type Media = { video: boolean; ways: string[]; at: number }
type Shown = { title: string } & (Media | { stream: Stream })
const place = document.getElementById('shown')!
const shown = JSON.parse(decodeURIComponent(location.hash.slice(1))) as Shown
document.title = shown.title

const toggleFull = () => void (document.fullscreenElement ? document.exitFullscreen() : place.requestFullscreen()).catch(() => {})

function showMedia(title: string, { video, ways, at }: Media) {
  const failed = () => { place.textContent = 'This can\'t be shown. Open it in the app again.' }
  let way = 0
  if (video) {
    const v = document.createElement('video')
    Object.assign(v, { controls: true, autoplay: true, disablePictureInPicture: true })
    v.setAttribute('controlsList', 'nodownload noremoteplayback')
    // A copy this PC can play, where it can't play the original.
    v.addEventListener('error', () => { if (++way < ways.length) v.src = ways[way]; else failed() })
    v.addEventListener('loadedmetadata', () => { if (at > 0 && at < v.duration - 1) v.currentTime = at }, { once: true })
    v.src = ways[0]
    place.append(v)
  } else {
    const i = new Image()
    i.addEventListener('error', () => { if (++way < ways.length) i.src = ways[way]; else failed() })
    Object.assign(i, { alt: title, draggable: false, src: ways[0] })
    i.addEventListener('dblclick', toggleFull)
    place.append(i)
  }
}

/** A voice frame of this window's own, which only watches: the call stays in the app's. */
function showStream(title: string, { key, own, volume }: Stream) {
  const make = <K extends keyof HTMLElementTagNameMap>(tag: K, about: object = {}, ...inside: (Node | string)[]) => {
    const e = document.createElement(tag)
    Object.assign(e, about)
    e.append(...inside)
    return e
  }
  const frame = make('iframe', { title, allow: 'microphone; autoplay; speaker-selection' })
  const words = make('span')
  const again = make('button', { type: 'button', textContent: 'Try again' })
  const word = make('p', { id: 'word', role: 'status' }, words, again)
  const slider = make('input', { type: 'range', min: '0', max: '1', step: '0.05', value: String(volume) })
  const full = make('button', { type: 'button', textContent: 'Full screen' })
  const top = make('button', { type: 'button', textContent: 'Keep on top', ariaPressed: 'false' })
  const over = make('div', { id: 'over' }, word, make('div', { id: 'bar' }, ...(own ? [] : [make('label', {}, 'Shared sound', slider)]), top, full))
  place.append(frame, over)

  const tell = (m: ToVoice) => frame.contentWindow?.postMessage(m, VOICE)
  const say = (text: string, retry = false) => {
    words.textContent = text
    again.hidden = !retry
    word.hidden = !text
  }
  const app = new BroadcastChannel(STREAMS)
  let late = 0
  const start = () => {
    say('Connecting…')
    clearTimeout(late)
    late = window.setTimeout(() => say('The app didn\'t answer.', true), 15000)
    app.postMessage({ ask: key } satisfies FromStream)
  }
  app.addEventListener('message', ({ data: m }: MessageEvent<ToStream | FromStream>) => {
    if ('ask' in m || (m.key && m.key !== key)) return
    if ('onTop' in m) return void (top.ariaPressed = String(m.onTop))
    if (m.key) clearTimeout(late)
    if ('wrong' in m) return say(m.wrong, true)
    // The slider here is the one that counts, also when it is tried again.
    m.say.forEach((x) => tell(x.do === 'watch' && !own ? { ...x, volume: +slider.value } : x))
  })
  window.addEventListener('message', (e: MessageEvent<FromVoice>) => {
    if (e.source !== frame.contentWindow || e.origin !== new URL(VOICE).origin && e.origin !== VOICE) return
    const m = e.data
    if (m?.is === 'ready') return start()
    if (m?.is === 'unsafe') return say('This can\'t be shown in this build of the app. Please report this.')
    if (m?.is === 'signal') return app.postMessage({ ask: key, signal: m.data } satisfies FromStream)
    if (m?.is !== 'watch') return
    if (m.state === 'playing' || m.state === 'ended') app.postMessage({ ask: key, direct: m.state === 'playing' } satisfies FromStream)
    // The app knows whether it may come over the server instead.
    if (m.state === 'ended' && m.why === 'direct') return app.postMessage({ ask: key, server: true } satisfies FromStream)
    if (m.state === 'ended') return m.why === 'over' ? say('They stopped sharing.') : say(m.why === 'never' ? NO_WAY : 'The shared screen was cut off.', true)
    say({ waiting: 'Connecting…', reconnecting: 'Reconnecting…', playing: '' }[m.state])
  })
  slider.addEventListener('input', () => tell({ do: 'watch_volume', value: +slider.value }))
  again.addEventListener('click', start)
  top.addEventListener('click', () => app.postMessage({ ask: key, onTop: top.ariaPressed !== 'true' } satisfies FromStream))
  full.addEventListener('click', toggleFull)
  document.addEventListener('fullscreenchange', () => { full.textContent = document.fullscreenElement ? 'Leave full screen' : 'Full screen' })
  over.addEventListener('dblclick', (e) => { if (!(e.target as Element).closest('#bar, button')) toggleFull() })

  // The bar is there while the mouse moves, and gone when it rests.
  let rest = 0
  const wake = () => {
    over.classList.remove('asleep')
    clearTimeout(rest)
    rest = window.setTimeout(() => over.classList.add('asleep'), 2500)
  }
  over.addEventListener('pointermove', (e) => { if (e.movementX || e.movementY) wake() })
  over.addEventListener('pointerdown', wake)
  window.addEventListener('keydown', wake)
  wake()
  say('Connecting…')
  frame.src = `${VOICE}/index.html`
}

if ('stream' in shown) showStream(shown.title, shown.stream)
else showMedia(shown.title, shown)
