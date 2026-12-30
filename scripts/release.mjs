#!/usr/bin/env node
// Release tags and release notes (#420, decisions 86 and 143). The image
// workflow runs this on a `v*` tag; nothing here is typed by hand.
//
// Usage:
//   node scripts/release.mjs tags <tag> [--image <name>]
//       The image tags the release gets, one per line: `:X.Y.Z-rc.N` for a
//       candidate; `:X.Y.Z` for a release, with `:X.Y` and `:latest` only
//       while no newer release tag exists.
//   node scripts/release.mjs notes <tag> [--head <rev>] [--image <name>]
//                                  [--digest <sha256:…>] [--repo <owner/name>]
//       The release notes as Markdown: the pull requests merged since the
//       previous tag, grouped. <rev> defaults to the tag.
//   node scripts/release.mjs dry-run [--image <name>] [--repo <owner/name>]
//       Both, for HEAD as if it were the next candidate of Cargo.toml's
//       version. Pull request runs print it; it creates nothing.
//
// Run from the repo root, in a clone with all history and tags.
// Exit status: 0 fine, 1 failed, 2 usage error.

import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const TAG = /^v(\d+)\.(\d+)\.(\d+)(?:-rc\.(\d+))?$/
// GitHub refuses a release body over 125,000 characters.
export const MAX_BODY = 120_000
export const UPGRADE_NOTES = 'docs/upgrade-notes.md'

/** `vX.Y.Z` or `vX.Y.Z-rc.N` as { tag, core: [X, Y, Z], rc: N | null }, else null. */
export function parseTag(tag) {
  const m = TAG.exec(tag)
  if (!m) return null
  return { tag, core: [Number(m[1]), Number(m[2]), Number(m[3])], rc: m[4] === undefined ? null : Number(m[4]) }
}

/** SemVer order for the two shapes above: a candidate sorts below its release. */
export function compare(a, b) {
  for (let i = 0; i < 3; i += 1) {
    if (a.core[i] !== b.core[i]) return a.core[i] - b.core[i]
  }
  if (a.rc === b.rc) return 0
  if (a.rc === null) return 1
  if (b.rc === null) return -1
  return a.rc - b.rc
}

const parsed = (tags) => tags.map(parseTag).filter(Boolean)
const must = (tag) => {
  const p = parseTag(tag)
  if (!p) throw new Error(`tag '${tag}' is not vX.Y.Z or vX.Y.Z-rc.N`)
  return p
}

/**
 * The image tags for `tag`, given every tag in the repo. `:X.Y` and `:latest`
 * follow the newest release, so they are left out when a newer one exists
 * (a 0.1.3 fix after 0.2.0 moves neither `:latest` nor, after 0.1.4, `:0.1`).
 */
export function imageTags(tag, allTags) {
  const p = must(tag)
  const version = tag.slice(1)
  if (p.rc !== null) return [version]
  const newer = parsed(allTags).filter((o) => o.rc === null && compare(o, p) > 0)
  const out = [version]
  if (!newer.some((o) => o.core[0] === p.core[0] && o.core[1] === p.core[1])) {
    out.push(`${p.core[0]}.${p.core[1]}`)
  }
  if (newer.length === 0) out.push('latest')
  return out
}

/**
 * The tag the notes start after, or null for the first one. A release counts
 * from the release before it, so its notes hold everything its candidates
 * did; a candidate counts from the candidate before it, or the last release.
 */
export function previousTag(tag, allTags) {
  const p = must(tag)
  const same = (o) => o.core.every((n, i) => n === p.core[i])
  const before = parsed(allTags)
    .filter((o) => compare(o, p) < 0 && (o.rc === null || (p.rc !== null && same(o))))
    .sort(compare)
  return before.length ? before[before.length - 1].tag : null
}

/**
 * `git log --first-parent --format=%H%x1f%s%x1f%b%x1e` as entries
 * { sha, pr, title }: a merge commit carries the PR title as its body, a
 * squash merge as its subject. `pr` is null for a commit pushed directly.
 */
