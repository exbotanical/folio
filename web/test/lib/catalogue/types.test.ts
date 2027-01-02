import { describe, expect, it } from 'vitest'

import { workTypeLabel } from '../../../src/lib/catalogue/types'

import type { WorkType } from '../../../src/api/generated/types.gen'

describe('workTypeLabel', () => {
  it.each<[WorkType, string]>([
    ['monograph', 'Book'],
    ['anthology', 'Anthology'],
    ['audio', 'Audio'],
  ])('names %s %s', (type, label) => {
    expect(workTypeLabel(type)).toBe(label)
  })
})
