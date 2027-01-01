import { expect, test } from './fixtures'
import { MANAGER } from './urls'

import type { Page } from '@playwright/test'

const PREFIX = '/folio'

/**
 * Serves the built manager app below `PREFIX` as a reverse proxy in front of folio does: each
 * request's path without the prefix goes to the app, and the page's base element names the
 * prefix, as folio sets it from `X-Forwarded-Prefix`. The manager fake answers the API.
 */
async function serveBelowPrefix(page: Page): Promise<void> {
  const app = new RegExp(`^${MANAGER}${PREFIX}/(?!api/)`)
  await page.route(app, async route => {
    const url = new URL(route.request().url())
    const path = url.pathname.slice(PREFIX.length)
    const response = await route.fetch({ url: `${MANAGER}${path}${url.search}` })
    if (path !== '/') {
      await route.fulfill({ response })
      return
    }
    const body = (await response.text()).replace(
      '<base href="/" />',
      `<base href="${PREFIX}/" />`,
    )
    await route.fulfill({ response, body })
  })
}

test('runs below a path prefix, with every request under the prefix', async ({
  page,
  manager,
}) => {
  manager.prefix = PREFIX
  await serveBelowPrefix(page)
  const requested: string[] = []
  page.on('request', request => {
    requested.push(new URL(request.url()).pathname)
  })

  await page.goto(`${MANAGER}${PREFIX}/#/library`)
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Library')
  await expect(page.getByTestId('row')).toHaveCount(3)
  await page.getByRole('link', { name: 'Untergang des Abendlandes' }).click()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(
    'Untergang des Abendlandes',
  )
  await expect(page.getByRole('link', { name: /^Download/ })).toHaveJSProperty(
    'href',
    `${MANAGER}${PREFIX}/files/b7q2?download=1`,
  )
  await page.getByRole('link', { name: 'Intake' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Intake' })).toBeVisible()
  await expect(page).toHaveURL(`${MANAGER}${PREFIX}/#/intake`)

  expect(manager.sent.map(sent => sent.path)).toContain(`${PREFIX}/api/intake`)
  expect(requested.filter(path => !path.startsWith(`${PREFIX}/`))).toEqual([])
})
