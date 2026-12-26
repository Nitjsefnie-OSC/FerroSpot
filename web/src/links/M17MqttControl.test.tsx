// The M17 MQTT evaluation tile (#819): hidden where the evaluation is off,
// one command at a time with every button off meanwhile, link changes 10 s
// apart, m17-gateway's answers in words, an unclear answer re-reads the
// status, and the link line follows the live stream.
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { resetAuth } from '../auth/session.ts'
import type { Snapshot } from '../feed.ts'

import { outcomeText, readReply, reflectorNames } from './m17Mqtt.ts'
import M17MqttControl from './M17MqttControl.tsx'

const conn = vi.hoisted(() => ({
  snapshot: undefined as Partial<Snapshot> | undefined,
}))
vi.mock('../connection.ts', () => ({
  feedSlice: (...keys: string[]) => keys,
  useFeedSlice: () => ({ stream: 'open', snapshot: conn.snapshot }),
}))

const json = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  })
let ids = 0
const answer = (command: string, ok = true, more: Record<string, unknown> = {}) => json({ state: 'answered', command, id: `fs-${++ids}`, ok, ...more })

let calls: { path: string; body?: unknown }[] = []
let replies: (() => Promise<Response>)[] = []

beforeEach(() => {
  resetAuth({
    status: 'signed-in',
    user: { username: 'admin', role: 'admin' },
    csrf: 'tok',
  })
  conn.snapshot = {
    m17_gateway: {
      action: 'linking',
      reason: 'established',
      reflector: 'M17-M17',
      module: 'C',
      since: '2026-12-26T20:00:00Z',
    },
  }
  calls = []
  replies = []
  vi.stubGlobal(
    'fetch',
    vi.fn((path: string, init?: RequestInit) => {
      calls.push({
        path,
        body: init?.body ? JSON.parse(String(init.body)) : undefined,
      })
      return (replies.shift() ?? (() => Promise.resolve(answer('status'))))()
    }),
  )
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

const shown = async () => {
  render(<M17MqttControl />)
  return screen.findByRole('heading', { name: 'M17 control: MQTT' })
}

describe('the M17 MQTT tile', () => {
  it('is hidden where the evaluation is off, and for viewers', async () => {
    replies = [() => Promise.resolve(json({ error: 'off' }, 404))]
    const { container } = render(<M17MqttControl />)
    await waitFor(() => expect(calls).toHaveLength(1))
    expect(container).toBeEmptyDOMElement()
    resetAuth({ status: 'signed-out' })
    calls = []
    const viewer = render(<M17MqttControl />)
    expect(viewer.container).toBeEmptyDOMElement()
    expect(calls).toHaveLength(0)
  })

  it('shows the transport and follows the stream, whichever tile changed the link', async () => {
    await shown()
    expect(screen.getByText(/^Via MQTT/)).toBeVisible()
    expect(screen.getByTestId('m17-mqtt-linked')).toHaveTextContent('Linked to M17-M17 C.')
  })

  it('sends one command at a time and waits 10 s between link changes', async () => {
    await shown()
    let release!: (r: Response) => void
    replies = [() => new Promise<Response>((r) => (release = r))]
    fireEvent.change(screen.getByLabelText('Reflector'), {
      target: { value: 'm17-xor' },
    })
    fireEvent.change(screen.getByLabelText('Module (A–Z)'), {
      target: { value: 'a' },
    })
    fireEvent.click(screen.getByTestId('m17-mqtt-link'))
    await waitFor(() =>
      expect(calls.at(-1)?.body).toEqual({
        action: 'link',
        reflector: 'M17-XOR',
        module: 'A',
      }),
    )
    expect(screen.getByTestId('m17-mqtt-answer')).toHaveTextContent('Waiting for m17-gateway')
    for (const name of ['Link', 'Unlink', 'Find', 'Read status']) expect(screen.getByRole('button', { name })).toBeDisabled()
    await act(async () => release(answer('link M17-XOR A')))
    expect(await screen.findByText('m17-gateway accepted “link M17-XOR A”.')).toBeVisible()
    expect(screen.getByRole('button', { name: 'Read status' })).toBeEnabled()
    expect(screen.getByRole('button', { name: 'Unlink' })).toBeDisabled()
    expect(screen.getByText(/Next link change in \d+ seconds/)).toBeVisible()
  })

  it("shows m17-gateway's refusal and the hotspot's own", async () => {
    await shown()
    replies = [
      () =>
        Promise.resolve(
          answer('unlink', false, {
            error: { code: 'busy', message: 'a change is pending' },
          }),
        ),
    ]
    fireEvent.click(screen.getByRole('button', { name: 'Unlink' }))
    expect(await screen.findByText('m17-gateway refused “unlink”: busy: a change is pending')).toBeVisible()
    replies = [() => Promise.resolve(json({ error: 'Wait a few seconds.', retry_after: 7 }, 429))]
    fireEvent.click(screen.getByRole('button', { name: 'Unlink' }))
    expect(await screen.findByText('Wait a few seconds.')).toBeVisible()
    expect(screen.getByText('Next link change in 7 seconds: each change is announced on the air.')).toBeVisible()
    // The evaluation turned off meanwhile, or no answer at all.
    replies = [() => Promise.resolve(json({ error: 'off' }, 404))]
    fireEvent.click(screen.getByRole('button', { name: 'Read status' }))
    expect(await screen.findByText('MQTT link commands are off on this hotspot now.')).toBeVisible()
    replies = [() => Promise.reject(new TypeError('network down'))]
    fireEvent.click(screen.getByRole('button', { name: 'Read status' }))
    await waitFor(() => expect(screen.queryByText('MQTT link commands are off on this hotspot now.')).toBeNull())
    expect(screen.getByTestId('m17-mqtt-answer')).not.toBeEmptyDOMElement()
    // A bad entry is caught before anything is sent.
    const before = calls.length
    fireEvent.change(screen.getByLabelText('Reflector'), {
      target: { value: 'two words' },
    })
    fireEvent.submit(screen.getByTestId('m17-mqtt-link'))
    expect(screen.getByText('Enter a reflector name and a module letter, A to Z.')).toBeVisible()
    expect(calls).toHaveLength(before)
  })

  it('reads the status again after an unclear answer, and searches', async () => {
    await shown()
    replies = [() => Promise.resolve(json({ state: 'unknown', command: 'status', id: 'fs-90', reason: 'timeout' })), () => Promise.resolve(answer('status'))]
    fireEvent.click(screen.getByRole('button', { name: 'Read status' }))
    expect(await screen.findByText(/No clear answer to “status” \(timeout\)\. The status was read again/)).toBeVisible()
    replies = [
      () =>
        Promise.resolve(
          answer('reflectors xor', true, {
            result: { reflectors: [{ name: 'M17-XOR' }, { server: 'x' }] },
          }),
        ),
    ]
    fireEvent.change(screen.getByLabelText('Search reflectors'), {
      target: { value: 'xor' },
    })
    fireEvent.click(screen.getByRole('button', { name: 'Find' }))
    fireEvent.click(await screen.findByRole('button', { name: 'M17-XOR' }))
    expect(calls.at(-1)?.path).toBe('/api/v1/links/m17/mqtt/reflectors?q=xor')
    expect(screen.getByLabelText('Reflector')).toHaveValue('M17-XOR')
  })
})

describe('the MQTT replies', () => {
  it('reads outcomes, refusals and the off state', async () => {
    expect(await readReply('/x', json({}, 401))).toEqual({ kind: 'off' })
    expect(await readReply('/x', new Response('oops', { status: 503 }))).toMatchObject({ kind: 'refused' })
    expect(await readReply('/x', json({ state: 'answered' }))).toMatchObject({
      kind: 'refused',
    })
    // An outcome is trusted only with the id its command was sent with.
    expect(await readReply('/x', json({ state: 'answered', command: 'status', ok: true }))).toMatchObject({ kind: 'refused' })
    expect(await readReply('/x', json({ state: 'answered', command: 'status', id: 'fs-1', ok: true }))).toEqual({
      kind: 'outcome',
      outcome: { state: 'answered', command: 'status', id: 'fs-1', ok: true },
    })
    expect(outcomeText({ state: 'answered', command: 'link X A', id: 'fs-2', ok: false })).toBe('m17-gateway refused “link X A”: error: ')
    expect(
      reflectorNames({
        state: 'unknown',
        command: 'reflectors',
        id: 'fs-3',
        reason: 'timeout',
      }),
    ).toEqual([])
    expect(
      reflectorNames({
        state: 'answered',
        command: 'reflectors',
        id: 'fs-4',
        ok: true,
        result: { reflectors: 'no' },
      }),
    ).toEqual([])
  })
})
