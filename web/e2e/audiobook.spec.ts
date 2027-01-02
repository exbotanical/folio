import { audiobookPage } from '../test/support/data'

import { expect, test } from './fixtures'
import { MANAGER } from './urls'

test('shows an audiobook with its tracks and duration, and opens and downloads its folder', async ({
  page,
  manager,
}) => {
  manager.library.page = audiobookPage()
  await page.goto(`${MANAGER}/#/works/1`)
  const item = page.getByTestId('item').first()
  await expect(item.getByRole('heading', { level: 3 })).toHaveText('Audiobook')
  await expect(item.getByTestId('tracks')).toHaveText('12')
  await expect(item.getByTestId('duration')).toHaveText('10 h 05 min')
  await expect(item).toContainText('Folder name')
  await item.getByRole('button', { name: /^Open the folder/ }).click()
  await expect(page.getByText('The desktop opens the folder.')).toBeVisible()
  expect(manager.library.opened).toEqual(['b7q2'])
  await expect(
    item.getByRole('link', { name: 'Download Audiobook as a ZIP archive' }),
  ).toHaveAttribute('href', 'files/b7q2?download=1')
})
