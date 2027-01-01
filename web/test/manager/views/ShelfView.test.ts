import { afterEach, describe, expect, it } from 'vitest'

import { failure, FakeApi, json } from '../../support/api'
import { FIELDS, FORMS, GENRES, LOCATIONS, ROWS, SUBJECT_TREE } from '../../support/data'
import { mountManager, settle } from '../../support/manager'

import type { LastBulkChange, ValueChange } from '../../../src/api/generated/types.gen'

afterEach(() => {
  document.body.innerHTML = ''
})

const CHANGES: ValueChange[] = [
  {
    work: 1,
    title: 'Untergang des Abendlandes',
    target: 'work',
    id: '1',
    field: 'form',
    before: 'treatise',
    after: 'novel',
  },
]

/** The API of the shelf, which records the query of each list and tree request. */
function fake(total = ROWS.length) {
  const queries: URL[] = []
  let last: LastBulkChange | null = null
  const api = new FakeApi()
    .on('GET', '/api/library/works', (_, __, request) => {
      queries.push(new URL(request.url))
      return json({ total, entries: ROWS })
    })
    .on('GET', '/api/library/tree/:axis', (_, __, request) => {
      queries.push(new URL(request.url))
      return json(SUBJECT_TREE)
    })
    .on('GET', '/api/settings/fields', () => json(FIELDS))
    .on('GET', '/api/settings/genres', () => json(GENRES))
    .on('GET', '/api/settings/forms', () => json(FORMS))
    .on('GET', '/api/locations', () => json(LOCATIONS))
    .on('GET', '/api/bulk/last', () => (last ? json(last) : failure(404)))
    .on('POST', '/api/bulk/preview', () => json(CHANGES))
    .on('POST', '/api/bulk/apply', () => {
      last = { applied_at: '2027-01-01T10:00:00Z', rows: 1 }
      return json(CHANGES)
    })
    .on('POST', '/api/bulk/undo', () => {
      last = null
      return json({ rows: 1 })
    })
    .install()
  return { api, queries }
}

function paramsOf(queries: URL[], path: string): Record<string, string> {
  const found = [...queries].reverse().find(url => url.pathname === path)
  return Object.fromEntries(found?.searchParams ?? [])
}

