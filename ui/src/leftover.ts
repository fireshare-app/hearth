// What a server still has of this app from before it crashed, its page was loaded again, or its
// connection was cut. The server keeps that for a moment, for an app that comes back and goes on,
// and from then on for as long as the app is connected. So what didn't go on has to be taken back.
import type { InVoice } from './types'

/** What to tell the server, by who it says is in voice. `inVoice`: whether this app is, there.
 *  `watched`: whose screens come directly to it now. */
export function leftover(voice: Record<number, InVoice[]>, me: number | undefined, inVoice: boolean, watched: number[]): object[] {
  const room = Object.values(voice).find((people) => people.some((p) => p.user === me))
  if (!room) return []
  // The server only does this for the PC whose place it is. What was shared and watched from there goes with it.
  if (!inVoice) return [{ type: 'voice', on: false }]
  if (!room.some((p) => p.user === me && p.watching)) return []
  // It doesn't say whose screen it is. Of one that wasn't watched, this changes nothing.
  return room.filter((p) => p.sharing && !watched.includes(p.user)).map((p) => ({ type: 'watch', on: false, user: p.user }))
}
