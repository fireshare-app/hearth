// The voice frame. It alone talks to a server's voice (LiveKit): it plays everyone, sends the
// microphone, and shows a shared screen. It is a page of its own on an address of its own, so
// what a server sends into it can't reach the app's commands, and it holds nothing but a pass
// into one room that is good for two minutes.
import {
  DisconnectReason, type LocalAudioTrack, type LocalTrackPublication, type Participant, type RemoteParticipant, type RemoteTrack,
  type RemoteTrackPublication, Room, RoomEvent, Track,
} from 'livekit-client'
import './voice.css'
import { type Device, type Ended, type FromVoice, type Hold, LOUDEST, QUIETEST, type Sound, type ToVoice } from './messages'
import { type Chain, chain, Filter } from './noise'
import { play, setOwn } from './sounds'

const APP = ['http://tauri.localhost', 'tauri://localhost', ...(import.meta.env.DEV || import.meta.env.MODE === 'bridge' ? ['http://127.0.0.1:5173'] : [])]
const parentOrigin = location.ancestorOrigins?.[0]
const app = APP.find((o) => o === parentOrigin)
const say = (m: FromVoice) => { if (app) parent.postMessage(m, app) }

const screen = document.getElementById('screen') as HTMLVideoElement
const VOICE = /^u([1-9]\d*)$/
const SHARE = /^u([1-9]\d*)-share$/
const uid = (p: Participant, shape = VOICE) => Number(shape.exec(p.identity)?.[1] ?? 0)

let voice: Room | null = null
let watching: { room: Room; user: number } | null = null
let sound: Sound = { echo: true, noise: true, gain: true, hold: 'auto' }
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
    audioOutput: sound.speaker ? { deviceId: sound.speaker } : undefined,
    // Silence isn't sent, and each packet carries the one before in case it gets lost.
    publishDefaults: { dtx: true, red: true, audioPreset: { maxBitrate: 48_000 } },
  })
}

// ---- voice ------------------------------------------------------------------------------

