<script setup lang="ts">
import { computed, ref, useTemplateRef } from 'vue'

import FieldList from '../../components/fields/FieldList.vue'
import { collectValues } from '../../lib/fields/values'
import { normalizeIsbn } from '../../lib/isbn/isbn'
import BarcodeScanner from '../scan/BarcodeScanner.vue'
import { useCaptureStore } from '../stores/capture'

import PhotoInput from './PhotoInput.vue'

import type { RawField } from '../../lib/fields/values'
import type { PhotoData, PhotoKind } from '../queue/queue'
import type { BarcodeReader } from '../scan/detector'

defineProps<{
  reader: BarcodeReader | null
  media: Pick<MediaDevices, 'getUserMedia'> | undefined
}>()

const store = useCaptureStore()
const isbnInput = useTemplateRef<HTMLInputElement>('isbn-input')
const isbn = ref('')
const cover = ref<File | null>(null)
const titlePage = ref<File | null>(null)
const raws = ref<Record<string, RawField>>({})
const notes = ref('')
const problem = ref<null | string>(null)
const saved = ref(false)

const normalized = computed(() => normalizeIsbn(isbn.value))
const isbnProblem = computed(() =>
  isbn.value.trim() !== '' && normalized.value === null ? 'This is no valid ISBN.' : null,
)
const owned = computed(() =>
  normalized.value ? store.findOwned(normalized.value) : undefined,
)

function detected(value: string): void {
  isbn.value = value
  saved.value = false
}

async function photoData(kind: PhotoKind, file: File | null): Promise<PhotoData[]> {
  return file ? [{ kind, type: file.type, bytes: await file.arrayBuffer() }] : []
}

async function submit(): Promise<void> {
  saved.value = false
  const collected = collectValues(store.copyFields, raws.value)
  if (isbnProblem.value) {
    problem.value = 'Correct the ISBN or clear it.'
  } else if (Object.keys(collected.problems).length > 0) {
    problem.value = 'Correct the copy fields marked below.'
  } else if (normalized.value === null && !cover.value && !titlePage.value) {
    problem.value = 'A capture needs an ISBN or a photo.'
  } else {
    problem.value = null
  }
  if (problem.value !== null) {
    return
  }
  const trimmedNotes = notes.value.trim()
  await store.capture({
    isbn: normalized.value,
    fields: collected.values,
    notes: trimmedNotes === '' ? null : trimmedNotes,
    photos: [
      ...(await photoData('cover', cover.value)),
      ...(await photoData('title_page', titlePage.value)),
    ],
  })
  clear()
}

// Empties the form for the next copy, with the focus on the ISBN.
function clear(): void {
  isbn.value = ''
  cover.value = null
  titlePage.value = null
  raws.value = {}
  notes.value = ''
  saved.value = true
  isbnInput.value?.focus()
}
</script>

<template>
  <form class="panel capture-form" novalidate @submit.prevent="submit">
    <h2>New capture</h2>
    <div class="field">
      <label for="capture-isbn">ISBN</label>
      <input
        id="capture-isbn"
        ref="isbn-input"
        v-model="isbn"
        type="text"
        inputmode="numeric"
        autocomplete="off"
        :aria-invalid="isbnProblem ? 'true' : undefined"
        :aria-describedby="isbnProblem ? 'capture-isbn-problem' : undefined"
        @input="saved = false"
      />
      <p v-if="isbnProblem" id="capture-isbn-problem" class="problem">
        {{ isbnProblem }}
      </p>
    </div>
    <p v-if="owned" class="notice" role="status" data-test="owned">
      Already owned: {{ owned.title }}
    </p>
    <BarcodeScanner :reader="reader" :media="media" @detected="detected" />
    <div class="photos">
      <PhotoInput id="capture-cover" v-model="cover" label="Cover photo" />
      <PhotoInput id="capture-title-page" v-model="titlePage" label="Title page photo" />
    </div>
    <FieldList
      v-if="store.copyFields.length > 0"
      v-model="raws"
      :entries="store.copyFields"
      id-prefix="capture-field"
    />
    <div class="field">
      <label for="capture-notes">Notes</label>
      <textarea id="capture-notes" v-model="notes" rows="2"></textarea>
    </div>
    <p v-if="problem" class="error" role="alert">{{ problem }}</p>
    <p v-if="saved" role="status">The capture is queued.</p>
    <button type="submit" class="primary">Save the capture</button>
  </form>
</template>

<style scoped>
.capture-form {
  display: grid;
  gap: 0.5rem;
}

.photos {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(10rem, 1fr));
  gap: 0 1rem;
}
</style>
