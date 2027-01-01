// The voice frame. It alone talks to a server's voice (LiveKit), and to others' apps directly
// (direct.ts): it plays everyone, sends the microphone, and shows a shared screen. It is a page of its own on an address of its own, so
// what a server sends into it can't reach the app's commands, and it holds nothing but a pass
// into one room that is good for two minutes.
import './freeze'
import {
  createLocalAudioTrack, DisconnectReason, type LocalAudioTrack, type Participant, type RemoteParticipant, type RemoteTrack,
  type RemoteTrackPublication, Room, RoomEvent, Track,
} from 'livekit-client'
import './voice.css'
import { Mesh, Screen } from './direct'
import { type Device, type Ended, type FromVoice, type Hold, LOUDEST, QUIETEST, type Signal, type Sound, type ToVoice } from './messages'
import { type Chain, chain, Filter } from './noise'
import { play, setOwn } from './sounds'
import { speakersOf } from './speakers'

const APP = ['http://tauri.localhost', 'tauri://localhost', ...(import.meta.env.DEV || import.meta.env.MODE === 'bridge' ? ['http://127.0.0.1:5173'] : [])]
const parentOrigin = location.ancestorOrigins?.[0]
const app = APP.find((o) => o === parentOrigin)
const say = (m: FromVoice) => { if (app) parent.postMessage(m, app) }

const screen = document.getElementById('screen') as HTMLVideoElement
const VOICE = /^u([1-9]\d*)$/
const SHARE = /^u([1-9]\d*)-share$/
const uid = (p: Participant, shape = VOICE) => Number(shape.exec(p.identity)?.[1] ?? 0)

/** Being in voice: over the server, directly, or both. */
type Call = { room: Room | null; mesh: Mesh | null; mic: LocalAudioTrack | null }
let call: Call | null = null
let watching: { user: number; room?: Room; screen?: Screen; sound?: HTMLAudioElement } | null = null
let sound: Sound = { echo: true, noise: true, gain: true, hold: 'auto' }
let speakers = speakersOf([])
let muted = false
let deaf = false
let volumes: Record<number, number> = {}
let watchVolume = 1

const why = (reason?: DisconnectReason): Ended =>
  reason === DisconnectReason.PARTICIPANT_REMOVED || reason === DisconnectReason.ROOM_DELETED ? 'removed'
    : reason === DisconnectReason.DUPLICATE_IDENTITY ? 'elsewhere' : 'lost'

/** Whether RNNoise runs here. Until it is known not to, it is what takes noise out. */
let cleans = true
const capture = () => ({
  deviceId: sound.mic || undefined, echoCancellation: sound.echo, noiseSuppression: sound.noise && !cleans, autoGainControl: sound.gain,
  // On by default, and it takes noise out whatever the line above says.
  voiceIsolation: false,
})

/** `mixed` for sound that can be made louder than it comes in, which an audio element can't. */
function newRoom(mixed: boolean) {
  return new Room({
    adaptiveStream: false, dynacast: false, disconnectOnPageLeave: true, webAudioMix: mixed,
    audioCaptureDefaults: capture(),
    audioOutput: speakers.ask(sound.speaker) ? { deviceId: speakers.ask(sound.speaker) } : undefined,
    // Silence isn't sent, and each packet carries the one before in case it gets lost.
    publishDefaults: { dtx: true, red: true, audioPreset: { maxBitrate: 48_000 } },
  })
}

// ---- voice ------------------------------------------------------------------------------

/** Everyone's voice, and nothing of the screens people share: those are for who watches. */
function hear(room: Room) {
  room.on(RoomEvent.TrackPublished, (pub, p) => take(pub, p))
  room.on(RoomEvent.TrackSubscribed, (track: RemoteTrack, _pub, p) => {
    if (track.kind !== Track.Kind.Audio) return
    track.attach()
    p.setVolume(loud(uid(p)))
  })
  room.on(RoomEvent.TrackUnsubscribed, (track: RemoteTrack) => track.detach().forEach((e) => e.remove()))
  takeAll()
}

/** From the server, unless it comes directly. */
function take(pub: RemoteTrackPublication, p: RemoteParticipant) {
  const want = !!uid(p) && pub.source === Track.Source.Microphone && !call?.mesh?.has(uid(p))
  if (pub.isDesired !== want) pub.setSubscribed(want)
}
function takeAll() {
  for (const p of call?.room?.remoteParticipants.values() ?? []) for (const pub of p.trackPublications.values()) take(pub as RemoteTrackPublication, p)
}

