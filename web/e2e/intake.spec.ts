import { expect, test } from './fixtures'
import { MANAGER } from './urls'

test('identifies an entry, edits its draft, and applies it', async ({
  page,
  manager,
}) => {
  await page.goto(`${MANAGER}/#/intake`)
  await expect(page.getByRole('heading', { level: 1, name: 'Intake' })).toBeVisible()
  await page.getByRole('button', { name: 'Identify decline.epub' }).click()
  await page
    .getByTestId('entry')
    .filter({ hasText: 'decline.epub' })
    .getByRole('link', { name: 'Review The Decline of the West' })
    .click()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(
    'Review: The Decline of the West',
  )
  await expect(page.getByTestId('candidate')).toHaveCount(2)
  await expect(page.getByTestId('candidate').first()).toContainText(
    'Library of Congress, Open Library',
  )

  await page.getByLabel('Subtitle').fill('Form and Actuality')
  await page.getByLabel('Form', { exact: true }).selectOption('treatise')
  await page.getByLabel('History', { exact: true }).check()
  await page.getByLabel('Role').first().selectOption({ label: 'Compiler' })
  await page.getByRole('button', { name: 'Apply' }).click()

  await expect(page.getByTestId('applied')).toContainText('[b7q2].epub')
  const drafts = manager.sent.filter(sent => sent.method === 'PUT').map(sent => sent.body)
  expect(drafts).toMatchObject([
    {
      work: { form: 'treatise', subjects: ['history'], contributors: [{ role: 'com' }] },
      edition: { subtitle: 'Form and Actuality' },
    },
  ])
  expect(manager.find(1)?.status).toBe('applied')
})

test('refuses to apply a draft with a contributor without a role', async ({
  page,
  manager,
}) => {
  await page.goto(`${MANAGER}/#/intake/2`)
  await expect(page.getByTestId('write-block')).toBeVisible()
  await page.getByRole('button', { name: 'Add a contributor' }).first().click()
  await page.getByLabel('Name').nth(1).fill('Helps, Arthur')
  await page.getByLabel('Role').nth(1).selectOption({ label: 'No role' })
  await page.getByRole('button', { name: 'Apply' }).click()
  await expect(page.getByTestId('problems')).toBeVisible()
  expect(manager.sent.filter(sent => sent.method !== 'GET')).toEqual([])
})

test('rejects an entry and returns to the queue', async ({ page, manager }) => {
  await page.goto(`${MANAGER}/#/intake/2`)
  await page.getByRole('button', { name: 'Reject' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Intake' })).toBeVisible()
  await page.getByRole('tab', { name: /^Rejected/ }).click()
  await expect(page.getByTestId('entry')).toHaveCount(1)
  expect(manager.find(2)?.status).toBe('rejected')
})
