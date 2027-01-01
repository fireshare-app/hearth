import assert from 'node:assert/strict'
import { test } from 'node:test'
import { bare, linksIn, plain, read, spaced, without, type Mark } from '../src/marks.ts'

const TAGS = { bold: 'b', italic: 'i', struck: 's', link: 'a', code: 'c', block: 'pre', quote: 'q' }
const show = (marks: Mark[]): string => marks.map((m) => (m.is === 'text' ? m.text : `<${TAGS[m.is]}>${'in' in m ? show(m.in) : m.text}</${TAGS[m.is]}>`)).join('')
const shows = (text: string, as: string) => assert.equal(show(read(text)), as, text)
const stays = (...texts: string[]) => { for (const t of texts) shows(t, t) }

test('bold, italic and struck out', () => {
  shows('a **b** c', 'a <b>b</b> c')
  shows('*a* and _b_', '<i>a</i> and <i>b</i>')
  shows('__a b__, ~~c~~!', '<b>a b</b>, <s>c</s>!')
  shows('***a***', '<b><i>a</i></b>')
  shows('**one *two***', '<b>one <i>two</i></b>')
  shows('*one **two***', '<i>one <b>two</b></i>')
  shows('*one **two** three*', '<i>one <b>two</b> three</i>')
  shows('~~**_a_**~~', '<s><b><i>a</i></b></s>')
  shows('**two\nlines**', '<b>two\nlines</b>')
  shows('*...sighs*', '<i>...sighs</i>')
  shows('**!!!**', '<b>!!!</b>')
  shows('これは**太字**です', 'これは<b>太字</b>です')
  shows('**🎉**', '<b>🎉</b>')
})

test('what only looks like it stays text', () => {
  stays('2*3*4', '2 * 3 * 4', '2**3**4', 'snake_case_name', 'some_file_v2.mp4', 'C:\\_old\\_new', '/home/_a_/b', 'src/*/a/*')
  stays('¯\\_(ツ)_/¯', '-_- no -_-', '^_^ hi ^_^', '>_< a >_<', '*_*', 'T_T', 'f**k this sh**', '****', '~~~', '~5 or ~6', '(*) one (*)')
  stays('**not closed', '* one\n* two', '*a\n\nb*', '** a **', '**', '', '_')
})

test('nothing that gets in the way', () => {
  stays('# Big', '## Big', '- one\n- two', '1. one', '---', '[here](there)', '![x](y)', '<b>x</b>', '| a | b |\n|---|---|')
  shows('[my bank](https://evil.example)', '[my bank](<a>https://evil.example</a>)')
})

test('code', () => {
  shows('run `npm **ci**` now', 'run <c>npm **ci**</c> now')
  shows('``a ` b``, `` `x` ``', '<c>a ` b</c>, <c>`x`</c>')
  shows('`https://a.example`', '<c>https://a.example</c>')
  shows('**`a`**', '<b><c>a</c></b>')
  shows('*a `*` b*', '<i>a <c>*</c> b</i>')
  stays('don`t and can`t', '`a\nb`', '` `', '``', '`')
})

test('blocks of code', () => {
  shows('```\na\n  b\n```', '<pre>a\n  b</pre>')
  shows('see:\n```js\nlet a = `b`\n\n\n*c*\n```\nok', 'see:\n<pre>let a = `b`\n\n\n*c*</pre>ok')
  shows('```\n  a\nb\n```', '<pre>  a\nb</pre>')
  shows('```one line```', '<pre>one line</pre>')
  shows('```c++\n```', '<pre>c++</pre>')
  shows('**a ```b``` c**', '**a <pre>b</pre> c**')
  stays('```', '```\na', '``````', '```\n```')
})

test('quotes', () => {
  shows('> said', '<q>said</q>')
  shows('> **a**\n> b\nno', '<q><b>a</b>\nb</q>no')
  shows('so:\n> a\n>\n> b\n\nno', 'so:\n<q>a\n\nb</q>\nno')
  shows('> a\n>', '<q>a</q>')
  shows('> > a', '<q>> a</q>')
  shows('> ```\n>   a\n> ```\n> b', '<q><pre>  a</pre>b</q>')
  shows('```\n> a\n```', '<pre>> a</pre>')
  shows('**a\n> b**', '**a\n<q>b**</q>')
  shows('> **a\nb**', '<q>**a</q>b**')
  stays('>said', '>_< no', '>:(', '>', '> ', '>\n>', 'a > b', ' > a', '>>> a')
})

test('links', () => {
  shows('https://a.example/x_y_z/*b*?c=~~d~~ _e_', '<a>https://a.example/x_y_z/*b*?c=~~d~~</a> <i>e</i>')
  shows('**https://a.example**', '<b><a>https://a.example</a></b>')
  shows('**(https://a.example)**', '<b>(<a>https://a.example</a>)</b>')
  shows('*see https://a.example/x_y.*', '<i>see <a>https://a.example/x_y</a>.</i>')
  assert.deepEqual(linksIn(read('**https://a.example** `https://b.example` https://a.example https://c.example')), ['https://a.example', 'https://c.example'])
  assert.equal(show(bare('**a** https://a.example.')), '**a** <a>https://a.example</a>.')
})

test('links that are taken out leave no gaps, and code as it was', () => {
  const left = (text: string) => show(without(read(text), new Set(['https://a.example'])))
  assert.equal(left('https://a.example'), '')
  assert.equal(left('**https://a.example**'), '')
  assert.equal(left('look https://a.example\n\nnice'), 'look\n\nnice')
  assert.equal(left('a\n\nhttps://a.example\n\nb https://c.example'), 'a\n\nb <a>https://c.example</a>')
  assert.equal(left('> see https://a.example\n\nhttps://a.example nice'), '<q>see <a>https://a.example</a></q>\n nice')
  assert.equal(left('https://a.example\n```\na\n\n\n\nhttps://a.example\n```'), '<pre>a\n\n\n\nhttps://a.example</pre>')
})

test('words alone', () => {
  assert.equal(plain(read('**a** `b` ~~_c_~~ https://a.example')), 'a b c https://a.example')
  assert.equal(plain(read('_@a_ **@a**'), (text, before) => `[${before}|${text}]`), '[_|@a][_| ][*|@a]')
  assert.equal(plain(read('> a *b*\nno\n```\nc\n```\nd')), '“a b”\nno\nc\nd')
})

test('tabs', () => {
  assert.equal(spaced('a\n\tb', 20), 'a\n    b')
  assert.equal(spaced('a\n\tb', 5), 'a\n b')
})

test('nobody can hold the app up with one', () => {
  const from = performance.now()
  for (const part of ['*', '*a ', '**a ', '*a_b ', '_a *b ~~c **d ', '`', '`a``', '```a', '*_', '*a `b ', '(*a', '\n *a', 'https://a*', '***a ** b* ', '> a\n', '>\n', '> ', '> *a\n\n', '*a\n> b\n']) read(part.repeat(20_000 / part.length))
  const took = performance.now() - from
  assert.ok(took < 2000, `took ${took} ms`)
})
