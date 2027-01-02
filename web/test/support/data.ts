import type {
  Draft,
  FieldEntry,
  FormsEntry,
  GenresEntry,
  IntakeEntryView,
  LibraryRow,
  LibraryTree,
  LocationView,
  ScoredCandidate,
  WorkPage,
  WorkRevision,
} from '../../src/api/generated/types.gen'

export const FIELDS: FieldEntry[] = [
  {
    name: 'condition',
    applies_to: 'physical',
    type: 'enum',
    values: ['fine', 'near_fine', 'good'],
    label: 'Condition',
    enabled: true,
  },
  { name: 'price', applies_to: 'physical', type: 'money', label: 'Price', enabled: true },
  {
    name: 'signed',
    applies_to: 'physical',
    type: 'boolean',
    label: 'Signed',
    enabled: true,
  },
  { name: 'shelf', applies_to: 'item', type: 'text', label: 'Shelf', enabled: true },
  {
    name: 'copy_number',
    applies_to: 'physical',
    type: 'integer',
    label: 'Copy',
    enabled: false,
  },
  { name: 'reading', applies_to: 'work', type: 'date', label: 'Read on', enabled: true },
  {
    name: 'rating',
    applies_to: 'edition',
    type: 'decimal',
    label: 'Rating',
    enabled: true,
  },
]

export const GENRES: GenresEntry = {
  subjects: [
    { key: 'philosophy', label: 'Philosophy', lcc: ['B-BJ'], lcsh: [] },
    {
      key: 'philosophy/history-culture',
      label: 'Philosophy of History & Culture',
      lcc: ['CB3-482'],
      lcsh: ['History--Philosophy'],
    },
    { key: 'history', label: 'History', lcc: ['C', 'D-F'], lcsh: [] },
  ],
}

export const FORMS: FormsEntry = {
  monograph_fallback: 'treatise',
  vocabulary: [
    {
      key: 'treatise',
      label: 'Treatise',
      lcgft: [],
      lcsh_subdivisions: [],
      wikidata: [],
    },
    {
      key: 'novel',
      label: 'Novel',
      lcgft: ['Novels'],
      lcsh_subdivisions: ['Fiction'],
      wikidata: ['novel'],
      wikidata_lcc: ['P'],
    },
  ],
}

export function draft(kind: 'file' | 'physical' = 'file'): Draft {
  return {
    work: {
      preferred_title: 'Untergang des Abendlandes',
      original_language: 'ger',
      first_published: '1918-1922',
      work_type: 'monograph',
      form: null,
      subjects: [],
      contributors: [{ name: 'Spengler, Oswald', role: 'aut' }],
      fields: {},
    },
    edition: {
      title_proper: 'The Decline of the West',
      subtitle: null,
      non_filing: 4,
      language: 'eng',
      translated_from: 'ger',
      publisher: 'Oxford University Press',
      place: 'New York',
      year: 1991,
      edition_statement: null,
      series: null,
      identifiers: [{ scheme: 'isbn13', value: '9780195066340' }],
      classifications: [{ scheme: 'lcc', value: 'CB83 .S63', source: 'loc' }],
      contributors: [{ name: 'Atkinson, Charles Francis', role: 'trl' }],
      part: null,
      cover_url: null,
      fields: {},
    },
    item: { kind, fields: {}, notes: null },
  }
}

export function candidate(title: string, total: number): ScoredCandidate {
  const base = draft()
  return {
    score: { total, identifier: 1, title: total, creators: 0.5, year: 0 },
    sources: ['loc', 'openlibrary'],
    draft: { ...base, edition: { ...base.edition, title_proper: title } },
  }
}

export function entry(overrides: Partial<IntakeEntryView> = {}): IntakeEntryView {
  return {
    id: 7,
    source: 'inbox',
    path: '/inbox/decline.epub',
    capture: null,
    photos: [],
    status: 'review',
    proposal: {
      file: {
        format: 'epub',
        title: 'The Decline of the West',
        subtitle: null,
        creators: ['Oswald Spengler'],
        language: 'en',
        publisher: null,
        date: '1991',
        identifiers: [],
        isbns: ['9780195066340'],
      },
      candidates: [candidate('The Decline of the West', 0.92), candidate('Decline', 0.4)],
      draft: draft(),
      lookup_errors: [],
    },
    checks: [
      { name: 'malware', outcome: 'clean', detail: null, file: null, warning: null },
    ],
    blocked: null,
    error: null,
    applied_work: null,
    applied_automatically: false,
    created_at: '2026-12-31T10:00:00Z',
    updated_at: '2026-12-31T10:00:00Z',
    ...overrides,
  }
}

export const LOCATIONS: LocationView[] = [
  { id: 1, name: 'Study', parent: null },
  { id: 2, name: 'Shelf A', parent: 1 },
]

export function libraryRow(overrides: Partial<LibraryRow> = {}): LibraryRow {
  return {
    id: 1,
    title: 'Untergang des Abendlandes',
    author: 'Oswald Spengler',
    year: 1926,
    form: 'treatise',
    cover: 10,
    badges: ['epub', 'physical', 'on_loan'],
    ...overrides,
  }
}

