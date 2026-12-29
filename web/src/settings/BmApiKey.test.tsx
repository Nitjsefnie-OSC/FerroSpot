// Settings → Network logins: a BrandMeister network's write-only API key
// (#508, decision 116), against the demo's config API. The key is a
// whole-account secret: once saved, its value is never in the page, the
// review or a request other than the config API's.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { resetAuth } from '../auth/session.ts'
import { DEMO_CONFIG, demoConfigResponse, resetDemoConfig, setDemoConfig } from '../demo/config.ts'
import { apiKeyPath, fieldFocusPath } from './loginLink.ts'
import Settings from './Settings.tsx'
import { CHECK_DELAY_MS, editor, resetEditor } from './store.ts'

class InertEventSource {
  addEventListener() {}
  close() {}
}

/** An obviously made-up key. */
const KEY = 'fake-bm-api-key-for-tests-only'
const PATH = 'dmr.networks[0].api_key'

/** The demo's config with a saved key on its BrandMeister network. */
const WITH_KEY = DEMO_CONFIG.replace('password = "demo-password"', `password = "demo-password"\napi_key = "${KEY}"`)

let calls: { method: string; url: string; body?: string }[]

beforeEach(() => {
  calls = []
  resetDemoConfig()
  resetEditor()
  vi.stubGlobal('EventSource', InertEventSource)
  vi.spyOn(window, 'scrollTo').mockImplementation(() => {})
  resetAuth({ status: 'signed-in', user: { username: 'admin', role: 'admin' }, csrf: 'tok' })
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: string, init?: RequestInit) => {
      const url = new URL(input, 'http://localhost')
      const method = init?.method ?? 'GET'
      const body = typeof init?.body === 'string' ? init.body : undefined
      calls.push({ method, url: url.pathname + url.search, body })
      const r = await demoConfigResponse(method, url, body, () => 0, init?.signal ?? undefined)
      return r ?? new Promise<Response>(() => {})
    }),
  )
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  window.history.replaceState(null, '', '/')
})

const field = () => document.querySelector<HTMLElement>(`[data-path="${PATH}"]`)

async function settle() {
  await act(async () => {
    await new Promise((r) => setTimeout(r, CHECK_DELAY_MS + 20))
  })
  await act(async () => {
    await new Promise((r) => setTimeout(r, 20))
  })
}

/** Review and apply the draft; the sheet, once applied. */
async function apply() {
  await settle()
  fireEvent.click(screen.getByRole('button', { name: 'Review and apply' }))
  const sheet = screen.getByRole('dialog', { name: 'Review changes' })
  const review = sheet.textContent!
  fireEvent.click(within(sheet).getByRole('button', { name: 'Apply' }))
  expect(await within(sheet).findByRole('status')).toHaveTextContent('Applied.')
  return { sheet, review }
}

