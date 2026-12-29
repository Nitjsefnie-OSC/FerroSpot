import { describe, expect, it } from 'vitest'
import {
  availableCards,
  CARD_IDS,
  CARDS,
  cardsFor,
  defaultLayout,
  defaultPaged,
  fitPages,
  hidePaged,
  isDefault,
  layoutKey,
  loadLayout,
  readLayout,
  loadPage,
  loadPaged,
  moveBy,
  moveInPage,
  moveTo,
  moveToPage,
  pageKey,
  packPages,
  pagesByHeight,
  pagerColumns,
  pagerOrder,
  pageLabel,
  parseLayout,
  parsePaged,
  saveLayout,
  writeLayout,
  savePage,
  savePaged,
  showPaged,
  sizeIn,
  sizePaged,
  sizesOf,
  resized,
  isAvailable,
  variantOf,
  withPages,
  type CardId,
  type PagedLayout,
} from './layout.ts'

/** An in-memory Storage. */
function memory(init: Record<string, string> = {}) {
  const data = new Map(Object.entries(init))
  return {
    data,
    getItem: (k: string) => data.get(k) ?? null,
    setItem: (k: string, v: string) => void data.set(k, v),
    removeItem: (k: string) => void data.delete(k),
  }
}

const broken = {
  getItem: (): string | null => {
    throw new Error('denied')
  },
  setItem: () => {
    throw new Error('denied')
  },
  removeItem: () => {
    throw new Error('denied')
  },
}

describe('cards per device class', () => {
  it('curates: phones leave out Services and System health, desktop shows everything in full', () => {
    expect(cardsFor('phone')).toEqual(['now', 'activity', 'radio', 'modes', 'networks', 'satellites'])
    expect(cardsFor('tablet')).toEqual([...CARD_IDS])
    expect(cardsFor('desktop')).toEqual([...CARD_IDS])
    expect(CARD_IDS.every((id) => variantOf(id, 'desktop') === 'full')).toBe(true)
    expect(variantOf('activity', 'phone')).toBe('compact')
    expect(variantOf('services', 'phone')).toBeNull()
  })
})

describe('desktop layout persistence', () => {
  it('reads back what it saved, keyed per device class', () => {
    const s = memory()
    const layout = { order: moveTo(CARD_IDS, 'health', 0), hidden: ['radio' as const] }
    saveLayout(s, layout)
    expect(s.data.has(layoutKey('desktop'))).toBe(true)
    expect(loadLayout(s)).toEqual(layout)
  })

  it('reads and writes the desktop grid as stored, and nothing for a reset (#426)', () => {
    const s = memory()
    expect(readLayout(s)).toBeNull()
    writeLayout(s, '{"version":2,"items":[],"hidden":[],"order":[]}')
    expect(readLayout(s)).toBe('{"version":2,"items":[],"hidden":[],"order":[]}')
    writeLayout(s, null)
    expect(s.data.size).toBe(0)
  })

  it('stores the default as nothing (reset)', () => {
    const s = memory({ [layoutKey('desktop')]: '{"order":["health"]}' })
    saveLayout(s, defaultLayout())
    expect(s.data.size).toBe(0)
    expect(isDefault(defaultLayout())).toBe(true)
  })

  it('validates what it reads: unknown ids dropped, duplicates removed, new cards appended', () => {
    const l = parseLayout(JSON.stringify({ order: ['radio', 'bogus', 'radio', 7, 'now'], hidden: ['x', 'services', 'services'] }))
    expect(l.order).toEqual(['radio', 'now', 'activity', 'modes', 'networks', 'services', 'health', 'satellites'])
    expect(l.hidden).toEqual(['services'])
  })

  it('falls back to the default for anything unreadable', () => {
    for (const raw of [null, '', '{', 'null', '42', '"x"']) {
      expect(parseLayout(raw), String(raw)).toEqual(defaultLayout())
    }
    expect(parseLayout('{"order":"now"}')).toEqual(defaultLayout())
    expect(loadLayout(broken)).toEqual(defaultLayout())
    expect(() => saveLayout(broken, { order: ['now'], hidden: ['now'] })).not.toThrow()
  })

  it('moves cards: to a position (clamped) and by steps among visible cards', () => {
    expect(moveTo(['now', 'activity', 'radio'], 'radio', 0)).toEqual(['radio', 'now', 'activity'])
    expect(moveTo(['now', 'activity', 'radio'], 'now', 99)).toEqual(['activity', 'radio', 'now'])
    expect(moveTo(['now', 'activity', 'radio'], 'now', -3)).toEqual(['now', 'activity', 'radio'])
    const l = { order: [...CARD_IDS], hidden: ['activity' as const] }
    // Skips the hidden Activity card.
    expect(moveBy(l, 'now', 1)).toEqual(['activity', 'radio', 'now', 'modes', 'networks', 'services', 'health', 'satellites'])
    expect(moveBy(l, 'now', -1)).toEqual([...CARD_IDS])
    expect(moveBy(l, 'satellites', 1)).toEqual([...CARD_IDS])
    // An unavailable card is skipped too, and keeps its slot.
    const shown = availableCards({ 'gps.sky_card': false })
    expect(moveBy(l, 'health', 1, shown)).toEqual([...CARD_IDS])
    const sat = { order: ['now', 'satellites', 'radio'] as CardId[], hidden: [] }
    expect(moveBy(sat, 'radio', -1, shown)).toEqual(['radio', 'now', 'satellites'])
  })
})

