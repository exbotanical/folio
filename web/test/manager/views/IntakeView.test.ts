import { afterEach, describe, expect, it } from 'vitest'

import { FakeApi, json } from '../../support/api'
import { draft, entry } from '../../support/data'
import { mountManager, settle } from '../../support/manager'

import type { IntakeEntryView } from '../../../src/api/generated/types.gen'

const ENTRIES: IntakeEntryView[] = [
  entry({ id: 1, status: 'review' }),
  entry({
    id: 2,
    status: 'pending',
    source: 'capture',
    path: null,
    capture: { uuid: 'u', isbn: '9780195066340' },
    photos: ['u/0.jpg'],
    proposal: null,
    error: 'every source failed',
  }),
  entry({
    id: 3,
    status: 'applied',
    proposal: { draft: draft(), write_block: 'signed' },
  }),
]

afterEach(() => {
  document.body.innerHTML = ''
})

function fake(): FakeApi {
  return new FakeApi()
    .on('GET', '/api/intake', () => json(ENTRIES))
    .on('POST', '/api/intake/scan', () => json({ entries: [4, 5] }))
    .on('POST', '/api/intake/:id/identify', ({ id }) => json(entry({ id: Number(id) })))
    .install()
}

describe('IntakeView', () => {
  it('lists every entry with its status, errors, photos, and reasons', async () => {
    fake()
    const { wrapper } = await mountManager('/intake')
    const cards = wrapper.findAll('[data-test="entry"]')
    expect({
      titles: cards.map(card => card.get('h3').text()),
      tabs: wrapper.findAll('[role="tab"]').map(tab => tab.text()),
      error: cards[1]?.find('[data-test="entry-error"]').exists(),
      photo: cards[1]?.get('img').attributes('src'),
      block: cards[2]?.find('[data-test="write-block"]').exists(),
      reviews: cards.map(card => card.find('a[aria-label^="Review"]').exists()),
    }).toEqual({
      titles: [
        'The Decline of the West',
        'ISBN 9780195066340',
        'The Decline of the West',
      ],
      tabs: [
        'All (3)',
        'Pending (1)',
        'Identified (0)',
        'Review (1)',
        'Applied (1)',
        'Rejected (0)',
      ],
      error: true,
      photo: '/api/intake/2/photos/0',
      block: true,
      reviews: [true, false, false],
    })
  })

  it('filters the entries by status', async () => {
    fake()
    const { wrapper } = await mountManager('/intake')
    const pending = wrapper
      .findAll('[role="tab"]')
      .find(tab => tab.text().startsWith('Pending'))
    await pending?.trigger('mousedown', { button: 0 })
    await settle()
    expect(wrapper.findAll('[data-test="entry"] h3').map(title => title.text())).toEqual([
      'ISBN 9780195066340',
    ])
  })

  it('scans the inbox and identifies an entry', async () => {
    const api = fake()
    const { wrapper } = await mountManager('/intake')
    await wrapper.get('button.primary').trigger('click')
    await wrapper.get('[aria-label="Identify ISBN 9780195066340"]').trigger('click')
    await settle()
    expect({
      status: wrapper.get('[role="status"]').text(),
      identified: api.received
        .filter(request => request.path.endsWith('/identify'))
        .map(request => request.path),
      reloads: api.received.filter(request => request.method === 'GET').length,
    }).toEqual({
      status: 'The scan recorded 2 new entries.',
      identified: ['/api/intake/2/identify'],
      reloads: 3,
    })
  })

  it('links a pending entry to entry by hand and an entry applied automatically to its work', async () => {
    new FakeApi()
      .on('GET', '/api/intake', () =>
        json([
          ENTRIES[1],
          entry({
            id: 3,
            status: 'applied',
            applied_work: 12,
            applied_automatically: true,
          }),
          entry({ id: 4, status: 'applied', applied_work: 13 }),
        ]),
      )
      .install()
    const { wrapper } = await mountManager('/intake')
    const cards = wrapper.findAll('[data-test="entry"]')
    const href = (card: (typeof cards)[number], selector: string) => {
      const link = card.find(selector)
      return link.exists() ? link.attributes('href') : null
    }
    expect(
      cards.map(card => [
        href(card, 'a[aria-label^="Enter by hand"]'),
        card.find('[data-test="automatic"]').exists(),
        href(card, '[data-test="edit-work"]'),
      ]),
    ).toEqual([
      ['/intake/2', false, null],
      [null, true, '/works/12?edit=1'],
      [null, false, '/works/13?edit=1'],
    ])
  })

  it('reports a queue that does not load', async () => {
    new FakeApi().install()
    const { wrapper } = await mountManager('/intake')
    expect(wrapper.find('[role="alert"]').exists()).toBe(true)
  })
})
