<script setup lang="ts">
import { computed } from 'vue'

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
  <header class="app-header">
    <h1>folio capture</h1>
    <p role="status" data-test="pending">
      {{ pendingText }}<template v-if="store.syncing"> Uploading…</template>
    </p>
  </header>
  <main>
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
.app-header {
  padding: 0.75rem 1rem;
  border-bottom: 1px solid var(--line);
  background: var(--surface);
}

.app-header h1 {
  margin: 0;
  font-size: 1.3rem;
}

.app-header p {
  margin: 0.25rem 0 0;
}

main {
  display: grid;
  gap: 1rem;
  max-width: 40rem;
  margin: 0 auto;
  padding: 1rem;
}
</style>
