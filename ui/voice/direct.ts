// Connections straight to other people's apps, without the server in between: to the app of
// who shares a screen (crates/relay), and to everyone in a room for their voice. The server
// carries one message there and one back for each. All the ways a PC can be reached by are in
// those, so nothing has to follow.
import type { Signal } from './messages'

/** Long enough for a STUN server to answer. What isn't known by then is left out. */
const GATHER = 2000
const servers = (stun: string[]) => stun.map((s) => ({ urls: `stun:${s}` }))
const newId = () => crypto.randomUUID()

/** What to say to the other side, once this side's addresses are in it. */
async function described(pc: RTCPeerConnection, what: RTCSessionDescriptionInit) {
  await pc.setLocalDescription(what)
  if (pc.iceGatheringState !== 'complete') {
    await new Promise<void>((done) => {
      pc.addEventListener('icegatheringstatechange', () => { if (pc.iceGatheringState === 'complete') done() })
      setTimeout(done, GATHER)
    })
  }
  return pc.localDescription?.sdp ?? ''
}

/** How long a word takes there and back, over the way that is used. */
export async function delay(pc: RTCPeerConnection): Promise<number | null> {
  let ms: number | null = null
  ;(await pc.getStats().catch(() => null))?.forEach((s) => {
    if (s.type === 'candidate-pair' && s.nominated && s.state === 'succeeded' && s.currentRoundTripTime != null) ms = Math.round(s.currentRoundTripTime * 1000)
  })
  return ms
}

// ---- watching ------------------------------------------------------------------------------------

/** Who hasn't got through by then watches over the server, or not at all. */
const THROUGH = 8000

type Told = { track: (t: MediaStreamTrack) => void; state: (s: 'playing' | 'reconnecting') => void; failed: (wasOn: boolean) => void }

export class Screen {
  private sid = newId()
  private pc: RTCPeerConnection
  private on = false
  private over = false
  private late: number

  constructor(readonly user: number, stun: string[], private only: boolean, private send: (data: Signal) => void, private told: Told) {
    const pc = this.pc = new RTCPeerConnection({ iceServers: servers(stun), bundlePolicy: 'max-bundle' })
    this.late = window.setTimeout(() => this.fail(), THROUGH)
    pc.ontrack = (e) => { if (!this.over) told.track(e.track) }
    pc.onconnectionstatechange = () => {
      if (this.over) return
      if (pc.connectionState === 'connected') {
        clearTimeout(this.late)
        if (this.on) told.state('playing')
        this.on = true
      } else if (pc.connectionState === 'disconnected') told.state('reconnecting')
      else if (pc.connectionState === 'failed') this.fail()
    }
    void this.begin().catch(() => this.fail())
  }

  private async begin() {
    this.pc.addTransceiver('audio', { direction: 'recvonly' })
    const video = this.pc.addTransceiver('video', { direction: 'recvonly' })
    // What a shared screen is sent as. The rest would only make the message longer.
    const kinds = RTCRtpReceiver.getCapabilities('video')?.codecs.filter((c) => /^video\/rtx$/i.test(c.mimeType) || (/^video\/h264$/i.test(c.mimeType) && c.sdpFmtpLine?.includes('packetization-mode=1')))
    if (kinds?.length) video.setCodecPreferences(kinds)
    const sdp = await described(this.pc, await this.pc.createOffer())
    if (!this.over) this.send({ kind: 'watch', sid: this.sid, sdp, ...(this.only && { only: true }) })
  }

  signal(data: Signal) {
    if (data.sid !== this.sid || this.over) return
    if (data.kind === 'watch-no') this.fail()
    if (data.kind === 'watch-answer' && data.sdp) this.pc.setRemoteDescription({ type: 'answer', sdp: data.sdp }).catch(() => this.fail())
  }

  private fail() {
    if (this.over) return
    this.close()
    this.told.failed(this.on)
  }

  close() {
    if (this.over) return
    this.over = true
    clearTimeout(this.late)
    this.send({ kind: 'watch-end', sid: this.sid })
    this.pc.close()
  }
}

// ---- voice -----------------------------------------------------------------------------------------

const TRY = 12000
/** How long someone may be ahead of the server's word that they are here. */
const NEW = 5000
const PAUSES = [1000, 3000, 8000, 20000]

type Peer = {
  user: number; sid: string; pc: RTCPeerConnection | null; sender: RTCRtpSender | null; on: boolean
  /** How often in a row it didn't work, and what is next: another try, or giving this one up. */
  fails: number; timer: number; offered: number; since: number
  track: MediaStreamTrack | null; source: MediaStreamAudioSourceNode | null; gain: GainNode; element: HTMLAudioElement
}

/** Everyone in a room connected to everyone else. Of two, the one with the lower number offers. */
export class Mesh {
  private peers = new Map<number, Peer>()
  private mic: MediaStreamTrack | null = null
  private context = new AudioContext()
  private over = false
  private users: number[] = []
  private again = 0

  /** `changed` when someone was got through to, or no longer is. */
  constructor(readonly me: number, private stun: string[], private send: (to: number, data: Signal) => void, private volume: (user: number) => number, private changed: () => void) {}

  people(users: number[]) {
    this.users = users
    for (const user of users) if (user !== this.me) this.peer(user)
    for (const p of [...this.peers.values()]) {
      // Their first word can be here before the server says that they are.
      if (users.includes(p.user)) continue
      if (performance.now() - p.since < NEW) {
        clearTimeout(this.again)
        this.again = window.setTimeout(() => { if (!this.over) this.people(this.users) }, NEW)
        continue
      }
      this.drop(p)
      this.peers.delete(p.user)
      p.gain.disconnect()
      this.changed()
    }
  }

