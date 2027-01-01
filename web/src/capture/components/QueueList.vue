<script setup lang="ts">
import { useCaptureStore } from '../stores/capture'

import type { QueuedCapture } from '../queue/queue'

const store = useCaptureStore()

function describe(capture: QueuedCapture): string {
  const photos =
    capture.photos.length === 1 ? '1 photo' : `${String(capture.photos.length)} photos`
  const isbn = capture.isbn ? `ISBN ${capture.isbn}` : 'No ISBN'
  const title = capture.details.title ? `${capture.details.title}, ` : ''
  return `${title}${isbn}, ${photos}`
}

function taken(capture: QueuedCapture): string {
  return new Date(capture.createdAt).toLocaleString()
}
</script>

<template>
  <section class="panel" aria-labelledby="queue-heading">
    <h2 id="queue-heading">Waiting to upload</h2>
    <p v-if="store.captures.length === 0" class="muted">Every capture is uploaded.</p>
    <ul v-else class="queue">
      <li v-for="capture in store.captures" :key="capture.uuid" data-test="queued">
        <p>
          {{ describe(capture) }} <span class="muted">· {{ taken(capture) }}</span>
        </p>
        <p v-if="capture.refused" class="error">
          The server refused the capture: {{ capture.lastError }}
        </p>
        <button v-if="capture.refused" type="button" @click="store.discard(capture.uuid)">
          Discard<span class="visually-hidden"> {{ describe(capture) }}</span>
        </button>
      </li>
    </ul>
  </section>
</template>

<style scoped>
.queue {
  margin: 0;
  padding: 0;
  list-style: none;
}

.queue li {
  padding: 0.5rem 0;
  border-top: 1px solid var(--line);
}

.queue p {
  margin: 0;
}
</style>
