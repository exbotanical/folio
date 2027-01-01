import { toRaw } from 'vue'

import { draftProblems } from '../../../lib/catalogue/draft'
import { fieldsOf } from '../../../lib/fields/owners'
import { collectValues, rawsOf } from '../../../lib/fields/values'

import type {
  Classification,
  ContributorDraft,
  Draft,
  FieldEntry,
  Identifier,
} from '../../../api/generated/types.gen'
import type { RawField } from '../../../lib/fields/values'

type Raws = Record<string, RawField>

/** The review form's state: a copy of the draft, and the text of each value a person types. */
export interface DraftForm {
  draft: Draft
  workContributors: ContributorDraft[]
  editionContributors: ContributorDraft[]
  subjects: string[]
  identifiers: Identifier[]
  classifications: Classification[]
  year: string
  /** Empty when the server counts the title's leading article as it saves the draft. */
  nonFiling: string
  seriesTitle: string
  seriesNumber: string
  partDesignation: string
  partTitle: string
  fields: { work: Raws; edition: Raws; item: Raws }
}

/** The form of a draft, with its user fields set from the draft's values. */
export function draftForm(draft: Draft, entries: readonly FieldEntry[]): DraftForm {
  const copy = structuredClone(draft)
  return {
    draft: copy,
    workContributors: copy.work.contributors ?? [],
    editionContributors: copy.edition.contributors ?? [],
    subjects: copy.work.subjects ?? [],
    identifiers: copy.edition.identifiers ?? [],
    classifications: copy.edition.classifications ?? [],
    year: copy.edition.year == null ? '' : String(copy.edition.year),
    nonFiling: copy.edition.non_filing == null ? '' : String(copy.edition.non_filing),
    seriesTitle: copy.edition.series?.title ?? '',
    seriesNumber: copy.edition.series?.number ?? '',
    partDesignation: copy.edition.part?.designation ?? '',
    partTitle: copy.edition.part?.title ?? '',
    fields: {
      work: rawsOf(fieldsOf(entries, 'work'), copy.work.fields),
      edition: rawsOf(fieldsOf(entries, 'edition'), copy.edition.fields),
      item: rawsOf(fieldsOf(entries, itemOwner(copy)), copy.item.fields),
    },
  }
}

/** The form with the work and the edition of `candidate`, and the item of `form`. */
export function withCandidate(
  form: DraftForm,
  candidate: Draft,
  entries: readonly FieldEntry[],
): DraftForm {
  // The form is reactive, and a reactive object cannot be cloned.
  const chosen = draftForm({ ...candidate, item: toRaw(form.draft.item) }, entries)
  return { ...chosen, fields: { ...chosen.fields, item: form.fields.item } }
}

/** The draft that the form describes, and why the server would refuse to apply it. */
export function assembleDraft(
  form: DraftForm,
  entries: readonly FieldEntry[],
  formKeys: readonly string[],
): { draft: Draft; problems: string[] } {
  const problems: string[] = []
  const year = parseYear(form.year)
  if (year === undefined) {
    problems.push('The year is not a whole number.')
  }
  const nonFiling = parseCount(form.nonFiling)
  if (nonFiling === undefined) {
    problems.push('The non-filing count is not a whole number of 0 or more.')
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
  const work = collectValues(fieldsOf(entries, 'work'), form.fields.work)
  const edition = collectValues(fieldsOf(entries, 'edition'), form.fields.edition)
  const item = collectValues(fieldsOf(entries, itemOwner(form.draft)), form.fields.item)
  const levels: [string, { problems: Record<string, string> }][] = [
    ['work', work],
    ['edition', edition],
    ['item', item],
  ]
  for (const [level, collected] of levels) {
    for (const [name, problem] of Object.entries(collected.problems)) {
      problems.push(`The ${level} field ${name}: ${problem}`)
    }
  }
  const { draft } = form
  const assembled: Draft = {
    work: {
      ...draft.work,
      preferred_title: draft.work.preferred_title.trim(),
      original_language: optional(draft.work.original_language),
      first_published: optional(draft.work.first_published),
      form: optional(draft.work.form),
      subjects: form.subjects,
      contributors: form.workContributors,
      fields: work.values,
    },
    edition: {
      ...draft.edition,
      title_proper: draft.edition.title_proper.trim(),
      subtitle: optional(draft.edition.subtitle),
      language: optional(draft.edition.language),
      translated_from: optional(draft.edition.translated_from),
      publisher: optional(draft.edition.publisher),
      place: optional(draft.edition.place),
      year: year ?? null,
      non_filing: nonFiling ?? null,
      edition_statement: optional(draft.edition.edition_statement),
      series: seriesTitle === null ? null : { title: seriesTitle, number: seriesNumber },
      part: designation === null ? null : { designation, title: partTitle },
      contributors: form.editionContributors,
      identifiers: form.identifiers.filter(identifier => identifier.value.trim() !== ''),
      classifications: form.classifications.filter(
        classification => classification.value.trim() !== '',
      ),
      fields: edition.values,
    },
    item: { ...draft.item, notes: optional(draft.item.notes), fields: item.values },
  }
  return {
    draft: assembled,
    problems: [...draftProblems(assembled, formKeys), ...problems],
  }
}

function itemOwner(draft: Draft): 'file' | 'physical' {
  return draft.item.kind === 'physical' ? 'physical' : 'file'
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
