// The first thing each of the app's pages does: what comes from a server later can't change what
// every object has. Tauri has a setting for this (`freezePrototype`), which does the same in the
// frames of other sites too, and YouTube's player doesn't work with it.
Object.freeze(Object.prototype)

export {}