/** Puts the microphone through RNNoise, or not, and the gate, as the settings say. */
async function filter(mic: LocalAudioTrack): Promise<void> {
  const on = sound.noise && cleans
  if ((mic.getProcessor() as Filter | undefined)?.cleans !== on) {
    try {
      await mic.setProcessor(new Filter(on, sound.hold))
    } catch (e) {
      if (!on) return console.warn('voice: nothing is held back, as the gate can\'t run:', e)
      console.warn('voice: the browser takes the noise out, as RNNoise can\'t:', e)
      cleans = false
      await mic.restartTrack(capture())
      return filter(mic)
    }
  }
  // Which may have changed meanwhile.
  hold(mic, sound.hold)
}

const hold = (mic: LocalAudioTrack | undefined, h: Hold) => (mic?.getProcessor() as Filter | undefined)?.hold(h)

async function openMic(mine: Call) {
  try {
    const mic = await createLocalAudioTrack(capture())
    // What it goes through brings its own, but LiveKit wants there to be one.
    if (ears) await mic.setAudioContext(ears.context)
    await filter(mic)
    if (call !== mine) return mic.stop()
    if (muted) await mic.mute()
    mine.mic?.stop()
    mine.mic = mic
    await mine.room?.localParticipant.publishTrack(mic)
    // Changed while it was being opened.
    if (muted !== mic.isMuted) await setMuted(muted)
    say({ is: 'mic', ok: true })
  } catch (e) {
    const name = (e as Error)?.name
    say({ is: 'mic', ok: false, why: name === 'NotAllowedError' ? 'blocked' : name === 'NotReadableError' ? 'busy' : 'none' })
  }
}

async function join(m: Extract<ToVoice, { do: 'join' }>) {
  await leave()
  ;({ sound, muted, deaf, volumes } = m)
  const { direct, url, token } = m
  const room = url && token ? newRoom(true) : null
  const mesh = direct ? new Mesh(direct.me, direct.stun, (to, data) => say({ is: 'signal', to, data }), loud, meshChanged) : null
  const mine: Call = call = { room, mesh, mic: null }
  const current = () => call === mine
  if (room) {
    room.on(RoomEvent.Reconnecting, () => current() && say({ is: 'voice', state: 'reconnecting' }))
    room.on(RoomEvent.Reconnected, () => current() && say({ is: 'voice', state: 'connected' }))
    room.on(RoomEvent.Disconnected, (reason) => {
      if (!current()) return
      void leave()
      say({ is: 'voice', state: 'ended', why: why(reason) })
    })
    try {
      await room.connect(url!, token!, { autoSubscribe: false })
    } catch {
      if (current()) {
        void leave()
        say({ is: 'voice', state: 'ended', why: 'failed' })
      }
      return
    }
    if (!current()) return void room.disconnect()
    hear(room)
  }
  const on = speakers.ask(sound.speaker)
  if (on) {
    await room?.switchActiveDevice('audiooutput', on).catch(() => {})
    await mesh?.setSpeaker(on)
  }
  if (!current()) return
  startEars()
  say({ is: 'voice', state: 'connected' })
  mesh?.people(direct!.people)
  await openMic(mine)
}

async function leave() {
  const old = call
  call = null
  apart = ''
  unwatch()
  old?.mesh?.close()
  await old?.room?.disconnect()
  old?.mic?.stop()
}

async function setMuted(on: boolean) {
  muted = on
  if (call?.mic) await (on ? call.mic.mute() : call.mic.unmute())
  else if (call && !on) await openMic(call)
}

const loud = (user: number) => (deaf ? 0 : volumes[user] ?? 1)
function setVolumes() {
  for (const p of call?.room?.remoteParticipants.values() ?? []) if (uid(p)) p.setVolume(loud(uid(p)))
  call?.mesh?.setVolumes()
}

let apart = ''
function meshChanged() {
  takeAll()
  if (!call?.mesh || call.room) return
  const users = call.mesh.apart()
  if (users.join() !== apart) say({ is: 'apart', users })
  apart = users.join()
}

// ---- who is talking -----------------------------------------------------------------------

