// Takes everything that isn't a voice out of the microphone's sound: RNNoise, a small neural
// network that runs here, on this PC. The browser's own only takes out what is steady, a fan
// say, and leaves keys and clicks in.
import { RnnoiseWorkletNode } from '@sapphi-red/web-noise-suppressor'
import worklet from '@sapphi-red/web-noise-suppressor/rnnoiseWorklet.js?url'
import wasm from '@sapphi-red/web-noise-suppressor/rnnoise_simd.wasm?url&inline'
import type { AudioProcessorOptions, Track, TrackProcessor } from 'livekit-client'

/** What RNNoise was made for, and all it takes. */
const RATE = 48_000

let program: Promise<ArrayBuffer> | null = null
/** Compiled once here to know that it can be: where it can't, it would send silence. */
const load = () => (program ??= (async () => {
  const data = Uint8Array.from(atob(wasm.slice(wasm.indexOf(',') + 1)), (c) => c.charCodeAt(0)).buffer
  await WebAssembly.compile(data)
  return data
})())

export type Cleaner = { context: AudioContext; out: AudioNode; stop: () => void }

/** Rejects where it can't run, for the browser's own to be used. */
export async function clean(track: MediaStreamTrack): Promise<Cleaner> {
  const wasmBinary = await load()
  const context = new AudioContext({ sampleRate: RATE, latencyHint: 'interactive' })
  try {
    await context.audioWorklet.addModule(worklet)
    const source = context.createMediaStreamSource(new MediaStream([track]))
    const out = new RnnoiseWorkletNode(context, { maxChannels: 1, wasmBinary })
    source.connect(out)
    return { context, out, stop: () => { source.disconnect(); out.disconnect(); out.destroy(); void context.close() } }
  } catch (e) {
    void context.close()
    throw e
  }
}

/** The same, the way LiveKit takes it: it asks again when the microphone is another. */
export class Clean implements TrackProcessor<Track.Kind.Audio, AudioProcessorOptions> {
  name = 'rnnoise'
  processedTrack?: MediaStreamTrack
  private now?: Cleaner
  async init({ track }: AudioProcessorOptions) {
    this.now = await clean(track)
    const to = this.now.context.createMediaStreamDestination()
    to.channelCount = 1
    this.now.out.connect(to)
    this.processedTrack = to.stream.getAudioTracks()[0]
  }
  async restart(options: AudioProcessorOptions) {
    const old = this.now
    await this.init(options)
    old?.stop()
  }
  async destroy() {
    this.now?.stop()
    this.now = undefined
    this.processedTrack = undefined
  }
}
