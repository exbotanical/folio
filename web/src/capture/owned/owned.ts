import { normalizeIsbn } from '../../lib/isbn/isbn'

import type { OwnedEntry, OwnedPage } from '../../api/generated/types.gen'

/** What the owned list keeps between visits: the server's cursor and the owned editions. */
export interface OwnedSnapshot {
  cursor: number
  entries: OwnedEntry[]
}

export interface OwnedStore {
  load: () => Promise<OwnedSnapshot>
  /** Stores the editions of a page, replacing stored ones of the same edition, and the cursor. */
  save: (page: OwnedPage) => Promise<void>
}

export type FetchOwned = (since: number) => Promise<OwnedPage>

/**
 * The owned editions, which a capture is checked against while offline. Each refresh asks the
 * server for the editions that changed after the stored cursor.
 */
export class OwnedList {
  private readonly editions = new Map<number, OwnedEntry>()
  private readonly byIsbn = new Map<string, OwnedEntry>()
  private cursor = 0

  constructor(
    private readonly store: OwnedStore,
    private readonly fetchPage: FetchOwned,
  ) {}

  get size(): number {
    return this.editions.size
  }

  async load(): Promise<void> {
    const snapshot = await this.store.load()
    this.cursor = snapshot.cursor
    this.add(snapshot.entries)
  }

  /** Fetches and stores pages until the server has no newer changes. */
  async refresh(): Promise<void> {
    for (;;) {
      const page = await this.fetchPage(this.cursor)
      if (page.entries.length === 0 || page.cursor === this.cursor) {
        return
      }
      await this.store.save(page)
      this.cursor = page.cursor
      this.add(page.entries)
    }
  }

  /** The owned edition that has the ISBN, compared as ISBN-13. */
  find(isbn: string): OwnedEntry | undefined {
    const normalized = normalizeIsbn(isbn)
    return normalized === null ? undefined : this.byIsbn.get(normalized)
  }

  private add(entries: readonly OwnedEntry[]): void {
    for (const entry of entries) {
      this.editions.set(entry.edition, entry)
    }
    this.byIsbn.clear()
    for (const entry of this.editions.values()) {
      for (const isbn of entry.isbns) {
        const normalized = normalizeIsbn(isbn)
        if (normalized !== null) {
          this.byIsbn.set(normalized, entry)
        }
      }
    }
  }
}