describe('optional cards (#296 part B)', () => {
  it('are available only while the hotspot offers what they need', () => {
    expect(CARDS.satellites.optional).toEqual({ needs: { feature: 'gps.sky_card' }, hint: 'dashboard.addCard.needsSkyCard' })
    expect(isAvailable('satellites', { 'gps.sky_card': true })).toBe(true)
    expect(isAvailable('satellites', { 'gps.sky_card': false })).toBe(false)
    // The built-in cards need nothing.
    expect(isAvailable('now', { 'gps.sky_card': false })).toBe(true)
    expect(availableCards({ 'gps.sky_card': false })).toEqual(CARD_IDS.filter((id) => id !== 'satellites'))
    expect(availableCards({ 'gps.sky_card': true })).toEqual([...CARD_IDS])
  })

  it('come last for a layout saved before they existed, and the default stays stored as nothing', () => {
    const old = parseLayout(JSON.stringify({ order: ['health', 'now'], hidden: [] }))
    expect(old.order.at(-1)).toBe('satellites')
    expect(isDefault(defaultLayout())).toBe(true)
    expect(defaultLayout().order.at(-1)).toBe('satellites')
  })
})

describe('page fit (phone and tablet)', () => {
  it('fills phone pages by size: Now, Activity and Radio alone, Modes with Networks, then Satellites', () => {
    expect(defaultPaged('phone').pages).toEqual([['now'], ['activity'], ['radio'], ['modes', 'networks'], ['satellites']])
    expect(pageLabel(['modes', 'networks'])).toBe('Modes & Networks')
  })

  it('puts two cards on a tablet page (two columns)', () => {
    expect(defaultPaged('tablet').pages).toEqual([
      ['now', 'activity'],
      ['radio', 'modes'],
      ['networks', 'services'],
      ['health', 'satellites'],
    ])
  })

  it('pushes overflow to the next page, and drops empty pages', () => {
    expect(fitPages([['modes', 'now', 'networks'], [], ['activity']], 'phone')).toEqual([
      ['modes'],
      ['now'],
      ['networks'],
      ['activity'],
    ])
    expect(fitPages([['radio', 'networks', 'now', 'activity']], 'tablet')).toEqual([
      ['radio', 'networks'],
      ['now', 'activity'],
    ])
    expect(fitPages([], 'phone')).toEqual([])
  })

  it('never exceeds a page and keeps the order, for every arrangement', () => {
    const size = { now: 2, activity: 2, radio: 2, modes: 1, networks: 1, services: 2, health: 2, satellites: 2 } as const
    const perms = (xs: (keyof typeof size)[]): (keyof typeof size)[][] =>
      xs.length <= 1 ? [xs] : xs.flatMap((x, i) => perms([...xs.slice(0, i), ...xs.slice(i + 1)]).map((r) => [x, ...r]))
    for (const order of perms(cardsFor('phone'))) {
      const pages = fitPages([order], 'phone')
      expect(pages.flat()).toEqual(order)
      for (const page of pages) {
        expect(page.reduce((n, id) => n + size[id], 0)).toBeLessThanOrEqual(2)
      }
    }
  })
})

