import assert from 'node:assert/strict'
import { test } from 'node:test'
import { cutOff, NO_WAY, pause, whyApart } from '../voice/ways.ts'

test('nobody is cut off while the server may still bring them', () => {
  assert.deepEqual(cutOff([2, 3], false, new Set()), [])
  assert.deepEqual(cutOff([2, 3], true, new Set()), [2, 3])
})

test('only who comes neither way is cut off', () => {
  assert.deepEqual(cutOff([2, 3], true, new Set([3, 4])), [2])
  // Someone the server doesn't have is no trouble when they come directly.
  assert.deepEqual(cutOff([], true, new Set()), [])
})

test('the server is tried less and less often', () => {
  const all = Array.from({ length: 8 }, (_, n) => pause(n))
  assert.deepEqual(all, [...all].sort((a, b) => a - b))
  assert.equal(all[7], 300)
})

test('it is said on whose side it is', () => {
  assert.match(whyApart(true), /and theirs can't reach/)
  assert.match(whyApart(false), /and yours can't reach/)
  // Where no voice goes over the server, its ports are nothing to speak of.
  assert.doesNotMatch(whyApart(null), /port/)
  assert.match(NO_WAY, /voice ports/)
})
