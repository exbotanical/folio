import { listCopyFields, listOwned } from '../api/generated/sdk.gen'

import { loadCopyFields } from './fields/copyFields'
import { lookUp } from './lookup/lookup'
import { OwnedList } from './owned/owned'
import { IndexedDbOwnedStore, MemoryOwnedStore } from './owned/store'
import { CaptureQueue } from './queue/queue'
import { IndexedDbCaptureStore, MemoryCaptureStore } from './queue/store'
import { uploadCapture } from './queue/upload'
import { ensurePersistence } from './storage/persistence'

import type { CaptureServices } from './stores/capture'

async function fetchOwned(since: number) {
  return (await listOwned({ query: { since }, throwOnError: true })).data
}

async function fetchCopyFields() {
  return (await listCopyFields({ throwOnError: true })).data
}

/**
 * The services of the capture app on its IndexedDB database, or, without one, in memory, where
 * no capture outlasts the page.
 */
export function captureServices(database: IDBDatabase | null): CaptureServices {
  if (!database) {
    return {
      queue: new CaptureQueue(new MemoryCaptureStore(), uploadCapture),
      owned: new OwnedList(new MemoryOwnedStore(), fetchOwned),
      loadCopyFields: async () => fetchCopyFields().catch(() => []),
      checkPersistence: async () => 'unavailable',
      lookUp,
      scope: globalThis,
    }
  }
  return {
    queue: new CaptureQueue(new IndexedDbCaptureStore(database), uploadCapture),
    owned: new OwnedList(new IndexedDbOwnedStore(database), fetchOwned),
    loadCopyFields: async () => loadCopyFields(database, fetchCopyFields),
    checkPersistence: async () =>
      ensurePersistence('storage' in navigator ? navigator.storage : undefined),
    lookUp,
    scope: globalThis,
  }
}
