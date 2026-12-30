// Unit tests for scripts/release.mjs. Run: node --test scripts/
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { appendFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { test } from 'node:test'

import {
  MAX_BODY,
  classify,
  collect,
  compare,
  imageTags,
  main,
  nextCandidate,
  parseLog,
  parseTag,
  previousTag,
  renderNotes,
} from './release.mjs'

test('only vX.Y.Z and vX.Y.Z-rc.N are release tags', () => {
  assert.deepEqual(parseTag('v0.1.0'), { tag: 'v0.1.0', core: [0, 1, 0], rc: null })
  assert.deepEqual(parseTag('v1.20.3-rc.12'), { tag: 'v1.20.3-rc.12', core: [1, 20, 3], rc: 12 })
  for (const bad of ['0.1.0', 'v0.1', 'v0.1.0-beta.1', 'v0.1.0-rc1', 'v0.1.0+x', 'v0.1.0\nv9.9.9', 'vendor']) {
    assert.equal(parseTag(bad), null, bad)
  }
})

test('versions sort by number, a candidate below its release', () => {
  const order = ['v0.1.0-rc.2', 'v0.10.0', 'v0.1.0', 'v0.2.0-rc.1', 'v0.1.0-rc.10', 'v0.1.1']
  const sorted = order.map(parseTag).sort(compare).map((p) => p.tag)
  assert.deepEqual(sorted, ['v0.1.0-rc.2', 'v0.1.0-rc.10', 'v0.1.0', 'v0.1.1', 'v0.2.0-rc.1', 'v0.10.0'])
  assert.equal(compare(parseTag('v0.1.0'), parseTag('v0.1.0')), 0)
})

test('a candidate gets its own tag only', () => {
  assert.deepEqual(imageTags('v0.1.0-rc.1', ['v0.1.0-rc.1']), ['0.1.0-rc.1'])
  assert.deepEqual(imageTags('v0.2.0-rc.3', ['v0.1.0', 'v0.2.0-rc.3']), ['0.2.0-rc.3'])
})

test('the newest release gets :X.Y.Z, :X.Y and :latest', () => {
  assert.deepEqual(imageTags('v0.1.0', ['v0.1.0-rc.1', 'v0.1.0']), ['0.1.0', '0.1', 'latest'])
  // A later candidate is not a release, so it takes nothing away.
  assert.deepEqual(imageTags('v0.1.0', ['v0.1.0', 'v0.2.0-rc.1']), ['0.1.0', '0.1', 'latest'])
  // The tag itself need not be in the list (dry runs).
  assert.deepEqual(imageTags('v0.1.1', ['v0.1.0']), ['0.1.1', '0.1', 'latest'])
})

test('an older release never takes :latest or :X.Y back', () => {
  // A fix on the 0.1 line after 0.2.0: newest 0.1.x, but not the newest release.
  assert.deepEqual(imageTags('v0.1.3', ['v0.1.2', 'v0.1.3', 'v0.2.0']), ['0.1.3', '0.1'])
  // The workflow run again for an old tag moves nothing but its own tag.
  assert.deepEqual(imageTags('v0.1.2', ['v0.1.2', 'v0.1.3', 'v0.2.0']), ['0.1.2'])
  assert.throws(() => imageTags('main', []), /not vX\.Y\.Z/)
})

test('notes start after the previous candidate, or the previous release', () => {
  const all = ['v0.1.0-rc.1', 'v0.1.0-rc.2', 'v0.1.0', 'v0.1.1', 'v0.2.0-rc.1', 'nightly']
  assert.equal(previousTag('v0.1.0-rc.1', all), null)
  assert.equal(previousTag('v0.1.0-rc.2', all), 'v0.1.0-rc.1')
  // A release holds everything its candidates did.
  assert.equal(previousTag('v0.1.0', all), null)
  assert.equal(previousTag('v0.1.1', all), 'v0.1.0')
  assert.equal(previousTag('v0.2.0-rc.1', all), 'v0.1.1')
  assert.equal(previousTag('v0.2.0', all), 'v0.1.1')
})

test('a merge commit gives the PR title, a squash its subject', () => {
  const log = [
    'a'.repeat(40) + '\x1fMerge pull request #710 from gx1400/hermes/245-stream-names\x1f\nstream: talkgroup names (#245 part A1)\n\nmore\n',
    'b'.repeat(40) + '\x1ffix(web): Try again (#552) (#916)\x1f',
    'c'.repeat(40) + '\x1fMerge pull request #12 from someone/branch\x1f',
    'd'.repeat(40) + '\x1fInitial scaffold\x1fbody',
    `${'e'.repeat(40)}\x1fMerge ${'1'.repeat(40)} into ${'2'.repeat(40)}\x1f`,
  ].join('\x1e\n')
  assert.deepEqual(parseLog(`${log}\x1e\n`), [
    { sha: 'a'.repeat(40), pr: 710, title: 'stream: talkgroup names (#245 part A1)' },
    { sha: 'b'.repeat(40), pr: 916, title: 'fix(web): Try again (#552)' },
    { sha: 'c'.repeat(40), pr: 12, title: 'someone/branch' },
    { sha: 'd'.repeat(40), pr: null, title: 'Initial scaffold' },
  ])
  assert.deepEqual(parseLog(''), [])
})

test('titles sort into four groups', () => {
  const cases = {
    'fix(web): Try again on a System section (#552)': 'fix',
    'Fix #671: Network logins draws the YSF picker': 'fix',
    'Fixes the clock': 'fix',
    'Fixture data for the simulator': 'feature',
    'Links: where a link returns (#610 part A)': 'feature',
    'feat: one version everywhere (#420 part A)': 'feature',
    'test(ux): pin the pressed row (#857)': 'internal',
    'CI: run the UX suite as 4 shards (#911)': 'internal',
    'docs(deploy): say what the pre-check misses': 'internal',
    'chore(g4klx): re-pin the artifact': 'internal',
    'Bump tokio from 1.50 to 1.51': 'internal',
    'feat(config)!: rename [mqtt] bind': 'action',
    'BREAKING: the stream drops v0 frames': 'action',
  }
  for (const [title, group] of Object.entries(cases)) assert.equal(classify(title), group, title)
  // An upgrade note outranks the title.
  assert.equal(classify('fix(mqtt): the broker requires a login (#594)', true), 'action')
})

const entries = [
  { sha: '1'.repeat(40), pr: 5, title: 'The MQTT broker requires a login (#594)' },
  { sha: '2'.repeat(40), pr: 4, title: 'Links: Keep after restart' },
  { sha: '3'.repeat(40), pr: 3, title: 'fix(web): <b>bold</b> & thanks @someone' },
  { sha: '4'.repeat(40), pr: 2, title: 'test(ux): a budget' },
  { sha: '5'.repeat(40), pr: null, title: 'A direct commit' },
]

test('release notes group the changes and name the image', () => {
  const notes = renderNotes({
    tag: 'v0.2.0',
    previous: 'v0.1.1',
    entries,
    upgradeNoteShas: new Set(['1'.repeat(40)]),
    image: 'ghcr.io/gx1400/ferrospot',
    digest: 'sha256:abc',
    tags: ['0.2.0', '0.2', 'latest'],
    repo: 'gx1400/FerroSpot',
  })
  assert.match(notes, /^FerroSpot 0\.2\.0: 5 changes since v0\.1\.1\.\n/)
  const section = (heading) => notes.split(/^## /m).find((s) => s.startsWith(heading)) ?? ''
  assert.match(section('Action needed'), /- The MQTT broker requires a login \(#594\) \(PR #5\)/)
  assert.match(section('Action needed'), /\[upgrade notes\]\(https:\/\/github\.com\/gx1400\/FerroSpot\/blob\/v0\.2\.0\/docs\/upgrade-notes\.md\)/)
  assert.match(section('Features and changes'), /- Links: Keep after restart \(PR #4\)\n- A direct commit \(5555555\)/)
  // No HTML from a title, and no mention that would notify someone.
  assert.match(section('Fixes'), /- fix\(web\): &lt;b>bold&lt;\/b> &amp; thanks @&#8203;someone \(PR #3\)/)
  assert.match(section('Fixes'), /<details><summary>Tests, CI and docs \(1\)<\/summary>\n\n- test\(ux\): a budget \(PR #2\)\n\n<\/details>/)
  assert.match(section('Image'), /- `ghcr\.io\/gx1400\/ferrospot:0\.2\.0`\n- `ghcr\.io\/gx1400\/ferrospot:0\.2`\n- `ghcr\.io\/gx1400\/ferrospot:latest`\n\nDigest `sha256:abc`/)
  assert.match(notes, /\*\*Full list of changes:\*\* https:\/\/github\.com\/gx1400\/FerroSpot\/compare\/v0\.1\.1\.\.\.v0\.2\.0\n$/)
})

test('a candidate, a first tag and a dry run say so', () => {
  const rc = renderNotes({ tag: 'v0.1.0-rc.2', previous: 'v0.1.0-rc.1', entries: entries.slice(1) })
  assert.match(rc, /^Release candidate 2 of FerroSpot 0\.1\.0, for testing: 4 changes since v0\.1\.0-rc\.1\./)
  assert.match(rc, /## Action needed\n\nNone\. Updating needs no manual step\./)
  assert.doesNotMatch(rc, /## Image|Full list/)

  const first = renderNotes({ tag: 'v0.1.0-rc.1', previous: null, entries, repo: 'o/r' })
  assert.match(first, /5 changes up to this first tag\./)
  assert.match(first, /This is the first tag\. For a hotspot that already runs a `:main` build, the \[upgrade notes\]/)
  assert.doesNotMatch(first, /Full list/)

  const dry = renderNotes({ tag: 'v0.1.0-rc.3', previous: 'v0.1.0-rc.2', entries: [], repo: 'o/r', dryRun: true })
  assert.match(dry, /^> Dry run: what a tag `v0\.1\.0-rc\.3` on this commit would publish\. Nothing was created\./)
  // The tag doesn't exist, so no link may point at it.
  assert.doesNotMatch(dry, /https:/)
  assert.doesNotMatch(dry, /## Features|## Fixes|<details>/)
})

test('notes too long for GitHub fold the internal list to a count', () => {
  const many = Array.from({ length: 1500 }, (_, i) => ({ sha: String(i).padStart(40, '0'), pr: i, title: `test: ${'x'.repeat(80)}` }))
  const notes = renderNotes({ tag: 'v0.2.0', previous: 'v0.1.0', entries: [...entries, ...many] })
  assert.ok(notes.length < MAX_BODY)
  assert.match(notes, /Tests, CI and docs \(1501\): see the full list of changes below\./)
  assert.match(notes, /- Links: Keep after restart \(PR #4\)/)
})

test('the next candidate follows Cargo.toml and the tags that exist', () => {
  const cargo = '[workspace]\nmembers = []\n\n[workspace.package]\nedition = "2024"\nversion = "0.2.0"\n\n[workspace.dependencies]\nx = { version = "9.9.9" }\n'
  assert.equal(nextCandidate(cargo, []), 'v0.2.0-rc.1')
  assert.equal(nextCandidate(cargo, ['v0.1.0-rc.7', 'v0.2.0-rc.1', 'v0.2.0-rc.2', '']), 'v0.2.0-rc.3')
  assert.throws(() => nextCandidate('[package]\nversion = "0.2.0"\n', []), /no X\.Y\.Z version/)
})

// A real repository: main with merged branches, tags, and an upgrade note.
function fixtureRepo() {
  const dir = mkdtempSync(path.join(tmpdir(), 'fsp-release-'))
  const git = (...args) =>
    execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@example.invalid', '-c', 'commit.gpgsign=false', '-c', 'tag.gpgsign=false', ...args], {
      cwd: dir,
      encoding: 'utf8',
    })
  const merge = (n, title, file = `f${n}`, text = 'x\n') => {
    git('checkout', '-q', '-b', `b${n}`)
    mkdirSync(path.dirname(path.join(dir, file)), { recursive: true })
    appendFileSync(path.join(dir, file), text)
    git('add', '-A')
    git('commit', '-q', '-m', `work ${n}`)
    git('checkout', '-q', 'main')
    git('merge', '-q', '--no-ff', '-m', `Merge pull request #${n} from o/b${n}\n\n${title}`, `b${n}`)
  }
  git('init', '-q', '-b', 'main')
  writeFileSync(path.join(dir, 'Cargo.toml'), '[workspace.package]\nversion = "0.1.0"\n')
  git('add', '-A')
  git('commit', '-q', '-m', 'Initial scaffold')
  merge(1, 'Upgrade notes page', 'docs/upgrade-notes.md', '# Upgrade notes\n')
  git('tag', 'v0.1.0-rc.1')
  merge(2, 'fix(web): a fix (#9)')
  merge(3, 'The broker requires a login (#594)', 'docs/upgrade-notes.md', '## a note\n')
  git('tag', 'v0.1.0-rc.2')
  merge(4, 'Links: Keep after restart')
  return { dir, git }
}

test('collect reads tags, merged PRs and upgrade notes from git', () => {
  const { dir, git } = fixtureRepo()
  try {
    const rc2 = collect({ tag: 'v0.1.0-rc.2', head: 'refs/tags/v0.1.0-rc.2^{commit}', cwd: dir })
    assert.equal(rc2.previous, 'v0.1.0-rc.1')
    assert.deepEqual(rc2.entries.map((e) => [e.pr, e.title]), [
      [3, 'The broker requires a login (#594)'],
      [2, 'fix(web): a fix (#9)'],
    ])
    assert.deepEqual([...rc2.upgradeNoteShas], [rc2.entries[0].sha])
    assert.deepEqual(rc2.tags, ['0.1.0-rc.2'])

    // The first tag: everything, and the page's first commit is not a note.
    const rc1 = collect({ tag: 'v0.1.0-rc.1', head: 'v0.1.0-rc.1', cwd: dir })
    assert.equal(rc1.previous, null)
    assert.deepEqual(rc1.entries.map((e) => e.pr), [1, null])
    assert.equal(rc1.upgradeNoteShas.size, 0)

    const lines = []
    const io = { cwd: dir, out: (s) => lines.push(s), err: (s) => lines.push(`ERR ${s}`) }
    assert.equal(main(['notes', 'v0.1.0-rc.2', '--image', 'ghcr.io/o/r', '--digest', 'sha256:d', '--repo', 'o/r'], io), 0)
    assert.match(lines[0], /## Action needed\n\n- The broker requires a login \(#594\) \(PR #3\)/)
    assert.match(lines[0], /## Fixes\n\n- fix\(web\): a fix \(#9\) \(PR #2\)/)
    assert.match(lines[0], /- `ghcr\.io\/o\/r:0\.1\.0-rc\.2`\n\nDigest `sha256:d`/)

    lines.length = 0
    assert.equal(main(['dry-run', '--image', 'ghcr.io/o/r'], io), 0)
    assert.match(lines[0], /^> Dry run: what a tag `v0\.1\.0-rc\.3` on this commit/)
    assert.match(lines[0], /1 change since v0\.1\.0-rc\.2[\s\S]*- Links: Keep after restart \(PR #4\)/)

    git('tag', 'v0.1.0')
    lines.length = 0
    assert.equal(main(['tags', 'v0.1.0', '--image', 'ghcr.io/o/r'], io), 0)
    assert.deepEqual(lines, ['ghcr.io/o/r:0.1.0', 'ghcr.io/o/r:0.1', 'ghcr.io/o/r:latest'])
    lines.length = 0
    assert.equal(main(['tags', 'v0.1.0-rc.2'], io), 0)
    assert.deepEqual(lines, ['0.1.0-rc.2'])
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('bad input fails without output on stdout', () => {
  const { dir } = fixtureRepo()
  try {
    const out = []
    const errs = []
    const io = { cwd: dir, out: (s) => out.push(s), err: (s) => errs.push(s) }
    assert.equal(main(['tags', 'main'], io), 1)
    assert.match(errs[0], /release\.mjs: tag 'main' is not vX\.Y\.Z or vX\.Y\.Z-rc\.N/)
    // A tag that isn't in the repository.
    assert.equal(main(['notes', 'v0.3.0'], io), 1)
    for (const argv of [[], ['tags'], ['notes'], ['notes', 'v0.1.0', '--bogus'], ['dry-run', 'extra'], ['publish', 'v0.1.0']]) {
      assert.equal(main(argv, io), 2, argv.join(' '))
    }
    assert.deepEqual(out, [])
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})
