import { editionProblems, workProblems } from '../../../lib/catalogue/draft'
import { fieldsOf } from '../../../lib/fields/owners'
import { collectValues, rawsOf } from '../../../lib/fields/values'

import type {
  Classification,
  ContributorDraft,
  Draft,
  EditionDraft,
  FieldEntry,
  Identifier,
  IntakeEntryView,
  ItemDraft,
  WorkDraft,
} from '../../../api/generated/types.gen'
import type { FieldOwner } from '../../../lib/fields/owners'
import type { RawField } from '../../../lib/fields/values'

type Raws = Record<string, RawField>

/** The editor's state of a work: a copy of its draft, and the text of each value typed. */
export interface WorkForm {
  draft: WorkDraft
  contributors: ContributorDraft[]
  subjects: string[]
  fields: Raws
}

/** The editor's state of an edition. */
export interface EditionForm {
  draft: EditionDraft
  contributors: ContributorDraft[]
  identifiers: Identifier[]
  classifications: Classification[]
  year: string
  pages: string
  /** Empty when the server counts the title's leading article as it saves the draft. */
  nonFiling: string
  seriesTitle: string
  seriesNumber: string
  partDesignation: string
  partTitle: string
  fields: Raws
}

/** The editor's state of an item. */
export interface ItemForm {
  draft: ItemDraft
  fields: Raws
}

/** The review form's state: the forms of the draft's work, edition, and item. */
export interface DraftForm {
  work: WorkForm
  edition: EditionForm
  item: ItemForm
}

/** A draft value that a form describes, and why the server would refuse it. */
export interface Assembled<T> {
  value: T
  problems: string[]
}

export function workForm(work: WorkDraft, entries: readonly FieldEntry[]): WorkForm {
  const copy = structuredClone(work)
  return {
    draft: copy,
    contributors: copy.contributors ?? [],
    subjects: copy.subjects ?? [],
    fields: rawsOf(fieldsOf(entries, 'work'), copy.fields),
  }
}

export function editionForm(
  edition: EditionDraft,
  entries: readonly FieldEntry[],
): EditionForm {
  const copy = structuredClone(edition)
  return {
    draft: copy,
    contributors: copy.contributors ?? [],
    identifiers: copy.identifiers ?? [],
    classifications: copy.classifications ?? [],
    year: copy.year == null ? '' : String(copy.year),
    pages: copy.pages == null ? '' : String(copy.pages),
    nonFiling: copy.non_filing == null ? '' : String(copy.non_filing),
    seriesTitle: copy.series?.title ?? '',
    seriesNumber: copy.series?.number ?? '',
    partDesignation: copy.part?.designation ?? '',
    partTitle: copy.part?.title ?? '',
    fields: rawsOf(fieldsOf(entries, 'edition'), copy.fields),
  }
}

export function itemForm(item: ItemDraft, entries: readonly FieldEntry[]): ItemForm {
  const copy = structuredClone(item)
  return { draft: copy, fields: rawsOf(fieldsOf(entries, itemOwner(copy)), copy.fields) }
}

/** The form of a draft, with its user fields set from the draft's values. */
export function draftForm(draft: Draft, entries: readonly FieldEntry[]): DraftForm {
  return {
    work: workForm(draft.work, entries),
    edition: editionForm(draft.edition, entries),
    item: itemForm(draft.item, entries),
  }
}

/** The form with the work and the edition of `candidate`, and the item of `form`. */
export function withCandidate(
  form: DraftForm,
  candidate: Draft,
  entries: readonly FieldEntry[],
): DraftForm {
  return {
    work: workForm(candidate.work, entries),
    edition: editionForm(candidate.edition, entries),
    item: form.item,
  }
}

/** The values of a work form that the review marks, each under its key's last part. */
function workValues(form: WorkForm): Record<string, unknown> {
  const { draft } = form
  return {
    preferred_title: draft.preferred_title,
    original_title: draft.original_title ?? '',
    original_language: draft.original_language ?? '',
    first_published: draft.first_published ?? '',
    work_type: draft.work_type,
    form: draft.form ?? '',
    contributors: form.contributors,
    subjects: form.subjects,
    fields: form.fields,
  }
}

