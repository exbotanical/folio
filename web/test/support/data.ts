import type {
  Draft,
  FieldEntry,
  FormsEntry,
  GenresEntry,
  IntakeEntryView,
  ScoredCandidate,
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
      wikidata: [],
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
    error: null,
    created_at: '2026-12-31T10:00:00Z',
    updated_at: '2026-12-31T10:00:00Z',
    ...overrides,
  }
}
