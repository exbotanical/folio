import { describe, expect, it } from 'vitest'

import {
  assembleDraft,
  changedKeys,
  draftForm,
  isDraftOf,
  manualDraft,
  withCandidate,
} from '../../../../src/manager/components/review/draft'
import { candidate, draft, entry, FIELDS } from '../../../support/data'

import type { DraftForm } from '../../../../src/manager/components/review/draft'

const FORM_KEYS = ['treatise', 'novel']

function form(change: (value: DraftForm) => void = () => undefined): DraftForm {
  const value = draftForm(draft('physical'), FIELDS)
  change(value)
  return value
}

describe('draftForm', () => {
  it('reads the year, series, part, and user fields of the draft into text', () => {
    const stored = draft('physical')
    stored.edition.series = { title: 'Galaxy Books', number: '12' }
    stored.edition.part = { designation: 'v. 1', title: 'Form and Actuality' }
    stored.item.fields = { price: { amount: 1250, currency: 'USD' } }
    const value = draftForm(stored, FIELDS)
    expect([
      value.edition.year,
      value.edition.seriesTitle,
      value.edition.seriesNumber,
      value.edition.partDesignation,
      value.edition.partTitle,
      value.item.fields.price,
      Object.keys(value.item.fields),
    ]).toEqual([
      '1991',
      'Galaxy Books',
      '12',
      'v. 1',
      'Form and Actuality',
      { text: '12.50', currency: 'USD' },
      ['condition', 'price', 'signed', 'shelf'],
    ])
  })

  it('leaves the stored draft unchanged when the form changes', () => {
    const stored = draft()
    draftForm(stored, FIELDS).work.contributors.push({ name: 'Extra', role: 'aut' })
    expect(stored.work.contributors).toHaveLength(1)
  })
})

describe('assembleDraft', () => {
  it('writes the form back into a draft, with empty text as no value', () => {
    const value = form(change => {
      change.edition.draft.subtitle = '  '
      change.edition.draft.publisher = ' Knopf '
      change.edition.year = ''
      change.edition.seriesTitle = 'Galaxy Books'
      change.edition.identifiers.push({ scheme: 'lccn', value: ' ' })
      change.item.fields = {
        ...change.item.fields,
        condition: { text: 'fine', currency: '' },
        price: { text: '12.50', currency: 'usd' },
      }
      change.work.subjects = ['history']
    })
    const { draft: assembled, problems } = assembleDraft(value, FIELDS, FORM_KEYS)
    expect({
      problems,
      subtitle: assembled.edition.subtitle,
      publisher: assembled.edition.publisher,
      year: assembled.edition.year,
      series: assembled.edition.series,
      part: assembled.edition.part,
      identifiers: assembled.edition.identifiers?.length,
      item: assembled.item.fields,
      subjects: assembled.work.subjects,
    }).toEqual({
      problems: [],
      subtitle: null,
      publisher: 'Knopf',
      year: null,
      series: { title: 'Galaxy Books', number: null },
      part: null,
      identifiers: 1,
      item: { condition: 'fine', price: { amount: 1250, currency: 'USD' } },
      subjects: ['history'],
    })
  })

  it.each([
    ['the stored count', '4', 4],
    ['a typed count', ' 0 ', 0],
    ['no count, which the server computes', '', null],
  ])('sends %s as the non-filing count', (_, text, expected) => {
    const value = form(change => (change.edition.nonFiling = text))
    const { draft: assembled, problems } = assembleDraft(value, FIELDS, FORM_KEYS)
    expect([
      draftForm(draft(), FIELDS).edition.nonFiling,
      assembled.edition.non_filing,
      problems,
    ]).toEqual(['4', expected, []])
  })

  it.each<[string, (value: DraftForm) => void]>([
    ['a year that is not a number', value => (value.edition.year = 'nineteen')],
    ['a negative non-filing count', value => (value.edition.nonFiling = '-1')],
    ['a page count of 0', value => (value.edition.pages = '0')],
    ['a page count that is not a number', value => (value.edition.pages = 'xii')],
    ['a series number without a series', value => (value.edition.seriesNumber = '3')],
    [
      'a part title without a designation',
      value => (value.edition.partTitle = 'Perspectives'),
    ],
    [
      'an invalid user field',
      value => (value.item.fields = { signed: { text: 'maybe', currency: '' } }),
    ],
    [
      'a work role on the edition',
      value => value.edition.contributors.push({ name: 'Homer', role: 'aut' }),
    ],
    ['an unconfigured form', value => (value.work.draft.form = 'sonnet')],
  ])('reports %s', (_, change) => {
    expect(assembleDraft(form(change), FIELDS, FORM_KEYS).problems).toHaveLength(1)
  })
})

describe('withCandidate', () => {
  it('takes the work and edition of the candidate and keeps the item', () => {
    const value = form(change => {
      change.item.draft.notes = 'foxed'
      change.item.fields = {
        ...change.item.fields,
        condition: { text: 'good', currency: '' },
      }
    })
    const chosen = withCandidate(value, candidate('Der Untergang', 0.5).draft, FIELDS)
    expect([
      chosen.edition.draft.title_proper,
      chosen.item.draft.kind,
      chosen.item.draft.notes,
      chosen.item.fields.condition,
    ]).toEqual(['Der Untergang', 'physical', 'foxed', { text: 'good', currency: '' }])
  })
})

describe('changedKeys', () => {
  it('names each work and edition value that differs, and no item value', () => {
    const before = form()
    const other = draft('file')
    other.work.contributors = [{ name: 'Spengler, O.', role: 'aut' }]
    other.edition.year = 1926
    other.edition.identifiers = []
    const after = withCandidate(before, other, FIELDS)
    after.item.draft.notes = 'Foxed'
    expect([...changedKeys(before, after)].sort()).toEqual([
      'edition.identifiers',
      'edition.year',
      'work.contributors',
    ])
  })

  it('finds nothing between a form and itself', () => {
    expect(changedKeys(form(), form()).size).toBe(0)
  })
})

describe('isDraftOf', () => {
  it.each([
    ['the draft itself', candidate('The Decline of the West', 1).draft, true],
    ['another title', candidate('Decline', 1).draft, false],
  ])('%s is %s', (_, given, expected) => {
    expect(isDraftOf(given, { ...draft(), item: { kind: 'physical' } })).toBe(expected)
  })
})

describe('manualDraft', () => {
  it.each([
    [
      'an inbox file takes its file name as the title',
      entry({ proposal: null, path: '/inbox/Der Untergang.pdf' }),
      { title: 'Der Untergang', kind: 'file', identifiers: [] },
    ],
    [
      'a capture takes its values and ISBN',
      entry({
        proposal: null,
        source: 'capture',
        path: null,
        capture: { uuid: 'u', isbn: '9780195066340', title: 'Decline', year: 1991 },
      }),
      {
        title: 'Decline',
        kind: 'physical',
        identifiers: [{ scheme: 'isbn13', value: '9780195066340' }],
      },
    ],
  ])('%s', (_, given, expected) => {
    const made = manualDraft(given)
    expect({
      title: made.edition.title_proper,
      kind: made.item.kind,
      identifiers: made.edition.identifiers,
    }).toEqual(expected)
  })
})
