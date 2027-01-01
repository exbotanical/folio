import { describe, expect, it } from 'vitest'

import {
  bulkChange,
  describeValue,
  emptyBulkForm,
  nextMark,
} from '../../../src/lib/library/bulk'
import { FIELDS } from '../../support/data'

import type { BulkForm, SubjectMark } from '../../../src/lib/library/bulk'

function form(change: (value: BulkForm) => void): BulkForm {
  const value = emptyBulkForm()
  change(value)
  return value
}

describe('nextMark', () => {
  it('cycles leave, add, and remove', () => {
    const marks: SubjectMark[] = ['leave']
    for (let step = 0; step < 3; step += 1) {
      marks.push(nextMark(marks.at(-1) ?? 'leave'))
    }
    expect(marks).toEqual(['leave', 'add', 'remove', 'leave'])
  })
})

describe('bulkChange', () => {
  it('sets, clears, and leaves each value and marks the subjects', () => {
    const value = form(change => {
      change.form = { mode: 'set', key: 'novel' }
      change.location = { mode: 'clear', id: '' }
      change.fields = {
        condition: { mode: 'set', raw: { text: 'good', currency: '' } },
        price: { mode: 'set', raw: { text: '12.50', currency: 'usd' } },
        signed: { mode: 'clear', raw: { text: '', currency: '' } },
        shelf: { mode: 'leave', raw: { text: 'A', currency: '' } },
      }
      change.subjects = { philosophy: 'add', history: 'remove', other: 'leave' }
    })
    expect(bulkChange([1, 2], value, FIELDS)).toEqual({
      change: {
        works: [1, 2],
        form: 'novel',
        location: null,
        fields: {
          condition: 'good',
          price: { amount: 1250, currency: 'USD' },
          signed: null,
        },
        subjects: { add: ['philosophy'], remove: ['history'] },
      },
      problems: [],
    })
  })

  it.each<[string, (value: BulkForm) => void]>([
    ['no change', () => undefined],
    [
      'a form to set that is not chosen',
      value => (value.form = { mode: 'set', key: '' }),
    ],
    [
      'a location to set that is not chosen',
      value => (value.location = { mode: 'set', id: '' }),
    ],
    [
      'a field value that is not valid',
      value =>
        (value.fields = { signed: { mode: 'set', raw: { text: 'x', currency: '' } } }),
    ],
    [
      'a field to set without a value',
      value =>
        (value.fields = { condition: { mode: 'set', raw: { text: '', currency: '' } } }),
    ],
  ])('reports %s', (_, change) => {
    expect(bulkChange([1], form(change), FIELDS).problems).toHaveLength(1)
  })
})

describe('describeValue', () => {
  const labels = {
    forms: new Map([['novel', 'Novel']]),
    subjects: new Map([['history', 'History']]),
    locations: new Map([[2, 'Shelf A']]),
  }

  it.each<[string, unknown, string]>([
    ['form', 'novel', 'Novel'],
    ['form', 'other', 'other'],
    ['location', 2, 'Shelf A'],
    ['location', 9, '9'],
    ['subjects', ['history', 'poetry'], 'History, poetry'],
    ['subjects', [], 'none'],
    ['signed', true, 'yes'],
    ['signed', false, 'no'],
    ['price', { amount: 100, currency: 'USD' }, '{"amount":100,"currency":"USD"}'],
    ['condition', 'fine', 'fine'],
    ['condition', null, 'none'],
  ])('describes %s %j as %s', (field, value, text) => {
    expect(describeValue(field, value, labels)).toBe(text)
  })
})
