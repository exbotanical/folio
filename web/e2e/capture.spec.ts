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

test('fills the form and the cover from the ISBN lookup, every value editable', async ({
  page,
  capture,
}) => {
  await page.goto(CAPTURE)
  await page.getByLabel('ISBN').fill('0-19-506634-0')
  await expect(page.getByTestId('lookup')).toHaveAttribute('data-state', 'filled')
  await expect(page.locator('#capture-title')).toHaveValue('The Decline of the West')
  await expect(page.getByLabel(/^Authors/)).toHaveValue('Oswald Spengler')
  await expect(page.getByText('From the ISBN lookup')).toBeVisible()
  await page.locator('#capture-title').fill('The Decline of the West, abridged')
  await page.getByRole('button', { name: 'Save the capture' }).click()
  await expect.poll(() => capture.uploads.length).toBe(1)
  await expect(page.getByTestId('pending')).toHaveText('No captures wait to upload.')
  expect(capture.bodies[0]).toMatchObject({
    title: 'The Decline of the West, abridged',
    creators: ['Oswald Spengler'],
    year: 1991,
  })
  expect(capture.photos[0]).toBe(1)

  await page.getByLabel('ISBN').fill('9780394414256')
  await expect(page.getByTestId('lookup')).toHaveAttribute('data-state', 'missing')
  await expect(page.locator('#capture-title')).toHaveValue('')
})

const VIEWPORTS = [
  { width: 320, height: 640 },
  { width: 375, height: 740 },
  { width: 430, height: 932 },
  { width: 1280, height: 800 },
]

for (const viewport of VIEWPORTS) {
  test(`lays out the capture form without overlapping controls at ${String(viewport.width)} px`, async ({
    page,
    capture,
  }) => {
    expect(capture.fields.length).toBeGreaterThan(0)
    await page.setViewportSize(viewport)
    await page.goto(CAPTURE)
    await page.getByLabel('ISBN').fill('0-19-506634-0')
    await expect(page.getByText('From the ISBN lookup')).toBeVisible()
    const layout = await page.evaluate(() => {
      const boxes = [
        ...document.querySelectorAll(
          'form input, form select, form textarea, form button',
        ),
      ]
        .map(element => element.getBoundingClientRect())
        .filter(box => box.width > 0 && box.height > 0)
      const overlaps: string[] = []
      for (const [index, a] of boxes.entries()) {
        for (const b of boxes.slice(index + 1)) {
          const width = Math.min(a.right, b.right) - Math.max(a.left, b.left)
          const height = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top)
          if (width > 0.5 && height > 0.5) {
            overlaps.push(
              `${String(a.left)},${String(a.top)} and ${String(b.left)},${String(b.top)}`,
            )
          }
        }
      }
      return {
        controls: boxes.length,
        overlaps,
        overflow: document.documentElement.scrollWidth > globalThis.innerWidth,
      }
    })
    expect(layout.controls).toBeGreaterThan(10)
    expect({ overlaps: layout.overlaps, overflow: layout.overflow }).toEqual({
      overlaps: [],
      overflow: false,
    })
  })
}