export function parseLog(text) {
  const entries = []
  for (const record of text.split('\x1e')) {
    const [sha, subject, body = ''] = record.replace(/^\s+/, '').split('\x1f')
    if (!sha || subject === undefined) continue
    // The merge commit GitHub makes to test a pull request (dry runs only).
    if (/^Merge [0-9a-f]{40} into [0-9a-f]{40}$/.test(subject)) continue
    const merge = /^Merge pull request #(\d+) from (\S+)/.exec(subject)
    const squash = /^(.*\S)\s+\(#(\d+)\)$/.exec(subject)
    if (merge) {
      const first = body.split('\n').find((line) => line.trim() !== '')
      entries.push({ sha, pr: Number(merge[1]), title: (first ?? merge[2]).trim() })
    } else if (squash) {
      entries.push({ sha, pr: Number(squash[2]), title: squash[1] })
    } else {
      entries.push({ sha, pr: null, title: subject.trim() })
    }
  }
  return entries
}

const INTERNAL = /^(tests?|ci|docs?|chore|build|refactor|style)(\([^)]*\))?:/i

/**
 * The group a change goes in. `action` when it added an upgrade note, or its
 * title is marked (`feat!:`, BREAKING); `internal` for tests, CI, docs and
 * dependency bumps; `fix`; everything else is a feature or change.
 */
export function classify(title, hasUpgradeNote = false) {
  if (hasUpgradeNote || /^[a-z]+(\([^)]*\))?!:/i.test(title) || /\bBREAKING\b/.test(title)) return 'action'
  if (INTERNAL.test(title) || /^bump /i.test(title)) return 'internal'
  if (/^fix(\([^)]*\))?:/i.test(title) || /^fix(es|ed)?\s/i.test(title)) return 'fix'
  return 'feature'
}

// Titles are other people's text: no HTML, and no @mention that notifies.
const clean = (title) =>
  title
    .replace(/[\r\n]+/g, ' ')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/@(?=\w)/g, '@&#8203;')

const item = (e) => `- ${clean(e.title)} (${e.pr === null ? e.sha.slice(0, 7) : `PR #${e.pr}`})`

/**
 * The notes. `entries` newest first, as parseLog gives them; `upgradeNoteShas`
 * the commits that changed docs/upgrade-notes.md. `image` and `digest` add
 * the image section; `repo` (owner/name) adds links.
 */
export function renderNotes({ tag, previous, entries, upgradeNoteShas = new Set(), image, digest, tags = [], repo, dryRun = false }) {
  const p = must(tag)
  const version = tag.slice(1)
  const groups = { action: [], feature: [], fix: [], internal: [] }
  for (const e of entries) groups[classify(e.title, upgradeNoteShas.has(e.sha))].push(e)
  const url = repo ? `https://github.com/${repo}` : null
  const since = previous ? `since ${previous}` : 'up to this first tag'
  const count = `${entries.length} change${entries.length === 1 ? '' : 's'}`

  const build = (foldInternal) => {
    const out = []
    if (dryRun) out.push(`> Dry run: what a tag \`${tag}\` on this commit would publish. Nothing was created.`, '')
    out.push(
      p.rc === null
        ? `FerroSpot ${version}: ${count} ${since}.`
        : `Release candidate ${p.rc} of FerroSpot ${version.replace(/-rc\.\d+$/, '')}, for testing: ${count} ${since}.`,
      '',
      '## Action needed',
      '',
    )
    const notes = url && !dryRun ? `[upgrade notes](${url}/blob/${tag}/${UPGRADE_NOTES})` : `upgrade notes (\`${UPGRADE_NOTES}\`)`
    if (groups.action.length) {
      out.push(...groups.action.map(item), '', `The ${notes} say who is affected and what to do.`)
    } else if (!previous) {
      // Nothing to compare with, so the script can't tell which changes need it.
      out.push(`This is the first tag. For a hotspot that already runs a \`:main\` build, the ${notes} list what changed.`)
    } else {
      out.push('None. Updating needs no manual step.')
    }
    for (const [key, heading] of [
      ['feature', 'Features and changes'],
      ['fix', 'Fixes'],
    ]) {
      if (groups[key].length) out.push('', `## ${heading}`, '', ...groups[key].map(item))
    }
    if (groups.internal.length) {
      const summary = `Tests, CI and docs (${groups.internal.length})`
      if (foldInternal) out.push('', `${summary}: see the full list of changes below.`)
      else out.push('', `<details><summary>${summary}</summary>`, '', ...groups.internal.map(item), '', '</details>')
    }
    if (image) {
      out.push('', '## Image', '', ...tags.map((t) => `- \`${image}:${t}\``))
      if (digest) out.push('', `Digest \`${digest}\`, for linux/amd64, linux/arm64 and linux/arm/v7.`)
      out.push(
        '',
        'Signed with the project key and scanned before any tag pointed at it. The quick start (section 8) says which tag to follow, how to pin one and how to go back.',
      )
    }
    if (url && previous && !dryRun) out.push('', `**Full list of changes:** ${url}/compare/${previous}...${tag}`)
    return `${out.join('\n')}\n`
  }
  const full = build(false)
  return full.length <= MAX_BODY ? full : build(true)
}

