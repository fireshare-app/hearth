// Which game something is of: one the server has, or any other, looked up on SteamGridDB through
// the server. One that is new there is only added with what it is picked for (`addGame`).
import { type KeyboardEvent, useEffect, useId, useLayoutEffect, useRef, useState } from 'react'
import { failure, media } from './bridge'
import { Icon } from './icons'
import { ask, useLive } from './store'
import type { Game } from './types'
import { Field, pathOf, useLoad } from './ui'

export const useGames = (server: string) => useLoad(() => ask<Game[]>(server, '/api/games'), [server], `${server}/games`)

/** Whether they are the same one. A game that isn't on the server yet has no number of its own there. */
export const sameGame = (a: Game | null, b: Game | null) => a === b || (!!a && !!b && (a.id && b.id ? a.id === b.id : a.steamgriddb_id === b.steamgriddb_id))

/** A game as SteamGridDB has it, or the server's owner made it. It is released at so many seconds since 1970. */
type Found = { id: number; name: string; release_date?: number | null }
const asGame = (f: Found): Game => ({ steamgriddb_id: f.id, name: f.name, release_date: f.release_date ? new Date(f.release_date * 1000).toISOString().slice(0, 10) : null })

const SHORTEST = 2
/** What SteamGridDB has by that name. Until the newest answer is there, the one before it stays. */
function useSearch(server: string, text: string) {
  const [got, setGot] = useState<{ text: string; games: Game[]; error?: string }>({ text: '', games: [] })
  const on = text.length >= SHORTEST
  useEffect(() => {
    if (!on) return setGot({ text: '', games: [] })
    let here = true
    const wait = setTimeout(() => ask<Found[]>(server, '/api/steamgrid/search', { query: { query: text } }).then(
      (all) => { if (here) setGot({ text, games: all.map(asGame) }) },
      (e) => { if (here) setGot({ text, games: [], error: failure(e).text }) }), 250)
    return () => { here = false; clearTimeout(wait) }
  }, [server, text, on])
  return { games: on ? got.games : [], error: on ? got.error : undefined, busy: on && got.text !== text }
}

function Cover({ server, game }: { server: string; game: Game }) {
  const [bad, setBad] = useState(false)
  return game.icon_url && !bad ? <img src={media(server, pathOf(game.icon_url))} alt="" width={22} height={22} loading="lazy" onError={() => setBad(true)} /> : <Icon name="pad" size={18} />
}

type Choosing = {
  server: string; games: Game[] | null; value: Game | null; onChange: (game: Game | null) => void; disabled?: boolean
  /** What having no game is called, and what is there without one if that is something else. */
  none?: string; empty?: string
}

