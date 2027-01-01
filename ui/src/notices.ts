// What a server may say of what is new there, which each one has its own choice for. Everything
// goes through here: the sounds, Windows' notifications, and the mark on the server's icon.

/** `mentions`: only what is for this account, which private messages are too. */
export type About = 'all' | 'mentions' | 'none'
export type Notices = { muted: boolean; about: About }
/** As it is kept, by server: only what someone changed, so that a server nobody touched isn't in it. */
export type Kept = Record<string, Partial<Notices>>

export const noticesOf = (kept: Kept | undefined, server: string): Notices => ({ muted: false, about: 'all', ...kept?.[server] })

/** What is to be kept once one server's choice changes. Muting leaves `about` as it was, for when it's over. */
export function withNotices(kept: Kept | undefined, server: string, change: Partial<Notices>): Kept {
  const { [server]: _, ...others } = kept ?? {}
  const { muted, about } = { ...noticesOf(kept, server), ...change }
  return !muted && about === 'all' ? others : { ...others, [server]: { ...(muted && { muted }), ...(about !== 'all' && { about }) } }
}

/** Whether something new makes a sound and is notified of. `forMe`: a mention, or a private message. */
export const tells = ({ muted, about }: Notices, forMe: boolean) => !muted && (about === 'all' || (about === 'mentions' && forMe))

/** The mark on a server's icon: how often one is mentioned, or 0 for only that there is something new.
 *  It is `quiet` for what isn't notified of, and a muted server has none for what isn't a mention. */
export function markOf(n: Notices, unread: boolean, named: number): { count: number; quiet: boolean } | null {
  if (named) return { count: named, quiet: !tells(n, true) }
  return unread && !n.muted ? { count: 0, quiet: !tells(n, false) } : null
}
