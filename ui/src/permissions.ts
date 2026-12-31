// What an account may do, in the app's own words and in groups. The server sends a key and a
// name for each, and newer ones more: one this app doesn't know yet goes by that.

export type May = { key: string; label: string; default: boolean; about?: string; group?: string; needs?: string | null }
type Words = { name: string; about: string; needs?: string }
export type Permission = { key: string; name: string; about?: string; /** Does nothing without this other one. */ needs?: string | null }
export type Group = { name: string; icon: string; /** Said of an account with none of them. */ none: string; all: Permission[] }

const GROUPS: { key: string; name: string; icon: string; none: string; words: Record<string, Words> }[] = [
  {
    key: 'hearth', name: 'Hearth', icon: 'chat', none: 'No rooms or voice', words: {
      use_rooms: { name: 'Use rooms', about: 'See the rooms and who is there, and read' },
      write_in_rooms: { name: 'Write in rooms', about: 'Send messages, reply and react', needs: 'use_rooms' },
      use_voice: { name: 'Talk in voice', about: 'Join voice rooms, talk and watch shared screens', needs: 'use_rooms' },
      share_screen: { name: 'Share their screen', about: 'Show a game, a window or a whole screen in voice rooms', needs: 'use_voice' },
      private_messages: { name: 'Private messages', about: 'Write to people here, and be written to', needs: 'use_rooms' },
    },
  },
  {
    key: 'library', name: 'Library', icon: 'library', none: 'Only look around', words: {
      view_private: { name: 'See private media', about: 'Also videos and pictures that others keep private' },
      upload: { name: 'Upload', about: 'Add videos and pictures to the library and to rooms' },
      edit_own: { name: 'Edit their uploads', about: 'Change titles and games, and who can see them' },
      delete_own: { name: 'Delete their uploads', about: 'Only what they uploaded themselves' },
      manage_tags: { name: 'Manage tags', about: 'Make, change and delete tags, and put them on anything in the library' },
      transcode: { name: 'Transcode', about: 'Have the server make smaller versions of videos, which keeps it busy' },
      live_stream: { name: 'Go live', about: 'Stream on the website, from OBS for example' },
    },
  },
]
/** On a server from before it had room_permissions, where the first of these had the others in it. */
const BEFORE: Record<string, Words> = {
  use_rooms: { name: 'Use rooms', about: 'Text rooms, voice rooms and private messages' },
  share_screen: { ...GROUPS[0].words.share_screen, needs: 'use_rooms' },
}

/** The ones a server lets someone give, in the app's groups. Groups without any are left out.
 *  `apart`: whether the server has room_permissions. */
export function grouped(may: May[], apart: boolean): Group[] {
  const said = (p: May, words?: Words): Permission => ({ key: p.key, name: p.label, about: p.about, needs: p.needs, ...words })
  const known = GROUPS.map(({ key, words, ...g }) => ({
    ...g, all: may.filter((p) => p.key in words || p.group === key).map((p) => said(p, (!apart && BEFORE[p.key]) || words[p.key])),
  }))
  const others = may.filter((p) => !GROUPS.some((g) => p.key in g.words || p.group === g.key)).map((p) => said(p))
  return [...known, { name: 'Other', icon: 'more', none: 'Nothing', all: others }].filter((g) => g.all.length > 0)
}

/** The picked ones that do something: with what each needs, and what that needs. */
export function working(groups: Group[], picked: string[]): string[] {
  const all = groups.flatMap((g) => g.all)
  const works = (key: string): boolean => {
    const p = all.find((x) => x.key === key)
    return !!p && picked.includes(key) && (!p.needs || works(p.needs))
  }
  return all.map((p) => p.key).filter(works)
}

/** "Upload, edit their uploads" */
export const inWords = (all: Permission[]) => all.map((p, i) => (i ? p.name[0].toLowerCase() + p.name.slice(1) : p.name)).join(', ')
