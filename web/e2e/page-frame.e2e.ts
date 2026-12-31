// Every page sits in the same frame (#556): its section starts and ends where
// the others' do, nothing is centred narrower, and the space under the `h1` is
// the heading's own margin. The Networks page used to be a 48rem grid, centred
// by `main > *`, with the grid's gap added under its heading. System is the
// reference: a page of cards, like Networks.
import { expect, test, type Page } from '@playwright/test'
import { TARGETS } from './targets.ts'

/** Where the page's section sits, and the space from its `h1` to what follows. */
async function frame(page: Page, path: string, testId: string) {
  await page.goto(`${TARGETS.sim}${path}`)
  const section = page.getByTestId(testId)
  await expect(section.locator('h1')).toBeVisible()
  // The first thing under the heading, drawn (a card or the cards' grid).
  await expect(section.locator('h1 + *')).toBeVisible()
  return section.evaluate((s) => {
    const h1 = s.querySelector('h1')!.getBoundingClientRect()
    const next = s.querySelector('h1 + *')!.getBoundingClientRect()
    const box = s.getBoundingClientRect()
    return { left: Math.round(box.left), width: Math.round(box.width), gap: Math.round(next.top - h1.bottom) }
  })
}

for (const viewport of [
  { name: 'desktop', width: 1280, height: 900 },
  { name: 'phone', width: 390, height: 844 },
]) {
  test(`Networks is in the same page frame as System, ${viewport.name} (#556)`, async ({ page }) => {
    await page.setViewportSize(viewport)
    const system = await frame(page, '/system', 'page-system')
    const networks = await frame(page, '/networks', 'page-networks')
    expect(networks).toEqual(system)
  })
}
