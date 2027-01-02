import { libraryRow } from '../test/support/data'

import { expect, test } from './fixtures'
import { MANAGER } from './urls'

import type { LibraryApi } from './library'

test('browses by subject, filters, and searches, with the view in the URL', async ({
  page,
  manager,
}) => {
  expect(manager.library.opened).toEqual([])
  await page.goto(`${MANAGER}/#/`)
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Library')
  const rows = page.getByTestId('row')
  await expect(rows).toHaveCount(3)

  await page.getByRole('treeitem', { name: /^History/ }).click()
  await expect(page).toHaveURL(/node=history/)
  await expect(rows).toHaveCount(1)
  await expect(rows.first()).toContainText('Iliad')

  const philosophy = page.getByRole('treeitem', { name: /^Philosophy 2/ })
  await philosophy.focus()
  await page.keyboard.press('ArrowRight')
  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(/node=philosophy\/history-culture/)
  await expect(rows.first()).toContainText('Untergang des Abendlandes')

  await page.getByRole('button', { name: 'Every work' }).click()
  await page.getByLabel('Format and copy').selectOption('pdf')
  await expect(page).toHaveURL(/holding=pdf/)
  await expect(rows).toHaveCount(1)
  await page.getByRole('button', { name: 'Clear filters' }).click()
  await expect(rows).toHaveCount(3)

  await page.getByLabel('Search titles and names').fill('edda')
  await page.getByRole('button', { name: 'Search', exact: true }).click()
  await expect(rows).toHaveCount(1)
  await page.reload()
  await expect(rows).toHaveCount(1)
  await expect(page.getByLabel('Search titles and names')).toHaveValue('edda')
  await expect(rows.first().getByTestId('cover-placeholder')).toBeVisible()
})

test('opens a work, opens and downloads its file, and lends and returns its copy', async ({
  page,
  manager,
}) => {
  await page.goto(`${MANAGER}/#/library`)
  await page.getByRole('link', { name: 'Untergang des Abendlandes' }).click()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(
    'Untergang des Abendlandes',
  )
  await expect(page.getByTestId('progress')).toContainText('45% on Kobo')
  await page.getByRole('button', { name: /^Open/ }).click()
  await expect(page.getByText('The desktop reader opens the file.')).toBeVisible()
  expect(manager.library.opened).toEqual(['b7q2'])
  await expect(page.getByRole('link', { name: /^Download/ })).toHaveAttribute(
    'href',
    'files/b7q2?download=1',
  )

  await page.getByLabel('Borrower').fill('A. Reader')
  await page.getByRole('button', { name: 'Lend' }).click()
  await expect(page.getByText('Lent to A. Reader on 2027-01-01.')).toBeVisible()
  await page.getByRole('button', { name: 'Return' }).click()
  await expect(page.getByLabel('Borrower')).toBeVisible()
  const loans = manager.sent.filter(sent => sent.path.includes('loans'))
  expect(loans.map(sent => sent.path)).toEqual([
    '/api/items/k3m9/loans',
    '/api/loans/4/return',
  ])
})

test('edits a work in the review editor and saves it', async ({ page, manager }) => {
  await page.goto(`${MANAGER}/#/works/1`)
  await page.getByRole('button', { name: 'Edit' }).click()
  await page.getByLabel('Preferred title').fill('Der Untergang des Abendlandes')
  await page.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(
    'Der Untergang des Abendlandes',
  )
  await expect(page.getByRole('button', { name: 'Edit' })).toBeVisible()
  const saved = manager.sent.filter(sent => sent.method === 'PUT').map(sent => sent.body)
  expect(saved).toMatchObject([
    {
      work: { preferred_title: 'Der Untergang des Abendlandes' },
      editions: [{ id: 10 }],
    },
  ])
})

