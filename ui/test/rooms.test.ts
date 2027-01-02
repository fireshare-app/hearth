import assert from 'node:assert/strict'
import { test } from 'node:test'
import { goneFrom, typingLine, without } from '../src/rooms.ts'
import type { Room } from '../src/types.ts'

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
