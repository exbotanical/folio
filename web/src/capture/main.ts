import { createPinia } from 'pinia'
import { createApp } from 'vue'

import '../styles/tokens.css'
import '../styles/base.css'

import { configureClient } from '../api/client'
import { getCopyFields, getOwned } from '../api/generated/sdk.gen'

import CaptureApp from './CaptureApp.vue'
import { loadCopyFields } from './fields/copyFields'
import { OwnedList } from './owned/owned'
import { IndexedDbOwnedStore } from './owned/store'
import { CaptureQueue } from './queue/queue'
import { IndexedDbCaptureStore } from './queue/store'
import { uploadCapture } from './queue/upload'
import { createBarcodeReader } from './scan/detector'
import { openDatabase } from './storage/database'
import { ensurePersistence } from './storage/persistence'
import { useCaptureStore } from './stores/capture'

configureClient()
if ('serviceWorker' in navigator) {
  void navigator.serviceWorker.register('/sw.js')
}

const database = await openDatabase(indexedDB)
const pinia = createPinia()
const app = createApp(CaptureApp, {
  reader: createBarcodeReader(),
  media: 'mediaDevices' in navigator ? navigator.mediaDevices : undefined,
})
app.use(pinia).mount('#app')
await useCaptureStore(pinia).start({
  queue: new CaptureQueue(new IndexedDbCaptureStore(database), uploadCapture),
  owned: new OwnedList(
    new IndexedDbOwnedStore(database),
    async since => (await getOwned({ query: { since }, throwOnError: true })).data,
  ),
  loadCopyFields: async () =>
    loadCopyFields(
      database,
      async () => (await getCopyFields({ throwOnError: true })).data,
    ),
  checkPersistence: async () =>
    ensurePersistence('storage' in navigator ? navigator.storage : undefined),
  scope: globalThis,
})
