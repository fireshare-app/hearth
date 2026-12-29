// What the interface and the voice frame say to each other.

export type Sound = { mic?: string; speaker?: string; echo: boolean; noise: boolean; gain: boolean }

/** The app's own sounds: a message, someone joining your voice room, you joining one, and you or someone leaving it. */
export type Chime = 'message' | 'joined' | 'connected' | 'disconnected'

export type ToVoice =
  | { do: 'join'; url: string; token: string; sound: Sound; muted: boolean; deaf: boolean; volumes: Record<number, number> }
  | { do: 'leave' }
  | { do: 'mute'; on: boolean }
  | { do: 'deafen'; on: boolean }
  | { do: 'volume'; user: number; value: number }
  | { do: 'sound'; sound: Sound }
  | { do: 'watch'; url: string; token: string; user: number; volume: number }
  | { do: 'unwatch' }
  | { do: 'watch_volume'; value: number }
  | { do: 'devices' }
  | { do: 'play'; chime: Chime; speaker?: string }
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
  | { is: 'level'; value: number }

export type Device = { id: string; name: string }