  private peer(user: number): Peer {
    const known = this.peers.get(user)
    if (known) return known
    const gain = this.context.createGain()
    gain.connect(this.context.destination)
    const p: Peer = { user, sid: '', pc: null, sender: null, on: false, fails: 0, timer: 0, offered: 0, since: performance.now(), track: null, source: null, gain, element: new Audio() }
    // Chromium gives a stream's sound to the mixer only while an element has the stream too.
    p.element.muted = true
    this.peers.set(user, p)
    this.setVolumes()
    void this.go(p)
    return p
  }

  /** Has them connect: by an offer, or by asking for theirs. */
  private async go(p: Peer) {
    if (this.over) return
    this.drop(p)
    p.timer = window.setTimeout(() => this.failed(p), TRY)
    if (this.me > p.user) return this.send(p.user, { kind: 'voice-again', sid: '' })
    p.offered = performance.now()
    const sid = p.sid = newId()
    const pc = this.connection(p)
    try {
      p.sender = pc.addTransceiver('audio', { direction: 'sendrecv' }).sender
      await this.tune(p)
      const sdp = await described(pc, await pc.createOffer())
      if (p.sid === sid) this.send(p.user, { kind: 'voice-offer', sid, sdp })
    } catch (e) {
      console.warn('voice: no offer:', e)
    }
  }

  private connection(p: Peer) {
    const pc = p.pc = new RTCPeerConnection({ iceServers: servers(this.stun), bundlePolicy: 'max-bundle' })
    pc.ontrack = (e) => {
      if (p.pc !== pc) return
      p.track = e.track
      const stream = new MediaStream([e.track])
      p.element.srcObject = stream
      void p.element.play().catch(() => {})
      p.source?.disconnect()
      p.source = this.context.createMediaStreamSource(stream)
      p.source.connect(p.gain)
    }
    pc.onconnectionstatechange = () => {
      if (p.pc !== pc) return
      if (pc.connectionState === 'connected') {
        clearTimeout(p.timer)
        p.fails = 0
        p.on = true
        this.changed()
      } else if (pc.connectionState === 'disconnected' && p.on) {
        p.on = false
        clearTimeout(p.timer)
        p.timer = window.setTimeout(() => this.failed(p), 5000)
        this.changed()
      } else if (pc.connectionState === 'failed') this.failed(p)
    }
    return pc
  }

  private failed(p: Peer) {
    this.drop(p)
    p.timer = window.setTimeout(() => void this.go(p), PAUSES[Math.min(p.fails++, PAUSES.length - 1)])
    this.changed()
  }

  private drop(p: Peer) {
    clearTimeout(p.timer)
    p.source?.disconnect()
    p.element.srcObject = null
    const pc = p.pc
    Object.assign(p, { sid: '', pc: null, sender: null, on: false, source: null, track: null })
    pc?.close()
  }

  async signal(from: number, data: Signal) {
    if (this.over || from === this.me) return
    const p = this.peer(from)
    try {
      if (data.kind === 'voice-again' && this.me < from) {
        // One is on its way when both came in at the same time.
        if (performance.now() - p.offered > 3000) await this.go(p)
      } else if (data.kind === 'voice-offer' && data.sdp && this.me > from) {
        this.drop(p)
        p.timer = window.setTimeout(() => this.failed(p), TRY)
        p.sid = data.sid
        const pc = this.connection(p)
        await pc.setRemoteDescription({ type: 'offer', sdp: data.sdp })
        const line = pc.getTransceivers()[0]
        line.direction = 'sendrecv'
        p.sender = line.sender
        await this.tune(p)
        const sdp = await described(pc, await pc.createAnswer())
        if (p.pc === pc) this.send(from, { kind: 'voice-answer', sid: data.sid, sdp })
      } else if (data.kind === 'voice-answer' && data.sdp && data.sid === p.sid && p.pc?.signalingState === 'have-local-offer') {
        await p.pc.setRemoteDescription({ type: 'answer', sdp: data.sdp })
      }
    } catch (e) {
      console.warn('voice: that made no sense:', e)
    }
  }

  private async tune(p: Peer) {
    if (!p.sender) return
    if (p.sender.track !== this.mic) await p.sender.replaceTrack(this.mic)
    const how = p.sender.getParameters()
    if (how.encodings?.[0] && how.encodings[0].maxBitrate !== 48_000) {
      how.encodings[0].maxBitrate = 48_000
      await p.sender.setParameters(how).catch(() => {})
    }
  }

  /** What to send from now on. The same again does nothing. */
  setMic(track: MediaStreamTrack | null) {
    if (track === this.mic) return
    this.mic = track
    for (const p of this.peers.values()) void this.tune(p).catch(() => {})
  }

  setVolumes() { for (const p of this.peers.values()) p.gain.gain.value = this.volume(p.user) }
  async setSpeaker(id: string) {
    const context = this.context as AudioContext & { setSinkId?: (id: string) => Promise<void> }
    await context.setSinkId?.(id).catch(() => {})
  }
  has(user: number) { return !!this.peers.get(user)?.on }
  /** Those it was tried with, and didn't work. */
  apart() { return [...this.peers.values()].filter((p) => !p.on && p.fails > 0).map((p) => p.user) }
  tracks() { return [...this.peers.values()].flatMap((p) => (p.on && p.track ? [[p.user, p.track] as const] : [])) }
  /** The slowest of them. */
  async delay() {
    const all = await Promise.all([...this.peers.values()].filter((p) => p.on && p.pc).map((p) => delay(p.pc!)))
    const known = all.filter((ms) => ms !== null)
    return known.length ? Math.max(...known) : null
  }
  close() {
    this.over = true
    for (const p of this.peers.values()) this.drop(p)
    this.peers.clear()
    void this.context.close()
  }
}
