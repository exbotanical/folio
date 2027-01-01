import type { AppliesTo, FieldEntry } from '../../api/generated/types.gen'

/** The entity whose fields a form edits; an item is a file or a physical copy. */
export type FieldOwner = 'edition' | 'file' | 'physical' | 'work'

// The fields that the server accepts on each owner: a work's and an edition's own, those of
// every item on a file, and those of every item and of physical items on a physical copy.
const ACCEPTED: Readonly<Record<FieldOwner, readonly AppliesTo[]>> = {
  work: ['work'],
  edition: ['edition'],
  file: ['item'],
  physical: ['item', 'physical'],
}

/** The enabled fields that the server accepts on `owner`. */
export function fieldsOf(
  entries: readonly FieldEntry[],
  owner: FieldOwner,
): FieldEntry[] {
  return entries.filter(
    entry => entry.enabled !== false && ACCEPTED[owner].includes(entry.applies_to),
  )
}
