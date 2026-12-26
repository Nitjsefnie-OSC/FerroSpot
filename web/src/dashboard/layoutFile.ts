// A dashboard layout as a file (#426 part B6, docs/ux.md "Dashboard"): what
// *Export layout* downloads. The file is the layout document the hotspot
// keeps (`layout.rs`, version 2) inside a small wrapper, so the same file can
// be shared, kept or used as a hotspot's default. It holds nothing personal:
// no user, hotspot or callsign.
import type { LayoutDoc } from './layoutSync.ts'

export const FILE_KIND = 'ferrospot-layout'

/** The device classes and the folds. */
export const PARTS = ['desktop', 'desktop_narrow', 'tablet', 'phone', 'folded'] as const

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
