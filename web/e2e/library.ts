import { LOCATIONS, revision, ROWS, SUBJECT_TREE, workPage } from '../test/support/data'

import type {
  LastBulkChange,
  LibraryRow,
  LibraryTree,
  ValueChange,
  WorkPage,
} from '../src/api/generated/types.gen'
import type { Route } from '@playwright/test'

// The rows of each subject node.
const SUBJECT_ROWS: Readonly<Record<string, readonly number[]>> = {
  'philosophy': [1],
  'philosophy/history-culture': [1],
  'history': [3],
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null
}

/** The library's API: the shelf, the work page of work 1, and bulk edit. */
export class LibraryApi {
  tree: LibraryTree = SUBJECT_TREE
  rows: readonly LibraryRow[] = ROWS
  /** The rows of each subject node; a node it lacks lists every row. */
  subjectRows: Readonly<Record<string, readonly number[]>> = SUBJECT_ROWS
  page: WorkPage = workPage()
  last: LastBulkChange | null = null
  opened: string[] = []

  /** Answers the request when it is one of the library's, and returns whether it was. */
  async answer(route: Route, method: string, url: URL, body: unknown): Promise<boolean> {
    const key = `${method} ${url.pathname}`
    const simple = this.simple(key, url, body)
    if (simple !== undefined) {
      await route.fulfill(simple)
      return true
    }
    const item = /^POST \/api\/items\/(\w+)\/open$/.exec(key)?.[1]
    if (item !== undefined) {
      this.opened.push(item)
      await route.fulfill({ status: 204, body: '' })
      return true
    }
    return false
  }

  private simple(
    key: string,
    url: URL,
    body: unknown,
  ): undefined | { status?: number; json: unknown } {
    switch (key) {
      case 'GET /api/library/works': {
        const entries = this.rowsOf(url.searchParams)
        return { json: { total: entries.length, entries } }
      }
      case 'GET /api/library/tree/subject': {
        return { json: this.tree }
      }
      case 'GET /api/locations': {
        return { json: LOCATIONS }
      }
      case 'GET /api/works/1/page':
      case 'PUT /api/works/1': {
        return { json: this.page }
      }
      case 'POST /api/items/k3m9/loans': {
        this.setLoans([
          { id: 4, item: 'k3m9', borrower: 'A. Reader', loaned_at: '2027-01-01' },
        ])
        return { status: 201, json: this.page.editions[0]?.items[1] }
      }
      case 'POST /api/loans/4/return': {
        this.setLoans([])
        return { json: {} }
      }
      case 'GET /api/works/1/revision': {
        return { json: revision() }
      }
      case 'PUT /api/works/1/revision': {
        const title =
          isRecord(body) && isRecord(body.work) ? body.work.preferred_title : null
        if (typeof title === 'string') {
          this.page = { ...this.page, preferred_title: title }
        }
        return { json: this.page }
      }
      case 'GET /api/bulk/last': {
        return this.last ? { json: this.last } : { status: 404, json: { error: 'none' } }
      }
      case 'POST /api/bulk/preview': {
        return { json: changes(body) }
      }
      case 'POST /api/bulk/apply': {
        this.last = { applied_at: '2027-01-01T10:00:00Z', rows: 1 }
        return { json: changes(body) }
      }
      case 'POST /api/bulk/undo': {
        this.last = null
        return { json: { rows: 1 } }
      }
      default: {
        return /^GET \/api\/editions\/\d+\/cover$/.test(key)
          ? { status: 404, json: { error: 'the cover does not exist' } }
          : undefined
      }
    }
  }

  private rowsOf(query: URLSearchParams): LibraryRow[] {
    const node = query.get('node')
    const holding = query.get('holding')
    const search = query.get('q')?.toLowerCase()
    const ofNode = node === null ? undefined : this.subjectRows[node]
    return this.rows.filter(
      row =>
        (ofNode === undefined || ofNode.includes(row.id)) &&
        (query.get('unsorted') !== 'true' || row.id === 2) &&
        (holding === null || row.badges.some(badge => badge === holding)) &&
        (search === undefined || row.title.toLowerCase().includes(search)),
    )
  }

  private setLoans(loans: WorkPage['editions'][number]['items'][number]['loans']): void {
    const page = structuredClone(this.page)
    const copy = page.editions[0]?.items[1]
    if (copy) {
      copy.loans = loans
    }
    this.page = page
  }
}

/** The changes that a bulk change of the form of work 1 lists. */
function changes(body: unknown): ValueChange[] {
  const form = isRecord(body) ? body.form : undefined
  return typeof form === 'string'
    ? [
        {
          work: 1,
          title: 'Untergang des Abendlandes',
          target: 'work',
          id: '1',
          field: 'form',
          before: 'treatise',
          after: form,
        },
      ]
    : []
}
