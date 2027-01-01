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

/** What two people's apps say to each other to connect directly, by way of the server. */
export type Signal = { kind: string; sid: string; sdp?: string; full?: boolean }
/** For being connected to everyone in the room directly: who this is, and who tells a PC how it is
 *  seen from outside. */
export type Direct = { me: number; stun: string[]; people: number[] }

export type ToVoice =
  /** Over the server with `url` and `token`, directly with `direct`, and with both of them directly
   *  to whom that works with. */
  | { do: 'join'; url?: string; token?: string; direct?: Direct; sound: Sound; muted: boolean; deaf: boolean; volumes: Record<number, number> }
  | { do: 'leave' }
  | { do: 'mute'; on: boolean }
  | { do: 'deafen'; on: boolean }
  /** 1 is as loud as they come in, 2 twice that. */
  | { do: 'volume'; user: number; value: number }
  | { do: 'sound'; sound: Sound }
  /** Directly, or with a pass over the server. */
  | { do: 'watch'; stun: string[]; user: number; volume: number }
  /** With `again`, whoever shares sends it to the server only while it's needed, and it may come back. */
  | { do: 'watch'; url: string; token: string; again: boolean; user: number; volume: number }
  /** They no longer share. Over the server, without `again`, the frame sees that by itself. */
  | { do: 'watch_over'; user: number }
  /** Who is in the room now. */
  | { do: 'people'; users: number[] }
  | { do: 'signal'; from: number; data: Signal }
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
  /** 'direct': it didn't work that way, or no longer does. */
  | { is: 'watch'; state: 'ended'; user: number; why: Ended | 'over' | 'direct' }
  | { is: 'signal'; to: number; data: Signal }
  /** Who can't be connected to directly, where there is no other way. */
  | { is: 'apart'; users: number[] }
  /** `calls`: the speakers Windows has for calls, if they aren't its default. */
  | { is: 'devices'; mics: Device[]; speakers: Device[]; calls?: string }
  /** How loud the microphone is, from 0 to 1, and whether that is sent. */
  | { is: 'level'; value: number; open: boolean }
  | { is: 'own_sound'; chime: Chime; wrong: 'bad' | 'long' | null }

export type Device = { id: string; name: string }
