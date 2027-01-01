import { Buffer } from 'node:buffer'

import { expect, test } from './fixtures'
import { CAPTURE } from './urls'

// The routes answer the page's own requests; a service worker's requests bypass them.
test.use({ serviceWorkers: 'block' })

test('queues captures while offline and uploads them when the browser comes online', async ({
  page,
  context,
  capture,
}) => {
  await page.goto(CAPTURE)
  await expect(
    page.getByRole('heading', { level: 1, name: 'folio capture' }),
  ).toBeVisible()
  await expect(page.getByTestId('pending')).toHaveText('No captures wait to upload.')

  await page.getByLabel('ISBN').fill('0-19-506634-0')
  await expect(page.getByTestId('owned')).toContainText('The Decline of the West')

  capture.offline = true
  await context.setOffline(true)
  await page.getByLabel('Condition').selectOption('fine')
  await page.getByLabel('Cover photo').setInputFiles({
    name: 'cover.jpg',
    mimeType: 'image/jpeg',
    buffer: Buffer.from([0xff, 0xd8, 0xff, 0xe0]),
  })
  await page.getByRole('button', { name: 'Save the capture' }).click()
  await expect(page.getByTestId('pending')).toHaveText('1 capture waits to upload.')
  await page.getByLabel('ISBN').fill('9780394414256')
  await page.getByRole('button', { name: 'Save the capture' }).click()
  await expect(page.getByTestId('pending')).toHaveText('2 captures wait to upload.')
  await expect(page.getByTestId('queued')).toHaveCount(2)

  // The queue is in IndexedDB, so a reload keeps it while the server is out of reach.
  await context.setOffline(false)
  await page.reload()
  await expect(page.getByTestId('pending')).toHaveText('2 captures wait to upload.')

  await context.setOffline(true)
  capture.offline = false
  await context.setOffline(false)
  await expect(page.getByTestId('pending')).toHaveText('No captures wait to upload.')
  expect(capture.recorded.size).toBe(2)
})