/** How loud it is now, in decibels: 0 is the most there can be, and silence is about -120. */
function loudness(meter: AnalyserNode) {
  const wave = new Float32Array(meter.fftSize)
  meter.getFloatTimeDomainData(wave)
  return 20 * Math.log10(Math.sqrt(wave.reduce((sum, v) => sum + v * v, 0) / wave.length) + 1e-6)
}

function meterOf(context: AudioContext, stream: MediaStream) {
  const meter = context.createAnalyser()
  meter.fftSize = 2048
  const source = context.createMediaStreamSource(stream)
  source.connect(meter)
  return { meter, source }
}

/** Talking starts at the first of these, and lasts while it is above the second. */
const STARTS = -45
const LASTS = -52
/** So that the gaps between words don't flicker. */
const HOLD = 300

type Ear = ReturnType<typeof meterOf> & { track: MediaStreamTrack; until: number }
let ears: { context: AudioContext; by: Map<number, Ear>; timer: number; told: string } | null = null

/** Measured here, from the sound itself: the server says who talks too, but most of a second late. */
function startEars() {
  stopEars()
  ears = { context: new AudioContext(), by: new Map(), timer: window.setInterval(listenIn, 40), told: '' }
}

function stopEars() {
  if (!ears) return
  clearInterval(ears.timer)
  void ears.context.close()
  ears = null
}

function listenIn() {
  if (!ears) return
  if (!call) return stopEars()
  const { room, mesh, mic } = call
  const mine = mesh?.me
  // It is another track after a change of the microphone or of what it goes through.
  mesh?.setMic(mic?.mediaStreamTrack ?? null)
  const { context, by } = ears
  const now = performance.now()
  const tracks = new Map<number, MediaStreamTrack>()
  if (mic && !mic.isMuted && (mine || room)) tracks.set(mine || uid(room!.localParticipant), mic.mediaStreamTrack)
  for (const p of room?.remoteParticipants.values() ?? []) {
    const mic = p.getTrackPublication(Track.Source.Microphone)
    if (uid(p) && mic?.track && !mic.isMuted) tracks.set(uid(p), mic.track.mediaStreamTrack)
  }
  for (const [user, track] of mesh?.tracks() ?? []) tracks.set(user, track)
  // A track is another one after the microphone changes, or a connection is made anew.
  for (const [user, ear] of by) {
    if (tracks.get(user) === ear.track) continue
    ear.source.disconnect()
    by.delete(user)
  }
  for (const [user, track] of tracks) {
    let ear = by.get(user)
    if (!ear) by.set(user, ear = { ...meterOf(context, new MediaStream([track])), track, until: 0 })
    if (loudness(ear.meter) > (ear.until > now ? LASTS : STARTS)) ear.until = now + HOLD
  }
  const users = [...by].filter(([, ear]) => ear.until > now).map(([user]) => user)
  if (users.join() === ears.told) return
  ears.told = users.join()
  say({ is: 'speaking', users })
}

// ---- watching -----------------------------------------------------------------------------

/** How long a screen may take to come to the server again. */
const COMES_BACK = 12000

async function watch(m: Extract<ToVoice, { do: 'watch' }>) {
  unwatch()
  watchVolume = m.volume
  const mine: NonNullable<typeof watching> = { user: m.user }
  watching = mine
  const current = () => watching === mine
  const tell = (state: 'waiting' | 'playing' | 'reconnecting') => {
    if (current()) say({ is: 'watch', state, user: m.user, width: screen.videoWidth || undefined, height: screen.videoHeight || undefined })
  }
  const end = (reason: Ended | 'over' | 'direct') => {
    if (!current()) return
    unwatch()
    say({ is: 'watch', state: 'ended', user: m.user, why: reason })
  }
  screen.onplaying = screen.onresize = () => tell('playing')
  tell('waiting')
  if ('stun' in m) {
    mine.screen = new Screen(m.user, m.stun, (data) => say({ is: 'signal', to: m.user, data }), {
      track: (track) => {
        const stream = new MediaStream([track])
        if (track.kind === 'video') return void (screen.srcObject = stream)
        const sound = mine.sound = new Audio()
        sound.srcObject = stream
        setWatchVolume()
        void watchSpeaker()
        void sound.play().catch(() => {})
      },
      state: tell,
      failed: () => end('direct'),
    })
    return
  }
  const room = mine.room = newRoom(false)
  const take = (pub: RemoteTrackPublication, p: RemoteParticipant) => { if (uid(p, SHARE) === m.user) pub.setSubscribed(true) }
  room.on(RoomEvent.TrackPublished, take)
  room.on(RoomEvent.TrackSubscribed, (track) => {
    clearTimeout(gone)
    if (track.kind === Track.Kind.Video) track.attach(screen)
    else {
      track.attach()
      setWatchVolume()
    }
  })
  room.on(RoomEvent.TrackUnsubscribed, (track) => track.detach().forEach((e) => { if (e !== screen) e.remove() }))
  let gone = 0
  room.on(RoomEvent.ParticipantDisconnected, (p) => {
    if (uid(p, SHARE) !== m.user) return
    if (!m.again) return end('over')
    tell('reconnecting')
    clearTimeout(gone)
    gone = window.setTimeout(() => end('over'), COMES_BACK)
  })
  room.on(RoomEvent.Reconnecting, () => tell('reconnecting'))
  room.on(RoomEvent.Reconnected, () => tell('playing'))
  room.on(RoomEvent.Disconnected, (reason) => end(why(reason)))
  try {
    await room.connect(m.url, m.token, { autoSubscribe: false })
  } catch {
    return end('failed')
  }
  if (!current()) return void room.disconnect()
  for (const p of room.remoteParticipants.values()) for (const pub of p.trackPublications.values()) take(pub as RemoteTrackPublication, p)
}

