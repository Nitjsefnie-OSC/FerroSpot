// The demo's simulated link control (#241).
import { afterEach, describe, expect, it, vi } from 'vitest'
import { resetDemoConfig, setDemoConfig } from './config.ts'
import { snapshotAt } from './scenario.ts'
import { DEMO_LINK_DELAY_MS, demoKeepResponse, demoLinksResponse, resetDemoLinks, withDemoLinks } from './links.ts'

afterEach(() => {
  resetDemoLinks()
  resetDemoConfig()
  vi.useRealTimers()
})

/** A moment of the scenario with no call on air. */
const quiet = (() => {
  for (let t = Date.parse('2026-12-20T20:00:00Z'); ; t += 1000) {
    if (!snapshotAt(t).last_heard.some((c) => c.state === 'start')) return t
  }
})()
const onAir = (mode: string) => {
  for (let t = quiet; ; t += 1000) {
    if (snapshotAt(t).last_heard.some((c) => c.state === 'start' && c.mode === mode)) return t
  }
}

const post = (mode: string, body: unknown, now = quiet) =>
  demoLinksResponse('POST', `/api/v1/links/${mode}`, now, typeof body === 'string' ? body : JSON.stringify(body))!

describe('demo link control', () => {
  it('links YSF a moment later and unlinks again', async () => {
    let r = post('ysf', { action: 'link', target: 'us-kcwide' })
    expect(r.status).toBe(202)
    expect((await r.json()).sent).toEqual(['LinkYSF 32453'])
    expect(withDemoLinks(snapshotAt(quiet), quiet).ysf_link).toBe(snapshotAt(quiet).ysf_link)
    const later = quiet + DEMO_LINK_DELAY_MS
    expect(withDemoLinks(snapshotAt(later), later)).toMatchObject({ ysf_link: 'US-KCWide', ysf_gateway: { protocol: 'ysf' } })
    r = post('ysf', { action: 'link', target: 'FCS00290' })
    expect((await r.json()).sent).toEqual(['LinkFCS 00290'])
    expect(withDemoLinks(snapshotAt(later), later).ysf_gateway?.protocol).toBe('fcs')
    post('ysf', { action: 'unlink' })
    const s = withDemoLinks(snapshotAt(later), later)
    expect(s.ysf_link).toBeUndefined()
    expect(s.ysf_gateway?.action).toBe('unlinked')
    expect(post('ysf', { action: 'link', target: 'nowhere' }).status).toBe(422)
    expect(post('ysf', { action: 'link' }).status).toBe(422)
  })

  it('switches DMR slot 2 and lists the providers', async () => {
    expect((await post('dmr', { action: 'link', target: '91' }).json()).sent).toEqual(['DynTG 2 91'])
    const list = await demoLinksResponse('GET', '/api/v1/links', quiet)!.json()
    expect(list.providers.map((p: { mode: string }) => p.mode)).toEqual(['ysf', 'dmr', 'dstar'])
    // The demo's BrandMeister network has no API key yet (#508).
    expect(list.providers[1].capabilities.targets.api_key).toEqual({ network: 'BM', status: 'not_set', checked_at: null })
    expect(list.providers[1].state.selected).toEqual({ 2: 91 })
    expect((await post('dmr', { action: 'unlink', slot: 2 }).json()).sent).toEqual(['DynTG 2 4000'])
    expect(post('dmr', { action: 'link', slot: 1, target: '91' }).status).toBe(422)
    expect(post('dmr', { action: 'link', target: '4000' }).status).toBe(422)
    expect(post('dmr', { action: 'link', target: 'x' }).status).toBe(422)
  })

  it('refuses what a hotspot refuses', () => {
    expect(post('m17', { action: 'unlink' }).status).toBe(404)
    expect(post('ysf', 'not json').status).toBe(400)
    expect(post('ysf', { action: 'jump' }).status).toBe(400)
    expect(post('ysf', { action: 'unlink' }, onAir('YSF')).status).toBe(409)
    expect(post('ysf', { action: 'unlink', confirm: true }, onAir('YSF')).status).toBe(202)
    expect(demoLinksResponse('GET', '/api/v1/other', quiet)).toBeUndefined()
    expect(demoLinksResponse('PUT', '/api/v1/links/ysf', quiet)).toBeUndefined()
  })

  const returns = async () => (await demoLinksResponse('GET', '/api/v1/links', quiet)!.json()).providers[0].returns
  const keep = (body: unknown, path = '/api/v1/links/ysf') => demoKeepResponse('POST', path, quiet, typeof body === 'string' ? body : JSON.stringify(body))

  it('says where YSF returns, from the saved config (#610)', async () => {
    expect(await returns()).toEqual({ startup: 'DEMO-REFLECTOR', found: true, quiet: { minutes: 15, to: 'startup' }, fixed: false })
    setDemoConfig('[ysf]\nenabled = true\ndefault_link = "US-KCWide"\n')
    expect(await returns()).toEqual({ startup: 'US-KCWide', found: true, quiet: { minutes: 10, to: 'unlink' }, fixed: false })
    setDemoConfig('[ysf]\nenabled = true\ninactivity_timeout_min = 0\nrevert = true\n')
    expect(await returns()).toEqual({ startup: null, found: null, quiet: null, fixed: false })
    setDemoConfig('')
    expect((await returns()).startup).toBeNull()
  })

  it('previews a keep at once and saves it a moment later', async () => {
    vi.useFakeTimers()
    const preview = await (await keep({ action: 'keep', target: '00001', preview: true }))!.json()
    expect(preview).toMatchObject({ valid: true, restarts: ['ysfgateway'], changes: [{ path: 'ysf.default_link', old: 'DEMO-REFLECTOR', new: 'US-America Link' }] })
    expect((await returns()).startup).toBe('DEMO-REFLECTOR')
    const saving = keep({ action: 'keep', target: 'us-america link' })
    await vi.advanceTimersByTimeAsync(DEMO_LINK_DELAY_MS - 1)
    expect((await returns()).startup).toBe('DEMO-REFLECTOR')
    await vi.advanceTimersByTimeAsync(1)
    expect(await (await saving)!.json()).toMatchObject({ applied: true, report: { restarted: ['ysfgateway'], restart_errors: [] } })
    // Only the default link changed.
    expect(await returns()).toEqual({ startup: 'US-America Link', found: true, quiet: { minutes: 15, to: 'startup' }, fixed: false })
    void keep({ action: 'keep', target: 'FCS00290' })
    await vi.advanceTimersByTimeAsync(DEMO_LINK_DELAY_MS)
    expect((await returns()).startup).toBe('FCS00290')
  })

  it('refuses a keep as a hotspot does, and leaves every other request alone', async () => {
    expect((await keep({ action: 'keep', target: 'nowhere' }))!.status).toBe(422)
    expect((await keep({ action: 'keep' }))!.status).toBe(422)
    expect(await keep({ action: 'link', target: '00001' })).toBeUndefined()
    expect(await keep('not json')).toBeUndefined()
    expect(await keep({ action: 'keep', target: '00001' }, '/api/v1/links/dmr')).toBeUndefined()
    expect(await demoKeepResponse('GET', '/api/v1/links/ysf', quiet)).toBeUndefined()
    const dmr = post('dmr', { action: 'keep', target: '91' })
    expect(dmr.status).toBe(422)
    expect((await dmr.json()).error).toMatch(/^DMR has no startup link/)
  })

  it("says where D-Star returns, and keeps the link of the moment as its default (#610)", async () => {
    vi.useFakeTimers()
    const dstarReturns = async () =>
      (await demoLinksResponse('GET', '/api/v1/links', quiet)!.json()).providers.find((p: { mode: string }) => p.mode === 'dstar').returns
    expect(await dstarReturns()).toEqual({ startup: 'XRF757 C', found: null, quiet: { minutes: 15, to: 'startup' }, fixed: false })
    const dstar = (body: unknown) => keep(body, '/api/v1/links/dstar')
    const preview = await (await dstar({ action: 'keep', target: 'xrf012a', preview: true }))!.json()
    expect(preview).toMatchObject({ valid: true, restarts: ['dstargateway'], changes: [{ path: 'dstar.default_link', old: 'XRF757 C', new: 'XRF012 A' }] })
    expect((await dstar({ action: 'keep', target: 'REF001 C', preview: true }))!.status).toBe(422)
    const saving = dstar({ action: 'keep', target: 'XRF012 A' })
    await vi.advanceTimersByTimeAsync(DEMO_LINK_DELAY_MS - 1)
    expect((await dstarReturns()).startup).toBe('XRF757 C')
    await vi.advanceTimersByTimeAsync(1)
    expect(await (await saving)!.json()).toMatchObject({ applied: true, report: { restarted: ['dstargateway'] } })
    expect((await dstarReturns()).startup).toBe('XRF012 A')
    resetDemoLinks()
    expect((await dstarReturns()).startup).toBe('XRF757 C')
  })
})
