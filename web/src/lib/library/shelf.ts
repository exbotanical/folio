import { READING_STATUSES } from './describe'

import type {
  Axis,
  Holding,
  ListLibraryWorksData,
  Order,
  ReadingStatus,
  Sort,
} from '../../api/generated/types.gen'
import type { LocationQuery, LocationQueryRaw, LocationQueryValue } from 'vue-router'

/** A value of a URL query, absent when the query lacks the key. */
type QueryValue = LocationQueryValue | LocationQueryValue[] | undefined

/** The count of rows on a page of the shelf. */
export const PAGE_SIZE = 50

/** The id of the subject axis's node of the works without a subject. */
export const UNSORTED = ':unsorted'

export const AXES: readonly { value: Axis; label: string }[] = [
  { value: 'subject', label: 'Subject' },
  { value: 'author', label: 'Author' },
  { value: 'form', label: 'Form' },
  { value: 'location', label: 'Shelf location' },
]

export const HOLDINGS: readonly { value: Holding; label: string }[] = [
  { value: 'pdf', label: 'PDF' },
  { value: 'epub', label: 'EPUB' },
  { value: 'audiobook', label: 'Audiobook' },
  { value: 'physical', label: 'Physical' },
  { value: 'digital_and_physical', label: 'Digital and physical' },
]

export const SORTS: readonly { value: Sort; label: string }[] = [
  { value: 'title', label: 'Title' },
  { value: 'author', label: 'Author' },
  { value: 'year', label: 'Year' },
  { value: 'added', label: 'Date added' },
]

const ORDERS: readonly Order[] = ['asc', 'desc']

/** The filters of the shelf, named as the API's query parameters. */
export interface Filters {
  subject?: string
  form?: string
  /** Whether the form is the fallback that the rules chose without a classification behind it. */
  form_unverified?: boolean
  contributor?: string
  language?: string
  year_from?: number
  year_to?: number
  holding?: Holding
  location?: number
  condition?: string
  on_loan?: boolean
  reading?: ReadingStatus
  q?: string
}

/** What the shelf shows, which the page's URL carries. */
export interface ShelfState {
  axis: Axis
  /** The selected node of the axis, `UNSORTED`, or `null` for every work. */
  node: null | string
  filters: Filters
  sort: Sort
  order: Order
  /** The page, from 1. */
  page: number
}

export function defaultShelf(): ShelfState {
  return {
    axis: 'subject',
    node: null,
    filters: {},
    sort: 'title',
    order: 'asc',
    page: 1,
  }
}

/** The shelf that a URL's query describes; a value that is not valid is left out. */
export function parseShelf(query: LocationQuery): ShelfState {
  const filters: Filters = {
    subject: text(query.subject),
    form: text(query.form),
    form_unverified: flag(query.form_unverified),
    contributor: text(query.contributor),
    language: text(query.language),
    year_from: integer(query.year_from),
    year_to: integer(query.year_to),
    holding: choice(query.holding, HOLDINGS),
    location: integer(query.location),
    condition: text(query.condition),
    on_loan: flag(query.on_loan),
    reading: choice(query.reading, READING_STATUSES),
    q: text(query.q),
  }
  const page = integer(query.page)
  return {
    axis: choice(query.axis, AXES) ?? 'subject',
    node: text(query.node) ?? null,
    filters: withoutAbsent(filters),
    sort: choice(query.sort, SORTS) ?? 'title',
    order: ORDERS.find(order => order === text(query.order)) ?? 'asc',
    page: page !== undefined && page > 0 ? page : 1,
  }
}

/** The URL query of the shelf, without the values that are the defaults. */
export function shelfQuery(state: ShelfState): LocationQueryRaw {
  const query: LocationQueryRaw = {}
  if (state.axis !== 'subject') {
    query.axis = state.axis
  }
  if (state.node !== null) {
    query.node = state.node
  }
  for (const [key, value] of Object.entries(state.filters)) {
    if (value !== undefined) {
      query[key] = String(value)
    }
  }
  if (state.sort !== 'title') {
    query.sort = state.sort
  }
  if (state.order !== 'asc') {
    query.order = state.order
  }
  if (state.page > 1) {
    query.page = String(state.page)
  }
  return query
}

/** The query of the API's list of the shelf's rows. */
export function worksQuery(
  state: ShelfState,
): NonNullable<ListLibraryWorksData['query']> {
  const node =
    state.node === UNSORTED
      ? { axis: state.axis, unsorted: true }
      : state.node === null
        ? {}
        : { axis: state.axis, node: state.node }
  return {
    ...state.filters,
    ...node,
    sort: state.sort,
    order: state.order,
    offset: (state.page - 1) * PAGE_SIZE,
    limit: PAGE_SIZE,
  }
}

/** The count of pages of `total` rows, at least 1. */
export function pageCount(total: number): number {
  return Math.max(1, Math.ceil(total / PAGE_SIZE))
}

function text(value: QueryValue): string | undefined {
  const first = Array.isArray(value) ? value[0] : value
  const trimmed = first?.trim() ?? ''
  return trimmed === '' ? undefined : trimmed
}

function integer(value: QueryValue): number | undefined {
  const found = text(value)
  return found !== undefined && /^-?\d{1,9}$/.test(found) ? Number(found) : undefined
}

function flag(value: QueryValue): boolean | undefined {
  const found = text(value)
  return found === 'true' ? true : found === 'false' ? false : undefined
}

function choice<T extends string>(
  value: QueryValue,
  options: readonly { value: T }[],
): T | undefined {
  const found = text(value)
  return options.find(option => option.value === found)?.value
}

function withoutAbsent(filters: Filters): Filters {
  return Object.fromEntries(
    Object.entries(filters).filter(([, value]) => value !== undefined),
  )
}
