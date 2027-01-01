import { expect, test } from './fixtures'
import { MANAGER } from './urls'

test('adds a physical item from scanner input and opens its review', async ({
  page,
  manager,
}) => {
  await page.goto(`${MANAGER}/#/physical`)
  const isbn = page.getByLabel('ISBN')
  await expect(isbn).toBeFocused()
  await page.getByLabel('Condition').selectOption('near_fine')
  // A barcode scanner types the digits and Enter.
  await isbn.pressSequentially('9780195066340')
  await isbn.press('Enter')
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(
    'Review: The Decline of the West',
  )
  await expect(page).toHaveURL(/#\/intake\/3$/)
  expect(
    manager.sent.filter(sent => sent.method === 'POST').map(sent => sent.body),
  ).toEqual([{ isbn: '9780195066340', fields: { condition: 'near_fine' }, notes: null }])
})
