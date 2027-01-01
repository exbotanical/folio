<script setup lang="ts">
import { computed, ref, useTemplateRef, watch } from 'vue'

import FieldList from '../../components/fields/FieldList.vue'
import { collectValues } from '../../lib/fields/values'
import { normalizeIsbn } from '../../lib/isbn/isbn'
import { captureDetails, detailsOf, EMPTY_DETAILS, fillDetails } from '../lookup/fill'
import BarcodeScanner from '../scan/BarcodeScanner.vue'
import { useCaptureStore } from '../stores/capture'

import PhotoInput from './PhotoInput.vue'

import type { RawField } from '../../lib/fields/values'
import type { DetailsForm } from '../lookup/fill'
import type { PhotoData, PhotoKind } from '../queue/queue'
import type { BarcodeReader } from '../scan/detector'

defineProps<{
  reader: BarcodeReader | null
  media: Pick<MediaDevices, 'getUserMedia'> | undefined
}>()

type LookupState = 'filled' | 'idle' | 'looking' | 'missing' | 'unreachable'

const LOOKUP_TEXT: Readonly<Record<Exclude<LookupState, 'idle'>, string>> = {
  looking: 'Looking the ISBN up…',
  filled: 'Filled from the record of this ISBN; every value stays editable.',
  missing: 'No source has a record of this ISBN; enter the details by hand.',
  unreachable: 'The lookup needs a connection to folio; enter the details by hand.',
}

const DETAIL_FIELDS: readonly {
  name: keyof DetailsForm
  label: string
  inputmode?: 'numeric'
}[] = [
  { name: 'title', label: 'Title' },
  { name: 'subtitle', label: 'Subtitle' },
  { name: 'creators', label: 'Authors, separated by semicolons' },
  { name: 'publisher', label: 'Publisher' },
  { name: 'year', label: 'Year', inputmode: 'numeric' },
]

const store = useCaptureStore()
const isbnInput = useTemplateRef<HTMLInputElement>('isbn-input')
const isbn = ref('')
const details = ref<DetailsForm>({ ...EMPTY_DETAILS })
const cover = ref<File | null>(null)
const titlePage = ref<File | null>(null)
const raws = ref<Record<string, RawField>>({})
const notes = ref('')
const problem = ref<null | string>(null)
const saved = ref(false)
const lookup = ref<LookupState>('idle')
// What the last lookup put in the form, which the next lookup may replace.
const filled = ref<DetailsForm>({ ...EMPTY_DETAILS })
const filledCover = ref<File | null>(null)
const changed = ref(new Set<keyof DetailsForm>())

const normalized = computed(() => normalizeIsbn(isbn.value))
const isbnProblem = computed(() =>
  isbn.value.trim() !== '' && normalized.value === null ? 'This is no valid ISBN.' : null,
)
const owned = computed(() =>
  normalized.value ? store.findOwned(normalized.value) : undefined,
)
const coverSource = computed(() =>
  cover.value !== null && cover.value === filledCover.value
    ? 'From the ISBN lookup'
    : undefined,
)

watch(normalized, async value => {
  if (value !== null) {
    await fill(value)
  }
})

// Fills the details and the cover photo from the record of `value`, unless the ISBN changes
// before the record arrives.
async function fill(value: string): Promise<void> {
  lookup.value = 'looking'
  const found = await store.lookUp(value)
  if (normalized.value !== value) {
    return
  }
  if (found.status !== 'found') {
    lookup.value = found.status
    return
  }
  const next = detailsOf(found.summary)
  const result = fillDetails(details.value, filled.value, next)
  details.value = result.form
  filled.value = next
  changed.value = new Set(result.changed)
  if (found.cover && (cover.value === null || cover.value === filledCover.value)) {
    cover.value = found.cover
    filledCover.value = found.cover
  }
  lookup.value = 'filled'
}

function setDetail(name: keyof DetailsForm, event: Event): void {
  if (event.target instanceof HTMLInputElement) {
    details.value = { ...details.value, [name]: event.target.value }
    changed.value.delete(name)
    saved.value = false
  }
}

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
  const bibliographic = captureDetails(details.value)
  if (isbnProblem.value) {
    problem.value = 'Correct the ISBN or clear it.'
  } else if (bibliographic.problem !== null) {
    problem.value = bibliographic.problem
  } else if (Object.keys(collected.problems).length > 0) {
    problem.value = 'Correct the copy fields marked below.'
  } else if (
    normalized.value === null &&
    bibliographic.details.title === null &&
    !cover.value &&
    !titlePage.value
  ) {
    problem.value = 'A capture needs an ISBN, a title, or a photo.'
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
    details: bibliographic.details,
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
  details.value = { ...EMPTY_DETAILS }
  filled.value = { ...EMPTY_DETAILS }
  filledCover.value = null
  changed.value = new Set()
  lookup.value = 'idle'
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
    <BarcodeScanner :reader="reader" :media="media" @detected="detected" />
    <p v-if="owned" class="notice" role="status" data-test="owned">
      Already owned: {{ owned.title }}
    </p>
    <p
      class="lookup"
      :class="{ notice: lookup === 'filled' }"
      role="status"
      data-test="lookup"
      :data-state="lookup"
    >
      <template v-if="lookup !== 'idle'">{{ LOOKUP_TEXT[lookup] }}</template>
    </p>
    <div class="details">
      <div
        v-for="detail in DETAIL_FIELDS"
        :key="detail.name"
        class="field"
        :data-changed="changed.has(detail.name) ? '' : undefined"
      >
        <label :for="`capture-${detail.name}`"
          >{{ detail.label
          }}<span v-if="changed.has(detail.name)" class="changed-mark">
            · filled</span
          ></label
        >
        <input
          :id="`capture-${detail.name}`"
          type="text"
          autocomplete="off"
          :inputmode="detail.inputmode"
          :value="details[detail.name]"
          @input="event => setDetail(detail.name, event)"
        />
      </div>
    </div>
    <div class="photos">
      <PhotoInput
        id="capture-cover"
        v-model="cover"
        label="Cover photo"
        :source="coverSource"
      />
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
    <p v-if="saved" class="toast" role="status">The capture is queued.</p>
    <button type="submit" class="primary save">Save the capture</button>
  </form>
</template>

<style scoped>
.capture-form {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 4px;
}

.lookup:empty {
  display: none;
}

.details,
.photos {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(100%, 12rem), 1fr));
  gap: 0 16px;
}

.save {
  justify-self: stretch;
  min-height: 44px;
}
</style>
