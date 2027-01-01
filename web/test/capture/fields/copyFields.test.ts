import { describe, expect, it } from 'vitest'

import { loadCopyFields } from '../../../src/capture/fields/copyFields'
import { META, writeMeta } from '../../../src/capture/storage/database'
import { memoryDatabase } from '../../support/capture'
import { FIELDS } from '../../support/data'

const offline = async () => {
  throw new TypeError('Failed to fetch')
}

describe('loadCopyFields', () => {
  it('returns the fields the server lists and keeps them for a visit while offline', async () => {
    const database = await memoryDatabase()
    const online = await loadCopyFields(database, async () => FIELDS)
    const later = await loadCopyFields(database, offline)
    expect([online, later]).toEqual([FIELDS, FIELDS])
  })

  it.each([
    ['nothing stored', undefined],
    ['a value that is no list', { name: 'x' }],
    [
      'entries that are no fields',
      [{ name: 'x', type: 'colour', applies_to: 'item' }, 'text'],
    ],
  ])('returns no fields offline with %s', async (_, stored) => {
    const database = await memoryDatabase()
    if (stored !== undefined) {
      await writeMeta(database, 'copy-fields', stored)
    }
    expect({ fields: await loadCopyFields(database, offline), store: META }).toEqual({
      fields: [],
      store: 'meta',
    })
  })
})
