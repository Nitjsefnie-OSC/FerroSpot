// Unit tests for scripts/decisions.mjs. Run: node --test scripts/
import assert from 'node:assert/strict'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'

import { analyse, main, renderIndex } from './decisions.mjs'

const file = (name, topic = 'A topic') => {
  const n = name.slice(0, 4)
  return { name, text: `# ${n} · ${topic}\n\n**Decision:** x\n\n**Why:** y\n` }
}
const good = () => [file('0001-one.md', 'One'), file('0002-two.md', 'Two')]

test('a clean set passes and names the next free number', () => {
  const { decisions, errors, next } = analyse(good())
  assert.deepEqual(errors, [])
  assert.deepEqual(
    decisions.map((d) => [d.number, d.topic]),
    [
      [1, 'One'],
      [2, 'Two'],
    ],
  )
  assert.equal(next, 3)
})

test('a gap is fine: a number held by an open PR stays free on main', () => {
  const { errors, next } = analyse([file('0001-one.md'), file('0003-three.md')])
  assert.deepEqual(errors, [])
  assert.equal(next, 4)
})

test('the index links each file, sorted by number, and escapes pipes in topics', () => {
  const entries = [file('0002-b.md', 'B | c'), file('0001-a.md', 'A, see [UX](../ux.md#x)')]
  assert.equal(
    renderIndex(analyse(entries).decisions),
    [
      '| # | Topic |',
      '|---|---|',
      '| [1](docs/decisions/0001-a.md) | A, see [UX](../ux.md#x) |',
      '| [2](docs/decisions/0002-b.md) | B \\| c |',
    ].join('\n'),
  )
})

test('two files with one number fail, naming both and the next free number', () => {
  const { errors, next } = analyse([...good(), file('0002-other.md')])
  assert.equal(next, 3)
  assert.deepEqual(errors, [
    'decision 2 is taken by more than one file: docs/decisions/0002-other.md, docs/decisions/0002-two.md; keep the one already on main and renumber the other (its file name and its heading)',
  ])
})

test('a file name whose number disagrees with its heading fails', () => {
  const { errors } = analyse([file('0001-one.md'), { name: '0002-two.md', text: '# 0003 · Two\n' }])
  assert.deepEqual(errors, ['docs/decisions/0002-two.md: the file name says 0002 but the heading says 0003; make them agree'])
})

test('a malformed heading fails', () => {
  for (const first of ['# 1 · One', '0001 · One', '# 0001 - One', '# 0001 · ', '## 0001 · One', '']) {
    const { errors } = analyse([{ name: '0001-one.md', text: `${first}\n\nbody\n` }])
    assert.deepEqual(errors, [
      `docs/decisions/0001-one.md: the first line must be \`# 0001 · Topic\`, found: ${JSON.stringify(first)}`,
    ])
  }
  assert.deepEqual(analyse([{ name: '0001-one.md', text: '# 0001 · One\r\nbody' }]).errors, [])
})

test('a badly named file fails', () => {
  for (const name of ['1-one.md', '0001_one.md', '0001-One.md', '0001-.md', '0001-one.txt', 'next-one.md']) {
    const { errors } = analyse([{ name, text: '# 0001 · One\n' }])
    assert.equal(errors.length, 1, name)
    assert.match(errors[0], /a decision file is named NNNN-slug\.md/)
  }
})

test('merge conflict markers fail; a heading underline does not', () => {
  const text = '# 0001 · One\n\n<<<<<<< HEAD\na\n=======\nb\n>>>>>>> main\n'
  assert.deepEqual(analyse([{ name: '0001-one.md', text }]).errors, [
    'docs/decisions/0001-one.md holds merge conflict markers',
  ])
  assert.deepEqual(analyse([{ name: '0001-one.md', text: '# 0001 · One\n\nPart\n=======\n' }]).errors, [])
})

test('an empty set gives 1 as the next free number', () => {
  assert.deepEqual(analyse([]), { decisions: [], errors: [], next: 1 })
})

function repo(entries) {
  const root = mkdtempSync(path.join(tmpdir(), 'decisions-'))
  mkdirSync(path.join(root, 'docs/decisions'), { recursive: true })
  for (const { name, text } of entries) writeFileSync(path.join(root, 'docs/decisions', name), text)
  return root
}

function run(argv, root) {
  const out = []
  const err = []
  const code = main(argv, { root, log: (s) => out.push(s), error: (s) => err.push(s) })
  return { code, out: out.join('\n'), err: err.join('\n') }
}

test('main prints the index, and --check passes a clean set', () => {
  const root = repo(good())
  try {
    let r = run([], root)
    assert.equal(r.code, 0)
    assert.match(r.out, /\| \[2\]\(docs\/decisions\/0002-two\.md\) \| Two \|/)
    assert.match(r.out, /The next decision number is 3, unless an open PR already holds it\./)
    r = run(['--check'], root)
    assert.equal(r.code, 0)
    assert.equal(
      r.out,
      'decisions: 2 files in docs/decisions/, no number taken twice. The next decision number is 3, unless an open PR already holds it.',
    )
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
})

test('main fails on a duplicate, with or without --check', () => {
  const root = repo([...good(), file('0002-dup.md')])
  try {
    for (const argv of [[], ['--check']]) {
      const r = run(argv, root)
      assert.equal(r.code, 1)
      assert.match(r.err, /decisions: 1 problem:/)
      assert.match(r.err, /decision 2 is taken by more than one file/)
      assert.match(r.err, /The next decision number is 3,/)
      assert.equal(r.out, '')
    }
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
})

test('main ignores subdirectories and rejects unknown arguments', () => {
  const root = repo(good())
  try {
    mkdirSync(path.join(root, 'docs/decisions/sub'))
    assert.equal(run(['--check'], root).code, 0)
    const r = run(['--fix'], root)
    assert.equal(r.code, 2)
    assert.match(r.err, /unknown argument: --fix/)
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
})

test('main reports a missing docs/decisions/', () => {
  const root = mkdtempSync(path.join(tmpdir(), 'decisions-'))
  try {
    const r = run(['--check'], root)
    assert.equal(r.code, 1)
    assert.match(r.err, /docs\/decisions\/ is missing/)
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
})

test("this repo's decision files pass --check", () => {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
  const r = run(['--check'], root)
  assert.equal(r.err, '')
  assert.equal(r.code, 0)
})
