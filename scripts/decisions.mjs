#!/usr/bin/env node
// Decision records: one file per decision (#814).
//
// Each decision is `docs/decisions/NNNN-slug.md` (four digits, then lowercase
// words joined by hyphens), and its first line is `# NNNN · Topic`. There is
// no committed index to keep current: two PRs that each add a decision touch
// different files, so they never conflict. The folder, sorted by name, is the
// index, and this script prints it with the topics.
//
// Usage:
//   node scripts/decisions.mjs           print the index and the next number
//   node scripts/decisions.mjs --check   fail if two files share a number, a
//                                        file's name or heading is wrong, or a
//                                        file holds merge conflict markers
//
// Gaps are fine: a number taken by a PR that is still open stays free on main
// until it merges, and one that never merges is simply unused.
//
// Exit status: 0 fine, 1 a check failed, 2 usage error.

import { readFileSync, readdirSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

export const DIR = 'docs/decisions'

const NAME = /^(\d{4})-[a-z0-9]+(?:-[a-z0-9]+)*\.md$/
const HEADING = /^# (\d{4}) · (\S.*)$/
// `=======` alone is also a Markdown heading underline, so only the outer two.
const CONFLICT = /^(<{7}|>{7})( |$)/m

/**
 * Check the decision files. `entries` is [{ name, text }] for every file in
 * docs/decisions/. Returns { decisions, errors, next }: decisions sorted by
 * number, each { name, number, topic }; errors as strings; next is the next
 * free number (one above the highest).
 */
export function analyse(entries) {
  const errors = []
  const decisions = []
  for (const { name, text } of [...entries].sort((a, b) => a.name.localeCompare(b.name))) {
    const named = NAME.exec(name)
    if (!named) {
      errors.push(`${DIR}/${name}: a decision file is named NNNN-slug.md (four digits, then lowercase words joined by hyphens)`)
      continue
    }
    if (CONFLICT.test(text)) {
      errors.push(`${DIR}/${name} holds merge conflict markers`)
    }
    const first = text.split('\n', 1)[0].replace(/\r$/, '')
    const heading = HEADING.exec(first)
    if (!heading) {
      errors.push(`${DIR}/${name}: the first line must be \`# ${named[1]} · Topic\`, found: ${JSON.stringify(first)}`)
      continue
    }
    if (heading[1] !== named[1]) {
      errors.push(`${DIR}/${name}: the file name says ${named[1]} but the heading says ${heading[1]}; make them agree`)
    }
    decisions.push({ name, number: Number(named[1]), topic: heading[2].trim() })
  }
  decisions.sort((a, b) => a.number - b.number || a.name.localeCompare(b.name))
  const next = decisions.length ? decisions[decisions.length - 1].number + 1 : 1

  const byNumber = new Map()
  for (const d of decisions) byNumber.set(d.number, [...(byNumber.get(d.number) ?? []), d.name])
  for (const [number, names] of byNumber) {
    if (names.length < 2) continue
    errors.push(
      `decision ${number} is taken by more than one file: ${names.map((n) => `${DIR}/${n}`).join(', ')}; ` +
        `keep the one already on main and renumber the other (its file name and its heading)`,
    )
  }
  return { decisions, errors, next }
}

/** The index as a Markdown table, links relative to the repository root. */
export function renderIndex(decisions) {
  const rows = decisions.map((d) => `| [${d.number}](${DIR}/${d.name}) | ${d.topic.replace(/(?<!\\)\|/g, '\\|')} |`)
  return ['| # | Topic |', '|---|---|', ...rows].join('\n')
}

function readEntries(root) {
  return readdirSync(path.join(root, DIR), { withFileTypes: true })
    .filter((e) => e.isFile())
    .map((e) => ({ name: e.name, text: readFileSync(path.join(root, DIR, e.name), 'utf8') }))
}

/** This script only sees the branch it runs on, not numbers open PRs hold. */
export const nextLine = (next) => `The next decision number is ${next}, unless an open PR already holds it.`

export function main(argv, { root = process.cwd(), log = console.log, error = console.error } = {}) {
  const unknown = argv.filter((a) => a !== '--check')
  if (unknown.length) {
    error(`usage: node scripts/decisions.mjs [--check]\nunknown argument: ${unknown[0]}`)
    return 2
  }
  let entries
  try {
    entries = readEntries(root)
  } catch (e) {
    if (e.code !== 'ENOENT') throw e
    error(`decisions: ${DIR}/ is missing`)
    return 1
  }
  const { decisions, errors, next } = analyse(entries)
  if (errors.length) {
    error(`decisions: ${errors.length} problem${errors.length === 1 ? '' : 's'}:`)
    for (const e of errors) error(`  - ${e}`)
    error(nextLine(next))
    return 1
  }
  if (argv.includes('--check')) {
    log(`decisions: ${decisions.length} files in ${DIR}/, no number taken twice. ${nextLine(next)}`)
  } else {
    log(renderIndex(decisions))
    log(`\n${nextLine(next)}`)
  }
  return 0
}

if (process.argv[1] && fileURLToPath(import.meta.url) === path.resolve(process.argv[1])) {
  process.exitCode = main(process.argv.slice(2))
}
