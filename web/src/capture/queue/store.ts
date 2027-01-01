import { CAPTURES, committed, result } from '../storage/database'

import type { CaptureStore, QueuedCapture } from './queue'

/** The queue's captures in the app's IndexedDB database. */
export class IndexedDbCaptureStore implements CaptureStore {
  constructor(private readonly database: IDBDatabase) {}

  async all(): Promise<QueuedCapture[]> {
    const values: unknown[] = await result(
      this.database.transaction(CAPTURES, 'readonly').objectStore(CAPTURES).getAll(),
    )
    return values.filter(isQueuedCapture)
  }

  async put(capture: QueuedCapture): Promise<void> {
    const transaction = this.database.transaction(CAPTURES, 'readwrite')
    transaction.objectStore(CAPTURES).put(capture)
    await committed(transaction)
  }

  async delete(uuid: string): Promise<void> {
    const transaction = this.database.transaction(CAPTURES, 'readwrite')
    transaction.objectStore(CAPTURES).delete(uuid)
    await committed(transaction)
  }
}

/** The queue's captures in memory, for a browser without IndexedDB; they last as long as the page. */
export class MemoryCaptureStore implements CaptureStore {
  private readonly captures = new Map<string, QueuedCapture>()

  async all(): Promise<QueuedCapture[]> {
    return [...this.captures.values()]
  }

  async put(capture: QueuedCapture): Promise<void> {
    this.captures.set(capture.uuid, capture)
  }

  async delete(uuid: string): Promise<void> {
    this.captures.delete(uuid)
  }
}

function isQueuedCapture(value: unknown): value is QueuedCapture {
  return (
    typeof value === 'object' &&
    value !== null &&
    'uuid' in value &&
    typeof value.uuid === 'string' &&
    'createdAt' in value &&
    typeof value.createdAt === 'number' &&
    'photos' in value &&
    Array.isArray(value.photos)
  )
}
