/**
 * Whether the browser keeps the app's storage when the device runs short of space, or
 * `unavailable` when the app has no storage.
 */
export type Persistence = 'persisted' | 'transient' | 'unavailable' | 'unsupported'

/**
 * Asks the browser to keep the app's storage unless it already does, and returns whether it
 * does; a browser without the Storage API is `unsupported`.
 */
export async function ensurePersistence(
  storage: Pick<StorageManager, 'persist' | 'persisted'> | undefined,
): Promise<Persistence> {
  if (!storage) {
    return 'unsupported'
  }
  if (await storage.persisted()) {
    return 'persisted'
  }
  return (await storage.persist()) ? 'persisted' : 'transient'
}
