import assert from 'node:assert/strict'
import { test } from 'node:test'
import { leftover } from '../src/leftover.ts'

const p = (user: number, is: { sharing?: boolean; watching?: boolean } = {}) => ({ user, muted: false, sharing: false, watching: false, since: 0, ...is })

test('a place in voice from before a crash is given up', () => {
  assert.deepEqual(leftover({ 3: [p(1), p(2)] }, 1, false, []), [{ type: 'voice', on: false }])
  // All of it at once: a screen can only be shared or watched from voice.
  assert.deepEqual(leftover({ 3: [p(1, { sharing: true, watching: true }), p(2, { sharing: true })] }, 1, false, []), [{ type: 'voice', on: false }])
})

test('nothing is said where this account isn\'t in voice', () => {
  for (const inVoice of [false, true]) {
    assert.deepEqual(leftover({}, 1, inVoice, []), [])
    assert.deepEqual(leftover({ 3: [p(2, { watching: true }), p(4, { sharing: true })] }, 1, inVoice, []), [])
    assert.deepEqual(leftover({ 3: [p(2)] }, undefined, inVoice, []), [])
  }
})

test('who is in voice stays there when the connection comes back', () => {
  assert.deepEqual(leftover({ 3: [p(1), p(2, { sharing: true })] }, 1, true, []), [])
  assert.deepEqual(leftover({ 3: [p(1, { watching: true }), p(2, { sharing: true })] }, 1, true, [2]), [])
})

test('a screen that isn\'t watched any more is given up, and the others aren\'t', () => {
  const voice = { 3: [p(1, { watching: true }), p(2, { sharing: true }), p(4, { sharing: true }), p(5)], 6: [p(7, { sharing: true })] }
  assert.deepEqual(leftover(voice, 1, true, [4]), [{ type: 'watch', on: false, user: 2 }])
  assert.deepEqual(leftover(voice, 1, true, []), [{ type: 'watch', on: false, user: 2 }, { type: 'watch', on: false, user: 4 }])
})
