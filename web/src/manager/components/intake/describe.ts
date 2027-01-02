import { byteSize, formatLabel } from '../../../lib/library/describe'

import type {
  CheckOutcome,
  Duplicate,
  EntryCheck,
  IntakeEntryView,
  IntakeStatus,
  SourceName,
  WriteBlock,
} from '../../../api/generated/types.gen'

export const STATUSES: readonly IntakeStatus[] = [
  'pending',
  'identified',
  'review',
  'applied',
  'rejected',
]

const STATUS_LABELS: Readonly<Record<IntakeStatus, string>> = {
  pending: 'Pending',
  identified: 'Identified',
  review: 'Review',
  applied: 'Applied',
  rejected: 'Rejected',
}

const SOURCE_LABELS: Readonly<Record<SourceName, string>> = {
  loc: 'Library of Congress',
  openlibrary: 'Open Library',
  wikidata: 'Wikidata',
}

const WRITE_BLOCKS: Readonly<Record<WriteBlock, string>> = {
  signed:
    'The PDF is signed, so apply files it unchanged: writing metadata would invalidate the signature.',
  encrypted:
    'The PDF is encrypted, so apply files it unchanged: folio does not write metadata into an encrypted file.',
}

const CHECK_LABELS: Readonly<Record<CheckOutcome, string>> = {
  clean: 'Clean',
  found: 'Found',
  error: 'Failed',
  skipped: 'Skipped',
  unchecked: 'Not checked',
}

const CHECK_NAMES: Readonly<Record<string, string>> = {
  malware: 'Malware check',
}

export function statusLabel(status: IntakeStatus): string {
  return STATUS_LABELS[status]
}

export function sourceLabel(source: SourceName): string {
  return SOURCE_LABELS[source]
}

export function writeBlockText(block: WriteBlock): string {
  return WRITE_BLOCKS[block]
}

/** The title that names an entry: its draft's title, else its file name or ISBN. */
export function entryTitle(entry: IntakeEntryView): string {
  const title = entry.proposal?.draft.edition.title_proper.trim() ?? ''
  if (title !== '') {
    return title
  }
  const file = entry.path?.split('/').pop() ?? ''
  if (file !== '') {
    return file
  }
  const isbn = entry.capture?.isbn ?? ''
  return isbn === '' ? `Capture ${String(entry.id)}` : `ISBN ${isbn}`
}

/** Where the entry came from: the inbox file's path, or the capture. */
export function originText(entry: IntakeEntryView): string {
  if (entry.source === 'inbox') {
    return `Inbox file ${entry.path ?? ''}`.trim()
  }
  const isbn = entry.capture?.isbn ?? ''
  return isbn === '' ? 'Capture without an ISBN' : `Capture of ISBN ${isbn}`
}

export function checkLabel(outcome: CheckOutcome): string {
  return CHECK_LABELS[outcome]
}

/** The name of a check, such as `Malware check`. */
export function checkName(name: string): string {
  return CHECK_NAMES[name] ?? name
}

const CHECK_TEXTS: Readonly<
  Record<CheckOutcome, (file: string, detail: string) => string>
> = {
  clean: () => 'Every file passed.',
  found: (file, detail) =>
    `It found ${detail} in ${file}, so the entry cannot be applied.`,
  error: (file, detail) =>
    `It failed on ${file}, so the entry cannot be applied until it runs: ${detail}`,
  skipped: () => 'The configuration disables it, so the files were not checked.',
  unchecked: () => 'It runs when the entry is identified or applied.',
}

/** What a check's result means for the entry. */
export function checkText(check: EntryCheck): string {
  return CHECK_TEXTS[check.outcome](check.file ?? 'a file', check.detail ?? '')
}

/** Whether a check found something in one of the entry's files. */
export function hasFinding(entry: IntakeEntryView): boolean {
  return entry.checks.some(check => check.outcome === 'found')
}

/** The archived file that an entry duplicates, as the queue and the review name it. */
export function duplicateText(duplicate: Duplicate): string {
  const file = `${duplicate.file} (${formatLabel(duplicate.format)}, ${byteSize(duplicate.byte_size)})`
  return duplicate.identical
    ? `Identical to item ${duplicate.item}, ${file}; it is never filed, and the inbox file stays where it is.`
    : `Same edition and format as item ${duplicate.item}, ${file}.`
}

/** Whether the entry can still be identified, reviewed, and applied or rejected. */
export function isOpen(entry: IntakeEntryView): boolean {
  return entry.status !== 'applied' && entry.status !== 'rejected'
}

export function photoUrl(entry: IntakeEntryView, index: number): string {
  return `api/intake/${String(entry.id)}/photos/${String(index)}`
}

/** A score from 0 to 1 as a whole percentage. */
export function percent(score: number): string {
  return `${String(Math.round(score * 100))}%`
}
