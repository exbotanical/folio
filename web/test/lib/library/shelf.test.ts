import { describe, expect, it } from 'vitest'

import {
  defaultShelf,
  pageCount,
  parseShelf,
  shelfQuery,
  UNSORTED,
  worksQuery,
} from '../../../src/lib/library/shelf'

import type { ShelfState } from '../../../src/lib/library/shelf'

describe('parseShelf', () => {
  it('reads every value of the query and round-trips through shelfQuery', () => {
    const query = {
      axis: 'location',
      node: '2',
      subject: 'philosophy',
      form: 'treatise',
      form_unverified: 'true',
      contributor: 'spengler',
      language: 'ger',
      year_from: '1900',
      year_to: '1950',
      holding: 'digital_and_physical',
      location: '1',
      condition: 'fine',
      on_loan: 'true',
      reading: 'not_read',
      q: 'decline',
      sort: 'year',
      order: 'desc',
      page: '3',
    }
    const state = parseShelf(query)
    expect({ state, query: shelfQuery(state) }).toEqual({
      state: {
        axis: 'location',
        node: '2',
        filters: {
          subject: 'philosophy',
          form: 'treatise',
          form_unverified: true,
          contributor: 'spengler',
          language: 'ger',
          year_from: 1900,
          year_to: 1950,
          holding: 'digital_and_physical',
          location: 1,
          condition: 'fine',
          on_loan: true,
          reading: 'not_read',
          q: 'decline',
        },
        sort: 'year',
        order: 'desc',
        page: 3,
      },
      query,
    })
  })

  it.each([
    ['an unknown axis', { axis: 'shelf' }],
    ['an unknown holding', { holding: 'scroll' }],
    ['a year that is not a number', { year_from: 'early' }],
    ['a page of 0', { page: '0' }],
    ['a blank search', { q: '  ' }],
    ['an on-loan value that is not a boolean', { on_loan: 'maybe' }],
    ['an unknown order', { order: 'sideways' }],
  ])('leaves out %s', (_, query) => {
    expect(parseShelf(query)).toEqual(defaultShelf())
  })

  it('reads the first of repeated values', () => {
    expect(parseShelf({ q: ['first', 'second'] }).filters.q).toBe('first')
  })
})

describe('worksQuery', () => {
  const base: ShelfState = { ...defaultShelf(), filters: { holding: 'pdf' } }

  it.each<[string, Partial<ShelfState>, Record<string, unknown>]>([
    ['every work', {}, {}],
    ['a node of the axis', { axis: 'author', node: '5' }, { axis: 'author', node: '5' }],
    ['the unsorted node', { node: UNSORTED }, { axis: 'subject', unsorted: true }],
  ])('asks for %s', (_, change, node) => {
    expect(worksQuery({ ...base, ...change, page: 2 })).toEqual({
      holding: 'pdf',
      ...node,
      sort: 'title',
      order: 'asc',
      offset: 50,
      limit: 50,
    })
  })
})

describe('pageCount', () => {
  it.each([
    [0, 1],
    [50, 1],
    [51, 2],
  ])('counts %i rows as %i pages', (total, pages) => {
    expect(pageCount(total)).toBe(pages)
  })
})