// --- git ---------------------------------------------------------------------

const git = (args, cwd) =>
  execFileSync('git', args, { cwd, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, stdio: ['ignore', 'pipe', 'pipe'] })

/** Everything `renderNotes` needs from the repository at `cwd`. */
export function collect({ tag, head, cwd }) {
  const allTags = git(['tag', '--list', 'v*'], cwd).split('\n').filter(Boolean)
  const previous = previousTag(tag, allTags)
  const range = previous ? [`${previous}..${head}`] : [head]
  const entries = parseLog(git(['log', '--first-parent', '--format=%H%x1f%s%x1f%b%x1e', ...range], cwd))
  const noted = git(['log', '--first-parent', '--format=%H', ...range, '--', UPGRADE_NOTES], cwd)
  // Without an earlier tag the file's first commit would count as a note.
  const upgradeNoteShas = new Set(previous ? noted.split('\n').filter(Boolean) : [])
  return { allTags, previous, entries, upgradeNoteShas, tags: imageTags(tag, allTags) }
}

/** The next candidate tag for Cargo.toml's version (dry runs). */
export function nextCandidate(cargoToml, allTags) {
  const m = /^\[workspace\.package\][^[]*?^version = "(\d+\.\d+\.\d+)"$/ms.exec(cargoToml)
  if (!m) throw new Error("no X.Y.Z version in Cargo.toml's [workspace.package]")
  const core = must(`v${m[1]}`).core
  const rcs = parsed(allTags).filter((o) => o.rc !== null && o.core.every((n, i) => n === core[i]))
  return `v${m[1]}-rc.${Math.max(0, ...rcs.map((o) => o.rc)) + 1}`
}

export function main(argv, { cwd = process.cwd(), out = console.log, err = console.error } = {}) {
  const [command, ...rest] = argv
  const opts = {}
  const positional = []
  for (let i = 0; i < rest.length; i += 1) {
    const flag = /^--(head|image|digest|repo)$/.exec(rest[i])
    if (flag && i + 1 < rest.length) opts[flag[1]] = rest[(i += 1)]
    else if (rest[i].startsWith('--')) return usage(err)
    else positional.push(rest[i])
  }
  try {
    if (command === 'tags' && positional.length === 1) {
      const all = git(['tag', '--list', 'v*'], cwd).split('\n').filter(Boolean)
      for (const t of imageTags(positional[0], all)) out(opts.image ? `${opts.image}:${t}` : t)
      return 0
    }
    if ((command === 'notes' && positional.length === 1) || (command === 'dry-run' && positional.length === 0)) {
      const dryRun = command === 'dry-run'
      const tag = dryRun
        ? nextCandidate(readFileSync(path.join(cwd, 'Cargo.toml'), 'utf8'), git(['tag', '--list', 'v*'], cwd).split('\n'))
        : positional[0]
      const head = dryRun ? 'HEAD' : (opts.head ?? `refs/tags/${must(tag).tag}^{commit}`)
      const found = collect({ tag, head, cwd })
      out(renderNotes({ tag, ...found, image: opts.image, digest: opts.digest, repo: opts.repo, dryRun }).trimEnd())
      return 0
    }
  } catch (e) {
    err(`release.mjs: ${e.message}`)
    return 1
  }
  return usage(err)
}

function usage(err) {
  err('usage: release.mjs tags <tag> [--image <name>]')
  err('       release.mjs notes <tag> [--head <rev>] [--image <name>] [--digest <d>] [--repo <owner/name>]')
  err('       release.mjs dry-run [--image <name>] [--repo <owner/name>]')
  return 2
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exit(main(process.argv.slice(2)))
}
