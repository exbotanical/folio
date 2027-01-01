import type {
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

/** Whether the entry can still be identified, reviewed, and applied or rejected. */
export function isOpen(entry: IntakeEntryView): boolean {
  return entry.status !== 'applied' && entry.status !== 'rejected'
}

export function photoUrl(entry: IntakeEntryView, index: number): string {
  return `/api/intake/${String(entry.id)}/photos/${String(index)}`
}

/** A score from 0 to 1 as a whole percentage. */
export function percent(score: number): string {
  return `${String(Math.round(score * 100))}%`
}
