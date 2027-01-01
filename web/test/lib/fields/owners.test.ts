import { describe, expect, it } from 'vitest'

import { fieldsOf } from '../../../src/lib/fields/owners'
import { FIELDS } from '../../support/data'

import type { FieldOwner } from '../../../src/lib/fields/owners'

describe('fieldsOf', () => {
  it.each<[FieldOwner, string[]]>([
    ['work', ['reading']],
    ['edition', ['rating']],
    ['file', ['shelf']],
    ['physical', ['condition', 'price', 'signed', 'shelf']],
  ])('%s takes the enabled fields %j', (owner, names) => {
    expect(fieldsOf(FIELDS, owner).map(entry => entry.name)).toEqual(names)
  })
})