export function GameSelect({ server, games, value, onChange, disabled, none = 'None', empty = none, id, label }: Choosing & { id?: string; label?: string }) {
  const { me } = useLive(server)
  const [open, setOpen] = useState(false)
  // What is typed to find one. Null: nothing yet, and the one that is picked is there.
  const [text, setText] = useState<string | null>(null)
  const [moved, setMoved] = useState<number | null>(null)
  const box = useRef<HTMLInputElement>(null)
  const list = useRef<HTMLDivElement>(null)
  const listId = useId()
  const query = open ? (text ?? '').trim() : ''
  const search = useSearch(server, query)

  const theirs = (games ?? []).filter((g) => g.name.toLowerCase().includes(query.toLowerCase()))
  const more = search.games.filter((f) => !games?.some((g) => g.steamgriddb_id === f.steamgriddb_id))
  const all: (Game | null)[] = [...(query ? [] : [null]), ...theirs, ...more]
  const picked = (g: Game | null) => (g ? sameGame(g, value) : !value && empty === none)
  const at = Math.min(moved ?? Math.max(0, query ? 0 : all.findIndex(picked)), all.length - 1)

  const close = () => { setOpen(false); setText(null); setMoved(null) }
  const show = () => { if (!open) { setOpen(true); box.current?.select() } }
  const pick = (g: Game | null) => { close(); if (!g || !sameGame(g, value)) onChange(g) }

  // It's over everything, a dialog too, and stays with the field when that is scrolled.
  useLayoutEffect(() => {
    if (!open) return
    const menu = list.current!
    menu.showPopover()
    const place = () => {
      const r = box.current!.getBoundingClientRect()
      const [over, under] = [r.top - 13, innerHeight - r.bottom - 13]
      const up = under < 240 && over > under
      const width = Math.min(Math.max(r.width, 290), innerWidth - 16)
      Object.assign(menu.style, {
        width: `${width}px`, left: `${Math.max(8, Math.min(r.left, innerWidth - width - 8))}px`, maxHeight: `${Math.min(330, up ? over : under)}px`,
        top: up ? 'auto' : `${r.bottom + 5}px`, bottom: up ? `${innerHeight - r.top + 5}px` : 'auto',
      })
    }
    place()
    addEventListener('scroll', place, true)
    addEventListener('resize', place)
    return () => { removeEventListener('scroll', place, true); removeEventListener('resize', place) }
  }, [open])
  // What is typed next takes the place of the name that is there.
  useEffect(() => { if (!open && document.activeElement === box.current) box.current?.select() }, [open])
  useEffect(() => { if (open) list.current?.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest' }) }, [open, at, query])

  const keys = (e: KeyboardEvent) => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      if (!open) return show()
      if (all.length) setMoved((at + (e.key === 'ArrowDown' ? 1 : all.length - 1)) % all.length)
    } else if (open && e.key === 'Enter') {
      e.preventDefault()
      if (all.length) pick(all[at])
    } else if (open && e.key === 'Escape') {
      // Only the list, and not the dialog it's in.
      e.preventDefault()
      e.stopPropagation()
      close()
    }
  }
  const option = (g: Game | null, i: number) => (
    <div key={g?.steamgriddb_id ?? 'none'} id={`${listId}-${i}`} role="option" aria-selected={i === at} className={picked(g) ? 'picked' : undefined} onMouseMove={() => { if (i !== at) setMoved(i) }} onClick={() => pick(g)}>
      {g && <Cover server={server} game={g} />}<span>{g?.name ?? none}</span>{g && !g.id && g.release_date && <small>{g.release_date.slice(0, 4)}</small>}
    </div>
  )
  const first = query ? 0 : 1
  const about = search.error ?? (search.busy ? 'Searching…'
    : me?.steamgriddb === false ? (query && all.length ? null : `${query ? 'Nothing matches. ' : ''}Other games can be found here once an administrator sets up SteamGridDB on the server.`)
      : query.length < SHORTEST ? 'Type a name to find any other game.' : all.length ? null : 'Nothing matches.')
  return (
    <>
      <span className="select game-select">
        <input ref={box} id={id} type="text" role="combobox" aria-label={label} aria-autocomplete="list" aria-expanded={open} aria-controls={open ? listId : undefined} aria-activedescendant={open && all.length ? `${listId}-${at}` : undefined}
          autoComplete="off" spellCheck={false} maxLength={200} placeholder="Find a game" disabled={disabled} value={text ?? value?.name ?? empty}
          onFocus={(e) => e.target.select()} onClick={show} onBlur={close} onKeyDown={keys} onChange={(e) => { setOpen(true); setText(e.target.value); setMoved(null) }} />
        <Icon name="down" size={16} />
      </span>
      {open && (
        <div ref={list} popover="manual" className="game-list" onMouseDown={(e) => e.preventDefault()}>
          <div id={listId} role="listbox" aria-label="Games">
            {!query && option(null, 0)}
            {theirs.length > 0 && <h3 role="presentation">On this server</h3>}
            {theirs.map((g, i) => option(g, first + i))}
            {more.length > 0 && <h3 role="presentation">Not on this server yet</h3>}
            {more.map((g, i) => option(g, first + theirs.length + i))}
          </div>
          {about && <p role="status">{about}</p>}
        </div>
      )}
    </>
  )
}

export const GamePicker = ({ hint, ...rest }: Choosing & { hint?: string }) => <Field label="Game" hint={hint}>{(id) => <GameSelect id={id} {...rest} />}</Field>
