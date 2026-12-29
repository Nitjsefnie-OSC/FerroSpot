// A BrandMeister network's write-only API key on Settings → Network logins
// (#508, decision 116). The simulator's config is read-only and has no
// network, and a real key check would reach BrandMeister, so each test sets
// up its own state in the browser: the config the page reads gains a
// BrandMeister network, with a saved key (the placeholder) or none. Nothing
// is applied.
import AxeBuilder from '@axe-core/playwright'
import { expect, test, type Locator, type Page } from '@playwright/test'
import { issue, TARGETS } from './targets.ts'

const WCAG = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22a', 'wcag22aa']
/** An obviously made-up key. */
const KEY = 'fake-e2e-bm-api-key'
const NETWORK = '\n[[dmr.networks]]\nname = "BM"\naddress = "3104.master.brandmeister.network"\npassword = "********"\n'

/** The strict axe pass over the key field, in light and in dark. Only the
 * field: with it in view the entry's own *Remove* button is scrolled under
 * the sticky status bar, and axe then reads that button's text against
 * whatever badge the simulator shows above it (a red TX, say). */
async function axeClean(page: Page) {
  for (const colorScheme of ['dark', 'light'] as const) {
    await page.emulateMedia({ colorScheme })
    const { violations } = await new AxeBuilder({ page })
      .options({ rules: { 'target-size': { enabled: true } } })
      .withTags(WCAG)
      .include('[data-path="dmr.networks[0].api_key"]')
      .analyze()
    expect(violations.map((v) => `${colorScheme} ${v.impact} ${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual([])
  }
}

/** The page with a BrandMeister network, with a saved key or without one. */
async function withNetwork(page: Page, saved: boolean): Promise<Locator> {
  await page.route('**/api/v1/config', async (route) => {
    if (route.request().method() !== 'GET') return route.continue()
    const response = await route.fetch()
    await route.fulfill({ response, body: (await response.text()) + NETWORK + (saved ? 'api_key = "********"\n' : '') })
  })
  await page.goto(`${TARGETS.sim}/settings/networks`)
  const field = page.locator('[data-path="dmr.networks[0].api_key"]')
  await expect(field.getByText(saved ? 'Saved (hidden)' : 'Not set')).toBeVisible()
  return field
}

test('a saved key is quiet, and Remove key can be taken back', { annotation: issue(508) }, async ({ page }) => {
  const field = await withNetwork(page, true)
  // The everyday view: no help line.
  await expect(field.getByText(/^Optional\./)).toHaveCount(0)
  const change = field.getByRole('button', { name: 'Change' })
  await expect(change).toHaveAccessibleDescription(/^BrandMeister API key/)
  await axeClean(page)
  await field.getByRole('button', { name: 'Remove key' }).click()
  await expect(field.getByText('Removed when you apply')).toBeVisible()
  await expect(field.getByRole('button', { name: 'Keep the saved one' })).toBeFocused()
  await axeClean(page)
  await field.getByRole('button', { name: 'Keep the saved one' }).click()
  await expect(change).toBeFocused()
})

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true })

  const sideways = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)

  test('a saved key fits 390 and 320 px with 44 px targets', { annotation: issue(508) }, async ({ page }) => {
    const field = await withNetwork(page, true)
    await field.scrollIntoViewIfNeeded()
    expect(await sideways(page)).toBeLessThanOrEqual(0)
    for (const b of await field.getByRole('button').all()) expect((await b.boundingBox())!.height).toBeGreaterThanOrEqual(44)
    // Change and Remove key sit together, under "Saved (hidden)".
    const y = async (l: Locator) => (await l.boundingBox())!.y
    const change = field.getByRole('button', { name: 'Change' })
    expect(Math.abs((await y(change)) - (await y(field.getByRole('button', { name: 'Remove key' }))))).toBeLessThan(8)
    expect(await y(change)).toBeGreaterThan(await y(field.getByText('Saved (hidden)')))
    await axeClean(page)
    await page.setViewportSize({ width: 320, height: 844 })
    expect(await sideways(page)).toBeLessThanOrEqual(0)
  })

  test('a typed key never reaches the markup or a URL, however long', { annotation: issue(508) }, async ({ page }) => {
    const field = await withNetwork(page, false)
    await field.scrollIntoViewIfNeeded()
    const box = page.getByLabel('BrandMeister API key', { exact: true })
    await expect(box).toHaveAccessibleDescription(/^Not set Optional\. From SelfCare → Profile Settings → API Keys\. It opens your whole BrandMeister account\./)
    await expect(field.getByRole('button', { name: 'Show key' })).toHaveAttribute('aria-pressed', 'false')
    await axeClean(page)
    const carried: string[] = []
    page.on('request', (r) => {
      if (r.url().includes(KEY) || r.postData()?.includes(KEY)) carried.push(new URL(r.url()).pathname + new URL(r.url()).search)
    })
    // Pasted with a space and a line break around it, and long: it scrolls
    // inside its box.
    await box.fill(` ${KEY}${'-x'.repeat(200)} `)
    await expect(field.getByText('New, saved when you apply')).toBeVisible()
    expect(await box.inputValue()).toBe(`${KEY}${'-x'.repeat(200)}`)
    expect(await sideways(page)).toBeLessThanOrEqual(0)
    expect(await page.content()).not.toContain(KEY)
    await expect(page.getByRole('status').filter({ hasText: /change/ }).first()).toBeVisible()
    // Only the config API's check and preview are sent it, in the body.
    await expect.poll(() => carried.length).toBeGreaterThan(0)
    for (const url of carried) expect(url).toMatch(/^\/api\/v1\/config\/(validate|preview)$/)
  })
})
