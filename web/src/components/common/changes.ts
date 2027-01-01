import type { ComputedRef, InjectionKey } from 'vue'

import { computed, inject } from 'vue'

/** The draft values that a chosen candidate changed and that no edit has touched since. */
export interface DraftChanges {
  readonly keys: ReadonlySet<string>
  edited: (key: string) => void
}

export const DRAFT_CHANGES: InjectionKey<DraftChanges> = Symbol('draft changes')

/**
 * Whether the value under `key`, such as `edition.publisher`, is marked changed, and the call
 * that clears the mark when the value is edited. Without a provider, nothing is marked.
 */
export function useChange(key: () => string | undefined): {
  changed: ComputedRef<boolean>
  edited: () => void
} {
  const changes = inject(DRAFT_CHANGES, null)
  return {
    changed: computed(() => {
      const current = key()
      return current !== undefined && (changes?.keys.has(current) ?? false)
    }),
    edited: () => {
      const current = key()
      if (current !== undefined) {
        changes?.edited(current)
      }
    },
  }
}
