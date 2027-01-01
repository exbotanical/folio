import { flushPromises, mount } from '@vue/test-utils'
import { IDBFactory } from 'fake-indexeddb'
import { createPinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'

import CaptureApp from '../../src/capture/CaptureApp.vue'
import { captureServices } from '../../src/capture/services'
import { openStorage } from '../../src/capture/storage/database'
import { useCaptureStore } from '../../src/capture/stores/capture'
import { FakeApi, json } from '../support/api'

/** A browser that refuses to open IndexedDB, as a private window can. */
class BlockedFactory extends IDBFactory {
  override open(): IDBOpenDBRequest {
    throw new DOMException('The storage is blocked', 'SecurityError')
  }
}

let started: null | ReturnType<typeof useCaptureStore> = null

afterEach(() => {
  started?.stop()
  document.body.innerHTML = ''
})

describe('captureServices', () => {
  it.each([
    ['IndexedDB absent', undefined, true],
    ['IndexedDB blocked', new BlockedFactory(), true],
    ['IndexedDB available', new IDBFactory(), false],
  ])(
    'with %s, mounts the app, says whether captures are stored, and uploads a capture',
    async (_, factory, unstored) => {
      const api = new FakeApi()
        .on('GET', '/api/copy-fields', () => json([]))
        .on('GET', '/api/owned', () => json({ entries: [], cursor: 0 }))
        .on('POST', '/api/captures', () => json({ entry: 1, uuid: 'acknowledged' }))
        .install()
      const pinia = createPinia()
      const wrapper = mount(CaptureApp, {
        attachTo: document.body,
        props: { reader: null, media: undefined },
        global: { plugins: [pinia] },
      })
      const store = useCaptureStore(pinia)
      started = store
      await store.start(captureServices(await openStorage(factory)))
      await flushPromises()
      await wrapper.get('#capture-isbn').setValue('9780195066340')
      await wrapper.get('form').trigger('submit')
      await vi.waitFor(() => {
        expect(api.bodies('POST', '/api/captures')).toHaveLength(1)
      })
      await flushPromises()
      expect({
        unstored: wrapper.find('[role="alert"][data-test="no-storage"]').exists(),
        pending: store.pending,
      }).toEqual({ unstored, pending: 0 })
    },
  )
})