describe('paged layout persistence and editing', () => {
  it('keeps phone and tablet layouts apart from each other and from desktop', () => {
    const s = memory()
    const phone = hidePaged(defaultPaged('phone'), 'modes', 'phone')
    savePaged(s, 'phone', phone)
    expect(loadPaged(s, 'phone')).toEqual(phone)
    expect(loadPaged(s, 'tablet')).toEqual(defaultPaged('tablet', pagerOrder(s)))
    expect(loadLayout(s)).toEqual(defaultLayout())
    savePaged(s, 'phone', defaultPaged('phone', pagerOrder(s)))
    expect(s.data.has(layoutKey('phone'))).toBe(false)
  })

  it('pages with nothing saved come in the desktop grid\'s reading order, and follow it (#426)', () => {
    const s = memory()
    expect(pagerOrder(s)).toEqual(['now', 'activity', 'radio', 'networks', 'modes', 'services', 'health', 'satellites'])
    expect(loadPaged(s, 'phone').pages).toEqual([['now'], ['activity'], ['radio'], ['networks', 'modes'], ['satellites']])
    // Activity first on the desktop: first on the phone too, until the phone has an order of its own.
    writeLayout(s, JSON.stringify({ version: 2, items: [{ id: 'activity', x: 0, y: 0, w: 6, h: 17 }], hidden: ['radio'] }))
    expect(pagerOrder(s).slice(0, 2)).toEqual(['activity', 'now'])
    expect(pagerOrder(s).at(-1)).toBe('radio')
    expect(loadPaged(s, 'phone').pages[0]).toEqual(['activity'])
    savePaged(s, 'phone', moveInPage(loadPaged(s, 'phone'), 'activity', 1))
    expect(s.data.has(layoutKey('phone'))).toBe(false)
    // Its own order, once saved, stays whatever the desktop does.
    savePaged(s, 'phone', moveToPage(loadPaged(s, 'phone'), 'activity', 1, 'phone'))
    expect(s.data.has(layoutKey('phone'))).toBe(true)
    expect(loadPaged(s, 'phone').pages.slice(0, 2)).toEqual([['now'], ['activity']])
    writeLayout(s, JSON.stringify({ version: 2, items: [{ id: 'radio', x: 0, y: 0, w: 6, h: 18 }], hidden: [] }))
    expect(loadPaged(s, 'phone').pages.slice(0, 2)).toEqual([['now'], ['activity']])
    expect(loadPaged(s, 'tablet').pages[0]![0]).toBe('radio')
  })

  it('validates stored pages: cards a phone does not show, unknown ids and duplicates go, missing cards come back', () => {
    const raw = JSON.stringify({
      pages: [['services', 'networks', 'bogus'], ['networks', 'now'], 'x'],
      hidden: ['health', 'activity'],
    })
    expect(parsePaged(raw, 'phone')).toEqual({
      pages: [['networks'], ['now'], ['radio'], ['modes'], ['satellites']],
      hidden: ['activity'],
    })
    for (const bad of [null, '{', 'null', '[]']) {
      const got = parsePaged(bad, 'phone')
      expect(got.pages.flat().sort()).toEqual(cardsFor('phone').sort())
    }
    expect(loadPaged(broken, 'tablet')).toEqual(defaultPaged('tablet', pagerOrder(broken)))
    expect(() => savePaged(broken, 'phone', defaultPaged('phone'))).not.toThrow()
  })

  it('reorders within a page', () => {
    const l: PagedLayout = { pages: [['modes', 'networks']], hidden: [] }
    expect(moveInPage(l, 'networks', -1).pages).toEqual([['networks', 'modes']])
    expect(moveInPage(l, 'modes', -1).pages).toEqual([['modes', 'networks']])
    expect(moveInPage(l, 'now', 1)).toBe(l)
  })

  it('moves cards between pages, refitting', () => {
    const l = defaultPaged('phone') // [now] [activity] [radio] [modes, networks] [satellites]
    // Back onto Radio's page: Radio, which no longer fits, moves on instead.
    expect(moveToPage(l, 'modes', -1, 'phone').pages).toEqual([['now'], ['activity'], ['modes'], ['radio'], ['networks'], ['satellites']])
    expect(moveToPage(l, 'now', 1, 'phone').pages).toEqual([['activity'], ['now'], ['radio'], ['modes', 'networks'], ['satellites']])
    expect(moveToPage(l, 'networks', 1, 'phone').pages).toEqual([['now'], ['activity'], ['radio'], ['modes'], ['networks'], ['satellites']])
    expect(moveToPage(l, 'now', -1, 'phone')).toBe(l)
    expect(moveToPage(l, 'services', 1, 'phone')).toBe(l)
    const t = defaultPaged('tablet')
    expect(moveToPage(t, 'now', 1, 'tablet').pages).toEqual([
      ['activity'],
      ['now', 'radio'],
      ['modes', 'networks'],
      ['services', 'health'],
      ['satellites'],
    ])
    expect(moveToPage(t, 'radio', -1, 'tablet').pages).toEqual([
      ['now', 'radio'],
      ['activity', 'modes'],
      ['networks', 'services'],
      ['health', 'satellites'],
    ])

  })

  it('hides and shows cards', () => {
    const hidden = hidePaged(defaultPaged('phone'), 'activity', 'phone')
    expect(hidden).toEqual({ pages: [['now'], ['radio'], ['modes', 'networks'], ['satellites']], hidden: ['activity'] })
    expect(showPaged(hidden, 'activity', 'phone')).toEqual({
      pages: [['now'], ['radio'], ['modes', 'networks'], ['satellites'], ['activity']],
      hidden: [],
    })
  })

  it('remembers the last page per device class, within range', () => {
    const s = memory()
    savePage(s, 'phone', 2)
    expect(s.data.get(pageKey('phone'))).toBe('2')
    expect(loadPage(s, 'phone', 3)).toBe(2)
    expect(loadPage(s, 'phone', 2)).toBe(0)
    expect(loadPage(s, 'tablet', 3)).toBe(0)
    savePage(s, 'phone', 0)
    expect(s.data.has(pageKey('phone'))).toBe(false)
    s.data.set(pageKey('phone'), 'x')
    expect(loadPage(s, 'phone', 3)).toBe(0)
    expect(loadPage(broken, 'phone', 3)).toBe(0)
  })
})