describe('ShelfView', () => {
  it('reads its state from the URL and asks for the rows and the tree under it', async () => {
    const { queries } = fake()
    const { wrapper } = await mountManager(
      '/library?axis=author&node=5&holding=pdf&sort=year&order=desc&page=2',
    )
    expect({
      works: paramsOf(queries, '/api/library/works'),
      tree: paramsOf(queries, '/api/library/tree/author'),
      axis: wrapper.get<HTMLSelectElement>('#library-axis').element.value,
      holding: wrapper.get<HTMLSelectElement>('#filter-holding').element.value,
      rows: wrapper.findAll('[data-test="row"]').length,
      count: wrapper.get('[data-test="total"]').text(),
    }).toEqual({
      works: {
        holding: 'pdf',
        axis: 'author',
        node: '5',
        sort: 'year',
        order: 'desc',
        offset: '50',
        limit: '50',
      },
      tree: { holding: 'pdf' },
      axis: 'author',
      holding: 'pdf',
      rows: 3,
      count: '3 works',
    })
  })

  it('puts each change of the filters, the node, the sort, and the search in the URL', async () => {
    fake()
    const { wrapper, router } = await mountManager('/library?page=2')
    const query = () => router.currentRoute.value.query
    await wrapper.get('#filter-form').setValue('novel')
    await settle()
    const filtered = { ...query() }
    await wrapper.get('[data-node="history"]').trigger('click')
    await settle()
    const node = { ...query() }
    await wrapper.findAll('th button')[0]?.trigger('click')
    await settle()
    const sorted = { ...query() }
    await wrapper.get('#library-search').setValue('decline')
    await wrapper.get('form.search').trigger('submit')
    await settle()
    const searched = { ...query() }
    await wrapper.get('#library-axis').setValue('location')
    await settle()
    expect({ filtered, node, sorted, searched, axis: query() }).toEqual({
      filtered: { form: 'novel' },
      node: { form: 'novel', node: 'history' },
      sorted: { form: 'novel', node: 'history', order: 'desc' },
      searched: { form: 'novel', node: 'history', order: 'desc', q: 'decline' },
      axis: { form: 'novel', q: 'decline', order: 'desc', axis: 'location' },
    })
  })

  it('pages through the rows', async () => {
    fake(120)
    const { wrapper, router } = await mountManager('/library')
    const pager = () => wrapper.get('.pager')
    const first = pager().text().includes('Page 1 of 3')
    await pager().findAll('button')[1]?.trigger('click')
    await settle()
    const next = router.currentRoute.value.query.page
    await pager().findAll('button')[0]?.trigger('click')
    await settle()
    expect([first, next, router.currentRoute.value.query.page]).toEqual([
      true,
      '2',
      undefined,
    ])
  })

  it('previews, applies, and undoes a bulk change of the selected rows', async () => {
    const { api } = fake()
    const { wrapper } = await mountManager('/library')
    const noPanel = !wrapper.find('[data-test="bulk"]').exists()
    const boxes = wrapper.findAll('tbody input[type="checkbox"]')
    await boxes[0]?.trigger('click')
    await boxes[2]?.trigger('click')
    await settle()
    await wrapper.get('#bulk-form-mode').setValue('set')
    await wrapper.get('#bulk-form').setValue('novel')
    const subject = wrapper.findAll('.mark')[2]
    await subject?.trigger('click')
    await subject?.trigger('click')
    await wrapper.get('#bulk-field-signed-mode').setValue('clear')
    const button = (label: string) =>
      wrapper
        .findAll('[data-test="bulk"] .actions button')
        .find(found => found.text() === label)
    const applyBefore = button('Apply')?.attributes('disabled')
    await button('Preview')?.trigger('click')
    await settle()
    const preview = wrapper.get('[data-test="preview"]').text()
    await button('Apply')?.trigger('click')
    await settle()
    const notice = wrapper.get('[data-test="bulk"] [role="status"]').text()
    await button('Undo the last bulk change')?.trigger('click')
    await settle()
    expect({
      noPanel,
      applyBefore,
      preview: preview.includes('Treatise') && preview.includes('Novel'),
      sent: api.bodies('POST', '/api/bulk/apply'),
      notice,
      undone: wrapper.get('[data-test="bulk"] [role="status"]').text(),
    }).toEqual({
      noPanel: true,
      applyBefore: '',
      preview: true,
      sent: [
        {
          works: [1, 3],
          form: 'novel',
          fields: { signed: null },
          subjects: { add: [], remove: ['history'] },
        },
      ],
      notice: 'The change set 1 values.',
      undone: 'The undo restored 1 rows.',
    })
  })

  it('lists the problems of a bulk change instead of sending it', async () => {
    const { api } = fake()
    const { wrapper } = await mountManager('/library')
    await wrapper.findAll('tbody input[type="checkbox"]')[0]?.trigger('click')
    await settle()
    await wrapper.get('#bulk-location-mode').setValue('set')
    await wrapper.findAll('[data-test="bulk"] .actions button')[0]?.trigger('click')
    await settle()
    expect({
      problems: wrapper.get('[data-test="bulk"] [data-test="problems"]').text(),
      sent: api.received.filter(request => request.method === 'POST'),
    }).toEqual({ problems: 'Choose the shelf location to set.', sent: [] })
  })

  it('reports rows that do not load', async () => {
    fake()
    new FakeApi()
      .on('GET', '/api/library/works', () => failure(500, 'the database is locked'))
      .install()
    const { wrapper } = await mountManager('/library')
    expect(wrapper.get('[role="alert"]').text()).toContain('the database is locked')
  })
})
