import { IDBFactory } from 'fake-indexeddb'

import { ApiError, NO_RESPONSE } from '../../src/api/client'
import { OwnedList } from '../../src/capture/owned/owned'
import { IndexedDbOwnedStore } from '../../src/capture/owned/store'
import { CaptureQueue } from '../../src/capture/queue/queue'
import { MemoryCaptureStore } from '../../src/capture/queue/store'
import { openDatabase } from '../../src/capture/storage/database'

import type { FieldEntry, OwnedPage } from '../../src/api/generated/types.gen'
import type { Lookup } from '../../src/capture/lookup/lookup'
import type { NewCapture, QueuedCapture } from '../../src/capture/queue/queue'
import type { SyncScope } from '../../src/capture/queue/sync'
import type { CaptureServices } from '../../src/capture/stores/capture'

/** A fresh IndexedDB database of the app, in memory. */
export async function memoryDatabase(): Promise<IDBDatabase> {
  return openDatabase(new IDBFactory())
}

/**
 * The capture endpoint as the server implements it: it records each UUID once and acknowledges
 * every upload of it. While `offline` is set, every upload fails without a response; while
 * `dropResponses` is set, an upload is recorded and its response is lost.
 */
export class FakeCaptureServer {
  readonly recorded = new Map<string, QueuedCapture>()
  uploads = 0
  offline = false
  dropResponses = false
  refuse: null | number = null

  readonly send = async (capture: QueuedCapture): Promise<void> => {
    this.uploads += 1
    if (this.offline) {
      throw new ApiError(NO_RESPONSE, 'Failed to fetch')
    }
    if (this.refuse !== null) {
      throw new ApiError(this.refuse, 'refused')
    }
    if (!this.recorded.has(capture.uuid)) {
      this.recorded.set(capture.uuid, capture)
    }
    if (this.dropResponses) {
      throw new ApiError(NO_RESPONSE, 'the connection dropped')
    }
  }
}

/** A capture of `isbn` with one cover photo. */
export function taken(isbn: null | string = '9780195066340'): NewCapture {
  return {
    isbn,
    fields: { condition: 'fine' },
    notes: null,
    details: { title: null, subtitle: null, creators: [], publisher: null, year: null },
    photos: [
      {
        kind: 'cover',
        type: 'image/jpeg',
        bytes: new Uint8Array([0xff, 0xd8, 0xff]).buffer,
      },
    ],
  }
}

/** Ids in the order a queue asks for them. */
export function sequentialIds(): () => string {
  let next = 0
  return () => {
    next += 1
    return `00000000-0000-4000-8000-${String(next).padStart(12, '0')}`
  }
}

/** A clock whose time advances by one millisecond at every reading. */
export function steppingClock(): () => number {
  let now = 1_767_225_600_000
  return () => {
    now += 1
    return now
  }
}

/** The owned list's server: pages of `size` entries of `pages`, after a cursor. */
export function ownedServer(entries: OwnedPage['entries'], size: number) {
  const requests: number[] = []
  const fetchPage = async (since: number): Promise<OwnedPage> => {
    requests.push(since)
    const page = entries.slice(since, since + size)
    return { entries: page, cursor: since + page.length }
  }
  return { requests, fetchPage }
}

/** The window's events and timers, for a test that fires the events and runs the timers. */
export function syncScope(): SyncScope & EventTarget {
  return Object.assign(new EventTarget(), {
    setInterval: globalThis.setInterval.bind(globalThis),
    clearInterval: globalThis.clearInterval.bind(globalThis),
  })
}

/** A JPEG cover as the ISBN lookup returns it. */
export const LOOKED_UP_COVER = new File([new Uint8Array([0xff, 0xd8, 0xff])], 'cover', {
  type: 'image/jpeg',
})

/** The lookup of the capture listener, answering every ISBN with `result` and counting calls. */
export class FakeLookup {
  result: Lookup = {
    status: 'found',
    summary: {
      isbn: '9780195066340',
      title: 'The Decline of the West',
      subtitle: null,
      creators: ['Oswald Spengler'],
      publisher: 'Oxford University Press',
      year: 1991,
      cover: 'a'.repeat(64),
    },
    cover: LOOKED_UP_COVER,
  }
  readonly isbns: string[] = []

  readonly lookUp = async (isbn: string): Promise<Lookup> => {
    this.isbns.push(isbn)
    return this.result
  }
}

/** The services of the capture app on an in-memory queue, database, and server. */
export async function captureServices(fields: FieldEntry[] = []) {
  const database = await memoryDatabase()
  const server = new FakeCaptureServer()
  const owned = ownedServer(
    [{ edition: 1, title: 'The Decline of the West', isbns: ['9780195066340'] }],
    10,
  )
  const scope = syncScope()
  const lookup = new FakeLookup()
  const services: CaptureServices = {
    queue: new CaptureQueue(
      new MemoryCaptureStore(),
      server.send,
      sequentialIds(),
      steppingClock(),
    ),
    owned: new OwnedList(new IndexedDbOwnedStore(database), owned.fetchPage),
    loadCopyFields: async () => fields,
    checkPersistence: async () => 'transient',
    lookUp: lookup.lookUp,
    scope,
  }
  return { services, server, scope, owned, lookup }
}
