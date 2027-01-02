// What the app keeps of a server's rooms, by their numbers, and when it lets go of it.
import type { Me, Room } from './types'

/** The rooms that were there and aren't any more. */
export const goneFrom = (before: Room[], now: Room[]) => before.filter((r) => !now.some((x) => x.id === r.id)).map((r) => r.id)

/** What is kept by room, without those rooms. */
export const without = <T>(kept: Record<number, T>, rooms: number[]): Record<number, T> => Object.fromEntries(Object.entries(kept).filter(([id]) => !rooms.includes(+id)))

type Connection = { status: 'connecting' | 'online' | 'offline' | 'no_rooms'; blocked: boolean; misses: number }
/** How many tries a first connection gets before it counts as not working. */
const TRIES = 3

/** What a failed or lost connection changes. `blocked`: something in front of the server doesn't let WebSockets through. */
export function missed(l: Connection, blocked: boolean): Connection {
  const misses = l.misses + 1
  const waits = l.status === 'no_rooms' || (l.status === 'connecting' && !blocked && misses < TRIES)
  return { status: waits ? l.status : 'offline', blocked, misses }
}

/** Why there are no rooms to see, when it isn't only a connection that was lost for a moment. */
export const roomTrouble = (l: Connection & { me: Me | null; rooms: Room[] }): 'blocked' | 'failed' | null =>
  l.status !== 'offline' || !l.me ? null : l.blocked ? 'blocked' : l.rooms.length ? null : 'failed'

/** Who is typing, in words. Past three people, the others are only counted. */
export function typingLine(names: string[]): string {
  if (!names.length) return ''
  if (names.length === 1) return `${names[0]} is typing...`
  const [first, last] = names.length > 3 ? [names.slice(0, 2), `${names.length - 2} others`] : [names.slice(0, -1), names[names.length - 1]]
  return `${first.join(', ')} and ${last} are typing...`
}
