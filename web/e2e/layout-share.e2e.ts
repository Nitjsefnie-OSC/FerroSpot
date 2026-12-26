// Export a dashboard layout (#426 part B6, docs/ux.md "Dashboard"): *Layout
// options* downloads the layout this page shows as a layout file.
import { readFile } from 'node:fs/promises'
import { expect, test, type Page } from '@playwright/test'
import { resetLayout } from './auth.ts'
import { issue, TARGETS } from './targets.ts'

async function editDashboard(page: Page) {
  await page.goto(`${TARGETS.sim}/`)
  await expect(page.getByRole('region', { name: 'Now' })).toBeVisible()
  await page.getByRole('button', { name: 'Edit layout' }).click()
}

test.use({ viewport: { width: 1280, height: 800 } })
test.beforeEach(({ request }) => resetLayout(request, TARGETS.sim))
test.afterEach(({ request }) => resetLayout(request, TARGETS.sim))

test('Export layout downloads the layout this page shows', { annotation: issue(426) }, async ({ page }) => {
  await editDashboard(page)
  await page.getByRole('button', { name: 'Hide Services' }).click()
  await page.getByRole('button', { name: 'Layout options' }).click()
  const downloading = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Export layout' }).click()
  const download = await downloading
  expect(download.suggestedFilename()).toMatch(/^ferrospot-layout-\d{4}-\d{2}-\d{2}\.json$/)
  const file = JSON.parse(await readFile((await download.path())!, 'utf8'))
  expect(file).toMatchObject({ kind: 'ferrospot-layout', layout: { version: 2, desktop: { hidden: ['services'] }, phone: null } })
  // The popover closed, and focus went back to its button.
  await expect(page.getByRole('dialog', { name: 'Layout options' })).toBeHidden()
  await expect(page.getByRole('button', { name: 'Layout options' })).toBeFocused()
})
