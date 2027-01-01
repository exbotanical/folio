<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, useTemplateRef } from 'vue'

import { messageOf } from '../../api/client'
import { normalizeIsbn } from '../../lib/isbn/isbn'

import type { BarcodeReader } from './detector'

const props = defineProps<{
  reader: BarcodeReader | null
  media: Pick<MediaDevices, 'getUserMedia'> | undefined
}>()

const emit = defineEmits<{ detected: [isbn: string] }>()

/** The interval between the frames that the reader looks at. */
const FRAME_INTERVAL_MS = 250

const video = useTemplateRef<HTMLVideoElement>('video')
const scanning = ref(false)
const problem = ref<null | string>(null)
let stream: MediaStream | null = null
let timer: ReturnType<typeof setInterval> | undefined

async function start(): Promise<void> {
  problem.value = null
  if (!props.media) {
    problem.value = 'This browser gives the page no camera.'
    return
  }
  try {
    stream = await props.media.getUserMedia({
      video: { facingMode: 'environment' },
      audio: false,
    })
  } catch (error) {
    problem.value = `The camera did not start: ${messageOf(error)}`
    return
  }
  scanning.value = true
  await nextTick()
  if (video.value) {
    video.value.srcObject = stream
    await video.value.play().catch(() => undefined)
  }
  timer = setInterval(() => {
    void look()
  }, FRAME_INTERVAL_MS)
}

async function look(): Promise<void> {
  if (!props.reader || !video.value) {
    return
  }
  const codes = await props.reader.detect(video.value).catch(() => [])
  const isbn = codes
    .map(code => normalizeIsbn(code.rawValue))
    .find(value => value !== null)
  if (isbn) {
    stop()
    emit('detected', isbn)
  }
}

function stop(): void {
  clearInterval(timer)
  timer = undefined
  for (const track of stream?.getTracks() ?? []) {
    track.stop()
  }
  stream = null
  scanning.value = false
}

onBeforeUnmount(stop)
</script>

<template>
  <div class="scanner">
    <p v-if="!reader" class="muted" data-test="no-detector">
      This browser reads no barcodes; type the ISBN.
    </p>
    <template v-else>
      <button v-if="!scanning" type="button" @click="start">Scan the barcode</button>
      <div v-else class="camera">
        <video ref="video" autoplay muted playsinline aria-label="Camera view"></video>
        <button type="button" @click="stop">Stop scanning</button>
      </div>
    </template>
    <p v-if="problem" class="error" role="alert">{{ problem }}</p>
  </div>
</template>

<style scoped>
.camera {
  display: grid;
  gap: 0.5rem;
}

video {
  width: 100%;
  max-height: 50vh;
  border-radius: 0.375rem;
  background: var(--surface-2);
  object-fit: cover;
}
</style>
