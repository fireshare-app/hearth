// Which speakers to ask the browser for. It opens the ones Windows has for calls as a call when they're asked
// for by name, and Windows turns every other app down while something plays there. Asked for as the default it
// opens them like any others, so where the two are the same, that is how.

type Of = Pick<MediaDeviceInfo, 'kind' | 'deviceId' | 'groupId' | 'label'>

/** The device behind "default" or "communications", whose names are its own with a word before it. */
function behind(all: Of[], which: 'default' | 'communications'): string | undefined {
  const outs = all.filter((d) => d.kind === 'audiooutput')
  const it = outs.find((d) => d.deviceId === which)
  const like = outs.filter((d) => it && d.deviceId !== 'default' && d.deviceId !== 'communications' && d.label && d.groupId === it.groupId && it.label.endsWith(d.label))
  // Two of the same name can't be told apart, and the wrong one would be worse.
  return like.length === 1 ? like[0].deviceId : undefined
}

export function speakersOf(all: Of[]) {
  const normal = behind(all, 'default'), calls = behind(all, 'communications')
  return {
    /** What to ask for to hear it on these. Empty for the default. */
    ask: (id?: string) => (!id || id === normal ? '' : id),
    /** The ones that turn other apps down whatever is asked for. */
    calls: calls !== normal ? calls : undefined,
  }
}
