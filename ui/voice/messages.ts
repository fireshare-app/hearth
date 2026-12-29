// What the interface and the voice frame say to each other.

/** How loud the microphone has to be for it to be sent, in decibels. 'auto' goes by how loud it
 *  is around, and null sends everything. */
export type Hold = number | 'auto' | null
/** Where a level is between the ends of the slider for that, and of the meter. */
export const QUIETEST = -70
export const LOUDEST = -10

export type Sound = { mic?: string; speaker?: string; echo: boolean; noise: boolean; gain: boolean; hold: Hold }

/** What the app has a sound for. ui/src/sounds.ts says when each plays. */
export type Chime =
  | 'message' | 'connected' | 'disconnected' | 'lost' | 'joined' | 'left' | 'muted' | 'unmuted' | 'deafened' | 'undeafened' | 'talk_on' | 'talk_off'
  | 'live' | 'ended' | 'someone_live' | 'someone_ended' | 'watched' | 'unwatched' | 'uploaded' | 'upload_failed'
  | 'record_on' | 'record_off' | 'clipped' | 'record_failed'

export type ToVoice =
  | { do: 'join'; url: string; token: string; sound: Sound; muted: boolean; deaf: boolean; volumes: Record<number, number> }
  | { do: 'leave' }
  | { do: 'mute'; on: boolean }
  | { do: 'deafen'; on: boolean }
  /** 1 is as loud as they come in, 2 twice that. */
  | { do: 'volume'; user: number; value: number }
  | { do: 'sound'; sound: Sound }
  | { do: 'watch'; url: string; token: string; user: number; volume: number }
  | { do: 'unwatch' }
  | { do: 'watch_volume'; value: number }
  | { do: 'devices' }
  | { do: 'play'; chime: Chime; volume: number; speaker?: string }
  /** A sound file to play for this from now on, or null for the app's own. */
  | { do: 'own_sound'; chime: Chime; data: ArrayBuffer | null }
  | { do: 'test'; on: boolean; sound?: Sound }

/** Why a connection ended by itself. */
export type Ended = 'removed' | 'elsewhere' | 'lost' | 'failed'

export type FromVoice =
  | { is: 'ready' }
  /** The frame could reach the app's commands, which it must not: it does nothing more. */
  | { is: 'unsafe' }
  | { is: 'voice'; state: 'connected' | 'reconnecting' }
  | { is: 'voice'; state: 'ended'; why: Ended }
  | { is: 'speaking'; users: number[] }
  | { is: 'line'; ms: number | null; over: 'udp' | 'tcp' | null }
  | { is: 'mic'; ok: boolean; why?: 'blocked' | 'none' | 'busy' }
  | { is: 'watch'; state: 'waiting' | 'playing' | 'reconnecting'; user: number; width?: number; height?: number }
  | { is: 'watch'; state: 'ended'; user: number; why: Ended | 'over' }
  | { is: 'devices'; mics: Device[]; speakers: Device[] }
  /** How loud the microphone is, from 0 to 1, and whether that is sent. */
  | { is: 'level'; value: number; open: boolean }
  | { is: 'own_sound'; chime: Chime; wrong: 'bad' | 'long' | null }

export type Device = { id: string; name: string }
