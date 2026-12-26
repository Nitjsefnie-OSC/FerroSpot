// A layout as a file (#426 part B6): the export, and the checks an import
// passes before anything changes.
import { describe, expect, it } from 'vitest'
import { exportText, FILE_KIND, fileName, MAX_FILE_BYTES, readLayoutFile } from './layoutFile.ts'
import { EMPTY, type LayoutDoc } from './layoutSync.ts'

const LAYOUT: LayoutDoc = {
  version: 2,
  desktop: { items: [{ id: 'activity', x: 0, y: 0, w: 8, h: 12 }, { id: 'aprs', x: 8, y: 0, w: 4, h: 6 }], hidden: ['health'] },
  desktop_narrow: null,
  tablet: null,
  phone: { pages: [['now', 'activity'], ['radio']], hidden: [] },
  folded: { collapsed: ['services'] },
}

const read = (v: unknown) => {
  const text = typeof v === 'string' ? v : JSON.stringify(v)
  return readLayoutFile(text, text.length)
}
const wrap = (layout: unknown) => ({ kind: FILE_KIND, exported: '2026-12-26T16:05:00Z', ferrospot: 'x', layout })

describe('the export', () => {
  it('names the file by the local date, in ISO digits', () => {
    expect(fileName(new Date(2026, 0, 5, 23, 59))).toBe('ferrospot-layout-2026-01-05.json')
    expect(fileName(new Date(2026, 11, 26), 'ferrospot-default-layout')).toBe('ferrospot-default-layout-2026-12-26.json')
  })

  it('writes every part, pretty-printed, with nothing personal, and reads back the same', () => {
    const text = exportText(LAYOUT, '0.4.0 (abc1234)', new Date(Date.UTC(2026, 11, 26, 16, 5, 0, 123)))
    expect(text).toMatch(/^\{\n {2}"kind": "ferrospot-layout",\n/)
    const file = JSON.parse(text)
    expect(Object.keys(file)).toEqual(['kind', 'exported', 'ferrospot', 'layout'])
    expect(file.exported).toBe('2026-12-26T16:05:00Z')
    expect(file.ferrospot).toBe('0.4.0 (abc1234)')
    expect(file.layout).toEqual(LAYOUT)
    expect(Object.keys(file.layout)).toEqual(['version', 'desktop', 'desktop_narrow', 'tablet', 'phone', 'folded'])
    const parts: Partial<LayoutDoc> = { ...LAYOUT }
    delete parts.version
    expect(read(text)).toEqual({ part: parts })
    expect(read(exportText(EMPTY, '', new Date()))).toEqual({
      part: { desktop: null, desktop_narrow: null, tablet: null, phone: null, folded: null },
    })
  })
})

describe('an import', () => {
  it('takes a bare layout document too, and only the parts it has', () => {
    expect(read({ version: 2, phone: { pages: [['now']], hidden: [] } })).toEqual({ part: { phone: { pages: [['now']], hidden: [] } } })
    expect(read(wrap({ version: 2, folded: null }))).toEqual({ part: { folded: null } })
    const narrow = { items: [{ id: 'now', x: 0, y: 0, w: 8, h: 13 }], hidden: [] }
    expect(read({ version: 2, desktop_narrow: narrow })).toEqual({ part: { desktop_narrow: narrow } })
    expect(read({ version: 2, desktop_narrow: { ...narrow, order: [] } })).toEqual({ error: 'damaged' })
  })

  it('lays out a version 1 desktop order (NFR-12) and leaves the narrow grid alone', () => {
    const r = read(wrap({ version: 1, desktop: { order: ['radio', 'now'], hidden: [] } }))
    expect('part' in r && Object.keys(r.part)).toEqual(['desktop'])
    // In that order, the cards it leaves out after them (`migrateV1`).
    expect('part' in r && r.part.desktop?.items[0]?.id).toBe('radio')
    expect('part' in r && r.part.desktop?.items.map((c) => c.id)).toContain('now')
  })

  it('refuses a file that is too big or no layout, before anything else', () => {
    expect(readLayoutFile('{"version": 2}', MAX_FILE_BYTES + 1)).toEqual({ error: 'notLayout' })
    for (const bad of ['not json', '[]', '"x"', '{}', '{"kind": "other", "layout": {"version": 2}}', '{"kind": "ferrospot-layout"}', '{"version": "2"}']) {
      expect(read(bad), bad).toEqual({ error: 'notLayout' })
    }
  })

  it('says when the layout is from a newer FerroSpot', () => {
    expect(read(wrap({ version: 3, anything: true }))).toEqual({ error: 'newer' })
    expect(read({ version: 99 })).toEqual({ error: 'newer' })
  })

  it('refuses what the server would, as damaged', () => {
    const cell = (c: object) => ({ version: 2, desktop: { items: [{ id: 'now', x: 0, y: 0, w: 1, h: 1, ...c }], hidden: [] } })
    const damaged = [
      { version: 2.5 },
      { version: 0 },
      wrap({ version: '2' }),
      { version: 2, extra: 1 },
      JSON.parse('{"version": 2, "__proto__": {"polluted": true}}'),
      { version: 2, desktop: { order: ['now'], hidden: [] } },
      { version: 1, desktop: { items: [], hidden: [] } },
      { version: 1, desktop_narrow: null },
      { version: 2, desktop: { items: [], hidden: [], more: 1 } },
      { version: 2, desktop: { items: [] } },
      { version: 2, desktop: [] },
      cell({ w: 0 }),
      cell({ x: 501 }),
      cell({ y: -1 }),
      cell({ h: 1.5 }),
      cell({ id: 'Now' }),
      cell({ z: 1 }),
      { version: 2, desktop: { items: [{ id: 'now', x: 0, y: 0, w: 1, h: 1 }, { id: 'now', x: 1, y: 0, w: 1, h: 1 }], hidden: [] } },
      { version: 2, desktop: { items: ['now'], hidden: [] } },
      { version: 2, phone: { pages: [['now'], ['now']], hidden: [] } },
      { version: 2, phone: { pages: Array.from({ length: 33 }, () => []), hidden: [] } },
      { version: 2, phone: { pages: [], hidden: [], x: 1 } },
      { version: 2, tablet: { pages: [['x'.repeat(33)]], hidden: [] } },
      { version: 2, tablet: { pages: [Array.from({ length: 65 }, (_, i) => `c${i}`)], hidden: [] } },
      { version: 2, folded: { collapsed: ['now', 'now'] } },
      { version: 2, folded: { collapsed: [], other: [] } },
      { version: 2, folded: [] },
    ]
    for (const bad of damaged) expect(read(bad), JSON.stringify(bad)).toEqual({ error: 'damaged' })
    // A prototype is never touched.
    expect(({} as Record<string, unknown>).polluted).toBeUndefined()
  })

  it('keeps cards this build doesn’t know, as the hotspot does', () => {
    const r = read({ version: 2, phone: { pages: [['now', 'satellites-2']], hidden: ['m17-messages'] } })
    expect(r).toEqual({ part: { phone: { pages: [['now', 'satellites-2']], hidden: ['m17-messages'] } } })
  })
})