function setWatchVolume() {
  for (const p of watching?.room?.remoteParticipants.values() ?? []) if (uid(p, SHARE)) p.setVolume(deaf ? 0 : watchVolume)
  if (watching?.sound) watching.sound.volume = deaf ? 0 : watchVolume
}

const watchSpeaker = async () => { await watching?.sound?.setSinkId?.(speakers.ask(sound.speaker)).catch(() => {}) }

function unwatch() {
  const old = watching
  watching = null
  screen.onplaying = screen.onresize = null
  void old?.room?.disconnect()
  old?.screen?.close()
  if (old?.sound) old.sound.srcObject = null
  screen.srcObject = null
}

// ---- how the line is ----------------------------------------------------------------------

/** How long a word takes to the server and back, and whether it goes the good way (UDP). */
async function line() {
  if (call?.mesh && !call.room) return say({ is: 'line', ms: await call.mesh.delay(), over: null })
  const pc = (call?.room as unknown as { engine?: { pcManager?: { publisher?: { getStats(): Promise<RTCStatsReport> } } } })?.engine?.pcManager?.publisher
  if (!pc) return
  const stats = await pc.getStats().catch(() => null)
  stats?.forEach((s) => {
    if (s.type !== 'candidate-pair' || s.state !== 'succeeded' || !s.nominated) return
    const local = stats.get(s.localCandidateId)
    say({ is: 'line', ms: s.currentRoundTripTime == null ? null : Math.round(s.currentRoundTripTime * 1000), over: local?.protocol ?? null })
  })
}
setInterval(line, 3000)

// ---- devices --------------------------------------------------------------------------------

let test: { stream: MediaStream; context: AudioContext; timer: number; through: Chain | null } | null = null
/** Which test is the latest: one that was stopped while the microphone opened doesn't start. */
let testing = 0

async function devices() {
  const all = await navigator.mediaDevices.enumerateDevices().catch(() => [])
  const of = (kind: MediaDeviceKind): Device[] =>
    all.filter((d) => d.kind === kind && d.deviceId && d.deviceId !== 'default' && d.deviceId !== 'communications' && d.label)
      .map((d) => ({ id: d.deviceId, name: d.label.replace(/ \([0-9a-f]{4}:[0-9a-f]{4}\)$/, '') }))
  const before = speakers.ask(sound.speaker)
  speakers = speakersOf(all)
  say({ is: 'devices', mics: of('audioinput'), speakers: of('audiooutput'), calls: speakers.calls })
  if (speakers.ask(sound.speaker) !== before) await useSpeakers()
}

async function useSpeakers() {
  const on = speakers.ask(sound.speaker)
  for (const room of [call?.room, watching?.room]) await room?.switchActiveDevice('audiooutput', on || 'default').catch(() => {})
  await watchSpeaker()
  await call?.mesh?.setSpeaker(on)
}

