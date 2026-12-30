// Sharing a screen by the browser the interface runs in, where the app has no sharing program:
// on Linux. The desktop asks what to share. What the core does with it is the same as with OBS's.
import { call, listen } from './bridge'

type Told = { height: number; fps: number; kbps: number }
let on: { stream: MediaStream; pc: RTCPeerConnection; clock?: number } | null = null

export function stopPage() {
  const it = on
  on = null
  clearInterval(it?.clock)
  it?.stream.getTracks().forEach((t) => { t.onended = null; t.stop() })
  it?.pc.close()
}

const tell = (event: object) => void call('share_said', event).catch(() => {})
const over = (reason: string, text: string) => { stopPage(); tell({ event: 'stopped', reason, text }) }

/** What everyone's app can show, and what the server takes: as OBS sends it. */
function h264() {
  const all = RTCRtpSender.getCapabilities('video')?.codecs ?? []
  const ours = all.filter((c) => c.mimeType === 'video/H264' && c.sdpFmtpLine?.includes('packetization-mode=1'))
  if (!ours.length) throw { code: 'share', text: 'This browser can\'t send H.264 video, which sharing needs. Try Chrome or Brave.' }
  return [...ours, ...all.filter((c) => c.mimeType === 'video/rtx')]
}

// Chrome's own, which TypeScript doesn't know.
type Frames = {
  MediaStreamTrackProcessor?: new (of: { track: MediaStreamTrack; maxBufferSize: number }) => { readable: ReadableStream<VideoFrame> }
  MediaStreamTrackGenerator?: new (of: { kind: 'video' }) => MediaStreamTrack & { writable: WritableStream<VideoFrame> }
}
/** The same picture again each second while nothing on the screen changes. A desktop sends none
 *  then, and whoever comes to watch would wait for one until something moves. */
function steady(track: MediaStreamTrack): MediaStreamTrack {
  const { MediaStreamTrackProcessor: From, MediaStreamTrackGenerator: To } = window as Frames
  if (!From || !To) return track
  const out = new To({ kind: 'video' })
  const [reader, writer] = [new From({ track, maxBufferSize: 2 }).readable.getReader(), out.writable.getWriter()]
  let last: VideoFrame | undefined
  let at = 0
  const again = setInterval(() => {
    const late = performance.now() - at
    if (last && late > 900) writer.write(new VideoFrame(last, { timestamp: last.timestamp + Math.round(late * 1000) })).catch(() => {})
  }, 1000)
  void (async () => {
    try {
      for (;;) {
        const { value, done } = await reader.read()
        if (done) break
        last?.close()
        last = value.clone()
        at = performance.now()
        await writer.write(value)
      }
    } catch { /* It was stopped. */ }
    clearInterval(again)
    last?.close()
    last = undefined
    out.stop()
  })()
  return out
}

const setRate = (kbps: number) => {
  const sender = on?.pc.getSenders()[0]
  const p = sender?.getParameters()
  if (!sender || !p?.encodings.length) return
  p.encodings[0].maxBitrate = kbps * 1000
  void sender.setParameters(p).catch((e) => console.warn('bitrate:', e))
}

export function startPageShare() {
  listen<{ event: { event: string; kbps?: number } }>('share', ({ event: e }) => {
    if (e.event === 'bitrate' && e.kbps) setRate(e.kbps)
    if (e.event === 'stopped') stopPage()
  })
  // One from before this page was loaded again is gone, and the core doesn't know.
  void call<{ by_page: boolean; live: boolean }>('share_ready').then((r) => { if (r.by_page && r.live) return call('share_stop') }).catch(() => {})
}

/** `asks` is `share_start`'s: the core is only told once something was picked. */
export async function shareByPage(server: string, fps: number, asks: () => Promise<Told>) {
  const codecs = h264()
  stopPage()
  const stream = await navigator.mediaDevices.getDisplayMedia({ video: { frameRate: { ideal: fps, max: fps } }, audio: false }).catch((e: Error) => {
    throw { code: 'share', text: e.name === 'NotAllowedError' ? 'Nothing was picked to share.' : 'Your desktop didn\'t offer anything to share.' }
  })
  const track = stream.getVideoTracks()[0]
  const pc = new RTCPeerConnection()
  const it = on = { stream, pc } as NonNullable<typeof on>
  let started = false
  try {
    const { height, kbps } = await asks()
    started = true
    if (track.readyState === 'ended') throw { code: 'share', text: 'What you shared was closed.' }
    const sent = steady(track)
    // Smooth, not sharp: it is mostly games.
    sent.contentHint = 'motion'
    const { width: w = 1920, height: h = 1080 } = track.getSettings()
    // As `fit` in the share crate: no taller than asked for, and no more pixels than 16:9 has.
    const scale = Math.max(1, h / height, Math.sqrt((w * h * 9) / 16) / height)
    const to = pc.addTransceiver(sent, { direction: 'sendonly', streams: [stream], sendEncodings: [{ maxBitrate: kbps * 1000, maxFramerate: fps, scaleResolutionDownBy: scale }] })
    to.setCodecPreferences(codecs)
    await pc.setLocalDescription(await pc.createOffer())
    await new Promise<void>((done) => {
      if (pc.iceGatheringState === 'complete') return done()
      pc.onicegatheringstatechange = () => { if (pc.iceGatheringState === 'complete') done() }
      setTimeout(done, 1500)
    })
    const answer = await call<string>('share_offer', { server, offer: pc.localDescription!.sdp })
    // It would begin at 0.3 Mbps and look poor for a while.
    const sdp = answer.replace(/^a=fmtp:(\d+) (.*packetization-mode=1.*)$/gm, `a=fmtp:$1 $2;x-google-start-bitrate=${Math.round(kbps / 2)}`)
    await pc.setRemoteDescription({ type: 'answer', sdp })
  } catch (e) {
    if (started) void call('share_stop').catch(() => {})
    stopPage()
    throw e
  }
  if (on !== it) return
  // The desktop's own way to stop it, or its window was closed.
  track.onended = () => over('source_closed', '')
  let live = false
  let last = { bytes: 0, at: 0 }
  const since = performance.now()
  pc.onconnectionstatechange = () => { if (on === it && pc.connectionState === 'failed') over(live ? 'disconnected' : 'could_not_connect', live ? 'Sharing was cut off.' : 'The shared screen couldn\'t be sent.') }
  it.clock = window.setInterval(async () => {
    const stats = [...(await pc.getStats()).values()].find((s) => s.type === 'outbound-rtp' && s.kind === 'video')
    if (on !== it) return
    if (!stats?.framesEncoded) {
      if (!live && performance.now() - since > 15000) over('could_not_connect', 'The shared screen couldn\'t be sent.')
      return
    }
    if (!live) {
      live = true
      tell({ event: 'live', width: stats.frameWidth, height: stats.frameHeight, fps, encoder: stats.powerEfficientEncoder ? 'Graphics card' : 'Processor' })
    }
    if (last.at) tell({ event: 'stats', kbps: Math.round(((stats.bytesSent - last.bytes) * 8) / (stats.timestamp - last.at)), frames: stats.framesEncoded, dropped: 0 })
    last = { bytes: stats.bytesSent, at: stats.timestamp }
  }, 1000)
}
