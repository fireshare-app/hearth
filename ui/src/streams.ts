// What the interface and the windows that shared screens are popped out to say to each other.
// Those windows can call none of the app's commands. This is all they have: by the key it was
// opened with, one asks for a pass to watch with, or to be kept on top, and the interface decides.
import type { Signal, ToVoice } from '../voice/messages'

export const STREAMS = 'streams'
/** In the window's address. */
export type Stream = { key: string; own: boolean; volume: number }
/** `signal` is for the app of who shares the screen, and `direct` whether it now comes straight from there. */
export type FromStream = { ask: string; onTop?: boolean; signal?: Signal; direct?: boolean; server?: boolean }
/** `say` is for the voice frame in the window with that key, or in all of them. `onTop` is how it is now. */
export type ToStream = { key?: string; say: ToVoice[] } | { key: string; wrong: string } | { key: string; onTop: boolean }
