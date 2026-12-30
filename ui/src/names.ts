// What people may be called, as Fireshare's server has it (permissions.py there). Accounts from
// before these limits keep the names they have.
export const NAME = { least: 5, most: 20 }
export const SHOWN = { least: 3, most: 32 }
const length = (s: string) => [...s.trim()].length

/** Why a new account can't have this username, as far as its length goes. */
export const nameError = (name: string) => (length(name) < NAME.least || length(name) > NAME.most ? `Usernames must be ${NAME.least} to ${NAME.most} characters.` : null)
/** Why this can't be a display name. None at all is fine: then the username shows. */
export const shownError = (name: string) => (length(name) > 0 && (length(name) < SHOWN.least || length(name) > SHOWN.most) ? `Display names must be ${SHOWN.least} to ${SHOWN.most} characters.` : null)
