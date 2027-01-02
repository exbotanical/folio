import type { WorkType } from '../../api/generated/types.gen'

/** The work types with the names that the apps show: a monograph is a book. */
export const WORK_TYPES: readonly { value: WorkType; label: string }[] = [
  { value: 'monograph', label: 'Book' },
  { value: 'serial', label: 'Serial' },
  { value: 'article', label: 'Article' },
  { value: 'anthology', label: 'Anthology' },
  { value: 'comic', label: 'Comic' },
  { value: 'audio', label: 'Audio' },
]

export function workTypeLabel(type: WorkType): string {
  return WORK_TYPES.find(entry => entry.value === type)?.label ?? type
}
