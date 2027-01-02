import assert from 'node:assert/strict'
import { test } from 'node:test'
import { goneFrom, missed, roomTrouble, typingLine, without } from '../src/rooms.ts'
import type { Me, Room } from '../src/types.ts'

const room = (id: number): Room => ({ id, kind: 'text', name: `r${id}`, topic: null, position: id, people_limit: null })

test('a deleted room takes what was kept of it along, and only that', () => {
  const gone = goneFrom([room(1), room(2), room(3)], [room(3), room(1), room(4)])
  assert.deepEqual(gone, [2])
  assert.deepEqual(without({ 1: 'a', 2: 'b', 3: 'c' }, gone), { 1: 'a', 3: 'c' })
  assert.deepEqual(goneFrom([], [room(1)]), [])
})

test('who is typing', () => {
  const says = (...names: string[]) => typingLine(names)
  assert.equal(says(), '')
  assert.equal(says('Ana'), 'Ana is typing...')
  assert.equal(says('Ana', 'Ben'), 'Ana and Ben are typing...')
  assert.equal(says('Ana', 'Ben', 'Cy'), 'Ana, Ben and Cy are typing...')
  assert.equal(says('Ana', 'Ben', 'Cy', 'Di'), 'Ana, Ben and 2 others are typing...')
  assert.equal(says('Ana', 'Ben', 'Cy', 'Di', 'Eve'), 'Ana, Ben and 3 others are typing...')
})

const me = { id: 1, name: 'Ana' } as Me
const first = { status: 'connecting', blocked: false, misses: 0 } as const

test('a first connection that keeps failing is said, and not waited for without end', () => {
  const once = missed(first, false)
  assert.equal(once.status, 'connecting')
  const thrice = missed(missed(once, false), false)
  assert.equal(thrice.status, 'offline')
  assert.equal(roomTrouble({ ...once, me, rooms: [] }), null)
  assert.equal(roomTrouble({ ...thrice, me, rooms: [] }), 'failed')
  // The server itself was never reached: that is not about its rooms.
  assert.equal(roomTrouble({ ...thrice, me: null, rooms: [] }), null)
})

test('blocked WebSockets are said at once', () => {
  const blocked = missed(first, true)
  assert.equal(roomTrouble({ ...blocked, me, rooms: [] }), 'blocked')
  assert.equal(roomTrouble({ ...blocked, me, rooms: [room(1)] }), 'blocked')
})

test('a connection lost for a moment is only tried again', () => {
  const lost = missed({ status: 'online', blocked: false, misses: 0 }, false)
  assert.equal(lost.status, 'offline')
  assert.equal(roomTrouble({ ...lost, me, rooms: [room(1)] }), null)
})

test('a server without rooms has no trouble with them', () => {
  const none = missed({ status: 'no_rooms', blocked: false, misses: 9 }, true)
  assert.equal(none.status, 'no_rooms')
  assert.equal(roomTrouble({ ...none, me, rooms: [] }), null)
})
