import { collectValues, emptyRaw } from '../fields/values'

import type { BulkChange, FieldEntry } from '../../api/generated/types.gen'
import type { RawField } from '../fields/values'

/** What a bulk change does to a subject of each selected work. */
export type SubjectMark = 'add' | 'leave' | 'remove'

/** What a bulk change does to one value of each selected row. */
export type Mode = 'clear' | 'leave' | 'set'

/** The bulk edit panel's state. */
export interface BulkForm {
  form: { mode: Mode; key: string }
  location: { mode: Mode; id: string }
  fields: Record<string, { mode: Mode; raw: RawField }>
  subjects: Record<string, SubjectMark>
}

export function emptyBulkForm(): BulkForm {
  return {
    form: { mode: 'leave', key: '' },
    location: { mode: 'leave', id: '' },
    fields: {},
    subjects: {},
  }
}

/** The mark after `mark` in the cycle leave, add, remove. */
export function nextMark(mark: SubjectMark): SubjectMark {
  const cycle: Record<SubjectMark, SubjectMark> = {
    leave: 'add',
    add: 'remove',
    remove: 'leave',
  }
  return cycle[mark]
}

/** The field's mode and entry in the form, with an empty entry for a field not yet touched. */
export function fieldChoice(form: BulkForm, name: string): { mode: Mode; raw: RawField } {
  return form.fields[name] ?? { mode: 'leave', raw: emptyRaw() }
}

/** The change that the form describes for the works, and why it cannot be sent. */
export function bulkChange(
  works: readonly number[],
  form: BulkForm,
  entries: readonly FieldEntry[],
): { change: BulkChange; problems: string[] } {
  const problems: string[] = []
  const change: BulkChange = { works: [...works] }
  if (form.form.mode === 'set' && form.form.key === '') {
    problems.push('Choose the form to set.')
  } else if (form.form.mode !== 'leave') {
    change.form = form.form.mode === 'set' ? form.form.key : null
  }
  if (form.location.mode === 'set' && form.location.id === '') {
    problems.push('Choose the shelf location to set.')
  } else if (form.location.mode !== 'leave') {
    change.location = form.location.mode === 'set' ? Number(form.location.id) : null
  }
  const fields: Record<string, unknown> = {}
  for (const entry of entries) {
    const choice = fieldChoice(form, entry.name)
    if (choice.mode === 'clear') {
      fields[entry.name] = null
    } else if (choice.mode === 'set') {
      const collected = collectValues([entry], { [entry.name]: choice.raw })
      const value = collected.values[entry.name]
      const problem = collected.problems[entry.name]
      if (problem !== undefined) {
        problems.push(`${entry.label ?? entry.name}: ${problem}`)
      } else if (value === undefined) {
        problems.push(`${entry.label ?? entry.name}: enter the value to set.`)
      } else {
        fields[entry.name] = value
      }
    }
  }
  if (Object.keys(fields).length > 0) {
    change.fields = fields
  }
  const marked = Object.entries(form.subjects)
  const add = marked.filter(([, mark]) => mark === 'add').map(([key]) => key)
  const remove = marked.filter(([, mark]) => mark === 'remove').map(([key]) => key)
  if (add.length > 0 || remove.length > 0) {
    change.subjects = { add, remove }
  }
  const changes = Object.keys(change).length > 1
  if (!changes && problems.length === 0) {
    problems.push('Choose at least one change.')
  }
  return { change, problems }
}

/** The names that the values of a listed change refer to. */
export interface ValueLabels {
  forms: ReadonlyMap<string, string>
  subjects: ReadonlyMap<string, string>
  locations: ReadonlyMap<number, string>
}

/** The text of a value before or after a bulk change. */
export function describeValue(
  field: string,
  value: unknown,
  labels: ValueLabels,
): string {
  if (value === null || value === undefined) {
    return 'none'
  }
  if (field === 'form' && typeof value === 'string') {
    return labels.forms.get(value) ?? value
  }
  if (field === 'location' && typeof value === 'number') {
    return labels.locations.get(value) ?? String(value)
  }
  if (Array.isArray(value)) {
    const names = value.map(key =>
      typeof key === 'string' ? (labels.subjects.get(key) ?? key) : String(key),
    )
    return names.length === 0 ? 'none' : names.join(', ')
  }
  if (typeof value === 'boolean') {
    return value ? 'yes' : 'no'
  }
  return typeof value === 'object' ? JSON.stringify(value) : String(value)
}
