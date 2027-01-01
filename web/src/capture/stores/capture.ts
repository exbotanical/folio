import { defineStore } from 'pinia'
import { computed, ref, shallowRef, triggerRef } from 'vue'

import { startSync } from '../queue/sync'

import type { FieldEntry, OwnedEntry } from '../../api/generated/types.gen'
import type { Lookup } from '../lookup/lookup'
import type { OwnedList } from '../owned/owned'
import type { CaptureQueue, NewCapture, QueuedCapture } from '../queue/queue'
import type { SyncScope } from '../queue/sync'
import type { Persistence } from '../storage/persistence'

/** What the capture app runs on: its queue, its owned list, and the browser's services. */
export interface CaptureServices {
  queue: CaptureQueue
  owned: OwnedList
  loadCopyFields: () => Promise<FieldEntry[]>
  checkPersistence: () => Promise<Persistence>
  lookUp: (isbn: string) => Promise<Lookup>
  scope: SyncScope
}

export const useCaptureStore = defineStore('capture', () => {
  const captures = shallowRef<QueuedCapture[]>([])
  const copyFields = shallowRef<FieldEntry[]>([])
  const persistence = ref<null | Persistence>(null)
  const syncing = ref(false)
  const failure = ref<null | string>(null)
  const started = ref(false)
  // The list changes in place, so each refresh triggers the ref.
  const owned = shallowRef<null | OwnedList>(null)
  let services: CaptureServices | null = null
  let stopSync: (() => void) | null = null

  const pending = computed(() => captures.value.length)

  /** Loads the stored state, checks persistence, and starts the uploads. */
  async function start(given: CaptureServices): Promise<void> {
    services = given
    const [checked, fields] = await Promise.all([
      given.checkPersistence(),
      given.loadCopyFields(),
      given.owned.load(),
    ])
    persistence.value = checked
    copyFields.value = fields
    owned.value = given.owned
    captures.value = await given.queue.list()
    started.value = true
    stopSync = startSync(given.scope, sync, () => pending.value > 0)
  }

  function stop(): void {
    stopSync?.()
    stopSync = null
  }

  /** Sends the waiting captures, then refreshes the owned list unless a send failed. */
  async function sync(): Promise<void> {
    if (!services) {
      return
    }
    syncing.value = true
    try {
      const result = await services.queue.drain()
      failure.value = result.failure
      captures.value = await services.queue.list()
      if (result.failure === null) {
        // The stored list stays in use while the server is out of reach.
        await services.owned.refresh().catch(() => undefined)
        triggerRef(owned)
      }
    } finally {
      syncing.value = false
    }
  }

  /** Stores the capture in the queue and starts its upload. */
  async function capture(taken: NewCapture): Promise<null | QueuedCapture> {
    if (!services) {
      return null
    }
    const queued = await services.queue.enqueue(taken)
    captures.value = await services.queue.list()
    void sync()
    return queued
  }

  async function discard(uuid: string): Promise<void> {
    if (!services) {
      return
    }
    await services.queue.discard(uuid)
    captures.value = await services.queue.list()
  }

  /** Looks an ISBN up through the capture listener. */
  async function lookUp(isbn: string): Promise<Lookup> {
    return services ? services.lookUp(isbn) : { status: 'unreachable' }
  }

  function findOwned(isbn: string): OwnedEntry | undefined {
    return owned.value?.find(isbn)
  }

  return {
    captures,
    copyFields,
    persistence,
    syncing,
    failure,
    started,
    pending,
    start,
    stop,
    sync,
    capture,
    discard,
    lookUp,
    findOwned,
  }
})
