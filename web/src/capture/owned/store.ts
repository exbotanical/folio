import { committed, META, OWNED, readMeta, result } from '../storage/database'

import type { OwnedEntry, OwnedPage } from '../../api/generated/types.gen'
import type { OwnedSnapshot, OwnedStore } from './owned'

const CURSOR = 'owned-cursor'

/** The owned list in the app's IndexedDB database. */
export class IndexedDbOwnedStore implements OwnedStore {
  constructor(private readonly database: IDBDatabase) {}

  async load(): Promise<OwnedSnapshot> {
    const entries: unknown[] = await result(
      this.database.transaction(OWNED, 'readonly').objectStore(OWNED).getAll(),
    )
    const cursor = await readMeta(this.database, CURSOR)
    return {
      cursor: typeof cursor === 'number' ? cursor : 0,
      entries: entries.filter(isOwnedEntry),
    }
  }

  async save(page: OwnedPage): Promise<void> {
    const transaction = this.database.transaction([OWNED, META], 'readwrite')
    const owned = transaction.objectStore(OWNED)
    for (const entry of page.entries) {
      owned.put(entry)
    }
    transaction.objectStore(META).put(page.cursor, CURSOR)
    await committed(transaction)
  }
}

/** The owned list in memory, for a browser without IndexedDB; it lasts as long as the page. */
export class MemoryOwnedStore implements OwnedStore {
  private readonly entries = new Map<number, OwnedEntry>()
  private cursor = 0

  async load(): Promise<OwnedSnapshot> {
    return { cursor: this.cursor, entries: [...this.entries.values()] }
  }

  async save(page: OwnedPage): Promise<void> {
    for (const entry of page.entries) {
      this.entries.set(entry.edition, entry)
    }
    this.cursor = page.cursor
  }
}

function isOwnedEntry(value: unknown): value is OwnedEntry {
  return (
    typeof value === 'object' &&
    value !== null &&
    'edition' in value &&
    typeof value.edition === 'number' &&
    'title' in value &&
    typeof value.title === 'string' &&
    'isbns' in value &&
    Array.isArray(value.isbns) &&
    value.isbns.every(isbn => typeof isbn === 'string')
  )
}
