// Export and import a dashboard layout (#426 part B6, docs/ux.md
// "Dashboard"): an exported file imports into another browser as the same
// layout, a bad file changes nothing, and *Undo import* puts the layout back.
import { readFile } from 'node:fs/promises'
import { expect, test, type Page } from '@playwright/test'
import { resetLayout } from './auth.ts'
import { issue, TARGETS } from './targets.ts'

const titles = (page: Page) => page.locator('.grid > .card-slot h2').allTextContents()

async function editDashboard(page: Page) {
  await page.goto(`${TARGETS.sim}/`)
  await expect(page.getByRole('region', { name: 'Now' })).toBeVisible()
  await page.getByRole('button', { name: 'Edit layout' }).click()
}

/** Choose a file with `text` in the import picker. */
async function importText(page: Page, text: string) {
  await page.getByRole('button', { name: 'Layout options' }).click()
  await page.getByRole('button', { name: 'Import layout…' }).click()
  await page.getByTestId('layout-import').setInputFiles({ name: 'layout.json', mimeType: 'application/json', buffer: Buffer.from(text) })
}

test.use({ viewport: { width: 1280, height: 800 } })
test.beforeEach(({ request }) => resetLayout(request, TARGETS.sim))
test.afterEach(({ request }) => resetLayout(request, TARGETS.sim))

test('an exported layout imports into another browser as the same layout, and undoes', { annotation: issue(426) }, async ({ browser, page }) => {
  await editDashboard(page)
  await page.getByRole('button', { name: 'Move Now' }).press('ArrowDown')
  await page.getByRole('button', { name: 'Hide Services' }).click()
  const layout = await titles(page)
  await page.getByRole('button', { name: 'Layout options' }).click()
  const downloading = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Export layout' }).click()
  const download = await downloading
  expect(download.suggestedFilename()).toMatch(/^ferrospot-layout-\d{4}-\d{2}-\d{2}\.json$/)
  const text = await readFile((await download.path())!, 'utf8')
  expect(JSON.parse(text)).toMatchObject({ kind: 'ferrospot-layout', layout: { version: 2, desktop: { hidden: ['services'] } } })

  // A viewer's browser with the built-in layout.
  const anon = await browser.newContext({ storageState: { cookies: [], origins: [] }, viewport: { width: 1280, height: 800 } })
  const viewer = await anon.newPage()
  await editDashboard(viewer)
  const builtIn = await titles(viewer)
  await importText(viewer, text)
  await expect(viewer.getByRole('button', { name: 'Undo import' })).toBeFocused()
  await expect.poll(() => titles(viewer)).toEqual(layout)
  await viewer.getByRole('button', { name: 'Undo import' }).click()
  await expect.poll(() => titles(viewer)).toEqual(builtIn)
  await expect(viewer.getByRole('button', { name: 'Layout options' })).toBeFocused()
  await anon.close()
})

test('a file that is not a layout, or from a newer FerroSpot, changes nothing', { annotation: issue(426) }, async ({ page }) => {
  await editDashboard(page)
  const before = await titles(page)
  const alert = page.locator('.dash-toolbar').getByRole('alert')
  await importText(page, 'not a layout')
  await expect(alert).toHaveText("This file isn't a FerroSpot layout. Choose a file made with Export layout.")
  await importText(page, JSON.stringify({ kind: 'ferrospot-layout', layout: { version: 3 } }))
  await expect(alert).toHaveText('This layout is from a newer FerroSpot. Update this hotspot, then import it again.')
  await importText(page, JSON.stringify({ version: 2, desktop: { items: [{ id: 'now', x: 0, y: 0, w: 0, h: 1 }], hidden: [] } }))
  await expect(alert).toHaveText('This layout file is damaged, so nothing was imported.')
  expect(await titles(page)).toEqual(before)
  expect(await page.evaluate(() => localStorage.getItem('ferrospot.dashboard.layout.desktop'))).toBeNull()
})
