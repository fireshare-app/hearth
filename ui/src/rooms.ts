// What the app keeps of a server's rooms, by their numbers, and when it lets go of it.
import type { Room } from './types'

/** The rooms that were there and aren't any more. */
export const goneFrom = (before: Room[], now: Room[]) => before.filter((r) => !now.some((x) => x.id === r.id)).map((r) => r.id)

/** What is kept by room, without those rooms. */
export const without = <T>(kept: Record<number, T>, rooms: number[]): Record<number, T> => Object.fromEntries(Object.entries(kept).filter(([id]) => !rooms.includes(+id)))

/** Who is typing, in words. Past three people, the others are only counted. */
export function typingLine(names: string[]): string {
  if (!names.length) return ''
  if (names.length === 1) return `${names[0]} is typing...`
  const [first, last] = names.length > 3 ? [names.slice(0, 2), `${names.length - 2} others`] : [names.slice(0, -1), names[names.length - 1]]
  return `${first.join(', ')} and ${last} are typing...`
}
