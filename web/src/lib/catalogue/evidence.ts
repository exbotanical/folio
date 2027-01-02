import type {
  Classification,
  ClassificationScheme,
  DraftField,
  Form,
} from '../../api/generated/types.gen'

const SCHEMES: Readonly<Record<ClassificationScheme, string>> = {
  lcc: 'LCC class',
  lcsh: 'LCSH heading',
  lcgft: 'LCGFT term',
  ddc: 'DDC class',
  wikidata_genre: 'Wikidata genre',
  wikidata_subject: 'Wikidata main subject',
}

const SOURCES: Readonly<Record<string, string>> = {
  loc: 'Library of Congress',
  openlibrary: 'Open Library',
  wikidata: 'Wikidata',
}

const FIELDS: Readonly<Record<DraftField, string>> = {
  title: 'a title',
  creator: 'an author, compiler, or editor',
  year: 'a year',
  subject: 'a subject',
}

/** The classification that a rule read, as a reader names it: `LCSH heading “Ethics” (Library of Congress)`. */
export function evidenceText(evidence: Classification): string {
  const source =
    evidence.source == null ? '' : ` (${SOURCES[evidence.source] ?? evidence.source})`
  return `${SCHEMES[evidence.scheme]} “${evidence.value}”${source}`
}

/** Why a work has its form: chosen by hand, the classification that the rules read, or unverified. */
export function formReason(form: Form): string {
  if (form.source === 'manual') {
    return 'chosen by hand'
  }
  return form.evidence ? `from the ${evidenceText(form.evidence)}` : 'form unverified'
}

/** Whether the rules chose a form without a classification that supports it. */
export function isUnverified(form: Form | null | undefined): boolean {
  return form?.source === 'rule' && form.evidence == null
}

/** The values that automatic intake needs and a draft lacks, as a sentence. */
export function missingText(fields: readonly DraftField[]): string {
  const names = fields.map(field => FIELDS[field])
  return names.length <= 1
    ? `It needs ${names.join('')}.`
    : `It needs ${names.slice(0, -1).join(', ')} and ${names.at(-1) ?? ''}.`
}
