// What the microphone's sound goes through before it is sent. RNNoise, a small neural network
// that runs here, on this PC, takes out everything that isn't a voice. The browser's own only
// takes out what is steady, a fan say, and leaves keys and clicks in. Then the gate (gate.js)
// holds back what is too quiet to be the one who talks.
import { RnnoiseWorkletNode } from '@sapphi-red/web-noise-suppressor'
import worklet from '@sapphi-red/web-noise-suppressor/rnnoiseWorklet.js?url'
import wasm from '@sapphi-red/web-noise-suppressor/rnnoise_simd.wasm?url&inline'
import type { AudioProcessorOptions, Track, TrackProcessor } from 'livekit-client'
import gate from './gate.js?url'
import type { Hold } from './messages'

/** What RNNoise was made for, and all it takes. */
const RATE = 48_000

let program: Promise<ArrayBuffer> | null = null
/** Compiled once here to know that it can be: where it can't, it would send silence. */
const load = () => (program ??= (async () => {
  const data = Uint8Array.from(atob(wasm.slice(wasm.indexOf(',') + 1)), (c) => c.charCodeAt(0)).buffer
  await WebAssembly.compile(data)
  return data
})())

export type Chain = {
  context: AudioContext
  /** The sound before anything of it is held back, and what is sent of it. */
  heard: AudioNode; out: AudioNode
  hold: (h: Hold) => void
  stop: () => void
}

/** What a microphone goes through: noise taken out, if it is to be, and then the gate.
 *  Rejects where that can't run. `onOpen` hears whether the sound gets by. */
export async function chain(track: MediaStreamTrack, cleans: boolean, hold: Hold, onOpen?: (open: boolean) => void): Promise<Chain> {
  const wasmBinary = cleans ? await load() : null
  const context = new AudioContext({ sampleRate: RATE, latencyHint: 'interactive' })
  try {
    await Promise.all([context.audioWorklet.addModule(gate), wasmBinary && context.audioWorklet.addModule(worklet)])
    const source = context.createMediaStreamSource(new MediaStream([track]))
    const cleaner = wasmBinary && new RnnoiseWorkletNode(context, { maxChannels: 1, wasmBinary })
    const out = new AudioWorkletNode(context, 'gate', { channelCount: 1, channelCountMode: 'explicit', outputChannelCount: [1], processorOptions: { hold } })
    out.port.onmessage = (e: MessageEvent<{ open: boolean }>) => onOpen?.(e.data.open)
    const heard = cleaner ? source.connect(cleaner) : source
    heard.connect(out)
    return {
      context, heard, out,
      hold: (h) => out.port.postMessage({ hold: h }),
      stop: () => { source.disconnect(); cleaner?.disconnect(); cleaner?.destroy(); out.port.postMessage({ stop: true }); out.disconnect(); void context.close() },
    }
  } catch (e) {
    void context.close()
    throw e
  }
}

/** The same, the way LiveKit takes it: it asks again when the microphone is another. */
export class Filter implements TrackProcessor<Track.Kind.Audio, AudioProcessorOptions> {
  name = 'fireshare'
  processedTrack?: MediaStreamTrack
  private now?: Chain
  constructor(readonly cleans: boolean, private level: Hold) {}
  async init({ track }: AudioProcessorOptions) {
    this.now = await chain(track, this.cleans, this.level)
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
  hold(h: Hold) {
    this.level = h
    this.now?.hold(h)
  }
}