/** Everyone's voice, and nothing of the screens people share: those are for who watches. */
function hear(room: Room) {
  const take = (pub: RemoteTrackPublication, p: RemoteParticipant) => {
    if (uid(p) && pub.source === Track.Source.Microphone) pub.setSubscribed(true)
  }
  room.on(RoomEvent.TrackPublished, take)
  room.on(RoomEvent.TrackSubscribed, (track: RemoteTrack, _pub, p) => {
    if (track.kind !== Track.Kind.Audio) return
    track.attach()
    p.setVolume(deaf ? 0 : volumes[uid(p)] ?? 1)
  })
  room.on(RoomEvent.TrackUnsubscribed, (track: RemoteTrack) => track.detach().forEach((e) => e.remove()))
  for (const p of room.remoteParticipants.values()) for (const pub of p.trackPublications.values()) take(pub as RemoteTrackPublication, p)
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

async function openMic(room: Room) {
  try {
    const [mic] = await room.localParticipant.createTracks({ audio: capture() }) as LocalAudioTrack[]
    await filter(mic)
    if (voice !== room) return mic.stop()
    if (muted) await mic.mute()
    await room.localParticipant.publishTrack(mic)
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
  const room = newRoom(true)
  voice = room
  const current = () => voice === room
  room.on(RoomEvent.Reconnecting, () => current() && say({ is: 'voice', state: 'reconnecting' }))
  room.on(RoomEvent.Reconnected, () => current() && say({ is: 'voice', state: 'connected' }))
  room.on(RoomEvent.Disconnected, (reason) => {
    if (!current()) return
    voice = null
    unwatch()
    say({ is: 'voice', state: 'ended', why: why(reason) })
  })
  try {
    await room.connect(m.url, m.token, { autoSubscribe: false })
  } catch {
    if (current()) {
      voice = null
      say({ is: 'voice', state: 'ended', why: 'failed' })
    }
    return
  }
  if (!current()) return void room.disconnect()
  hear(room)
  if (sound.speaker) await room.switchActiveDevice('audiooutput', sound.speaker).catch(() => {})
  startEars()
  say({ is: 'voice', state: 'connected' })
  await openMic(room)
}

async function leave() {
  const room = voice
  voice = null
  unwatch()
  await room?.disconnect()
}

async function setMuted(on: boolean) {
  muted = on
  const mic = voice?.localParticipant.getTrackPublication(Track.Source.Microphone) as LocalTrackPublication | undefined
  if (mic) await (on ? mic.mute() : mic.unmute())
  else if (voice && !on) await openMic(voice)
}

function setVolumes() {
  for (const p of voice?.remoteParticipants.values() ?? []) if (uid(p)) p.setVolume(deaf ? 0 : volumes[uid(p)] ?? 1)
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
  if (!voice) return stopEars()
  const { context, by } = ears
  const now = performance.now()
  const tracks = new Map<number, MediaStreamTrack>()
  for (const p of [voice.localParticipant, ...voice.remoteParticipants.values()]) {
    const mic = p.getTrackPublication(Track.Source.Microphone)
    if (uid(p) && mic?.track && !mic.isMuted) tracks.set(uid(p), mic.track.mediaStreamTrack)
  }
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

async function watch(m: Extract<ToVoice, { do: 'watch' }>) {
  unwatch()
  watchVolume = m.volume
  const room = newRoom(false)
  const mine = { room, user: m.user }
  watching = mine
  const current = () => watching === mine
  const tell = (state: 'waiting' | 'playing' | 'reconnecting') => {
    if (current()) say({ is: 'watch', state, user: m.user, width: screen.videoWidth || undefined, height: screen.videoHeight || undefined })
  }
  const end = (reason: Ended | 'over') => {
    if (!current()) return
    unwatch()
    say({ is: 'watch', state: 'ended', user: m.user, why: reason })
  }
  const take = (pub: RemoteTrackPublication, p: RemoteParticipant) => { if (uid(p, SHARE) === m.user) pub.setSubscribed(true) }
  room.on(RoomEvent.TrackPublished, take)
  room.on(RoomEvent.TrackSubscribed, (track) => {
    if (track.kind === Track.Kind.Video) track.attach(screen)
    else {
      track.attach()
      setWatchVolume()
    }
  })
  room.on(RoomEvent.TrackUnsubscribed, (track) => track.detach().forEach((e) => { if (e !== screen) e.remove() }))
  room.on(RoomEvent.ParticipantDisconnected, (p) => { if (uid(p, SHARE) === m.user) end('over') })
  room.on(RoomEvent.Reconnecting, () => tell('reconnecting'))
  room.on(RoomEvent.Reconnected, () => tell('playing'))
  room.on(RoomEvent.Disconnected, (reason) => end(why(reason)))
  screen.onplaying = screen.onresize = () => tell('playing')
  tell('waiting')
  try {
    await room.connect(m.url, m.token, { autoSubscribe: false })
  } catch {
    return end('failed')
  }
  if (!current()) return void room.disconnect()
  for (const p of room.remoteParticipants.values()) for (const pub of p.trackPublications.values()) take(pub as RemoteTrackPublication, p)
}

function setWatchVolume() {
  for (const p of watching?.room.remoteParticipants.values() ?? []) if (uid(p, SHARE)) p.setVolume(deaf ? 0 : watchVolume)
}

function unwatch() {
  const old = watching
  watching = null
  screen.onplaying = screen.onresize = null
  void old?.room.disconnect()
  screen.srcObject = null
}

// ---- how the line is ----------------------------------------------------------------------

/** How long a word takes to the server and back, and whether it goes the good way (UDP). */
async function line() {
  const pc = (voice as unknown as { engine?: { pcManager?: { publisher?: { getStats(): Promise<RTCStatsReport> } } } })?.engine?.pcManager?.publisher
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
  say({ is: 'devices', mics: of('audioinput'), speakers: of('audiooutput') })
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
  if (before.speaker !== s.speaker) {
    for (const room of [voice, watching?.room]) await room?.switchActiveDevice('audiooutput', s.speaker || 'default').catch(() => {})
  }
  if (!voice) return
  const mic = voice.localParticipant.getTrackPublication(Track.Source.Microphone)?.track as LocalAudioTrack | undefined
  hold(mic, s.hold)
  if (before.mic !== s.mic || before.echo !== s.echo || before.noise !== s.noise || before.gain !== s.gain) {
    if (!mic) return openMic(voice)
    try {
      await mic.restartTrack(capture())
      await filter(mic)
    } catch {
      say({ is: 'mic', ok: false, why: 'none' })
    }
  }
}

// ---- messages -------------------------------------------------------------------------------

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
    case 'watch_volume': watchVolume = Math.min(1, Math.max(0, m.value)); return setWatchVolume()
    case 'devices': return devices()
    case 'play': return play(m.chime, m.volume, m.speaker)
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
