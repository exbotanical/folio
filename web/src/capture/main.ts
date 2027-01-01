import { createPinia } from 'pinia'
import { createApp } from 'vue'

import '../styles/tokens.css'
import '../styles/base.css'

import { configureClient } from '../api/client'

import CaptureApp from './CaptureApp.vue'
import { createBarcodeReader } from './scan/detector'
import { captureServices } from './services'
import { openStorage } from './storage/database'
import { useCaptureStore } from './stores/capture'

configureClient()
if ('serviceWorker' in navigator) {
  void navigator.serviceWorker.register('/sw.js')
}

const pinia = createPinia()
const app = createApp(CaptureApp, {
  reader: createBarcodeReader(),
  media: 'mediaDevices' in navigator ? navigator.mediaDevices : undefined,
})
app.use(pinia).mount('#app')
const database = await openStorage('indexedDB' in globalThis ? indexedDB : undefined)
await useCaptureStore(pinia).start(captureServices(database))
