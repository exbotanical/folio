import { describe, expect, it } from 'vitest'

import { every, extend, NOTHING, toggle } from '../../../src/lib/library/selection'

import type { Selection } from '../../../src/lib/library/selection'

const ROWS = [1, 2, 3, 4, 5]

describe('toggle', () => {
  it('adds and removes a row and makes it the anchor', () => {
    const once = toggle(NOTHING, 2)
    expect([once, toggle(once, 2)]).toEqual([
      { ids: [2], anchor: 2 },
      { ids: [], anchor: 2 },
    ])
  })
})

describe('extend', () => {
  it.each<[string, Selection, number, Selection]>([
    ['forwards', { ids: [2], anchor: 2 }, 4, { ids: [2, 3, 4], anchor: 2 }],
    ['backwards', { ids: [4], anchor: 4 }, 1, { ids: [4, 1, 2, 3], anchor: 4 }],
    ['over a selected row', { ids: [2, 5], anchor: 2 }, 3, { ids: [2, 5, 3], anchor: 2 }],
    ['without an anchor', NOTHING, 3, { ids: [3], anchor: 3 }],
    [
      'from an anchor not on the page',
      { ids: [9], anchor: 9 },
      3,
      { ids: [9, 3], anchor: 3 },
    ],
  ])('selects the range %s', (_, selection, id, expected) => {
    expect(extend(selection, ROWS, id)).toEqual(expected)
  })
})

describe('every', () => {
  it('selects every row or none', () => {
    expect([every(ROWS, true), every(ROWS, false)]).toEqual([
      { ids: ROWS, anchor: null },
      NOTHING,
    ])
  })
})
