import assert from 'node:assert/strict'
import { test } from 'node:test'
import { type Format, isOn, toggle, type Written } from '../src/format.ts'

/** What is selected is between « and ». */
const of = (t: string): Written => ({ text: t.replace(/[«»]/g, ''), from: t.indexOf('«'), to: t.indexOf('»') - 1 })
const shown = (w: Written | null) => w && `${w.text.slice(0, w.from)}«${w.text.slice(w.from, w.to)}»${w.text.slice(w.to)}`
const turns = (f: Format, from: string, to: string | null) => assert.equal(shown(toggle(of(from), f)), to, `${f}: ${from}`)
/** There, and back again. */
const both = (f: Format, from: string, to: string) => {
  turns(f, from, to)
  turns(f, to, from)
  assert.deepEqual([isOn(of(from), f), isOn(of(to), f)], [false, true])
}

test('on, and off again', () => {
  both('bold', 'a «b» c', 'a **«b»** c')
  both('italic', '«a b»', '*«a b»*')
  both('struck', '«a»', '~~«a»~~')
  both('code', 'run «npm ci» now', 'run `«npm ci»` now')
  both('bold', '*«a»*', '***«a»***')
  both('italic', '**«a»**', '***«a»***')
  both('struck', '**«a»**', '**~~«a»~~**')
  both('code', '**«a»**', '**`«a»`**')
  both('bold', '«これは»', '**«これは»**')
})

test('what is selected needn\'t be exact', () => {
  turns('bold', 'a« b »c', 'a **«b»** c')
  turns('bold', 'un«believ»able', '**«unbelievable»**')
  turns('bold', '«**a**»', '«a»')
  turns('bold', '**one «two»**', 'one «two»')
  turns('bold', 'a/«b»', '**«a/b»**')
  turns('bold', '«a **b** c»', '**«a b c»**')
  turns('bold', '«a **b»** c', '**«a b»** c')
  turns('bold', '«*a* b»', '__«*a* b»__')
  turns('bold', '*«a» b*', '*__«a»__ b*')
  turns('bold', 'see https://a.«example»/b', 'see **«https://a.example/b»**')
  turns('italic', '`a «b» c`', '*«`a b c`»*')
  turns('italic', '**one *«two»***', '**one «two»**')
  turns('code', '«a`b»', '``«a`b»``')
  turns('bold', 'a« »b', null)
})

test('more than one paragraph', () => {
  both('bold', '«a\n\nb c»', '«**a**\n\n**b c**»')
  turns('bold', '«**a**\n\nb»', '«**a**\n\n**b**»')
  turns('bold', '«a\nb»', '**«a\nb»**')
})

test('blocks of code', () => {
  both('block', '«a\n  b»', '```\n«a\n  b»\n```')
  turns('block', 'see «a» ok', 'see \n```\n«a»\n``` ok'.replace('``` ok', '```\n ok'))
  turns('block', 'x\n«  a\nb»\ny', 'x\n```\n«  a\nb»\n```\ny')
  turns('code', '«a\nb»', '```\n«a\nb»\n```')
  turns('block', '**`«a»`**', '```\n«a»\n```')
  turns('block', '```js\n«a»\n```', '«a»')
  turns('block', '```«a»```', '«a»')
  turns('bold', '```\n«a»\n```', null)
  turns('block', '«a ```b``` c»', null)
})

test('quotes', () => {
  both('quote', '«a»', '> «a»')
  both('quote', 'x\na «b» c\ny', 'x\n> a «b» c\ny')
  both('quote', '«a\n\nb»', '> «a\n> \n> b»')
  turns('quote', '**a\n«b»**', '> **a\n> «b»**')
  turns('quote', '```\n«a»\n```', '> ```\n> «a»\n> ```')
  turns('quote', '> «a\nb»', '> «a\n> b»')
  turns('quote', '> a\n> «b»\nc', 'a\n«b»\nc')
  turns('quote', '« »', null)
})

test('around blocks of code', () => {
  both('bold', '«a\n```\nb\n```\nc»', '«**a**\n```\nb\n```\n**c**»')
})

test('within quotes', () => {
  both('bold', '> «a»', '> **«a»**')
  both('bold', 'x\n> a\n> b «c»\ny', 'x\n> a\n> b **«c»**\ny')
  both('code', '> run «a»', '> run `«a»`')
  both('block', '> «a\n> b»', '> ```\n> «a\n> b»\n> ```')
  turns('bold', '> «a\n> \n> b»', '> «**a**\n> \n> **b**»')
  turns('bold', '> «a\nb»', '> «**a**\n**b**»')
  turns('bold', '> «**a**\n**b**»', '> «a\nb»')
})

test('quick enough to do while someone selects', () => {
  const from = performance.now()
  for (const part of ['*a ', '**a** ', '_a *b ', 'word ', '`a` ', '> a\n', '> a\nb\n', 'a\n\n', '```a```b ']) {
    const text = part.repeat(4000 / part.length)
    for (const f of ['bold', 'italic', 'struck', 'quote', 'code', 'block'] as const) toggle({ text, from: 10, to: text.length - 10 }, f)
  }
  const took = performance.now() - from
  assert.ok(took < 1000, `took ${took} ms`)
})
