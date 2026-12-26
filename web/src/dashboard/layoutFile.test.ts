// A layout as a file (#426 part B6): the export.
import { describe, expect, it } from 'vitest'
import { exportText, fileName } from './layoutFile.ts'
import { EMPTY, type LayoutDoc } from './layoutSync.ts'

const LAYOUT: LayoutDoc = {
  version: 2,
  desktop: { items: [{ id: 'activity', x: 0, y: 0, w: 8, h: 12 }, { id: 'aprs', x: 8, y: 0, w: 4, h: 6 }], hidden: ['health'] },
  desktop_narrow: null,
  tablet: null,
  phone: { pages: [['now', 'activity'], ['radio']], hidden: [] },
  folded: { collapsed: ['services'] },
}

describe('the export', () => {
  it('names the file by the local date, in ISO digits', () => {
    expect(fileName(new Date(2026, 0, 5, 23, 59))).toBe('ferrospot-layout-2026-01-05.json')
    expect(fileName(new Date(2026, 11, 26), 'ferrospot-default-layout')).toBe('ferrospot-default-layout-2026-12-26.json')
  })

  it('writes every part, pretty-printed, with nothing personal', () => {
    const text = exportText(LAYOUT, '0.4.0 (abc1234)', new Date(Date.UTC(2026, 11, 26, 16, 5, 0, 123)))
    expect(text).toMatch(/^\{\n {2}"kind": "ferrospot-layout",\n/)
    expect(text.endsWith('}\n')).toBe(true)
    const file = JSON.parse(text)
    expect(Object.keys(file)).toEqual(['kind', 'exported', 'ferrospot', 'layout'])
    expect(file.exported).toBe('2026-12-26T16:05:00Z')
    expect(file.ferrospot).toBe('0.4.0 (abc1234)')
    expect(file.layout).toEqual(LAYOUT)
    expect(Object.keys(file.layout)).toEqual(['version', 'desktop', 'desktop_narrow', 'tablet', 'phone', 'folded'])
    // The built-in layout: every part there, as null.
    expect(JSON.parse(exportText(EMPTY, '', new Date())).layout).toEqual(EMPTY)
  })
})