/** The values of an edition form that the review marks, each under its key's last part. */
function editionValues(form: EditionForm): Record<string, unknown> {
  const { draft } = form
  return {
    title_proper: draft.title_proper,
    non_filing: form.nonFiling,
    subtitle: draft.subtitle ?? '',
    language: draft.language ?? '',
    translated_from: draft.translated_from ?? '',
    publisher: draft.publisher ?? '',
    place: draft.place ?? '',
    year: form.year,
    pages: form.pages,
    is_translation: draft.is_translation ?? null,
    edition_statement: draft.edition_statement ?? '',
    series: form.seriesTitle,
    series_number: form.seriesNumber,
    part: form.partDesignation,
    part_title: form.partTitle,
    contributors: form.contributors,
    identifiers: form.identifiers,
    classifications: form.classifications,
    fields: form.fields,
  }
}

/**
 * The keys, such as `work.preferred_title` or `edition.identifiers`, of the work and edition
 * values that differ between two forms.
 */
export function changedKeys(before: DraftForm, after: DraftForm): Set<string> {
  const levels: [string, Record<string, unknown>, Record<string, unknown>][] = [
    ['work', workValues(before.work), workValues(after.work)],
    ['edition', editionValues(before.edition), editionValues(after.edition)],
  ]
  const changed = new Set<string>()
  for (const [level, old, next] of levels) {
    for (const [name, value] of Object.entries(next)) {
      if (JSON.stringify(value) !== JSON.stringify(old[name])) {
        changed.add(`${level}.${name}`)
      }
    }
  }
  return changed
}

/** Whether a candidate's work and edition are those of the draft. */
export function isDraftOf(candidate: Draft, draft: Draft): boolean {
  return (
    JSON.stringify([candidate.work, candidate.edition]) ===
    JSON.stringify([draft.work, draft.edition])
  )
}

/**
 * The draft that a person starts from to enter an entry without a proposal by hand: the
 * capture's values, or the inbox file's name as the title, and the item of the entry's origin.
 */
export function manualDraft(entry: IntakeEntryView): Draft {
  const capture = entry.capture
  const title =
    capture?.title ??
    entry.path
      ?.split('/')
      .pop()
      ?.replace(/\.[^.]+$/, '') ??
    ''
  const isbn = capture?.isbn
  return {
    work: {
      preferred_title: title,
      work_type: 'monograph',
      contributors: (capture?.creators ?? []).map(name => ({ name, role: 'aut' })),
    },
    edition: {
      title_proper: title,
      subtitle: capture?.subtitle ?? null,
      publisher: capture?.publisher ?? null,
      year: capture?.year ?? null,
      identifiers: isbn == null || isbn === '' ? [] : [{ scheme: 'isbn13', value: isbn }],
    },
    item: {
      kind: entry.source === 'inbox' ? 'file' : 'physical',
      fields: capture?.fields ?? {},
      notes: capture?.notes ?? null,
    },
  }
}

/** The work that the form describes, and why the server would refuse it. */
export function assembleWork(
  form: WorkForm,
  entries: readonly FieldEntry[],
  formKeys: readonly string[],
): Assembled<WorkDraft> {
  const fields = collectValues(fieldsOf(entries, 'work'), form.fields)
  const work: WorkDraft = {
    ...form.draft,
    preferred_title: form.draft.preferred_title.trim(),
    original_title: optional(form.draft.original_title),
    original_language: optional(form.draft.original_language),
    first_published: optional(form.draft.first_published),
    form: optional(form.draft.form),
    subjects: form.subjects,
    contributors: form.contributors,
    fields: fields.values,
  }
  return {
    value: work,
    problems: [
      ...workProblems(work, formKeys),
      ...fieldProblems('work', fields.problems),
    ],
  }
}

