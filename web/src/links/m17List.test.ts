// The M17 reflector list (#844): decoding the server's reply and loading it once.
import { afterEach, describe, expect, it, vi } from 'vitest'
import { M17_REFLECTORS_PATH, decodeM17List, loadM17List, resetM17List } from './m17List.ts'

const REPLY = {
  state: 'ok',
  generated_at: '2026-12-19T03:00:00Z',
  modified: 1_766_113_200,
  entries: [
    ['M17-SEC', 'Tri-State', 'US', 'About it', [['C', 'Tri-State'], ['K', 'Kansas']], '', 'm17'],
    // Junk modules are left out, a repeated letter is kept once, and an
    // encrypted letter the list also calls usable stays usable.
    ['M17-002', 'CumbriaCQ.com M17', 'GB', '', [['A', ''], ['c', 'lower'], ['AB', 'two'], [1], 'x', ['A', 'again'], ['C']], 'DAd-D', 'm17'],
    ['M17-ENC', '', '', '', [], 'EF', 'm17'],
    ['URF018', '', '', '', [], '', 'urf'],
    ['M17-OLD', '', '', '', 'AC', ''],
    ['M17-ODD', '', '', '', [], 7, 'other'],
    ['', 'no name'],
    [7, 'not text'],
    'junk',
  ],
}

afterEach(() => {
  vi.unstubAllGlobals()
  resetM17List()
})

describe('decodeM17List', () => {
  it('reads each reflector with its modules, the encrypted ones apart, and its type', () => {
    expect(decodeM17List(REPLY)).toEqual({
      state: 'ok',
      updated: Date.parse('2026-12-19T03:00:00Z'),
      reflectors: [
        {
          name: 'M17-SEC',
          title: 'Tri-State',
          country: 'US',
          description: 'About it',
          modules: [
            { letter: 'C', name: 'Tri-State' },
            { letter: 'K', name: 'Kansas' },
          ],
          encrypted: [],
          type: 'm17',
        },
        {
          name: 'M17-002',
          title: 'CumbriaCQ.com M17',
          country: 'GB',
          description: '',
          modules: [
            { letter: 'A', name: '' },
            { letter: 'C', name: '' },
          ],
          encrypted: ['D'],
          type: 'm17',
        },
        { name: 'M17-ENC', title: '', country: '', description: '', modules: [], encrypted: ['E', 'F'], type: 'm17' },
        { name: 'URF018', title: '', country: '', description: '', modules: [], encrypted: [], type: 'urf' },
        // The old shape (modules as letters) and an unknown type read as
        // "lists no modules" and `m17`.
        { name: 'M17-OLD', title: '', country: '', description: '', modules: [], encrypted: [], type: 'm17' },
        { name: 'M17-ODD', title: '', country: '', description: '', modules: [], encrypted: [], type: 'm17' },
      ],
    })
  })

  it('takes the age from the file when the list does not say when it was made', () => {
    expect(decodeM17List({ ...REPLY, generated_at: null }).updated).toBe(1_766_113_200_000)
    expect(decodeM17List({ ...REPLY, generated_at: 'not a date', modified: null }).updated).toBeUndefined()
    expect(decodeM17List({ state: 'ok', entries: [] })).toEqual({ state: 'ok', reflectors: [] })
  })

  it('reads anything but ok as missing', () => {
    expect(decodeM17List({ state: 'missing' })).toEqual({ state: 'missing', reflectors: [] })
    expect(decodeM17List({ state: 'unreadable', entries: 'x' })).toEqual({ state: 'missing', reflectors: [] })
    expect(decodeM17List(null)).toEqual({ state: 'missing', reflectors: [] })
  })
})

describe('loadM17List', () => {
  it('asks once, and again after a failure or when forced', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(new Response('', { status: 500 }))
      .mockImplementation(async () => new Response(JSON.stringify(REPLY), { headers: { 'Content-Type': 'application/json' } }))
    vi.stubGlobal('fetch', fetchMock)
    await expect(loadM17List()).rejects.toThrow('ran into a problem')
    const a = await loadM17List()
    expect(await loadM17List()).toBe(a)
    expect(a.reflectors).toHaveLength(6)
    expect(fetchMock).toHaveBeenCalledTimes(2)
    expect(fetchMock.mock.calls[1]![0]).toBe(M17_REFLECTORS_PATH)
    await loadM17List(true)
    expect(fetchMock).toHaveBeenCalledTimes(3)
  })

  it('keeps a forced request when the one it replaced fails later', async () => {
    let fail: (r: Response) => void = () => {}
    const fetchMock = vi
      .fn()
      .mockImplementationOnce(() => new Promise<Response>((resolve) => (fail = resolve)))
      .mockImplementation(async () => new Response(JSON.stringify(REPLY), { headers: { 'Content-Type': 'application/json' } }))
    vi.stubGlobal('fetch', fetchMock)
    const first = loadM17List()
    const forced = await loadM17List(true)
    fail(new Response('', { status: 500 }))
    await expect(first).rejects.toThrow('ran into a problem')
    expect(await loadM17List()).toBe(forced)
    expect(fetchMock).toHaveBeenCalledTimes(2)
  })
})
