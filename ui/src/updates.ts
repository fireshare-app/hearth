// Newer versions of the app: what the core knows of them, and what is done about one.
import { useEffect, useSyncExternalStore } from 'react'
import { call, failure, type Failure, listen } from './bridge'
import { saving } from './Downloads'
import { complain, get as app, note } from './store'
import { voice } from './voice'

export type Update = {
  /** This app's own. */
  version: string
  /** Whether this app was made with a key to check updates by. */
  able: boolean
  is: 'unknown' | 'looking' | 'newest' | 'found' | 'fetching' | 'ready'
  new: string | null; notes: string | null; error: Failure | null
  have: number; size: number
}

type All = { update: Update | null; later: string | null }
let all: All = { update: null, later: null }
const watchers = new Set<() => void>()
const put = (change: Partial<All>) => { all = { ...all, ...change }; watchers.forEach((w) => w()) }
export const useUpdate = () => useSyncExternalStore((w) => (watchers.add(w), () => void watchers.delete(w)), () => all)

export async function startUpdates() {
  listen<Update>('update', (update) => put({ update }))
  await call<Update>('update_state').then((update) => put({ update }), () => {})
}

/** Not said again until the app is next opened, or there is one newer still. */
export const later = () => put({ later: all.update?.new ?? null })
export const look = () => call('update_look').catch(() => {}) // It says so itself, by its state.

/** What closing the app now would cut off. */
export function busyWith(): string | null {
  if (voice().sharing) return 'You\'re sharing your screen.'
  if (voice().state !== 'off') return 'You\'re in a voice room.'
  if (saving()) return 'Something is still downloading.'
  return app().sending.some((s) => s.state === 'going' || s.state === 'waiting') ? 'Something is still uploading.' : null
}

/** Closes the app, which opens again as the new version. */
export const install = () => call('update_install').catch(complain)

/** Downloads it, and goes on to install it unless that would cut something off. */
export async function update() {
  try { await call('update_fetch') } catch (e) { return note(failure(e).text, true) }
  if (!busyWith()) await install()
}

/** The state, kept up to date on a page that shows it. */
export function useLook() {
  useEffect(() => { if (all.update?.able && all.update.is === 'unknown') void look() }, [])
  return useUpdate().update
}
