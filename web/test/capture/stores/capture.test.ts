import { createPinia } from 'pinia'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { SYNC_INTERVAL_MS } from '../../../src/capture/queue/sync'
import { useCaptureStore } from '../../../src/capture/stores/capture'
import { captureServices, taken } from '../../support/capture'
import { FIELDS } from '../../support/data'

let pinia = createPinia()

beforeEach(() => {
  pinia = createPinia()
})

afterEach(() => {
  useCaptureStore(pinia).stop()
  vi.useRealTimers()
})

describe('useCaptureStore', () => {
  it('starts with the persistence, the copy fields, and a sync that fetches the owned list', async () => {
    const { services, owned } = await captureServices(FIELDS)
    const store = useCaptureStore(pinia)
    await store.start(services)
    await vi.waitFor(() => {
      expect(owned.requests.length).toBeGreaterThan(0)
    })
    expect({
      persistence: store.persistence,
      fields: store.copyFields.length,
      owned: store.findOwned('0-19-506634-0')?.title,
      pending: store.pending,
    }).toEqual({
      persistence: 'transient',
      fields: FIELDS.length,
      owned: 'The Decline of the West',
      pending: 0,
    })
  })

  it('queues a capture while offline and uploads it when the browser comes online', async () => {
    const { services, server, scope } = await captureServices()
    server.offline = true
    const store = useCaptureStore(pinia)
    await store.start(services)
    await store.capture(taken())
    await vi.waitFor(() => {
      expect(store.failure).not.toBeNull()
    })
    const offline = store.pending
    server.offline = false
    scope.dispatchEvent(new Event('online'))
    await vi.waitFor(() => {
      expect(store.pending).toBe(0)
    })
    expect({ offline, failure: store.failure, recorded: server.recorded.size }).toEqual({
      offline: 1,
      failure: null,
      recorded: 1,
    })
  })

  it('retries every minute while captures wait', async () => {
    // IndexedDB runs on the other timers.
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] })
    const { services, server } = await captureServices()
    server.offline = true
    const store = useCaptureStore(pinia)
    await store.start(services)
    await store.capture(taken())
    await vi.waitFor(() => {
      expect(store.failure).not.toBeNull()
    })
    const before = server.uploads
    server.offline = false
    vi.advanceTimersByTime(SYNC_INTERVAL_MS)
    await vi.waitFor(() => {
      expect(store.pending).toBe(0)
    })
    expect({ before, after: server.uploads, pending: store.pending }).toEqual({
      before: 1,
      after: 2,
      pending: 0,
    })
  })

  it('discards a refused capture', async () => {
    const { services, server } = await captureServices()
    server.refuse = 422
    const store = useCaptureStore(pinia)
    await store.start(services)
    await store.capture(taken())
    await vi.waitFor(() => {
      expect(store.captures[0]?.refused).toBe(true)
    })
    const uuid = store.captures[0]?.uuid ?? ''
    await store.discard(uuid)
    expect(store.pending).toBe(0)
  })

  it('does nothing before it starts', async () => {
    const store = useCaptureStore(pinia)
    await store.sync()
    await store.discard('x')
    expect([
      await store.capture(taken()),
      store.findOwned('9780195066340'),
      store.pending,
    ]).toEqual([null, undefined, 0])
  })
})