export const ROWS: LibraryRow[] = [
  libraryRow(),
  libraryRow({
    id: 2,
    title: 'Edda',
    author: null,
    year: null,
    form: null,
    cover: null,
    badges: [],
  }),
  libraryRow({ id: 3, title: 'Iliad', author: 'Homer', year: 1990, badges: ['pdf'] }),
]

export const SUBJECT_TREE: LibraryTree = {
  nodes: [
    { id: 'philosophy', label: 'Philosophy', parent: null, count: 2 },
    {
      id: 'philosophy/history-culture',
      label: 'Philosophy of History & Culture',
      parent: 'philosophy',
      count: 1,
    },
    { id: 'history', label: 'History', parent: null, count: 1 },
  ],
  unsorted: 1,
}

export function workPage(): WorkPage {
  return {
    id: 1,
    preferred_title: 'Untergang des Abendlandes',
    original_language: 'ger',
    first_published: '1918-1922',
    work_type: 'monograph',
    form: { key: 'treatise', source: 'rule' },
    notes: null,
    fields: { reading: '2026-12-01' },
    reading: { status: 'reading', started: '2026-12-01', finished: null },
    titles: [],
    contributions: [{ agent: 5, role: 'aut' }],
    relations: [],
    subjects: [{ key: 'philosophy', label: 'Philosophy', source: 'manual' }],
    contributors: [
      {
        agent: 5,
        role: 'aut',
        display_name: 'Oswald Spengler',
        sort_name: 'Spengler, Oswald',
      },
    ],
    editions: [
      {
        id: 10,
        work: 1,
        title_proper: 'The Decline of the West',
        subtitle: 'Form and Actuality',
        non_filing: 4,
        language: 'eng',
        translated_from: 'ger',
        publisher: 'Knopf',
        place: 'New York',
        year: 1926,
        edition_statement: null,
        series_title: null,
        series_number: null,
        notes: null,
        cover_url: 'https://covers.test/b/id/1-L.jpg',
        fields: {},
        identifiers: [{ scheme: 'lccn', value: '26009486' }],
        contributions: [{ agent: 6, role: 'trl' }],
        classifications: [],
        contributors: [
          {
            agent: 6,
            role: 'trl',
            display_name: 'Charles Francis Atkinson',
            sort_name: 'Atkinson, Charles Francis',
          },
        ],
        parts: [{ id: 3, designation: 'v. 1', title: 'Form and Actuality' }],
        items: [
          {
            id: 'b7q2',
            edition: 10,
            part: null,
            kind: 'file',
            fields: {},
            notes: null,
            file: {
              path: 'Spengler, Oswald - The Decline of the West (1926) [b7q2].epub',
              format: 'epub',
              byte_size: 1_250_000,
              sha256: 'ab',
              partial_md5: 'cd',
            },
            absolute_path:
              '/srv/books/Spengler, Oswald - The Decline of the West (1926) [b7q2].epub',
            location: null,
            loans: [],
            created_at: '2026-12-01T10:00:00Z',
            updated_at: '2026-12-01T10:00:00Z',
            shelf: [],
            progress: { percentage: 0.45, device: 'Kobo', timestamp: 1_798_000_000 },
          },
          {
            id: 'k3m9',
            edition: 10,
            part: null,
            kind: 'physical',
            fields: { condition: 'fine', signed: true },
            notes: 'Foxing',
            file: null,
            location: 2,
            loans: [],
            created_at: '2026-12-02T10:00:00Z',
            updated_at: '2026-12-02T10:00:00Z',
            shelf: ['Study', 'Shelf A'],
            progress: null,
          },
        ],
      },
    ],
  }
}

/** The work page with its file item an audiobook folder and its edition without a cover URL. */
export function audiobookPage(): WorkPage {
  const page = workPage()
  const edition = page.editions[0]
  const item = edition?.items[0]
  if (edition && item) {
    edition.cover_url = null
    item.file = {
      path: 'Spengler, Oswald - The Decline of the West (1926) [b7q2]',
      format: 'audiobook',
      byte_size: 480_000_000,
      sha256: 'ab',
      partial_md5: null,
      audio: { tracks: 12, duration_seconds: 36_300 },
    }
    item.absolute_path =
      '/srv/books/Spengler, Oswald - The Decline of the West (1926) [b7q2]'
    item.progress = null
  }
  return page
}

export function revision(): WorkRevision {
  const { work, edition } = draft()
  return {
    work: { ...work, form: null, subjects: ['philosophy'] },
    editions: [
      {
        id: 10,
        edition: { ...edition, part: null },
        items: [
          { id: 'b7q2', item: { kind: 'file', fields: {}, notes: null } },
          {
            id: 'k3m9',
            item: { kind: 'physical', fields: { condition: 'fine' }, notes: 'Foxing' },
          },
        ],
      },
    ],
  }
}
