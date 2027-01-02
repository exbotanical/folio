import { afterEach, describe, expect, it } from 'vitest'

import { failure, FakeApi, json } from '../../support/api'
import { entry, FIELDS, FORMS, GENRES } from '../../support/data'
import { mountManager, settle } from '../../support/manager'

import type { IntakeEntryView } from '../../../src/api/generated/types.gen'

afterEach(() => {
  document.body.innerHTML = ''
})

function fake(stored: IntakeEntryView = entry()): FakeApi {
  let current = stored
  return new FakeApi()
    .on('GET', '/api/intake/:id', () => json(current))
    .on('GET', '/api/settings/fields', () => json(FIELDS))
    .on('GET', '/api/settings/genres', () => json(GENRES))
    .on('GET', '/api/settings/forms', () => json(FORMS))
    .on('PUT', '/api/intake/:id/draft', () => json(current))
    .on('POST', '/api/intake/:id/apply', () => {
      current = { ...current, status: 'applied' }
      return json({
        outcome: 'applied',
        entry: 7,
        work: 1,
        edition: 2,
        item: 'b7q2',
        file: 'Spengler, Oswald - The Decline of the West (1991) [b7q2].epub',
        source_removed: true,
      })
    })
    .on('POST', '/api/intake/:id/reject', () => json({ ...current, status: 'rejected' }))
    .on('GET', '/api/intake', () => json([current]))
    .install()
}

async function open(api: FakeApi) {
  const mounted = await mountManager('/intake/7')
  return { ...mounted, api }
}

function sentDrafts(api: FakeApi): unknown[] {
  return api.bodies('PUT', '/api/intake/7/draft')
}