describe('Settings → Network logins: BrandMeister API key', () => {
  it('shows only on a BrandMeister network, and on another while it holds a key', async () => {
    render(<Settings page="networks" />)
    await screen.findByLabelText('Server')
    // The demo's network is BrandMeister, without a key: an empty box.
    const box = screen.getByLabelText('BrandMeister API key')
    expect(box).toHaveValue('')
    expect(box).toHaveAccessibleDescription(/^Not set Optional\. From SelfCare → Profile Settings → API Keys\. It opens your whole BrandMeister account\./)
    expect(box).toHaveAttribute('type', 'password')
    expect(box).toHaveAttribute('translate', 'no')
    expect(box).toHaveAttribute('autocomplete', 'off')
    expect(box).toHaveAttribute('spellcheck', 'false')
    expect(box).toHaveClass('mono')
    expect(screen.getByRole('button', { name: 'Show key' })).toHaveAttribute('aria-pressed', 'false')
    // Directly under the password.
    const paths = [...document.querySelectorAll('[data-path^="dmr.networks[0]."]')].map((e) => e.getAttribute('data-path'))
    expect(paths.indexOf(PATH)).toBe(paths.indexOf('dmr.networks[0].password') + 1)
    fireEvent.change(screen.getByLabelText('Server'), { target: { value: 'tgif.network' } })
    expect(field()).toBeNull()
    fireEvent.change(screen.getByLabelText('Server'), { target: { value: '3104.master.brandmeister.network' } })
    expect(field()).not.toBeNull()
    // A key on another network (the server refuses it there) can be removed.
    fireEvent.change(screen.getByLabelText('BrandMeister API key'), { target: { value: KEY } })
    fireEvent.change(screen.getByLabelText('Server'), { target: { value: 'tgif.network' } })
    expect(field()).not.toBeNull()
  })

  it('drops the spaces and line breaks around a pasted key', async () => {
    render(<Settings page="networks" />)
    const input = await screen.findByLabelText('BrandMeister API key')
    fireEvent.change(input, { target: { value: `  ${KEY} \n` } })
    expect(input).toHaveValue(KEY)
    expect(JSON.stringify(editor.get().draft)).toContain(`"${KEY}"`)
    fireEvent.change(input, { target: { value: '  ' } })
    expect(input).toHaveAccessibleDescription(/^Not set/)
  })

  it('leaves a saved key on a network that isn’t BrandMeister only Remove key', async () => {
    setDemoConfig(WITH_KEY.replace('demo.brandmeister.example', 'tgif.network'))
    render(<Settings page="networks" />)
    await screen.findByLabelText('Server')
    const box = field()!
    expect(within(box).getByText('Saved (hidden)')).toBeInTheDocument()
    expect(within(box).queryByRole('button', { name: 'Change' })).toBeNull()
    expect(box.querySelector('.cfg-help')).toBeNull()
    fireEvent.click(within(box).getByRole('button', { name: 'Remove key' }))
    // Still there until the removal is applied, with the way back.
    expect(within(box).getByText('Removed when you apply')).toBeInTheDocument()
    fireEvent.click(within(box).getByRole('button', { name: 'Keep the saved one' }))
    expect(within(box).getByRole('button', { name: 'Remove key' })).toHaveFocus()
  })

  it('closes an open, empty Change when Server moves off BrandMeister', async () => {
    setDemoConfig(WITH_KEY)
    render(<Settings page="networks" />)
    await screen.findByLabelText('Server')
    fireEvent.click(within(field()!).getByRole('button', { name: 'Change' }))
    expect(within(field()!).getByText('Type the new one')).toBeInTheDocument()
    fireEvent.change(screen.getByLabelText('Server'), { target: { value: 'tgif.network' } })
    const box = field()!
    expect(within(box).getByText('Saved (hidden)')).toBeInTheDocument()
    expect(within(box).queryByRole('button', { name: 'Change' })).toBeNull()
    expect(within(box).queryByRole('button', { name: 'Keep the saved one' })).toBeNull()
    expect(within(box).getByRole('button', { name: 'Remove key' })).toBeInTheDocument()
    expect(box.querySelector('.cfg-help')).toBeNull()
    // Back on BrandMeister: Change again, not the box.
    fireEvent.change(screen.getByLabelText('Server'), { target: { value: '3104.master.brandmeister.network' } })
    expect(within(field()!).getByRole('button', { name: 'Change' })).toBeInTheDocument()
  })

  it('says where the key goes behind its (i), in every state', async () => {
    setDemoConfig(WITH_KEY)
    render(<Settings page="networks" />)
    fireEvent.click(await screen.findByRole('button', { name: 'About BrandMeister API key' }))
    expect(screen.getByText("FerroSpot sends the key only to BrandMeister's API, over HTTPS, and never shows it again. To stop a key working, revoke it in SelfCare.")).toBeInTheDocument()
    fireEvent.click(within(field()!).getByRole('button', { name: 'Remove key' }))
    expect(screen.getByRole('button', { name: 'About BrandMeister API key' })).toBeInTheDocument()
  })

  it('keeps a saved key behind Change and Remove key, and removes it only on apply', async () => {
    setDemoConfig(WITH_KEY)
    render(<Settings page="networks" />)
    await screen.findByLabelText('Server')
    const box = field()!
    expect(within(box).getByText('Saved (hidden)')).toBeInTheDocument()
    const change = within(box).getByRole('button', { name: 'Change' })
    // The everyday view is quiet: the help shows only beside a box.
    expect(change).toHaveAccessibleDescription(/^BrandMeister API key(?! Optional)/)
    expect(within(box).getByRole('button', { name: 'Remove key' })).toHaveAccessibleDescription(/^BrandMeister API key/)
    expect(box.querySelector('.cfg-help')).toBeNull()
    // Changed, then left blank: the saved key stays (the placeholder goes back).
    fireEvent.click(change)
    const input = screen.getByLabelText('BrandMeister API key')
    expect(input).toHaveValue('')
    expect(input).toHaveFocus()
    expect(input).toHaveAccessibleDescription(/^Type the new one Optional\./)
    fireEvent.change(input, { target: { value: 'x' } })
    fireEvent.change(input, { target: { value: '' } })
    await settle()
    expect(screen.queryByTestId('config-bar')).not.toBeInTheDocument()
    fireEvent.click(within(box).getByRole('button', { name: 'Keep the saved one' }))
    expect(within(box).getByRole('button', { name: 'Change' })).toHaveFocus()
    // Remove key: said beside the label, with a way back that takes focus.
    fireEvent.click(within(box).getByRole('button', { name: 'Remove key' }))
    expect(within(box).getByText('Removed when you apply')).toBeInTheDocument()
    expect(within(box).getByRole('button', { name: 'Keep the saved one' })).toHaveFocus()
    expect(box.querySelector('.cfg-help')).toBeNull()
    fireEvent.click(within(box).getByRole('button', { name: 'Keep the saved one' }))
    expect(within(box).getByText('Saved (hidden)')).toBeInTheDocument()
    fireEvent.click(within(box).getByRole('button', { name: 'Remove key' }))
    const { review } = await apply()
    expect(review).toContain('BM: BrandMeister API key')
    expect(review).toContain('Removed')
    const put = calls.find((c) => c.method === 'PUT')!
    expect(put.body).not.toContain('api_key')
    // Gone: the field offers an empty box again.
    expect(await screen.findByLabelText('BrandMeister API key')).toHaveAccessibleDescription(/^Not set/)
  })

  it('never puts a saved key in the page, the review or a request but the config API’s', async () => {
    const logged: unknown[] = []
    for (const level of ['log', 'info', 'warn', 'error', 'debug'] as const) {
      vi.spyOn(console, level).mockImplementation((...args: unknown[]) => void logged.push(...args))
    }
    render(<Settings page="networks" />)
    const input = await screen.findByLabelText('BrandMeister API key')
    fireEvent.change(input, { target: { value: KEY } })
    expect(input).toHaveAccessibleDescription(/^New, saved when you apply/)
    // Typed, it is in the box only: never in the markup.
    expect(document.body.innerHTML).not.toContain(KEY)
    const { sheet, review } = await apply()
    expect(review).toContain('BM: BrandMeister API key')
    expect(review).toContain('Changed (hidden)')
    expect(review).not.toContain(KEY)
    // Applied: at once a placeholder, in the page and in the editor.
    const box = field()!
    expect(within(box).getByText('Saved (hidden)')).toBeInTheDocument()
    expect(JSON.stringify(editor.get().saved)).not.toContain(KEY)
    expect(JSON.stringify(editor.get().draft)).not.toContain(KEY)
    fireEvent.click(within(sheet).getByRole('button', { name: 'Done' }))
    await settle()
    expect(document.body.innerHTML).not.toContain(KEY)
    const values = [...document.querySelectorAll('input')].map((i) => i.value)
    expect(values).not.toContain(KEY)
    // Sent to the config API only, in the body, never in a URL.
    const carried = calls.filter((c) => c.body?.includes(KEY) || c.url.includes(KEY))
    expect(carried.length).toBeGreaterThan(0)
    for (const c of carried) {
      expect(c.url).toMatch(/^\/api\/v1\/config(\/validate|\/preview|\?when=now)$/)
      expect(c.url).not.toContain(KEY)
    }
    expect(JSON.stringify(logged)).not.toContain(KEY)
  })

  it('is reached by a link that names the network and the field: Change, or the box without a key', async () => {
    expect(apiKeyPath('BM')).toBe('/settings/networks?network=BM&field=api_key')
    setDemoConfig(WITH_KEY)
    for (const link of [apiKeyPath('BM'), fieldFocusPath('networks', PATH)]) {
      window.history.replaceState(null, '', link)
      const r = render(<Settings page="networks" />)
      await waitFor(() => expect(within(field()!).getByRole('button', { name: 'Change' })).toHaveFocus())
      r.unmount()
    }
    resetDemoConfig()
    resetEditor()
    window.history.replaceState(null, '', apiKeyPath('BM'))
    render(<Settings page="networks" />)
    await waitFor(() => expect(screen.getByLabelText('BrandMeister API key')).toHaveFocus())
  })
})
