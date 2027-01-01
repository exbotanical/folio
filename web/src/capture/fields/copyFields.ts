import { readMeta, writeMeta } from '../storage/database'

import type { FieldEntry } from '../../api/generated/types.gen'

const KEY = 'copy-fields'

/**
 * The copy fields that the server lists, which are stored for the next visit; while the server
 * is out of reach, the stored ones, or none.
 */
export async function loadCopyFields(
  database: IDBDatabase,
  fetchFields: () => Promise<FieldEntry[]>,
): Promise<FieldEntry[]> {
  try {
    const entries = await fetchFields()
    await writeMeta(database, KEY, entries)
    return entries
  } catch {
    const stored = await readMeta(database, KEY)
    return Array.isArray(stored) ? stored.filter(isFieldEntry) : []
  }
}

const TYPES = new Set(['text', 'integer', 'decimal', 'money', 'boolean', 'date', 'enum'])

function isFieldEntry(value: unknown): value is FieldEntry {
  return (
    typeof value === 'object' &&
    value !== null &&
    'name' in value &&
    typeof value.name === 'string' &&
    'applies_to' in value &&
    typeof value.applies_to === 'string' &&
    'type' in value &&
    typeof value.type === 'string' &&
    TYPES.has(value.type)
  )
}
