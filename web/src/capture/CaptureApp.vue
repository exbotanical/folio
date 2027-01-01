<script setup lang="ts">
import { computed } from 'vue'

import { browserStorage, systemDarkPreference } from '../lib/theme/appearance'
import { useAppearance } from '../lib/theme/useAppearance'

import CaptureForm from './components/CaptureForm.vue'
import PersistenceWarning from './components/PersistenceWarning.vue'
import QueueList from './components/QueueList.vue'
import { useCaptureStore } from './stores/capture'

import type { BarcodeReader } from './scan/detector'

defineProps<{
  reader: BarcodeReader | null
  media: Pick<MediaDevices, 'getUserMedia'> | undefined
}>()

const store = useCaptureStore()
useAppearance(systemDarkPreference(), browserStorage(), document.documentElement)

const pendingText = computed(() => {
  if (store.pending === 0) {
    return 'No captures wait to upload.'
  }
  return store.pending === 1
    ? '1 capture waits to upload.'
    : `${String(store.pending)} captures wait to upload.`
})
</script>

<template>
  <header class="appbar">
    <h1 class="brand">
      <span class="brand-mark" aria-hidden="true"></span>
      <span class="brand-name">folio capture</span>
    </h1>
    <p class="pending count-text" role="status" data-test="pending">
      {{ pendingText }}<template v-if="store.syncing"> Uploading…</template>
    </p>
  </header>
  <main class="page">
    <PersistenceWarning :persistence="store.persistence" />
    <p v-if="store.failure" class="error" data-test="sync-failure">
      The last upload failed: {{ store.failure }}. The app tries again while it is open.
    </p>
    <template v-if="store.started">
      <CaptureForm :reader="reader" :media="media" />
      <QueueList />
    </template>
    <p v-else>Opening the capture queue…</p>
  </main>
</template>

<style scoped>
.brand {
  font-size: 16px;
}

.pending {
  margin: 0;
}

main {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 16px;
  max-width: 40rem;
}
</style>
