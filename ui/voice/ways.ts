// Two ways for the sound to get from one person to another: straight between their PCs, and over
// the server. Both are tried at the same time, and either will do.

/** Who can't be heard here, nor hears this PC: a direct connection didn't work (`failed`), and the
 *  server has them not, or not this PC. Until it is known whether the server can be reached from
 *  here at all (`settled`), it may still bring them. */
export const cutOff = (failed: number[], settled: boolean, overServer: ReadonlySet<number>): number[] =>
  settled ? failed.filter((user) => !overServer.has(user)) : []

/** How long until the server is tried again, in seconds: only while someone is cut off, and less
 *  and less often, since ports that are closed mostly stay so. */
const PAUSES = [5, 30, 120, 300]
export const pause = (tries: number) => PAUSES[Math.min(tries, PAUSES.length - 1)]

/** Why someone can't be heard. `byServer`: whether this PC gets through to the server's voice, and
 *  null where the server passes none on. */
export const whyApart = (byServer: boolean | null) =>
  byServer === null ? 'Your PC and theirs can\'t connect directly, and this server doesn\'t pass voice on. You don\'t hear each other.'
    : `Your PC and theirs can't connect directly, and ${byServer ? 'theirs' : 'yours'} can't reach the server's voice ports. You don't hear each other.`

/** When a screen came neither way. */
export const NO_WAY = 'Your PC and theirs can\'t connect directly, and the screen didn\'t come over the server either. Its owner may need to open its voice ports.'
