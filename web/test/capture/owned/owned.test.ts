import { describe, expect, it } from 'vitest'

import { OwnedList } from '../../../src/capture/owned/owned'
import { IndexedDbOwnedStore } from '../../../src/capture/owned/store'
import { memoryDatabase, ownedServer } from '../../support/capture'

import type { OwnedEntry } from '../../../src/api/generated/types.gen'

const DECLINE: OwnedEntry = {
  edition: 1,
  title: 'The Decline of the West',
  isbns: ['9780195066340'],
}
const EDDA: OwnedEntry = {
  edition: 2,
  title: 'The Poetic Edda',
  isbns: ['0-19-283946-2'],
}
const KARAMAZOV: OwnedEntry = { edition: 3, title: 'The Brothers Karamazov', isbns: [] }

describe('OwnedList', () => {
  it('fetches every page after the cursor and finds an owned ISBN in either form', async () => {
    const database = await memoryDatabase()
    const server = ownedServer([DECLINE, EDDA, KARAMAZOV], 2)
    const owned = new OwnedList(new IndexedDbOwnedStore(database), server.fetchPage)
    await owned.load()
    await owned.refresh()
    expect({
      requests: server.requests,
      size: owned.size,
      found: ['0195066340', '978-0-19-283946-6', '9780000000002', 'no isbn'].map(
        isbn => owned.find(isbn)?.title ?? null,
      ),
    }).toEqual({
      requests: [0, 2, 3],
      size: 3,
      found: ['The Decline of the West', 'The Poetic Edda', null, null],
    })
  })

  it('answers offline from the editions stored by an earlier visit', async () => {
    const database = await memoryDatabase()
    const server = ownedServer([DECLINE, EDDA], 5)
    await new OwnedList(new IndexedDbOwnedStore(database), server.fetchPage).refresh()
    const offline = new OwnedList(new IndexedDbOwnedStore(database), async () => {
      throw new TypeError('Failed to fetch')
    })
    await offline.load()
    expect(offline.find('9780195066340')?.title).toBe('The Decline of the West')
  })

  it('resumes from the stored cursor and replaces an edition that changed', async () => {
    const database = await memoryDatabase()
    const first = ownedServer([DECLINE], 5)
    await new OwnedList(new IndexedDbOwnedStore(database), first.fetchPage).refresh()
    const changed = { ...DECLINE, isbns: ['9780394414256'] }
    const requests: number[] = []
    const owned = new OwnedList(new IndexedDbOwnedStore(database), async since => {
      requests.push(since)
      return since === 1
        ? { entries: [changed], cursor: 2 }
        : { entries: [], cursor: since }
    })
    await owned.load()
    await owned.refresh()
    expect({
      requests,
      old: owned.find('9780195066340') ?? null,
      now: owned.find('9780394414256')?.edition,
    }).toEqual({ requests: [1, 2], old: null, now: 1 })
  })
})
