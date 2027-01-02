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
      photo: 'api/intake/2/photos/0',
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
      reloads: api.received.filter(
        request =>
          request.method === 'GET' && !request.path.startsWith('/api/appearance'),
      ).length,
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

  it('shows each entry blocked by a check, offers to move its file to the Trash, and marks duplicates', async () => {
    const infected = entry({
      id: 5,
      proposal: null,
      checks: [
        {
          name: 'malware',
          outcome: 'found',
          detail: 'Eicar-Test-Signature',
          file: '/inbox/decline.epub',
          warning: 'the ClamAV signatures are 9 days old; run sudo freshclam',
        },
      ],
      blocked: 'the malware check found Eicar-Test-Signature in /inbox/decline.epub',
    })
    const failed = entry({
      id: 6,
      checks: [
        {
          name: 'malware',
          outcome: 'error',
          detail: 'clamscan is not installed',
          file: '/inbox/decline.epub',
          warning: null,
        },
      ],
      blocked:
        'the malware check failed on /inbox/decline.epub: clamscan is not installed',
    })
    const base = entry().proposal
    const duplicate = entry({
      id: 8,
      status: 'rejected',
      proposal: base && {
        ...base,
        duplicate: {
          item: 'b7q2',
          file: 'Spengler, Oswald - The Decline of the West (1991) [b7q2].epub',
          format: 'epub',
          byte_size: 1_250_000,
          identical: true,
        },
      },
    })
    const api = new FakeApi()
      .on('GET', '/api/intake', () => json([infected, failed, duplicate]))
      .on('POST', '/api/intake/:id/trash', () =>
        json({ ...infected, status: 'rejected' }),
      )
      .install()
    const { wrapper } = await mountManager('/intake')
    const cards = wrapper.findAll('[data-test="entry"]')
    const trash = (card: (typeof cards)[number] | undefined) =>
      card?.findAll('button').find(button => button.text().startsWith('Move to Trash'))
    const shown = {
      blocked: cards.map(card => card.find('[data-test="blocked"]').exists()),
      checks: cards.map(card =>
        card.find('[data-test="checks"]').text().replaceAll(/\s+/g, ' '),
      ),
      warning: cards[0]?.find('[data-test="check-warning"]').exists(),
      trash: cards.map(card => trash(card) !== undefined),
      duplicate: cards[2]?.get('[data-test="duplicate"]').text().replaceAll(/\s+/g, ' '),
    }
    await trash(cards[0])?.trigger('click')
    await settle()
    expect({
      ...shown,
      trashed: api.bodies('POST', '/api/intake/5/trash').length,
    }).toEqual({
      blocked: [true, true, false],
      checks: [
        'Malware check: Found It found Eicar-Test-Signature in /inbox/decline.epub, so the entry cannot be applied. the ClamAV signatures are 9 days old; run sudo freshclam',
        'Malware check: Failed It failed on /inbox/decline.epub, so the entry cannot be applied until it runs: clamscan is not installed',
        'Malware check: Clean Every file passed.',
      ],
      warning: true,
      trash: [true, false, false],
      duplicate:
        'Identical to item b7q2, Spengler, Oswald - The Decline of the West (1991) [b7q2].epub (EPUB, 1.3 MB); it is never filed, and the inbox file stays where it is.',
      trashed: 1,
    })
  })

  it('reports a queue that does not load', async () => {
    new FakeApi().install()
    const { wrapper } = await mountManager('/intake')
    expect(wrapper.find('[role="alert"]').exists()).toBe(true)
  })
})
