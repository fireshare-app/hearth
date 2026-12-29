// Lists as they last were, by server: shown at once when a page is opened again, while the
// newest is fetched.
const kept = new Map<string, unknown>()
export const keptOf = <T>(key?: string) => (key === undefined ? null : ((kept.get(key) as T | undefined) ?? null))
export const keep = (key: string | undefined, data: unknown) => { if (key !== undefined) kept.set(key, data) }
export function forgetKept(server: string) {
  for (const key of kept.keys()) if (key.startsWith(`${server}/`)) kept.delete(key)
}