/** The edition that the form describes, and why the server would refuse it. */
export function assembleEdition(
  form: EditionForm,
  entries: readonly FieldEntry[],
): Assembled<EditionDraft> {
  const problems: string[] = []
  const year = parseYear(form.year)
  if (year === undefined) {
    problems.push('The year is not a whole number.')
  }
  const nonFiling = parseCount(form.nonFiling)
  if (nonFiling === undefined) {
    problems.push('The non-filing count is not a whole number of 0 or more.')
  }
  const pages = parseCount(form.pages)
  if (pages === undefined || pages === 0) {
    problems.push('The page count is not a whole number of 1 or more.')
  }
  const seriesTitle = optional(form.seriesTitle)
  const seriesNumber = optional(form.seriesNumber)
  if (seriesTitle === null && seriesNumber !== null) {
    problems.push('The series number has no series title.')
  }
  const designation = optional(form.partDesignation)
  const partTitle = optional(form.partTitle)
  if (designation === null && partTitle !== null) {
    problems.push('The part title has no designation.')
  }
  const fields = collectValues(fieldsOf(entries, 'edition'), form.fields)
  const { draft } = form
  const edition: EditionDraft = {
    ...draft,
    title_proper: draft.title_proper.trim(),
    subtitle: optional(draft.subtitle),
    language: optional(draft.language),
    translated_from: optional(draft.translated_from),
    publisher: optional(draft.publisher),
    place: optional(draft.place),
    year: year ?? null,
    pages: pages ?? null,
    non_filing: nonFiling ?? null,
    edition_statement: optional(draft.edition_statement),
    series: seriesTitle === null ? null : { title: seriesTitle, number: seriesNumber },
    part: designation === null ? null : { designation, title: partTitle },
    contributors: form.contributors,
    identifiers: form.identifiers.filter(identifier => identifier.value.trim() !== ''),
    classifications: form.classifications.filter(
      classification => classification.value.trim() !== '',
    ),
    fields: fields.values,
  }
  return {
    value: edition,
    problems: [
      ...editionProblems(edition),
      ...problems,
      ...fieldProblems('edition', fields.problems),
    ],
  }
}

/** The item that the form describes, and why the server would refuse it. */
export function assembleItem(
  form: ItemForm,
  entries: readonly FieldEntry[],
): Assembled<ItemDraft> {
  const fields = collectValues(fieldsOf(entries, itemOwner(form.draft)), form.fields)
  return {
    value: { ...form.draft, notes: optional(form.draft.notes), fields: fields.values },
    problems: fieldProblems('item', fields.problems),
  }
}

/** The draft that the form describes, and why the server would refuse to apply it. */
export function assembleDraft(
  form: DraftForm,
  entries: readonly FieldEntry[],
  formKeys: readonly string[],
): { draft: Draft; problems: string[] } {
  const work = assembleWork(form.work, entries, formKeys)
  const edition = assembleEdition(form.edition, entries)
  const item = assembleItem(form.item, entries)
  return {
    draft: { work: work.value, edition: edition.value, item: item.value },
    problems: [...work.problems, ...edition.problems, ...item.problems],
  }
}

/** The owner of an item's user fields: its kind. */
export function itemOwner(item: ItemDraft): FieldOwner {
  return item.kind === 'physical' ? 'physical' : 'file'
}

function fieldProblems(level: string, problems: Record<string, string>): string[] {
  return Object.entries(problems).map(
    ([name, problem]) => `The ${level} field ${name}: ${problem}`,
  )
}

function optional(text: null | string | undefined): null | string {
  const trimmed = text?.trim() ?? ''
  return trimmed === '' ? null : trimmed
}

/** The count of the text, `null` for none, or `undefined` when it is not a whole number. */
function parseCount(text: string): null | number | undefined {
  const trimmed = text.trim()
  if (trimmed === '') {
    return null
  }
  return /^\d+$/.test(trimmed) ? Number(trimmed) : undefined
}

/** The year of the text, `null` for none, or `undefined` when it is not a whole number. */
function parseYear(text: string): null | number | undefined {
  const trimmed = text.trim()
  if (trimmed === '') {
    return null
  }
  return /^-?\d{1,4}$/.test(trimmed) ? Number(trimmed) : undefined
}
