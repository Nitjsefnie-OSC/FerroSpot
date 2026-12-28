// A dashboard layout as a file (#426 part B6, docs/ux.md "Dashboard"): what
// *Export layout* downloads and what *Import layout…* reads. The file is the
// layout document the hotspot keeps (`layout.rs`, version 2) inside a small
// wrapper, so the same file can be shared, kept or used as a hotspot's
// default. It holds nothing personal: no user, hotspot or callsign.
//
// An import is untrusted input: its size is capped before it is parsed, it
// is checked like the server checks a layout (unknown fields included), and
// only the known device-class keys are taken from it. No text from the file
// is ever shown.
import { decodeDoc, type LayoutDoc } from './layoutSync.ts'

export const FILE_KIND = 'ferrospot-layout'
/** Largest file read; a full layout is about 2 KB. */
export const MAX_FILE_BYTES = 64 * 1024
/** The newest layout version this build reads. */
const NEWEST = 2

/** The device classes and the folds, which an import replaces one by one. */
export const PARTS = ['desktop', 'desktop_narrow', 'tablet', 'phone', 'folded'] as const
type Part = (typeof PARTS)[number]
/** What an import replaces: only the parts the file has. */
export type LayoutPart = Partial<Pick<LayoutDoc, Part>>

/** Why a file wasn't imported (docs/ux.md B6-13). */
export type ImportError = 'notLayout' | 'newer' | 'damaged'

/** *Export the default*'s file name (docs/ux.md B6-9). */
export const DEFAULT_FILE = 'ferrospot-default-layout'

/** Download `text` as the file `name`. */
export function download(name: string, text: string) {
  const url = URL.createObjectURL(new Blob([text], { type: 'application/json' }))
  const a = document.createElement('a')
  a.href = url
  a.download = name
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 0)
}

/** `ferrospot-layout-2026-12-26.json`: the local date, ISO digits. */
export function fileName(now: Date, prefix = FILE_KIND): string {
  const two = (n: number) => String(n).padStart(2, '0')
  return `${prefix}-${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}.json`
}

/** The file for `doc`: pretty-printed, every part written (`null` for the
 * built-in layout), so an export followed by an import gives it back. */
export function exportText(doc: LayoutDoc, version: string, now: Date): string {
  const layout = { version: 2, ...Object.fromEntries(PARTS.map((p) => [p, doc[p]])) }
  const exported = now.toISOString().replace(/\.\d{3}Z$/, 'Z')
  return JSON.stringify({ kind: FILE_KIND, exported, ferrospot: version, layout }, null, 2) + '\n'
}

// --- Reading a file ----------------------------------------------------------

const ID = /^[a-z0-9-]{1,32}$/
const MAX_IDS = 64
const MAX_PAGES = 32
const MAX_CELL = 500

type Obj = Record<string, unknown>
const obj = (v: unknown): Obj | undefined =>
  typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : undefined
/** Only these keys, each own (so `__proto__` in a file is an unknown key). */
const only = (o: Obj, keys: readonly string[]) => Object.keys(o).every((k) => keys.includes(k))

/** A list of card ids, each once (also across `seen`), at most `MAX_IDS`. */
function idsOk(v: unknown, seen = new Set<string>()): boolean {
  if (!Array.isArray(v)) return false
  for (const id of v) {
    if (typeof id !== 'string' || !ID.test(id) || seen.has(id)) return false
    seen.add(id)
  }
  return seen.size <= MAX_IDS
}

const cellOk = (v: unknown, min: number) => Number.isSafeInteger(v) && (v as number) >= min && (v as number) <= MAX_CELL

function gridOk(v: unknown, version: number): boolean {
  const g = obj(v)
  if (!g || !idsOk(g.hidden)) return false
  if (version === 1) return only(g, ['order', 'hidden']) && idsOk(g.order)
  if (!only(g, ['items', 'hidden']) || !Array.isArray(g.items)) return false
  const cells = g.items.map(obj)
  return (
    cells.every((c) => c && only(c, ['id', 'x', 'y', 'w', 'h']) && cellOk(c.x, 0) && cellOk(c.y, 0) && cellOk(c.w, 1) && cellOk(c.h, 1)) &&
    idsOk(cells.map((c) => c!.id))
  )
}

function pagedOk(v: unknown): boolean {
  const p = obj(v)
  if (!p || !only(p, ['pages', 'hidden']) || !Array.isArray(p.pages) || p.pages.length > MAX_PAGES) return false
  const seen = new Set<string>()
  return p.pages.every((page) => idsOk(page, seen)) && idsOk(p.hidden)
}

function foldedOk(v: unknown): boolean {
  const f = obj(v)
  return !!f && only(f, ['collapsed', 'open_on_problems']) && Object.values(f).every((l) => idsOk(l))
}

/** The server's checks (`layout.rs` `parse`), for a document of `version`. */
function docOk(d: Obj, version: number): boolean {
  if (!only(d, ['version', ...PARTS])) return false
  const part = (key: Part, ok: (v: unknown) => boolean) => d[key] === undefined || d[key] === null || ok(d[key])
  return (
    part('desktop', (v) => gridOk(v, version)) &&
    (version === 2 ? part('desktop_narrow', (v) => gridOk(v, 2)) : d.desktop_narrow === undefined) &&
    part('tablet', pagedOk) &&
    part('phone', pagedOk) &&
    part('folded', foldedOk)
  )
}

/** Read an import (`size` in bytes, checked before the text is parsed):
 * the parts it has, or why it isn't imported. A file with the wrapper or a
 * bare layout document; a version 1 layout is laid out like a stored one. */
export function readLayoutFile(text: string, size: number): { part: LayoutPart } | { error: ImportError } {
  if (size > MAX_FILE_BYTES) return { error: 'notLayout' }
  let parsed: unknown
  try {
    parsed = JSON.parse(text)
  } catch {
    return { error: 'notLayout' }
  }
  const top = obj(parsed)
  const doc = top?.kind === FILE_KIND ? obj(top.layout) : typeof top?.version === 'number' ? top : undefined
  if (!doc) return { error: 'notLayout' }
  const version = doc.version
  if (Number.isSafeInteger(version) && (version as number) > NEWEST) return { error: 'newer' }
  if ((version !== 1 && version !== 2) || !docOk(doc, version)) return { error: 'damaged' }
  // Checked: the decoder now keeps every value (and lays out version 1).
  const decoded = decodeDoc(doc)!
  const part: LayoutPart = {}
  for (const key of PARTS) {
    if (Object.hasOwn(doc, key)) Object.assign(part, { [key]: decoded[key] })
  }
  return { part }
}