describe('ReviewView', () => {
  it('shows the ranked candidates with their scores and sources', async () => {
    const { wrapper } = await open(fake())
    const candidates = wrapper.findAll('[data-test="candidate"]')
    expect({
      heading: wrapper.get('h1').text(),
      titles: candidates.map(candidate => candidate.get('h3').text()),
      score: candidates[0]?.text().includes('Score 92%'),
      sources: candidates[0]?.get('[data-test="sources"]').text(),
      facts: wrapper.get('.facts').text().includes('9780195066340'),
    }).toEqual({
      heading: 'Review: The Decline of the West',
      titles: ['The Decline of the West', 'Decline'],
      score: true,
      sources: 'Sources: Library of Congress, Open Library',
      facts: true,
    })
  })

  it('saves the edited draft and applies it', async () => {
    const { wrapper, api } = await open(fake())
    await wrapper.get('#edition-subtitle').setValue('Form and Actuality')
    await wrapper.get('#edition-year').setValue('1926')
    await wrapper.get('#work-form').setValue('treatise')
    await wrapper.get('#subject-history').setValue(true)
    await wrapper.get('form').trigger('submit')
    await settle()
    const [sent] = sentDrafts(api)
    expect({
      sent,
      applied: wrapper.get('[data-test="applied"]').text().includes('[b7q2].epub'),
      apply: api.received.some(request => request.path === '/api/intake/7/apply'),
    }).toMatchObject({
      sent: {
        work: { form: 'treatise', subjects: ['history'] },
        edition: { subtitle: 'Form and Actuality', year: 1926 },
      },
      applied: true,
      apply: true,
    })
  })

  it.each([
    ['counts it again on save after the title changes', '', null, '0'],
    ['sends the count typed after the title changes', '2', 2, '2'],
  ])('%s', async (_, typed, sent, shown) => {
    const saved = entry()
    if (saved.proposal) {
      saved.proposal.draft.edition.non_filing = 0
    }
    const api = fake().on('PUT', '/api/intake/:id/draft', () => json(saved))
    const { wrapper } = await open(api)
    const count = () => wrapper.get<HTMLInputElement>('#edition-non-filing').element.value
    const prefilled = count()
    await wrapper.get('#edition-title').setValue('Decline of the West')
    const cleared = count()
    if (typed !== '') {
      await wrapper.get('#edition-non-filing').setValue(typed)
    }
    const buttons = wrapper.findAll('form .action-bar button')
    await buttons.find(button => button.text() === 'Save draft')?.trigger('click')
    await settle()
    expect({ prefilled, cleared, sent: sentDrafts(api), shown: count() }).toMatchObject({
      prefilled: '4',
      cleared: '',
      sent: [{ edition: { title_proper: 'Decline of the West', non_filing: sent } }],
      shown,
    })
  })

  it('chooses a candidate as the draft and saves it without applying', async () => {
    const { wrapper, api } = await open(fake())
    await wrapper.findAll('[data-test="candidate"] button')[1]?.trigger('click')
    const buttons = wrapper.findAll('form .action-bar button')
    await buttons.find(button => button.text() === 'Save draft')?.trigger('click')
    await settle()
    expect({
      title: wrapper.get<HTMLInputElement>('#edition-title').element.value,
      sent: sentDrafts(api).length,
      saved: wrapper.text().includes('The draft is saved.'),
      apply: api.received.some(request => request.path.endsWith('/apply')),
    }).toEqual({ title: 'Decline', sent: 1, saved: true, apply: false })
  })

  it('marks the chosen candidate and each draft value it changed until that value is edited', async () => {
    const { wrapper } = await open(fake())
    const chosenBefore = wrapper
      .findAll('[data-test="candidate"]')
      .map(candidate => candidate.attributes('aria-current') ?? null)
    await wrapper.findAll('[data-test="candidate"] button')[1]?.trigger('click')
    const candidates = wrapper.findAll('[data-test="candidate"]')
    const marked = () =>
      wrapper.findAll('[data-changed] input').map(input => input.attributes('id'))
    const before = marked()
    await wrapper.get('#edition-title').setValue('Decline, abridged')
    expect({
      chosenBefore,
      pressed: candidates.map(candidate =>
        candidate.get('button').attributes('aria-pressed'),
      ),
      mark: candidates[1]?.find('[data-test="chosen"]').text(),
      status: wrapper.get('[data-test="chosen-status"]').text(),
      before,
      after: marked(),
    }).toEqual({
      chosenBefore: ['true', null],
      pressed: ['false', 'true'],
      mark: '✓ In the draft',
      status:
        'Candidate 2 is in the draft; it changed 1 value, marked “changed” below until edited.',
      before: ['edition-title'],
      after: [],
    })
  })

  it('enters an entry without a proposal by hand and saves it', async () => {
    const stored = entry({
      status: 'pending',
      source: 'capture',
      path: null,
      capture: {
        uuid: 'u',
        isbn: '9780195066340',
        title: 'The Decline of the West',
        creators: ['Oswald Spengler'],
      },
      proposal: null,
    })
    const { wrapper, api } = await open(fake(stored))
    const offered = wrapper.find('form').exists()
    await wrapper
      .findAll('button')
      .find(button => button.text() === 'Enter the details by hand')
      ?.trigger('click')
    const buttons = wrapper.findAll('form .action-bar button')
    await buttons.find(button => button.text() === 'Save draft')?.trigger('click')
    await settle()
    expect({ offered, sent: sentDrafts(api) }).toMatchObject({
      offered: false,
      sent: [
        {
          work: {
            preferred_title: 'The Decline of the West',
            contributors: [{ name: 'Oswald Spengler', role: 'aut' }],
          },
          edition: {
            title_proper: 'The Decline of the West',
            identifiers: [{ scheme: 'isbn13', value: '9780195066340' }],
          },
          item: { kind: 'physical' },
        },
      ],
    })
  })

  it('refuses a draft whose contributor has a role of the other level', async () => {
    const { wrapper, api } = await open(fake())
    await wrapper.get('#work-contributor-0-role').setValue('')
    await wrapper.get('form').trigger('submit')
    await settle()
    expect({
      problems: wrapper.find('[data-test="problems"]').exists(),
      sent: sentDrafts(api).length,
    }).toEqual({ problems: true, sent: 0 })
  })

  it('shows the error of a refused apply', async () => {
    const api = fake().on('POST', '/api/intake/:id/apply', () =>
      failure(409, 'the file name is taken'),
    )
    const { wrapper } = await open(api)
    await wrapper.get('form').trigger('submit')
    await settle()
    expect(wrapper.find('[role="alert"]').text()).not.toBe('')
  })

  it('rejects the entry and returns to the queue', async () => {
    const { wrapper, router } = await open(fake())
    const buttons = wrapper.findAll('form .action-bar button')
    await buttons.find(button => button.text() === 'Reject')?.trigger('click')
    await settle()
    expect(router.currentRoute.value.path).toBe('/intake')
  })

  it.each<[string, IntakeEntryView]>([
    ['an applied entry', entry({ status: 'applied' })],
    ['a rejected entry', entry({ status: 'rejected' })],
  ])('offers no form for %s', async (_, stored) => {
    const { wrapper } = await open(fake(stored))
    expect(wrapper.find('form').exists()).toBe(false)
  })

  it.each<[string, string, unknown, string]>([
    [
      'skip',
      'Skip',
      { outcome: 'skipped', entry: 7, duplicate_of: 'b7q2' },
      'Skipped as a duplicate of item b7q2',
    ],
    [
      'replace',
      'Replace',
      {
        outcome: 'applied',
        entry: 7,
        work: 1,
        edition: 2,
        item: 'b7q2',
        file: 'new.epub',
        source_removed: true,
        replaced: 'old.epub',
      },
      'The replaced file old.epub is in the Trash.',
    ],
    [
      'keep_both',
      'Keep both',
      {
        outcome: 'applied',
        entry: 7,
        work: 1,
        edition: 2,
        item: 'k3m9',
        file: 'new.epub',
        source_removed: true,
      },
      'The archive stores the file as new.epub.',
    ],
  ])(
    'shows the archived item of a duplicate and applies with the choice %s',
    async (choice, label, outcome, shown) => {
      const base = entry()
      const stored = entry({
        proposal: base.proposal && {
          ...base.proposal,
          duplicate: {
            item: 'b7q2',
            file: 'old.epub',
            format: 'epub',
            byte_size: 2048,
            identical: false,
          },
        },
      })
      const api = fake(stored).on('POST', '/api/intake/:id/apply', () => json(outcome))
      const { wrapper } = await open(api)
      const panel = wrapper.get('[data-test="duplicate-choice"]')
      const facts = panel.findAll('dd').map(value => value.text())
      const checked = panel.get('input[value="skip"]').element
      const skipFirst = checked instanceof HTMLInputElement && checked.checked
      await panel.get(`input[value="${choice}"]`).setValue(true)
      await wrapper.get('form').trigger('submit')
      await settle()
      expect({
        facts,
        skipFirst,
        label: panel.text().includes(label),
        sent: api.bodies('POST', '/api/intake/7/apply'),
        shown: wrapper.get('[data-test="applied"]').text().includes(shown),
      }).toEqual({
        facts: ['b7q2', 'old.epub', 'EPUB', '2.0 kB'],
        skipFirst: true,
        label: true,
        sent: [{ duplicate: choice }],
        shown: true,
      })
    },
  )

  it('shows why an entry is blocked and offers no apply', async () => {
    const stored = entry({
      checks: [
        {
          name: 'malware',
          outcome: 'found',
          detail: 'Eicar-Test-Signature',
          file: '/inbox/decline.epub',
          warning: null,
        },
      ],
      blocked: 'the malware check found Eicar-Test-Signature in /inbox/decline.epub',
    })
    const { wrapper } = await open(fake(stored))
    const apply = wrapper.findAll('button').find(button => button.text() === 'Apply')
    expect({
      blocked: wrapper.get('[data-test="blocked"]').text(),
      disabled: apply?.attributes('disabled') !== undefined,
      trash: wrapper
        .findAll('button')
        .some(button => button.text().startsWith('Move to Trash')),
    }).toEqual({
      blocked:
        'The entry cannot be applied: the malware check found Eicar-Test-Signature in /inbox/decline.epub.',
      disabled: true,
      trash: true,
    })
  })

  it('counts the physical copies of a capture’s edition', async () => {
    const base = entry()
    const stored = entry({
      source: 'capture',
      path: null,
      capture: { uuid: 'u', isbn: '9780195066340' },
      checks: [],
      proposal: base.proposal && { ...base.proposal, file: null, copies: 2 },
    })
    const { wrapper } = await open(fake(stored))
    expect(wrapper.get('[data-test="copies"]').text()).toBe(
      'The catalogue holds 2 physical copies of this edition.',
    )
  })

  it('reports an entry that does not load', async () => {
    const api = fake().on('GET', '/api/intake/:id', () => failure(404))
    const { wrapper } = await open(api)
    expect(wrapper.find('[role="alert"]').exists()).toBe(true)
  })
})
