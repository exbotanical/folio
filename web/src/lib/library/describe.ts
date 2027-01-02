import { fieldLabel, toRaw, valueLabel } from '../fields/values'

import type { FieldEntry, Reading, ReadingStatus } from '../../api/generated/types.gen'

export const READING_STATUSES: readonly { value: ReadingStatus; label: string }[] = [
  { value: 'not_read', label: 'Not read' },
  { value: 'reading', label: 'Reading' },
  { value: 'read', label: 'Read' },
  { value: 'abandoned', label: 'Abandoned' },
]

const DATE = /^\d{4}-\d{2}-\d{2}$/

/** The format name of an audiobook, which is a folder of audio files. */
export const AUDIOBOOK = 'audiobook'

/** The name that the apps show for a file format: Audiobook, or the format in capitals. */
export function formatLabel(format: string): string {
  return format === AUDIOBOOK ? 'Audiobook' : format.toUpperCase()
}

/** A duration in seconds as hours and minutes, or under an hour as minutes and seconds. */
export function duration(seconds: number): string {
  const hours = Math.floor(seconds / 3600)
  const minutes = Math.floor((seconds % 3600) / 60)
  const rest = seconds % 60
  if (hours > 0) {
    return `${String(hours)} h ${String(minutes).padStart(2, '0')} min`
  }
  return minutes > 0 ? `${String(minutes)} min ${String(rest)} s` : `${String(rest)} s`
}

/** The size of a file in bytes, kilobytes, or megabytes of 1000. */
export function byteSize(bytes: number): string {
  if (bytes < 1000) {
    return `${String(bytes)} B`
  }
  if (bytes < 1_000_000) {
    return `${(bytes / 1000).toFixed(1)} kB`
  }
  return `${(bytes / 1_000_000).toFixed(1)} MB`
}

/** A time in seconds since the Unix epoch as `YYYY-MM-DD HH:MM UTC`. */
export function utcTime(seconds: number): string {
  return `${new Date(seconds * 1000).toISOString().slice(0, 16).replace('T', ' ')} UTC`
}

/** The local date of `now` as `YYYY-MM-DD`. */
export function localDate(now: Date = new Date()): string {
  const month = String(now.getMonth() + 1).padStart(2, '0')
  const day = String(now.getDate()).padStart(2, '0')
  return `${String(now.getFullYear())}-${month}-${day}`
}

/** The text of a stored user field value: an enum value's label, yes or no, or the amount. */
export function fieldText(entry: FieldEntry, value: unknown): string {
  const raw = toRaw(entry, value)
  if (entry.type === 'boolean') {
    return raw.text === 'true' ? 'Yes' : 'No'
  }
  if (entry.type === 'enum') {
    return valueLabel(raw.text)
  }
  return entry.type === 'money' ? `${raw.text} ${raw.currency}` : raw.text
}

/** The label and text of each of the entries' fields that has a value. */
export function fieldRows(
  entries: readonly FieldEntry[],
  values: Readonly<Record<string, unknown>> | undefined,
): { name: string; label: string; text: string }[] {
  return entries.flatMap(entry => {
    const value = values?.[entry.name]
    return value === undefined || value === null
      ? []
      : [{ name: entry.name, label: fieldLabel(entry), text: fieldText(entry, value) }]
  })
}

/**
 * The reading status that the entered status and dates describe, and why the server would
 * refuse it: each date is `YYYY-MM-DD`, a work that is not read has no dates, and the work is
 * finished no earlier than it was started.
 */
export function readingOf(
  status: ReadingStatus,
  started: string,
  finished: string,
): { reading: Reading; problems: string[] } {
  const problems: string[] = []
  const [start, end] = [started.trim(), finished.trim()]
  const dates: [string, string][] = [
    ['start', start],
    ['finish', end],
  ]
  for (const [label, date] of dates) {
    if (date !== '' && !DATE.test(date)) {
      problems.push(`The ${label} date is not written YYYY-MM-DD.`)
    }
  }
  if (status === 'not_read' && (start !== '' || end !== '')) {
    problems.push('A work that is not read has no start or finish date.')
  }
  if (start !== '' && end !== '' && end < start) {
    problems.push('The finish date is before the start date.')
  }
  const reading = {
    status,
    started: start === '' ? null : start,
    finished: end === '' ? null : end,
  }
  return { reading, problems }
}