test('bulk edits the selected works with a preview, applies the change, and undoes it', async ({
  page,
  manager,
}) => {
  await page.goto(`${MANAGER}/#/library`)
  await page.getByLabel('Select Untergang des Abendlandes').click()
  await page.getByLabel('Select Iliad').click({ modifiers: ['Shift'] })
  const panel = page.getByTestId('bulk')
  await expect(panel.getByRole('heading')).toHaveText('Bulk edit of 3 works')
  await panel.locator('#bulk-form-mode').selectOption('set')
  await panel.getByLabel('Form to set').selectOption('novel')
  await panel.getByRole('button', { name: 'History: leave' }).click()
  await expect(panel.getByRole('button', { name: 'History: add' })).toBeVisible()
  await expect(panel.getByRole('button', { name: 'Apply' })).toBeDisabled()
  await panel.getByRole('button', { name: 'Preview' }).click()
  await expect(panel.getByTestId('preview')).toContainText('Novel')
  await panel.getByRole('button', { name: 'Apply' }).click()
  await expect(panel.getByRole('status')).toHaveText('The change set 1 values.')
  await panel.getByRole('button', { name: 'Undo the last bulk change' }).click()
  await expect(panel.getByRole('status')).toHaveText('The undo restored 1 rows.')
  const posted = manager.sent.filter(sent => sent.path.startsWith('/api/bulk/'))
  expect(posted.filter(sent => sent.method === 'POST')).toMatchObject([
    { path: '/api/bulk/preview', body: { works: [1, 2, 3], form: 'novel' } },
    {
      path: '/api/bulk/apply',
      body: { works: [1, 2, 3], form: 'novel', subjects: { add: ['history'] } },
    },
    { path: '/api/bulk/undo' },
  ])
})

/** A tree of 80 subjects and 60 rows, each longer than the viewport. */
function longShelf(library: LibraryApi): void {
  library.tree = {
    nodes: Array.from({ length: 80 }, (_, index) => ({
      id: `subject-${String(index + 1)}`,
      label: `Subject ${String(index + 1)}`,
      parent: null,
      count: 60,
    })),
    unsorted: 0,
  }
  library.rows = Array.from({ length: 60 }, (_, index) =>
    libraryRow({ id: index + 1, title: `Work ${String(index + 1)}` }),
  )
}

test('scrolls a long tree in its own container, which ends inside the viewport, and leaves the page where it is', async ({
  page,
  manager,
}) => {
  longShelf(manager.library)
  await page.goto(`${MANAGER}/#/library`)
  await expect(page.getByTestId('row')).toHaveCount(60)
  const tree = page.getByTestId('tree-scroll')
  await tree.hover()
  await page.mouse.wheel(0, 600)
  await expect
    .poll(async () => tree.evaluate(element => element.scrollTop))
    .toBeGreaterThan(0)
  const bottom = await tree.evaluate(element => element.getBoundingClientRect().bottom)
  expect({
    page: await page.evaluate(() => globalThis.scrollY),
    overflows: await tree.evaluate(
      element => element.scrollHeight > element.clientHeight,
    ),
    inView: bottom <= (await page.evaluate(() => globalThis.innerHeight)),
  }).toEqual({ page: 0, overflows: true, inView: true })
})

test('keeps the page and the tree where they were scrolled when a node low in a long tree is selected', async ({
  page,
  manager,
}) => {
  longShelf(manager.library)
  await page.goto(`${MANAGER}/#/library`)
  await expect(page.getByTestId('row')).toHaveCount(60)
  const tree = page.getByTestId('tree-scroll')
  await page.evaluate(() => {
    globalThis.scrollTo(0, 600)
  })
  await tree.evaluate(element => {
    element.scrollTop = element.scrollHeight
  })
  const positions = async () => ({
    page: await page.evaluate(() => globalThis.scrollY),
    tree: await tree.evaluate(element => element.scrollTop),
  })
  const before = await positions()
  const last = page.getByRole('treeitem', { name: /^Subject 80 / })
  await last.click()
  await expect(page).toHaveURL(/node=subject-80/)
  await expect(last).toHaveAttribute('aria-selected', 'true')
  await expect(page.getByTestId('row')).toHaveCount(60)
  expect({
    before: before.page > 0 && before.tree > 0,
    after: await positions(),
  }).toEqual({
    before: true,
    after: before,
  })
})
