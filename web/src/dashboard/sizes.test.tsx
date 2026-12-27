// The Now, Radio, Networks and Services cards at their pager sizes (#811
// part C, UI criteria lines 1-3): what Compact drops, that it never drops
// trouble, and what Tall adds.
import { render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { FakeEventSource, makeCall } from '../activity/test-feed.ts'
import { resetAuth } from '../auth/session.ts'
import type { Snapshot } from '../feed.ts'
import { NetworksCard, NOW_EARLIER_TALL, NowCard, RadioCard, ServicesCard } from './cards.tsx'

const SNAP: Snapshot = {
  connected: true,
  mode: 'DMR',
  modem_open: true,
  ysf_link: 'US-KCWide',
  services: { 'mmdvm-host': new Date().toISOString(), 'dmr-gateway': new Date().toISOString() },
  last_heard: Array.from({ length: 12 }, (_, i) => makeCall(60 * (i + 1), { from: `W${i}ABC`, name: 'Pat', location: 'Omaha' })),
  radio: { rx_frequency_hz: 438_800_000, tx_frequency_hz: 433_800_000, duplex: true },
  modes: { DMR: { enabled: true, supported: true }, YSF: { enabled: true, supported: true } },
  dmr_networks: { BM: { action: 'linking', state: 'logged_in', reason: 'network', since: 't' } },
  station: {
    dmr_id: 1234567,
    modem: 'serial',
    dmr: { slots: [1, 2], networks: [{ name: 'BM', enabled: true, address: 'master.brandmeister.network', port: 62031 }] },
  } as Snapshot['station'],
}

const open = (s: Partial<Snapshot> = {}) => ({ stream: 'open' as const, snapshot: { ...SNAP, ...s } })
const card = (name: string) => screen.getByRole('region', { name })

let runs: { name: string; state: string }[] = []

beforeEach(() => {
  vi.stubGlobal('EventSource', FakeEventSource)
  runs = []
  vi.stubGlobal(
    'fetch',
    vi.fn((url: string) =>
      Promise.resolve(
        String(url).endsWith('/api/v1/services') ? Response.json({ services: runs }) : new Response('', { status: 404 }),
      ),
    ),
  )
})

afterEach(() => {
  resetAuth()
  vi.unstubAllGlobals()
  FakeEventSource.last = undefined
})

describe('the Now card', () => {
  it('Compact: the eyebrow, the callsign with its ID and the mode line; no name, links or earlier calls', () => {
    render(<NowCard feed={open()} variant="compact" size="compact" />)
    const now = card('Now')
    expect(within(now).getByText('Last heard')).toBeInTheDocument()
    expect(within(now).getByText('W0ABC')).toBeInTheDocument()
    expect(within(now).getByText('ID 1234567')).toBeInTheDocument()
    expect(within(now).getByText('TG 91')).toBeInTheDocument()
    expect(now.querySelector('.now-body')).toHaveAttribute('data-size', 'compact')
    expect(within(now).queryByText('Pat')).toBeNull()
    expect(within(now).queryByText('Before that')).toBeNull()
    expect(within(now).queryByTestId('now-last')).toBeNull()
  })

  it('Compact keeps the Was on air chip and the empty text', () => {
    const live = makeCall(5, { from: 'K0LIVE', state: 'start', duration_s: undefined })
    const { unmount } = render(<NowCard feed={{ stream: 'error', snapshot: { ...SNAP, last_heard: [live] } }} size="compact" />)
    expect(screen.getByTestId('stale-call')).toHaveTextContent('Was on air')
    unmount()
    render(<NowCard feed={open({ last_heard: [] })} size="compact" />)
    expect(screen.getByText('Nobody heard yet. The live caller shows here.')).toBeInTheDocument()
  })

  it('Tall lists 8 calls before the one shown; Normal keeps its few', () => {
    const { rerender } = render(<NowCard feed={open()} variant="compact" size="tall" />)
    const items = () => card('Now').querySelectorAll('.now-earlier li').length
    expect(items()).toBe(NOW_EARLIER_TALL)
    rerender(<NowCard feed={open()} variant="compact" />)
    expect(items()).toBeLessThan(NOW_EARLIER_TALL)
    expect(screen.getByText('Pat')).toBeInTheDocument()
  })
})

describe('the Radio card', () => {
  it('Compact: the frequency line, Modem and TRX; no mode, facts or programming', () => {
    render(<RadioCard feed={open()} variant="compact" size="compact" />)
    const radio = card('Radio')
    expect(within(radio).getByTestId('radio-line')).toHaveTextContent('438.800/433.800 · duplex')
    expect(within(radio).getByTestId('modem')).toBeInTheDocument()
    expect(within(radio).getByText('TRX')).toBeInTheDocument()
    expect(within(radio).queryByTestId('mode')).toBeNull()
    expect(within(radio).queryByTestId('radio-facts')).toBeNull()
    expect(within(radio).queryByRole('button', { name: /Program/ })).toBeNull()
  })

  it('Compact keeps a Mode fault, in the same words', () => {
    render(<RadioCard feed={open({ mode: 'error' })} variant="compact" size="compact" />)
    const mode = screen.getByTestId('mode')
    expect(mode).toHaveTextContent('Error')
    expect(mode.querySelector('[data-tone="error"]')).not.toBeNull()
  })

  it('Tall adds the desktop card’s sparklines; Normal on the phone has none', () => {
    const { rerender } = render(<RadioCard feed={open()} variant="compact" size="tall" />)
    expect(screen.getByText('BER, RF calls')).toBeInTheDocument()
    expect(screen.getByTestId('mode')).toBeInTheDocument()
    rerender(<RadioCard feed={open()} variant="compact" />)
    expect(screen.queryByText('BER, RF calls')).toBeNull()
  })
})

describe('the Networks card', () => {
  it('Compact: a name and its state per network, on one row; no Open Networks', () => {
    render(<NetworksCard feed={open()} variant="compact" size="compact" />)
    const networks = card('Networks')
    expect(within(networks).getByTestId('network-chips')).toBeInTheDocument()
    expect(within(networks).getByTestId('dmr-link-BM')).toHaveTextContent('DMR BM Logged in')
    expect(within(networks).queryByRole('link', { name: /Open Networks/ })).toBeNull()
  })

  it('Compact keeps Auth failed and its fix link', () => {
    resetAuth({ status: 'signed-in', user: { username: 'admin', role: 'admin' }, csrf: 'tok' })
    render(
      <NetworksCard
        feed={open({ dmr_networks: { BM: { action: 'failed', reason: 'auth', since: 't' } } })}
        variant="compact"
        size="compact"
      />,
    )
    const bm = screen.getByTestId('dmr-link-BM')
    expect(bm).toHaveTextContent('Auth failed')
    expect(bm.querySelector('[data-tone="error"]')).not.toBeNull()
    expect(within(bm).getByRole('link', { name: 'Check the password for BM' })).toHaveAttribute(
      'href',
      '/settings/networks?network=BM',
    )
  })

  const dstarOn = (g: NonNullable<Snapshot['dstar_gateway']>) =>
    open({ modes: { ...SNAP.modes, 'D-Star': { enabled: true, supported: true } }, dstar_gateway: g })

  it('Compact folds a REF row in trouble into D-Star, with its help link', () => {
    render(<NetworksCard feed={dstarOn({ ref_hosts: 0 })} variant="compact" size="compact" />)
    const dstar = within(screen.getByTestId('network-chips')).getByTestId('dstar-link')
    expect(dstar).toHaveTextContent('No host list')
    expect(dstar.querySelector('[data-tone="warn"]')).not.toBeNull()
    expect(within(dstar).getByTestId('dstar-hosts-help')).toBeInTheDocument()
  })

  it('Compact keeps both REF helps when both REF rows are in trouble', () => {
    render(<NetworksCard feed={dstarOn({ ref_hosts: 0, dplus_reply: 'OKRO' })} variant="compact" size="compact" />)
    const dstar = screen.getByTestId('dstar-link')
    expect(within(dstar).getByTestId('dstar-hosts-help')).toBeInTheDocument()
    expect(within(dstar).getByTestId('dstar-registration-help')).toBeInTheDocument()
  })
})

describe('the Services card', () => {
  it('Compact: a chip per service by its short name; no details or Open System', () => {
    render(<ServicesCard snapshot={SNAP} size="compact" />)
    const services = card('Services')
    const chips = within(services).getByTestId('service-chips')
    expect(within(chips).getByTestId('service-chip-pill-mmdvm-host')).toHaveTextContent('host')
    expect(within(chips).getByTestId('service-chip-pill-dmr-gateway')).toHaveTextContent('dmrgw')
    expect(within(services).queryByTestId('service-mmdvm-host')).toBeNull()
    expect(within(services).queryByRole('link', { name: /Open System/ })).toBeNull()
  })

  it('Compact says a stopped service’s state in words; healthy ones stay a name', async () => {
    runs = [
      { name: 'mmdvm-host', state: 'stopped' },
      { name: 'dmr-gateway', state: 'running' },
    ]
    render(<ServicesCard snapshot={SNAP} size="compact" />)
    const chip = () => screen.getByTestId('service-chip-pill-mmdvm-host')
    await waitFor(() => expect(chip()).toHaveAttribute('data-tone', 'error'))
    expect(chip()).toHaveTextContent(/^host Stopped/)
    expect(screen.getByTestId('service-chip-pill-dmr-gateway')).toHaveTextContent(/^dmrgw/)
    expect(screen.getByTestId('service-chip-pill-dmr-gateway')).not.toHaveTextContent(/^dmrgw Running/)
  })
})