describe('card sizes on the pager (#811)', () => {
  it('lists the sizes each card offers, Normal always, Compact · Normal · Tall', () => {
    expect(sizesOf('activity')).toEqual(['compact', 'normal', 'tall'])
    expect(sizesOf('satellites')).toEqual(['compact', 'normal', 'tall'])
    expect(sizesOf('now')).toEqual(['compact', 'normal', 'tall'])
    expect(sizesOf('radio')).toEqual(['compact', 'normal', 'tall'])
    expect(sizesOf('networks')).toEqual(['compact', 'normal'])
    expect(sizesOf('services')).toEqual(['compact', 'normal'])
    expect(sizesOf('modes')).toEqual(['normal'])
    expect(sizesOf('health')).toEqual(['normal'])
  })

  it('stores Normal as nothing, so layouts from before stay as they are', () => {
    const s = memory()
    const raw = JSON.stringify({ pages: [['now'], ['activity']], hidden: ['modes'] })
    const l = parsePaged(raw, 'phone')
    expect(l).not.toHaveProperty('sizes')
    expect(sizeIn(l, 'now')).toBe('normal')
    savePaged(s, 'phone', hidePaged(defaultPaged('phone'), 'modes', 'phone'))
    expect(s.data.get(layoutKey('phone'))).not.toContain('sizes')
    // Setting a card back to Normal leaves no trace either.
    // The default follows the desktop grid's reading order (#426).
    const base = defaultPaged('phone', pagerOrder(s))
    const back = sizePaged(sizePaged(base, 'activity', 'compact', 'phone'), 'activity', 'normal', 'phone')
    expect(back).toEqual(base)
    savePaged(s, 'phone', back)
    expect(s.data.has(layoutKey('phone'))).toBe(false)
  })

  it('reads a size the card does not offer, or any other value, as Normal', () => {
    const raw = JSON.stringify({
      pages: [['now', 'modes', 'networks', 'services']],
      hidden: [],
      sizes: { now: 'compact', modes: 'tall', networks: 'tall', services: 'compact', radio: 'huge', aprs: 'tall' },
    })
    // Services isn't on a phone; Aprs isn't a card this build knows.
    expect(parsePaged(raw, 'phone').sizes).toEqual({ now: 'compact' })
    expect(parsePaged(raw, 'tablet').sizes).toEqual({ now: 'compact', services: 'compact' })
    expect(parsePaged(JSON.stringify({ pages: [], hidden: [], sizes: ['now'] }), 'phone')).not.toHaveProperty('sizes')
    // sizePaged refuses one the card doesn't offer.
    const l = defaultPaged('phone')
    expect(sizePaged(l, 'modes', 'tall', 'phone')).toBe(l)
  })

  it('counts phone page shares by size: Compact 1, Normal its own, Tall a page; a tablet by cards', () => {
    const l = defaultPaged('phone') // [now] [activity] [radio] [modes, networks] [satellites]
    const compact = sizePaged(sizePaged(l, 'satellites', 'compact', 'phone'), 'activity', 'compact', 'phone')
    expect(compact.sizes).toEqual({ satellites: 'compact', activity: 'compact' })
    expect(fitPages([['satellites', 'activity']], 'phone', compact.sizes)).toEqual([['satellites', 'activity']])
    // Stored pages are kept where they fit: two Compact cards fit one page.
    // (fitPages counts any size it is given; parsePaged checks them.)
    const two = { ...l, sizes: { now: 'compact', activity: 'compact' } } as const
    expect(fitPages([['now', 'activity'], ['radio']], 'phone', two.sizes)).toEqual([['now', 'activity'], ['radio']])
    expect(fitPages([['now', 'activity']], 'phone')).toEqual([['now'], ['activity']])
    // Tall takes a page of its own, also for a card whose Normal shares one.
    expect(fitPages([['radio', 'modes']], 'phone', { radio: 'compact' })).toEqual([['radio', 'modes']])
    expect(fitPages([['now', 'networks']], 'phone', { now: 'tall', networks: 'compact' })).toEqual([['now'], ['networks']])
    // Moves refit with the sizes.
    expect(moveToPage(two, 'activity', -1, 'phone').pages[0]).toEqual(['now', 'activity'])
    // A tablet page holds two cards whatever their size.
    expect(fitPages([['now', 'activity', 'radio']], 'tablet', { now: 'compact', activity: 'compact' })).toEqual([
      ['now', 'activity'],
      ['radio'],
    ])
  })

  it('keeps sizes through hide, show and moves; Reset sets every card back to Normal', () => {
    const l = sizePaged(defaultPaged('phone'), 'satellites', 'tall', 'phone')
    const hidden = hidePaged(l, 'satellites', 'phone')
    expect(hidden.sizes).toEqual({ satellites: 'tall' })
    expect(showPaged(hidden, 'satellites', 'phone').sizes).toEqual({ satellites: 'tall' })
    expect(moveInPage(l, 'modes', 1).sizes).toEqual({ satellites: 'tall' })
    const s = memory()
    savePaged(s, 'phone', l)
    expect(loadPaged(s, 'phone')).toEqual(l)
    expect(defaultPaged('phone')).not.toHaveProperty('sizes')
  })

  it('names the cards whose size changed', () => {
    expect(resized(undefined, undefined)).toEqual([])
    expect(resized({ now: 'compact' }, { now: 'compact', radio: 'tall' })).toEqual(['radio'])
    expect(resized({ now: 'compact', activity: 'tall' }, undefined)).toEqual(['now', 'activity'])
  })
})

