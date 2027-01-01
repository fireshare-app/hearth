import assert from 'node:assert/strict'
import { test } from 'node:test'
import { type About, markOf, noticesOf, tells, withNotices } from '../src/notices.ts'

const n = (about: About, muted = false) => ({ about, muted })

test('a server nobody touched says everything, as it always did', () => {
  for (const kept of [undefined, {}, { other: { muted: true } }]) assert.deepEqual(noticesOf(kept, 'a'), n('all'))
  assert.equal(tells(n('all'), false), true)
  assert.equal(tells(n('all'), true), true)
  assert.deepEqual(markOf(n('all'), true, 0), { count: 0, quiet: false })
  assert.deepEqual(markOf(n('all'), true, 3), { count: 3, quiet: false })
  assert.equal(markOf(n('all'), false, 0), null)
})

test('only mentions: what is for this account, and the rest as a quiet mark', () => {
  assert.equal(tells(n('mentions'), false), false)
  assert.equal(tells(n('mentions'), true), true)
  assert.deepEqual(markOf(n('mentions'), true, 0), { count: 0, quiet: true })
  assert.deepEqual(markOf(n('mentions'), true, 1), { count: 1, quiet: false })
})

test('nothing: only quiet marks', () => {
  assert.equal(tells(n('none'), false), false)
  assert.equal(tells(n('none'), true), false)
  assert.deepEqual(markOf(n('none'), true, 0), { count: 0, quiet: true })
  assert.deepEqual(markOf(n('none'), true, 2), { count: 2, quiet: true })
})

test('a muted server says nothing, whatever else was chosen, and shows only mentions, quietly', () => {
  for (const about of ['all', 'mentions', 'none'] as const) {
    assert.equal(tells(n(about, true), false), false)
    assert.equal(tells(n(about, true), true), false)
    assert.equal(markOf(n(about, true), true, 0), null)
    assert.deepEqual(markOf(n(about, true), true, 2), { count: 2, quiet: true })
  }
})

test('each server has its own, and muting leaves the other choice as it was', () => {
  let kept = withNotices(undefined, 'a', { about: 'mentions' })
  kept = withNotices(kept, 'b', { muted: true })
  kept = withNotices(kept, 'a', { muted: true })
  assert.deepEqual(kept, { a: { muted: true, about: 'mentions' }, b: { muted: true } })
  kept = withNotices(kept, 'a', { muted: false })
  assert.deepEqual(noticesOf(kept, 'a'), n('mentions'))
  assert.deepEqual(noticesOf(kept, 'b'), n('all', true))
})

test('one that is back to how it began isn\'t kept', () => {
  const kept = { a: { muted: true }, b: { about: 'none' as const } }
  assert.deepEqual(withNotices(kept, 'a', { muted: false }), { b: { about: 'none' } })
  assert.deepEqual(withNotices(kept, 'b', { about: 'all' }), { a: { muted: true } })
  assert.deepEqual(kept, { a: { muted: true }, b: { about: 'none' } })
})
