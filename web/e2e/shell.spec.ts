import { expect, test } from './fixtures'
import { CAPTURE } from './urls'

test('the installed app opens offline from the service worker cache', async ({
  page,
  context,
}) => {
  await page.goto(CAPTURE)
  await page.evaluate(async () => {
    await navigator.serviceWorker.ready
  })
  // The first visit registers the worker; the page it controls is the second.
  await page.reload()
  await expect
    .poll(async () => page.evaluate(() => navigator.serviceWorker.controller !== null))
    .toBe(true)
  await context.setOffline(true)
  await page.reload()
  await expect(
    page.getByRole('heading', { level: 1, name: 'folio capture' }),
  ).toBeVisible()
  await expect(page.getByRole('button', { name: 'Save the capture' })).toBeVisible()
})
