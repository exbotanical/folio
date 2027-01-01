import AxeBuilder from '@axe-core/playwright'

import { expect, test } from './fixtures'
import { CAPTURE, MANAGER } from './urls'

import type { Page } from '@playwright/test'

// The tags of the WCAG 2.0, 2.1, and 2.2 A and AA rules.
const WCAG_A_AA = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']

async function violations(page: Page): Promise<string[]> {
  const results = await new AxeBuilder({ page }).withTags(WCAG_A_AA).analyze()
  return results.violations.map(
    violation => `${violation.id} (${String(violation.nodes.length)})`,
  )
}

const MANAGER_PAGES: [name: string, path: string, heading: string][] = [
  ['library', '/#/library', 'Library'],
  ['work', '/#/works/1', 'Untergang des Abendlandes'],
  ['intake', '/#/intake', 'Intake'],
  ['review', '/#/intake/2', 'Review: The Decline of the West'],
  ['physical item', '/#/physical', 'Add physical item'],
  ['settings', '/#/settings', 'Settings'],
]

const SCHEMES: ('dark' | 'light')[] = ['light', 'dark']
const THEMES = ['studio', 'liner_notes', 'instrument_panel']

for (const [theme, colorScheme] of THEMES.flatMap(name =>
  SCHEMES.map(scheme => [name, scheme] as const),
)) {
  test.describe(`${theme} in the ${colorScheme} appearance`, () => {
    test.use({ colorScheme })

    test.beforeEach(async ({ page }) => {
      await page.addInitScript(name => {
        localStorage.setItem('folio.theme', name)
      }, theme)
    })

    for (const [name, path, heading] of MANAGER_PAGES) {
      test(`the ${name} page meets WCAG A and AA`, async ({ page, manager }) => {
        expect(manager.entries.length).toBeGreaterThan(0)
        await page.goto(`${MANAGER}${path}`)
        await expect(page.getByRole('heading', { level: 1 })).toHaveText(heading)
        await expect(page.getByText(/^Loading/)).toHaveCount(0)
        expect(await violations(page)).toEqual([])
      })
    }

    test('the bulk edit panel meets WCAG A and AA', async ({ page, manager }) => {
      expect(manager.library.last).toBeNull()
      await page.goto(`${MANAGER}/#/library`)
      await page.getByLabel('Select every work on the page').check()
      await page.getByRole('button', { name: 'Preview' }).click()
      await expect(page.getByRole('alert')).toBeVisible()
      expect(await violations(page)).toEqual([])
    })

    test('the work editor meets WCAG A and AA', async ({ page, manager }) => {
      expect(manager.library.page.id).toBe(1)
      await page.goto(`${MANAGER}/#/works/1`)
      await page.getByRole('button', { name: 'Edit' }).click()
      await expect(page.getByLabel('Preferred title')).toBeVisible()
      expect(await violations(page)).toEqual([])
    })

    test('the review page with a chosen candidate meets WCAG A and AA', async ({
      page,
      manager,
    }) => {
      expect(manager.find(2)?.status).toBe('review')
      await page.goto(`${MANAGER}/#/intake/2`)
      await page.getByRole('button', { name: 'Use candidate 2' }).click()
      await expect(page.getByTestId('chosen-status')).toBeVisible()
      await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
      expect(await violations(page)).toEqual([])
    })

    test('the capture app meets WCAG A and AA', async ({ page, capture }) => {
      expect(capture.fields.length).toBeGreaterThan(0)
      await page.goto(CAPTURE)
      await page.getByLabel('ISBN').fill('9780195066340')
      await expect(page.getByText('From the ISBN lookup')).toBeVisible()
      await expect(page.getByLabel('Condition')).toBeVisible()
      expect(await violations(page)).toEqual([])
    })
  })
}