describe('packPages (decision 81)', () => {
  const h: Record<string, number> = { a: 300, b: 200, c: 250, d: 100, e: 600 }
  const height = (id: string) => h[id] ?? 0

  it('fills one column per page on a phone, in order, as many as fit', () => {
    expect(packPages(['a', 'b', 'c', 'd'], height, 520, 1, 10)).toEqual([['a', 'b'], ['c', 'd']])
  })

  it('fills two columns top to bottom on a tablet, then the next page', () => {
    expect(packPages(['a', 'b', 'c', 'd', 'a'], height, 520, 2, 10)).toEqual([['a', 'b', 'c', 'd'], ['a']])
  })

  it('keeps everything on one page when it fits', () => {
    expect(packPages(['a', 'b'], height, 510, 1, 10)).toEqual([['a', 'b']])
    expect(packPages([], height, 510, 1, 10)).toEqual([])
  })

  it('gives a card taller than a page a column of its own', () => {
    expect(packPages(['e', 'a', 'b'], height, 520, 1, 10)).toEqual([['e'], ['a', 'b']])
  })

  it('packs one column in card order in the short class (#713), at least one card to a page', () => {
    expect(pagerColumns('tablet', false)).toBe(2)
    expect(pagerColumns('phone', false)).toBe(1)
    expect(pagerColumns('tablet', true)).toBe(1)
    expect(pagerColumns('phone', true)).toBe(1)
    const items = ['a', 'b', 'c', 'd', 'e']
    expect(packPages(items, height, 520, pagerColumns('tablet', true), 8)).toEqual([['a', 'b'], ['c', 'd'], ['e']])
    // A screen shorter than any card (320 x 256): one card to a page, none lost.
    expect(packPages(items, height, 0, pagerColumns('phone', true), 8)).toEqual(items.map((id) => [id]))
  })
})

