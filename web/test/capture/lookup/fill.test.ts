import { describe, expect, it } from 'vitest'

import {
  captureDetails,
  detailsOf,
  EMPTY_DETAILS,
  fillDetails,
} from '../../../src/capture/lookup/fill'

import type { DetailsForm } from '../../../src/capture/lookup/fill'

const DECLINE: DetailsForm = {
  title: 'The Decline of the West',
  subtitle: '',
  creators: 'Oswald Spengler; Helmut Werner',
  publisher: 'Oxford University Press',
  year: '1991',
}

describe('detailsOf', () => {
  it('writes the record as the form text', () => {
    expect(
      detailsOf({
        isbn: '9780195066340',
        title: 'The Decline of the West',
        subtitle: null,
        creators: ['Oswald Spengler', 'Helmut Werner'],
        publisher: 'Oxford University Press',
        year: 1991,
      }),
    ).toEqual(DECLINE)
  })
})

describe('fillDetails', () => {
  it.each<[string, DetailsForm, DetailsForm, DetailsForm, (keyof DetailsForm)[]]>([
    [
      'fills an empty form',
      EMPTY_DETAILS,
      EMPTY_DETAILS,
      DECLINE,
      ['title', 'creators', 'publisher', 'year'],
    ],
    [
      'keeps what the person typed',
      { ...EMPTY_DETAILS, title: 'My copy' },
      EMPTY_DETAILS,
      { ...DECLINE, title: 'My copy' },
      ['creators', 'publisher', 'year'],
    ],
    [
      'replaces what the previous lookup filled',
      { ...DECLINE, title: 'Untergang' },
      { ...DECLINE, title: 'Untergang' },
      DECLINE,
      ['title'],
    ],
  ])('%s', (_, current, filled, form, changed) => {
    expect(fillDetails(current, filled, DECLINE)).toEqual({ form, changed })
  })
})

describe('captureDetails', () => {
  it('trims the values, splits the authors, and reads the year', () => {
    expect(
      captureDetails({ ...DECLINE, subtitle: '  ', creators: ' Spengler ;; Werner ' }),
    ).toEqual({
      details: {
        title: 'The Decline of the West',
        subtitle: null,
        creators: ['Spengler', 'Werner'],
        publisher: 'Oxford University Press',
        year: 1991,
      },
      problem: null,
    })
  })

  it.each(['19x1', '12345'])('reports the year %s', year => {
    expect(captureDetails({ ...EMPTY_DETAILS, year }).problem).not.toBeNull()
  })
})
