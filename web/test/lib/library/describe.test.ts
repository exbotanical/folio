import { describe, expect, it } from 'vitest'

import {
  byteSize,
  fieldRows,
  fieldText,
  localDate,
  readingOf,
  utcTime,
} from '../../../src/lib/library/describe'
import { FIELDS } from '../../support/data'

import type { FieldEntry, ReadingStatus } from '../../../src/api/generated/types.gen'

function entry(name: string): FieldEntry {
  const found = FIELDS.find(candidate => candidate.name === name)
  if (!found) {
    throw new Error(`no field ${name}`)
  }
  return found
}

describe('byteSize', () => {
  it.each([
    [999, '999 B'],
    [1250, '1.3 kB'],
    [1_250_000, '1.3 MB'],
  ])('writes %i bytes as %s', (bytes, text) => {
    expect(byteSize(bytes)).toBe(text)
  })
})

describe('utcTime and localDate', () => {
  it('write a Unix time in UTC and a date in local time', () => {
    expect([utcTime(1_798_000_000), localDate(new Date(2027, 0, 5, 23, 30))]).toEqual([
      '2026-12-23 04:26 UTC',
      '2027-01-05',
    ])
  })
})

describe('fieldText', () => {
  it.each<[string, unknown, string]>([
    ['condition', 'near_fine', 'near fine'],
    ['signed', true, 'Yes'],
    ['signed', false, 'No'],
    ['price', { amount: 1250, currency: 'USD' }, '12.50 USD'],
    ['shelf', 'A3', 'A3'],
  ])('writes the %s value %j as %s', (name, value, text) => {
    expect(fieldText(entry(name), value)).toBe(text)
  })

  it('lists only the fields with a value', () => {
    expect(fieldRows(FIELDS, { condition: 'fine', shelf: null })).toEqual([
      { name: 'condition', label: 'Condition', text: 'fine' },
    ])
  })
})

describe('readingOf', () => {
  it('describes a status with its dates, and a work that is not read without dates', () => {
    expect([
      readingOf('read', ' 2026-01-02 ', '2026-02-03'),
      readingOf('not_read', '', ''),
    ]).toEqual([
      {
        reading: { status: 'read', started: '2026-01-02', finished: '2026-02-03' },
        problems: [],
      },
      { reading: { status: 'not_read', started: null, finished: null }, problems: [] },
    ])
  })

  it.each<[string, ReadingStatus, string, string]>([
    ['a start date that is not a date', 'read', 'January', ''],
    ['a finish date that is not a date', 'read', '', '2026-1-2'],
    ['a start date of a work that is not read', 'not_read', '2026-01-02', ''],
    ['a finish date of a work that is not read', 'not_read', '', '2026-01-02'],
    ['a finish before the start', 'read', '2026-02-03', '2026-01-02'],
  ])('reports %s', (_, status, started, finished) => {
    expect(readingOf(status, started, finished).problems).toHaveLength(1)
  })
})