async function startTest(s?: Sound) {
  stopTest()
  const turn = testing
  if (s) sound = s
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: { ...capture(), deviceId: sound.mic ? { ideal: sound.mic } : undefined } })
    let open = true
    const run = (cleans: boolean) => chain(stream.getAudioTracks()[0], cleans, sound.hold, (is) => { open = is }).catch(() => null)
    const through = (sound.noise && cleans ? await run(true) : null) ?? await run(false)
    if (turn !== testing) {
      stream.getTracks().forEach((t) => t.stop())
      return through?.stop()
    }
    const context = through?.context ?? new AudioContext()
    const { meter, source } = meterOf(context, stream)
    // Measured without the noise, as the gate does, and before it holds anything back.
    if (through) {
      source.disconnect()
      through.heard.connect(meter)
      through.hold(sound.hold)
    }
    const timer = window.setInterval(() => say({ is: 'level', value: Math.min(1, Math.max(0, (loudness(meter) - QUIETEST) / (LOUDEST - QUIETEST))), open }), 33)
    test = { stream, context, timer, through }
    // Names of devices are only given to a page that was let at one.
    await devices()
  } catch (e) {
    say({ is: 'mic', ok: false, why: (e as Error)?.name === 'NotAllowedError' ? 'blocked' : 'none' })
  }
}

function stopTest() {
  testing++
  if (!test) return
  clearInterval(test.timer)
  test.stream.getTracks().forEach((t) => t.stop())
  if (test.through) test.through.stop()
  else void test.context.close()
  test = null
}

async function setSound(s: Sound) {
  const before = sound
  sound = s
  test?.through?.hold(s.hold)
  // Also in the window of a shared screen, whose frame is in no voice.
  if (before.speaker !== s.speaker) await useSpeakers()
  if (!call) return
  const mic = call.mic ?? undefined
  hold(mic, s.hold)
  if (before.mic !== s.mic || before.echo !== s.echo || before.noise !== s.noise || before.gain !== s.gain) {
    if (!mic) return openMic(call)
    try {
      await mic.restartTrack(capture())
      await filter(mic)
    } catch {
      say({ is: 'mic', ok: false, why: 'none' })
    }
  }
}

// ---- messages -------------------------------------------------------------------------------

function signal(from: number, data: Signal) {
  if (typeof data?.kind !== 'string' || typeof data.sid !== 'string') return
  if (watching?.user === from) watching.screen?.signal(data)
  void call?.mesh?.signal(from, data)
}

async function handle(m: ToVoice) {
  switch (m.do) {
    case 'join': return join(m)
    case 'leave': return leave()
    case 'mute': return setMuted(m.on)
    case 'deafen': deaf = m.on; setVolumes(); setWatchVolume(); return
    case 'volume': volumes[m.user] = Math.min(2, Math.max(0, m.value)); return setVolumes()
    case 'sound': return setSound(m.sound)
    case 'watch': return watch(m)
    case 'unwatch': return unwatch()
    case 'watch_over':
      if (watching?.user !== m.user) return
      unwatch()
      return say({ is: 'watch', state: 'ended', user: m.user, why: 'over' })
    case 'people': return call?.mesh?.people(m.users)
    case 'signal': return signal(m.from, m.data)
    case 'watch_volume': watchVolume = Math.min(1, Math.max(0, m.value)); return setWatchVolume()
    case 'devices': return devices()
    case 'play': return play(m.chime, m.volume, speakers.ask(m.speaker))
    case 'own_sound': return say({ is: 'own_sound', chime: m.chime, wrong: await setOwn(m.chime, m.data) })
    case 'test': return m.on ? startTest(m.sound) : stopTest()
  }
}

// On Windows, Tauri puts the way to its commands into every frame. This one's address isn't
// among those they answer to. Should that ever stop being so, there is no voice until it is
// put right.
const tauri = (window as unknown as { __TAURI_INTERNALS__?: { invoke(c: string, a: object): Promise<unknown> } }).__TAURI_INTERNALS__
let safe = true

window.addEventListener('message', (e: MessageEvent<ToVoice>) => {
  if (!safe || !app || e.source !== parent || e.origin !== app || typeof e.data?.do !== 'string') return
  handle(e.data).catch((error) => console.error('voice:', error))
})
navigator.mediaDevices?.addEventListener('devicechange', devices)

tauri?.invoke('call', { what: 'servers', args: {} }).then(() => {
  safe = false
  void leave()
  say({ is: 'unsafe' })
}, () => {})
setTimeout(() => { if (safe) say({ is: 'ready' }) }, tauri ? 300 : 0)