describe('the edit preview after a size change (#842 part A)', () => {
  // fs-ux's check at 390x844 (pager room 545 px, 52 px nav, 12 px gap):
  // Activity, Now, Radio and Satellites Compact.
  const h: Partial<Record<CardId, number>> = { activity: 251, now: 155, radio: 180, networks: 120, modes: 110, satellites: 200 }
  const height = (id: CardId) => h[id] ?? 0
  const order: CardId[] = ['activity', 'now', 'radio', 'networks', 'modes', 'satellites']

  it('packs the pages Done gives: by height, with room for the page nav', () => {
    expect(pagesByHeight(order, height, 545, 52, 1, 12)).toEqual([['activity', 'now'], ['radio', 'networks', 'modes'], ['satellites']])
    expect(pagesByHeight(order, height, 545, 52, 1, 12)).toEqual(packPages(order, height, 545 - 52 - 3, 1, 12))
    // Everything on one page: no nav, so its room is not kept free.
    expect(pagesByHeight(['now', 'radio'], height, 360, 52, 1, 12)).toEqual([['now', 'radio']])
  })

  it('pulls cards back: the stored pages, one Compact card each, become three', () => {
    const sizes = { activity: 'compact', now: 'compact', radio: 'compact', satellites: 'compact' } as const
    const layout: PagedLayout = { pages: order.map((id) => [id]), hidden: [], sizes }
    // The refit alone only pushes overflow forward: still a page each.
    expect(sizePaged(layout, 'radio', 'compact', 'phone').pages).toHaveLength(6)
    const next = withPages(layout, pagesByHeight(layout.pages.flat(), height, 545, 52, 1, 12))
    expect(next).toEqual({ ...layout, pages: [['activity', 'now'], ['radio', 'networks', 'modes'], ['satellites']] })
  })

  it('keeps a card the hotspot cannot show now after the card it followed', () => {
    const layout: PagedLayout = { pages: [['satellites', 'now'], ['radio'], ['modes']], hidden: ['activity'] }
    expect(withPages(layout, [['now', 'radio'], ['modes']])).toEqual({ ...layout, pages: [['satellites', 'now', 'radio'], ['modes']] })
    const later: PagedLayout = { pages: [['now'], ['satellites'], ['radio']], hidden: [] }
    expect(withPages(later, [['now'], ['radio']]).pages).toEqual([['now', 'satellites'], ['radio']])
    // Nothing to show: the stored pages stay.
    expect(withPages(layout, [])).toBe(layout)
  })
})
